//! REQ-101・201 / D-191。画面を閉じた後は一覧からだけ対象を探す。
use super::*;
use crate::biz::inventory_service::{
    cancel_inventory_record,
    test_support::{create_test_product, setup_test_db, stock_of, write_surface},
    ReferenceType,
};
use crate::biz::stocktake_service::{
    start_stocktake, test_support::complete_as_shown, CompletionBlockReason,
};
use crate::db::{init_database, instore_code_repo};

fn save(id: &str) -> DraftSave {
    DraftSave {
        draft_id: id.into(),
        revision: 0,
        input: DraftInput {
            receiving_date: "2026-12-12".into(),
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
        year_answer: None,
        count_answers: vec![],
    }
}
fn count(conn: &DbConnection, name: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {name}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn test_draft_req201_save_replay_matches_exact_previous_revision_and_input() {
    let (_dir, mut db) = setup_test_db();
    let mut req = save("A");
    for revision in 0..=1 {
        req.revision = revision;
        req.input.note = format!("保存 {revision}");
        for _ in 0..2 {
            assert_eq!(
                save_receiving_draft(&mut db, req.clone()).unwrap(),
                revision + 1
            );
        }
        let mut other = req.clone();
        other.input.rows[0].quantity = "9".into();
        assert!(matches!(
            save_receiving_draft(&mut db, other),
            Err(BizError::IdempotencyConflict(_))
        ));
        let saved = get_receiving_draft(&db, "A").unwrap();
        assert_eq!(saved.revision, revision + 1);
        assert_eq!(saved.input.rows[0].quantity, "3");
        assert_eq!(saved.input.note, req.input.note);
        assert_eq!(count(&db, "receiving_drafts"), 1);
    }
    // 内容が一致しても直前より古い版の要求で成功を返さない。
    req.revision = 0;
    assert!(matches!(
        save_receiving_draft(&mut db, req),
        Err(BizError::IdempotencyConflict(_))
    ));
    assert_eq!(get_receiving_draft(&db, "A").unwrap().revision, 2);
}

#[test]
fn test_draft_req201_req902_revision_delete_and_restore() {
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
    let deleted = list_receiving_drafts(&db, "deleted", 1).unwrap();
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].draft_id, "A");
    assert_eq!(deleted[0].revision, rev);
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
    assert!(list_receiving_drafts(&db, "deleted", 1).unwrap().is_empty());
    assert_eq!(count(&db, "operation_logs"), 2);
    for (kind, summary) in [
        ("receiving_draft_delete", "入庫下書きを削除しました"),
        ("receiving_draft_restore", "入庫下書きを復帰しました"),
    ] {
        let logs = system_repo::list_operation_logs(&db, 1, 2, Some(kind), None, None).unwrap();
        assert_eq!(logs.items.len(), 1);
        let log = &logs.items[0];
        assert!(!log.created_at.is_empty());
        assert_eq!(log.summary, summary);
        assert_eq!(log.detail_json.as_deref(), Some(r#"{"draft_id":"A"}"#));
    }
}

#[test]
fn test_draft_req201_req902_log_failure_rolls_back_delete_and_restore() {
    for (delete, revision, state) in [(true, 1, "editing"), (false, 2, "deleted")] {
        let (_dir, mut db) = setup_test_db();
        save_receiving_draft(&mut db, save("A")).unwrap();
        if !delete {
            set_receiving_draft_deleted(&mut db, "A", 1, true).unwrap();
        }
        db.execute_batch(
            "CREATE TRIGGER fail_log BEFORE INSERT ON operation_logs
             BEGIN SELECT RAISE(ABORT, 'fail'); END;",
        )
        .unwrap();
        assert!(matches!(
            set_receiving_draft_deleted(&mut db, "A", revision, delete),
            Err(BizError::DatabaseError(_))
        ));
        let saved = get_receiving_draft(&db, "A").unwrap();
        assert_eq!(saved.state, state);
        assert_eq!(saved.revision, revision);
        assert_eq!(saved.input.note, "検品中");
        assert_eq!(count(&db, "operation_logs"), revision - 1);
    }
}

#[test]
fn test_draft_req201_saved_input_survives_oversized_or_duplicate_ids_and_payload() {
    let (_dir, mut db) = setup_test_db();
    let mut form = save(&"あ".repeat(43));
    assert!(matches!(
        save_receiving_draft(&mut db, form.clone()),
        Err(BizError::ValidationFailed(_))
    ));
    form.draft_id = "A".into();
    form.input.rows[0].row_id = "x".repeat(128);
    form.revision = save_receiving_draft(&mut db, form.clone()).unwrap();
    for id in ["あ".repeat(43), "青".into(), String::new()] {
        let mut bad = form.clone();
        bad.input.rows[0].row_id = id;
        assert!(matches!(
            save_receiving_draft(&mut db, bad),
            Err(BizError::ValidationFailed(_))
        ));
    }
    let mut oversized = form.clone();
    oversized.input.note = "あ".repeat(4 * 1024 * 1024 / 3);
    assert!(
        matches!(save_receiving_draft(&mut db, oversized), Err(BizError::ValidationFailed(msg)) if msg.contains("明細を分けて"))
    );
    let saved = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(encode(&saved.input).unwrap(), encode(&form.input).unwrap());
    assert_eq!(count(&db, "receiving_drafts"), 1);
}

#[test]
fn test_draft_req201_req903_unreadable_input_is_not_replaced_on_save() {
    for update in [
        "UPDATE receiving_drafts SET format_version = 2",
        "UPDATE receiving_drafts SET payload = json_set(payload, '$.unknown', 'new')",
    ] {
        let mut db = init_database(":memory:").unwrap();
        let mut form = save("A");
        form.revision = save_receiving_draft(&mut db, form.clone()).unwrap();
        db.execute(update, []).unwrap();
        let before = repo::load(&db, "A").unwrap().unwrap();
        assert!(get_receiving_draft(&db, "A").is_err());
        assert!(list_receiving_drafts(&db, "active", 1).is_err());
        form.input.rows.clear();
        form.input.note.clear();
        assert!(save_receiving_draft(&mut db, form).is_err(), "{update}");
        let after = repo::load(&db, "A").unwrap().unwrap();
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.format, before.format);
        assert_eq!(after.payload, before.payload);
    }
}

#[test]
fn test_draft_req201_equal_timestamps_across_pages_include_pending_once() {
    let mut db = init_database(":memory:").unwrap();
    let limit = crate::constants::PAGINATION_MAX_PER_PAGE as usize;
    let ids: Vec<_> = (0..=limit).map(|n| format!("D{n:04}")).collect();
    for id in ids.iter().rev() {
        save_receiving_draft(&mut db, save(id)).unwrap();
    }
    let mut req = request();
    req.draft_id = ids[limit - 1].clone();
    reserve(&mut db, &req).unwrap();
    db.execute(
        "UPDATE receiving_drafts SET updated_at='2026-12-12T12:00:00.000'",
        [],
    )
    .unwrap();
    let first = list_receiving_drafts(&db, "active", 1).unwrap();
    let second = list_receiving_drafts(&db, "active", 2).unwrap();
    assert_eq!(first.len(), limit);
    assert_eq!(first[limit - 1].state, "pending");
    assert_eq!(second.len(), 1);
    assert_eq!(
        first
            .into_iter()
            .chain(second)
            .map(|d| d.draft_id)
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn test_draft_req201_restart_before_and_after_commit() {
    let (dir, mut db) = setup_test_db();
    // 新しい 2 品と、届いた日の次の日に 5 と数えた品を、境のある問屋から
    create_test_product(&db, "R", 2);
    let count_id =
        crate::biz::stock_ledger::test_support::insert_count(&db, "R", 5, "2026-12-13", 0);
    let house = product_service::create_wholesaler(&db, "問屋 A", Some("12-01"))
        .unwrap()
        .id;
    let mut form = save("A");
    form.input.wholesaler_id = Some(house);
    form.input.rows.extend(existing_save().input.rows);
    save_receiving_draft(&mut db, form).unwrap();
    // v22 の入力は番号の根拠を持たない。照合値は保存した当時の JSON に対して作る。
    db.execute(
        "UPDATE receiving_drafts
         SET payload = json_remove(payload, '$.rows[0].auto_numbers', '$.rows[1].auto_numbers')",
        [],
    )
    .unwrap();
    let mut req = DraftCommit {
        year_answer: Some(YearAnswer {
            cutoff: "12-01".into(),
            next_year: true,
        }),
        count_answers: vec![CountAnswer {
            count_id,
            included: true,
        }],
        ..request()
    };
    batch::normalize_confirmations(&mut req.confirmations);
    // 答えた後に店が境を直すと、前の答えは断られ、下書きは入力中のまま残る（D-204）
    product_service::update_wholesaler(&db, house, "問屋 A", Some("11-30")).unwrap();
    let before = receipt_state(&db);
    assert!(matches!(
        commit_receiving_draft(&mut db, req.clone()),
        Err(BizError::ValidationFailedAt { field, .. }) if field == "receiving_questions"
    ));
    assert_eq!(receipt_state(&db), before);
    let refused = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(refused.state, "editing");
    assert!(refused.pending.is_none());
    // 答え直した要求で確定する
    req.revision = refused.revision;
    req.year_answer.as_mut().unwrap().cutoff = "11-30".into();
    assert!(reserve(&mut db, &req).unwrap().is_none());
    drop(db);
    let reopen = || init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
    let mut db = reopen();
    let list = list_receiving_drafts(&db, "active", 1).unwrap();
    assert_eq!(list[0].state, "pending");
    let d = get_receiving_draft(&db, &list[0].draft_id).unwrap();
    assert_eq!(d.revision, req.revision + 1);
    let waiting = serde_json::to_value(&d).unwrap();
    assert_eq!(waiting["pending"], serde_json::to_value(&req).unwrap());
    assert!(waiting["committed_request"].is_null());
    assert!(set_receiving_draft_deleted(&mut db, &d.draft_id, d.revision, true).is_err());
    assert!(set_receiving_draft_deleted(&mut db, &d.draft_id, d.revision, false).is_err());
    let mut edit = save("A");
    edit.revision = d.revision;
    assert!(save_receiving_draft(&mut db, edit.clone()).is_err());
    assert_eq!(count(&db, "receiving_records"), 0);
    assert!(d.input.rows[0].auto_numbers.is_empty());
    let result = commit_receiving_draft(&mut db, d.pending.unwrap()).unwrap();
    db.execute(
        "UPDATE receiving_drafts
         SET result_json = json_remove(result_json,
             '$.products.rows[0].product_name', '$.products.rows[1].product_name')",
        [],
    )
    .unwrap();
    drop(db);
    let mut db = reopen();
    assert!(list_receiving_drafts(&db, "active", 1).unwrap().is_empty());
    let committed = list_receiving_drafts(&db, "committed", 1).unwrap();
    assert_eq!(committed.len(), 1);
    let saved = get_receiving_draft(&db, &committed[0].draft_id).unwrap();
    assert_eq!(saved.revision, req.revision + 2);
    assert!(saved.pending.is_none());
    assert_eq!(
        serde_json::to_value(&saved).unwrap()["committed_request"],
        serde_json::to_value(&req).unwrap()
    );
    assert_eq!(
        result.receipt.record_id,
        saved.result.unwrap().receipt.record_id
    );
    assert!(set_receiving_draft_deleted(&mut db, "A", saved.revision, true).is_err());
    assert!(set_receiving_draft_deleted(&mut db, "A", saved.revision, false).is_err());
    edit.revision = saved.revision;
    assert!(save_receiving_draft(&mut db, edit).is_err());
    let replay = commit_receiving_draft(&mut db, req.clone()).unwrap();
    assert!(replay.receipt.idempotent_replay);
    assert_eq!(replay.receipt.record_id, result.receipt.record_id);
    // 答えを替えた再送は断る
    let mut other_year = req.clone();
    other_year.year_answer.as_mut().unwrap().next_year = false;
    let mut other_count = req.clone();
    other_count.count_answers[0].included = false;
    for other in [other_year, other_count] {
        assert!(matches!(
            commit_receiving_draft(&mut db, other),
            Err(BizError::IdempotencyConflict(_))
        ));
    }
    assert_eq!(count(&db, "products"), 3);
    assert_eq!(
        count(&db, "inventory_movements WHERE reference_id IS NOT NULL"),
        3
    );
    assert_eq!(count(&db, "receiving_records"), 1);
    assert_eq!(
        count(
            &db,
            "receiving_items WHERE next_year = 1 AND asked_cutoff = '11-30'"
        ),
        3
    );
    assert_eq!(stock_of(&db, "R"), 5);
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
fn test_draft_req201_inconsistent_saved_request_never_identifies_a_commit() {
    let mut db = init_database(":memory:").unwrap();
    save_receiving_draft(&mut db, save("A")).unwrap();
    reserve(&mut db, &request()).unwrap();
    for state in ["pending", "committed"] {
        if state == "committed" {
            commit_receiving_draft(&mut db, request()).unwrap();
        }
        for (id, change) in [
            ("B", "draft_id = 'B'"),
            ("A", "revision = revision + 1"),
            ("A", "request_key = 'other'"),
            ("A", "payload = json_set(payload, '$.note', '変更')"),
            (
                "A",
                "request_json = json_set(request_json, '$.request.confirmations', json('[]'))",
            ),
            (
                "A",
                "request_json = json_set(request_json, '$.fingerprint', 'other')",
            ),
        ] {
            db.execute_batch(&format!(
                "SAVEPOINT bad; UPDATE receiving_drafts SET {change};"
            ))
            .unwrap();
            assert!(get_receiving_draft(&db, id).is_err(), "{state}: {change}");
            db.execute_batch("ROLLBACK TO bad; RELEASE bad;").unwrap();
        }
        assert_eq!(get_receiving_draft(&db, "A").unwrap().state, state);
    }
    db.execute(
        "UPDATE receiving_drafts SET result_json = json_set(result_json, '$.receipt.record_id', 999)",
        [],
    ).unwrap();
    assert!(get_receiving_draft(&db, "A").is_err());
    assert!(commit_receiving_draft(&mut db, request()).is_err());
    assert_eq!(count(&db, "receiving_records"), 1);
}

fn receipt_state(db: &DbConnection) -> Vec<i64> {
    let mut state = write_surface(
        db,
        &[
            "receiving_records",
            "receiving_items",
            "products",
            "inventory_movements",
            "instore_code_reservations",
            "instore_code_groups",
            "stocktake_items",
            "operation_logs",
        ],
    );
    state.push(instore_code_repo::next_group_no(db).unwrap());
    state
}

#[test]
fn test_draft_req201_last_item_or_log_failure_undoes_everything() {
    for trigger in [
        "receiving_items WHEN (SELECT COUNT(*) FROM receiving_items)=1",
        "operation_logs WHEN NEW.operation_type='receiving_create'",
    ] {
        let (_dir, mut db) = setup_test_db();
        create_test_product(&db, "R", 0);
        start_stocktake(&mut db).unwrap();
        save_receiving_draft(&mut db, save("A")).unwrap();
        let before = receipt_state(&db);
        db.execute_batch(&format!(
            "CREATE TRIGGER fail_last BEFORE INSERT ON {trigger}
                 BEGIN SELECT RAISE(ABORT, 'fail'); END;"
        ))
        .unwrap();
        assert!(matches!(
            commit_receiving_draft(&mut db, request()),
            Err(BizError::DatabaseError(_))
        ));
        assert_eq!(receipt_state(&db), before, "{trigger}");
        let d = get_receiving_draft(&db, "A").unwrap();
        assert_eq!(d.state, "editing");
        assert_eq!(d.revision, 3);
        assert!(d.result.is_none());
        assert!(commit_receiving_draft(&mut db, request()).is_err());
        let mut a = save("A");
        a.revision = d.revision;
        a.input.note = "訂正".into();
        assert_eq!(save_receiving_draft(&mut db, a).unwrap(), 4);
    }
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
fn test_draft_req201_req209_metres_and_cost_are_exact_only_on_commit() {
    let (_dir, mut db) = setup_test_db();
    let mut form = save("A");
    form.input.rows.truncate(1);
    form.input.rows[0].stock_unit = ProductStockUnit::M;
    let before = receipt_state(&db);
    let mut req = existing_request();
    for (quantity, cost) in [
        ("1.", "83.33"),
        ("1.234", "83.33"),
        ("1.23", "83.333"),
        ("100000", "83.33"),
        ("1.23", "1000000"),
    ] {
        form.input.rows[0].quantity = quantity.into();
        form.input.rows[0].cost_price = cost.into();
        req.revision = save_receiving_draft(&mut db, form.clone()).unwrap();
        assert!(
            matches!(
                commit_receiving_draft(&mut db, req.clone()),
                Err(BizError::ValidationFailed(_))
            ),
            "{quantity}, {cost}"
        );
        let saved = get_receiving_draft(&db, "A").unwrap();
        assert_eq!(saved.state, "editing");
        assert_eq!(saved.input.rows[0].quantity, quantity);
        assert_eq!(saved.input.rows[0].cost_price, cost);
        form.revision = saved.revision;
        assert_eq!(receipt_state(&db), before);
    }
    form.input.rows[0].quantity = "1.23".into();
    form.input.rows[0].cost_price = "83.33".into();
    req.revision = save_receiving_draft(&mut db, form).unwrap();
    let result = commit_receiving_draft(&mut db, req).unwrap();
    let code = &result.products.rows[0].product_code;
    let (cm, cost): (i64, i64) = db
        .query_row(
            "SELECT quantity, cost_price_centi FROM receiving_items WHERE product_code=?1",
            [code],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((cm, cost), (123, 8333));
    let product = product_service::get_product(&db, code).unwrap().product;
    assert_eq!(
        (product.stock_quantity, product.cost_price_centi),
        (123, 30000)
    );
    assert_eq!(result.receipt.cost_diffs[0].received_cost_price_centi, 8333);
}

#[test]
fn test_draft_req101_req201_number_exhaustion_only_blocks_new_numbers() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 0);
    start_stocktake(&mut db).unwrap();
    let mut form = existing_save();
    let mut new = save("A").input.rows;
    new[1].row_id = "new-blue".into();
    // 赤に最後の番号を割り当てた後、青で使い切りになる。
    db.execute(
        "UPDATE instore_code_sequence SET next_group_no=?1",
        [instore_code_repo::MAX_GROUP_NO],
    )
    .unwrap();
    for line in &mut new {
        let product = line.new_product.as_mut().unwrap();
        product.jan_code.clear();
        product.no_jan = true;
    }
    form.input.rows.extend(new);
    save_receiving_draft(&mut db, form.clone()).unwrap();
    let before = receipt_state(&db);
    let error = commit_receiving_draft(&mut db, existing_request()).unwrap_err();
    let BizError::ValidationFailedAt { message, .. } = &error else {
        panic!("{error:?}")
    };
    assert!(message.contains("使い切った"), "{message}");
    assert!(message.contains("新商品2行目「青」"), "{message}");
    assert_eq!(receipt_state(&db), before);
    let saved = get_receiving_draft(&db, "A").unwrap();
    assert_eq!((saved.state.as_str(), saved.revision), ("editing", 3));
    assert!(saved.result.is_none());
    assert_eq!(encode(&saved.input).unwrap(), encode(&form.input).unwrap());
    assert!(commit_receiving_draft(&mut db, existing_request()).is_err());

    // 失敗で最後の番号も戻っている。残りが無い状態で既存品だけの入庫を試す。
    db.execute(
        "UPDATE instore_code_sequence SET next_group_no=?1",
        [instore_code_repo::MAX_GROUP_NO + 1],
    )
    .unwrap();
    let mut other = existing_save();
    other.draft_id = "B".into();
    let mut req = existing_request();
    req.draft_id = other.draft_id.clone();
    req.idempotency_key = "receipt-2".into();
    save_receiving_draft(&mut db, other).unwrap();
    assert!(
        commit_receiving_draft(&mut db, req)
            .unwrap()
            .receipt
            .created
    );
    assert_eq!(stock_of(&db, "R"), 3);
}

/// 完了を止める「まだ」の商品
fn uncounted_codes(db: &mut DbConnection, stocktake_id: i64) -> Vec<String> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    match complete_as_shown(db, stocktake_id, &today, &today) {
        Err(BizError::StocktakeGuard { recovery, .. }) => recovery
            .targets
            .into_iter()
            .filter(|target| target.block_reason == Some(CompletionBlockReason::Uncounted))
            .map(|target| target.product_code)
            .collect(),
        other => panic!("まだの商品で止まるはず: {other:?}"),
    }
}

#[test]
fn test_draft_req201_req205_req208_new_products_stay_uncounted_and_replay_keeps_cancellation() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 0);
    let stocktake = start_stocktake(&mut db).unwrap().id;
    save_receiving_draft(&mut db, save("A")).unwrap();
    let result = commit_receiving_draft(&mut db, request()).unwrap();
    // 下書きの確定で登録した商品も、まだ数えていない商品として完了を止める（明細は終えるときまで無い）
    assert_eq!(count(&db, "stocktake_items"), 0);
    let uncounted = uncounted_codes(&mut db, stocktake);
    for entry in &result.products.rows {
        assert!(uncounted.contains(&entry.product_code), "{uncounted:?}");
        assert_eq!(stock_of(&db, &entry.product_code), 3);
    }
    let id = result.receipt.record_id;
    cancel_inventory_record(&mut db, ReferenceType::ReceivingRecord, id, "数量の訂正").unwrap();
    let before = receipt_state(&db);
    let canceled = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(canceled.result.unwrap().receipt.record_id, id);
    assert_eq!(
        encode(&canceled.committed_request.unwrap()).unwrap(),
        encode(&request()).unwrap()
    );
    let replay = commit_receiving_draft(&mut db, request()).unwrap();
    assert!(replay.receipt.idempotent_replay);
    assert!(!replay.receipt.created);
    assert_eq!(replay.receipt.record_id, id);
    assert_eq!(
        encode(&replay.products).unwrap(),
        encode(&result.products).unwrap()
    );
    assert_eq!(receipt_state(&db), before);
    assert_eq!(
        count(&db, "receiving_records WHERE canceled_at IS NOT NULL"),
        1
    );
    assert_eq!(count(&db, "receiving_items"), 2);
    assert_eq!(count(&db, "inventory_movements WHERE is_voided=1"), 2);
    assert_eq!(count(&db, "instore_code_reservations"), 2);
    for entry in &result.products.rows {
        let product = product_service::get_product(&db, &entry.product_code)
            .unwrap()
            .product;
        assert_eq!(product.stock_quantity, 0);
        assert_eq!(product.instore_code, entry.instore_code);
    }
}

#[test]
fn test_draft_req201_counts_follow_arrival_day_not_submission_day() {
    // 届いた日は 2026-12-12。数えた日がその日か後なら、もう数えてあるかの答えで決まる（D-204）
    for (date, included, expected) in [
        ("2026-12-13", Some(true), 5),
        ("2026-12-13", Some(false), 8),
        ("2026-12-12", Some(true), 5),
        ("2026-12-12", Some(false), 8),
        ("2026-12-11", None, 8),
    ] {
        let (_dir, mut db) = setup_test_db();
        create_test_product(&db, "R", 2);
        save_receiving_draft(&mut db, existing_save()).unwrap();
        let count_id = crate::biz::stock_ledger::test_support::insert_count(&db, "R", 5, date, 0);
        let answer = included.map(|included| CountAnswer { count_id, included });
        let req = DraftCommit {
            count_answers: answer.into_iter().collect(),
            ..existing_request()
        };
        let result = commit_receiving_draft(&mut db, req.clone()).unwrap();
        assert_eq!(result.receipt.cost_diffs[0].received_cost_price_centi, 8333);
        let p = product_service::get_product(&db, "R").unwrap();
        assert!(!p.stock_recheck);
        assert_eq!(p.product.stock_quantity, expected, "{date} {included:?}");
        let qty: i64 = db
            .query_row("SELECT quantity FROM receiving_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(qty, 3);
        let replay = commit_receiving_draft(&mut db, req).unwrap();
        assert!(replay.receipt.idempotent_replay);
        assert!(replay.receipt.cost_diffs.is_empty());
    }
}

#[test]
fn test_draft_req201_stale_version_and_duplicate_legacy_key_are_rejected() {
    for first_legacy in [false, true] {
        let (_dir, mut db) = setup_test_db();
        create_test_product(&db, "R", 2);
        let a = existing_save();
        let old = receipt(
            &a.input,
            &ProductBatchResult::default(),
            &existing_request(),
        )
        .unwrap();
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
            let saved = get_receiving_draft(&db, "A").unwrap();
            assert_eq!(saved.committed_request.unwrap().revision, 2);
            assert!(commit_receiving_draft(&mut db, existing_request()).is_err());
            assert!(receiving::create_receiving(&mut db, old).is_err());
        }
        assert_eq!(count(&db, "receiving_records"), 1);
    }
}

#[test]
fn test_draft_req201_revalidates_missing_duplicate_changed_unit_and_discontinued() {
    for example in ["missing", "duplicate", "unit", "discontinued"] {
        let (_dir, mut db) = setup_test_db();
        let mut a = existing_save();
        if example != "missing" {
            create_test_product(&db, "R", 2)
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
fn test_draft_req201_new_line_number_excludes_existing_items() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 2);
    let mut form = existing_save();
    let mut blue = save("A").input.rows.pop().unwrap();
    blue.new_product.as_mut().unwrap().department_id = None;
    form.input.rows.push(blue);
    save_receiving_draft(&mut db, form).unwrap();
    let err = commit_receiving_draft(&mut db, existing_request()).unwrap_err();
    assert!(err.to_string().contains("新商品1行目「青」"), "{err}");
    assert_eq!(count(&db, "receiving_records"), 0);
}

#[test]
fn test_draft_req201_mixed_existing_red_new_blue_green_once() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 2);
    db.execute(
        "UPDATE products SET jan_code = '01234565', stock_unit = 'ball', name = '赤'
         WHERE product_code = 'R'",
        [],
    )
    .unwrap();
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
fn test_draft_req201_rechecks_automatic_numbers_after_resume_and_inside_commit() {
    let (dir, mut db) = setup_test_db();
    for code in ["R", "B"] {
        create_test_product(&db, code, 0);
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
fn test_draft_req201_lookup_failure_keeps_input_and_does_not_commit() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 1);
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
fn test_draft_req201_unconfirmed_batch_does_not_block_new_products_in_receiving() {
    let (_dir, mut db) = setup_test_db();
    batch::create_product_batch(&mut db, batch::tests::example(None)).unwrap();
    save_receiving_draft(&mut db, save("A")).unwrap();
    let result = commit_receiving_draft(&mut db, request()).unwrap();
    assert_eq!(result.products.rows.len(), 2);
    assert_eq!(count(&db, "products"), 4);
    assert_eq!(count(&db, "receiving_records"), 1);
}

#[test]
fn test_draft_req201_invalid_auto_numbers_never_replace_saved_input() {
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
fn test_draft_req201_numeric_product_key_is_not_required_to_be_a_jan() {
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "0012", 0);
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
