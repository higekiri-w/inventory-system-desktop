//! BIZ-08-D7: SD の締めの一括取込み（37 §37.10 手順 1〜6）。順は日報 → Z004 → EJ

use crate::biz::csv_import_service::{
    self, check_parsed_file, classify_rows, lookup_rows, offset_window, unresolved_rows,
    CachedPreview, CachedSettlement, CommitRequest, CsvParseAndValidateRequest, MatchedRow,
    RowAnswer,
};
use crate::biz::daily_report_import_service::ej::import_ej_records_after_scan;
use crate::biz::daily_report_import_service::scan::last_element;
use crate::biz::daily_report_import_service::{
    commit_daily_report_import, parse_and_validate_daily_report, retry_of,
    DailyReportDuplicateStatus, DailyReportInputFile, DailyReportSdScanSnapshot, EjSourceFile,
    FileAnswers, RegisterSdBulkItem, RegisterSdBulkOutcome, RegisterSdBulkResult,
    RegisterSdBulkSource, RetryKind, SdSourceFile, SdUnresolvedFile,
};
use crate::biz::BizError;
use crate::db::plu_slot_repo::parse_settlement_no;
use crate::db::{product_repo, sales_repo, DbConnection};
use crate::io::daily_report_parser::{self, DailyReportSourceFile};
use crate::io::{pos_source_copy, z004_parser};
use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

const ALREADY_IMPORTED_MESSAGE: &str = "取込み済みです";
/// 37 §37.10 手順 3: scan で bytes を得られなかった・形の外れた Z004（EJ の読めない file と同じ直し方。TD-310）
const UNREADABLE_Z004_MESSAGE: &str = "読めないファイルでした。SD を差し直してもう一度読むか、「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください";

/// 37 §37.10 `commit_register_sd_bulk_import`。項目の失敗は `Ok` の中の outcome で返す。
/// `answers_by_file` は file の hash ごとの選ぶ行への回答。`today` は CMD が渡す PC の今日（32 の preview と確定の知らせ）
pub fn commit_register_sd_bulk_import(
    conn: &mut DbConnection,
    snapshot: &DailyReportSdScanSnapshot,
    answers_by_file: &[FileAnswers],
    app_data_dir: &Path,
    today: NaiveDate,
) -> Result<RegisterSdBulkResult, BizError> {
    let mut items = Vec::new();
    let mut stopped = false;
    // 手順 1 (b) の一括の対象は、何も確定する前に今の DB で決める（scan の後に入った取込みも拾う）。
    let z004_items = ordered_z004s(conn, snapshot)?;
    let today = today.format("%Y-%m-%d").to_string();

    // TD-1247 (3): 読取りの時の対象から、この読取りで確定した hash を引き、残りを今の対象と比べる。回答は残りの
    // file の選ぶ行とちょうど合うものだけを受ける。どちらかが違えば、何も確定せずに「SD を読み直す」で全体を拒む
    let current: BTreeSet<String> = z004_items
        .iter()
        .filter_map(|item| item.file.map(|file| file_hash(&file.bytes)))
        .collect();
    let remaining: BTreeSet<String> = snapshot
        .z004_target_hashes
        .difference(&snapshot.committed_z004_hashes)
        .cloned()
        .collect();
    let Some(answers) =
        answers_for(snapshot, &remaining, answers_by_file).filter(|_| current == remaining)
    else {
        return Ok(RegisterSdBulkResult {
            items: Vec::new(),
            z004_new_count: current.len() as i64,
            retry: Some(RetryKind::Reread),
            committed_z004_hashes: Vec::new(),
        });
    };
    let mut committed_z004_hashes = Vec::new();

    // 手順 1 (a)・2: 日報を精算の順に 1 束ずつ
    for (candidate_key, files, report_date) in ordered_bundles(snapshot) {
        let source = RegisterSdBulkSource::DailyReport {
            candidate_key: candidate_key.clone(),
            report_date,
        };
        let outcome = if stopped {
            RegisterSdBulkOutcome::NotAttempted
        } else {
            import_bundle(conn, files.clone(), app_data_dir)
        };
        stopped |= matches!(outcome, RegisterSdBulkOutcome::Failed(_));
        items.push(RegisterSdBulkItem { source, outcome });
    }

    // 手順 1 (b)・3: Z004 を 1 本ずつ（読めなかった file は呼ばずに Skipped）
    let z004_before = z004_items.iter().filter(|item| item.file.is_some()).count() as i64;
    for item in z004_items {
        let outcome = match (stopped, item.file) {
            (true, _) => RegisterSdBulkOutcome::NotAttempted,
            (false, None) => RegisterSdBulkOutcome::Skipped {
                message: UNREADABLE_Z004_MESSAGE.to_string(),
            },
            (false, Some(file)) => {
                let hash = file_hash(&file.bytes);
                let outcome = import_z004(
                    conn,
                    file,
                    snapshot.z004_rows_by_hash.get(&hash),
                    answers.get(&hash).cloned().unwrap_or_default(),
                    app_data_dir,
                    &today,
                );
                if matches!(outcome, RegisterSdBulkOutcome::ImportedZ004(_)) {
                    committed_z004_hashes.push(hash);
                }
                outcome
            }
        };
        stopped |= matches!(outcome, RegisterSdBulkOutcome::Failed(_));
        items.push(RegisterSdBulkItem {
            source: item.source,
            outcome,
        });
    }

    // 手順 1 (c)・4: EJ の file 全部で 1 項目（どちらも空なら項目を作らない）
    if !snapshot.ej_files.is_empty() || !snapshot.ej_unreadable_files.is_empty() {
        let outcome = if stopped {
            RegisterSdBulkOutcome::NotAttempted
        } else {
            let files = snapshot
                .ej_files
                .iter()
                .map(|file| EjSourceFile {
                    filename: last_element(&file.sd_relative_path).to_string(),
                    sd_relative_path: Some(file.sd_relative_path.clone()),
                    bytes: file.bytes.clone(),
                })
                .collect();
            // scan で読めなかった file を前に足す（結果と操作ログの数を同じにする）
            match import_ej_records_after_scan(
                conn,
                files,
                snapshot.ej_unreadable_files.clone(),
                app_data_dir,
            ) {
                Ok(result) => RegisterSdBulkOutcome::ImportedEj(result),
                Err(error) => RegisterSdBulkOutcome::Failed(error),
            }
        };
        items.push(RegisterSdBulkItem {
            source: RegisterSdBulkSource::Ej,
            outcome,
        });
    }
    // 結果の数（UI-07-D17 の表示を合わせる。K3）。数え直しの読取りが失敗しても確定した項目の結果は返し、
    // 処理の前の数を使う（多めに出ても押せて何も入らない側に倒れるだけ。45 §45.6c）
    let z004_new_count = count_z004_targets(conn, &snapshot.z004_files).unwrap_or_else(|error| {
        tracing::warn!(error = %error, "一括の後の Z004 の数を数え直せませんでした");
        z004_before
    });
    let retry = items.iter().find_map(|item| match &item.outcome {
        RegisterSdBulkOutcome::Failed(error) => Some(retry_of(error)),
        _ => None,
    });
    Ok(RegisterSdBulkResult {
        items,
        z004_new_count,
        retry,
        committed_z004_hashes,
    })
}

fn file_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// 回答を file の hash ごとにまとめる。残りの file のどれにも当たらない hash、同じ hash の重複、
/// 残りの file の読取りの時の選ぶ行と行番号の集合が合わない file があれば None（全体を拒む）
fn answers_for(
    snapshot: &DailyReportSdScanSnapshot,
    remaining: &BTreeSet<String>,
    answers_by_file: &[FileAnswers],
) -> Option<HashMap<String, Vec<RowAnswer>>> {
    let mut by_hash: HashMap<String, Vec<RowAnswer>> = HashMap::new();
    for file in answers_by_file {
        if !remaining.contains(&file.file_hash)
            || by_hash
                .insert(file.file_hash.clone(), file.answers.clone())
                .is_some()
        {
            return None;
        }
    }
    for hash in remaining {
        let expected: Vec<usize> = snapshot
            .z004_unresolved
            .iter()
            .filter(|unresolved| &unresolved.file_hash == hash)
            .flat_map(|unresolved| unresolved.rows.iter().map(|row| row.line_no))
            .collect();
        let mut answered: Vec<usize> = by_hash
            .get(hash)
            .map(|answers| answers.iter().map(RowAnswer::line_no).collect())
            .unwrap_or_default();
        answered.sort_unstable();
        if answered != expected {
            return None;
        }
    }
    Some(by_hash)
}

/// 読取りの時の一括の対象と、その行・選ぶ行（37 §37.9 手順 10、TD-1247 (1)）。画面へ返す選ぶ行と、確定で比べる
/// 候補（`z004_rows_by_hash`）を、行を分ける関数を 1 回呼んだ同じ結果から作る
#[derive(Debug, Default)]
pub(crate) struct ScannedZ004 {
    pub target_hashes: BTreeSet<String>,
    pub rows_by_hash: HashMap<String, Vec<MatchedRow>>,
    pub unresolved: Vec<SdUnresolvedFile>,
    /// 読取りで求めた行の分け方（相殺の疑いを含む。画面へは返さず、試験が予定の精算の数え方を確かめる）
    #[cfg(test)]
    pub classes_by_hash: HashMap<String, Vec<crate::biz::csv_import_service::RowClass>>,
}

/// 共有の 0 個 0 円の行の相殺の疑いは、同じ SD で先に確定する予定の精算も前の締めに数える（37 §37.9）。
/// 確定の前の検査（`check_parsed_file`）で必ず除かれる file は予定に入れない
fn planned_settlements(targets: &[Z004Target<'_>]) -> Vec<(i64, String)> {
    targets
        .iter()
        .filter_map(|target| {
            let settlement = target.checked.as_ref()?;
            Some((settlement.settlement_no, settlement.settlement_date.clone()))
        })
        .collect()
}

pub(crate) fn scan_z004(
    conn: &DbConnection,
    files: &[SdSourceFile],
) -> Result<ScannedZ004, BizError> {
    let targets = z004_targets(conn, files)?;
    let planned = planned_settlements(&targets);
    let mut scanned = ScannedZ004::default();
    let mut unresolved = BTreeMap::new();
    for target in &targets {
        let hash = file_hash(&target.file.bytes);
        scanned.target_hashes.insert(hash.clone());
        // 確定の前の 32 の preview が必ず拒む file（精算日・識別メタ・行数。37 §37.9 手順 10a）は行を持たず、
        // 回答を求めない。対象には残し、一括の結果で拒否の文を名指す
        let (Some(parsed), Some(settlement)) = (&target.parsed, &target.checked) else {
            continue;
        };
        let rows = lookup_rows(conn, &parsed.parsed_rows)?;
        let window = offset_window(
            conn,
            settlement.settlement_no,
            &settlement.settlement_date,
            &planned,
        )?;
        let classes = classify_rows(conn, &rows, &window, None)?;
        let file_rows = unresolved_rows(&rows, &classes);
        #[cfg(test)]
        scanned.classes_by_hash.insert(hash.clone(), classes);
        if !file_rows.is_empty() {
            unresolved.insert(
                (
                    settlement.settlement_no,
                    target.file.sd_relative_path.clone(),
                ),
                SdUnresolvedFile {
                    file_hash: hash.clone(),
                    sd_relative_path: target.file.sd_relative_path.clone(),
                    settlement_date: parsed.settlement_date.clone(),
                    rows: file_rows,
                },
            );
        }
        scanned.rows_by_hash.insert(hash, rows);
    }
    scanned.unresolved = unresolved.into_values().collect();
    Ok(scanned)
}

/// 手順 1 (b) の 1 項目。file が None は scan で読めなかった Z004
struct Z004Item<'a> {
    source: RegisterSdBulkSource,
    file: Option<&'a SdSourceFile>,
}

/// 一括の対象の Z004（37 §37.10 手順 1 (b)、TD-922・924・925、D-172）と、並べる鍵の精算回数。
/// `checked` は DB に依らない検査（`check_parsed_file`）を通った精算（通らなければ None）
pub(super) struct Z004Target<'a> {
    file: &'a SdSourceFile,
    parsed: Option<z004_parser::ParseResult>,
    checked: Option<CachedSettlement>,
    settlement_date: Option<String>,
    settlement_no: Option<i64>,
}

/// `files` のうち一括の対象の file。scan の数・一括の項目・処理の後の数がこの 1 つの関数を通る。
/// 次のどれかに当たる file は対象にしない: (a) 同じ hash の取込みが状態に依らずある（取り消した分も。入れ直しは Z004 タブ）、
/// (b) 精算日が暦の検査を通り、最初の商品の登録日以前（登録日の精算も飛ばす）、(c) 商品が 0 件で、精算日が暦の検査を通る。
/// parse_z004 の Err と暦に無い精算日の file は境と比べず対象にし、32 の拒否の文で名指しする（R1）
fn z004_targets<'a>(
    conn: &DbConnection,
    files: &'a [SdSourceFile],
) -> Result<Vec<Z004Target<'a>>, BizError> {
    let first_product_date = product_repo::find_first_product_created_date(conn)?
        .and_then(|date| NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok());
    let mut targets = Vec::new();
    for file in files {
        let file_hash = format!("{:x}", Sha256::digest(&file.bytes));
        if sales_repo::exists_csv_import_by_file_hash(conn, &file_hash)? {
            continue;
        }
        let parsed = z004_parser::parse_z004(&file.bytes).ok();
        if let Some(parsed) = &parsed {
            // 32 §15.3 手順 2a と同じ暦の検査を通った精算日だけを境と比べる
            if let Ok(date) = NaiveDate::parse_from_str(&parsed.settlement_date, "%Y-%m-%d") {
                if first_product_date.is_none_or(|first| date <= first) {
                    continue;
                }
            }
        }
        let settlement_no = parsed
            .as_ref()
            .and_then(|parsed| parsed.settlement_metadata.as_ref())
            .and_then(|metadata| metadata.settlement_no.as_deref())
            .and_then(parse_settlement_no);
        targets.push(Z004Target {
            file,
            checked: parsed
                .as_ref()
                .and_then(|parsed| check_parsed_file(parsed).ok()),
            settlement_date: parsed.as_ref().map(|parsed| parsed.settlement_date.clone()),
            parsed,
            settlement_no,
        });
    }
    Ok(targets)
}

/// scan と一括の結果の `z004_new_count`
pub(super) fn count_z004_targets(
    conn: &DbConnection,
    files: &[SdSourceFile],
) -> Result<i64, BizError> {
    Ok(z004_targets(conn, files)?.len() as i64)
}

/// 手順 1 (b): 読めなかった file を先頭、続けて精算回数の昇順（読めない鍵の file はその前）。
/// 鍵が等しければ `XZ` を先にし、最後に相対 path の辞書順（z004_files は SD の列挙の順なので順を決める）
fn ordered_z004s<'a>(
    conn: &DbConnection,
    snapshot: &'a DailyReportSdScanSnapshot,
) -> Result<Vec<Z004Item<'a>>, BizError> {
    let unreadable = snapshot.z004_unreadable_files.iter().map(|path| {
        (
            (false, None, !in_sales(path), path.clone()),
            Z004Item {
                source: RegisterSdBulkSource::Z004 {
                    sd_relative_path: path.clone(),
                    settlement_date: None,
                },
                file: None,
            },
        )
    });
    let readable = z004_targets(conn, &snapshot.z004_files)?
        .into_iter()
        .map(|target| {
            let path = &target.file.sd_relative_path;
            (
                (true, target.settlement_no, !in_sales(path), path.clone()),
                Z004Item {
                    source: RegisterSdBulkSource::Z004 {
                        sd_relative_path: path.clone(),
                        settlement_date: target.settlement_date,
                    },
                    file: Some(target.file),
                },
            )
        });
    let mut items: Vec<_> = unreadable.chain(readable).collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(items.into_iter().map(|(_, item)| item).collect())
}

/// 手順 3: 32 の preview → IO-10 の写し → 32 の確定。業務の拒否は Skipped で続け、DB と確定の段の失敗は Failed で止める。
/// 確定には読取りの時の行と候補（`scanned_rows`）と、この file の回答を渡す（確定の TX が今の候補と比べる）
fn import_z004(
    conn: &mut DbConnection,
    file: &SdSourceFile,
    scanned_rows: Option<&Vec<MatchedRow>>,
    answers: Vec<RowAnswer>,
    app_data_dir: &Path,
    today: &str,
) -> RegisterSdBulkOutcome {
    let parsed = match csv_import_service::parse_and_validate(
        conn,
        CsvParseAndValidateRequest {
            file_bytes: file.bytes.clone(),
            filename: last_element(&file.sd_relative_path).to_string(),
            today: today.to_string(),
        },
    ) {
        Ok(parsed) => parsed,
        Err(BizError::ImportError(message) | BizError::SettlementConflict { message, .. }) => {
            return RegisterSdBulkOutcome::Skipped { message }
        }
        Err(error) => return RegisterSdBulkOutcome::Failed(error),
    };
    // BIZ-08-D5 の引継ぎ: 確定の前に写しを書き、書けなければ DB を変えずに止める
    if let Err(error) =
        pos_source_copy::save_pos_source_copy(app_data_dir, &file.sd_relative_path, &file.bytes)
    {
        tracing::warn!(kind = ?error.kind(), error = %error, "Z004 の写しを保存できませんでした");
        return RegisterSdBulkOutcome::Failed(BizError::SourceCopyFailed(error.kind()));
    }
    let Some(scanned_rows) = scanned_rows else {
        return RegisterSdBulkOutcome::Failed(BizError::PreviewChanged {
            cause: "SD を読んだ時の行がありません。",
            fix: "もう一度 SD を読んでください",
        });
    };
    let request = CommitRequest {
        cached_data: CachedPreview {
            created_at: Instant::now(),
            matched_rows: scanned_rows.clone(),
            error_rows: parsed.error_rows,
            preview_data: parsed.preview_data,
            settlement: parsed.settlement,
        },
        answers,
        today: today.to_string(),
    };
    match csv_import_service::commit_csv_import(conn, request) {
        Ok(result) => RegisterSdBulkOutcome::ImportedZ004(result),
        Err(error) => RegisterSdBulkOutcome::Failed(error),
    }
}

/// 相対 path の最初の要素が売上の folder か（IO-09 は大文字小文字を区別せずに受ける。小文字の `xz` も XZ）
fn in_sales(relative_path: &str) -> bool {
    relative_path
        .split('\\')
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case("XZ"))
}

/// 手順 1 (a): 中身の (report_date, 精算回数) の昇順。parse の失敗した束は先頭。
/// 鍵が等しければ `XZ` の束を先にし、最後に candidate_key の辞書順（files_by_candidate は HashMap なので順を決める）
fn ordered_bundles(
    snapshot: &DailyReportSdScanSnapshot,
) -> Vec<(&String, &Vec<DailyReportInputFile>, Option<String>)> {
    let mut bundles: Vec<_> = snapshot
        .files_by_candidate
        .iter()
        .map(|(key, files)| {
            let parsed = daily_report_parser::parse_daily_report_bundle(
                files
                    .iter()
                    .map(|file| DailyReportSourceFile {
                        filename: file.filename.clone(),
                        bytes: file.bytes.clone(),
                    })
                    .collect(),
            );
            let report_date = parsed.report_date;
            let content_key = match (
                parsed.parse_errors.is_empty(),
                &report_date,
                parsed.settlement_no,
            ) {
                (true, Some(date), Some(no)) => Some((date.clone(), no)),
                _ => None,
            };
            let in_sales = files
                .first()
                .and_then(|file| file.sd_relative_path.as_deref())
                .is_some_and(in_sales);
            (
                (content_key, !in_sales, key.clone()),
                (key, files, report_date),
            )
        })
        .collect();
    bundles.sort_by(|a, b| a.0.cmp(&b.0));
    bundles.into_iter().map(|(_, bundle)| bundle).collect()
}

/// 手順 2: §37.3 → §37.4。業務の拒否は Skipped で続け、確定の段の失敗は Failed で止める
fn import_bundle(
    conn: &mut DbConnection,
    files: Vec<DailyReportInputFile>,
    app_data_dir: &Path,
) -> RegisterSdBulkOutcome {
    let parsed = match parse_and_validate_daily_report(conn, files) {
        Ok(parsed) => parsed,
        Err(
            BizError::ImportError(message)
            | BizError::IdempotencyConflict(message)
            | BizError::ValidationFailed(message),
        ) => return RegisterSdBulkOutcome::Skipped { message },
        Err(error) => return RegisterSdBulkOutcome::Failed(error),
    };
    match parsed.preview_data.duplicate_check.status {
        DailyReportDuplicateStatus::AlreadyImported => RegisterSdBulkOutcome::Skipped {
            message: ALREADY_IMPORTED_MESSAGE.to_string(),
        },
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired => {
            RegisterSdBulkOutcome::NeedsIndividualConfirmation
        }
        DailyReportDuplicateStatus::NoDuplicate => {
            match commit_daily_report_import(conn, parsed.cached_preview, false, app_data_dir) {
                Ok(result) => RegisterSdBulkOutcome::ImportedDailyReport(result),
                Err(error) => RegisterSdBulkOutcome::Failed(error),
            }
        }
    }
}
