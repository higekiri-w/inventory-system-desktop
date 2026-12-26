//! seed_demo_data bin の integration test
//!
//! 関数名は `test_` prefix を使わない。理由: `scripts/pre-push.sh` の REQ 番号チェック
//! (step ④) が `test_*` 関数を対象にするため、dev tooling 用テストは対象外にする。
//! `#[test]` 属性のみで cargo test に認識される。

use inventory_system_tauri_scaffold_lib::db::init_database;
use inventory_system_tauri_scaffold_lib::seed_demo::run_seed;

const PRODUCT_COUNT: i64 = 100;

/// 一時 DB ファイルを作り、マイグレーション済みの Connection を返す
fn setup_temp_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempfile::tempdir().expect("tempdir 作成失敗");
    let db_path = dir.path().join("seed_test.db");
    let conn = init_database(db_path.to_str().expect("db_path utf-8"))
        .expect("init_database 失敗 (テスト前提)");
    (dir, conn)
}

#[test]
fn seed_populates_products() {
    let (_dir, mut conn) = setup_temp_db();
    let summary = run_seed(&mut conn, false).expect("run_seed 失敗");

    assert_eq!(i64::from(summary.products_inserted), PRODUCT_COUNT);
    assert_eq!(summary.products_skipped, 0);

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .expect("SELECT products COUNT 失敗");
    assert_eq!(count, PRODUCT_COUNT, "products 件数");
    // キーは製品と同じ ID の形（番号や部門の略号に見えるものを使わない）
    let ids: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE product_code LIKE '________-____-____-____-____________'",
            [],
            |row| row.get(0),
        )
        .expect("SELECT キーの形 失敗");
    assert_eq!(ids, PRODUCT_COUNT);
}

#[test]
fn seed_populates_initial_stock_movements() {
    let (_dir, mut conn) = setup_temp_db();
    let _ = run_seed(&mut conn, false).expect("run_seed 失敗");

    // 商品ごとに、参照の無い入庫（初期在庫）が 1 件
    let (all, initial): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE movement_type = 'receiving' AND reference_type IS NULL)
             FROM inventory_movements",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("SELECT inventory_movements COUNT 失敗");
    assert_eq!((all, initial), (PRODUCT_COUNT, PRODUCT_COUNT));
}

#[test]
fn seed_is_idempotent() {
    let (_dir, mut conn) = setup_temp_db();
    let _ = run_seed(&mut conn, false).expect("1 回目 run_seed 失敗");

    let products_1: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .expect("1 回目 products count");
    let movements_1: i64 = conn
        .query_row("SELECT COUNT(*) FROM inventory_movements", [], |row| {
            row.get(0)
        })
        .expect("1 回目 movements count");
    let suppliers_1: i64 = conn
        .query_row("SELECT COUNT(*) FROM suppliers", [], |row| row.get(0))
        .expect("1 回目 suppliers count");

    // 2 回目実行
    let summary_2 = run_seed(&mut conn, false).expect("2 回目 run_seed 失敗");

    // 2 回目は全件 skip される
    assert_eq!(
        summary_2.products_inserted, 0,
        "2 回目 products は 0 insert"
    );
    assert_eq!(
        i64::from(summary_2.products_skipped),
        PRODUCT_COUNT,
        "2 回目 products は全件 skip"
    );

    let products_2: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .expect("2 回目 products count");
    let movements_2: i64 = conn
        .query_row("SELECT COUNT(*) FROM inventory_movements", [], |row| {
            row.get(0)
        })
        .expect("2 回目 movements count");
    let suppliers_2: i64 = conn
        .query_row("SELECT COUNT(*) FROM suppliers", [], |row| row.get(0))
        .expect("2 回目 suppliers count");

    assert_eq!(products_1, products_2, "products 行数が変化してはいけない");
    assert_eq!(
        movements_1, movements_2,
        "movements 行数が変化してはいけない"
    );
    assert_eq!(
        suppliers_1, suppliers_2,
        "suppliers 行数が変化してはいけない"
    );
}

#[test]
fn seed_uses_deterministic_rng() {
    // 2 つの別 DB に seed を走らせ、product_code / jan_code / selling_price の列挙が
    // 完全一致することを確認する。これが一致すれば rand seed と日付基準は決定的。
    let (_dir1, mut conn1) = setup_temp_db();
    let (_dir2, mut conn2) = setup_temp_db();

    let _ = run_seed(&mut conn1, false).expect("DB1 run_seed");
    let _ = run_seed(&mut conn2, false).expect("DB2 run_seed");

    let rows1 = collect_products(&conn1);
    let rows2 = collect_products(&conn2);

    assert_eq!(rows1.len() as i64, PRODUCT_COUNT);
    assert_eq!(rows2.len() as i64, PRODUCT_COUNT);
    assert_eq!(
        rows1, rows2,
        "決定的 seed: 2 DB 間で product_code / jan_code / selling_price が一致するべき"
    );
}

fn collect_products(conn: &rusqlite::Connection) -> Vec<(String, Option<String>, i64)> {
    let mut stmt = conn
        .prepare("SELECT product_code, jan_code, selling_price FROM products ORDER BY product_code")
        .expect("prepare collect_products");
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .expect("query_map collect_products");
    let mut out = Vec::new();
    for r in rows {
        out.push(r.expect("row collect_products"));
    }
    out
}

#[test]
fn seed_produces_stockout_products() {
    // PR-3 (e): 色分け契約 H 検証用に在庫切れ (stock_quantity <= 0) 商品が seed される。
    let (_dir, mut conn) = setup_temp_db();
    let _ = run_seed(&mut conn, false).expect("run_seed 失敗");

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE stock_quantity <= 0",
            [],
            |row| row.get(0),
        )
        .expect("SELECT stockout COUNT 失敗");
    assert!(
        count >= 1,
        "在庫切れ (stock_quantity<=0) 商品が 1 件以上 seed されるべき"
    );
}

#[test]
fn seed_produces_low_stock_products() {
    // PR-3 (e): 在庫少 (stock_quantity > 0 かつ閾値以下) 商品が seed される。
    // stockout (=0) を在庫少と誤検出しないよう `> 0` 条件を必須にする (Codex P2-2)。
    // 色分け契約 H は在庫切れ / 在庫少を別表示する前提のため、low の陽性サンプルには
    // `>0` 条件が不可欠。閾値: pcs <= 3 (D-4 stock_low_threshold) / cm <= 500 (同 _fabric)。
    let (_dir, mut conn) = setup_temp_db();
    let _ = run_seed(&mut conn, false).expect("run_seed 失敗");

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products \
             WHERE stock_quantity > 0 \
               AND ((stock_unit = 'pcs' AND stock_quantity <= 3) \
                 OR (stock_unit = 'm' AND stock_quantity <= 500))",
            [],
            |row| row.get(0),
        )
        .expect("SELECT low-stock COUNT 失敗");
    assert!(
        count >= 1,
        "在庫少 (>0 かつ閾値以下) 商品が 1 件以上 seed されるべき"
    );
}

#[test]
fn seed_stockout_low_distributed_across_departments() {
    // PR-3 (e): stockout/low が単一部門集中でなく複数部門に分散する。
    // 各部門の index i==1 を在庫切れ、i==2 を在庫少に固定するため、
    // 6 部門それぞれに stockout/low が 1 件ずつ出る。
    let (_dir, mut conn) = setup_temp_db();
    let _ = run_seed(&mut conn, false).expect("run_seed 失敗");

    let stockout_dept_count: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT department_id) FROM products WHERE stock_quantity <= 0",
            [],
            |row| row.get(0),
        )
        .expect("SELECT stockout dept COUNT 失敗");
    assert!(
        stockout_dept_count >= 2,
        "在庫切れ商品が 2 部門以上に分散すべき (1 部門集中でない)"
    );

    let low_dept_count: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT department_id) FROM products \
             WHERE stock_quantity > 0 \
               AND ((stock_unit = 'pcs' AND stock_quantity <= 3) \
                 OR (stock_unit = 'm' AND stock_quantity <= 500))",
            [],
            |row| row.get(0),
        )
        .expect("SELECT low-stock dept COUNT 失敗");
    assert!(
        low_dept_count >= 2,
        "在庫少商品が 2 部門以上に分散すべき (1 部門集中でない)"
    );
}

#[test]
fn seed_reset_req205_clears_stock_counts() {
    // REQ-205 / b1 Matrix E1: 計数を参照する棚卸しの明細と、差し替えた棚卸しのある DB でも
    // --reset（delete_all）が通る（stocktake_items は stock_counts を外部キーで参照する）
    let (_dir, mut conn) = setup_temp_db();
    run_seed(&mut conn, false).expect("run_seed 失敗");
    let product_code: String = conn
        .query_row(
            "SELECT product_code FROM products ORDER BY product_code LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    conn.execute(
        "INSERT INTO stock_counts (product_code, count_value, business_date, seen_movement_id, counted_at)
         VALUES (?1, 3, '2026-10-01', 0, '2026-10-01T10:00:00')",
        [&product_code],
    )
    .unwrap();
    let count_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO stocktakes (started_at, start_count_id, status)
         VALUES ('2026-10-01T09:00:00', 0, 'completed')",
        [],
    )
    .unwrap();
    let stocktake_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO stocktakes (started_at, start_count_id, replaces_id)
         VALUES ('2026-10-02T09:00:00', 1, ?1)",
        [stocktake_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stocktake_items (stocktake_id, product_code, count_id, valuation_quantity,
             valuation_cost_price_centi, next_year_quantity)
         VALUES (?1, ?2, ?3, 3, 100, 0)",
        rusqlite::params![stocktake_id, product_code, count_id],
    )
    .unwrap();
    // 問屋つきの入庫と、いつもの問屋のあるメーカーがある DB でも reset が通る（D-178。子の表を両親の表より先に消す）
    conn.execute_batch(&format!(
        "INSERT INTO wholesalers (name, year_end_cutoff, created_at)
             VALUES ('問屋 A', '12-20', '2026-10-01T00:00:00');
         UPDATE suppliers SET default_wholesaler_id = last_insert_rowid();
         INSERT INTO receiving_records (receiving_date, wholesaler_id, idempotency_key,
                 request_fingerprint, created_at)
             VALUES ('2026-10-01', last_insert_rowid(), 'seed-reset', 'seed-reset', '2026-10-01T09:00:00');
         INSERT INTO receiving_items (receiving_record_id, product_code, quantity, cost_price_centi)
             VALUES (last_insert_rowid(), '{product_code}', 1, 100);"
    ))
    .unwrap();

    run_seed(&mut conn, true).expect("--reset の run_seed 失敗");
    for table in ["stock_counts", "wholesalers"] {
        let rows: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

#[test]
fn seed_reset_req401_clears_register_sales() {
    // REQ-401 / 28: 会計のある DB でも --reset が通り、会計の 6 つの表と読み終えた印が消える。
    // 原記録か印が残ると、読み直しても行が作り直されない。ほかの設定は残る
    let (_dir, mut conn) = setup_temp_db();
    run_seed(&mut conn, false).expect("run_seed 失敗");
    conn.execute_batch(
        "INSERT INTO register_documents (kind, external_id, updated_at, body)
             VALUES ('sale', 'A', '2026-12-22T03:00:00.000000000Z', '{}');
         INSERT INTO sales (sale_id, completed_on, day_tentative, late_entry)
             VALUES ('A', '2026-12-22', 0, 0);
         INSERT INTO sale_lines (sale_id, line_id, direction, amount_yen, discount_yen,
                 product_code, department_id, stock_quantity, outcome)
             SELECT 'A', 'a', 'handed_over', 100, 0, product_code, department_id, 1, 'moves'
             FROM products LIMIT 1;
         INSERT INTO sale_moves (sale_id, line_id, position, product_code, delta)
             SELECT 'A', 'a', 0, product_code, -1 FROM sale_lines;
         INSERT INTO sale_payments (kind, external_id, sale_id, paid_on, amount_yen)
             VALUES ('payment', 'P', 'A', '2026-12-22', 100);
         INSERT INTO store_answers (sale_id, line_id, moves, created_at)
             VALUES ('A', 'a', '[]', '2026-12-22T12:00:00');
         INSERT INTO app_settings (key, value, updated_at)
             VALUES ('register_last_read', '[\"{}\",[]]', '2026-12-22T12:00:00');",
    )
    .unwrap();
    let count = |conn: &rusqlite::Connection, from: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {from}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    let tables = [
        "register_documents",
        "sales",
        "sale_lines",
        "sale_moves",
        "sale_payments",
        "store_answers",
        "app_settings WHERE key = 'register_last_read'",
    ];
    for table in tables {
        assert_eq!(count(&conn, table), 1, "{table}");
    }
    let settings = count(&conn, "app_settings");

    run_seed(&mut conn, true).expect("--reset の run_seed 失敗");
    for table in tables {
        assert_eq!(count(&conn, table), 0, "{table}");
    }
    assert_eq!(count(&conn, "app_settings"), settings - 1);
}

#[test]
fn seed_reset_req402_clears_register_items() {
    // REQ-402 / 37: レジの商品のある DB でも --reset が通り、2 つの表と読み終えた印が消える。
    // どちらの表も商品を指す。印だけが残ると、レジに在る商品をもう 1 つ作る。ほかの設定は残る
    let (_dir, mut conn) = setup_temp_db();
    run_seed(&mut conn, false).expect("run_seed 失敗");
    conn.execute_batch(
        "INSERT INTO register_items (external_id, product_code, seen)
             SELECT 'v1', product_code, '{}' FROM products LIMIT 1;
         INSERT INTO register_sends (product_code, send_key, body, sent_at, tries, tried_order)
             SELECT product_code, 'k1', '{}', '2026-12-22T03:00:00Z', 1, 1 FROM products LIMIT 1;
         INSERT INTO app_settings (key, value, updated_at)
             VALUES ('register_items_read', '印', '2026-12-22T12:00:00');",
    )
    .unwrap();
    let count = |conn: &rusqlite::Connection, from: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {from}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    let rows = [
        "register_items",
        "register_sends",
        "app_settings WHERE key = 'register_items_read'",
    ];
    for from in rows {
        assert_eq!(count(&conn, from), 1, "{from}");
    }
    let settings = count(&conn, "app_settings");

    run_seed(&mut conn, true).expect("--reset の run_seed 失敗");
    for from in rows {
        assert_eq!(count(&conn, from), 0, "{from}");
    }
    assert_eq!(count(&conn, "app_settings"), settings - 1);
}
