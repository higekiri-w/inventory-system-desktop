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
        plu_dirty: true,
        plu_exported_at: None,
        plu_target: true,
        pos_stock_sync: true,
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
             note, created_at, business_date, phase)
         VALUES (?1, 'receiving', ?2, ?3, '初期在庫投入', '2026-04-01T09:00:00', '2026-04-01', 0)",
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

/// `products` の定義（列の名前・順・型・notnull・既定値・pk、自身の FK、index）。
/// 作り直しの migration（v8 の vU・v10 の vB）の前後比較に使う
pub(crate) fn products_definition(conn: &DbConnection) -> Vec<Vec<Vec<rusqlite::types::Value>>> {
    vec![
        dump(conn, "SELECT * FROM pragma_table_info('products')"),
        dump(conn, "SELECT * FROM pragma_foreign_key_list('products')"),
        dump(
            conn,
            "SELECT name, sql FROM sqlite_master
             WHERE type = 'index' AND tbl_name = 'products' ORDER BY name",
        ),
    ]
}

/// 合成の v20 の DB を file に作って閉じる（22 §30 の旧版試験の起点。通常の seed とは分ける）。
///
/// 値は全部合成: 単独 JAN-13・JAN-8、旧部門形式のキー（`KE-0001`）、店内コードの無い旧い共有群
/// （連動ありとなしの 2 品）、廃番、初期在庫の movement、Z004 の取込みと旧い 4 種の行エラー、
/// PLU の照合済みの記録（精算回数 7）
pub(crate) fn write_synthetic_v20(path: &std::path::Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    crate::db::migration::migrate_up_to(&conn, 20).unwrap();
    conn.execute_batch(
        "INSERT INTO products (product_code, jan_code, name, department_id, selling_price, cost_price_centi,
             stock_quantity, pos_stock_sync, plu_target, plu_dirty, is_discontinued, created_at, updated_at) VALUES
             ('4901234567894', '4901234567894', '合成 単独13', 1, 500, 30000, 5, 1, 1, 0, 0, '2026-11-01T09:00:00', '2026-11-01T09:00:00'),
             ('49123456', '49123456', '合成 単独8', 2, 300, 10000, 0, 1, 0, 1, 0, '2026-11-01T09:00:00', '2026-11-01T09:00:00'),
             ('KE-0001', NULL, '合成 旧部門キー', 1, 200, 5000, 3, 1, 0, 1, 0, '2026-11-01T09:00:00', '2026-11-01T09:00:00'),
             ('4901234567887', '4901234567887', '合成 共有 赤', 3, 400, 20000, 0, 1, 1, 0, 0, '2026-11-01T09:00:00', '2026-11-01T09:00:00'),
             ('KE-0002', '4901234567887', '合成 共有 青', 3, 400, 20000, 0, 0, 0, 1, 0, '2026-11-01T09:00:00', '2026-11-01T09:00:00'),
             ('4901234567870', '4901234567870', '合成 廃番', 1, 100, 1000, 0, 1, 0, 1, 1, '2026-11-01T09:00:00', '2026-11-02T09:00:00');
         INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after, note, created_at, business_date, phase) VALUES
             ('4901234567894', 'receiving', 5, 5, '初期在庫投入', '2026-11-01T09:00:00', '2026-11-01', 0),
             ('KE-0001', 'receiving', 3, 3, '初期在庫投入', '2026-11-01T09:00:00', '2026-11-01', 0);
         INSERT INTO csv_imports (id, filename, settlement_date, file_hash, total_items, total_amount, skipped_count,
             status, imported_at, machine_no, settlement_no) VALUES
             (1, 'Z004-synth.csv', '2026-11-02', 'synthetic-hash', 1, 500, 4, 'completed_partial', '2026-11-02T20:00:00', '0001', 7);
         INSERT INTO csv_import_errors (csv_import_id, source_line_no, normalized_jan, raw_name, raw_quantity, raw_amount,
             error_type, error_message, created_at) VALUES
             (1, 2, '4901234567801', '合成 未登録', '1', '100', 'unmatched_product', 'JAN 4901234567801 に該当する商品がありません', '2026-11-02T20:00:00'),
             (1, 3, NULL, '', '', '', 'invalid_format', 'フィールド数が不正です', '2026-11-02T20:00:00'),
             (1, 4, NULL, '合成 JAN不正', '1', '100', 'invalid_jan', 'JANコードを正規化できません', '2026-11-02T20:00:00'),
             (1, 5, '4901234567894', '合成 数値不正', 'x', '1,00', 'invalid_number', '個数が数値ではありません', '2026-11-02T20:00:00');
         INSERT INTO app_settings (key, value, updated_at) VALUES
             ('plu_register_snapshot_settlement_no', '7', '2026-11-02T20:00:00'),
             ('plu_register_snapshot_at', '2026-11-02T20:00:00', '2026-11-02T20:00:00');",
    )
    .unwrap();
}

/// v20 の全部の表（`schema_versions` を除く）の全行を、v20 の列だけで読む。
/// 後の版が足した列を除いて、v20 から写した行のキー・値を前後で比べるのに使う
pub(crate) fn dump_v20_tables(
    conn: &DbConnection,
) -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
    let v20 = rusqlite::Connection::open_in_memory().unwrap();
    crate::db::migration::migrate_up_to(&v20, 20).unwrap();
    let tables = dump(
        &v20,
        "SELECT m.name, (SELECT group_concat('\"' || name || '\"') FROM pragma_table_info(m.name))
         FROM sqlite_master m
         WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%' AND m.name <> 'schema_versions'
         ORDER BY m.name",
    );
    tables
        .into_iter()
        .map(|row| {
            let (rusqlite::types::Value::Text(table), rusqlite::types::Value::Text(columns)) =
                (row[0].clone(), row[1].clone())
            else {
                panic!("v20 の表の定義を読めません");
            };
            let rows = dump(
                conn,
                &format!("SELECT {columns} FROM {table} ORDER BY rowid"),
            );
            (table, rows)
        })
        .collect()
}
