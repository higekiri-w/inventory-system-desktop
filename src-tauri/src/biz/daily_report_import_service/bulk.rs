//! BIZ-08-D7: SD の締めの一括取込み（37 §37.10 手順 1〜6）。順は日報 → Z004 → EJ

use crate::biz::csv_import_service::{
    self, CachedPreview, CommitRequest, CsvParseAndValidateRequest,
};
use crate::biz::daily_report_import_service::ej::import_ej_records_after_scan;
use crate::biz::daily_report_import_service::scan::last_element;
use crate::biz::daily_report_import_service::{
    commit_daily_report_import, parse_and_validate_daily_report, DailyReportDuplicateStatus,
    DailyReportInputFile, DailyReportSdScanSnapshot, EjSourceFile, RegisterSdBulkItem,
    RegisterSdBulkOutcome, RegisterSdBulkResult, RegisterSdBulkSource, SdSourceFile,
};
use crate::biz::plu_export_service::parse_settlement_no;
use crate::biz::BizError;
use crate::db::{product_repo, sales_repo, DbConnection};
use crate::io::daily_report_parser::{self, DailyReportSourceFile};
use crate::io::{pos_source_copy, z004_parser};
use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Instant;

const ALREADY_IMPORTED_MESSAGE: &str = "取込み済みです";
/// 37 §37.10 手順 3: scan で bytes を得られなかった・形の外れた Z004（EJ の読めない file と同じ直し方。TD-310）
const UNREADABLE_Z004_MESSAGE: &str = "読めないファイルでした。SD を差し直してもう一度読むか、「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください";

/// 37 §37.10 `commit_register_sd_bulk_import`。項目の失敗は `Ok` の中の outcome で返す。
/// `today` は CMD が渡す PC の今日（32 の preview と確定の知らせ）
pub fn commit_register_sd_bulk_import(
    conn: &mut DbConnection,
    snapshot: &DailyReportSdScanSnapshot,
    app_data_dir: &Path,
    today: NaiveDate,
) -> Result<RegisterSdBulkResult, BizError> {
    let mut items = Vec::new();
    let mut stopped = false;
    // 手順 1 (b) の一括の対象は、何も確定する前に今の DB で決める（scan の後に入った取込みも拾う）。
    // 日報の確定は csv_imports と products を変えないので、日報の後に決めても同じ
    let z004_items = ordered_z004s(conn, snapshot)?;
    let today = today.format("%Y-%m-%d").to_string();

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
            (false, Some(file)) => import_z004(conn, file, app_data_dir, &today),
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
    Ok(RegisterSdBulkResult {
        items,
        z004_new_count,
    })
}

/// 手順 1 (b) の 1 項目。file が None は scan で読めなかった Z004
struct Z004Item<'a> {
    source: RegisterSdBulkSource,
    file: Option<&'a SdSourceFile>,
}

/// 一括の対象の Z004（37 §37.10 手順 1 (b)、TD-922・924・925、D-172）と、並べる鍵の精算回数
struct Z004Target<'a> {
    file: &'a SdSourceFile,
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
            settlement_date: parsed.map(|parsed| parsed.settlement_date),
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

/// 手順 3: 32 の preview → IO-10 の写し → 32 の確定。業務の拒否は Skipped で続け、DB と確定の段の失敗は Failed で止める
fn import_z004(
    conn: &mut DbConnection,
    file: &SdSourceFile,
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
        Err(
            BizError::ImportError(message)
            | BizError::ValidationFailed(message)
            | BizError::IdempotencyConflict(message)
            | BizError::SettlementConflict { message, .. },
        ) => return RegisterSdBulkOutcome::Skipped { message },
        Err(error) => return RegisterSdBulkOutcome::Failed(error),
    };
    // BIZ-08-D5 の引継ぎ: 確定の前に写しを書き、書けなければ DB を変えずに止める
    if let Err(error) =
        pos_source_copy::save_pos_source_copy(app_data_dir, &file.sd_relative_path, &file.bytes)
    {
        tracing::warn!(kind = ?error.kind(), error = %error, "Z004 の写しを保存できませんでした");
        return RegisterSdBulkOutcome::Failed(BizError::SourceCopyFailed(error.kind()));
    }
    let request = CommitRequest {
        cached_data: CachedPreview {
            created_at: Instant::now(),
            matched_rows: parsed.matched_rows,
            error_rows: parsed.error_rows,
            preview_data: parsed.preview_data,
            settlement: parsed.settlement,
        },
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
