//! 復元の後の割当・控えに無い品・元JAN を空にした品の試験（71 §71.7 手順 2a・6a の 6、43 §43.9。MNT-01-D14）
#![cfg(test)]

use crate::biz::instore_code::{
    check_instore_assignment, find_products_by_sales_number, AssignmentRefusalReason,
    SalesNumberLookup,
};
use crate::biz::product_service::tests::{
    add_color, default_create_request, instore, jan, make_csv, stored,
};
use crate::biz::product_service::{
    commit_import, create_product, preview_import, ProductCreateRequest,
};
use crate::biz::BizError;
use crate::db::product_repo::{self, ProductStockUnit};
use crate::db::test_support::setup_test_db;
use crate::db::{system_repo, DbConnection};
use crate::mnt::backup::{
    RestoreBackupResult, RestoreJanClearedProduct, RestoreMissingProduct, RestorePreviousProduct,
    RestorePreviousStockRange,
};

fn backup_of(conn: &DbConnection, dir: &tempfile::TempDir, folder: &str) -> std::path::PathBuf {
    crate::mnt::backup::create_backup(conn, &dir.path().join(folder))
        .unwrap()
        .file_path
        .into()
}
fn setting(conn: &DbConnection, key: &str) -> Option<String> {
    system_repo::get_setting(conn, key).unwrap()
}
fn restore_with_result(
    conn: DbConnection,
    dir: &tempfile::TempDir,
    backup: &std::path::Path,
) -> (DbConnection, RestoreBackupResult) {
    crate::mnt::backup::restore_backup(
        conn,
        backup,
        &dir.path().join("test.db"),
        crate::biz::instore_code::allows_pair,
        crate::biz::instore_code::is_instore_code_shape,
    )
    .unwrap()
}

/// 元JAN の無い品を登録する（部門 2。不変キー = 店内コード）。使い切りなどは Err
fn create_numbered(conn: &mut DbConnection, name: &str) -> Result<String, BizError> {
    create_product(
        conn,
        ProductCreateRequest {
            name: name.to_string(),
            ..default_create_request()
        },
    )
    .map(|created| created.product_code)
}

fn reservation_rows(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
    crate::db::test_support::dump(
        conn,
        "SELECT group_no, branch_no, product_code, instore_code FROM instore_code_reservations
         ORDER BY group_no, branch_no",
    )
}

fn missing_json(conn: &DbConnection) -> serde_json::Value {
    serde_json::from_str(&setting(conn, "restore_missing_products").unwrap()).unwrap()
}

/// `default_create_request` の値で登録した品の、復元の前の値の 1 組（43 §43.9。期待値の独立の転記）
fn default_previous(name: &str) -> serde_json::Value {
    serde_json::json!({
        "name": name, "jan_code": null, "department_name": "ヘア雑貨", "supplier_name": null,
        "selling_price": 500, "cost_price_centi": 300, "tax_rate": "10", "stock_unit": "pcs",
        "stock_quantity": 0, "stock_range": null, "maker_code": null,
        "is_discontinued": false,
    })
}

/// 行（JSON の object）から欄を 1 つずつ除いた行を、除いた欄の道の名と一緒に返す（入れ子の object の中の欄も除く）。
/// 欄の名は渡された行（型から作った行）から来るので、試験に欄の名を並べない（43 §43.9 の行の形の決まり）
fn rows_without_one_field(row: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    fn paths(value: &serde_json::Value, prefix: &[String], out: &mut Vec<Vec<String>>) {
        for (key, child) in value.as_object().into_iter().flatten() {
            let path = [prefix, std::slice::from_ref(key)].concat();
            out.push(path.clone());
            paths(child, &path, out);
        }
    }
    let mut all = Vec::new();
    paths(row, &[], &mut all);
    all.into_iter()
        .map(|path| {
            let mut broken = row.clone();
            let (last, parents) = path.split_last().unwrap();
            let mut target = &mut broken;
            for key in parents {
                target = &mut target[key.as_str()];
            }
            target.as_object_mut().unwrap().remove(last).unwrap();
            (path.join("."), broken)
        })
        .collect()
}

/// 全部の欄に値のある「控えに無い品」の行（型から作る。欄を足したら compile がここを指す）
fn full_missing_row(product_code: &str, instore_code: &str) -> RestoreMissingProduct {
    RestoreMissingProduct {
        product_code: product_code.to_string(),
        instore_code: instore_code.to_string(),
        has_reservation: false,
        previous: Some(RestorePreviousProduct {
            name: "一覧だけの品".to_string(),
            jan_code: Some(jan(5)),
            department_name: "ヘア雑貨".to_string(),
            supplier_name: Some("一覧だけの取引先".to_string()),
            selling_price: 700,
            cost_price_centi: 250,
            tax_rate: crate::db::product_repo::ProductTaxRate::Rate8,
            stock_unit: ProductStockUnit::Ball,
            stock_quantity: 9,
            stock_range: Some(RestorePreviousStockRange { low: 7, high: 12 }),
            maker_code: Some("MK-9".to_string()),
            is_discontinued: true,
        }),
    }
}

/// TD-1278 の合成: 控えの時点の品A の元JAN が X で、控えの後に品B へ X を発番した DB と、その控え。
/// `color` は控えの後に足した B の色（戻すと欠落する）
struct StaleJan {
    dir: tempfile::TempDir,
    conn: DbConnection,
    backup: std::path::PathBuf,
    key_a: String,
    key_b: String,
    x: String,
    color: String,
}

fn stale_jan_backup() -> StaleJan {
    let (dir, mut conn) = setup_test_db();
    let named = |name: &str, jan_code: String| ProductCreateRequest {
        name: name.to_string(),
        jan_code: Some(jan_code),
        ..default_create_request()
    };
    let key_b = create_product(&mut conn, named("品B", jan(1)))
        .unwrap()
        .product_code;
    let key_a = create_product(&mut conn, named("品A", jan(2)))
        .unwrap()
        .product_code;
    let x = instore(2, 1, 1);
    // 合成: 控えの時点の A の元JAN は X（控えの後に、店が CSV で直した）
    let set_jan = |conn: &DbConnection, value: &str| {
        conn.execute(
            "UPDATE products SET jan_code = ?2 WHERE product_code = ?1",
            [key_a.as_str(), value],
        )
        .unwrap();
    };
    set_jan(&conn, &x);
    let backup = backup_of(&conn, &dir, "b");
    set_jan(&conn, &jan(2));
    // 控えの後: B に色を足し、B に X を発番する（X はもう誰も使っていない）
    let color = add_color(&mut conn, &jan(1), 2).unwrap().product_code;
    assert_eq!(
        stored(&conn, &key_b).instore_code.as_deref(),
        Some(x.as_str())
    );
    StaleJan {
        dir,
        conn,
        backup,
        key_a,
        key_b,
        x,
        color,
    }
}

/// 商品 CSV の上書きで、品A の元JAN を入れる（元JAN を変える道はこれだけ）
fn overwrite_jan_of_a(conn: &mut DbConnection, key_a: &str, jan_code: &str) {
    let csv = make_csv(
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード",
        &[&format!("{key_a},品A,2,500,300,10,{jan_code}")],
    );
    let preview = preview_import(conn, &csv).unwrap();
    assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
    let rows = preview
        .duplicate_rows
        .into_iter()
        .map(|row| row.import_row)
        .collect();
    commit_import(conn, rows, vec![key_a.to_string()], "").unwrap();
}

#[test]
fn test_restore_assignment_req901_gives_back_empty_number_and_keeps_reservations_on_both_paths() {
    // REQ-901 / 71 §71.7 ステップ 6a の 6（Test Plan restore_assignment）: 同じ PC の採番表の引継ぎでも、
    // 新しい PC の控えからの回復でも、同じキーで番号が空なら予約の番号を戻し、一致なら保つ。
    // 商品の欠落と番号の不一致は予約を保ち、②・③ の入口に商品を渡さず理由を返す
    let (dir, mut conn) = setup_test_db();
    let key_empty = create_numbered(&mut conn, "番号が空になる品").unwrap();
    let key_kept = create_numbered(&mut conn, "一致の品").unwrap();
    let key_other = create_numbered(&mut conn, "不一致の品").unwrap();
    let wrong = instore(2, 900, 1);
    // 合成: 控えの時点で、1 品は番号が空、1 品は予約と違う番号を持つ
    conn.execute(
        "UPDATE products SET instore_code = NULL WHERE product_code = ?1",
        [&key_empty],
    )
    .unwrap();
    conn.execute(
        "UPDATE products SET instore_code = ?2 WHERE product_code = ?1",
        [&key_other, &wrong],
    )
    .unwrap();
    let backup = backup_of(&conn, &dir, "b");
    // 控えの後に登録した品（戻すと欠落する）
    let key_missing = create_numbered(&mut conn, "控えの後の品").unwrap();

    let check = |conn: &DbConnection, with_missing: bool| {
        assert_eq!(
            stored(conn, &key_empty).instore_code.as_deref(),
            Some(key_empty.as_str()),
            "同じキーで番号が空なら戻す"
        );
        assert_eq!(
            check_instore_assignment(conn, &key_kept, &key_kept).unwrap(),
            None
        );
        // 不一致: 番号は書き換えず、予約を残し、入口は理由・キー・番号を返して商品を渡さない
        assert_eq!(
            stored(conn, &key_other).instore_code.as_deref(),
            Some(wrong.as_str())
        );
        let refused = |number: &str| match find_products_by_sales_number(conn, number).unwrap() {
            SalesNumberLookup::Refused(refusal) => {
                (refusal.reason, refusal.product_code, refusal.instore_code)
            }
            SalesNumberLookup::Products(products) => panic!("商品を渡した: {products:?}"),
        };
        assert_eq!(
            refused(&key_other),
            (
                AssignmentRefusalReason::Mismatch,
                key_other.clone(),
                key_other.clone()
            )
        );
        let reserved: Vec<String> = reservation_rows(conn)
            .into_iter()
            .map(|row| match &row[2] {
                rusqlite::types::Value::Text(key) => key.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        if with_missing {
            assert_eq!(
                refused(&key_missing),
                (
                    AssignmentRefusalReason::ProductMissing,
                    key_missing.clone(),
                    key_missing.clone()
                )
            );
            assert_eq!(
                reserved,
                [key_empty.as_str(), &key_kept, &key_other, &key_missing]
            );
        } else {
            assert_eq!(reserved, [key_empty.as_str(), &key_kept, &key_other]);
        }
    };

    // 経路 1: 同じ PC（復元の前の採番表を引き継ぐ）
    let (conn, same_pc) = restore_with_result(conn, &dir, &backup);
    check(&conn, true);
    assert_eq!(
        missing_json(&conn),
        serde_json::json!([{
            "product_code": key_missing, "instore_code": key_missing, "has_reservation": true,
            "previous": default_previous("控えの後の品")
        }])
    );
    assert_eq!(
        serde_json::to_value(&same_pc.missing_products).unwrap(),
        missing_json(&conn)
    );

    // 経路 2: 新しい PC（控えの採番表から回復する）。欠落は無いので、前の一覧があっても空の配列で置き換える
    let (new_dir, new_pc) = setup_test_db();
    system_repo::upsert_setting(&new_pc, "restore_missing_products", "[]").unwrap();
    let (new_conn, new_pc_result) = restore_with_result(new_pc, &new_dir, &backup);
    check(&new_conn, false);
    assert_eq!(missing_json(&new_conn), serde_json::json!([]));
    assert!(new_pc_result.missing_products.is_empty());
}

#[test]
fn test_restore_assignment_req901_reserved_number_wins_over_stale_backup_jan_and_csv_fixes_the_jan()
{
    // REQ-901 / 71 §71.7 ステップ 6a の 6、30 §4.3（TD-1278）: 引き継いだ予約の番号 X が、控えの他品 A の
    // 元JAN と重なるとき。発番は使われている番号を飛ばすので、控えの「A の元JAN は X」は古い。復元は成功し、
    // B に X を渡し、A の元JAN を空にして一覧に残す。X の照会は B を返し、A は商品 CSV の上書きで JAN を入れ直せる
    let StaleJan {
        dir,
        conn,
        backup,
        key_a,
        key_b,
        x,
        color,
    } = stale_jan_backup();

    let (mut conn, result) = restore_with_result(conn, &dir, &backup);
    assert_eq!(
        stored(&conn, &key_b).instore_code.as_deref(),
        Some(x.as_str())
    );
    assert_eq!(stored(&conn, &key_a).jan_code, None);
    match find_products_by_sales_number(&conn, &x).unwrap() {
        SalesNumberLookup::Products(products) => assert_eq!(
            products
                .iter()
                .map(|p| p.product_code.as_str())
                .collect::<Vec<_>>(),
            [key_b.as_str()]
        ),
        SalesNumberLookup::Refused(refusal) => panic!("B を返さない: {refusal:?}"),
    }
    let listed = serde_json::json!([{
        "product_code": key_a, "name": "品A", "number": x,
        "holder_product_code": key_b, "holder_name": "品B"
    }]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(
            &setting(&conn, "restore_jan_cleared_products").unwrap()
        )
        .unwrap(),
        listed
    );
    assert_eq!(
        serde_json::to_value(&result.jan_cleared_products).unwrap(),
        listed
    );
    // 控えの後の色は欠落品として、予約つきで一覧に残る（今までどおり）
    assert_eq!(
        missing_json(&conn)[0]["product_code"],
        serde_json::json!(color)
    );

    // A を商品 CSV の上書きで直す。画面の一覧は、元JAN が入った品を出さない
    overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
    assert_eq!(stored(&conn, &key_a).jan_code, Some(jan(3)));
    assert_eq!(
        stored(&conn, &key_b).instore_code.as_deref(),
        Some(x.as_str())
    );

    // 戻し直し: 同じ控えでも同じ結果（A の元JAN は空、B は X、一覧は 1 件）
    let (conn, again) = restore_with_result(conn, &dir, &backup);
    assert_eq!(stored(&conn, &key_a).jan_code, None);
    assert_eq!(
        stored(&conn, &key_b).instore_code.as_deref(),
        Some(x.as_str())
    );
    assert_eq!(
        serde_json::to_value(&again.jan_cleared_products).unwrap(),
        listed
    );
}

#[test]
fn test_restore_assignment_req901_unreadable_jan_cleared_list_in_backup_rolls_restore_back() {
    // REQ-901 / 71 §71.7 ステップ 6a（復元した DB の読み書きの失敗は巻き戻す）・8: 控えに残る
    // 「元JAN を空にした品」の一覧は、key が無いときだけ空。値を読めない・解釈できない控えを、空の一覧として
    // 戻さない（A の JAN を直す手掛かりが消える）。復元は失敗し、再オープンした DB の元JAN・予約・2 つの一覧は
    // 復元の直前のまま、入力の控えは同じバイト列。行の形は返却値と同じ（43 §43.9 の行の形の決まり）で、
    // どの欄も null でも要る（欄の欠けを null と読まない。欄は型から作った行から 1 つずつ除き、試験に名を並べない）。
    // 対照: `holder_name` が null の行と、値が正常な同じ控えは戻せて、A は重複せず 1 件
    let StaleJan {
        dir,
        conn,
        backup,
        key_a,
        key_b,
        x,
        ..
    } = stale_jan_backup();
    let (mut conn, _) = restore_with_result(conn, &dir, &backup);
    // A が一覧に残ったまま（元JAN は空）取った控え
    let listed_backup = backup_of(&conn, &dir, "listed");
    // 控えの後に進めた状態（巻き戻しの先が、控えでなく復元の直前であることを見分ける）
    overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
    create_numbered(&mut conn, "控えの後の品").unwrap();
    let state = |conn: &DbConnection| {
        (
            stored(conn, &key_a).jan_code,
            reservation_rows(conn),
            setting(conn, "restore_missing_products"),
            setting(conn, "restore_jan_cleared_products"),
        )
    };
    let db_path = dir.path().join("test.db");
    // 控えの写しの一覧の値を書き換える（`value` は SQL の literal）
    let backup_with_list = |name: &str, value: &str| {
        let copy = dir.path().join(format!("{name}.db"));
        std::fs::copy(&listed_backup, &copy).unwrap();
        rusqlite::Connection::open(&copy)
            .unwrap()
            .execute(
                &format!(
                    "UPDATE app_settings SET value = {value}
                     WHERE key = 'restore_jan_cleared_products'"
                ),
                [],
            )
            .unwrap();
        copy
    };
    // 型から作った正しい行と、その行から欄を 1 つずつ除いた行、`holder_name` が null の行
    let full_row = RestoreJanClearedProduct {
        product_code: key_a.clone(),
        name: "品A".to_string(),
        number: x.clone(),
        holder_product_code: key_b.clone(),
        holder_name: Some("品B".to_string()),
    };
    let row_with_null_holder_name = serde_json::to_value(RestoreJanClearedProduct {
        holder_name: None,
        ..full_row.clone()
    })
    .unwrap();
    let without_one_field = rows_without_one_field(&serde_json::to_value(&full_row).unwrap());
    assert!(
        without_one_field.len() >= 5,
        "欄ごとに 1 行: {without_one_field:?}"
    );
    let mut broken_values = vec![
        (
            "値を文字列として読めない（BLOB）".to_string(),
            "X'5B5D'".to_string(),
        ),
        ("JSON として解釈できない".to_string(), "'{'".to_string()),
        (
            "行の形が違う".to_string(),
            r#"'[{"product_code":"A"}]'"#.to_string(),
        ),
    ];
    broken_values.extend(
        without_one_field
            .into_iter()
            .map(|(field, row)| (format!("{field} の欄だけ欠ける"), format!("'[{row}]'"))),
    );
    for (index, (label, broken_value)) in broken_values.into_iter().enumerate() {
        let broken = backup_with_list(&format!("broken-{index}"), &broken_value);
        let backup_bytes = std::fs::read(&broken).unwrap();
        let before = state(&conn);

        match crate::mnt::backup::restore_backup(
            conn,
            &broken,
            &db_path,
            crate::biz::instore_code::allows_pair,
            crate::biz::instore_code::is_instore_code_shape,
        ) {
            Err(crate::mnt::backup::RestoreError::Recovered(_)) => {}
            Err(other) => panic!("{label}: 元の DB へ戻した失敗を期待しました: {other}"),
            Ok((_, result)) => panic!(
                "{label}: 復元が成功しました（一覧 {:?}）",
                result.jan_cleared_products
            ),
        }

        conn = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(state(&conn), before, "{label}");
        assert_eq!(std::fs::read(&broken).unwrap(), backup_bytes, "{label}");
    }

    // 対照: `holder_name` が null（発行先の品名が分からない）の行は戻せて、null のまま残る
    let null_holder_name = backup_with_list(
        "null-holder-name",
        &format!("'[{row_with_null_holder_name}]'"),
    );
    let (conn, result) = restore_with_result(conn, &dir, &null_holder_name);
    assert_eq!(
        serde_json::to_value(&result.jan_cleared_products).unwrap(),
        serde_json::json!([row_with_null_holder_name])
    );
    assert_eq!(stored(&conn, &key_a).jan_code, None);

    let (conn, result) = restore_with_result(conn, &dir, &listed_backup);
    let listed: Vec<&str> = result
        .jan_cleared_products
        .iter()
        .map(|entry| entry.product_code.as_str())
        .collect();
    assert_eq!(listed, [key_a.as_str()]);
    assert_eq!(stored(&conn, &key_a).jan_code, None);
}

/// 一覧の画面が数える品: 保存した 2 つの一覧のうち、控えに無い品は商品が無い間、
/// 元JAN を空にした品は商品の元JAN が空の間
fn open_on_fix_list(conn: &DbConnection) -> usize {
    let entries = |key: &str| -> Vec<serde_json::Value> {
        serde_json::from_str(&setting(conn, key).unwrap()).unwrap()
    };
    let product = |entry: &serde_json::Value| {
        product_repo::find_by_product_code(conn, entry["product_code"].as_str().unwrap()).unwrap()
    };
    let missing = entries("restore_missing_products")
        .iter()
        .filter(|entry| product(entry).is_none())
        .count();
    let jan_cleared = entries("restore_jan_cleared_products")
        .iter()
        .filter(|entry| product(entry).is_some_and(|found| found.product.jan_code.is_none()))
        .count();
    missing + jan_cleared
}

#[test]
fn test_restore_assignment_req901_backup_taken_after_jan_fix_counts_same_on_home_and_list() {
    // REQ-901 / 43 §43.9（ホームと一覧は同じ品を数える）、71 §71.7 ステップ 6a の 6: 一覧から JAN を入れ直した後に
    // 取った新しい控えには、直し終わった A が一覧に残っている。その控えを戻しても、A の元JAN は入ったままで、
    // 復元の結果（ホームの件数）は A を数えず、一覧の画面が数える品と同じ
    let StaleJan {
        dir,
        conn,
        backup,
        key_a,
        ..
    } = stale_jan_backup();
    let (mut conn, first) = restore_with_result(conn, &dir, &backup);
    let home = |result: &RestoreBackupResult| {
        result.missing_products.len() + result.jan_cleared_products.len()
    };
    // 直す前: 欠落した色と A の 2 件を、ホームと一覧が同じに数える
    assert_eq!((home(&first), open_on_fix_list(&conn)), (2, 2));

    overwrite_jan_of_a(&mut conn, &key_a, &jan(3));
    let fixed_backup = backup_of(&conn, &dir, "fixed");
    let (conn, result) = restore_with_result(conn, &dir, &fixed_backup);

    assert_eq!(stored(&conn, &key_a).jan_code, Some(jan(3)));
    assert!(
        result.jan_cleared_products.is_empty(),
        "{:?}",
        result.jan_cleared_products
    );
    assert_eq!(
        setting(&conn, "restore_jan_cleared_products").as_deref(),
        Some("[]")
    );
    assert_eq!((home(&result), open_on_fix_list(&conn)), (1, 1));
}

#[test]
fn test_restore_assignment_req901_number_held_as_another_products_key_keeps_reservation_only() {
    // REQ-901 / 71 §71.7 ステップ 6a の 6、30 §4.3: 引き継いだ予約の番号 X が、控えの他品 A の商品コードのとき
    // （キーは変えられない）。許す組に無いので何も変えない: B に渡さず、A の元JAN も外さず、予約を残し、照会は拒む。
    // 拒む理由は発行先 B が控えに居るかで分かれる: 居れば不一致、居なければ（登録し直すまで）商品の欠落
    for (b_in_backup, reason) in [
        (true, AssignmentRefusalReason::Mismatch),
        (false, AssignmentRefusalReason::ProductMissing),
    ] {
        let (dir, mut conn) = setup_test_db();
        let x = instore(2, 1, 1);
        let b = ProductCreateRequest {
            jan_code: Some(jan(1)),
            ..default_create_request()
        };
        let (key_b, backup) = if b_in_backup {
            let key_b = create_product(&mut conn, b).unwrap().product_code;
            (key_b, backup_of(&conn, &dir, "b"))
        } else {
            let backup = backup_of(&conn, &dir, "b");
            (create_product(&mut conn, b).unwrap().product_code, backup)
        };
        add_color(&mut conn, &jan(1), 2).unwrap();
        assert_eq!(
            stored(&conn, &key_b).instore_code.as_deref(),
            Some(x.as_str())
        );
        // 合成: 別の系統の控え。控えには X をキー・元JAN に持つ単独品 A が居る（同じ系統では、発番が X を飛ばすので起きない）
        let backup_conn = rusqlite::Connection::open(&backup).unwrap();
        crate::biz::product_service::tests::seed_jan_product(&backup_conn, &x, Some(&x));
        drop(backup_conn);

        let (conn, result) = restore_with_result(conn, &dir, &backup);
        if b_in_backup {
            assert_eq!(stored(&conn, &key_b).instore_code, None);
        } else {
            assert!(product_repo::find_by_product_code(&conn, &key_b)
                .unwrap()
                .is_none());
        }
        assert_eq!(stored(&conn, &x).jan_code.as_deref(), Some(x.as_str()));
        assert!(result.jan_cleared_products.is_empty());
        assert!(
            matches!(
                find_products_by_sales_number(&conn, &x).unwrap(),
                SalesNumberLookup::Refused(refusal) if refusal.reason == reason
            ),
            "発行先が控えに居る: {b_in_backup}"
        );
        assert_eq!(reservation_rows(&conn).len(), 2);
    }
}

#[test]
fn test_restore_missing_req901_list_keeps_reservation_flag_and_details_across_re_restore() {
    // REQ-901 / 71 §71.7 ステップ 2a・6a の 6、43 §43.9（Test Plan restore_missing の復元の側）:
    // 欠落品の一覧は予約あり／なしを組ごとに持ち、戻し直しても保つ。準備だけの予約はキー・番号・予約ありで
    // 復元の前の値の 1 組は無い（`previous` が null）。予約の無い組も一覧に残し、予約は作らない
    let (dir, mut conn) = setup_test_db();
    create_numbered(&mut conn, "控えの前の品").unwrap();
    let backup = backup_of(&conn, &dir, "b");
    let key_reserved = create_numbered(&mut conn, "予約ありの品").unwrap();
    let prepared_only =
        crate::biz::instore_code::issue(&conn, 2, None, None, None, &Default::default())
            .unwrap()
            .instore_code;
    let key_unreserved = create_numbered(&mut conn, "予約なしの品").unwrap();
    conn.execute(
        "DELETE FROM instore_code_reservations WHERE product_code = ?1",
        [&key_unreserved],
    )
    .unwrap();
    let expected = serde_json::json!([
        { "product_code": key_reserved, "instore_code": key_reserved, "has_reservation": true,
          "previous": default_previous("予約ありの品") },
        { "product_code": prepared_only, "instore_code": prepared_only, "has_reservation": true,
          "previous": null },
        { "product_code": key_unreserved, "instore_code": key_unreserved, "has_reservation": false,
          "previous": default_previous("予約なしの品") },
    ]);

    let (conn, first) = restore_with_result(conn, &dir, &backup);
    assert_eq!(
        serde_json::to_value(&first.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
    let reservations = reservation_rows(&conn);
    assert_eq!(reservations.len(), 3, "予約の無い組に予約を作らない");

    // 戻し直し（復元の前の products にはもう無い品）: 前回の一覧から復元の前の値の 1 組と予約の有無を保つ
    let (conn, second) = restore_with_result(conn, &dir, &backup);
    assert_eq!(
        serde_json::to_value(&second.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
    assert_eq!(reservation_rows(&conn), reservations);
}

#[test]
fn test_restore_missing_req901_unreadable_current_products_or_list_keeps_reserved_rows_and_warns() {
    // REQ-901 / 71 §71.7 ステップ 2a・6a の 6: 復元の前の商品・前回の一覧を読めなくても復元は続け、
    // 記録（warn）を残す。採用した予約の発行先は、復元の前の値の 1 組なしで一覧に残す（準備だけの予約と同じ形）
    let broken = [
        (
            "商品を読めない",
            "UPDATE products SET name = X'41' WHERE name = '予約ありの品'",
            "復元の前の商品を読めない",
        ),
        (
            "前回の一覧を読めない",
            "DELETE FROM products WHERE name = '予約ありの品';
             INSERT INTO app_settings (key, value, updated_at)
             VALUES ('restore_missing_products', X'5B5D', '2026-12-10T00:00:00')",
            "前回の復元の後に直す品の一覧（控えに無い品）を読めない",
        ),
    ];
    for (label, break_sql, warning) in broken {
        let (dir, mut conn) = setup_test_db();
        create_numbered(&mut conn, "控えの前の品").unwrap();
        let backup = backup_of(&conn, &dir, "b");
        let key_reserved = create_numbered(&mut conn, "予約ありの品").unwrap();
        // 合成の破損（採番表は読める）
        conn.execute_batch(break_sql).unwrap();

        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));
        let expected = serde_json::json!([
            { "product_code": key_reserved, "instore_code": key_reserved, "has_reservation": true,
              "previous": null },
        ]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(missing_json(&conn), expected, "{label}");
        assert!(
            logs.contains("WARN") && logs.contains(warning),
            "{label}: {logs}"
        );
    }
}

#[test]
fn test_restore_missing_req901_previous_set_keeps_products_values_right_before_restore() {
    // REQ-901 / 71 §71.7 ステップ 2a・6a の 6、43 §43.9、MNT-01-D14（TD-1284・1285・1288・1292）: 控えに無い品の行は、
    // 復元の直前の products の値の 1 組（部門・取引先は名前、`m` の品は cm、負の在庫数、廃番の印、要再確認の範囲）を持ち、
    // 保存した一覧と復元の結果が同じ形。準備だけの予約は null。復元は在庫の記録を作らない。戻し直しは、まだ登録し直して
    // いない品の 1 組を前回の一覧から保ち、登録し直して値を変えた品は今の商品の 1 組だけになる（前回の値と混ぜない）
    let (dir, mut conn) = setup_test_db();
    let first = create_product(
        &mut conn,
        ProductCreateRequest {
            name: "控えの色".to_string(),
            jan_code: Some(jan(1)),
            initial_stock: 5,
            ..default_create_request()
        },
    )
    .unwrap()
    .product_code;
    let backup = backup_of(&conn, &dir, "b");
    let movements = |conn: &DbConnection| {
        crate::db::test_support::dump(conn, "SELECT * FROM inventory_movements ORDER BY id")
    };
    let backup_movements = movements(&rusqlite::Connection::open(&backup).unwrap());
    assert_eq!(backup_movements.len(), 1);

    // 控えの後: 控えに無い取引先と、既定と違う値の品
    let supplier =
        crate::biz::product_service::create_supplier(&conn, "控えの後の取引先".to_string(), None)
            .unwrap();
    let mut create = |request: ProductCreateRequest| {
        let created = create_product(&mut conn, request).unwrap();
        (created.product_code, created.instore_code.unwrap())
    };
    let color = create(ProductCreateRequest {
        name: "控えの後の色".to_string(),
        jan_code: Some(jan(1)),
        department_id: 1,
        selling_price: 1200,
        cost_price_centi: 8333,
        tax_rate: crate::db::product_repo::ProductTaxRate::Rate8,
        stock_unit: ProductStockUnit::Ball,
        initial_stock: 7,
        maker_code: Some("MK-1".to_string()),
        supplier_id: Some(supplier.id),
        confirmed_candidate_keys: Some(vec![first.clone()]),
        ..default_create_request()
    });
    let cloth = create(ProductCreateRequest {
        name: "控えの後の布".to_string(),
        stock_unit: ProductStockUnit::M,
        initial_stock: 130,
        ..default_create_request()
    });
    let named = |name: &str| ProductCreateRequest {
        name: name.to_string(),
        ..default_create_request()
    };
    let discontinued = create(named("控えの後の廃番"));
    let recheck = create(named("控えの後の要再確認"));
    let prepared_only =
        crate::biz::instore_code::issue(&conn, 2, None, None, None, &Default::default())
            .unwrap()
            .instore_code;
    // 合成: 負の在庫数と、要再確認の写し（在庫数 9、範囲 7〜12）
    crate::biz::product_service::toggle_discontinue(&mut conn, &discontinued.0).unwrap();
    conn.execute(
        "UPDATE products SET stock_quantity = -4 WHERE product_code = ?1",
        [&discontinued.0],
    )
    .unwrap();
    conn.execute(
        "UPDATE products SET stock_quantity = 9, stock_recheck = 1, stock_range_low = 7,
         stock_range_high = 12 WHERE product_code = ?1",
        [&recheck.0],
    )
    .unwrap();
    assert!(movements(&conn).len() > backup_movements.len());

    let row = |pair: &(String, String), previous: serde_json::Value| {
        serde_json::json!({
            "product_code": pair.0, "instore_code": pair.1, "has_reservation": true,
            "previous": previous,
        })
    };
    let color_previous = serde_json::json!({
        "name": "控えの後の色", "jan_code": jan(1), "department_name": "その他小物",
        "supplier_name": "控えの後の取引先", "selling_price": 1200, "cost_price_centi": 8333,
        "tax_rate": "8", "stock_unit": "ball", "stock_quantity": 7, "stock_range": null,
        "maker_code": "MK-1", "is_discontinued": false,
    });
    let mut cloth_previous = default_previous("控えの後の布");
    cloth_previous["stock_unit"] = "m".into();
    cloth_previous["stock_quantity"] = 130.into();
    let mut discontinued_previous = default_previous("控えの後の廃番");
    discontinued_previous["stock_quantity"] = (-4).into();
    discontinued_previous["is_discontinued"] = true.into();
    let mut recheck_previous = default_previous("控えの後の要再確認");
    recheck_previous["stock_quantity"] = 9.into();
    recheck_previous["stock_range"] = serde_json::json!({ "low": 7, "high": 12 });
    let rest = serde_json::json!([
        row(&cloth, cloth_previous),
        row(&discontinued, discontinued_previous),
        row(&recheck, recheck_previous),
        row(
            &(prepared_only.clone(), prepared_only),
            serde_json::Value::Null
        ),
    ]);
    let with_color = |color_previous: serde_json::Value| {
        let mut rows = vec![row(&color, color_previous)];
        rows.extend(rest.as_array().unwrap().iter().cloned());
        serde_json::Value::Array(rows)
    };

    let (conn, result) = restore_with_result(conn, &dir, &backup);
    let expected = with_color(color_previous);
    assert_eq!(
        serde_json::to_value(&result.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
    assert_eq!(
        movements(&conn),
        backup_movements,
        "復元は在庫の記録を作らない"
    );

    // 戻し直し（復元の前の products にはもう無い品）: 前回の一覧の 1 組を保つ
    let (mut conn, again) = restore_with_result(conn, &dir, &backup);
    assert_eq!(
        serde_json::to_value(&again.missing_products).unwrap(),
        expected
    );

    // 値を変えて登録し直した品は、戻し直すと今の商品の 1 組だけになる（前回の取引先・品番・売価と混ざらない）
    create_product(
        &mut conn,
        ProductCreateRequest {
            name: "直した色".to_string(),
            jan_code: Some(jan(1)),
            selling_price: 999,
            initial_stock: 2,
            reregister: Some(crate::biz::product_service::ProductReregisterTarget {
                product_code: color.0.clone(),
                instore_code: color.1.clone(),
            }),
            ..default_create_request()
        },
    )
    .unwrap();
    let (conn, third) = restore_with_result(conn, &dir, &backup);
    let mut reregistered_previous = default_previous("直した色");
    reregistered_previous["jan_code"] = jan(1).into();
    reregistered_previous["selling_price"] = 999.into();
    reregistered_previous["stock_quantity"] = 2.into();
    let expected = with_color(reregistered_previous);
    assert_eq!(
        serde_json::to_value(&third.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
}

/// 控えの後に登録した予約ありの品が 1 つある DB と、その控え（戻すとその品が欠ける）
fn one_missing_product() -> (tempfile::TempDir, DbConnection, std::path::PathBuf, String) {
    let (dir, mut conn) = setup_test_db();
    create_numbered(&mut conn, "控えの前の品").unwrap();
    let backup = backup_of(&conn, &dir, "b");
    let key = create_numbered(&mut conn, "予約ありの品").unwrap();
    (dir, conn, backup, key)
}

/// 復元の前の DB の前回の一覧（`restore_missing_products`）に値を置く（`value` は SQL の literal）
fn set_previous_list(conn: &DbConnection, value: &str) {
    conn.execute(
        &format!(
            "INSERT OR REPLACE INTO app_settings (key, value, updated_at)
             VALUES ('restore_missing_products', {value}, '2026-12-10T00:00:00')"
        ),
        [],
    )
    .unwrap();
}

fn sql_literal(rows: &serde_json::Value) -> String {
    format!("'{rows}'")
}

#[test]
fn test_restore_missing_req901_previous_set_comes_from_product_then_valid_previous_list_then_null()
{
    // REQ-901 / 71 §71.7 ステップ 2a・6a の 6（1 組の拾い方）、MNT-01-D14: 1 組は、その組について、商品を読めたら
    // 商品のもの、次に有効な前回の一覧の行のもの、どちらにも無ければ null。片方だけが壊れた両方向で、もう片方の 1 組を
    // 落とさない。どの試行も復元は成功する
    const PRODUCT: u8 = 0;
    const LIST: u8 = 1;
    const NONE: u8 = 2;
    let cases = [
        ("どちらも読める", false, None, PRODUCT),
        (
            "前回の一覧の値を読めない（BLOB）",
            false,
            Some("X'5B5D'"),
            PRODUCT,
        ),
        ("前回の一覧が JSON でない", false, Some("'{'"), PRODUCT),
        (
            "前回の一覧の行の形が違う",
            false,
            Some(r#"'[{"product_code":"A"}]'"#),
            PRODUCT,
        ),
        ("商品を読めず、前回の一覧は有効", true, None, LIST),
        ("両方とも読めない", true, Some("'{'"), NONE),
    ];
    for (label, break_product, broken_list, source) in cases {
        let (dir, conn, backup, key) = one_missing_product();
        let listed = RestoreMissingProduct {
            has_reservation: true,
            ..full_missing_row(&key, &key)
        };
        let valid_list = sql_literal(&serde_json::json!([listed]));
        set_previous_list(&conn, broken_list.unwrap_or(&valid_list));
        if break_product {
            // 合成の破損（採番表は読める）
            conn.execute(
                "UPDATE products SET name = X'41' WHERE product_code = ?1",
                [&key],
            )
            .unwrap();
        }

        let (conn, result) = restore_with_result(conn, &dir, &backup);

        let previous = match source {
            PRODUCT => default_previous("予約ありの品"),
            LIST => serde_json::to_value(&listed.previous).unwrap(),
            _ => serde_json::Value::Null,
        };
        let expected = serde_json::json!([{
            "product_code": key, "instore_code": key, "has_reservation": true,
            "previous": previous,
        }]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(missing_json(&conn), expected, "{label}");
    }
}

#[test]
fn test_restore_missing_req901_same_number_with_different_keys_are_two_rows_and_same_pair_is_one() {
    // REQ-901 / 71 §71.7 ステップ 6a の 6（発注 1550 の Finding Y1）: 照合の鍵は不変キーと店内コードの組。
    // 店内コードが同じで商品キーが違う 2 組も、商品キーが同じで店内コードが違う 2 組も別の行で、同じ組は
    // 予約・商品・前回の一覧の 3 つに在っても 1 行（照合を番号だけ・キーだけにすると行が減る）
    let (dir, conn, backup, key) = one_missing_product();
    let other_number = instore(2, 900, 1);
    let unlisted = |product_code: &str, instore_code: &str| RestoreMissingProduct {
        previous: None,
        ..full_missing_row(product_code, instore_code)
    };
    set_previous_list(
        &conn,
        &sql_literal(&serde_json::json!([
            unlisted("OTHER-KEY", &key),
            unlisted(&key, &other_number),
            full_missing_row(&key, &key),
        ])),
    );

    let (conn, result) = restore_with_result(conn, &dir, &backup);

    let expected = serde_json::json!([
        { "product_code": key, "instore_code": key, "has_reservation": true,
          "previous": default_previous("予約ありの品") },
        { "product_code": "OTHER-KEY", "instore_code": key, "has_reservation": false,
          "previous": null },
        { "product_code": key, "instore_code": other_number, "has_reservation": false,
          "previous": null },
    ]);
    assert_eq!(
        serde_json::to_value(&result.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
}

#[test]
fn test_restore_missing_req901_row_shape_rule_rejects_missing_fields_and_out_of_order_range() {
    // REQ-901 / 43 §43.9（行の形の決まり）、71 §71.7 ステップ 2a、MNT-01-D14: 復元の前の DB の前回の一覧は、欄が 1 つでも
    // 欠けた行（入れ子の `previous`・`stock_range` の中も。欄は型から作った行から除き、試験に名を並べない）・広げる前の形・
    // 範囲の値の並びが違う行があれば、形が違う一覧として引き継がない（null と読み替えない）。復元は成功して記録を残し、
    // 一覧にしか無かった行は消え、予約の発行先は商品の 1 組で残る。値が null の欄と、両端が等しい範囲は読める
    let listed = full_missing_row("ONLY-LIST", &instore(2, 800, 1));
    let with_previous = |change: &dyn Fn(&mut RestorePreviousProduct)| {
        let mut row = listed.clone();
        change(row.previous.as_mut().unwrap());
        serde_json::to_value(row).unwrap()
    };
    let full = serde_json::to_value(&listed).unwrap();
    let without_one_field = rows_without_one_field(&full);
    assert!(
        without_one_field.len() >= 18,
        "行・previous・stock_range の欄ごとに 1 行: {without_one_field:?}"
    );
    let mut cases: Vec<(String, serde_json::Value, bool)> = without_one_field
        .into_iter()
        .map(|(field, row)| (format!("{field} の欄が欠ける"), row, false))
        .collect();
    cases.extend([
        (
            "広げる前の形（行の直下に name・jan_code、previous なし）".to_string(),
            serde_json::json!({
                "product_code": "ONLY-LIST", "instore_code": listed.instore_code,
                "has_reservation": false, "name": "一覧だけの品", "jan_code": null,
            }),
            false,
        ),
        (
            "範囲の low が high より大きい".to_string(),
            with_previous(&|previous| {
                previous.stock_range = Some(RestorePreviousStockRange { low: 12, high: 7 })
            }),
            false,
        ),
        (
            "在庫数が範囲の外".to_string(),
            with_previous(&|previous| previous.stock_quantity = 13),
            false,
        ),
        ("全部の欄に値がある".to_string(), full.clone(), true),
        (
            "両端が等しい範囲".to_string(),
            with_previous(&|previous| {
                previous.stock_quantity = 5;
                previous.stock_range = Some(RestorePreviousStockRange { low: 5, high: 5 });
            }),
            true,
        ),
        (
            "値が null の欄（欄はある）".to_string(),
            with_previous(&|previous| {
                previous.jan_code = None;
                previous.supplier_name = None;
                previous.stock_range = None;
                previous.maker_code = None;
            }),
            true,
        ),
        (
            "previous が null（欄はある）".to_string(),
            serde_json::to_value(RestoreMissingProduct {
                previous: None,
                ..listed.clone()
            })
            .unwrap(),
            true,
        ),
    ]);
    for (label, listed_row, readable) in cases {
        let (dir, conn, backup, key) = one_missing_product();
        set_previous_list(&conn, &sql_literal(&serde_json::json!([listed_row])));

        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

        let mut expected = vec![serde_json::json!({
            "product_code": key, "instore_code": key, "has_reservation": true,
            "previous": default_previous("予約ありの品"),
        })];
        if readable {
            expected.push(listed_row);
        }
        let expected = serde_json::Value::Array(expected);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(missing_json(&conn), expected, "{label}");
        assert_eq!(
            logs.contains("前回の復元の後に直す品の一覧（控えに無い品）を読めない"),
            !readable,
            "{label}: {logs}"
        );
    }

    // 控えの DB に残っていた同じ key の値は、広げる前の形でも壊れた値でも読まずに置き換える（復元の結果に響かない）
    for value in ["'{'", r#"'[{"product_code":"A","name":"旧"}]'"#] {
        let (dir, conn, backup, key) = one_missing_product();
        set_previous_list(&rusqlite::Connection::open(&backup).unwrap(), value);
        let (conn, result) = restore_with_result(conn, &dir, &backup);
        let expected = serde_json::json!([{
            "product_code": key, "instore_code": key, "has_reservation": true,
            "previous": default_previous("予約ありの品"),
        }]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "{value}"
        );
        assert_eq!(missing_json(&conn), expected, "{value}");
    }
}

#[test]
fn test_restore_missing_req901_product_copy_with_stock_outside_range_keeps_pair_without_its_set() {
    // REQ-901 / 43 §43.9（行の形の決まり: `low <= stock_quantity <= high`）、71 §71.7 ステップ 2a・6a の 6
    // （発注 1541 の Finding C4、発注 1544 の Finding K1）: 要再確認の写しの在庫数が範囲の外の品（products の CHECK が
    // 守るのは low ≤ high だけ）は、合わない 1 組を一覧に書かず、読めた商品キーと店内コードの組は残す。予約の無い品でも
    // 1 件が残り、`previous` は有効な前回の一覧の行があればその 1 組、無ければ null。保存した一覧は次の復元でも読める
    for with_previous_list in [false, true] {
        let (dir, conn, backup, key) = one_missing_product();
        // 合成: 予約の無い品にし、写しを在庫数 13・範囲 7〜12 にする
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = ?1",
            [&key],
        )
        .unwrap();
        conn.execute(
            "UPDATE products SET stock_quantity = 13, stock_recheck = 1, stock_range_low = 7,
             stock_range_high = 12 WHERE product_code = ?1",
            [&key],
        )
        .unwrap();
        let listed = full_missing_row(&key, &key);
        if with_previous_list {
            set_previous_list(&conn, &sql_literal(&serde_json::json!([listed])));
        }

        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

        let previous = if with_previous_list {
            serde_json::to_value(&listed.previous).unwrap()
        } else {
            serde_json::Value::Null
        };
        let expected = serde_json::json!([{
            "product_code": key, "instore_code": key, "has_reservation": false,
            "previous": previous,
        }]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "前回の一覧あり: {with_previous_list}"
        );
        assert_eq!(missing_json(&conn), expected);
        assert!(
            logs.contains("WARN") && logs.contains("並びが合わない"),
            "{logs}"
        );
        // 保存した一覧は行の形の決まりに合う（次の復元が引き継ぐ）
        let (_conn, again) = restore_with_result(conn, &dir, &backup);
        assert_eq!(again.missing_products, result.missing_products);
    }
}

#[test]
fn test_restore_route_req901_req903_migration_failure_recovers_and_success_keeps_every_row() {
    // REQ-901 / REQ-903 / 71 §71.7、22 §3.2: 起点の版の控えを、起点の後に移行がある版のアプリで戻す。
    // 移行の SQL が失敗しても、版の記録が error なしに 0 行で終わっても、今の DB へ戻る。通れば、残る全部の表の
    // 全部の列が、控えを取った時と同じで、閉じて開き直しても変わらない。控えの byte はいつも同じ。
    // 復元は移行で消えた店内コードを予約から書き戻すので、移行だけを当てた控えの写しも同じ期待値と比べる
    use crate::db::instore_code_repo::{
        RESTORE_JAN_CLEARED_PRODUCTS_KEY, RESTORE_MISSING_PRODUCTS_KEY,
    };
    use crate::db::migration::{synthetic, BASE_VERSION};
    use crate::db::test_support::{all_tables, dump, seed_every_table};
    use crate::mnt::backup::RestoreError;
    use rusqlite::types::Value;

    const FIRST: &str = "ALTER TABLE products ADD COLUMN synthetic TEXT;";
    let (backup_dir, source) = setup_test_db();
    seed_every_table(&source);
    source
        .execute(
            r#"INSERT INTO operation_logs VALUES
               (2, 'backup_restore', '前の復元', '{"attempt_id":"前の復元"}', '2026-12-02T09:00:00')"#,
            [],
        )
        .unwrap();
    // 控えを取ると、元の DB にだけ操作の記録が 1 行増えるので、その前に読む
    let mut in_backup = all_tables(&source);
    let backup = backup_of(&source, &backup_dir, "b");

    let ignoring = backup_dir.path().join("版を記録できない控え.db");
    std::fs::copy(&backup, &ignoring).unwrap();
    rusqlite::Connection::open(&ignoring)
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER skip_version BEFORE INSERT ON schema_versions
             BEGIN SELECT RAISE(IGNORE); END;",
        )
        .unwrap();
    for (file, migrations) in [
        (&backup, &[FIRST, "INVALID SQL;"][..]),
        (&ignoring, &[FIRST][..]),
    ] {
        let bytes = std::fs::read(file).unwrap();
        let (dir, mut current) = setup_test_db();
        seed_every_table(&current);
        create_numbered(&mut current, "今の品").unwrap();
        let in_current = all_tables(&current);
        let db_path = dir.path().join("test.db");
        {
            let _migrations = synthetic::add(migrations);
            match crate::mnt::backup::restore_backup(
                current,
                file,
                &db_path,
                crate::biz::instore_code::allows_pair,
                crate::biz::instore_code::is_instore_code_shape,
            ) {
                Err(RestoreError::Recovered(_)) => {}
                other => panic!("Recovered を期待: {:?}", other.map(|_| ())),
            }
        }
        assert_eq!(std::fs::read(file).unwrap(), bytes);
        let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(all_tables(&reopened), in_current);
    }

    // 復元が書く採番の 2 表と一覧の設定の 2 行を除いて比べる。採番は restore.rs の試験が見る
    let kept = |mut tables: Vec<(String, Vec<Vec<Value>>)>| {
        tables.retain(|(table, _)| {
            !["instore_code_groups", "instore_code_sequence"].contains(&table.as_str())
        });
        for (table, rows) in &mut tables {
            rows.retain(|row| match (table.as_str(), &row[..]) {
                ("app_settings", [Value::Text(key), ..]) => ![
                    RESTORE_MISSING_PRODUCTS_KEY,
                    RESTORE_JAN_CLEARED_PRODUCTS_KEY,
                ]
                .contains(&key.as_str()),
                _ => true,
            });
        }
        tables
    };
    // 新しい版の適用時刻だけは、比べる前に空にする
    let tables_of = |conn: &DbConnection| {
        let mut tables = all_tables(conn);
        for (table, rows) in &mut tables {
            if table == "schema_versions" {
                rows.iter_mut()
                    .filter(|row| row[0] != Value::Integer(BASE_VERSION))
                    .for_each(|row| row[1] = Value::Null);
            }
        }
        tables
    };
    // 復元の記録は最後の 1 行だけを除く。前の復元の記録が消えても、今回の分が 2 行でも、残りが期待値と違う
    let after_restore = |conn: &DbConnection| {
        let mut tables = kept(tables_of(conn));
        let (_, logs) = tables
            .iter_mut()
            .find(|(table, _)| table == "operation_logs")
            .unwrap();
        assert_eq!(
            logs.pop().unwrap()[1],
            Value::Text("backup_restore".to_string())
        );
        tables
    };
    let bytes = std::fs::read(&backup).unwrap();
    let _migrations = synthetic::add(&[FIRST]);
    // 期待値は移行の前の行。移行を通した DB と比べると、移行が壊した行を見落とす。移行が足す列（NULL）と版の行だけを補う
    for (table, rows) in &mut in_backup {
        match table.as_str() {
            "products" => rows.iter_mut().for_each(|row| row.push(Value::Null)),
            "schema_versions" => rows.push(vec![Value::Integer(BASE_VERSION + 1), Value::Null]),
            _ => {}
        }
    }

    let migrated = backup_dir.path().join("移行だけを当てる写し.db");
    std::fs::copy(&backup, &migrated).unwrap();
    let migrated = crate::db::open_existing_database(migrated.to_str().unwrap()).unwrap();
    assert_eq!(tables_of(&migrated), in_backup);
    let in_backup = kept(in_backup);

    // 欠けた品を出さないために空の DB へ戻す
    let (dir, fresh) = setup_test_db();
    let (restored, result) = restore_with_result(fresh, &dir, &backup);
    assert_eq!(std::fs::read(&backup).unwrap(), bytes);
    assert!(result.missing_products.is_empty());
    assert_eq!(after_restore(&restored), in_backup);
    drop(restored);
    let reopened =
        crate::db::open_existing_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
    assert_eq!(after_restore(&reopened), in_backup);
    assert!(dump(&reopened, "SELECT * FROM pragma_foreign_key_check").is_empty());
    assert_eq!(missing_json(&reopened), serde_json::json!([]));
}

#[test]
fn test_restore_missing_req901_list_is_written_on_every_restore_and_write_failure_recovers() {
    // REQ-901 / 71 §71.7 手順 6a の 6（MNT-01-D14）: `restore_missing_products` は復元のたびに書く（0 件なら空の配列）。
    // この key が在ることが「復元した DB」の印。書けなければ復元を成功にせず、元の DB へ戻す。
    // 結果の控えの日時は、名が決まりに合わない控えでは file 名
    let key = "restore_missing_products";
    let (dir, conn) = setup_test_db();
    assert_eq!(setting(&conn, key), None, "復元していない DB には無い");
    let backup = backup_of(&conn, &dir, "b");

    let (conn, first) = restore_with_result(conn, &dir, &backup);
    assert_eq!(setting(&conn, key).as_deref(), Some("[]"));
    let listed = crate::mnt::backup::list_backups(&dir.path().join("b")).unwrap();
    assert_eq!(first.backup_created_at, listed[0].created_at);

    let renamed = dir.path().join("USB の控え.db");
    std::fs::copy(&backup, &renamed).unwrap();
    let (conn, second) = restore_with_result(conn, &dir, &renamed);
    assert_eq!(second.backup_created_at, "USB の控え.db");
    assert_eq!(setting(&conn, key).as_deref(), Some("[]"));

    // 書込みを拒む控え: 元の DB（一覧の値が違う）へ戻る
    system_repo::upsert_setting(&conn, key, "[ ]").unwrap();
    rusqlite::Connection::open(&renamed)
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER refuse BEFORE INSERT ON app_settings WHEN NEW.key = '{key}'
             BEGIN SELECT RAISE(ABORT, '合成: 一覧の書込みを拒む'); END;"
        ))
        .unwrap();
    let db_path = dir.path().join("test.db");
    match crate::mnt::backup::restore_backup(
        conn,
        &renamed,
        &db_path,
        crate::biz::instore_code::allows_pair,
        crate::biz::instore_code::is_instore_code_shape,
    ) {
        Err(crate::mnt::backup::RestoreError::Recovered(message)) => {
            assert!(message.contains("合成: 一覧の書込みを拒む"), "{message}")
        }
        other => panic!("Recovered を期待: {:?}", other.map(|_| ())),
    }
    let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
    assert_eq!(setting(&reopened, key).as_deref(), Some("[ ]"));
}
