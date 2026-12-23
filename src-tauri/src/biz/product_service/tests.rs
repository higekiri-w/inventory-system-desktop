use super::*;
use crate::db::test_support::{new_product, setup_test_db};
use serial_test::serial;

fn seed_named_supplier(conn: &DbConnection, name: &str) -> i64 {
    product_repo::find_or_create_supplier(conn, name)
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

fn synthetic_ean13_req907(data: u64) -> String {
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
        pos_stock_sync: true,
        plu_target: false,
        // 再送の鍵は要求ごとに新しくする（同じ鍵の再送は replay の試験が明示する）
        idempotency_key: uuid::Uuid::new_v4().to_string(),
        confirmed_candidate_keys: None,
        reregister: None,
    }
}

#[test]
#[serial]
fn test_batch_req101_unconfirmed_blocks_only_another_batch() {
    // REQ-101・104 / TD-1453: 再送は照合し、単品と CSV の登録は通す。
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
    let csv = commit_import(
        &mut db,
        vec![make_import_row("CI-001", "商品A")],
        vec![],
        "",
    )
    .unwrap();
    assert_eq!(csv.created_count, 1);
    let replay = batch::create_product_batch(&mut db, req).unwrap();
    assert_eq!(first.rows[0].product_code, replay.rows[0].product_code);
    assert_eq!(product_count(&db), 4);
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
fn test_create_product_req101_stores_plu_target_from_request() {
    // REQ-101 / REQ-402: 商品登録時のPLU対象フラグはrequest値を保存する。
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000022".to_string());
    req.department_id = 3;
    req.plu_target = true;

    let result = create_product(&mut conn, req).unwrap();

    let found = product_repo::find_by_product_code(&conn, &result.product_code)
        .unwrap()
        .unwrap();
    assert!(found.product.plu_target);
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
fn test_create_product_req101_stocktake_auto_add() {
    // REQ-101: 棚卸し中に商品登録で stocktake_items 自動追加
    let (_dir, mut conn) = setup_test_db();

    // 棚卸し開始（直接SQL）
    conn.execute(
        "INSERT INTO stocktakes (started_at, status) VALUES ('2026-10-01T09:00:00', 'in_progress')",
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
    assert_eq!(count, 1, "棚卸し中は stocktake_items に自動追加");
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
fn test_should_default_plu_target_req402_uses_normalized_ascii_ean_13_domain() {
    // REQ-402 / BIZ-01-D2（D-189）: 元JAN があり販売番号が有効なら既定で対象。有効な JAN-8 も対象になる
    // （旧い「13 桁だけ」の期待は D-189・Test Plan plu_defaults で改めた）。全角・空白つき・桁違いは無効
    let cases = [
        (None, false),
        (Some("4901234567887"), true),
        (Some("96385074"), true),
        (Some("４９０１２３４５６７８８７"), false),
        (Some(" 4901234567887 "), false),
        (Some(" ４９０１２３４５６７８８７ "), false),
        (Some("490123456788A"), false),
        (Some("123456789012"), false),
        (Some("12345678901234"), false),
    ];

    for (jan_code, expected) in cases {
        assert_eq!(
            should_default_plu_target(jan_code, None),
            expected,
            "jan={jan_code:?}"
        );
    }
}

#[test]
fn test_should_default_plu_target_req907_follows_sales_number_validity() {
    // REQ-907 / D-189・Test Plan plu_defaults（販売番号 = instore_code ?? jan_code、30 §4.3）
    let code = instore(1, 1, 1);
    // 元JAN あり＋有効な店内コード → 対象
    assert!(should_default_plu_target(
        Some("4901234567887"),
        Some(&code)
    ));
    // 元JAN なし＋有効な店内コード → 対象外（明示のオンでだけ対象にする）
    assert!(!should_default_plu_target(None, Some(&code)));
    assert!(has_valid_sales_number(None, Some(&code)));
    // 販売番号が全桁 0（8 桁・13 桁）→ 無効
    for zero in ["00000000", "0000000000000"] {
        assert!(!should_default_plu_target(Some(zero), None), "{zero}");
        assert!(
            !should_default_plu_target(Some("4901234567887"), Some(zero)),
            "{zero}"
        );
    }
    // 元JAN の検査数字違い（店内コードなし）→ 無効。旧い「検査数字が違っても 13 桁なら対象」の互換は外した
    assert!(!should_default_plu_target(Some("2000000000038"), None));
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
    // REQ-102: 売価変更で price_history 記録 + plu_dirty=true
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

    // plu_dirty=true
    let found = product_repo::find_by_product_code(&conn, "2000000000046")
        .unwrap()
        .unwrap();
    assert!(found.product.plu_dirty);
}

#[test]
#[serial]
fn test_update_product_req102_cost_only_no_plu_dirty() {
    // REQ-102: 原価のみ変更で price_history あり、plu_dirty 変更なし
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000053".to_string());
    req.department_id = 3;
    create_product(&mut conn, req).unwrap();

    // plu_dirty を false にリセット
    product_repo::update_product(
        &conn,
        "2000000000053",
        &ProductUpdates {
            plu_dirty: Some(false),
            ..Default::default()
        },
    )
    .unwrap();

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

    let found = product_repo::find_by_product_code(&conn, "2000000000053")
        .unwrap()
        .unwrap();
    assert!(
        !found.product.plu_dirty,
        "原価のみ変更では plu_dirty は変わらない"
    );
}

#[test]
#[serial]
fn test_update_product_req102_sets_plu_dirty_when_plu_target_turns_on() {
    // REQ-102 / REQ-402: PLU対象 0→1 は未反映化し、1→0 は未反映を増やさない。
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("2000000000060".to_string());
    req.department_id = 3;
    req.plu_target = false;
    create_product(&mut conn, req).unwrap();

    product_repo::update_product(
        &conn,
        "2000000000060",
        &ProductUpdates {
            plu_dirty: Some(false),
            ..Default::default()
        },
    )
    .unwrap();

    update_product(
        &mut conn,
        "2000000000060",
        &ProductUpdateRequest {
            plu_target: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    let enabled = product_repo::find_by_product_code(&conn, "2000000000060")
        .unwrap()
        .unwrap();
    assert!(enabled.product.plu_target);
    assert!(enabled.product.plu_dirty);

    product_repo::update_product(
        &conn,
        "2000000000060",
        &ProductUpdates {
            plu_dirty: Some(false),
            ..Default::default()
        },
    )
    .unwrap();

    update_product(
        &mut conn,
        "2000000000060",
        &ProductUpdateRequest {
            plu_target: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    let disabled = product_repo::find_by_product_code(&conn, "2000000000060")
        .unwrap()
        .unwrap();
    assert!(!disabled.product.plu_target);
    assert!(!disabled.product.plu_dirty);
}

#[test]
#[serial]
fn test_update_product_req907_name_department_tax_change_sets_plu_dirty() {
    // REQ-907 / 30 §4.4 手順 4c（D-160 (5)）: PLU の file の欄（名称・部門・税率）の変更だけが未反映にする
    let (_dir, mut conn) = setup_test_db();
    let code = "2000000000077";
    let mut req = default_create_request();
    req.jan_code = Some(code.to_string());
    req.plu_target = true;
    create_product(&mut conn, req).unwrap();

    let dirty_after = |conn: &mut DbConnection, update: ProductUpdateRequest| {
        product_repo::update_product(
            conn,
            code,
            &ProductUpdates {
                plu_dirty: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        update_product(conn, code, &update).unwrap();
        product_repo::find_by_product_code(conn, code)
            .unwrap()
            .unwrap()
            .product
            .plu_dirty
    };
    let cases = [
        (
            "名称",
            ProductUpdateRequest {
                name: Some("名前を変えた商品".to_string()),
                ..Default::default()
            },
            true,
        ),
        (
            "部門",
            ProductUpdateRequest {
                department_id: Some(3),
                ..Default::default()
            },
            true,
        ),
        (
            "税率",
            ProductUpdateRequest {
                tax_rate: Some(ProductTaxRate::Rate8),
                ..Default::default()
            },
            true,
        ),
        (
            "原価だけ",
            ProductUpdateRequest {
                cost_price_centi: Some(999),
                ..Default::default()
            },
            false,
        ),
        (
            "単位だけ",
            ProductUpdateRequest {
                stock_unit: Some(ProductStockUnit::Hon),
                ..Default::default()
            },
            false,
        ),
        (
            "同じ値",
            ProductUpdateRequest {
                name: Some("名前を変えた商品".to_string()),
                department_id: Some(3),
                tax_rate: Some(ProductTaxRate::Rate8),
                ..Default::default()
            },
            false,
        ),
    ];
    for (label, update, expected) in cases {
        assert_eq!(dirty_after(&mut conn, update), expected, "{label}");
    }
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
        pos_stock_sync: Some(false),
        plu_target: Some(true),
        ..Default::default()
    };
    update_product(&mut conn, "2000000000091", &update_req).unwrap();

    let detail = latest_update_detail(&conn).expect("detail_json が記録されるべき");
    assert_eq!(
        detail_keys(&detail),
        [
            "department_id",
            "name",
            "plu_target",
            "pos_stock_sync",
            "tax_rate"
        ]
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
    assert_eq!(
        detail["pos_stock_sync"],
        serde_json::json!({"old": true, "new": false})
    );
    assert_eq!(
        detail["plu_target"],
        serde_json::json!({"old": false, "new": true})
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
        pos_stock_sync: Some(true),
        plu_target: Some(false),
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

/// 商品を単位つきで登録し、plu_dirty を 0 にする（単位の変更の test 用）
fn create_unit_product(conn: &mut DbConnection, jan: &str, unit: ProductStockUnit) {
    let mut req = default_create_request();
    req.jan_code = Some(jan.to_string());
    req.department_id = 3;
    req.stock_unit = unit;
    create_product(conn, req).unwrap();
    product_repo::update_product(
        conn,
        jan,
        &ProductUpdates {
            plu_dirty: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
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
    // REQ-102 / SPEC-UNIT-D2 / BIZ-01-D7・D8: 個数の単位どうしの変更は通り、数・明細・価格・plu_dirty を変えない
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
        }))
        .unwrap(),
    )
    .unwrap();
    product_repo::update_product(
        &conn,
        "2000000009018",
        &ProductUpdates {
            plu_dirty: Some(false),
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
            product.plu_dirty,
        )
    };
    let before = snapshot(&conn);
    assert_eq!(before.0, 12);
    assert_eq!(before.3, 12);
    assert!(!before.5);

    let req = ProductUpdateRequest {
        stock_unit: Some(ProductStockUnit::Ball),
        ..Default::default()
    };
    update_product(&mut conn, "2000000009018", &req).unwrap();

    let found = product_repo::find_by_product_code(&conn, "2000000009018")
        .unwrap()
        .unwrap();
    assert_eq!(found.product.stock_unit, ProductStockUnit::Ball);
    assert_eq!(
        snapshot(&conn),
        before,
        "数・明細・価格・plu_dirty は変わらない"
    );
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
    // REQ-102 / PRODUCT-PATCH-D1: 通常8 fieldは omitted/null=no update、value=set。
    let req: ProductUpdateRequest = serde_json::from_str("{}").unwrap();
    assert_eq!(req.stock_unit, None);
    assert_eq!(req.name, None);
    assert_eq!(req.department_id, None);
    assert_eq!(req.selling_price, None);
    assert_eq!(req.cost_price_centi, None);
    assert_eq!(req.tax_rate, None);
    assert_eq!(req.pos_stock_sync, None);
    assert_eq!(req.plu_target, None);

    let req: ProductUpdateRequest = serde_json::from_str(
        r#"{
                "name":null,
                "department_id":null,
                "selling_price":null,
                "cost_price_centi":null,
                "tax_rate":null,
                "pos_stock_sync":null,
                "plu_target":null,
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
    assert_eq!(req.pos_stock_sync, None);
    assert_eq!(req.plu_target, None);

    let req: ProductUpdateRequest = serde_json::from_str(
        r#"{
                "name":"更新名",
                "department_id":4,
                "selling_price":1200,
                "cost_price_centi":700,
                "tax_rate":"8",
                "pos_stock_sync":false,
                "plu_target":true,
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
    assert_eq!(req.pos_stock_sync, Some(false));
    assert_eq!(req.plu_target, Some(true));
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
    assert!(found.product.plu_dirty);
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
    product_repo::find_or_create_supplier(&conn, "テスト取引先A").unwrap();
    product_repo::find_or_create_supplier(&conn, "テスト取引先B").unwrap();

    let result = list_suppliers(&conn).unwrap();

    assert_eq!(result.len(), 2);
    assert_eq!(result[0].name, "テスト取引先A");
    assert_eq!(result[1].name, "テスト取引先B");
}

// ===== preview_import テスト =====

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
fn test_preview_import_req104_normal() {
    // REQ-104: 一括インポート — 正常CSV → valid_rows
    // BIZ-01 §4.7: 正常CSV → valid_rows
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &["PI-001,テスト商品,1,500,300,10"],
    );
    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.valid_rows.len(), 1);
    assert_eq!(result.error_rows.len(), 0);
    assert_eq!(result.duplicate_rows.len(), 0);
    assert_eq!(result.valid_rows[0].product_code, "PI-001");
}

#[test]
#[serial]
fn test_preview_import_req104_parse_error() {
    // REQ-104: 一括インポート — デコード失敗はImportError
    // BIZ-01 §4.7: デコード失敗 → ImportError
    let result = preview_import(
        &setup_test_db().1,
        &[0xFF, 0xFE, 0x00], // 不正なバイト列
    );
    assert!(matches!(result, Err(BizError::ImportError(_))));
}

#[test]
#[serial]
fn test_preview_import_req104_rejects_oversize_file() {
    // REQ-104 / UI-01c-D15: CMD を bypass しても BIZ 安全網が上限超過を拒否する。
    let (_dir, conn) = setup_test_db();
    let result = preview_import(
        &conn,
        &vec![0; crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1],
    );

    assert!(matches!(
        result,
        Err(BizError::ImportError(ref message))
            if message == "ファイルサイズが上限（20MB）を超えています"
    ));
}

#[test]
#[serial]
fn test_preview_import_req104_missing_headers() {
    // REQ-104: 一括インポート — 必須列不足はImportError
    // BIZ-01 §4.7: 必須列不足 → ImportError
    let (_dir, conn) = setup_test_db();
    let csv = make_csv("商品コード,商品名", &["PI-002,テスト"]);
    let result = preview_import(&conn, &csv);
    assert!(matches!(result, Err(BizError::ImportError(ref msg)) if msg.contains("必須列")));
}

#[test]
#[serial]
fn test_preview_import_req104_validation_errors() {
    // REQ-104: 一括インポート — 売価マイナスはerror_rows
    // BIZ-01 §4.7: 売価マイナス → error_rows
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &["PI-003,テスト商品,1,-100,300,10"],
    );
    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.error_rows.len(), 1);
    assert!(result.error_rows[0]
        .errors
        .iter()
        .any(|e| e.contains("0以上")));
}

#[test]
#[serial]
fn test_preview_import_req104_product_code_length_limit() {
    // REQ-104 / BIZ-01-D5: 商品コードは UTF-16 code unit で 100 まで
    let (_dir, conn) = setup_test_db();
    let a100 = "A".repeat(100);
    let a101 = "A".repeat(101);
    let supp50 = "\u{2000B}".repeat(50); // 100 unit
    let supp51 = "\u{2000B}".repeat(51); // 102 unit
    let kana100 = "あ".repeat(100); // 300 byte
    let kana101 = "あ".repeat(101);
    let rows: Vec<String> = [&a100, &a101, &supp50, &supp51, &kana100, &kana101]
        .iter()
        .map(|code| format!("{code},テスト商品,1,500,300,10"))
        .collect();
    let row_refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let csv = make_csv("商品コード,商品名,部門ID,売価,原価,税率", &row_refs);

    let result = preview_import(&conn, &csv).unwrap();

    let valid: Vec<&str> = result
        .valid_rows
        .iter()
        .map(|row| row.product_code.as_str())
        .collect();
    assert_eq!(
        valid,
        vec![a100.as_str(), supp50.as_str(), kana100.as_str()]
    );
    let errored: Vec<(&str, Vec<String>)> = result
        .error_rows
        .iter()
        .map(|row| (row.raw_data["商品コード"].as_str(), row.errors.clone()))
        .collect();
    let expected_errors = vec!["商品コードは100文字以内で入力してください".to_string()];
    assert_eq!(
        errored,
        vec![
            (a101.as_str(), expected_errors.clone()),
            (supp51.as_str(), expected_errors.clone()),
            (kana101.as_str(), expected_errors),
        ]
    );
}

#[test]
#[serial]
fn test_preview_import_req104_duplicates() {
    // REQ-104: 一括インポート — 既存商品はduplicate_rows
    // BIZ-01 §4.7: 既存商品 → duplicate_rows
    let (_dir, mut conn) = setup_test_db();
    let req = default_create_request();
    create_product(&mut conn, req).unwrap(); // product_code は独自コード発番

    // 発番された商品コードを取得
    let existing: String = conn
        .query_row(
            "SELECT product_code FROM products ORDER BY product_code LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();

    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &[&format!("{},重複商品,1,500,300,10", existing)],
    );
    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.duplicate_rows.len(), 1);
    assert_eq!(result.duplicate_rows[0].existing_product_code, existing);
}

#[test]
#[serial]
fn test_preview_import_req104_overwrite_shows_saved_values_without_filling_input() {
    // REQ-104 / TD-1386: 同じ入力でも店内コードと設定は上書き前の登録によって違う。
    let header = "商品コード,商品名,部門ID,売価,原価,税率";
    for (branch, setting) in [(1, false), (2, true)] {
        let (_dir, mut conn) = setup_test_db();
        let number = instore(1, 44, branch);
        let jan = jan(490);
        let bit = u8::from(setting);
        let linked = u8::from(!setting);
        let seed = make_csv(
            &format!("{header},JANコード,店内コード,PLU対象,POS在庫連動"),
            &[&format!(
                "P-1,旧,1,500,300,10,{jan},{number},{bit},{linked}"
            )],
        );
        let rows = preview_import(&conn, &seed).unwrap().valid_rows;
        commit_import(&mut conn, rows, vec![], "").unwrap();
        for (columns, values, plu, sync) in [
            ("", "", None, None),
            (
                ",JANコード,店内コード,PLU対象,POS在庫連動",
                ",,,,",
                None,
                None,
            ),
            (",PLU対象,POS在庫連動", ",1,0", Some(true), Some(false)),
        ] {
            conn.execute(
                "UPDATE products SET jan_code=?1 WHERE product_code='P-1'",
                [&jan],
            )
            .unwrap();
            let csv = make_csv(
                &format!("{header}{columns}"),
                &[&format!("P-1,訂正,1,500,300,10{values}")],
            );
            let preview = preview_import(&conn, &csv).unwrap();
            let row = &preview.duplicate_rows[0];
            assert_eq!(row.after_sales_number.as_ref(), Some(&number));
            assert_eq!(row.after_plu_target, plu.unwrap_or(setting));
            assert_eq!(row.after_pos_stock_sync, sync.unwrap_or(!setting));
            assert_eq!(row.import_row.instore_code, None);
            assert_eq!(row.import_row.plu_target, plu);
            assert_eq!(row.import_row.pos_stock_sync, sync);
            assert_eq!(stored(&conn, "P-1").jan_code.as_ref(), Some(&jan));
            commit_import(
                &mut conn,
                vec![row.import_row.clone()],
                vec!["P-1".into()],
                "",
            )
            .unwrap();
            let saved = stored(&conn, "P-1");
            assert_eq!(saved.jan_code, None);
            assert_eq!(saved.instore_code, row.after_sales_number);
            assert_eq!(saved.plu_target, row.after_plu_target);
            assert_eq!(saved.pos_stock_sync, row.after_pos_stock_sync);
        }
    }
}

#[test]
#[serial]
fn test_commit_import_req104_external_numbers_rechecked_and_rejected_atomically() {
    // REQ-104 / TD-1352: 準備を経ない確定でも入力を検査し、無関係な行も書き戻す。
    let (_dir, mut conn) = setup_test_db();
    let code = instore(1, 45, 1);
    let jan = jan(491);
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード,初期在庫",
        &[
            "OTHER,別,1,500,300,10,49123456,,2",
            &format!("P-1,品,1,500,300,10,{jan},{code},1"),
        ],
    );
    let rows = preview_import(&conn, &csv).unwrap().valid_rows;
    assert_eq!(rows.len(), 2);
    let before = (import_side_effects(&conn), allocation_state(&conn));
    for (input, reason) in [("0123\n4x", "2 行目"), (code.as_str(), code.as_str())] {
        let text = commit_refusal(commit_import(&mut conn, rows.clone(), vec![], input));
        assert!(text.contains(reason), "{text}");
        assert_eq!(
            (import_side_effects(&conn), allocation_state(&conn)),
            before
        );
    }
    let external = format!("0{code}\n{jan}");
    commit_import(&mut conn, rows, vec![], &external).unwrap();
    let mut overwrite = import_row_of(&preview_import(&conn, &csv).unwrap(), "P-1");
    overwrite.name = "未確定".to_string();
    let before = (import_side_effects(&conn), allocation_state(&conn));
    let error = commit_refusal(commit_import(
        &mut conn,
        vec![overwrite],
        vec!["P-1".into()],
        &code,
    ));
    assert!(
        error.contains(&code) && error.contains("対象外番号の入力"),
        "{error}"
    );
    assert!(!error.ends_with("ファイルを選び直してもう一度読み込んでください"));
    assert_eq!(
        (import_side_effects(&conn), allocation_state(&conn)),
        before
    );
    assert_eq!(stored(&conn, "P-1").name, "品");
}

#[test]
#[serial]
fn test_preview_import_req104_mixed() {
    // REQ-104: 一括インポート — 正常+エラー+重複の混在
    // BIZ-01 §4.7: 正常+エラー+重複の混在
    let (_dir, mut conn) = setup_test_db();
    // 既存商品を作成
    let mut req = default_create_request();
    req.name = "既存商品".to_string();
    create_product(&mut conn, req).unwrap();
    let existing: String = conn
        .query_row(
            "SELECT product_code FROM products ORDER BY product_code LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();

    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &[
            "NEW-001,新規商品,1,500,300,10",                // 正常
            "ERR-001,,1,500,300,10",                        // エラー（名前空）
            &format!("{},重複商品,1,500,300,10", existing), // 重複
        ],
    );
    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.valid_rows.len(), 1);
    assert_eq!(result.error_rows.len(), 1);
    assert_eq!(result.duplicate_rows.len(), 1);
}

#[test]
#[serial]
fn test_preview_import_req104_optional_fields_none() {
    // REQ-104: 一括インポート — 必須列のみのCSV → オプション項目はNone（デフォルト化しない）
    // BIZ-01 §4.7 P3-3 + R2-5: 必須列のみのCSV → オプション項目は None
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &["OPT-001,テスト商品,1,500,300,10"],
    );
    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.valid_rows.len(), 1);
    let row = &result.valid_rows[0];
    assert!(
        row.stock_unit.is_none(),
        "stock_unit は None（デフォルト化しない）"
    );
    assert!(row.initial_stock.is_none(), "initial_stock は None");
    assert!(row.pos_stock_sync.is_none(), "pos_stock_sync は None");
    assert!(row.jan_code.is_none(), "jan_code は None");
    assert!(row.maker_code.is_none(), "maker_code は None");
    assert!(row.supplier_id.is_none(), "supplier_id は None");
}

#[test]
#[serial]
fn test_preview_import_req907_accepts_plu_target_one_zero_and_blank() {
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード,PLU対象",
        &[
            "PLU-C1-ON,対象商品,1,500,300,10,2000000000039,1",
            "PLU-C1-OFF,対象外商品,1,500,300,10,,0",
            "PLU-C1-DEFAULT,既定商品,1,500,300,10,2000000000015,",
        ],
    );

    let result = preview_import(&conn, &csv).unwrap();
    assert!(result.error_rows.is_empty());
    assert_eq!(result.valid_rows[0].plu_target, Some(true));
    assert!(result.valid_rows[0].warnings.is_empty());
    assert_eq!(result.valid_rows[1].plu_target, Some(false));
    assert!(result.valid_rows[1].warnings.is_empty());
    assert_eq!(result.valid_rows[2].plu_target, None);
    assert!(result.valid_rows[2].warnings.is_empty());
}

#[test]
#[serial]
fn test_preview_import_req907_warns_and_disables_plu_target_without_13_digit_jan() {
    // REQ-907 / D-189・Test Plan plu_defaults: 有効な JAN-8 の明示 `1` は旧い 13 桁限定の警告なしで
    // preview・保存値とも 1。レジで使える番号が無い行だけ warning で対象外。形の誤った JAN は BIZ-01-D10 の行の error
    let (_dir, mut conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード,PLU対象",
        &[
            "PLU-C2-NONE,JANなし,1,500,300,10,,1",
            "PLU-C2-SHORT,8桁JAN,1,500,300,10,49123456,1",
            "PLU-C2-CHECK,不正CD,1,500,300,10,2000000000038,1",
        ],
    );

    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.valid_rows.len(), 2);
    assert_eq!(result.valid_rows[0].plu_target, Some(false));
    assert_eq!(
        result.valid_rows[0].warnings,
        vec!["レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます"]
    );
    assert_eq!(result.valid_rows[1].product_code, "PLU-C2-SHORT");
    assert_eq!(result.valid_rows[1].plu_target, Some(true));
    assert!(result.valid_rows[1].warnings.is_empty());
    assert_eq!(
        shape_error_rows(&result),
        vec![(4, vec![shape_f4("2000000000038")])]
    );
    commit_import(&mut conn, result.valid_rows, vec![], "").unwrap();
    assert!(stored(&conn, "PLU-C2-SHORT").plu_target);
    assert!(!stored(&conn, "PLU-C2-NONE").plu_target);
}

// ===== BIZ-01-D10: 商品コードと JANコードの形（oracle は 30 BIZ-01-D10 の表の文から写す） =====

fn shape_f1(column: &str, value: &str) -> String {
    format!(
            "{column}が指数の形です: '{value}'。Excel が桁を落として書いた値です。元の Excel でその列を文字列の値にして（TEXT の列）保存し直してください。セルを選んだときの上の欄（数式バー）に E+ が出るなら、元の資料から全部の桁を入れ直してください"
        )
}

fn shape_f2(value: &str) -> String {
    format!(
            "商品コードが8桁か13桁の数字でJANコードが空です: '{value}'。JANを商品コードにした商品は、元の資料のJANをJANコードの欄に戻してください。店内コードの商品は、番号入りCSVの店内コードの欄を消さずに戻してください"
        )
}

fn shape_f3(value: &str) -> String {
    format!(
            "JANコードが8桁か13桁の数字ではありません: '{value}'。先頭の0が落ちていないかを見て、商品のバーコードの数字を元の資料から文字列で入れ直してください"
        )
}

fn shape_f4(value: &str) -> String {
    format!(
            "JANコードのチェックディジットが合いません: '{value}'。商品のバーコードの数字を元の資料から入れ直してください"
        )
}

fn shape_error_rows(preview: &ImportPreview) -> Vec<(usize, Vec<String>)> {
    let mut rows: Vec<(usize, Vec<String>)> = preview
        .error_rows
        .iter()
        .map(|row| (row.line_no, row.errors.clone()))
        .collect();
    rows.sort();
    rows
}

fn valid_codes(preview: &ImportPreview) -> Vec<&str> {
    preview
        .valid_rows
        .iter()
        .map(|row| row.product_code.as_str())
        .collect()
}

const SHAPE_HEADER: &str = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";

#[test]
#[serial]
fn test_preview_import_req104_rejects_exponent_form_codes() {
    // REQ-104 / BIZ-01-D10 F1: 2 列、`E`/`e`、小数点の有無。両方なら 商品コード → JANコード の順
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        SHAPE_HEADER,
        &[
            "4.90123E+12,指数の商品コード,1,500,300,10,4901234567887",
            "5E+12,小数点なし,1,500,300,10,4901234567887",
            "EXP-OWN,指数のJAN,1,500,300,10,4.90123e+12",
            "4.9E+12,両方,1,500,300,10,4.9E+12",
            "EXP-OK,正しい行,1,500,300,10,",
        ],
    );

    let preview = preview_import(&conn, &csv).unwrap();

    assert_eq!(
        shape_error_rows(&preview),
        vec![
            (2, vec![shape_f1("商品コード", "4.90123E+12")]),
            (3, vec![shape_f1("商品コード", "5E+12")]),
            (4, vec![shape_f1("JANコード", "4.90123e+12")]),
            (
                5,
                vec![
                    shape_f1("商品コード", "4.9E+12"),
                    shape_f1("JANコード", "4.9E+12")
                ]
            ),
        ]
    );
    assert_eq!(valid_codes(&preview), vec!["EXP-OK"]);
    assert!(preview.duplicate_rows.is_empty());
}

#[test]
#[serial]
fn test_preview_import_req104_rejects_13_digit_code_without_jan() {
    // REQ-104 / BIZ-01-D10 F2: 13 桁ちょうどの数字の商品コードで JANコード が空。列が無いときも
    let (_dir, conn) = setup_test_db();
    for (header, rows) in [
        (
            SHAPE_HEADER,
            [
                "4901234567887,JANが空,1,500,300,10,",
                "F2-OK,正しい行,1,500,300,10,",
            ],
        ),
        (
            "商品コード,商品名,部門ID,売価,原価,税率",
            [
                "4901234567887,JANの列なし,1,500,300,10",
                "F2-OK,正しい行,1,500,300,10",
            ],
        ),
    ] {
        let preview = preview_import(&conn, &make_csv(header, &rows)).unwrap();
        assert_eq!(
            shape_error_rows(&preview),
            vec![(2, vec![shape_f2("4901234567887")])],
            "{header}"
        );
        assert_eq!(valid_codes(&preview), vec!["F2-OK"], "{header}");
    }
}

#[test]
#[serial]
fn test_preview_import_req104_validates_jan_shape_and_check_digit() {
    // REQ-104 / BIZ-01-D10 F3・F4: BIZ-01-D1 の validator を共有し、文は CSV の文
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        SHAPE_HEADER,
        &[
            "JAN-7,7桁,1,500,300,10,4912345",
            "JAN-12,12桁,1,500,300,10,490123456788",
            "JAN-WIDE,全角,1,500,300,10,４９０１２３４５６７８８７",
            "JAN-CD13,CD誤り13桁,1,500,300,10,4901234567890",
            "JAN-CD8,CD誤り8桁,1,500,300,10,49123457",
            "JAN-OK13,正しい13桁,1,500,300,10,4901234567887",
            "JAN-OK8,正しい8桁,1,500,300,10,49123456",
        ],
    );

    let preview = preview_import(&conn, &csv).unwrap();

    assert_eq!(
        shape_error_rows(&preview),
        vec![
            (2, vec![shape_f3("4912345")]),
            (3, vec![shape_f3("490123456788")]),
            (4, vec![shape_f3("４９０１２３４５６７８８７")]),
            (5, vec![shape_f4("4901234567890")]),
            (6, vec![shape_f4("49123457")]),
        ]
    );
    assert_eq!(valid_codes(&preview), vec!["JAN-OK13", "JAN-OK8"]);
}

#[test]
#[serial]
fn test_preview_import_req104_shape_check_applies_to_overwrite_candidates() {
    // REQ-104 / 30 §4.8 手順 4: 形の検査は重複の分類より前なので上書きの候補の行にも当たる。
    // 13 桁の数字でない商品の JAN を消す上書きは意図した契約（BIZ-01-D8 の上書きの段）
    let (_dir, mut conn) = setup_test_db();
    let mut req = default_create_request();
    req.jan_code = Some("4901234567887".to_string());
    assert_eq!(
        create_product(&mut conn, req).unwrap().product_code,
        "4901234567887"
    );
    seed_jan_product(&conn, "OWN-NOJAN", None, true);
    seed_jan_product(&conn, "OWN-JAN", Some("49123456"), true);

    let preview = preview_import(
        &conn,
        &make_csv(
            SHAPE_HEADER,
            &[
                "4901234567887,上書きでJANが空,1,500,300,10,",
                "OWN-NOJAN,上書きでCD誤り,1,500,300,10,4901234567890",
                "OWN-JAN,上書きでJANを消す,1,500,300,10,",
            ],
        ),
    )
    .unwrap();
    assert_eq!(
        shape_error_rows(&preview),
        vec![
            (2, vec![shape_f2("4901234567887")]),
            (3, vec![shape_f4("4901234567890")]),
        ]
    );
    assert!(preview.valid_rows.is_empty());
    let duplicates: Vec<&str> = preview
        .duplicate_rows
        .iter()
        .map(|row| row.existing_product_code.as_str())
        .collect();
    assert_eq!(duplicates, vec!["OWN-JAN"]);

    // (c) 同じ JAN の上書きは重複行（同じ商品コードなので別の CSV）
    let same_jan = preview_import(
        &conn,
        &make_csv(
            SHAPE_HEADER,
            &["4901234567887,上書きで同じJAN,1,500,300,10,4901234567887"],
        ),
    )
    .unwrap();
    assert!(same_jan.error_rows.is_empty());
    assert_eq!(same_jan.duplicate_rows.len(), 1);
    assert_eq!(
        same_jan.duplicate_rows[0].existing_product_code,
        "4901234567887"
    );

    // (d) を上書きすると JAN が空になる
    let clear_row = preview.duplicate_rows[0].import_row.clone();
    commit_import(&mut conn, vec![clear_row], vec!["OWN-JAN".to_string()], "").unwrap();
    let cleared = product_repo::find_by_product_code(&conn, "OWN-JAN")
        .unwrap()
        .unwrap();
    assert_eq!(cleared.product.jan_code, None);
}

#[test]
#[serial]
fn test_preview_import_req104_keeps_accepted_code_forms() {
    // REQ-104 / BIZ-01-D10 の「通るもの」。同じ元JAN の 2 行は形では止めず、要採番行として準備へ戻す（30 §4.8、D-188）
    let (_dir, conn) = setup_test_db();
    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード,POS在庫連動";
    let preview = preview_import(
        &conn,
        &make_csv(
            header,
            &[
                "KEEP-OWN,独自コードでJANが空,1,500,300,10,,",
                "4901234567887,同じJAN,1,500,300,10,4901234567887,",
                "KEEP-E8A,8桁JAN,1,500,300,10,49123456,",
                "KEEP-E8B,8桁JAN,1,500,300,10,96385074,",
                "KEEP-STORE,店内コード,1,500,300,10,2000000000039,",
                "KEEP-SHARE-1,共有JAN,1,500,300,10,2000000000046,0",
                "KEEP-SHARE-2,共有JAN,1,500,300,10,2000000000046,0",
                "490123456788,12桁の商品コード,1,500,300,10,,",
                "49012345678870,14桁の商品コード,1,500,300,10,,",
            ],
        ),
    )
    .unwrap();
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    assert_eq!(
        valid_codes(&preview),
        vec![
            "KEEP-OWN",
            "4901234567887",
            "KEEP-E8A",
            "KEEP-E8B",
            "KEEP-STORE",
            "490123456788",
            "49012345678870",
        ]
    );
    assert_eq!(preview.needs_number_lines, vec![7, 8]);

    // 13 桁の数字の商品コードに違う正しい JAN（同じ商品コードなので別の CSV）
    let other_jan = preview_import(
        &conn,
        &make_csv(
            header,
            &["4901234567887,違う正しいJAN,1,500,300,10,4901234567894,"],
        ),
    )
    .unwrap();
    assert!(
        other_jan.error_rows.is_empty(),
        "{:?}",
        other_jan.error_rows
    );
    assert_eq!(valid_codes(&other_jan), vec!["4901234567887"]);
}

#[test]
#[serial]
fn test_preview_import_req907_rejects_plu_target_synonyms_and_invalid_values() {
    let (_dir, conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード,PLU対象",
        &[
            // 元JAN は行ごとに別（同じ元JAN の行は要採番行になり、PLU対象の値の検査の対照にならない。30 §4.8）
            "PLU-C3-TRUE,true値,1,500,300,10,2000000000039,true",
            "PLU-C3-YES,はい値,1,500,300,10,2000000000015,はい",
            "PLU-C3-TWO,2値,1,500,300,10,2000000000022,2",
            "PLU-C3-TRIM,trim値,1,500,300,10,2000000000046, 1 ",
        ],
    );

    let result = preview_import(&conn, &csv).unwrap();
    assert_eq!(result.error_rows.len(), 3);
    assert_eq!(result.valid_rows.len(), 1);
    assert_eq!(result.valid_rows[0].plu_target, Some(true));
    for row in result.error_rows {
        assert!(row
            .errors
            .iter()
            .any(|error| error.contains("PLU対象の値が不正です")));
    }
}

// ===== commit_import テスト =====

fn make_import_row(product_code: &str, name: &str) -> ImportRow {
    ImportRow {
        line_no: 1,
        product_code: product_code.to_string(),
        name: name.to_string(),
        department_id: 1,
        selling_price: 500,
        cost_price_centi: 30_000, // CSV の原価 300 円と同じ値（1/100 円）
        tax_rate: "10".to_string(),
        stock_unit: None,
        initial_stock: None,
        jan_code: None,
        maker_code: None,
        supplier_id: None,
        pos_stock_sync: None,
        plu_target: None,
        instore_code: None,
        warnings: Vec::new(),
    }
}

#[test]
#[serial]
fn test_commit_import_req104_all_new() {
    // REQ-104: 一括インポート — 全行新規登録
    // BIZ-01 §4.8: 全行新規登録
    let (_dir, mut conn) = setup_test_db();
    let rows = vec![
        make_import_row("CI-001", "商品A"),
        make_import_row("CI-002", "商品B"),
    ];
    let result = commit_import(&mut conn, rows, vec![], "").unwrap();
    assert_eq!(result.created_count, 2);
    assert_eq!(result.updated_count, 0);

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE product_code LIKE 'CI-%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 2);
}

#[test]
#[serial]
fn test_commit_import_req104_missing_or_empty_stock_unit_defaults_to_pcs() {
    let (_dir, mut conn) = setup_test_db();
    let missing_csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &["SU-MISSING,欠落単位,1,500,300,10"],
    );
    let empty_csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,在庫単位",
        &["SU-EMPTY,空単位,1,500,300,10,"],
    );
    let mut rows = preview_import(&conn, &missing_csv).unwrap().valid_rows;
    rows.extend(preview_import(&conn, &empty_csv).unwrap().valid_rows);

    commit_import(&mut conn, rows, vec![], "").unwrap();
    let units: Vec<String> = {
        let mut stmt = conn
                .prepare(
                    "SELECT stock_unit FROM products WHERE product_code LIKE 'SU-%' ORDER BY product_code",
                )
                .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(units, vec!["pcs", "pcs"]);
}

const UNIT_CSV_HEADERS: &str = "商品コード,商品名,部門ID,売価,原価,税率,在庫単位,初期在庫";

/// `在庫単位,初期在庫` の組を 1 行ずつの CSV にして preview する（商品コードは `{prefix}-{行番号}`）
fn preview_unit_rows(conn: &DbConnection, prefix: &str, cells: &[&str]) -> ImportPreview {
    let rows: Vec<String> = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| format!("{prefix}-{index},合成の商品,1,500,300,10,{cell}"))
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    preview_import(conn, &make_csv(UNIT_CSV_HEADERS, &rows)).unwrap()
}

/// 商品・価格の履歴・変動・操作ログが変わらないことの比較に使う
fn import_side_effects(conn: &DbConnection) -> (Vec<String>, i64, i64, i64) {
    let mut statement = conn
        .prepare(
            "SELECT product_code || '|' || name || '|' || selling_price || '|' || cost_price_centi
                        || '|' || stock_quantity || '|' || stock_unit
                 FROM products ORDER BY product_code",
        )
        .unwrap();
    let products = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<Vec<String>, _>>()
        .unwrap();
    let count = |table: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    };
    (
        products,
        count("price_history"),
        count("inventory_movements"),
        count("operation_logs"),
    )
}

fn assert_commit_rejected(
    conn: &mut DbConnection,
    rows: Vec<ImportRow>,
    overwrite_codes: &[&str],
    expected_message: &str,
) {
    let before = import_side_effects(conn);
    let overwrite_codes = overwrite_codes
        .iter()
        .map(|code| code.to_string())
        .collect();
    let result = commit_import(conn, rows, overwrite_codes, "");
    assert!(
        matches!(result, Err(BizError::ValidationFailed(ref message)) if message.starts_with(expected_message)),
        "{expected_message}: {result:?}"
    );
    assert_eq!(import_side_effects(conn), before, "{expected_message}");
}

fn product_stock_and_unit(conn: &DbConnection, product_code: &str) -> (i64, String) {
    conn.query_row(
        "SELECT stock_quantity, stock_unit FROM products WHERE product_code = ?1",
        [product_code],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

#[test]
#[serial]
fn test_commit_import_req104_nonempty_invalid_stock_unit_rolls_back() {
    // REQ-104 / SPEC-UNIT-D10 / BIZ-01-D8: 一覧に無い単位は preview の行の error。
    // preview を通さない commit は ValidationFailed で TX 全体を戻す
    let (_dir, mut conn) = setup_test_db();
    let preview = preview_unit_rows(&conn, "SU", &["kg,25.155", "pcs,1"]);
    assert_eq!(preview.valid_rows.len(), 1, "他の行は valid");
    assert_eq!(preview.error_rows.len(), 1);
    // 単位が決まらない行の初期在庫は読まない（error は単位の 1 つだけ）
    assert_eq!(
        preview.error_rows[0].errors,
        vec!["在庫単位が正しくありません: kg".to_string()]
    );

    let mut invalid = make_import_row("SU-KG", "不正単位");
    invalid.stock_unit = Some("kg".to_string());
    assert_commit_rejected(
        &mut conn,
        vec![make_import_row("SU-OK", "同じ取込みの行"), invalid],
        &[],
        "在庫単位が正しくありません: kg",
    );
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE product_code IN ('SU-KG', 'SU-OK')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
#[serial]
fn test_preview_import_req104_stock_unit_code_and_label_normalized() {
    // REQ-104 / SPEC-UNIT-D10 / BIZ-01-D8（X12）: code か表示の語を code に正規化する。空は None
    let (_dir, mut conn) = setup_test_db();
    let preview = preview_unit_rows(&conn, "UL", &["玉,", " m ,", "pcs,", "セット,", ","]);
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    let units: Vec<Option<&str>> = preview
        .valid_rows
        .iter()
        .map(|row| row.stock_unit.as_deref())
        .collect();
    assert_eq!(
        units,
        vec![Some("ball"), Some("m"), Some("pcs"), Some("set"), None]
    );
    // 10 個の code と 10 個の表示の語がすべて通る
    let labels = [
        ("pcs", "個"),
        ("sheet", "枚"),
        ("hon", "本"),
        ("bag", "袋"),
        ("box", "箱"),
        ("kumi", "組"),
        ("set", "セット"),
        ("ball", "玉"),
        ("cho", "丁"),
        ("m", "m"),
    ];
    for (code, label) in labels {
        for cell in [code, label] {
            let preview = preview_unit_rows(&conn, "UL12", &[&format!("{cell},")]);
            assert_eq!(
                preview.valid_rows[0].stock_unit.as_deref(),
                Some(code),
                "{cell}"
            );
        }
    }

    // commit: 正規化した code で入り、空は pcs
    commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
    assert_eq!(product_stock_and_unit(&conn, "UL-0").1, "ball");
    assert_eq!(product_stock_and_unit(&conn, "UL-4").1, "pcs");
}

#[test]
#[serial]
fn test_preview_import_req104_initial_stock_in_meters_for_m_rows() {
    // REQ-104 / SPEC-UNIT-D3 / BIZ-01-D8（X3）: m の行だけ初期在庫を m の数として cm にする
    let (_dir, mut conn) = setup_test_db();
    let accepted = [
        ("m,25", 2500),
        ("m,26.15", 2615),
        ("m,0", 0),
        ("m,0.05", 5),
        ("m,1.15", 115), // f64 で掛けると 114
        ("m,9999999.99", 999_999_999),
        ("pcs,25", 25),
        (",25", 25),
        ("pcs,999999999", 999_999_999),
        ("pcs,0", 0),
    ];
    let cells: Vec<&str> = accepted.iter().map(|(cell, _)| *cell).collect();
    let preview = preview_unit_rows(&conn, "IM", &cells);
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    let stocks: Vec<Option<i64>> = preview
        .valid_rows
        .iter()
        .map(|row| row.initial_stock)
        .collect();
    let expected: Vec<Option<i64>> = accepted.iter().map(|(_, cm)| Some(*cm)).collect();
    assert_eq!(stocks, expected);

    let rejected = [
        ("m,10000000", "在庫数が大きすぎます"),
        ("m,25.155", "初期在庫の値が不正です: '25.155'"),
        ("m,-1", "初期在庫の値が不正です: '-1'"),
        ("m,1e2", "初期在庫の値が不正です: '1e2'"),
        ("m,.5", "初期在庫の値が不正です: '.5'"),
        ("m,1.", "初期在庫の値が不正です: '1.'"),
        ("pcs,25.5", "初期在庫の値が不正です: '25.5'"),
        (",25.5", "初期在庫の値が不正です: '25.5'"),
        ("pcs,-1", "初期在庫の値が不正です: '-1'"),
        ("pcs,1000000000", "在庫数が大きすぎます"),
    ];
    let mut cells: Vec<&str> = rejected.iter().map(|(cell, _)| *cell).collect();
    cells.push("pcs,3");
    let preview = preview_unit_rows(&conn, "IR", &cells);
    assert_eq!(preview.valid_rows.len(), 1, "他の行は valid");
    let errors: Vec<Vec<String>> = preview
        .error_rows
        .iter()
        .map(|row| row.errors.clone())
        .collect();
    let expected: Vec<Vec<String>> = rejected
        .iter()
        .map(|(_, message)| vec![message.to_string()])
        .collect();
    assert_eq!(errors, expected);

    // commit: m の 25 は在庫 2500 cm で入る
    let preview = preview_unit_rows(&conn, "IC", &["m,25", "pcs,25"]);
    commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();
    assert_eq!(
        product_stock_and_unit(&conn, "IC-0"),
        (2500, "m".to_string())
    );
    assert_eq!(
        product_stock_and_unit(&conn, "IC-1"),
        (25, "pcs".to_string())
    );
}

#[test]
#[serial]
fn test_commit_import_req104_revalidates_initial_stock_of_new_rows() {
    // REQ-104 / BIZ-01-D8（X3）: commit は preview を信頼せず、新規の行の初期在庫を 0 以上で上限までと確かめる
    let (_dir, mut conn) = setup_test_db();
    for (stock, message) in [
        (-1, "初期在庫の値が不正です: '-1'"),
        (1_000_000_000, "在庫数が大きすぎます"),
    ] {
        let mut bad = make_import_row("IS-BAD", "初期在庫が範囲外");
        bad.initial_stock = Some(stock);
        let mut good = make_import_row("IS-GOOD", "同じ取込みの行");
        good.initial_stock = Some(5);
        assert_commit_rejected(&mut conn, vec![good, bad], &[], message);
    }
    let mut edge = make_import_row("IS-EDGE", "上限の端");
    edge.initial_stock = Some(999_999_999);
    commit_import(&mut conn, vec![edge], vec![], "").unwrap();
    assert_eq!(product_stock_and_unit(&conn, "IS-EDGE").0, 999_999_999);
}

#[test]
#[serial]
fn test_import_req104_overwrite_rejects_cross_kind_stock_unit() {
    // REQ-104 / SPEC-UNIT-D2 / BIZ-01-D8（X12）: 上書きで種類をまたぐ単位の変更は拒む。
    // preview は行の error、commit は再検証する（長さの単位は m だけ。CSV の cm は行の error: Matrix U4）
    let (_dir, mut conn) = setup_test_db();
    let mut existing = make_import_row("OU-M", "合成の反物");
    existing.stock_unit = Some("m".to_string());
    commit_import(&mut conn, vec![existing], vec![], "").unwrap();
    // 在庫 100 cm は入庫の明細（数量 100・原価 333 円〈33300〉）から。単位が変わると、この明細の金額の意味も変わる
    let received = crate::biz::inventory_service::create_receiving(
        &mut conn,
        serde_json::from_value(serde_json::json!({
            "idempotency_key": "ou-m-receiving",
            "supplier_id": null,
            "receiving_date": "2026-10-01",
            "note": null,
            "items": [{"product_code": "OU-M", "quantity": 100, "cost_price_centi": 33300}],
        }))
        .unwrap(),
    )
    .unwrap();
    let line_cost = |conn: &DbConnection| -> String {
        crate::biz::inventory_service::get_receiving_record(conn, received.record_id)
            .unwrap()
            .items[0]
            .line_cost_centi
            .clone()
    };
    assert_eq!(line_cost(&conn), "33300");

    let csv = make_csv(
        UNIT_CSV_HEADERS,
        &[
            "OU-M,合成の反物,1,500,300,10,玉,",
            "OU-NEW,合成の商品,1,500,300,10,玉,",
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(preview.valid_rows.len(), 1, "他の行は valid");
    assert!(preview.duplicate_rows.is_empty());
    assert_eq!(
        preview.error_rows[0].errors,
        vec!["在庫単位は個数の単位どうしでだけ変えられます（登録: m、CSV: 玉）".to_string()]
    );

    // 個数の商品を m で読む行も行の error
    commit_import(
        &mut conn,
        vec![make_import_row("OU-PCS", "合成の糸")],
        vec![],
        "",
    )
    .unwrap();
    let csv = make_csv(UNIT_CSV_HEADERS, &["OU-PCS,合成の糸,1,500,300,10,m,"]);
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.duplicate_rows.is_empty());
    let errors: Vec<Vec<String>> = preview
        .error_rows
        .iter()
        .map(|row| row.errors.clone())
        .collect();
    assert_eq!(
        errors,
        vec![vec![
            "在庫単位は個数の単位どうしでだけ変えられます（登録: 個、CSV: m）".to_string()
        ]]
    );

    // preview を通さない wire
    let mut changed = make_import_row("OU-M", "合成の反物");
    changed.stock_unit = Some("ball".to_string());
    assert_commit_rejected(
        &mut conn,
        vec![make_import_row("OU-OTHER", "同じ取込みの行"), changed],
        &["OU-M"],
        "在庫単位は個数の単位どうしでだけ変えられます（登録: m、CSV: ball）",
    );
    assert_eq!(
        product_stock_and_unit(&conn, "OU-M"),
        (100, "m".to_string())
    );
    assert_eq!(line_cost(&conn), "33300");

    // 同じ単位と空の上書きは成功し、単位は m のまま。上書きは初期在庫を使わない
    for (unit_cell, stock_cell) in [("m", "5"), ("", "")] {
        let csv = make_csv(
            UNIT_CSV_HEADERS,
            &[&format!(
                "OU-M,上書きの後,1,600,300,10,{unit_cell},{stock_cell}"
            )],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let rows: Vec<ImportRow> = preview
            .duplicate_rows
            .into_iter()
            .map(|row| row.import_row)
            .collect();
        let result = commit_import(&mut conn, rows, vec!["OU-M".to_string()], "").unwrap();
        assert_eq!(result.updated_count, 1);
        assert_eq!(
            product_stock_and_unit(&conn, "OU-M"),
            (100, "m".to_string())
        );
    }

    // 上書きの行の初期在庫も preview は新規の行と同じ規則で読む（負は行の error）
    let csv = make_csv(UNIT_CSV_HEADERS, &["OU-M,上書きの後,1,600,300,10,,-1"]);
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(
        preview.error_rows[0].errors,
        vec!["初期在庫の値が不正です: '-1'".to_string()]
    );
    // commit は上書きの行の初期在庫を読まない
    let mut ignored = make_import_row("OU-M", "上書きの後");
    ignored.initial_stock = Some(-1);
    commit_import(&mut conn, vec![ignored], vec!["OU-M".to_string()], "").unwrap();
    assert_eq!(
        product_stock_and_unit(&conn, "OU-M"),
        (100, "m".to_string())
    );
}

/// 商品 CSV の上書きの test 用に、単位 `unit` の商品を新規の行で作る
fn commit_unit_product(conn: &mut DbConnection, code: &str, unit: &str) {
    let mut row = make_import_row(code, "合成の商品");
    row.stock_unit = Some(unit.to_string());
    commit_import(conn, vec![row], vec![], "").unwrap();
}

fn product_plu_dirty(conn: &DbConnection, code: &str) -> bool {
    product_repo::find_by_product_code(conn, code)
        .unwrap()
        .unwrap()
        .product
        .plu_dirty
}

/// product_update のログの (summary, detail_json) を古い順に返す
fn product_update_logs(conn: &DbConnection) -> Vec<(String, Option<serde_json::Value>)> {
    let mut statement = conn
        .prepare(
            "SELECT summary, detail_json FROM operation_logs
                 WHERE operation_type = 'product_update' ORDER BY id",
        )
        .unwrap();
    statement
        .query_map([], |row| {
            let detail: Option<String> = row.get(1)?;
            Ok((
                row.get(0)?,
                detail.map(|detail| serde_json::from_str(&detail).unwrap()),
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
#[serial]
fn test_preview_import_req104_overwrite_allows_count_unit_change() {
    // REQ-104 / SPEC-UNIT-D2 / BIZ-01-D8: 個数の単位どうしの上書きは重複行になる（語でも code でも）。preview は書かない
    let (_dir, mut conn) = setup_test_db();
    commit_unit_product(&mut conn, "OC-PCS", "pcs");
    for cell in ["玉", "ball"] {
        let csv = make_csv(
            UNIT_CSV_HEADERS,
            &[&format!("OC-PCS,合成の商品,1,500,300,10,{cell},")],
        );
        let preview = preview_import(&conn, &csv).unwrap();
        assert!(
            preview.error_rows.is_empty(),
            "{cell}: {:?}",
            preview.error_rows
        );
        assert_eq!(preview.duplicate_rows.len(), 1, "{cell}");
        assert_eq!(
            preview.duplicate_rows[0].import_row.stock_unit.as_deref(),
            Some("ball"),
            "{cell}"
        );
        assert_eq!(
            product_stock_and_unit(&conn, "OC-PCS").1,
            "pcs",
            "preview は書かない"
        );
    }
}

#[test]
#[serial]
fn test_commit_import_req104_overwrite_revalidates_stock_unit_wire() {
    // REQ-104 / BIZ-01-D8: commit は上書きの行の単位を再検証し、外れれば TX 全体を戻す（前の正しい行・ログも残らない）
    let (_dir, mut conn) = setup_test_db();
    commit_unit_product(&mut conn, "RV-PCS", "pcs");
    commit_unit_product(&mut conn, "RV-M", "m");
    commit_unit_product(&mut conn, "RV-OK", "pcs");
    for (code, unit, message) in [
            (
                "RV-PCS",
                "m",
                "在庫単位は個数の単位どうしでだけ変えられます（登録: 個、CSV: m）",
            ),
            // 外した単位の code は preview と同じ直し方の文（retired_stock_unit_hint、Matrix U4）
            (
                "RV-M",
                "cm",
                "在庫単位が正しくありません: cm（長さは m で入れてください。初期在庫も m の数〈cm の数を 100 で割る〉にしてください）",
            ),
            ("RV-PCS", "kg", "在庫単位が正しくありません: kg"),
        ] {
            let mut good = make_import_row("RV-OK", "合成の商品");
            good.stock_unit = Some("ball".to_string());
            let mut bad = make_import_row(code, "合成の商品");
            bad.stock_unit = Some(unit.to_string());
            assert_commit_rejected(
                &mut conn,
                vec![make_import_row("RV-NEW", "同じ取込みの新規"), good, bad],
                &["RV-OK", code],
                message,
            );
            assert!(product_update_logs(&conn).is_empty(), "{message}");
        }
    assert_eq!(product_stock_and_unit(&conn, "RV-OK").1, "pcs");
    assert!(product_repo::find_by_product_code(&conn, "RV-NEW")
        .unwrap()
        .is_none());
}

#[test]
#[serial]
fn test_commit_import_req104_unit_only_overwrite_keeps_plu_dirty() {
    // REQ-104 / BIZ-01-D8: 単位だけの上書きは plu_dirty を変えない（0 は 0、1 は 1）。任意列が無い・空の CSV でも同じ
    let (_dir, mut conn) = setup_test_db();
    let headers = [
            "商品コード,商品名,部門ID,売価,原価,税率,在庫単位".to_string(),
            "商品コード,商品名,部門ID,売価,原価,税率,在庫単位,JANコード,メーカー品番,取引先ID,POS在庫連動,PLU対象"
                .to_string(),
        ];
    for (header_index, headers) in headers.iter().enumerate() {
        for initial in [false, true] {
            let code = format!("UO-{header_index}-{initial}");
            commit_unit_product(&mut conn, &code, "pcs");
            product_repo::update_product(
                &conn,
                &code,
                &ProductUpdates {
                    plu_target: Some(true),
                    plu_dirty: Some(initial),
                    ..Default::default()
                },
            )
            .unwrap();
            let extra = if header_index == 0 { "" } else { ",,,,," };
            let csv = make_csv(
                headers,
                &[&format!("{code},合成の商品,1,500,300,10,玉{extra}")],
            );
            let preview = preview_import(&conn, &csv).unwrap();
            assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
            let rows: Vec<ImportRow> = preview
                .duplicate_rows
                .into_iter()
                .map(|row| row.import_row)
                .collect();
            assert_eq!(rows.len(), 1);
            commit_import(&mut conn, rows, vec![code.clone()], "").unwrap();
            assert_eq!(product_stock_and_unit(&conn, &code).1, "ball", "{code}");
            assert_eq!(product_plu_dirty(&conn, &code), initial, "{code}");
        }
    }
}

#[test]
#[serial]
fn test_commit_import_req104_overwrite_with_other_changes_sets_plu_dirty() {
    // REQ-104 / BIZ-01-D8・§4.9 手順 2 d.: 単位と他の 1 列が変わる上書き、単位が空・同じ上書きは plu_dirty=1
    let (_dir, mut conn) = setup_test_db();
    let supplier = seed_named_supplier(&conn, "合成の取引先");
    let other_supplier = seed_named_supplier(&conn, "別の取引先");
    let supplier = supplier.to_string();
    let other_supplier = other_supplier.to_string();
    // 登録と同じ値の列（在庫単位の他）: 商品名・部門・売価・原価・税率・在庫単位・JAN・メーカー品番・取引先・在庫連動・PLU対象
    let cases: [(&str, usize, &str); 12] = [
        ("JAN", 7, ""),
        ("商品名", 1, "別の名前"),
        ("部門", 2, "2"),
        ("売価", 3, "600"),
        ("原価", 4, "350"),
        ("税率", 5, "8"),
        ("取引先", 9, other_supplier.as_str()),
        ("メーカー品番", 8, "MK-2"),
        ("在庫連動", 10, "0"),
        ("PLU対象", 11, "1"),
        ("(b) 単位が空", 6, ""),
        ("(c) 単位が同じで売価が違う", 3, "600"),
    ];
    let mut lines = Vec::new();
    let mut codes = Vec::new();
    for (index, (label, column, value)) in cases.iter().enumerate() {
        let code = format!("OD-{index}");
        let jan = synthetic_ean13_req907(910 + index as u64);
        let mut row = make_import_row(&code, "合成の商品");
        row.jan_code = Some(jan.clone());
        row.maker_code = Some("MK-1".to_string());
        row.supplier_id = Some(supplier.parse().unwrap());
        row.pos_stock_sync = Some(true);
        row.plu_target = Some(false);
        commit_import(&mut conn, vec![row], vec![], "").unwrap();
        product_repo::update_product(
            &conn,
            &code,
            &ProductUpdates {
                plu_dirty: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        let mut cells = vec![
            code.clone(),
            "合成の商品".to_string(),
            "1".to_string(),
            "500".to_string(),
            "300".to_string(),
            "10".to_string(),
            "玉".to_string(),
            jan,
            "MK-1".to_string(),
            supplier.clone(),
            "1".to_string(),
            "0".to_string(),
        ];
        cells[*column] = value.to_string();
        if label.starts_with("(c)") {
            cells[6] = "個".to_string();
        }
        lines.push(cells.join(","));
        codes.push(code);
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,在庫単位,JANコード,メーカー品番,取引先ID,POS在庫連動,PLU対象",
            &lines,
        );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    let rows: Vec<ImportRow> = preview
        .duplicate_rows
        .into_iter()
        .map(|row| row.import_row)
        .collect();
    assert_eq!(rows.len(), cases.len());
    commit_import(&mut conn, rows, codes.clone(), "").unwrap();
    for ((label, _, _), code) in cases.iter().zip(&codes) {
        assert!(
            product_plu_dirty(&conn, code),
            "{label}: plu_dirty=1 になるべき"
        );
    }
}

#[test]
#[serial]
fn test_commit_import_req104_overwrite_logs_stock_unit_change_per_product() {
    // REQ-104 / BIZ-01-D7・D8: 単位を変えた商品ごとに TX の中で product_update を 1 行（key は stock_unit だけ）
    let (_dir, mut conn) = setup_test_db();
    for code in ["LG-A", "LG-B", "LG-C"] {
        commit_unit_product(&mut conn, code, "pcs");
    }
    let mut a = make_import_row("LG-A", "合成の商品");
    a.stock_unit = Some("ball".to_string());
    let mut b = make_import_row("LG-B", "改名した商品");
    b.stock_unit = Some("bag".to_string());
    let c = make_import_row("LG-C", "名前だけ変えた商品");
    commit_import(
        &mut conn,
        vec![a, b, c],
        vec!["LG-A".to_string(), "LG-B".to_string(), "LG-C".to_string()],
        "",
    )
    .unwrap();
    assert_eq!(
        product_update_logs(&conn),
        vec![
            (
                "商品を更新しました: LG-A".to_string(),
                Some(serde_json::json!({"stock_unit": {"old": "pcs", "new": "ball"}}))
            ),
            (
                "商品を更新しました: LG-B".to_string(),
                Some(serde_json::json!({"stock_unit": {"old": "pcs", "new": "bag"}}))
            ),
        ]
    );
    let imports: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'product_import'
                 AND summary = '商品一括インポート: 新規0件、更新3件'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(imports, 1, "件数の要約のログは今のまま");
}

#[test]
#[serial]
fn test_commit_import_req104_overwrite_log_failure_rolls_back_all() {
    // REQ-104 / BIZ-01-D8: 上書きの product_update のログの INSERT が失敗すると TX 全体が戻る
    let (_dir, mut conn) = setup_test_db();
    commit_unit_product(&mut conn, "LF-PCS", "pcs");
    conn.execute_batch(
        "CREATE TRIGGER fail_product_update_log
             BEFORE INSERT ON operation_logs
             WHEN NEW.operation_type = 'product_update'
             BEGIN SELECT RAISE(ABORT, 'synthetic operation log failure'); END;",
    )
    .unwrap();
    let before = import_side_effects(&conn);
    let mut changed = make_import_row("LF-PCS", "合成の商品");
    changed.stock_unit = Some("ball".to_string());
    let result = commit_import(
        &mut conn,
        vec![make_import_row("LF-NEW", "同じ取込みの新規"), changed],
        vec!["LF-PCS".to_string()],
        "",
    );
    assert!(result.is_err(), "{result:?}");
    assert_eq!(import_side_effects(&conn), before);
    assert_eq!(product_stock_and_unit(&conn, "LF-PCS").1, "pcs");
    assert!(product_repo::find_by_product_code(&conn, "LF-NEW")
        .unwrap()
        .is_none());
}

#[test]
#[serial]
fn test_import_req104_price_limits_in_preview_and_commit() {
    // REQ-104 / 共通規則 (a)（X5・X6）/ BIZ-01-D8 / Matrix C3: 売価は 0 以上 999999、原価は 0 以上 999999.99 円（99999999）。commit は新規と上書きの全行を再検証する
    let (_dir, mut conn) = setup_test_db();
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率",
        &[
            "PL-EDGE,上限の端,1,999999,999999.99,10",
            "PL-SELL,売価が外,1,1000000,300,10",
            "PL-COST,原価が外,1,500,1000000,10",
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(preview.valid_rows.len(), 1);
    let errors: Vec<Vec<String>> = preview
        .error_rows
        .iter()
        .map(|row| row.errors.clone())
        .collect();
    assert_eq!(
        errors,
        vec![
            vec!["売価が大きすぎます".to_string()],
            vec!["原価が大きすぎます".to_string()]
        ]
    );
    commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap();

    let with_prices = |code: &str, selling_price: i64, cost_price_centi: i64| ImportRow {
        selling_price,
        cost_price_centi,
        ..make_import_row(code, "再検証の行")
    };
    // (i) 新規の行 (ii)〜(v) 上書きの行。どれも同じ取込みのほかの行を含めて何も変わらない
    for (code, selling_price, cost_price_centi, overwrite, message) in [
        ("PL-NEW", 1_000_000, 300, false, "売価が大きすぎます"),
        ("PL-NEW", 500, 100_000_000, false, "原価が大きすぎます"),
        ("PL-NEW", -1, 300, false, "売価は0以上で入力してください"),
        ("PL-NEW", 500, -1, false, "原価は0以上で入力してください"),
        ("PL-EDGE", 1_000_000, 300, true, "売価が大きすぎます"),
        ("PL-EDGE", 500, 100_000_000, true, "原価が大きすぎます"),
        ("PL-EDGE", -1, 300, true, "売価は0以上で入力してください"),
        ("PL-EDGE", 500, -1, true, "原価は0以上で入力してください"),
    ] {
        let overwrite_codes: &[&str] = if overwrite { &["PL-EDGE"] } else { &[] };
        assert_commit_rejected(
            &mut conn,
            vec![
                make_import_row("PL-OTHER", "同じ取込みの行"),
                with_prices(code, selling_price, cost_price_centi),
            ],
            overwrite_codes,
            message,
        );
    }

    // 上書きの行の上限の端は成功して保存される
    commit_import(
        &mut conn,
        vec![with_prices("PL-EDGE", 999_999, 99_999_999)],
        vec!["PL-EDGE".to_string()],
        "",
    )
    .unwrap();
    let prices: (i64, i64) = conn
        .query_row(
            "SELECT selling_price, cost_price_centi FROM products WHERE product_code = 'PL-EDGE'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(prices, (999_999, 99_999_999));
}

#[test]
#[serial]
fn test_import_req104_cost_column_parses_two_decimals() {
    // REQ-104 / SPEC-UNIT-D5・D10 / Y2 / Matrix C7: 原価は小数 2 桁までの円を浮動小数を通さず 1/100 円にする
    let (_dir, conn) = setup_test_db();
    let accepted = [
        ("83.33", 8333),
        ("1000", 100_000),
        ("0", 0),
        ("0.5", 50),
        ("0.29", 29), // f64 で掛けると 28
        ("999999.99", 99_999_999),
    ];
    let format_error = "原価は0以上で、小数は2桁までで入力してください";
    let rejected = [
        ("83.333", format_error),
        ("1e3", format_error),
        ("+5", format_error),
        (".5", format_error),
        ("5.", format_error),
        ("", format_error),
        ("-1", "原価は0以上で入力してください"),
        ("-0", "原価は0以上で入力してください"),
        ("1000000", "原価が大きすぎます"),
        ("99999999999999999999", "原価が大きすぎます"),
    ];
    let rows: Vec<String> = accepted
        .iter()
        .map(|(cost, _)| *cost)
        .chain(rejected.iter().map(|(cost, _)| *cost))
        .enumerate()
        .map(|(index, cost)| format!("C7-{index:02},合成の商品,1,500,{cost},10"))
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let preview = preview_import(
        &conn,
        &make_csv("商品コード,商品名,部門ID,売価,原価,税率", &rows),
    )
    .unwrap();
    let costs: Vec<i64> = preview
        .valid_rows
        .iter()
        .map(|row| row.cost_price_centi)
        .collect();
    assert_eq!(
        costs,
        accepted.iter().map(|(_, centi)| *centi).collect::<Vec<_>>()
    );
    let errors: Vec<Vec<String>> = preview
        .error_rows
        .iter()
        .map(|row| row.errors.clone())
        .collect();
    assert_eq!(
        errors,
        rejected
            .iter()
            .map(|(_, message)| vec![message.to_string()])
            .collect::<Vec<_>>()
    );
}

#[test]
#[serial]
fn test_import_req104_stock_unit_accepts_ten_codes_and_words() {
    // REQ-104 / SPEC-UNIT-D10・D-128 / Matrix U4: 10 個の code と語は通り、外した巻・cm は直し方を添えた行の error
    let (_dir, conn) = setup_test_db();
    let ten = [
        "pcs",
        "個",
        "sheet",
        "枚",
        "hon",
        "本",
        "bag",
        "袋",
        "box",
        "箱",
        "kumi",
        "組",
        "set",
        "セット",
        "ball",
        "玉",
        "cho",
        "丁",
        "m",
    ];
    let cells: Vec<String> = ten.iter().map(|unit| format!("{unit},")).collect();
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    let preview = preview_unit_rows(&conn, "U4OK", &cells);
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    assert_eq!(preview.valid_rows.len(), ten.len());

    let preview = preview_unit_rows(&conn, "U4NG", &["cm,130", "巻,3", "roll,3", "kg,3"]);
    let errors: Vec<Vec<String>> = preview
        .error_rows
        .iter()
        .map(|row| row.errors.clone())
        .collect();
    assert_eq!(
            errors,
            vec![
                vec!["在庫単位が正しくありません: cm（長さは m で入れてください。初期在庫も m の数〈cm の数を 100 で割る〉にしてください）".to_string()],
                vec!["在庫単位が正しくありません: 巻（巻で数える商品は 個 で入れてください。数は変わりません）".to_string()],
                vec!["在庫単位が正しくありません: roll（巻で数える商品は 個 で入れてください。数は変わりません）".to_string()],
                vec!["在庫単位が正しくありません: kg".to_string()],
            ]
        );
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

#[test]
#[serial]
fn test_commit_import_req104_overwrite() {
    // REQ-104: 一括インポート — 上書き対象の更新
    // BIZ-01 §4.8: 上書き対象の更新
    let (_dir, mut conn) = setup_test_db();
    // 既存商品を作成
    let existing = make_import_row("CO-001", "旧名前");
    commit_import(&mut conn, vec![existing], vec![], "").unwrap();

    // 上書き
    let updated = ImportRow {
        name: "新名前".to_string(),
        selling_price: 999,
        ..make_import_row("CO-001", "新名前")
    };
    let result = commit_import(&mut conn, vec![updated], vec!["CO-001".to_string()], "").unwrap();
    assert_eq!(result.updated_count, 1);
    assert_eq!(result.created_count, 0);

    let name: String = conn
        .query_row(
            "SELECT name FROM products WHERE product_code = 'CO-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(name, "新名前");
}

#[test]
#[serial]
fn test_commit_import_req104_overwrite_preserves_optional_fields() {
    // REQ-104: 一括インポート — 上書き時に任意列未指定は既存値保持
    // BIZ-01 §4.8 R3-2: 上書き時に任意列未指定 → 既存値保持
    let (_dir, mut conn) = setup_test_db();
    // 既存商品を作成（stock_unit="m", supplier_id=None）
    let mut existing = make_import_row("OP-001", "既存商品");
    existing.stock_unit = Some("m".to_string());
    commit_import(&mut conn, vec![existing], vec![], "").unwrap();

    // 上書き: stock_unit/pos_stock_sync は None（変更しない）
    let updated = make_import_row("OP-001", "更新商品"); // stock_unit = None
    commit_import(&mut conn, vec![updated], vec!["OP-001".to_string()], "").unwrap();

    let stock_unit: String = conn
        .query_row(
            "SELECT stock_unit FROM products WHERE product_code = 'OP-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stock_unit, "m", "stock_unit は既存値 'm' が保持されるべき");
}

#[test]
#[serial]
fn test_commit_import_req104_derives_plu_target_like_backfill_and_keeps_on_overwrite() {
    // REQ-104 / REQ-402 / D-189: 新規は元JAN があり販売番号が有効なら PLU 対象化し（有効な JAN-8 も。
    // 旧い「13 桁だけ」は Test Plan plu_defaults で改めた）、上書きでは既存値を保持する。
    let (_dir, mut conn) = setup_test_db();
    let mut valid = make_import_row("IMP-VALID", "有効JAN");
    valid.jan_code = Some("4901234567894".to_string());
    let mut no_jan = make_import_row("IMP-NO-JAN", "JANなし");
    no_jan.jan_code = None;
    // 12 桁と英字の JAN は §4.9 手順 0（BIZ-01-D10 F3）で TX の前に止まる（DB を変えない）
    for jan in ["123456789012", "49012345678A4"] {
        let mut bad = make_import_row("IMP-BAD-JAN", "形の誤ったJAN");
        bad.jan_code = Some(jan.to_string());
        let before = product_count(&conn);
        let result = commit_import(&mut conn, vec![bad], vec![], "");
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref msg)) if *msg == shape_f3(jan)),
            "{result:?}"
        );
        assert_eq!(product_count(&conn), before, "{jan}");
    }
    let mut short = make_import_row("IMP-SHORT", "8桁");
    short.jan_code = Some("96385074".to_string());

    commit_import(&mut conn, vec![valid, no_jan, short], vec![], "").unwrap();

    for (code, expected) in [
        ("IMP-VALID", true),
        ("IMP-NO-JAN", false),
        ("IMP-SHORT", true),
    ] {
        let product = product_repo::find_by_product_code(&conn, code)
            .unwrap()
            .unwrap();
        assert_eq!(product.product.plu_target, expected, "{code}");
    }

    let mut overwrite = make_import_row("IMP-VALID", "有効JAN更新");
    // IMP-SHORT と別の正しい 8 桁（在庫連動の商品どうしで JAN を共有しない。30 の D-118 の節）
    overwrite.jan_code = Some("49123456".to_string());
    commit_import(
        &mut conn,
        vec![overwrite],
        vec!["IMP-VALID".to_string()],
        "",
    )
    .unwrap();

    let overwritten = product_repo::find_by_product_code(&conn, "IMP-VALID")
        .unwrap()
        .unwrap();
    assert!(
        overwritten.product.plu_target,
        "overwrite keeps existing plu_target even when incoming JAN is not targetable"
    );
}

#[test]
#[serial]
fn test_commit_import_req907_blank_plu_target_derives_for_new_and_preserves_overwrite() {
    let (_dir, mut conn) = setup_test_db();
    let mut existing = make_import_row("PLU-C4-KEEP", "既存対象外");
    existing.jan_code = Some("2000000000015".to_string());
    existing.plu_target = Some(false);
    commit_import(&mut conn, vec![existing], vec![], "").unwrap();

    let mut new_default = make_import_row("PLU-C4-NEW", "既定対象");
    new_default.jan_code = Some("2000000000039".to_string());
    // チェックディジットの合わない JAN の行は §4.9 手順 0（BIZ-01-D10）で止まる。
    // should_default_plu_target の互換は test_should_default_plu_target_req907_preserves_invalid_check_digit_compatibility
    let mut overwrite_blank = make_import_row("PLU-C4-KEEP", "空欄上書き");
    overwrite_blank.jan_code = Some("2000000000015".to_string());
    commit_import(
        &mut conn,
        vec![new_default, overwrite_blank],
        vec!["PLU-C4-KEEP".to_string()],
        "",
    )
    .unwrap();

    assert!(
        product_repo::find_by_product_code(&conn, "PLU-C4-NEW")
            .unwrap()
            .unwrap()
            .product
            .plu_target
    );
    assert!(
        !product_repo::find_by_product_code(&conn, "PLU-C4-KEEP")
            .unwrap()
            .unwrap()
            .product
            .plu_target
    );
}

#[test]
#[serial]
fn test_commit_import_req907_applies_explicit_plu_target_and_keeps_old_slot() {
    // REQ-907 / 30 §4.9 手順 2 d.・33 §16.6: 上書きの 1→0 は PLU の枠を変えない（D-117 (1)）
    let (_dir, mut conn) = setup_test_db();
    let old_jan = "2000000000015";
    let new_jan = "2000000000039";

    let mut turn_off = make_import_row("PLU-C5-OFF", "対象解除");
    turn_off.jan_code = Some(old_jan.to_string());
    turn_off.plu_target = Some(true);
    let mut turn_on = make_import_row("PLU-C5-ON", "対象化");
    turn_on.jan_code = Some(new_jan.to_string());
    turn_on.plu_target = Some(false);
    commit_import(&mut conn, vec![turn_off, turn_on], vec![], "").unwrap();
    conn.execute(
            "UPDATE plu_slots SET scanning_code=?1, status='reserved', reserved_at='2026-08-19T00:00:00' WHERE memory_no=217",
            rusqlite::params![old_jan],
        )
        .unwrap();

    let mut off_update = make_import_row("PLU-C5-OFF", "対象解除後");
    off_update.jan_code = Some(old_jan.to_string());
    off_update.plu_target = Some(false);
    let mut on_update = make_import_row("PLU-C5-ON", "対象化後");
    on_update.jan_code = Some(new_jan.to_string());
    on_update.plu_target = Some(true);
    let mut explicit_new_off = make_import_row("PLU-C5-NEW-OFF", "新規対象外");
    explicit_new_off.jan_code = Some("2000000000046".to_string());
    explicit_new_off.plu_target = Some(false);
    commit_import(
        &mut conn,
        vec![off_update, on_update, explicit_new_off],
        vec!["PLU-C5-OFF".to_string(), "PLU-C5-ON".to_string()],
        "",
    )
    .unwrap();

    let off = product_repo::find_by_product_code(&conn, "PLU-C5-OFF")
        .unwrap()
        .unwrap();
    let on = product_repo::find_by_product_code(&conn, "PLU-C5-ON")
        .unwrap()
        .unwrap();
    let new_off = product_repo::find_by_product_code(&conn, "PLU-C5-NEW-OFF")
        .unwrap()
        .unwrap();
    assert!(!off.product.plu_target);
    assert!(on.product.plu_target && on.product.plu_dirty);
    assert!(!new_off.product.plu_target);

    let slot: (String, Option<String>) = conn
        .query_row(
            "SELECT status, scanning_code FROM plu_slots WHERE memory_no=217",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(slot, ("reserved".to_string(), Some(old_jan.to_string())));
}

#[test]
#[serial]
fn test_commit_import_req104_initial_stock_movement() {
    // REQ-104: 一括インポート — initial_stock > 0 → movement記録
    // BIZ-01 §4.8: initial_stock > 0 → movement記録
    let (_dir, mut conn) = setup_test_db();
    let mut row = make_import_row("IM-001", "初期在庫あり");
    row.initial_stock = Some(10);
    commit_import(&mut conn, vec![row], vec![], "").unwrap();

    let qty: i64 = conn
            .query_row(
                "SELECT quantity FROM inventory_movements WHERE product_code = 'IM-001' AND movement_type = 'receiving'",
                [],
                |row| row.get(0),
            )
            .unwrap();
    assert_eq!(qty, 10);
}

#[test]
#[serial]
fn test_commit_import_req104_initial_stock_movement_and_copy_match() {
    // REQ-104 / 30（新規行の初期在庫の movement と求め直し、上書きの行は在庫を変えない）/ Matrix E3
    let (_dir, mut conn) = setup_test_db();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut row = make_import_row("IM-E3", "初期在庫 4");
    row.initial_stock = Some(4);
    commit_import(&mut conn, vec![row], vec![], "").unwrap();
    let expected = ((4, false, None, None), vec![(4, today, 4)]);
    assert_eq!(copy_and_initial_movements(&conn, "IM-E3"), expected);

    // 上書きの行は初期在庫を見ず、在庫も movement も変えない
    let mut row = make_import_row("IM-E3", "上書き");
    row.initial_stock = Some(99);
    commit_import(&mut conn, vec![row], vec!["IM-E3".to_string()], "").unwrap();
    assert_eq!(copy_and_initial_movements(&conn, "IM-E3"), expected);

    let mut row = make_import_row("IM-E3-ZERO", "初期在庫 0");
    row.initial_stock = Some(0);
    commit_import(&mut conn, vec![row], vec![], "").unwrap();
    assert_eq!(
        copy_and_initial_movements(&conn, "IM-E3-ZERO"),
        ((0, false, None, None), vec![])
    );
}

#[test]
#[serial]
fn test_commit_import_req104_active_stocktake() {
    // REQ-104: 一括インポート — 進行中棚卸し → stocktake_item自動追加
    // BIZ-01 §4.8: 進行中棚卸し → stocktake_item自動追加
    let (_dir, mut conn) = setup_test_db();
    // 棚卸しを直接作成
    conn.execute(
        "INSERT INTO stocktakes (started_at, status) VALUES ('2026-10-01T09:00:00', 'in_progress')",
        [],
    )
    .unwrap();

    let row = make_import_row("AS-001", "棚卸し中追加");
    commit_import(&mut conn, vec![row], vec![], "").unwrap();

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stocktake_items WHERE product_code = 'AS-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1, "stocktake_item が自動追加されるべき");
}

#[test]
#[serial]
fn test_commit_import_req104_no_stocktake() {
    // REQ-104: 一括インポート — 棚卸しなし → stocktake_item作成なし
    // BIZ-01 §4.8: 棚卸しなし → stocktake_item作成なし
    let (_dir, mut conn) = setup_test_db();
    let row = make_import_row("NS-001", "棚卸しなし");
    commit_import(&mut conn, vec![row], vec![], "").unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM stocktake_items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
#[serial]
fn test_commit_import_req104_operation_log() {
    // REQ-104: 一括インポート — 操作ログ記録
    // BIZ-01 §4.8: 操作ログ記録
    let (_dir, mut conn) = setup_test_db();
    let row = make_import_row("OL-001", "ログテスト");
    commit_import(&mut conn, vec![row], vec![], "").unwrap();

    let op_type: String = conn
            .query_row(
                "SELECT operation_type FROM operation_logs WHERE operation_type = 'product_import' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
    assert_eq!(op_type, "product_import");
}

#[test]
#[serial]
fn test_commit_import_req104_empty_rows() {
    // REQ-104: 一括インポート — 空配列は created_count=0
    // BIZ-01 §4.8: 空配列
    let (_dir, mut conn) = setup_test_db();
    let result = commit_import(&mut conn, vec![], vec![], "").unwrap();
    assert_eq!(result.created_count, 0);
    assert_eq!(result.updated_count, 0);
}

#[test]
#[serial]
fn test_commit_import_req104_rejects_overlong_product_code_without_writes() {
    // REQ-104 / BIZ-01-D5: wire から来た行も TX の前に再検証し、DB を変えない
    let (_dir, mut conn) = setup_test_db();
    let counts = |conn: &DbConnection| -> (i64, i64, i64) {
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
        };
        (
            count("products"),
            count("operation_logs"),
            count("inventory_movements"),
        )
    };
    let before = counts(&conn);
    let mut good_row = make_import_row("LEN-OK", "正常商品");
    good_row.initial_stock = Some(5);
    let long_row = make_import_row(&"A".repeat(101), "長すぎる商品");

    let result = commit_import(&mut conn, vec![good_row, long_row], vec![], "");

    assert!(matches!(
        result,
        Err(BizError::ValidationFailed(ref msg))
            if msg == "商品コードは100文字以内で入力してください"
    ));
    assert_eq!(counts(&conn), before);
}

#[test]
#[serial]
fn test_commit_import_req104_revalidates_code_shape_before_tx() {
    // REQ-104 / 30 §4.9 手順 0 / BIZ-01-D10: preview を通らない wire の行は TX の前に、
    // 最初に当たった行の最初の文で止め、DB を変えない（正しい行も入らない）
    let (_dir, mut conn) = setup_test_db();
    seed_jan_product(&conn, "SHAPE-OWN", None, true);
    let counts = |conn: &DbConnection| -> (i64, i64) {
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
        };
        (count("products"), count("inventory_movements"))
    };
    let shaped = |code: &str, jan: Option<&str>| {
        let mut row = make_import_row(code, "形の誤った行");
        row.jan_code = jan.map(str::to_string);
        row
    };
    let cases = [
        (
            shaped("4.9E+12", Some("4.9E+12")),
            shape_f1("商品コード", "4.9E+12"),
        ),
        (shaped("4901234567887", None), shape_f2("4901234567887")),
        (shaped("SHAPE-F3", Some("4912345")), shape_f3("4912345")),
        (
            shaped("SHAPE-F4", Some("4901234567890")),
            shape_f4("4901234567890"),
        ),
    ];
    let before = counts(&conn);
    for (bad_row, expected) in cases {
        let mut good_row = make_import_row("SHAPE-OK", "正しい行");
        good_row.initial_stock = Some(5);
        let result = commit_import(&mut conn, vec![good_row, bad_row], vec![], "");
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref msg)) if *msg == expected),
            "{result:?}"
        );
        assert_eq!(counts(&conn), before, "{expected}");
    }

    // 上書きの行でも同じ
    let result = commit_import(
        &mut conn,
        vec![shaped("SHAPE-OWN", Some("4901234567890"))],
        vec!["SHAPE-OWN".to_string()],
        "",
    );
    assert!(
        matches!(result, Err(BizError::ValidationFailed(ref msg)) if *msg == shape_f4("4901234567890")),
        "{result:?}"
    );
    assert_eq!(counts(&conn), before);
    let existing = product_repo::find_by_product_code(&conn, "SHAPE-OWN")
        .unwrap()
        .unwrap();
    assert_eq!(existing.product.jan_code, None);
}

#[test]
#[serial]
fn test_commit_import_req104_rollback_on_failure() {
    // REQ-104: 一括インポート — FK違反で全行ロールバック
    // BIZ-01 §4.8 P3-5: FK違反で全行ロールバック
    let (_dir, mut conn) = setup_test_db();
    let good_row = make_import_row("RB-001", "正常商品");
    let mut bad_row = make_import_row("RB-002", "不正商品");
    bad_row.department_id = 9999; // 存在しない部門 → FK違反

    let result = commit_import(&mut conn, vec![good_row, bad_row], vec![], "");
    assert!(result.is_err(), "FK違反でエラーを返すべき");

    // RB-001 もロールバックされている
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE product_code = 'RB-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0, "TX全体がロールバックされるべき");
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
fn test_revise_product_price_req105_plu_dirty_on_selling_change() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    conn.execute(
        "UPDATE products SET plu_dirty = 0 WHERE product_code = ?1",
        [&code],
    )
    .unwrap();
    let result = revise_product_price(&mut conn, revision_input(&code)).unwrap();
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert!(result.plu_dirty_set);
    assert!(product.product.plu_dirty);
}

#[test]
fn test_revise_product_price_req105_cost_only_no_plu_dirty() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    conn.execute(
        "UPDATE products SET plu_dirty = 0 WHERE product_code = ?1",
        [&code],
    )
    .unwrap();
    let result = revise_product_price(
        &mut conn,
        PriceRevisionInput {
            product_code: code.clone(),
            new_selling_price: 500,
            new_cost_price_centi: 400,
            assign_supplier_id: None,
        },
    )
    .unwrap();
    let product = product_repo::find_by_product_code(&conn, &code)
        .unwrap()
        .unwrap();
    assert!(!result.plu_dirty_set);
    assert!(!product.product.plu_dirty);
}

#[test]
fn test_revise_product_price_req106_assigns_null_supplier_id() {
    let (_dir, mut conn) = setup_test_db();
    let code = create_price_revision_product(&mut conn);
    let supplier = create_supplier(&conn, "合成取引先A".to_string()).unwrap();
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
    let first = create_supplier(&conn, "合成取引先A".to_string()).unwrap();
    let second = create_supplier(&conn, "合成取引先B".to_string()).unwrap();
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
    let supplier = create_supplier(&conn, "合成取引先".to_string()).unwrap();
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
    let supplier = create_supplier(&conn, "  合成取引先  ".to_string()).unwrap();
    assert_eq!(supplier.name, "合成取引先");
    assert_eq!(product_repo::list_suppliers(&conn).unwrap().len(), 1);
}

#[test]
fn test_create_supplier_req106_rejects_empty_name() {
    let (_dir, conn) = setup_test_db();
    assert!(matches!(
        create_supplier(&conn, " \t ".to_string()),
        Err(BizError::ValidationFailed(_))
    ));
    assert!(product_repo::list_suppliers(&conn).unwrap().is_empty());
}

#[test]
fn test_create_supplier_req106_returns_existing_row_for_duplicate_name() {
    let (_dir, conn) = setup_test_db();
    let first = create_supplier(&conn, "合成取引先".to_string()).unwrap();
    let second = create_supplier(&conn, " 合成取引先 ".to_string()).unwrap();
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

    let result = merge_suppliers(&mut conn, source_id, target_id).unwrap();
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
    assert_eq!(
        (result.products_updated, result.receiving_records_updated),
        (2, 1)
    );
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
        merge_suppliers(&mut conn, supplier_id, supplier_id),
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
        merge_suppliers(&mut conn, 999_999, target_id),
        Err(BizError::NotFound(_))
    ));
    assert!(matches!(
        merge_suppliers(&mut conn, source_id, 999_999),
        Err(BizError::NotFound(_))
    ));
    merge_suppliers(&mut conn, source_id, target_id).unwrap();
    assert!(matches!(
        merge_suppliers(&mut conn, source_id, target_id),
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

    assert!(merge_suppliers(&mut conn, source_id, target_id).is_err());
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
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type='supplier_merge'",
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
    assert!(merge_suppliers(&mut log_conn, log_source_id, log_target_id).is_err());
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
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type='supplier_merge'",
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
    merge_suppliers(&mut conn, source_id, target_id).unwrap();

    let (operation_type, detail): (String, String) = conn
        .query_row(
            "SELECT operation_type,detail_json FROM operation_logs ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(operation_type, "supplier_merge");
    let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
    assert_eq!(detail["source_id"], source_id);
    assert_eq!(detail["source_name"], "監査統合元");
    assert_eq!(detail["target_id"], target_id);
    assert_eq!(detail["target_name"], "監査統合先");
    assert_eq!(detail["products_updated"], 2);
    assert_eq!(detail["receiving_records_updated"], 1);
}

// ===== 共有 JAN と在庫連動を始める検査（30「計数の置き場と在庫の求め直しの契約」、ADR D4・D8。b1 Matrix J） =====

use crate::biz::stock_ledger::settlement_support::{settlement, z004_sale};
use crate::biz::stock_ledger::test_support::insert_count;
use crate::biz::stocktake_service::{CountRecoveryAction, StocktakeRecoveryCode};

pub(crate) fn seed_jan_product(conn: &DbConnection, code: &str, jan: Option<&str>, linked: bool) {
    product_repo::insert_product(
        conn,
        &NewProduct {
            jan_code: jan.map(str::to_string),
            name: format!("商品{code}"),
            plu_target: false,
            pos_stock_sync: linked,
            ..new_product(code)
        },
    )
    .unwrap();
}

pub(crate) fn jan(n: u64) -> String {
    synthetic_ean13_req907(4_900_000_000_000 + n)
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
    synthetic_ean13_req907(240_000_000_000 + department * 100_000_000 + group * 1_000 + branch)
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
        pos_stock_sync: false,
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
    seed_jan_product(&conn, &j, Some(&j), false);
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
    // REQ-101 / 30 §4.3（Test Plan allocation）: 新しい発番は、既存の元JAN・不変キー・廃番の品の予約・
    // アプリの外のレジ登録が持つ 13 桁を飛ばす。逆向き（後から来た元JAN が店内コード・予約・不変キーと同じ）は
    // 相手と欄を名指して止める。共有の元JAN と本人の番号、レジに登録済みの元JAN は許す
    let (_dir, mut conn) = setup_test_db();
    let (as_jan, as_key, as_reservation, as_slot) = (
        instore(2, 1, 1),
        instore(2, 1, 2),
        instore(2, 1, 3),
        instore(2, 1, 4),
    );
    seed_jan_product(&conn, "HOLDS-JAN", Some(&as_jan), false);
    seed_jan_product(&conn, &as_key, None, false);
    seed_jan_product(&conn, "OLD-KEY", None, false);
    conn.execute_batch(&format!(
            "UPDATE products SET is_discontinued = 1, instore_code = '{as_reservation}' WHERE product_code = 'OLD-KEY';
             INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (77, 2);
             INSERT INTO instore_code_reservations (group_no, branch_no, product_code, instore_code, created_at)
             VALUES (77, 1, 'OLD-KEY', '{as_reservation}', '2026-12-01T10:00:00');
             UPDATE plu_slots SET status = 'external', scanning_code = '{as_slot}' WHERE memory_no = 217;"
        ))
        .unwrap();

    let created = create_product(&mut conn, default_create_request()).unwrap();
    assert_eq!(created.product_code, instore(2, 1, 5));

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

    // 対照: アプリの外でレジに登録済みの番号は、元JAN としては登録できる（本人のレジ登録）
    let external = create_product(&mut conn, color_request(&as_slot, None)).unwrap();
    assert_eq!(
        (external.product_code, external.instore_code),
        (as_slot, None)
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
    seed_jan_product(&conn, &j, Some(&j), false); // 部門 1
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
    // 一致したら、未割当の既存品にも同じ TX で番号を振り、キー・元JAN・連動は変えない
    let (_dir, mut conn) = setup_test_db();
    let j = jan(33);
    seed_jan_product(&conn, &j, Some(&j), true);
    conn.execute("UPDATE products SET plu_dirty = 0", [])
        .unwrap();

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
    assert!(first.pos_stock_sync, "連動の設定は変えない");
    assert!(first.plu_dirty, "販売番号が変わった既存品は未反映");
    assert_eq!(stored(&conn, &added.product_code).jan_code, first.jan_code);

    // 確認の後に別の端末相当の変更で候補が増えた: 古い集合では書かず、今の 3 品を返す
    seed_jan_product(&conn, "LATE", Some(&j), false);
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
    seed_jan_product(&conn, &j, Some(&j), true);
    conn.execute("UPDATE products SET plu_dirty = 0", [])
        .unwrap();
    let (state, logs) = (allocation_state(&conn), operation_log_count(&conn));
    {
        let _guard = failpoint::arm(&failpoint::CREATE_PRODUCT_AFTER_INSERT);
        assert!(create_product(&mut conn, color_request(&j, Some(vec![j.clone()]))).is_err());
    }
    let first = stored(&conn, &j);
    assert_eq!(first.instore_code, None);
    assert!(first.pos_stock_sync);
    assert!(!first.plu_dirty);
    assert_eq!(allocation_state(&conn), state);
    assert_eq!(operation_log_count(&conn), logs);
    // 戻った後の再試行は同じ番号から始まる（失敗が番号を消費しない）
    let retried = create_product(&mut conn, color_request(&j, Some(vec![j.clone()]))).unwrap();
    assert_eq!(retried.instore_code, Some(instore(2, 1, 2)));
}

#[test]
#[serial]
fn test_create_product_req101_issue_wait_refuses_new_numbers_before_reserving() {
    // REQ-101 / 30 §4.3、40 §5.3（Test Plan restore_wait の登録の側）: 発番待ちの間は、新しい番号が要る登録
    // （元JAN の無い品・共有群の新規行）を予約の前に理由つきで拒む。番号の要らない単独の元JAN の品は登録できる
    let (_dir, mut conn) = setup_test_db();
    let j = jan(35);
    seed_jan_product(&conn, &j, Some(&j), false);
    system_repo::upsert_setting(&conn, crate::db::instore_code_repo::ISSUE_WAIT_KEY, "1").unwrap();
    let before = allocation_state(&conn);
    for request in [
        default_create_request(),
        color_request(&j, Some(vec![j.clone()])),
    ] {
        match create_product(&mut conn, request) {
            Err(BizError::InstoreIssueWait(message)) => {
                assert_eq!(message, instore_code::ISSUE_WAIT_MESSAGE)
            }
            other => panic!("発番待ちの拒否を期待しました: {other:?}"),
        }
    }
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(stored(&conn, &j).instore_code, None);
    let single = create_product(&mut conn, color_request(&jan(36), None)).unwrap();
    assert_eq!(single.instore_code, None);
}

#[test]
#[serial]
fn test_create_product_req101_reregister_uses_reserved_pair_without_new_number() {
    // REQ-101 / 30 §4.2 手順 3、71 §71.7 手順 6a（Test Plan restore_missing の登録の側）: 復元後の再登録は、
    // 指定のキーの商品が欠落したままで、予約の発行先と番号が指定の組に一致するときだけ保存する。
    // 新しい番号を振らず、採番位置も進めない。発番待ちの間でも登録できる
    let (_dir, mut conn) = setup_test_db();
    let lost = create_product(&mut conn, default_create_request()).unwrap();
    let code = lost.product_code.clone();
    conn.execute("DELETE FROM products WHERE product_code = ?1", [&code])
        .unwrap();
    system_repo::upsert_setting(&conn, crate::db::instore_code_repo::ISSUE_WAIT_KEY, "1").unwrap();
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
fn test_update_product_req102_shared_jan_products_keep_their_own_stock_link() {
    // REQ-102 / 30「計数の置き場と在庫の求め直しの契約」（D-188）: 同じ元JAN の品は各品の連動を保つ。
    // 旧い不変条件（同じ JAN の品があると在庫連動にできない）は外した
    let (_dir, mut conn) = setup_test_db();
    let shared = jan(3);
    seed_jan_product(&conn, "B-001", Some(&shared), false);
    seed_jan_product(&conn, "C-001", Some(&shared), false);
    update_product(
        &mut conn,
        "C-001",
        &ProductUpdateRequest {
            pos_stock_sync: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(stored(&conn, "C-001").pos_stock_sync);
    assert!(!stored(&conn, "B-001").pos_stock_sync);
}

pub(crate) fn import_error_messages(preview: &ImportPreview) -> Vec<(usize, String)> {
    let mut rows: Vec<(usize, String)> = preview
        .error_rows
        .iter()
        .map(|row| (row.line_no, row.errors.join(" / ")))
        .collect();
    rows.sort();
    rows
}

#[test]
#[serial]
fn test_allocation_req104_import_rows_reject_jan_or_key_equal_to_another_products_instore_code() {
    // REQ-104 / 30 §4.3（13 桁全体の双方向の照合。後着の元JAN・キーの向き）・§4.8 手順 4・§4.9 手順 1
    // （Test Plan allocation「既存JAN・キー・廃番予約の双方向衝突」の CSV の側）: 行の JANコード・商品コードが
    // ほかの品の店内コード（商品が無い予約を含む）と同じ番号なら、preview は行・相手・欄を示して確定不可にし、
    // 確定の TX も確定全体を戻し、永続変更を残さない。本人のキーと自分の店内コード、共有の元JAN は許す
    let (_dir, mut conn) = setup_test_db();
    let lone = create_product(&mut conn, default_create_request())
        .unwrap()
        .product_code;
    let shared = jan(31);
    seed_jan_product(&conn, "X-1", Some(&shared), false);
    add_color(&mut conn, &shared, 1).unwrap();
    let first = stored(&conn, "X-1").instore_code.unwrap();
    // 商品の無い予約（CSV の準備だけ・欠落品）
    let reserved_only = instore_code::issue(&conn, 2, None, None, None, &Default::default())
        .unwrap()
        .instore_code;

    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";
    let csv = make_csv(
        header,
        &[
            &format!("N-1,後から来た元JAN,1,500,300,10,{first}"),
            &format!("{first},キーが他品の番号,1,500,300,10,{}", jan(32)),
            &format!("N-3,予約だけの番号,1,500,300,10,{reserved_only}"),
            &format!("{lone},本人のキー（改）,2,500,300,10,"),
            &format!("X-1,共有の元JAN（改）,1,500,300,10,{shared}"),
        ],
    );
    // 本人の店内コードを JANコードの欄に入れた行も当てる（店内コードは元JAN ではない）
    let own = preview_import(
        &conn,
        &make_csv(header, &[&format!("{lone},本人の番号,2,500,300,10,{lone}")]),
    )
    .unwrap();
    assert!(own.has_number_conflict);
    assert!(
        import_error_messages(&own)[0].1.contains(&format!(
            "JANコード {lone} は {lone}「テスト商品」 の店内コード と重なっています"
        )),
        "{:?}",
        own.error_rows
    );
    let before = allocation_state(&conn);
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    let tail = "と重なっています。元の資料を確かめて直し、もう一度読み込んでください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください";
    let row_tail = "と重なっています。元の資料を確かめて直し、もう一度読み込んでください";
    assert_eq!(
            import_error_messages(&preview),
            vec![
                (
                    2,
                    format!("JANコード {first} は X-1「商品X-1」 の店内コード {tail} / JANコード {first} は 3 行目の「商品コード」{row_tail}")
                ),
                (
                    3,
                    format!("商品コード {first} は X-1「商品X-1」 の店内コード {tail} / 商品コード {first} は 2 行目の「JANコード」{row_tail}")
                ),
                (
                    4,
                    format!(
                        "JANコード {reserved_only} は {reserved_only}（商品は未登録） の店内コード {tail}"
                    )
                ),
            ]
        );
    assert!(preview.valid_rows.is_empty());
    let duplicates: Vec<&str> = preview
        .duplicate_rows
        .iter()
        .map(|row| row.existing_product_code.as_str())
        .collect();
    assert_eq!(duplicates, vec![lone.as_str(), "X-1"]);

    // 確定: preview を通らない wire の行（preview の後に相手へ番号が付いた場合も同じ）は、確定全体を戻し、永続変更を残さない
    for (key, jan_code, column, number) in [
        ("N-1", first.clone(), "JANコード", first.clone()),
        (first.as_str(), jan(32), "商品コード", first.clone()),
    ] {
        let mut row = make_import_row(key, "wire の行");
        row.jan_code = Some(jan_code);
        let mut normal = make_import_row("N-9", "正常");
        normal.line_no = 2;
        let error = commit_import(&mut conn, vec![normal, row], vec![], "").unwrap_err();
        let BizError::ValidationFailed(text) = error else {
            panic!("ValidationFailed を期待しました: {error:?}")
        };
        assert!(
                text.starts_with(&format!(
                    "商品 {key} の行（1 行目）: {column} {number} は X-1「商品X-1」 の店内コード {tail}。取込みを止めました"
                )),
                "{text}"
            );
    }
    assert_eq!(allocation_state(&conn), before, "何も書かない");
}

#[test]
#[serial]
fn test_allocation_req104_import_rows_reject_jan_or_key_equal_to_another_products_key_or_jan() {
    // REQ-104 / 30 §4.3（13 桁全体の双方向の照合）・§4.8 手順 4・§4.9 手順 1（Test Plan allocation
    // 「既存JAN・キー・廃番予約の双方向衝突」の CSV の側）: 行の JANコードがほかの品の不変キーと、行の商品コードが
    // ほかの品（か同じ CSV のほかの行）の元JAN と同じ番号なら、preview は行・相手・欄を示して確定不可にし（同じ CSV の 2 行なら両方の行に。TD-1277）、
    // 確定の TX も確定全体を戻し、永続変更を残さない。本人のキー、仲間の元JAN と先登録品の元JAN キー、元JAN どうしは許す
    let (_dir, mut conn) = setup_test_db();
    let (old_key, moved_jan, q_jan, first_key) = (jan(41), jan(42), jan(43), jan(44));
    // 元JAN をキーにした先登録品で、今の元JAN は別の番号
    seed_jan_product(&conn, &old_key, Some(&moved_jan), false);
    seed_jan_product(&conn, "Q-1", Some(&q_jan), false);
    // 元JAN をキーにした先登録品と、同じ元JAN の仲間（どちらも番号あり）
    seed_jan_product(&conn, &first_key, Some(&first_key), false);
    let partner = add_color(&mut conn, &first_key, 1).unwrap().product_code;

    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";
    let csv = make_csv(
        header,
        &[
            &format!("N-1,元JANが他品のキー,1,500,300,10,{old_key}"),
            &format!("{q_jan},キーが他品の元JAN,1,500,300,10,{}", jan(45)),
            &format!("{first_key},先登録品（改）,1,500,300,10,{first_key}"),
            &format!("{partner},仲間（改）,1,500,300,10,{first_key}"),
            &format!("{},キーがほかの行の元JAN,1,500,300,10,{}", jan(46), jan(47)),
            &format!("N-7,ほかの行のキーと同じ元JAN,1,500,300,10,{}", jan(46)),
        ],
    );
    let before = allocation_state(&conn);
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    let tail = "と重なっています。元の資料を確かめて直し、もう一度読み込んでください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください";
    assert_eq!(
            import_error_messages(&preview),
            vec![
                (
                    2,
                    format!("JANコード {old_key} は {old_key}「商品{old_key}」 の商品コード {tail}")
                ),
                (
                    3,
                    format!("商品コード {q_jan} は Q-1「商品Q-1」 の元JAN {tail}")
                ),
                (
                    6,
                    format!(
                        "商品コード {} は 7 行目の「JANコード」と重なっています。元の資料を確かめて直し、もう一度読み込んでください",
                        jan(46)
                    )
                ),
                // 同じ CSV の 2 行がぶつかるときは、両方の行に相手の行を示す（TD-1277）
                (
                    7,
                    format!(
                        "JANコード {} は 6 行目の「商品コード」と重なっています。元の資料を確かめて直し、もう一度読み込んでください",
                        jan(46)
                    )
                ),
            ]
        );
    let allowed: Vec<ImportRow> = preview
        .duplicate_rows
        .iter()
        .map(|row| row.import_row.clone())
        .collect();
    let allowed_keys: Vec<&str> = allowed
        .iter()
        .map(|row| row.product_code.as_str())
        .collect();
    assert_eq!(allowed_keys, vec![first_key.as_str(), partner.as_str()]);

    // 確定: preview を通らない wire の行は、確定全体を戻し、永続変更を残さない
    let wire = |key: &str, jan_code: String, line_no: usize| {
        let mut row = make_import_row(key, "wire の行");
        row.jan_code = Some(jan_code);
        row.line_no = line_no;
        row
    };
    for (rows, key, message) in [
            (
                vec![wire("N-1", old_key.clone(), 1)],
                "N-1",
                // 確定に入っていない品のキー・元JAN との重なりは、その品を名指す（上書きを選ばなかった行かもしれない）
                format!(
                    "JANコード {old_key} は {old_key}「商品{old_key}」 の商品コード と重なっています。{}",
                    unselected_row_fix(&format!("{old_key}「商品{old_key}」"))
                ),
            ),
            (
                vec![wire(&q_jan, jan(45), 1)],
                q_jan.as_str(),
                format!(
                    "商品コード {q_jan} は Q-1「商品Q-1」 の元JAN と重なっています。{}",
                    unselected_row_fix("Q-1「商品Q-1」")
                ),
            ),
            (
                vec![wire(&jan(46), jan(47), 1), wire("N-7", jan(46), 2)],
                jan(46).as_str(),
                // preview と同じ文（相手の行と欄を示す）
                format!(
                    "商品コード {} は 2 行目の「JANコード」と重なっています。元の資料を確かめて直し、もう一度読み込んでください",
                    jan(46)
                ),
            ),
        ] {
            let error = commit_import(&mut conn, rows, vec![], "").unwrap_err();
            let BizError::ValidationFailed(text) = error else {
                panic!("ValidationFailed を期待しました: {error:?}")
            };
            assert!(
                text.starts_with(&format!(
                    "商品 {key} の行（1 行目）: {message}。取込みを止めました"
                )),
                "{text}"
            );
        }
    assert_eq!(allocation_state(&conn), before, "何も書かない");

    // 許す組（先登録品の元JAN キーと仲間の元JAN）の上書きは通る
    let result = commit_import(
        &mut conn,
        allowed,
        vec![first_key.clone(), partner.clone()],
        "",
    )
    .unwrap();
    assert_eq!(result.updated_count, 2);

    // 元JAN をキーにした品の元JAN を直す上書きは、本人の旧いレジの枠（キーと同じ番号）では止めない
    conn.execute(
        "UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=300",
        [&old_key],
    )
    .unwrap();
    let own_slot = preview_import(
        &conn,
        &make_csv(
            header,
            &[&format!(
                "{old_key},元JANを直した先登録品,1,500,300,10,{moved_jan}"
            )],
        ),
    )
    .unwrap();
    assert!(
        !own_slot.has_number_conflict && own_slot.error_rows.is_empty(),
        "{:?}",
        own_slot.error_rows
    );
}

#[test]
#[serial]
fn test_allocation_req104_jan_correction_keeps_first_registered_jan_key_and_next_color_joins_partner_group(
) {
    // REQ-104 / 30 §4.3（許す組「仲間の元JAN と先登録品の元JAN キー」、元JAN訂正。TD-1272）・§4.9 手順 1:
    // 元JAN をキーにした先登録品 P の元JAN だけを CSV の上書きで直す。P のキーが残る仲間 Q の元JAN と同じ番号でも
    // preview・確定とも通り、P はキーと店内コードを保って新しい元JAN の候補に移る。その後の上書きも通り、
    // 元の元JAN の新しい色は Q の仲間の次の枝番になる
    let (_dir, mut conn) = setup_test_db();
    let (old_jan, new_jan) = (jan(61), jan(62));
    seed_jan_product(&conn, &old_jan, Some(&old_jan), false);
    let partner = add_color(&mut conn, &old_jan, 1).unwrap().product_code;
    let first_code = stored(&conn, &old_jan).instore_code.unwrap();
    let partner_pair = instore_code::pair_of(&partner).unwrap();
    assert_eq!(
        instore_code::pair_of(&first_code).unwrap(),
        (partner_pair.0, 1)
    );
    let before = allocation_state(&conn);

    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";
    let csv = make_csv(
        header,
        &[
            &format!("{old_jan},元JANを直す先登録品,1,500,300,10,{new_jan}"),
            &format!("{partner},残る仲間,1,500,300,10,{old_jan}"),
        ],
    );
    let overwrite = |conn: &mut DbConnection| {
        let preview = preview_import(conn, &csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert!(!preview.has_number_conflict && preview.needs_number_lines.is_empty());
        let rows: Vec<ImportRow> = preview
            .duplicate_rows
            .iter()
            .map(|row| row.import_row.clone())
            .collect();
        let result = commit_import(conn, rows, vec![old_jan.clone(), partner.clone()], "").unwrap();
        assert_eq!(result.updated_count, 2);
    };
    overwrite(&mut conn);
    let first = stored(&conn, &old_jan);
    assert_eq!(first.jan_code.as_deref(), Some(new_jan.as_str()));
    assert_eq!(first.instore_code.as_deref(), Some(first_code.as_str()));
    assert_eq!(group_keys(&conn, &new_jan), vec![old_jan.clone()]);
    assert_eq!(group_keys(&conn, &old_jan), vec![partner.clone()]);
    assert_eq!(allocation_state(&conn), before, "番号と予約は動かない");

    // 元の元JAN の新しい色: 先登録品のキーでは止めず、残る仲間の仲間番号の次の枝番
    let color = add_color(&mut conn, &old_jan, 1).unwrap().product_code;
    assert_eq!(
        instore_code::pair_of(&color).unwrap(),
        (partner_pair.0, partner_pair.1 + 1)
    );
    assert_eq!(
        group_keys(&conn, &old_jan),
        vec![partner.clone(), color.clone()]
    );

    // 訂正の後の同じ CSV の上書きも通る（先登録品のキーと仲間の元JAN は同じ番号のまま）
    overwrite(&mut conn);
}

/// 確定が全体を戻して止めた文（`商品 … の行（n 行目）: {行の文}。取込みを止めました…`）
fn commit_refusal(result: Result<ProductImportResult, BizError>) -> String {
    match result {
        Err(BizError::ValidationFailed(text)) => text,
        other => panic!("ValidationFailed を期待しました: {other:?}"),
    }
}

const IMPORT_HEADER: &str = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";
/// 確定が、上書きの要る相手の品を名指す文（番号の重なり）
fn unselected_row_fix(product: &str) -> String {
    format!(
            "このCSVに {product}の行があれば、その行の上書きも選んでから確定してください。無ければ、元の資料を確かめて直し、もう一度読み込んでください"
        )
}

const OVERLAP_TAIL: &str = "と重なっています。元の資料を確かめて直し、もう一度読み込んでください。どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください";

#[test]
#[serial]
fn test_allocation_req104_jan_correction_passes_for_first_registered_key_that_starts_with_24() {
    // REQ-104 / 30 §4.3（許す組「仲間の元JAN と先登録品の元JAN キー」。TD-1272）: 先登録品かどうかは番号の形
    // （先頭 24）でなく、そのキーが店内コードとして発行・予約されているかで決める。`24` で始まる正規の元JAN を
    // キーにした先登録品も、元JAN の訂正が preview・確定とも通る
    let (_dir, mut conn) = setup_test_db();
    let (old_jan, new_jan) = (instore(9, 23, 8), jan(62));
    create_product(&mut conn, color_request(&old_jan, None)).unwrap();
    let partner = add_color(&mut conn, &old_jan, 1).unwrap().product_code;
    let first_code = stored(&conn, &old_jan).instore_code.unwrap();
    let csv = make_csv(
        IMPORT_HEADER,
        &[&format!(
            "{old_jan},元JANを直す先登録品,1,500,300,10,{new_jan}"
        )],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    assert!(!preview.has_number_conflict);
    let rows: Vec<ImportRow> = preview
        .duplicate_rows
        .into_iter()
        .map(|row| row.import_row)
        .collect();
    commit_import(&mut conn, rows, vec![old_jan.clone()], "").unwrap();
    let first = stored(&conn, &old_jan);
    assert_eq!(
        (first.jan_code.as_deref(), first.instore_code.as_deref()),
        (Some(new_jan.as_str()), Some(first_code.as_str()))
    );
    assert_eq!(group_keys(&conn, &old_jan), vec![partner.clone()]);

    // 対照: 店内コードとして発行した番号をキーにした品（仲間）は先登録品の元JAN キーではない。
    // そのキーと同じ番号を元JAN にする新しい行は、店内コードとの重なりで止まる
    let taken = preview_import(
        &conn,
        &make_csv(
            IMPORT_HEADER,
            &[&format!("N-1,仲間の番号を元JANに,1,500,300,10,{partner}")],
        ),
    )
    .unwrap();
    assert!(taken.has_number_conflict, "{:?}", taken.error_rows);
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

#[test]
#[serial]
fn test_allocation_req104_import_row_without_key_reports_instore_code_conflict() {
    // REQ-104 / 30 §4.3・§4.8 手順 4（packet の AC「番号衝突があれば確定不可・保存 0 件」）: 商品コードが空の行でも、
    // 店内コードの欄の番号がほかの品に発行した番号なら番号の衝突に分類する（「商品コードが空です」だけにしない）
    let (_dir, mut conn) = setup_test_db();
    let code = create_product(&mut conn, default_create_request())
        .unwrap()
        .product_code;
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[
            &format!(",キーの無い行,1,500,300,10,,{code}"),
            "B,正常な行,2,500,300,10,,",
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict, "{:?}", preview.error_rows);
    let errors = import_error_messages(&preview);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, 2);
    assert!(
        errors[0].1.contains(&format!(
            "店内コード {code} は別の商品（{code}）に発行した番号です"
        )),
        "{errors:?}"
    );
}

#[test]
#[serial]
fn test_allocation_req104_import_rows_reject_same_group_and_branch_inside_csv() {
    // REQ-104 / 30 §4.3（（仲間、枝番）の組は部門をまたいで 1 つ）・§4.8 手順 4・§4.9 手順 1:
    // 同じ CSV の 2 行が、13 桁は違うが同じ（仲間、枝番）の店内コードを持つとき、preview は両方の行と相手の行を示し、
    // 確定の TX も同じ文で確定全体を戻し、永続変更を残さない（DB の一意制約の error にしない）
    let (_dir, mut conn) = setup_test_db();
    let (a_code, b_code) = (instore(1, 17, 1), instore(2, 17, 1));
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[
            &format!("A,商品A,1,500,300,10,,{a_code}"),
            &format!("B,商品B,2,500,300,10,,{b_code}"),
        ],
    );
    let before = allocation_state(&conn);
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    let message = |code: &str, other_line: usize, other: &str| {
        format!(
                "店内コード {code} は {other_line} 行目の店内コード {other} と仲間番号・枝番が同じです。番号入りCSVの店内コードの欄を変えずに戻してください"
            )
    };
    assert_eq!(
        import_error_messages(&preview),
        vec![
            (2, message(&a_code, 3, &b_code)),
            (3, message(&b_code, 2, &a_code)),
        ]
    );
    // 確定: preview を通らない wire の 2 行も、同じ文で止まる
    let wire = |key: &str, code: &str, line_no: usize| {
        let mut row = make_import_row(key, "wire の行");
        row.instore_code = Some(code.to_string());
        row.line_no = line_no;
        row
    };
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![wire("A", &a_code, 2), wire("B", &b_code, 3)],
        vec![],
        "",
    ));
    assert!(
        text.starts_with(&format!(
            "商品 A の行（2 行目）: {}。取込みを止めました",
            message(&a_code, 3, &b_code)
        )),
        "{text}"
    );
    assert_eq!(allocation_state(&conn), before, "何も書かない");
}

/// 商品コードがレジの枠の番号と重なる行の文（30 §4.3。枠の番号、PLU を書いても残ること、直し方の順）
fn register_slot_message(number: &str, memory_no: i64) -> String {
    format!(
            "商品コード {number} は レジの PLU の {memory_no} 番の登録 と重なっています。PLU をレジへ書いても、レジの {memory_no} 番のこの登録は残ります。この番号がこの商品の JAN なら、JANコードの欄にも同じ番号を入れてください。違うなら、商品コードを別の番号にしてください。直したら、もう一度読み込んでください。どちらにも当たらないときは、開発の担当へ連絡してください"
        )
}

/// 登録済みの R-1 の今の元JAN がレジの 217 番に載っていて、同じ CSV が R-1 の元JAN を直す。
/// 3 行目は、その番号を商品コードにする新しい行（元JAN は `new_row_jan`）
fn csv_correcting_jan_on_register_slot(
    conn: &DbConnection,
    on_slot: &str,
    new_row_jan: &str,
) -> Vec<u8> {
    seed_jan_product(conn, "R-1", Some(on_slot), false);
    conn.execute(
        "UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=217",
        [on_slot],
    )
    .unwrap();
    make_csv(
        IMPORT_HEADER,
        &[
            &format!("R-1,元JANを直す品,1,500,300,10,{}", jan(142)),
            &format!("{on_slot},枠の番号がキーの新しい行,1,500,300,10,{new_row_jan}"),
        ],
    )
}

#[test]
#[serial]
fn test_allocation_req104_key_on_register_slot_passes_when_jan_column_has_the_same_number() {
    // REQ-104 / 30 §4.3（許す組「キー × レジの枠: 自分の元JAN と同じ番号」）: レジの枠に残る番号を商品コードにする
    // 新しい行は、JANコードの欄にも同じ番号を入れれば通る（文が示す 1 つ目の直し方）。
    // 同じ CSV がその番号を元JAN に持つ登録済みの品（R-1）の元JAN を直していても、1 回の取込みで通る
    let (_dir, mut conn) = setup_test_db();
    let on_slot = jan(141);
    let csv = csv_correcting_jan_on_register_slot(&conn, &on_slot, &on_slot);
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(import_error_messages(&preview), vec![]);
    assert!(!preview.has_number_conflict && preview.needs_number_lines.is_empty());

    let result = commit_import(
        &mut conn,
        vec![
            import_row_of(&preview, &on_slot),
            import_row_of(&preview, "R-1"),
        ],
        vec!["R-1".to_string()],
        "",
    )
    .unwrap();
    assert_eq!((result.created_count, result.updated_count), (1, 1));
    assert_eq!(stored(&conn, "R-1").jan_code, Some(jan(142)));
    assert_eq!(stored(&conn, &on_slot).jan_code, Some(on_slot));
}

#[test]
#[serial]
fn test_allocation_req104_key_on_register_slot_stays_conflict_without_same_jan() {
    // REQ-104 / 30 §4.3（レジの枠はアプリが外さない。33 §16.6）: 上の対照。JANコードの欄が別の番号なら、同じ CSV が
    // R-1 の元JAN を直していても、枠の番号との重なりで止まる（R-1 の今の元JAN とは当たらない。TD-1274）。
    // 文は枠の番号と、PLU を書いても残ること・直し方の順を示す
    let (_dir, mut conn) = setup_test_db();
    let on_slot = jan(141);
    let csv = csv_correcting_jan_on_register_slot(&conn, &on_slot, &jan(143));
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![(3, register_slot_message(&on_slot, 217))]
    );
    assert!(preview.has_number_conflict);

    // 確定の TX も同じ文で、確定全体を戻し、永続変更を残さない
    let mut wire = make_import_row(&on_slot, "wire の行");
    wire.jan_code = Some(jan(143));
    wire.line_no = 3;
    let before = allocation_state(&conn);
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![wire, import_row_of(&preview, "R-1")],
        vec!["R-1".to_string()],
        "",
    ));
    assert_eq!(
            text,
            format!(
                "商品 {on_slot} の行（3 行目）: {}。取込みを止めました（どの行も取り込んでいません）。ファイルを選び直してもう一度読み込んでください",
                register_slot_message(&on_slot, 217)
            )
        );
    assert_eq!(allocation_state(&conn), before, "何も書かない");
}

#[test]
#[serial]
#[ignore = "商品 1 万件・CSV 1,000 行の preview・確定・準備の時間を手元で測る（--ignored --nocapture）"]
fn test_import_req104_measure_trial_time_with_10k_products_and_1000_rows() {
    // REQ-104 / 30 §4.8: preview と準備は、確定と同じ書込みを試して戻す。その時間を合成の DB と CSV で測る
    // （値は機械で変わるので上限は置かない。測った値は PR の報告に書く）
    let (dir, mut conn) = setup_test_db();
    // 商品 1 万件。全部に元JAN、半分に店内コードと予約
    let tx = conn.unchecked_transaction().unwrap();
    for i in 0..10_000u64 {
        let key = format!("S-{i}");
        seed_jan_product(&tx, &key, Some(&jan(100_000 + i)), false);
        if i % 2 == 1 {
            let (group_no, code) = (i as i64 + 1, instore(1, i + 1, 1));
            tx.execute(
                "INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (?1, 2)",
                [group_no],
            )
            .unwrap();
            let reservation = instore_code_repo::Reservation {
                group_no,
                branch_no: 1,
                product_code: key.clone(),
                instore_code: code.clone(),
            };
            instore_code_repo::insert_reservation(&tx, &reservation).unwrap();
            tx.execute(
                "UPDATE products SET instore_code = ?2 WHERE product_code = ?1",
                [&key, &code],
            )
            .unwrap();
        }
    }
    tx.execute("UPDATE instore_code_sequence SET next_group_no = 10001", [])
        .unwrap();
    tx.commit().unwrap();

    // CSV 1,000 行: 登録済みの 500 品の上書きの候補と、新しい 500 品
    let mut lines: Vec<String> = (0..500u64)
        .map(|i| format!("S-{i},上書き {i},1,600,300,10,{}", jan(100_000 + i)))
        .chain((0..500u64).map(|i| format!("N-{i},新規 {i},1,500,300,10,{}", jan(200_000 + i))))
        .collect();
    let csv_of = |lines: &[String]| {
        make_csv(
            IMPORT_HEADER,
            &lines.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    };
    let timed = |label: &str, started: std::time::Instant| {
        println!("{label}: {} ms", started.elapsed().as_millis());
    };

    let csv = csv_of(&lines);
    let started = std::time::Instant::now();
    let preview = preview_import(&conn, &csv).unwrap();
    timed("preview（行エラーなし。試し 1 回）", started);
    assert_eq!(
        (
            preview.valid_rows.len(),
            preview.duplicate_rows.len(),
            preview.error_rows.len()
        ),
        (500, 500, 0)
    );

    // 行エラーで見直しが 2 回起きる形: S-600 の元JAN を CSV に載らない S-700 の元JAN へ直す行（1 回目の試しで行エラー）と、
    // S-600 の今の元JAN を商品コードにする新しい行（S-600 の行が確定に入らないので、見直しで行エラーになる）
    let mut chained = lines.clone();
    chained.push(format!(
        "S-600,元JAN を直す行,1,600,300,10,{}",
        jan(100_700)
    ));
    chained.push(format!(
        "{},直す前の元JAN がキーの行,1,500,300,10,{}",
        jan(100_600),
        jan(300_000)
    ));
    let chained_csv = csv_of(&chained);
    let started = std::time::Instant::now();
    let chained_preview = preview_import(&conn, &chained_csv).unwrap();
    timed("preview（行エラーで見直し 2 回。試し 3 回）", started);
    assert_eq!(
        chained_preview
            .error_rows
            .iter()
            .map(|row| row.line_no)
            .collect::<Vec<_>>(),
        vec![1002, 1003]
    );

    // 準備: 新しい 500 行のうち 200 行（同じ元JAN の 2 行 × 100 組）が要採番
    for pair in 0..100u64 {
        for color in 0..2 {
            lines.push(format!(
                ",色 {pair}-{color},1,500,300,10,{}",
                jan(400_000 + pair)
            ));
        }
    }
    let numbering_csv = csv_of(&lines[200..]);
    let started = std::time::Instant::now();
    crate::biz::instore_csv::prepare_instore_code_csv(&mut conn, dir.path(), &numbering_csv, "")
        .unwrap();
    timed("準備（1,000 行。うち 200 行に発番。試し 2 回）", started);

    let overwrites = preview
        .duplicate_rows
        .iter()
        .map(|row| row.existing_product_code.clone())
        .collect();
    let rows = preview
        .valid_rows
        .into_iter()
        .chain(preview.duplicate_rows.into_iter().map(|row| row.import_row))
        .collect();
    let started = std::time::Instant::now();
    let result = commit_import(&mut conn, rows, overwrites, "").unwrap();
    timed("確定（新規 500・上書き 500）", started);
    assert_eq!((result.created_count, result.updated_count), (500, 500));
}

#[test]
#[serial]
fn test_allocation_req104_key_on_app_reserved_slot_says_app_reserved_the_number() {
    // REQ-104 / 30 §4.3、33 §16.3・§16.4（closure round 2 の P3）: `reserved` の枠は、アプリが確保してまだレジへ
    // 書いていないこともある。「レジのこの登録は残ります」と言わず、アプリが予約していることと、同じ直し方を示す
    let (_dir, conn) = setup_test_db();
    let (key, actual) = (jan(68), jan(69));
    conn.execute(
            "UPDATE plu_slots SET status='reserved', scanning_code=?1, reserved_at='2026-12-01T00:00:00' WHERE memory_no=217",
            [&key],
        )
        .unwrap();
    let csv = make_csv(
        IMPORT_HEADER,
        &[&format!(
            "{key},予約の枠の番号がキーの新しい行,1,500,300,10,{actual}"
        )],
    );
    assert_eq!(
            import_error_messages(&preview_import(&conn, &csv).unwrap()),
            vec![(
                2,
                format!(
                    "商品コード {key} は レジの PLU の 217 番の登録 と重なっています。アプリがこの番号を予約しています。この番号がこの商品の JAN なら、JANコードの欄にも同じ番号を入れてください。違うなら、商品コードを別の番号にしてください。直したら、もう一度読み込んでください。どちらにも当たらないときは、開発の担当へ連絡してください"
                )
            )]
        );
}

#[test]
#[serial]
fn test_allocation_req104_same_key_with_different_instore_numbers_stops_all_rows() {
    // REQ-104 / 30 §4.3: CSV内の同じ品への別番号も、通常の重複行だけで済ませない。
    let (dir, mut conn) = setup_test_db();
    let a = instore(2, 1, 1);
    let b = instore(2, 2, 1);
    let csv = |second: &str| {
        make_csv(
            &format!("{IMPORT_HEADER},店内コード"),
            &[
                &format!("P,赤,2,500,300,10,,{a}"),
                &format!("P,青,2,500,300,10,,{second}"),
                "Q,別,1,100,80,10,49123456,",
            ],
        )
    };
    let before = allocation_state(&conn);
    let preview = preview_import(&conn, &csv(&b)).unwrap();
    assert!(preview.has_number_conflict);
    for (line, other) in [(2, 3), (3, 2)] {
        assert!(preview.error_rows.iter().any(|r| r.line_no == line
            && r.errors.iter().any(|message| message.contains(&a)
                && message.contains(&b)
                && message.contains(&format!("{other} 行目")))));
    }
    let err =
        instore_csv::prepare_instore_code_csv(&mut conn, dir.path(), &csv(&b), "").unwrap_err();
    assert!(
        matches!(err,BizError::ValidationFailedAt{ref message,..} if message.contains("2 行目") && message.contains("3 行目")),
        "{err:?}"
    );
    assert_eq!(allocation_state(&conn), before);
    let duplicate = preview_import(&conn, &csv(&a)).unwrap();
    assert!(!duplicate.has_number_conflict);
    assert_eq!(duplicate.error_rows.len(), 1);
}

#[test]
#[serial]
fn test_commit_import_req104_missing_overwrite_and_empty_key_roll_back_every_row() {
    // REQ-104 / 30 §4.9: プレビュー後に上書き対象が消えた場合と確定入力のキー欠落。
    let (_dir, mut conn) = setup_test_db();
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            "X,正常,1,500,300,10,49123456",
            &format!("Y,対象,1,500,300,10,{}", jan(400)),
        ],
    );
    let mut rows = preview_import(&conn, &csv).unwrap().valid_rows;
    assert_eq!(rows.len(), 2);
    let before = (allocation_state(&conn), import_side_effects(&conn));
    let message = commit_refusal(commit_import(&mut conn, rows.clone(), vec!["Y".into()], ""));
    assert!(
        message.contains("Y") && message.contains("3 行目"),
        "{message}"
    );
    assert_eq!(
        (allocation_state(&conn), import_side_effects(&conn)),
        before
    );
    rows[1].product_code.clear();
    let message = commit_refusal(commit_import(&mut conn, rows, vec![], ""));
    assert!(
        message.contains("商品コード") && message.contains("3 行目"),
        "{message}"
    );
    assert_eq!(
        (allocation_state(&conn), import_side_effects(&conn)),
        before
    );
}

#[test]
#[serial]
fn test_allocation_req104_empty_keys_are_distinct_in_pair_conflict() {
    // REQ-104 / 30 §4.3: 未発番の空キーは、同じ商品の識別子ではない。
    let (dir, mut conn) = setup_test_db();
    let first = instore(1, 1, 1);
    let second = instore(2, 1, 1);
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[
            &format!(",赤,1,500,300,10,,{first}"),
            &format!(",青,2,500,300,10,,{second}"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    assert_eq!(preview.error_rows.len(), 2);
    for row in preview.error_rows {
        assert!(
            row.errors
                .iter()
                .any(|m| m.contains("仲間番号・枝番") && m.contains(&first) && m.contains(&second)),
            "{row:?}"
        );
    }
    let (message, field) = rejected_at(instore_csv::prepare_instore_code_csv(
        &mut conn,
        dir.path(),
        &csv,
        "",
    ));
    assert_eq!(field, "file_bytes");
    assert_eq!(message.matches("仲間番号・枝番").count(), 2);
}

fn check_numbered_csv(conn: &DbConnection, lines: &[&str], external: &[&str]) -> ParsedPreview {
    let csv = make_csv(&format!("{IMPORT_HEADER},店内コード"), lines);
    let parsed = parse_import_file(&csv).unwrap();
    let tx = conn.unchecked_transaction().unwrap();
    preview_parsed(
        &tx,
        &parsed,
        &external.iter().map(|s| s.to_string()).collect(),
    )
    .unwrap()
}

#[test]
#[serial]
fn test_allocation_req104_bad_shape_with_and_without_overlap() {
    // REQ-104 / TD-1338: 形式を誤っても番号の照合は続ける。準備には衝突した行の両方の理由を返す。
    let (_dir, mut conn) = setup_test_db();
    let number = jan(161);
    let bad = format!("BAD,形式違い,1,500,300,10,,{number}");
    let good = "OK,正常,1,500,300,10,,";
    let alone = check_numbered_csv(&conn, &[&bad, good], &[]);
    assert!(!alone.preview.has_number_conflict && alone.conflicts.is_empty());
    assert_eq!(alone.preview.error_rows[0].errors.len(), 1);
    let shape = &alone.preview.error_rows[0].errors[0];
    assert!(shape.contains("正しい番号ではありません"));

    let peer = format!("P,相手,1,500,300,10,{number},");
    let csv = check_numbered_csv(&conn, &[&bad, good, &peer], &[]);
    assert!(csv.preview.has_number_conflict);
    assert_eq!(csv.conflicts.len(), 3, "{:?}", csv.conflicts);
    assert!(csv.conflicts.contains(&(2, shape.clone())));
    assert!(csv
        .conflicts
        .iter()
        .any(|(n, m)| *n == 2 && m.contains("4 行目の「JANコード」")));
    assert!(csv
        .conflicts
        .iter()
        .any(|(n, m)| *n == 4 && m.contains("2 行目の「店内コード」")));

    seed_jan_product(&conn, "P", Some(&number), false);
    let db = check_numbered_csv(&conn, &[&bad, good], &[]);
    assert!(db.preview.has_number_conflict);
    assert_eq!(db.preview.valid_rows.len(), 1);
    let errors = &db.preview.error_rows[0].errors;
    assert_eq!(errors.len(), 2);
    assert!(errors.contains(shape) && errors.iter().any(|m| m.contains("P「商品P」 の元JAN")));
    assert_eq!(
        db.conflicts,
        errors.iter().map(|m| (2, m.clone())).collect::<Vec<_>>()
    );
    assert_eq!(
        commit_import(&mut conn, alone.preview.valid_rows, vec![], "")
            .unwrap()
            .created_count,
        1
    );
}

#[test]
#[serial]
fn test_allocation_req104_same_row_conflict_names_both_columns_once() {
    // REQ-104 / TD-1336: 同じ行の元JANと店内コードは両欄名を 1 件にまとめる。
    let (_dir, conn) = setup_test_db();
    let number = instore(1, 25, 1);
    let checked = check_numbered_csv(
        &conn,
        &[&format!("A,商品A,1,500,300,10,{number},{number}")],
        &[],
    );
    assert!(checked.preview.has_number_conflict);
    assert_eq!(checked.conflicts.len(), 1);
    let message = &checked.conflicts[0].1;
    assert!(
        message.contains("店内コード")
            && message.contains("JANコード")
            && message.contains(&number)
    );
}

#[test]
#[serial]
fn test_allocation_req104_held_jan_correction_cannot_clear_a_held_collision() {
    // REQ-104 / 30 §4.3: 行エラーが増えた後も、書けなかった訂正は相手の番号を許す理由にならない。
    let (_dir, conn) = setup_test_db();
    let key = jan(171);
    seed_jan_product(&conn, &key, Some(&jan(172)), false);
    let checked = check_numbered_csv(
        &conn,
        &[
            &format!("{key},訂正,1,不正,300,10,{key},"),
            &format!("B,別の行,1,500,300,10,{key},"),
        ],
        &[],
    );
    assert!(
        checked.preview.has_number_conflict,
        "{:?}",
        checked.preview.error_rows
    );
    assert!(checked
        .conflicts
        .iter()
        .any(|(n, m)| *n == 3 && m.contains("2 行目のエラーを直して")));
}

#[test]
#[serial]
fn test_allocation_req104_slot_groups_columns_by_number_and_keeps_all_causes() {
    // REQ-104 / TD-1336: 同じ枠でも記録と観測で番号が違えば別。両欄が同じ番号なら相手ごとに1件。
    let (_dir, conn) = setup_test_db();
    let (a, b) = (instore(1, 12, 1), instore(2, 13, 1));
    conn.execute(
        "UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=217",
        [&a],
    )
    .unwrap();
    plu_slot_repo::replace_unrecorded_codes(&conn, &[(217, b.clone())].into()).unwrap();
    let split = check_numbered_csv(
        &conn,
        &[&format!("{a},別々,1,500,300,10,{},{b}", jan(71))],
        &[],
    );
    assert_eq!(
        split.conflicts,
        vec![
            (
                2,
                format!("店内コード {b} は レジの PLU の 217 番の登録 {OVERLAP_TAIL}")
            ),
            (2, register_slot_message(&a, 217)),
        ]
    );

    for key in ["OUT1", "OUT2"] {
        seed_jan_product(&conn, key, Some(&a), false);
    }
    let both = check_numbered_csv(
        &conn,
        &[
            &format!("{a},両欄,1,500,300,10,,{a}"),
            &format!("B,別の行,1,500,300,10,{a},"),
        ],
        &[&a],
    );
    assert!(both.preview.has_number_conflict);
    let messages = &both.preview.error_rows[0].errors;
    assert_eq!(messages.len(), 5, "{messages:?}");
    for cause in [
        "217 番",
        "OUT1",
        "OUT2",
        "3 行目の「JANコード」",
        "対象外行の外部番号",
    ] {
        let message = messages.iter().find(|m| m.contains(cause)).unwrap();
        assert!(
            message.contains("店内コード")
                && message.contains("商品コード")
                && message.contains(&a),
            "{message}"
        );
        assert!(!message.contains("欄にも同じ番号"));
    }
    assert_eq!(both.conflicts.iter().filter(|(n, _)| *n == 2).count(), 5);
    let peer = both
        .conflicts
        .iter()
        .filter(|(n, _)| *n == 3)
        .collect::<Vec<_>>();
    assert_eq!(peer.len(), 1, "{peer:?}");
    assert!(
        peer[0].1.contains("2 行目")
            && peer[0].1.contains("商品コード")
            && peer[0].1.contains("店内コード")
    );
}

#[test]
#[serial]
fn test_allocation_req104_all_pair_peers_and_both_assignment_directions() {
    // REQ-104 / TD-1336: 3 部門の各行から他の 2 行と既存予約を示し、持込み元の予約も落とさない。
    let (_dir, conn) = setup_test_db();
    let reserved = instore(4, 17, 1);
    let original = instore(1, 21, 1);
    assert_eq!(instore_code::assign(&conn, "OUT", &reserved).unwrap(), None);
    assert_eq!(instore_code::assign(&conn, "A", &original).unwrap(), None);
    let before = allocation_state(&conn);
    let codes = [1, 2, 3].map(|dept| instore(dept, 17, 1));
    let checked = check_numbered_csv(
        &conn,
        &[
            &format!("A,商品A,1,500,300,10,,{}", codes[0]),
            &format!("B,商品B,2,500,300,10,,{}", codes[1]),
            &format!("C,商品C,3,500,300,10,,{}", codes[2]),
        ],
        &[],
    );
    assert!(checked.preview.has_number_conflict);
    assert_eq!(checked.conflicts.len(), 10, "{:?}", checked.conflicts);
    for (i, code) in codes.iter().enumerate() {
        let messages = &checked.preview.error_rows[i].errors;
        for (j, peer) in codes.iter().enumerate().filter(|(j, _)| *j != i) {
            assert!(messages
                .iter()
                .any(|m| m.contains(code)
                    && m.contains(&format!("{} 行目の店内コード {peer}", j + 2))));
        }
        assert!(messages
            .iter()
            .any(|m| m.contains(code) && m.contains("OUT") && m.contains(&reserved)));
        assert_eq!(messages.iter().any(|m| m.contains(&original)), i == 0);
    }
    assert_eq!(allocation_state(&conn), before);
}

#[test]
#[serial]
fn test_allocation_req104_pair_includes_assignment_without_reservation() {
    // REQ-104 / 30 §4.3: 予約だけが欠けても、別部門にある同じ組の割当は残る。
    let (_dir, conn) = setup_test_db();
    let existing = instore(1, 33, 1);
    seed_jan_product(&conn, "P", None, false);
    conn.execute(
        "UPDATE products SET instore_code=?1 WHERE product_code='P'",
        [&existing],
    )
    .unwrap();
    let incoming = instore(2, 33, 1);
    let checked = check_numbered_csv(&conn, &[&format!("Q,別品,2,500,300,10,,{incoming}")], &[]);
    assert!(checked.preview.has_number_conflict);
    assert_eq!(checked.conflicts.len(), 1);
    let message = &checked.conflicts[0].1;
    assert!(
        message.contains(&incoming)
            && message.contains(&existing)
            && message.contains("P「商品P」")
    );
}

#[test]
#[serial]
fn test_allocation_req104_trial_only_and_preexisting_reservation_with_csv_holder() {
    // REQ-104 / TD-1277・1336: 取消す試しの番号だけなら行どうしの案内。以前からある予約なら別の原因。
    let (_dir, mut conn) = setup_test_db();
    let number = instore(1, 17, 1);
    let a = format!("A,商品A,1,500,300,10,,{number}");
    let b = format!("B,商品B,1,500,300,10,,{number}");
    let trial = check_numbered_csv(&conn, &[&a, &b], &[]);
    assert_eq!(trial.conflicts.len(), 2);
    for (line, message) in &trial.conflicts {
        assert!(
            message.contains(&format!("{} 行目の「店内コード」", 5 - line))
                && !message.contains("発行")
        );
    }
    let original = instore(1, 18, 1);
    assert_eq!(instore_code::assign(&conn, "A", &number).unwrap(), None);
    assert_eq!(instore_code::assign(&conn, "B", &original).unwrap(), None);
    let before = allocation_state(&conn);
    let checked = check_numbered_csv(&conn, &[&a, &b], &[]);
    let errors = &checked.preview.error_rows[1].errors;
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(errors.iter().any(|m| m.contains("2 行目の「店内コード」")));
    assert!(errors.iter().any(|m| m.contains("別の商品（A）に発行")));
    assert!(errors
        .iter()
        .any(|m| m.contains(&original) && m.contains(&number)));

    let mut row = make_import_row("B", "別の品");
    row.instore_code = Some(number);
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![make_import_row("OK", "正常"), row],
        vec![],
        "",
    ));
    assert!(text.contains("別の商品（A）に発行"));
    assert_eq!(allocation_state(&conn), before);
}

#[test]
#[serial]
fn test_allocation_req104_no_overwrite_advice_for_persistent_conflicts() {
    // REQ-104 / TD-1336・1338: preview 後に生じた衝突も再検査。元JANを直しても残る衝突は上書きへ誘導しない。
    for cause in ["商品コード", "予約", "店内コード", "枠"] {
        let (_dir, mut conn) = setup_test_db();
        let number = instore(2, 13, 1);
        let input = if cause == "商品コード" {
            format!("N,持込み,1,500,300,10,,{number}")
        } else {
            format!("{number},持込み,1,500,300,10,{},", jan(175))
        };
        let checked = check_numbered_csv(&conn, &["OK,正常,1,500,300,10,,", &input], &[]);
        assert_eq!(checked.preview.valid_rows.len(), 2);
        if cause == "商品コード" {
            seed_jan_product(&conn, &number, Some(&jan(176)), false);
        } else {
            seed_jan_product(&conn, "P", Some(&number), false);
            match cause {
                "予約" => {
                    assert_eq!(instore_code::assign(&conn, "P", &number).unwrap(), None)
                }
                "店内コード" => {
                    conn.execute(
                        "UPDATE products SET instore_code=?1 WHERE product_code='P'",
                        [&number],
                    )
                    .unwrap();
                }
                _ => {
                    conn.execute("UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=217", [&number]).unwrap();
                }
            }
        }
        let before = allocation_state(&conn);
        let text = commit_refusal(commit_import(
            &mut conn,
            checked.preview.valid_rows,
            vec![],
            "",
        ));
        assert!(
            text.contains(&number) && text.contains("3 行目") && !text.contains("上書き"),
            "{cause}: {text}"
        );
        assert_eq!(allocation_state(&conn), before);
    }
}

#[test]
#[serial]
fn test_allocation_req104_key_names_csv_peer_existing_jan_and_register_slot_once() {
    let (_dir, conn) = setup_test_db();
    let number = instore(1, 10, 1);
    seed_jan_product(&conn, "OUT", Some(&number), false);
    conn.execute(
        "UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=217",
        [&number],
    )
    .unwrap();
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            &format!("N-1,一品目,1,500,300,10,{number}"),
            &format!("{number},二品目,1,500,300,10,{}", jan(112)),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    let row = preview.error_rows.iter().find(|r| r.line_no == 3).unwrap();
    assert_eq!(row.errors.len(), 3, "{:?}", row.errors);
    assert_eq!(
        row.errors[0],
        format!("商品コード {number} は OUT「商品OUT」 の元JAN {OVERLAP_TAIL}")
    );
    assert!(row.errors.contains(&register_slot_message(&number, 217)));
    assert!(row
        .errors
        .iter()
        .any(|m| m.contains("2 行目の「JANコード」")));
}

#[test]
#[serial]
fn test_allocation_req104_shared_instore_code_names_same_product_once_per_row() {
    let (_dir, mut conn) = setup_test_db();
    let product = create_product(&mut conn, default_create_request()).unwrap();
    let number = product.instore_code.unwrap();
    assert_eq!(product.product_code, number);
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[
            &format!("N-1,一品目,1,500,300,10,,{number}"),
            &format!("N-2,二品目,1,500,300,10,,{number}"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    for (line, peer) in [(2, 3), (3, 2)] {
        let row = preview
            .error_rows
            .iter()
            .find(|r| r.line_no == line)
            .unwrap();
        assert_eq!(row.errors.len(), 2, "{:?}", row.errors);
        assert!(row.errors[0].contains(&format!("{peer} 行目の「店内コード」")));
        assert!(row.errors[1].contains(&format!("別の商品（{number}）に発行")));
    }
}

#[test]
#[serial]
fn test_allocation_req104_shared_instore_code_names_held_jan_correction_after_peer() {
    let (_dir, conn) = setup_test_db();
    let number = instore(1, 10, 1);
    seed_jan_product(&conn, "R-1", Some(&number), false);
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[
            &format!("R-1,元JANを直す品,1,高い,300,10,{},", jan(134)),
            &format!("N-1,一品目,1,500,300,10,,{number}"),
            &format!("N-2,二品目,1,500,300,10,,{number}"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    for (line, peer) in [(3, 4), (4, 3)] {
        let row = preview
            .error_rows
            .iter()
            .find(|r| r.line_no == line)
            .unwrap();
        assert_eq!(row.errors.len(), 2, "{:?}", row.errors);
        assert!(row.errors[0].contains(&format!("{peer} 行目の「店内コード」")));
        assert!(row.errors[1].contains("2 行目（R-1「商品R-1」）は行エラー"));
        assert!(row.errors[1].contains("2 行目のエラーを直して"));
    }
}

#[test]
#[serial]
fn test_allocation_req104_import_new_row_key_equal_to_register_slot_is_rejected() {
    // REQ-104 / 30 §4.3（既知の占有〈external を含む〉。許す組「本人の旧い枠」は同じキーの品の上書きだけ）:
    // 新しい行の商品コードが、レジの枠にある番号（本人の元JAN ではない）と同じなら、preview は行・枠の番号と、
    // PLU をレジへ書いても枠が残ること・直し方の順を示し、確定の TX も同じ文で止める
    let (_dir, mut conn) = setup_test_db();
    let (key, actual) = (jan(66), jan(67));
    conn.execute(
        "UPDATE plu_slots SET status='external', scanning_code=?1 WHERE memory_no=217",
        [&key],
    )
    .unwrap();
    let row_message = register_slot_message(&key, 217);
    let csv = make_csv(
        IMPORT_HEADER,
        &[&format!(
            "{key},枠の番号がキーの新しい行,1,500,300,10,{actual}"
        )],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    assert_eq!(
        import_error_messages(&preview),
        vec![(2, row_message.clone())]
    );
    let mut wire = make_import_row(&key, "wire の行");
    wire.jan_code = Some(actual.clone());
    let before = allocation_state(&conn);
    let text = commit_refusal(commit_import(&mut conn, vec![wire], vec![], ""));
    assert!(
        text.starts_with(&format!(
            "商品 {key} の行（1 行目）: {row_message}。取込みを止めました"
        )),
        "{text}"
    );
    assert_eq!(allocation_state(&conn), before, "何も書かない");

    // 対照: レジに登録済みの番号を元JAN（＝キー）にする新しい行は通る（元JAN としてのレジ登録）
    let own_jan = preview_import(
        &conn,
        &make_csv(
            IMPORT_HEADER,
            &[&format!(
                "{key},枠の番号が元JANの新しい行,1,500,300,10,{key}"
            )],
        ),
    )
    .unwrap();
    assert!(
        !own_jan.has_number_conflict && own_jan.error_rows.is_empty(),
        "{:?}",
        own_jan.error_rows
    );

    // 対照: 店内コードが枠の番号と重なる行は、相手を示す文のまま（自分の店内コードを元JAN にはできないので、
    // 「JANコードの欄にも同じ番号を入れる」は直し方にならない）
    let brought = instore(1, 50, 1);
    conn.execute(
        "UPDATE plu_slots SET status='external', scanning_code=?1 WHERE memory_no=218",
        [&brought],
    )
    .unwrap();
    let preview = preview_import(
        &conn,
        &make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード",
            &[&format!("X-9,持込みの店内コード,1,500,300,10,,{brought}")],
        ),
    )
    .unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![(
            2,
            format!("店内コード {brought} は レジの PLU の 218 番の登録 {OVERLAP_TAIL}")
        )]
    );
}

#[test]
#[serial]
fn test_allocation_req101_own_reserved_number_on_register_slot_passes_overwrite_and_reregister() {
    // REQ-101・REQ-104 / 30 §4.3（許す組「本人の旧い枠」: 本人に予約済みの番号のレジ枠）、71 §71.7 手順 6a:
    // レジの枠に載っている自分の店内コードは、上書きの行でも、復元の後の再登録でも衝突にしない。
    // 別の品がその番号を持ち込む行は止める
    let (_dir, mut conn) = setup_test_db();
    let code = create_product(&mut conn, default_create_request())
        .unwrap()
        .product_code;
    conn.execute(
        "UPDATE plu_slots SET status='active', scanning_code=?1 WHERE memory_no=217",
        [&code],
    )
    .unwrap();
    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード";
    let own = preview_import(
        &conn,
        &make_csv(
            header,
            &[&format!("{code},名前を直す,2,500,300,10,,{code}")],
        ),
    )
    .unwrap();
    assert!(
        !own.has_number_conflict && own.error_rows.is_empty() && own.duplicate_rows.len() == 1,
        "{:?}",
        own.error_rows
    );
    let other = preview_import(
        &conn,
        &make_csv(header, &[&format!("K-2,別の品,2,500,300,10,,{code}")]),
    )
    .unwrap();
    assert!(other.has_number_conflict, "{:?}", other.error_rows);

    conn.execute("DELETE FROM products WHERE product_code = ?1", [&code])
        .unwrap();
    let restored = create_product(
        &mut conn,
        ProductCreateRequest {
            name: "登録し直す品".to_string(),
            reregister: Some(ProductReregisterTarget {
                product_code: code.clone(),
                instore_code: code.clone(),
            }),
            ..default_create_request()
        },
    )
    .unwrap();
    assert_eq!(restored.instore_code.as_deref(), Some(code.as_str()));
}

#[test]
#[serial]
fn test_import_req104_overwrite_moving_jan_to_product_outside_csv_is_row_error() {
    // REQ-104 / 30 §4.8（CSV に載らない既存品と同じ元JAN になる行）・§4.9 手順 1・§4.3 元JAN訂正:
    // 登録済みの品 P の元JAN を、CSV に載らない登録済みの品 R と同じ元JAN へ上書きする行は、相手の品名と
    // 「その行も CSV に入れて準備からやり直す」を示す行 error（番号の無い共有の元JAN を作らない）。
    // 修正の画面では元JAN を直せないので「商品登録の画面から」とは書かない。確定の TX は、確定に入っていない相手の品を
    // 名指し（上書きを選ばなかった行かもしれない）、その行が無いときの直し方に同じ文を添える
    let (_dir, mut conn) = setup_test_db();
    let (j1, j2) = (jan(81), jan(82));
    seed_jan_product(&conn, "P-1", Some(&j1), false);
    seed_jan_product(&conn, "R-1", Some(&j2), false);
    let row_message = "同じ元JANの商品「商品R-1」がこのCSVにありません。その商品の行もこのCSVに入れて、番号入りCSVの準備からやり直してください";
    let p_row = format!("P-1,元JANをRと同じに,1,500,300,10,{j2}");
    let preview = preview_import(&conn, &make_csv(IMPORT_HEADER, &[&p_row])).unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![(2, row_message.to_string())]
    );
    assert!(preview.duplicate_rows.is_empty() && preview.valid_rows.is_empty());

    let mut wire = make_import_row("P-1", "wire の行");
    wire.jan_code = Some(j2.clone());
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![wire],
        vec!["P-1".to_string()],
        "",
    ));
    assert_eq!(
            text,
            "商品 P-1 の行（1 行目）: 同じ元JANの商品 R-1「商品R-1」の行も一緒に取り込む必要があります。このCSVに R-1「商品R-1」の行があれば、その行の上書きも選んでから確定してください。無ければ、その商品の行もこのCSVに入れて、番号入りCSVの準備からやり直してください。取込みを止めました（どの行も取り込んでいません）"
        );
    assert_eq!(stored(&conn, "P-1").jan_code.as_deref(), Some(j1.as_str()));

    // 相手の行も CSV に入れると、2 行とも要採番行（準備で両方に番号が付く）
    let both = preview_import(
        &conn,
        &make_csv(
            IMPORT_HEADER,
            &[&p_row, &format!("R-1,相手の行,1,500,300,10,{j2}")],
        ),
    )
    .unwrap();
    assert!(both.error_rows.is_empty(), "{:?}", both.error_rows);
    assert_eq!(both.needs_number_lines, vec![2, 3]);

    // 対照: 元JAN を変えない上書き（同じ元JAN の登録済みの品が CSV の外にいても、新しく仲間に入る行ではない）は通る
    seed_jan_product(&conn, "S-1", Some(&j1), false);
    let unchanged = preview_import(
        &conn,
        &make_csv(
            IMPORT_HEADER,
            &[&format!("P-1,名前だけ直す,1,500,300,10,{j1}")],
        ),
    )
    .unwrap();
    assert!(
        unchanged.error_rows.is_empty(),
        "{:?}",
        unchanged.error_rows
    );
    assert_eq!(unchanged.duplicate_rows.len(), 1);
}

/// 確定に渡す行（preview が返した行をそのまま使う）
fn import_row_of(preview: &ImportPreview, key: &str) -> ImportRow {
    preview
        .valid_rows
        .iter()
        .chain(preview.duplicate_rows.iter().map(|row| &row.import_row))
        .find(|row| row.product_code == key)
        .unwrap_or_else(|| panic!("{key} の行が preview にありません"))
        .clone()
}

#[test]
#[serial]
fn test_allocation_req104_number_freed_by_jan_correction_in_same_csv_passes_in_one_import() {
    // REQ-104 / 30 §4.3（同じ CSV が元JAN を直す品は、確定の後の値で見る。TD-1274）・§4.8 手順 4・§4.9 手順 1:
    // 登録済みの品の元JAN を直す行（別の番号へ・空欄へ）と、その品の今の元JAN を商品コードにする新しい行は、
    // 1 回の取込みで通る。preview と確定は同じ判定で、新しい行を先に書く順でも当たらない。
    // 直す行を外した確定は、今の元JAN と当たって確定全体を戻し、永続変更を残さない
    let (_dir, mut conn) = setup_test_db();
    let (now_jan, corrected, cleared) = (jan(91), jan(92), jan(94));
    seed_jan_product(&conn, "R-1", Some(&now_jan), false);
    seed_jan_product(&conn, "R-2", Some(&cleared), false);
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            &format!("R-1,元JANを直す品,1,500,300,10,{corrected}"),
            &format!("{now_jan},直す前の番号がキーの行,1,500,300,10,{}", jan(93)),
            "R-2,元JANを消す品,1,500,300,10,",
            &format!("{cleared},消す前の番号がキーの行,1,500,300,10,{}", jan(95)),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(!preview.has_number_conflict);
    assert_eq!(import_error_messages(&preview), vec![]);
    assert!(preview.needs_number_lines.is_empty());
    assert_eq!(
        preview
            .duplicate_rows
            .iter()
            .find(|r| r.existing_product_code == "R-2")
            .unwrap()
            .after_sales_number,
        None
    );

    // 直す行（R-1）の上書きを選ばない確定は、確定全体を戻して永続変更を残さず、上書きの要る相手を品（キーと品名）で名指す。
    // 確定は選ばなかった行を受け取らないので行番号は示さない。画面に残って選び直せるので、ファイルの選び直しは求めない
    let before = allocation_state(&conn);
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![import_row_of(&preview, &now_jan)],
        vec![],
        "",
    ));
    assert_eq!(
            text,
            format!(
                "商品 {now_jan} の行（3 行目）: 商品コード {now_jan} は R-1「商品R-1」 の元JAN と重なっています。{}。取込みを止めました（どの行も取り込んでいません）",
                unselected_row_fix("R-1「商品R-1」")
            )
        );
    assert_eq!(allocation_state(&conn), before, "何も書かない");

    let result = commit_import(
        &mut conn,
        vec![
            import_row_of(&preview, &now_jan),
            import_row_of(&preview, &cleared),
            import_row_of(&preview, "R-1"),
            import_row_of(&preview, "R-2"),
        ],
        vec!["R-1".to_string(), "R-2".to_string()],
        "",
    )
    .unwrap();
    assert_eq!((result.created_count, result.updated_count), (2, 2));
    assert_eq!(stored(&conn, "R-1").jan_code, Some(corrected));
    assert_eq!(stored(&conn, "R-2").jan_code, None);
    assert_eq!(stored(&conn, &now_jan).jan_code, Some(jan(93)));
    assert_eq!(stored(&conn, &cleared).jan_code, Some(jan(95)));
}

#[test]
#[serial]
fn test_allocation_req104_number_kept_after_same_csv_stays_conflict() {
    // REQ-104 / 30 §4.3（確定の後の値で見る。TD-1274）: 外れるのは、同じ CSV が元JAN を別の値へ直す品の今の元JAN だけ。
    // 同じ CSV で元JAN を変えない品（S-1）と、CSV に載らない品（T-1）の元JAN とは、引き続き衝突する。
    // preview と確定は同じ文で、確定は何も書かない
    let (_dir, mut conn) = setup_test_db();
    let (freed, kept, outside) = (jan(96), jan(97), jan(98));
    seed_jan_product(&conn, "R-1", Some(&freed), false);
    seed_jan_product(&conn, "S-1", Some(&kept), false);
    seed_jan_product(&conn, "T-1", Some(&outside), false);
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            &format!("R-1,元JANを直す品,1,500,300,10,{}", jan(99)),
            &format!("S-1,元JANを変えない品,1,500,300,10,{kept}"),
            &format!("{freed},直す品の今の番号,1,500,300,10,{}", jan(100)),
            &format!("{kept},変えない品の今の番号,1,500,300,10,{}", jan(101)),
            &format!("{outside},CSVに無い品の今の番号,1,500,300,10,{}", jan(102)),
        ],
    );
    let row_tail = "と重なっています。元の資料を確かめて直し、もう一度読み込んでください";
    let kept_message = format!("JANコード {kept} は 5 行目の「商品コード」{row_tail}");
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(preview.has_number_conflict);
    assert_eq!(
        import_error_messages(&preview),
        vec![
            (3, kept_message.clone()),
            (
                5,
                format!("商品コード {kept} は 3 行目の「JANコード」{row_tail}")
            ),
            (
                6,
                format!("商品コード {outside} は T-1「商品T-1」 の元JAN {OVERLAP_TAIL}")
            ),
        ]
    );

    let wire = |key: &str, jan_code: String, line_no: usize| {
        let mut row = make_import_row(key, "wire の行");
        row.jan_code = Some(jan_code);
        row.line_no = line_no;
        row
    };
    let before = allocation_state(&conn);
    let text = commit_refusal(commit_import(
        &mut conn,
        vec![
            wire("R-1", jan(99), 2),
            wire("S-1", kept.clone(), 3),
            wire(&freed, jan(100), 4),
            wire(&kept, jan(101), 5),
        ],
        vec!["R-1".to_string(), "S-1".to_string()],
        "",
    ));
    assert!(
        text.starts_with(&format!(
            "商品 S-1 の行（3 行目）: {kept_message}。取込みを止めました"
        )),
        "{text}"
    );
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(stored(&conn, "R-1").jan_code, Some(freed));
}

#[test]
#[serial]
fn test_allocation_req104_jan_swap_between_registered_products_passes_in_one_import() {
    // REQ-104 / 30 §4.3・§4.9 手順 2（TD-1274）: 登録済みの 2 品の元JAN の入れ替え（A の今の元JAN を B が取り、
    // B の今の元JAN を A が取る）は、1 回の取込みで通る。元JAN をキーにした単独品どうし（相手のキーと同じ番号の
    // 元JAN になる）でも、別のキーの品どうしでも同じ。書く順で一意の制約・照合に当たらない
    let (_dir, mut conn) = setup_test_db();
    let (j1, j2, j3, j4) = (jan(111), jan(112), jan(113), jan(114));
    seed_jan_product(&conn, &j1, Some(&j1), false);
    seed_jan_product(&conn, &j2, Some(&j2), false);
    seed_jan_product(&conn, "A-1", Some(&j3), false);
    seed_jan_product(&conn, "B-1", Some(&j4), false);
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            &format!("{j1},単独品1,1,500,300,10,{j2}"),
            &format!("{j2},単独品2,1,500,300,10,{j1}"),
            &format!("A-1,別キーの品A,1,500,300,10,{j4}"),
            &format!("B-1,別キーの品B,1,500,300,10,{j3}"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(!preview.has_number_conflict);
    assert_eq!(import_error_messages(&preview), vec![]);
    assert!(preview.needs_number_lines.is_empty());

    let keys = [j1.as_str(), j2.as_str(), "A-1", "B-1"];
    let result = commit_import(
        &mut conn,
        keys.iter()
            .map(|key| import_row_of(&preview, key))
            .collect(),
        keys.iter().map(|key| key.to_string()).collect(),
        "",
    )
    .unwrap();
    assert_eq!((result.created_count, result.updated_count), (0, 4));
    for (key, expected) in [
        (&j1, &j2),
        (&j2, &j1),
        (&"A-1".to_string(), &j4),
        (&"B-1".to_string(), &j3),
    ] {
        assert_eq!(
            stored(&conn, key).jan_code.as_ref(),
            Some(expected),
            "{key}"
        );
    }
}

#[test]
#[serial]
fn test_allocation_req104_key_that_becomes_own_jan_in_same_csv_lets_new_row_share_that_jan() {
    // REQ-104 / 30 §4.3（確定の後の値で見る。TD-1274 と同じ型）: 商品コードと今の元JAN が違う登録済みの品（元JAN を
    // 直した先登録品）の元JAN を、同じ CSV で商品コードと同じ番号へ戻す。確定の後は「自分の元JAN と同じ番号のキー」
    // なので、その番号を元JAN にする新しい行は、キーとの衝突にしない（番号の要る仲間として準備へ進む）
    let (_dir, conn) = setup_test_db();
    let (key, now_jan) = (jan(121), jan(122));
    seed_jan_product(&conn, &key, Some(&now_jan), false);
    let csv = make_csv(
        IMPORT_HEADER,
        &[
            &format!("{key},元JANをキーの番号へ戻す品,1,500,300,10,{key}"),
            &format!("N-1,同じ元JANの新しい品,1,500,300,10,{key}"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert!(!preview.has_number_conflict, "{:?}", preview.error_rows);
    assert_eq!(import_error_messages(&preview), vec![]);
    assert_eq!(preview.needs_number_lines, vec![2, 3]);
}

#[test]
#[serial]
fn test_allocation_req104_reserved_product_bringing_another_number_is_named_in_preview_and_commit()
{
    // REQ-104 / 30 §4.3（割当は動かない）・§4.8 手順 4・§4.9 手順 1: 登録済みで番号が空の品に予約済みの番号が
    // あるとき（準備だけの予約）、CSV が別の番号を持ち込んだら、preview と確定の両方で品の予約の番号を名指して止める
    // （予約の UNIQUE の生の error にしない）。採番位置・予約・商品は前と同じ
    let (_dir, mut conn) = setup_test_db();
    seed_jan_product(&conn, "P-1", Some(&jan(141)), false);
    let (reserved, brought) = (instore(1, 1, 1), instore(1, 7, 1));
    assert_eq!(instore_code::assign(&conn, "P-1", &reserved).unwrap(), None);
    let csv = make_csv(
        &format!("{IMPORT_HEADER},店内コード"),
        &[&format!(
            "P-1,予約済みの品,1,500,300,10,{},{brought}",
            jan(141)
        )],
    );
    let message = format!(
            "この商品には店内コード {reserved} を発行済みです。{brought} には付け替えられません。番号入りCSVの店内コードの欄を変えずに戻してください"
        );
    let before = allocation_state(&conn);

    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(import_error_messages(&preview), vec![(2, message.clone())]);
    assert!(preview.has_number_conflict);
    assert_eq!(allocation_state(&conn), before);

    let mut row = make_import_row("P-1", "予約済みの品");
    row.line_no = 2;
    row.jan_code = Some(jan(141));
    row.instore_code = Some(brought.clone());
    let refusal = commit_import(&mut conn, vec![row], vec!["P-1".to_string()], "").unwrap_err();
    assert_eq!(
            refusal.to_string(),
            BizError::ValidationFailed(format!(
                "商品 P-1 の行（2 行目）: {message}。取込みを止めました（どの行も取り込んでいません）。ファイルを選び直してもう一度読み込んでください"
            ))
            .to_string()
        );
    assert_eq!(allocation_state(&conn), before);
    assert_eq!(stored(&conn, "P-1").instore_code, None);
}

#[test]
#[serial]
fn test_allocation_req104_row_error_row_is_not_counted_as_same_jan_partner() {
    // REQ-104 / 30 §4.8 の冒頭（要採番行）・§4.3: 行エラーの行は確定に入らないので、同じ元JAN の相手に数えない。
    // 相手が行エラーの 1 行だけなら、残る行は単独品のまま取り込める（要採番にしない。準備も発番しない）
    let (_dir, conn) = setup_test_db();
    let csv = |price: &str| {
        make_csv(
            IMPORT_HEADER,
            &[
                &format!("N-1,取り込める色,1,500,300,10,{}", jan(151)),
                &format!("N-2,行エラーの色,1,{price},300,10,{}", jan(151)),
            ],
        )
    };
    let preview = preview_import(&conn, &csv("高い")).unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![(3, "売価が不正です".to_string())]
    );
    assert_eq!(preview.needs_number_lines, Vec::<usize>::new());
    assert_eq!(
        preview
            .valid_rows
            .iter()
            .map(|row| row.product_code.as_str())
            .collect::<Vec<_>>(),
        vec!["N-1"]
    );
    // 対照: 行エラーを直すと、2 行とも要採番行になる
    let fixed = preview_import(&conn, &csv("500")).unwrap();
    assert_eq!(fixed.needs_number_lines, vec![2, 3]);
}

#[test]
#[serial]
fn test_allocation_req104_row_error_on_correcting_row_keeps_conflict_and_names_that_row() {
    // REQ-104 / 30 §4.3（確定に入らない行は、元JAN を直す側に数えない）・§4.8 手順 4: 元JAN を直す行が行エラーなら、
    // その行は確定に入らず、品の元JAN は今の値のまま残る。その番号を使う行は preview で重なりとして出し、
    // 直す行の行番号と直し方を示す。「キーが自分の元JAN になる」訂正（上の試験）の行が行エラーのときも同じ
    let (_dir, conn) = setup_test_db();
    let (now_jan, key, key_jan) = (jan(131), jan(132), jan(133));
    seed_jan_product(&conn, "R-1", Some(&now_jan), false);
    seed_jan_product(&conn, &key, Some(&key_jan), false);
    let csv = |price: &str| {
        make_csv(
            IMPORT_HEADER,
            &[
                &format!("R-1,元JANを直す品,1,{price},300,10,{}", jan(134)),
                &format!("{now_jan},直す前の番号がキーの行,1,500,300,10,{}", jan(135)),
                &format!("{key},元JANをキーの番号へ戻す品,1,{price},300,10,{key}"),
                &format!("N-1,同じ元JANの新しい品,1,500,300,10,{key}"),
            ],
        )
    };
    let held = |line: usize, product: &str| {
        format!(
                "{line} 行目がこの商品の元JAN を直すと重なりは無くなりますが、{line} 行目（{product}）は行エラーのため取り込まれません。{line} 行目のエラーを直して、もう一度読み込んでください"
            )
    };

    let preview = preview_import(&conn, &csv("高い")).unwrap();
    let errors = import_error_messages(&preview);
    assert_eq!(
        errors.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
        vec![2, 3, 4, 5],
        "{errors:?}"
    );
    assert_eq!(
        errors[1].1,
        format!(
            "商品コード {now_jan} は R-1「商品R-1」 の元JAN と重なっています。{}",
            held(2, "R-1「商品R-1」")
        )
    );
    assert_eq!(
        errors[3].1,
        format!(
            "JANコード {key} は 4 行目の「商品コード」と重なっています。{}",
            held(4, &format!("{key}「商品{key}」"))
        )
    );
    assert!(preview.has_number_conflict, "番号の衝突として確定を止める");
    assert!(preview.valid_rows.is_empty() && preview.needs_number_lines.is_empty());

    // 対照: 直す行の行エラーを直すと、同じ CSV が 1 回で通る
    let fixed = preview_import(&conn, &csv("500")).unwrap();
    assert_eq!(import_error_messages(&fixed), vec![]);
    assert!(!fixed.has_number_conflict);

    // 対照: 同じ商品コードの 2 つ目の行（行エラー）は、確定に入る 1 つ目の行の訂正を止めない
    let twice = make_csv(
        IMPORT_HEADER,
        &[
            &format!("R-1,元JANを直す品,1,500,300,10,{}", jan(134)),
            &format!("{now_jan},直す前の番号がキーの行,1,500,300,10,{}", jan(135)),
            &format!("R-1,同じ商品コードの 2 つ目,1,500,300,10,{}", jan(137)),
        ],
    );
    let preview = preview_import(&conn, &twice).unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![(4, "CSV内で商品コードが重複しています".to_string())]
    );
    assert!(!preview.has_number_conflict);
    assert_eq!(
        (preview.valid_rows.len(), preview.duplicate_rows.len()),
        (1, 1)
    );
}

#[test]
#[serial]
fn test_import_req104_row_error_on_partner_row_stops_new_color_and_names_that_row() {
    // REQ-104 / 30 §4.8（CSV に載らない既存品と同じ元JAN になる行）: 同じ元JAN の登録済みの品の行が行エラーなら、
    // その行は確定に入らないので、相手が CSV に無いのと同じに扱う。新しい色の行は preview で止め、
    // 相手の行の行番号と直し方を示す（準備へは進めない）
    let (_dir, conn) = setup_test_db();
    let shared = jan(136);
    seed_jan_product(&conn, "A-REG", Some(&shared), false);
    let csv = |price: &str| {
        make_csv(
            IMPORT_HEADER,
            &[
                &format!("A-REG,登録済みの色,1,{price},300,10,{shared}"),
                &format!("N-1,新しい色,1,500,300,10,{shared}"),
            ],
        )
    };

    let preview = preview_import(&conn, &csv("高い")).unwrap();
    let errors = import_error_messages(&preview);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(
            errors[1],
            (
                3,
                "同じ元JANの商品「商品A-REG」の行はこのCSVにありますが、2 行目（A-REG「商品A-REG」）は行エラーのため取り込まれません。2 行目のエラーを直して、もう一度読み込んでください".to_string()
            )
        );
    assert!(preview.needs_number_lines.is_empty());

    // 対照: 相手の行の行エラーを直すと、2 行とも要採番行
    let fixed = preview_import(&conn, &csv("500")).unwrap();
    assert_eq!(import_error_messages(&fixed), vec![]);
    assert_eq!(fixed.needs_number_lines, vec![2, 3]);
}

#[test]
#[serial]
fn test_import_req104_shared_jan_rows_need_numbers_and_commit_rechecks() {
    // REQ-104 / 30 §4.8（要採番行・CSV 外の色追加）・§4.9 手順 1（D-188）。
    // 旧い「同じ JAN の商品があるため、在庫連動にできません」の行 error は、同じ元JAN の品が各品の連動を保つ設計で外した
    let (_dir, mut conn) = setup_test_db();
    let (ja, jc, jd, jn) = (jan(11), jan(12), jan(13), jan(14));
    seed_jan_product(&conn, "A-LINK", Some(&ja), true);
    seed_jan_product(&conn, "C-OFF", Some(&jc), false);
    seed_jan_product(&conn, "D-OFF", Some(&jd), false);
    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード,POS在庫連動";
    let csv = make_csv(
        header,
        &[
            &format!("A-LINK,連動の上書き,1,500,300,10,{jc},"),
            &format!("C-OFF,非連動の上書き,1,500,300,10,{ja},"),
            &format!("N-1,CSV に無い品の色,1,500,300,10,{jd},1"),
            &format!("N-2,同じ元JANの先,1,500,300,10,{jn},1"),
            &format!("N-3,同じ元JANの後,1,500,300,10,{jn},1"),
            "N-4,正常,1,500,300,10,,",
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    // CSV に載らない登録済みの品（D-OFF）と同じ元JAN の色は、相手の品名を示す行 error
    assert_eq!(
            import_error_messages(&preview),
            vec![(
                4,
                "同じ元JANの商品「商品D-OFF」がこのCSVにありません。この色は商品登録の画面から足してください（そこなら両方に番号が付きます）".to_string()
            )]
        );
    // 同じ元JAN の 2 行は要採番行（キーを書いていても）。元JAN を入れ替える上書きは重複の行のまま
    assert_eq!(preview.needs_number_lines, vec![5, 6]);
    assert!(!preview.has_number_conflict);
    let valid: Vec<&str> = preview
        .valid_rows
        .iter()
        .map(|row| row.product_code.as_str())
        .collect();
    assert_eq!(valid, vec!["N-4"]);
    let duplicates: Vec<&str> = preview
        .duplicate_rows
        .iter()
        .map(|row| row.existing_product_code.as_str())
        .collect();
    assert_eq!(duplicates, vec!["A-LINK", "C-OFF"]);

    // 確定 (a): preview の後に別の経路で同じ元JAN の商品が登録された → 相手の品名を示し、何も書かずに全体を戻す
    let jx = jan(15);
    let csv = make_csv(
        header,
        &[
            "N-5,正常,1,500,300,10,,",
            &format!("X-1,連動,1,500,300,10,{jx},1"),
        ],
    );
    let preview = preview_import(&conn, &csv).unwrap();
    assert_eq!(preview.valid_rows.len(), 2);
    seed_jan_product(&conn, "Y-LINK", Some(&jx), true);
    let before = product_count(&conn);
    let error = commit_import(&mut conn, preview.valid_rows, vec![], "").unwrap_err();
    let BizError::ValidationFailed(text) = error else {
        panic!("ValidationFailed を期待しました: {error:?}")
    };
    assert_eq!(
            text,
            "商品 X-1 の行（3 行目）: 同じ元JANの商品 Y-LINK「商品Y-LINK」の行も一緒に取り込む必要があります。このCSVに Y-LINK「商品Y-LINK」の行があれば、その行の上書きも選んでから確定してください。無ければ、この色は商品登録の画面から足してください（そこなら両方に番号が付きます）。取込みを止めました（どの行も取り込んでいません）"
        );
    assert_eq!(product_count(&conn), before);

    // 確定 (b): 上書きを選んだ 2 行が同じ新しい元JAN になるのに店内コードが無い → 行を名指して全体を戻す
    let (jp1, jp2, jz) = (jan(16), jan(17), jan(18));
    seed_jan_product(&conn, "P-1", Some(&jp1), true);
    seed_jan_product(&conn, "P-2", Some(&jp2), false);
    let mut p1 = make_import_row("P-1", "上書き1");
    p1.jan_code = Some(jz.clone());
    let mut p2 = make_import_row("P-2", "上書き2");
    p2.jan_code = Some(jz.clone());
    let error = commit_import(
        &mut conn,
        vec![p1, p2],
        vec!["P-1".to_string(), "P-2".to_string()],
        "",
    )
    .unwrap_err();
    assert!(
        matches!(&error, BizError::ValidationFailed(text)
                if text.starts_with("商品 P-1 の行（1 行目）: 同じ元JANの商品に店内コードがまだ入っていません。番号入りCSVを準備してから取り込んでください。")),
        "{error:?}"
    );
    let p1 = product_repo::find_by_product_code(&conn, "P-1")
        .unwrap()
        .unwrap();
    assert_eq!(p1.product.jan_code.as_deref(), Some(jp1.as_str()));
}

const RECOUNT_REQUIRED: &str =
    "連動しない間の売上があります。今の数を入れてから在庫連動にしてください";

fn start_link(conn: &mut DbConnection, code: &str) -> Result<ProductUpdateResult, BizError> {
    update_product(
        conn,
        code,
        &ProductUpdateRequest {
            pos_stock_sync: Some(true),
            ..Default::default()
        },
    )
}

#[test]
#[serial]
fn test_update_product_req102_start_stock_link_judges_settlements_by_import_cursor() {
    // REQ-102 / ADR D3・D8（在庫連動を始める検査の判定の n も取込みのカーソルで求める。
    // Codex の closure の Gated Amendment）/ b1 Matrix J7: 精算 1 の後の入れ直し → 取消 → 同じ番号の
    // 新しい精算 1 の連動なしの売上は、計数に「入る」と確かめられないので在庫連動を始められない
    use crate::biz::stock_ledger::settlement_support::{insert_fresh_count, roll_back};
    let (_dir, mut conn) = setup_test_db();
    seed_jan_product(&conn, "P-REUSED", None, false);
    let i1 = settlement(&conn, 1, "2026-05-09");
    insert_fresh_count(&conn, "P-REUSED", 5, "2026-05-10");
    roll_back(&conn, i1);
    let i2 = settlement(&conn, 1, "2026-05-11");
    z004_sale(&conn, "P-REUSED", i2, 1, 100, false);
    match start_link(&mut conn, "P-REUSED") {
        Err(BizError::StocktakeGuard { message, recovery }) => {
            assert_eq!(message, RECOUNT_REQUIRED);
            assert_eq!(recovery.code, StocktakeRecoveryCode::RecountRequired);
        }
        other => panic!("recount_required を期待しました: {other:?}"),
    }
}

#[test]
#[serial]
fn test_update_product_req102_start_stock_link_requires_recount() {
    // REQ-102 / ADR D8 / 30（b1 Matrix J4）: 連動なしの Z004 の売上が全て効く計数に「入る」ときだけ在庫連動を
    // 始められる。「入らない」「決まらない」・衝突・計数が無く売上がある → recount_required と回復先。
    // 同じ元JAN の品があっても拒否の理由は増えない（各品の連動を保つ。D-188）: P-BOTH も売上の検査だけで決まる
    let (_dir, mut conn) = setup_test_db();
    let shared = jan(21);
    for code in [
        "P-NOCOUNT",
        "P-SAMEDAY",
        "P-CONFLICT",
        "P-COUNTED",
        "P-BOTH",
    ] {
        seed_jan_product(
            &conn,
            code,
            (code == "P-BOTH").then_some(shared.as_str()),
            false,
        );
    }
    seed_jan_product(&conn, "Q-SHARED", Some(&shared), false);
    seed_jan_product(&conn, "P-ZERO", None, false);
    let import_id = settlement(&conn, 1, "2026-04-02");
    for code in [
        "P-NOCOUNT",
        "P-SAMEDAY",
        "P-CONFLICT",
        "P-COUNTED",
        "P-BOTH",
    ] {
        z004_sale(&conn, code, import_id, 1, 100, false);
    }
    // 数量・金額とも 0 の行は売上として数えない
    z004_sale(&conn, "P-ZERO", import_id, 0, 0, false);
    insert_count(&conn, "P-SAMEDAY", 5, "2026-04-02", None);
    insert_count(&conn, "P-CONFLICT", 1, "2026-04-03", None);
    insert_count(&conn, "P-CONFLICT", 2, "2026-04-03", None);
    insert_count(&conn, "P-COUNTED", 5, "2026-04-03", None);

    for code in ["P-NOCOUNT", "P-SAMEDAY", "P-CONFLICT", "P-BOTH"] {
        match start_link(&mut conn, code) {
            Err(BizError::StocktakeGuard { message, recovery }) => {
                assert_eq!(message, RECOUNT_REQUIRED, "{code}");
                assert_eq!(recovery.code, StocktakeRecoveryCode::RecountRequired);
                assert_eq!(recovery.targets.len(), 1);
                assert_eq!(recovery.targets[0].product_code, code);
                assert_eq!(recovery.targets[0].action, CountRecoveryAction::CountNow);
                assert_eq!(recovery.targets[0].stocktake_item_id, None);
                assert!(recovery.settlement_pending.is_none());
            }
            other => panic!("{code}: recount_required を期待しました: {other:?}"),
        }
        let product = product_repo::find_by_product_code(&conn, code)
            .unwrap()
            .unwrap();
        assert!(!product.product.pos_stock_sync, "{code}");
    }
    start_link(&mut conn, "P-COUNTED").unwrap();
    start_link(&mut conn, "P-ZERO").unwrap();

    // 進行中の棚卸しに明細があれば回復先は active_count と明細
    let stocktake = crate::biz::stocktake_service::start_stocktake(&mut conn).unwrap();
    match start_link(&mut conn, "P-NOCOUNT") {
        Err(BizError::StocktakeGuard { recovery, .. }) => {
            let target = &recovery.targets[0];
            assert_eq!(target.action, CountRecoveryAction::ActiveCount);
            assert_eq!(target.stocktake_id, Some(stocktake.stocktake_id));
            assert!(target.stocktake_item_id.is_some());
        }
        other => panic!("recount_required を期待しました: {other:?}"),
    }
}

#[test]
#[serial]
fn test_import_req104_start_stock_link_row_error() {
    // REQ-104 / ADR D8 / 30（b1 Matrix J5）: 一括 import の上書きで連動を始める行も同じ検査で行の error。
    // 同じ元JAN の品（F-SHARED）があっても各品の連動を保つので、E-BOTH も数え直しの文になる（D-188）。
    // 確定の TX で当たれば確定全体を戻す
    let (_dir, mut conn) = setup_test_db();
    let shared = jan(31);
    seed_jan_product(&conn, "C-SALE", None, false);
    seed_jan_product(&conn, "E-BOTH", Some(&shared), false);
    seed_jan_product(&conn, "F-SHARED", Some(&shared), false);
    seed_jan_product(&conn, "G-LATER", None, false);
    let import_id = settlement(&conn, 1, "2026-04-02");
    z004_sale(&conn, "C-SALE", import_id, 1, 100, false);
    z004_sale(&conn, "E-BOTH", import_id, 1, 100, false);
    let header = "商品コード,商品名,部門ID,売価,原価,税率,JANコード,POS在庫連動";
    let preview = preview_import(
        &conn,
        &make_csv(
            header,
            &[
                "C-SALE,連動にする,1,500,300,10,,1",
                &format!("E-BOTH,連動にする,1,500,300,10,{shared},1"),
                "G-LATER,連動にする,1,500,300,10,,1",
            ],
        ),
    )
    .unwrap();
    assert_eq!(
        import_error_messages(&preview),
        vec![
            (2, RECOUNT_REQUIRED.to_string()),
            (3, RECOUNT_REQUIRED.to_string()),
        ]
    );
    assert_eq!(preview.duplicate_rows.len(), 1);
    // preview の後に連動なしの売上を取り込んだ → 確定の TX で当たり全体を戻す
    z004_sale(&conn, "G-LATER", import_id, 1, 100, false);
    let rows = preview
        .duplicate_rows
        .into_iter()
        .map(|row| row.import_row)
        .collect();
    let error = commit_import(&mut conn, rows, vec!["G-LATER".to_string()], "").unwrap_err();
    assert!(
        matches!(&error, BizError::ValidationFailed(text)
                if text.starts_with(&format!("商品 G-LATER の行: {RECOUNT_REQUIRED}。"))),
        "{error:?}"
    );
    let product = product_repo::find_by_product_code(&conn, "G-LATER")
        .unwrap()
        .unwrap();
    assert!(!product.product.pos_stock_sync);
}

#[test]
#[serial]
fn test_update_product_req102_toggle_stock_link_recomputes() {
    // REQ-102 / ADR D8 / 30（b1 Matrix J6）: true → false は記録も確認も要らず、連動の切替の TX で
    // その商品を求め直す（写しをわざと食い違わせて観測する）
    let (_dir, mut conn) = setup_test_db();
    seed_jan_product(&conn, "T-1", None, true);
    let copy = |conn: &DbConnection| -> i64 {
        conn.query_row(
            "SELECT stock_quantity FROM products WHERE product_code = 'T-1'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    for linked in [false, true] {
        conn.execute(
            "UPDATE products SET stock_quantity = 77 WHERE product_code = 'T-1'",
            [],
        )
        .unwrap();
        update_product(
            &mut conn,
            "T-1",
            &ProductUpdateRequest {
                pos_stock_sync: Some(linked),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(copy(&conn), 0, "linked={linked}");
    }
    let movements: i64 = conn
        .query_row("SELECT COUNT(*) FROM inventory_movements", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(movements, 0);
}
