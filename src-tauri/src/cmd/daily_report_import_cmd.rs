//! CMD-12: 日報取込みコマンド群
//!
//! CMD層は薄いラッパー。token/cache管理とBizError→CmdError変換のみを持つ。

use crate::biz::csv_import_service::ImportResult;
use crate::biz::daily_report_import_service::{
    self, CachedDailyReportPreview, DailyReportImportResult, DailyReportImportRow,
    DailyReportInputFile, DailyReportPreviewData, DailyReportRollbackResult, DailyReportSdScan,
    DailyReportSdScanSnapshot, DailyReportSdSelection, EjImportResult, EjRecordDay, EjSourceFile,
    FileAnswers, ListDailyReportImportsQuery, RegisterSdBulkOutcome, RegisterSdBulkSource,
    RetryKind,
};
use crate::biz::plu_export_service::{self, PluRegisterSnapshotRefresh};
use crate::biz::{BizError, EjRecordDetail, EjRecordRef, PaginatedResult};
use crate::cmd::{AppState, CmdError, CmdErrorKind};
use crate::constants;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{Manager, State};

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct DailyReportSourceFileRequest {
    pub filename: String,
    pub file_bytes: Vec<u8>,
    /// native dialog で選んだ file の path（UI-07-D16、§45.3）。省略と空文字は None
    #[serde(default)]
    pub source_path: Option<String>,
}

/// §45.6a の応答
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterSdScanResponse {
    pub scan: DailyReportSdScan,
    pub scan_token: String,
    /// §45.6a 手順 2a: PLU の占有の照合の結果（照合した・既に照合済みは照合した締めつき。照合の失敗は `unchanged`）
    pub plu_snapshot: PluRegisterSnapshotRefresh,
}

const SCAN_EXPIRED_MESSAGE: &str =
    "SD を読んでから時間がたちました。もう一度 SD を読んでください。";

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct DailyReportPreviewResponse {
    pub preview_data: DailyReportPreviewData,
    pub preview_token: String,
}

#[tauri::command]
#[specta::specta]
pub fn parse_and_validate_daily_report(
    state: State<AppState>,
    files: Vec<DailyReportSourceFileRequest>,
) -> Result<DailyReportPreviewResponse, CmdError> {
    validate_daily_report_files(&files)?;
    let source_files = files
        .into_iter()
        .map(|file| DailyReportInputFile {
            filename: file.filename,
            bytes: file.file_bytes,
            sd_relative_path: None,
            source_path: file
                .source_path
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
        })
        .collect();
    preview_and_cache(&state, source_files)
}

/// §45.3 手順 3〜6（§45.6b 手順 4 も同じ）: BIZ-08 の preview を作り、token で cache に置く
fn preview_and_cache(
    state: &AppState,
    files: Vec<DailyReportInputFile>,
) -> Result<DailyReportPreviewResponse, CmdError> {
    let result = {
        let conn = state
            .db
            .lock()
            .map_err(|error| CmdError::internal("DB接続エラー", error))?;
        daily_report_import_service::parse_and_validate_daily_report(&conn, files)
            .map_err(CmdError::from)?
    };

    let preview_token = uuid::Uuid::new_v4().to_string();
    let response = DailyReportPreviewResponse {
        preview_data: result.preview_data,
        preview_token: preview_token.clone(),
    };

    let mut cache = state
        .daily_report_preview_cache
        .lock()
        .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
    evict_oldest_daily_report_preview(&mut cache);
    cache.insert(preview_token, result.cached_preview);

    Ok(response)
}

/// §45.6a（CMD-12-D1）: レジの SD を BIZ-08 §37.9 で読み、候補と scan_token を返す
#[tauri::command]
#[specta::specta]
pub fn scan_register_sd(
    state: State<AppState>,
    app: tauri::AppHandle,
    selected_path: Option<String>,
) -> Result<RegisterSdScanResponse, CmdError> {
    // §45.6a: 写しの置き場所（BIZ-08-D11 の片付け）。得られなければ error にせず None を渡し、
    // BIZ が片付けを飛ばして tidy_failure にする（読取りは続く）
    let app_data_dir = match app.path().app_data_dir() {
        Ok(dir) => Some(dir),
        Err(error) => {
            tracing::warn!(error = %error, "アプリデータの保存先を取得できないので、SD の片付けをしません");
            None
        }
    };
    scan_register_sd_with_state(
        &state,
        selected_path,
        chrono::Local::now().date_naive(),
        app_data_dir.as_deref(),
    )
}

fn scan_register_sd_with_state(
    state: &AppState,
    selected_path: Option<String>,
    today: chrono::NaiveDate,
    app_data_dir: Option<&Path>,
) -> Result<RegisterSdScanResponse, CmdError> {
    let selection = match selected_path {
        None => DailyReportSdSelection::Auto,
        Some(path) if path.is_empty() => {
            return Err(CmdError {
                kind: CmdErrorKind::Validation,
                message: "読む場所を選んでください".to_string(),
                field: None,
                error_id: None,
                stocktake_recovery: None,
                related_csv_import_id: None,
                jan_candidates: None,
            })
        }
        Some(path) => DailyReportSdSelection::Selected(PathBuf::from(path)),
    };
    let (result, plu_snapshot) = {
        let mut conn = state
            .db
            .lock()
            .map_err(|error| CmdError::internal("DB接続エラー", error))?;
        let result = daily_report_import_service::scan_register_sd_daily_reports(
            &conn,
            selection,
            today,
            app_data_dir,
        )
        .map_err(CmdError::from)?;
        // 手順 2a: 同じ DB 接続のまま PLU の占有を照合する。失敗は scan の失敗にしない（前回の照合を保つ）。
        // Z004 は一括取込み（§45.6c の (B)）も使うので snapshot に残す
        let z004_bytes: Vec<Vec<u8>> = result
            .snapshot
            .z004_files
            .iter()
            .map(|file| file.bytes.clone())
            .collect();
        let refresh =
            plu_export_service::refresh_plu_register_snapshot_from_sd(&mut conn, &z004_bytes);
        let refresh = refresh.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "レジの占有を照合できませんでした（前回の照合を保ちます）");
            PluRegisterSnapshotRefresh::Unchanged
        });
        (result, refresh)
    };
    let scan_token = uuid::Uuid::new_v4().to_string();
    let mut cache = state
        .register_sd_scan_cache
        .lock()
        .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
    // 同時に持つ scan は最新の 1 つだけ
    cache.clear();
    cache.insert(scan_token.clone(), result.snapshot);
    Ok(RegisterSdScanResponse {
        scan: result.scan,
        scan_token,
        plu_snapshot,
    })
}

/// §45.6b（CMD-12-D1）: scan の snapshot の 1 候補から preview を作る。snapshot は消さない
#[tauri::command]
#[specta::specta]
pub fn parse_and_validate_daily_report_from_sd(
    state: State<AppState>,
    scan_token: String,
    candidate_key: String,
) -> Result<DailyReportPreviewResponse, CmdError> {
    parse_from_sd_with_state(&state, scan_token, candidate_key)
}

fn parse_from_sd_with_state(
    state: &AppState,
    scan_token: String,
    candidate_key: String,
) -> Result<DailyReportPreviewResponse, CmdError> {
    if uuid::Uuid::parse_str(&scan_token).is_err() {
        return Err(CmdError {
            kind: CmdErrorKind::Validation,
            message: "不正なトークンです".to_string(),
            field: None,
            error_id: None,
            stocktake_recovery: None,
            related_csv_import_id: None,
            jan_candidates: None,
        });
    }
    let files = {
        let cache = state
            .register_sd_scan_cache
            .lock()
            .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
        let snapshot = cache
            .get(&scan_token)
            .filter(|snapshot| {
                snapshot.created_at.elapsed().as_secs() <= constants::PREVIEW_CACHE_TTL_SECS
            })
            .ok_or_else(|| CmdError {
                kind: CmdErrorKind::ImportError,
                message: SCAN_EXPIRED_MESSAGE.to_string(),
                field: None,
                error_id: None,
                stocktake_recovery: None,
                related_csv_import_id: None,
                jan_candidates: None,
            })?;
        snapshot
            .files_by_candidate
            .get(&candidate_key)
            .cloned()
            .ok_or_else(|| CmdError {
                kind: CmdErrorKind::Validation,
                message: "この精算は取り込めません".to_string(),
                field: None,
                error_id: None,
                stocktake_recovery: None,
                related_csv_import_id: None,
                jan_candidates: None,
            })?
    };
    preview_and_cache(state, files)
}

// transaction の間に window の close を受けられるよう main thread の外で動かす（45 §45.4 の「実行の thread」）。
// doc comment にしない（specta が doc comment を bindings.ts へ写す）。
#[tauri::command(async)]
#[specta::specta]
pub fn commit_daily_report_import(
    state: State<AppState>,
    app: tauri::AppHandle,
    preview_token: String,
    additional_import_confirmed: bool,
) -> Result<DailyReportImportResult, CmdError> {
    // §45.4 手順 3a: 写しの置き場所（BIZ-08-D5）。失敗しても preview の cache は残る
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))?;
    commit_daily_report_import_with_state(
        &state,
        &app_data_dir,
        preview_token,
        additional_import_confirmed,
    )
}

fn commit_daily_report_import_with_state(
    state: &AppState,
    app_data_dir: &Path,
    preview_token: String,
    additional_import_confirmed: bool,
) -> Result<DailyReportImportResult, CmdError> {
    validate_preview_token(&preview_token)?;
    let cached_preview = {
        let mut cache = state
            .daily_report_preview_cache
            .lock()
            .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
        let Some(cached) = cache.get(&preview_token) else {
            return Err(CmdError {
                kind: CmdErrorKind::ImportError,
                message: "プレビューが見つかりません。再度ファイルを選択してください".to_string(),
                field: None,
                error_id: None,
                stocktake_recovery: None,
                related_csv_import_id: None,
                jan_candidates: None,
            });
        };
        if cached.created_at.elapsed().as_secs() > constants::PREVIEW_CACHE_TTL_SECS {
            cache.remove(&preview_token);
            return Err(CmdError {
                kind: CmdErrorKind::ImportError,
                message: "プレビューの有効期限が切れました（30分）。再度ファイルを選択してください"
                    .to_string(),
                field: None,
                error_id: None,
                stocktake_recovery: None,
                related_csv_import_id: None,
                jan_candidates: None,
            });
        }
        cached.clone()
    };

    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    match daily_report_import_service::commit_daily_report_import(
        &mut conn,
        cached_preview,
        additional_import_confirmed,
        app_data_dir,
    ) {
        Ok(result) => {
            drop(conn);
            let mut cache = state
                .daily_report_preview_cache
                .lock()
                .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
            cache.remove(&preview_token);
            Ok(result)
        }
        Err(err) => {
            // 読み込み直しが要る拒否（同じ日の取込みの変化。37 §37.4 手順 5）だけ token を消す。文の文字列で分けない
            if daily_report_import_service::retry_of(&err) == RetryKind::Reread {
                drop(conn);
                let mut cache = state
                    .daily_report_preview_cache
                    .lock()
                    .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
                cache.remove(&preview_token);
            }
            Err(CmdError::from(err))
        }
    }
}

/// §45.6c の応答（37 §37.10 の内部の型から CMD が変える）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterSdBulkResponse {
    pub items: Vec<RegisterSdBulkItemDto>,
    /// 処理の後の一括の対象の Z004 の残りの数（37 §37.10。UI-07-D17 が表示を合わせる）
    pub z004_new_count: i64,
    /// 止まったときのやり直し方（全体を拒んだ・項目が Failed で止まった）。止まらなければ null
    pub retry: Option<RetryKind>,
    /// この押下で確定した Z004 の file の hash（同じ scan_token の cache にも足した。画面は答える対象から外す）
    pub committed_z004_hashes: Vec<String>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RegisterSdBulkItemDto {
    pub source: RegisterSdBulkSource,
    pub outcome: RegisterSdBulkOutcomeDto,
}

#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(tag = "type")]
pub enum RegisterSdBulkOutcomeDto {
    ImportedDailyReport(DailyReportImportResult),
    ImportedZ004(ImportResult),
    ImportedEj(EjImportResult),
    Skipped {
        message: String,
    },
    NeedsIndividualConfirmation,
    /// BizError に §45.7 の変換を当てた CmdError の kind と message
    Failed {
        kind: CmdErrorKind,
        message: String,
    },
    NotAttempted,
}

/// §45.6c: 手で選んだ EJ（1 file 20MB まで）
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct EjFileRequest {
    pub filename: String,
    pub file_bytes: Vec<u8>,
}

// 写しと TX の間に window の close を受けられるよう main thread の外で動かす（45 §45.4 の「実行の thread」）。
// doc comment にしない（specta が doc comment を bindings.ts へ写す）。
#[tauri::command(async)]
#[specta::specta]
pub fn commit_register_sd_bulk_import(
    app: tauri::AppHandle,
    state: State<AppState>,
    scan_token: String,
    answers_by_file: Vec<FileAnswers>,
) -> Result<RegisterSdBulkResponse, CmdError> {
    let snapshot = scan_snapshot(&state, &scan_token)?;
    // §45.6c 手順 2: 写しの置き場所（§45.4 手順 3a と同じ）
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))?;
    commit_bulk_with_state(
        &state,
        &scan_token,
        &snapshot,
        &answers_by_file,
        &app_data_dir,
        chrono::Local::now().date_naive(),
    )
}

/// §45.6c 手順 1: scan の snapshot を取る（無い・30 分超は §45.6b 手順 2 と同じ kind・文）。snapshot は消さない
fn scan_snapshot(
    state: &AppState,
    scan_token: &str,
) -> Result<DailyReportSdScanSnapshot, CmdError> {
    if uuid::Uuid::parse_str(scan_token).is_err() {
        return Err(CmdError {
            kind: CmdErrorKind::Validation,
            message: "不正なトークンです".to_string(),
            field: None,
            error_id: None,
            stocktake_recovery: None,
            related_csv_import_id: None,
            jan_candidates: None,
        });
    }
    let cache = state
        .register_sd_scan_cache
        .lock()
        .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
    cache
        .get(scan_token)
        .filter(|snapshot| {
            snapshot.created_at.elapsed().as_secs() <= constants::PREVIEW_CACHE_TTL_SECS
        })
        .cloned()
        .ok_or_else(|| CmdError {
            kind: CmdErrorKind::ImportError,
            message: SCAN_EXPIRED_MESSAGE.to_string(),
            field: None,
            error_id: None,
            stocktake_recovery: None,
            related_csv_import_id: None,
            jan_candidates: None,
        })
}

/// §45.6c 手順 3: BIZ-08 を呼び、項目の `Failed` だけに §45.7 の変換を 1 か所で当てる。
/// BIZ が返した確定済みの Z004 の hash を、同じ scan_token の cache の entry に足す（hash を計算し直さない）
fn commit_bulk_with_state(
    state: &AppState,
    scan_token: &str,
    snapshot: &DailyReportSdScanSnapshot,
    answers_by_file: &[FileAnswers],
    app_data_dir: &Path,
    today: chrono::NaiveDate,
) -> Result<RegisterSdBulkResponse, CmdError> {
    let result = {
        let mut conn = state
            .db
            .lock()
            .map_err(|error| CmdError::internal("DB接続エラー", error))?;
        daily_report_import_service::commit_register_sd_bulk_import(
            &mut conn,
            snapshot,
            answers_by_file,
            app_data_dir,
            today,
        )
        .map_err(CmdError::from)?
    };
    if !result.committed_z004_hashes.is_empty() {
        let mut cache = state
            .register_sd_scan_cache
            .lock()
            .map_err(|error| CmdError::internal("キャッシュ取得エラー", error))?;
        if let Some(entry) = cache.get_mut(scan_token) {
            entry
                .committed_z004_hashes
                .extend(result.committed_z004_hashes.iter().cloned());
        }
    }
    let items = result
        .items
        .into_iter()
        .map(|item| RegisterSdBulkItemDto {
            source: item.source,
            outcome: match item.outcome {
                RegisterSdBulkOutcome::ImportedDailyReport(result) => {
                    RegisterSdBulkOutcomeDto::ImportedDailyReport(result)
                }
                RegisterSdBulkOutcome::ImportedZ004(result) => {
                    RegisterSdBulkOutcomeDto::ImportedZ004(result)
                }
                RegisterSdBulkOutcome::ImportedEj(result) => {
                    RegisterSdBulkOutcomeDto::ImportedEj(result)
                }
                RegisterSdBulkOutcome::Skipped { message } => {
                    RegisterSdBulkOutcomeDto::Skipped { message }
                }
                RegisterSdBulkOutcome::NeedsIndividualConfirmation => {
                    RegisterSdBulkOutcomeDto::NeedsIndividualConfirmation
                }
                // 候補・取込みの変化は原因だけを行に出す（直し方は `retry` の案内 1 つ。55 UI-07-D17）
                RegisterSdBulkOutcome::Failed(BizError::PreviewChanged { cause, .. }) => {
                    RegisterSdBulkOutcomeDto::Failed {
                        kind: CmdErrorKind::ImportError,
                        message: cause.to_string(),
                    }
                }
                RegisterSdBulkOutcome::Failed(error) => {
                    let error = CmdError::from(error);
                    RegisterSdBulkOutcomeDto::Failed {
                        kind: error.kind,
                        message: error.message,
                    }
                }
                RegisterSdBulkOutcome::NotAttempted => RegisterSdBulkOutcomeDto::NotAttempted,
            },
        })
        .collect();
    Ok(RegisterSdBulkResponse {
        items,
        z004_new_count: result.z004_new_count,
        retry: result.retry,
        committed_z004_hashes: result.committed_z004_hashes,
    })
}

// TX の間に window の close を受けられるよう main thread の外で動かす（45 §45.4 の「実行の thread」）。
// doc comment にしない（specta が doc comment を bindings.ts へ写す）。
#[tauri::command(async)]
#[specta::specta]
pub fn import_ej_files(
    app: tauri::AppHandle,
    state: State<AppState>,
    files: Vec<EjFileRequest>,
) -> Result<EjImportResult, CmdError> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))?;
    import_ej_files_with_state(&state, files, &app_data_dir)
}

/// §45.6c: 大きさを検証し、手で選んだ file は写さない（`sd_relative_path: None`）
fn import_ej_files_with_state(
    state: &AppState,
    files: Vec<EjFileRequest>,
    app_data_dir: &Path,
) -> Result<EjImportResult, CmdError> {
    if files
        .iter()
        .any(|file| file.file_bytes.len() > constants::CSV_IMPORT_FILE_SIZE_LIMIT)
    {
        return Err(CmdError::import_file_too_large());
    }
    let files = files
        .into_iter()
        .map(|file| EjSourceFile {
            filename: file.filename,
            sd_relative_path: None,
            bytes: file.file_bytes,
        })
        .collect();
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::import_ej_records(&mut conn, files, app_data_dir)
        .map_err(CmdError::from)
}

// 控えの閲覧（§45.6c）。読むだけだが、import_ej_files が DB の Mutex を持つ間に main thread で Mutex を待つと
// × と Alt+F4 の確かめの窓が止まるので main thread の外で動かす（45 §45.4 の「実行の thread」、UI-USW-D5 の 8）。
// doc comment にしない（specta が doc comment を bindings.ts へ写す）。
#[tauri::command(async)]
#[specta::specta]
pub fn list_ej_records(
    state: State<AppState>,
    date: Option<String>,
) -> Result<EjRecordDay, CmdError> {
    list_ej_records_with_state(&state, date)
}

fn list_ej_records_with_state(
    state: &AppState,
    date: Option<String>,
) -> Result<EjRecordDay, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::list_ej_records(&conn, date).map_err(CmdError::from)
}

#[tauri::command(async)] // 上の list_ej_records と同じ理由
#[specta::specta]
pub fn find_ej_records_by_no(
    state: State<AppState>,
    record_no: String,
) -> Result<Vec<EjRecordRef>, CmdError> {
    find_ej_records_by_no_with_state(&state, record_no)
}

fn find_ej_records_by_no_with_state(
    state: &AppState,
    record_no: String,
) -> Result<Vec<EjRecordRef>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::find_ej_records_by_no(&conn, record_no).map_err(CmdError::from)
}

#[tauri::command(async)] // 上の list_ej_records と同じ理由
#[specta::specta]
pub fn get_ej_record(state: State<AppState>, id: i64) -> Result<EjRecordDetail, CmdError> {
    get_ej_record_with_state(&state, id)
}

fn get_ej_record_with_state(state: &AppState, id: i64) -> Result<EjRecordDetail, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::get_ej_record(&conn, id).map_err(CmdError::from)
}

// transaction の間に window の close を受けられるよう main thread の外で動かす（45 §45.4 の「実行の thread」）。
// doc comment にしない（specta が doc comment を bindings.ts へ写す）。
#[tauri::command(async)]
#[specta::specta]
pub fn rollback_daily_report_import(
    state: State<AppState>,
    daily_report_import_id: i64,
) -> Result<DailyReportRollbackResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::rollback_daily_report_import(&mut conn, daily_report_import_id)
        .map_err(CmdError::from)
}

#[tauri::command]
#[specta::specta]
pub fn list_daily_report_imports(
    state: State<AppState>,
    page: i64,
    per_page: i64,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<PaginatedResult<DailyReportImportRow>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    daily_report_import_service::list_daily_report_imports(
        &conn,
        ListDailyReportImportsQuery {
            page,
            per_page,
            date_from,
            date_to,
            status: None,
        },
    )
    .map_err(CmdError::from)
}

fn validate_daily_report_files(files: &[DailyReportSourceFileRequest]) -> Result<(), CmdError> {
    if files.len() != 3 {
        return Err(CmdError {
            kind: CmdErrorKind::Validation,
            message: "Z001/Z002/Z005の3ファイルを選択してください".to_string(),
            field: None,
            error_id: None,
            stocktake_recovery: None,
            related_csv_import_id: None,
            jan_candidates: None,
        });
    }
    if files
        .iter()
        .any(|file| file.file_bytes.len() > constants::CSV_IMPORT_FILE_SIZE_LIMIT)
    {
        return Err(CmdError::import_file_too_large());
    }
    Ok(())
}

fn validate_preview_token(preview_token: &str) -> Result<(), CmdError> {
    if uuid::Uuid::parse_str(preview_token).is_err() {
        return Err(CmdError {
            kind: CmdErrorKind::Validation,
            message: "不正なプレビュートークンです".to_string(),
            field: None,
            error_id: None,
            stocktake_recovery: None,
            related_csv_import_id: None,
            jan_candidates: None,
        });
    }
    Ok(())
}

fn evict_oldest_daily_report_preview(cache: &mut HashMap<String, CachedDailyReportPreview>) {
    if cache.len() >= constants::PREVIEW_CACHE_LIMIT {
        if let Some(oldest_key) = cache
            .iter()
            .min_by_key(|(_, cached)| cached.created_at)
            .map(|(key, _)| key.clone())
        {
            cache.remove(&oldest_key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::daily_report_import_service::{
        DailyReportDuplicateCheck, DailyReportDuplicateStatus, DailyReportFileInfo,
        DailyReportTotals,
    };
    use crate::biz::plu_export_service::PluRegisterSnapshotSettlement;
    use crate::db::test_support::setup_test_db;
    use std::time::{Duration, Instant};

    fn request(filename: &str, size: usize) -> DailyReportSourceFileRequest {
        DailyReportSourceFileRequest {
            filename: filename.to_string(),
            file_bytes: vec![0; size],
            source_path: None,
        }
    }

    fn cached(created_at: Instant) -> CachedDailyReportPreview {
        CachedDailyReportPreview {
            created_at,
            preview_data: DailyReportPreviewData {
                file_info: DailyReportFileInfo {
                    report_date: "2026-03-21".to_string(),
                    bundle_hash: "hash".to_string(),
                    source_files: Vec::new(),
                },
                totals: DailyReportTotals {
                    gross_amount: Some(1),
                    net_amount: Some(1),
                },
                payment_summary: Vec::new(),
                department_summary: Vec::new(),
                warnings: Vec::new(),
                duplicate_check: DailyReportDuplicateCheck {
                    status: DailyReportDuplicateStatus::NoDuplicate,
                    same_date_imports: Vec::new(),
                },
                preview_created_at: "2026-03-21T10:00:00".to_string(),
            },
            settlement_no: None,
            sd_source_files: Vec::new(),
            summary_lines: Vec::new(),
            payment_lines: Vec::new(),
            department_lines: Vec::new(),
            active_same_date_import_ids: Vec::new(),
        }
    }

    fn cached_with_status(
        created_at: Instant,
        status: DailyReportDuplicateStatus,
    ) -> CachedDailyReportPreview {
        let mut cached = cached(created_at);
        cached.preview_data.duplicate_check.status = status;
        cached
    }

    fn app_state() -> (tempfile::TempDir, AppState) {
        let (dir, conn) = setup_test_db();
        (
            dir,
            AppState {
                db: std::sync::Mutex::new(conn),
                preview_cache: std::sync::Mutex::new(HashMap::new()),
                daily_report_preview_cache: std::sync::Mutex::new(HashMap::new()),
                register_sd_scan_cache: std::sync::Mutex::new(HashMap::new()),
            },
        )
    }

    #[test]
    fn test_daily_report_cmd_req401_commit_and_rollback_run_off_main_thread() {
        // REQ-401・REQ-908 / 45 §45.4「実行の thread」・§45.6c・UI-USW-D5 の 8: 進行中の止めがかかる 4 command と、
        // その Mutex を待ちうる控えの閲覧の 3 command は main thread で動かない
        let commands = [
            "commit_daily_report_import",
            "rollback_daily_report_import",
            "commit_register_sd_bulk_import",
            "import_ej_files",
            "list_ej_records",
            "find_ej_records_by_no",
            "get_ej_record",
        ];
        // 一覧から外した command は検査から黙って落ちるので、契約の対象の数（45 §45.4・§45.6c が名指す 7 つ）を先に固定する
        assert_eq!(commands.len(), 7);
        crate::cmd::assert_commands_run_off_main_thread(
            include_str!("daily_report_import_cmd.rs"),
            &commands,
        );
    }

    #[test]
    fn test_daily_report_cmd_req401_validates_three_files() {
        let err = validate_daily_report_files(&[request("Z001.csv", 1)]).unwrap_err();
        assert_eq!(err.kind, CmdErrorKind::Validation);

        let ok = validate_daily_report_files(&[
            request("Z001.csv", 1),
            request("Z002.csv", 1),
            request("Z005.csv", 1),
        ]);
        assert!(ok.is_ok());
    }

    #[test]
    fn test_daily_report_cmd_req401_validates_size_limit() {
        let err = validate_daily_report_files(&[
            request("Z001.csv", 1),
            request("Z002.csv", constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1),
            request("Z005.csv", 1),
        ])
        .unwrap_err();

        assert_eq!(err.kind, CmdErrorKind::Validation);
    }

    #[test]
    fn test_daily_report_cmd_req401_validates_uuid_token() {
        assert!(validate_preview_token("not-a-uuid").is_err());
        assert!(validate_preview_token(&uuid::Uuid::new_v4().to_string()).is_ok());
    }

    #[test]
    fn test_daily_report_cmd_req401_cache_miss_and_expiry_return_import_error() {
        // REQ-401 / CMD-12: cache miss / 期限切れ token は import_error
        let (_dir, state) = app_state();
        let missing_token = uuid::Uuid::new_v4().to_string();
        let missing =
            commit_daily_report_import_with_state(&state, _dir.path(), missing_token, false)
                .expect_err("cache miss should fail");
        assert_eq!(missing.kind, CmdErrorKind::ImportError);

        let expired_token = uuid::Uuid::new_v4().to_string();
        state.daily_report_preview_cache.lock().unwrap().insert(
            expired_token.clone(),
            cached(Instant::now() - Duration::from_secs(constants::PREVIEW_CACHE_TTL_SECS + 1)),
        );
        let expired = commit_daily_report_import_with_state(
            &state,
            _dir.path(),
            expired_token.clone(),
            false,
        )
        .expect_err("expired cache should fail");
        assert_eq!(expired.kind, CmdErrorKind::ImportError);
        assert!(!state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&expired_token));
    }

    #[test]
    fn test_daily_report_cmd_req401_cache_lifecycle_success_removes_failure_keeps() {
        // REQ-401 / CMD-12: commit成功でtoken削除、BIZ失敗では再試行用にcacheを残す
        let (_dir, state) = app_state();
        let success_token = uuid::Uuid::new_v4().to_string();
        state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .insert(success_token.clone(), cached(Instant::now()));

        commit_daily_report_import_with_state(&state, _dir.path(), success_token.clone(), false)
            .unwrap();
        assert!(!state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&success_token));

        let failure_token = uuid::Uuid::new_v4().to_string();
        state.daily_report_preview_cache.lock().unwrap().insert(
            failure_token.clone(),
            cached_with_status(Instant::now(), DailyReportDuplicateStatus::AlreadyImported),
        );

        let failed = commit_daily_report_import_with_state(
            &state,
            _dir.path(),
            failure_token.clone(),
            false,
        )
        .expect_err("BIZ failure should keep cache");
        assert_eq!(failed.kind, CmdErrorKind::IdempotencyConflict);
        assert!(state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&failure_token));
    }

    #[test]
    fn test_daily_report_cmd_req401_fifo_eviction_removes_oldest() {
        let mut cache = HashMap::new();
        for index in 0..constants::PREVIEW_CACHE_LIMIT {
            cache.insert(
                format!("token-{}", index),
                cached(Instant::now() - Duration::from_secs((index + 1) as u64)),
            );
        }

        evict_oldest_daily_report_preview(&mut cache);

        assert_eq!(cache.len(), constants::PREVIEW_CACHE_LIMIT - 1);
        assert!(!cache.contains_key(&format!("token-{}", constants::PREVIEW_CACHE_LIMIT - 1)));
    }

    #[test]
    fn test_daily_report_cmd_req401_snapshot_mismatch_deletes_preview_token() {
        // REQ-401 / I-W5 / SPEC-SDI-D4: mismatch tokenは破棄し新previewを要求する。
        let (_dir, state) = app_state();
        let concurrent_id = crate::db::sales_repo::insert_daily_report_import(
            &state.db.lock().unwrap(),
            &crate::db::sales_repo::NewDailyReportImport {
                report_date: "2026-03-21".into(),
                source_adapter: "casio_sr_s4000".into(),
                bundle_hash: "concurrent".into(),
                source_files_json: "[]".into(),
                gross_amount: Some(1),
                net_amount: Some(1),
                status: "completed".into(),
                note: None,
                settlement_no: None,
            },
        )
        .unwrap();
        let token = uuid::Uuid::new_v4().to_string();
        state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .insert(token.clone(), cached(Instant::now()));

        let error =
            commit_daily_report_import_with_state(&state, _dir.path(), token.clone(), false)
                .unwrap_err();
        assert_eq!(
            error.message,
            "同日の取込み状況が変わりました。再度プレビューしてください"
        );
        assert!(!state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&token));
        let retry =
            commit_daily_report_import_with_state(&state, _dir.path(), token, false).unwrap_err();
        assert_eq!(retry.kind, CmdErrorKind::ImportError);

        let new_token = uuid::Uuid::new_v4().to_string();
        let mut fresh = cached_with_status(
            Instant::now(),
            DailyReportDuplicateStatus::AdditionalImportConfirmationRequired,
        );
        fresh.active_same_date_import_ids = vec![concurrent_id];
        fresh.preview_data.file_info.bundle_hash = "fresh-hash".to_string();
        state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .insert(new_token.clone(), fresh);
        let committed =
            commit_daily_report_import_with_state(&state, _dir.path(), new_token.clone(), true)
                .unwrap();
        assert_eq!(committed.status, "completed");
        assert!(!state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&new_token));
    }

    // -----------------------------------------------------------------------
    // CMD-12-D1（D-111）: scan cache と SD からの preview、写しの失敗の再試行
    // -----------------------------------------------------------------------

    use crate::biz::daily_report_import_service::DailyReportSdScanSnapshot;

    /// 合成の Z001 / Z002 / Z005 の bytes（layout A、CP932、CRLF）
    fn z_bytes(kind: &str, date: &str, settlement: &str) -> Vec<u8> {
        let rows = match kind {
            "Z001" => "\"101\",\"総売\",\"8\",\"12000\"\r\n\"201\",\"純売\",\"7\",\"11000\"\r\n",
            "Z002" => "\"01\",\"現金\",\"7\",\"11000\"\r\n",
            _ => "\"01\",\"その他小物\",\"4\",\"3000\"\r\n",
        };
        let text = format!(
            "\"マシンNo.   \",\"01\",\"\",\"\"\r\n\"精算回数    \",\"{settlement}\",\"\",\"\"\r\n\"日付        \",\"{date}\",\"\",\"\"\r\n\r\n\"レコード    \",\"キャラクター\",\"個数/件数   \",\"金額        \"\r\n{rows}"
        );
        encoding_rs::SHIFT_JIS.encode(&text).0.to_vec()
    }

    /// 一時 directory にレジの SD の tree を作り、XZ に 1 組を置いて root の path を返す
    fn sd_tree(base: &Path, date: &str, settlement: &str) -> PathBuf {
        let root = crate::io::REGISTER_SD_FOLDER
            .iter()
            .fold(base.to_path_buf(), |path, part| path.join(part));
        let (year, rest) = date.split_at(4);
        let month_dir = root.join("XZ").join(year).join(&rest[1..3]);
        std::fs::create_dir_all(&month_dir).unwrap();
        for kind in ["Z001", "Z002", "Z005"] {
            std::fs::write(
                month_dir.join(format!("{kind}_{} .CSV", &date[8..10])),
                z_bytes(kind, date, settlement),
            )
            .unwrap();
        }
        root
    }

    fn today() -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(2026, 3, 25).unwrap()
    }

    fn snapshot(created_at: Instant, key: &str) -> DailyReportSdScanSnapshot {
        let mut files_by_candidate = HashMap::new();
        files_by_candidate.insert(key.to_string(), Vec::new());
        DailyReportSdScanSnapshot {
            created_at,
            files_by_candidate,
            ej_files: Vec::new(),
            ej_unreadable_files: Vec::new(),
            z004_files: Vec::new(),
            z004_unreadable_files: Vec::new(),
            z004_target_hashes: Default::default(),
            z004_rows_by_hash: Default::default(),
            z004_unresolved: Vec::new(),
            committed_z004_hashes: Default::default(),
        }
    }

    #[test]
    fn test_req401_from_sd_rejects_expired_scan() {
        // REQ-401 / CMD-12-D1 §45.6b 手順 2: 31 分前の scan と知らない token は import_error と固定の文
        let (_dir, state) = app_state();
        let token = uuid::Uuid::new_v4().to_string();
        state.register_sd_scan_cache.lock().unwrap().insert(
            token.clone(),
            snapshot(Instant::now() - Duration::from_secs(31 * 60), "k"),
        );
        for token in [token, uuid::Uuid::new_v4().to_string()] {
            let error = parse_from_sd_with_state(&state, token, "k".into()).unwrap_err();
            assert_eq!(error.kind, CmdErrorKind::ImportError);
            assert_eq!(
                error.message,
                "SD を読んでから時間がたちました。もう一度 SD を読んでください。"
            );
        }
        let invalid =
            parse_from_sd_with_state(&state, "not-a-uuid".into(), "k".into()).unwrap_err();
        assert_eq!(invalid.kind, CmdErrorKind::Validation);
    }

    #[test]
    fn test_req401_from_sd_rejects_unknown_candidate() {
        // REQ-401 / CMD-12-D1 §45.6b 手順 3: snapshot に無い candidate_key は validation
        let (_dir, state) = app_state();
        let token = uuid::Uuid::new_v4().to_string();
        state
            .register_sd_scan_cache
            .lock()
            .unwrap()
            .insert(token.clone(), snapshot(Instant::now(), "known"));
        let error = parse_from_sd_with_state(&state, token, "other".into()).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        assert!(state.daily_report_preview_cache.lock().unwrap().is_empty());
    }

    #[test]
    fn test_req401_new_scan_replaces_cache() {
        // REQ-401 / CMD-12-D1 §45.6a 手順 3: 2 回目の scan の後、1 回目の scan_token は使えない
        let (dir, state) = app_state();
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        let selected = Some(root.display().to_string());
        let first = scan_register_sd_with_state(&state, selected.clone(), today(), None).unwrap();
        let key = first.scan.candidates[0].candidate_key.clone();
        let second = scan_register_sd_with_state(&state, selected, today(), None).unwrap();
        assert_ne!(first.scan_token, second.scan_token);
        assert_eq!(state.register_sd_scan_cache.lock().unwrap().len(), 1);
        let error = parse_from_sd_with_state(&state, first.scan_token, key.clone()).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::ImportError);
        assert!(parse_from_sd_with_state(&state, second.scan_token, key).is_ok());
        // 空文字の選択は validation
        let empty =
            scan_register_sd_with_state(&state, Some(String::new()), today(), None).unwrap_err();
        assert_eq!(empty.kind, CmdErrorKind::Validation);
    }

    #[test]
    #[cfg(unix)]
    fn test_req401_copy_failure_keeps_preview_token_for_retry() {
        // REQ-401 / BIZ-08-D5 / §45.7: 写しの失敗は internal と固定の文で、同じ token で再試行できる
        // この unix だけの test の中だけで使う名前（Windows の build で unused にしない）
        use crate::biz::daily_report_import_service::DailyReportSdCandidateStatus;
        use std::os::unix::fs::PermissionsExt;
        const SOURCE_COPY_FAILED_TEXT: &str = "SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。PC の空き容量を確かめて、もう一度取り込んでください。";
        let (dir, state) = app_state();
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        let scan =
            scan_register_sd_with_state(&state, Some(root.display().to_string()), today(), None)
                .unwrap();
        let candidate = &scan.scan.candidates[0];
        assert_eq!(candidate.status, DailyReportSdCandidateStatus::NotImported);
        let preview = parse_from_sd_with_state(
            &state,
            scan.scan_token.clone(),
            candidate.candidate_key.clone(),
        )
        .unwrap();

        let readonly = dir.path().join("readonly-app");
        std::fs::create_dir_all(&readonly).unwrap();
        std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o555)).unwrap();
        let error = commit_daily_report_import_with_state(
            &state,
            &readonly,
            preview.preview_token.clone(),
            false,
        )
        .unwrap_err();
        std::fs::set_permissions(&readonly, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(error.kind, CmdErrorKind::Internal);
        assert_eq!(error.message, SOURCE_COPY_FAILED_TEXT);
        assert!(state
            .daily_report_preview_cache
            .lock()
            .unwrap()
            .contains_key(&preview.preview_token));

        let writable = dir.path().join("app");
        let committed = commit_daily_report_import_with_state(
            &state,
            &writable,
            preview.preview_token.clone(),
            false,
        )
        .unwrap();
        assert_eq!(committed.status, "completed");
        let month = writable
            .join("pos-sources")
            .join("casio-sr-s4000")
            .join("sd")
            .join("XZ")
            .join("2026")
            .join("03");
        assert_eq!(std::fs::read_dir(month).unwrap().count(), 3);

        // 取り込んだ後の scan で同じ束は Imported になり、その key では preview を作らない
        let rescan =
            scan_register_sd_with_state(&state, Some(root.display().to_string()), today(), None)
                .unwrap();
        assert_eq!(
            rescan.scan.candidates[0].status,
            DailyReportSdCandidateStatus::Imported
        );
        let error = parse_from_sd_with_state(
            &state,
            rescan.scan_token,
            rescan.scan.candidates[0].candidate_key.clone(),
        )
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
    }

    // -----------------------------------------------------------------------
    // CMD-12-D2（§45.6c）: 一括取込みと手で選ぶ EJ（Test Plan K1〜K3）
    // -----------------------------------------------------------------------

    #[test]
    fn test_req401_bulk_rejects_invalid_and_expired_scan_token() {
        // REQ-401 / CMD-12-D2 §45.6c 手順 1（Test Plan K1）: 不正な UUID は validation、30 分超・無い token は §45.6b の文
        let (_dir, state) = app_state();
        let invalid = scan_snapshot(&state, "not-a-uuid").unwrap_err();
        assert_eq!(invalid.kind, CmdErrorKind::Validation);
        let token = uuid::Uuid::new_v4().to_string();
        state.register_sd_scan_cache.lock().unwrap().insert(
            token.clone(),
            snapshot(Instant::now() - Duration::from_secs(31 * 60), "k"),
        );
        for token in [token, uuid::Uuid::new_v4().to_string()] {
            let error = scan_snapshot(&state, &token).unwrap_err();
            assert_eq!(error.kind, CmdErrorKind::ImportError);
            assert_eq!(error.message, SCAN_EXPIRED_MESSAGE);
        }
    }

    #[test]
    fn test_req401_bulk_copy_failure_item_is_internal_with_fixed_text() {
        // REQ-401 / CMD-12-D2・§45.7（Test Plan K2）: 項目の SourceCopyFailed は internal と §45.7 の固定の文
        // （io の種類・Display を文に入れない）
        let (dir, state) = app_state();
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        let scan =
            scan_register_sd_with_state(&state, Some(root.display().to_string()), today(), None)
                .unwrap();
        let snapshot = scan_snapshot(&state, &scan.scan_token).unwrap();
        let app = dir.path().join("app-as-file");
        std::fs::write(&app, b"x").unwrap();
        let response =
            commit_bulk_with_state(&state, &scan.scan_token, &snapshot, &[], &app, today())
                .unwrap();
        match &response.items[0].outcome {
            RegisterSdBulkOutcomeDto::Failed { kind, message } => {
                assert_eq!(*kind, CmdErrorKind::Internal);
                assert_eq!(
                    message,
                    "SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。PC の空き容量を確かめて、もう一度取り込んでください。"
                );
            }
            other => panic!("{other:?}"),
        }
        // snapshot は消さない（同じ token でやり直せる）
        assert!(scan_snapshot(&state, &scan.scan_token).is_ok());
    }

    #[test]
    fn test_sd_bulk_retry_req401_cmd_adds_committed_hashes_to_the_same_scan_entry() {
        // REQ-401 / CMD-12-D2 §45.6c 手順 3、37 §37.10、TD-1247 (3)（Test Plan sd_bulk_retry の CMD の分）: BIZ が返した
        // 確定済みの Z004 の hash を、同じ scan_token の cache の entry にだけ足す。押し直すと飛ばし、二度入れない。
        // 別の読取りの entry は確定済みに数えない
        use crate::biz::csv_import_service::test_support::{
            create_test_product_with_jan, make_z004_bytes,
        };
        let (dir, state) = app_state();
        {
            let conn = state.db.lock().unwrap();
            create_test_product_with_jan(&conn, "CMD-SOLO", "4900000091028", 10, true);
            // 一括は、最初の商品の登録日より後の精算日の Z004 だけを対象にする（`bulk.rs` の `z004_targets`）
            conn.execute(
                "UPDATE products SET created_at = '2026-03-01T10:00:00' WHERE product_code = 'CMD-SOLO'",
                [],
            )
            .unwrap();
        }
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        // SD の file は CRLF で終わる形でないと読めない file に分かれる（`shape_ok`）
        let mut z004 = make_z004_bytes(6, "2026-03-21", &[("4900000091028", "単独", 1, 200)]);
        z004.extend_from_slice(b"\r\n");
        std::fs::write(
            root.join("XZ").join("2026").join("03").join("Z004_21 .CSV"),
            z004,
        )
        .unwrap();
        let scan =
            scan_register_sd_with_state(&state, Some(root.display().to_string()), today(), None)
                .unwrap();
        let other = uuid::Uuid::new_v4().to_string();
        let mut other_snapshot = scan_snapshot(&state, &scan.scan_token).unwrap();
        other_snapshot.created_at = Instant::now();
        state
            .register_sd_scan_cache
            .lock()
            .unwrap()
            .insert(other.clone(), other_snapshot);
        let app = dir.path().join("app");

        let snapshot = scan_snapshot(&state, &scan.scan_token).unwrap();
        let first = commit_bulk_with_state(&state, &scan.scan_token, &snapshot, &[], &app, today())
            .unwrap();
        assert_eq!(first.committed_z004_hashes.len(), 1);
        assert_eq!(first.retry, None);
        let cached = |token: &str| {
            state.register_sd_scan_cache.lock().unwrap()[token]
                .committed_z004_hashes
                .clone()
        };
        assert_eq!(
            cached(&scan.scan_token).into_iter().collect::<Vec<_>>(),
            first.committed_z004_hashes
        );
        assert!(cached(&other).is_empty());

        let again = scan_snapshot(&state, &scan.scan_token).unwrap();
        let second =
            commit_bulk_with_state(&state, &scan.scan_token, &again, &[], &app, today()).unwrap();
        assert_eq!(second.retry, None);
        assert!(second.committed_z004_hashes.is_empty());
        let sales: i64 = state
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sale_records WHERE product_code = 'CMD-SOLO'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(sales, 1);
    }

    #[test]
    fn test_sd_bulk_retry_req401_cmd_names_only_the_cause_of_a_changed_candidate() {
        // REQ-401 / CMD-12-D2 §45.6c、55 UI-07-D17（Final P2-4）: 読取りの後に候補が変わって止まった Z004 の行は、原因の文だけを
        // 出し、1 件ずつの取込みの直し方（「ファイルを選び直してください」）を出さない。直し方は retry の reread だけが持つ
        use crate::biz::csv_import_service::test_support::{
            create_test_product_with_jan, make_z004_bytes,
        };
        let (dir, state) = app_state();
        {
            let conn = state.db.lock().unwrap();
            create_test_product_with_jan(&conn, "CMD-RED", "4900000091028", 10, true);
            conn.execute(
                "UPDATE products SET created_at = '2026-03-01T10:00:00' WHERE product_code = 'CMD-RED'",
                [],
            )
            .unwrap();
        }
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        let mut z004 = make_z004_bytes(6, "2026-03-21", &[("4900000091028", "赤", 1, 200)]);
        z004.extend_from_slice(b"\r\n");
        std::fs::write(
            root.join("XZ").join("2026").join("03").join("Z004_21 .CSV"),
            z004,
        )
        .unwrap();
        let scan =
            scan_register_sd_with_state(&state, Some(root.display().to_string()), today(), None)
                .unwrap();
        // 読取りの後に同じ元JAN の品を登録する（候補が 1 品から 2 品に変わる）
        create_test_product_with_jan(
            &state.db.lock().unwrap(),
            "CMD-BLUE",
            "4900000091028",
            10,
            true,
        );
        let snapshot = scan_snapshot(&state, &scan.scan_token).unwrap();
        let response = commit_bulk_with_state(
            &state,
            &scan.scan_token,
            &snapshot,
            &[],
            &dir.path().join("app"),
            today(),
        )
        .unwrap();
        assert_eq!(response.retry, Some(RetryKind::Reread));
        let messages: Vec<&str> = response
            .items
            .iter()
            .filter_map(|item| match &item.outcome {
                RegisterSdBulkOutcomeDto::Failed { kind, message } => {
                    assert_eq!(*kind, CmdErrorKind::ImportError);
                    Some(message.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(messages, ["商品の登録が読み込みの後に変わりました。"]);
    }

    #[test]
    fn test_daily_report_cmd_req401_bulk_z004_wire_shape() {
        // REQ-401 / CMD-12-D2 §45.6c（Test Plan K1）: Z004 の source と ImportedZ004 は `type` の tag と field を同じ object に
        // 並べ、結果の数 z004_new_count を応答に持つ
        let response = RegisterSdBulkResponse {
            items: vec![RegisterSdBulkItemDto {
                source: RegisterSdBulkSource::Z004 {
                    sd_relative_path: "XZ\\2026\\03\\Z004_21 .CSV".to_string(),
                    settlement_date: Some("2026-03-21".to_string()),
                },
                outcome: RegisterSdBulkOutcomeDto::ImportedZ004(ImportResult {
                    csv_import_id: 7,
                    status: crate::db::sales_repo::CsvImportStatus::CompletedPartial,
                    total_items: 2,
                    total_amount: 300,
                    skipped_count: 1,
                    settlement_gaps: Vec::new(),
                    settlement_date_after_today: false,
                    recheck_targets: Vec::new(),
                }),
            }],
            z004_new_count: 3,
            retry: None,
            committed_z004_hashes: Vec::new(),
        };
        let value = serde_json::to_value(&response).unwrap();
        assert_eq!(
            value["items"][0]["source"],
            serde_json::json!({
                "type": "Z004",
                "sd_relative_path": "XZ\\2026\\03\\Z004_21 .CSV",
                "settlement_date": "2026-03-21",
            })
        );
        let outcome = &value["items"][0]["outcome"];
        assert_eq!(outcome["type"], "ImportedZ004");
        assert_eq!(outcome["csv_import_id"], 7);
        assert_eq!(outcome["status"], "completed_partial");
        assert_eq!(outcome["skipped_count"], 1);
        assert_eq!(value["z004_new_count"], 3);
    }

    #[test]
    fn test_req401_import_ej_files_rejects_over_limit() {
        // REQ-401 / CMD-12-D2 §45.6c（Test Plan K3）: 手で選ぶ EJ の 20MB + 1 は validation
        let (dir, state) = app_state();
        let error = import_ej_files_with_state(
            &state,
            vec![EjFileRequest {
                filename: "EJ260321_0001.TXT".to_string(),
                file_bytes: vec![b' '; constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1],
            }],
            dir.path(),
        )
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
    }

    // -----------------------------------------------------------------------
    // CMD-12 §45.6a 手順 2a: scan の成功の後に PLU の占有を照合する（D-117 (3)、D-160 (4)）
    // -----------------------------------------------------------------------

    /// 合成の全枠の Z004（layout A、CP932・CRLF）。`rows` 行のうち 300 番だけに `code` を置く
    fn z004_dump(settlement: &str, code: &str, rows: i64) -> Vec<u8> {
        let mut text = format!(
            "\"マシンNo.   \",\"0001\"\r\n\"ファイル    \",\"Z004_SYNTH\"\r\n\"精算回数    \",\"{settlement}\"\r\n\"日付        \",\"2026-03-21\"\r\n\"時刻        \",\"17:30\"\r\n\r\n\"メモリNo.\",\"ｽｷｬﾆﾝｸﾞｺｰﾄﾞ\",\"名称\",\"個数\",\"金額\"\r\n"
        );
        for memory_no in 1..=rows {
            let code = if memory_no == 300 {
                code
            } else {
                "00000000000000"
            };
            text.push_str(&format!("{memory_no},{code},,0,0\r\n"));
        }
        encoding_rs::SHIFT_JIS.encode(&text).0.to_vec()
    }

    #[test]
    fn test_scan_register_sd_req907_refreshes_snapshot_and_reports_skipped_older() {
        // REQ-907・REQ-401 / CMD-12 §45.6a 手順 2a（Test Plan Z4・D-183 の AC4）: 照合の結果に関わらず scan は成功し、
        // 応答は照合の結果を照合した締めつきで返す（照合の Err は unchanged）。45 §45.6c の (B) で一括取込みが使うので、
        // 照合の後も Z004 を相対 path つきで cache に残す
        let (dir, state) = app_state();
        let root = sd_tree(&dir.path().join("sd"), "2026-03-21", "0005");
        let z004_path = root.join("XZ").join("2026").join("03").join("Z004_21 .CSV");
        let selected = Some(root.display().to_string());
        let setting = |key: &str| {
            crate::db::system_repo::get_setting(&state.db.lock().unwrap(), key).unwrap()
        };
        let slot_code = || -> Option<String> {
            state
                .db
                .lock()
                .unwrap()
                .query_row(
                    "SELECT scanning_code FROM plu_slots WHERE memory_no = 300",
                    [],
                    |row| row.get(0),
                )
                .unwrap()
        };
        let scan = |bytes: Vec<u8>| {
            std::fs::write(&z004_path, &bytes).unwrap();
            let response =
                scan_register_sd_with_state(&state, selected.clone(), today(), None).unwrap();
            assert_eq!(
                response.scan.candidates.len(),
                1,
                "日報の候補は照合に関わらず返る"
            );
            let cache = state.register_sd_scan_cache.lock().unwrap();
            let kept: Vec<(&str, &[u8])> = cache[&response.scan_token]
                .z004_files
                .iter()
                .map(|file| (file.sd_relative_path.as_str(), file.bytes.as_slice()))
                .collect();
            assert_eq!(kept, [("XZ\\2026\\03\\Z004_21 .CSV", bytes.as_slice())]);
            response.plu_snapshot
        };
        let settlement_10 = PluRegisterSnapshotSettlement {
            settlement_no: 10,
            settled_at: Some("2026-03-21T17:30".to_string()),
        };

        // 照合する（Refreshed）
        assert_eq!(
            scan(z004_dump("0010", "CODE-10", 5_000)),
            PluRegisterSnapshotRefresh::Refreshed(settlement_10.clone())
        );
        // wire は `kind` の tag と照合した締めの field を同じ object に並べる（UI-07-D15 (8) が読む形）
        assert_eq!(
            serde_json::to_value(PluRegisterSnapshotRefresh::AlreadyCurrent(
                settlement_10.clone()
            ))
            .unwrap(),
            serde_json::json!({
                "kind": "already_current",
                "settlement_no": 10,
                "settled_at": "2026-03-21T17:30",
            })
        );
        assert_eq!(
            serde_json::to_value(PluRegisterSnapshotRefresh::SkippedOlder).unwrap(),
            serde_json::json!({ "kind": "skipped_older" })
        );
        assert!(setting("plu_register_snapshot_at").is_some());
        assert_eq!(
            setting("plu_register_snapshot_settlement_no").as_deref(),
            Some("10")
        );
        assert_eq!(slot_code().as_deref(), Some("CODE-10"));
        // 精算回数が小さい SD（SkippedOlder）: 前回の照合を保つ
        assert_eq!(
            scan(z004_dump("0009", "CODE-09", 5_000)),
            PluRegisterSnapshotRefresh::SkippedOlder
        );
        // 等しい（照合日時があるので既に照合済み。別の読取りの中身は比べない）と、照合の Err（行数が足りない全枠の Z004）は unchanged
        assert_eq!(
            scan(z004_dump("0010", "CODE-XX", 5_000)),
            PluRegisterSnapshotRefresh::AlreadyCurrent(settlement_10)
        );
        assert_eq!(
            scan(z004_dump("0011", "CODE-11", 4_999)),
            PluRegisterSnapshotRefresh::Unchanged
        );
        assert_eq!(slot_code().as_deref(), Some("CODE-10"));
        assert_eq!(
            setting("plu_register_snapshot_settlement_no").as_deref(),
            Some("10")
        );
    }

    #[test]
    fn test_req908_ej_view_cmd_k1_error_kinds() {
        // REQ-908 / CMD-12-D2 §45.6c・§45.7（Test Plan K1）: 閲覧の 3 command の NotFound と ValidationFailed は
        // not_found・validation で、BIZ の文のまま
        let (_dir, state) = app_state();
        let error = list_ej_records_with_state(&state, Some("2026-02-30".to_string())).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        assert_eq!(error.message, "日付の形が正しくありません");
        let error = find_ej_records_by_no_with_state(&state, "1234567".to_string()).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        assert_eq!(error.message, "記録の番号は 6 桁までの数字で入れてください");
        let error = get_ej_record_with_state(&state, 999).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::NotFound);
        assert_eq!(error.message, "その控えはありません");
        let day = list_ej_records_with_state(&state, None).unwrap();
        assert_eq!(day.date, None);
        assert!(find_ej_records_by_no_with_state(&state, "12".to_string())
            .unwrap()
            .is_empty());
    }
}
