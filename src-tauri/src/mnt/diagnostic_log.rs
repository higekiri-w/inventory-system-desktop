//! MNT-04: アプリケーション診断ログ
//!
//! docs/function-design/70-mnt-diagnostic-log.md に基づく実装。
//! tracing 基盤の初期化とログファイルのクリーンアップを提供する。

use chrono::{DateTime, FixedOffset};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::{format::Writer, time::FormatTime};

// ---------------------------------------------------------------------------
// 型定義
// ---------------------------------------------------------------------------

/// 診断ログの設定
///
/// §70.3 DiagnosticLogConfig
#[derive(Debug, Clone)]
pub struct DiagnosticLogConfig {
    /// ログファイルの保存ディレクトリ
    pub log_dir: PathBuf,
    /// 保持日数（デフォルト: 30）
    pub retention_days: u32,
    /// ファイル名プレフィックス（デフォルト: "app"）
    pub file_prefix: String,
}

/// 診断ログ初期化エラー
///
/// §70.3 DiagnosticLogError
/// BizError / DbError とは独立。ログ初期化は DB 接続より前に実行されるため。
#[derive(Debug)]
pub enum DiagnosticLogError {
    /// logs/ ディレクトリの作成失敗
    DirectoryCreationFailed(String),
    /// tracing-subscriber の初期化失敗
    SubscriberInitFailed(String),
}

impl std::fmt::Display for DiagnosticLogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiagnosticLogError::DirectoryCreationFailed(msg) => {
                write!(f, "ログディレクトリ作成失敗: {}", msg)
            }
            DiagnosticLogError::SubscriberInitFailed(msg) => {
                write!(f, "ログサブスクライバー初期化失敗: {}", msg)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// 行の時刻の時計。初期化の時に覚えた、このパソコンのずれを足す（MNT-04-D2）
#[derive(Clone, Copy)]
struct Clock(FixedOffset);

impl Clock {
    /// panic の hook の中でも呼ぶので、panic しない取り方だけを使う
    fn now(self) -> Option<DateTime<FixedOffset>> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let utc = DateTime::from_timestamp(i64::try_from(now.as_secs()).ok()?, now.subsec_nanos())?;
        Some(utc.with_timezone(&self.0))
    }
}

impl FormatTime for Clock {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(w, "{}", self.now().ok_or(std::fmt::Error)?.to_rfc3339())
    }
}

/// tracing-appender がその時に書いている file の名。日は世界標準時で替わる（MNT-04-D2）
fn log_file_name(prefix: &str, now: DateTime<FixedOffset>) -> String {
    format!("{prefix}.{}", now.to_utc().format("%Y-%m-%d"))
}

/// panic の時刻・版・場所の 1 行を、診断ログの file に足す hook を置く（MNT-04-D3）
///
/// hook の中でもう一度 panic するとアプリごと止まるので、tracing を通さず、失敗は捨てる。
fn set_panic_hook(config: &DiagnosticLogConfig, clock: Clock, version: &str) {
    let (config, version) = (config.clone(), version.to_string());
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let (Some(now), Some(at)) = (clock.now(), info.location()) {
            let line = format!("{} ERROR panic {version} {at}\n", now.to_rfc3339());
            let file = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(config.log_dir.join(log_file_name(&config.file_prefix, now)));
            if let Ok(mut file) = file {
                let _ = file.write_all(line.as_bytes());
            }
        }
        before(info);
    }));
}

/// tracing 基盤を初期化し、ファイルへのログ出力を開始する
///
/// §70.4 init_diagnostics
/// アプリ起動シーケンスの最初（setup hook 内）に呼ばれる。
pub fn init_diagnostics(
    config: &DiagnosticLogConfig,
    version: &str,
) -> Result<(), DiagnosticLogError> {
    // 1. 時計と panic の hook。後の手順が失敗しても、panic の行は残せる
    let clock = Clock(*chrono::Local::now().offset());
    set_panic_hook(config, clock, version);

    // 2. ディレクトリ作成
    std::fs::create_dir_all(&config.log_dir).map_err(|e| {
        DiagnosticLogError::DirectoryCreationFailed(format!("{}: {}", config.log_dir.display(), e))
    })?;

    // 3. 日次ローテーションのファイルアペンダー。`rolling::daily` は、当日の file を開けないと panic する
    let file_appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(&config.file_prefix)
        .build(&config.log_dir)
        .map_err(|e| DiagnosticLogError::SubscriberInitFailed(e.to_string()))?;

    // 4. サブスクライバー構築
    use tracing_subscriber::{fmt, EnvFilter};
    // RUST_LOG 環境変数が設定されていればそちらを優先。未設定時は INFO デフォルト。
    // トラブル調査時: RUST_LOG=inventory_system_tauri_scaffold_lib=debug で起動
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("inventory_system_tauri_scaffold_lib=info"));

    let subscriber = fmt()
        .with_writer(file_appender)
        .with_ansi(false)
        .with_target(true)
        .with_timer(clock)
        .with_env_filter(filter)
        .finish();

    // 5. グローバルサブスクライバー登録
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|e| DiagnosticLogError::SubscriberInitFailed(e.to_string()))?;

    // 6. 初期化完了ログ
    tracing::info!("診断ログ初期化完了");

    Ok(())
}

/// 指定日数を超過した古いログファイルを削除する
///
/// §70.5 cleanup_old_log_files
/// アプリ起動時に呼ばれる（ログ初期化の後）。
pub fn cleanup_old_log_files(config: &DiagnosticLogConfig) -> Result<u32, std::io::Error> {
    let today = chrono::Local::now().date_naive();
    let entries = match std::fs::read_dir(&config.log_dir) {
        Ok(entries) => entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Vec<_>>(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    Ok(cleanup_log_entries(config, today, entries))
}

fn cleanup_log_entries<I>(config: &DiagnosticLogConfig, today: chrono::NaiveDate, entries: I) -> u32
where
    I: IntoIterator<Item = std::io::Result<PathBuf>>,
{
    let mut deleted_count = 0u32;
    for entry in entries {
        let path = match entry {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(
                    path = %config.log_dir.display(),
                    error = %error,
                    "診断ログエントリの走査に失敗（継続）"
                );
                continue;
            }
        };
        let file_name = match path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        {
            Some(name) => name,
            None => {
                tracing::warn!(path = %path.display(), "診断ログファイル名のUTF-8変換に失敗（継続）");
                continue;
            }
        };

        // ファイル名パターン: {prefix}.YYYY-MM-DD
        let date_str = match extract_date_from_filename(&file_name, &config.file_prefix) {
            Some(d) => d,
            None => continue,
        };

        let file_date = match chrono::NaiveDate::parse_from_str(&date_str, "%Y-%m-%d") {
            Ok(d) => d,
            Err(error) => {
                tracing::warn!(file = %file_name, error = %error, "診断ログ日付の解析に失敗（継続）");
                continue;
            }
        };

        let age_days = (today - file_date).num_days();
        if age_days > config.retention_days as i64 {
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!(
                    file = %file_name,
                    error = %e,
                    "古いログファイルの削除に失敗"
                );
            } else {
                deleted_count += 1;
            }
        }
    }

    deleted_count
}

/// ファイル名から日付部分を抽出する
///
/// `{prefix}.YYYY-MM-DD` パターンに一致する場合のみ Some を返す。
fn extract_date_from_filename(filename: &str, prefix: &str) -> Option<String> {
    // tracing-appender の命名: "{prefix}.YYYY-MM-DD"
    let expected_prefix = format!("{}.", prefix);
    let date_part = filename.strip_prefix(&expected_prefix)?;

    // YYYY-MM-DD 形式チェック（10文字）
    if date_part.len() != 10 {
        return None;
    }

    // 簡易フォーマットチェック: NNNN-NN-NN
    let bytes = date_part.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i == 4 || i == 7 {
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
    }

    Some(date_part.to_string())
}

// ---------------------------------------------------------------------------
// テスト
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// panic の文に入れる、見本の商品の名
    const NAME: &str = "見本の毛糸";
    const VERSION: &str = "9.8.7";
    const CASE: &str = "DIAGNOSTIC_LOG_TEST_CASE";
    const DIR: &str = "DIAGNOSTIC_LOG_TEST_DIR";

    /// 登録も hook もプロセスに 1 つなので、同じ試験を子のプロセスで呼び直す。
    /// 子なら場合の名と設定を返す
    fn child() -> Option<(String, DiagnosticLogConfig)> {
        let config = DiagnosticLogConfig {
            log_dir: std::env::var_os(DIR)?.into(),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };
        Some((std::env::var(CASE).unwrap(), config))
    }

    /// 子が終わりまで動いたことを見て、その標準のエラー出力を返す
    fn run_child(test: &str, case: &str, log_dir: &std::path::Path) -> String {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg(format!("mnt::diagnostic_log::tests::{test}"))
            .env(CASE, case)
            .env(DIR, log_dir)
            .env_remove("RUST_LOG")
            .output()
            .unwrap();
        let [stdout, stderr] =
            [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned());
        assert!(
            out.status.success() && stdout.contains("1 passed") && stdout.contains("子の終わり"),
            "{test}（{case}）の子: {}\n{stdout}\n{stderr}",
            out.status
        );
        stderr
    }

    fn panic_in_thread() {
        let thread = std::thread::spawn(|| panic!("無い: {NAME}"));
        assert!(thread.join().is_err());
    }

    /// 出来た file は 1 つだけで、掃除が見る名。その行を返す
    fn only_file(dir: &std::path::Path) -> Vec<String> {
        let files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        let name = files[0].file_name().into_string().unwrap();
        assert!(
            extract_date_from_filename(&name, "app").is_some(),
            "掃除が見ない名: {name}"
        );
        let text = std::fs::read_to_string(files[0].path()).unwrap();
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn test_init_req700_unwritable_log_never_stops_the_app() {
        // REQ-700 / REQ-702・MNT-04-D3: ログを書けなくても、失敗を返すだけで、panic の後も続く
        if let Some((case, config)) = child() {
            let blocked = match case.as_str() {
                "当日の file" => {
                    let now = chrono::Local::now().fixed_offset();
                    config.log_dir.join(log_file_name("app", now))
                }
                _ => config.log_dir.clone(),
            };
            if case == "folder" {
                std::fs::write(&blocked, "").unwrap();
            } else {
                std::fs::create_dir_all(&blocked).unwrap();
            }
            assert!(init_diagnostics(&config, VERSION).is_err());
            panic_in_thread();
            assert!(std::panic::catch_unwind(|| panic!("無い: {NAME}")).is_err());
            println!("子の終わり");
            return;
        }
        for case in ["当日の file", "folder"] {
            let dir = tempfile::tempdir().unwrap();
            run_child(
                "test_init_req700_unwritable_log_never_stops_the_app",
                case,
                &dir.path().join("logs"),
            );
        }
    }

    #[test]
    fn test_init_req700_panic_leaves_time_version_and_place() {
        // REQ-700 / MNT-04-D3: 時刻・版・場所の 1 行だけが残る。文は、前から在る hook だけが出す
        if let Some((case, config)) = child() {
            if case == "登録ずみ" {
                tracing::subscriber::set_global_default(tracing_subscriber::fmt().finish())
                    .unwrap();
            }
            let result = init_diagnostics(&config, VERSION);
            assert_eq!(result.is_err(), case == "登録ずみ", "{result:?}");
            panic_in_thread();
            println!("子の終わり");
            return;
        }
        let shape = regex::Regex::new(&format!(
            r"^\d{{4}}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?[+-]\d\d:\d\d ERROR panic {} {}:\d+:\d+$",
            regex::escape(VERSION),
            regex::escape(file!())
        ))
        .unwrap();
        for case in ["ふつう", "登録ずみ"] {
            let dir = tempfile::tempdir().unwrap();
            let stderr = run_child(
                "test_init_req700_panic_leaves_time_version_and_place",
                case,
                dir.path(),
            );
            assert!(stderr.contains(NAME), "前から在る hook の文: {stderr}");
            let lines = only_file(dir.path());
            let found = lines.iter().filter(|line| shape.is_match(line)).count();
            assert_eq!(found, 1, "{case}: {lines:?}");
            assert!(!lines.concat().contains(NAME), "{case}: {lines:?}");
        }
    }

    #[test]
    fn test_init_req700_all_lines_use_the_pc_clock_and_one_file() {
        // REQ-700 / MNT-04-D2: tracing の行と panic の行が、同じ時計で、同じ file に、起きた順に入る
        if let Some((_, config)) = child() {
            init_diagnostics(&config, VERSION).unwrap();
            tracing::warn!("panic の前");
            panic_in_thread();
            tracing::warn!("panic の後");
            println!("子の終わり");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        run_child(
            "test_init_req700_all_lines_use_the_pc_clock_and_one_file",
            "ふつう",
            dir.path(),
        );
        let lines = only_file(dir.path());
        let expected = [
            "診断ログ初期化完了",
            "panic の前",
            " ERROR panic ",
            "panic の後",
        ];
        assert_eq!(lines.len(), expected.len(), "{lines:?}");
        let now = chrono::Local::now();
        for (line, part) in lines.iter().zip(expected) {
            assert!(line.contains(part), "順: {lines:?}");
            let time = line.split(' ').next().unwrap();
            // 世界標準時の PC では `+00:00`。`Z` は、時計を通っていない
            assert!(time.ends_with(&now.format("%:z").to_string()), "{line}");
            let age = now.signed_duration_since(DateTime::parse_from_rfc3339(time).unwrap());
            assert!((0..60).contains(&age.num_seconds()), "{line}");
        }
    }

    #[test]
    fn test_log_file_name_req700_is_the_utc_day() {
        // REQ-700 / MNT-04-D2: 日本では、朝 9 時に次の日の file へ替わる
        for (now, name) in [
            ("2026-12-31T08:59:59+09:00", "app.2026-12-30"),
            ("2026-12-31T09:00:00+09:00", "app.2026-12-31"),
        ] {
            let now = DateTime::parse_from_rfc3339(now).unwrap();
            assert_eq!(log_file_name("app", now), name);
        }
    }

    #[test]
    fn test_extract_date_req700_valid() {
        // REQ-700: 診断ログ
        // §70.8: ファイル名から日付を正しく抽出
        assert_eq!(
            extract_date_from_filename("app.2026-04-13", "app"),
            Some("2026-04-13".to_string())
        );
    }

    #[test]
    fn test_extract_date_req700_wrong_prefix() {
        // REQ-700: 診断ログ
        // §70.8: プレフィックス不一致はNone
        assert_eq!(extract_date_from_filename("other.2026-04-13", "app"), None);
    }

    #[test]
    fn test_extract_date_req700_no_date() {
        // REQ-700: 診断ログ
        // §70.8: 日付部分がないファイル名はNone
        assert_eq!(extract_date_from_filename("app.log", "app"), None);
    }

    #[test]
    fn test_extract_date_req700_invalid_format() {
        // REQ-700: 診断ログ
        // §70.8: 不正な日付フォーマットはNone
        assert_eq!(extract_date_from_filename("app.2026-4-13", "app"), None);
        assert_eq!(extract_date_from_filename("app.20260413", "app"), None);
    }

    #[test]
    fn test_cleanup_req700_deletes_old_files() {
        // REQ-700: 診断ログ
        // §70.8: 31日前のファイルを作成し、cleanup後に削除されていること
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };

        // 31日前のファイル
        let old_date = chrono::Local::now().date_naive() - chrono::Duration::days(31);
        let old_name = format!("app.{}", old_date.format("%Y-%m-%d"));
        std::fs::write(dir.path().join(&old_name), "old log").unwrap();

        let deleted = cleanup_old_log_files(&config).unwrap();
        assert_eq!(deleted, 1);
        assert!(!dir.path().join(&old_name).exists());
    }

    #[test]
    fn test_cleanup_req700_keeps_recent_files() {
        // REQ-700: 診断ログ
        // §70.8: 29日前のファイルが削除されないこと
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };

        let recent_date = chrono::Local::now().date_naive() - chrono::Duration::days(29);
        let recent_name = format!("app.{}", recent_date.format("%Y-%m-%d"));
        std::fs::write(dir.path().join(&recent_name), "recent log").unwrap();

        let deleted = cleanup_old_log_files(&config).unwrap();
        assert_eq!(deleted, 0);
        assert!(dir.path().join(&recent_name).exists());
    }

    #[test]
    fn test_cleanup_req700_ignores_non_matching_files() {
        // REQ-700: 診断ログ
        // §70.8: プレフィックス不一致のファイルがスキップされること
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };

        let old_date = chrono::Local::now().date_naive() - chrono::Duration::days(31);
        let unrelated = format!("other.{}", old_date.format("%Y-%m-%d"));
        std::fs::write(dir.path().join(&unrelated), "not mine").unwrap();

        let deleted = cleanup_old_log_files(&config).unwrap();
        assert_eq!(deleted, 0);
        assert!(dir.path().join(&unrelated).exists());
    }

    #[test]
    fn test_cleanup_req700_empty_directory() {
        // REQ-700: 診断ログ
        // §70.8: 空ディレクトリでOk(0)が返ること
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };

        let deleted = cleanup_old_log_files(&config).unwrap();
        assert_eq!(deleted, 0);
    }

    #[test]
    fn test_cleanup_req700_nonexistent_directory() {
        // REQ-700: 診断ログ
        // §70.8: 存在しないディレクトリでOk(0)が返ること
        let config = DiagnosticLogConfig {
            log_dir: PathBuf::from("/tmp/nonexistent_diagnostic_log_test_dir"),
            retention_days: 30,
            file_prefix: "app".to_string(),
        };

        let deleted = cleanup_old_log_files(&config).unwrap();
        assert_eq!(deleted, 0);
    }

    #[test]
    fn test_cleanup_req700_distinguishes_not_found_from_read_dir_error() {
        // REQ-700 / MNT-04-D1: NotFound だけを正常な空状態として扱う
        let dir = tempfile::tempdir().unwrap();
        let missing = DiagnosticLogConfig {
            log_dir: dir.path().join("missing"),
            retention_days: 30,
            file_prefix: "app".into(),
        };
        assert_eq!(cleanup_old_log_files(&missing).unwrap(), 0);

        let not_a_directory = dir.path().join("not-a-directory");
        std::fs::write(&not_a_directory, b"synthetic").unwrap();
        let unreadable = DiagnosticLogConfig {
            log_dir: not_a_directory,
            retention_days: 30,
            file_prefix: "app".into(),
        };
        let error = cleanup_old_log_files(&unreadable).unwrap_err();
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn test_cleanup_req700_entry_error_warns_and_continues() {
        // REQ-700 / MNT-04-D1: entry単位の走査失敗は記録して継続
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".into(),
        };
        let old = dir.path().join("app.2020-01-01");
        std::fs::write(&old, b"old log").unwrap();
        let entries = vec![
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "injected",
            )),
            Ok(old.clone()),
        ];
        let today = chrono::Local::now().date_naive();
        let (deleted, logs) =
            crate::test_tracing::capture(|| cleanup_log_entries(&config, today, entries));
        assert_eq!(deleted, 1, "entry error 後も後続の削除を継続する");
        assert!(!old.exists());
        assert!(logs.contains("診断ログエントリ") || logs.contains("entry"));
        assert!(
            logs.contains(dir.path().to_string_lossy().as_ref()),
            "entry error must include the directory context: {logs:?}"
        );
    }

    #[test]
    fn test_cleanup_req700_invalid_calendar_date_warns_and_continues() {
        // REQ-700 / MNT-04-D1: owned filename の暦日不正は記録して後続を処理
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".into(),
        };
        let invalid = dir.path().join("app.2026-02-30");
        let old = dir.path().join("app.2020-01-01");
        std::fs::write(&invalid, b"invalid date").unwrap();
        std::fs::write(&old, b"old log").unwrap();

        let (deleted, logs) = crate::test_tracing::capture(|| {
            cleanup_log_entries(
                &config,
                chrono::Local::now().date_naive(),
                vec![Ok(invalid.clone()), Ok(old.clone())],
            )
        });

        assert_eq!(deleted, 1);
        assert!(invalid.exists());
        assert!(!old.exists());
        assert!(logs.contains("app.2026-02-30") && logs.contains("解析に失敗"));
    }

    #[cfg(unix)]
    #[test]
    fn test_cleanup_req700_non_unicode_filename_warns_and_continues() {
        // REQ-700 / MNT-04-D1: non-Unicode filename は記録して後続を処理
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".into(),
        };
        let invalid = dir.path().join(OsString::from_vec(b"app.\xff".to_vec()));
        let old = dir.path().join("app.2020-01-01");
        std::fs::write(&invalid, b"non-unicode").unwrap();
        std::fs::write(&old, b"old log").unwrap();

        let (deleted, logs) = crate::test_tracing::capture(|| {
            cleanup_log_entries(
                &config,
                chrono::Local::now().date_naive(),
                vec![Ok(invalid.clone()), Ok(old.clone())],
            )
        });

        assert_eq!(deleted, 1);
        assert!(invalid.exists());
        assert!(!old.exists());
        assert!(logs.contains("UTF-8変換に失敗"));
    }

    #[test]
    fn test_cleanup_req700_delete_failure_warns_and_continues() {
        // REQ-700 / MNT-04-D1: 個別 remove failure は記録して後続を処理
        let dir = tempfile::tempdir().unwrap();
        let config = DiagnosticLogConfig {
            log_dir: dir.path().to_path_buf(),
            retention_days: 30,
            file_prefix: "app".into(),
        };
        let undeletable = dir.path().join("app.2020-01-01");
        let deletable = dir.path().join("app.2019-01-01");
        std::fs::create_dir(&undeletable).unwrap();
        std::fs::write(&deletable, b"old log").unwrap();

        let (deleted, logs) = crate::test_tracing::capture(|| {
            cleanup_log_entries(
                &config,
                chrono::Local::now().date_naive(),
                vec![Ok(undeletable.clone()), Ok(deletable.clone())],
            )
        });

        assert_eq!(deleted, 1);
        assert!(undeletable.exists());
        assert!(!deletable.exists());
        assert!(logs.contains("WARN") && logs.contains("削除に失敗"));
    }
}
