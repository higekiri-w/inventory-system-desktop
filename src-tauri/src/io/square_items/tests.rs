//! Square の商品の読み書きの試験（39、SPEC-RSYNC-D2〜D4）。応答は全部合成で、通信しない。

use super::fake::{Fault, Square, LOCATION, RETRIEVE, SEARCH, WRITE};
use super::translate::{color_item, Meaning};
use super::*;
use crate::io::square_api::RefusedReason;
use std::collections::VecDeque;

type Reply = Result<Value, CallError>;

/// 決めた応答を順に返し、受けた要求を残す
#[derive(Default)]
struct Script {
    replies: VecDeque<Reply>,
    sent: Vec<(&'static str, Value, Within)>,
}

impl Script {
    fn new(replies: Vec<Reply>) -> Self {
        Self {
            replies: replies.into(),
            sent: Vec::new(),
        }
    }

    fn call(&mut self, request: &Request, within: Within) -> Reply {
        assert!(request.query.is_empty());
        let body = request.body.clone().expect("どれも POST");
        self.sent.push((request.path, body, within));
        self.replies.pop_front().expect("決めたより多く送った")
    }

    fn read(&mut self, mark: Option<&str>) -> Option<Reading> {
        read(
            &mut |request, within| self.call(request, within),
            LOCATION,
            mark,
        )
    }

    fn send(&mut self, kinds: &mut Kinds, sending: &Sending) -> Answer {
        let mut call = |request: &Request, within: Within| self.call(request, within);
        send(&mut call, LOCATION, kinds, sending)
    }

    fn paths(&self) -> Vec<&str> {
        self.sent.iter().map(|(path, ..)| *path).collect()
    }
}

fn refused(status: u16, code: &str) -> Reply {
    Err(CallError::Refused {
        status,
        errors: vec![RefusedReason {
            code: code.to_string(),
            ..Default::default()
        }],
    })
}

fn tax(id: &str, percentage: &str) -> Value {
    json!({"type": "TAX", "id": id, "version": 1, "tax_data": {
        "percentage": percentage, "inclusion_type": "INCLUSIVE", "enabled": true}})
}

fn unit(id: &str, length: &str, precision: i64) -> Value {
    json!({"type": "MEASUREMENT_UNIT", "id": id, "version": 1, "measurement_unit_data": {
        "measurement_unit": {"length_unit": length}, "precision": precision}})
}

fn kinds() -> Kinds {
    let mut additive = tax("T-外税", "10.0");
    additive["tax_data"]["inclusion_type"] = json!("ADDITIVE");
    let mut disabled = tax("T-無効", "10.0");
    disabled["tax_data"]["enabled"] = json!(false);
    let mut deleted = tax("T-消えた", "10.0");
    deleted["is_deleted"] = json!(true);
    Kinds::new(&[
        tax("T10", "10.0"),
        tax("T8", "8"),
        tax("T5", "5.0"),
        additive,
        disabled,
        deleted,
        unit("U-m", "METRIC_METER", 2),
        unit("U-粗い", "METRIC_METER", 1),
        unit("U-cm", "METRIC_CENTIMETER", 0),
    ])
    .unwrap()
}

fn values() -> ItemValues {
    ItemValues {
        name: "赤".to_string(),
        price_yen: Some(100),
        tax_rate: Some("10".to_string()),
        jan: Some("4900000000016".to_string()),
        sku: Some("2400000000014".to_string()),
        meter: false,
        shared: false,
    }
}

/// `values()` の商品
fn item() -> Value {
    json!({"type": "ITEM", "id": "I1", "version": 7, "item_data": {
        "name": "赤", "is_taxable": true, "tax_ids": ["T10"],
        "categories": [{"id": "C1"}], "image_ids": ["P1"], "description": "合成の説明",
        "variations": [{"type": "ITEM_VARIATION", "id": "V1", "version": 7,
            "item_variation_data": {
                "item_id": "I1", "name": "定価", "user_data": "p1", "image_ids": ["P2"],
                "upc": "4900000000016", "sku": "2400000000014",
                "pricing_type": "FIXED_PRICING",
                "price_money": {"amount": 100, "currency": "JPY"}}}]}})
}

fn own(item: &mut Value) -> &mut Value {
    &mut item["item_data"]["variations"][0]["item_variation_data"]
}

fn page(objects: Vec<Value>) -> Value {
    json!({"objects": objects, "latest_time": "2026-12-26T03:00:00.5Z"})
}

fn sending(step: Step) -> Sending {
    let at = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    Sending {
        send_key: "k1".to_string(),
        product_code: "p1".to_string(),
        step,
        within: Some(at..=at + TimeDelta::minutes(7)),
    }
}

fn update(body: ItemValues) -> Sending {
    Sending {
        within: None,
        ..sending(Step::Update {
            external_id: "V1".to_string(),
            seen: values(),
            body,
        })
    }
}

fn look() -> Sending {
    Sending {
        within: None,
        ..sending(Step::Look {
            external_id: "V1".to_string(),
        })
    }
}

/// 色を番号で読んだ応答
fn color() -> Value {
    json!({"objects": [{"type": "ITEM_VARIATION", "id": "V1", "version": 7,
        "item_variation_data": {"item_id": "I1"}}]})
}

fn found(item: Value) -> Value {
    json!({ "objects": [item] })
}

fn row(values: ItemValues) -> RegisterItem {
    RegisterItem {
        external_id: "V1".to_string(),
        mark: Some("p1".to_string()),
        values: Some(values),
    }
}

#[test]
fn test_square_items_req402_translates_every_field() {
    // REQ-402 / SPEC-RSYNC-D3、SPEC-SQ-D2: 番号の在る商品は必ず訳し、知らない形は、その欄だけを「無い」にする
    type Change = fn(&mut Value);
    let cases: Vec<(&str, Change, ItemValues)> = vec![
        ("そのまま", |_| {}, values()),
        (
            "8% の税",
            |item| item["item_data"]["tax_ids"] = json!(["T8"]),
            ItemValues {
                tax_rate: Some("8".to_string()),
                ..values()
            },
        ),
        (
            "非課税",
            |item| item["item_data"]["is_taxable"] = json!(false),
            ItemValues {
                tax_rate: Some("0".to_string()),
                ..values()
            },
        ),
        (
            "名前の中の空白は残す",
            |item| item["item_data"]["name"] = json!("赤  ｱｶ"),
            ItemValues {
                name: "赤  ｱｶ".to_string(),
                ..values()
            },
        ),
        (
            "会計で決める",
            |item| own(item)["pricing_type"] = json!("VARIABLE_PRICING"),
            ItemValues {
                price_yen: None,
                ..values()
            },
        ),
        (
            "番号が無い",
            |item| {
                own(item)["upc"] = json!("");
                own(item).as_object_mut().unwrap().remove("sku");
            },
            ItemValues {
                jan: None,
                sku: None,
                ..values()
            },
        ),
        (
            "ほかの色とまとまっている",
            |item| {
                let other = json!({"type": "ITEM_VARIATION", "id": "V2",
                    "item_variation_data": {"item_id": "I1", "name": "青"}});
                item["item_data"]["variations"]
                    .as_array_mut()
                    .unwrap()
                    .push(other);
            },
            ItemValues {
                name: "赤 定価".to_string(),
                shared: true,
                ..values()
            },
        ),
    ];
    let read_one = |change: Change| {
        let mut item = item();
        change(&mut item);
        let color = item["item_data"]["variations"][0].clone();
        color_item(LOCATION, &kinds(), &item, &color).expect("番号が在れば訳せる")
    };
    for (name, change, expected) in cases {
        assert_eq!(read_one(change), row(expected), "{name}");
    }
    // 税が 10% でも 8% でも非課税でもない
    let taxes: [(&str, Change); 7] = [
        ("税が無い", |item| {
            item["item_data"]["tax_ids"] = json!([])
        }),
        ("欄が無い", |item| {
            item["item_data"].as_object_mut().unwrap().remove("tax_ids");
        }),
        ("5%", |item| item["item_data"]["tax_ids"] = json!(["T5"])),
        ("外税", |item| {
            item["item_data"]["tax_ids"] = json!(["T-外税"])
        }),
        ("無効", |item| {
            item["item_data"]["tax_ids"] = json!(["T-無効"])
        }),
        ("知らない番号", |item| {
            item["item_data"]["tax_ids"] = json!(["T-消えた"])
        }),
        ("2 つ", |item| {
            item["item_data"]["tax_ids"] = json!(["T10", "T8"])
        }),
    ];
    for (name, change) in taxes {
        assert_eq!(read_one(change).values.unwrap().tax_rate, None, "{name}");
    }
    // 会計に使われる額
    let prices: [(&str, Change, Option<i64>); 8] = [
        (
            "この店舗の額",
            |item| {
                own(item)["location_overrides"] = json!([
                {"location_id": "L2", "price_money": {"amount": 1, "currency": "JPY"}},
                {"location_id": "L1", "price_money": {"amount": 150, "currency": "JPY"}}]);
            },
            Some(150),
        ),
        (
            "この店舗だけ会計で決める",
            |item| {
                own(item)["location_overrides"] =
                    json!([{"location_id": "L1", "pricing_type": "VARIABLE_PRICING"}]);
            },
            None,
        ),
        (
            "この店舗だけ会計で決めない",
            |item| {
                own(item)["pricing_type"] = json!("VARIABLE_PRICING");
                own(item)["location_overrides"] = json!([{"location_id": "L1",
                "pricing_type": "FIXED_PRICING", "price_money": {"amount": 150, "currency": "JPY"}}]);
            },
            Some(150),
        ),
        (
            "この店舗の額が円でない",
            |item| {
                own(item)["location_overrides"] =
                    json!([{"location_id": "L1", "price_money": {"amount": 5, "currency": "USD"}}]);
            },
            None,
        ),
        (
            "この店舗の、額でない欄",
            |item| {
                own(item)["location_overrides"] =
                    json!([{"location_id": "L1", "track_inventory": true}]);
            },
            Some(100),
        ),
        (
            "別の店舗だけ",
            |item| {
                own(item)["location_overrides"] =
                    json!([{"location_id": "L2", "pricing_type": "VARIABLE_PRICING"}]);
            },
            Some(100),
        ),
        (
            "円でない",
            |item| own(item)["price_money"]["currency"] = json!("USD"),
            None,
        ),
        (
            "額が無い",
            |item| {
                own(item).as_object_mut().unwrap().remove("price_money");
            },
            None,
        ),
    ];
    for (name, change, expected) in prices {
        assert_eq!(
            read_one(change).values.unwrap().price_yen,
            expected,
            "{name}"
        );
    }
    let units: [(&str, Change, bool); 4] = [
        (
            "m",
            |item| own(item)["measurement_unit_id"] = json!("U-m"),
            true,
        ),
        (
            "粗い m",
            |item| own(item)["measurement_unit_id"] = json!("U-粗い"),
            true,
        ),
        (
            "cm",
            |item| own(item)["measurement_unit_id"] = json!("U-cm"),
            false,
        ),
        (
            "知らない単位",
            |item| own(item)["measurement_unit_id"] = json!("U-kg"),
            false,
        ),
    ];
    for (name, change, expected) in units {
        assert_eq!(read_one(change).values.unwrap().meter, expected, "{name}");
    }
    // 印の無い品
    let unmarked = read_one(|item| {
        own(item).as_object_mut().unwrap().remove("user_data");
    });
    assert_eq!(unmarked.mark, None);

    // 訳せない欄ばかりの商品も、消えた色も、1 件ずつ渡す
    let odd = json!({"type": "ITEM", "id": "I2", "item_data": {"variations": [{"id": "V9"}]}});
    let gone = json!({"type": "ITEM_VARIATION", "id": "V8", "is_deleted": true});
    let mut script = Script::new(vec![Ok(page(vec![])), Ok(page(vec![item(), odd, gone]))]);
    let reading = script.read(None).unwrap();
    let ids: Vec<&str> = reading
        .items
        .iter()
        .map(|item| &*item.external_id)
        .collect();
    assert_eq!(ids, ["V1", "V9", "V8"]);
    let nothing = ItemValues {
        name: String::new(),
        price_yen: None,
        tax_rate: None,
        jan: None,
        sku: None,
        meter: false,
        shared: false,
    };
    assert_eq!(reading.items[1].values, Some(nothing));
    assert_eq!(
        (&reading.items[2].mark, &reading.items[2].values),
        (&None, &None)
    );

    // 作る商品
    let created = |body: ItemValues| {
        let reply = json!({"catalog_object": item()});
        let mut script = Script::new(vec![Ok(reply)]);
        script.send(&mut kinds(), &sending(Step::Create(body)));
        script.sent.remove(0).1["object"].take()
    };
    let expected = json!({"type": "ITEM", "id": "#item", "present_at_all_locations": true,
        "item_data": {"name": "赤", "is_taxable": true, "tax_ids": ["T10"], "variations": [
            {"type": "ITEM_VARIATION", "id": "#color", "present_at_all_locations": true,
                "item_variation_data": {
                    "item_id": "#item", "name": "定価", "user_data": "p1",
                    "upc": "4900000000016", "sku": "2400000000014",
                    "pricing_type": "FIXED_PRICING",
                    "price_money": {"amount": 100, "currency": "JPY"}}}]}});
    assert_eq!(created(values()), expected);
    let mut cloth = expected;
    cloth["item_data"]["is_taxable"] = json!(false);
    cloth["item_data"]["tax_ids"] = json!([]);
    own(&mut cloth).as_object_mut().unwrap().remove("upc");
    own(&mut cloth)["measurement_unit_id"] = json!("U-m");
    let body = ItemValues {
        tax_rate: Some("0".to_string()),
        jan: None,
        meter: true,
        ..values()
    };
    assert_eq!(created(body), cloth);
}

#[test]
fn test_square_items_req402_updates_only_chosen_fields() {
    // REQ-402 / SPEC-RSYNC-D3・D4、SPEC-SQ-D3: 読んだ全体のうち、違う欄だけを替え、読んだ版を付けて返す
    let mut before = item();
    let other = json!({"type": "ITEM_VARIATION", "id": "V2", "version": 5, "item_variation_data": {
        "item_id": "I1", "name": "青", "upc": "4900000000023", "image_ids": ["P3"],
        "price_money": {"amount": 90, "currency": "JPY"}}});
    let colors = before["item_data"]["variations"].as_array_mut().unwrap();
    colors.push(other);
    let seen = ItemValues {
        name: "赤 定価".to_string(),
        shared: true,
        ..values()
    };
    let sent = |before: &Value, seen: &ItemValues, body: ItemValues| {
        let written = json!({ "catalog_object": before });
        let mut script = Script::new(vec![Ok(color()), Ok(found(before.clone())), Ok(written)]);
        let step = Step::Update {
            external_id: "V1".to_string(),
            seen: seen.clone(),
            body,
        };
        script.send(&mut kinds(), &sending(step));
        assert_eq!(script.paths(), [RETRIEVE, RETRIEVE, WRITE]);
        let (_, body, _) = script.sent.pop().unwrap();
        assert_eq!(body["idempotency_key"], "k1");
        body["object"].clone()
    };
    // 色が 2 つの商品の売価と番号
    let body = ItemValues {
        price_yen: Some(120),
        jan: None,
        sku: Some("4900000000030".to_string()),
        ..seen.clone()
    };
    let mut expected = before.clone();
    own(&mut expected)["price_money"]["amount"] = json!(120);
    own(&mut expected).as_object_mut().unwrap().remove("upc");
    own(&mut expected)["sku"] = json!("4900000000030");
    assert_eq!(sent(&before, &seen, body), expected);
    assert_eq!(expected["version"], 7);

    // 名前と税と JAN。ほかの欄は、消えていないかまで比べる
    let body = ItemValues {
        name: "紅".to_string(),
        tax_rate: Some("8".to_string()),
        jan: Some("4900000000047".to_string()),
        ..values()
    };
    let mut expected = item();
    expected["item_data"]["name"] = json!("紅");
    expected["item_data"]["tax_ids"] = json!(["T8"]);
    own(&mut expected)["upc"] = json!("4900000000047");
    assert_eq!(sent(&item(), &values(), body), expected);
    let body = ItemValues {
        tax_rate: Some("0".to_string()),
        ..values()
    };
    let mut expected = item();
    expected["item_data"]["is_taxable"] = json!(false);
    expected["item_data"]["tax_ids"] = json!([]);
    assert_eq!(sent(&item(), &values(), body), expected);

    // 店舗ごとの額が在れば、読んだ所と同じ所を直す
    let mut before = item();
    own(&mut before)["location_overrides"] = json!([
        {"location_id": "L2", "price_money": {"amount": 1, "currency": "JPY"}},
        {"location_id": "L1", "pricing_type": "VARIABLE_PRICING", "track_inventory": true}]);
    let seen = ItemValues {
        price_yen: None,
        ..values()
    };
    let mut expected = before.clone();
    own(&mut expected)["location_overrides"][1] = json!({"location_id": "L1",
        "pricing_type": "FIXED_PRICING", "price_money": {"amount": 100, "currency": "JPY"},
        "track_inventory": true});
    assert_eq!(sent(&before, &seen, values()), expected);

    // 名前だけの直しは、店がレジで付けた 5% の税と「会計で決める」を消さない
    let mut before = item();
    before["item_data"]["tax_ids"] = json!(["T5"]);
    own(&mut before)["pricing_type"] = json!("VARIABLE_PRICING");
    own(&mut before)
        .as_object_mut()
        .unwrap()
        .remove("price_money");
    let seen = ItemValues {
        price_yen: None,
        tax_rate: None,
        ..values()
    };
    let body = ItemValues {
        name: "紅".to_string(),
        ..seen.clone()
    };
    let mut expected = before.clone();
    expected["item_data"]["name"] = json!("紅");
    assert_eq!(sent(&before, &seen, body), expected);
}

#[test]
fn test_square_items_req402_requests() {
    // REQ-402 / SPEC-RSYNC-D2: 税と単位、続けて商品を、終わりまで読む。全部か、前の印の 60 秒前から
    let mark = |kinds: Value| json!({"at": "2026-12-26T03:00:00.5Z", "kinds": kinds}).to_string();
    // 消えた税は、中身が無くても、種類と番号が在れば飛ばす
    let gone_tax = || json!({"type": "TAX", "id": "T7", "is_deleted": true});
    let taxes = || Ok(page(vec![tax("T10", "10.0"), gone_tax(), tax("T8", "8.0")]));
    let nothing = || Ok(json!({"latest_time": "2026-12-26T04:00:00Z"}));
    let kinds_body = json!({"object_types": ["TAX", "MEASUREMENT_UNIT"], "limit": 1000});
    let items_body = json!({"object_types": ["ITEM", "ITEM_VARIATION"],
        "include_deleted_objects": true, "limit": 1000});
    let mut since_body = items_body.clone();
    since_body["begin_time"] = json!("2026-12-26T02:59:00.500Z");
    let known = json!({"T10": "tax10", "T8": "tax8"});
    for (name, before, expected) in [
        ("印が無い", None, &items_body),
        ("前の印", Some(mark(known.clone())), &since_body),
        (
            "消えた税",
            Some(mark(json!({"T9": "tax10", "T8": "tax8"}))),
            &since_body,
        ),
        (
            "税の率が変わった",
            Some(mark(json!({"T8": "tax10"}))),
            &items_body,
        ),
        (
            "使えなかった税が使える",
            Some(mark(json!({"T8": "other"}))),
            &items_body,
        ),
        ("読めない印", Some("別の形".to_string()), &items_body),
        (
            "知らない意味",
            Some(mark(json!({"T8": "tax5"}))),
            &items_body,
        ),
        (
            "読めない時刻",
            Some(json!({"at": "昨日", "kinds": {}}).to_string()),
            &items_body,
        ),
    ] {
        let mut script = Script::new(vec![taxes(), nothing()]);
        let reading = script.read(before.as_deref()).expect(name);
        assert_eq!(script.paths(), [SEARCH, SEARCH], "{name}");
        assert_eq!(script.sent[0].1, kinds_body, "{name}");
        assert_eq!(script.sent[1].1, *expected, "{name}");
        // 一覧の欄が無い応答は 0 件。印は進む
        assert_eq!(reading.items, []);
        let mark: Value = serde_json::from_str(&reading.mark).unwrap();
        assert_eq!(
            mark,
            json!({"at": "2026-12-26T04:00:00Z", "kinds": known}),
            "{name}"
        );
    }

    // 続きを終わりまでたどる。印は、初めのページの時刻
    let mut last = item();
    last["item_data"]["variations"][0]["id"] = json!("V2");
    let more = |reply: Value, cursor: &str| {
        let mut reply = reply;
        reply["cursor"] = json!(cursor);
        Ok(reply)
    };
    let pages = || {
        vec![
            more(page(vec![tax("T10", "10.0")]), "税の続き"),
            Ok(page(vec![tax("T8", "8.0")])),
            more(page(vec![item()]), "商品の続き"),
            Ok(json!({"objects": [last], "latest_time": "2026-12-26T09:00:00Z", "cursor": ""})),
        ]
    };
    let mut script = Script::new(pages());
    let reading = script.read(None).unwrap();
    assert_eq!(reading.items.len(), 2);
    assert!(reading.kinds.find(Meaning::Tax8).is_some());
    assert!(
        reading.mark.contains("2026-12-26T03:00:00.5Z"),
        "{}",
        reading.mark
    );
    assert_eq!(script.sent[1].1["cursor"], "税の続き");
    let mut next = items_body;
    next["cursor"] = json!("商品の続き");
    assert_eq!(script.sent[3].1, next);

    // どのページの失敗でも、崩れた応答でも、何も渡さない。分かれた読取りでは、どのページにも物が在る
    let mut passed = Vec::new();
    for at in 0..4 {
        let with = |key: &str, value: Value| {
            let mut reply = pages().remove(at).unwrap();
            reply[key] = value;
            Ok(reply)
        };
        // 中身のそろった物の、欄を 1 つだけ崩す
        let with_object = |key: &str, value: Value| {
            let mut reply = pages().remove(at).unwrap();
            reply["objects"][0][key] = value;
            Ok(reply)
        };
        let mut no_list = pages().remove(at).unwrap();
        no_list.as_object_mut().unwrap().remove("objects");
        let kind = if at < 2 { "TAX" } else { "ITEM" };
        for (name, reply) in [
            ("返事が無い", Err(CallError::Unanswered)),
            ("空", Ok(json!({}))),
            ("配列", Ok(json!([]))),
            ("文字", Ok(json!("別の形"))),
            ("真偽", Ok(json!(false))),
            ("null", Ok(json!(null))),
            ("時刻が無い", with("latest_time", json!(null))),
            ("一覧が無い", Ok(no_list)),
            ("一覧が null", with("objects", json!(null))),
            ("一覧が空", with("objects", json!([]))),
            ("一覧が別の形", with("objects", json!({}))),
            ("番号の無い物", with_object("id", json!(null))),
            ("種類の無い物", with_object("type", json!(null))),
            ("知らない種類の物", with_object("type", json!("IMAGE"))),
            (
                "中身の無い物",
                with("objects", json!([{"id": "X", "type": kind}])),
            ),
            (
                "中身の無い単位",
                with("objects", json!([{"id": "X", "type": "MEASUREMENT_UNIT"}])),
            ),
            (
                "番号も種類も無い、消えた物",
                with("objects", json!([{"is_deleted": true}])),
            ),
            (
                "番号の無い、消えた物",
                with("objects", json!([{"type": kind, "is_deleted": true}])),
            ),
            (
                "知らない種類の、消えた物",
                with(
                    "objects",
                    json!([{"id": "X", "type": "IMAGE", "is_deleted": true}]),
                ),
            ),
            (
                "親と一緒に来た、種類の無い色",
                with("objects", json!([item(), {"id": "V1"}])),
            ),
            ("続きの印が数字", with("cursor", json!(7))),
            ("errors が在る", with("errors", json!([{"code": "合成"}]))),
        ] {
            let mut replies = pages();
            replies[at] = reply;
            if Script::new(replies).read(None).is_some() {
                passed.push((at, name));
            }
        }
    }
    // 商品を読めたと言えないのに飛ばすと、レジに在るのに、もう 1 つ作る。色は、同じページか、親より前のページに来る
    type Change = fn(&mut Value);
    let arrive = |change: Change| {
        let mut item = item();
        change(&mut item);
        let color = json!({"type": "ITEM_VARIATION", "id": "V1"});
        let together = vec![taxes(), Ok(page(vec![item.clone(), color.clone()]))];
        let earlier = vec![
            taxes(),
            more(page(vec![color]), "商品の続き"),
            Ok(page(vec![item])),
        ];
        [together, earlier].map(|replies| Script::new(replies).read(None))
    };
    for reading in arrive(|_| {}) {
        assert_eq!(reading.unwrap().items, [row(values())]);
    }
    let changes: [(&str, Change); 12] = [
        ("商品の種類が無い", |item| {
            item.as_object_mut().unwrap().remove("type");
        }),
        ("知らない種類の商品", |item| {
            item["type"] = json!("IMAGE")
        }),
        ("色が、どの商品の中にも無い", |item| {
            item["item_data"]["variations"][0]["id"] = json!("V2")
        }),
        (
            "商品が無く、同じ番号の消えた色が在る",
            |item| *item = json!({"type": "ITEM_VARIATION", "id": "V1", "is_deleted": true}),
        ),
        ("商品が消えている", |item| {
            item["is_deleted"] = json!(true)
        }),
        ("商品の中では、色が消えている", |item| {
            item["item_data"]["variations"][0]["is_deleted"] = json!(true)
        }),
        (
            "商品の中に、番号の無い消えた色も在る",
            |item| {
                let colors = item["item_data"]["variations"].as_array_mut().unwrap();
                colors.push(json!({"type": "ITEM_VARIATION", "is_deleted": true}));
            },
        ),
        ("色の番号が無い", |item| {
            item["item_data"]["variations"][0]["id"] = json!(null)
        }),
        ("色の一覧が無い", |item| {
            item["item_data"]
                .as_object_mut()
                .unwrap()
                .remove("variations");
        }),
        ("色の一覧が別の形", |item| {
            item["item_data"]["variations"] = json!({"id": "V1"})
        }),
        ("色の一覧が空", |item| {
            item["item_data"]["variations"] = json!([])
        }),
        ("商品の中身が無い", |item| {
            item["item_data"] = json!(null)
        }),
    ];
    for (name, change) in changes {
        for (at, reading) in arrive(change).into_iter().enumerate() {
            if reading.is_some() {
                passed.push((at, name));
            }
        }
    }
    assert_eq!(passed, [], "読み終えたとみなした");
}

#[test]
fn test_square_items_req402_answers_table() {
    // REQ-402 / SPEC-RSYNC-D4、37 SPEC-RITEM-D5・D6、45 SPEC-LINK-D6: 失敗を取り違えない
    let renamed = ItemValues {
        name: "紅".to_string(),
        ..values()
    };
    type Failure = fn() -> Reply;
    let failures: Vec<(&str, Failure, Answer)> = vec![
        ("401", || Err(CallError::NeedsReconnect), Answer::NotSent),
        ("届いていない", || Err(CallError::NotSent), Answer::NotSent),
        ("返事が無い", || Err(CallError::Unanswered), Answer::Unknown),
        ("400", || refused(400, "INVALID_VALUE"), Answer::Refused),
        (
            "版の競合",
            || refused(400, "VERSION_MISMATCH"),
            Answer::Unknown,
        ),
        ("403", || refused(403, "FORBIDDEN"), Answer::Unknown),
        ("404", || refused(404, "NOT_FOUND"), Answer::Unknown),
        ("408", || refused(408, "REQUEST_TIMEOUT"), Answer::Unknown),
        ("409", || refused(409, "CONFLICT"), Answer::Unknown),
        ("空の 200", || Ok(json!({})), Answer::Unknown),
        (
            "番号の無い 200",
            || Ok(json!({"catalog_object": {}})),
            Answer::Unknown,
        ),
        ("配列の 200", || Ok(json!([])), Answer::Unknown),
        ("文字の 200", || Ok(json!("別の形")), Answer::Unknown),
        ("真偽の 200", || Ok(json!(false)), Answer::Unknown),
        ("null の 200", || Ok(json!(null)), Answer::Unknown),
    ];
    let known = || Ok(page(vec![tax("T10", "10.0")]));
    for (name, failure, answer) in &failures {
        // 番号で読む 2 回の、どちらでも。直しは、読めなければ書かない
        for step in [look(), update(renamed.clone())] {
            for before in [vec![], vec![Ok(color())]] {
                let count = before.len() + 1;
                let mut script = Script::new(before);
                script.replies.push_back(failure());
                assert_eq!(script.send(&mut kinds(), &step), *answer, "{name} {step:?}");
                assert_eq!(script.sent.len(), count, "{name}");
            }
        }
        // 商品を書く。400 だけは、送った税が今も在るかを読み直す
        let mut script = Script::new(vec![Ok(color()), Ok(found(item())), failure(), known()]);
        assert_eq!(
            script.send(&mut kinds(), &update(renamed.clone())),
            *answer,
            "{name}"
        );
        let asked = if *name == "400" { 4 } else { 3 };
        assert_eq!(script.sent.len(), asked, "直す {name}");
        let mut script = Script::new(vec![failure(), known()]);
        let create = sending(Step::Create(values()));
        assert_eq!(script.send(&mut kinds(), &create), *answer, "作る {name}");
        // 税を作る。商品は書かない
        let mut script = Script::new(vec![failure()]);
        assert_eq!(
            script.send(&mut Kinds::default(), &create),
            *answer,
            "税 {name}"
        );
    }

    // 断られた後の、税の読み直し
    let taxed = sending(Step::Create(values()));
    let untaxed = sending(Step::Create(ItemValues {
        tax_rate: Some("0".to_string()),
        ..values()
    }));
    let mut other = tax("T10", "10.0");
    other["tax_data"]["enabled"] = json!(false);
    let cases: Vec<(&str, Vec<Reply>, Answer)> = vec![
        (
            "税が消えた",
            vec![Ok(page(vec![tax("T8", "8.0")]))],
            Answer::NotSent,
        ),
        (
            "使わない税になった",
            vec![Ok(page(vec![other]))],
            Answer::Refused,
        ),
        (
            "税が、消えた物として返る",
            vec![Ok(page(vec![
                json!({"type": "TAX", "id": "T10", "is_deleted": true}),
            ]))],
            Answer::NotSent,
        ),
        (
            "番号も種類も無い、消えた物が返る",
            vec![Ok(page(vec![json!({"is_deleted": true})]))],
            Answer::Unknown,
        ),
        (
            "知らない種類の、消えた物が返る",
            vec![Ok(page(vec![
                json!({"type": "IMAGE", "id": "T10", "is_deleted": true}),
            ]))],
            Answer::Unknown,
        ),
        (
            "読み直せない",
            vec![Err(CallError::NotSent)],
            Answer::Unknown,
        ),
        (
            "読み直して 401",
            vec![Err(CallError::NeedsReconnect)],
            Answer::Unknown,
        ),
    ];
    for (name, reread, answer) in cases {
        let mut script = Script::new(vec![refused(400, "MISSING_REQUIRED_PARAMETER")]);
        script.replies.extend(reread);
        assert_eq!(script.send(&mut kinds(), &taxed), answer, "{name}");
        assert_eq!(script.paths(), [WRITE, SEARCH], "{name}");
    }
    let mut script = Script::new(vec![refused(400, "INVALID_VALUE")]);
    assert_eq!(script.send(&mut kinds(), &untaxed), Answer::Refused);
    assert_eq!(script.sent.len(), 1, "税を送っていなければ、読み直さない");

    // 受けた。返った値を、訳して渡す。出してよい時刻は、商品を書く要求だけに渡す
    let mut written = item();
    written["item_data"]["name"] = json!("紅");
    let wrote = |object: &Value| Ok(json!({ "catalog_object": object }));
    let step = update(renamed.clone());
    let mut script = Script::new(vec![Ok(color()), Ok(found(item())), wrote(&written)]);
    assert_eq!(
        script.send(&mut kinds(), &step),
        Answer::Accepted(row(renamed.clone()))
    );
    for (at, id) in [(0, "V1"), (1, "I1")] {
        let asked = json!({"object_ids": [id], "include_deleted_objects": true});
        assert_eq!((script.sent[at].0, &script.sent[at].1), (RETRIEVE, &asked));
    }
    let mut script = Script::new(vec![wrote(&written)]);
    assert_eq!(
        script.send(&mut kinds(), &taxed),
        Answer::Accepted(row(renamed.clone()))
    );
    assert_eq!(script.sent[0].2, taxed.within);
    assert!(taxed.within.is_some());

    // 書いた応答に、頼んだ色か、版か、中身が無い
    type Change = fn(&mut Value);
    let changes: [(&str, Change); 4] = [
        ("別の色", |item| {
            item["item_data"]["variations"][0]["id"] = json!("V2")
        }),
        ("番号が無い", |item| {
            item["item_data"]["variations"][0]["id"] = json!(null)
        }),
        ("版が無い", |item| item["version"] = json!(null)),
        ("中身が無い", |item| *own(item) = json!(null)),
    ];
    for (name, change) in changes {
        let mut written = written.clone();
        change(&mut written);
        let mut script = Script::new(vec![Ok(color()), Ok(found(item())), wrote(&written)]);
        assert_eq!(script.send(&mut kinds(), &step), Answer::Unknown, "{name}");
        if name != "別の色" {
            let mut script = Script::new(vec![wrote(&written)]);
            assert_eq!(
                script.send(&mut kinds(), &taxed),
                Answer::Unknown,
                "作る {name}"
            );
        }
        // 読んだ応答でも同じ。店が色をほかの商品へ移したのを、消えたと言わない
        let mut moved = item();
        change(&mut moved);
        for step in [&look(), &step] {
            let mut script = Script::new(vec![Ok(color()), Ok(found(moved.clone()))]);
            assert_eq!(
                script.send(&mut kinds(), step),
                Answer::Unknown,
                "読む {name}"
            );
        }
    }
    // 作った応答が、頼んだ商品の物でない。結ぶと、届いていない商品を届いたとみなす
    let two = |marks: [&str; 2]| {
        let mut item = item();
        let mut colors = vec![item["item_data"]["variations"][0].clone(); 2];
        for (color, mark) in colors.iter_mut().zip(marks) {
            color["item_variation_data"]["user_data"] = json!(mark);
        }
        colors[0]["id"] = json!("V9");
        item["item_data"]["variations"] = json!(colors);
        item
    };
    let changed = |change: Change| {
        let mut item = item();
        change(&mut item);
        item
    };
    let mut accepted = Vec::new();
    for (name, object) in [
        (
            "別の商品の印",
            changed(|item| own(item)["user_data"] = json!("p2")),
        ),
        (
            "印が無い",
            changed(|item| own(item)["user_data"] = json!(null)),
        ),
        (
            "消えた色",
            changed(|item| item["item_data"]["variations"][0]["is_deleted"] = json!(true)),
        ),
        ("親の番号が無い", changed(|item| item["id"] = json!(null))),
        (
            "親も、色の親の番号も無い",
            changed(|item| {
                item["id"] = json!(null);
                own(item)["item_id"] = json!(null);
            }),
        ),
        (
            "色の親が違う",
            changed(|item| own(item)["item_id"] = json!("I2")),
        ),
        (
            "色の版が無い",
            changed(|item| item["item_data"]["variations"][0]["version"] = json!(null)),
        ),
        ("色が 2 つで、先頭が別の商品の印", two(["p2", "p1"])),
        ("色が 2 つで、先頭が頼んだ印", two(["p1", "p2"])),
    ] {
        let answer = Script::new(vec![wrote(&object)]).send(&mut kinds(), &taxed);
        if answer != Answer::Unknown {
            accepted.push((name, answer));
        }
    }
    // `errors` が同居した応答は、どの要求でも、成功とみなさない
    let failed = |reply: Value| {
        let mut reply = reply;
        reply["errors"] = json!([{"code": "合成"}]);
        Ok(reply)
    };
    let done = || json!({ "catalog_object": item() });
    for (name, sending, replies) in [
        ("作る + errors", &taxed, vec![failed(done())]),
        (
            "直す + errors",
            &step,
            vec![Ok(color()), Ok(found(item())), failed(done())],
        ),
        ("色 + errors", &look(), vec![failed(color())]),
        (
            "親 + errors",
            &look(),
            vec![Ok(color()), failed(found(item()))],
        ),
    ] {
        let mut script = Script::new(replies);
        // 止めなければ、次の要求の応答が要る
        script.replies.push_back(Ok(found(item())));
        let answer = script.send(&mut kinds(), sending);
        if answer != Answer::Unknown {
            accepted.push((name, answer));
        }
    }
    assert_eq!(accepted, [], "成功とみなした");

    // 頼んだ番号の無い応答、消えた親
    let mut gone_item = item();
    gone_item["is_deleted"] = json!(true);
    for replies in [
        vec![Ok(found(
            json!({"type": "ITEM_VARIATION", "id": "V2", "is_deleted": true}),
        ))],
        vec![Ok(color()), Ok(found(gone_item))],
        vec![Ok(color()), Ok(json!({}))],
    ] {
        let mut script = Script::new(replies);
        assert_eq!(script.send(&mut kinds(), &look()), Answer::Unknown);
    }

    // 書かずに読む。見ていた値と違うか、消えていれば、直しも書かない
    let mut script = Script::new(vec![Ok(color()), Ok(found(item()))]);
    let read = Answer::NotWritten(row(values()));
    assert_eq!(script.send(&mut kinds(), &look()), read);
    let different: [Change; 4] = [
        |item| own(item)["price_money"]["amount"] = json!(110),
        |item| item["item_data"]["name"] = json!("青"),
        |item| own(item)["measurement_unit_id"] = json!("U-m"),
        |item| {
            let other = json!({"id": "V2", "item_variation_data": {}});
            let colors = item["item_data"]["variations"].as_array_mut();
            colors.unwrap().push(other);
        },
    ];
    for change in different {
        let mut now = item();
        change(&mut now);
        let mut script = Script::new(vec![Ok(color()), Ok(found(now))]);
        let answer = script.send(&mut kinds(), &step);
        assert!(matches!(answer, Answer::NotWritten(item) if item.values != Some(values())));
        assert_eq!(script.sent.len(), 2);
    }
    let gone = json!({"type": "ITEM_VARIATION", "id": "V1", "is_deleted": true});
    for step in [&look(), &step] {
        let mut script = Script::new(vec![Ok(found(gone.clone()))]);
        let answer = Answer::NotWritten(translate::gone("V1".to_string()));
        assert_eq!(script.send(&mut kinds(), step), answer);
    }
}

#[test]
fn test_square_items_req402_makes_missing_tax() {
    // REQ-402 / SPEC-RSYNC-D4: 要る税と単位だけを、その商品の前に 1 つ作る
    let create = |tax: &str, meter: bool| {
        let body = ItemValues {
            tax_rate: Some(tax.to_string()),
            meter,
            ..values()
        };
        sending(Step::Create(body))
    };
    let send_to = |square: &mut Square, kinds: &mut Kinds, sending: &Sending| {
        square.now = *sending.within.as_ref().unwrap().start();
        let mut call = |request: &Request, within: Within| square.call(request, &within);
        send(&mut call, LOCATION, kinds, sending)
    };
    let read_kinds = |square: &mut Square| {
        let mut call = |request: &Request, within: Within| square.call(request, &within);
        read(&mut call, LOCATION, None).unwrap().kinds
    };
    let mut square = Square::new();
    let mut kinds = read_kinds(&mut square);
    assert_eq!(kinds, Kinds::default());
    let mut key = 0;
    let mut send_new = |square: &mut Square, kinds: &mut Kinds, tax: &str, meter: bool| {
        key += 1;
        let sending = Sending {
            send_key: format!("k{key}"),
            product_code: format!("p{key}"),
            ..create(tax, meter)
        };
        send_to(square, kinds, &sending)
    };
    // 非課税の個数の商品には、何も作らない
    let accepted = |answer: Answer| matches!(answer, Answer::Accepted(_));
    assert!(accepted(send_new(&mut square, &mut kinds, "0", false)));
    assert_eq!(
        (square.count("TAX"), square.count("MEASUREMENT_UNIT")),
        (0, 0)
    );
    assert!(accepted(send_new(&mut square, &mut kinds, "10", false)));
    assert_eq!(
        (square.count("TAX"), square.count("MEASUREMENT_UNIT")),
        (1, 0)
    );
    assert!(accepted(send_new(&mut square, &mut kinds, "8", true)));
    assert_eq!(
        (square.count("TAX"), square.count("MEASUREMENT_UNIT")),
        (2, 1)
    );
    let sent = &square.received[square.received.len() - 3..];
    let keys: Vec<&Value> = sent
        .iter()
        .map(|(_, body)| &body["idempotency_key"])
        .collect();
    assert!(keys[0] != keys[1] && keys[2] == "k3", "{keys:?}");
    let made = |at: usize| {
        let mut object = sent[at].1["object"].clone();
        object.as_object_mut().unwrap().remove("id");
        object
    };
    let tax8 = json!({"type": "TAX", "present_at_all_locations": true, "tax_data": {
        "name": "消費税8%", "percentage": "8", "inclusion_type": "INCLUSIVE",
        "calculation_phase": "TAX_SUBTOTAL_PHASE", "applies_to_custom_amounts": false,
        "enabled": true}});
    let meter = json!({"type": "MEASUREMENT_UNIT", "present_at_all_locations": true,
        "measurement_unit_data": {"measurement_unit": {"length_unit": "METRIC_METER"},
            "precision": 2}});
    assert_eq!((made(0), made(1)), (tax8, meter));
    let first = &square
        .received
        .iter()
        .filter(|(path, _)| path == WRITE)
        .nth(1)
        .unwrap()
        .1;
    let tax10 = &first["object"]["tax_data"];
    assert_eq!(tax10["name"], "消費税10%");
    assert_eq!(
        tax10["applies_to_custom_amounts"], true,
        "金額だけの会計にも付ける"
    );
    // 在る物を使う
    let mut again = read_kinds(&mut square);
    assert_eq!(again, kinds);
    assert!(accepted(send_new(&mut square, &mut again, "10", true)));
    assert_eq!(
        (square.count("TAX"), square.count("MEASUREMENT_UNIT")),
        (2, 1)
    );
    assert_eq!(square.broken, Vec::<String>::new());

    // 直すときは、税を替えるときだけ作る。書かない直しのためには作らない
    let mut square = Square::new();
    let external_id = square.hand("赤", 100, "0", Some("4900000000016"), Some("4900000000016"));
    let seen = square.values(&external_id).unwrap();
    let mut kinds = read_kinds(&mut square);
    let mut fix = |square: &mut Square, seen: &ItemValues, body: ItemValues| {
        let step = Step::Update {
            external_id: external_id.clone(),
            seen: seen.clone(),
            body,
        };
        let sending = Sending {
            send_key: format!("k{}", square.received.len()),
            within: None,
            ..sending(step)
        };
        let mut call = |request: &Request, within: Within| square.call(request, &within);
        send(&mut call, LOCATION, &mut kinds, &sending)
    };
    let taxed = ItemValues {
        tax_rate: Some("8".to_string()),
        ..seen.clone()
    };
    let old = ItemValues {
        name: "前".to_string(),
        ..seen.clone()
    };
    assert!(matches!(
        fix(&mut square, &old, taxed.clone()),
        Answer::NotWritten(_)
    ));
    assert_eq!(square.count("TAX"), 0);
    assert!(accepted(fix(&mut square, &seen, taxed.clone())));
    assert_eq!(square.count("TAX"), 1);
    // 税を替えない改名では、税を作らない
    let renamed = ItemValues {
        name: "紅".to_string(),
        ..taxed.clone()
    };
    assert!(accepted(fix(&mut square, &taxed, renamed)));
    assert_eq!(square.count("TAX"), 1);

    // 小数 1 桁の m は使わない。2 つ目は作れないので、その商品が断られる
    let mut square = Square::new();
    let mut coarse = Kinds::new(&[unit("U1", "METRIC_METER", 1)]).unwrap();
    square.hook = Some(Box::new(|_, path, body| {
        let unit = path == WRITE && body["object"]["type"] == "MEASUREMENT_UNIT";
        unit.then_some(Fault::Refused(400, "INVALID_VALUE"))
    }));
    let answer = send_to(&mut square, &mut coarse, &create("0", true));
    assert_eq!((answer, square.live().len()), (Answer::Refused, 0));

    // 同じ意味の物が 2 つ在れば、番号の小さいほう
    let two = Kinds::new(&[tax("T2", "10.0"), tax("T1", "10"), tax("T0", "8.0")]).unwrap();
    assert_eq!(two.find(Meaning::Tax10), Some("T1"));
    // 頼んだ意味でないか、版が無いか、消えたか、`errors` の在る税が返れば、商品を書かない
    let mut no_version = tax("T3", "10.0");
    no_version["version"] = json!(null);
    let mut gone = tax("T3", "10.0");
    gone["is_deleted"] = json!(true);
    for wrong in [
        json!({"catalog_object": tax("T3", "5.0")}),
        json!({"catalog_object": no_version}),
        json!({"catalog_object": gone}),
        json!({"catalog_object": tax("T3", "10.0"), "errors": [{"code": "合成"}]}),
    ] {
        let mut script = Script::new(vec![Ok(wrong.clone()), Ok(json!({}))]);
        let answer = script.send(&mut Kinds::default(), &create("10", false));
        assert_eq!((answer, script.sent.len()), (Answer::Unknown, 1), "{wrong}");
    }
    // 店が先に作った、小数 3 桁の m は使う
    let mut fine = Kinds::new(&[unit("U3", "METRIC_METER", 3)]).unwrap();
    let mut script = Script::new(vec![Ok(json!({}))]);
    script.send(&mut fine, &create("0", true));
    let own = own(&mut script.sent[0].1["object"]).take();
    assert_eq!(own["measurement_unit_id"], "U3");
}
