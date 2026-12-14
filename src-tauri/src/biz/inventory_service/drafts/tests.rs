//! REQ-101・201 / D-191。画面を閉じた後は一覧からだけ対象を探す。
use super::*;
use crate::biz::inventory_service::test_support::setup_test_db;
use crate::db::init_database;

fn save(id: &str) -> DraftSave {
    DraftSave {
        draft_id: id.into(),
        revision: 0,
        input: DraftInput {
            receiving_date: "2026-12-12".into(),
            slip_date: Some("2026-12-11".into()),
            wholesaler_id: None,
            supplier_id: None,
            note: "検品中".into(),
            rows: ["赤", "青"]
                .into_iter()
                .map(|name| DraftLine {
                    auto_numbers: vec![],
                    row_id: name.into(),
                    product_code: None,
                    product_name: name.into(),
                    stock_unit: ProductStockUnit::Ball,
                    quantity: "3".into(),
                    cost_price: "300".into(),
                    new_product: Some(DraftNewProduct {
                        jan_code: "01234565".into(),
                        no_jan: false,
                        department_id: Some(1),
                        selling_price: "500".into(),
                        normal_cost: "300".into(),
                        manual_cost: true,
                        maker_code: String::new(),
                        supplier_id: None,
                        tax_rate: ProductTaxRate::Rate10,
                        pos_stock_sync: true,
                        plu_target: true,
                        editing: false,
                    }),
                })
                .collect(),
        },
    }
}
fn request() -> DraftCommit {
    DraftCommit {
        draft_id: "A".into(),
        revision: 1,
        idempotency_key: "receipt-1".into(),
        confirmations: vec![BatchConfirmation {
            jan_code: "01234565".into(),
            existing: vec![],
            rows: vec!["赤".into(), "青".into()],
        }],
    }
}
fn count(conn: &DbConnection, name: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {name}"), [], |r| r.get(0))
        .unwrap()
}
#[test]
fn draft_req201_revision_delete_and_restore() {
    let (_dir, mut db) = setup_test_db();
    let mut a = save("A");
    a.input.rows[1].quantity = "1.".into();
    save_receiving_draft(&mut db, a.clone()).unwrap();
    save_receiving_draft(&mut db, save("B")).unwrap();
    let old = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(old.input.rows[1].quantity, "1.");
    assert!(old.input.rows[1].new_product.as_ref().unwrap().manual_cost);
    assert_eq!(count(&db, "products"), 0);
    assert_eq!(count(&db, "instore_code_reservations"), 0);
    let rev = set_receiving_draft_deleted(&mut db, "A", 1, true).unwrap();
    assert_eq!(
        list_receiving_drafts(&db, "active", 1).unwrap()[0].draft_id,
        "B"
    );
    a.revision = 1;
    assert!(save_receiving_draft(&mut db, a.clone()).is_err());
    assert!(commit_receiving_draft(&mut db, request()).is_err());
    assert_eq!(
        set_receiving_draft_deleted(&mut db, "A", rev, false).unwrap(),
        3
    );
    assert!(save_receiving_draft(&mut db, a).is_err());
    assert_eq!(list_receiving_drafts(&db, "active", 1).unwrap().len(), 2);
    assert_eq!(count(&db, "operation_logs"), 2);
}
#[test]
fn draft_req201_restart_before_and_after_commit() {
    let (dir, mut db) = setup_test_db();
    save_receiving_draft(&mut db, save("A")).unwrap();
    // v22 の入力は番号の根拠を持たない。照合値は保存した当時の JSON に対して作る。
    db.execute("UPDATE receiving_drafts SET payload=json_remove(payload, '$.rows[0].auto_numbers', '$.rows[1].auto_numbers')", []).unwrap();
    let mut req = request();
    batch::normalize_confirmations(&mut req.confirmations);
    assert!(reserve(&mut db, &req).unwrap().is_none());
    drop(db);
    let reopen = || init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
    let mut db = reopen();
    let list = list_receiving_drafts(&db, "active", 1).unwrap();
    assert_eq!(list[0].state, "pending");
    let d = get_receiving_draft(&db, &list[0].draft_id).unwrap();
    assert!(set_receiving_draft_deleted(&mut db, &d.draft_id, d.revision, true).is_err());
    assert_eq!(count(&db, "receiving_records"), 0);
    assert!(d.input.rows[0].auto_numbers.is_empty());
    let result = commit_receiving_draft(&mut db, d.pending.unwrap()).unwrap();
    db.execute("UPDATE receiving_drafts SET result_json=json_remove(result_json, '$.products.rows[0].product_name', '$.products.rows[1].product_name')", []).unwrap();
    drop(db);
    let mut db = reopen();
    assert!(list_receiving_drafts(&db, "active", 1).unwrap().is_empty());
    let committed = list_receiving_drafts(&db, "committed", 1).unwrap();
    assert_eq!(committed.len(), 1);
    let saved = get_receiving_draft(&db, &committed[0].draft_id).unwrap();
    assert_eq!(
        result.receipt.record_id,
        saved.result.unwrap().receipt.record_id
    );
    assert!(set_receiving_draft_deleted(&mut db, "A", saved.revision, true).is_err());
    let replay = commit_receiving_draft(&mut db, req.clone()).unwrap();
    assert!(replay.receipt.idempotent_replay);
    assert_eq!(replay.receipt.record_id, result.receipt.record_id);
    assert_eq!(count(&db, "products"), 2);
    assert_eq!(count(&db, "inventory_movements"), 2);
    assert_eq!(count(&db, "receiving_records"), 1);
    assert_eq!(count(&db, "receiving_items"), 2);
    for entry in &result.products.rows {
        assert_eq!(
            product_service::get_product(&db, &entry.product_code)
                .unwrap()
                .product
                .stock_quantity,
            3
        );
    }
    req.idempotency_key = "other".into();
    assert!(commit_receiving_draft(&mut db, req).is_err());
}
#[test]
fn draft_req201_last_item_failure_undoes_everything() {
    let (_dir, mut db) = setup_test_db();
    save_receiving_draft(&mut db, save("A")).unwrap();
    db.execute_batch("CREATE TRIGGER fail_last BEFORE INSERT ON receiving_items WHEN (SELECT COUNT(*) FROM receiving_items)=1 BEGIN SELECT RAISE(ABORT, 'fail'); END;").unwrap();
    assert!(commit_receiving_draft(&mut db, request()).is_err());
    for table in [
        "receiving_records",
        "receiving_items",
        "products",
        "inventory_movements",
        "instore_code_reservations",
        "operation_logs",
    ] {
        assert_eq!(count(&db, table), 0, "{table}");
    }
    let d = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(d.state, "editing");
    assert_eq!(d.revision, 3);
    assert!(commit_receiving_draft(&mut db, request()).is_err());
    let mut a = save("A");
    a.revision = d.revision;
    a.input.note = "訂正".into();
    assert_eq!(save_receiving_draft(&mut db, a).unwrap(), 4);
}

fn existing_save() -> DraftSave {
    let mut a = save("A");
    a.input.rows = vec![DraftLine {
        auto_numbers: vec![],
        row_id: "R".into(),
        product_code: Some("R".into()),
        product_name: "テスト商品 R".into(),
        stock_unit: ProductStockUnit::Pcs,
        quantity: "3".into(),
        cost_price: "83.33".into(),
        new_product: None,
    }];
    a
}
fn existing_request() -> DraftCommit {
    DraftCommit {
        confirmations: vec![],
        ..request()
    }
}

#[test]
fn draft_req201_counts_follow_arrival_day_not_submission_day() {
    for (date, expected_recheck) in [("2026-12-13", false), ("2026-12-12", true)] {
        let (_dir, mut db) = setup_test_db();
        super::super::test_support::create_test_product(&db, "R", 2);
        save_receiving_draft(&mut db, existing_save()).unwrap();
        crate::biz::stock_ledger::test_support::insert_count(&db, "R", 5, date, None);
        let result = commit_receiving_draft(&mut db, existing_request()).unwrap();
        assert_eq!(result.receipt.cost_diffs[0].received_cost_price_centi, 8333);
        let p = product_service::get_product(&db, "R").unwrap();
        assert_eq!(p.stock_recheck, expected_recheck);
        if !expected_recheck {
            assert_eq!(p.product.stock_quantity, 5)
        }
        let qty: i64 = db
            .query_row("SELECT quantity FROM receiving_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(qty, 3);
        let replay = commit_receiving_draft(&mut db, existing_request()).unwrap();
        assert!(replay.receipt.idempotent_replay);
        assert!(replay.receipt.cost_diffs.is_empty());
    }
}

#[test]
fn draft_req201_stale_version_and_duplicate_legacy_key_are_rejected() {
    for first_legacy in [false, true] {
        let (_dir, mut db) = setup_test_db();
        super::super::test_support::create_test_product(&db, "R", 2);
        let a = existing_save();
        let old = receipt(&a.input, &ProductBatchResult::default(), "receipt-1").unwrap();
        save_receiving_draft(&mut db, a.clone()).unwrap();
        let mut changed_input = a;
        changed_input.input.note = "変更".into();
        changed_input.revision = 1;
        save_receiving_draft(&mut db, changed_input).unwrap();
        assert!(commit_receiving_draft(&mut db, existing_request()).is_err());
        assert_eq!(count(&db, "receiving_records"), 0);
        let req = DraftCommit {
            revision: 2,
            ..existing_request()
        };
        if first_legacy {
            receiving::create_receiving(&mut db, old).unwrap();
            assert!(commit_receiving_draft(&mut db, req).is_err());
        } else {
            commit_receiving_draft(&mut db, req).unwrap();
            assert!(receiving::create_receiving(&mut db, old).is_err());
        }
        assert_eq!(count(&db, "receiving_records"), 1);
    }
}

#[test]
fn draft_req201_revalidates_missing_duplicate_changed_unit_and_discontinued() {
    for example in ["missing", "duplicate", "unit", "discontinued"] {
        let (_dir, mut db) = setup_test_db();
        let mut a = existing_save();
        if example != "missing" {
            super::super::test_support::create_test_product(&db, "R", 2)
        }
        if example == "duplicate" {
            let mut other = a.input.rows[0].clone();
            other.row_id = "another".into();
            a.input.rows.push(other)
        }
        save_receiving_draft(&mut db, a).unwrap();
        match example {
            "unit" => {
                db.execute("UPDATE products SET stock_unit='bag'", [])
                    .unwrap();
            }
            "discontinued" => {
                db.execute("UPDATE products SET is_discontinued=1", [])
                    .unwrap();
            }
            _ => {}
        }
        assert!(
            commit_receiving_draft(&mut db, existing_request()).is_err(),
            "{example}"
        );
        assert_eq!(get_receiving_draft(&db, "A").unwrap().state, "editing");
        assert_eq!(count(&db, "receiving_records"), 0)
    }
}

#[test]
fn draft_req201_mixed_existing_red_new_blue_green_once() {
    let (_dir, mut db) = setup_test_db();
    super::super::test_support::create_test_product(&db, "R", 2);
    db.execute("UPDATE products SET jan_code='01234565',stock_unit='ball',name='赤' WHERE product_code='R'",[]).unwrap();
    let mut form = save("A");
    form.input.rows[0].product_code = Some("R".into());
    form.input.rows[0].new_product = None;
    let mut green = form.input.rows[1].clone();
    green.row_id = "緑".into();
    green.product_name = "緑".into();
    form.input.rows.push(green);
    save_receiving_draft(&mut db, form).unwrap();
    let mut req = request();
    req.confirmations[0].existing = vec!["R".into()];
    req.confirmations[0].rows = vec!["青".into(), "緑".into()];
    let res = commit_receiving_draft(&mut db, req.clone()).unwrap();
    assert_eq!(res.products.reassigned[0].product_code, "R");
    assert_eq!(
        product_service::get_product(&db, "R")
            .unwrap()
            .product
            .stock_quantity,
        5
    );
    for product in res.products.rows {
        assert_eq!(
            product_service::get_product(&db, &product.product_code)
                .unwrap()
                .product
                .stock_quantity,
            3
        )
    }
    assert!(
        commit_receiving_draft(&mut db, req)
            .unwrap()
            .receipt
            .idempotent_replay
    );
    let totals: (i64, i64, i64) = db
        .query_row(
            "SELECT count(*),sum(quantity),sum(quantity*cost_price_centi) FROM receiving_items",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(totals, (3, 9, 270000));
    assert_eq!(count(&db, "instore_code_reservations"), 3);
}

#[test]
fn draft_req201_rechecks_automatic_numbers_after_resume_and_inside_commit() {
    let (dir, mut db) = setup_test_db();
    for code in ["R", "B"] {
        super::super::test_support::create_test_product(&db, code, 0);
    }
    db.execute(
        "UPDATE products SET jan_code='01234565' WHERE product_code='R'",
        [],
    )
    .unwrap();
    let mut a = existing_save();
    a.input.rows[0].auto_numbers.push("01234565".into());
    save_receiving_draft(&mut db, a.clone()).unwrap();
    drop(db);
    let mut db = init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
    let review = |db: &DbConnection| {
        get_receiving_draft(db, "A")
            .unwrap()
            .review_row_ids
            .unwrap()
    };
    assert!(review(&db).is_empty());

    // いったん確定待ちになった後に同じ番号の別色が登録された場合も、登録直前の照合で止める。
    let mut req = existing_request();
    reserve(&mut db, &req).unwrap();
    db.execute(
        "UPDATE products SET jan_code='01234565' WHERE product_code='B'",
        [],
    )
    .unwrap();
    assert!(commit_receiving_draft(&mut db, req.clone()).is_err());
    assert_eq!(count(&db, "receiving_records"), 0);
    assert_eq!(review(&db), ["R"]);
    db.execute("UPDATE products SET jan_code=NULL", []).unwrap();
    assert_eq!(review(&db), ["R"]);
    db.execute("UPDATE products SET jan_code='01234565'", [])
        .unwrap();
    db.execute(
        "UPDATE products SET is_discontinued=1 WHERE product_code='B'",
        [],
    )
    .unwrap();
    assert!(review(&db).is_empty());

    // 明示選択に戻した後は候補の増減で止めず、同じ品を一度だけ受け取る。
    a.input.rows[0].auto_numbers.clear();
    a.revision = get_receiving_draft(&db, "A").unwrap().revision;
    req.revision = save_receiving_draft(&mut db, a).unwrap();
    req.idempotency_key = "manual".into();
    db.execute(
        "UPDATE products SET is_discontinued=0 WHERE product_code='B'",
        [],
    )
    .unwrap();
    assert!(review(&db).is_empty());
    commit_receiving_draft(&mut db, req).unwrap();
    assert_eq!(
        product_service::get_product(&db, "R")
            .unwrap()
            .product
            .stock_quantity,
        3
    );
}

#[test]
fn draft_req201_lookup_failure_keeps_input_and_does_not_commit() {
    let (_dir, mut db) = setup_test_db();
    super::super::test_support::create_test_product(&db, "R", 1);
    let mut a = existing_save();
    a.input.rows[0].auto_numbers.push("01234565".into());
    save_receiving_draft(&mut db, a).unwrap();
    // 合成DBの接続内だけ、候補検索の JOIN 先を読めなくする。
    db.execute_batch("CREATE TEMP TABLE departments(dummy INTEGER);")
        .unwrap();
    let saved = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(saved.input.rows[0].quantity, "3");
    assert!(saved.review_row_ids.is_none());
    assert!(commit_receiving_draft(&mut db, existing_request()).is_err());
    assert_eq!(count(&db, "receiving_records"), 0);
}

#[test]
fn draft_req201_unconfirmed_batch_does_not_block_new_products_in_receiving() {
    let (_dir, mut db) = setup_test_db();
    batch::create_product_batch(&mut db, batch::tests::example(None)).unwrap();
    save_receiving_draft(&mut db, save("A")).unwrap();
    let result = commit_receiving_draft(&mut db, request()).unwrap();
    assert_eq!(result.products.rows.len(), 2);
    assert_eq!(count(&db, "products"), 4);
    assert_eq!(count(&db, "receiving_records"), 1);
}

#[test]
fn draft_req201_invalid_auto_numbers_never_replace_saved_input() {
    let (_dir, mut db) = setup_test_db();
    save_receiving_draft(&mut db, existing_save()).unwrap();
    for numbers in [vec![""], vec!["a"], vec!["01234565", "01234565"]] {
        let mut a = existing_save();
        a.revision = 1;
        a.input.rows[0].auto_numbers = numbers.into_iter().map(String::from).collect();
        assert!(save_receiving_draft(&mut db, a).is_err());
    }
    let mut a = save("A");
    a.revision = 1;
    a.input.rows[0].auto_numbers.push("01234565".into());
    assert!(save_receiving_draft(&mut db, a).is_err());
    assert_eq!(get_receiving_draft(&db, "A").unwrap().revision, 1);
}

#[test]
fn draft_req201_numeric_product_key_is_not_required_to_be_a_jan() {
    let (_dir, mut db) = setup_test_db();
    super::super::test_support::create_test_product(&db, "0012", 0);
    let mut a = existing_save();
    let line = &mut a.input.rows[0];
    line.product_code = Some("0012".into());
    line.product_name = "テスト商品 0012".into();
    line.auto_numbers = vec!["0012".into()];
    save_receiving_draft(&mut db, a).unwrap();
    let d = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(d.input.rows[0].auto_numbers, ["0012"]);
    assert!(d.review_row_ids.unwrap().is_empty());
    commit_receiving_draft(&mut db, existing_request()).unwrap();
}
