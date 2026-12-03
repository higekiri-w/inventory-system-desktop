//! migration v18（vR）: 返品・交換の「レジで読んだか」を記録から明細へ移す（D-182）
//!
//! docs/function-design/22-mnt-migration.md §27 / MNT-03-D28 に基づく実装。
//! 列の意味の正本は docs/db-design/transaction-tables.md の §6-7。
//! 表は作り直さない。記録の値を旧版の `bool` の読み方（0 は偽、0 でない整数は真）で 0・1 に直して明細へ写す。

/// vR マイグレーション: `return_items.register_processed` を足し、`return_records` の値を写して列を除く
pub(crate) fn get_v18_return_item_register_processed_schema() -> &'static str {
    "ALTER TABLE return_items ADD COLUMN register_processed INTEGER NOT NULL DEFAULT 0 CHECK (register_processed IN (0, 1));
UPDATE return_items SET register_processed = (SELECT CASE WHEN r.register_processed != 0 THEN 1 ELSE 0 END FROM return_records r WHERE r.id = return_items.return_record_id);
ALTER TABLE return_records DROP COLUMN register_processed;"
}

#[cfg(test)]
mod tests {
    use crate::db::migration::migrate_up_to;
    use crate::db::test_support::{dump, seed_product};
    use rusqlite::types::Value;
    use rusqlite::Connection;

    const VR_VERSION: i64 = 18;

    fn open(dir: &tempfile::TempDir, last_version: i64) -> Connection {
        let conn = Connection::open(dir.path().join("vr.db")).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_up_to(&conn, last_version).unwrap();
        conn
    }

    #[test]
    fn migration_v18_moves_register_processed_to_items() {
        // REQ-202 / 22 §27 MNT-03-D28 / D-182 (6)（Test Plan M1）
        // 空の DB でも当たる
        let empty = tempfile::tempdir().unwrap();
        open(&empty, VR_VERSION);

        // 直前の版の DB に、記録の値が 0・1・2・-1 の記録と明細・movement を入れる（合成の値）
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir, VR_VERSION - 1);
        seed_product(&conn, "VR-A");
        seed_product(&conn, "VR-B");
        conn.execute_batch(
            "INSERT INTO return_records (id, return_type, return_date, register_processed, note,
                     idempotency_key, request_fingerprint, created_at) VALUES
                 (1, 'return', '2026-12-01', 0, '読んでいない', 'vr-0', 'fp', '2026-12-01T10:00:00'),
                 (2, 'exchange', '2026-12-01', 1, NULL, 'vr-1', 'fp', '2026-12-01T11:00:00'),
                 (3, 'return', '2026-12-01', 2, NULL, 'vr-2', 'fp', '2026-12-01T12:00:00'),
                 (4, 'return', '2026-12-01', -1, NULL, 'vr-m1', 'fp', '2026-12-01T13:00:00'),
                 (5, 'return', '2026-12-01', 1, '明細なし', 'vr-empty', 'fp', '2026-12-01T14:00:00');
             INSERT INTO return_items (id, return_record_id, product_code, direction, quantity) VALUES
                 (11, 1, 'VR-A', 'in', 1),
                 (12, 2, 'VR-A', 'in', 2),
                 (13, 2, 'VR-B', 'out', 3),
                 (14, 3, 'VR-B', 'in', 4),
                 (15, 4, 'VR-A', 'in', 5);
             INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                     reference_type, reference_id, is_voided, created_at, business_date, phase)
                 VALUES ('VR-A', 'return', 1, 1, 'return_record', 1, 0, '2026-12-01T10:00:00', '2026-12-01', 0);",
        )
        .unwrap();
        // 記録は除く列を外した残りの列、明細は今の全部の列、movement は全部の列を比べる
        let records_sql = "SELECT id, return_type, return_date, receipt_image_path, note,
                 idempotency_key, request_fingerprint, created_at, canceled_at, cancel_reason
             FROM return_records ORDER BY id";
        let items_sql = "SELECT id, return_record_id, product_code, direction, quantity
             FROM return_items ORDER BY id";
        let movements_sql = "SELECT * FROM inventory_movements ORDER BY id";
        let before = [records_sql, items_sql, movements_sql].map(|sql| dump(&conn, sql));

        migrate_up_to(&conn, VR_VERSION).unwrap();

        // 行数とほかの列の値は変わらない
        let after = [records_sql, items_sql, movements_sql].map(|sql| dump(&conn, sql));
        assert_eq!(after, before);
        // 明細の値は親の記録の値を 0・1 に直した値（0 → 0、1・2・-1 → 1）
        assert_eq!(
            dump(
                &conn,
                "SELECT id, register_processed FROM return_items ORDER BY id"
            ),
            [(11, 0), (12, 1), (13, 1), (14, 1), (15, 1)]
                .map(|(id, value)| vec![Value::Integer(id), Value::Integer(value)])
        );
        // 記録の列は無く、記録の列の数は 1 つ減っただけ
        let record_columns: Vec<String> = dump(
            &conn,
            "SELECT name FROM pragma_table_info('return_records')",
        )
        .into_iter()
        .map(|row| match &row[0] {
            Value::Text(name) => name.clone(),
            other => panic!("unexpected column name: {other:?}"),
        })
        .collect();
        assert_eq!(
            record_columns,
            [
                "id",
                "return_type",
                "return_date",
                "receipt_image_path",
                "note",
                "idempotency_key",
                "request_fingerprint",
                "created_at",
                "canceled_at",
                "cancel_reason",
            ]
        );
        // 明細の列は NOT NULL で、0・1 だけを受ける
        let answer = |value: &str| {
            conn.execute(
                &format!("UPDATE return_items SET register_processed = {value} WHERE id = 11"),
                [],
            )
        };
        assert!(answer("2").is_err());
        assert!(answer("NULL").is_err());
        for value in ["1", "0"] {
            assert_eq!(answer(value).unwrap(), 1, "{value}");
        }
        // FK は壊れていない
        assert!(dump(&conn, "PRAGMA foreign_key_check").is_empty());
    }
}
