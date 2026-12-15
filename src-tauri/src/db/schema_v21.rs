//! migration v21: 店内コードの列・採番表・登録の再送表と、Z004 の行エラーの種別の追加（D-188）
//!
//! docs/function-design/22-mnt-migration.md §30、docs/db-design/master-tables.md §1、
//! docs/db-design/pos-tables.md §12a に基づく実装。形は 22 §24 の vP と同じ（1 つの TX で写し、同じ TX で確かめる）。
//! 既存の商品キー・FK・全行を保つ。旧部門形式のキーを検出せず（TD-1258）、共有群へ発番せず、連動を変えない。
//! `csv_import_errors` を外部キーで参照する表は無いので `foreign_keys` は変えない。

use super::{migration_tx, DbError};
use rusqlite::{params, Connection};

/// 手順 4 の確かめの失敗の文（作り直しを指示しない。22 §24 の vP と同じ形）
const VERIFY_FAILED: &str = "商品と取込みエラーの記録を新しい形へ移せなかったので、この更新を取りやめ、この更新の変更は戻しました（同じ起動で先に済んだ別の更新は残ります）。起動し直しても同じ所で止まるときは、管理者に知らせてください。前の版のアプリで開けないときは、管理者が更新の前の backup に戻します（migration-recovery-runbook）";

/// 店内コードの形の CHECK（先頭 `24`・ASCII 数字ちょうど 13 桁。検査数字は BIZ。master §1）
const INSTORE_CODE_CHECK: &str = "length(instore_code) = 13 AND substr(instore_code, 1, 2) = '24' AND instore_code NOT GLOB '*[^0-9]*'";

/// `csv_import_errors` の列（写しと前後の比較で同じ並びを使う）
const ERROR_COLUMNS: &str = "id, csv_import_id, source_line_no, normalized_jan, raw_name, raw_quantity, raw_amount, error_type, error_message, created_at";

fn schema_sql() -> String {
    format!(
        "
ALTER TABLE products ADD COLUMN instore_code TEXT CHECK(instore_code IS NULL OR ({INSTORE_CODE_CHECK}));
CREATE UNIQUE INDEX idx_products_instore_code ON products(instore_code) WHERE instore_code IS NOT NULL;

CREATE TABLE instore_code_sequence (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    next_group_no INTEGER NOT NULL CHECK(next_group_no BETWEEN 1 AND 100000)
);
INSERT INTO instore_code_sequence (id, next_group_no) VALUES (1, 1);

CREATE TABLE instore_code_groups (
    group_no INTEGER PRIMARY KEY CHECK(group_no BETWEEN 1 AND 99999),
    next_branch_no INTEGER NOT NULL CHECK(next_branch_no BETWEEN 1 AND 1000)
);

CREATE TABLE instore_code_reservations (
    group_no INTEGER NOT NULL REFERENCES instore_code_groups(group_no),
    branch_no INTEGER NOT NULL CHECK(branch_no BETWEEN 1 AND 999),
    product_code TEXT NOT NULL UNIQUE,
    instore_code TEXT NOT NULL UNIQUE CHECK({INSTORE_CODE_CHECK}),
    csv_content_hash TEXT,
    csv_line_no INTEGER,
    created_at TEXT NOT NULL,
    PRIMARY KEY (group_no, branch_no)
);

CREATE TABLE product_create_requests (
    idempotency_key TEXT PRIMARY KEY CHECK(length(idempotency_key) > 0),
    request_fingerprint TEXT NOT NULL CHECK(length(request_fingerprint) > 0),
    result_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE csv_import_errors_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    csv_import_id INTEGER NOT NULL REFERENCES csv_imports(id),
    source_line_no INTEGER NOT NULL,
    normalized_jan TEXT,
    raw_name TEXT NOT NULL,
    raw_quantity TEXT NOT NULL,
    raw_amount TEXT NOT NULL,
    error_type TEXT NOT NULL CHECK(error_type IN ('unmatched_product','invalid_format','invalid_jan','invalid_number','possible_offset','undecidable','assignment_mismatch')),
    error_message TEXT NOT NULL,
    created_at TEXT NOT NULL
);
INSERT INTO csv_import_errors_new ({ERROR_COLUMNS}) SELECT {ERROR_COLUMNS} FROM csv_import_errors;
DROP TABLE csv_import_errors;
ALTER TABLE csv_import_errors_new RENAME TO csv_import_errors;
"
    )
}

type Rows = Vec<Vec<rusqlite::types::Value>>;

fn rows(conn: &Connection, sql: &str) -> Result<Rows, DbError> {
    let mut statement = conn.prepare(sql)?;
    let columns = statement.column_count();
    let rows = statement
        .query_map([], |row| (0..columns).map(|i| row.get(i)).collect())?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn error_sequence(conn: &Connection) -> Result<Option<i64>, DbError> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT seq FROM sqlite_sequence WHERE name = 'csv_import_errors'",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

/// v21（22 §30）
pub(crate) fn apply_instore_code_schema(conn: &Connection, version: i64) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    // 1. BEGIN（旧部門形式のキーで止める検査は置かない。TD-1258）
    conn.execute_batch("BEGIN;")
        .map_err(|e| DbError::MigrationFailed(format!("v{version} BEGIN失敗: {e}")))?;

    let result = (|| -> Result<(), DbError> {
        // 2. 移す前の商品キーと行エラーの全行、行エラーの採番の位置
        let product_keys_sql = "SELECT product_code FROM products ORDER BY product_code";
        let errors_sql = format!("SELECT {ERROR_COLUMNS} FROM csv_import_errors ORDER BY id");
        let keys_before = rows(conn, product_keys_sql)?;
        let errors_before = rows(conn, &errors_sql)?;
        let sequence_before = error_sequence(conn)?;

        // 3. 列・索引・表を足し、行エラーの表を CHECK を広げて作り直す
        conn.execute_batch(&schema_sql())?;
        // 作り直した表の AUTOINCREMENT は写した最大の id から始まるので、元の位置へ戻す（消えた行の id を使い回さない）
        if let Some(seq) = sequence_before {
            conn.execute(
                "UPDATE sqlite_sequence SET seq = ?1 WHERE name = 'csv_import_errors'",
                [seq],
            )?;
            if conn.changes() == 0 {
                conn.execute(
                    "INSERT INTO sqlite_sequence (name, seq) VALUES ('csv_import_errors', ?1)",
                    [seq],
                )?;
            }
        }
        #[cfg(test)]
        tests::run_after_schema_hook(conn);

        // 4. 個数・キー・全行と、外部キーの違反が 0 件であることを確かめる
        let keys_after = rows(conn, product_keys_sql)?;
        let errors_after = rows(conn, &errors_sql)?;
        let fk_violations = rows(conn, "SELECT * FROM pragma_foreign_key_check")?.len();
        if keys_after != keys_before || errors_after != errors_before || fk_violations != 0 {
            return Err(DbError::MigrationFailed(format!(
                "{VERIFY_FAILED}: products（{} -> {}）、csv_import_errors（{} -> {}）、foreign_key_check: {fk_violations}",
                keys_before.len(),
                keys_after.len(),
                errors_before.len(),
                errors_after.len()
            )));
        }

        // 5. 版を記録
        conn.execute(
            "INSERT INTO schema_versions (version, applied_at) VALUES (?1, ?2)",
            params![version, now],
        )?;
        Ok(())
    })();

    if let Err(error) = result {
        let message = match error {
            DbError::MigrationFailed(message) => message,
            other => format!("v{version} 店内コードの migration失敗: {other}"),
        };
        return Err(migration_tx::rollback_after_error(conn, message));
    }
    migration_tx::commit_transaction(conn, &format!("v{version} COMMIT失敗"))
}

/// v21 の版（22 §30）
#[cfg(test)]
pub(crate) const INSTORE_CODE_VERSION: i64 = 21;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::migration::{migrate, migrate_up_to};
    use crate::db::test_support::{dump, dump_v20_tables, write_synthetic_v20};
    use std::cell::Cell;

    thread_local! {
        /// 手順 4 の確かめを失敗させる test の hook（手順 3 の直後に呼ぶ）
        static AFTER_SCHEMA: Cell<Option<fn(&Connection)>> = const { Cell::new(None) };
    }

    pub(super) fn run_after_schema_hook(conn: &Connection) {
        if let Some(hook) = AFTER_SCHEMA.with(Cell::get) {
            hook(conn);
        }
    }

    pub(crate) struct HookGuard;
    impl Drop for HookGuard {
        fn drop(&mut self) {
            AFTER_SCHEMA.with(|hook| hook.set(None));
        }
    }
    /// v21 の確かめを失敗させる（復元の失敗注入の test も使う）
    pub(crate) fn fail_verification() -> HookGuard {
        AFTER_SCHEMA.with(|cell| {
            cell.set(Some(|conn| {
                conn.execute("DELETE FROM csv_import_errors WHERE id = 1", [])
                    .unwrap();
            }))
        });
        HookGuard
    }

    fn version(conn: &Connection) -> i64 {
        conn.query_row("SELECT MAX(version) FROM schema_versions", [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    fn table_dumps(conn: &Connection) -> Vec<(String, Rows)> {
        dump_v20_tables(conn)
    }

    #[test]
    fn test_migrate_v20_req903_normal_open_keeps_rows_and_adds_instore_code_schema() {
        // REQ-903 / REQ-101 / 22 §30 / D-188（Test Plan migrate_v20: 通常起動）
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v20.db");
        write_synthetic_v20(&path);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        assert_eq!(version(&conn), INSTORE_CODE_VERSION - 1);
        let before = table_dumps(&conn);

        // 旧部門形式のキー（`KE-0001`）があっても止まらない（TD-1258）
        migrate_up_to(&conn, INSTORE_CODE_VERSION).unwrap();

        assert_eq!(version(&conn), INSTORE_CODE_VERSION);
        assert_eq!(table_dumps(&conn), before, "写した全行のキー・値");
        assert!(dump(&conn, "SELECT * FROM pragma_foreign_key_check").is_empty());
        // 旧い共有群へ発番せず、連動と旧部門列の値を保つ（上の全行の一致が pos_stock_sync・code_prefix・next_seq を含む）
        assert_eq!(
            dump(
                &conn,
                "SELECT COUNT(*) FROM products WHERE instore_code IS NOT NULL"
            ),
            [vec![rusqlite::types::Value::Integer(0)]]
        );
        assert!(dump(&conn, "SELECT * FROM instore_code_reservations").is_empty());
        assert!(dump(&conn, "SELECT * FROM instore_code_groups").is_empty());
        assert!(dump(&conn, "SELECT * FROM product_create_requests").is_empty());
        assert_eq!(
            dump(&conn, "SELECT next_group_no FROM instore_code_sequence"),
            [vec![rusqlite::types::Value::Integer(1)]]
        );
        // 発番待ち・基準回数・書出し識別値の key は行なしで始まる（22 §30）
        assert!(dump(
            &conn,
            "SELECT key FROM app_settings
             WHERE key IN ('instore_issue_wait','instore_issue_baseline','plu_export_id')"
        )
        .is_empty());
        // 行エラーの採番の位置は移す前のまま（消えた行の id を使い回さない）
        assert_eq!(
            dump(
                &conn,
                "SELECT seq FROM sqlite_sequence WHERE name = 'csv_import_errors'"
            ),
            [vec![rusqlite::types::Value::Integer(4)]]
        );

        // pos-tables §12a の新しい 3 種を保存でき、未知の値は拒む
        let insert = |error_type: &str| {
            conn.execute(
                "INSERT INTO csv_import_errors (csv_import_id, source_line_no, raw_name, raw_quantity,
                     raw_amount, error_type, error_message, created_at)
                 VALUES (1, 9, '合成', '1', '100', ?1, '合成の行エラー', '2026-12-10T10:00:00')",
                [error_type],
            )
        };
        for accepted in ["possible_offset", "undecidable", "assignment_mismatch"] {
            assert_eq!(insert(accepted).unwrap(), 1, "{accepted}");
        }
        assert!(insert("unknown_type").is_err());
        assert_eq!(
            dump(
                &conn,
                "SELECT MIN(id) FROM csv_import_errors WHERE error_type = 'possible_offset'"
            ),
            [vec![rusqlite::types::Value::Integer(5)]]
        );

        // 店内コードの列: 形の CHECK と、値のある行だけの一意
        let set = |code: &str, instore: &str| {
            conn.execute(
                "UPDATE products SET instore_code = ?2 WHERE product_code = ?1",
                [code, instore],
            )
        };
        assert_eq!(set("4901234567894", "2401000010019").unwrap(), 1);
        assert!(set("KE-0001", "2401000010019").is_err(), "一意");
        for bad in [
            "4901234567887",
            "240100001001",
            "24010000100190",
            "24010000１0016",
            "24010000a0016",
        ] {
            assert!(set("KE-0001", bad).is_err(), "{bad}");
        }

        // 開き直しても同じ（再適用しない）
        drop(conn);
        let reopened = Connection::open(&path).unwrap();
        migrate(&reopened).unwrap();
        assert_eq!(version(&reopened), crate::db::migration::app_max_version());
        assert_eq!(
            dump(
                &reopened,
                "SELECT version FROM schema_versions WHERE version IN (21,22) ORDER BY version"
            )
            .len(),
            2
        );
    }

    #[test]
    fn test_migrate_v20_req903_restore_route_inspects_restores_and_reopens_with_same_rows() {
        // REQ-903 / REQ-901 / 22 §30、71 §71.7（Test Plan migrate_v20: 控えの検査 → 復元 → 再オープン）:
        // 同じ内容の v20 を控えとして戻しても、版は 21 を経て最新版、写した全行が一致し、FK 違反は 0 件。
        // 失敗の注入では元の DB へ戻り、控えは検査の前と同じ bytes のまま
        use crate::mnt::backup::{inspect_backup, restore_backup, RestoreError};
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("v20-backup.db");
        write_synthetic_v20(&backup);
        let backup_bytes = std::fs::read(&backup).unwrap();
        // 期待: 同じ内容の v20（控えの写し。作成の時刻まで同じ）を通常起動で移した行。
        // 復元の 6a が変える表は下で別に確かめる
        let twin = dir.path().join("v20-twin.db");
        std::fs::copy(&backup, &twin).unwrap();
        let twin = Connection::open(&twin).unwrap();
        migrate(&twin).unwrap();
        // 6a が書く表（PLU の未反映・設定・復元の操作ログ）を除いた全表と、商品の PLU の未反映の外の列
        let rows = |conn: &Connection| {
            let tables: Vec<_> = table_dumps(conn)
                .into_iter()
                .filter(|(name, _)| {
                    !["products", "app_settings", "operation_logs"].contains(&name.as_str())
                })
                .collect();
            let products = dump(
                conn,
                "SELECT product_code, jan_code, name, department_id, selling_price, cost_price_centi,
                        stock_quantity, pos_stock_sync, plu_target, is_discontinued, instore_code
                 FROM products ORDER BY product_code",
            );
            (tables, products)
        };
        let expected = rows(&twin);

        inspect_backup(&backup).unwrap();
        assert_eq!(
            std::fs::read(&backup).unwrap(),
            backup_bytes,
            "検査は控えを変えない"
        );

        // 失敗の注入: 復元の中の移行の確かめが失敗 → 元の DB へ戻った結果を返し、控えは同じ bytes
        let db_path = dir.path().join("current.db");
        let current = crate::db::init_database(db_path.to_str().unwrap()).unwrap();
        let guard = fail_verification();
        let failed = restore_backup(
            current,
            &backup,
            &db_path,
            crate::biz::instore_code::allows_pair,
        );
        drop(guard);
        assert!(
            matches!(failed, Err(RestoreError::Recovered(_))),
            "{:?}",
            failed.err()
        );
        assert_eq!(std::fs::read(&backup).unwrap(), backup_bytes);
        let current = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(version(&current), crate::db::migration::app_max_version());
        assert_eq!(
            dump(
                &current,
                "SELECT version FROM schema_versions WHERE version IN (21,22) ORDER BY version"
            )
            .len(),
            2
        );
        assert!(
            dump(&current, "SELECT product_code FROM products").is_empty(),
            "元の DB のまま"
        );

        // 成功: 版 21 を経て最新版・全行一致・FK 違反 0 件。6a は対象の商品を未反映にし、欠落品の一覧を空の配列で置く
        let (restored, result) = restore_backup(
            current,
            &backup,
            &db_path,
            crate::biz::instore_code::allows_pair,
        )
        .unwrap();
        assert_eq!(version(&restored), crate::db::migration::app_max_version());
        assert_eq!(
            dump(
                &restored,
                "SELECT version FROM schema_versions WHERE version IN (21,22) ORDER BY version"
            )
            .len(),
            2
        );
        assert_eq!(rows(&restored), expected);
        assert!(dump(&restored, "SELECT * FROM pragma_foreign_key_check").is_empty());
        assert!(dump(
            &restored,
            "SELECT product_code FROM products WHERE plu_target = 1 AND plu_dirty = 0"
        )
        .is_empty());
        // 復元の前の DB の採番表は初期のまま（未発番）なので採用せず、控えの表から発番待ちで始まる（71 §71.7 ステップ 6a の 5）
        assert!(result.used_backup_allocation && result.missing_products.is_empty());
        assert_eq!(
            dump(
                &restored,
                "SELECT value FROM app_settings WHERE key = 'restore_missing_products'"
            ),
            [vec![rusqlite::types::Value::Text("[]".to_string())]]
        );
        assert_eq!(std::fs::read(&backup).unwrap(), backup_bytes);

        // 再オープン
        drop(restored);
        let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(version(&reopened), crate::db::migration::app_max_version());
        assert_eq!(
            dump(
                &reopened,
                "SELECT version FROM schema_versions WHERE version IN (21,22) ORDER BY version"
            )
            .len(),
            2
        );
        assert_eq!(rows(&reopened), expected);
    }

    #[test]
    fn test_migrate_v20_req903_verification_failure_rolls_back_whole_migration() {
        // REQ-903 / 22 §30 / MNT-03-D1（AC: 失敗注入時は移行前の版と全行が一致）
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v20.db");
        write_synthetic_v20(&path);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let before = table_dumps(&conn);
        let schema_before = dump(
            &conn,
            "SELECT type, name, sql FROM sqlite_master ORDER BY type, name",
        );

        let guard = fail_verification();
        let error = migrate(&conn).unwrap_err();
        drop(guard);

        assert!(
            matches!(&error, DbError::MigrationFailed(message) if message.contains("csv_import_errors（4 -> 3）")),
            "{error}"
        );
        assert!(conn.is_autocommit());
        assert_eq!(version(&conn), INSTORE_CODE_VERSION - 1);
        assert_eq!(table_dumps(&conn), before);
        assert_eq!(
            dump(
                &conn,
                "SELECT type, name, sql FROM sqlite_master ORDER BY type, name"
            ),
            schema_before
        );

        // 失敗の後の起動で当たる
        migrate_up_to(&conn, INSTORE_CODE_VERSION).unwrap();
        assert_eq!(version(&conn), INSTORE_CODE_VERSION);
        assert_eq!(table_dumps(&conn), before);
    }

    #[test]
    fn test_migrate_v20_req903_fresh_database_reaches_v21() {
        // REQ-903 / 22 §30: 空の DB でも当たる
        let conn = Connection::open_in_memory().unwrap();
        migrate_up_to(&conn, INSTORE_CODE_VERSION).unwrap();
        assert_eq!(version(&conn), INSTORE_CODE_VERSION);
        assert!(dump(&conn, "SELECT * FROM csv_import_errors").is_empty());
    }
}
