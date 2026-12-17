//! BIZ-08-D3: レジの SD から読む日報の候補（37 §37.9 手順 1〜10）。
//! 手順 2a で、自動で見つけた SD の取り込んだ精算の Z を `XZ_BKUP` へ移す（BIZ-08-D11、§37.12）。
//! 手順 9 の後に EJ を読んで数え（37 §37.10 の「§37.9 に足すもの」(A)）、手順 10 で窓の中の Z004 を読んで数える（同 (B)）

use crate::biz::daily_report_import_service::bulk::scan_z004;
use crate::biz::daily_report_import_service::parse::{
    build_bundle_hash, log_parse_diagnostics, number_column_message,
};
use crate::biz::daily_report_import_service::tidy::tidy_register_sd_imported;
use crate::biz::daily_report_import_service::{
    plan_ej_records, DailyReportInputFile, DailyReportSdCandidate, DailyReportSdCandidateStatus,
    DailyReportSdScan, DailyReportSdScanResult, DailyReportSdScanSnapshot, DailyReportSdSelection,
    EjSourceFile, RegisterSdEjSummary, RegisterSdTidyFailure, SdSourceFile,
};
use crate::biz::BizError;
use crate::constants;
use crate::db::sales_repo;
use crate::db::DbConnection;
use crate::io::daily_report_parser::{self, DailyReportSourceFile};
use crate::io::register_sd::{
    self, RegisterSdArea, RegisterSdEntry, RegisterSdEntryKind, RegisterSdError, RegisterSdRoot,
    RegisterSdShape,
};
use chrono::NaiveDate;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Instant;

const WINDOW_DAYS: i64 = 30;
const NO_SD_MESSAGE: &str =
    "SD が見つかりません。レジの SD をこの PC に差してから、もう一度読んでください。";
const MANY_SD_MESSAGE: &str = "SD が 2 枚以上見つかりました。売上を読む SD だけを差してください。";
const NOT_REGISTER_SD_MESSAGE: &str = "選んだ場所はレジの SD ではありません。SD の中の CASIO の folder か、SD そのものを選んでください。";
const MISSING_SALES_AREA_MESSAGE: &str =
    "SD に売上の folder（XZ）がありません。レジの SD か確かめてください。";
const READ_FAILED_MESSAGE: &str =
    "SD を読めませんでした。SD を差し直して、もう一度読んでください。";
const LINK_OUTSIDE_MESSAGE: &str = "SD の中に、SD の外の場所を指す folder かファイル（リンク）があるため、読みませんでした。レジの SD そのものを差して読むか、リンクの無い SD の写しを選んでください。";

/// 37 §37.9 `scan_register_sd_daily_reports`。DB へは書かない。
/// `app_data_dir` は写しの置き場所（BIZ-08-D11 の片付け。CMD-12 が得られなければ None）
pub fn scan_register_sd_daily_reports(
    conn: &DbConnection,
    selection: DailyReportSdSelection,
    today: NaiveDate,
    app_data_dir: Option<&Path>,
) -> Result<DailyReportSdScanResult, BizError> {
    scan_with_roots(
        conn,
        selection,
        today,
        app_data_dir,
        register_sd::find_register_sd_roots,
    )
}

/// 候補の組（scan の中だけの内部の型）
struct Group {
    area: RegisterSdArea,
    path_date: NaiveDate,
    /// Z001・Z002・Z005 の順
    files: [Option<RegisterSdEntry>; 3],
}

struct Candidate {
    area: RegisterSdArea,
    sort_path: String,
    settlement_no: Option<i64>,
    path_date: NaiveDate,
    wire: DailyReportSdCandidate,
    files: Vec<DailyReportInputFile>,
}

pub(super) fn scan_with_roots(
    conn: &DbConnection,
    selection: DailyReportSdSelection,
    today: NaiveDate,
    app_data_dir: Option<&Path>,
    find_roots: impl FnOnce() -> Result<Vec<RegisterSdRoot>, RegisterSdError>,
) -> Result<DailyReportSdScanResult, BizError> {
    let auto = selection == DailyReportSdSelection::Auto;
    // 手順 1: root を決める（推測で選ばない）
    let root = match selection {
        DailyReportSdSelection::Auto => {
            let mut roots = find_roots().map_err(sd_error)?;
            match roots.len() {
                0 => return Err(BizError::ImportError(NO_SD_MESSAGE.to_string())),
                1 => roots.remove(0),
                _ => return Err(BizError::ImportError(MANY_SD_MESSAGE.to_string())),
            }
        }
        DailyReportSdSelection::Selected(path) => {
            register_sd::resolve_register_sd_root(&path).map_err(sd_error)?
        }
    };

    // 手順 2: 窓の始まり
    let default_from = today - chrono::Duration::days(WINDOW_DAYS);
    let from = match sales_repo::latest_completed_daily_report_date(conn)? {
        Some(latest) => match NaiveDate::parse_from_str(&latest, "%Y-%m-%d") {
            Ok(latest) => latest.min(default_from),
            Err(error) => {
                tracing::warn!(error = %error, latest, "取込み済みの対象日を読めないので窓を既定にします");
                default_from
            }
        },
        None => default_from,
    };

    // 手順 2a（BIZ-08-D11）: 自動で見つけた SD だけ、候補を作る前に取り込んだ精算の Z を片付ける。
    // 失敗しても読取りは続ける（片付けは取込みに要らない）
    let tidy_failure = match (auto, app_data_dir) {
        (false, _) => None,
        (true, Some(app_data_dir)) => tidy_register_sd_imported(conn, &root, from, app_data_dir),
        (true, None) => {
            tracing::warn!("写しの置き場所が無いので、SD の片付けをしませんでした");
            Some(RegisterSdTidyFailure::Other)
        }
    };

    // 手順 3: 列挙（途中の失敗は全体の失敗）
    let listing = register_sd::list_register_sd_entries(&root, from).map_err(sd_error)?;
    let skipped_unknown: Vec<&str> = listing
        .entries
        .iter()
        .filter(|entry| entry.kind == RegisterSdEntryKind::Unknown)
        .map(|entry| entry.relative_path.as_str())
        .collect();
    let skipped_unknown_count = skipped_unknown.len() as i64;
    // 画面は数だけを出すので、どの file を読まなかったかは診断ログで追う（相対 path だけ。中身は読まない）
    if !skipped_unknown.is_empty() {
        tracing::info!(
            skipped_unknown = ?skipped_unknown,
            "名前の規則に合わない file を読みませんでした"
        );
    }

    // EJ は組にせず、手順 9 の後に読む（`XZ` 直下は窓に依らず、`XZ_BKUP` は窓の中。IO-09 の列挙のまま）
    let ej_paths: Vec<String> = listing
        .entries
        .iter()
        .filter(|entry| matches!(entry.kind, RegisterSdEntryKind::Ej { .. }))
        .map(|entry| entry.relative_path.clone())
        .collect();

    // 手順 10 で読む Z004（窓の中の `XZ` と `XZ_BKUP`。IO-09 の列挙のまま）。
    // 手順 6 と同じまとめ方のため、`XZ` を先に、同じ area は相対 path の辞書順に並べておく
    let mut z004_paths: Vec<(u8, String)> = listing
        .entries
        .iter()
        .filter(|entry| matches!(entry.kind, RegisterSdEntryKind::Z { series: 4, .. }))
        .map(|entry| (area_rank(entry.area), entry.relative_path.clone()))
        .collect();
    z004_paths.sort();

    // 手順 4: (area、folder、日、接尾字、連番) が同じ Z001 / Z002 / Z005 を組にする
    let mut groups: BTreeMap<(String, u8, char, Option<u16>), Group> = BTreeMap::new();
    for entry in listing.entries {
        let RegisterSdEntryKind::Z {
            series,
            day,
            suffix,
            backup_seq,
        } = entry.kind
        else {
            continue;
        };
        let Some(slot) = [1, 2, 5].iter().position(|wanted| *wanted == series) else {
            continue;
        };
        let (Some(path_date), Some((folder, _))) =
            (entry.date, entry.relative_path.rsplit_once('\\'))
        else {
            continue;
        };
        let group = groups
            .entry((folder.to_string(), day, suffix, backup_seq))
            .or_insert_with(|| Group {
                area: entry.area,
                path_date,
                files: [None, None, None],
            });
        group.files[slot] = Some(entry);
    }

    // 手順 5〜7
    let mut by_key: HashMap<String, Candidate> = HashMap::new();
    for group in groups.into_values() {
        let candidate = read_group(conn, &root, group)?;
        let key = candidate.wire.candidate_key.clone();
        match by_key.get(&key) {
            // 手順 6: 同じ bytes は 1 つに。XZ を優先し、同じ area なら Z001 の相対 path の辞書順で最初
            Some(kept)
                if (kept.area_rank(), &kept.sort_path)
                    <= (candidate.area_rank(), &candidate.sort_path) => {}
            _ => {
                by_key.insert(key, candidate);
            }
        }
    }

    // 手順 8: path_date の新しい順、同じ日は精算回数の大きい順（読めない束は後ろ、その中は相対 path の順）
    let mut candidates: Vec<Candidate> = by_key.into_values().collect();
    candidates.sort_by(|a, b| {
        (
            Reverse(a.path_date),
            a.settlement_no.is_none(),
            Reverse(a.settlement_no),
            &a.sort_path,
        )
            .cmp(&(
                Reverse(b.path_date),
                b.settlement_no.is_none(),
                Reverse(b.settlement_no),
                &b.sort_path,
            ))
    });

    // 手順 9: NotImported の束だけを snapshot に持つ
    let mut files_by_candidate = HashMap::new();
    let mut wire = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        if candidate.wire.status == DailyReportSdCandidateStatus::NotImported {
            files_by_candidate.insert(candidate.wire.candidate_key.clone(), candidate.files);
        }
        wire.push(candidate.wire);
    }

    // (A): EJ を手順 5 と同じ上限で読む。bytes を得られなかった file は名前だけ。形の検査は §37.11 手順 1 だけで行う
    let mut ej_files = Vec::new();
    let mut ej_unreadable_files = Vec::new();
    for relative_path in ej_paths {
        match register_sd::read_register_sd_file(
            &root,
            &relative_path,
            constants::CSV_IMPORT_FILE_SIZE_LIMIT as u64,
        ) {
            Ok(read) => ej_files.push(SdSourceFile {
                sd_relative_path: relative_path,
                bytes: read.bytes,
            }),
            Err(RegisterSdError::TooLarge { .. } | RegisterSdError::Io { .. }) => {
                tracing::warn!(relative_path, "EJ のファイルを SD から読めませんでした");
                ej_unreadable_files.push(last_element(&relative_path).to_string());
            }
            Err(error) => return Err(sd_error(error)),
        }
    }
    let ej = if ej_files.is_empty() && ej_unreadable_files.is_empty() {
        None
    } else {
        let sources: Vec<EjSourceFile> = ej_files
            .iter()
            .map(|file| EjSourceFile {
                filename: last_element(&file.sd_relative_path).to_string(),
                sd_relative_path: Some(file.sd_relative_path.clone()),
                bytes: file.bytes.clone(),
            })
            .collect();
        let plan = plan_ej_records(conn, &sources)?;
        Some(RegisterSdEjSummary {
            new_count: plan.new_records.len() as i64,
            held_count: plan.held_count,
            conflict_count: plan.conflict_count,
            unreadable_file_count: (ej_unreadable_files.len() + plan.unreadable_files.len()) as i64,
        })
    };

    // 手順 10: 窓の中の Z004 を読む。読めない・形の外れた file は相対 path を z004_unreadable_files に入れて続け、
    // 同じ bytes は手順 6 と同じ規則（`XZ` を優先、同じ area は相対 path の辞書順で最初）で 1 つにまとめる。
    // 中身の解釈は PLU の占有の照合（BIZ-04、33 §16.3）と一括取込み（§37.10 手順 1 (b)）
    let mut z004_files: Vec<SdSourceFile> = Vec::new();
    let mut z004_unreadable_files = Vec::new();
    for (_, relative_path) in z004_paths {
        match register_sd::read_register_sd_file(
            &root,
            &relative_path,
            constants::CSV_IMPORT_FILE_SIZE_LIMIT as u64,
        ) {
            Ok(read) if shape_ok(read.shape) => {
                if !z004_files.iter().any(|kept| kept.bytes == read.bytes) {
                    z004_files.push(SdSourceFile {
                        sd_relative_path: relative_path,
                        bytes: read.bytes,
                    });
                }
            }
            Ok(_) | Err(RegisterSdError::TooLarge { .. } | RegisterSdError::Io { .. }) => {
                tracing::warn!(relative_path, "Z004 のファイルを SD から読めませんでした");
                z004_unreadable_files.push(relative_path);
            }
            Err(error) => return Err(sd_error(error)),
        }
    }
    // 一括の対象の数・選ぶ行・確定で比べる候補を、行を分ける関数を 1 回呼んだ同じ結果から作る（TD-1247 (1)）
    let scanned = scan_z004(conn, &z004_files)?;
    let z004_new_count = scanned.target_hashes.len() as i64;
    let z004_unreadable_count = z004_unreadable_files.len() as i64;

    Ok(DailyReportSdScanResult {
        scan: DailyReportSdScan {
            volume_label: root.volume_label,
            scanned_from: from.format("%Y-%m-%d").to_string(),
            candidates: wire,
            skipped_unknown_count,
            tidy_failure,
            ej,
            z004_new_count,
            z004_unreadable_count,
            z004_unresolved: scanned.unresolved.clone(),
        },
        snapshot: DailyReportSdScanSnapshot {
            created_at: Instant::now(),
            files_by_candidate,
            ej_files,
            ej_unreadable_files,
            z004_files,
            z004_unreadable_files,
            z004_target_hashes: scanned.target_hashes,
            z004_rows_by_hash: scanned.rows_by_hash,
            z004_unresolved: scanned.unresolved,
            committed_z004_hashes: Default::default(),
        },
    })
}

impl Candidate {
    fn area_rank(&self) -> u8 {
        area_rank(self.area)
    }
}

/// 手順 6: `XZ`（レジが書いた原本の置き場所）を先にする
fn area_rank(area: RegisterSdArea) -> u8 {
    match area {
        RegisterSdArea::Sales => 0,
        RegisterSdArea::Backup => 1,
    }
}

/// 手順 5・7: 組を読み、状態を決める
fn read_group(
    conn: &DbConnection,
    root: &RegisterSdRoot,
    group: Group,
) -> Result<Candidate, BizError> {
    let present: Vec<&RegisterSdEntry> = group.files.iter().flatten().collect();
    let sort_path = present
        .first()
        .map(|entry| entry.relative_path.clone())
        .unwrap_or_default();
    let source_filenames: Vec<String> = present.iter().map(|entry| file_name(entry)).collect();
    let fallback = |status| Candidate {
        area: group.area,
        sort_path: sort_path.clone(),
        settlement_no: None,
        path_date: group.path_date,
        wire: DailyReportSdCandidate {
            candidate_key: format!("sd:{sort_path}"),
            path_date: group.path_date.format("%Y-%m-%d").to_string(),
            report_date: None,
            source_filenames: source_filenames.clone(),
            settlement_no: None,
            status,
            unreadable_reason: None,
        },
        files: Vec::new(),
    };
    if present.len() != 3 {
        return Ok(fallback(DailyReportSdCandidateStatus::Incomplete));
    }

    let mut files = Vec::with_capacity(3);
    for entry in &present {
        let read = match register_sd::read_register_sd_file(
            root,
            &entry.relative_path,
            constants::CSV_IMPORT_FILE_SIZE_LIMIT as u64,
        ) {
            Ok(read) => read,
            Err(RegisterSdError::TooLarge { .. }) => {
                return Ok(fallback(DailyReportSdCandidateStatus::Unreadable))
            }
            Err(error) => return Err(sd_error(error)),
        };
        // IO-09-D4: 形が外れた file は推測で読まない
        if !shape_ok(read.shape) {
            return Ok(fallback(DailyReportSdCandidateStatus::Unreadable));
        }
        files.push(DailyReportInputFile {
            filename: file_name(entry),
            bytes: read.bytes,
            sd_relative_path: Some(entry.relative_path.clone()),
            source_path: None,
        });
    }
    let parsed = daily_report_parser::parse_daily_report_bundle(
        files
            .iter()
            .map(|file| DailyReportSourceFile {
                filename: file.filename.clone(),
                bytes: file.bytes.clone(),
            })
            .collect(),
    );
    if !parsed.parse_errors.is_empty() {
        log_parse_diagnostics(&parsed.parse_errors);
        // §37.9 手順 5: 数の列の誤りだけ帳票・列を名指す。別の精算の混在の束には付けない
        let mut candidate = fallback(DailyReportSdCandidateStatus::Unreadable);
        if !parsed
            .parse_errors
            .iter()
            .any(|error| error.error_type == "settlement_mismatch")
        {
            candidate.wire.unreadable_reason = number_column_message(&parsed.parse_errors);
        }
        return Ok(candidate);
    }
    let bundle_hash = build_bundle_hash(&parsed.source_files);

    // 手順 7
    let status =
        if sales_repo::find_blocking_daily_report_by_bundle_hash(conn, &bundle_hash)?.is_some() {
            DailyReportSdCandidateStatus::Imported
        } else {
            match (parsed.settlement_no, &parsed.report_date) {
                (Some(settlement_no), Some(report_date))
                    if sales_repo::find_same_settlement_daily_report_import(
                        conn,
                        report_date,
                        settlement_no,
                        &bundle_hash,
                    )?
                    .is_some() =>
                {
                    DailyReportSdCandidateStatus::SameSettlementImported
                }
                (Some(_), Some(_)) => DailyReportSdCandidateStatus::NotImported,
                // BIZ-08-D6: 精算回数の無い束は取り込めない
                _ => DailyReportSdCandidateStatus::Unreadable,
            }
        };
    // 並べ替えの値と wire の値は同じ出所（TD-592）
    let settlement_no = parsed.settlement_no;
    Ok(Candidate {
        area: group.area,
        sort_path,
        settlement_no,
        path_date: group.path_date,
        wire: DailyReportSdCandidate {
            candidate_key: bundle_hash,
            path_date: group.path_date.format("%Y-%m-%d").to_string(),
            report_date: parsed.report_date,
            source_filenames,
            settlement_no,
            status,
            unreadable_reason: None,
        },
        files,
    })
}

/// IO-09-D4 の形の検査（CP932 strict・BOM 無し・CRLF だけ・最終改行あり）。手順 5 と手順 10 が使う
fn shape_ok(shape: RegisterSdShape) -> bool {
    shape.cp932_strict && !shape.has_bom && shape.crlf_only && shape.ends_with_crlf
}

fn file_name(entry: &RegisterSdEntry) -> String {
    last_element(&entry.relative_path).to_string()
}

/// 相対 path（区切りは `\`）の最後の要素
pub(super) fn last_element(relative_path: &str) -> &str {
    relative_path.rsplit('\\').next().unwrap_or(relative_path)
}

/// 37 §37.9 手順 1・3: IO-09 の失敗を固定の文にする（raw の path を文に入れない）
fn sd_error(error: RegisterSdError) -> BizError {
    tracing::warn!(error = ?error, "レジの SD を読めませんでした");
    let message = match error {
        RegisterSdError::NotRegisterSd => NOT_REGISTER_SD_MESSAGE,
        RegisterSdError::MissingSalesArea => MISSING_SALES_AREA_MESSAGE,
        RegisterSdError::InvalidPath => LINK_OUTSIDE_MESSAGE,
        RegisterSdError::TooLarge { .. } | RegisterSdError::Io { .. } => READ_FAILED_MESSAGE,
    };
    BizError::ImportError(message.to_string())
}
