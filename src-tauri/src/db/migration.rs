//! DBスキーマのマイグレーション実行（MNT-03）
//!
//! 22-mnt-migration.md §3 に基づく実装。
//! schema_versionsテーブルでバージョン管理し、未適用のマイグレーションを順番に実行する。

use super::instore_code_repo::write_one_row;
use super::migration_tx;
use super::schema_v_base::BASE_SCHEMA;
pub(crate) use super::schema_v_base::BASE_VERSION;
use super::DbError;
use rusqlite::Connection;

/// マイグレーション定義。`sql` は実行器が BEGIN→SQL→schema_versions INSERT→COMMIT で当てる
struct Migration {
    version: i64,
    description: &'static str,
    sql: &'static str,
}

/// マイグレーション一覧（バージョン順）
fn migrations() -> Vec<Migration> {
    #[cfg_attr(not(test), allow(unused_mut))]
    let mut list = vec![Migration {
        version: BASE_VERSION,
        description: "起点のスキーマ",
        sql: BASE_SCHEMA,
    }];
    #[cfg(test)]
    list.extend(synthetic::migrations());
    list
}

/// 起点の後の版が無い間、版の上がる移行（控え・巻戻し・復元）を確かめる試験だけが足す合成の移行。
/// `migration_tx::fail_operations` と同じく、足した thread だけに効く
#[cfg(test)]
pub(crate) mod synthetic {
    use super::{Migration, BASE_VERSION};

    thread_local! {
        static SQLS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub(crate) struct Guard;

    impl Drop for Guard {
        fn drop(&mut self) {
            SQLS.with(|sqls| sqls.borrow_mut().clear());
        }
    }

    /// 起点の次の版から順に当てる移行を足す。返り値を落とすと元に戻る
    #[must_use]
    pub(crate) fn add(sqls: &[&'static str]) -> Guard {
        SQLS.with(|cell| *cell.borrow_mut() = sqls.to_vec());
        Guard
    }

    pub(super) fn migrations() -> Vec<Migration> {
        SQLS.with(|sqls| {
            (BASE_VERSION + 1..)
                .zip(sqls.borrow().iter().copied())
                .map(|(version, sql)| Migration {
                    version,
                    description: "合成の移行",
                    sql,
                })
                .collect()
        })
    }
}

/// アプリが扱える最大の schema 版（`migrations()` から導く）
pub(crate) fn app_max_version() -> i64 {
    migrations()
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// DDL を発行せずに、同じ接続で現在の schema 版を読む（MNT-03-D11）
///
/// `schema_versions` 表が無ければ版 0。存在の確認・読取りのその他の失敗は
/// `MigrationFailed` にし、版 0 に倒さない。
pub(crate) fn read_current_version_without_ddl(conn: &Connection) -> Result<i64, DbError> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_versions')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| DbError::MigrationFailed(format!("schema_versionsの存在確認失敗: {}", e)))?;
    if !exists {
        return Ok(0);
    }
    get_current_version(conn)
}

/// schema_versionsテーブルを作成する（存在しなければ）
fn ensure_schema_versions_table(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_versions (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(|e| DbError::MigrationFailed(format!("schema_versionsテーブル作成失敗: {}", e)))
}

/// 現在のスキーマバージョンを取得する
fn get_current_version(conn: &Connection) -> Result<i64, DbError> {
    let version: Option<i64> = conn
        .query_row("SELECT MAX(version) FROM schema_versions", [], |row| {
            row.get(0)
        })
        .map_err(|e| DbError::MigrationFailed(format!("バージョン取得失敗: {}", e)))?;
    Ok(version.unwrap_or(0))
}

/// マイグレーションの SQL をトランザクション内で実行する
fn apply_sql_migration(
    conn: &Connection,
    version: i64,
    description: &str,
    sql: &str,
) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();

    conn.execute_batch("BEGIN;")
        .map_err(|e| DbError::MigrationFailed(format!("v{} BEGIN失敗: {}", version, e)))?;

    if let Err(e) = conn.execute_batch(sql) {
        return Err(migration_tx::rollback_after_error(
            conn,
            format!("v{} ({}) SQL実行失敗: {}", version, description, e),
        ));
    }

    if let Err(e) = write_one_row(
        conn,
        "schema_versions の行",
        "INSERT INTO schema_versions (version, applied_at) VALUES (?1, ?2)",
        rusqlite::params![version, now],
    ) {
        return Err(migration_tx::rollback_after_error(
            conn,
            format!("v{} バージョン記録失敗: {}", version, e),
        ));
    }

    migration_tx::commit_transaction(conn, &format!("v{} COMMIT失敗", version))?;

    Ok(())
}

/// schema_versionsテーブルを確認し、未適用のマイグレーションを順番に実行する
///
/// 22-mnt-migration.md §3.2:
/// 1. DDL を発行せずに同じ接続で現在の最大バージョンを読む（schema_versions が無ければ 0、MNT-03-D11）
/// 2. アプリの最大バージョンより新しければ SchemaNewerThanApp、0 以外で起点より小さければ SchemaOlderThanBase で
///    拒否する（DDL も migration も始めない、MNT-03-D11）
/// 3. schema_versionsテーブルを確保する（CREATE TABLE IF NOT EXISTS）
/// 4. マイグレーションリストから current_version より大きいものを取り出す
/// 5. 各マイグレーションを順番に BEGIN → 実行 → バージョン記録 → COMMIT（失敗は ROLLBACK して MigrationFailed）
/// 6. 全て成功 → Ok(())
pub fn migrate(conn: &Connection) -> Result<(), DbError> {
    // 1〜2. 論理的な書込み（DDL・BEGIN・INSERT）より前に版を読んで比較する（MNT-03-D11）
    let current_version = read_current_version_without_ddl(conn)?;
    let app_max = app_max_version();
    if current_version > app_max {
        return Err(DbError::SchemaNewerThanApp {
            db_version: current_version,
            app_max,
        });
    }
    // 版 0 は新しく作る DB。負の版はアプリが書かない
    if current_version != 0 && current_version < BASE_VERSION {
        return Err(DbError::SchemaOlderThanBase {
            db_version: current_version,
        });
    }

    // 3. schema_versionsテーブルを確保
    ensure_schema_versions_table(conn)?;

    // 4〜5. 未適用のマイグレーションを順番に実行
    for migration in migrations() {
        if migration.version > current_version {
            apply_sql_migration(
                conn,
                migration.version,
                migration.description,
                migration.sql,
            )?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{synthetic, BASE_VERSION};
    use crate::db::{
        init_database,
        migration_tx::{self, FailurePoint},
        product_repo::ProductStockUnit,
        test_support::{all_tables, dump, seed_every_table, seed_product, setup_test_db},
        DbError,
    };
    use rusqlite::types::Value;
    use rusqlite::{params, Connection};

    fn setup_minimal_migration_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_versions (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn test_apply_sql_migration_req903_d1_preserves_original_error_after_rollback() {
        // REQ-903 / MNT-03-D1 / Matrix E1
        let conn = setup_minimal_migration_db();

        let error = super::apply_sql_migration(
            &conn,
            7,
            "failure-sql-summary",
            "CREATE TABLE transient(id INTEGER); INVALID SQL;",
        )
        .unwrap_err();

        assert!(conn.is_autocommit());
        assert!(matches!(error, DbError::MigrationFailed(message)
            if message.contains("v7") && message.contains("failure-sql-summary")));
    }

    #[test]
    fn test_apply_sql_migration_req903_d1_combines_rollback_failure() {
        // REQ-903 / MNT-03-D1 / Matrix E2
        let conn = setup_minimal_migration_db();
        let _failure = migration_tx::fail_operations(&[FailurePoint::Rollback]);

        let (result, logs) = crate::test_tracing::capture(|| {
            super::apply_sql_migration(
                &conn,
                8,
                "original-sql-error",
                "CREATE TABLE transient(id INTEGER); INVALID SQL;",
            )
        });

        let DbError::MigrationFailed(message) = result.unwrap_err() else {
            panic!("MigrationFailedを期待")
        };
        assert!(message.contains("original-sql-error"), "message={message}");
        assert!(
            message.contains("injected ROLLBACK failure"),
            "message={message}"
        );
        assert!(
            message.contains("transaction 状態不明"),
            "message={message}"
        );
        assert!(
            logs.contains("ERROR") && logs.contains("ROLLBACK"),
            "logs={logs:?}"
        );
    }

    #[test]
    fn test_apply_sql_migration_req903_d1_commit_failure_rolls_back_and_allows_retry() {
        // REQ-903 / MNT-03-D1 / Matrix E3
        let conn = setup_minimal_migration_db();
        let failure = migration_tx::fail_operations(&[FailurePoint::Commit]);

        let error = super::apply_sql_migration(
            &conn,
            9,
            "commit-failure",
            "CREATE TABLE committed_after_retry(id INTEGER);",
        )
        .unwrap_err();

        let DbError::MigrationFailed(message) = error else {
            panic!("MigrationFailedを期待")
        };
        assert!(
            message.contains("injected COMMIT failure"),
            "併合メッセージは実 COMMIT エラーを含むべき（context 固定文言だけでは不可）: {message}"
        );
        assert!(message.contains("ROLLBACK 成功"), "message={message}");
        assert!(
            conn.is_autocommit(),
            "COMMIT失敗後にtransactionを閉じるべき"
        );
        drop(failure);

        super::apply_sql_migration(
            &conn,
            9,
            "commit-failure",
            "CREATE TABLE committed_after_retry(id INTEGER);",
        )
        .unwrap();
        assert!(conn.is_autocommit());
    }

    #[test]
    fn test_apply_sql_migration_req903_d1_wal_writer_lock_fails_on_write_then_retries() {
        // REQ-903 / MNT-03-D1 / Matrix E3b
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wal-lock.db");
        let writer = Connection::open(&path).unwrap();
        let migrating = Connection::open(&path).unwrap();
        writer
            .execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=0;")
            .unwrap();
        migrating
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 PRAGMA busy_timeout=0;
                 CREATE TABLE schema_versions (
                    version INTEGER PRIMARY KEY,
                    applied_at TEXT NOT NULL
                 );",
            )
            .unwrap();
        writer
            .execute_batch("BEGIN IMMEDIATE; CREATE TABLE writer_holds_lock(id INTEGER);")
            .unwrap();

        let error = super::apply_sql_migration(
            &migrating,
            10,
            "wal-write-contention",
            "CREATE TABLE succeeds_after_unlock(id INTEGER);",
        )
        .unwrap_err();
        assert!(matches!(error, DbError::MigrationFailed(message)
            if message.contains("SQL実行失敗") && message.contains("locked")));
        assert!(
            migrating.is_autocommit(),
            "write失敗後はROLLBACK済みであるべき"
        );

        writer.execute_batch("ROLLBACK;").unwrap();
        super::apply_sql_migration(
            &migrating,
            10,
            "wal-write-contention",
            "CREATE TABLE succeeds_after_unlock(id INTEGER);",
        )
        .unwrap();
    }

    // -----------------------------------------------------------------------
    // MNT-03-D11: 新しすぎる版の DB を論理的な書込みの前に拒否する
    // -----------------------------------------------------------------------

    fn schema_version_rows(conn: &Connection) -> Vec<i64> {
        let mut statement = conn
            .prepare("SELECT version FROM schema_versions ORDER BY version")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn schema_objects(conn: &Connection) -> Vec<(String, String, Option<String>)> {
        let mut statement = conn
            .prepare("SELECT type, name, sql FROM sqlite_master ORDER BY name")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn table_row_counts(conn: &Connection) -> Vec<(String, i64)> {
        let tables: Vec<String> = {
            let mut statement = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
                .unwrap();
            statement
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        tables
            .into_iter()
            .map(|table| {
                let count = conn
                    .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                        row.get(0)
                    })
                    .unwrap();
                (table, count)
            })
            .collect()
    }

    fn file_sha256(path: &std::path::Path) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
    }

    fn dir_file_names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn test_migrate_req903_d11_rejects_newer_schema_without_writes() {
        // REQ-903 / MNT-03-D11 / Matrix T6
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let newer = crate::db::test_support::write_newer_schema_db(&db_path);
        let app_max = super::app_max_version();

        let conn = Connection::open(&db_path).unwrap();
        let versions_before = schema_version_rows(&conn);
        let objects_before = schema_objects(&conn);

        let error = super::migrate(&conn).unwrap_err();

        assert!(matches!(
            error,
            DbError::SchemaNewerThanApp { db_version, app_max: max }
                if db_version == newer && db_version == app_max + 1 && max == app_max
        ));
        assert_eq!(schema_version_rows(&conn), versions_before);
        assert_eq!(schema_objects(&conn), objects_before);
    }

    #[test]
    fn test_migrate_req903_d11_same_version_is_noop() {
        // REQ-903 / MNT-03-D11 / Matrix T7: 同じ版は拒否しない（比較の境界）
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(
            schema_version_rows(&conn).last(),
            Some(&super::app_max_version())
        );
        seed_every_table(&conn);
        let before = (schema_objects(&conn), all_tables(&conn));

        super::migrate(&conn).unwrap();

        assert_eq!((schema_objects(&conn), all_tables(&conn)), before);
    }

    #[test]
    fn test_init_database_req903_d11_newer_schema_leaves_file_bytes_unchanged() {
        // REQ-903 / MNT-03-D11 / Matrix T8 (i): 正常に閉じた DB は file の bytes も変わらない
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let newer = crate::db::test_support::write_newer_schema_db(&db_path);
        let hash_before = file_sha256(&db_path);
        let files_before = dir_file_names(dir.path());

        let error = init_database(db_path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            error,
            DbError::SchemaNewerThanApp { db_version, .. } if db_version == newer
        ));

        assert_eq!(file_sha256(&db_path), hash_before);
        assert_eq!(dir_file_names(dir.path()), files_before);
    }

    #[test]
    fn test_init_database_req903_d11_newer_schema_in_wal_keeps_logical_content() {
        // REQ-903 / MNT-03-D11 / Matrix T8 (ii): 版が WAL にだけある DB も拒否し、論理内容を変えない
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        drop(init_database(db_path.to_str().unwrap()).unwrap());
        let app_max = super::app_max_version();
        let writer = Connection::open(&db_path).unwrap();
        writer
            .execute_batch(
                "PRAGMA wal_autocheckpoint=0;
                 PRAGMA wal_checkpoint(TRUNCATE);",
            )
            .unwrap();
        writer
            .execute(
                "INSERT INTO schema_versions (version, applied_at) VALUES (?1, '2026-09-25T00:00:00')",
                [app_max + 1],
            )
            .unwrap();
        let wal_path = std::path::PathBuf::from(format!("{}-wal", db_path.display()));
        assert!(
            std::fs::metadata(&wal_path).unwrap().len() > 32,
            "WAL frame fixture required"
        );
        let counts_before = table_row_counts(&writer);
        let versions_before = schema_version_rows(&writer);

        let error = init_database(db_path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            error,
            DbError::SchemaNewerThanApp { db_version, app_max: max }
                if db_version == app_max + 1 && max == app_max
        ));

        assert_eq!(table_row_counts(&writer), counts_before);
        assert_eq!(schema_version_rows(&writer), versions_before);
    }

    /// マイグレーション済みDBに対して再マイグレーションがスキップされること
    #[test]
    fn test_migration_req903_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");

        // 1回目
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        let v1: i64 = conn
            .query_row("SELECT MAX(version) FROM schema_versions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(v1, super::app_max_version()); // 最新の版（b1 Matrix T1）
        drop(conn);

        // 2回目（同じDBに対して再初期化）
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        let v2: i64 = conn
            .query_row("SELECT MAX(version) FROM schema_versions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(v2, v1, "バージョンが変わってはいけない");

        // schema_versions のレコードは版ごとに 1 件（起点から最新の版まで）
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_versions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, super::app_max_version() - BASE_VERSION + 1);
    }

    /// app_settings初期データが正しく投入されていること
    #[test]
    fn test_initial_app_settings_req903_data() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();

        let threshold: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'stock_low_threshold'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(threshold, "3");

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM app_settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 8, "app_settings初期値は8件");
    }

    /// 外部キー制約が動作すること
    #[test]
    fn test_foreign_key_req903_constraints() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();

        // 存在しない department_id → 失敗すべき（列名の誤りで常に失敗しないよう文まで見る。Matrix T2a (i)）
        let insert = |code: &str, department_id: i64| {
            conn.execute(
                "INSERT INTO products (product_code, name, department_id, selling_price, cost_price_centi, tax_rate, stock_unit, created_at, updated_at)
                 VALUES (?1, 'テスト商品', ?2, 100, 50, '10', 'pcs', '2026-04-03T00:00:00', '2026-04-03T00:00:00')",
                rusqlite::params![code, department_id],
            )
        };
        let result = insert("TEST001", 9999);
        assert!(
            result
                .as_ref()
                .is_err_and(|e| e.to_string().contains("FOREIGN KEY constraint failed")),
            "存在しないdepartment_idは外部キー制約で弾かれるべき: {result:?}"
        );
        // 対照: 存在する部門なら通る
        assert!(insert("TEST002", 1).is_ok());
    }

    #[test]
    fn test_migration_req903_d1_commit_and_rollback_failure_reports_unknown_state() {
        // REQ-903 / MNT-03-D1: 確定と巻戻しの両方が失敗したら、両方の error と「状態不明」を文とログに残す
        let conn = setup_minimal_migration_db();
        let failures =
            migration_tx::fail_operations(&[FailurePoint::Commit, FailurePoint::Rollback]);

        let (result, logs) = crate::test_tracing::capture(|| {
            super::apply_sql_migration(
                &conn,
                11,
                "both-failure",
                "CREATE TABLE transient(id INTEGER);",
            )
        });

        let DbError::MigrationFailed(message) = result.unwrap_err() else {
            panic!("MigrationFailedを期待")
        };
        for expected in [
            "injected COMMIT failure",
            "injected ROLLBACK failure",
            "transaction 状態不明",
        ] {
            assert!(message.contains(expected), "message={message}");
        }
        assert!(!conn.is_autocommit());
        assert!(
            logs.contains("ERROR") && logs.contains("ROLLBACK"),
            "logs={logs:?}"
        );

        drop(failures);
        conn.execute_batch("ROLLBACK;").unwrap();
    }

    #[test]
    fn test_migration_req903_d1_failure_at_any_step_keeps_schema_and_every_row() {
        // REQ-903 / MNT-03-D1: 起点でも、その後の移行でも、SQL の途中・版の記録・確定のどこで止まっても、
        // 定義と全部の表の全行が前と同じ。版の記録は、trigger の RAISE(IGNORE) で error なしに 0 行で終わる形も失敗
        let _migrations = synthetic::add(&["ALTER TABLE products ADD COLUMN synthetic TEXT;
             UPDATE products SET selling_price = 0;
             DELETE FROM price_history;"]);
        let latest = super::app_max_version();
        for version in [BASE_VERSION, latest] {
            let conn = setup_minimal_migration_db();
            if version == latest {
                super::apply_sql_migration(&conn, BASE_VERSION, "起点", super::BASE_SCHEMA)
                    .unwrap();
                seed_every_table(&conn);
            }
            // 移行の SQL の最後の文だけを失敗させる: 起点は採番の行、合成の移行は価格の履歴の削除
            let sql_failure = if version == latest {
                "CREATE TRIGGER fault BEFORE DELETE ON price_history BEGIN SELECT RAISE(ABORT, '合成'); END;"
            } else {
                "CREATE TABLE instore_code_sequence (id INTEGER);"
            };
            let ignored_record = "CREATE TRIGGER fault BEFORE INSERT ON schema_versions
                 BEGIN SELECT RAISE(IGNORE); END;";
            for (fault, remove, reason) in [
                (
                    sql_failure,
                    if version == latest {
                        "DROP TRIGGER fault;"
                    } else {
                        "DROP TABLE instore_code_sequence;"
                    },
                    "SQL実行失敗",
                ),
                (
                    ignored_record,
                    "DROP TRIGGER fault;",
                    "schema_versions の行を書けませんでした（書いた行: 0）",
                ),
                ("", "", "COMMIT失敗"),
            ] {
                conn.execute_batch(fault).unwrap();
                let before = (schema_objects(&conn), all_tables(&conn));
                let commit_failure = fault
                    .is_empty()
                    .then(|| migration_tx::fail_operations(&[FailurePoint::Commit]));

                let error = super::migrate(&conn).unwrap_err();

                drop(commit_failure);
                assert!(
                    matches!(&error, DbError::MigrationFailed(message)
                        if message.contains(&format!("v{version}")) && message.contains(reason)),
                    "{error}"
                );
                assert!(conn.is_autocommit(), "v{version} {reason}");
                assert_eq!(
                    (schema_objects(&conn), all_tables(&conn)),
                    before,
                    "v{version} {reason}"
                );
                conn.execute_batch(remove).unwrap();
            }
            // 原因を除けば、同じ DB で当たる
            super::migrate(&conn).unwrap();
            assert_eq!(schema_version_rows(&conn), [BASE_VERSION, latest]);
        }
    }

    #[test]
    fn test_migration_req903_d1_all_transaction_sites_use_shared_helper() {
        // REQ-903 / MNT-03-D1: 移行の確定と巻戻しは、共通の処理だけが行う
        let source = include_str!("migration.rs")
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap();
        assert!(!source.contains("execute_batch(\"ROLLBACK;\")"));
        assert!(!source.contains("execute_batch(\"COMMIT;\")"));
        assert_eq!(source.matches("rollback_after_error").count(), 2);
        assert_eq!(source.matches("commit_transaction").count(), 1);
    }

    #[test]
    fn test_migration_req903_versions_are_gapless_from_base_version() {
        // REQ-903 / MNT-03-D22: `migrations()` の版は起点から欠けの無い昇順の連番
        // （merge の順で版の番号を取り直し忘れた欠けと重複を CI で止める。`migrate` は欠けを確かめない）
        let versions: Vec<i64> = super::migrations()
            .iter()
            .map(|migration| migration.version)
            .collect();
        let expected: Vec<i64> = (BASE_VERSION..).take(versions.len()).collect();
        assert_eq!(versions, expected);
    }

    #[test]
    fn test_migration_req903_db_before_base_version_is_refused_without_writes() {
        // REQ-903 / MNT-03-D11: 起点より前の版（負、1、前の起点の 25〜34）の DB は、表・行・版・操作ログを
        // 変えずに断る。file の header は、版を読む前の WAL の設定で変わりうる
        let read_all = |path: &std::path::Path| {
            let conn = Connection::open(path).unwrap();
            [
                "SELECT name, sql FROM sqlite_master ORDER BY name",
                "SELECT version, applied_at FROM schema_versions",
                "SELECT product_code FROM products",
                "SELECT summary FROM operation_logs",
            ]
            .map(|sql| dump(&conn, sql))
        };
        for version in [-1_i64, 1, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34] {
            for journal in ["DELETE", "WAL"] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("inventory.db");
                Connection::open(&path)
                    .unwrap()
                    .execute_batch(&format!(
                        "PRAGMA journal_mode = {journal};
                         CREATE TABLE schema_versions (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                         INSERT INTO schema_versions VALUES ({version}, '2026-12-01T00:00:00');
                         CREATE TABLE products (product_code TEXT PRIMARY KEY);
                         INSERT INTO products VALUES ('OLD');
                         CREATE TABLE operation_logs (id INTEGER PRIMARY KEY, summary TEXT NOT NULL);
                         INSERT INTO operation_logs VALUES (1, '前の版の操作');"
                    ))
                    .unwrap();
                let before = read_all(&path);
                match init_database(path.to_str().unwrap()) {
                    Err(DbError::SchemaOlderThanBase { db_version }) => {
                        assert_eq!(db_version, version)
                    }
                    other => panic!("SchemaOlderThanBase を期待: {:?}", other.map(|_| ())),
                }
                assert_eq!(read_all(&path), before, "版 {version} {journal}");
            }
        }
    }

    #[test]
    fn test_migration_req903_base_schema_is_pinned() {
        // REQ-903 / MNT-03-D21: 起点の SQL を直すと落ちる。店に配る版を決めるまでは、起点を直して hash も替えてよい。
        // 決めた後は起点を直さず、1 段ずつの移行を足す（店の DB には起点の直しが届かない）
        use sha2::{Digest, Sha256};
        assert_eq!(
            format!("{:x}", Sha256::digest(super::BASE_SCHEMA)),
            "44226be7e98c00c177e52c2255e068bdb8470fe4a886978383629ad268e1b288"
        );
    }

    #[test]
    fn test_migration_req903_base_version_is_above_every_used_version() {
        // REQ-903 / MNT-03-D22: 新しい DB の版は起点だけ。前に使った番号（1〜34）を使い直さない
        let (_dir, conn) = setup_test_db();
        let versions = schema_version_rows(&conn);
        assert_eq!(versions, [BASE_VERSION]);
        assert!(versions[0] > 34);
    }

    #[test]
    fn test_migration_req903_synthetic_migrations_apply_in_order_and_keep_earlier_versions() {
        // REQ-903 / MNT-03-D1: 起点の後の移行は 1 本ずつ確定する。2 本目が失敗しても 1 本目の版と行は残る
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "SYN-1");
        {
            let _migrations = synthetic::add(&[
                "ALTER TABLE products ADD COLUMN synthetic TEXT;",
                "CREATE TABLE synthetic_second (id INTEGER); INVALID SQL;",
            ]);
            assert_eq!(super::app_max_version(), BASE_VERSION + 2);
            assert!(matches!(
                super::migrate(&conn),
                Err(DbError::MigrationFailed(_))
            ));
        }
        assert_eq!(schema_version_rows(&conn), [BASE_VERSION, BASE_VERSION + 1]);
        assert_eq!(
            dump(&conn, "SELECT product_code, synthetic FROM products"),
            [vec![Value::Text("SYN-1".into()), Value::Null]]
        );
        assert!(dump(
            &conn,
            "SELECT 1 FROM sqlite_master WHERE name = 'synthetic_second'"
        )
        .is_empty());
    }

    // -----------------------------------------------------------------------
    // 起点で作った DB の表・列・制約・索引
    // -----------------------------------------------------------------------

    fn texts(conn: &Connection, sql: &str) -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn assert_refused(result: rusqlite::Result<usize>, constraint: &str, context: &str) {
        let error = result.expect_err(context).to_string();
        assert!(
            error.contains(&format!("{constraint} constraint failed")),
            "{context}: {error}"
        );
    }

    #[test]
    fn test_migration_req903_creates_all_tables() {
        // REQ-903 / AC2: 新しい DB の表の集合
        let (_dir, conn) = setup_test_db();
        assert_eq!(
            texts(
                &conn,
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
            ),
            [
                "app_settings",
                "departments",
                "disposal_items",
                "disposal_records",
                "instore_code_sequence",
                "inventory_movements",
                "operation_logs",
                "price_history",
                "product_create_requests",
                "products",
                "receiving_drafts",
                "receiving_items",
                "receiving_records",
                "register_documents",
                "register_items",
                "register_sends",
                "sale_lines",
                "sale_moves",
                "sale_payments",
                "sales",
                "schema_versions",
                "stock_counts",
                "stocktake_items",
                "stocktakes",
                "store_answers",
                "suppliers",
                "transfer_items",
                "transfer_records",
                "wholesalers",
            ]
        );
    }

    #[test]
    fn test_migration_req903_base_columns() {
        // REQ-903 / AC2 / SPEC-STK-CNT-D9・BIZ-01-D7: 記録と計数の表の列の全部。列が増減したら落ちる
        let (_dir, conn) = setup_test_db();
        let columns = |table: &str| {
            texts(
                &conn,
                &format!(
                    "SELECT name || ' ' || type || CASE \"notnull\" WHEN 1 THEN ' NOT NULL' ELSE '' END
                            || COALESCE(' DEFAULT ' || dflt_value, '')
                     FROM pragma_table_info('{table}') ORDER BY cid"
                ),
            )
        };
        assert_eq!(
            columns("departments"),
            [
                "id INTEGER",
                "name TEXT NOT NULL",
                "created_at TEXT NOT NULL"
            ]
        );
        assert_eq!(
            columns("suppliers"),
            [
                "id INTEGER",
                "name TEXT NOT NULL",
                "created_at TEXT NOT NULL",
                "updated_at TEXT",
                "default_wholesaler_id INTEGER",
            ]
        );
        assert_eq!(
            columns("products"),
            [
                "product_code TEXT",
                "jan_code TEXT",
                "name TEXT NOT NULL",
                "department_id INTEGER NOT NULL",
                "supplier_id INTEGER",
                "selling_price INTEGER NOT NULL",
                "cost_price_centi INTEGER NOT NULL",
                "tax_rate TEXT NOT NULL DEFAULT '10'",
                "maker_code TEXT",
                "stock_quantity INTEGER NOT NULL DEFAULT 0",
                "stock_unit TEXT NOT NULL DEFAULT 'pcs'",
                "is_discontinued BOOLEAN NOT NULL DEFAULT 0",
                "created_at TEXT NOT NULL",
                "updated_at TEXT NOT NULL",
                "stock_recheck INTEGER NOT NULL DEFAULT 0",
                "stock_range_low INTEGER",
                "stock_range_high INTEGER",
                "instore_code TEXT",
                "old_tag_price INTEGER",
            ]
        );
        assert_eq!(
            columns("receiving_records"),
            [
                "id INTEGER",
                "supplier_id INTEGER",
                "receiving_date TEXT NOT NULL",
                "note TEXT",
                "idempotency_key TEXT NOT NULL",
                "request_fingerprint TEXT NOT NULL",
                "created_at TEXT NOT NULL",
                "canceled_at TEXT",
                "wholesaler_id INTEGER",
            ]
        );
        assert_eq!(
            columns("inventory_movements"),
            [
                "id INTEGER",
                "product_code TEXT NOT NULL",
                "movement_type TEXT NOT NULL",
                "quantity INTEGER NOT NULL",
                "stock_after INTEGER NOT NULL",
                "reference_type TEXT",
                "reference_id INTEGER",
                "note TEXT",
                "is_voided BOOLEAN NOT NULL DEFAULT 0",
                "created_at TEXT NOT NULL",
                "business_date TEXT NOT NULL",
                "in_count_id INTEGER",
            ]
        );
        assert_eq!(
            columns("receiving_items"),
            [
                "id INTEGER",
                "receiving_record_id INTEGER NOT NULL",
                "product_code TEXT NOT NULL",
                "quantity INTEGER NOT NULL",
                "cost_price_centi INTEGER NOT NULL",
                "next_year INTEGER",
                "asked_cutoff TEXT",
            ]
        );
        assert_eq!(
            columns("stock_counts"),
            [
                "id INTEGER",
                "product_code TEXT NOT NULL",
                "count_value INTEGER NOT NULL",
                "business_date TEXT NOT NULL",
                "seen_movement_id INTEGER NOT NULL",
                "counted_at TEXT NOT NULL",
                "canceled_at TEXT",
                "stock_change INTEGER",
            ]
        );
        assert_eq!(
            columns("stocktakes"),
            [
                "id INTEGER",
                "started_at TEXT NOT NULL",
                "start_count_id INTEGER NOT NULL",
                "replaces_id INTEGER",
                "completed_at TEXT",
                "status TEXT NOT NULL DEFAULT 'in_progress'",
                "total_cost INTEGER",
                "base_date TEXT",
            ]
        );
        assert_eq!(
            columns("stocktake_items"),
            [
                "stocktake_id INTEGER NOT NULL",
                "product_code TEXT NOT NULL",
                "count_id INTEGER",
                "difference INTEGER",
                "valuation_quantity INTEGER NOT NULL",
                "valuation_cost_price_centi INTEGER NOT NULL",
                "initial_stock_included INTEGER",
                "next_year_quantity INTEGER NOT NULL",
            ]
        );
        assert_eq!(
            columns("instore_code_sequence"),
            ["id INTEGER", "next_no INTEGER NOT NULL"]
        );
        assert_eq!(
            columns("disposal_items"),
            [
                "id INTEGER",
                "disposal_record_id INTEGER NOT NULL",
                "product_code TEXT NOT NULL",
                "quantity INTEGER NOT NULL",
                "cost_price_centi INTEGER NOT NULL",
            ]
        );
        for table in ["disposal_records", "transfer_records"] {
            assert_eq!(
                columns(table)[columns(table).len() - 2..],
                ["created_at TEXT NOT NULL", "canceled_at TEXT"],
                "{table}"
            );
        }
    }

    #[test]
    fn test_indexes_req903_exist() {
        // REQ-903: 残す表の索引の全部と、その列。UNIQUE には印を付ける
        let (_dir, conn) = setup_test_db();
        assert_eq!(
            texts(
                &conn,
                "SELECT m.name || CASE l.\"unique\" WHEN 1 THEN ' UNIQUE' ELSE '' END || ' ' || m.tbl_name || '('
                        || (SELECT group_concat(name) FROM (SELECT name FROM pragma_index_info(m.name) ORDER BY seqno))
                        || ')'
                 FROM sqlite_master m JOIN pragma_index_list(m.tbl_name) l ON l.name = m.name
                 WHERE m.type = 'index' AND m.sql IS NOT NULL ORDER BY m.name"
            ),
            [
                "idx_disposal_records_idempotency UNIQUE disposal_records(idempotency_key)",
                "idx_inventory_movements_ledger inventory_movements(product_code,business_date)",
                "idx_inventory_movements_product_date inventory_movements(product_code,created_at)",
                "idx_inventory_movements_reference inventory_movements(reference_type,reference_id)",
                "idx_product_create_requests_unconfirmed UNIQUE product_create_requests(batch_unconfirmed)",
                "idx_products_department_id products(department_id)",
                "idx_products_instore_code UNIQUE products(instore_code)",
                "idx_products_is_discontinued products(is_discontinued)",
                "idx_products_jan_code products(jan_code)",
                "idx_receiving_records_idempotency UNIQUE receiving_records(idempotency_key)",
                "idx_register_documents_sale register_documents(sale_id)",
                "idx_register_items_product UNIQUE register_items(product_code)",
                "idx_sale_lines_ask sale_lines(outcome)",
                "idx_sale_lines_original sale_lines(original_sale_id,original_line_id)",
                "idx_sale_moves_product sale_moves(product_code)",
                "idx_sale_payments_paid_on sale_payments(paid_on)",
                "idx_sale_payments_sale sale_payments(sale_id)",
                "idx_sales_completed_on sales(completed_on)",
                "idx_sales_device_on sales(device_on)",
                "idx_stock_counts_product_id stock_counts(product_code,id)",
                "idx_stocktake_items_count stocktake_items(count_id)",
                "idx_store_answers_moved_on store_answers(moved_on)",
                "idx_store_answers_target store_answers(sale_id,line_id,id)",
                "idx_transfer_items_record_product UNIQUE transfer_items(transfer_record_id,product_code)",
                "idx_transfer_records_idempotency UNIQUE transfer_records(idempotency_key)",
                "receiving_drafts_by_state receiving_drafts(state,updated_at,draft_id)",
            ]
        );
    }

    #[test]
    fn test_migration_req903_child_tables_reference_products() {
        // REQ-903: 商品を指す表は `products` を参照し、子のある商品は消せない
        let (_dir, conn) = setup_test_db();
        for child in [
            "receiving_items",
            "disposal_items",
            "transfer_items",
            "inventory_movements",
            "price_history",
            "stocktake_items",
            "stock_counts",
            "sale_lines",
            "sale_moves",
            "register_items",
            "register_sends",
        ] {
            assert_eq!(
                texts(
                    &conn,
                    &format!("SELECT \"from\" FROM pragma_foreign_key_list('{child}') WHERE \"table\" = 'products'")
                ),
                ["product_code"],
                "{child}"
            );
        }
        seed_product(&conn, "FK-1");
        crate::db::test_support::insert_initial_stock_movement(&conn, "FK-1", 1, 1);
        assert_refused(
            conn.execute("DELETE FROM products WHERE product_code = 'FK-1'", []),
            "FOREIGN KEY",
            "子のある商品",
        );
    }

    #[test]
    fn test_initial_departments_req903_data() {
        // REQ-903 / master-tables §2: 部門の初期データは 21 行
        let (_dir, conn) = setup_test_db();
        assert_eq!(
            texts(
                &conn,
                "SELECT id || ' ' || name FROM departments ORDER BY id"
            ),
            [
                "1 その他小物",
                "2 ヘア雑貨",
                "3 毛糸",
                "4 手芸等材料",
                "5 他化粧品",
                "6 バッグ",
                "7 エプロン",
                "8 布",
                "9 糸",
                "10 ゴム",
                "11 食品",
                "12 宅急便",
                "13 トワニー",
                "14 雑貨",
                "15 帽子",
                "16 ビューティ関連",
                "17 本",
                "18 ボタン",
                "19 ファスナー",
                "20 針",
                "21 ノンリンク",
            ]
        );
    }

    #[test]
    fn test_check_constraints_req903_products() {
        // REQ-903 / SPEC-UNIT-D1 / D-128: 単位の CHECK は `ProductStockUnit` の一覧と同じ。税率と店内コードの形も見る
        let codes: Vec<String> = ProductStockUnit::ALL
            .iter()
            .map(|unit| format!("'{}'", unit.as_str()))
            .collect();
        let check = format!("CHECK(stock_unit IN ({}))", codes.join(","));
        assert!(super::BASE_SCHEMA.contains(&check), "{check}");

        let (_dir, conn) = setup_test_db();
        let insert = |code: &str, unit: &str, tax_rate: &str, instore_code: Option<&str>| {
            conn.execute(
                "INSERT INTO products (product_code, name, department_id, selling_price, cost_price_centi,
                     stock_unit, tax_rate, instore_code, created_at, updated_at)
                 VALUES (?1, '合成の商品', 1, 100, 8333, ?2, ?3, ?4, '2026-10-21T00:00:00', '2026-10-21T00:00:00')",
                params![code, unit, tax_rate, instore_code],
            )
        };
        for unit in ProductStockUnit::ALL {
            insert(unit.as_str(), unit.as_str(), "10", None).unwrap();
        }
        for unit in ["roll", "cm", "kg"] {
            assert_refused(insert("X", unit, "10", None), "CHECK", unit);
        }
        for tax_rate in ["8", "0"] {
            insert(&format!("TAX-{tax_rate}"), "pcs", tax_rate, None).unwrap();
        }
        for tax_rate in ["15", "5"] {
            assert_refused(insert("X", "pcs", tax_rate, None), "CHECK", tax_rate);
        }

        insert("CODE-1", "pcs", "10", Some("2401000010019")).unwrap();
        assert_refused(
            insert("CODE-2", "pcs", "10", Some("2401000010019")),
            "UNIQUE",
            "同じ店内コード",
        );
        for bad in [
            "4901234567887",
            "240100001001",
            "24010000100190",
            "24010000１0016",
            "24010000a0016",
        ] {
            assert_refused(insert("CODE-3", "pcs", "10", Some(bad)), "CHECK", bad);
        }
    }

    #[test]
    fn test_check_constraints_req903_stock_range_copy() {
        // REQ-903 / SPEC-STK-CNT-D9 / MNT-03-D14: 在庫の写しの 3 列の組。既定は 0・NULL・NULL
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "VL-1");
        assert_eq!(
            dump(
                &conn,
                "SELECT stock_recheck, stock_range_low, stock_range_high FROM products"
            ),
            [vec![Value::Integer(0), Value::Null, Value::Null]]
        );
        let set = |recheck: i64, low: Option<i64>, high: Option<i64>| {
            conn.execute(
                "UPDATE products SET stock_recheck = ?1, stock_range_low = ?2, stock_range_high = ?3",
                params![recheck, low, high],
            )
        };
        for (recheck, low, high) in [
            (1, None, None),
            (1, Some(5), None),
            (1, Some(6), Some(5)),
            (0, Some(4), Some(5)),
            (2, None, None),
        ] {
            assert_refused(
                set(recheck, low, high),
                "CHECK",
                &format!("{recheck} {low:?} {high:?}"),
            );
        }
        for (recheck, low, high) in [
            (1, Some(4), Some(5)),
            (1, Some(5), Some(5)),
            (0, None, None),
        ] {
            assert_eq!(set(recheck, low, high).unwrap(), 1);
        }
    }

    #[test]
    fn test_check_constraints_req903_movements_and_transfers() {
        // REQ-903 / transaction §11a・11b / MNT-03-D22: 入出庫の種類と参照、詰め替えの 2 表が誤った行を断る
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "VT-1");
        seed_product(&conn, "VT-2");
        let movement = |movement_type: &str, reference: Option<&str>, date: &str| {
            conn.execute(
                "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                     reference_type, reference_id, created_at, business_date)
                 VALUES ('VT-1', ?1, -3, -3, ?2, 1, '2026-06-01T10:00:00', ?3)",
                params![movement_type, reference, date],
            )
        };
        for (movement_type, reference) in [
            ("receiving", Some("receiving_record")),
            ("disposal", Some("disposal_record")),
            ("transfer", Some("transfer_record")),
            ("stocktake", Some("stocktake")),
            ("receiving", None),
        ] {
            assert_eq!(movement(movement_type, reference, "2026-06-01").unwrap(), 1);
        }
        for (movement_type, reference, date) in [
            ("convert", None, "2026-06-01"),
            ("return", None, "2026-06-01"),
            ("transfer", Some("convert_record"), "2026-06-01"),
            ("transfer", Some("transfer_record"), "2026-6-1"),
        ] {
            assert_refused(
                movement(movement_type, reference, date),
                "CHECK",
                &format!("{movement_type} {reference:?} {date}"),
            );
        }

        let record = |date: &str, key: &str| {
            conn.execute(
                "INSERT INTO transfer_records (transfer_date, idempotency_key, request_fingerprint, created_at)
                 VALUES (?1, ?2, 'fp', '2026-06-01T10:00:00')",
                params![date, key],
            )
        };
        assert_eq!(record("2026-06-01", "vt-ok").unwrap(), 1);
        let record_id = conn.last_insert_rowid();
        assert_refused(record("2026-06-01", "vt-ok"), "UNIQUE", "同じ鍵");
        for (date, key) in [
            ("2026-06-01", ""),
            ("2026-6-1", "vt-shape"),
            ("2026/06/01", "vt-slash"),
        ] {
            assert_refused(record(date, key), "CHECK", &format!("{date} {key}"));
        }
        let item = |code: &str, direction: &str, quantity: i64| {
            conn.execute(
                "INSERT INTO transfer_items (transfer_record_id, product_code, direction, quantity)
                 VALUES (?1, ?2, ?3, ?4)",
                params![record_id, code, direction, quantity],
            )
        };
        assert_eq!(item("VT-1", "out", 3).unwrap(), 1);
        for (direction, quantity) in [("x", 1), ("in", 0), ("in", -1)] {
            assert_refused(
                item("VT-2", direction, quantity),
                "CHECK",
                &format!("{direction} {quantity}"),
            );
        }
        // 同じ記録の同じ商品の 2 行目（向きを問わない）
        assert_refused(item("VT-1", "in", 1), "UNIQUE", "同じ商品の 2 行目");
        assert_eq!(item("VT-2", "in", 6).unwrap(), 1);
    }

    #[test]
    fn test_check_constraints_req205_stock_counts() {
        // REQ-205 / SPEC-STK-CNT-D9: 計数の表の CHECK と外部キー
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "VL-1");
        let insert = |code: &str, value: i64, date: &str, seen: Option<i64>| {
            conn.execute(
                "INSERT INTO stock_counts (product_code, count_value, business_date, seen_movement_id, counted_at)
                 VALUES (?1, ?2, ?3, ?4, '2026-04-01T10:00:00')",
                params![code, value, date, seen],
            )
        };
        let day = "2026-04-01";
        assert_eq!(insert("VL-1", 0, day, Some(0)).unwrap(), 1);
        for (value, date, seen) in [(-1, day, 0), (1, day, -1), (1, "2026-4-1", 0)] {
            assert_refused(
                insert("VL-1", value, date, Some(seen)),
                "CHECK",
                &format!("{value} {date} {seen}"),
            );
        }
        assert_refused(insert("VL-1", 1, day, None), "NOT NULL", "印が無い");
        assert_refused(
            insert("VL-NONE", 1, day, Some(0)),
            "FOREIGN KEY",
            "無い商品",
        );
    }

    #[test]
    fn test_check_constraints_req205_req108_stocktake_and_wholesaler() {
        // REQ-205 / REQ-108 / MNT-03-D27・D29 / SPEC-STK-CNT-D9: 棚卸しの差し替え、評価の行、初期在庫の選択、
        // 年内の境、問屋の名、入庫の問屋、年内の選択
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "VW-001");
        conn.execute_batch(
            "INSERT INTO receiving_records (receiving_date, idempotency_key, request_fingerprint, created_at)
                 VALUES ('2026-12-21', 'vw-key', 'vw-fp', '2026-12-21T09:00:00');
             INSERT INTO receiving_items (receiving_record_id, product_code, quantity, cost_price_centi)
                 VALUES (1, 'VW-001', 3, 10000);
             INSERT INTO stocktakes (started_at, start_count_id) VALUES ('2026-12-28T09:00:00', 0);
             INSERT INTO stocktake_items (stocktake_id, product_code, valuation_quantity,
                     valuation_cost_price_centi, next_year_quantity)
                 VALUES (1, 'VW-001', 3, 100, 0);",
        )
        .unwrap();
        // 1 つの棚卸しを差し替えられるのは 1 つだけ
        let replace = |replaces: i64| {
            conn.execute(
                "INSERT INTO stocktakes (started_at, start_count_id, replaces_id)
                 VALUES ('2027-01-05T09:00:00', 0, ?1)",
                [replaces],
            )
        };
        assert_eq!(replace(1).unwrap(), 1);
        assert_refused(replace(1), "UNIQUE", "2 つ目の差し替え");
        assert_refused(replace(99), "FOREIGN KEY", "差し替える棚卸しが無い");
        // 評価の行は、1 つの棚卸しに商品ごとに 1 つ。評価に使った計数は在るもの
        let item = |quantity: i64, count_id: Option<i64>| {
            conn.execute(
                "INSERT INTO stocktake_items (stocktake_id, product_code, count_id, valuation_quantity,
                     valuation_cost_price_centi, next_year_quantity)
                 VALUES (2, 'VW-001', ?2, ?1, 100, 0)",
                params![quantity, count_id],
            )
        };
        assert_refused(item(-1, None), "CHECK", "負の評価の数");
        assert_refused(item(1, Some(99)), "FOREIGN KEY", "計数が無い");
        assert_eq!(item(1, None).unwrap(), 1);
        assert_refused(item(1, None), "UNIQUE", "同じ商品の 2 行目");
        let choose_initial = |value: Option<i64>| {
            conn.execute(
                "UPDATE stocktake_items SET initial_stock_included = ?1 WHERE stocktake_id = 1",
                [value],
            )
        };
        for bad in [2, -1] {
            assert_refused(choose_initial(Some(bad)), "CHECK", &bad.to_string());
        }
        for value in [Some(0), Some(1), None] {
            assert_eq!(choose_initial(value).unwrap(), 1);
        }

        let wholesaler = |name: &str, cutoff: Option<&str>| {
            conn.execute(
                "INSERT INTO wholesalers (name, year_end_cutoff, created_at)
                 VALUES (?1, ?2, '2026-12-01T00:00:00')",
                params![name, cutoff],
            )
        };
        assert_eq!(wholesaler("問屋 A", Some("12-20")).unwrap(), 1);
        assert_eq!(wholesaler("問屋 B", None).unwrap(), 1);
        for bad in ["1220", "12/20", "2026-12-20"] {
            assert_refused(wholesaler("問屋 X", Some(bad)), "CHECK", bad);
        }
        assert_refused(wholesaler("問屋 A", None), "UNIQUE", "同じ名前");
        let set_wholesaler =
            |id: i64| conn.execute("UPDATE receiving_records SET wholesaler_id = ?1", [id]);
        assert_refused(set_wholesaler(99), "FOREIGN KEY", "無い問屋");
        assert_eq!(set_wholesaler(1).unwrap(), 1);

        // 年内か翌年かの答えは、聞いた境と必ず組で持つ（D-204）
        let answer = |next_year: Option<i64>, cutoff: Option<&str>| {
            conn.execute(
                "UPDATE receiving_items SET next_year = ?1, asked_cutoff = ?2",
                params![next_year, cutoff],
            )
        };
        for (next_year, cutoff) in [(2, Some("12-20")), (-1, Some("12-20")), (1, None)] {
            let refused = answer(Some(next_year), cutoff);
            assert_refused(refused, "CHECK", &format!("{next_year} {cutoff:?}"));
        }
        assert_refused(answer(None, Some("12-20")), "CHECK", "答えの無い境");
        for (next_year, cutoff) in [
            (Some(0), Some("12-20")),
            (Some(1), Some("12-20")),
            (None, None),
        ] {
            assert_eq!(answer(next_year, cutoff).unwrap(), 1);
        }
        let in_count = |count_id: Option<i64>| {
            conn.execute(
                "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                     created_at, business_date, in_count_id)
                 SELECT product_code, 'receiving', 1, 1, '2026-12-01T00:00:00', '2026-12-01', ?1
                 FROM products LIMIT 1",
                [count_id],
            )
        };
        assert_refused(in_count(Some(-1)), "CHECK", "-1");
        for value in [Some(0), Some(1), None] {
            assert_eq!(in_count(value).unwrap(), 1);
        }
    }

    #[test]
    fn test_check_constraints_req208_record_headers() {
        // REQ-208 / REQ-903 / MNT-03-D24: 記録の 3 表の鍵・指紋
        let (_dir, conn) = setup_test_db();
        for (table, date) in [
            ("receiving_records", "receiving_date"),
            ("disposal_records", "disposal_date"),
            ("transfer_records", "transfer_date"),
        ] {
            let insert = |key: Option<&str>, fingerprint: &str| {
                conn.execute(
                    &format!(
                        "INSERT INTO {table} ({date}, idempotency_key, request_fingerprint, created_at)
                         VALUES ('2026-04-06', ?1, ?2, '2026-04-06T00:00:00')"
                    ),
                    params![key, fingerprint],
                )
            };
            assert_eq!(insert(Some("key"), "fp").unwrap(), 1);
            assert_refused(insert(None, "fp"), "NOT NULL", table);
            assert_refused(insert(Some(""), "fp"), "CHECK", table);
            assert_refused(insert(Some("key-2"), ""), "CHECK", table);
            assert_refused(insert(Some("key"), "fp-2"), "UNIQUE", table);
        }
    }

    #[test]
    fn test_check_constraints_req101_instore_code_tables() {
        // REQ-101 / D-214 / MNT-03-D31: 次の通し番号は 1 行だけで 1 から始まり、使い切り（上限の次）まで持てる
        let (_dir, conn) = setup_test_db();
        assert_eq!(
            dump(&conn, "SELECT id, next_no FROM instore_code_sequence"),
            [vec![Value::Integer(1), Value::Integer(1)]]
        );
        let set = |next: i64| conn.execute("UPDATE instore_code_sequence SET next_no = ?1", [next]);
        assert_eq!(set(100_000_000).unwrap(), 1);
        for outside in [0, 100_000_001] {
            assert_refused(set(outside), "CHECK", "通し番号の範囲");
        }
        assert_refused(
            conn.execute("INSERT INTO instore_code_sequence VALUES (2, 1)", []),
            "CHECK",
            "2 行目",
        );
    }

    #[test]
    fn test_check_constraints_req401_register_sales() {
        // REQ-401 / register-tables: 正本に無い値を断る。通る行と 1 か所だけ違う行を並べる
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "P-1");
        conn.execute_batch(
            "INSERT INTO sales VALUES (NULL, 'A', 'd', 1, 'd', 1);
             INSERT INTO sale_lines VALUES ('A', 'a', 'handed_over', NULL, NULL, 100, 0, 'P-1', 1, 1, 'moves', NULL);
             INSERT INTO sale_lines VALUES ('A', 'r', 'returned', 'Z', NULL, 0, 0, NULL, NULL, NULL, 'ask', 'unknown_item');
             INSERT INTO sale_moves VALUES ('A', 'a', 0, 'P-1', -1);
             INSERT INTO sale_payments VALUES ('payment', 'p', 'A', 'd', 'other', '名前', 100);
             INSERT INTO sale_payments VALUES ('refund', 'r', NULL, 'd', NULL, NULL, -100);
             INSERT INTO register_documents VALUES ('payment', 'p', 'A', 1, 'u', '{}');
             INSERT INTO register_documents VALUES ('sale', 'A', NULL, NULL, 'u', '{}');
             INSERT INTO store_answers VALUES (NULL, 'A', 'a', '[]', NULL, 'c', NULL);
             INSERT INTO store_answers VALUES (NULL, 'A', NULL, NULL, 'd', 'c', NULL);",
        )
        .unwrap();
        #[rustfmt::skip]
        let refused = [
            // 番号の NULL、整数でない版、会計を指す会計
            ("register_documents", "NULL, 'x', NULL, NULL, 'u', '{}'"),
            ("register_documents", "'sale', NULL, NULL, NULL, 'u', '{}'"),
            ("register_documents", "'other', 'x', NULL, NULL, 'u', '{}'"),
            ("register_documents", "'payment', 'x', 'A', 0.5, 'u', '{}'"),
            ("register_documents", "'sale', 'x', 'A', NULL, 'u', '{}'"),
            // 番号の NULL、同じ会計の 2 行目、日が仮でない会計の端末の日
            ("sales", "NULL, NULL, 'd', 0, NULL, 0"),
            ("sales", "NULL, 'A', 'd', 0, NULL, 0"),
            ("sales", "NULL, 'B', NULL, 0, NULL, 0"),
            ("sales", "NULL, 'B', 'd', 0, 'd', 0"),
            ("sales", "NULL, 'B', 'd', 2, NULL, 0"),
            ("sales", "NULL, 'B', 'd', 0, NULL, 2"),
            ("sale_lines", "NULL, 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', NULL, 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'B', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'other', NULL, NULL, 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'handed_over', 'Z', NULL, 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'handed_over', NULL, 'z', 1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 0.5, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, -1, 0, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, -1, NULL, NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, '無い品', 1, NULL, 'no_stock', NULL"),
            // 品と部門は一緒に決まる。無い部門も断る
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, 'P-1', NULL, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, 1, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, 'P-1', 999, NULL, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, 0, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, 1.5, 'no_stock', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'other', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'ask', NULL"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'ask', 'over_returned'"),
            ("sale_lines", "'A', 'b', 'returned', NULL, NULL, 1, 0, NULL, NULL, NULL, 'moves', 'unknown_item'"),
            ("sale_moves", "NULL, 'a', 1, 'P-1', 1"),
            ("sale_moves", "'A', 'a', NULL, 'P-1', 1"),
            ("sale_moves", "'A', 'a', 2, 'P-1', 1"),
            ("sale_moves", "'A', 'a', 1, 'P-1', 0"),
            ("sale_moves", "'A', 'a', 1, 'P-1', 0.5"),
            ("sale_moves", "'A', 'a', 1, NULL, 1"),
            ("sale_moves", "'A', 'z', 0, 'P-1', 1"),
            ("sale_moves", "'A', 'a', 1, '無い品', 1"),
            ("sale_payments", "NULL, 'x', 'A', 'd', NULL, NULL, 1"),
            ("sale_payments", "'unlisted', NULL, 'A', 'd', NULL, NULL, 1"),
            ("sale_payments", "'other', 'x', 'A', 'd', NULL, NULL, 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', NULL, '名前だけ', 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'other', NULL, 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'cash', '名前', 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'coin', NULL, 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'cash', NULL, 0"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'cash', NULL, -1"),
            ("sale_payments", "'refund', 'x', 'A', 'd', 'cash', NULL, 1"),
            ("sale_payments", "'payment', 'x', 'A', 'd', 'cash', NULL, 0.5"),
            // 行への答えは moves だけ、日の答えは moved_on だけを持つ
            ("store_answers", "NULL, 'A', NULL, NULL, NULL, 'c', NULL"),
            ("store_answers", "NULL, 'A', 'a', NULL, NULL, 'c', NULL"),
            ("store_answers", "NULL, 'A', 'a', '[]', 'd', 'c', NULL"),
            ("store_answers", "NULL, 'A', 'a', NULL, 'd', 'c', NULL"),
            ("store_answers", "NULL, 'A', NULL, '[]', NULL, 'c', NULL"),
            ("store_answers", "NULL, NULL, NULL, NULL, 'd', 'c', NULL"),
        ];
        for (table, values) in refused {
            let result = conn.execute(&format!("INSERT INTO {table} VALUES ({values})"), []);
            assert!(
                matches!(&result, Err(rusqlite::Error::SqliteFailure(error, _))
                    if error.code == rusqlite::ErrorCode::ConstraintViolation),
                "{table} ({values}): {result:?}"
            );
        }
    }

    #[test]
    fn test_check_constraints_req402_register_items() {
        // REQ-402 / register-tables 32・33: 正本に無い値を断る。通る行と 1 か所だけ違う行を並べる
        let (_dir, conn) = setup_test_db();
        for code in ["P-1", "P-2", "P-3"] {
            seed_product(&conn, code);
        }
        conn.execute_batch(
            "INSERT INTO register_items VALUES ('now', 'P-1', 'P-1', '{}', '{}', '[]', 0, 0, 0);
             INSERT INTO register_items VALUES ('gone', 'P-1', NULL, '{}', '{}', '[]', 0, 1, 1);
             INSERT INTO register_items VALUES ('open', NULL, NULL, '{}', '{}', '[]', 0, 0, 0);
             INSERT INTO register_items VALUES ('only', NULL, NULL, '{}', '{}', '[]', 1, 0, 0);
             INSERT INTO register_sends VALUES ('P-1', 'k-1', 'now', '{}', '{}', 't', 1, 1, NULL);
             INSERT INTO register_sends VALUES ('P-2', 'k-2', NULL, NULL, '{}', 't', 2, 2, 'unknown');",
        )
        .unwrap();
        #[rustfmt::skip]
        let refused = [
            ("register_items", "NULL, NULL, NULL, '{}', '{}', '[]', 0, 0, 0"),
            ("register_items", "'now', NULL, NULL, '{}', '{}', '[]', 0, 0, 0"),
            ("register_items", "'x', '無い品', NULL, '{}', '{}', '[]', 0, 0, 0"),
            // 1 つの商品を、レジの今の 2 つの品に結ばない
            ("register_items", "'x', 'P-1', NULL, '{}', '{}', '[]', 0, 0, 0"),
            ("register_items", "'x', NULL, NULL, NULL, '{}', '[]', 0, 0, 0"),
            ("register_items", "'x', NULL, NULL, '{}', NULL, '[]', 0, 0, 0"),
            ("register_items", "'x', NULL, NULL, '{}', '{}', NULL, 0, 0, 0"),
            ("register_items", "'x', NULL, NULL, '{}', '{}', '[]', 2, 0, 0"),
            ("register_items", "'x', NULL, NULL, '{}', '{}', '[]', 0, 2, 0"),
            ("register_items", "'x', NULL, NULL, '{}', '{}', '[]', 0, 1, 2"),
            ("register_items", "'x', 'P-3', NULL, '{}', '{}', '[]', 1, 0, 0"),
            ("register_items", "'x', NULL, NULL, '{}', '{}', '[]', 0, 0, 1"),
            ("register_sends", "NULL, 'k', NULL, NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-1', 'k', NULL, NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'無い品', 'k', NULL, NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-3', 'k-1', NULL, NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-3', NULL, NULL, NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-3', 'k', 'x', NULL, '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-3', 'k', NULL, '{}', '{}', 't', 1, 9, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, NULL, 't', 1, 9, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, '{}', NULL, 1, 9, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, '{}', 't', 0, 9, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, '{}', 't', 1, NULL, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, '{}', 't', 1, 2, NULL"),
            ("register_sends", "'P-3', 'k', NULL, NULL, '{}', 't', 1, 9, 'other'"),
        ];
        for (table, values) in refused {
            let result = conn.execute(&format!("INSERT INTO {table} VALUES ({values})"), []);
            assert!(
                matches!(&result, Err(rusqlite::Error::SqliteFailure(error, _))
                    if error.code == rusqlite::ErrorCode::ConstraintViolation),
                "{table} ({values}): {result:?}"
            );
        }
    }

    #[test]
    fn test_batch_req903_only_one_request_can_be_unconfirmed() {
        // REQ-903 / D-191: 登録の未確認の印は 1 か NULL で、付く行は 1 件だけ
        let (_dir, conn) = setup_test_db();
        let insert = |key: &str, unconfirmed: Option<i64>| {
            conn.execute(
                "INSERT INTO product_create_requests VALUES (?1, 'batch-v1:new', '{}', '2026-12-15', ?2)",
                params![key, unconfirmed],
            )
        };
        assert_refused(insert("bogus", Some(0)), "CHECK", "誤った印");
        insert("confirmed-1", None).unwrap();
        insert("confirmed-2", None).unwrap();
        insert("A", Some(1)).unwrap();
        assert_refused(insert("B", Some(1)), "UNIQUE", "2 件目の未確認");
    }
}
