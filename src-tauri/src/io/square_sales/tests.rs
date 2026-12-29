//! 訳と、読む範囲の試験（28、SPEC-SQR-D1〜D5）。期待の値は、訳の関数を使わずに書く

use super::fake::*;
use super::*;
use crate::io::register_document::{
    Direction, DocumentBody, LineBody, MoneyState, OriginalLine, PaymentBody, PaymentMethod,
    RefundBody, RegisterUnit, SaleBody, SaleState,
};

const NOON: &str = "2026-12-22T03:00:00.000Z";
const START: &str = "2026-12-01T00:00:00Z";

fn noon() -> DateTime<Utc> {
    utc(NOON)
}

fn handed(uid: &str, item: &str, yen: i64) -> LineBody {
    LineBody {
        line_id: uid.to_string(),
        direction: Direction::HandedOver,
        original: None,
        item_id: Some(item.to_string()),
        name: "赤い糸 通常".to_string(),
        jan: None,
        quantity: "1".to_string(),
        unit: RegisterUnit::Count,
        amount_yen: yen,
        discount_yen: 0,
    }
}

fn gave_back(line_id: &str, item: &str, yen: i64, sale: &str, line: &str) -> LineBody {
    LineBody {
        direction: Direction::Returned,
        original: Some(OriginalLine {
            sale_id: sale.to_string(),
            line_id: Some(line.to_string()),
        }),
        ..handed(line_id, item, yen)
    }
}

/// 金額だけの行。商品の番号も名も無い
fn only_money(line: LineBody) -> LineBody {
    LineBody {
        item_id: None,
        name: String::new(),
        ..line
    }
}

fn sale_of(id: &str, lines: Vec<LineBody>) -> RegisterDocument {
    RegisterDocument {
        external_id: id.to_string(),
        version: Some(4),
        updated_at: NOON.to_string(),
        body: DocumentBody::Sale(SaleBody {
            state: SaleState::Completed,
            completed_at: Some(NOON.to_string()),
            late_entry: false,
            lines,
        }),
    }
}

fn money_of(id: &str, body: DocumentBody) -> RegisterDocument {
    RegisterDocument {
        external_id: id.to_string(),
        version: None,
        updated_at: NOON.to_string(),
        body,
    }
}

fn paid(edit: impl FnOnce(&mut PaymentBody)) -> RegisterDocument {
    let mut body = PaymentBody {
        state: MoneyState::Settled,
        created_at: NOON.to_string(),
        sale_id: Some("O".to_string()),
        amount_yen: 150,
        method: Some(PaymentMethod::Cash),
        offline: false,
        device_at: None,
    };
    edit(&mut body);
    money_of("P", DocumentBody::Payment(body))
}

fn refunded(edit: impl FnOnce(&mut RefundBody)) -> RegisterDocument {
    let mut body = RefundBody {
        state: MoneyState::Settled,
        created_at: NOON.to_string(),
        sale_id: Some("R".to_string()),
        amount_yen: 20,
        method: Some(PaymentMethod::Cash),
    };
    edit(&mut body);
    money_of("F", DocumentBody::Refund(body))
}

fn sold(edit: impl FnOnce(&mut RegisterDocument, &mut SaleBody)) -> RegisterDocument {
    let mut doc = sale_of("O", vec![handed("a", "RED", 100)]);
    let DocumentBody::Sale(mut body) = doc.body.clone() else {
        unreachable!()
    };
    edit(&mut doc, &mut body);
    RegisterDocument {
        body: DocumentBody::Sale(body),
        ..doc
    }
}

/// 基の記録に欄を重ねて訳し、期待と比べる
fn check(
    kind: Kind,
    base: &Value,
    cases: Vec<(&str, Value, Result<RegisterDocument, &'static str>)>,
) {
    for (name, fields, want) in cases {
        let record = with(base.clone(), fields);
        let got = translate::document(kind, id_of(&record), &record);
        assert_eq!(got, want, "{name}");
    }
}

/// 日時と額の、読めない書き方
fn bad_times() -> [Value; 4] {
    ["", "2026-12-22", "きのう", "2026-02-30T03:00:00Z"].map(Value::from)
}

fn bad_money() -> [Value; 6] {
    [
        json!(100),
        json!({ "currency": "JPY" }),
        json!({ "amount": 100 }),
        json!({ "amount": 100, "currency": "USD" }),
        json!({ "amount": -1, "currency": "JPY" }),
        json!({ "amount": 1.5, "currency": "JPY" }),
    ]
}

#[test]
fn test_square_sales_req401_translates_every_field() {
    // REQ-401 / SPEC-SQR-D3・D5: 表の全部の行と「無いとき」。税を足さず、割引を 2 度引かない
    let unit = |unit: Value| json!({ "measurement_unit": unit, "precision": 2 });
    let state = |to: SaleState| {
        Ok(sold(|_, sale| {
            sale.state = to;
            sale.completed_at = None;
        }))
    };

    // 会計
    let base = order("O", noon(), vec![line("a", "RED", 100)], vec![]);
    check(
        Kind::Order,
        &base,
        vec![
            ("そのまま", json!({}), Ok(sold(|_, _| ()))),
            (
                "版が無い",
                json!({ "version": null }),
                Ok(sold(|doc, _| doc.version = None)),
            ),
            (
                "更新時刻と閉じた時刻が違う",
                json!({ "updated_at": "2026-12-23T03:00:00.123Z", "closed_at": "2026-12-21T03:00:00Z" }),
                Ok(sold(|doc, sale| {
                    doc.updated_at = "2026-12-23T03:00:00.123Z".to_string();
                    sale.completed_at = Some("2026-12-21T03:00:00Z".to_string());
                })),
            ),
            (
                "取消",
                json!({ "state": "CANCELED" }),
                state(SaleState::Canceled),
            ),
            ("未完了", json!({ "state": "OPEN" }), state(SaleState::Open)),
            (
                "下書き",
                json!({ "state": "DRAFT" }),
                state(SaleState::Open),
            ),
            (
                "未完了なら、閉じた時刻が無くてよい",
                json!({ "state": "OPEN", "closed_at": null }),
                state(SaleState::Open),
            ),
            (
                "行が無い",
                json!({ "line_items": null }),
                Ok(sold(|_, sale| sale.lines.clear())),
            ),
            (
                "更新時刻が無い",
                json!({ "updated_at": null }),
                Err("updated_at"),
            ),
            ("状態が無い", json!({ "state": null }), Err("state")),
            ("知らない状態", json!({ "state": "DONE" }), Err("state")),
            (
                "完了の時刻が無い",
                json!({ "closed_at": null }),
                Err("closed_at"),
            ),
            (
                "店舗が無い",
                json!({ "location_id": null }),
                Err("location_id"),
            ),
            ("版が数でない", json!({ "version": "4" }), Err("version")),
            (
                "行が一覧でない",
                json!({ "line_items": {} }),
                Err("line_items"),
            ),
            (
                "返品が一覧でない",
                json!({ "returns": "x" }),
                Err("returns"),
            ),
            (
                "行の番号が重なる",
                json!({ "line_items": [line("a", "RED", 1), line("a", "BLUE", 1)] }),
                Err("uid"),
            ),
        ],
    );
    for bad in bad_times() {
        let cases = vec![
            ("更新時刻", json!({ "updated_at": bad }), Err("updated_at")),
            ("閉じた時刻", json!({ "closed_at": bad }), Err("closed_at")),
        ];
        check(Kind::Order, &base, cases);
    }

    // 渡した行
    let in_order = |line: Value| order("O", noon(), vec![line], vec![]);
    let one_line = |edit: fn(&mut LineBody)| Ok(sold(|_, sale| edit(&mut sale.lines[0])));
    let named = |name: &'static str| {
        Ok(sold(|_, sale| {
            sale.lines[0].item_id = None;
            sale.lines[0].name = name.to_string();
        }))
    };
    let in_unit = |name: &'static str| {
        Ok(sold(|_, sale| {
            sale.lines[0].unit = RegisterUnit::Other(name.to_string());
        }))
    };
    let lines = vec![
        (
            "割引の後の額と、割引",
            json!({ "total_money": money(90), "total_discount_money": money(10) }),
            one_line(|line| (line.amount_yen, line.discount_yen) = (90, 10)),
        ),
        (
            "割引の欄が無い",
            json!({ "total_discount_money": null }),
            one_line(|_| ()),
        ),
        (
            "数量は文字のまま",
            json!({ "quantity": "2.50" }),
            one_line(|line| line.quantity = "2.50".to_string()),
        ),
        (
            "商品を選んだ行の note は読まない",
            json!({ "note": "ひみつ" }),
            one_line(|_| ()),
        ),
        (
            "色の名が無い",
            json!({ "variation_name": null }),
            one_line(|line| line.name = "赤い糸".to_string()),
        ),
        (
            "名が無い",
            json!({ "name": null, "variation_name": null }),
            one_line(|line| line.name.clear()),
        ),
        (
            "商品を選ばない行の、メモ",
            json!({ "catalog_object_id": null, "note": "毛糸 3 玉" }),
            named("毛糸 3 玉"),
        ),
        (
            "メモが無ければ、名",
            json!({ "catalog_object_id": null }),
            named("赤い糸"),
        ),
        (
            "どちらも無い",
            json!({ "catalog_object_id": null, "name": null }),
            named(""),
        ),
        (
            "m",
            json!({ "quantity_unit": unit(json!({ "type": "TYPE_LENGTH", "length_unit": "METRIC_METER" })) }),
            one_line(|line| line.unit = RegisterUnit::Meter),
        ),
        (
            "m でない長さ",
            json!({ "quantity_unit": unit(json!({ "length_unit": "METRIC_CENTIMETER" })) }),
            in_unit("METRIC_CENTIMETER"),
        ),
        (
            "重さ",
            json!({ "quantity_unit": unit(json!({ "weight_unit": "METRIC_GRAM" })) }),
            in_unit("METRIC_GRAM"),
        ),
        (
            "店が作った単位",
            json!({ "quantity_unit": unit(json!({ "custom_unit": { "name": "玉" } })) }),
            in_unit("玉"),
        ),
        (
            "単位の欄はあるが、中に無い",
            json!({ "quantity_unit": { "precision": 2 } }),
            one_line(|_| ()),
        ),
        ("番号が無い", json!({ "uid": null }), Err("uid")),
        ("番号が空", json!({ "uid": "" }), Err("uid")),
        (
            "商品の番号が空",
            json!({ "catalog_object_id": "" }),
            Err("catalog_object_id"),
        ),
        ("数量が無い", json!({ "quantity": null }), Err("quantity")),
        ("数量が数", json!({ "quantity": 1 }), Err("quantity")),
        (
            "額が無い",
            json!({ "total_money": null }),
            Err("total_money"),
        ),
    ];
    for (name, fields, want) in lines {
        let record = in_order(with(line("a", "RED", 100), fields));
        check(Kind::Order, &record, vec![(name, json!({}), want)]);
    }
    for bad in bad_money() {
        for name in ["total_money", "total_discount_money"] {
            let record = in_order(with(line("a", "RED", 100), json!({ name: bad })));
            check(Kind::Order, &record, vec![(name, json!({}), Err(name))]);
        }
    }

    // 戻った行。別々の返品の、同じ番号の行
    let twice = json!({ "returns": [
        returns("r1", "S", vec![with(back("a", "RED", 100, "s1"), json!({ "note": "ひみつ" }))]),
        returns("r2", "T", vec![meter(back("a", "CLOTH", 200, "t1"), "0.5")]),
    ] });
    let mut cloth = gave_back(r#"["r2","a"]"#, "CLOTH", 200, "T", "t1");
    (cloth.unit, cloth.quantity) = (RegisterUnit::Meter, "0.5".to_string());
    let red = gave_back(r#"["r1","a"]"#, "RED", 100, "S", "s1");
    let want = sale_of("O", vec![handed("a", "RED", 100), red, cloth]);
    check(
        Kind::Order,
        &base,
        vec![
            ("渡した行と、2 つの返品", twice, Ok(want)),
            (
                "返品の番号が無い",
                json!({ "returns": [with(returns("r", "S", vec![back("a", "RED", 1, "s")]), json!({ "uid": null }))] }),
                Err("uid"),
            ),
            (
                "戻った行が無い返品",
                json!({ "returns": [{ "uid": "r", "source_order_id": "S" }] }),
                Ok(sold(|_, _| ())),
            ),
        ],
    );

    // 支払い
    let base = with(
        payment("P", "O", 100, noon()),
        json!({ "total_money": money(150), "tip_money": money(50) }),
    );
    let by = |method: Option<PaymentMethod>| Ok(paid(|payment| payment.method = method));
    let word = |word: &str| Some(PaymentMethod::Other(word.to_string()));
    let external =
        |details: Value| json!({ "source_type": "EXTERNAL", "external_details": details });
    let wallet = |details: Value| json!({ "source_type": "WALLET", "wallet_details": details });
    let is = |state: MoneyState| Ok(paid(|payment| payment.state = state));
    let device_at = "2026-12-22T02:55:00.000Z";
    check(
        Kind::Payment,
        &base,
        vec![
            ("チップを含む総額", json!({}), Ok(paid(|_| ()))),
            ("版は読まない", json!({ "version": 9 }), Ok(paid(|_| ()))),
            (
                "承認ずみ",
                json!({ "status": "APPROVED" }),
                is(MoneyState::Pending),
            ),
            (
                "処理中",
                json!({ "status": "PENDING" }),
                is(MoneyState::Pending),
            ),
            (
                "取消",
                json!({ "status": "CANCELED" }),
                is(MoneyState::Failed),
            ),
            (
                "失敗",
                json!({ "status": "FAILED" }),
                is(MoneyState::Failed),
            ),
            (
                "カード",
                json!({ "source_type": "CARD" }),
                by(Some(PaymentMethod::Card)),
            ),
            (
                "商品券",
                external(json!({ "type": "OTHER_GIFT_CARD" })),
                by(Some(PaymentMethod::Voucher)),
            ),
            (
                "ほかの種類",
                external(json!({ "type": "CHECK" })),
                by(word("CHECK")),
            ),
            ("種類が無い", external(json!({})), by(None)),
            ("種類の欄ごと無い", external(json!(null)), by(None)),
            (
                "電子マネー",
                json!({ "source_type": "FELICA" }),
                by(word("FELICA")),
            ),
            (
                "PayPay",
                wallet(json!({ "status": "CAPTURED", "brand": "PAYPAY" })),
                by(word("PAYPAY")),
            ),
            (
                "ほかの財布",
                wallet(json!({ "brand": "RAKUTEN_PAY" })),
                by(word("RAKUTEN_PAY")),
            ),
            ("財布の名が無い", wallet(json!({})), by(word("WALLET"))),
            ("財布の欄ごと無い", wallet(json!(null)), by(word("WALLET"))),
            ("財布の名が数", wallet(json!({ "brand": 1 })), Err("brand")),
            ("財布の名が空", wallet(json!({ "brand": "" })), Err("brand")),
            ("支払方法が無い", json!({ "source_type": null }), by(None)),
            (
                "オフライン",
                offline(json!({}), device_at),
                Ok(paid(|payment| {
                    payment.offline = true;
                    payment.device_at = Some(device_at.to_string());
                })),
            ),
            (
                "オフラインで、端末の時刻が無い",
                json!({ "is_offline_payment": true }),
                Ok(paid(|payment| payment.offline = true)),
            ),
            (
                "注文の番号が無い",
                json!({ "order_id": null }),
                Err("order_id"),
            ),
            ("状態が無い", json!({ "status": null }), Err("status")),
            ("知らない状態", json!({ "status": "DONE" }), Err("status")),
            (
                "額が無い",
                json!({ "total_money": null }),
                Err("total_money"),
            ),
            (
                "作った時刻が無い",
                json!({ "created_at": null }),
                Err("created_at"),
            ),
            (
                "更新時刻が無い",
                json!({ "updated_at": null }),
                Err("updated_at"),
            ),
            (
                "オフラインの印が文字",
                json!({ "is_offline_payment": "true" }),
                Err("is_offline_payment"),
            ),
        ],
    );
    for bad in bad_times() {
        let cases = vec![
            (
                "作った時刻",
                json!({ "created_at": bad }),
                Err("created_at"),
            ),
            (
                "端末の時刻",
                offline(json!({}), bad.as_str().unwrap()),
                Err("client_created_at"),
            ),
        ];
        check(Kind::Payment, &base, cases);
    }
    for bad in bad_money() {
        check(
            Kind::Payment,
            &base,
            vec![("額", json!({ "total_money": bad }), Err("total_money"))],
        );
    }

    // 返金
    let base = refund("F", "R", 20, noon());
    let by = |method: Option<PaymentMethod>| Ok(refunded(|refund| refund.method = method));
    let external =
        |details: Value| json!({ "destination_type": "EXTERNAL", "destination_details": details });
    let is = |state: MoneyState| Ok(refunded(|refund| refund.state = state));
    check(
        Kind::Refund,
        &base,
        vec![
            ("そのまま", json!({}), Ok(refunded(|_| ()))),
            (
                "処理中",
                json!({ "status": "PENDING" }),
                is(MoneyState::Pending),
            ),
            (
                "拒否",
                json!({ "status": "REJECTED" }),
                is(MoneyState::Failed),
            ),
            (
                "失敗",
                json!({ "status": "FAILED" }),
                is(MoneyState::Failed),
            ),
            (
                "カード",
                json!({ "destination_type": "CARD" }),
                by(Some(PaymentMethod::Card)),
            ),
            (
                "商品券",
                external(json!({ "external_details": { "type": "OTHER_GIFT_CARD" } })),
                by(Some(PaymentMethod::Voucher)),
            ),
            ("種類が無い", external(json!(null)), by(None)),
            (
                "財布。返金の詳細に、財布の名の欄は無い",
                json!({ "destination_type": "WALLET" }),
                by(word("WALLET")),
            ),
            (
                "支払方法が無い",
                json!({ "destination_type": null }),
                by(None),
            ),
            (
                "注文の番号が無い",
                json!({ "order_id": null }),
                Ok(refunded(|refund| refund.sale_id = None)),
            ),
            ("状態が無い", json!({ "status": null }), Err("status")),
            (
                "知らない状態",
                json!({ "status": "APPROVED" }),
                Err("status"),
            ),
            (
                "額が無い",
                json!({ "amount_money": null }),
                Err("amount_money"),
            ),
            (
                "作った時刻が無い",
                json!({ "created_at": null }),
                Err("created_at"),
            ),
            (
                "更新時刻が無い",
                json!({ "updated_at": null }),
                Err("updated_at"),
            ),
        ],
    );
    for bad in bad_money() {
        check(
            Kind::Refund,
            &base,
            vec![("額", json!({ "amount_money": bad }), Err("amount_money"))],
        );
    }

    // どの欄も、在って null なら「無い」と読まない。訳が読む欄の全部
    let every_order = order(
        "O",
        noon(),
        vec![
            meter(line("a", "CLOTH", 100), "0.5"),
            with(line("b", "", 100), json!({ "note": "毛糸" })),
            with(
                line("c", "RED", 100),
                json!({ "quantity_unit": unit(json!({ "custom_unit": { "name": "玉" } })) }),
            ),
        ],
        vec![returns(
            "r",
            "S",
            vec![back("d", "RED", 100, "s"), back("e", "", 100, "")],
        )],
    );
    let every_payment = offline(gift_card(payment("P", "O", 100, noon())), device_at);
    let wallet_payment = with(
        payment("P", "O", 100, noon()),
        wallet(json!({ "brand": "PAYPAY" })),
    );
    let every_refund = with(
        refund("F", "R", 20, noon()),
        external(json!({ "external_details": { "type": "OTHER_GIFT_CARD" } })),
    );
    let mut passed = Vec::new();
    for (kind, record, places) in [
        (
            Kind::Order,
            every_order,
            "version updated_at state closed_at location_id line_items line_items/0
            line_items/0/uid line_items/0/catalog_object_id line_items/0/name
            line_items/0/variation_name line_items/0/quantity line_items/0/quantity_unit
            line_items/0/quantity_unit/measurement_unit
            line_items/0/quantity_unit/measurement_unit/length_unit line_items/0/total_money
            line_items/0/total_discount_money line_items/1/note
            line_items/2/quantity_unit/measurement_unit/custom_unit
            line_items/2/quantity_unit/measurement_unit/custom_unit/name
            returns returns/0 returns/0/uid returns/0/source_order_id returns/0/return_line_items
            returns/0/return_line_items/0 returns/0/return_line_items/0/source_line_item_uid
            returns/0/return_line_items/1/item_type",
        ),
        (
            Kind::Payment,
            every_payment,
            "updated_at status created_at order_id total_money source_type external_details
            external_details/type is_offline_payment offline_payment_details
            offline_payment_details/client_created_at",
        ),
        (
            Kind::Payment,
            wallet_payment,
            "wallet_details wallet_details/brand",
        ),
        (
            Kind::Refund,
            every_refund,
            "updated_at status created_at order_id amount_money destination_type
            destination_details destination_details/external_details
            destination_details/external_details/type",
        ),
    ] {
        assert!(translate::document(kind, "X", &record).is_ok());
        for place in places.split_whitespace() {
            let mut record = record.clone();
            *record.pointer_mut(&format!("/{place}")).unwrap() = Value::Null;
            if translate::document(kind, "X", &record).is_ok() {
                passed.push(format!("{} {place}", kind.name()));
            }
        }
    }
    assert_eq!(passed, Vec::<String>::new());

    // 使わない欄は、null でも読まない
    let mut memo = with(line("a", "", 100), json!({ "note": "毛糸 3 玉" }));
    (memo["name"], memo["variation_name"]) = (Value::Null, Value::Null);
    let cases = vec![("メモの行の、名と色の名", json!({}), named("毛糸 3 玉"))];
    check(Kind::Order, &in_order(memo), cases);
    // 戻った行の種類は、元の番号が欠けて、商品の番号でも決まらないときだけ使う
    let mut known = back("b", "RED", 100, "s1");
    known["item_type"] = Value::Null;
    let mut only_item = back("c", "RED", 100, "");
    only_item["item_type"] = Value::Null;
    let nowhere = with(
        returns("r2", "", vec![only_item]),
        json!({ "source_order_id": null }),
    );
    let record = order(
        "O",
        noon(),
        vec![],
        vec![returns("r1", "S", vec![known]), nowhere],
    );
    let want = sale_of(
        "O",
        vec![
            gave_back(r#"["r1","b"]"#, "RED", 100, "S", "s1"),
            LineBody {
                original: None,
                ..gave_back(r#"["r2","c"]"#, "RED", 100, "", "")
            },
        ],
    );
    let cases = vec![("戻った行の種類", json!({}), Ok(want))];
    check(Kind::Order, &record, cases);
}

#[test]
fn test_square_sales_req401_cases() {
    // REQ-401 / SPEC-SQR-D3: 場合ごとに渡すもの。片方だけの参照と、何も分からない品の返品は読めない
    let made = |lines, returns| order("O", noon(), lines, returns);
    let back_from =
        |source: &str, line: Value| made(vec![], vec![returns("r", source, vec![line])]);
    let back_id = r#"["r","b"]"#;
    let only_sale = |line: LineBody| LineBody {
        original: Some(OriginalLine {
            sale_id: "S".to_string(),
            line_id: None,
        }),
        ..line
    };
    let plain = |line: LineBody| LineBody {
        original: None,
        ..line
    };
    let red_back = || gave_back(back_id, "RED", 500, "S", "s1");
    let nowhere = |line: Value| {
        let one = with(
            returns("r", "", vec![line]),
            json!({ "source_order_id": null }),
        );
        made(vec![], vec![one])
    };
    let mut null_memo = back("b", "", 20, "");
    null_memo["note"] = Value::Null;
    let discount = |yen, off| {
        with(
            line("a", "RED", yen),
            json!({ "total_discount_money": money(off) }),
        )
    };
    let lines = |lines: Vec<LineBody>| Ok(sale_of("O", lines));
    let one = |edit: fn(&mut LineBody)| {
        let mut line = handed("a", "RED", 100);
        edit(&mut line);
        Ok(sale_of("O", vec![line]))
    };
    let cases = [
        (
            "交換",
            made(
                vec![line("a", "BLUE", 700)],
                vec![returns("r", "S", vec![back("b", "RED", 500, "s1")])],
            ),
            lines(vec![handed("a", "BLUE", 700), red_back()]),
        ),
        (
            "0 円の交換",
            made(
                vec![line("a", "BLUE", 500)],
                vec![returns("r", "S", vec![back("b", "RED", 500, "s1")])],
            ),
            lines(vec![handed("a", "BLUE", 500), red_back()]),
        ),
        (
            "金額だけの返金。メモは読まない",
            back_from(
                "S",
                with(back("b", "", 20, ""), json!({ "note": "ひみつ" })),
            ),
            lines(vec![only_sale(only_money(gave_back(
                back_id, "", 20, "S", "",
            )))]),
        ),
        (
            "金額だけの返金。メモが null でも読まない",
            back_from("S", null_memo),
            lines(vec![only_sale(only_money(gave_back(
                back_id, "", 20, "S", "",
            )))]),
        ),
        (
            "値段の調整",
            made(vec![discount(100, 0)], vec![]),
            one(|_| ()),
        ),
        (
            "登録した割引",
            made(vec![discount(108, 12)], vec![]),
            one(|line| (line.amount_yen, line.discount_yen) = (108, 12)),
        ),
        (
            "単位の無い小数",
            made(
                vec![with(line("a", "RED", 100), json!({ "quantity": "1.5" }))],
                vec![],
            ),
            one(|line| line.quantity = "1.5".to_string()),
        ),
        (
            "店に無い品",
            made(vec![line("a", "NEW", 100)], vec![]),
            one(|line| line.item_id = Some("NEW".to_string())),
        ),
        (
            "元の番号がどちらも無く、商品の番号は在る返品",
            nowhere(back("b", "RED", 500, "")),
            lines(vec![plain(red_back())]),
        ),
        (
            "元の番号がどちらも無い、金額だけの返金",
            nowhere(back("b", "", 20, "")),
            lines(vec![plain(only_money(gave_back(back_id, "", 20, "", "")))]),
        ),
        (
            "商品も元の行も無い、品の返品",
            nowhere(with(
                back("b", "RED", 500, ""),
                json!({ "catalog_object_id": null }),
            )),
            Err("catalog_object_id"),
        ),
        (
            "元の会計だけが在る、品の返品",
            back_from("S", back("b", "RED", 500, "")),
            Err("source_line_item_uid"),
        ),
        (
            "元の行だけが在る、品の返品",
            nowhere(back("b", "RED", 500, "s1")),
            Err("source_order_id"),
        ),
    ];
    for (name, record, want) in cases {
        assert_eq!(
            translate::document(Kind::Order, "O", &record),
            want,
            "{name}"
        );
    }
    // 0 円の支払いも、読めない記録にしない
    let zero = translate::document(Kind::Payment, "P", &payment("P", "O", 0, noon()));
    assert_eq!(zero, Ok(paid(|payment| payment.amount_yen = 0)));
}

// ---- 読む範囲

fn new_from(square: &mut Square, start: &str, mark: Option<&str>) -> Result<Reading, Stop> {
    read_new(&mut |request| square.call(request), &shop(utc(start)), mark)
}

fn older_from(square: &mut Square, start: &str, mark: &str) -> Result<Option<Reading>, Stop> {
    read_older(&mut |request| square.call(request), &shop(utc(start)), mark)
}

fn ids(reading: &Reading) -> Vec<&str> {
    let docs = reading.docs.iter();
    docs.map(|doc| doc.external_id.as_str()).collect()
}

fn mark(orders: &str, payments: &str, refunds: &str, older: Value) -> String {
    json!({
        "orders": orders, "payments": payments, "refunds": refunds, "older": older, "skipped": [],
    })
    .to_string()
}

fn searched(start_at: &str, end_at: Value) -> (&'static str, Value) {
    let updated = with(json!({ "start_at": start_at }), json!({ "end_at": end_at }));
    let body = json!({
        "location_ids": ["店"],
        "limit": 500,
        "query": {
            "filter": { "date_time_filter": { "updated_at": updated } },
            "sort": { "sort_field": "UPDATED_AT", "sort_order": "ASC" },
        },
    });
    ("/v2/orders/search", body)
}

fn listed(path: &'static str, from: &str, to: Value) -> (&'static str, Value) {
    let query = json!({
        "location_id": "店", "begin_time": START, "updated_at_begin_time": from,
        "sort_field": "UPDATED_AT", "sort_order": "ASC", "limit": "100",
    });
    (path, with(query, json!({ "updated_at_end_time": to })))
}

#[test]
fn test_square_sales_req401_requests() {
    // REQ-401 / SPEC-SQR-D1: 店舗・始まり・更新の順を必ず付け、前の 7 日前から読む。時計を使わない
    let mut square = Square {
        now: utc("2026-12-31T00:00:00Z"),
        ..Square::default()
    };
    // 0 件の応答 {}。印は進まず、次も初めから読む
    let empty = new_from(&mut square, START, None).unwrap();
    assert!(empty.docs.is_empty() && empty.unreadable.is_empty());
    let first = [
        searched(START, json!(null)),
        listed("/v2/payments", START, json!(null)),
        listed("/v2/refunds", START, json!(null)),
    ];
    assert_eq!(square.asked, first);
    assert!(older_from(&mut square, START, &empty.mark)
        .unwrap()
        .is_none());
    square.asked.clear();
    new_from(&mut square, START, Some(&empty.mark)).unwrap();
    assert_eq!(square.asked, first);

    // 印は、種類ごとに、一覧で受け取った一番新しい更新時刻。番号で読んだ注文の時刻では進めない
    let day = |day: u32| utc(&format!("2026-12-{day:02}T03:00:00.250Z"));
    square.put(List::Orders, order("O", day(20), vec![], vec![]));
    let unseen = square.put(List::Orders, order("L", day(28), vec![], vec![]));
    unseen.late(TimeDelta::days(9));
    square.put(List::Payments, payment("P", "L", 100, day(12)));
    square.put(List::Refunds, refund("F", "O", 100, day(5)));
    let read = new_from(&mut square, START, None).unwrap();
    assert_eq!(ids(&read), ["O", "P", "F", "L"]);
    let saved = mark(
        "2026-12-20T03:00:00.250Z",
        "2026-12-12T03:00:00.250Z",
        "2026-12-05T03:00:00.250Z",
        json!(null),
    );
    assert_eq!(read.mark, saved);

    // 次は、それぞれの 7 日前（ちょうどを含む）から。始めた時刻より前へは行かない。印は戻らない
    square.records.clear();
    square.put(List::Orders, order("A", day(13), vec![], vec![]));
    square.asked.clear();
    let read = new_from(&mut square, START, Some(&saved)).unwrap();
    assert_eq!(
        square.asked,
        [
            searched("2026-12-13T03:00:00.250Z", json!(null)),
            listed("/v2/payments", "2026-12-05T03:00:00.250Z", json!(null)),
            listed("/v2/refunds", START, json!(null)),
        ]
    );
    assert_eq!(ids(&read), ["A"]);
    assert_eq!(read.mark, saved);

    // 古い範囲は、一番新しい印の 7 日前から、7 日ずつさかのぼる。境は両方に入る。始まりに着けば初めに戻る
    let mut older = saved.clone();
    for (from, to, next) in [
        (
            "2026-12-06T03:00:00.250Z",
            "2026-12-13T03:00:00.250Z",
            json!("2026-12-06T03:00:00.250Z"),
        ),
        (START, "2026-12-06T03:00:00.250Z", json!(null)),
        (
            "2026-12-06T03:00:00.250Z",
            "2026-12-13T03:00:00.250Z",
            json!("2026-12-06T03:00:00.250Z"),
        ),
    ] {
        square.asked.clear();
        let read = older_from(&mut square, START, &older).unwrap().unwrap();
        assert_eq!(
            square.asked,
            [
                searched(from, json!(to)),
                listed("/v2/payments", from, json!(to)),
                listed("/v2/refunds", from, json!(to)),
            ]
        );
        assert_eq!(ids(&read), if from == START { vec![] } else { vec!["A"] });
        older = read.mark;
        let [orders, payments, refunds] = [20, 12, 5].map(|n| utc_text(&day(n)));
        assert_eq!(older, mark(&orders, &payments, &refunds, next));
    }
    // 始めてから 7 日までは、古い範囲が無い
    assert!(older_from(&mut square, "2026-12-13T03:00:00.250Z", &saved)
        .unwrap()
        .is_none());

    // 始める前に閉じた注文は渡さない。始める前に作って、後から閉じた注文と、閉じていない注文は渡す
    let (before, after) = ("2026-11-30T23:59:59.999Z", "2026-12-01T00:00:00.000Z");
    square.records.clear();
    for (id, closed_at) in [("前", before), ("ちょうど", after)] {
        let made = order(id, utc(before), vec![], vec![]);
        let fields = json!({ "closed_at": closed_at, "updated_at": NOON });
        square.put(List::Orders, with(made, fields));
    }
    let held = open(order("保留", utc(before), vec![], vec![]));
    square.put(List::Orders, with(held, json!({ "updated_at": NOON })));
    let read = new_from(&mut square, START, None).unwrap();
    assert_eq!(ids(&read), ["ちょうど", "保留"]);
    assert!(read.unreadable.is_empty());

    // 読めない印は、無いものとして初めから読む。古い範囲は読まない
    let broken = [
        "",
        "H",
        "[]",
        "{}",
        r#"{"skipped":[],"orders":"きのう"}"#,
        r#"{"skipped":[["x","A",null,"2026-12-22",[]]]}"#,
        r#"{"skipped":[["orders","A",null,"きのう",[]]]}"#,
        r#"{"skipped":[["orders","A",null,"2026-12-22"]]}"#,
    ];
    for mark in broken {
        square.asked.clear();
        new_from(&mut square, START, Some(mark)).unwrap();
        assert_eq!(square.asked, first, "{mark}");
        assert!(
            older_from(&mut square, START, mark).unwrap().is_none(),
            "{mark}"
        );
    }
}

#[test]
fn test_square_sales_req401_pages() {
    // REQ-401 / SPEC-SQR-D1: 続きが無くなるまでたどる。途中で切れたら、読めたページも返さない
    let mut square = Square {
        now: utc("2026-12-31T00:00:00Z"),
        page: Some(2),
        ..Square::default()
    };
    // 更新時刻が全部同じ
    for id in ["1", "2", "3", "4", "5"] {
        let o = |kind: &str| format!("{kind}{id}");
        square.put(List::Orders, order(&o("O"), noon(), vec![], vec![]));
        square.put(List::Payments, payment(&o("P"), &o("O"), 1, noon()));
        square.put(List::Refunds, refund(&o("F"), &o("O"), 1, noon()));
    }
    let all = [
        "O1", "O2", "O3", "O4", "O5", "P1", "P2", "P3", "P4", "P5", "F1", "F2", "F3", "F4", "F5",
    ];
    let read = new_from(&mut square, START, None).unwrap();
    assert_eq!(ids(&read), all);
    assert_eq!(square.asked.len(), 9, "3 ページずつ");
    // 続きの印のほかは、前のページと同じ要求
    let same_but_cursor = |asked: &[(&str, Value)]| {
        for pages in asked.chunks(3) {
            for page in pages {
                let page = with(page.1.clone(), json!({ "cursor": null }));
                assert_eq!(page, pages[0].1);
            }
        }
    };
    same_but_cursor(&square.asked);

    let older = mark(NOON, NOON, NOON, json!("2026-12-25T00:00:00Z"));
    square.asked.clear();
    let older = older_from(&mut square, START, &older).unwrap().unwrap();
    assert_eq!(ids(&older), all);
    assert_eq!(square.asked.len(), 9, "古い範囲も 3 ページずつ");
    same_but_cursor(&square.asked);
    for calls in 0..9 {
        square.cut = Some(calls);
        let stopped = new_from(&mut square, START, None).err();
        assert_eq!(stopped, Some(Stop::Cut), "{calls}");
    }

    // 最後のページの続きの印は、欄が無いほかに、空の文字のこともある。行は入り、次のページは頼まない
    let mut calls = 0;
    let mut call = |request: &Request| {
        calls += 1;
        assert!(calls <= 3, "最後のページの次を頼んだ");
        let (name, row) = match request.path {
            "/v2/orders/search" => ("orders", order("O", noon(), vec![], vec![])),
            "/v2/payments" => ("payments", payment("P", "O", 1, noon())),
            _ => ("refunds", refund("F", "O", 1, noon())),
        };
        Ok::<_, BadReply>(json!({ name: [row], "cursor": "" }))
    };
    let last = read_new(&mut call, &shop(utc(START)), None);
    assert_eq!(ids(&last.unwrap()), ["O", "P", "F"]);

    // 知らない形の応答は、その回を全部止める。ほかの一覧は 0 件にして、注文の一覧だけを替える
    let read = |reply: &Value| {
        let mut call = |request: &Request| {
            Ok::<_, BadReply>(match request.path {
                "/v2/orders/search" => reply.clone(),
                _ => json!({}),
            })
        };
        read_new(&mut call, &shop(noon()), None).is_ok()
    };
    assert!(read(&json!({})) && read(&json!({ "orders": [] })));
    let wrong = [
        json!([]),
        json!("x"),
        json!({ "orders": {} }),
        json!({ "orders": null }),
        json!({ "orders": [{ "id": "A", "location_id": 750 }] }),
        json!({ "orders": [{ "id": "A", "location_id": null }] }),
        json!({ "orders": [{}] }),
        json!({ "orders": [{ "id": "" }] }),
        json!({ "orders": [null] }),
        json!({ "orders": [], "cursor": 1 }),
        json!({ "orders": [], "cursor": null }),
        json!({ "cursor": null }),
        json!({ "cursor": "" }),
        json!({ "payments": [] }),
        json!({ "errors": [{ "code": "X" }] }),
        json!({ "errors": null }),
        json!({ "orders": [], "errors": [{ "code": "X" }] }),
    ];
    let passed: Vec<_> = wrong.iter().filter(|reply| read(reply)).collect();
    assert_eq!(passed, Vec::<&Value>::new());
}

#[test]
fn test_square_sales_req401_missing_orders() {
    // REQ-401 / SPEC-SQR-D2: 完了した内容で受け取っていない注文だけを、番号で足す
    let mut square = Square {
        now: utc("2026-12-31T00:00:00Z"),
        ..Square::default()
    };
    let old = utc("2026-12-10T03:00:00Z");
    let saved = mark(NOON, NOON, NOON, json!(null));
    // 元の注文は 7 日より前。返品の注文は、まだ検索に出ない
    square.put(List::Orders, order("S", old, vec![], vec![]));
    let source = |id| vec![returns("r", id, vec![back("b", "RED", 1, "s")])];
    let hidden = square.put(List::Orders, order("R", noon(), vec![], source("S")));
    hidden.late(TimeDelta::days(30));
    square.put(List::Refunds, refund("F", "R", 1, noon()));
    // 検索には、未完了の注文だけが出ている
    square.put(List::Orders, open(order("O", noon(), vec![], vec![])));
    let done = square.put(List::Orders, order("O", noon(), vec![], vec![]));
    done.late(TimeDelta::days(30));
    square.put(List::Payments, payment("P", "O", 1, noon()));
    // 完了で受け取った注文と、どこにも無い注文を指す支払い
    square.put(List::Orders, order("D", noon(), vec![], vec![]));
    square.put(List::Payments, payment("Q", "D", 1, noon()));
    square.put(List::Payments, payment("Z", "無い", 1, noon()));
    // ほかの店舗の会計を指す返品
    let elsewhere = with(
        order("E", old, vec![], vec![]),
        json!({ "location_id": "よそ" }),
    );
    square.put(List::Orders, elsewhere);
    square.put(List::Orders, order("T", noon(), vec![], source("E")));

    let read = new_from(&mut square, START, Some(&saved)).unwrap();
    assert_eq!(
        ids(&read),
        ["D", "O", "T", "P", "Q", "Z", "F", "O", "R", "S"]
    );
    let by_number = |ids: Value| {
        let body = json!({ "location_id": "店", "order_ids": ids });
        ("/v2/orders/batch-retrieve", body)
    };
    // 支払いと返金の分を先に、元の注文はその後に 1 度だけ
    let (first, second) = (json!(["O", "R", "無い"]), json!(["E", "S"]));
    assert_eq!(square.asked[3..], [by_number(first), by_number(second)]);
    assert!(read.unreadable.is_empty());

    // 100 件ずつ
    square.records.clear();
    for n in 0..201 {
        square.put(
            List::Payments,
            payment(&format!("P{n}"), &format!("O{n:03}"), 1, noon()),
        );
    }
    square.asked.clear();
    new_from(&mut square, START, None).unwrap();
    let asked = square.asked.iter();
    let asked = asked.filter_map(|(_, body)| Some(body["order_ids"].as_array()?.len()));
    assert_eq!(asked.collect::<Vec<_>>(), [100, 100, 1]);
    // 番号で読む途中で切れても、何も返さない
    square.cut = Some(6);
    assert_eq!(new_from(&mut square, START, None).err(), Some(Stop::Cut));
}

#[test]
fn test_square_sales_req401_other_shop() {
    // REQ-401 / SPEC-SQR-D1、45 §45.4 の 2: 頼んでいない店舗の行が混ざっても、記録・印・番号で読む注文に入らない
    let elsewhere = |row: Value| with(row, json!({ "location_id": "よそ" }));
    let later = noon() + TimeDelta::days(1);
    let by_number = |square: &Square| {
        let asked = square.asked.iter();
        let asked = asked.filter_map(|(_, body)| body.get("order_ids").cloned());
        asked.collect::<Vec<_>>()
    };
    let noon_text = "2026-12-22T03:00:00Z";
    // 1 ページに 1 件なら、よその店の行は 2 ページ目に来る
    for page in [None, Some(1)] {
        let mut square = Square {
            now: utc("2026-12-31T00:00:00Z"),
            mixed: true,
            page,
            ..Square::default()
        };
        square.put(List::Orders, order("O", noon(), vec![], vec![]));
        square.put(List::Payments, payment("P", "O", 1, noon()));
        square.put(List::Refunds, refund("F", "O", 1, noon()));
        // よその店の行のほうが新しい。どれも、まだ受け取っていない注文を指す
        let source = vec![returns("r", "XS", vec![back("b", "RED", 1, "s")])];
        square.put(List::Orders, elsewhere(order("X", later, vec![], source)));
        square.put(List::Payments, elsewhere(payment("XP", "XO", 1, later)));
        square.put(List::Refunds, elsewhere(refund("XF", "XR", 1, later)));
        let read = new_from(&mut square, START, None).unwrap();
        assert_eq!(ids(&read), ["O", "P", "F"], "{page:?}");
        let saved = mark(noon_text, noon_text, noon_text, json!(null));
        assert_eq!(read.mark, saved, "{page:?}");
        assert!(read.unreadable.is_empty());
        let older = mark(NOON, NOON, NOON, json!("2026-12-25T00:00:00Z"));
        let read = older_from(&mut square, START, &older).unwrap().unwrap();
        assert_eq!(ids(&read), ["O", "P", "F"], "古い範囲 {page:?}");
        assert_eq!(by_number(&square), Vec::<Value>::new());

        // 自店の支払いと返品が指す注文を番号で読むと、よその店の注文が返る
        square.put(List::Payments, payment("Q", "X", 1, noon()));
        let source = vec![returns("r", "Y", vec![back("b", "RED", 1, "s")])];
        square.put(List::Orders, order("R", noon(), vec![], source));
        square.put(List::Orders, elsewhere(order("Y", later, vec![], vec![])));
        let read = new_from(&mut square, START, None).unwrap();
        assert_eq!(ids(&read), ["O", "R", "P", "Q", "F"], "{page:?}");
        assert_eq!(by_number(&square), [json!(["X"]), json!(["Y"])]);
        assert!(read.unreadable.is_empty());
    }
    // 店舗の番号が無いか空の行は除かない。注文は読めない日に残し、支払いと返金は渡す
    for location in [json!(null), json!("")] {
        let mut square = Square {
            now: utc("2026-12-31T00:00:00Z"),
            ..Square::default()
        };
        for (list, made) in [
            (List::Orders, order("O", noon(), vec![], vec![])),
            (List::Payments, payment("P", "O", 1, noon())),
            (List::Refunds, refund("F", "O", 1, noon())),
        ] {
            square.put(list, with(made, json!({ "location_id": location })));
        }
        let read = new_from(&mut square, START, None).unwrap();
        assert_eq!(ids(&read), ["P", "F"], "{location}");
        let saved: Value = serde_json::from_str(&read.mark).unwrap();
        for kind in Kind::ALL {
            assert_eq!(saved[kind.name()], noon_text, "{location}");
        }
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let days = [(Some(day("2026-12-19")), day("2026-12-22"))];
        assert_eq!(read.unreadable, days);
    }
}
