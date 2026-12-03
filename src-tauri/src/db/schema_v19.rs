//! migration v19（vW）: 問屋の表・入庫の伝票の日付と問屋・棚卸しの翌年の分（D-178）
//!
//! docs/function-design/22-mnt-migration.md §28 / MNT-03-D29 に基づく実装。
//! 表と列の意味の正本は docs/db-design/master-tables.md §3a、transaction-tables.md §4-5、
//! tracking-system-tables.md の「棚卸し」。
//! 新しい表は空、足す列は NULL を許し、既存の行の値を変えない。

/// vW マイグレーション: `wholesalers`・`stocktake_in_year_receivings` と、入庫・棚卸しの明細の列
pub(crate) fn get_v19_wholesalers_next_year_schema() -> &'static str {
    "CREATE TABLE wholesalers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    year_end_cutoff TEXT CHECK (year_end_cutoff IS NULL OR (length(year_end_cutoff) = 5 AND year_end_cutoff GLOB '[0-1][0-9]-[0-3][0-9]')),
    created_at TEXT NOT NULL,
    updated_at TEXT
);
CREATE TABLE stocktake_in_year_receivings (
    stocktake_id INTEGER NOT NULL REFERENCES stocktakes(id),
    receiving_item_id INTEGER NOT NULL REFERENCES receiving_items(id),
    PRIMARY KEY (stocktake_id, receiving_item_id)
);
ALTER TABLE receiving_records ADD COLUMN slip_date TEXT;
ALTER TABLE receiving_records ADD COLUMN wholesaler_id INTEGER REFERENCES wholesalers(id);
ALTER TABLE stocktake_items ADD COLUMN next_year_quantity INTEGER;"
}

#[cfg(test)]
mod tests {
    use crate::db::migration::migrate_up_to;
    use crate::db::test_support::{dump, seed_product};
    use rusqlite::Connection;

    const VW_VERSION: i64 = 19;

    fn open(dir: &tempfile::TempDir, last_version: i64) -> Connection {
        let conn = Connection::open(dir.path().join("vw.db")).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_up_to(&conn, last_version).unwrap();
        conn
    }

    #[test]
    fn migration_v19_adds_wholesalers_and_next_year() {
        // REQ-205 / REQ-108 / 22 §28 MNT-03-D29 / ADR SPEC-STK-CNT-D9（Test Plan T8）
        // 空の DB でも当たる
        let empty = tempfile::tempdir().unwrap();
        open(&empty, VW_VERSION);

        // 直前の版の DB に入庫と、完了済みの棚卸しと明細を入れる（合成の値）
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir, VW_VERSION - 1);
        seed_product(&conn, "VW-001");
        conn.execute_batch(
            "INSERT INTO receiving_records (receiving_date, idempotency_key, request_fingerprint, created_at)
                 VALUES ('2026-12-21', 'vw-key', 'vw-fp', '2026-12-21T09:00:00');
             INSERT INTO receiving_items (receiving_record_id, product_code, quantity, cost_price_centi)
                 VALUES (1, 'VW-001', 3, 10000);
             INSERT INTO stocktakes (started_at, completed_at, status, total_cost, base_date)
                 VALUES ('2026-12-28T09:00:00', '2027-01-02T10:00:00', 'completed', 300, '2026-12-31');
             INSERT INTO stocktake_items (stocktake_id, product_code, system_stock, actual_count,
                     valuation_cost_price_centi, valuation_quantity)
                 VALUES (1, 'VW-001', 3, 3, 10000, 3);",
        )
        .unwrap();
        // (表, 末尾に足した列の数)
        let tables = [("receiving_records", 2), ("stocktake_items", 1)];
        let before: Vec<_> = tables
            .iter()
            .map(|(table, _)| dump(&conn, &format!("SELECT * FROM {table} ORDER BY id")))
            .collect();

        migrate_up_to(&conn, VW_VERSION).unwrap();

        // 既存の行は値と行数が変わらず、末尾に足した列は NULL
        for ((table, added), rows_before) in tables.iter().zip(&before) {
            let rows_after = dump(&conn, &format!("SELECT * FROM {table} ORDER BY id"));
            assert_eq!(rows_after.len(), rows_before.len(), "{table}");
            for (after, row_before) in rows_after.iter().zip(rows_before) {
                let (kept, new) = after.split_at(after.len() - added);
                assert_eq!(kept, row_before.as_slice(), "{table}");
                assert!(
                    new.iter().all(|v| *v == rusqlite::types::Value::Null),
                    "{table}"
                );
            }
        }
        for (table, column, expected) in [
            ("receiving_records", "slip_date", "TEXT"),
            ("receiving_records", "wholesaler_id", "INTEGER"),
            ("stocktake_items", "next_year_quantity", "INTEGER"),
        ] {
            let declared: (String, bool) = conn
                .query_row(
                    &format!(
                        "SELECT type, \"notnull\" FROM pragma_table_info('{table}') WHERE name = ?1"
                    ),
                    [column],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(declared, (expected.to_string(), false), "{table}.{column}");
        }

        // 年内の境は NULL と MM-DD の形だけを受け、問屋名の重複を拒む
        let insert = |name: &str, cutoff: &str| {
            conn.execute(
                &format!(
                    "INSERT INTO wholesalers (name, year_end_cutoff, created_at)
                     VALUES ('{name}', {cutoff}, '2026-12-01T00:00:00')"
                ),
                [],
            )
        };
        assert_eq!(insert("問屋 A", "'12-20'").unwrap(), 1);
        assert_eq!(insert("問屋 B", "NULL").unwrap(), 1);
        for (index, bad) in ["'1220'", "'12/20'", "'2026-12-20'"].iter().enumerate() {
            assert!(insert(&format!("問屋 X{index}"), bad).is_err(), "{bad}");
        }
        assert!(insert("問屋 A", "NULL").is_err(), "同じ名前");

        // 入庫の問屋は wholesalers を参照する
        assert!(conn
            .execute(
                "UPDATE receiving_records SET wholesaler_id = 99 WHERE id = 1",
                []
            )
            .is_err());
        conn.execute(
            "UPDATE receiving_records SET wholesaler_id = 1, slip_date = '2026-12-21' WHERE id = 1",
            [],
        )
        .unwrap();

        // 年内の選択は同じ組の 2 回目と親の無い id を拒む
        let choose = |stocktake_id: i64, item_id: i64| {
            conn.execute(
                "INSERT INTO stocktake_in_year_receivings (stocktake_id, receiving_item_id)
                 VALUES (?1, ?2)",
                [stocktake_id, item_id],
            )
        };
        assert_eq!(choose(1, 1).unwrap(), 1);
        assert!(choose(1, 1).is_err(), "同じ組");
        assert!(choose(99, 1).is_err(), "棚卸しが無い");
        assert!(choose(1, 99).is_err(), "明細が無い");
    }

    #[test]
    fn migration_v19_follows_v18_from_v17() {
        // 22 §28 MNT-03-D29（Test Plan T8）: v17 の DB が v18（§27 の vR）、v19 の順に上がる（合成の値）
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir, VW_VERSION - 2);
        seed_product(&conn, "VW-002");
        conn.execute_batch(
            "INSERT INTO return_records (id, return_type, return_date, register_processed,
                     idempotency_key, request_fingerprint, created_at)
                 VALUES (1, 'return', '2026-12-01', 1, 'vw-r', 'fp', '2026-12-01T10:00:00');
             INSERT INTO return_items (id, return_record_id, product_code, direction, quantity)
                 VALUES (1, 1, 'VW-002', 'in', 1);
             INSERT INTO receiving_records (receiving_date, idempotency_key, request_fingerprint, created_at)
                 VALUES ('2026-12-21', 'vw-key', 'vw-fp', '2026-12-21T09:00:00');",
        )
        .unwrap();

        migrate_up_to(&conn, VW_VERSION).unwrap();

        assert_eq!(
            dump(
                &conn,
                "SELECT version FROM schema_versions WHERE version >= 18 ORDER BY version"
            ),
            [[18], [19]].map(|row| row.map(rusqlite::types::Value::Integer).to_vec())
        );
        assert_eq!(
            dump(
                &conn,
                "SELECT i.register_processed, r.slip_date, r.wholesaler_id
                 FROM return_items i, receiving_records r"
            ),
            [vec![
                rusqlite::types::Value::Integer(1),
                rusqlite::types::Value::Null,
                rusqlite::types::Value::Null,
            ]]
        );
    }
}
