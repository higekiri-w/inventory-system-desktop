//! CMD-11 残り: 設定・ログ・バックアップコマンド群
//!
//! docs/function-design/43-cmd-settings-log.md に基づく実装。
//! 整合性チェック（run_integrity_check, fix_integrity）は integrity_cmd.rs に実装済み。

use crate::biz::{self, AppSetting, DbConnection, DbError, OperationLog, PaginatedResult};
use crate::cmd::{AppState, CmdError, CmdErrorKind};
use crate::mnt::backup;
use crate::mnt::offsite::{self, OffsiteError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use tauri::{Manager, State};

// ---------------------------------------------------------------------------
// 型定義（§43.2）
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct UpdateSettingRequest {
    pub key: String,
    pub value: String,
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct LogQuery {
    pub page: u32,
    pub per_page: u32,
    pub operation_type: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct RestoreBackupRequest {
    pub backup_path: String,
    /// 画面が、復元 1 回ごとに作る番号（71 MNT-01-D19）
    pub request_id: String,
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct InspectBackupRequest {
    pub backup_path: String,
}

/// §43.8.2
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct PrepareOffsiteMediumRequest {
    pub selected_path: String,
}

/// §43.8.8
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct BackupDirChoiceRequest {
    pub selected_path: String,
}

// ---------------------------------------------------------------------------
// ヘルパー
// ---------------------------------------------------------------------------

/// backup_dir を resolve するヘルパー（複数コマンドで共通）
fn get_backup_dir<R: tauri::Runtime>(
    conn: &DbConnection,
    app_handle: &tauri::AppHandle<R>,
) -> Result<PathBuf, CmdError> {
    let app_data = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))?;
    backup::resolve_backup_dir(conn, &app_data).map_err(db_err)
}

/// 利用者が直せる入力の誤り（固定の文）
fn validation(message: &str) -> CmdError {
    CmdError {
        kind: CmdErrorKind::Validation,
        message: message.to_string(),
        field: None,
        error_id: None,
        stocktake_recovery: None,
        jan_candidates: None,
    }
}

/// 保存先が原因でない自動の控えの失敗の固定の文（43 §43.7）
const AUTO_BACKUP_FAILED: &str = "自動のバックアップをとれませんでした";

/// 保存先が原因でない、バックアップの失敗の固定の文（43 §43.6）
const BACKUP_FAILED: &str =
    "バックアップをとれませんでした。パソコンの空きが少ないと、とれないことがあります。";

/// 控えを読めないときの固定の文（43 §43.8.5 のエラーの写像）
const UNREADABLE_BACKUP: &str =
    "このバックアップを読めませんでした。別のバックアップを選んでください。";

/// 書く先の固定の失敗を 43 §43.6 の固定の文へ写す
fn backup_dir_error(error: backup::BackupDirError) -> CmdError {
    match error {
        backup::BackupDirError::Unpinnable => validation(
            "この保存先は PC の中の folder として確かめられません。PC の中の folder を選び直してください",
        ),
        backup::BackupDirError::RegisterSd { sd_folder } => validation(&format!(
            "この保存先はレジの SD カードの上にあります（{} が見つかりました）。レジの SD の写しを PC に置いているなら、写しを drive の直下でなく folder の中へ移してください。そうでなければ「保存先を選ぶ」で PC の中の別の folder を選び直してください",
            sd_folder.display()
        )),
    }
}

/// 書く先を確かめてから作る（43 §43.6 手順 3・4。MNT の中で同じ固定と判定をもう一度行う）
fn create_backup_at(
    conn: &DbConnection,
    backup_dir: &Path,
) -> Result<backup::BackupResult, CmdError> {
    backup::pin_backup_dir(backup_dir).map_err(backup_dir_error)?;
    backup::create_backup(conn, backup_dir)
        .map_err(|error| CmdError::internal(BACKUP_FAILED, error))
}

/// PC の外の控えの失敗を 43 §43.8.2〜§43.8.7 のエラーの写像の表の固定の文へ写す（kind を足さない）
fn offsite_error(error: OffsiteError) -> CmdError {
    let internal = |message: &str| CmdError::internal(message, format!("{error:?}"));
    match &error {
        OffsiteError::NotRemovable => validation(NOT_REMOVABLE),
        OffsiteError::RegisterSd { sd_folder } => validation(&format!(
            "これはレジの SD カードです（{} が見つかりました）。控えは USB メモリに作ってください。USB メモリにレジの SD の写しを置いているなら、写しを drive の直下でなく folder の中へ移してください",
            sd_folder.display()
        )),
        OffsiteError::StorageFull => internal("USB メモリの空きが足りません"),
        OffsiteError::VerifyMismatch | OffsiteError::Io => {
            internal("PC の外の控えを写せませんでした")
        }
        OffsiteError::Redirected => validation(
            "この USB メモリの InventoryBackup フォルダは別の場所へのリンクのため使えません",
        ),
        OffsiteError::BackupDirIsMediumFolder => validation(BACKUP_DIR_IS_MEDIUM_FOLDER),
        OffsiteError::MarkerUnsupported => validation(
            "この USB メモリは新しい版のアプリで用意されています。新しい版のアプリを入れてください",
        ),
        OffsiteError::StateUnreadable => internal(
            "PC の外の控えの記録を読めませんでした。「記録を作り直す」を押してください",
        ),
        OffsiteError::StateUnsupported => validation(
            "PC の外の控えの記録は新しい版のアプリが書いたものです。新しい版のアプリを入れてください",
        ),
        OffsiteError::NoMediumAttached => validation(
            "用意した USB メモリが差さっていません。USB メモリを差して「記録を作り直す」を押すか、使わないなら「PC の外の控えをやめる」を押してください",
        ),
        OffsiteError::StopFailed => internal(
            "PC の外の控えをやめる操作を終えられませんでした。「PC の外の控えをやめる」がまだ出ていれば、もう一度押してください",
        ),
        OffsiteError::StateResetFailed => internal(
            "PC の外の控えの記録の作り直しを終えられませんでした。「記録を作り直す」がまだ出ていれば、もう一度押してください",
        ),
        OffsiteError::SourceUnverified => internal(
            "PC の中の最新のバックアップを確かめられなかったため、PC の外へ写していません",
        ),
    }
}

const NOT_REMOVABLE: &str = "USB メモリを選んでください（この場所は PC の外の控えに使えません）";
const BACKUP_DIR_IS_MEDIUM_FOLDER: &str = "PC の中の保存先が、USB メモリの InventoryBackup フォルダと同じです。「保存先を選ぶ」で PC の中の別のフォルダを選び直してください";
const EMPTY_BACKUP_DIR_CHOICE: &str = "保存先のフォルダを選んでください";

fn app_data_dir<R: tauri::Runtime>(app_handle: &tauri::AppHandle<R>) -> Result<PathBuf, CmdError> {
    app_handle
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))
}

/// app data と backup_dir を読み、DB の Mutex を放してから返す（§43.8.2・§43.8.4。写す前に放す）
fn offsite_dirs<R: tauri::Runtime>(
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
) -> Result<(PathBuf, PathBuf), CmdError> {
    let backup_dir = {
        let conn = state
            .db
            .lock()
            .map_err(|error| CmdError::internal("DB接続エラー", error))?;
        get_backup_dir(&conn, app_handle)?
    };
    Ok((app_data_dir(app_handle)?, backup_dir))
}

/// DbError → CmdError::internal 変換ヘルパー
fn db_err(e: DbError) -> CmdError {
    CmdError::internal("データベース処理でエラーが発生しました", e)
}

fn terminal_restore_error(error: backup::RestoreError) -> CmdError {
    match error {
        backup::RestoreError::Recovered(message) => CmdError::restore_failed_recovered(&message),
        backup::RestoreError::Unrecoverable(message) => {
            CmdError::restore_failed_unrecoverable(
                "バックアップの復元に失敗し、DB接続の復旧もできませんでした。アプリを再起動してください",
                &message,
            )
        }
        backup::RestoreError::DurabilityUnknown(message) => {
            CmdError::restore_durability_unknown(
                "復元が完了したか確定できませんでした。アプリを再起動してください。",
                &message,
            )
        }
    }
}

fn handle_restore_failure(
    guard: &mut DbConnection,
    db_path: &std::path::Path,
    error: backup::RestoreError,
) -> CmdError {
    match error {
        backup::RestoreError::Recovered(error) => {
            // NO_CREATE 再接続のみ許可し、空DBを生成しない。
            match backup::open_existing_database(db_path.to_str().unwrap_or("")) {
                Ok(recovered) => {
                    *guard = recovered;
                    CmdError::restore_failed_recovered(&format!(
                        "バックアップの復元に失敗しました。現在のデータには戻しています: {error}"
                    ))
                }
                Err(recovery_error) => {
                    let detail = format!(
                        "同期巻き戻し後のDB再接続に失敗: restore={error}; reconnect={recovery_error}"
                    );
                    CmdError::restore_failed_unrecoverable(
                        "バックアップの復元に失敗し、DB接続の復旧もできませんでした。アプリを再起動してください",
                        &detail,
                    )
                }
            }
        }
        other => terminal_restore_error(other),
    }
}

// ---------------------------------------------------------------------------
// コマンド
// ---------------------------------------------------------------------------

/// 全設定を取得する（§43.3）
#[tauri::command]
#[specta::specta]
pub fn get_settings(state: State<AppState>) -> Result<Vec<AppSetting>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    Ok(biz::system_service::get_all_settings(&conn)?)
}

/// 設定値を更新する（§43.4）
#[tauri::command(async)]
#[specta::specta]
pub fn update_setting(
    state: State<AppState>,
    request: UpdateSettingRequest,
) -> Result<(), CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    biz::system_service::upsert_setting(&conn, &request.key, &request.value)?;
    Ok(())
}

/// 操作ログ一覧を取得する（§43.5）
#[tauri::command]
#[specta::specta]
pub fn list_logs(
    state: State<AppState>,
    query: LogQuery,
) -> Result<PaginatedResult<OperationLog>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    Ok(biz::system_service::list_operation_logs(
        &conn,
        query.page,
        query.per_page,
        query.operation_type.as_deref(),
        query.start_date.as_deref(),
        query.end_date.as_deref(),
    )?)
}

#[tauri::command]
#[specta::specta]
pub fn list_log_operation_types(state: State<AppState>) -> Result<Vec<String>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    Ok(biz::system_service::list_distinct_operation_types(&conn)?)
}

/// バックアップを作成する（§43.6）
#[tauri::command(async)]
#[specta::specta]
pub fn create_backup(
    state: State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<backup::BackupResult, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let backup_dir = get_backup_dir(&conn, &app_handle)?;
    create_backup_at(&conn, &backup_dir)
}

/// 続いている自動の控えの失敗（§43.7）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AutoBackupFailure {
    /// 続いている失敗の最初の時刻（YYYY-MM-DD HH:MM:SS）
    pub since: String,
    /// 最後の失敗の、画面に出せる文
    pub message: String,
}

/// 自動の控えの失敗の置き場。memory だけに置き、起動の直後の回が入れ直す
#[derive(Default)]
pub struct AutoBackupHealth(std::sync::Mutex<Option<AutoBackupFailure>>);

/// 自動の控えをとれない状態が続いていれば、その始まりと文を返す（§43.7）
#[tauri::command]
#[specta::specta]
pub fn get_auto_backup_failure(
    health: State<AutoBackupHealth>,
) -> Result<Option<AutoBackupFailure>, CmdError> {
    Ok(health.lock().clone())
}

impl AutoBackupHealth {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<AutoBackupFailure>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn record(&self, result: Result<bool, CmdError>) {
        let mut failure = self.lock();
        #[cfg(test)]
        let _ = backup::run_step_hook("record", Path::new(""));
        *failure = result.err().map(|error| AutoBackupFailure {
            since: failure.take().map_or_else(
                || chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                |previous| previous.since,
            ),
            message: error.message,
        });
    }
}

/// 自動の控えと USB メモリへの写しの時計を始める（71 MNT-01-D16）。間隔は、2 回目が動くことを test で見るための引数
pub(crate) fn start_auto_backup_timer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    interval: std::time::Duration,
) -> std::io::Result<()> {
    app.manage(AutoBackupHealth::default());
    std::thread::Builder::new()
        .name("auto-backup".to_string())
        .spawn(move || run_auto_backup_timer(&app, interval))
        .map(|_| ())
}

/// 時計の thread の中身。戻らない
fn run_auto_backup_timer<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    interval: std::time::Duration,
) {
    // 保存先が空の読取り機の drive でも、Windows の「disk がありません」の窓を出さない
    let _mode = offsite::error_mode_guard();
    loop {
        auto_backup_tick(app);
        std::thread::sleep(interval);
    }
}

/// 時計の 1 回分。控えをとり、DB の Mutex を放してから USB メモリへ写す。どこで panic しても戻り、次の回が動く
fn auto_backup_tick<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let mut step = "自動の控え";
    let ran = catch_unwind(AssertUnwindSafe(|| {
        let mut backup_dir = None;
        let result = run_auto_backup(app, &mut backup_dir);
        app.state::<AutoBackupHealth>().record(result);
        // 保存先を読めなかった回は、写す元が無い
        let Some(backup_dir) = backup_dir else { return };
        step = "PC の外の控え";
        // 失敗の種類は PC 側の状態の file が持つ。internal の失敗は CmdError が診断ログにも出す
        let _ = app_data_dir(app).and_then(|app_data| {
            offsite::check_offsite_backup(&app_data, &backup_dir).map_err(offsite_error)
        });
    }));
    if let Err(panic) = ran {
        tracing::error!(detail = panic_text(&*panic), "{step}の途中で panic");
    }
}

/// 読めた保存先は、控えの成否に依らず `dir` に入れて返す（写しが DB を持たずに済む）
fn run_auto_backup<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    dir: &mut Option<PathBuf>,
) -> Result<bool, CmdError> {
    let state = app.state::<AppState>();
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal(AUTO_BACKUP_FAILED, error))?;
    // guard の内側で受ける。外で受けると Mutex が poison になり、DB を使う command が全部止まる
    catch_unwind(AssertUnwindSafe(|| {
        let backup_dir = dir.insert(get_backup_dir(&conn, app)?);
        backup::check_auto_backup(&conn, backup_dir).map_err(|error| {
            match backup::pin_backup_dir(backup_dir) {
                Err(cause) => {
                    tracing::warn!(error = %error, "自動の控えの保存先を確かめられません");
                    backup_dir_error(cause)
                }
                Ok(_) => CmdError::internal(AUTO_BACKUP_FAILED, error),
            }
        })
    }))
    .unwrap_or_else(|panic| {
        let detail = format!("自動の控えの途中で panic: {}", panic_text(&*panic));
        Err(CmdError::internal(AUTO_BACKUP_FAILED, detail))
    })
}

/// panic の文（`&str` か `String`）を取り出す
fn panic_text(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("理由の文が無い panic")
}

/// 実効バックアップ保存先を取得する（§43.8.1）
///
/// `backup_path` 未設定時にアプリ既定フォルダ（`app_data/backups`）を利用者へ提示するための
/// 読み取り専用コマンド。既存ヘルパ `get_backup_dir` を呼ぶだけの薄いラッパー。
#[tauri::command(async)]
#[specta::specta]
pub fn get_effective_backup_dir(
    state: State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<String, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let backup_dir = get_backup_dir(&conn, &app_handle)?;
    Ok(backup_dir.to_string_lossy().to_string())
}

/// 今の店のデータについて、バックアップの画面が見せる値（§43.8.0）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct BackupScreenState {
    /// 最後の記録の時刻。バックアップの確かめと同じ関数で読む
    pub last_operation_at: Option<String>,
    /// 戻した後のバックアップの印（71 MNT-01-D17）
    pub restored_backup: Option<String>,
    /// 毎日の自動バックアップをとるか。時計と同じ関数で読む
    pub auto_backup: bool,
    /// 毎日とる時刻（HH:MM）。空か、時計が読めなければ無い
    pub backup_time: Option<String>,
}

/// 最後の記録の時刻、戻した後のバックアップの印、毎日の自動バックアップの決まりを返す（§43.8.0）
#[tauri::command(async)]
#[specta::specta]
pub fn get_backup_screen_state(state: State<AppState>) -> Result<BackupScreenState, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    Ok(BackupScreenState {
        last_operation_at: backup::last_operation_at(&conn).map_err(db_err)?,
        restored_backup: backup::restored_backup(&conn).map_err(db_err)?,
        auto_backup: backup::auto_backup_enabled(&conn).map_err(db_err)?,
        backup_time: backup::auto_backup_time(&conn)
            .map_err(db_err)?
            .map(|time| time.format("%H:%M").to_string()),
    })
}

/// バックアップ一覧を取得する（§43.8）
#[tauri::command(async)]
#[specta::specta]
pub fn list_backups(
    state: State<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<Vec<backup::BackupInfo>, CmdError> {
    list_backups_core(&state, &app_handle)
}

fn list_backups_core<R: tauri::Runtime>(
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
) -> Result<Vec<backup::BackupInfo>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let backup_dir = get_backup_dir(&conn, app_handle)?;
    let backups = backup::list_backups(&backup_dir)
        .map_err(|e| CmdError::internal("バックアップ一覧の取得でエラーが発生しました", e))?;
    // DB を放す前に掃除から外す。放した後だと、待っていた時計の掃除が先に消しうる
    for listed in &backups {
        backup::exempt_from_cleanup(Path::new(&listed.file_path));
    }
    Ok(backups)
}

/// 差してある USB メモリのバックアップの一覧（§43.8、71 §71.11.6a）。DB を使わない
#[tauri::command(async)]
#[specta::specta]
pub fn list_medium_backups() -> Result<Vec<backup::BackupInfo>, CmdError> {
    Ok(offsite::list_medium_backups())
}

/// 控えを変えずに確かめる（§43.8.5、71 §71.12）
///
/// DB を使わない。`quick_check` の間に画面を止めないよう main thread の外で動かす（§43.8.2 の「実行の thread」）。
#[tauri::command(async)]
#[specta::specta]
pub fn inspect_backup(request: InspectBackupRequest) -> Result<backup::BackupInspection, CmdError> {
    if request.backup_path.is_empty() {
        return Err(validation(UNREADABLE_BACKUP));
    }
    backup::exempt_from_cleanup(Path::new(&request.backup_path));
    backup::inspect_backup(Path::new(&request.backup_path)).map_err(|error| {
        tracing::warn!(error = %error, "控えの確かめに失敗");
        validation(UNREADABLE_BACKUP)
    })
}

// PC の外の控え（§43.8.2・§43.8.4・§43.8.6〜§43.8.8、71 §71.11）。
// どれも main thread の外で動かす（§43.8.2 の「実行の thread」）。MNT を呼ぶだけで規則を持たない

/// USB メモリを PC の外の控えの保存先として用意する（§43.8.2）
#[tauri::command(async)]
#[specta::specta]
pub fn prepare_offsite_medium(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    request: PrepareOffsiteMediumRequest,
) -> Result<offsite::OffsiteMediumView, CmdError> {
    prepare_offsite_medium_core(&state, &app_handle, request)
}

fn prepare_offsite_medium_core<R: tauri::Runtime>(
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
    request: PrepareOffsiteMediumRequest,
) -> Result<offsite::OffsiteMediumView, CmdError> {
    if request.selected_path.is_empty() {
        return Err(validation(NOT_REMOVABLE));
    }
    let (app_data, backup_dir) = offsite_dirs(state, app_handle)?;
    offsite::prepare_offsite_medium(&app_data, &backup_dir, Path::new(&request.selected_path))
        .map_err(offsite_error)
}

/// 「PC の外の控え」の card とホームの状態（§43.8.4）
#[tauri::command(async)]
#[specta::specta]
pub fn get_offsite_backup_status(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<offsite::OffsiteBackupStatus, CmdError> {
    let (app_data, backup_dir) = offsite_dirs(&state, &app_handle)?;
    Ok(offsite::offsite_status(
        &app_data,
        &backup_dir,
        chrono::Local::now().date_naive(),
    ))
}

/// 読めない記録を作り直す。先に backup を作る（§43.8.6）
#[tauri::command(async)]
#[specta::specta]
pub fn reset_offsite_state(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<offsite::OffsiteCheckResult, CmdError> {
    reset_offsite_state_core(&state, &app_handle)
}

fn reset_offsite_state_core<R: tauri::Runtime>(
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
) -> Result<offsite::OffsiteCheckResult, CmdError> {
    let backup_dir = {
        let conn = state
            .db
            .lock()
            .map_err(|error| CmdError::internal("DB接続エラー", error))?;
        let backup_dir = get_backup_dir(&conn, app_handle)?;
        // 作成に失敗したら作り直しを呼ばない（記録に触れない）。写像は §43.6 と共有
        create_backup_at(&conn, &backup_dir)?;
        backup_dir
    };
    let app_data = app_data_dir(app_handle)?;
    offsite::reset_offsite_state(&app_data, &backup_dir).map_err(offsite_error)
}

/// PC の外の控えをやめる。DB を使わない（§43.8.7）
#[tauri::command(async)]
#[specta::specta]
pub fn stop_offsite_backup(app_handle: tauri::AppHandle) -> Result<(), CmdError> {
    offsite::stop_offsite_backup(&app_data_dir(&app_handle)?).map_err(offsite_error)
}

/// 保存先に選ぼうとする folder を確かめる。DB を使わず、保存しない（§43.8.8）
#[tauri::command(async)]
#[specta::specta]
pub fn check_backup_dir_choice(request: BackupDirChoiceRequest) -> Result<(), CmdError> {
    if request.selected_path.is_empty() {
        return Err(validation(EMPTY_BACKUP_DIR_CHOICE));
    }
    offsite::check_backup_dir_choice(Path::new(&request.selected_path)).map_err(offsite_error)
}

/// 最後に受けた復元の番号と、その結果。結果が無いのは、途中で落ちたとき
type LastRestore = Option<(
    String,
    Option<Result<backup::RestoreBackupResult, CmdError>>,
)>;
static LAST_RESTORE: std::sync::Mutex<LastRestore> = std::sync::Mutex::new(None);

/// 同じ番号の復元は 1 回だけ動かし、もう一度来たら、持っている結果を返す（71 MNT-01-D19）。
/// Tauri は、画面が返事を読めないと、同じ要求をもう 1 度送る
fn restore_once(
    last: &std::sync::Mutex<LastRestore>,
    request_id: String,
    restore: impl FnOnce() -> Result<backup::RestoreBackupResult, CmdError>,
) -> Result<backup::RestoreBackupResult, CmdError> {
    // 初めから終わりまで持つので、1 回目が動いている間に来た物は、ここで待つ。poison でも中の番号を読む
    let mut last = last
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match &*last {
        Some((id, result)) if *id == request_id => {
            return result.clone().unwrap_or_else(|| {
                let detail = "同じ番号の復元が、結果を残さずに途中で落ちている".to_string();
                Err(terminal_restore_error(
                    backup::RestoreError::DurabilityUnknown(detail),
                ))
            });
        }
        _ => *last = Some((request_id.clone(), None)),
    }
    let result = restore();
    *last = Some((request_id, Some(result.clone())));
    result
}

/// バックアップから復元する（§43.9）
#[tauri::command(async)]
#[specta::specta]
pub fn restore_backup(
    state: State<AppState>,
    app_handle: tauri::AppHandle,
    request: RestoreBackupRequest,
) -> Result<backup::RestoreBackupResult, CmdError> {
    restore_backup_core(&LAST_RESTORE, &state, &app_handle, request)
}

fn restore_backup_core<R: tauri::Runtime>(
    last: &std::sync::Mutex<LastRestore>,
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
    request: RestoreBackupRequest,
) -> Result<backup::RestoreBackupResult, CmdError> {
    restore_once(last, request.request_id, || {
        run_restore(state, app_handle, &request.backup_path)
    })
}

/// 復元の 1 回の中身
///
/// DB接続の所有権を移転するため、Mutex内の接続をstd::mem::replaceで取り出す。
/// **? 演算子はreplace後に使用禁止** — dummy接続がguardに残るのを防ぐため。
fn run_restore<R: tauri::Runtime>(
    state: &AppState,
    app_handle: &tauri::AppHandle<R>,
    backup_path: &str,
) -> Result<backup::RestoreBackupResult, CmdError> {
    let app_data = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal("アプリデータの保存先を取得できませんでした", e))?;
    let db_path = app_data.join("inventory.db");
    let backup_path = std::path::Path::new(backup_path);

    // Mutex ロック取得
    let mut guard = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;

    // dummy接続を作成し、現在の接続を取り出す
    let dummy = match rusqlite::Connection::open_in_memory() {
        Ok(c) => c,
        Err(e) => {
            return Err(CmdError::internal(
                "復元準備中にデータベースへ接続できませんでした",
                e,
            ));
        }
    };
    let old_conn = std::mem::replace(&mut *guard, dummy);

    // ── ここ以降 ? 使用禁止 ── guard に dummy が入っている ──

    match backup::restore_backup(old_conn, backup_path, &db_path) {
        Ok((new_conn, result)) => {
            *guard = new_conn;
            Ok(result)
        }
        Err(error) => Err(handle_restore_failure(&mut guard, &db_path, error)),
    }
}

// ---------------------------------------------------------------------------
// テスト
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::db::system_repo;
    use crate::db::test_support::setup_test_db;
    use crate::mnt;
    use crate::mnt::backup as mnt_backup;
    use std::sync::Mutex;
    use tauri::Manager;

    fn app_state_for_test(conn: db::DbConnection) -> AppState {
        AppState {
            db: Mutex::new(conn),
        }
    }

    #[test]
    fn test_get_backup_dir_req901_d2_maps_db_error_to_internal() {
        // REQ-901 / MNT-01-D2 / Matrix C6
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let _failure = mnt_backup::fail_setting_read("backup_path");

        let error = get_backup_dir(&conn, app.handle()).unwrap_err();

        assert_eq!(error.kind, CmdErrorKind::Internal);
        assert_eq!(error.message, "データベース処理でエラーが発生しました");
        assert!(!error.message.contains("backup_path"));
        assert!(error.error_id.is_some());
    }

    #[test]
    fn test_get_settings_req905_cmd11() {
        // REQ-905 / CMD-11: 実 command が BIZ 経由で初期設定を返す。
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let settings = get_settings(app.state::<AppState>()).unwrap();

        assert!(!settings.is_empty(), "初期設定が1件以上存在するべき");
        let keys: Vec<&str> = settings.iter().map(|s| s.key.as_str()).collect();
        assert!(
            keys.contains(&"backup_enabled"),
            "backup_enabled が含まれるべき"
        );
    }

    #[test]
    fn test_update_setting_req905_cmd11() {
        // REQ-905 / CMD-11: 実 command の upsert を実 command で読み戻す。
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        update_setting(
            app.state::<AppState>(),
            UpdateSettingRequest {
                key: "stock_low_threshold".to_string(),
                value: "5".to_string(),
            },
        )
        .unwrap();
        let settings = get_settings(app.state::<AppState>()).unwrap();

        assert_eq!(
            settings
                .iter()
                .find(|setting| setting.key == "stock_low_threshold")
                .map(|setting| setting.value.as_str()),
            Some("5")
        );
    }

    #[test]
    fn test_list_logs_req902_pagination() {
        // REQ-902: ログ管理（操作ログ記録/一覧/自動削除）
        // Task: CMD-11
        // CMD-11: ページングパラメータの受け渡し
        let (_dir, conn) = setup_test_db();

        // テストデータ挿入
        for i in 0..5 {
            system_repo::insert_operation_log(
                &conn,
                &db::NewOperationLog {
                    operation_type: "test_op".to_string(),
                    summary: format!("テストログ{}", i),
                    detail_json: None,
                },
            )
            .unwrap();
        }
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let result = list_logs(
            app.state::<AppState>(),
            LogQuery {
                page: 1,
                per_page: 2,
                operation_type: None,
                start_date: None,
                end_date: None,
            },
        )
        .unwrap();
        assert_eq!(result.per_page, 2, "per_page=2");
        assert_eq!(result.page, 1, "page=1");
        assert!(result.items.len() <= 2, "1ページあたり2件以下");
        assert!(
            result.total_count >= 5,
            "合計5件以上（初期データ含む可能性）"
        );
    }

    #[test]
    fn test_list_logs_req902_filter() {
        // REQ-902: ログ管理（操作ログ記録/一覧/自動削除）
        // Task: CMD-11
        // CMD-11: operation_type フィルタ
        let (_dir, conn) = setup_test_db();

        system_repo::insert_operation_log(
            &conn,
            &db::NewOperationLog {
                operation_type: "backup_create".to_string(),
                summary: "テスト".to_string(),
                detail_json: None,
            },
        )
        .unwrap();
        system_repo::insert_operation_log(
            &conn,
            &db::NewOperationLog {
                operation_type: "product_create".to_string(),
                summary: "テスト".to_string(),
                detail_json: None,
            },
        )
        .unwrap();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let result = list_logs(
            app.state::<AppState>(),
            LogQuery {
                page: 1,
                per_page: 100,
                operation_type: Some("backup_create".to_string()),
                start_date: None,
                end_date: None,
            },
        )
        .unwrap();
        assert!(
            result
                .items
                .iter()
                .all(|l| l.operation_type == "backup_create"),
            "フィルタされた結果のみ返されるべき"
        );
        assert!(result.total_count >= 1, "1件以上ヒット");
    }

    #[test]
    fn test_list_log_operation_types_req902_cmd_calls_command() {
        // REQ-902 / UI-11c-D4 / CMD-11: 実 command が全ログ由来の候補を返す。
        let (_dir, conn) = setup_test_db();
        for operation_type in ["z_unknown", "backup_create", "z_unknown"] {
            system_repo::insert_operation_log(
                &conn,
                &db::NewOperationLog {
                    operation_type: operation_type.to_string(),
                    summary: "test".to_string(),
                    detail_json: None,
                },
            )
            .unwrap();
        }
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let result = list_log_operation_types(app.state::<AppState>()).unwrap();

        assert_eq!(
            result,
            vec!["backup_create".to_string(), "z_unknown".to_string()]
        );
    }

    #[test]
    fn test_create_backup_req901_d10_unpinnable_writes_nothing_and_names_cause() {
        // REQ-901 / MNT-01-D10 / 43 §43.6: 固定できない保存先には書かず、手動の backup は原因を固定の文で名指す
        let dir = tempfile::tempdir().unwrap();
        let (_db_dir, conn) = setup_test_db();
        let backup_dir = dir.path().join("backups");
        std::fs::create_dir_all(&backup_dir).unwrap();
        let old_date = (chrono::Local::now().date_naive() - chrono::Duration::days(10))
            .format("%Y%m%d")
            .to_string();
        let old = backup_dir.join(format!("inventory_backup_{old_date}_120000.db"));
        std::fs::write(&old, b"synthetic old backup").unwrap();
        let names = |dir: &std::path::Path| {
            let mut names: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let before = names(&backup_dir);
        {
            let _hook = mnt_backup::set_step_hook(|step, _| match step {
                "pin_to_volume" => Err("injected unpinnable".to_string()),
                _ => Ok(()),
            });
            assert_eq!(
                mnt_backup::pin_backup_dir(&backup_dir),
                Err(mnt_backup::BackupDirError::Unpinnable)
            );
            assert!(matches!(
                mnt_backup::create_backup(&conn, &backup_dir),
                Err(DbError::QueryFailed(_))
            ));
            assert!(mnt_backup::cleanup_old_backups(&backup_dir, 3).is_err());
            assert_eq!(names(&backup_dir), before, "書かない・消さない");

            let error = create_backup_at(&conn, &backup_dir).unwrap_err();
            assert_eq!(error.kind, CmdErrorKind::Validation);
            assert_eq!(
                error.message,
                "この保存先は PC の中の folder として確かめられません。PC の中の folder を選び直してください"
            );
            assert_eq!(names(&backup_dir), before);
        }

        // レジの SD の上: 見つけた folder の path と直し方を名指す
        let sd_root = tempfile::tempdir().unwrap();
        let [casio, model] = crate::io::REGISTER_SD_FOLDER;
        let sd_folder = sd_root.path().join(casio).join(model);
        std::fs::create_dir_all(&sd_folder).unwrap();
        let error = create_backup_at(&conn, &sd_root.path().join("backups")).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        assert_eq!(
            error.message,
            format!(
                "この保存先はレジの SD カードの上にあります（{} が見つかりました）。レジの SD の写しを PC に置いているなら、写しを drive の直下でなく folder の中へ移してください。そうでなければ「保存先を選ぶ」で PC の中の別の folder を選び直してください",
                sd_folder.display()
            )
        );
        assert!(!sd_root.path().join("backups").exists());

        // 書ける保存先は今までどおり作る
        let ok_dir = tempfile::tempdir().unwrap();
        let result = create_backup_at(&conn, &ok_dir.path().join("backups")).unwrap();
        assert!(result.size_bytes > 0);
    }

    #[test]
    fn test_inspect_backup_cmd_req901_maps_errors_to_validation() {
        // REQ-901 / 43 §43.8.5: 空の入力と MNT の失敗は validation の固定の文。DB を使わず kind を足さない
        let error = inspect_backup(InspectBackupRequest {
            backup_path: String::new(),
        })
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);

        let dir = tempfile::tempdir().unwrap();
        let garbage = dir.path().join("garbage.db");
        std::fs::write(&garbage, vec![0x5Au8; 4096]).unwrap();
        for path in [dir.path().join("missing.db"), garbage] {
            let error = inspect_backup(InspectBackupRequest {
                backup_path: path.to_string_lossy().into_owned(),
            })
            .unwrap_err();
            assert_eq!(error.kind, CmdErrorKind::Validation);
            assert_eq!(
                error.message,
                "このバックアップを読めませんでした。別のバックアップを選んでください。"
            );
            assert_eq!(error.error_id, None);
        }

        let (db_dir, conn) = setup_test_db();
        let backup = mnt_backup::create_backup(&conn, &db_dir.path().join("backups")).unwrap();
        let inspection = inspect_backup(InspectBackupRequest {
            backup_path: backup.file_path,
        })
        .unwrap();
        assert!(inspection.quick_check_ok && !inspection.newer_than_app);

        // DB の Mutex を取らない（State を受けない）、CmdErrorKind の値を足さない
        let file = syn::parse_file(include_str!("settings_cmd.rs")).unwrap();
        let command = file
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Fn(function) if function.sig.ident == "inspect_backup" => Some(function),
                _ => None,
            })
            .expect("inspect_backup command");
        let inputs: Vec<String> = command
            .sig
            .inputs
            .iter()
            .map(|input| match input {
                syn::FnArg::Typed(typed) => match typed.ty.as_ref() {
                    syn::Type::Path(path) => path.path.segments.last().unwrap().ident.to_string(),
                    _ => "other".to_string(),
                },
                syn::FnArg::Receiver(_) => "self".to_string(),
            })
            .collect();
        assert_eq!(inputs, ["InspectBackupRequest"]);
        let kinds = syn::parse_file(include_str!("mod.rs")).unwrap();
        let variants = kinds
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Enum(item) if item.ident == "CmdErrorKind" => Some(item.variants.len()),
                _ => None,
            })
            .unwrap();
        // 控えの確かめ・外の控えは自分の値を足していない（40 §5.3 の一覧の数）
        assert_eq!(variants, 12);
    }

    #[test]
    fn test_inspect_backup_cmd_req901_runs_off_main_thread() {
        // REQ-901 / 43 §43.8.2「実行の thread」: 待つ command は main thread で動かない
        let file = syn::parse_file(include_str!("settings_cmd.rs")).unwrap();
        // バックアップの画面が呼ぶ command。戻す間も、戻した直後に時計がとる間も、DB の Mutex を待つ
        let names = vec![
            "create_backup",
            "restore_backup",
            "list_backups",
            "list_medium_backups",
            "get_backup_screen_state",
            "get_effective_backup_dir",
            "update_setting",
            "inspect_backup",
            "prepare_offsite_medium",
            "get_offsite_backup_status",
            "reset_offsite_state",
            "stop_offsite_backup",
            "check_backup_dir_choice",
        ];
        for name in names {
            let command = file
                .items
                .iter()
                .find_map(|item| match item {
                    syn::Item::Fn(function) if function.sig.ident == name => Some(function),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name} が無い"));
            let async_attribute = command.attrs.iter().any(|attribute| {
                attribute.path().segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>()
                    == ["tauri", "command"]
                    && matches!(&attribute.meta, syn::Meta::List(list) if list.tokens.to_string() == "async")
            });
            assert!(
                async_attribute || command.sig.asyncness.is_some(),
                "{name} は #[tauri::command(async)] でない"
            );
        }
    }

    #[test]
    fn test_backup_screen_state_req901_time_is_what_the_timer_reads() {
        // REQ-901 / 43 §43.8.0: 毎日とるかと、とる時刻は、時計が読むとおりに返す
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let set = |key, value| {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            system_repo::upsert_setting(&conn, key, value).unwrap();
        };
        let screen = || get_backup_screen_state(app.state()).unwrap();
        for (saved, shown) in [
            ("16:00", Some("16:00")),
            ("9:00", Some("09:00")),
            ("", None),
            ("24:60", None),
            ("1600", None),
        ] {
            set("backup_time", saved);
            assert_eq!(screen().backup_time.as_deref(), shown, "{saved:?}");
        }
        assert!(screen().auto_backup);
        set("backup_enabled", "0");
        assert!(!screen().auto_backup);
        let state = app.state::<AppState>();
        state
            .db
            .lock()
            .unwrap()
            .execute("DELETE FROM app_settings WHERE key = 'backup_enabled'", [])
            .unwrap();
        assert!(!screen().auto_backup);
    }

    /// app data を一時 directory にした mock app と、その app data・既定の backup_dir
    fn offsite_app(
        conn: db::DbConnection,
    ) -> (
        tempfile::TempDir,
        tauri::App<tauri::test::MockRuntime>,
        PathBuf,
        PathBuf,
    ) {
        let data_dir = tempfile::tempdir().unwrap();
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().identifier = data_dir.path().to_string_lossy().to_string();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(context)
            .unwrap();
        let app_data = app.path().app_data_dir().unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let backup_dir = app_data.join("backups");
        (data_dir, app, app_data, backup_dir)
    }

    fn offsite_medium_root(base: &Path) -> PathBuf {
        let root = std::fs::canonicalize(base).unwrap().join("E");
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn test_offsite_cmd_req901_maps_errors_to_fixed_kinds() {
        // REQ-901 / 43 §43.8.2〜§43.8.8 のエラーの写像: message の文字列に依らず固定の kind と文
        let sd_folder = PathBuf::from("E:\\CASIO\\SR500_550_4000");
        let validation_cases = [
            (OffsiteError::NotRemovable, "USB メモリを選んでください（この場所は PC の外の控えに使えません）".to_string()),
            (
                OffsiteError::RegisterSd { sd_folder: sd_folder.clone() },
                format!("これはレジの SD カードです（{} が見つかりました）。控えは USB メモリに作ってください。USB メモリにレジの SD の写しを置いているなら、写しを drive の直下でなく folder の中へ移してください", sd_folder.display()),
            ),
            (OffsiteError::MarkerUnsupported, "この USB メモリは新しい版のアプリで用意されています。新しい版のアプリを入れてください".to_string()),
            (OffsiteError::Redirected, "この USB メモリの InventoryBackup フォルダは別の場所へのリンクのため使えません".to_string()),
            (OffsiteError::StateUnsupported, "PC の外の控えの記録は新しい版のアプリが書いたものです。新しい版のアプリを入れてください".to_string()),
            (OffsiteError::NoMediumAttached, "用意した USB メモリが差さっていません。USB メモリを差して「記録を作り直す」を押すか、使わないなら「PC の外の控えをやめる」を押してください".to_string()),
            (OffsiteError::BackupDirIsMediumFolder, "PC の中の保存先が、USB メモリの InventoryBackup フォルダと同じです。「保存先を選ぶ」で PC の中の別のフォルダを選び直してください".to_string()),
        ];
        for (error, message) in validation_cases {
            let mapped = offsite_error(error.clone());
            assert_eq!(mapped.kind, CmdErrorKind::Validation, "{error:?}");
            assert_eq!(mapped.message, message, "{error:?}");
        }
        let internal_cases = [
            (OffsiteError::StorageFull, "USB メモリの空きが足りません"),
            (OffsiteError::VerifyMismatch, "PC の外の控えを写せませんでした"),
            (OffsiteError::Io, "PC の外の控えを写せませんでした"),
            (OffsiteError::StateUnreadable, "PC の外の控えの記録を読めませんでした。「記録を作り直す」を押してください"),
            (OffsiteError::SourceUnverified, "PC の中の最新のバックアップを確かめられなかったため、PC の外へ写していません"),
            (OffsiteError::StopFailed, "PC の外の控えをやめる操作を終えられませんでした。「PC の外の控えをやめる」がまだ出ていれば、もう一度押してください"),
            (OffsiteError::StateResetFailed, "PC の外の控えの記録の作り直しを終えられませんでした。「記録を作り直す」がまだ出ていれば、もう一度押してください"),
        ];
        for (error, message) in internal_cases {
            let mapped = offsite_error(error.clone());
            assert_eq!(mapped.kind, CmdErrorKind::Internal, "{error:?}");
            assert_eq!(mapped.message, message, "{error:?}");
            assert!(mapped.error_id.is_some());
        }

        // 空の selected_path は validation
        let (_db_dir, conn) = setup_test_db();
        let (_data, app, _app_data, _backup_dir) = offsite_app(conn);
        let error = prepare_offsite_medium_core(
            &app.state::<AppState>(),
            app.handle(),
            PrepareOffsiteMediumRequest {
                selected_path: String::new(),
            },
        )
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        let error = check_backup_dir_choice(BackupDirChoiceRequest {
            selected_path: String::new(),
        })
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);

        // CmdErrorKind の値を足さない
        let kinds = syn::parse_file(include_str!("mod.rs")).unwrap();
        let variants = kinds
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Enum(item) if item.ident == "CmdErrorKind" => Some(item.variants.len()),
                _ => None,
            })
            .unwrap();
        // 控えの確かめ・外の控えは自分の値を足していない（40 §5.3 の一覧の数）
        assert_eq!(variants, 12);
    }

    #[test]
    fn test_reset_offsite_cmd_req901_creates_backup_before_reset() {
        // REQ-901 / 43 §43.8.6: 作り直しの前に backup を作り、作成の失敗では記録に触れない
        let (_db_dir, conn) = setup_test_db();
        let (data, app, app_data, backup_dir) = offsite_app(conn);
        let root = offsite_medium_root(data.path());
        let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
        mnt::offsite::prepare_offsite_medium(&app_data, &backup_dir, &root).unwrap();
        // PC の中の最新と同じ名前・size の写しを媒体に先に置く
        let earlier = {
            let conn = app.state::<AppState>();
            let conn = conn.db.lock().unwrap();
            mnt_backup::create_backup(&conn, &backup_dir).unwrap()
        };
        let earlier_name = "inventory_backup_20000101_000000.db";
        std::fs::rename(&earlier.file_path, backup_dir.join(earlier_name)).unwrap();
        std::fs::copy(
            backup_dir.join(earlier_name),
            root.join("InventoryBackup").join(earlier_name),
        )
        .unwrap();
        let state_file = app_data.join("offsite-backup.json");
        std::fs::write(&state_file, b"{ broken").unwrap();

        let result = reset_offsite_state_core(&app.state::<AppState>(), app.handle()).unwrap();
        match result {
            mnt::offsite::OffsiteCheckResult::Copied { file_name, .. } => {
                assert_ne!(file_name, earlier_name, "新しい backup を先に作って写す");
            }
            other => panic!("Copied でない: {other:?}"),
        }

        // 作成の失敗: 保存先の祖先にレジの SD の folder
        std::fs::write(&state_file, b"{ broken again").unwrap();
        let sd_base = data.path().join("sd");
        let [casio, model] = crate::io::REGISTER_SD_FOLDER;
        let sd_folder = sd_base.join(casio).join(model);
        std::fs::create_dir_all(&sd_folder).unwrap();
        {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            system_repo::upsert_setting(
                &conn,
                "backup_path",
                &sd_base.join("backups").to_string_lossy(),
            )
            .unwrap();
        }
        let error = reset_offsite_state_core(&app.state::<AppState>(), app.handle()).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        assert_eq!(
            error.message,
            format!(
                "この保存先はレジの SD カードの上にあります（{} が見つかりました）。レジの SD の写しを PC に置いているなら、写しを drive の直下でなく folder の中へ移してください。そうでなければ「保存先を選ぶ」で PC の中の別の folder を選び直してください",
                sd_folder.display()
            )
        );
        assert_eq!(std::fs::read(&state_file).unwrap(), b"{ broken again");
    }

    #[test]
    fn test_check_offsite_cmd_req901_releases_db_lock_before_copy() {
        // REQ-901 / 71 MNT-01-D16・§71.11.4: 写す間 DB の Mutex を持たず、始めに読んだ保存先から写し終える
        let (_db_dir, conn) = setup_test_db();
        let (data, app, app_data, default_dir) = offsite_app(conn);
        let root = offsite_medium_root(data.path());
        let medium = root.join("InventoryBackup");
        {
            let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
            mnt::offsite::prepare_offsite_medium(&app_data, &default_dir, &root).unwrap();
        }
        let app: &'static tauri::App<tauri::test::MockRuntime> = Box::leak(Box::new(app));
        app.manage(AutoBackupHealth::default());
        let set = |key: &str, value: &str| {
            let (key, value) = (key.to_string(), value.to_string());
            update_setting(app.state(), UpdateSettingRequest { key, value }).unwrap();
        };
        let (first, second) = (data.path().join("first"), data.path().join("second"));
        set("backup_time", "");
        set("backup_path", &first.to_string_lossy());
        let observed: std::rc::Rc<std::cell::RefCell<Vec<bool>>> = Default::default();
        let record = std::rc::Rc::clone(&observed);
        let next_dir = second.to_string_lossy().into_owned();
        let _media = mnt::offsite::set_test_media(vec![root.clone()], move |step| {
            if step == "before_copy" {
                let free = app.state::<AppState>().db.try_lock().is_ok();
                record.borrow_mut().push(free);
                if free {
                    // 写しの途中で保存先を替える
                    set("backup_path", &next_dir);
                }
            }
        });

        auto_backup_tick(app.handle());
        assert_eq!(
            *observed.borrow(),
            [true],
            "写す直前に DB の Mutex が放されている"
        );
        let first_names = official(&first);
        assert_eq!(first_names.len(), 1);
        assert_eq!(official(&medium), first_names);
        assert!(!second.exists());

        // 控えの名前は秒までなので、次の回と分ける
        std::thread::sleep(std::time::Duration::from_millis(1100));
        auto_backup_tick(app.handle());
        let second_names = official(&second);
        assert_eq!(second_names.len(), 1);
        assert_eq!(
            official(&medium),
            [first_names[0].clone(), second_names[0].clone()]
        );
        for (dir, name) in [(&first, &first_names[0]), (&second, &second_names[0])] {
            assert_eq!(
                std::fs::read(dir.join(name)).unwrap(),
                std::fs::read(medium.join(name)).unwrap()
            );
        }
        assert!(!default_dir.exists());
    }

    #[test]
    fn test_create_backup_req905() {
        // REQ-905: 設定管理（設定CRUD/エラー変換）
        // Task: CMD-11
        // CMD-11: バックアップ作成と BackupResult
        let (dir, conn) = setup_test_db();
        let backup_dir = dir.path().join("backups");

        let result = mnt_backup::create_backup(&conn, &backup_dir).unwrap();

        assert!(!result.file_name.is_empty(), "ファイル名が返されるべき");
        assert!(result.size_bytes > 0, "サイズが0より大きいべき");
        assert!(
            std::path::Path::new(&result.file_path).exists(),
            "ファイルが存在するべき"
        );
    }

    #[test]
    fn test_list_backups_req905() {
        // REQ-905: 設定管理（設定CRUD/エラー変換）
        // Task: CMD-11
        // CMD-11: バックアップ一覧取得
        let (dir, conn) = setup_test_db();
        let backup_dir = dir.path().join("backups");

        // バックアップ作成
        mnt_backup::create_backup(&conn, &backup_dir).unwrap();

        let list = mnt_backup::list_backups(&backup_dir).unwrap();
        assert_eq!(list.len(), 1, "1件のバックアップが返されるべき");
        assert!(!list[0].file_name.is_empty(), "ファイル名があるべき");
        assert!(!list[0].created_at.is_empty(), "日時があるべき");
    }

    #[test]
    fn test_restore_backup_req905_notfound_to_cmderror() {
        // REQ-905: 設定管理（設定CRUD/エラー変換）
        // Task: CMD-11
        // CMD-11: restore_backup に存在しないファイルを渡すと NotFound → CmdError 変換
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("main.db");
        let conn = db::init_database(db_path.to_str().unwrap()).unwrap();

        let nonexistent = dir.path().join("nonexistent.db");
        let result = backup::restore_backup(conn, &nonexistent, &db_path);

        assert!(result.is_err(), "存在しないファイルでエラーが返されるべき");
        // DbError::NotFound → CMD層で CmdError::internal に変換されることを検証
        let db_err_str = format!("{}", result.unwrap_err());
        assert!(
            db_err_str.contains("見つかりません"),
            "NotFoundメッセージが含まれるべき: {}",
            db_err_str
        );
    }

    #[test]
    fn test_restore_backup_req905_recovery_after_failure() {
        // REQ-905: 設定管理（設定CRUD/エラー変換）
        // Task: CMD-11
        // CMD-11: restore失敗後にDBファイルが復元されていることを確認
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("main.db");
        let conn = db::init_database(db_path.to_str().unwrap()).unwrap();

        // テストデータ挿入
        conn.execute(
            "INSERT INTO suppliers (name, created_at) VALUES ('復元テスト', '2026-01-01T00:00:00')",
            [],
        )
        .unwrap();

        let nonexistent = dir.path().join("nonexistent.db");
        // restore_backup は NotFound で失敗するが、DB接続は drop される（所有権移転）
        let _ = backup::restore_backup(conn, &nonexistent, &db_path);

        // DBファイルが復元されていれば再接続できるはず
        // （NotFoundの場合、rename前に早期returnするのでDBファイルはそのまま）
        let recovered = db::init_database(db_path.to_str().unwrap()).unwrap();
        let name: String = recovered
            .query_row("SELECT name FROM suppliers LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(name, "復元テスト", "元のデータがアクセス可能であるべき");
    }

    #[test]
    fn test_list_logs_req902_invalid_page_to_cmderror() {
        // REQ-902 / CMD-11 / SPEC-CMD11-IMPL-D4
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let cmd_err = list_logs(
            app.state::<AppState>(),
            LogQuery {
                page: 0,
                per_page: 10,
                operation_type: None,
                start_date: None,
                end_date: None,
            },
        )
        .unwrap_err();

        assert_eq!(cmd_err.kind, CmdErrorKind::Internal);
        assert_eq!(
            cmd_err.message,
            "データベースエラーが発生しました。もう一度お試しください"
        );
        assert!(!cmd_err.message.contains("page"));
        assert!(cmd_err.error_id.is_some());
    }

    #[test]
    fn test_restore_backup_req905_unrecoverable_message() {
        // REQ-905: 設定管理（設定CRUD/エラー変換）
        // Task: CMD-11
        // CMD-11: 復旧不能時の「再起動が必要」メッセージが CmdError に含まれることを検証
        // 実際の init_database 失敗は再現困難なため、エラーメッセージの構築を直接テスト
        let cmd_err =
            terminal_restore_error(backup::RestoreError::Unrecoverable("fixture".to_string()));
        assert_eq!(cmd_err.kind, CmdErrorKind::RestoreFailedUnrecoverable);
        assert!(
            cmd_err.message.contains("再起動"),
            "再起動メッセージが含まれるべき: {}",
            cmd_err.message
        );
    }

    #[test]
    fn test_restore_backup_req905_maps_all_failure_kinds_without_message_parsing() {
        // REQ-905 / MNT-01-D4 / Matrix F1, F2
        let recovered =
            terminal_restore_error(backup::RestoreError::Recovered("same message".to_string()));
        let fatal = terminal_restore_error(backup::RestoreError::Unrecoverable(
            "same message".to_string(),
        ));
        let unknown = terminal_restore_error(backup::RestoreError::DurabilityUnknown(
            "same message".to_string(),
        ));
        assert_eq!(recovered.kind, CmdErrorKind::RestoreFailedRecovered);
        assert_eq!(fatal.kind, CmdErrorKind::RestoreFailedUnrecoverable);
        assert_eq!(unknown.kind, CmdErrorKind::RestoreDurabilityUnknown);
        assert_eq!(
            unknown.message,
            "復元が完了したか確定できませんでした。アプリを再起動してください。"
        );
    }

    #[test]
    fn test_restore_backup_req905_b3_no_create_cmd_recovery_never_hides_missing_main() {
        // REQ-905 / MNT-01-D4 / Matrix B3
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("inventory.db");
        let mut dummy = rusqlite::Connection::open_in_memory().unwrap();
        let error = handle_restore_failure(
            &mut dummy,
            &missing,
            backup::RestoreError::Recovered("injected rollback result".to_string()),
        );
        assert_eq!(error.kind, CmdErrorKind::RestoreFailedUnrecoverable);
        assert!(error.message.contains("再起動"));
        assert!(!missing.exists(), "CMD recovery must use NO_CREATE open");
    }

    fn official(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|n| n.ends_with(".db"))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    type TimerApp = (
        tempfile::TempDir,
        tauri::App<tauri::test::MockRuntime>,
        PathBuf,
        PathBuf,
    );

    /// 定時の控えだけを切った mock app（ほかの設定は初めの値のまま。残す日数は 3）
    fn timer_app(conn: DbConnection) -> TimerApp {
        system_repo::upsert_setting(&conn, "backup_time", "").unwrap();
        tick_app(conn)
    }

    /// 時計を通さずに 1 回だけ動かす test の app。失敗の置き場は、時計の代わりにここで置く
    fn tick_app(conn: DbConnection) -> TimerApp {
        let made = offsite_app(conn);
        made.1.manage(AutoBackupHealth::default());
        made
    }

    /// 画面と同じ command で読む
    fn failure(app: &tauri::App<tauri::test::MockRuntime>) -> Option<AutoBackupFailure> {
        get_auto_backup_failure(app.state()).unwrap()
    }

    fn wait_for_backup(dir: &Path) {
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while official(dir).is_empty() {
            assert!(std::time::Instant::now() < limit, "控えができない");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// 正常な合成の控えを 1 本作り、names の名前で dirs に置く。元の 1 本は消す
    fn place_good_backups(
        app: &tauri::App<tauri::test::MockRuntime>,
        backup_dir: &Path,
        dirs: &[&Path],
        names: &[&str],
    ) {
        let state = app.state::<AppState>();
        let made = mnt_backup::create_backup(&state.db.lock().unwrap(), backup_dir).unwrap();
        for dir in dirs {
            for name in names {
                std::fs::copy(&made.file_path, dir.join(name)).unwrap();
            }
        }
        std::fs::remove_file(&made.file_path).unwrap();
    }

    fn inspect_ok(path: &Path) {
        let inspection = inspect_backup(InspectBackupRequest {
            backup_path: path.to_string_lossy().into_owned(),
        })
        .unwrap();
        assert!(inspection.quick_check_ok);
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_runs_at_start_and_again() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = offsite_app(conn);
        start_auto_backup_timer(app.handle().clone(), std::time::Duration::from_millis(20))
            .unwrap();
        let state = app.state::<AppState>();
        wait_for_backup(&backup_dir);
        {
            let _conn = state.db.lock().unwrap();
            for name in official(&backup_dir) {
                std::fs::remove_file(backup_dir.join(name)).unwrap();
            }
        }
        wait_for_backup(&backup_dir);
        assert_eq!(failure(&app), None);
        system_repo::upsert_setting(&state.db.lock().unwrap(), "backup_enabled", "0").unwrap();
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_same_thread_runs_again_after_panic_in_record() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = timer_app(conn);
        let handle = app.handle().clone();
        let (sender, records) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // 注入は thread ごとなので、2 度目の記録が届けば、panic した thread が次の回を動かしている
            let mut first = true;
            let _hook = mnt_backup::set_step_hook(move |step, _| {
                if step == "record" {
                    let _ = sender.send(());
                    if std::mem::take(&mut first) {
                        panic!("reason-record")
                    }
                }
                Ok(())
            });
            run_auto_backup_timer(&handle, std::time::Duration::from_millis(20));
        });
        for run in 1..=2 {
            let recorded = records.recv_timeout(std::time::Duration::from_secs(10));
            assert_eq!(recorded, Ok(()), "{run} 回目が動かない");
        }
        assert_eq!(official(&backup_dir).len(), 1);
        let state = app.state::<AppState>();
        system_repo::upsert_setting(&state.db.lock().unwrap(), "backup_enabled", "0").unwrap();
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_concurrent_runs_make_one_backup() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = timer_app(conn);
        let barrier = std::sync::Barrier::new(4);
        let handle = app.handle();
        let made: Vec<bool> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        run_auto_backup(handle, &mut None).unwrap()
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        assert_eq!(made.iter().filter(|made| **made).count(), 1);
        assert_eq!(official(&backup_dir).len(), 1);
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_waits_while_db_is_held() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = offsite_app(conn);
        let state = app.state::<AppState>();
        let guard = state.db.lock().unwrap();
        start_auto_backup_timer(app.handle().clone(), std::time::Duration::from_secs(60)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(official(&backup_dir).is_empty());
        assert!(failure(&app).is_none());
        drop(guard);
        wait_for_backup(&backup_dir);
        system_repo::upsert_setting(&state.db.lock().unwrap(), "backup_enabled", "0").unwrap();
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_stand_in_connection_writes_nothing() {
        let (_data, app, _app_data, backup_dir) =
            tick_app(rusqlite::Connection::open_in_memory().unwrap());
        auto_backup_tick(app.handle());
        assert!(failure(&app).is_some());
        assert!(!backup_dir.exists());
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_chosen_backup_survives_local_cleanup() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = timer_app(conn);
        let (chosen, other) = (
            "inventory_backup_20200101_010203.db",
            "inventory_backup_20200101_010204.db",
        );
        let listed = [
            "inventory_backup_20200101_010205.db",
            "inventory_backup_20200101_010206.db",
        ];
        place_good_backups(&app, &backup_dir, &[&backup_dir], &listed);
        // 名前を足す間、DB は放されていない（放すと、待っていた時計の掃除が先に消しうる）
        let held: std::rc::Rc<std::cell::RefCell<Vec<bool>>> = Default::default();
        {
            let (record, handle) = (std::rc::Rc::clone(&held), app.handle().clone());
            let _hook = mnt_backup::set_step_hook(move |step, _| {
                if step == "exempt" {
                    let state = handle.state::<AppState>();
                    let is_held = matches!(
                        state.db.try_lock(),
                        Err(std::sync::TryLockError::WouldBlock)
                    );
                    record.borrow_mut().push(is_held);
                }
                Ok(())
            });
            list_backups_core(&app.state::<AppState>(), app.handle()).unwrap();
        }
        assert_eq!(*held.borrow(), [true; 2]);
        // 一覧を出した後に置いた 2 本
        place_good_backups(&app, &backup_dir, &[&backup_dir], &[chosen, other]);
        inspect_ok(&backup_dir.join(chosen));
        auto_backup_tick(app.handle());
        assert_eq!(failure(&app), None);
        assert!(listed.iter().all(|name| backup_dir.join(name).exists()));
        assert!(backup_dir.join(chosen).exists());
        assert!(!backup_dir.join(other).exists());
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_chosen_backup_survives_medium_cleanup() {
        let (_db, conn) = setup_test_db();
        let (data, app, app_data, backup_dir) = timer_app(conn);
        let root = offsite_medium_root(data.path());
        let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
        mnt::offsite::prepare_offsite_medium(&app_data, &backup_dir, &root).unwrap();
        let medium = root.join("InventoryBackup");
        let (chosen, other) = (
            "inventory_backup_20200102_010203.db",
            "inventory_backup_20200102_010204.db",
        );
        place_good_backups(&app, &backup_dir, &[&backup_dir, &medium], &[chosen, other]);
        for day in 1..=29 {
            std::fs::write(
                medium.join(format!("inventory_backup_202002{day:02}_000000.db")),
                b"x",
            )
            .unwrap();
        }
        // 裏側が控えを数えるだけの所は、名前を組に足さない
        let today = chrono::Local::now().date_naive();
        mnt::offsite::offsite_status(&app_data, &backup_dir, today);
        inspect_ok(&medium.join(chosen));
        auto_backup_tick(app.handle());
        assert!(medium.join(chosen).exists() && !medium.join(other).exists());
        assert_eq!(official(&medium).len(), 31);
        assert!(backup_dir.join(chosen).exists() && !backup_dir.join(other).exists());
    }

    #[test]
    fn test_list_medium_backups_req901_d18_listed_survive_medium_cleanup() {
        // REQ-901 / MNT-01-D16・D18: 返した名は、30 本を超えても残る。一覧に出していない古い物は消える
        let (_db, conn) = setup_test_db();
        let (data, app, app_data, backup_dir) = timer_app(conn);
        let root = offsite_medium_root(data.path());
        let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
        mnt::offsite::prepare_offsite_medium(&app_data, &backup_dir, &root).unwrap();
        let medium = root.join("InventoryBackup");
        let listed = [
            "inventory_backup_20200104_010204.db",
            "inventory_backup_20200104_010203.db",
        ];
        let other = "inventory_backup_20200104_010205.db";
        place_good_backups(&app, &backup_dir, &[&medium], &listed);
        let found: Vec<String> = list_medium_backups()
            .unwrap()
            .into_iter()
            .map(|b| b.file_name)
            .collect();
        assert_eq!(found, listed);
        place_good_backups(&app, &backup_dir, &[&medium], &[other]);
        for day in 1..=29 {
            std::fs::write(
                medium.join(format!("inventory_backup_202002{day:02}_000000.db")),
                b"x",
            )
            .unwrap();
        }
        auto_backup_tick(app.handle());
        assert_eq!(failure(&app), None);
        assert!(listed.iter().all(|name| medium.join(name).exists()));
        assert!(!medium.join(other).exists());
        assert_eq!(official(&medium).len(), 32);
    }

    #[test]
    fn test_restore_mark_req901_d17_next_tick_takes_the_restored_content() {
        // REQ-901 / MNT-01-D17: 戻した後に、操作ログを書けなくても、DB を開き直しても、最初の回が戻した中身でとる。
        // 印に前の名が入ったバックアップへ戻しても、また 1 本とる。戻せなかった後は、印が変わらない
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inventory.db");
        let conn = db::init_database(path.to_str().unwrap()).unwrap();
        let (_data, app, _app_data, backup_dir) = timer_app(conn);
        let state = app.state::<AppState>();
        let run = |sql: &str| state.db.lock().unwrap().execute_batch(sql).unwrap();
        let supplier = |name: &str| {
            run(&format!(
                "INSERT INTO suppliers (name, created_at) VALUES ('{name}', '2026-12-26T00:00:00')"
            ));
        };
        let mark = || {
            let screen = get_backup_screen_state(app.state()).unwrap();
            // 最後の記録に、バックアップと復元の記録を入れない
            assert_eq!(
                screen.last_operation_at.as_deref(),
                Some("2026-12-26T09:00:00")
            );
            screen.restored_backup
        };
        let made = || official(&backup_dir);
        let wait = || std::thread::sleep(std::time::Duration::from_millis(1100));
        // 戻して、閉じて、開き直す
        let restore = |backup: &Path| {
            let mut guard = state.db.lock().unwrap();
            let empty = rusqlite::Connection::open_in_memory().unwrap();
            let result =
                mnt_backup::restore_backup(std::mem::replace(&mut *guard, empty), backup, &path)
                    .map(|_| ());
            *guard = db::open_existing_database(path.to_str().unwrap()).unwrap();
            result
        };
        // 自動を切ってあっても、とる
        run("UPDATE app_settings SET value = '0' WHERE key = 'backup_enabled'");
        supplier("戻した中身");
        run(
            "INSERT INTO operation_logs (operation_type, summary, created_at)
             VALUES ('product_update', 'ふつうの操作', '2026-12-26T09:00:00')",
        );
        let first = PathBuf::from(
            create_backup_at(&state.db.lock().unwrap(), &backup_dir)
                .unwrap()
                .file_path,
        );
        rusqlite::Connection::open(&first)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER no_log BEFORE INSERT ON operation_logs
                 WHEN NEW.operation_type = 'backup_restore'
                 BEGIN SELECT RAISE(ABORT, 'x'); END;",
            )
            .unwrap();
        assert_eq!(mark(), None);

        let mut chosen = first;
        for round in 1..=2 {
            supplier(&format!("消える {round}"));
            let before = made();
            restore(&chosen).unwrap();
            assert_eq!(mark().as_deref(), Some(""), "{round}");
            wait();
            auto_backup_tick(app.handle());
            assert_eq!(failure(&app), None, "{round}");
            let name = made().into_iter().find(|n| !before.contains(n)).unwrap();
            assert_eq!(mark(), Some(name.clone()), "{round}");
            assert_eq!(made().len(), before.len() + 1, "{round}");
            let names: String = rusqlite::Connection::open(backup_dir.join(&name))
                .unwrap()
                .query_row("SELECT group_concat(name) FROM suppliers", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(names, "戻した中身", "{round}");
            wait();
            auto_backup_tick(app.handle());
            assert_eq!(made().len(), before.len() + 1, "{round}: 次の回はとらない");
            // 次は、印に名が入った物へ戻す
            chosen = PathBuf::from(
                create_backup_at(&state.db.lock().unwrap(), &backup_dir)
                    .unwrap()
                    .file_path,
            );
        }

        let (before, kept) = (mark(), made());
        assert!(restore(&backup_dir.join("無い.db")).is_err());
        assert_eq!(mark(), before);
        wait();
        auto_backup_tick(app.handle());
        assert_eq!(made(), kept);
    }

    #[test]
    fn test_restore_once_req901_d19_same_number_runs_once() {
        // REQ-901 / MNT-01-D19: 同じ番号は 1 回だけ動かし、同じ結果を返す。動いている間に来た物は待つ。
        // 途中で落ちた番号は、分からないと返す。違う番号は動かす
        let last = Mutex::new(None);
        let done = |at: &str| {
            Ok(backup::RestoreBackupResult {
                backup_created_at: at.to_string(),
                missing_products: Vec::new(),
            })
        };
        let again = |id: &str| restore_once(&last, id.to_string(), || done("もう一度動いた"));
        let (started, wait_started) = std::sync::mpsc::channel();
        let (finish, wait_finish) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let last = &last;
            let first = scope.spawn(move || {
                restore_once(last, "1".to_string(), || {
                    started.send(()).unwrap();
                    wait_finish.recv().unwrap();
                    done("1 回目")
                })
            });
            wait_started.recv().unwrap();
            let second = scope.spawn(|| again("1"));
            std::thread::sleep(std::time::Duration::from_millis(200));
            let early = second.is_finished();
            finish.send(()).unwrap(); // 先に終わらせる。落ちた後に、1 回目を待ち続けない
            assert!(!early, "1 回目が済む前に返した");
            for run in [first, second] {
                assert_eq!(run.join().unwrap().unwrap().backup_created_at, "1 回目");
            }
        });

        let failed = || CmdError::restore_failed_recovered("戻せない");
        let id = |result: Result<_, CmdError>| result.unwrap_err().error_id.unwrap();
        let first = id(restore_once(&last, "2".to_string(), || Err(failed())));
        assert_eq!(id(again("2")), first);
        assert_eq!(again("3").unwrap().backup_created_at, "もう一度動いた");

        let died = catch_unwind(AssertUnwindSafe(|| {
            let _ = restore_once(&last, "4".to_string(), || panic!("probe"));
        }));
        assert!(died.is_err());
        for _ in 0..2 {
            assert_eq!(
                again("4").unwrap_err().kind,
                CmdErrorKind::RestoreDurabilityUnknown
            );
        }
        assert_eq!(again("5").unwrap().backup_created_at, "もう一度動いた");
    }

    #[test]
    fn test_restore_command_req901_d19_passes_the_number_of_the_request() {
        // REQ-901 / MNT-01-D19: command の口が、要求の番号を渡す。同じ要求の 2 回目は DB を動かさず、
        // 違う番号の要求は動かす
        let (_data, app, app_data, backup_dir) =
            offsite_app(rusqlite::Connection::open_in_memory().unwrap());
        let state = app.state::<AppState>();
        let path = app_data.join("inventory.db");
        *state.db.lock().unwrap() = db::init_database(path.to_str().unwrap()).unwrap();
        let chosen = create_backup_at(&state.db.lock().unwrap(), &backup_dir).unwrap();
        let last = Mutex::new(None);
        let restore = |id: &str| {
            let request = RestoreBackupRequest {
                backup_path: chosen.file_path.clone(),
                request_id: id.to_string(),
            };
            restore_backup_core(&last, &state, app.handle(), request).unwrap();
        };
        let suppliers = || {
            let conn = state.db.lock().unwrap();
            conn.query_row("SELECT COUNT(*) FROM suppliers", [], |row| row.get(0))
                .unwrap()
        };
        let add = || {
            let conn = state.db.lock().unwrap();
            conn.execute_batch(
                "INSERT INTO suppliers (name, created_at) VALUES ('後から', '2026-12-27T00:00:00')",
            )
            .unwrap();
        };
        let first: i64 = suppliers();
        add();
        restore("a");
        assert_eq!(suppliers(), first);
        add();
        restore("a");
        assert_eq!(suppliers(), first + 1, "同じ要求が、もう一度戻した");
        restore("b");
        assert_eq!(suppliers(), first);
    }

    #[test]
    fn test_create_backup_req901_other_failures_say_so_in_plain_words() {
        // REQ-901 / 43 §43.6: 保存先が原因でない失敗（空きが無いなど）も、店の人が読める文にする
        let (dir, conn) = setup_test_db();
        let _hook = mnt_backup::set_step_hook(|step, _| match step {
            "vacuumed" => Err("database or disk is full".to_string()),
            _ => Ok(()),
        });
        let error = create_backup_at(&conn, &dir.path().join("backups")).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Internal);
        assert_eq!(
            error.message,
            "バックアップをとれませんでした。パソコンの空きが少ないと、とれないことがあります。"
        );
        assert!(error.error_id.is_some());
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_failure_keeps_first_time_then_clears() {
        let (_db, conn) = setup_test_db();
        let (_data, app, app_data, backup_dir) = timer_app(conn);
        std::fs::write(&backup_dir, b"not a folder").unwrap();
        auto_backup_tick(app.handle());
        let first = failure(&app).unwrap();
        chrono::NaiveDateTime::parse_from_str(&first.since, "%Y-%m-%d %H:%M:%S").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        auto_backup_tick(app.handle());
        assert_eq!(failure(&app).unwrap().since, first.since);
        {
            // 原因が変われば、文だけが新しくなる
            let _failure = mnt_backup::fail_setting_read("backup_path");
            auto_backup_tick(app.handle());
        }
        let changed = failure(&app).unwrap();
        assert_eq!(changed.since, first.since);
        assert_ne!(changed.message, first.message);
        std::fs::remove_file(&backup_dir).unwrap();
        auto_backup_tick(app.handle());
        assert_eq!(failure(&app), None);
        assert_eq!(official(&backup_dir).len(), 1);
        // USB メモリへの写しの失敗は、ここに入れない
        std::fs::write(app_data.join("offsite-backup.json"), b"{").unwrap();
        assert!(mnt::offsite::check_offsite_backup(&app_data, &backup_dir).is_err());
        auto_backup_tick(app.handle());
        assert_eq!(failure(&app), None);
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_failure_names_the_folder_cause() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, _backup_dir) = timer_app(conn);
        let _hook = mnt_backup::set_step_hook(|step, _| match step {
            "pin_to_volume" => Err("probe".to_string()),
            _ => Ok(()),
        });
        auto_backup_tick(app.handle());
        assert_eq!(
            failure(&app).unwrap().message,
            "この保存先は PC の中の folder として確かめられません。PC の中の folder を選び直してください"
        );
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_panic_anywhere_leaves_next_run_usable() {
        // (区間, その区間の観測点, 何回目に panic させるか, 控えの失敗として読めるか)
        let sections = [
            ("保存先の読取り", "backup_path", 1, true),
            ("控えの作業名の前", "pinned", 1, true),
            ("控えの作業名の後", "vacuumed", 1, true),
            ("控えの公開の後", "sync_parent", 1, true),
            ("PC の中の掃除（組の lock の中）", "exempt", 1, true),
            ("結果の記録（失敗の置き場の lock の中）", "record", 1, false),
            ("USB メモリの lock の中", "medium:lock_acquired", 1, false),
            ("写す前", "medium:before_copy", 1, false),
            ("写しの公開の前", "medium:before_publish", 1, false),
            ("USB メモリの掃除（組の lock の中）", "exempt", 2, false),
        ];
        for (section, point, nth, is_local) in sections {
            let (_db, conn) = setup_test_db();
            let (data, app, app_data, backup_dir) = timer_app(conn);
            let root = offsite_medium_root(data.path());
            {
                let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
                mnt::offsite::prepare_offsite_medium(&app_data, &backup_dir, &root).unwrap();
            }
            let (_, logs) = crate::test_tracing::capture(|| {
                let seen = std::cell::Cell::new(0);
                let hit = move |at: &str| {
                    seen.set(seen.get() + usize::from(at == point));
                    if at == point && seen.get() == nth {
                        if point == "vacuumed" {
                            // 文が String でなく &str になる panic
                            panic!("reason-vacuumed")
                        }
                        panic!("reason-{point}")
                    }
                };
                let hit_medium = hit.clone();
                let _hook = mnt_backup::set_step_hook(move |step, path| {
                    hit(if step == "read_setting" {
                        path.to_str().unwrap()
                    } else {
                        step
                    });
                    Ok(())
                });
                let _media = mnt::offsite::set_test_media(vec![root.clone()], move |step| {
                    hit_medium(&format!("medium:{step}"))
                });
                auto_backup_tick(app.handle());
            });
            assert!(
                logs.contains(&format!("reason-{point}")),
                "{section}: 理由が log に無い"
            );
            let on_medium = point.starts_with("medium:") || nth == 2;
            for (step, expected) in [("自動の控え", !on_medium), ("PC の外の控え", on_medium)]
            {
                assert_eq!(
                    logs.contains(&format!("{step}の途中で panic")),
                    expected,
                    "{section}: 控えと写しのどちらかが log で分からない"
                );
            }
            assert_eq!(
                failure(&app).map(|failure| failure.message),
                is_local.then(|| "自動のバックアップをとれませんでした".to_string()),
                "{section}"
            );
            if point == "medium:before_copy" {
                assert!(
                    official(&root.join("InventoryBackup")).is_empty(),
                    "{section}"
                );
            }
            // 普段の保存と読取り
            let request = UpdateSettingRequest {
                key: "backup_time".into(),
                value: String::new(),
            };
            update_setting(app.state(), request).unwrap_or_else(|e| panic!("{section}: {e:?}"));
            assert!(get_settings(app.state()).is_ok(), "{section}");
            // 次の回
            let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
            let reads = std::rc::Rc::new(std::cell::Cell::new(0));
            let seen = std::rc::Rc::clone(&reads);
            let _hook = mnt_backup::set_step_hook(move |_, path| {
                seen.set(seen.get() + usize::from(path == Path::new("backup_path")));
                Ok(())
            });
            auto_backup_tick(app.handle());
            assert_eq!(reads.get(), 1, "{section}: DB を持つのは 1 回に 1 度");
            assert_eq!(failure(&app), None, "{section}");
            assert_eq!(official(&backup_dir).len(), 1, "{section}");
            assert_eq!(
                official(&root.join("InventoryBackup")),
                official(&backup_dir),
                "{section}"
            );
            // 控えの確かめ
            inspect_ok(&backup_dir.join(&official(&backup_dir)[0]));
        }
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_unreadable_dir_setting_makes_no_backup() {
        let (_db, conn) = setup_test_db();
        let (_data, app, _app_data, backup_dir) = timer_app(conn);
        let _failure = mnt_backup::fail_setting_read("backup_path");
        auto_backup_tick(app.handle());
        assert_eq!(
            failure(&app).unwrap().message,
            "データベース処理でエラーが発生しました"
        );
        assert!(!backup_dir.exists());
        let source = include_str!("../lib.rs");
        assert!(
            source.find("app.manage(AppState {").unwrap()
                < source.find("start_auto_backup_timer").unwrap()
        );
        let source: String = source.split_whitespace().collect();
        assert!(source.contains(
            "start_auto_backup_timer(app.handle().clone(),std::time::Duration::from_secs(60),"
        ));
        // guard は Windows でだけ効くので、source で見る（この文字列自身に当たらないよう分けて書く）
        let timer: String = include_str!("settings_cmd.rs").split_whitespace().collect();
        assert!(timer.contains(concat!("let_mode=offsite::error_mode", "_guard();loop{")));
    }

    #[test]
    fn test_auto_backup_timer_req901_d16_medium_copy_runs_after_local_failure() {
        let (_db, conn) = setup_test_db();
        let (data, app, app_data, backup_dir) = timer_app(conn);
        let root = offsite_medium_root(data.path());
        let _media = mnt::offsite::set_test_media(vec![root.clone()], |_| {});
        mnt::offsite::prepare_offsite_medium(&app_data, &backup_dir, &root).unwrap();
        let old = "inventory_backup_20200103_020305.db";
        place_good_backups(&app, &backup_dir, &[&backup_dir], &[old]);
        assert!(official(&root.join("InventoryBackup")).is_empty());
        let _hook = mnt_backup::set_step_hook(|step, _| {
            if step == "vacuumed" {
                Err("probe".into())
            } else {
                Ok(())
            }
        });
        auto_backup_tick(app.handle());
        assert_eq!(
            failure(&app).unwrap().message,
            "自動のバックアップをとれませんでした"
        );
        assert_eq!(official(&root.join("InventoryBackup")), [old]);
    }
}
