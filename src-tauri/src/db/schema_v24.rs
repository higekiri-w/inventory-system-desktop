//! migration v24: 番号入りCSV の準備の対応を `instore_code_csv_lines` へ移し、予約の表から CSV の 2 列を外す（TD-1307）
//!
//! docs/function-design/22-mnt-migration.md §32（MNT-03-D31）、docs/db-design/master-tables.md §1 に基づく実装。
//! 形は 22 §30 の v21 と同じ（1 つの TX で写し、同じ TX で確かめる）。予約の行は消さず、残す列の値も変えない。

use super::{migration_tx, DbError};
use rusqlite::{params, types::Value, Connection};

/// 確かめの失敗の文（作り直しを指示しない。22 §24 の vP と同じ形）
const VERIFY_FAILED: &str = "店内コードの予約と番号入りCSVの準備の記録を新しい形へ移せなかったので、この更新を取りやめ、この更新の変更は戻しました（同じ起動で先に済んだ別の更新は残ります）。起動し直しても同じ所で止まるときは、管理者に知らせてください。前の版のアプリで開けないときは、管理者が更新の前の backup に戻します（migration-recovery-runbook）";

/// 予約の表に残す列（前後の比較で同じ並びを使う）
const RESERVATIONS_SQL: &str = "SELECT group_no, branch_no, product_code, instore_code, created_at
     FROM instore_code_reservations ORDER BY group_no, branch_no";

const CSV_LINES_SQL: &str = "SELECT csv_content_hash, csv_line_no, instore_code
     FROM instore_code_csv_lines ORDER BY csv_content_hash, csv_line_no";

/// 手順 2〜4: 対応の表を作り、予約の 2 列から写してから、その 2 列を外す
const SCHEMA_SQL: &str = "
CREATE TABLE instore_code_csv_lines (
    csv_content_hash TEXT NOT NULL,
    csv_line_no INTEGER NOT NULL,
    instore_code TEXT NOT NULL REFERENCES instore_code_reservations(instore_code),
    PRIMARY KEY (csv_content_hash, csv_line_no)
);
INSERT INTO instore_code_csv_lines (csv_content_hash, csv_line_no, instore_code)
    SELECT csv_content_hash, csv_line_no, instore_code FROM instore_code_reservations
    WHERE csv_content_hash IS NOT NULL;
ALTER TABLE instore_code_reservations DROP COLUMN csv_content_hash;
ALTER TABLE instore_code_reservations DROP COLUMN csv_line_no;
";

type Rows = Vec<Vec<Value>>;

fn rows(conn: &Connection, sql: &str) -> Result<Rows, DbError> {
    let mut statement = conn.prepare(sql)?;
    let columns = statement.column_count();
    let rows = statement
        .query_map([], |row| (0..columns).map(|i| row.get(i)).collect())?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// v24（22 §32）
pub(crate) fn apply_instore_csv_lines(conn: &Connection, version: i64) -> Result<(), DbError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute_batch("BEGIN;")
        .map_err(|e| DbError::MigrationFailed(format!("v{version} BEGIN失敗: {e}")))?;

    let result = (|| -> Result<(), DbError> {
        // 1. 移す前の予約（残す列）と、準備の対応の組（内容hash、元行、店内コード）を読む
        let reservations_before = rows(conn, RESERVATIONS_SQL)?;
        let lines_before = rows(
            conn,
            "SELECT csv_content_hash, csv_line_no, instore_code FROM instore_code_reservations
             WHERE csv_content_hash IS NOT NULL OR csv_line_no IS NOT NULL
             ORDER BY csv_content_hash, csv_line_no",
        )?;
        // 片方の列だけが空の予約は、どの内容のどの行の対応かが決まらない。黙って捨てずに止める
        let half_filled = lines_before
            .iter()
            .filter(|row| row[..2].contains(&Value::Null))
            .count();
        if half_filled != 0 {
            return Err(DbError::MigrationFailed(format!(
                "{VERIFY_FAILED}: 内容と元行の片方だけが空の予約: {half_filled} 件"
            )));
        }

        // 2〜4. 表を作り、組を写し、予約の表から 2 列を外す
        conn.execute_batch(SCHEMA_SQL)?;
        #[cfg(test)]
        tests::run_after_copy_hook(conn);

        // 5. 予約の列と全行、対応の全行（予約先まで）、外部キーの違反が 0 件であることを確かめる。
        // 予約先が違うと、誤りが写しの欄で止まらず、その写しの上書きが別の品に及ぶ
        let columns = rows(
            conn,
            "SELECT name FROM pragma_table_info('instore_code_reservations') ORDER BY cid",
        )?;
        let expected_columns: Rows = [
            "group_no",
            "branch_no",
            "product_code",
            "instore_code",
            "created_at",
        ]
        .map(|name| vec![Value::Text(name.to_string())])
        .into();
        let reservations_after = rows(conn, RESERVATIONS_SQL)?;
        let lines_after = rows(conn, CSV_LINES_SQL)?;
        let fk_violations = rows(conn, "SELECT * FROM pragma_foreign_key_check")?.len();
        if columns != expected_columns
            || reservations_after != reservations_before
            || lines_after != lines_before
            || fk_violations != 0
        {
            let differing = lines_before
                .iter()
                .zip(&lines_after)
                .filter(|(before, after)| before != after)
                .count();
            return Err(DbError::MigrationFailed(format!(
                "{VERIFY_FAILED}: instore_code_reservations（{} -> {}、列の数: {}）、instore_code_csv_lines（{} -> {}、値の違う行: {differing}）、foreign_key_check: {fk_violations}",
                reservations_before.len(),
                reservations_after.len(),
                columns.len(),
                lines_before.len(),
                lines_after.len()
            )));
        }

        // 6. 版を記録する。trigger の RAISE(IGNORE) などで error なしに 0 行で終わったら、移した表だけを残さない
        // （版が進まないまま残ると、次の起動が、外した列を読んで止まる）
        let recorded = conn.execute(
            "INSERT INTO schema_versions (version, applied_at) VALUES (?1, ?2)",
            params![version, now],
        )?;
        if recorded != 1 {
            return Err(DbError::MigrationFailed(format!(
                "{VERIFY_FAILED}: 版の記録: {recorded} 行"
            )));
        }
        Ok(())
    })();

    if let Err(error) = result {
        let message = match error {
            DbError::MigrationFailed(message) => message,
            other => format!("v{version} 番号入りCSVの準備の対応の migration失敗: {other}"),
        };
        return Err(migration_tx::rollback_after_error(conn, message));
    }
    migration_tx::commit_transaction(conn, &format!("v{version} COMMIT失敗"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::instore_code_repo;
    use crate::db::migration::{app_max_version, migrate, migrate_up_to};
    use crate::db::test_support::dump;
    use std::cell::Cell;

    const VERSION: i64 = 24;

    thread_local! {
        /// 手順 5 の確かめを失敗させる test の hook（手順 4 の直後に呼ぶ。v21 の hook と同じ形）
        static AFTER_COPY: Cell<Option<fn(&Connection)>> = const { Cell::new(None) };
    }

    pub(super) fn run_after_copy_hook(conn: &Connection) {
        if let Some(hook) = AFTER_COPY.with(Cell::get) {
            hook(conn);
        }
    }

    struct HookGuard;
    impl Drop for HookGuard {
        fn drop(&mut self) {
            AFTER_COPY.with(|hook| hook.set(None));
        }
    }

    // 合成の値: 内容hash（64 桁）2 つと、検査数字の合う店内コード 4 つ
    const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    /// キーのある予約 2 つ（N-1・N-2）、番号＝商品キーの予約、フォームで発番した予約（CSV の列なし）
    const CODE_N1: &str = "2401000010019";
    const CODE_N2: &str = "2401000010026";
    const CODE_KEYLESS: &str = "2401000020018";
    const CODE_FORM: &str = "2401000030017";

    /// 合成の v23 の DB を file に作る。CSV の列のある予約 3 行（うち 1 行は別の内容）と、無い予約 1 行
    pub(crate) fn write_synthetic_v23(path: &std::path::Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_up_to(&conn, VERSION - 1).unwrap();
        conn.execute_batch(&format!(
            "UPDATE instore_code_sequence SET next_group_no = 4;
             INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (1, 3), (2, 2), (3, 2);
             INSERT INTO instore_code_reservations
                 (group_no, branch_no, product_code, instore_code, csv_content_hash, csv_line_no, created_at) VALUES
                 (1, 1, 'N-1', '{CODE_N1}', '{HASH_A}', 2, '2026-12-10T09:00:01'),
                 (1, 2, 'N-2', '{CODE_N2}', '{HASH_A}', 3, '2026-12-10T09:00:02'),
                 (2, 1, '{CODE_KEYLESS}', '{CODE_KEYLESS}', '{HASH_B}', 2, '2026-12-11T10:00:00'),
                 (3, 1, 'F-1', '{CODE_FORM}', NULL, NULL, '2026-12-12T11:00:00');"
        ))
        .unwrap();
        conn
    }

    /// 対応の表にあるはずの組（v23 の 2 列から、試験が独立に書いた期待値）
    fn expected_lines() -> Rows {
        [
            (HASH_A, 2, CODE_N1),
            (HASH_A, 3, CODE_N2),
            (HASH_B, 2, CODE_KEYLESS),
        ]
        .map(|(hash, line, code)| {
            vec![
                Value::Text(hash.to_string()),
                Value::Integer(line),
                Value::Text(code.to_string()),
            ]
        })
        .into()
    }

    fn version(conn: &Connection) -> i64 {
        conn.query_row("SELECT MAX(version) FROM schema_versions", [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    const SCHEMA_DUMP: &str =
        "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name";

    /// 全表の全行（表の名前の順、rowid の順）
    fn all_tables(conn: &Connection) -> Vec<(String, Rows)> {
        dump(
            conn,
            "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
        )
        .into_iter()
        .map(|row| {
            let Value::Text(table) = row[0].clone() else {
                panic!("表の名前を読めません");
            };
            let rows = dump(conn, &format!("SELECT * FROM \"{table}\" ORDER BY rowid"));
            (table, rows)
        })
        .collect()
    }

    fn reservation_columns(conn: &Connection) -> Vec<String> {
        dump(
            conn,
            "SELECT name FROM pragma_table_info('instore_code_reservations') ORDER BY cid",
        )
        .into_iter()
        .map(|row| match &row[0] {
            Value::Text(name) => name.clone(),
            other => panic!("列の名前を読めません: {other:?}"),
        })
        .collect()
    }

    #[test]
    fn test_migrate_v23_req903_moves_csv_lines_and_drops_two_columns() {
        // REQ-903 / REQ-104 / 22 §32（MNT-03-D31）: v23 を開くと版が 24 になり、予約の表は 5 列だけで残りの列の全行が
        // 前と同じ、対応の表の全行が v23 の 2 列の組と同じ、FK 違反は 0 件。開き直しても同じで、採番表の読み書きが読める
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v23.db");
        let conn = write_synthetic_v23(&path);
        assert_eq!(version(&conn), VERSION - 1);
        let reservations_before = dump(&conn, RESERVATIONS_SQL);
        assert_eq!(reservations_before.len(), 4);

        migrate(&conn).unwrap();

        assert_eq!(version(&conn), VERSION);
        assert_eq!(
            reservation_columns(&conn),
            [
                "group_no",
                "branch_no",
                "product_code",
                "instore_code",
                "created_at"
            ]
        );
        assert_eq!(dump(&conn, RESERVATIONS_SQL), reservations_before);
        assert_eq!(dump(&conn, CSV_LINES_SQL), expected_lines());
        assert!(dump(&conn, "SELECT * FROM pragma_foreign_key_check").is_empty());

        // 対応が指す予約は消せず、予約に無い番号の対応は足せない（外部キー）
        assert!(conn
            .execute(
                "DELETE FROM instore_code_reservations WHERE instore_code = ?1",
                [CODE_N1],
            )
            .is_err());
        assert!(conn
            .execute(
                "INSERT INTO instore_code_csv_lines VALUES (?1, 9, '2401000090011')",
                [HASH_A],
            )
            .is_err());
        // 同じ内容の同じ元行に 2 行目は書けない（主キー）
        assert!(conn
            .execute(
                "INSERT INTO instore_code_csv_lines VALUES (?1, 2, ?2)",
                [HASH_A, CODE_FORM],
            )
            .is_err());

        // 開き直しても同じ（再適用しない）。移した対応を、準備の①と復元が使う読み方で読める
        drop(conn);
        let reopened = crate::db::open_existing_database(path.to_str().unwrap()).unwrap();
        assert_eq!(version(&reopened), app_max_version());
        assert_eq!(dump(&reopened, RESERVATIONS_SQL), reservations_before);
        assert_eq!(dump(&reopened, CSV_LINES_SQL), expected_lines());
        let by_hash = |hash: &str| -> Vec<(i64, String, String)> {
            instore_code_repo::list_reservations_by_csv_hash(&reopened, hash)
                .unwrap()
                .into_iter()
                .map(|(line_no, reservation)| {
                    (line_no, reservation.product_code, reservation.instore_code)
                })
                .collect()
        };
        let text = |value: &str| value.to_string();
        assert_eq!(
            by_hash(HASH_A),
            [
                (2, text("N-1"), text(CODE_N1)),
                (3, text("N-2"), text(CODE_N2))
            ]
        );
        assert_eq!(
            by_hash(HASH_B),
            [(2, text(CODE_KEYLESS), text(CODE_KEYLESS))]
        );
        // 採番表の一式を読み、同じ一式に置き換えても、予約と対応の全行は変わらない
        let allocation = instore_code_repo::read_allocation(&reopened).unwrap();
        instore_code_repo::replace_allocation(&reopened, &allocation).unwrap();
        assert_eq!(dump(&reopened, RESERVATIONS_SQL), reservations_before);
        assert_eq!(dump(&reopened, CSV_LINES_SQL), expected_lines());
    }

    #[test]
    fn test_migrate_v23_req903_swapped_reservation_targets_roll_back_whole_migration() {
        // REQ-903 / 22 §32 / MNT-03-D1: 写した後に 2 行の予約先だけが入れ替わると（行数も外部キーも合う）、
        // 移行は止まり、版は 23 のまま、sqlite_master の全行と全表の全行が前と同じ
        let dir = tempfile::tempdir().unwrap();
        let conn = write_synthetic_v23(&dir.path().join("v23.db"));
        let before = (dump(&conn, SCHEMA_DUMP), all_tables(&conn));

        AFTER_COPY.with(|hook| {
            hook.set(Some(|conn| {
                let changed = conn
                    .execute(
                        "UPDATE instore_code_csv_lines SET instore_code =
                             CASE instore_code WHEN ?1 THEN ?2 ELSE ?1 END
                         WHERE instore_code IN (?1, ?2)",
                        [CODE_N1, CODE_N2],
                    )
                    .unwrap();
                assert_eq!(changed, 2);
            }))
        });
        let guard = HookGuard;
        let error = migrate(&conn).unwrap_err();
        drop(guard);

        assert!(
            matches!(&error, DbError::MigrationFailed(message)
                if message.contains("instore_code_csv_lines（3 -> 3、値の違う行: 2）")),
            "{error}"
        );
        assert!(conn.is_autocommit());
        assert_eq!(version(&conn), VERSION - 1);
        assert_eq!((dump(&conn, SCHEMA_DUMP), all_tables(&conn)), before);

        // 失敗の後の起動で当たる
        migrate(&conn).unwrap();
        assert_eq!(version(&conn), VERSION);
        assert_eq!(dump(&conn, CSV_LINES_SQL), expected_lines());
    }

    #[test]
    fn test_migrate_v23_req903_half_filled_csv_columns_stop_without_dropping_rows() {
        // REQ-903 / 22 §32: 内容hash と元行の片方だけが NULL の予約がある v23 は、その行を黙って捨てずに止まり、
        // 版は 23 のまま、sqlite_master の全行と全表の全行が前と同じ
        for half in ["csv_content_hash = NULL", "csv_line_no = NULL"] {
            let dir = tempfile::tempdir().unwrap();
            let conn = write_synthetic_v23(&dir.path().join("v23.db"));
            conn.execute(
                &format!("UPDATE instore_code_reservations SET {half} WHERE product_code = 'N-2'"),
                [],
            )
            .unwrap();
            let before = (dump(&conn, SCHEMA_DUMP), all_tables(&conn));

            let error = migrate(&conn).unwrap_err();

            assert!(
                matches!(&error, DbError::MigrationFailed(message)
                    if message.starts_with(VERIFY_FAILED)
                        && message.contains("内容と元行の片方だけが空の予約: 1 件")),
                "{half}: {error}"
            );
            assert!(conn.is_autocommit(), "{half}");
            assert_eq!(version(&conn), VERSION - 1, "{half}");
            assert_eq!(
                (dump(&conn, SCHEMA_DUMP), all_tables(&conn)),
                before,
                "{half}"
            );
        }
    }

    #[test]
    fn test_migrate_v23_req903_ignored_version_record_rolls_back_whole_migration() {
        // REQ-903 / 22 §32 / MNT-03-D1: 版の記録が error なしに 0 行で終わると（trigger の RAISE(IGNORE)）、
        // 移行は止まり、版は 23 のまま、sqlite_master の全行と全表の全行が前と同じ（移した表だけを残さない）
        let dir = tempfile::tempdir().unwrap();
        let conn = write_synthetic_v23(&dir.path().join("v23.db"));
        conn.execute_batch(&format!(
            "CREATE TRIGGER skip_version BEFORE INSERT ON schema_versions WHEN NEW.version = {VERSION}
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
        let before = (dump(&conn, SCHEMA_DUMP), all_tables(&conn));

        let error = migrate(&conn).unwrap_err();

        assert!(
            matches!(&error, DbError::MigrationFailed(message)
                if message.starts_with(VERIFY_FAILED) && message.contains("版の記録: 0 行")),
            "{error}"
        );
        assert!(conn.is_autocommit());
        assert_eq!(version(&conn), VERSION - 1);
        assert_eq!((dump(&conn, SCHEMA_DUMP), all_tables(&conn)), before);
    }

    #[test]
    fn test_migrate_v23_req903_fresh_database_reaches_v24() {
        // REQ-903 / 22 §32: 新しい DB も 24 まで進み、予約の表は 5 列、対応の表は空で始まる
        let conn = Connection::open_in_memory().unwrap();
        migrate_up_to(&conn, VERSION).unwrap();
        assert_eq!(version(&conn), VERSION);
        assert_eq!(reservation_columns(&conn).len(), 5);
        assert!(dump(&conn, CSV_LINES_SQL).is_empty());
    }

    #[test]
    fn test_migrate_v23_req903_restore_route_migrates_backup_with_same_rows() {
        // REQ-903 / REQ-901 / 22 §32、71 §71.7 手順 6・6a の 5: v23 の控えを戻すと、開くときの移行で通常起動と同じ
        // 予約の全行になる。対応は、復元の決まりで番号＝商品キーの予約を指す 1 行だけが除かれる
        use crate::mnt::backup::restore_backup;
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("v23-backup.db");
        let reservations = dump(&write_synthetic_v23(&backup), RESERVATIONS_SQL);
        let backup_bytes = std::fs::read(&backup).unwrap();

        let db_path = dir.path().join("current.db");
        let current = crate::db::init_database(db_path.to_str().unwrap()).unwrap();
        let (restored, _) = restore_backup(
            current,
            &backup,
            &db_path,
            crate::biz::instore_code::allows_pair,
        )
        .unwrap();

        assert_eq!(version(&restored), app_max_version());
        assert_eq!(dump(&restored, RESERVATIONS_SQL), reservations);
        let keyed: Rows = expected_lines()
            .into_iter()
            .filter(|row| row[2] != Value::Text(CODE_KEYLESS.to_string()))
            .collect();
        assert_eq!(keyed.len(), 2);
        assert_eq!(dump(&restored, CSV_LINES_SQL), keyed);
        assert!(dump(&restored, "SELECT * FROM pragma_foreign_key_check").is_empty());
        assert_eq!(
            std::fs::read(&backup).unwrap(),
            backup_bytes,
            "控えは変えない"
        );
    }
}
