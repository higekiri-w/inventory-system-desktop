//! REQ-903 / MNT-03-D30（22 §29）
pub(crate) const SETTLED_AT: &str = "ALTER TABLE csv_imports ADD COLUMN settled_at TEXT";

#[cfg(test)]
mod tests {
    use crate::db::migration::{migrate, migrate_up_to};
    use crate::db::test_support::dump;
    use rusqlite::{types::Value, Connection};

    #[test]
    fn test_req903_settled_at_migration() {
        // REQ-903 / MNT-03-D1・D30
        fn check_column(conn: &Connection) {
            let column = dump(
                conn,
                r#"SELECT type, "notnull", dflt_value FROM pragma_table_info('csv_imports') WHERE name='settled_at'"#,
            );
            assert_eq!(
                column,
                [vec![
                    Value::Text("TEXT".into()),
                    Value::Integer(0),
                    Value::Null
                ]]
            );
        }
        let fresh = Connection::open_in_memory().unwrap();
        migrate(&fresh).unwrap();
        check_column(&fresh);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v19.db");
        let conn = Connection::open(&path).unwrap();
        migrate_up_to(&conn, 19).unwrap();
        conn.execute_batch("INSERT INTO csv_imports (id, filename, settlement_date, file_hash, total_items,
            total_amount, skipped_count, status, imported_at, machine_no, settlement_no)
            VALUES (42,'old.csv','2026-03-21','old-hash',2,300,1,'completed_partial','2026-03-22T12:34:56','0001',7)").unwrap();
        let mut expected = dump(&conn, "SELECT * FROM csv_imports ORDER BY id");
        expected[0].push(Value::Null);
        migrate(&conn).unwrap();
        check_column(&conn);
        assert_eq!(
            dump(&conn, "SELECT * FROM csv_imports ORDER BY id"),
            expected
        );
        drop(conn);
        let reopened = Connection::open(path).unwrap();
        migrate(&reopened).unwrap();
        assert_eq!(
            dump(&reopened, "SELECT * FROM csv_imports ORDER BY id"),
            expected
        );
        assert_eq!(
            dump(
                &reopened,
                "SELECT version FROM schema_versions WHERE version=20"
            ),
            [vec![Value::Integer(20)]]
        );
    }
}
