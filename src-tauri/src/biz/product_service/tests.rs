use super::*;
use crate::db::test_support::{new_product, setup_test_db};
use serial_test::serial;

fn seed_named_supplier(conn: &DbConnection, name: &str) -> i64 {
    product_repo::find_or_create_supplier(conn, name, None)
        .unwrap()
        .id
}

fn seed_supplier_product(conn: &DbConnection, code: &str, supplier_id: i64) {
    product_repo::insert_product(
        conn,
        &NewProduct {
            name: format!("テスト商品{code}"),
            supplier_id: Some(supplier_id),
            ..new_product(code)
        },
    )
    .unwrap();
}

fn seed_supplier_receiving(conn: &DbConnection, key: &str, supplier_id: i64) {
    conn.execute(
        "INSERT INTO receiving_records
             (supplier_id,receiving_date,note,idempotency_key,request_fingerprint,created_at)
             VALUES(?1,'2026-08-25',NULL,?2,?2,'2026-08-25T10:00:00')",
        rusqlite::params![supplier_id, key],
    )
    .unwrap();
}

fn synthetic_ean13(data: u64) -> String {
    let body = format!("{:012}", data % 1_000_000_000_000);
    let sum: u32 = body
        .bytes()
        .enumerate()
        .map(|(index, byte)| u32::from(byte - b'0') * if index % 2 == 0 { 1 } else { 3 })
        .sum();
    format!("{}{}", body, (10 - sum % 10) % 10)
}

pub(crate) fn default_create_request() -> ProductCreateRequest {
    ProductCreateRequest {
        jan_code: None,
        name: "テスト商品".to_string(),
        department_id: 2, // ヘア雑貨
        selling_price: 500,
        cost_price_centi: 300,
        tax_rate: ProductTaxRate::Rate10,
        stock_unit: ProductStockUnit::Pcs,
        initial_stock: 0,
        maker_code: None,
        supplier_id: None,
        // 再送の鍵は要求ごとに新しくする（同じ鍵の再送は replay の試験が明示する）
        idempotency_key: uuid::Uuid::new_v4().to_string(),
        confirmed_candidate_keys: None,
        reregister: None,
    }
}

#[test]
#[serial]
fn test_batch_req101_unconfirmed_blocks_only_another_batch() {
    // REQ-101・104 / TD-1453: 再送は照合し、単品の登録は通す。
    let (_dir, mut db) = setup_test_db();
    let req = batch::tests::example(None);
    let first = batch::create_product_batch(&mut db, req.clone()).unwrap();
    let mut next = req.clone();
    next.idempotency_key = "other".into();
    assert!(matches!(
        batch::create_product_batch(&mut db, next),
        Err(BizError::ValidationFailed(_))
    ));
    assert_eq!(allocation_state(&db), (3, 2, 2, 2, 1));
    let mut single = default_create_request();
    single.idempotency_key = req.idempotency_key.clone();
    assert!(matches!(
        create_product(&mut db, single),
        Err(BizError::IdempotencyConflict(_))
    ));
    let single = default_create_request();
    let single_key = single.idempotency_key.clone();
    create_product(&mut db, single).unwrap();
    let mut collision = req.clone();
    collision.idempotency_key = single_key;
    assert!(matches!(
        batch::create_product_batch(&mut db, collision),
        Err(BizError::IdempotencyConflict(_))
    ));
    let replay = batch::create_product_batch(&mut db, req).unwrap();
    assert_eq!(first.rows[0].product_code, replay.rows[0].product_code);
    assert_eq!(product_count(&db), 3);
}

#[test]
#[serial]
fn test_batch_req101_second_row_failure_leaves_no_stock_or_reservation() {
    let (_dir, mut conn) = setup_test_db();
    conn.execute_batch("CREATE TRIGGER fail_blue BEFORE INSERT ON products WHEN NEW.name = '青' BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
    let req = batch::tests::example(None);
    let result = batch::create_product_batch(&mut conn, req);
    assert!(result.is_err());
    for table in [
        "products",
        "inventory_movements",
        "instore_code_reservations",
        "product_create_requests",
        "operation_logs",
    ] {
        assert_eq!(
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0,
            "{table}"
        );
    }
}

// ===== FUNC-4.2: create_product テスト =====

#[test]
#[serial]
fn test_create_product_req101_jan() {
    // REQ-101: JAN有りで正常登録
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000015".to_string());
    req.name = "ハマナカ アミアミ極太".to_string();
    req.department_id = 3; // 毛糸

    let result = create_product(&mut conn, req).unwrap();
    assert_eq!(result.product_code, "2000000000015");
}

#[test]
#[serial]
fn test_create_product_req101_custom_code() {
    // REQ-101: JAN無しは店内コードを発番して不変キーにする（30 §4.2 手順 3、D-188）
    let (_dir, mut conn) = setup_test_db();
    let req = default_create_request(); // jan_code=None, department=ヘア雑貨

    let result = create_product(&mut conn, req).unwrap();
    assert_eq!(result.product_code, "2402000010016");
    assert_eq!(result.instore_code.as_deref(), Some("2402000010016"));
}

#[test]
#[serial]
fn test_create_product_req101_initial_stock() {
    // REQ-101: 初期在庫ありで inventory_movements が記録される
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.initial_stock = 10;

    let result = create_product(&mut conn, req).unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM inventory_movements WHERE product_code = ?1",
            rusqlite::params![result.product_code],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1, "初期在庫の inventory_movement が記録されるべき");
}

type CopyAndInitialMovements = (
    (i64, bool, Option<i64>, Option<i64>),
    Vec<(i64, String, i64)>,
);

/// 写しの 4 項目と、初期在庫の movement（reference_type NULL）の (数量, 業務日, stock_after) の一覧
fn copy_and_initial_movements(conn: &DbConnection, code: &str) -> CopyAndInitialMovements {
    let copy = conn
        .query_row(
            "SELECT stock_quantity, stock_recheck, stock_range_low, stock_range_high
                 FROM products WHERE product_code = ?1",
            [code],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT quantity, business_date, stock_after FROM inventory_movements
                 WHERE product_code = ?1 AND reference_type IS NULL ORDER BY id",
        )
        .unwrap();
    let movements = stmt
        .query_map([code], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    (copy, movements)
}

#[test]
#[serial]
fn test_create_product_req101_initial_stock_movement_and_copy_match() {
    // REQ-101 / 30（初期在庫の movement と求め直し）/ SPEC-STK-CNT-D2 / Matrix E3
    let (_dir, mut conn) = setup_test_db();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut req = default_create_request();
    req.initial_stock = 5;
    let created = create_product(&mut conn, req).unwrap();
    assert_eq!(
        copy_and_initial_movements(&conn, &created.product_code),
        ((5, false, None, None), vec![(5, today, 5)])
    );

    let mut req = default_create_request();
    req.initial_stock = 0;
    let created = create_product(&mut conn, req).unwrap();
    assert_eq!(
        copy_and_initial_movements(&conn, &created.product_code),
        ((0, false, None, None), vec![])
    );
}

#[test]
#[serial]
fn test_create_product_req101_during_stocktake_writes_no_items() {
    // REQ-101 / REQ-205: 棚卸しの明細は終えるときに書くので、棚卸し中の登録では書かない
    let (_dir, mut conn) = setup_test_db();

    // 棚卸し開始（直接SQL）
    conn.execute(
        "INSERT INTO stocktakes (started_at, start_count_id) VALUES ('2026-10-01T09:00:00', 0)",
        [],
    )
    .unwrap();

    let req = default_create_request();
    let result = create_product(&mut conn, req).unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stocktake_items WHERE product_code = ?1",
            rusqlite::params![result.product_code],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
#[serial]
fn test_create_product_req101_operation_log() {
    // REQ-101: operation_logs に product_create が記録される
    let (_dir, mut conn) = setup_test_db();
    let req = default_create_request();
    create_product(&mut conn, req).unwrap();

    let op_type: String = conn
        .query_row(
            "SELECT operation_type FROM operation_logs ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(op_type, "product_create");
}

#[test]
#[serial]
fn test_create_product_req101_validation_name_empty() {
    // REQ-101: 商品登録 — 商品名空はValidationFailed
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.name = "".to_string();
    let result = create_product(&mut conn, req);
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
}

#[test]
#[serial]
fn test_create_product_req101_validation_selling_price_negative() {
    // REQ-101: 商品登録 — 売価マイナスはValidationFailed
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.selling_price = -1;
    let result = create_product(&mut conn, req);
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
}

#[test]
#[serial]
fn test_create_product_req101_validation_cost_price_negative() {
    // REQ-101: 商品登録 — 原価マイナスはValidationFailed
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.cost_price_centi = -1;
    let result = create_product(&mut conn, req);
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
}

#[test]
#[serial]
fn test_create_product_req101_validation_department_not_found() {
    // REQ-101: 商品登録 — 存在しない部門IDはValidationFailed
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.department_id = 9999;
    let result = create_product(&mut conn, req);
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
}

#[test]
#[serial]
fn test_create_product_req101_validation_supplier_not_found() {
    // REQ-101: 商品登録 — 存在しない取引先IDはValidationFailed
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.supplier_id = Some(9999);
    let result = create_product(&mut conn, req);
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
}

#[test]
#[serial]
fn test_create_product_req101_accepts_valid_jan_8_and_jan_13() {
    for jan_code in ["4901234567887", "96385074", "49123456"] {
        let (_dir, mut conn) = setup_test_db();
        let mut req = default_create_request();
        req.jan_code = Some(jan_code.to_string());
        req.department_id = 3;

        let result = create_product(&mut conn, req).unwrap();
        assert_eq!(result.product_code, jan_code);
    }
}

#[test]
#[serial]
fn test_create_product_req101_rejects_invalid_jan_wire_with_exact_message() {
    for jan_code in ["123456789012", "490123456788A"] {
        let (_dir, mut conn) = setup_test_db();
        let mut req = default_create_request();
        req.jan_code = Some(jan_code.to_string());
        req.department_id = 3;

        let result = create_product(&mut conn, req);
        assert!(matches!(
            result,
            Err(BizError::ValidationFailed(ref message))
                if message == "JANコードは13桁または8桁で入力してください"
        ));
    }

    for jan_code in ["4901234567890", "49123457"] {
        let (_dir, mut conn) = setup_test_db();
        let mut req = default_create_request();
        req.jan_code = Some(jan_code.to_string());
        req.department_id = 3;

        let result = create_product(&mut conn, req);
        assert!(matches!(
            result,
            Err(BizError::ValidationFailed(ref message))
                if message
                    == "JANコードのチェックディジットが一致しません。入力値を確認してください"
        ));
    }
}

#[test]
#[serial]
fn test_create_product_req101_does_not_normalize_fullwidth_or_spaced_jan_wire() {
    for jan_code in ["４９０１２３４５６７８８７", " 4901234567887 "] {
        let (_dir, mut conn) = setup_test_db();
        let mut req = default_create_request();
        req.jan_code = Some(jan_code.to_string());
        req.department_id = 3;

        let result = create_product(&mut conn, req);
        assert!(matches!(
            result,
            Err(BizError::ValidationFailed(ref message))
                if message == "JANコードは13桁または8桁で入力してください"
        ));
    }
}

#[test]
#[serial]
fn test_create_product_req101_duplicate_jan() {
    // REQ-101 / BIZ-01-D11: 同じ元JANの既存品を候補に返し、確認前に新規登録しない。
    let (_dir, mut conn) = setup_test_db();
    let mut req1 = default_create_request();
    req1.jan_code = Some("2000000000039".to_string());
    req1.department_id = 3;
    create_product(&mut conn, req1).unwrap();

    let mut req2 = default_create_request();
    req2.jan_code = Some("2000000000039".to_string());
    req2.department_id = 3;
    let result = create_product(&mut conn, req2);
    // 同じ元JAN の既存品を、不変キーと品名の候補で返す（確認の前は何も書かない。30 §4.2 手順 3、40 §5.3）
    match result {
        Err(BizError::JanCandidates { candidates, .. }) => assert_eq!(
            candidates,
            vec![JanCandidate {
                product_code: "2000000000039".to_string(),
                name: "テスト商品".to_string(),
            }]
        ),
        other => panic!("JanCandidates を期待しました: {other:?}"),
    }
}

pub(crate) fn product_count(conn: &DbConnection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .unwrap()
}

#[test]
#[serial]
fn test_create_product_req101_rollback_after_insert() {
    // REQ-101: 商品登録 — INSERT後failpointでロールバック → productsに残らない
    // TX rollback: INSERT 後に failpoint で失敗 → products に残らない
    let (_dir, mut conn) = setup_test_db();
    let _guard = failpoint::arm(&failpoint::CREATE_PRODUCT_AFTER_INSERT);

    let req = default_create_request();
    let result = create_product(&mut conn, req);
    assert!(result.is_err());

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0, "rollback で products に商品が残っていないこと");

    // 採番位置・予約・再送表も巻き戻る（TX 内で進めたが rollback）
    assert_eq!(allocation_state(&conn), (1, 0, 0, 0, 0));
}

#[test]
#[serial]
fn test_failpoint_arm_is_not_visible_to_spawned_thread() {
    let _guard = failpoint::arm(&failpoint::CREATE_PRODUCT_AFTER_INSERT);

    let result = std::thread::spawn(|| {
        let (_dir, mut conn) = setup_test_db();
        create_product(&mut conn, default_create_request())
    })
    .join()
    .expect("spawn 先の test thread が panic しないこと");

    assert!(
        result.is_ok(),
        "spawn 先では現 thread の failpoint が未武装であること: {result:?}"
    );
}

#[test]
#[serial]
fn test_create_product_req101_rollback_after_movement() {
    // REQ-101: 商品登録 — movement挿入後failpointでロールバック → 全行巻き戻る
    // TX深層rollback: movement 挿入後に failpoint → 全て巻き戻る
    let (_dir, mut conn) = setup_test_db();
    let _guard = failpoint::arm(&failpoint::CREATE_PRODUCT_AFTER_MOVEMENT);

    let mut req = default_create_request();
    req.initial_stock = 10; // movement を発生させる
    let result = create_product(&mut conn, req);
    assert!(result.is_err());

    let prod_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
        .unwrap();
    let mov_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM inventory_movements", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(prod_count, 0, "products が巻き戻っていること");
    assert_eq!(mov_count, 0, "inventory_movements が巻き戻っていること");
}

// ===== FUNC-4.4: update_product テスト =====

#[test]
#[serial]
fn test_update_product_req102_price_change() {
    // REQ-102: 売価変更で price_history 記録
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000046".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        selling_price: Some(999),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000046", &update_req).unwrap();

    // price_history が記録された
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM price_history WHERE product_code = '2000000000046'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
#[serial]
fn test_update_product_req102_cost_only_records_price_history() {
    // REQ-102: 原価のみの変更も price_history に残る
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000053".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        cost_price_centi: Some(999),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000053", &update_req).unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM price_history WHERE product_code = '2000000000053'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1, "price_history が記録されるべき");
}

#[test]
#[serial]
fn test_update_product_req102_not_found() {
    // REQ-102: 商品更新 — 存在しない商品コードはNotFound
    let (_dir, mut conn) = setup_test_db();
    let req = ProductUpdateRequest {
        name: Some("存在しない".to_string()),
        ..Default::default()
    };
    let result = update_product(&mut conn, "NONEXISTENT", &req);
    assert!(matches!(result, Err(BizError::NotFound(_))));
}

#[test]
#[serial]
fn test_update_product_req102_validation_department_not_found() {
    // REQ-102: 商品更新 — 不正department_idはValidationFailed
    // update_product: 不正 department_id → ValidationFailed（P1レビュー指摘対応）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000077".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        department_id: Some(9999),
        ..Default::default()
    };
    let result = update_product(&mut conn, "2000000000077", &update_req);
    assert!(
        matches!(result, Err(BizError::ValidationFailed(_))),
        "不正department_idでValidationFailed: {:?}",
        result
    );
}

#[test]
#[serial]
fn test_update_product_req102_validation_supplier_not_found() {
    // REQ-102: 商品更新 — 不正supplier_idはValidationFailed
    // update_product: 不正 supplier_id → ValidationFailed（P1レビュー指摘対応）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000084".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        supplier_id: Some(Some(9999)),
        ..Default::default()
    };
    let result = update_product(&mut conn, "2000000000084", &update_req);
    assert!(
        matches!(result, Err(BizError::ValidationFailed(_))),
        "不正supplier_idでValidationFailed: {:?}",
        result
    );
}

#[test]
#[serial]
fn test_create_product_req101_validation_initial_stock_negative() {
    // REQ-101: 商品登録 — 初期在庫マイナスはValidationFailed
    // create_product: initial_stock < 0 → ValidationFailed（P2レビュー指摘対応）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.initial_stock = -1;
    let result = create_product(&mut conn, req);
    assert!(
        matches!(result, Err(BizError::ValidationFailed(_))),
        "負の初期在庫でValidationFailed: {:?}",
        result
    );
}

#[test]
#[serial]
fn test_update_product_req102_detail_json_recorded() {
    // REQ-102: 商品更新 — 売価変更でdetail_jsonに変更前後が記録される
    // update_product: 売価変更で detail_json に変更前後が記録される（P2レビュー指摘対応）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        selling_price: Some(999),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &update_req).unwrap();

    let detail: Option<String> = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'product_update' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
    assert!(detail.is_some(), "detail_json が記録されるべき");
    let json = detail.unwrap();
    assert!(json.contains("\"old\":500"), "変更前の売価が含まれるべき");
    assert!(json.contains("\"new\":999"), "変更後の売価が含まれるべき");
}

/// 最新の product_update の detail_json を JSON として読む（NULL なら None）。
fn latest_update_detail(conn: &DbConnection) -> Option<serde_json::Value> {
    let detail: Option<String> = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'product_update' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
    detail.map(|s| serde_json::from_str(&s).expect("detail_json は JSON として読めるべき"))
}

fn detail_keys(detail: &serde_json::Value) -> Vec<String> {
    let mut keys: Vec<String> = detail.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
#[serial]
fn test_update_product_req102_detail_json_non_price_fields() {
    // REQ-102 / BIZ-01-D7: 価格以外の 5 field を変えると、それぞれの変更前後が記録される
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let update_req = ProductUpdateRequest {
        name: Some("改名後の商品".to_string()),
        department_id: Some(4),
        tax_rate: Some(ProductTaxRate::Rate8),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &update_req).unwrap();

    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["department_id", "name", "tax_rate"]);
    assert_eq!(
        detail["name"],
        serde_json::json!({"old": "テスト商品", "new": "改名後の商品"})
    );
    assert_eq!(
        detail["department_id"],
        serde_json::json!({"old": 3, "new": 4})
    );
    assert_eq!(
        detail["tax_rate"],
        serde_json::json!({"old": "10", "new": "8"})
    );
}

#[test]
#[serial]
fn test_update_product_req102_detail_json_clearable_fields() {
    // REQ-102 / BIZ-01-D7 / PRODUCT-PATCH-D1: 取引先・メーカー品番の設定と clear が null で記録される
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();
    let supplier_id = seed_named_supplier(&conn, "T2取引先");

    // (i) 無し → 値
    let set_req = ProductUpdateRequest {
        supplier_id: Some(Some(supplier_id)),
        maker_code: Some(Some("MK-T2".to_string())),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &set_req).unwrap();
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["maker_code", "supplier_id"]);
    assert_eq!(
        detail["supplier_id"],
        serde_json::json!({"old": null, "new": supplier_id})
    );
    assert_eq!(
        detail["maker_code"],
        serde_json::json!({"old": null, "new": "MK-T2"})
    );

    // (ii) 値 → clear
    let clear_req = ProductUpdateRequest {
        supplier_id: Some(None),
        maker_code: Some(None),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &clear_req).unwrap();
    let detail = latest_update_detail(&conn).expect("clear も detail_json に記録されるべき");
    assert_eq!(detail_keys(&detail), ["maker_code", "supplier_id"]);
    assert_eq!(
        detail["supplier_id"],
        serde_json::json!({"old": supplier_id, "new": null})
    );
    assert_eq!(
        detail["maker_code"],
        serde_json::json!({"old": "MK-T2", "new": null})
    );
}

#[test]
#[serial]
fn test_update_product_req102_detail_json_unchanged_fields_omitted() {
    // REQ-102 / BIZ-01-D7: 値を持っても同じ field は書かず、変更が無ければ NULL
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    // (i) 同じ売価・同じ名前・違う原価 → cost_price_centi だけ
    let req_i = ProductUpdateRequest {
        selling_price: Some(500),
        cost_price_centi: Some(320),
        name: Some("テスト商品".to_string()),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &req_i).unwrap();
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["cost_price_centi"]);
    assert_eq!(
        detail["cost_price_centi"],
        serde_json::json!({"old": 300, "new": 320})
    );

    // (ii) 全 field を更新前と同じ値で送る → NULL（clear 可能 field は Some(None)）
    let req_ii = ProductUpdateRequest {
        name: Some("テスト商品".to_string()),
        department_id: Some(3),
        supplier_id: Some(None),
        selling_price: Some(500),
        cost_price_centi: Some(320),
        tax_rate: Some(ProductTaxRate::Rate10),
        maker_code: Some(None),
        stock_unit: Some(ProductStockUnit::Pcs),
    };
    update_product(&mut conn, "2000000000091", &req_ii).unwrap();
    assert_eq!(latest_update_detail(&conn), None, "変更が無ければ NULL");

    // (ii-b) 同じ単位と新しい商品名 → 商品名は更新し、key は name だけ（BIZ-01-D8 の同じ単位）
    let req_ii_b = ProductUpdateRequest {
        name: Some("同じ単位で改名".to_string()),
        stock_unit: Some(ProductStockUnit::Pcs),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &req_ii_b).unwrap();
    let found = product_repo::find_by_product_code(&conn, "2000000000091")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.name, "同じ単位で改名");
    assert_eq!(found.product.stock_unit, ProductStockUnit::Pcs);
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["name"]);

    // (iii) 売価だけ → selling_price だけ（cost_price_centi を書かない）
    let req_iii = ProductUpdateRequest {
        selling_price: Some(999),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &req_iii).unwrap();
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["selling_price"]);
    assert_eq!(
        detail["selling_price"],
        serde_json::json!({"old": 500, "new": 999})
    );
}

#[test]
#[serial]
fn test_update_product_req102_detail_json_escapes_name() {
    // REQ-102 / BIZ-01-D7: `"` と `\` を含む名前でも壊れた JSON を作らない
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let new_name = "改名\"引用\\逆斜線";
    let update_req = ProductUpdateRequest {
        name: Some(new_name.to_string()),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &update_req).unwrap();

    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail["name"]["new"], serde_json::json!(new_name));
    assert_eq!(detail["name"]["old"], serde_json::json!("テスト商品"));
}

#[test]
#[serial]
fn test_update_product_req102_log_failure_rolls_back_all() {
    // REQ-102 / 30 §4.4 step 6・7: 操作ログの INSERT が失敗すると商品・price_history・ログが戻る
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000091".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_product_update_log
             BEFORE INSERT ON operation_logs
             WHEN NEW.operation_type = 'product_update'
             BEGIN SELECT RAISE(ABORT, 'synthetic operation log failure'); END;",
    )
    .unwrap();
    let count = |conn: &DbConnection, sql: &str| -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    };
    let ph_sql = "SELECT COUNT(*) FROM price_history WHERE product_code = '2000000000091'";
    let log_sql = "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'product_update'";
    let ph_before = count(&conn, ph_sql);

    // (i) 売価と名前を変える
    let req_i = ProductUpdateRequest {
        selling_price: Some(999),
        name: Some("改名後の商品".to_string()),
        ..Default::default()
    };
    assert!(update_product(&mut conn, "2000000000091", &req_i).is_err());
    let found = product_repo::find_by_product_code(&conn, "2000000000091")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.selling_price, 500, "売価が元のまま");
    assert_eq!(found.product.name, "テスト商品", "名前が元のまま");
    assert_eq!(count(&conn, ph_sql), ph_before, "price_history が戻る");
    assert_eq!(count(&conn, log_sql), 0, "product_update のログが残らない");

    // (ii) 名前だけを変える
    let req_ii = ProductUpdateRequest {
        name: Some("改名後の商品".to_string()),
        ..Default::default()
    };
    assert!(update_product(&mut conn, "2000000000091", &req_ii).is_err());
    let found = product_repo::find_by_product_code(&conn, "2000000000091")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.name, "テスト商品", "名前が元のまま");
    assert_eq!(count(&conn, log_sql), 0, "product_update のログが残らない");
}

/// 商品を単位つきで登録する（単位の変更の test 用）
fn create_unit_product(conn: &mut DbConnection, jan: &str, unit: ProductStockUnit) {
    let mut req = default_create_request();
    req.jan_code = Some(jan.to_string());
    req.department_id = 3;
    req.stock_unit = unit;
    create_product(conn, req).unwrap();
}

fn product_update_log_count(conn: &DbConnection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'product_update'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
#[serial]
fn test_update_product_req102_stock_unit_between_count_units() {
    // REQ-102 / SPEC-UNIT-D2 / BIZ-01-D7・D8: 個数の単位どうしの変更は通り、数・明細・価格を変えない
    let (_dir, mut conn) = setup_test_db();
    create_unit_product(&mut conn, "2000000009018", ProductStockUnit::Pcs);
    let received = crate::biz::inventory_service::create_receiving(
        &mut conn,
        serde_json::from_value(serde_json::json!({
            "idempotency_key": "unit-relabel-receiving",
            "supplier_id": null,
            "receiving_date": "2026-10-01",
            "note": null,
            "items": [{"product_code": "2000000009018", "quantity": 12, "cost_price_centi": 300}],
            "count_answers": [],
        }))
        .unwrap(),
    )
    .unwrap();
    product_repo::update_product(
        &conn,
        "2000000009018",
        &ProductUpdates {
            ..Default::default()
        },
    )
    .unwrap();
    let snapshot = |conn: &DbConnection| {
        let product = product_repo::find_by_product_code(conn, "2000000009018")
            .unwrap()
            .unwrap()
            .product;
        let item_quantity =
            crate::biz::inventory_service::get_receiving_record(conn, received.record_id)
                .unwrap()
                .items[0]
                .quantity;
        let price_history: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM price_history WHERE product_code = '2000000009018'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        (
            product.stock_quantity,
            product.selling_price,
            product.cost_price_centi,
            item_quantity,
            price_history,
        )
    };
    let before = snapshot(&conn);
    assert_eq!(before.0, 12);
    assert_eq!(before.3, 12);

    let req = ProductUpdateRequest {
        stock_unit: Some(ProductStockUnit::Ball),
        ..Default::default()
    };
    update_product(&mut conn, "2000000009018", &req).unwrap();

    let found = product_repo::find_by_product_code(&conn, "2000000009018")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.stock_unit, ProductStockUnit::Ball);
    assert_eq!(snapshot(&conn), before, "数・明細・価格は変わらない");
    assert_eq!(
        latest_update_detail(&conn),
        Some(serde_json::json!({"stock_unit": {"old": "pcs", "new": "ball"}}))
    );
}

#[test]
#[serial]
fn test_update_product_req102_rejects_cross_kind_stock_unit() {
    // REQ-102 / SPEC-UNIT-D2 / BIZ-01-D8: 個数 ↔ 長さの変更は拒み、何も書かない
    let (_dir, mut conn) = setup_test_db();
    create_unit_product(&mut conn, "2000000009018", ProductStockUnit::Pcs);
    create_unit_product(&mut conn, "2000000009025", ProductStockUnit::M);
    for (code, from, to) in [
        ("2000000009018", ProductStockUnit::Pcs, ProductStockUnit::M),
        ("2000000009025", ProductStockUnit::M, ProductStockUnit::Pcs),
    ] {
        let before = product_repo::find_by_product_code(&conn, code)
            .unwrap()
            .unwrap()
            .product;
        let logs_before = product_update_log_count(&conn);
        let req = ProductUpdateRequest {
            stock_unit: Some(to),
            ..Default::default()
        };
        let result = update_product(&mut conn, code, &req);
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref message)) if message == "在庫単位は個数の単位どうしでだけ変えられます"),
            "{code}: {result:?}"
        );
        let after = product_repo::find_by_product_code(&conn, code)
            .unwrap()
            .unwrap()
            .product;
        assert_eq!(after.stock_unit, from);
        assert_eq!(after.updated_at, before.updated_at);
        assert_eq!(product_update_log_count(&conn), logs_before);
    }
}

#[test]
#[serial]
fn test_update_product_req102_checks_unit_last() {
    // REQ-102 / BIZ-01-D8: 単位の検査は手順 2 の今の検査の後（取引先の error が単位の error より先）。
    // 長さどうしの変更を拒む case は、長さの単位が m だけになり当たる組が無いので外した（D-128。
    // 種類をまたぐ変更の拒否は test_update_product_req102_rejects_cross_kind_stock_unit）
    let (_dir, mut conn) = setup_test_db();
    create_unit_product(&mut conn, "2000000009018", ProductStockUnit::Pcs);
    let req = ProductUpdateRequest {
        supplier_id: Some(Some(9999)),
        stock_unit: Some(ProductStockUnit::M),
        ..Default::default()
    };
    let result = update_product(&mut conn, "2000000009018", &req);
    assert!(
        matches!(result, Err(BizError::ValidationFailed(ref message)) if message == "指定された取引先が存在しません"),
        "{result:?}"
    );
}

#[test]
#[serial]
fn test_update_product_req102_stock_unit_null_keeps_unit() {
    // REQ-102 / PRODUCT-PATCH-D1 / 30 §4.4 手順 6: stock_unit が null なら単位を変えず、ログ行は書き detail は NULL
    let (_dir, mut conn) = setup_test_db();
    create_unit_product(&mut conn, "2000000009018", ProductStockUnit::Pcs);
    let logs_before = product_update_log_count(&conn);
    let req: ProductUpdateRequest = serde_json::from_str(r#"{"stock_unit":null}"#).unwrap();
    update_product(&mut conn, "2000000009018", &req).unwrap();
    let found = product_repo::find_by_product_code(&conn, "2000000009018")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.stock_unit, ProductStockUnit::Pcs);
    assert_eq!(product_update_log_count(&conn), logs_before + 1);
    assert_eq!(latest_update_detail(&conn), None);
}

#[test]
fn test_product_update_request_req102_ordinary_fields_omitted_null_value() {
    // REQ-102 / PRODUCT-PATCH-D1: 通常6 fieldは omitted/null=no update、value=set。
    let req: ProductUpdateRequest = serde_json::from_str("{}").unwrap();
    assert_eq!(req.stock_unit, None);
    assert_eq!(req.name, None);
    assert_eq!(req.department_id, None);
    assert_eq!(req.selling_price, None);
    assert_eq!(req.cost_price_centi, None);
    assert_eq!(req.tax_rate, None);

    let req: ProductUpdateRequest = serde_json::from_str(
        r#"{
                "name":null,
                "department_id":null,
                "selling_price":null,
                "cost_price_centi":null,
                "tax_rate":null,
                "stock_unit":null
            }"#,
    )
    .unwrap();
    assert_eq!(req.stock_unit, None);
    assert_eq!(req.name, None);
    assert_eq!(req.department_id, None);
    assert_eq!(req.selling_price, None);
    assert_eq!(req.cost_price_centi, None);
    assert_eq!(req.tax_rate, None);

    let req: ProductUpdateRequest = serde_json::from_str(
        r#"{
                "name":"更新名",
                "department_id":4,
                "selling_price":1200,
                "cost_price_centi":700,
                "tax_rate":"8",
                "stock_unit":"ball"
            }"#,
    )
    .unwrap();
    assert_eq!(req.stock_unit, Some(ProductStockUnit::Ball));
    assert_eq!(req.name, Some("更新名".to_string()));
    assert_eq!(req.department_id, Some(4));
    assert_eq!(req.selling_price, Some(1200));
    assert_eq!(req.cost_price_centi, Some(700));
    assert_eq!(req.tax_rate, Some(ProductTaxRate::Rate8));
}

#[test]
fn test_product_update_request_clearable_fields_omitted_null_value_req102() {
    // REQ-102 / PRODUCT-PATCH-D1: clear可能2 fieldは omitted=no update、null=clear、value=set。
    let req: ProductUpdateRequest = serde_json::from_str("{}").unwrap();
    assert_eq!(req.supplier_id, None);
    assert_eq!(req.maker_code, None);

    let req: ProductUpdateRequest =
        serde_json::from_str(r#"{"supplier_id":null,"maker_code":null}"#).unwrap();
    assert_eq!(req.supplier_id, Some(None));
    assert_eq!(req.maker_code, Some(None));

    let req: ProductUpdateRequest =
        serde_json::from_str(r#"{"supplier_id":3,"maker_code":"A-1"}"#).unwrap();
    assert_eq!(req.supplier_id, Some(Some(3)));
    assert_eq!(req.maker_code, Some(Some("A-1".to_string())));
}

#[test]
#[serial]
fn test_update_product_req102_rollback_after_price_history() {
    // REQ-102: 商品更新 — price_history INSERT後failpointでロールバック → 全行巻き戻る
    // TX rollback: price_history INSERT 後に failpoint → 全て巻き戻る
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000107".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let _guard = failpoint::arm(&failpoint::UPDATE_PRODUCT_AFTER_PRICE_HISTORY);

    let update_req = ProductUpdateRequest {
        selling_price: Some(999),
        ..Default::default()
    };
    let result = update_product(&mut conn, "2000000000107", &update_req);
    assert!(result.is_err());

    // price_history が巻き戻っている
    let ph_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM price_history WHERE product_code = '2000000000107'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(ph_count, 0, "price_history が巻き戻っているべき");

    // products の selling_price が変わっていない
    let found = product_repo::find_by_product_code(&conn, "2000000000107")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.selling_price, 500, "selling_price が元のまま");
}

// ===== FUNC-4.5: toggle_discontinue テスト =====

#[test]
#[serial]
fn test_toggle_discontinue_req102_to_discontinued() {
    // REQ-102: false→true（廃番化）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000114".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    let new_status = toggle_discontinue(&mut conn, "2000000000114").unwrap();
    assert!(new_status, "廃番になるべき");

    let found = product_repo::find_by_product_code(&conn, "2000000000114")
        .unwrap()
        .unwrap();
    assert!(found.product.is_discontinued);
}

#[test]
#[serial]
fn test_toggle_discontinue_req102_to_active() {
    // REQ-102: true→false（復帰）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000121".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    toggle_discontinue(&mut conn, "2000000000121").unwrap(); // → true
    let new_status = toggle_discontinue(&mut conn, "2000000000121").unwrap(); // → false
    assert!(!new_status, "復帰するべき");
}

#[test]
#[serial]
fn test_toggle_discontinue_req102_not_found() {
    // REQ-102: 廃番切替 — 存在しない商品コードはNotFound
    let (_dir, mut conn) = setup_test_db();
    let result = toggle_discontinue(&mut conn, "NONEXISTENT");
    assert!(matches!(result, Err(BizError::NotFound(_))));
}

// ===== FUNC-4.6: search_products テスト =====

#[test]
#[serial]
fn test_search_products_req103_biz_wrapper() {
    // REQ-103: 商品検索 — BIZ層ラッパー経由の正常検索（結合確認）
    // BIZ経由の正常検索（結合確認）
    let (_dir, mut conn) = setup_test_db();
    let req = default_create_request();
    create_product(&mut conn, req).unwrap();

    let query = ProductSearchQuery {
        keyword: None,
        department_id: None,
        supplier_id: None,
        include_unassigned: false,
        is_discontinued: None,
        sort_key: product_repo::SortKey::ProductCode,
        sort_order: product_repo::SortOrder::Asc,
        page: 1,
        per_page: 50,
    };
    let result = search_products(&conn, query).unwrap();
    assert_eq!(result.total_count, 1);
}

#[test]
#[serial]
fn test_list_departments_req103_biz_wrapper_returns_all_departments() {
    // REQ-103 / 30 §4.7: 部門候補は search_products の現在ページではなく、
    // BIZ -> IO の list_departments から master data 全件を取得する。
    let (_dir, conn) = setup_test_db();

    let result = list_departments(&conn).unwrap();

    assert_eq!(result.len(), 21, "初期部門 master data 全件を返すべき");
    assert_eq!(result[0].id, 1, "ORDER BY id ASC を維持するべき");
    assert!(
        result.iter().any(|department| department.id == 21),
        "現在ページの検索結果ではなく全件候補であるべき"
    );
}

#[test]
#[serial]
fn test_list_suppliers_req101_biz_wrapper_returns_all_suppliers() {
    // REQ-101 / 30 §4.7.1: 取引先候補は current product / current page ではなく、
    // BIZ -> IO の list_suppliers から master data 全件を取得する。
    let (_dir, conn) = setup_test_db();
    product_repo::find_or_create_supplier(&conn, "テスト取引先A", None).unwrap();
    product_repo::find_or_create_supplier(&conn, "テスト取引先B", None).unwrap();

    let result = list_suppliers(&conn).unwrap();

    assert_eq!(result.len(), 2);
    assert_eq!(result[0].name, "テスト取引先A");
    assert_eq!(result[1].name, "テスト取引先B");
}

pub(crate) fn make_csv(headers: &str, rows: &[&str]) -> Vec<u8> {
    let mut csv = format!("{}\n", headers);
    for row in rows {
        csv.push_str(&format!("{}\n", row));
    }
    // UTF-8 BOM付き
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(csv.as_bytes());
    bytes
}

#[test]
#[serial]
fn test_product_req101_cost_centi_upper_bound() {
    // REQ-101 / REQ-102 / REQ-105 / SPEC-UNIT-D5 / Matrix C1: 原価 99999999 は受け、100000000 と負は拒む
    let (_dir, mut conn) = setup_test_db();
    let created = create_product(
        &mut conn,
        ProductCreateRequest {
            cost_price_centi: 99_999_999,
            ..default_create_request()
        },
    )
    .unwrap();
    let code = created.product_code;
    let stored_cost = |conn: &DbConnection| {
        product_repo::find_by_product_code(conn, &code)
            .unwrap()
            .unwrap()
            .product
            .cost_price_centi
    };
    assert_eq!(stored_cost(&conn), 99_999_999);
    for (cost, message) in [
        (100_000_000, "原価が大きすぎます"),
        (-1, "原価は0以上で入力してください"),
    ] {
        let create = create_product(
            &mut conn,
            ProductCreateRequest {
                cost_price_centi: cost,
                ..default_create_request()
            },
        );
        let update = update_product(
            &mut conn,
            &code,
            &ProductUpdateRequest {
                cost_price_centi: Some(cost),
                ..Default::default()
            },
        );
        let revise = revise_product_price(
            &mut conn,
            PriceRevisionInput {
                product_code: code.clone(),
                new_selling_price: 500,
                new_cost_price_centi: cost,
                assign_supplier_id: None,
            },
        );
        for (path, result) in [
            ("create", create.map(|_| ())),
            ("update", update.map(|_| ())),
            ("revise", revise.map(|_| ())),
        ] {
            assert!(
                matches!(result, Err(BizError::ValidationFailed(ref m)) if m == message),
                "{path} {cost}: {result:?}"
            );
        }
        assert_eq!(stored_cost(&conn), 99_999_999, "{cost}");
    }
    update_product(
        &mut conn,
        &code,
        &ProductUpdateRequest {
            cost_price_centi: Some(8333),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(stored_cost(&conn), 8333);
}

#[test]
#[serial]
fn test_product_req102_req105_not_found_precedes_cost_limit() {
    // REQ-102 / REQ-105 / 30 §4.4 手順 1 / Matrix C22: 存在しない商品は原価の検査より先に NotFound で、何も書かない
    let (_dir, mut conn) = setup_test_db();
    let counts = |conn: &DbConnection| -> Vec<i64> {
        ["products", "price_history", "operation_logs"]
            .iter()
            .map(|table| {
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
            })
            .collect()
    };
    let before = counts(&conn);
    let update = update_product(
        &mut conn,
        "C22-NONE",
        &ProductUpdateRequest {
            cost_price_centi: Some(100_000_000),
            ..Default::default()
        },
    );
    assert!(matches!(update, Err(BizError::NotFound(_))), "{update:?}");
    let revise = revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: "C22-NONE".to_string(),
            new_selling_price: 500,
            new_cost_price_centi: 100_000_000,
            assign_supplier_id: None,
        },
    );
    assert!(matches!(revise, Err(BizError::NotFound(_))), "{revise:?}");
    assert_eq!(counts(&conn), before);
}

#[test]
fn test_list_low_stock_req302_unit_groups_cover_every_unit_once() {
    // REQ-302 / SPEC-UNIT-D10: BIZ が repo へ渡す 2 つの並びは合わせて 10 個で重なりが無い（個数 9・長さ 1）
    let (count_units, length_units) = low_stock_unit_groups();
    assert_eq!(count_units.len(), 9);
    assert_eq!(length_units, vec![ProductStockUnit::M]);
    let mut all: Vec<&str> = count_units
        .iter()
        .chain(&length_units)
        .map(|unit| unit.as_str())
        .collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), ProductStockUnit::ALL.len());
}

fn create_price_revision_product(conn: &mut DbConnection) -> String {
    create_product(conn, default_create_request())
        .unwrap()
        .product_code
}

fn revision_input(product_code: &str) -> PriceRevisionInput {
    PriceRevisionInput {
        product_code: product_code.to_string(),
        new_selling_price: 700,
        new_cost_price_centi: 400,
        assign_supplier_id: None,
    }
}

fn price_revision_log_count(conn: &DbConnection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'product_price_revise'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn test_revise_product_price_req105_not_found_product() {
    let (_dir, mut conn) = setup_test_db();
    let error = revise_product_price(&mut conn, revision_input("MISSING")).unwrap_err();
    assert!(matches!(error, BizError::NotFound(_)));
}

#[test]
fn test_revise_product_price_req105_validation_negative_selling_price() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let mut input = revision_input(&code);
    input.new_selling_price = -1;
    assert!(matches!(
        revise_product_price(&mut conn, input),
        Err(BizError::ValidationFailed(_))
    ));
}

#[test]
fn test_revise_product_price_req105_validation_negative_cost_price() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let mut input = revision_input(&code);
    input.new_cost_price_centi = -1;
    assert!(matches!(
        revise_product_price(&mut conn, input),
        Err(BizError::ValidationFailed(_))
    ));
}

#[test]
fn test_revise_product_price_req105_no_op_when_unchanged() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    conn.execute(
        "UPDATE products SET updated_at = '2000-01-01T00:00:00' WHERE product_code = ?1",
        [&code],
    )
    .unwrap();
    let result = revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: code.clone(),
            new_selling_price: 500,
            new_cost_price_centi: 300,
            assign_supplier_id: None,
        },
    )
    .unwrap();
    assert!(!result.changed);
    let updated_at: String = conn
        .query_row(
            "SELECT updated_at FROM products WHERE product_code = ?1",
            [&code],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(updated_at, "2000-01-01T00:00:00");
    assert!(product_repo::list_price_history(&conn, &code, 10)
        .unwrap()
        .is_empty());
}

#[test]
fn test_revise_product_price_req105_no_op_writes_no_operation_log() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let before = price_revision_log_count(&conn);
    revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: code,
            new_selling_price: 500,
            new_cost_price_centi: 300,
            assign_supplier_id: None,
        },
    )
    .unwrap();
    assert_eq!(price_revision_log_count(&conn), before);
}

#[test]
fn test_revise_product_price_req105_writes_price_history_four_values() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    revise_product_price(&mut conn, revision_input(&code)).unwrap();
    let history = product_repo::list_price_history(&conn, &code, 10).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].old_selling_price, 500);
    assert_eq!(history[0].new_selling_price, 700);
    assert_eq!(history[0].old_cost_price_centi, 300);
    assert_eq!(history[0].new_cost_price_centi, 400);
}

#[test]
fn test_revise_product_price_req105_writes_operation_log() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    revise_product_price(&mut conn, revision_input(&code)).unwrap();
    assert_eq!(price_revision_log_count(&conn), 1);
}

#[test]
fn test_revise_product_price_req106_assigns_null_supplier_id() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let supplier = create_supplier(&conn, "合成取引先A".to_string(), None).unwrap();
    let mut input = revision_input(&code);
    input.assign_supplier_id = Some(supplier.id);
    let result = revise_product_price(&mut conn, input).unwrap();
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert!(result.supplier_assigned);
    assert_eq!(product.product.supplier_id, Some(supplier.id));
}

#[test]
fn test_revise_product_price_req106_keeps_existing_supplier_id() {
    let (_dir, mut conn) = setup_test_db();
    let first = create_supplier(&conn, "合成取引先A".to_string(), None).unwrap();
    let second = create_supplier(&conn, "合成取引先B".to_string(), None).unwrap();
    let mut request = default_create_request();
    request.supplier_id = Some(first.id);
    let code = create_product(&mut conn, request).unwrap().product_code;
    let mut input = revision_input(&code);
    input.assign_supplier_id = Some(second.id);
    let result = revise_product_price(&mut conn, input).unwrap();
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert!(!result.supplier_assigned);
    assert_eq!(product.product.supplier_id, Some(first.id));
}

#[test]
fn test_revise_product_price_req106_unknown_supplier_id_not_found() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let mut input = revision_input(&code);
    input.assign_supplier_id = Some(999_999);
    let error = revise_product_price(&mut conn, input).unwrap_err();
    assert!(matches!(error, BizError::NotFound(_)));
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert_eq!(product.product.selling_price, 500);
}

#[test]
fn test_revise_product_price_req106_assigns_supplier_when_price_unchanged() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let supplier = create_supplier(&conn, "合成取引先".to_string(), None).unwrap();
    let before_logs = price_revision_log_count(&conn);
    let result = revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: code.clone(),
            new_selling_price: 500,
            new_cost_price_centi: 300,
            assign_supplier_id: Some(supplier.id),
        },
    )
    .unwrap();
    assert!(!result.changed);
    assert!(result.supplier_assigned);
    assert!(product_repo::list_price_history(&conn, &code, 10)
        .unwrap()
        .is_empty());
    assert_eq!(price_revision_log_count(&conn), before_logs);
}

#[test]
fn test_revise_product_price_req105_persists_large_values_exactly() {
    // REQ-105 / 共通規則 (a)（X5・X6）: 上限の端は商品と履歴に正確に保存され、1 つ外は何も変えない
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: code.clone(),
            new_selling_price: 999_999,
            new_cost_price_centi: 99_999_999,
            assign_supplier_id: None,
        },
    )
    .unwrap();
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    let history = product_repo::list_price_history(&conn, &code, 10).unwrap();
    assert_eq!(product.product.selling_price, 999_999);
    assert_eq!(product.product.cost_price_centi, 99_999_999);
    assert_eq!(history[0].new_selling_price, 999_999);
    assert_eq!(history[0].new_cost_price_centi, 99_999_999);

    let before_logs = price_revision_log_count(&conn);
    for (new_selling_price, new_cost_price_centi, message) in [
        (1_000_000, 300, "売価が大きすぎます"),
        (500, 100_000_000, "原価が大きすぎます"),
    ] {
        let result = revise_product_price(
            &mut conn,
            PriceRevisionInput {
                product_code: code.clone(),
                new_selling_price,
                new_cost_price_centi,
                assign_supplier_id: None,
            },
        );
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref m)) if m == message),
            "{message}: {result:?}"
        );
        let product = product_repo::find_by_product_code(&conn, &code)
            .unwrap()
            .unwrap();
        assert_eq!(product.product.selling_price, 999_999);
        assert_eq!(product.product.cost_price_centi, 99_999_999);
        assert_eq!(
            product_repo::list_price_history(&conn, &code, 10)
                .unwrap()
                .len(),
            history.len()
        );
        assert_eq!(price_revision_log_count(&conn), before_logs);
    }
}

#[test]
#[serial]
fn test_create_update_product_req101_req102_price_and_initial_stock_limits() {
    // REQ-101 / REQ-102 / 共通規則 (a)（X3・X5・X6）/ Matrix C1: 売価は 999999、原価は 99999999（1/100 円）、初期在庫は 999999999 まで
    let (_dir, mut conn) = setup_test_db();
    let edge = create_product(
        &mut conn,
        ProductCreateRequest {
            selling_price: 999_999,
            cost_price_centi: 99_999_999,
            initial_stock: 999_999_999,
            ..default_create_request()
        },
    )
    .unwrap();
    let stored = product_repo::find_by_product_code(&conn, &edge.product_code)
        .unwrap()
        .unwrap()
        .product;
    assert_eq!(
        (
            stored.selling_price,
            stored.cost_price_centi,
            stored.stock_quantity
        ),
        (999_999, 99_999_999, 999_999_999)
    );

    let product_count = |conn: &DbConnection| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM products", [], |row| row.get(0))
            .unwrap()
    };
    for (selling_price, cost_price_centi, initial_stock, message) in [
        (1_000_000, 300, 0, "売価が大きすぎます"),
        (500, 100_000_000, 0, "原価が大きすぎます"),
        (500, 300, 1_000_000_000, "在庫数が大きすぎます"),
    ] {
        let before = product_count(&conn);
        let result = create_product(
            &mut conn,
            ProductCreateRequest {
                selling_price,
                cost_price_centi,
                initial_stock,
                ..default_create_request()
            },
        );
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref m)) if m == message),
            "{message}: {result:?}"
        );
        assert_eq!(product_count(&conn), before);
    }

    for (selling_price, cost_price_centi, message) in [
        (Some(1_000_000), None, "売価が大きすぎます"),
        (None, Some(100_000_000), "原価が大きすぎます"),
    ] {
        let result = update_product(
            &mut conn,
            &edge.product_code,
            &ProductUpdateRequest {
                selling_price,
                cost_price_centi,
                ..Default::default()
            },
        );
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref m)) if m == message),
            "{message}: {result:?}"
        );
    }
    update_product(
        &mut conn,
        &edge.product_code,
        &ProductUpdateRequest {
            selling_price: Some(999_999),
            cost_price_centi: Some(99_999_999),
            ..Default::default()
        },
    )
    .unwrap();
}

#[test]
#[serial]
fn test_revise_product_price_req105_tx_atomicity_rollback() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let before_logs = price_revision_log_count(&conn);
    let _guard = failpoint::arm(&failpoint::UPDATE_PRODUCT_AFTER_PRICE_HISTORY);
    assert!(revise_product_price(&mut conn, revision_input(&code)).is_err());
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert_eq!(product.product.selling_price, 500);
    assert!(product_repo::list_price_history(&conn, &code, 10)
        .unwrap()
        .is_empty());
    assert_eq!(price_revision_log_count(&conn), before_logs);
}

#[test]
fn test_create_supplier_req106_trims_and_creates() {
    let (_dir, conn) = setup_test_db();
    let supplier = create_supplier(&conn, "  合成取引先  ".to_string(), None).unwrap();
    assert_eq!(supplier.name, "合成取引先");
    assert_eq!(product_repo::list_suppliers(&conn).unwrap().len(), 1);
}

#[test]
fn test_create_supplier_req106_rejects_empty_name() {
    let (_dir, conn) = setup_test_db();
    assert!(matches!(
        create_supplier(&conn, " \t ".to_string(), None),
        Err(BizError::ValidationFailed(_))
    ));
    assert!(product_repo::list_suppliers(&conn).unwrap().is_empty());
}

#[test]
fn test_create_supplier_req106_returns_existing_row_for_duplicate_name() {
    let (_dir, conn) = setup_test_db();
    let first = create_supplier(&conn, "合成取引先".to_string(), None).unwrap();
    let second = create_supplier(&conn, " 合成取引先 ".to_string(), None).unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(product_repo::list_suppliers(&conn).unwrap().len(), 1);
}

#[test]
fn test_wholesaler_req108_name_and_cutoff_validation() {
    // REQ-108 / 30 §4.7.7 / SPEC-SUP-D3 / D-178（Test Plan T13）
    let (_dir, conn) = setup_test_db();
    let a = create_wholesaler(&conn, "  問屋 A  ", Some(" 12-20 ")).unwrap();
    assert_eq!(a.name, "問屋 A");
    assert_eq!(a.year_end_cutoff.as_deref(), Some("12-20"));
    // 空の境と None は境なし
    let b = create_wholesaler(&conn, "問屋 B", Some("  ")).unwrap();
    assert_eq!(b.year_end_cutoff, None);
    assert_eq!(
        create_wholesaler(&conn, "問屋 C", None)
            .unwrap()
            .year_end_cutoff,
        None
    );

    let message = |result: Result<product_repo::Wholesaler, BizError>| match result {
        Err(BizError::ValidationFailed(message)) => message,
        other => panic!("ValidationFailed でない: {other:?}"),
    };
    // 名前の空・同名（作成でも既存の行を返さない）
    assert_eq!(
        message(create_wholesaler(&conn, " \t ", None)),
        "問屋名を入力してください"
    );
    assert_eq!(
        message(create_wholesaler(&conn, " 問屋 A ", Some("11-30"))),
        "同じ名前の問屋が既にあります"
    );
    assert_eq!(
        message(update_wholesaler(&conn, b.id, "問屋 A", None)),
        "同じ名前の問屋が既にあります"
    );
    // 境の形と暦（02-29 は年で有無が変わるので拒む）
    for bad in [
        "02-29",
        "13-01",
        "00-10",
        "04-31",
        "1220",
        "12/20",
        "2026-12-20",
        "1-20",
        "１２-２０",
    ] {
        assert!(
            message(create_wholesaler(&conn, "問屋 X", Some(bad))).starts_with("年内の境は"),
            "{bad}"
        );
        assert!(
            message(update_wholesaler(&conn, a.id, "問屋 A", Some(bad))).starts_with("年内の境は"),
            "{bad}"
        );
    }
    for good in ["01-01", "02-28", "11-30", "12-31"] {
        assert_eq!(
            update_wholesaler(&conn, a.id, "問屋 A", Some(good))
                .unwrap()
                .year_end_cutoff
                .as_deref(),
            Some(good)
        );
    }
    // 改名と境を空にする変更、自分と同じ名前は通る、無い ID は NotFound
    let renamed = update_wholesaler(&conn, a.id, " 問屋 A2 ", Some("")).unwrap();
    assert_eq!(
        (renamed.name.as_str(), renamed.year_end_cutoff.as_deref()),
        ("問屋 A2", None)
    );
    assert_eq!(
        update_wholesaler(&conn, a.id, "問屋 A2", None).unwrap(),
        renamed
    );
    assert!(matches!(
        update_wholesaler(&conn, 99_999, "問屋 Z", None),
        Err(BizError::NotFound(_))
    ));
    let names: Vec<String> = list_wholesalers(&conn)
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    assert_eq!(names, ["問屋 A2", "問屋 B", "問屋 C"]);
}

#[test]
fn test_rename_supplier_trims_and_rejects_empty_req107() {
    let (_dir, mut conn) = setup_test_db();
    let supplier_id = seed_named_supplier(&conn, "旧取引先");
    let renamed = rename_supplier(&mut conn, supplier_id, "  新  ".to_string()).unwrap();
    assert_eq!(renamed.name, "新");
    assert!(matches!(
        rename_supplier(&mut conn, supplier_id, "   ".to_string()),
        Err(BizError::ValidationFailed(_))
    ));
}

#[test]
fn test_rename_supplier_conflict_returns_validation_req107() {
    let (_dir, mut conn) = setup_test_db();
    let source_id = seed_named_supplier(&conn, "変更元");
    seed_named_supplier(&conn, "既存取引先");
    assert!(matches!(
        rename_supplier(&mut conn, source_id, "既存取引先".to_string()),
        Err(BizError::ValidationFailed(_))
    ));
}

#[test]
fn test_rename_supplier_same_name_noop_req107() {
    let (_dir, mut conn) = setup_test_db();
    let supplier_id = seed_named_supplier(&conn, "同値取引先");
    conn.execute(
        "UPDATE suppliers SET updated_at='2026-08-01T00:00:00' WHERE id=?1",
        [supplier_id],
    )
    .unwrap();
    let before_logs: i64 = conn
        .query_row("SELECT COUNT(*) FROM operation_logs", [], |row| row.get(0))
        .unwrap();
    let result = rename_supplier(&mut conn, supplier_id, " 同値取引先 ".to_string()).unwrap();
    let updated_at: Option<String> = conn
        .query_row(
            "SELECT updated_at FROM suppliers WHERE id=?1",
            [supplier_id],
            |row| row.get(0),
        )
        .unwrap();
    let after_logs: i64 = conn
        .query_row("SELECT COUNT(*) FROM operation_logs", [], |row| row.get(0))
        .unwrap();
    assert_eq!(result.name, "同値取引先");
    assert_eq!(updated_at.as_deref(), Some("2026-08-01T00:00:00"));
    assert_eq!(after_logs, before_logs);
}

#[test]
fn test_rename_supplier_updates_updated_at_and_logs_req107() {
    let (_dir, mut conn) = setup_test_db();
    let supplier_id = seed_named_supplier(&conn, "改名前");
    conn.execute(
        "UPDATE suppliers SET updated_at='2000-01-01T00:00:00' WHERE id=?1",
        [supplier_id],
    )
    .unwrap();
    let renamed = rename_supplier(&mut conn, supplier_id, "改名後".to_string()).unwrap();
    let (updated_at, operation_type, detail): (Option<String>, String, String) = conn
        .query_row(
            "SELECT s.updated_at,l.operation_type,l.detail_json
                 FROM suppliers s CROSS JOIN operation_logs l
                 WHERE s.id=?1 ORDER BY l.id DESC LIMIT 1",
            [supplier_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(renamed.name, "改名後");
    assert_ne!(updated_at.as_deref(), Some("2000-01-01T00:00:00"));
    assert_eq!(operation_type, "supplier_rename");
    assert!(detail.contains(&supplier_id.to_string()));
    assert!(detail.contains("改名前"));
    assert!(detail.contains("改名後"));
    assert!(matches!(
        rename_supplier(&mut conn, 999_999, "不存在".to_string()),
        Err(BizError::NotFound(_))
    ));

    let (_rollback_dir, mut rollback_conn) = setup_test_db();
    let rollback_supplier_id = seed_named_supplier(&rollback_conn, "ログ失敗改名前");
    rollback_conn
        .execute(
            "UPDATE suppliers SET updated_at='2001-01-01T00:00:00' WHERE id=?1",
            [rollback_supplier_id],
        )
        .unwrap();
    rollback_conn
        .execute_batch(
            "CREATE TRIGGER fail_supplier_rename_log
                 BEFORE INSERT ON operation_logs
                 BEGIN SELECT RAISE(ABORT, 'synthetic operation log failure'); END;",
        )
        .unwrap();
    assert!(rename_supplier(
        &mut rollback_conn,
        rollback_supplier_id,
        "ログ失敗改名後".to_string()
    )
    .is_err());
    let (name, updated_at): (String, Option<String>) = rollback_conn
        .query_row(
            "SELECT name,updated_at FROM suppliers WHERE id=?1",
            [rollback_supplier_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let log_count: i64 = rollback_conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type='supplier_rename'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(name, "ログ失敗改名前");
    assert_eq!(updated_at.as_deref(), Some("2001-01-01T00:00:00"));
    assert_eq!(log_count, 0);
}

#[test]
fn test_merge_suppliers_repoints_products_and_receiving_records_then_deletes_req107() {
    let (_dir, mut conn) = setup_test_db();
    let source_id = seed_named_supplier(&conn, "統合元");
    let target_id = seed_named_supplier(&conn, "統合先");
    seed_supplier_product(&conn, "MERGE-S1", source_id);
    seed_supplier_product(&conn, "MERGE-S2", source_id);
    seed_supplier_product(&conn, "MERGE-T1", target_id);
    seed_supplier_receiving(&conn, "merge-receiving", source_id);

    merge_partners(&mut conn, PartnerKind::Supplier, source_id, target_id).unwrap();
    let source_products: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE supplier_id=?1",
            [source_id],
            |row| row.get(0),
        )
        .unwrap();
    let target_products: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE supplier_id=?1",
            [target_id],
            |row| row.get(0),
        )
        .unwrap();
    let source_receivings: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM receiving_records WHERE supplier_id=?1",
            [source_id],
            |row| row.get(0),
        )
        .unwrap();
    let target_receivings: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM receiving_records WHERE supplier_id=?1",
            [target_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((source_products, target_products), (0, 3));
    assert_eq!((source_receivings, target_receivings), (0, 1));
    assert!(product_repo::find_supplier_by_id(&conn, source_id)
        .unwrap()
        .is_none());
}

#[test]
fn test_merge_suppliers_rejects_same_id_req107() {
    let (_dir, mut conn) = setup_test_db();
    let supplier_id = seed_named_supplier(&conn, "自己統合不可");
    assert!(matches!(
        merge_partners(&mut conn, PartnerKind::Supplier, supplier_id, supplier_id),
        Err(BizError::ValidationFailed(_))
    ));
    assert!(product_repo::find_supplier_by_id(&conn, supplier_id)
        .unwrap()
        .is_some());
}

#[test]
fn test_merge_suppliers_not_found_req107() {
    let (_dir, mut conn) = setup_test_db();
    let source_id = seed_named_supplier(&conn, "再実行元");
    let target_id = seed_named_supplier(&conn, "再実行先");
    assert!(matches!(
        merge_partners(&mut conn, PartnerKind::Supplier, 999_999, target_id),
        Err(BizError::NotFound(_))
    ));
    assert!(matches!(
        merge_partners(&mut conn, PartnerKind::Supplier, source_id, 999_999),
        Err(BizError::NotFound(_))
    ));
    merge_partners(&mut conn, PartnerKind::Supplier, source_id, target_id).unwrap();
    assert!(matches!(
        merge_partners(&mut conn, PartnerKind::Supplier, source_id, target_id),
        Err(BizError::NotFound(_))
    ));
}

#[test]
fn test_merge_suppliers_single_tx_rollback_on_failure_req107() {
    let (_dir, mut conn) = setup_test_db();
    let source_id = seed_named_supplier(&conn, "失敗統合元");
    let target_id = seed_named_supplier(&conn, "失敗統合先");
    seed_supplier_product(&conn, "ROLLBACK-S1", source_id);
    seed_supplier_receiving(&conn, "rollback-receiving", source_id);
    conn.execute_batch(
        "CREATE TRIGGER fail_supplier_merge_receiving
             BEFORE UPDATE OF supplier_id ON receiving_records
             BEGIN SELECT RAISE(ABORT, 'synthetic merge failure'); END;",
    )
    .unwrap();

    assert!(merge_partners(&mut conn, PartnerKind::Supplier, source_id, target_id).is_err());
    let source_products: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE supplier_id=?1",
            [source_id],
            |row| row.get(0),
        )
        .unwrap();
    let source_receivings: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM receiving_records WHERE supplier_id=?1",
            [source_id],
            |row| row.get(0),
        )
        .unwrap();
    let logs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type='partner_merge'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((source_products, source_receivings, logs), (1, 1, 0));
    assert!(product_repo::find_supplier_by_id(&conn, source_id)
        .unwrap()
        .is_some());

    let (_log_dir, mut log_conn) = setup_test_db();
    let log_source_id = seed_named_supplier(&log_conn, "ログ失敗統合元");
    let log_target_id = seed_named_supplier(&log_conn, "ログ失敗統合先");
    seed_supplier_product(&log_conn, "LOG-ROLLBACK-S1", log_source_id);
    seed_supplier_receiving(&log_conn, "log-rollback-receiving", log_source_id);
    log_conn
        .execute_batch(
            "CREATE TRIGGER fail_supplier_merge_log
                 BEFORE INSERT ON operation_logs
                 BEGIN SELECT RAISE(ABORT, 'synthetic operation log failure'); END;",
        )
        .unwrap();
    assert!(merge_partners(
        &mut log_conn,
        PartnerKind::Supplier,
        log_source_id,
        log_target_id
    )
    .is_err());
    let source_products: i64 = log_conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE supplier_id=?1",
            [log_source_id],
            |row| row.get(0),
        )
        .unwrap();
    let source_receivings: i64 = log_conn
        .query_row(
            "SELECT COUNT(*) FROM receiving_records WHERE supplier_id=?1",
            [log_source_id],
            |row| row.get(0),
        )
        .unwrap();
    let log_count: i64 = log_conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type='partner_merge'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((source_products, source_receivings, log_count), (1, 1, 0));
    assert!(product_repo::find_supplier_by_id(&log_conn, log_source_id)
        .unwrap()
        .is_some());
}

#[test]
fn test_merge_suppliers_writes_operation_log_req107() {
    let (_dir, mut conn) = setup_test_db();
    let source_id = seed_named_supplier(&conn, "監査統合元");
    let target_id = seed_named_supplier(&conn, "監査統合先");
    seed_supplier_product(&conn, "AUDIT-S1", source_id);
    seed_supplier_product(&conn, "AUDIT-S2", source_id);
    seed_supplier_receiving(&conn, "audit-receiving", source_id);
    merge_partners(&mut conn, PartnerKind::Supplier, source_id, target_id).unwrap();

    let (operation_type, detail): (String, String) = conn
        .query_row(
            "SELECT operation_type,detail_json FROM operation_logs ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(operation_type, "partner_merge");
    let mut detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
    assert_eq!(detail["source_id"], source_id);
    assert_eq!(detail["source_name"], "監査統合元");
    assert_eq!(detail["target_id"], target_id);
    assert_eq!(detail["target_name"], "監査統合先");
    // 並びは決まっていない
    let products = detail["moved"][0].as_array_mut().unwrap();
    products.sort_by_key(|code| code.to_string());
    assert_eq!(
        detail["moved"],
        serde_json::json!([["AUDIT-S1", "AUDIT-S2"], [1]])
    );
}

// ===== 共有の元JAN と店内コード（30 §4.2・§4.3・§4.8） =====

pub(crate) fn seed_jan_product(conn: &DbConnection, code: &str, jan: Option<&str>) {
    product_repo::insert_product(
        conn,
        &NewProduct {
            jan_code: jan.map(str::to_string),
            name: format!("商品{code}"),
            ..new_product(code)
        },
    )
    .unwrap();
}

pub(crate) fn jan(n: u64) -> String {
    synthetic_ean13(4_900_000_000_000 + n)
}

fn rejected_at(result: Result<impl std::fmt::Debug, BizError>) -> (String, String) {
    match result {
        Err(BizError::ValidationFailedAt { message, field }) => (message, field),
        other => panic!("ValidationFailedAt を期待しました: {other:?}"),
    }
}

// ===== 30 §4.2–4.3: 店内コードの発番・候補の確認・再送（D-188。Test Plan の allocation・replay） =====

pub(crate) fn count_rows(conn: &DbConnection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn operation_log_count(conn: &DbConnection) -> i64 {
    count_rows(conn, "SELECT COUNT(*) FROM operation_logs")
}

/// 期待する店内コード（検査数字は製品の計算と別に求める）
pub(crate) fn instore(department: u64, group: u64, branch: u64) -> String {
    synthetic_ean13(240_000_000_000 + department * 100_000_000 + group * 1_000 + branch)
}

pub(crate) fn stored(conn: &DbConnection, code: &str) -> product_repo::Product {
    product_repo::find_by_product_code(conn, code)
        .unwrap()
        .unwrap_or_else(|| panic!("商品 {code} がありません"))
        .product
}

/// 採番表と書込みの今の位置（次の仲間、仲間の数、予約の数、商品の数、再送表の数）
pub(crate) fn allocation_state(conn: &DbConnection) -> (i64, i64, i64, i64, i64) {
    (
        count_rows(conn, "SELECT next_group_no FROM instore_code_sequence"),
        count_rows(conn, "SELECT COUNT(*) FROM instore_code_groups"),
        count_rows(conn, "SELECT COUNT(*) FROM instore_code_reservations"),
        product_count(conn),
        count_rows(conn, "SELECT COUNT(*) FROM product_create_requests"),
    )
}

/// 同じ元JAN の品を別品として足す要求（`shown` は確認の画面が表示した不変キー）
fn color_request(jan_code: &str, shown: Option<Vec<String>>) -> ProductCreateRequest {
    ProductCreateRequest {
        jan_code: Some(jan_code.to_string()),
        name: "2 色目".to_string(),
        confirmed_candidate_keys: shown,
        ..default_create_request()
    }
}

fn group_keys(conn: &DbConnection, jan_code: &str) -> Vec<String> {
    product_repo::find_by_jan_code(conn, jan_code)
        .unwrap()
        .into_iter()
        .map(|product| product.product_code)
        .collect()
}

/// 今の候補を全部表示して確認した、という前提で色を足す
pub(crate) fn add_color(
    conn: &mut DbConnection,
    jan_code: &str,
    department_id: i64,
) -> Result<ProductCreateResult, BizError> {
    let shown = group_keys(conn, jan_code);
    create_product(
        conn,
        ProductCreateRequest {
            department_id,
            ..color_request(jan_code, Some(shown))
        },
    )
}

fn candidates_of(result: Result<ProductCreateResult, BizError>) -> Vec<(String, String)> {
    match result {
        Err(BizError::JanCandidates { candidates, .. }) => candidates
            .into_iter()
            .map(|candidate| (candidate.product_code, candidate.name))
            .collect(),
        other => panic!("JanCandidates を期待しました: {other:?}"),
    }
}

#[test]
#[serial]
fn test_allocation_req101_jan_less_products_take_store_wide_groups_across_departments() {
    // REQ-101 / 30 §4.3（Test Plan allocation）: 元JAN の無い品は 1 品 1 群で、店内コードを不変キーにする。
    // 仲間番号は店全体で 1 つの順なので、別の部門でも同じ（仲間、枝番）の組を予約しない
    let (_dir, mut conn) = setup_test_db();
    let first = create_product(&mut conn, default_create_request()).unwrap(); // 部門 2
    assert_eq!(first.product_code, "2402000010016");
    assert_eq!(first.instore_code.as_deref(), Some("2402000010016"));
    assert!(first.reassigned_product_codes.is_empty());
    let second = create_product(
        &mut conn,
        ProductCreateRequest {
            department_id: 3,
            ..default_create_request()
        },
    )
    .unwrap();
    assert_eq!(second.product_code, instore(3, 2, 1));
    assert_eq!(allocation_state(&conn), (3, 2, 2, 2, 2));
    let product = stored(&conn, &first.product_code);
    assert_eq!(product.instore_code, first.instore_code);
    assert_eq!(product.jan_code, None);
    assert_eq!(
        count_rows(
            &conn,
            "SELECT COUNT(*) FROM instore_code_reservations
                 WHERE group_no = 1 AND branch_no = 1
                   AND product_code = '2402000010016' AND instore_code = '2402000010016'"
        ),
        1
    );
}

#[test]
#[serial]
fn test_allocation_req101_branch_999_and_group_99999_are_last_and_next_stops_with_cause() {
    // REQ-101 / 30 §4.3（Test Plan allocation）: 枝 999・仲間 99999 は使え、その次は原因と対処の文で止まる。
    // 折返し・欠番の再使用はせず、止まったときは何も書かない
    let (_dir, mut conn) = setup_test_db();
    let j = jan(31);
    seed_jan_product(&conn, &j, Some(&j));
    add_color(&mut conn, &j, 2).unwrap();
    conn.execute(
        "UPDATE instore_code_groups SET next_branch_no = 999 WHERE group_no = 1",
        [],
    )
    .unwrap();
    let last = add_color(&mut conn, &j, 2).unwrap();
    assert_eq!(last.instore_code, Some(instore(2, 1, 999)));

    let before = allocation_state(&conn);
    match add_color(&mut conn, &j, 2) {
        Err(BizError::ValidationFailed(message)) => {
            assert!(
                message.contains("枝番（999 まで）を使い切った"),
                "{message}"
            );
            assert!(message.contains("登録済みの品なら"), "{message}");
            assert!(message.contains("開発の担当へ"), "{message}");
        }
        other => panic!("枝番の使い切りは ValidationFailed: {other:?}"),
    }
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(
        count_rows(
            &conn,
            "SELECT next_branch_no FROM instore_code_groups WHERE group_no = 1"
        ),
        1000
    );

    conn.execute("UPDATE instore_code_sequence SET next_group_no = 99999", [])
        .unwrap();
    let last_group = create_product(&mut conn, default_create_request()).unwrap();
    assert_eq!(last_group.product_code, instore(2, 99999, 1));
    let before = allocation_state(&conn);
    assert_eq!(before.0, 100_000);
    match create_product(&mut conn, default_create_request()) {
        Err(BizError::ValidationFailed(message)) => {
            assert!(
                message.contains("仲間番号（99999 まで）を使い切った"),
                "{message}"
            );
            assert!(message.contains("開発の担当へ"), "{message}");
        }
        other => panic!("仲間番号の使い切りは ValidationFailed: {other:?}"),
    }
    assert_eq!(allocation_state(&conn), before);
}

#[test]
#[serial]
fn test_allocation_req101_checks_whole_13_digits_both_ways() {
    // REQ-101 / 30 §4.3（Test Plan allocation）: 新しい発番は、既存の元JAN・不変キー・廃番の品の予約が
    // 持つ 13 桁を飛ばす。逆向き（後から来た元JAN が店内コード・予約・不変キーと同じ）は
    // 相手と欄を名指して止める。共有の元JAN と本人の番号は許す
    let (_dir, mut conn) = setup_test_db();
    let (as_jan, as_key, as_reservation) = (instore(2, 1, 1), instore(2, 1, 2), instore(2, 1, 3));
    seed_jan_product(&conn, "HOLDS-JAN", Some(&as_jan));
    seed_jan_product(&conn, &as_key, None);
    seed_jan_product(&conn, "OLD-KEY", None);
    conn.execute_batch(&format!(
            "UPDATE products SET is_discontinued = 1, instore_code = '{as_reservation}' WHERE product_code = 'OLD-KEY';
             INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (77, 2);
             INSERT INTO instore_code_reservations (group_no, branch_no, product_code, instore_code, created_at)
             VALUES (77, 1, 'OLD-KEY', '{as_reservation}', '2026-12-01T10:00:00');"
        ))
        .unwrap();

    let created = create_product(&mut conn, default_create_request()).unwrap();
    assert_eq!(created.product_code, instore(2, 1, 4));

    let rejected = |conn: &mut DbConnection, jan_code: &str| {
        let before = allocation_state(conn);
        let result = create_product(conn, color_request(jan_code, None));
        assert_eq!(allocation_state(conn), before, "{jan_code}: 何も書かない");
        rejected_at(result)
    };
    let (message, field) = rejected(&mut conn, &created.product_code);
    assert_eq!(field, "jan_code");
    // 元JAN の無い品は店内コードが不変キーなので、先に当たる商品コードの欄で名指す
    assert!(
        message.contains(&format!(
            "{}「テスト商品」 の商品コード",
            created.product_code
        )),
        "{message}"
    );
    let (message, _) = rejected(&mut conn, &as_reservation);
    assert!(
        message.contains("OLD-KEY「商品OLD-KEY」 の店内コード"),
        "{message}"
    );
    let (message, _) = rejected(&mut conn, &as_key);
    assert!(
        message.contains(&format!("{as_key}「商品{as_key}」 の商品コード")),
        "{message}"
    );

    // 対照: 共有の元JAN は確認して足せ、足した品は店内コードが本人の不変キー
    let shared = add_color(&mut conn, &as_jan, 2).unwrap();
    assert_eq!(
        shared.instore_code.as_deref(),
        Some(shared.product_code.as_str())
    );
    assert_eq!(
        shared.reassigned_product_codes,
        vec!["HOLDS-JAN".to_string()]
    );
}

#[test]
#[serial]
fn test_allocation_req102_department_change_keeps_number_and_next_color_joins_same_group() {
    // REQ-102 / 30 §4.3（Test Plan allocation）: 部門を変えても発行済みの番号を振り直さない。
    // 次の色は同じ仲間の次の枝番で、部門の桁は足す品の発番時の部門
    let (_dir, mut conn) = setup_test_db();
    let j = jan(32);
    seed_jan_product(&conn, &j, Some(&j)); // 部門 1
    let second = add_color(&mut conn, &j, 2).unwrap();
    assert_eq!(stored(&conn, &j).instore_code, Some(instore(1, 1, 1)));
    assert_eq!(second.instore_code, Some(instore(2, 1, 2)));
    update_product(
        &mut conn,
        &j,
        &ProductUpdateRequest {
            department_id: Some(5),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(stored(&conn, &j).instore_code, Some(instore(1, 1, 1)));
    let third = add_color(&mut conn, &j, 5).unwrap();
    assert_eq!(third.instore_code, Some(instore(5, 1, 3)));
    assert!(third.reassigned_product_codes.is_empty());
}

#[test]
#[serial]
fn test_replay_req101_same_key_and_content_returns_saved_result_without_second_write() {
    // REQ-101 / 30 §4.2 手順 2・8（Test Plan replay）: 応答を失った後に同じ入力・同じ鍵を送り直すと同じ結果で、
    // 商品・初期在庫の movement・予約は各 1 件。同じ鍵で別の内容は拒み、次の登録は新しい鍵で別の品になる
    let (_dir, mut conn) = setup_test_db();
    let request = || ProductCreateRequest {
        initial_stock: 7,
        idempotency_key: "create-key-1".to_string(),
        ..default_create_request()
    };
    let first = create_product(&mut conn, request()).unwrap();
    let state = allocation_state(&conn);
    let logs = operation_log_count(&conn);
    let replayed = create_product(&mut conn, request()).unwrap();
    assert_eq!(replayed, first);
    assert_eq!(allocation_state(&conn), state);
    assert_eq!(state, (2, 1, 1, 1, 1));
    assert_eq!(operation_log_count(&conn), logs);
    assert_eq!(
        count_rows(&conn, "SELECT COUNT(*) FROM inventory_movements"),
        1
    );
    assert_eq!(stored(&conn, &first.product_code).stock_quantity, 7);

    let changed = create_product(
        &mut conn,
        ProductCreateRequest {
            name: "別の品".to_string(),
            ..request()
        },
    );
    assert!(
        matches!(changed, Err(BizError::IdempotencyConflict(_))),
        "{changed:?}"
    );
    assert_eq!(allocation_state(&conn), state);

    let next = create_product(
        &mut conn,
        ProductCreateRequest {
            idempotency_key: "create-key-2".to_string(),
            ..request()
        },
    )
    .unwrap();
    assert_ne!(next.product_code, first.product_code);
    assert_eq!(allocation_state(&conn), (3, 2, 2, 2, 2));
}

#[test]
#[serial]
fn test_replay_req101_shown_candidates_are_checked_under_write_lock_before_group_add() {
    // REQ-101 / 30 §4.2 手順 3、40 §5.3（Test Plan replay）: 同じ元JAN の既存品は不変キーと品名で返り、
    // 表示したキーの集合が保存の直前の候補と違えば、何も書かずに新しい集合で確認し直す。
    // 一致したら、未割当の既存品にも同じ TX で番号を振り、キーと元JAN は変えない
    let (_dir, mut conn) = setup_test_db();
    let j = jan(33);
    seed_jan_product(&conn, &j, Some(&j));

    let before = allocation_state(&conn);
    assert_eq!(
        candidates_of(create_product(&mut conn, color_request(&j, None))),
        vec![(j.clone(), format!("商品{j}"))]
    );
    assert_eq!(allocation_state(&conn), before);

    let added = create_product(&mut conn, color_request(&j, Some(vec![j.clone()]))).unwrap();
    assert_eq!(added.instore_code, Some(instore(2, 1, 2)));
    assert_eq!(added.product_code, instore(2, 1, 2));
    assert_eq!(added.reassigned_product_codes, vec![j.clone()]);
    assert_eq!(added.warnings.len(), 1);
    let first = stored(&conn, &j);
    assert_eq!(first.instore_code, Some(instore(1, 1, 1)));
    assert_eq!(first.jan_code.as_deref(), Some(j.as_str()));
    assert_eq!(stored(&conn, &added.product_code).jan_code, first.jan_code);

    // 確認の後に別の端末相当の変更で候補が増えた: 古い集合では書かず、今の 3 品を返す
    seed_jan_product(&conn, "LATE", Some(&j));
    let before = allocation_state(&conn);
    let stale = create_product(
        &mut conn,
        color_request(&j, Some(vec![j.clone(), added.product_code.clone()])),
    );
    let mut expected = vec![
        (j.clone(), format!("商品{j}")),
        (added.product_code.clone(), "2 色目".to_string()),
        ("LATE".to_string(), "商品LATE".to_string()),
    ];
    expected.sort();
    assert_eq!(candidates_of(stale), expected);
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(stored(&conn, "LATE").instore_code, None);

    // 候補が無くなった後の古い確認も書かない（空の集合で確認し直す）
    let lone = jan(34);
    assert!(candidates_of(create_product(
        &mut conn,
        color_request(&lone, Some(vec!["GONE".to_string()]))
    ))
    .is_empty());
    assert_eq!(allocation_state(&conn), before);
}

#[test]
#[serial]
fn test_create_product_req101_group_add_rolls_back_on_late_failure() {
    // REQ-101 / 30 §4.2 エラーハンドリング（旧 Matrix B8 の失敗側の保証を引き継ぐ）:
    // INSERT の後の失敗で、既存品に付けた番号・予約・採番位置・再送表・ログも全て戻る
    let (_dir, mut conn) = setup_test_db();
    let j = jan(19);
    seed_jan_product(&conn, &j, Some(&j));
    let (state, logs) = (allocation_state(&conn), operation_log_count(&conn));
    {
        let _guard = failpoint::arm(&failpoint::CREATE_PRODUCT_AFTER_INSERT);
        assert!(create_product(&mut conn, color_request(&j, Some(vec![j.clone()]))).is_err());
    }
    let first = stored(&conn, &j);
    assert_eq!(first.instore_code, None);
    assert_eq!(allocation_state(&conn), state);
    assert_eq!(operation_log_count(&conn), logs);
    // 戻った後の再試行は同じ番号から始まる（失敗が番号を消費しない）
    let retried = create_product(&mut conn, color_request(&j, Some(vec![j.clone()]))).unwrap();
    assert_eq!(retried.instore_code, Some(instore(2, 1, 2)));
}

#[test]
#[serial]
fn test_create_product_req101_reregister_uses_reserved_pair_without_new_number() {
    // REQ-101 / 30 §4.2 手順 3、71 §71.7 手順 6a（Test Plan restore_missing の登録の側）: 復元後の再登録は、
    // 指定のキーの商品が欠落したままで、予約の発行先と番号が指定の組に一致するときだけ保存する。
    // 新しい番号を振らず、採番位置も進めない
    let (_dir, mut conn) = setup_test_db();
    let lost = create_product(&mut conn, default_create_request()).unwrap();
    let code = lost.product_code.clone();
    conn.execute("DELETE FROM products WHERE product_code = ?1", [&code])
        .unwrap();
    let reregister = |product_code: &str, instore_code: &str| ProductCreateRequest {
        name: "登録し直す品".to_string(),
        reregister: Some(ProductReregisterTarget {
            product_code: product_code.to_string(),
            instore_code: instore_code.to_string(),
        }),
        ..default_create_request()
    };

    // 予約の無い番号・発行先の違う組は、理由と対処の文で拒む（何も書かない）
    let before = allocation_state(&conn);
    for (product_code, number) in [(code.as_str(), instore(2, 9, 1)), ("OTHER", code.clone())] {
        match create_product(&mut conn, reregister(product_code, &number)) {
            Err(BizError::ValidationFailed(message)) => {
                assert_eq!(message, MSG_REREGISTER_NO_RESERVATION)
            }
            other => panic!("予約の無い再登録は拒む: {other:?}"),
        }
    }
    assert_eq!(allocation_state(&conn), before);

    let restored = create_product(&mut conn, reregister(&code, &code)).unwrap();
    assert_eq!(restored.product_code, code);
    assert_eq!(restored.instore_code.as_deref(), Some(code.as_str()));
    let after = allocation_state(&conn);
    assert_eq!(
        (after.0, after.1, after.2, after.3),
        (before.0, before.1, before.2, before.3 + 1),
        "採番位置と予約は進まず、商品だけ 1 件増える"
    );
    assert_eq!(stored(&conn, &code).name, "登録し直す品");

    // 商品がもうあるキーは、書込みの前に拒む
    let again = create_product(&mut conn, reregister(&code, &code));
    assert!(
        matches!(again, Err(BizError::ValidationFailed(ref message)) if message.contains("既に登録されています")),
        "{again:?}"
    );
}

#[test]
#[serial]
fn test_allocation_req101_reregister_checks_jan_like_normal_registration() {
    // REQ-101 / 30 §4.2 手順 3・§4.3: 復元後の再登録も、入力した元JAN を通常の登録と同じ照合に通す。
    // ほかの品の店内コード（＝その品の不変キー）と同じ番号の元JAN は、相手と欄を名指し、登録全体を戻して永続変更を残さない
    let (_dir, mut conn) = setup_test_db();
    let lost = create_product(&mut conn, default_create_request())
        .unwrap()
        .product_code;
    let other = create_product(&mut conn, default_create_request())
        .unwrap()
        .product_code;
    conn.execute("DELETE FROM products WHERE product_code = ?1", [&lost])
        .unwrap();
    let reregister = |jan_code: Option<String>| ProductCreateRequest {
        jan_code,
        reregister: Some(ProductReregisterTarget {
            product_code: lost.clone(),
            instore_code: lost.clone(),
        }),
        ..default_create_request()
    };
    let before = allocation_state(&conn);
    let (message, field) = rejected_at(create_product(&mut conn, reregister(Some(other.clone()))));
    assert_eq!(field, "jan_code");
    assert!(
        message.contains(&format!("{other}「テスト商品」 の商品コード")),
        "{message}"
    );
    assert_eq!(allocation_state(&conn), before, "何も書かない");

    // 対照: ほかと重ならない元JAN なら、予約の組のまま登録し直せる
    let created = create_product(&mut conn, reregister(Some(jan(71)))).unwrap();
    assert_eq!(
        (created.product_code, created.instore_code),
        (lost.clone(), Some(lost.clone()))
    );
}
