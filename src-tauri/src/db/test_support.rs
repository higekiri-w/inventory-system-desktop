//! テスト共通ヘルパー

use super::DbConnection;
use crate::db::product_repo::{self, NewProduct};

pub fn setup_test_db() -> (tempfile::TempDir, DbConnection) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    let conn = crate::db::init_database(db_path.to_str().unwrap()).unwrap();
    (dir, conn)
}

/// schema 版がアプリの最大 + 1 の DB を作って閉じる（MNT-03-D11 の fixture）。足した版を返す
pub fn write_newer_schema_db(path: &std::path::Path) -> i64 {
    let conn = crate::db::init_database(path.to_str().unwrap()).unwrap();
    let newer = crate::db::migration::app_max_version() + 1;
    conn.execute(
        "INSERT INTO schema_versions (version, applied_at) VALUES (?1, '2026-09-25T00:00:00')",
        [newer],
    )
    .unwrap();
    newer
}

/// テスト用の商品の既定値。test ごとに意味のある値だけを `NewProduct { field: v, ..new_product(code) }` で替える
pub fn new_product(product_code: &str) -> NewProduct {
    NewProduct {
        instore_code: None,
        product_code: product_code.to_string(),
        jan_code: None,
        name: "テスト商品".to_string(),
        department_id: 1,
        supplier_id: None,
        selling_price: 500,
        cost_price_centi: 300,
        tax_rate: "10".to_string(),
        maker_code: None,
        stock_quantity: 0,
        stock_unit: "pcs".to_string(),
        is_discontinued: false,
    }
}

/// テスト用に商品を1件挿入するヘルパー
pub fn seed_product(conn: &DbConnection, product_code: &str) {
    product_repo::insert_product(conn, &new_product(product_code)).unwrap();
}

/// 在庫つきの商品の fixture が、写しと同じ値の初期在庫の movement を入れるヘルパー（Matrix T3・T4）
///
/// `movement_type` は `receiving`、`reference_type` は NULL、業務日は固定の `2026-04-01`。
/// 写しを記録から求め直す経路（D-118 (a)）を通す test が、写しと記録を揃えるのに使う
pub fn insert_initial_stock_movement(
    conn: &DbConnection,
    product_code: &str,
    quantity: i64,
    stock_after: i64,
) {
    conn.execute(
        "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
             note, created_at, business_date)
         VALUES (?1, 'receiving', ?2, ?3, '初期在庫投入', '2026-04-01T09:00:00', '2026-04-01')",
        rusqlite::params![product_code, quantity, stock_after],
    )
    .unwrap();
}

/// テスト用に取引先を作成するヘルパー
pub fn seed_supplier(conn: &DbConnection) -> i64 {
    conn.execute(
        "INSERT INTO suppliers (name, created_at) VALUES ('テスト取引先', '2026-04-06T00:00:00')",
        [],
    )
    .unwrap();
    conn.last_insert_rowid()
}

/// SQL の結果の全行（test の比較用）
pub(crate) fn dump(conn: &DbConnection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
    let mut statement = conn.prepare(sql).unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |row| (0..columns).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

/// 全部の表（`sqlite_` で始まる表を除く）の、表の名と全行（全列）
pub(crate) fn all_tables(conn: &DbConnection) -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
    dump(
        conn,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .into_iter()
    .map(|row| {
        let rusqlite::types::Value::Text(table) = &row[0] else {
            panic!("表の名を読めません");
        };
        let rows = dump(conn, &format!("SELECT * FROM \"{table}\" ORDER BY rowid"));
        (table.clone(), rows)
    })
    .collect()
}

/// 全部の表に行を入れる（合成の値）。移行や復元の前後で、どの表のどの列が変わっても比べて分かるようにする。
/// 商品は、部門・売価・原価・税率・単位・在庫・廃番・店内コードが違う 3 品
pub(crate) fn seed_every_table(conn: &DbConnection) {
    conn.execute_batch(
        "INSERT INTO wholesalers VALUES (1, '合成の問屋', '12-20', '2026-12-01T09:00:00', NULL);
         INSERT INTO suppliers VALUES (1, '合成の取引先', '2026-12-01T09:00:00', NULL, 1);
         INSERT INTO products (product_code, jan_code, name, department_id, supplier_id, selling_price,
             cost_price_centi, tax_rate, maker_code, stock_quantity, stock_unit, is_discontinued,
             created_at, updated_at, stock_recheck, stock_range_low, stock_range_high, instore_code,
             old_tag_price) VALUES
             ('4901234567894', '4901234567894', '単独', 1, 1, 500, 30012, '10', 'M-1', 5, 'pcs', 0,
              '2026-12-01T09:00:00', '2026-12-02T09:00:00', 0, NULL, NULL, '2401000010026', 400),
             ('2402000010016', NULL, '番号の品', 2, NULL, 300, 10050, '8', NULL, 700, 'm', 0,
              '2026-12-01T09:00:00', '2026-12-01T09:00:00', 1, 650, 700, '2402000010016', NULL),
             ('OLD-1', '4901234567870', '廃番の品', 3, NULL, 100, 1000, '0', NULL, 0, 'ball', 1,
              '2026-12-01T09:00:00', '2026-12-03T09:00:00', 0, NULL, NULL, NULL, NULL);
         INSERT INTO price_history VALUES (1, '4901234567894', 400, 500, 28000, 30012, '2026-12-02T09:00:00');
         INSERT INTO receiving_records VALUES
             (1, 1, '2026-12-03', '合成の入庫', 'r-1', 'fp-r', '2026-12-03T10:00:00', NULL, 1);
         INSERT INTO receiving_items VALUES (1, 1, '4901234567894', 6, 30012, 1, '12-20');
         INSERT INTO receiving_drafts VALUES
             ('D-1', 1, '2026-12-04T10:00:00.000', 'editing', 1, '{}', NULL, NULL),
             ('D-2', 2, '2026-12-04T10:00:01.000', 'deleted', 1, '{}', NULL, NULL),
             ('D-3', 2, '2026-12-03T10:00:00.000', 'committed', 1, '{}', 1, '{}');
         INSERT INTO disposal_records VALUES
             (1, '2026-12-04', 'd-1', 'fp-d', '2026-12-04T10:00:00', '2026-12-05T10:00:00');
         INSERT INTO disposal_items VALUES (1, 1, '4901234567894', 1, 30012);
         INSERT INTO transfer_records VALUES (1, '2026-12-05', 't-1', 'fp-t', '2026-12-05T10:00:00', NULL);
         INSERT INTO transfer_items VALUES (1, 1, '4901234567894', 'out', 1);
         INSERT INTO inventory_movements VALUES
             (1, '4901234567894', 'receiving', 6, 6, 'receiving_record', 1, NULL, 0, '2026-12-03T10:00:00', '2026-12-03', 1),
             (2, '4901234567894', 'disposal', -1, 5, 'disposal_record', 1, NULL, 1, '2026-12-04T10:00:00', '2026-12-04', NULL),
             (3, '4901234567894', 'transfer', -1, 5, 'transfer_record', 1, NULL, 0, '2026-12-05T10:00:00', '2026-12-05', NULL);
         INSERT INTO stock_counts VALUES
             (1, '4901234567894', 5, '2026-12-06', 3, '2026-12-06T10:00:00', NULL, 1),
             (2, '4901234567894', 9, '2026-12-07', 3, '2026-12-07T10:00:00', '2026-12-07T10:01:00', NULL);
         INSERT INTO stocktakes VALUES
             (1, '2026-12-06T09:00:00', 0, NULL, '2026-12-06T11:00:00', 'completed', 1501, '2026-12-06'),
             (2, '2026-12-07T09:00:00', 1, 1, NULL, 'in_progress', NULL, NULL);
         INSERT INTO stocktake_items VALUES (1, '4901234567894', 1, -1, 5, 30012, 1, 2);
         UPDATE instore_code_sequence SET next_no = 1003;
         INSERT INTO product_create_requests VALUES ('p-1', 'fp-p', '{}', '2026-12-01T09:00:00', NULL);
         INSERT INTO operation_logs VALUES (1, 'product_create', '合成の登録', NULL, '2026-12-01T09:00:00');
         INSERT INTO register_documents VALUES
             ('sale', 'S-1', NULL, 3, '2026-12-08T03:00:00.000000000Z', '{}'),
             ('payment', 'P-1', 'S-1', NULL, '2026-12-08T03:00:01.000000000Z', '{}');
         INSERT INTO sales VALUES (1, 'S-1', '2026-12-08', 1, '2026-12-07', 1);
         INSERT INTO sale_lines VALUES
             ('S-1', 'L-1', 'handed_over', NULL, NULL, 900, 100, '4901234567894', 1, 2, 'moves', NULL),
             ('S-1', 'L-2', 'returned', 'S-0', 'L-9', 300, 0, NULL, NULL, NULL, 'ask', 'original_undecided');
         INSERT INTO sale_moves VALUES ('S-1', 'L-1', 0, '4901234567894', -2);
         INSERT INTO sale_payments VALUES
             ('payment', 'P-1', 'S-1', '2026-12-08', 'other', '合成の支払い', 600),
             ('refund', 'R-1', NULL, '2026-12-09', NULL, NULL, -50);
         INSERT INTO store_answers VALUES
             (1, 'S-1', 'L-1', '[[\"4901234567894\",-2]]', NULL, '2026-12-09T09:00:00', NULL),
             (2, 'S-1', NULL, NULL, '2026-12-07', '2026-12-09T09:01:00', '2026-12-09T09:02:00');
         INSERT INTO register_items VALUES
             ('V-1', '4901234567894', '4901234567894', '{}', '{\"price_yen\":500}', '[]', 0, 0, 0),
             ('V-2', '2402000010016', NULL, '{}', '{}', '[]', 0, 1, 1),
             ('V-3', NULL, NULL, '{}', '{}', '[]', 1, 0, 0),
             ('V-4', NULL, NULL, '{}', '{}', '[\"2402000010016\"]', 0, 0, 0);
         INSERT INTO register_sends VALUES
             ('4901234567894', 'k-1', 'V-1', '{}', '{}', '2026-12-09T00:00:00Z', 1, 1, NULL),
             ('2402000010016', 'k-2', NULL, NULL, '{}', '2026-12-09T00:01:00Z', 2, 2, 'unknown');
         UPDATE register_items SET seen =
             '{\"name\":\"合成の品\",\"price_yen\":500,\"tax_rate\":\"10\",\"jan\":\"4901234567894\",
               \"sku\":\"4901234567894\",\"meter\":false,\"shared\":false}';
         UPDATE register_sends SET body = (SELECT seen FROM register_items),
             expected = (SELECT seen FROM register_items i WHERE i.external_id = register_sends.external_id);",
    )
    .unwrap();
    for (table, rows) in all_tables(conn) {
        assert!(!rows.is_empty(), "行の無い表: {table}");
    }
    let replacing = "SELECT id FROM stocktakes WHERE replaces_id IS NOT NULL";
    assert_eq!(dump(conn, replacing).len(), 1, "差し替えた棚卸しを指す行");
    let counted = "SELECT c.id FROM stocktake_items i JOIN stock_counts c ON c.id = i.count_id";
    assert_eq!(dump(conn, counted).len(), 1, "評価に使った計数を指す行");
    let canceled = "SELECT id FROM stock_counts WHERE canceled_at IS NOT NULL";
    assert_eq!(dump(conn, canceled).len(), 1, "取り消した計数の行");
}
