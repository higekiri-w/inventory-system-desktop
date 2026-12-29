//! 復元で消えた商品の一覧と、入れ直しの試験（71 §71.7 手順 2a・6a、43 §43.9、30 §4.2 手順 3。MNT-01-D14）
#![cfg(test)]

use crate::biz::product_service::tests::{
    default_create_request, instore, jan, read_register, register_item, stored,
};
use crate::biz::product_service::{
    create_product, update_product, ProductCreateRequest, ProductCreateResult, ProductUpdateRequest,
};
use crate::biz::BizError;
use crate::db::product_repo::ProductStockUnit;
use crate::db::test_support::setup_test_db;
use crate::db::{system_repo, DbConnection};
use crate::io::register_item::RegisterItem;
use crate::mnt::backup::{
    RestoreBackupResult, RestoreMissingProduct, RestorePreviousProduct, RestorePreviousStockRange,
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
    crate::mnt::backup::restore_backup(conn, backup, &dir.path().join("test.db")).unwrap()
}

/// 商品を 1 つ登録する（JAN が無ければ店内コードが付く）
fn register(conn: &mut DbConnection, name: &str, jan_code: Option<&str>) -> ProductCreateResult {
    create_product(
        conn,
        ProductCreateRequest {
            name: name.to_string(),
            jan_code: jan_code.map(str::to_string),
            ..default_create_request()
        },
    )
    .unwrap()
}

/// 復元で消えた商品を、一覧のキーで入れ直す
fn put_back(
    conn: &mut DbConnection,
    key: &str,
    jan_code: Option<&str>,
) -> Result<ProductCreateResult, BizError> {
    create_product(
        conn,
        ProductCreateRequest {
            name: "入れ直し".to_string(),
            jan_code: jan_code.map(str::to_string),
            reregister: Some(key.to_string()),
            ..default_create_request()
        },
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

/// 全部の欄に値のある「復元で消えた商品」の行（型から作る。欄を足したら compile がここを指す）
fn full_missing_row(product_code: &str, instore_code: &str) -> RestoreMissingProduct {
    RestoreMissingProduct {
        product_code: product_code.to_string(),
        instore_code: Some(instore_code.to_string()),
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

/// 控えの後に登録した商品が 1 つある DB と、その控え（戻すとその商品が消える）
fn one_missing_product() -> (
    tempfile::TempDir,
    DbConnection,
    std::path::PathBuf,
    ProductCreateResult,
) {
    let (dir, mut conn) = setup_test_db();
    register(&mut conn, "控えの前の商品", None);
    let backup = backup_of(&conn, &dir, "b");
    let lost = register(&mut conn, "控えの後の商品", None);
    (dir, conn, backup, lost)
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

/// 表か索引の根の page の番号
fn root_page(conn: &DbConnection, name: &str) -> i64 {
    conn.query_row(
        "SELECT rootpage FROM sqlite_master WHERE name = ?1",
        [name],
        |row| row.get(0),
    )
    .unwrap()
}

/// 読めない値で page を埋める
fn unreadable(page: &mut [u8]) {
    page.fill(0xFF);
}

/// DB を閉じ、選んだ page（番号は 1 から）を壊して開き直す
fn break_pages(
    conn: DbConnection,
    dir: &tempfile::TempDir,
    chosen: impl Fn(i64, &[u8]) -> bool,
    damage: impl Fn(&mut [u8]),
) -> DbConnection {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    drop(conn);
    let path = dir.path().join("test.db");
    let mut bytes = std::fs::read(&path).unwrap();
    let broken = (1..)
        .zip(bytes.chunks_mut(4096))
        .filter(|(number, page)| chosen(*number, page))
        .map(|(_, page)| damage(page))
        .count();
    assert!(broken > 0);
    std::fs::write(&path, bytes).unwrap();
    rusqlite::Connection::open(&path).unwrap()
}

fn sql_literal(rows: &serde_json::Value) -> String {
    format!("'{rows}'")
}

#[test]
fn test_restore_missing_req901_product_comes_back_with_its_key_and_number() {
    // REQ-901 / TD-1229 / 30 §4.2 手順 3: 控えの後に登録した商品を一覧に残し、同じキー・同じ番号で入れ直せる
    let (dir, mut conn) = setup_test_db();
    let kept = register(&mut conn, "赤", None);
    let backup = backup_of(&conn, &dir, "b");
    let label = register(&mut conn, "青", None);
    let thread = register(&mut conn, "糸", Some(&jan(1)));
    // JAN と店内コードの両方を持つ商品
    let both = register(&mut conn, "針", None);
    crate::biz::product_service::update_product(
        &mut conn,
        &both.product_code,
        &serde_json::from_value(serde_json::json!({ "jan_code": jan(2) })).unwrap(),
    )
    .unwrap();
    let numbers = [&label, &both].map(|saved| saved.instore_code.clone().unwrap());

    let (conn, result) = restore_with_result(conn, &dir, &backup);
    let listed = |rows: &[RestoreMissingProduct]| -> Vec<(String, String, Option<String>)> {
        rows.iter()
            .map(|row| {
                (
                    row.previous.as_ref().unwrap().name.clone(),
                    row.product_code.clone(),
                    row.instore_code.clone(),
                )
            })
            .collect()
    };
    let expected = [("糸", &thread), ("針", &both), ("青", &label)].map(|(name, saved)| {
        (
            name.to_string(),
            saved.product_code.clone(),
            saved.instore_code.clone(),
        )
    });
    assert_eq!(listed(&result.missing_products), expected);

    // 一覧の残った DB の控えを、新しい PC へ戻しても一覧が残る
    let after = backup_of(&conn, &dir, "after");
    let (new_dir, new_pc) = setup_test_db();
    let (mut conn, result) = restore_with_result(new_pc, &new_dir, &after);
    assert_eq!(listed(&result.missing_products), expected);

    // 消えた商品のラベルは、ほかの商品の JAN にできない。入れ直しの JAN も、登録と同じ決まりで確かめる
    let next = crate::db::instore_code_repo::next_serial(&conn).unwrap();
    for taken in [&numbers[1], kept.instore_code.as_ref().unwrap()] {
        let refused = put_back(&mut conn, &thread.product_code, Some(taken));
        assert!(
            matches!(&refused, Err(BizError::ValidationFailedAt { field, .. }) if field == "jan_code"),
            "{refused:?}"
        );
    }
    // 一覧に無いキー（ある商品・知らないキー）は断る
    for key in [kept.product_code.as_str(), "NOT-LISTED"] {
        assert!(matches!(
            put_back(&mut conn, key, None),
            Err(BizError::ValidationFailed(_))
        ));
    }

    // 前のキーと番号で入り、番号は進まない。2 回目は断る。JAN で入れ直しても、店内コードは残る
    let back = put_back(&mut conn, &label.product_code, None).unwrap();
    assert_eq!(back, label);
    assert!(matches!(
        put_back(&mut conn, &label.product_code, None),
        Err(BizError::ValidationFailed(message)) if message.contains("既に登録されています")
    ));
    assert_eq!(
        put_back(&mut conn, &thread.product_code, Some(&jan(1))).unwrap(),
        thread
    );
    assert_eq!(
        put_back(&mut conn, &both.product_code, Some(&jan(2))).unwrap(),
        both
    );
    assert_eq!(stored(&conn, &both.product_code).jan_code, Some(jan(2)));
    assert_eq!(
        crate::db::instore_code_repo::next_serial(&conn).unwrap(),
        next
    );
}

#[test]
fn test_restore_missing_req901_number_taken_by_another_product_is_not_given_back() {
    // REQ-901 / 30 §4.2 手順 3: 前の番号を別の商品が使っていれば、番号なしの入れ直しには新しい番号を付け、
    // JAN での入れ直しには店内コードを付けない
    for (jan_code, given) in [(None, true), (Some(jan(1)), false)] {
        let (dir, conn, backup, lost) = one_missing_product();
        let (mut conn, _) = restore_with_result(conn, &dir, &backup);
        // 合成: 別の PC で出した同じ番号の商品（ADR の残る限界）
        conn.execute(
            "UPDATE products SET instore_code = ?1",
            [&lost.instore_code],
        )
        .unwrap();
        let back = put_back(&mut conn, &lost.product_code, jan_code.as_deref()).unwrap();
        assert_eq!(back.product_code, lost.product_code);
        // 控えの次の番号 2・今の次の番号 3 → 1,000 進めて 1,003
        assert_eq!(back.instore_code, given.then(|| instore(2, 1_003)));
    }
}

#[test]
fn test_restore_missing_req901_own_item_on_the_register_keeps_the_number() {
    // REQ-901 / 30 §4.2 手順 3: レジに残った、消えた商品自身の品を読んだ後でも、前の番号で入れ直す
    let (dir, conn, backup, lost) = one_missing_product();
    let (mut conn, _) = restore_with_result(conn, &dir, &backup);
    let next = crate::db::instore_code_repo::next_serial(&conn).unwrap();
    let own = RegisterItem {
        mark: Some(lost.product_code.clone()),
        ..register_item("V1", None, lost.instore_code.as_deref())
    };
    read_register(&mut conn, vec![own]);
    let back = put_back(&mut conn, &lost.product_code, None).unwrap();
    assert_eq!(back, lost);
    assert_eq!(
        crate::db::instore_code_repo::next_serial(&conn).unwrap(),
        next
    );
}

#[test]
fn test_restore_missing_req901_number_shared_by_two_products_goes_to_neither() {
    // REQ-901 / TD-108 / 71 §71.7 ステップ 6a: 復元の前に読めた物で、2 つの商品が同じ番号を持てば、どちらの物か
    // 分からないので、どちらにも渡さない。片方が控えに在るか、キーを読めないか、その番号を一覧にだけ残すか、
    // 元 JAN に持っていても同じ。
    // どの順で入れ直しても、貼ってあるラベルで別の商品が出ない
    let damage_list = |conn: &DbConnection, red: &str, blue: &str| {
        conn.execute(
            "UPDATE app_settings SET value = replace(value, ?1, ?2)
             WHERE key = 'restore_missing_products'",
            [red, blue],
        )
        .unwrap();
    };
    let far_number = |conn: &DbConnection| {
        // 控えの番号から進める幅の先
        conn.execute_batch("UPDATE instore_code_sequence SET next_no = 5000;")
            .unwrap();
    };
    // JAN を外す（番号が無ければ付く）
    let drop_jan = |conn: &mut DbConnection, key: &str| {
        let request = ProductUpdateRequest {
            jan_code: Some(None),
            ..Default::default()
        };
        update_product(conn, key, &request).unwrap();
        stored(conn, key).instore_code.unwrap()
    };
    for source in [
        "商品",
        "前回の一覧",
        "控えの一覧",
        "先に起きた重なり",
        "商品、青は控えに在り番号は控えの後",
        "商品、青は番号も控えに在る",
        "商品、青はキーを読めない",
        "商品、青は前の番号が控えの一覧に在る",
        "商品、青は元 JAN に持つ",
    ] {
        for blue_first in [false, true] {
            let label = format!("{source}、青が先: {blue_first}");
            let (dir, mut conn) = setup_test_db();
            let blue_in_backup = match source {
                "商品、青は控えに在り番号は控えの後" => {
                    Some(register(&mut conn, "青", Some(&jan(2))))
                }
                "商品、青は番号も控えに在る" => {
                    far_number(&conn);
                    Some(register(&mut conn, "青", None))
                }
                _ => None,
            }
            .map(|saved| stored(&conn, &saved.product_code));
            let mut backup = backup_of(&conn, &dir, "b");
            // 青が、別の控えの系列で付いた前の番号と、今の番号の 2 つを持つ
            let mut blue_renumbered = None;
            if source == "商品、青は前の番号が控えの一覧に在る" {
                let key = register(&mut conn, "青", Some(&jan(2))).product_code;
                let with_blue = backup_of(&conn, &dir, "with_blue");
                let old_number = drop_jan(&mut conn, &key);
                conn = restore_with_result(conn, &dir, &backup).0;
                backup = backup_of(&conn, &dir, "listed");
                conn = restore_with_result(conn, &dir, &with_blue).0;
                blue_renumbered = Some((key, old_number));
            }
            let red = register(&mut conn, "赤", None);
            let thread = register(&mut conn, "糸", None);
            far_number(&conn);
            // 頭が 24 の元 JAN（店内コードと同じ形）
            let blue_jan = (source == "商品、青は元 JAN に持つ").then(|| instore(2, 9_000_000));
            let blue = match (&blue_in_backup, &blue_renumbered) {
                (Some(before), _) => before.product_code.clone(),
                (None, Some((key, _))) => key.clone(),
                (None, None) => register(&mut conn, "青", blue_jan.as_deref()).product_code,
            };
            let blue_number = match &blue_jan {
                Some(number) => number.clone(),
                None => drop_jan(&mut conn, &blue),
            };
            let labels = [
                red.instore_code.clone().unwrap(),
                blue_renumbered
                    .as_ref()
                    .map_or(&blue_number, |(_, old_number)| old_number)
                    .clone(),
            ];
            let (new_dir, new_pc) = setup_test_db();
            let mut home = &dir;
            if source.starts_with("商品") {
                // 合成: 赤の番号が傷んで、青の番号に変わった
                conn.execute_batch("DROP INDEX idx_products_instore_code;")
                    .unwrap();
                conn.execute(
                    "UPDATE products SET instore_code = ?1 WHERE name = '赤'",
                    [&labels[1]],
                )
                .unwrap();
            } else {
                conn = restore_with_result(conn, &dir, &backup).0;
            }
            match source {
                "商品、青はキーを読めない" => {
                    conn.execute(
                        "UPDATE products SET product_code = X'FF' WHERE name = '青'",
                        [],
                    )
                    .unwrap();
                }
                "前回の一覧" => damage_list(&conn, &labels[0], &labels[1]),
                "控えの一覧" => {
                    damage_list(&conn, &labels[0], &labels[1]);
                    backup = backup_of(&conn, &dir, "listed");
                    (home, conn) = (&new_dir, new_pc);
                }
                "先に起きた重なり" => {
                    // 合成: 赤の番号が、青にも付いた（ADR の残る限界）。赤は JAN で入れ直したので、番号を持たない
                    put_back(&mut conn, &blue, None).unwrap();
                    conn.execute("UPDATE products SET instore_code = ?1", [&labels[0]])
                        .unwrap();
                    let back = put_back(&mut conn, &red.product_code, Some(&jan(1))).unwrap();
                    assert_eq!(back.instore_code, None);
                }
                _ => {}
            }
            conn.execute_batch("DROP TABLE instore_code_sequence;")
                .unwrap();

            let ((mut conn, result), logs) =
                crate::test_tracing::capture(|| restore_with_result(conn, home, &backup));
            assert!(
                logs.contains("WARN") && logs.contains("その番号を渡しません"),
                "{label}: {logs}"
            );
            assert_eq!(
                missing_json(&conn),
                serde_json::to_value(&result.missing_products).unwrap()
            );
            let blue_listed = blue_in_backup.is_none() && source != "商品、青はキーを読めない";
            let listed = if blue_listed { 3 } else { 2 };
            assert_eq!(result.missing_products.len(), listed, "{label}");
            // 控えに在る商品の JAN と番号は、控えのまま
            if let Some(before) = &blue_in_backup {
                let after = stored(&conn, &blue);
                assert_eq!(after.jan_code, before.jan_code, "{label}");
                assert_eq!(after.instore_code, before.instore_code, "{label}");
            }
            for row in &result.missing_products {
                // 重ならない番号は渡す
                let kept = if row.product_code == thread.product_code {
                    thread.instore_code.clone()
                } else if row.product_code == blue && blue_renumbered.is_some() {
                    Some(blue_number.clone())
                } else {
                    None
                };
                assert_eq!(row.instore_code, kept, "{label}");
                let previous = row.previous.as_ref().unwrap();
                if row.product_code == blue && blue_jan.is_some() {
                    assert_eq!(previous.jan_code, blue_jan, "{label}");
                }
            }
            // 渡さない番号も、次の番号を進めるのに使う
            let next = crate::db::instore_code_repo::next_serial(&conn).unwrap();
            assert!(next > 5_000, "{label}: {next}");

            let mut order = [&red.product_code, &blue];
            if blue_first {
                order.reverse();
            }
            let given = order.map(|key| {
                if key == &blue && blue_in_backup.is_some() {
                    return drop_jan(&mut conn, key);
                }
                if key == &blue && !blue_listed {
                    return register(&mut conn, "青", None).instore_code.unwrap();
                }
                let back = put_back(&mut conn, key, None).unwrap();
                back.instore_code.unwrap()
            });
            assert_ne!(given[0], given[1], "{label}");
            for number in &labels {
                let found = crate::db::product_repo::lookup_product_number(&conn, number).unwrap();
                // 番号も控えに在る青だけは、青のラベルで青が出る
                let owner = blue_in_backup
                    .as_ref()
                    .filter(|before| before.instore_code.as_ref() == Some(number));
                assert!(
                    found
                        .iter()
                        .map(|row| &row.product.product_code)
                        .eq(owner.map(|before| &before.product_code)),
                    "{label}: {number} で {found:?}"
                );
            }
            assert_eq!(
                put_back(&mut conn, &thread.product_code, None).unwrap(),
                thread
            );
        }
    }
}

#[test]
fn test_restore_missing_req901_products_sharing_jan_keep_jan_and_numbers() {
    // REQ-901 / 71 §71.7 ステップ 6a: 元 JAN どうしが同じ商品（色違い）はふつうに在る。警告を出さず、
    // 元 JAN も店内コードも残す
    let (dir, mut conn) = setup_test_db();
    let backup = backup_of(&conn, &dir, "b");
    let pair = ["赤", "青"].map(|name| register(&mut conn, name, None));
    for (saved, confirmed) in pair
        .iter()
        .zip([None, Some(vec![pair[0].product_code.clone()])])
    {
        let request = ProductUpdateRequest {
            jan_code: Some(Some(jan(1))),
            confirmed_candidate_keys: confirmed,
            ..Default::default()
        };
        update_product(&mut conn, &saved.product_code, &request).unwrap();
    }

    let ((mut conn, result), logs) =
        crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));
    assert!(!logs.contains("その番号を渡しません"), "{logs}");
    assert_eq!(result.missing_products.len(), 2);
    for (row, saved) in result.missing_products.iter().zip(&pair) {
        assert_eq!(row.product_code, saved.product_code);
        assert_eq!(row.instore_code, saved.instore_code);
        assert_eq!(row.previous.as_ref().unwrap().jan_code, Some(jan(1)));
        assert_eq!(
            &put_back(&mut conn, &saved.product_code, None).unwrap(),
            saved
        );
    }
}

#[test]
fn test_restore_missing_req901_unreadable_rows_do_not_lose_readable_ones() {
    // REQ-901 / 71 §71.7 ステップ 2a: 商品の行が傷んでいても、キーと店内コードを読めた商品は、一覧と次の番号に残す
    let (dir, mut conn) = setup_test_db();
    // 控えの前から傷んでいる行。戻した DB にも在るので、一覧には載らない
    register(&mut conn, "控えの前の傷んだ商品", None);
    conn.execute("UPDATE products SET name = X'41'", [])
        .unwrap();
    let backup = backup_of(&conn, &dir, "b");
    let red = register(&mut conn, "赤", None);
    let blue = register(&mut conn, "青", None);
    // 控えの番号から進める幅より先まで出している。一番大きい番号は、キーの傷んだ商品が持つ
    conn.execute_batch("UPDATE instore_code_sequence SET next_no = 5000;")
        .unwrap();
    let far = register(&mut conn, "糸", None);
    register(&mut conn, "キーの傷んだ商品", None);
    conn.execute_batch(
        "UPDATE products SET name = X'41' WHERE name = '赤';
         UPDATE products SET product_code = X'41' WHERE name = 'キーの傷んだ商品';
         DROP TABLE instore_code_sequence;",
    )
    .unwrap();

    let ((mut conn, result), logs) =
        crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));
    let expected = serde_json::json!([
        { "product_code": red.product_code, "instore_code": red.instore_code, "previous": null },
        { "product_code": far.product_code, "instore_code": far.instore_code,
          "previous": default_previous("糸") },
        { "product_code": blue.product_code, "instore_code": blue.instore_code,
          "previous": default_previous("青") },
    ]);
    assert_eq!(
        serde_json::to_value(&result.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
    assert!(
        logs.contains("WARN") && logs.contains("unreadable=3"),
        "{logs}"
    );
    assert_eq!(
        register(&mut conn, "次の商品", None).instore_code,
        Some(instore(2, 6_002))
    );
    // 復元の前の値が無い行も、同じキーと同じ番号で入れ直せる
    assert_eq!(put_back(&mut conn, &red.product_code, None).unwrap(), red);
}

#[test]
fn test_restore_missing_req901_broken_page_keeps_rows_read_before_it() {
    // REQ-901 / 71 §71.7 ステップ 2a: 商品の表の読取りが途中で止まっても、そこまでに読めた商品は残す
    let (dir, mut conn) = setup_test_db();
    let backup = backup_of(&conn, &dir, "b");
    let first = register(&mut conn, "先頭の商品", None);
    let filler = "あ".repeat(500);
    for number in 0..20 {
        register(&mut conn, &format!("{number}{filler}"), None);
    }
    register(&mut conn, "TAIL-OF-TABLE", None);
    let in_tail = |_, page: &[u8]| page.windows(13).any(|part| part == b"TAIL-OF-TABLE");
    let conn = break_pages(conn, &dir, in_tail, unreadable);

    let ((_conn, result), logs) =
        crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));
    let keys: Vec<&str> = result
        .missing_products
        .iter()
        .map(|row| row.product_code.as_str())
        .collect();
    assert!(keys.contains(&first.product_code.as_str()), "{keys:?}");
    assert!(keys.len() < 22, "壊した page の商品まで読めています");
    assert!(logs.contains("途中で止まった"), "{logs}");
}

#[test]
fn test_restore_missing_req901_broken_other_tables_do_not_lose_keys_and_numbers() {
    // REQ-901 / TD-108 / 71 §71.7 ステップ 2a: 部門・取引先・次の番号の表が壊れていても、商品の表から読めた
    // 商品は、全部が一覧に載り、同じキーと同じ番号で入れ直せる。その番号は、別の商品に出ない
    for (tables, readable) in [
        (&["departments"][..], [false, false, false]),
        (&["departments", "instore_code_sequence"], [false; 3]),
        (&["suppliers"], [true, false, true]),
    ] {
        let (dir, mut conn) = setup_test_db();
        let backup = backup_of(&conn, &dir, "b");
        // 控えの番号から進める幅の先。次の番号が分からないと、最初の商品の番号がもう一度出る
        conn.execute_batch("UPDATE instore_code_sequence SET next_no = 1001;")
            .unwrap();
        let supplier =
            crate::biz::product_service::create_supplier(&conn, "取引先".to_string(), None)
                .unwrap();
        let lost = [None, Some(supplier.id), None].map(|supplier_id| {
            create_product(
                &mut conn,
                ProductCreateRequest {
                    supplier_id,
                    ..default_create_request()
                },
            )
            .unwrap()
        });
        let roots: Vec<i64> = tables.iter().map(|name| root_page(&conn, name)).collect();
        let conn = break_pages(conn, &dir, |number, _| roots.contains(&number), unreadable);

        let (mut conn, result) = restore_with_result(conn, &dir, &backup);
        // 失った 3 つは 1001〜1003。その次から 1,000 進める
        assert_eq!(
            register(&mut conn, "別の商品", None).instore_code,
            Some(instore(2, 2_004)),
            "{tables:?}"
        );
        assert_eq!(result.missing_products.len(), 3, "{tables:?}");
        for (product, readable) in lost.iter().zip(readable) {
            let row = result
                .missing_products
                .iter()
                .find(|row| row.product_code == product.product_code)
                .unwrap();
            assert_eq!(row.instore_code, product.instore_code, "{tables:?}");
            assert_eq!(row.previous.is_some(), readable, "{tables:?}");
            assert_eq!(
                &put_back(&mut conn, &product.product_code, None).unwrap(),
                product,
                "{tables:?}"
            );
        }
    }
}

#[test]
fn test_restore_missing_req901_damaged_bytes_keep_each_products_own_key_number_and_values() {
    // REQ-901 / 71 §71.7 ステップ 2a: 主キーの索引、商品の表の行番号、部門・取引先の登録日時が壊れても、3 商品とも、
    // 自分のキー・番号・復元の前の値が残る。部門の表も読めなければ、値だけが無い
    type Damage<'a> = (&'a str, &'a dyn Fn(&mut [u8], &[u8]));
    const INDEX: &str = "sqlite_autoindex_products_1";
    let find = |page: &[u8], text: &[u8]| {
        let mut parts = page.windows(text.len());
        parts.position(|part| part == text).unwrap()
    };
    // 行番号（赤は 2、青は 3）は、索引ではキー（36 byte）のすぐ後、表では列の型の並び（20 byte）の前に在る
    let renumber = |page: &mut [u8], at: usize, to: u8| {
        assert_eq!(page[at], 2);
        page[at] = to;
    };
    let index_red_to_blue = |page: &mut [u8], red: &[u8]| renumber(page, find(page, red) + 36, 3);
    let table_red_to = |page: &mut [u8], red: &[u8], to| renumber(page, find(page, red) - 21, to);
    // 登録日時は、名前のすぐ後に在る
    let created_at = |page: &mut [u8], name: &str| {
        let at = find(page, name.as_bytes()) + name.len();
        page[at] = 0xFF;
    };
    let cases: [(&str, &[Damage], bool); 6] = [
        (
            "索引の赤が、青の行を指す",
            &[(INDEX, &index_red_to_blue)],
            true,
        ),
        (
            "索引の全部を読めない",
            &[(INDEX, &|page, _| unreadable(page))],
            true,
        ),
        (
            "表の赤の行番号が、青と同じ",
            &[("products", &|page, red| table_red_to(page, red, 3))],
            true,
        ),
        (
            "表の赤の行番号が糸と同じで、部門の表を読めない",
            &[
                ("products", &|page, red| table_red_to(page, red, 1)),
                ("departments", &|page, _| unreadable(page)),
            ],
            false,
        ),
        (
            "部門の登録日時を読めない",
            &[("departments", &|page, _| created_at(page, "ヘア雑貨"))],
            true,
        ),
        (
            "取引先の登録日時を読めない",
            &[("suppliers", &|page, _| created_at(page, "取引先"))],
            true,
        ),
    ];
    for (label, damages, has_values) in cases {
        let (dir, mut conn) = setup_test_db();
        let backup = backup_of(&conn, &dir, "b");
        let supplier =
            crate::biz::product_service::create_supplier(&conn, "取引先".to_string(), None)
                .unwrap();
        let saved = ["糸", "赤", "青"].map(|name| {
            let request = ProductCreateRequest {
                name: name.to_string(),
                supplier_id: Some(supplier.id),
                ..default_create_request()
            };
            (name, create_product(&mut conn, request).unwrap())
        });
        for (tree, damage) in damages {
            let root = root_page(&conn, tree);
            conn = break_pages(
                conn,
                &dir,
                |number, _| number == root,
                |page| damage(page, saved[1].1.product_code.as_bytes()),
            );
        }

        let (_conn, mut result) = restore_with_result(conn, &dir, &backup);
        // 値の無い行の順は、キーで決まる
        result
            .missing_products
            .sort_by_key(|row| row.instore_code.clone());
        let expected = saved.each_ref().map(|(name, product)| {
            let mut previous = default_previous(name);
            previous["supplier_name"] = "取引先".into();
            serde_json::json!({
                "product_code": product.product_code, "instore_code": product.instore_code,
                "previous": has_values.then_some(previous),
            })
        });
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            serde_json::json!(expected),
            "{label}"
        );
    }
}

#[test]
fn test_restore_missing_req901_unreadable_number_comes_from_previous_list() {
    // REQ-901 / TD-1229 / 71 §71.7 ステップ 6a: 入れ直した商品の店内コードだけを読めなくても、前回の一覧の番号が残る。
    // 復元の前の値も、商品の全部の欄は読めないので、前回の一覧のもの
    let (dir, conn, backup, lost) = one_missing_product();
    let (mut conn, _) = restore_with_result(conn, &dir, &backup);
    assert_eq!(put_back(&mut conn, &lost.product_code, None).unwrap(), lost);
    conn.execute_batch(
        "PRAGMA ignore_check_constraints = ON;
         UPDATE products SET instore_code = X'FF' WHERE name = '入れ直し';",
    )
    .unwrap();

    let (mut conn, result) = restore_with_result(conn, &dir, &backup);
    let expected = serde_json::json!([{
        "product_code": lost.product_code, "instore_code": lost.instore_code,
        "previous": default_previous("控えの後の商品"),
    }]);
    assert_eq!(
        serde_json::to_value(&result.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
    assert_eq!(put_back(&mut conn, &lost.product_code, None).unwrap(), lost);
}

#[test]
fn test_restore_missing_req901_number_held_by_unreadable_key_is_not_given_back() {
    // REQ-901 / 71 §71.7 ステップ 6a（MNT-01-D14 の Guarantee range）: キーを読めない商品は、別の商品と数える。
    // 一覧の同じ商品とも見分けられないので、正しい番号でも渡さない。キーで入れ直せて、新しい番号が付く
    let (dir, mut conn, backup, lost) = one_missing_product();
    // 2 回目は、商品と前回の一覧の両方に在る。同じキーなら 1 つの商品なので、番号を渡す
    for _ in 0..2 {
        conn = restore_with_result(conn, &dir, &backup).0;
        assert_eq!(put_back(&mut conn, &lost.product_code, None).unwrap(), lost);
    }
    conn.execute(
        "UPDATE products SET product_code = X'FF' WHERE name = '入れ直し'",
        [],
    )
    .unwrap();

    let (mut conn, result) = restore_with_result(conn, &dir, &backup);
    assert_eq!(
        serde_json::to_value(&result.missing_products).unwrap(),
        serde_json::json!([{
            "product_code": lost.product_code, "instore_code": null,
            "previous": default_previous("入れ直し"),
        }])
    );
    let back = put_back(&mut conn, &lost.product_code, None).unwrap();
    assert_eq!(back.product_code, lost.product_code);
    assert!(back.instore_code.is_some() && back.instore_code != lost.instore_code);
    let label = lost.instore_code.unwrap();
    let found = crate::db::product_repo::lookup_product_number(&conn, &label).unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn test_restore_missing_req901_unreadable_products_or_list_warns_and_continues() {
    // REQ-901 / 71 §71.7 ステップ 2a: 商品の表か前回の一覧を読めなくても復元は続け、記録（warn）を残す
    let broken = [
        (
            "PRAGMA foreign_keys = OFF; DROP TABLE products;",
            "途中で止まった",
        ),
        (
            "DELETE FROM products WHERE name = '控えの後の商品';
             INSERT INTO app_settings (key, value, updated_at)
             VALUES ('restore_missing_products', X'5B5D', '2026-12-10T00:00:00')",
            "前の復元で消えた商品の一覧を読めない",
        ),
    ];
    for (break_sql, warning) in broken {
        let (dir, conn, backup, _) = one_missing_product();
        conn.execute_batch(break_sql).unwrap();
        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));
        assert!(result.missing_products.is_empty(), "{warning}");
        assert_eq!(missing_json(&conn), serde_json::json!([]), "{warning}");
        assert!(logs.contains("WARN") && logs.contains(warning), "{logs}");
    }
}

#[test]
fn test_restore_missing_req901_same_request_for_another_product_is_refused() {
    // REQ-901 / 30 §4.2 手順 2: 同じ再送の鍵で、入れ直す商品だけを替えたら断る。同じ要求なら同じ結果を返す
    let (dir, mut conn) = setup_test_db();
    let backup = backup_of(&conn, &dir, "b");
    let [red, blue] = ["赤", "青"].map(|name| register(&mut conn, name, None));
    let (mut conn, _) = restore_with_result(conn, &dir, &backup);
    let request = |key: &str| ProductCreateRequest {
        idempotency_key: "put-back".to_string(),
        reregister: Some(key.to_string()),
        ..default_create_request()
    };
    for _ in 0..2 {
        assert_eq!(
            create_product(&mut conn, request(&red.product_code)).unwrap(),
            red
        );
    }
    assert!(matches!(
        create_product(&mut conn, request(&blue.product_code)),
        Err(BizError::IdempotencyConflict(_))
    ));
    assert!(crate::biz::product_service::get_product(&conn, &blue.product_code).is_err());
}

#[test]
fn test_restore_missing_req901_previous_set_keeps_products_values_right_before_restore() {
    // REQ-901 / 71 §71.7 ステップ 2a・6a、43 §43.9、MNT-01-D14（TD-1284・1285・1288・1292）: 控えに無い品の行は、
    // 復元の直前の products の値の 1 組（部門・取引先は名前、`m` の品は cm、負の在庫数、廃番の印、要再確認の範囲）を持ち、
    // 保存した一覧と復元の結果が同じ形。復元は在庫の記録を作らない。戻し直しは、まだ登録し直して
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
        (created.product_code, created.instore_code)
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
    // 合成: 負の在庫数と、要再確認の写し（在庫数 9、範囲 7〜12）
    crate::biz::product_service::set_discontinued(&mut conn, &discontinued.0, true).unwrap();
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

    let row = |pair: &(String, Option<String>), previous: serde_json::Value| {
        serde_json::json!({
            "product_code": pair.0, "instore_code": pair.1,"previous": previous,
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
    ]);
    // 読めた商品は品名の順、その後に前回の一覧の行。消えたままの商品は前回の一覧の順を保つ
    let with_color = |at: usize, color_previous: serde_json::Value| {
        let mut rows = rest.as_array().unwrap().clone();
        rows.insert(at, row(&color, color_previous));
        serde_json::Value::Array(rows)
    };

    let (conn, result) = restore_with_result(conn, &dir, &backup);
    let expected = with_color(2, color_previous);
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
            reregister: Some(color.0.clone()),
            confirmed_candidate_keys: Some(vec![first.clone()]),
            ..default_create_request()
        },
    )
    .unwrap();
    let (conn, third) = restore_with_result(conn, &dir, &backup);
    let mut reregistered_previous = default_previous("直した色");
    reregistered_previous["jan_code"] = jan(1).into();
    reregistered_previous["selling_price"] = 999.into();
    reregistered_previous["stock_quantity"] = 2.into();
    let expected = with_color(0, reregistered_previous);
    assert_eq!(
        serde_json::to_value(&third.missing_products).unwrap(),
        expected
    );
    assert_eq!(missing_json(&conn), expected);
}

#[test]
fn test_restore_missing_req901_previous_set_comes_from_product_then_valid_previous_list_then_null()
{
    // REQ-901 / 71 §71.7 ステップ 2a・6a、MNT-01-D14: 同じキーは 1 行。番号と復元の前の値は、商品を読めたら商品のもの。
    // 商品に番号が無ければ番号だけを、商品の範囲の値の並びが壊れていれば値だけを、前回の一覧の行から採る。値がどちらにも無ければ null
    // （合わない値を書くと、次の復元が一覧の全体を読めない）。片方だけが壊れても、もう片方を落とさない
    const PRODUCT: u8 = 0;
    const LIST: u8 = 1;
    const NONE: u8 = 2;
    let cases = [
        ("どちらも読める", "", None, PRODUCT),
        ("商品に番号だけが無い", "instore_code = NULL", None, PRODUCT),
        ("前回の一覧を読めない（BLOB）", "", Some("X'5B5D'"), PRODUCT),
        ("前回の一覧が JSON でない", "", Some("'{'"), PRODUCT),
        (
            "前回の一覧の行の形が違う",
            "",
            Some(r#"'[{"product_code":"A"}]'"#),
            PRODUCT,
        ),
        (
            "在庫数が範囲の外で、前回の一覧は有効",
            "stock_quantity = 13, stock_recheck = 1, stock_range_low = 7, stock_range_high = 12",
            None,
            LIST,
        ),
        (
            "在庫数が範囲の外で、前回の一覧も読めない",
            "stock_quantity = 13, stock_recheck = 1, stock_range_low = 7, stock_range_high = 12",
            Some("'{'"),
            NONE,
        ),
    ];
    for (label, break_product, broken_list, source) in cases {
        let (dir, conn, backup, lost) = one_missing_product();
        let listed = full_missing_row(&lost.product_code, &instore(2, 900));
        let valid_list = sql_literal(&serde_json::json!([listed]));
        set_previous_list(&conn, broken_list.unwrap_or(&valid_list));
        if !break_product.is_empty() {
            conn.execute(
                &format!("UPDATE products SET {break_product} WHERE product_code = ?1"),
                [&lost.product_code],
            )
            .unwrap();
        }

        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

        let previous = match source {
            PRODUCT => default_previous("控えの後の商品"),
            LIST => serde_json::to_value(&listed.previous).unwrap(),
            _ => serde_json::Value::Null,
        };
        let number = match break_product {
            "instore_code = NULL" => listed.instore_code,
            _ => lost.instore_code,
        };
        let expected = serde_json::json!([{
            "product_code": lost.product_code, "instore_code": number, "previous": previous,
        }]);
        assert_eq!(
            serde_json::to_value(&result.missing_products).unwrap(),
            expected,
            "{label}"
        );
        assert_eq!(missing_json(&conn), expected, "{label}");
        assert_eq!(
            logs.contains("並びが合わない"),
            source != PRODUCT,
            "{label}: {logs}"
        );
        // 保存した一覧は行の形の決まりに合う（次の復元が引き継ぐ）
        let (_conn, again) = restore_with_result(conn, &dir, &backup);
        assert_eq!(again.missing_products, result.missing_products, "{label}");
    }
}

#[test]
fn test_restore_missing_req901_row_shape_rule_rejects_missing_fields_and_out_of_order_range() {
    // REQ-901 / 43 §43.9（行の形の決まり）、71 §71.7 ステップ 2a、MNT-01-D14: 復元の前の DB の前回の一覧は、欄が 1 つでも
    // 欠けた行（入れ子の `previous`・`stock_range` の中も。欄は型から作った行から除き、試験に名を並べない）・広げる前の形・
    // 範囲の値の並びが違う行があれば、形が違う一覧として引き継がない（null と読み替えない）。復元は成功して記録を残し、
    // 一覧にしか無かった行は消え、今の DB の商品は残る。値が null の欄と、両端が等しい範囲は読める
    let listed = full_missing_row("ONLY-LIST", &instore(2, 800));
    let with_previous = |change: &dyn Fn(&mut RestorePreviousProduct)| {
        let mut row = listed.clone();
        change(row.previous.as_mut().unwrap());
        serde_json::to_value(row).unwrap()
    };
    let full = serde_json::to_value(&listed).unwrap();
    let without_one_field = rows_without_one_field(&full);
    assert!(
        without_one_field.len() >= 17,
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
                "name": "一覧だけの品", "jan_code": null,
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
        let (dir, conn, backup, lost) = one_missing_product();
        set_previous_list(&conn, &sql_literal(&serde_json::json!([listed_row])));

        let ((conn, result), logs) =
            crate::test_tracing::capture(|| restore_with_result(conn, &dir, &backup));

        let mut expected = vec![serde_json::json!({
            "product_code": lost.product_code, "instore_code": lost.instore_code,
            "previous": default_previous("控えの後の商品"),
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
            logs.contains("前の復元で消えた商品の一覧を読めない"),
            !readable,
            "{label}: {logs}"
        );
    }

    // 控えの DB に残っていた同じ key の値は、広げる前の形でも壊れた値でも読まずに置き換える（復元の結果に響かない）
    for value in ["'{'", r#"'[{"product_code":"A","name":"旧"}]'"#] {
        let (dir, conn, backup, lost) = one_missing_product();
        set_previous_list(&rusqlite::Connection::open(&backup).unwrap(), value);
        let (conn, result) = restore_with_result(conn, &dir, &backup);
        let expected = serde_json::json!([{
            "product_code": lost.product_code, "instore_code": lost.instore_code,
            "previous": default_previous("控えの後の商品"),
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
fn test_restore_route_req901_req903_migration_failure_recovers_and_success_keeps_every_row() {
    // REQ-901 / REQ-903 / 71 §71.7、22 §3.2: 起点の版の控えを、起点の後に移行がある版のアプリで戻す。
    // 移行の SQL が失敗しても、版の記録が error なしに 0 行で終わっても、今の DB へ戻る。通れば、残る全部の表の
    // 全部の列が、控えを取った時と同じで、閉じて開き直しても変わらない。控えの byte はいつも同じ。
    // 移行だけを当てた控えの写しも同じ期待値と比べる
    use crate::db::instore_code_repo::RESTORE_MISSING_PRODUCTS_KEY;
    use crate::db::migration::{synthetic, BASE_VERSION};
    use crate::db::system_repo::RESTORED_BACKUP_KEY;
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
        register(&mut current, "今の品", None);
        let in_current = all_tables(&current);
        let db_path = dir.path().join("test.db");
        {
            let _migrations = synthetic::add(migrations);
            match crate::mnt::backup::restore_backup(current, file, &db_path) {
                Err(RestoreError::Recovered(_)) => {}
                other => panic!("Recovered を期待: {:?}", other.map(|_| ())),
            }
        }
        assert_eq!(std::fs::read(file).unwrap(), bytes);
        let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(all_tables(&reopened), in_current);
    }

    // 復元が書く次の番号の表と、一覧と印の設定の行を除いて比べる。番号は restore.rs の試験が見る
    let kept = |mut tables: Vec<(String, Vec<Vec<Value>>)>| {
        tables.retain(|(table, _)| table != "instore_code_sequence");
        for (table, rows) in &mut tables {
            rows.retain(|row| match (table.as_str(), &row[..]) {
                ("app_settings", [Value::Text(key), ..]) => {
                    key != RESTORE_MISSING_PRODUCTS_KEY && key != RESTORED_BACKUP_KEY
                }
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
    // REQ-901 / 71 §71.7 手順 6a（MNT-01-D14）: `restore_missing_products` は復元のたびに書く（0 件なら空の配列）。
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
    match crate::mnt::backup::restore_backup(conn, &renamed, &db_path) {
        Err(crate::mnt::backup::RestoreError::Recovered(message)) => {
            assert!(message.contains("合成: 一覧の書込みを拒む"), "{message}")
        }
        other => panic!("Recovered を期待: {:?}", other.map(|_| ())),
    }
    let reopened = crate::db::open_existing_database(db_path.to_str().unwrap()).unwrap();
    assert_eq!(setting(&reopened, key).as_deref(), Some("[ ]"));
}
