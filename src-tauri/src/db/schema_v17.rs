//! migration v17（vK）: 棚卸しの基準日と、初期在庫の選択の列（D-167）
//!
//! docs/function-design/22-mnt-migration.md §25 / MNT-03-D26 に基づく実装。
//! 列の意味の正本は docs/db-design/tracking-system-tables.md の「棚卸し」。
//! NULL を許す列を足すだけで、既存の行の値を変えない（NULL = 基準日の前の版の完了・選択に当たらない明細）。

/// vK マイグレーション: `stocktakes.base_date` と `stocktake_items.initial_stock_included`
pub(crate) fn get_v17_stocktake_base_date_schema() -> &'static str {
    "ALTER TABLE stocktakes ADD COLUMN base_date TEXT;
ALTER TABLE stocktake_items ADD COLUMN initial_stock_included INTEGER CHECK (initial_stock_included IN (0, 1));"
}

#[cfg(test)]
mod tests {
    use crate::db::migration::migrate_up_to;
    use crate::db::test_support::{dump, seed_product};
    use rusqlite::Connection;

    const VK_VERSION: i64 = 17;

    fn open(dir: &tempfile::TempDir, last_version: i64) -> Connection {
        let conn = Connection::open(dir.path().join("vk.db")).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_up_to(&conn, last_version).unwrap();
        conn
    }

    #[test]
    fn migration_v17_adds_stocktake_base_date() {
        // REQ-205 / 22 §25 MNT-03-D26 / tracking「棚卸し」（Test Plan T8）
        // 空の DB でも当たる
        let empty = tempfile::tempdir().unwrap();
        open(&empty, VK_VERSION);

        // 直前の版の DB に完了済みと進行中の棚卸しと明細を入れる（合成の値）
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir, VK_VERSION - 1);
        seed_product(&conn, "VK-001");
        conn.execute_batch(
            "INSERT INTO stocktakes (started_at, completed_at, status, total_cost)
                 VALUES ('2026-12-01T09:00:00', '2027-01-02T10:00:00', 'completed', 300),
                        ('2027-01-03T09:00:00', NULL, 'in_progress', NULL);
             INSERT INTO stocktake_items (stocktake_id, product_code, system_stock, actual_count,
                     valuation_cost_price_centi, valuation_quantity)
                 VALUES (1, 'VK-001', 1, 1, 300, 1), (2, 'VK-001', 1, NULL, NULL, NULL);",
        )
        .unwrap();
        let tables = [
            ("stocktakes", "base_date"),
            ("stocktake_items", "initial_stock_included"),
        ];
        let before: Vec<_> = tables
            .iter()
            .map(|(table, _)| dump(&conn, &format!("SELECT * FROM {table} ORDER BY id")))
            .collect();

        migrate_up_to(&conn, VK_VERSION).unwrap();

        // 既存の行は値と行数が変わらず、末尾に足した列は NULL
        for ((table, column), rows_before) in tables.iter().zip(&before) {
            let rows_after = dump(&conn, &format!("SELECT * FROM {table} ORDER BY id"));
            assert_eq!(rows_after.len(), rows_before.len(), "{table}");
            for (after, row_before) in rows_after.iter().zip(rows_before) {
                let (kept, new) = after.split_at(after.len() - 1);
                assert_eq!(kept, row_before.as_slice(), "{table}");
                assert_eq!(new, [rusqlite::types::Value::Null], "{table}");
            }
            let declared: (String, bool) = conn
                .query_row(
                    &format!(
                        "SELECT type, \"notnull\" FROM pragma_table_info('{table}') WHERE name = ?1"
                    ),
                    [column],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            let expected = if *column == "base_date" {
                "TEXT"
            } else {
                "INTEGER"
            };
            assert_eq!(declared, (expected.to_string(), false), "{table}.{column}");
        }
        // 選択の列は 0・1・NULL だけを受ける
        let choose = |value: &str| {
            conn.execute(
                &format!(
                    "UPDATE stocktake_items SET initial_stock_included = {value} WHERE id = 1"
                ),
                [],
            )
        };
        assert!(choose("2").is_err());
        assert!(choose("-1").is_err());
        for value in ["0", "1", "NULL"] {
            assert_eq!(choose(value).unwrap(), 1, "{value}");
        }
        conn.execute(
            "UPDATE stocktakes SET base_date = '2026-12-31' WHERE id = 1",
            [],
        )
        .unwrap();
    }
}
