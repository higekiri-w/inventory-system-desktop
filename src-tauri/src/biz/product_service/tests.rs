use super::*;
use crate::biz::register_items;
use crate::db::test_support::{new_product, setup_test_db};
use crate::io::register_item::{ItemValues, RegisterItem};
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

/// 番号からキーを引く（番号の商品が無ければ、渡された文字をそのままキーにする）
fn key_of(conn: &DbConnection, number: &str) -> String {
    match batch::lookup_product_number(conn, number)
        .unwrap()
        .as_slice()
    {
        [found] => found.product.product_code.clone(),
        _ => number.to_string(),
    }
}

fn update_product(
    conn: &mut DbConnection,
    number: &str,
    req: &ProductUpdateRequest,
) -> Result<ProductUpdateResult, BizError> {
    let key = key_of(conn, number);
    super::update_product(conn, &key, req)
}

fn set_discontinued(
    conn: &mut DbConnection,
    number: &str,
    discontinued: bool,
) -> Result<(), BizError> {
    let key = key_of(conn, number);
    super::set_discontinued(conn, &key, discontinued)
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
    assert_eq!(allocation_state(&db), (3, 2, 1));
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
    assert_eq!(result.instore_code, None);
    assert_eq!(key_of(&conn, "2000000000015"), result.product_code);
}

#[test]
#[serial]
fn test_create_product_req101_custom_code() {
    // REQ-101: JAN 無しは店内コードを 1 つ付ける（30 §4.2 手順 3、D-214）
    let (_dir, mut conn) = setup_test_db();
    let req = default_create_request(); // jan_code=None, department=ヘア雑貨

    let result = create_product(&mut conn, req).unwrap();
    assert_eq!(result.instore_code, Some(instore(2, 1)));
}

#[test]
#[serial]
fn test_create_product_req101_register_numbers_never_stop_registration() {
    // REQ-101 / 30 §4.3（BIZ-01-D6）: レジを一度も読んでいなくても、レジに同じ番号が在っても、登録は止まらない
    let (_dir, mut conn) = setup_test_db();
    let before = create_product(&mut conn, default_create_request()).unwrap();
    assert_eq!(before.instore_code, Some(instore(2, 1)));

    read_register(
        &mut conn,
        vec![register_item("V2", None, Some(&instore(2, 2)))],
    );
    let after = create_product(&mut conn, default_create_request()).unwrap();
    assert_eq!(after.instore_code, Some(instore(2, 3)));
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
        assert_eq!(key_of(&conn, jan_code), result.product_code);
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
    // 同じ元JAN の既存品を、キーと品名の候補で返す（確認の前は何も書かない。30 §4.2 手順 3、40 §5.3）
    match result {
        Err(BizError::JanCandidates { candidates, .. }) => assert_eq!(
            candidates,
            vec![JanCandidate {
                product_code: key_of(&conn, "2000000000039"),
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

    // 次の番号・再送表も巻き戻る（TX 内で進めたが rollback）
    assert_eq!(allocation_state(&conn), (1, 0, 0));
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
            "SELECT COUNT(*) FROM price_history JOIN products USING (product_code) WHERE jan_code = '2000000000046'",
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
            "SELECT COUNT(*) FROM price_history JOIN products USING (product_code) WHERE jan_code = '2000000000053'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1, "price_history が記録されるべき");
}

#[test]
#[serial]
fn test_update_product_req102_not_found() {
    // REQ-102: 商品更新 — 存在しない商品はNotFound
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
    assert_eq!(
        detail_keys(&detail),
        ["department_id", "name", "product_code", "tax_rate"]
    );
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
    assert_eq!(
        detail_keys(&detail),
        ["maker_code", "product_code", "supplier_id"]
    );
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
    assert_eq!(
        detail_keys(&detail),
        ["maker_code", "product_code", "supplier_id"]
    );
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
    // REQ-102 / BIZ-01-D7: 値を持っても同じ field は書かず、変更が無ければ商品のキーだけ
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
    assert_eq!(detail_keys(&detail), ["cost_price_centi", "product_code"]);
    assert_eq!(
        detail["cost_price_centi"],
        serde_json::json!({"old": 300, "new": 320})
    );

    // (ii) 全 field を更新前と同じ値で送る → キーだけ（clear 可能 field は Some(None)）
    let key = key_of(&conn, "2000000000091");
    let req_ii = ProductUpdateRequest {
        name: Some("テスト商品".to_string()),
        jan_code: Some(Some("2000000000091".to_string())),
        confirmed_candidate_keys: None,
        department_id: Some(3),
        supplier_id: Some(None),
        selling_price: Some(500),
        cost_price_centi: Some(320),
        tax_rate: Some(ProductTaxRate::Rate10),
        maker_code: Some(None),
        stock_unit: Some(ProductStockUnit::Pcs),
    };
    update_product(&mut conn, "2000000000091", &req_ii).unwrap();
    assert_eq!(
        latest_update_detail(&conn),
        Some(serde_json::json!({ "product_code": key }))
    );

    // (ii-b) 同じ単位と新しい商品名 → 商品名は更新し、key は name だけ（BIZ-01-D8 の同じ単位）
    let req_ii_b = ProductUpdateRequest {
        name: Some("同じ単位で改名".to_string()),
        stock_unit: Some(ProductStockUnit::Pcs),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &req_ii_b).unwrap();
    let found = product_repo::find_by_product_code(&conn, &key)
        .unwrap()
        .unwrap();
    assert_eq!(found.product.name, "同じ単位で改名");
    assert_eq!(found.product.stock_unit, ProductStockUnit::Pcs);
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["name", "product_code"]);

    // (iii) 売価だけ → selling_price だけ（cost_price_centi を書かない）
    let req_iii = ProductUpdateRequest {
        selling_price: Some(999),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &req_iii).unwrap();
    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(detail_keys(&detail), ["product_code", "selling_price"]);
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
    let found = product_repo::find_by_product_code(&conn, &key_of(&conn, "2000000000091"))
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
    let found = product_repo::find_by_product_code(&conn, &key_of(&conn, "2000000000091"))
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
    let key = key_of(&conn, "2000000009018");
    let received = crate::biz::inventory_service::create_receiving(
        &mut conn,
        serde_json::from_value(serde_json::json!({
            "idempotency_key": "unit-relabel-receiving",
            "supplier_id": null,
            "receiving_date": "2026-10-01",
            "note": null,
            "items": [{"product_code": key, "quantity": 12, "cost_price_centi": 300}],
            "count_answers": [],
        }))
        .unwrap(),
    )
    .unwrap();
    product_repo::update_product(
        &conn,
        &key,
        &ProductUpdates {
            ..Default::default()
        },
    )
    .unwrap();
    let snapshot = |conn: &DbConnection| {
        let product = product_repo::find_by_product_code(conn, &key)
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
                "SELECT COUNT(*) FROM price_history WHERE product_code = ?1",
                [&key],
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

    let found = product_repo::find_by_product_code(&conn, &key)
        .unwrap()
        .unwrap();
    assert_eq!(found.product.stock_unit, ProductStockUnit::Ball);
    assert_eq!(snapshot(&conn), before, "数・明細・価格は変わらない");
    assert_eq!(
        latest_update_detail(&conn),
        Some(serde_json::json!({
            "product_code": key, "stock_unit": {"old": "pcs", "new": "ball"},
        }))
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
        let before = product_repo::find_by_product_code(&conn, &key_of(&conn, code))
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
        let after = product_repo::find_by_product_code(&conn, &key_of(&conn, code))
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
    let found = product_repo::find_by_product_code(&conn, &key_of(&conn, "2000000009018"))
        .unwrap()
        .unwrap();
    assert_eq!(found.product.stock_unit, ProductStockUnit::Pcs);
    assert_eq!(product_update_log_count(&conn), logs_before + 1);
    assert_eq!(
        detail_keys(&latest_update_detail(&conn).unwrap()),
        ["product_code"]
    );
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
    // REQ-102 / PRODUCT-PATCH-D1: clear 可能 3 field は omitted=no update、null=clear、value=set。
    let read = |json: &str| {
        let req: ProductUpdateRequest = serde_json::from_str(json).unwrap();
        (req.supplier_id, req.maker_code, req.jan_code)
    };
    assert_eq!(read("{}"), (None, None, None));
    assert_eq!(
        read(r#"{"supplier_id":null,"maker_code":null,"jan_code":null}"#),
        (Some(None), Some(None), Some(None))
    );
    assert_eq!(
        read(r#"{"supplier_id":3,"maker_code":"A-1","jan_code":"01234565"}"#),
        (
            Some(Some(3)),
            Some(Some("A-1".to_string())),
            Some(Some("01234565".to_string()))
        )
    );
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
    let found = product_repo::find_by_product_code(&conn, &key_of(&conn, "2000000000107"))
        .unwrap()
        .unwrap();
    assert_eq!(found.product.selling_price, 500, "selling_price が元のまま");
}

// ===== FUNC-4.5: set_discontinued テスト =====

/// 廃番かと、廃番の操作ログの文（古い順）
fn discontinued_state(conn: &DbConnection, number: &str) -> (bool, Vec<String>) {
    let product = product_repo::find_by_product_code(conn, &key_of(conn, number))
        .unwrap()
        .unwrap()
        .product;
    let mut logs = conn
        .prepare("SELECT summary FROM operation_logs WHERE operation_type = 'product_discontinue' ORDER BY id")
        .unwrap();
    let logs = logs.query_map([], |row| row.get(0)).unwrap();
    (product.is_discontinued, logs.map(Result::unwrap).collect())
}

#[test]
#[serial]
fn test_set_discontinued_req102_writes_the_given_value() {
    // REQ-102: 廃番にして、やめる
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000114".to_string());
    let name = req.name.clone();
    create_product(&mut conn, req).unwrap();
    let stopped = format!("商品を廃番しました: {name}");

    set_discontinued(&mut conn, "2000000000114", true).unwrap();
    let state = discontinued_state(&conn, "2000000000114");
    assert_eq!(state, (true, vec![stopped.clone()]));

    set_discontinued(&mut conn, "2000000000114", false).unwrap();
    let state = discontinued_state(&conn, "2000000000114");
    let resumed = format!("商品を復帰しました: {name}");
    assert_eq!(state, (false, vec![stopped, resumed]));
}

#[test]
#[serial]
fn test_set_discontinued_req102_same_value_writes_nothing() {
    // REQ-102: 同じ要求が 2 度届いても、元へ戻らず、操作ログも増えない
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000121".to_string());
    create_product(&mut conn, req).unwrap();

    set_discontinued(&mut conn, "2000000000121", false).unwrap();
    let state = discontinued_state(&conn, "2000000000121");
    assert_eq!(state, (false, vec![]));

    set_discontinued(&mut conn, "2000000000121", true).unwrap();
    let once = discontinued_state(&conn, "2000000000121");
    set_discontinued(&mut conn, "2000000000121", true).unwrap();
    assert_eq!((once.0, once.1.len()), (true, 1));
    assert_eq!(discontinued_state(&conn, "2000000000121"), once);
}

#[test]
#[serial]
fn test_set_discontinued_req102_not_found() {
    // REQ-102: 廃番にする — 存在しない商品はNotFound
    let (_dir, mut conn) = setup_test_db();
    let result = set_discontinued(&mut conn, "NONEXISTENT", true);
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
        sort_key: product_repo::SortKey::Name,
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

/// 種類・見出し・中身・保存後の行（名と、問屋か境）・書込み
type PartnerWrite = (
    &'static str,
    &'static str,
    serde_json::Value,
    serde_json::Value,
    fn(&DbConnection) -> Result<(), BizError>,
);

/// `partner_db` への書込み。取引先の画面がふだん送る形を全部入れる
fn partner_writes() -> [PartnerWrite; 9] {
    use serde_json::json;
    [
        (
            "supplier_create",
            "取引先を追加しました: 乙",
            json!({ "supplier_id": 3 }),
            json!(["乙", 1]),
            |c| create_supplier(c, " 乙 ".into(), Some(1)).map(drop),
        ),
        (
            "supplier_create",
            "取引先を追加しました: 乙",
            json!({ "supplier_id": 3 }),
            json!(["乙", null]),
            |c| create_supplier(c, "乙".into(), None).map(drop),
        ),
        (
            "wholesaler_create",
            "問屋を追加しました: 東",
            json!({ "wholesaler_id": 3 }),
            json!(["東", "12-31"]),
            |c| create_wholesaler(c, " 東 ", Some("12-31")).map(drop),
        ),
        (
            "wholesaler_update",
            "問屋を変更しました: 北店",
            json!({ "wholesaler_id": 1, "old_name": "北", "new_name": "北店", "old_year_end_cutoff": "12-20", "new_year_end_cutoff": "12-20" }),
            json!(["北店", "12-20"]),
            |c| update_wholesaler(c, 1, "北店", Some("12-20")).map(drop),
        ),
        (
            "wholesaler_update",
            "問屋を変更しました: 北",
            json!({ "wholesaler_id": 1, "old_name": "北", "new_name": "北", "old_year_end_cutoff": "12-20", "new_year_end_cutoff": "12-31" }),
            json!(["北", "12-31"]),
            |c| update_wholesaler(c, 1, "北", Some("12-31")).map(drop),
        ),
        (
            "wholesaler_update",
            "問屋を変更しました: 北",
            json!({ "wholesaler_id": 1, "old_name": "北", "new_name": "北", "old_year_end_cutoff": "12-20", "new_year_end_cutoff": null }),
            json!(["北", null]),
            |c| update_wholesaler(c, 1, "北", None).map(drop),
        ),
        (
            "supplier_wholesaler_update",
            "取引先の問屋を変更しました: 甲",
            json!({ "supplier_id": 1, "old_wholesaler_id": 1, "new_wholesaler_id": 2 }),
            json!(["甲", 2]),
            |c| set_supplier_default_wholesaler(c, 1, Some(2)),
        ),
        (
            "supplier_wholesaler_update",
            "取引先の問屋を変更しました: 甲",
            json!({ "supplier_id": 1, "old_wholesaler_id": 1, "new_wholesaler_id": null }),
            json!(["甲", null]),
            |c| set_supplier_default_wholesaler(c, 1, None),
        ),
        (
            "supplier_wholesaler_update",
            "取引先の問屋を変更しました: 丙",
            json!({ "supplier_id": 2, "old_wholesaler_id": null, "new_wholesaler_id": 1 }),
            json!(["丙", 1]),
            |c| set_supplier_default_wholesaler(c, 2, Some(1)),
        ),
    ]
}

/// 問屋「北」（1、12-20）・「南」（2）と、北に結んだメーカー「甲」（1）・問屋の無い「丙」（2）が在る DB
fn partner_db() -> (tempfile::TempDir, DbConnection) {
    let (dir, conn) = setup_test_db();
    conn.execute_batch(
        "INSERT INTO wholesalers (name, year_end_cutoff, created_at) VALUES
           ('北', '12-20', '2026-12-01T09:00:00'), ('南', NULL, '2026-12-01T09:00:00');
         INSERT INTO suppliers (name, created_at, default_wholesaler_id) VALUES
           ('甲', '2026-12-01T09:00:00', 1), ('丙', '2026-12-01T09:00:00', NULL);
         DELETE FROM operation_logs;",
    )
    .unwrap();
    (dir, conn)
}

fn partner_state(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
    ["suppliers", "wholesalers", "operation_logs"]
        .iter()
        .flat_map(|t| {
            crate::db::test_support::dump(conn, &format!("SELECT * FROM {t} ORDER BY id"))
        })
        .collect()
}

#[test]
fn test_partner_write_logs_once_with_before_and_after_req106_req107_req108() {
    // REQ-106・107・108・901 / 30 §4.7.8（SPEC-SUP-D9）・71 §71.12: 1 回の書込みに記録が 1 行。「最後の記録」が進む
    for (kind, summary, detail, saved, write) in partner_writes() {
        let (_dir, conn) = partner_db();
        assert_eq!(crate::mnt::backup::last_operation_at(&conn).unwrap(), None);
        write(&conn).unwrap();
        let logs: Vec<(String, String, String)> = conn
            .prepare("SELECT operation_type, summary, detail_json FROM operation_logs")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(logs.len(), 1, "{summary}");
        assert_eq!((logs[0].0.as_str(), logs[0].1.as_str()), (kind, summary));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&logs[0].2).unwrap(),
            detail
        );
        let (table, id, column) = if kind.starts_with("supplier") {
            ("suppliers", &detail["supplier_id"], "default_wholesaler_id")
        } else {
            ("wholesalers", &detail["wholesaler_id"], "year_end_cutoff")
        };
        let row: String = conn
            .query_row(
                &format!("SELECT json_array(name, {column}) FROM {table} WHERE id = {id}"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(row, saved.to_string(), "{summary}");
        assert!(crate::mnt::backup::last_operation_at(&conn)
            .unwrap()
            .is_some());
    }
}

#[test]
fn test_partner_write_without_change_logs_nothing_req106_req107_req108() {
    // REQ-106・107・108 / 30 §4.7.8: 値が変わらないときと断ったときは、何も書かない
    let (_dir, conn) = partner_db();
    let before = partner_state(&conn);
    assert_eq!(
        create_supplier(&conn, " 甲 ".into(), Some(2)).unwrap().id,
        1
    );
    update_wholesaler(&conn, 1, " 北 ", Some(" 12-20 ")).unwrap();
    set_supplier_default_wholesaler(&conn, 1, Some(1)).unwrap();
    assert!(create_wholesaler(&conn, "北", None).is_err());
    assert!(update_wholesaler(&conn, 2, "北", None).is_err());
    assert!(update_wholesaler(&conn, 9, "西", None).is_err());
    assert!(create_supplier(&conn, "乙".into(), Some(9)).is_err());
    assert!(set_supplier_default_wholesaler(&conn, 1, Some(9)).is_err());
    assert!(set_supplier_default_wholesaler(&conn, 9, None).is_err());
    assert_eq!(partner_state(&conn), before);
}

#[test]
fn test_partner_write_rolls_back_when_the_log_fails_req106_req107_req108() {
    // REQ-106・107・108 / 30 §4.7.8: 記録を書けなければ、変更も戻す
    for (_, summary, _, _, write) in partner_writes() {
        let (_dir, conn) = partner_db();
        let before = partner_state(&conn);
        conn.execute_batch(
            "CREATE TRIGGER fail_log BEFORE INSERT ON operation_logs
             BEGIN SELECT RAISE(ABORT, 'fail'); END;",
        )
        .unwrap();
        assert!(
            matches!(write(&conn), Err(BizError::DatabaseError(_))),
            "{summary}"
        );
        assert_eq!(partner_state(&conn), before, "{summary}");
    }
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
    // 画面のボタンと同じ「統合」の名で案内する
    assert!(matches!(
        rename_supplier(&mut conn, source_id, "既存取引先".to_string()),
        Err(BizError::ValidationFailed(text)) if text.contains("「統合」を使ってください")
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

// ===== 30 §4.2–4.3: 店内コードの発番・候補の確認・再送（D-214。Test Plan の T1〜T5・replay） =====

pub(crate) fn count_rows(conn: &DbConnection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn operation_log_count(conn: &DbConnection) -> i64 {
    count_rows(conn, "SELECT COUNT(*) FROM operation_logs")
}

/// 期待する店内コード（検査数字は製品の計算と別に求める）
pub(crate) fn instore(department: u64, serial: u64) -> String {
    synthetic_ean13(240_000_000_000 + department * 100_000_000 + serial)
}

pub(crate) fn stored(conn: &DbConnection, code: &str) -> product_repo::Product {
    product_repo::find_by_product_code(conn, code)
        .unwrap()
        .unwrap_or_else(|| panic!("商品 {code} がありません"))
        .product
}

/// レジの、まだ印の無い品
pub(crate) fn register_item(
    external_id: &str,
    jan: Option<&str>,
    sku: Option<&str>,
) -> RegisterItem {
    RegisterItem {
        external_id: external_id.to_string(),
        mark: None,
        values: Some(ItemValues {
            name: format!("レジの品 {external_id}"),
            price_yen: Some(500),
            tax_rate: Some("10".to_string()),
            jan: jan.map(str::to_string),
            sku: sku.map(str::to_string),
            meter: false,
            shared: false,
        }),
    }
}

/// レジの商品を、製品の読取りで保存する
pub(crate) fn read_register(conn: &mut DbConnection, items: Vec<RegisterItem>) {
    let started = register_items::last_read(conn).unwrap();
    register_items::read(conn, items, "1", started.as_deref()).unwrap();
}

/// 番号と書込みの今の位置（次の通し番号、商品の数、再送表の数）
pub(crate) fn allocation_state(conn: &DbConnection) -> (i64, i64, i64) {
    (
        count_rows(conn, "SELECT next_no FROM instore_code_sequence"),
        product_count(conn),
        count_rows(conn, "SELECT COUNT(*) FROM product_create_requests"),
    )
}

/// 同じ元JAN の品を別品として足す要求（`shown` は確認の画面が表示したキー）
fn color_request(jan_code: &str, shown: Option<Vec<String>>) -> ProductCreateRequest {
    ProductCreateRequest {
        jan_code: Some(jan_code.to_string()),
        name: "2 色目".to_string(),
        confirmed_candidate_keys: shown,
        ..default_create_request()
    }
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
fn test_replay_req101_same_key_and_content_returns_saved_result_without_second_write() {
    // REQ-101 / 30 §4.2 手順 2・8（Test Plan replay）: 応答を失った後に同じ入力・同じ鍵を送り直すと同じ結果で、
    // 商品・初期在庫の movement・番号は各 1 件。同じ鍵で別の内容は拒み、次の登録は新しい鍵で別の品になる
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
    assert_eq!(state, (2, 1, 1));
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
    assert_eq!(allocation_state(&conn), (3, 2, 2));
}

#[test]
#[serial]
fn test_replay_req101_shown_candidates_are_checked_under_write_lock_before_add() {
    // REQ-101 / 30 §4.2 手順 3、40 §5.3（Test Plan replay）: 同じ元JAN の既存品はキーと品名で返り、
    // 表示したキーの集合が保存の直前の候補と違えば、何も書かずに新しい集合で確認し直す
    let (_dir, mut conn) = setup_test_db();
    let j = jan(33);
    seed_jan_product(&conn, "FIRST", Some(&j));

    let before = allocation_state(&conn);
    assert_eq!(
        candidates_of(create_product(&mut conn, color_request(&j, None))),
        vec![("FIRST".to_string(), "商品FIRST".to_string())]
    );
    assert_eq!(allocation_state(&conn), before);
    let shown = vec!["FIRST".to_string()];
    let added = create_product(&mut conn, color_request(&j, Some(shown.clone()))).unwrap();

    // 確認の後に別の端末相当の変更で候補が増えた: 古い集合では書かず、今の 2 品を品名の順で返す
    let before = allocation_state(&conn);
    let stale = create_product(&mut conn, color_request(&j, Some(shown)));
    assert_eq!(
        candidates_of(stale),
        vec![
            (added.product_code, "2 色目".to_string()),
            ("FIRST".to_string(), "商品FIRST".to_string()),
        ]
    );
    // 候補が無くなった後の古い確認も書かない（空の集合で確認し直す）
    assert!(candidates_of(create_product(
        &mut conn,
        color_request(&jan(34), Some(vec!["GONE".to_string()]))
    ))
    .is_empty());
    assert_eq!(allocation_state(&conn), before);
}

fn create(
    conn: &mut DbConnection,
    name: &str,
    jan_code: Option<&str>,
    shown: Option<Vec<String>>,
) -> Result<ProductCreateResult, BizError> {
    create_product(
        conn,
        ProductCreateRequest {
            name: name.to_string(),
            jan_code: jan_code.map(str::to_string),
            initial_stock: 2,
            confirmed_candidate_keys: shown,
            ..default_create_request()
        },
    )
}

fn set_jan(
    conn: &mut DbConnection,
    key: &str,
    jan_code: Option<&str>,
    shown: Option<Vec<String>>,
) -> Result<ProductUpdateResult, BizError> {
    update_product(
        conn,
        key,
        &ProductUpdateRequest {
            jan_code: Some(jan_code.map(str::to_string)),
            confirmed_candidate_keys: shown,
            ..Default::default()
        },
    )
}

#[test]
fn test_product_key_req101_corrected_jan_returns_each_history_to_its_product() {
    // REQ-101・102 / TD-1356: 赤に青の JAN を付けて登録し、直した後に、青を本来の JAN で登録する
    let (_dir, mut conn) = setup_test_db();
    let (red_jan, blue_jan) = (jan(1), jan(2));
    let red = create(&mut conn, "赤", Some(&blue_jan), None).unwrap();
    let movements = |conn: &DbConnection| {
        crate::db::test_support::dump(
            conn,
            "SELECT id, product_code FROM inventory_movements ORDER BY id",
        )
    };
    let red_movements = movements(&conn);
    set_jan(&mut conn, &red.product_code, Some(&red_jan), None).unwrap();
    let blue = create(&mut conn, "青", Some(&blue_jan), None).unwrap();
    // 訂正の前の記録は、同じ ID のまま赤を指す
    assert_eq!(red_movements.len(), 1);
    assert_eq!(movements(&conn)[..1], red_movements[..]);

    for (saved, name, number) in [(&red, "赤", &red_jan), (&blue, "青", &blue_jan)] {
        assert_eq!(saved.instore_code, None);
        assert!(![&red_jan, &blue_jan].contains(&&saved.product_code));
        let found = batch::lookup_product_number(&conn, number).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].product.name, name);
        assert_eq!(found[0].product.product_code, saved.product_code);
        assert_eq!(
            count_rows(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM inventory_movements WHERE product_code = '{}'",
                    saved.product_code
                )
            ),
            1
        );
    }
}

#[test]
fn test_product_key_req101_same_jan_needs_the_shown_products_and_gets_no_instore_code() {
    // REQ-101・102 / TD-1757: 同じ JAN は、見せた商品と今の商品が同じときだけ通す。店内コードは付けない
    let (_dir, mut conn) = setup_test_db();
    let (shared, own) = (jan(1), jan(2));
    let red = create(&mut conn, "赤", Some(&shared), None)
        .unwrap()
        .product_code;
    let shown_red = |error: BizError| match error {
        BizError::JanCandidates { candidates, .. } => {
            assert_eq!(candidates.len(), 1);
            assert_eq!(
                (&candidates[0].product_code, candidates[0].name.as_str()),
                (&red, "赤")
            );
        }
        other => panic!("{other:?}"),
    };
    let before = allocation_state(&conn);
    shown_red(create(&mut conn, "青", Some(&shared), None).unwrap_err());
    assert_eq!(allocation_state(&conn), before);
    let blue = create(&mut conn, "青", Some(&shared), Some(vec![red.clone()])).unwrap();
    let green = create(&mut conn, "緑", Some(&own), None)
        .unwrap()
        .product_code;
    // 直すときも同じ。自分は候補に入れない
    set_jan(
        &mut conn,
        &blue.product_code,
        Some(&own),
        Some(vec![green.clone()]),
    )
    .unwrap();
    shown_red(set_jan(&mut conn, &green, Some(&shared), None).unwrap_err());
    set_jan(&mut conn, &green, Some(&shared), Some(vec![red.clone()])).unwrap();
    // 店内コードを持つ商品に入れるときも同じ
    let label = create(&mut conn, "ボタン", None, None).unwrap();
    assert!(matches!(
        set_jan(&mut conn, &label.product_code, Some(&shared), None),
        Err(BizError::JanCandidates { .. })
    ));
    assert_eq!(
        count_rows(
            &conn,
            "SELECT COUNT(*) FROM products WHERE instore_code IS NOT NULL AND name <> 'ボタン'"
        ),
        0
    );
    assert_eq!(allocation_state(&conn).0, 2);
}

#[test]
fn test_product_key_req101_jan_and_instore_code_never_share_a_number() {
    // REQ-101・102 / TD-884: 店内コードと同じ番号は、登録・訂正・まとめて登録のどれでも JAN に入れない
    // （入庫の新しい商品は drafts の test_product_key_req201_new_product_checks_its_jan_like_registration）
    let (_dir, mut conn) = setup_test_db();
    let label = create(&mut conn, "ボタン", None, None).unwrap();
    let number = label.instore_code.unwrap();
    assert_eq!(number, instore(2, 1));
    let other = create(&mut conn, "糸", Some(&jan(1)), None).unwrap();
    let before = allocation_state(&conn);
    for error in [
        create(&mut conn, "針", Some(&number), None).unwrap_err(),
        set_jan(&mut conn, &other.product_code, Some(&number), None).unwrap_err(),
        set_jan(&mut conn, &label.product_code, Some(&number), None).unwrap_err(),
        batch::create_product_batch(&mut conn, batch::tests::example(Some(&number))).unwrap_err(),
    ] {
        let BizError::ValidationFailedAt { message, .. } = error else {
            panic!("{error:?}")
        };
        assert!(message.contains("「ボタン」の店内コード"), "{message}");
    }
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(stored(&conn, &other.product_code).jan_code, Some(jan(1)));

    // 出した番号は、持つ商品が無くても断る。まだ出していない頭 24 の番号は、JAN として通す
    set_jan(&mut conn, &label.product_code, Some(&jan(2)), None).unwrap();
    conn.execute("UPDATE products SET instore_code = NULL", [])
        .unwrap();
    let BizError::ValidationFailedAt { message, .. } =
        create(&mut conn, "針", Some(&number), None).unwrap_err()
    else {
        panic!("ValidationFailedAt を期待しました")
    };
    assert_eq!(message, "この番号は店内コードに使う番号なので、JAN にできません。番号なしで登録し、ラベルを貼ってください。復元で消えた商品は、一覧から番号なしで入れ直せます");
    create(&mut conn, "針", Some(&instore(2, 2)), None).unwrap();
}

/// 名前の順とキーの順が逆の、同じ JAN の 2 商品
pub(crate) fn reversed_pair(conn: &DbConnection, shared: &str) {
    for (key, name) in [("00-later", "B"), ("11-earlier", "A")] {
        seed_jan_product(conn, key, Some(shared));
        conn.execute(
            "UPDATE products SET name = ?2 WHERE product_code = ?1",
            [key, name],
        )
        .unwrap();
    }
}

#[test]
fn test_product_key_req101_shown_products_are_compared_as_a_set() {
    // REQ-101 / TD-1757: 見せる順（名前）とキーの順が逆でも、確かめた色を表で足せる。番号からは全部の色が返る
    let (_dir, mut conn) = setup_test_db();
    reversed_pair(&conn, &jan(1));
    let shown: Vec<String> = batch::lookup_product_number(&conn, &jan(1))
        .unwrap()
        .into_iter()
        .map(|found| found.product.product_code)
        .collect();
    assert_eq!(shown, ["11-earlier", "00-later"]);
    let mut req = batch::tests::example(Some(&jan(1)));
    req.confirmations[0].existing = shown.clone();
    assert_eq!(
        batch::create_product_batch(&mut conn, req)
            .unwrap()
            .rows
            .len(),
        2
    );
    let mut req = batch::tests::example(Some(&jan(1)));
    req.idempotency_key = "only-one-shown".into();
    req.confirmations[0].existing = shown[..1].to_vec();
    batch::acknowledge_product_batch(&conn, "batch-replay").unwrap();
    assert!(matches!(
        batch::create_product_batch(&mut conn, req),
        Err(BizError::JanCandidates { .. })
    ));
}

#[test]
fn test_product_key_req102_jan_removed_gets_a_number_and_jan_added_keeps_it() {
    // REQ-102 / PRODUCT-PATCH-D1: JAN を外すと店内コードが付く。JAN を入れ直しても、貼ったラベルが使えるように番号を残す。
    // 画面が送る JSON のまま読む: 省くと変えない、null は「JAN がない」、頭の 0 は落とさない
    let (_dir, mut conn) = setup_test_db();
    let key = create(&mut conn, "ボタン", Some(&jan(1)), None)
        .unwrap()
        .product_code;
    let mut send = |json: serde_json::Value| {
        let req = serde_json::from_value(json).unwrap();
        super::update_product(&mut conn, &key, &req).map(|_| {
            let product = stored(&conn, &key);
            (product.jan_code, product.instore_code)
        })
    };
    let number = "2402000000017".to_string();
    assert_eq!(number, instore(2, 1));
    assert!(send(serde_json::json!({ "jan_code": "4900000000000" })).is_err());
    assert_eq!(
        send(serde_json::json!({ "name": "貝ボタン" })).unwrap(),
        (Some(jan(1)), None)
    );
    let labeled = Some(number.clone());
    assert_eq!(
        send(serde_json::json!({ "jan_code": null })).unwrap(),
        (None, labeled.clone())
    );
    // 外すたびに番号が替わらない。同じ null を続けて送っても替わらない
    for (sent, kept) in [
        (Some("01234565"), Some("01234565")),
        (None, None),
        (None, None),
        (Some("01234565"), Some("01234565")),
    ] {
        assert_eq!(
            send(serde_json::json!({ "jan_code": sent })).unwrap(),
            (kept.map(str::to_string), labeled.clone())
        );
    }
    for scanned in ["01234565", number.as_str()] {
        assert_eq!(
            batch::lookup_product_number(&conn, scanned).unwrap().len(),
            1
        );
    }
    assert_eq!(allocation_state(&conn).0, 2);
}

#[test]
fn test_product_key_req102_department_change_keeps_the_number() {
    // REQ-102 / TD-1163: 部門を変えても、貼ってあるラベルの番号は変わらない
    let (_dir, mut conn) = setup_test_db();
    let key = create(&mut conn, "ボタン", None, None)
        .unwrap()
        .product_code;
    let req = ProductUpdateRequest {
        department_id: Some(5),
        ..Default::default()
    };
    super::update_product(&mut conn, &key, &req).unwrap();
    assert_eq!(stored(&conn, &key).instore_code, Some(instore(2, 1)));
}

#[test]
fn test_product_key_req103_key_is_not_searched_and_not_shown() {
    // REQ-103: 中の ID は、探す言葉に当たらず、文と記録の見出しに出ない
    let (_dir, mut conn) = setup_test_db();
    let key = "0a1b2c3d-0000-4000-8000-000000004901";
    seed_jan_product(&conn, key, None);
    conn.execute("UPDATE products SET name = '糸'", []).unwrap();
    for word in [key, "4901", "0a1b"] {
        let found = search_products(
            &conn,
            ProductSearchQuery {
                keyword: Some(word.to_string()),
                ..serde_json::from_str(
                    r#"{"keyword":null,"department_id":null,"supplier_id":null,"is_discontinued":null,"sort_key":"Name","sort_order":"Asc","page":1,"per_page":10}"#,
                )
                .unwrap()
            },
        )
        .unwrap();
        assert_eq!(found.total_count, 0, "{word}");
        assert!(batch::lookup_product_number(&conn, word)
            .unwrap()
            .is_empty());
    }
    set_discontinued(&mut conn, key, true).unwrap();
    set_jan(&mut conn, key, Some(&jan(1)), None).unwrap();
    revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: key.to_string(),
            new_selling_price: 777,
            new_cost_price_centi: 100,
            assign_supplier_id: None,
        },
    )
    .unwrap();
    create(&mut conn, "絹糸", None, None).unwrap();
    // 見出しは商品名だけ。キーは detail_json に残す
    let logs = crate::db::test_support::dump(
        &conn,
        "SELECT summary, json_extract(detail_json, '$.product_code') IS NOT NULL
         FROM operation_logs ORDER BY id",
    );
    let expected = [
        "商品を廃番しました: 糸",
        "商品を更新しました: 糸",
        "商品価格を改定しました: 糸",
        "商品を登録しました: 絹糸",
    ]
    .map(|summary| vec![summary.to_string().into(), 1_i64.into()]);
    assert_eq!(logs, expected);
}

#[test]
fn test_messages_req103_never_contain_the_product_key() {
    // REQ-103: 失敗の文と注意の文は、中の ID でなく商品名で言う
    use crate::biz::inventory_service::*;
    use crate::biz::{stock_ledger, stocktake_service, unit_amount};
    let (_dir, mut conn) = setup_test_db();
    let (key, gone) = ("KEY-IS-INSIDE", "KEY-IS-GONE");
    seed_jan_product(&conn, key, Some(&jan(1)));
    conn.execute("UPDATE products SET name = '糸'", []).unwrap();
    let request = |codes: &[&str], extra: serde_json::Value| {
        let items: Vec<_> = codes
            .iter()
            .map(|code| {
                serde_json::json!({ "product_code": code, "quantity": 3,
                                    "cost_price_centi": 100, "direction": "out" })
            })
            .collect();
        let mut json = extra;
        json["idempotency_key"] = uuid::Uuid::new_v4().to_string().into();
        json["items"] = items.into();
        json
    };
    let disposal = |code: &str| {
        serde_json::from_value::<DisposalCreateRequest>(request(
            &[code],
            serde_json::json!({ "disposal_date": "2026-01-05" }),
        ))
        .unwrap()
    };
    let receiving = |code: &str| {
        serde_json::from_value::<ReceivingCreateRequest>(request(
            &[code],
            serde_json::json!({ "receiving_date": "2026-01-05", "supplier_id": null,
                                "wholesaler_id": null, "note": null, "year_answer": null,
                                "count_answers": [] }),
        ))
        .unwrap()
    };
    let transfer = |codes: &[&str]| {
        let mut json = request(codes, serde_json::json!({ "transfer_date": "2026-01-05" }));
        json["items"][0]["direction"] = "in".into();
        serde_json::from_value::<TransferCreateRequest>(json).unwrap()
    };
    let reregister = |key: &str| ProductCreateRequest {
        reregister: Some(key.to_string()),
        ..default_create_request()
    };
    let price = |code: &str| batch::BatchPriceChange {
        product_code: code.to_string(),
        selling_price: Some(1),
        cost_price_centi: None,
    };
    let prices = |changes| batch::ProductBatchRequest {
        idempotency_key: uuid::Uuid::new_v4().to_string(),
        rows: vec![],
        confirmations: vec![],
        price_changes: changes,
    };

    // 無い商品・同じ商品の 2 行・負の値。商品が在れば名前を、無ければ「商品が見つかりません」だけを言う
    let no_ledger = stock_ledger::recompute_stock(&conn.transaction().unwrap(), gone).unwrap_err();
    let texts = [
        get_product(&conn, gone).unwrap_err(),
        get_stock_detail(&conn, gone).unwrap_err(),
        super::update_product(&mut conn, gone, &Default::default()).unwrap_err(),
        super::set_discontinued(&mut conn, gone, true).unwrap_err(),
        create(&mut conn, "針", Some(&jan(1)), None).unwrap_err(),
        create_product(&mut conn, reregister(key)).unwrap_err(),
        create_product(&mut conn, reregister(gone)).unwrap_err(),
        batch::create_product_batch(&mut conn, prices(vec![price(gone)])).unwrap_err(),
        batch::create_product_batch(&mut conn, prices(vec![price(key), price(key)])).unwrap_err(),
        no_ledger,
        create_disposal(&mut conn, disposal(gone)).unwrap_err(),
        create_receiving(&mut conn, receiving(gone)).unwrap_err(),
        create_transfer(&mut conn, transfer(&[gone, key])).unwrap_err(),
        create_transfer(&mut conn, transfer(&[key, key])).unwrap_err(),
        stocktake_service::save_stock_count(
            &mut conn,
            &stocktake_service::SaveStockCountRequest {
                product_code: gone.to_string(),
                count_value: 1,
                business_date: "2026-01-05".to_string(),
            },
            "2026-01-05",
        )
        .unwrap_err(),
    ]
    .map(|error| match error {
        BizError::ValidationFailed(message)
        | BizError::ValidationFailedAt { message, .. }
        | BizError::NotFound(message)
        | BizError::JanCandidates { message, .. } => message,
        other => panic!("店の人に見せる文の無い失敗: {other:?}"),
    });
    for text in &texts {
        assert!(!text.contains("KEY-IS"), "{text}");
    }
    assert!(texts[13].contains("（糸）"), "{}", texts[13]);
    assert!(unit_amount::cost_line_centi(-1, 1, 1, "糸")
        .unwrap_err()
        .to_string()
        .contains("（糸）"));

    // 負の在庫の注意: 廃棄・詰め替え・入庫（負のまま）・取り消し
    let warning = |stock: i64| vec![format!("糸: 在庫がマイナスになりました（{stock}）")];
    let sold = create_disposal(&mut conn, disposal(key)).unwrap();
    assert_eq!(sold.stock_warnings, warning(-3));
    seed_jan_product(&conn, "FILLED", Some(&jan(2)));
    let moved = create_transfer(&mut conn, transfer(&["FILLED", key])).unwrap();
    assert_eq!(moved.stock_warnings, warning(-6));
    let received = create_receiving(&mut conn, receiving(key)).unwrap();
    assert_eq!(received.stock_warnings, warning(-3));
    let canceled = cancel_inventory_record(
        &mut conn,
        ReferenceType::ReceivingRecord,
        received.record_id,
    )
    .unwrap();
    assert_eq!(canceled.stock_warnings, warning(-6));
}

#[test]
fn test_product_key_req103_lists_follow_names_not_keys() {
    // REQ-103・201・205・904: 商品の並びは品名の順。キーの順だと、でたらめに見える。伝票もキーの順で入れて確かめる
    use crate::biz::inventory_service::{self, *};
    use crate::biz::{integrity_service, stocktake_service};
    let (_dir, mut conn) = setup_test_db();
    let shared = jan(1);
    reversed_pair(&conn, &shared);
    let (a, b) = ("11-earlier", "00-later");
    let names = |found: &[ProductWithRelations]| -> Vec<String> {
        found.iter().map(|row| row.product.name.clone()).collect()
    };

    for sort_order in ["Asc", "Desc"] {
        // 売価も在庫も同じ 2 商品
        let query = serde_json::from_value(serde_json::json!({
            "keyword": null, "department_id": null, "is_discontinued": null,
            "sort_key": "SellingPrice", "sort_order": sort_order, "page": 1, "per_page": 10,
        }));
        let found = search_products(&conn, query.unwrap()).unwrap();
        assert_eq!(names(&found.items), ["A", "B"], "{sort_order}");
    }
    let found = batch::lookup_product_number(&conn, &shared).unwrap();
    assert_eq!(names(&found), ["A", "B"]);
    let candidates = candidates_of(create(&mut conn, "C", Some(&shared), None));
    assert_eq!(
        candidates,
        [(a, "A"), (b, "B")].map(|(key, name)| (key.to_string(), name.to_string()))
    );

    // 負の在庫の注意: 廃棄・詰め替え・入庫・取り消し
    seed_jan_product(&conn, "FILLED", Some(&jan(2)));
    let request = |date: &str, quantity: i64| {
        let items = [b, a].map(|code| {
            serde_json::json!({ "product_code": code, "quantity": quantity,
                                "cost_price_centi": 100, "direction": "out" })
        });
        serde_json::json!({
            "idempotency_key": uuid::Uuid::new_v4().to_string(), date: "2026-01-05",
            "count_answers": [], "items": items,
        })
    };
    let warned = |stock: i64| {
        ["A", "B"].map(|name| format!("{name}: 在庫がマイナスになりました（{stock}）"))
    };
    let disposal = serde_json::from_value(request("disposal_date", 3)).unwrap();
    let disposal = create_disposal(&mut conn, disposal).unwrap();
    assert_eq!(disposal.stock_warnings, warned(-3));
    let mut transfer = request("transfer_date", 1);
    transfer["items"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "product_code": "FILLED", "quantity": 1, "direction": "in" }));
    let transfer = serde_json::from_value(transfer).unwrap();
    let transfer = create_transfer(&mut conn, transfer).unwrap();
    assert_eq!(transfer.stock_warnings, warned(-4));
    let receiving = serde_json::from_value(request("receiving_date", 1)).unwrap();
    let receiving = create_receiving(&mut conn, receiving).unwrap();
    assert_eq!(receiving.stock_warnings, warned(-3));
    let canceled = inventory_service::cancel_inventory_record(
        &mut conn,
        ReferenceType::ReceivingRecord,
        receiving.record_id,
    )
    .unwrap();
    assert_eq!(canceled.stock_warnings, warned(-4));

    // 在庫の食い違い・数え直す商品
    conn.execute_batch(
        "DELETE FROM transfer_items; DELETE FROM inventory_movements;
         DELETE FROM products WHERE product_code = 'FILLED';
         UPDATE products SET stock_quantity = 5, stock_recheck = 1, stock_range_low = 5,
                stock_range_high = 6;",
    )
    .unwrap();
    let mismatches = integrity_service::run_integrity_check(&conn)
        .unwrap()
        .mismatches;
    let found: Vec<_> = mismatches.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(found, ["A", "B"]);
    let rechecks = stocktake_service::list_recheck_products(&conn).unwrap();
    let found: Vec<_> = rechecks
        .iter()
        .map(|row| row.product_code.as_str())
        .collect();
    assert_eq!(found, [a, b]);

    // 棚卸しの全商品と、終えた記録の明細
    let stocktake = stocktake_service::start_stocktake(&mut conn).unwrap().id;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    for code in [b, a] {
        let count = stocktake_service::SaveStockCountRequest {
            product_code: code.to_string(),
            count_value: 1,
            business_date: today.clone(),
        };
        stocktake_service::save_stock_count(&mut conn, &count, &today).unwrap();
    }
    let board = stocktake_service::read_stocktake_board(&conn, stocktake).unwrap();
    let found: Vec<_> = board.iter().map(|row| row.product_code.as_str()).collect();
    assert_eq!(found, [a, b]);
    stocktake_service::test_support::complete_as_shown(&mut conn, stocktake, &today, &today)
        .unwrap();
    let record = stocktake_service::get_stocktake_record(&conn, stocktake).unwrap();
    let found: Vec<_> = record
        .items
        .iter()
        .map(|row| row.product_name.as_str())
        .collect();
    assert_eq!(found, ["A", "B"]);
}
