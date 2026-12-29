//! REQ-101・201 / D-191。画面を閉じた後は一覧からだけ対象を探す。
use super::*;
use crate::biz::inventory_service::{
    cancel_inventory_record,
    test_support::{
        create_test_product, create_test_supplier, setup_test_db, stock_of, write_surface,
    },
    ReferenceType,
};
use crate::biz::product_service::{
    create_supplier, create_wholesaler, list_suppliers_with_usage, merge_partners, rename_supplier,
    set_supplier_default_wholesaler, undo_partner_merge, PartnerKind,
};
use crate::biz::stocktake_service::{
    start_stocktake, test_support::complete_as_shown, CompletionBlockReason,
};
use crate::db::{init_database, instore_code_repo, test_support::dump};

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
    assert_eq!(instore_code_repo::next_serial(&db).unwrap(), 1);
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
    // 削除済みは、今の版でも確定できない
    for revision in [1, rev] {
        let req = DraftCommit {
            revision,
            ..request()
        };
        assert!(matches!(
            commit_receiving_draft(&mut db, req),
            Err(BizError::IdempotencyConflict(_))
        ));
    }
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
        assert_eq!(list_receiving_drafts(&db, "active", 1).unwrap().len(), 1);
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
fn test_draft_req201_unreadable_draft_is_listed_by_id() {
    // REQ-201 / 44 §23.4: 中身か形式の版を読めない 1 件は、ID・版・状態だけを返す。ほかの行は今までどおり
    for update in [
        "UPDATE receiving_drafts SET format_version = 2 WHERE draft_id = 'A'",
        "UPDATE receiving_drafts SET payload = '{壊' WHERE draft_id = 'A'",
    ] {
        let mut db = init_database(":memory:").unwrap();
        for id in ["A", "B"] {
            save_receiving_draft(&mut db, save(id)).unwrap();
        }
        db.execute(update, []).unwrap();
        let mut list = list_receiving_drafts(&db, "active", 1).unwrap();
        list.sort_by(|a, b| a.draft_id.cmp(&b.draft_id));
        let shown: Vec<_> = list
            .iter()
            .map(|d| {
                (
                    d.draft_id.as_str(),
                    d.revision,
                    d.state.as_str(),
                    d.receiving_date.as_str(),
                    d.names.len(),
                    d.count,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("A", 1, "editing", "", 0, 0),
                ("B", 1, "editing", "2026-12-12", 2, 2)
            ],
            "{update}"
        );
        assert!(get_receiving_draft(&db, "A").is_err());
    }
}

#[test]
fn test_draft_req201_equal_timestamps_across_pages_list_each_once() {
    let mut db = init_database(":memory:").unwrap();
    let limit = crate::constants::PAGINATION_MAX_PER_PAGE as usize;
    let ids: Vec<_> = (0..=limit).map(|n| format!("D{n:04}")).collect();
    for id in ids.iter().rev() {
        save_receiving_draft(&mut db, save(id)).unwrap();
    }
    db.execute(
        "UPDATE receiving_drafts SET updated_at='2026-12-12T12:00:00.000'",
        [],
    )
    .unwrap();
    let first = list_receiving_drafts(&db, "active", 1).unwrap();
    let second = list_receiving_drafts(&db, "active", 2).unwrap();
    assert_eq!(first.len(), limit);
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

/// 新しい 2 品と、届いた日の次の日に 5 と数えた品を、境のある問屋から。2 つの答えが要る下書き A の、保存に渡した入力と、答えた要求
fn answered(db: &mut DbConnection) -> (i64, DraftInput, DraftCommit) {
    create_test_product(db, "R", 2);
    let count_id =
        crate::biz::stock_ledger::test_support::insert_count(db, "R", 5, "2026-12-13", 0);
    let house = product_service::create_wholesaler(db, "問屋 A", Some("12-01"))
        .unwrap()
        .id;
    let mut form = save("A");
    form.input.wholesaler_id = Some(house);
    form.input.supplier_id = Some(create_test_supplier(db));
    form.input.rows.extend(existing_save().input.rows);
    save_receiving_draft(db, form.clone()).unwrap();
    let year_answer = Some(YearAnswer {
        cutoff: "12-01".into(),
        next_year: true,
    });
    let count_answers = vec![CountAnswer {
        count_id,
        included: true,
    }];
    (
        house,
        form.input,
        DraftCommit {
            year_answer,
            count_answers,
            ..request()
        },
    )
}

#[test]
fn test_draft_req201_lost_reply_returns_the_first_result_and_enters_once() {
    let (dir, mut db) = setup_test_db();
    let reopen = || init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
    let (house, entered, sent) = answered(&mut db);
    save_receiving_draft(&mut db, save("B")).unwrap();
    drop(db);
    let mut db = reopen();
    let read = get_receiving_draft(&db, "A").unwrap().input;
    assert_eq!(encode(&read).unwrap(), encode(&entered).unwrap());
    let first = commit_receiving_draft(&mut db, sent.clone()).unwrap();
    assert!(first.receipt.created);
    let rows = receipt_state(&db);
    // 返事を失ったまま開き直す
    drop(db);
    let mut db = reopen();
    // 商品別の在庫、明細に残る答え、入庫に結び付いた動き。送り直した後にも同じ物を見る
    let assert_entered_once = |db: &DbConnection| {
        for entry in &first.products.rows {
            assert_eq!(stock_of(db, &entry.product_code), 3);
        }
        assert_eq!(stock_of(db, "R"), 5);
        let id = first.receipt.record_id;
        for (table, expected) in [
            ("products".into(), 3),
            ("receiving_records".into(), 1),
            (
                "receiving_records WHERE request_fingerprint GLOB 'draft-v2:*'".into(),
                1,
            ),
            (
                format!(
                    "receiving_items WHERE receiving_record_id = {id}
                         AND next_year = 1 AND asked_cutoff = '12-01'"
                ),
                3,
            ),
        ] {
            assert_eq!(count(db, &table), expected, "{table}");
        }
        let movements = db
            .prepare(
                "SELECT name, movement_type, in_count_id
                 FROM inventory_movements JOIN products USING (product_code)
                 WHERE reference_type = 'receiving_record' AND reference_id = ?1 ORDER BY id",
            )
            .unwrap()
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<(String, String, Option<i64>)>, _>>()
            .unwrap();
        // 数え直しの前に答えた計数は 1。新しい 2 品は聞かれないので 0
        assert_eq!(
            movements,
            [("赤", 0), ("青", 0), ("テスト商品 R", 1)].map(|(code, count_id)| (
                code.into(),
                "receiving".into(),
                Some(count_id)
            ))
        );
        assert_eq!(receipt_state(db), rows);
    };
    assert_entered_once(&db);
    // 送った要求を持っていなくても、確定済みの一覧から結果を読める
    let ids = |view| -> Vec<_> {
        let list = list_receiving_drafts(&db, view, 1).unwrap();
        list.into_iter().map(|d| d.draft_id).collect()
    };
    assert_eq!(ids("active"), ["B"]);
    assert_eq!(ids("committed"), ["A"]);
    let saved = get_receiving_draft(&db, "A").unwrap();
    assert_eq!((saved.state.as_str(), saved.revision), ("committed", 2));
    let found = saved.result.unwrap();
    assert_eq!(found.receipt.record_id, first.receipt.record_id);
    // 確定済みは、消す・戻す・書き直すのどれもできない
    for deleted in [true, false] {
        assert!(set_receiving_draft_deleted(&mut db, "A", 2, deleted).is_err());
    }
    let mut edit = save("A");
    edit.revision = 2;
    assert!(save_receiving_draft(&mut db, edit).is_err());
    // 確定の後に境を直しても数え直しても、送った要求には聞き直さない
    crate::db::product_repo::update_wholesaler(&db, house, "問屋 A", Some("11-30")).unwrap();
    crate::biz::stock_ledger::test_support::insert_count(&db, "R", 5, "2026-12-14", 0);
    let again = commit_receiving_draft(&mut db, sent.clone()).unwrap();
    assert!(again.receipt.idempotent_replay && !again.receipt.created);
    assert_eq!(again.receipt.record_id, first.receipt.record_id);
    assert_eq!(
        encode(&again.products).unwrap(),
        encode(&first.products).unwrap()
    );
    assert_entered_once(&db);
    let changes: [fn(&mut DraftCommit); 9] = [
        |r| r.idempotency_key = "other".into(),
        |r| (r.idempotency_key, r.revision) = ("other".into(), 2),
        |r| r.revision = 2,
        |r| r.confirmations.clear(),
        |r| r.draft_id = "B".into(),
        |r| r.year_answer.as_mut().unwrap().next_year = false,
        |r| r.count_answers[0].included = false,
        |r| r.year_answer.as_mut().unwrap().cutoff = "11-30".into(),
        |r| r.count_answers[0].count_id += 1,
    ];
    for change in changes {
        let mut req = sent.clone();
        change(&mut req);
        assert!(matches!(
            commit_receiving_draft(&mut db, req),
            Err(BizError::IdempotencyConflict(_))
        ));
    }
    assert_entered_once(&db);
}

#[test]
fn test_draft_req201_inconsistent_result_never_identifies_a_commit() {
    let mut db = init_database(":memory:").unwrap();
    save_receiving_draft(&mut db, save("A")).unwrap();
    commit_receiving_draft(&mut db, request()).unwrap();
    db.execute(
        "UPDATE receiving_drafts SET result_json = json_set(result_json, '$.receipt.record_id', 999)",
        [],
    )
    .unwrap();
    assert!(get_receiving_draft(&db, "A").is_err());
    assert!(commit_receiving_draft(&mut db, request()).is_err());
    assert_eq!(count(&db, "receiving_records"), 1);

    // 在る別の入庫を、下書きの 2 つの列がそろって指しているときも、その結果を返さない
    create_test_product(&db, "R", 0);
    let other = receipt(
        &existing_save().input,
        &ProductBatchResult::default(),
        &DraftCommit {
            idempotency_key: "other".into(),
            ..existing_request()
        },
    )
    .unwrap();
    let other = receiving::create_receiving(&mut db, other)
        .unwrap()
        .record_id;
    db.execute(
        "UPDATE receiving_drafts SET record_id = ?1,
             result_json = json_set(result_json, '$.receipt.record_id', ?1)",
        [other],
    )
    .unwrap();
    assert!(matches!(
        commit_receiving_draft(&mut db, request()),
        Err(BizError::IdempotencyConflict(_))
    ));
}

fn receipt_state(db: &DbConnection) -> Vec<i64> {
    let mut state = write_surface(
        db,
        &[
            "receiving_records",
            "receiving_items",
            "products",
            "inventory_movements",
            "stocktake_items",
            "operation_logs",
        ],
    );
    state.push(instore_code_repo::next_serial(db).unwrap());
    state
}

#[test]
fn test_draft_req201_last_item_or_log_failure_undoes_everything() {
    for (trigger, edit) in [
        "INSERT ON receiving_items WHEN (SELECT COUNT(*) FROM receiving_items)=1",
        "INSERT ON operation_logs WHEN NEW.operation_type='receiving_create'",
        "UPDATE ON receiving_drafts WHEN NEW.state='committed'",
    ]
    .into_iter()
    .flat_map(|t| [(t, false), (t, true)])
    {
        let (_dir, mut db) = setup_test_db();
        create_test_product(&db, "R", 0);
        start_stocktake(&mut db).unwrap();
        save_receiving_draft(&mut db, save("A")).unwrap();
        let before = receipt_state(&db);
        db.execute_batch(&format!(
            "CREATE TRIGGER fail_last BEFORE {trigger}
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
        assert_eq!(d.revision, 1);
        assert!(d.result.is_none());
        // 同じ要求をもう一度押せる。下書きを直して保存した後も押せる
        db.execute_batch("DROP TRIGGER fail_last").unwrap();
        let mut req = request();
        if edit {
            let mut a = save("A");
            a.revision = d.revision;
            a.input.note = "訂正".into();
            req.revision = save_receiving_draft(&mut db, a).unwrap();
            assert_eq!(req.revision, 2);
        }
        assert!(
            commit_receiving_draft(&mut db, req)
                .unwrap()
                .receipt
                .created
        );
        assert_eq!(count(&db, "receiving_records"), 1);
    }
    // 答えの過不足と、聞いた後に直した境
    let refuse: [fn(&mut DraftCommit); 4] = [
        |r| r.year_answer = None,
        |r| r.count_answers.clear(),
        |r| {
            r.count_answers.push(CountAnswer {
                count_id: 999,
                included: true,
            })
        },
        |r| r.year_answer.as_mut().unwrap().cutoff = "12-01".into(),
    ];
    for change in refuse {
        let (_dir, mut db) = setup_test_db();
        let (house, _, mut sent) = answered(&mut db);
        // 聞いた後に店が境を直した
        product_service::update_wholesaler(&db, house, "問屋 A", Some("11-30")).unwrap();
        sent.year_answer.as_mut().unwrap().cutoff = "11-30".into();
        let before = receipt_state(&db);
        let mut req = sent.clone();
        change(&mut req);
        assert!(matches!(
            commit_receiving_draft(&mut db, req),
            Err(BizError::ValidationFailedAt { field, .. }) if field == "receiving_questions"
        ));
        assert_eq!(receipt_state(&db), before);
        let d = get_receiving_draft(&db, "A").unwrap();
        assert_eq!((d.state.as_str(), d.revision), ("editing", 1));
        // 同じ版と同じキーのまま、答えだけを直して押せる
        assert!(
            commit_receiving_draft(&mut db, sent)
                .unwrap()
                .receipt
                .created
        );
        assert_eq!(stock_of(&db, "R"), 5);
        assert_eq!(
            count(
                &db,
                "receiving_items WHERE next_year = 1 AND asked_cutoff = '11-30'"
            ),
            3
        );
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
        "UPDATE instore_code_sequence SET next_no=?1",
        [instore_code_repo::MAX_SERIAL],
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
    assert!(message.contains("使い切りました"), "{message}");
    assert!(message.contains("新商品2行目「青」"), "{message}");
    assert_eq!(receipt_state(&db), before);
    let saved = get_receiving_draft(&db, "A").unwrap();
    assert_eq!((saved.state.as_str(), saved.revision), ("editing", 1));
    assert!(saved.result.is_none());
    assert_eq!(encode(&saved.input).unwrap(), encode(&form.input).unwrap());
    assert!(commit_receiving_draft(&mut db, existing_request()).is_err());
    assert_eq!(get_receiving_draft(&db, "A").unwrap().revision, 1);

    // 失敗で最後の番号も戻っている。残りが無い状態で既存品だけの入庫を試す。
    db.execute(
        "UPDATE instore_code_sequence SET next_no=?1",
        [instore_code_repo::MAX_SERIAL + 1],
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

#[test]
fn test_product_key_req201_new_product_checks_its_jan_like_registration() {
    // REQ-101・201 / 30 §4.3: 入庫の新しい商品も、店内コードと同じ番号の JAN と、見せていない同じ JAN の商品を断る。
    // 先の行で登録した商品と番号も、入庫も残さない
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "R", 0);
    db.execute(
        "UPDATE products SET instore_code = '2401000000010', jan_code = '4901234567894'",
        [],
    )
    .unwrap();
    for (draft, jan_code, reason) in [
        ("A", "2401000000010", "「テスト商品 R」の店内コード"),
        ("B", "4901234567894", "もう一度確認してください"),
    ] {
        let mut form = save(draft);
        let red = form.input.rows[0].new_product.as_mut().unwrap();
        (red.jan_code, red.no_jan) = (String::new(), true);
        form.input.rows[1].new_product.as_mut().unwrap().jan_code = jan_code.into();
        save_receiving_draft(&mut db, form).unwrap();
        let mut req = request();
        req.draft_id = draft.into();
        req.confirmations.clear();
        let before = receipt_state(&db);
        let error = commit_receiving_draft(&mut db, req).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(receipt_state(&db), before);
        assert_eq!(get_receiving_draft(&db, draft).unwrap().state, "editing");
    }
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
    cancel_inventory_record(&mut db, ReferenceType::ReceivingRecord, id).unwrap();
    let before = receipt_state(&db);
    let canceled = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(canceled.result.unwrap().receipt.record_id, id);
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
    assert_eq!(instore_code_repo::next_serial(&db).unwrap(), 1);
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
fn test_draft_req201_count_answers_match_in_any_order() {
    // REQ-201 / D-204・205: 答えの順だけが違う再送には、前の結果を返す。同じ計数への重なった答えは断る
    let (_dir, mut db) = setup_test_db();
    let [r, s] = ["R", "S"].map(|code| {
        create_test_product(&db, code, 2);
        let count_id =
            crate::biz::stock_ledger::test_support::insert_count(&db, code, 5, "2026-12-13", 0);
        CountAnswer {
            count_id,
            included: code == "R",
        }
    });
    let mut form = existing_save();
    let mut other = form.input.rows[0].clone();
    (other.row_id, other.product_code) = ("other".into(), Some("S".into()));
    other.product_name = "テスト商品 S".into();
    form.input.rows.push(other);
    save_receiving_draft(&mut db, form).unwrap();
    let with = |answers: &[&CountAnswer]| DraftCommit {
        count_answers: answers.iter().copied().cloned().collect(),
        ..existing_request()
    };
    let not_r = CountAnswer {
        included: false,
        ..r.clone()
    };
    let before = receipt_state(&db);
    for twice in [&r, &not_r] {
        assert!(matches!(
            commit_receiving_draft(&mut db, with(&[&r, &s, twice])),
            Err(BizError::ValidationFailedAt { field, .. }) if field == "receiving_questions"
        ));
        assert_eq!(receipt_state(&db), before);
    }

    let first = commit_receiving_draft(&mut db, with(&[&s, &r])).unwrap();
    assert!(first.receipt.created);
    let rows = receipt_state(&db);
    let again = commit_receiving_draft(&mut db, with(&[&r, &s])).unwrap();
    assert!(again.receipt.idempotent_replay);
    assert_eq!(again.receipt.record_id, first.receipt.record_id);
    for twice in [&r, &not_r] {
        assert!(matches!(
            commit_receiving_draft(&mut db, with(&[&r, &s, twice])),
            Err(BizError::IdempotencyConflict(_))
        ));
    }
    assert_eq!(receipt_state(&db), rows);
    assert_eq!((stock_of(&db, "R"), stock_of(&db, "S")), (5, 8));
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
            assert_eq!(saved.revision, 3);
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
    // 同じ JAN の色違いには、足した色にも前からの色にも店内コードを付けない（TD-1757）
    assert_eq!(count(&db, "products WHERE instore_code IS NULL"), 3);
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
    assert_eq!(instore_code_repo::next_serial(&db).unwrap(), 1);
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

    // 開いた後に同じ番号の別色が登録された場合も、登録直前の照合で止める。
    let mut req = existing_request();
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
fn test_draft_req201_numeric_product_key_does_not_select_the_product() {
    // REQ-201・103: キーだけに当たる番号では商品が決まらず、選び直しになる
    let (_dir, mut db) = setup_test_db();
    create_test_product(&db, "0012", 0);
    let mut a = existing_save();
    let line = &mut a.input.rows[0];
    line.product_code = Some("0012".into());
    line.product_name = "テスト商品 0012".into();
    line.auto_numbers = vec!["0012".into()];
    save_receiving_draft(&mut db, a).unwrap();
    let d = get_receiving_draft(&db, "A").unwrap();
    assert_eq!(d.review_row_ids.unwrap(), ["R"]);
    let error = commit_receiving_draft(&mut db, existing_request()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains(": 商品「テスト商品 0012」: 番号に一致する商品が変わりました"),
        "{error}"
    );
    assert_eq!(count(&db, "receiving_records"), 0);
}

// ===== 取引先・問屋のまとめと取り消し（30 §4.7.5、REQ-107・108） =====

const PARTNER_TABLES: [&str; 5] = [
    "products",
    "receiving_records",
    "suppliers",
    "wholesalers",
    "receiving_drafts",
];

/// 5 つの表の全部の行。下書きの版だけは、付け替えるたびに進むので外す
fn partner_rows(db: &DbConnection) -> Vec<Vec<Vec<rusqlite::types::Value>>> {
    PARTNER_TABLES
        .iter()
        .map(|table| {
            let columns: String = db
                .query_row(
                    "SELECT group_concat(name) FROM pragma_table_info(?1) WHERE name<>'revision'",
                    [table],
                    |r| r.get(0),
                )
                .unwrap();
            dump(db, &format!("SELECT {columns} FROM {table} ORDER BY 1"))
        })
        .collect()
}

/// 元（1）・先（2）・別（3）・なしを指すメーカー・商品・入庫・下書き
fn partners() -> (tempfile::TempDir, DbConnection) {
    let (dir, mut db) = setup_test_db();
    for (name, cutoff) in [("糸店(旧)", Some("12-20")), ("糸店", None), ("手芸", None)] {
        create_wholesaler(&db, name, cutoff).unwrap();
    }
    for (name, house) in [
        ("甲", Some(1)),
        ("乙", Some(2)),
        ("丙", Some(3)),
        ("丁", None),
    ] {
        create_supplier(&db, name.into(), house).unwrap();
    }
    db.execute_batch(
        "UPDATE suppliers SET updated_at='2026-12-01T09:00:00';
         UPDATE wholesalers SET updated_at='2026-12-01T09:00:00';",
    )
    .unwrap();
    for (i, partner) in [Some(1), Some(2), Some(3), None].into_iter().enumerate() {
        create_test_product(&db, &format!("P{i}"), 0);
        db.execute(
            "UPDATE products SET supplier_id=?1 WHERE product_code=?2",
            rusqlite::params![partner, format!("P{i}")],
        )
        .unwrap();
        let mut form = save(&format!("D{i}"));
        form.input.supplier_id = partner;
        form.input.wholesaler_id = partner;
        // 伝票と行で相手が違う
        form.input.rows[1].new_product.as_mut().unwrap().supplier_id = Some(1);
        save_receiving_draft(&mut db, form).unwrap();
        let mut done = existing_save();
        done.draft_id = format!("E{i}");
        done.input.supplier_id = partner;
        done.input.wholesaler_id = partner;
        done.input.rows[0].product_code = Some(format!("P{i}"));
        done.input.rows[0].product_name = format!("テスト商品 P{i}");
        save_receiving_draft(&mut db, done).unwrap();
        commit_receiving_draft(&mut db, done_request(i)).unwrap();
    }
    (dir, db)
}

/// 全部の書込みが同じミリ秒に終わったことにする
fn same_time(db: &DbConnection) {
    db.execute_batch(
        "UPDATE receiving_drafts SET updated_at='2026-12-01T09:00:00.000';
         CREATE TRIGGER same_time AFTER UPDATE OF updated_at ON receiving_drafts
         BEGIN UPDATE receiving_drafts SET updated_at='2026-12-01T09:00:00.000'
               WHERE draft_id=NEW.draft_id; END;",
    )
    .unwrap();
}

fn done_request(i: usize) -> DraftCommit {
    DraftCommit {
        draft_id: format!("E{i}"),
        idempotency_key: format!("done-{i}"),
        ..existing_request()
    }
}

#[test]
fn test_partner_req107_req108_merge_moves_every_reference_and_undo_restores_them() {
    // REQ-107・108・201 / 30 §4.7.5: 全部の指す所が動き、取り消すと、下書きの版のほかは全部元に戻る
    for kind in [PartnerKind::Supplier, PartnerKind::Wholesaler] {
        let (_dir, mut db) = partners();
        set_receiving_draft_deleted(&mut db, "D0", 1, true).unwrap();
        // 「元」の入庫は取消済み。それも付け替わる
        let done = get_receiving_draft(&db, "E0").unwrap().result.unwrap();
        let id = done.receipt.record_id;
        cancel_inventory_record(&mut db, ReferenceType::ReceivingRecord, id).unwrap();
        let ids = |db: &DbConnection, sql: &str| -> Vec<Option<i64>> {
            let mut stmt = db.prepare(sql).unwrap();
            let rows = stmt.query_map([], |r| r.get(0)).unwrap();
            rows.collect::<Result<_, _>>().unwrap()
        };
        let revisions = |db: &DbConnection| -> Vec<i64> {
            let sql = "SELECT revision FROM receiving_drafts ORDER BY draft_id";
            ids(db, sql).into_iter().flatten().collect()
        };
        let before = partner_rows(&db);
        let old_revisions = revisions(&db);
        merge_partners(&mut db, kind, 1, 2).unwrap();
        // 外部キーの無い下書きも含めて、「元」がどこにも残らない。moved は D0〜D3・E0〜E3 で付け替わる所の数
        let (key, other, moved) = match kind {
            PartnerKind::Supplier => (
                "supplier_id",
                PartnerKind::Wholesaler,
                [2, 1, 1, 1, 1, 0, 0, 0],
            ),
            PartnerKind::Wholesaler => (
                "wholesaler_id",
                PartnerKind::Supplier,
                [1, 0, 0, 0, 1, 0, 0, 0],
            ),
        };
        // 下書きの版は、付け替えた数だけ進む
        let advanced = |times: i64| -> Vec<i64> {
            let pairs = old_revisions.iter().zip(moved);
            pairs.map(|(old, places)| old + places * times).collect()
        };
        assert_eq!(revisions(&db), advanced(1));
        let expected = [Some(2), Some(2), Some(3), None];
        assert_eq!(
            ids(
                &db,
                &format!("SELECT {key} FROM receiving_records ORDER BY id")
            ),
            expected
        );
        assert_eq!(
            ids(
                &db,
                &format!(
                "SELECT json_extract(payload,'$.{key}') FROM receiving_drafts ORDER BY draft_id"
            )
            ),
            [expected, expected].concat()
        );
        match kind {
            PartnerKind::Supplier => {
                assert_eq!(
                    ids(&db, "SELECT supplier_id FROM products WHERE product_code LIKE 'P%' ORDER BY product_code"),
                    expected
                );
                let d2 = get_receiving_draft(&db, "D2").unwrap().input;
                assert_eq!(d2.supplier_id, Some(3));
                assert_eq!(
                    d2.rows[1].new_product.as_ref().unwrap().supplier_id,
                    Some(2)
                );
                // 同じ番号の問屋には触れない（締め日を引き継がない）
                assert_eq!(partner_rows(&db)[3], before[3]);
            }
            PartnerKind::Wholesaler => assert_eq!(
                ids(
                    &db,
                    "SELECT default_wholesaler_id FROM suppliers ORDER BY id"
                ),
                expected
            ),
        }
        // 開いたままの古い版では、消えた相手を書き戻せない
        let mut stale = save("D3");
        stale.revision = 1;
        stale.input.supplier_id = Some(1);
        if matches!(kind, PartnerKind::Supplier) {
            assert!(save_receiving_draft(&mut db, stale).is_err());
        }
        // 済んだ確定の再送は、まとめの後も前の結果を返す
        assert!(
            commit_receiving_draft(&mut db, done_request(0))
                .unwrap()
                .receipt
                .idempotent_replay
        );

        undo_partner_merge(&mut db).unwrap();
        assert_eq!(partner_rows(&db), before);
        assert_eq!(revisions(&db), advanced(2));
        assert!(
            commit_receiving_draft(&mut db, done_request(0))
                .unwrap()
                .receipt
                .idempotent_replay
        );
        // 2 度目と、もっと前のまとめは戻さない
        let refuses = |db: &mut DbConnection| matches!(undo_partner_merge(db), Err(BizError::ValidationFailed(m)) if m.contains("取り消せる統合がありません"));
        assert!(refuses(&mut db));
        assert_eq!(partner_rows(&db), before);
        merge_partners(&mut db, kind, 1, 2).unwrap();
        let first = partner_rows(&db);
        merge_partners(&mut db, other, 1, 2).unwrap();
        undo_partner_merge(&mut db).unwrap();
        assert_eq!(partner_rows(&db), first);
        assert!(refuses(&mut db));
        assert_eq!(partner_rows(&db), first);
    }
}

#[test]
fn test_partner_req107_req201_draft_commits_to_the_remaining_partner() {
    // REQ-107・201 / 30 §4.7.5: 途中の仕入れは、まとめた後もそのまま在庫に入る。最終保存日時では見分けない
    for kind in [PartnerKind::Supplier, PartnerKind::Wholesaler] {
        let (_dir, mut db) = partners();
        same_time(&db);
        merge_partners(&mut db, kind, 1, 2).unwrap();
        let d = get_receiving_draft(&db, "D0").unwrap();
        let mut req = request();
        req.draft_id = "D0".into();
        req.revision = d.revision;
        let id = commit_receiving_draft(&mut db, req)
            .unwrap()
            .receipt
            .record_id;
        // 後で確定した分は、取り消しても入庫と下書きの両方が残した側のまま
        undo_partner_merge(&mut db).unwrap();
        let draft = get_receiving_draft(&db, "D0").unwrap().input;
        let draft = (draft.supplier_id.unwrap(), draft.wholesaler_id.unwrap());
        let partner: (i64, i64) = db
            .query_row(
                "SELECT supplier_id, wholesaler_id FROM receiving_records WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(draft, partner);
        match kind {
            PartnerKind::Supplier => assert_eq!(partner, (2, 1)),
            PartnerKind::Wholesaler => assert_eq!(partner, (1, 2)),
        }
    }
}

#[test]
fn test_partner_req107_undo_skips_other_partner_logs() {
    // REQ-107・108 / 30 §4.7.5: 統合の後に足す・替えるをしても、取り消すのはその統合。もっと前の統合は動かない
    let (_dir, mut db) = partners();
    merge_partners(&mut db, PartnerKind::Supplier, 4, 3).unwrap();
    merge_partners(&mut db, PartnerKind::Supplier, 1, 2).unwrap();
    let house = create_wholesaler(&db, "東", None).unwrap().id;
    product_service::update_wholesaler(&db, house, "東店", Some("12-31")).unwrap();
    create_supplier(&db, "戊".into(), Some(house)).unwrap();
    set_supplier_default_wholesaler(&db, 3, Some(house)).unwrap();
    undo_partner_merge(&mut db).unwrap();
    let makers: Vec<_> = list_suppliers_with_usage(&db)
        .unwrap()
        .into_iter()
        .map(|s| (s.id, s.default_wholesaler_id))
        .collect();
    assert_eq!(makers.len(), 4);
    assert!(makers.contains(&(1, Some(1))) && makers.contains(&(3, Some(house))));
    set_supplier_default_wholesaler(&db, 3, None).unwrap();
    assert!(matches!(
        undo_partner_merge(&mut db),
        Err(BizError::ValidationFailed(_))
    ));
}

#[test]
fn test_partner_req107_undo_keeps_what_changed_after_the_merge() {
    // REQ-107 / 30 §4.7.5: 後で別の相手に替えた商品は動かさない。名前が使われていれば何も変えずに断る
    let (_dir, mut db) = partners();
    merge_partners(&mut db, PartnerKind::Supplier, 1, 2).unwrap();
    db.execute(
        "UPDATE products SET supplier_id=3 WHERE product_code='P0'",
        [],
    )
    .unwrap();
    create_supplier(&db, "甲".into(), None).unwrap();
    let before = partner_rows(&db);
    assert!(
        matches!(undo_partner_merge(&mut db), Err(BizError::ValidationFailed(m)) if m.contains("名前"))
    );
    assert_eq!(partner_rows(&db), before);
    rename_supplier(&mut db, 5, "戊".into()).unwrap();
    undo_partner_merge(&mut db).unwrap();
    let supplier: i64 = db
        .query_row(
            "SELECT supplier_id FROM products WHERE product_code='P0'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(supplier, 3);
}

#[test]
fn test_partner_req107_req108_failure_changes_nothing() {
    // REQ-107・108 / 30 §4.7.5: 下書きか操作ログの書込みに失敗したら、まとめも取り消しも全部戻る
    for undo in [false, true] {
        for trigger in [
            "INSERT ON operation_logs",
            "UPDATE ON receiving_drafts WHEN OLD.draft_id='E0'",
        ] {
            let (_dir, mut db) = partners();
            if undo {
                merge_partners(&mut db, PartnerKind::Wholesaler, 1, 2).unwrap();
            }
            let before = partner_rows(&db);
            db.execute_batch(&format!(
                "CREATE TRIGGER fail BEFORE {trigger} BEGIN SELECT RAISE(ABORT,'fail'); END;"
            ))
            .unwrap();
            let result = if undo {
                undo_partner_merge(&mut db)
            } else {
                merge_partners(&mut db, PartnerKind::Wholesaler, 1, 2)
            };
            assert!(
                matches!(result, Err(BizError::DatabaseError(_))),
                "{undo} {trigger}"
            );
            assert_eq!(partner_rows(&db), before);
        }
    }
}

#[test]
fn test_partner_req107_unreadable_draft_does_not_stop_the_merge() {
    // REQ-107 / 30 §4.7.5: JSON として読めない下書きは変えずに飛ばす
    let (_dir, mut db) = partners();
    db.execute(
        "UPDATE receiving_drafts SET payload='{壊' WHERE draft_id='D1'",
        [],
    )
    .unwrap();
    merge_partners(&mut db, PartnerKind::Supplier, 1, 2).unwrap();
    let payload: String = db
        .query_row(
            "SELECT payload FROM receiving_drafts WHERE draft_id='D1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(payload, "{壊");
    assert_eq!(
        get_receiving_draft(&db, "D0").unwrap().input.supplier_id,
        Some(2)
    );
}

#[test]
fn test_partner_req107_default_wholesaler_is_one_or_none() {
    // REQ-107 / 30 §4.7.6: いつもの問屋は 1 つか直接。無い問屋と無いメーカーは NotFound
    let (_dir, db) = partners();
    for (supplier, house, ok, first) in [
        (1, Some(3), true, Some(3)),
        (1, None, true, None),
        (1, Some(9), false, None),
        (9, None, false, None),
    ] {
        match set_supplier_default_wholesaler(&db, supplier, house) {
            Ok(()) => assert!(ok),
            Err(BizError::NotFound(_)) => assert!(!ok),
            other => panic!("{other:?}"),
        }
        // 断った後も、前に保存した問屋のまま
        let houses: Vec<_> = list_suppliers_with_usage(&db)
            .unwrap()
            .iter()
            .map(|s| (s.id, s.default_wholesaler_id))
            .collect();
        assert!(houses.contains(&(1, first)) && houses.contains(&(2, Some(2))));
    }
}

#[test]
fn test_partner_req107_undo_leaves_drafts_saved_after_the_merge() {
    // REQ-107・201 / 30 §4.7.5: 後で行を消して保存した下書きで、別の行のメーカーを替えない
    let (_dir, mut db) = partners();
    // 1 行目は「元」、2 行目は初めから「先」
    let mut form = save("X");
    for (row, supplier) in form.input.rows.iter_mut().zip([1, 2]) {
        row.new_product.as_mut().unwrap().supplier_id = Some(supplier);
    }
    save_receiving_draft(&mut db, form).unwrap();
    same_time(&db);
    merge_partners(&mut db, PartnerKind::Supplier, 1, 2).unwrap();
    let opened = get_receiving_draft(&db, "X").unwrap();
    let mut form = DraftSave {
        draft_id: "X".into(),
        revision: opened.revision,
        input: opened.input,
    };
    form.input.rows.remove(0);
    save_receiving_draft(&mut db, form).unwrap();
    undo_partner_merge(&mut db).unwrap();
    let rows = get_receiving_draft(&db, "X").unwrap().input.rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].new_product.as_ref().unwrap().supplier_id, Some(2));
}

#[test]
fn test_partner_req106_adding_a_known_name_keeps_its_wholesaler() {
    // REQ-106・107 / 30 §4.7.2: もうある名前で足しても、いつもの問屋は替わらない
    let (_dir, db) = partners();
    let supplier = create_supplier(&db, " 甲 ".into(), Some(2)).unwrap();
    assert_eq!(supplier.id, 1);
    let new = create_supplier(&db, "戊".into(), Some(2)).unwrap();
    assert!(matches!(
        create_supplier(&db, "己".into(), Some(9)),
        Err(BizError::NotFound(_))
    ));
    let saved: Vec<_> = list_suppliers_with_usage(&db)
        .unwrap()
        .iter()
        .map(|s| (s.id, s.default_wholesaler_id))
        .collect();
    assert_eq!(saved.len(), 5);
    assert!(saved.contains(&(1, Some(1))) && saved.contains(&(new.id, Some(2))));
}
