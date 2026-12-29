//! レジの商品との照合の試験（37、SPEC-RITEM-D1〜D8）。データは全部合成で、通信しない。

mod world;

use super::judge::Verdict;
use super::*;
use serde_json::{json, Value};
use world::{instore, number, values, Fate, Stuck, World, MINUTE};

#[test]
fn test_register_items_req402_random_operations_keep_the_rules() {
    // REQ-402 / SPEC-RITEM-D1〜D8 / T12: 決まった種の 1,000 通り。どこかで決まりが破れれば、その種を出す
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8) as u64);
    let seeds: u64 = 1_000;
    let run = |first: u64| {
        let (mut broken, mut twins) = (Vec::new(), 0);
        for seed in (first..seeds).step_by(threads as usize) {
            match std::panic::catch_unwind(|| World::run(seed)) {
                Ok(count) => twins += count,
                Err(_) => broken.push(seed),
            }
        }
        (broken, twins)
    };
    let (mut broken, mut twins) = (Vec::new(), 0);
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..threads)
            .map(|first| scope.spawn(move || run(first)))
            .collect();
        for run in runs {
            let (seeds, count) = run.join().unwrap();
            broken.extend(seeds);
            twins += count;
        }
    });
    println!("人にも分けられない組: {twins}");
    assert!(broken.is_empty(), "決まりが破れた種: {broken:?}");
}

/// 断られて、理由にその文が在る
#[track_caller]
fn refused_with<T: std::fmt::Debug>(result: Result<T, BizError>, part: &str) {
    let error = result.expect_err("断る");
    let expected =
        matches!(&error, BizError::ValidationFailed(_)) && error.to_string().contains(part);
    assert!(expected, "「{part}」を期待: {error}");
}

fn body_of(sending: &Sending) -> &ItemValues {
    match &sending.step {
        Step::Create(body) | Step::Update { body, .. } => body,
        Step::Look { .. } => panic!("送る値の無い段"),
    }
}

// ---- T1

#[test]
fn test_register_items_req402_new_products_and_price_changes_come_first() {
    // REQ-402 / SPEC-RITEM-D1・D5 / T1: どの登録の道も、レジのために何もしない。直し、登録の新しい順に出る
    use crate::biz::inventory_service::drafts::{commit_receiving_draft, save_receiving_draft};
    use crate::biz::product_service::{batch, create_product};
    let mut w = World::empty();
    let product = |name: &str, jan: &str| {
        json!({"jan_code": number(jan), "name": name, "department_id": 1, "selling_price": 500,
            "cost_price_centi": 300, "tax_rate": "10", "stock_unit": "pcs", "initial_stock": 1,
            "maker_code": null, "supplier_id": null, "idempotency_key": name})
    };
    let request = serde_json::from_value(product("単独", "A")).unwrap();
    create_product(&mut w.conn, request).unwrap();
    let row = json!({"row_id": "1", "jan_code": number("B"), "no_jan": false, "name": "まとめて",
        "department_id": 1, "selling_price": 500, "cost_price_centi": 300, "tax_rate": "10",
        "stock_unit": "pcs", "initial_stock": 1, "maker_code": null, "supplier_id": null});
    let request =
        json!({"idempotency_key": "b", "rows": [row], "confirmations": [], "price_changes": []});
    batch::create_product_batch(&mut w.conn, serde_json::from_value(request).unwrap()).unwrap();
    let new = json!({"jan_code": number("C"), "no_jan": false, "department_id": 1,
        "selling_price": "500", "normal_cost": "300", "manual_cost": true, "maker_code": "",
        "supplier_id": null, "tax_rate": "10", "editing": false});
    let line = json!({"row_id": "1", "product_code": null, "product_name": "仕入れ",
        "stock_unit": "pcs", "quantity": "3", "cost_price": "300", "new_product": new,
        "auto_numbers": []});
    let input = json!({"receiving_date": "2026-12-12", "wholesaler_id": null, "supplier_id": null,
        "note": "", "rows": [line]});
    let draft = json!({"draft_id": "D", "revision": 0, "input": input});
    save_receiving_draft(&mut w.conn, serde_json::from_value(draft).unwrap()).unwrap();
    let commit = json!({"draft_id": "D", "revision": 1, "idempotency_key": "r", "confirmations": [],
        "year_answer": null, "count_answers": []});
    commit_receiving_draft(&mut w.conn, serde_json::from_value(commit).unwrap()).unwrap();
    assert_eq!(w.counts(), (3, 0));
    let names = [(); 3].map(|()| body_of(&w.step(Fate::Ok)).name.clone());
    assert_eq!(names, ["仕入れ", "まとめて", "単独"]);
    assert_eq!(w.take(), None);
    assert_eq!(w.found(), Differences::default(), "どれも無ければ空");

    // 一度も最後まで読んでいなければ、送らない
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    assert_eq!(w.take(), None);
    assert!(w.sends().is_empty());

    // 大量の登録が並んでいても、直しと、後から登録した商品が先
    let mut w = World::sent();
    for n in 0..5 {
        w.add(&format!("old{n}"), &format!("前{n}"), 100, None);
    }
    w.step(Fate::Ok);
    w.reprice("p", 120);
    w.replace("p");
    w.add("new", "新", 100, None);
    let order = [(); 3].map(|()| w.step(Fate::Ok).product_code);
    assert_eq!(order, ["p", "new", "old3"]);
    // 0 円は送らずに、画面に出す
    let mut w = World::empty();
    w.add("p", "赤", 0, Some("J1"));
    w.calm(2);
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "zero"));
    w.reprice("p", 100);
    w.rest();
    assert_eq!(w.at("v001"), Some(100));
    let mut w = World::empty();
    w.add_as("p", "赤", 100, Some("J1"), 0, "10", false);
    w.calm(1);
    w.reprice("p", 0);
    w.rename("p", "紅");
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "zero"));
    assert_eq!(w.reg["v001"].v.name, "紅", "名前は届く");
    // 廃番は作らず、レジに在れば直す
    let mut w = World::sent();
    w.add("q", "青", 100, Some("J2"));
    w.discontinue("q");
    w.discontinue("p");
    w.rename("p", "紅");
    w.rest();
    assert_eq!(w.live().len(), 1);
    assert_eq!(w.reg["v001"].v.name, "紅");
}

#[test]
fn test_register_items_req402_three_thousand_products_go_on_after_restart() {
    // REQ-402 / SPEC-RITEM-D1・D5 / AC4: 3,000 商品を、途中で閉じても続きから、1 つずつ送り終える
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inventory.db");
    let open = || crate::db::init_database(path.to_str().unwrap()).unwrap();
    let mut conn = open();
    let add = |conn: &DbConnection, code: &str| {
        let product = product_repo::NewProduct {
            name: format!("商品 {code}"),
            jan_code: Some(number(code)),
            stock_quantity: 5,
            ..crate::db::test_support::new_product(code)
        };
        product_repo::insert_product(conn, &product).unwrap();
    };
    let tx = conn.transaction().unwrap();
    for n in 0..3_000 {
        add(&tx, &format!("P{n:04}"));
    }
    tx.commit().unwrap();
    read(&mut conn, Vec::new(), "1", None).unwrap();
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let mut created: BTreeMap<String, String> = BTreeMap::new();
    let (mut spent, mut longest, mut calls) = (std::time::Duration::ZERO, Default::default(), 0);
    let mut select = |conn: &mut DbConnection| {
        let start = std::time::Instant::now();
        let sending = next(conn, "1", now).unwrap();
        let took = start.elapsed();
        (spent, longest, calls) = (spent + took, took.max(longest), calls + 1);
        sending
    };
    let mut reply = |conn: &mut DbConnection, sending: Sending| {
        let (external_id, values) = match sending.step {
            Step::Create(body) => {
                let id = format!("v-{}", sending.product_code);
                let key = created.insert(sending.product_code.clone(), sending.send_key.clone());
                assert_eq!(key, None, "同じ商品を 2 度作った");
                (id, body)
            }
            Step::Update {
                external_id, body, ..
            } => (external_id, body),
            Step::Look { .. } => panic!("待つ直しは無い"),
        };
        let item = RegisterItem {
            external_id,
            mark: Some(sending.product_code),
            values: Some(values),
        };
        assert!(done(conn, &sending.send_key, Answer::Accepted(item)).unwrap());
    };
    for n in 0..1_500 {
        let sending = select(&mut conn).unwrap();
        assert_eq!(sending.product_code, format!("P{:04}", 2_999 - n));
        reply(&mut conn, sending);
    }
    // 送っている途中で閉じ、開き直す。途中の 1 つは、最後に同じキーで送り直す
    let lost = select(&mut conn).unwrap();
    drop(conn);
    let mut conn = open();
    let price = ProductUpdateRequest {
        selling_price: Some(600),
        ..Default::default()
    };
    crate::biz::product_service::update_product(&mut conn, "P2999", &price).unwrap();
    assert_eq!(tag_replaced(&mut conn, "P2999", 600).unwrap(), Some(500));
    add(&conn, "today");
    for product_code in ["P2999", "today", "P1498"] {
        let sending = select(&mut conn).unwrap();
        assert_eq!(sending.product_code, product_code);
        reply(&mut conn, sending);
    }
    let mut last = None;
    while let Some(sending) = select(&mut conn) {
        last = Some(sending.clone());
        reply(&mut conn, sending);
    }
    let last = last.unwrap();
    assert_eq!((last.send_key, last.step), (lost.send_key, lost.step));
    assert_eq!(created.len(), 3_001);
    assert_eq!(differences(&mut conn).unwrap(), Differences::default());
    println!(
        "next {calls} 回: 平均 {:?}、最大 {longest:?}",
        spent / calls
    );
}

#[test]
fn test_register_items_req402_prints_how_long_it_holds_the_db() {
    // REQ-402 / 39 SPEC-RSYNC-D1: 3,000 商品とレジの 5,000 点で、DB を持つ時間を出す。0.2 秒を越えたら直し方を決める
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inventory.db");
    let mut conn = crate::db::init_database(path.to_str().unwrap()).unwrap();
    let add = |conn: &DbConnection, n: usize| {
        let product = product_repo::NewProduct {
            name: format!("商品 {n}"),
            jan_code: Some(number(&n.to_string())),
            ..crate::db::test_support::new_product(&format!("P{n:04}"))
        };
        product_repo::insert_product(conn, &product).unwrap();
    };
    let tx = conn.transaction().unwrap();
    (0..3_000).for_each(|n| add(&tx, n));
    tx.commit().unwrap();
    // 2,900 点は番号で結ばれ、50 点は名前だけが同じ候補、残りは店の商品と関わらない
    let items = |price: i64| -> Vec<RegisterItem> {
        let item = |n: usize| {
            let jan = (n < 2_900).then(|| n.to_string());
            let name = if n < 2_950 { n } else { n + 10_000 };
            let name = format!("商品 {name}");
            RegisterItem {
                external_id: format!("v{n:04}"),
                mark: None,
                values: Some(values(&name, price, jan.as_deref(), None)),
            }
        };
        (0..5_000).map(item).collect()
    };
    let took = |what: &str, work: &mut dyn FnMut()| {
        let start = std::time::Instant::now();
        work();
        println!("{what}: {:?}", start.elapsed());
    };
    let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let first = items(500);
    took("read（初めての全部）", &mut || {
        read(&mut conn, first.clone(), "1", None).unwrap();
    });
    took("read（変わっていない全部）", &mut || {
        read(&mut conn, first.clone(), "2", Some("1")).unwrap();
    });
    let changed = items(510);
    took("read（全部の売価が変わった）", &mut || {
        read(&mut conn, changed.clone(), "3", Some("2")).unwrap();
    });
    took("differences（保存する物が無い）", &mut || {
        let found = differences(&mut conn).unwrap();
        assert_eq!(
            (found.open_items.len(), found.to_choose.len()),
            (2_100, 2_900)
        );
    });
    add(&conn, 13_000); // 関わらなかった品と、名前が同じになる
    took(
        "differences（新しい候補を保存する）",
        &mut || {
            let found = differences(&mut conn).unwrap();
            let candidates = found
                .open_items
                .iter()
                .filter(|open| !open.candidates.is_empty());
            assert_eq!(candidates.count(), 51);
        },
    );
    let mut sending = None;
    took("next", &mut || {
        sending = next(&mut conn, "3", now).unwrap();
    });
    // 結んだ品の SKU の直し。書かずに読んだ答えは、商品も読む
    let update = sending.take().unwrap();
    let Step::Update {
        external_id,
        seen,
        body,
    } = update.step
    else {
        panic!("直しが先");
    };
    let mut answer = |answer: fn(RegisterItem) -> Answer, values: ItemValues, key: &str| {
        let item = RegisterItem {
            external_id: external_id.clone(),
            mark: None,
            values: Some(values),
        };
        let start = std::time::Instant::now();
        assert!(done(&mut conn, key, answer(item)).unwrap());
        println!("done: {:?}", start.elapsed());
        next(&mut conn, "3", now).unwrap().unwrap().send_key
    };
    let again = answer(Answer::NotWritten, seen, &update.send_key);
    answer(Answer::Accepted, body, &again);
}

// ---- T2・T3

#[test]
fn test_register_items_req402_judges_each_field() {
    // REQ-402 / SPEC-RITEM-D2 / T2: 項目ごとに、同じ・送る・店が選ぶ・0 円
    let seen = values("赤", 100, Some("J1"), Some("J1"));
    let all = |values: &ItemValues| -> Base {
        let entry = |field: Field| (field.key().to_string(), field.of(values));
        Field::ALL.map(entry).into_iter().collect()
    };
    let base = all(&seen);
    let sent = |body: ItemValues| Verdict {
        body: Some(body),
        ask: vec![],
        zero: false,
    };
    let asked = |ask: Vec<Field>| Verdict {
        body: None,
        ask,
        zero: false,
    };
    // 同じなら、`base` が無くても何もしない
    assert_eq!(judge(&seen, &seen, &Base::new()), asked(vec![]));
    let app = ItemValues {
        name: "紅".to_string(),
        price_yen: Some(120),
        tax_rate: Some("8".to_string()),
        jan: Some(number("J2")),
        sku: Some(number("J2")),
        ..seen.clone()
    };
    // アプリだけの直しは、全部送る
    assert_eq!(judge(&app, &seen, &base), sent(app.clone()));
    // 一致した値が無いか、レジも直していれば、SKU のほかは店が選ぶ。JAN を選ぶ間は、SKU も待つ
    let four = vec![Field::Name, Field::Price, Field::Tax, Field::Jan];
    assert_eq!(judge(&app, &seen, &Base::new()), asked(four.clone()));
    let other = values("青", 90, Some("J3"), Some("J3"));
    let mut register_too = all(&other);
    register_too.insert("tax_rate".to_string(), json!("0"));
    assert_eq!(judge(&app, &seen, &register_too), asked(four));
    let same_jan = ItemValues {
        jan: seen.jan.clone(),
        sku: Some(instore("p")),
        ..seen.clone()
    };
    assert_eq!(
        judge(&same_jan, &seen, &Base::new()),
        sent(same_jan.clone())
    );
    // 店が選ぶ前の売価が在っても、改名は送れる。送る値の売価は、レジの値のまま
    let mut no_price = base.clone();
    no_price.remove("price_yen");
    let renamed = ItemValues {
        name: "紅".to_string(),
        ..seen.clone()
    };
    let both = ItemValues {
        price_yen: Some(120),
        ..renamed.clone()
    };
    let verdict = judge(&both, &seen, &no_price);
    assert_eq!(
        (verdict.body, verdict.ask),
        (Some(renamed), vec![Field::Price])
    );
    // 空で一致したことと、一致した値が無いことは別
    let empty = ItemValues {
        jan: None,
        ..seen.clone()
    };
    assert_eq!(judge(&seen, &empty, &all(&empty)).ask, []);
    let mut unknown = all(&empty);
    unknown.remove("jan");
    assert_eq!(judge(&seen, &empty, &unknown).ask, [Field::Jan]);
    // 0 円は送らない。店が選ぶほうが先
    let zero = ItemValues {
        price_yen: Some(0),
        ..seen.clone()
    };
    let verdict = judge(&zero, &seen, &base);
    assert_eq!((verdict.body, verdict.zero), (None, true));
    let verdict = judge(&zero, &seen, &no_price);
    assert_eq!((verdict.ask, verdict.zero), (vec![Field::Price], false));
    // まとまった商品の、名前と税は比べない
    let shared = ItemValues {
        shared: true,
        ..seen.clone()
    };
    let verdict = judge(&app, &shared, &base);
    let body = ItemValues {
        name: "赤".to_string(),
        tax_rate: Some("10".to_string()),
        shared: true,
        ..app.clone()
    };
    assert_eq!(verdict, sent(body));
    assert_eq!(
        judge(&app, &shared, &Base::new()).ask,
        [Field::Price, Field::Jan]
    );

    // まとめた商品には売価だけが届く
    let mut w = World::sent();
    w.share("v001", true);
    w.rename("p", "紅");
    w.set_tax("p", ProductTaxRate::Rate8);
    w.reprice("p", 120);
    w.replace("p");
    w.rest();
    let v = &w.reg["v001"].v;
    assert_eq!((v.name.as_str(), v.price_yen), ("赤", Some(120)));
    assert_eq!(v.tax_rate.as_deref(), Some("10"));
    // 決めた後にまとめられたら、書かない
    let mut w = World::sent();
    w.rename("p", "紅");
    let sending = w.take().unwrap();
    w.share("v001", true);
    w.send(&sending, Fate::Ok);
    w.rest();
    assert_eq!(w.reg["v001"].v.name, "赤");

    // まとまっている間に同じだった名前と税は、一致した値でない。分けた後に違えば、店が選ぶ
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    let grouped = ItemValues {
        shared: true,
        ..values("赤", 100, Some("J1"), Some("J1"))
    };
    w.hand(grouped, Some("p"));
    w.calm(1);
    assert_eq!(w.current("p").as_deref(), Some("v001"));
    w.rename("p", "紅");
    w.set_tax("p", ProductTaxRate::Rate8);
    w.calm(1);
    w.share("v001", false);
    w.rest();
    assert_eq!(w.state("p"), "ask");
    let v = &w.reg["v001"].v;
    assert_eq!((v.name.as_str(), v.tax_rate.as_deref()), ("赤", Some("10")));

    // 商品名の前後の空白は取る。中の空白は残る
    let mut w = World::empty();
    w.add("p", " 赤\u{3000}", 100, Some("J1"));
    w.calm(2);
    assert_eq!((w.state("p").as_str(), w.sends().len()), ("", 0));
    w.rename("p", "\u{3000}紅 糸 ");
    w.rest();
    assert_eq!(w.reg["v001"].v.name, "紅 糸");
    assert_eq!(w.state("p"), "");

    // 返った値が送った値と違えば、送った値を「一致した値」にしない。後で店に聞く
    for by_mark in [false, true] {
        let mut w = World::empty();
        w.add("p", "赤", 100, Some("J1"));
        let sending = w.take().unwrap();
        if by_mark {
            w.send(&sending, Fate::Lost);
            w.shop_edit("v001", "price_yen", json!(110));
            w.now += MINUTE;
            w.pull();
        } else {
            let item = values("赤", 110, Some("J1"), Some("J1"));
            let i = w.put(item.clone(), Some("p"), Some("p"), true, 0);
            let item = RegisterItem {
                external_id: i,
                mark: Some("p".to_string()),
                values: Some(item),
            };
            w.answered(&sending, Answer::Accepted(item));
        }
        w.reprice("p", 130);
        w.replace("p");
        w.shop_edit("v001", "price_yen", json!(100));
        w.rest();
        assert_eq!(
            (w.at("v001"), w.state("p").as_str()),
            (Some(100), "ask"),
            "印で結ぶ: {by_mark}"
        );
    }
    // 返事を待つ間に、アプリも返った値に直していた。それでも、`done` は送った項目の一致を残さない
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let sending = w.take().unwrap();
    let item = values("赤", 110, Some("J1"), Some("J1"));
    let external_id = w.put(item.clone(), Some("p"), Some("p"), true, 0);
    w.reprice("p", 110);
    w.replace("p");
    let item = RegisterItem {
        external_id,
        mark: Some("p".to_string()),
        values: Some(item),
    };
    w.answered(&sending, Answer::Accepted(item));
    let base: Value = serde_json::from_str(&w.items()["v001"].base).unwrap();
    assert_eq!((&base["name"], base.get("price_yen")), (&json!("赤"), None));
    assert_eq!(w.agreed("v001", "price_yen"), None, "見張りも覚えない");

    // 値を直した商品でも同じ。前の一致も残さない
    let mut w = World::sent();
    assert_eq!(w.agreed("v001", "price_yen"), Some(&json!(100)));
    w.reprice("p", 120);
    w.replace("p");
    let sending = w.take().unwrap();
    w.shop_edit("v001", "price_yen", json!(110));
    let item = RegisterItem {
        external_id: "v001".to_string(),
        mark: Some("p".to_string()),
        values: Some(w.reg["v001"].v.clone()),
    };
    w.answered(&sending, Answer::Accepted(item));
    let base: Value = serde_json::from_str(&w.items()["v001"].base).unwrap();
    assert_eq!((&base["name"], base.get("price_yen")), (&json!("赤"), None));
    assert_eq!(w.agreed("v001", "price_yen"), None, "見張りも忘れる");
}

#[test]
fn test_register_items_req402_rename_keeps_the_price_question() {
    // REQ-402 / SPEC-RITEM-D2・D6 / T3: 改名だけが届き、売価の問いは残る
    let mut w = World::sent();
    w.shop_edit("v001", "price_yen", json!(110));
    w.calm(1);
    w.rename("p", "紅");
    w.rest();
    assert_eq!(w.state("p"), "ask");
    let v = &w.reg["v001"].v;
    assert_eq!((v.name.as_str(), v.price_yen), ("紅", Some(110)));

    // アプリが書いていない 120 円を、店がレジで付けた。アプリは 130 円。聞かずに上書きしない
    for lost in [false, true] {
        let mut w = World::empty();
        w.add_as("p", "赤", 100, Some("J1"), 0, "10", false);
        w.calm(1);
        w.reprice("p", 120);
        let sending = w.take().unwrap();
        if lost {
            w.send(&sending, Fate::Gone);
        }
        w.reprice("p", 130);
        w.shop_edit("v001", "price_yen", json!(120));
        if !lost {
            w.send(&sending, Fate::Ok);
        }
        w.rest();
        assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(120), "ask"));
    }

    // 読んだ時に両方が 120 円だった。間に送信を選ばなくても、店がレジで 100 円へ戻した値を上書きしない
    let mut w = World::sent();
    w.shop_edit("v001", "price_yen", json!(120));
    w.reprice("p", 120);
    w.replace("p");
    w.now += MINUTE;
    w.pull();
    w.shop_edit("v001", "price_yen", json!(100));
    w.now += MINUTE;
    w.pull();
    assert_eq!((w.take(), w.state("p").as_str()), (None, "ask"));

    // 書かずに読み直した値か、改名だけが通った返事で、両方が 120 円だった。次の `next` の前に
    // 回が終わるか、アプリを閉じても、店がレジで 100 円へ戻した値を上書きしない
    let base = |w: &World| -> Value { serde_json::from_str(&w.items()["v001"].base).unwrap() };
    let cases = ["次の送信を選ぶ", "回が終わる", "開き直す"];
    for (between, renamed) in cases.into_iter().flat_map(|at| [(at, false), (at, true)]) {
        let mut w = World::sent();
        if renamed {
            w.shop_edit("v001", "price_yen", json!(110));
            w.calm(1);
            w.rename("p", "紅");
        }
        w.reprice("p", 120);
        w.replace("p");
        let sending = w.take().unwrap();
        if renamed {
            // 番号で読んだ後、書く直前に、店がレジも 120 円に直す
            let Answer::Accepted(mut item) = w.deliver(&sending, 0) else {
                panic!("改名は通る");
            };
            w.shop_edit("v001", "price_yen", json!(120));
            item.values = Some(w.reg["v001"].v.clone());
            assert!(w.answered(&sending, Answer::Accepted(item)));
            assert_eq!(base(&w)["name"], "紅");
        } else {
            w.shop_edit("v001", "price_yen", json!(120));
            assert!(w.send(&sending, Fate::Ok));
        }
        assert_eq!(base(&w)["price_yen"], 120, "{between}、改名: {renamed}");
        match between {
            "次の送信を選ぶ" => assert_eq!(w.take(), None),
            "回が終わる" => {}
            _ => w.reopen(),
        }
        w.shop_edit("v001", "price_yen", json!(100));
        w.rest();
        let shown = (w.at("v001"), w.state("p"));
        assert_eq!(shown, (Some(100), "ask".to_string()), "{between}");
        w.choose_now("p", Side::App).unwrap();
        w.rest();
        assert_eq!(w.at("v001"), Some(120));
    }

    // 店が結んだ後は、`next` が一致を記録する。次の読取りの前に直した名前を、聞かずに送る
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.hand(values("赤", 100, None, None), Some("p"));
    w.pull();
    w.link("v001", "p").unwrap();
    assert_eq!(base(&w), json!({}));
    assert_eq!(w.take(), None, "JAN は店が選ぶ");
    w.rename("p", "紅");
    assert_eq!(body_of(&w.step(Fate::Ok)).name, "紅");
    assert_eq!(w.reg["v001"].v.name, "紅");

    // レジで色がまとまっている間に読み直した名前と税は、同じでも一致の記録に入れない
    let mut w = World::new();
    let grouped = ItemValues {
        shared: true,
        ..values("赤", 100, Some("J1"), Some("J1"))
    };
    w.hand(grouped, Some("p"));
    w.pull();
    w.add_as("p", "赤", 100, Some("J1"), 0, "10", false);
    w.link("v001", "p").unwrap();
    assert_eq!(w.take(), None, "売価の一致だけを記録する");
    w.reprice("p", 120);
    let sending = w.take().unwrap();
    w.shop_edit("v001", "price_yen", json!(120));
    assert!(w.send(&sending, Fate::Ok));
    let expected = json!({"price_yen": 120, "jan": number("J1"), "sku": number("J1")});
    assert_eq!(base(&w), expected);
    w.rename("p", "紅");
    w.set_tax("p", ProductTaxRate::Rate8);
    w.share("v001", false);
    w.rest();
    assert_eq!(w.state("p"), "ask");
    let v = &w.reg["v001"].v;
    assert_eq!((v.name.as_str(), v.tax_rate.as_deref()), ("赤", Some("10")));

    // 100 円で作って返事を失い、130 円に直してから、印で結ぶ
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    w.step(Fate::Lost);
    w.reprice("p", 130);
    w.replace("p");
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "ask"));
}

// ---- T4・T5・T15: 値札

#[test]
fn test_old_tag_price_req402_waits_until_the_tag_is_replaced() {
    // REQ-402 / SPEC-RITEM-D3 / T4 / AC3: 値札を替えるまで、レジは貼ってある額
    use crate::biz::inventory_service::create_transfer;
    use crate::biz::product_service::batch::create_product_batch;
    let start = |price: i64, stock: i64| {
        let mut w = World::empty();
        w.add_as("p", "赤", price, Some("J1"), stock, "10", false);
        w.calm(1);
        w
    };
    // 売価を書く 2 つの道のどちらでも、表の 3 行のとおり
    let mut w = start(100, 5);
    for _ in 0..2 {
        w.reprice("p", 120);
        assert_eq!(w.tag("p"), Some(100), "貼ってある額");
        w.reprice("p", 130);
        assert_eq!(w.tag("p"), Some(100), "2 回続けて直しても、初めの札");
        w.rest();
        assert_eq!((w.at("v001"), w.found().old_tags), (Some(100), 1));
        w.reprice("p", 100);
        assert_eq!(w.tag("p"), None, "前の額へ戻した");
    }
    w.reprice("p", 120);
    w.reprice("p", 140);
    w.replace("p");
    w.rest();
    assert_eq!((w.at("v001"), w.found().old_tags), (Some(140), 0));
    // 替える値札が無い: 在庫が 0、または 0 円
    for (price, stock) in [(100, 0), (0, 5)] {
        for twice in [false, true] {
            let mut w = start(price, stock);
            if twice {
                w.reprice("p", 110);
            }
            w.reprice("p", 120);
            let tag = (twice && stock > 0).then_some(110);
            assert_eq!(w.tag("p"), tag, "{price} 円・在庫 {stock}・{twice}");
        }
    }
    // 写しが 0 でも、範囲が 0〜1 なら、札は在る
    let mut w = start(100, 5);
    w.doubt("p");
    w.reprice("p", 120);
    w.rest();
    assert_eq!((w.tag("p"), w.at("v001")), (Some(100), Some(100)));
    w.restock("p");
    assert_eq!(w.tag("p"), Some(100), "棚に残る間の仕入れ");

    // 売り切れれば今の売価。入荷すれば、前の額は残らない
    let mut w = start(100, 5);
    w.reprice("p", 120);
    w.calm(1);
    w.sell_out("p");
    assert_eq!(w.tag("p"), Some(100), "0 になった時には消さない");
    w.calm(1);
    assert_eq!((w.at("v001"), w.found().old_tags), (Some(120), 0));
    w.restock("p");
    assert_eq!(w.tag("p"), None);
    w.rest();
    assert_eq!(w.at("v001"), Some(120));
    // 在庫が無い間に減る廃棄では、消さない
    let mut w = start(100, 5);
    w.reprice("p", 120);
    w.mistake("p");
    w.mistaken_disposal("p");
    assert_eq!(w.tag("p"), Some(100));
    // 詰め替えで増えたときも同じ
    let mut w = start(100, 5);
    w.add("bulk", "箱", 100, None);
    w.reprice("p", 120);
    w.sell_out("p");
    let request = json!({"idempotency_key": "t", "transfer_date": "2026-12-20", "items": [
        {"product_code": "bulk", "direction": "out", "quantity": 1},
        {"product_code": "p", "direction": "in", "quantity": 9}]});
    create_transfer(&mut w.conn, serde_json::from_value(request).unwrap()).unwrap();
    assert_eq!(w.tag("p"), None);

    // 数を 0 と打って直すか、間違えた廃棄を取り消せば、前の額も戻る
    let mut w = start(100, 5);
    w.reprice("p", 120);
    w.mistake("p");
    w.calm(1);
    assert_eq!(w.at("v001"), Some(120), "0 の間は、替える札が無い");
    // 売価が変わらない保存（商品の変更と価格改定の両方）では、決め直さない
    w.reprice("p", 120);
    w.reprice("p", 120);
    w.correct("p");
    w.rest();
    assert_eq!((w.tag("p"), w.at("v001")), (Some(100), Some(100)));
    let record = w.mistaken_disposal("p");
    w.calm(1);
    assert_eq!(w.at("v001"), Some(120));
    w.cancel_disposal("p", record);
    w.rest();
    assert_eq!((w.tag("p"), w.at("v001")), (Some(100), Some(100)));
    w.ghost_receipt("p");
    assert_eq!(w.tag("p"), Some(100), "棚に残る間の仕入れの取り消し");

    // 古い札が残る品は、その額で登録してから直す
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    w.reprice("p", 120);
    w.rest();
    assert_eq!(w.at("v001"), Some(100));

    // まとめての価格改定（商品 CSV の売価の直しも同じ道）。途中で失敗すれば、全部戻る
    let mut w = World::sent_all(&["p", "q"]);
    let revise = |key: &str, second: i64| {
        let change = |code: &str, price: i64| json!({"product_code": code, "selling_price": price, "cost_price_centi": null});
        let changes = [change("p", 120), change("q", second)];
        let request = json!({"idempotency_key": key, "rows": [], "confirmations": [],
            "price_changes": changes});
        serde_json::from_value(request).unwrap()
    };
    create_product_batch(&mut w.conn, revise("a", -1)).unwrap_err();
    assert_eq!((w.price("p"), w.tag("p")), (100, None));
    create_product_batch(&mut w.conn, revise("b", 130)).unwrap();
    assert_eq!((w.tag("p"), w.tag("q")), (Some(100), Some(100)));
}

#[test]
fn test_old_tag_price_req402_cancelled_first_price_is_not_sent() {
    // REQ-402 / SPEC-RITEM-D3: 0 円から付けて取り消した額は送らない。次に額を付ければ、「値札がまだ」で知らせる
    let start = |price: i64, stock: i64| {
        let mut w = World::empty();
        w.add_as("p", "赤", price, Some("J1"), stock, "10", false);
        w
    };
    // 商品の画面と同じ道（商品の変更）だけで、付けて取り消す
    let mut w = start(0, 5);
    for (price, state) in [(5000, ""), (0, "zero"), (500, "tag")] {
        let request = ProductUpdateRequest {
            selling_price: Some(price),
            ..Default::default()
        };
        crate::biz::product_service::update_product(&mut w.conn, "p", &request).unwrap();
        assert_eq!(w.state("p"), state, "{price} 円");
    }
    // 価格改定で付けて、商品の変更で戻す
    let mut w = start(0, 5);
    w.reprice("p", 5000);
    w.reprice("p", 0);
    w.calm(1);
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "zero"));
    // 次の額は、どう直しても今の売価で届き、「替えた」まで知らせる
    for price in [500, 600, 5000, 0, 500] {
        w.reprice("p", price);
        w.rest();
        let (sent, state) = if price > 0 {
            (price, "tag")
        } else {
            (5000, "zero")
        };
        assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(sent), state));
    }
    // 控えを取ってから「替えた」を押し、控えを戻せば、知らせも戻る
    let old = w.backup();
    w.replace("p");
    assert_eq!(w.state("p"), "");
    w.restore(&old);
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(500), "tag"));
    // 取り消した直後の 0 円の控えでも、戻してから付け直せば知らせる
    let mut zero = start(0, 5);
    zero.reprice("p", 500);
    zero.reprice("p", 0);
    let old = zero.backup();
    zero.reprice("p", 600);
    zero.rest();
    zero.replace("p");
    zero.restore(&old);
    zero.reprice("p", 600);
    zero.rest();
    assert_eq!((zero.at("v001"), zero.found().old_tags), (Some(600), 1));
    // 「替えた」の取り消しでも戻る。送る額は変わらない
    w.replace("p");
    let cleared = w.pressed.get("p").map(|(_, old, _)| *old);
    assert_eq!(cleared, Some(TAG_UNSURE), "消した印を返す");
    assert_eq!(w.state("p"), "");
    w.undo("p");
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(500), "tag"));
    // 替えた後は、500 円の札が在る
    w.replace("p");
    w.reprice("p", 600);
    w.rest();
    assert_eq!((w.at("v001"), w.tag("p")), (Some(500), Some(500)));

    // 初めて付けた印は、消した額として返さず、取り消しでも受けない
    let mut w = start(0, 5);
    w.reprice("p", 500);
    assert_eq!(tag_replaced(&mut w.conn, "p", 500).unwrap(), None);
    let undone = undo_tag_replaced(&mut w.conn, "p", TAG_FIRST, 500);
    assert!(undone.is_err(), "返していない印を戻した");
    // 控えを戻しても、初めて付けた印は残り、取り消した額を送らない
    let mut w = start(0, 5);
    w.reprice("p", 500);
    let old = w.backup();
    w.restore(&old);
    w.reprice("p", 0);
    w.calm(1);
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "zero"));

    // 在庫が 0 の間に付けても、取り消しても同じ。知らせは、数えた後に出る
    let mut w = start(0, 0);
    w.reprice("p", 5000);
    w.count("p", 3);
    w.reprice("p", 0);
    w.calm(1);
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "zero"));
    let mut w = start(0, 0);
    for price in [5000, 0, 600] {
        w.reprice("p", price);
    }
    assert_eq!(w.state("p"), "");
    w.count("p", 3);
    assert_eq!(w.state("p"), "tag");

    // 貼ってある札は、0 円を通っても忘れない
    for prices in [&[0, 600][..], &[0, 100, 0, 600], &[520, 0, 600]] {
        let mut w = start(100, 5);
        w.calm(1);
        for price in prices {
            w.reprice("p", *price);
        }
        w.rest();
        assert_eq!((w.tag("p"), w.at("v001")), (Some(100), Some(100)));
    }
    // 売り切れの後に入った品と、「替えた」を押した品には、500 円の札が付いている
    for sold_out in [false, true] {
        for prices in [&[500][..], &[5000, 0, 500]] {
            let mut w = start(0, 5);
            for price in prices {
                w.reprice("p", *price);
            }
            if sold_out {
                w.sell_out("p");
                w.restock("p");
            } else {
                w.replace("p");
            }
            assert_eq!(w.state("p"), "");
            w.reprice("p", 0);
            w.reprice("p", 600);
            w.rest();
            assert_eq!((w.tag("p"), w.at("v001")), (Some(500), Some(500)));
        }
    }
}

#[test]
fn test_old_tag_price_req402_refuses_an_outdated_price() {
    // REQ-402 / SPEC-RITEM-D3 / T5: 画面に出ていた売価が古ければ、「替えた」も取り消しも断る
    let mut w = World::sent();
    w.reprice("p", 120);
    w.reprice("p", 130);
    assert!(!w.replace_as("p", 120));
    let old = tag_replaced(&mut w.conn, "p", 120);
    refused_with(old, "売価が変わりました。もう一度確かめてください");
    assert_eq!(w.tag("p"), Some(100));
    assert_eq!(tag_replaced(&mut w.conn, "p", 130).unwrap(), Some(100));
    assert_eq!(
        tag_replaced(&mut w.conn, "p", 130).unwrap(),
        None,
        "もう替えてある"
    );
    // 「替えた」が返さない額には戻さない
    for price in [0, -5, 130] {
        refused_with(
            undo_tag_replaced(&mut w.conn, "p", price, 130),
            "取り消せません",
        );
        assert_eq!(w.tag("p"), None, "{price} 円");
    }
    // 取り消す間に売価が変わった
    refused_with(
        undo_tag_replaced(&mut w.conn, "p", 100, 120),
        "取り消せません",
    );
    assert_eq!(w.tag("p"), None);
    // 別の札がまだ。売価が同じ額に戻っていても、前の押し間違いの取り消しでは替えない
    w.reprice("p", 150);
    w.reprice("p", 140);
    refused_with(
        undo_tag_replaced(&mut w.conn, "p", 100, 140),
        "取り消せません",
    );
    assert_eq!(w.tag("p"), Some(130));
    let missing = tag_replaced(&mut w.conn, "無い", 1);
    assert!(matches!(missing, Err(BizError::NotFound(_))));
}

#[test]
fn test_old_tag_price_req402_undo_sends_the_old_price_again() {
    // REQ-402 / SPEC-RITEM-D3 / T15: 取り消せば、貼ってある前の額がもう一度送られる
    let mut w = World::sent();
    w.reprice("p", 120);
    w.replace("p");
    w.calm(1);
    assert_eq!(w.at("v001"), Some(120));
    w.undo("p");
    w.calm(1);
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "tag"));
    w.rest();
    // 選ぶ前に取り消せば、何も送らない
    w.replace("p");
    w.undo("p");
    assert_eq!(w.take(), None);
    // 送る前に止まった直しは、読んだ後に求め直すので、取り消した額を送らない
    w.replace("p");
    w.step(Fate::Crash);
    w.undo("p");
    w.rest();
    assert_eq!(w.at("v001"), Some(100));
    // 後で 2 回直した後の、前の取り消し
    let mut w = World::sent();
    w.reprice("p", 120);
    w.replace("p");
    let held = w.pressed["p"];
    w.reprice("p", 150);
    w.replace("p");
    w.reprice("p", 120);
    w.pressed.insert("p".to_string(), held);
    w.undo("p");
    w.rest();
    assert_eq!(w.at("v001"), Some(150), "貼ってある額");
    // 受け入れた穴: 選んでから届くまでの取り消し。届いたと分かれば直り、返事を失えば店が選ぶ
    for new in [true, false] {
        for fate in [Fate::Ok, Fate::Lost] {
            let mut w = World::empty();
            w.add("p", "赤", 100, Some("J1"));
            if !new {
                w.calm(1);
            }
            w.reprice("p", 120);
            w.replace("p");
            let sending = w.take().unwrap();
            w.undo("p");
            w.send(&sending, fate);
            w.calm(3);
            let expected = match fate {
                Fate::Ok => (Some(100), "tag"),
                _ => (Some(120), "ask tag"),
            };
            assert_eq!(
                (w.at("v001"), w.state("p").as_str()),
                expected,
                "{new} {fate:?}"
            );
        }
    }
}

// ---- T6・T7: 結び方

#[test]
fn test_register_items_req402_links_only_a_unique_match() {
    // REQ-402 / SPEC-RITEM-D4 / T6: 名前・JAN・単位が同じで、双方向に 1 つだけのときに結ぶ
    let one = |v: ItemValues, owner: Option<&str>, jan: Option<&str>| {
        let mut w = World::new();
        w.add("p", "赤", 100, jan);
        w.hand(v, owner);
        w.calm(2);
        w
    };
    let red = |jan: Option<&str>, sku: Option<&str>| values("赤", 100, jan, sku);
    // 全部同じ。SKU は送る
    let mut w = one(red(Some("J1"), None), Some("p"), Some("J1"));
    w.rest();
    assert_eq!(w.current("p").as_deref(), Some("v001"));
    assert_eq!(w.reg["v001"].v.sku, Some(number("J1")));
    // JAN が両方とも空なら、店内コードと SKU
    let code = ItemValues {
        sku: Some(instore("p")),
        ..red(None, None)
    };
    let w = one(code.clone(), Some("p"), None);
    assert_eq!(w.current("p").as_deref(), Some("v001"));
    // JAN が違うか、片方だけ空か、名前か番号だけが同じ。候補に出し、答えるまで作らない
    let green = values("緑", 100, Some("J1"), None);
    let only_sku = values("緑", 100, None, Some("J1"));
    for (v, jan) in [
        (red(Some("J2"), Some("J1")), Some("J1")),
        (red(Some("J2"), None), None),
        (
            ItemValues {
                jan: Some(number("J2")),
                ..code.clone()
            },
            None,
        ),
        (red(None, Some("J1")), Some("J1")),
        (red(None, None), Some("J1")),
        (red(None, None), None),
        (green, Some("J1")),
        (only_sku, Some("J1")),
        (
            ItemValues {
                name: "緑".to_string(),
                ..code
            },
            None,
        ),
    ] {
        let mut w = one(v.clone(), None, jan);
        assert_eq!(
            (w.live().len(), w.state("p").as_str()),
            (1, "candidate"),
            "{v:?}"
        );
        assert_eq!(w.found().open_items[0].candidates, ["p"]);
        w.rest();
        w.link("v001", "p").unwrap();
        w.rest();
        assert_eq!(w.live().len(), 1, "結べば 1 つ: {v:?}");
        let mut w = one(v, None, jan);
        w.set_only("v001");
        w.rest();
        assert_eq!(w.live().len(), 2, "別の物なら作る");
    }
    // 番号も名前も違えば、候補でもない
    let mut w = one(values("緑", 100, Some("J2"), None), None, Some("J1"));
    assert_eq!((w.live().len(), w.state("p").as_str()), (2, ""));
    // 単位が違えば、店が選んでも結ばない
    let meter = ItemValues {
        meter: true,
        ..red(Some("J1"), Some("J1"))
    };
    let mut w = one(meter, None, Some("J1"));
    assert_eq!(w.state("p"), "candidate");
    refused_with(w.link("v001", "p"), "個数で売る商品と m で売る商品");
    // 同じ組が 2 つ在れば結ばない（店の側と、レジの側）
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.add("q", "赤", 100, Some("J1"));
    w.hand(red(Some("J1"), None), None);
    w.calm(1);
    assert_eq!(
        (w.current("p"), w.current("q"), w.live().len()),
        (None, None, 1)
    );
    let mut w = one(red(Some("J1"), None), Some("p"), Some("J1"));
    w.unlink("v001").unwrap();
    w.discontinue("p");
    w.hand(red(Some("J1"), None), None);
    w.hand(red(Some("J1"), None), None);
    w.calm(1);
    assert_eq!(w.current("p"), None);
    assert_eq!(w.found().open_items.len(), 2);

    // レジの画面で複製した品と、店が消して作り直した品は、自動では結ばない
    let mut w = World::sent();
    let copy = ItemValues {
        name: "赤 2".to_string(),
        ..red(Some("J1"), None)
    };
    w.hand(copy, None);
    w.delete("v001", 0);
    w.hand(red(Some("J1"), Some("J1")), None);
    w.rest();
    assert_eq!(
        (w.current("p"), w.state("p").as_str()),
        (None, "candidate gone")
    );

    // 外した品は、結び直すまで外したまま。商品は新しく送る
    let mut w = World::sent();
    w.unlink("v001").unwrap();
    w.shop_edit("v001", "name", json!("青"));
    w.rest();
    assert_eq!(
        (w.current("p").as_deref(), w.live().len()),
        (Some("v002"), 2)
    );
    assert_eq!(w.found(), Differences::default());
    refused_with(link(&mut w.conn, "v001", "p"), "もう結んであります");
    w.add("q", "黄", 100, Some("J3"));
    refused_with(link(&mut w.conn, "v002", "q"), "もう結んであります");
    refused_with(set_register_only(&mut w.conn, "v002"), "先に外してください");
    let mut w = World::sent();
    w.discontinue("p");
    w.unlink("v001").unwrap();
    w.calm(2);
    assert_eq!(w.current("p"), None);
    w.link("v001", "p").unwrap();
    assert!(
        !w.items()["v001"].register_only,
        "結べば、レジだけの品でない"
    );
    // 返事を待つ間は、結ぶのも外すのも断る
    w.rename("p", "紅");
    w.pull();
    w.choose_now("p", Side::App).unwrap();
    w.step(Fate::Gone);
    refused_with(w.unlink("v001"), "送っている途中");
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    w.step(Fate::Gone);
    let i = w.hand(red(Some("J1"), None), Some("p"));
    w.pull();
    assert_eq!(w.current("p"), None, "送信の行が在る間は、番号で結ばない");
    refused_with(w.link(&i, "p"), "送っている途中");
}

#[test]
fn test_register_items_req402_mark_links_only_the_same_unit() {
    // REQ-402 / SPEC-RITEM-D4 / T6: 印で結ぶときも単位を見る。同じ印が 2 つなら店が答える
    for (before, after) in [(true, false), (false, true), (true, true), (false, false)] {
        let mut w = World::empty();
        let old = w.backup();
        w.add_as("p", "布", 100, Some("J1"), 5, "10", before);
        w.calm(1);
        w.restore(&old);
        w.add_as("p", "布", 100, Some("J1"), 5, "10", after);
        w.reprice("p", 120);
        w.replace("p");
        w.rest();
        if before == after {
            assert_eq!(
                (w.current("p").as_deref(), w.live().len()),
                (Some("v001"), 1)
            );
            continue;
        }
        assert_eq!((w.state("p").as_str(), w.live().len()), ("candidate", 1));
        assert_eq!(w.at("v001"), Some(100), "単位の違う品の売価は送らない");
        refused_with(w.link("v001", "p"), "個数で売る商品と m で売る商品");
        w.set_only("v001");
        w.rest();
        assert_eq!(
            (w.current("p").as_deref(), w.live().len()),
            (Some("v002"), 2)
        );
    }
    // 復元で消えた商品を、番号と名前を変えて入れ直しても、印で結ぶ
    let mut w = World::empty();
    let old = w.backup();
    w.add("p", "赤", 100, Some("J1"));
    w.calm(1);
    w.restore(&old);
    w.pull();
    w.add("p", "紅", 100, Some("J5"));
    assert_eq!(w.take(), None, "読むまで作らない");
    w.rest();
    assert_eq!(
        (w.current("p").as_deref(), w.live().len()),
        (Some("v001"), 1)
    );
    // 「在るか分からない」の後に「もう一度送る」で 2 つになった後、送る前の控えへ戻す
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let old = w.backup();
    let sending = w.take().unwrap();
    w.send_at(&sending, Fate::Lost, 20 * MINUTE, 0, &[0]);
    w.now += 10 * MINUTE;
    assert_eq!(w.take(), None);
    w.retry("p").unwrap();
    w.step(Fate::Ok);
    w.now += 20 * MINUTE;
    w.shop_edit("v001", "name", json!("青"));
    w.restore(&old);
    w.rest();
    assert_eq!(
        (w.current("p"), w.state("p").as_str(), w.live().len()),
        (None, "candidate", 2)
    );
    // 消えた品から新しい品へ、同じ読取りで結び替わる（番号の順が逆でも、一意の索引に当たらない）
    let mut w = World::sent();
    let item = |id: &str, values: Option<ItemValues>| RegisterItem {
        external_id: id.to_string(),
        mark: Some("p".to_string()),
        values,
    };
    let red = values("赤", 100, Some("J1"), Some("J1"));
    let mark = last_read(&w.conn).unwrap();
    let items = vec![item("a", Some(red)), item("v001", None)];
    read(&mut w.conn, items, "次", mark.as_deref()).unwrap();
    assert_eq!(w.current("p").as_deref(), Some("a"));
}

#[test]
fn test_register_items_req402_candidate_stays_until_the_shop_answers() {
    // REQ-402 / SPEC-RITEM-D4・D6 / T6: 作る送信の後に候補が出ても、店が答えるまで作らず、作り直さない
    let hands = [
        (values("赤", 500, None, None), "紅", "J1"),
        (values("あか", 500, Some("J1"), None), "赤", "J2"),
        (values("あか", 500, None, Some("J1")), "赤", "J2"), // 送った番号とレジの SKU だけが一致する
        (values("赤", 500, Some("J1"), None), "紅", "J2"),
    ];
    for (hand, name, jan) in hands {
        // 初めの読取りに出なかった手作りの品が、作る送信の後に見つかる。その前か後に、名前か番号を直す
        let begin = |fate: Fate, edit_first: bool| {
            let mut w = World::new();
            w.put(hand.clone(), None, Some("p"), false, 42);
            w.add("p", "赤", 100, Some("J1"));
            w.pull();
            w.step(fate);
            let edit = |w: &mut World| {
                w.rename("p", name);
                w.set_jan("p", jan);
            };
            if edit_first {
                edit(&mut w);
            }
            w.now += MINUTE;
            w.pull();
            assert!(w.state("p").contains("candidate"), "{hand:?} {fate:?}");
            if !edit_first {
                edit(&mut w);
            }
            w.calm(8);
            // 断られた行は、送る物が無くなったので消える。届いたかもしれない行は、7 分を過ぎて止まる
            let (state, sends) = match fate {
                Fate::Refused => ("candidate", 0),
                _ => ("candidate unknown", 1),
            };
            assert_eq!(
                (w.live().len(), w.state("p").as_str(), w.sends().len()),
                (1, state, sends),
                "{hand:?} {fate:?} {edit_first}"
            );
            w
        };
        for fate in [Fate::Gone, Fate::Crash, Fate::Refused] {
            for (edit_first, retry_first) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                // 「もう一度送る」は、候補への答えでない
                let begin = || {
                    let mut w = begin(fate, edit_first);
                    if retry_first {
                        w.retry("p").unwrap();
                        w.calm(2);
                        let left = (w.live().len(), w.sends().len());
                        assert_eq!((left, w.state("p").as_str()), ((1, 0), "candidate"));
                    }
                    w
                };
                let mut w = begin();
                w.link("v001", "p").unwrap();
                w.rest();
                assert_eq!((w.live().len(), w.sends().len()), (1, 0), "結べば 1 つ");
                let mut w = begin();
                w.set_only("v001");
                w.calm(1);
                if fate != Fate::Refused && !retry_first {
                    assert_eq!(w.state("p"), "unknown");
                    w.retry("p").unwrap();
                }
                w.rest();
                assert_eq!(
                    (w.live().len(), w.state("p").as_str()),
                    (2, ""),
                    "答えれば作る"
                );
            }
        }
    }
}

#[test]
fn test_register_items_req402_refused_create_becomes_a_candidate() {
    // REQ-402 / SPEC-RITEM-D4・D6 / T6: 断られた作成の行は、候補を残した時に消える。答えた後に送るかが、
    // 間に `next` を呼んだかで変わらない
    let begin = |fate: Fate, renamed: bool| {
        let mut w = World::empty();
        w.add("p", "赤", 100, Some("J1"));
        w.step(fate);
        if renamed {
            w.rename("p", "紅"); // 名前が同じなのは、送った値だけになる
        }
        w.hand(values("赤", 500, None, None), None);
        w.now += MINUTE;
        w.pull();
        assert_eq!(
            w.items()["v001"].candidates,
            "[\"p\"]",
            "{fate:?} {renamed}"
        );
        w
    };
    for renamed in [false, true] {
        let sent = [false, true].map(|by_next| {
            let mut w = begin(Fate::Refused, renamed);
            assert_eq!(w.sends().len(), 0, "断られた行は消える: {renamed}");
            if by_next {
                assert_eq!(w.take(), None);
            }
            w.set_only("v001");
            let sending = w.take().expect("答えれば作る");
            sending.step
        });
        assert!(matches!(sent[0], Step::Create(_)));
        assert_eq!(sent[0], sent[1], "間に `next` を呼んだかで変わらない");
        // 返事を待つ行と、在るか分からない行は消さない。届いているかもしれない
        let mut w = begin(Fate::Gone, renamed);
        assert_eq!(w.sends()["p"].stopped, None);
        w.now += 8 * MINUTE;
        assert_eq!(w.take(), None);
        w.pull();
        assert_eq!(w.sends()["p"].stopped.as_deref(), Some("unknown"));
    }
}

#[test]
fn test_register_items_req402_candidate_survives_edits_before_the_first_send() {
    // REQ-402 / SPEC-RITEM-D4・D8 / T6: まだ送っていない商品も、候補が出た後の直しで、候補から外れない
    let red = |jan: Option<&str>| values("赤", 100, jan, None);
    // 候補を初めに保存する関数ごとに見る。ほかの 2 つを先に呼ぶと、保存の漏れが隠れる
    //（`World` の `state`・`counts`・`found` は `differences` を呼ぶ）
    let begin = |hand: ItemValues, way: &str| {
        let mut w = World::new();
        w.hand(hand, Some("p"));
        if way != "read" {
            w.pull();
        }
        w.add("p", "赤", 100, Some("J1"));
        match way {
            "read" => w.pull(),
            "next" => assert_eq!(w.take(), None, "読んだ後に登録した商品も候補になる"),
            _ => assert_eq!(w.counts(), (0, 0), "画面を開いた時に候補になる"),
        }
        let saved = w.items()["v001"].candidates.clone();
        assert_eq!((saved.as_str(), w.sends().len()), ("[\"p\"]", 0), "{way}");
        w
    };
    type Change = fn(&mut World);
    let changes: [Change; 3] = [
        |w| w.rename("p", "赤糸"),
        |w| w.shop_edit("v001", "name", json!("レジの名")),
        |w| {
            w.rename("p", "赤糸");
            let old = w.backup();
            w.calm(1);
            w.restore(&old);
        },
    ];
    for way in ["read", "next", "differences"] {
        for change in changes {
            for link in [true, false] {
                let mut w = begin(red(None), way);
                change(&mut w);
                w.rest();
                assert_eq!((w.live().len(), w.state("p").as_str()), (1, "candidate"));
                assert_eq!(w.found().open_items[0].candidates, ["p"]);
                assert_eq!(w.counts(), (0, 0));
                if link {
                    w.link("v001", "p").unwrap();
                    w.rest();
                    assert_eq!((w.live().len(), w.current("p").is_some()), (1, true));
                } else {
                    w.set_only("v001");
                    w.rest();
                    assert_eq!((w.live().len(), w.state("p").as_str()), (2, ""));
                }
            }
        }
        // 番号だけが同じ品も、番号を直して外れない。レジで消えれば、答えが要らなくなる
        let mut w = begin(
            ItemValues {
                name: "緑".to_string(),
                ..red(Some("J1"))
            },
            way,
        );
        w.set_jan("p", "J2");
        w.rest();
        assert_eq!((w.live().len(), w.state("p").as_str()), (1, "candidate"));
        w.delete("v001", 0);
        w.rest();
        assert_eq!(
            (w.live(), w.state("p").as_str()),
            (vec!["v002".to_string()], "")
        );
    }
    // 2 つの品の候補になった商品を片方に結べば、もう片方の候補から外れる
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.hand(red(None), Some("p"));
    w.hand(red(None), None);
    w.pull();
    let candidates = |w: &mut World| {
        let open = w.found().open_items.into_iter();
        open.map(|open| open.candidates).collect::<Vec<_>>()
    };
    assert_eq!(candidates(&mut w), [["p"], ["p"]]);
    w.link("v001", "p").unwrap();
    assert_eq!(candidates(&mut w), [Vec::<String>::new()]);
    // 結んである商品は、複製した品の候補にならない。複製を別の品に直した後は、答えを待たずに作り直せる
    let mut w = World::sent();
    let copy = ItemValues {
        name: "赤 2".to_string(),
        ..red(Some("J1"))
    };
    w.hand(copy, None);
    w.pull();
    assert!(w.found().open_items[0].candidates.is_empty());
    w.shop_edit("v002", "name", json!("青"));
    w.shop_edit("v002", "jan", json!(number("J2")));
    w.delete("v001", 0);
    w.calm(1);
    w.retry("p").unwrap();
    w.rest();
    assert_eq!(w.current("p").as_deref(), Some("v003"));
}

#[test]
fn test_register_items_req402_link_settles_open_sales() {
    // REQ-402 / REQ-401 / SPEC-RITEM-D4、34 / T7: 先に読んだ会計が、結んだ時に決まる
    use crate::biz::register_sales::{receive, ReadEnd};
    use crate::io::register_document::{
        Direction, DocumentBody, LineBody, RegisterDocument, RegisterUnit, SaleBody, SaleState,
    };
    let sold = |w: &mut World, item: &str| {
        let time = "2026-12-22T03:00:00Z".to_string();
        let sale = SaleBody {
            state: SaleState::Completed,
            completed_at: Some(time.clone()),
            late_entry: false,
            lines: vec![LineBody {
                line_id: "a".to_string(),
                direction: Direction::HandedOver,
                original: None,
                item_id: Some(item.to_string()),
                name: "赤".to_string(),
                jan: None,
                quantity: "1".to_string(),
                unit: RegisterUnit::Count,
                amount_yen: 100,
                discount_yen: 0,
            }],
        };
        let document = RegisterDocument {
            external_id: "S".to_string(),
            version: None,
            updated_at: time,
            body: DocumentBody::Sale(sale),
        };
        let end = ReadEnd {
            mark: "S".to_string(),
            unreadable: vec![],
            read_at: String::new(),
        };
        let links = links(&w.conn).unwrap();
        receive(&mut w.conn, vec![document], &end, &links).unwrap();
    };
    let product = |w: &World| -> Option<String> {
        let sql = "SELECT product_code FROM sale_lines";
        w.conn.query_row(sql, [], |row| row.get(0)).unwrap()
    };
    // 店が結ぶ
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.hand(values("緑", 100, Some("J1"), None), Some("p"));
    w.pull();
    sold(&mut w, "v001");
    assert_eq!(product(&w), None);
    // 途中で失敗すれば、対応も会計も変わらない
    let break_body = "UPDATE register_documents SET body = '[' || body";
    w.conn.execute(break_body, []).unwrap();
    assert!(link(&mut w.conn, "v001", "p").is_err());
    assert_eq!((w.current("p"), product(&w)), (None, None));
    let mend = "UPDATE register_documents SET body = substr(body, 2)";
    w.conn.execute(mend, []).unwrap();
    w.link("v001", "p").unwrap();
    assert_eq!(product(&w).as_deref(), Some("p"));
    // 会計で使った品は外せない
    refused_with(w.unlink("v001"), "会計した記録がある");
    assert_eq!(w.current("p").as_deref(), Some("v001"));
    // レジで消えた品には、古い画面からも結べない。後で届いた会計は、違う商品に付かない
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.hand(values("赤", 100, None, None), None);
    w.hand(values("赤", 100, None, None), Some("p"));
    w.pull();
    assert_eq!(w.found().open_items.len(), 2);
    w.delete("v001", 0);
    w.now += MINUTE;
    w.pull();
    refused_with(w.link("v001", "p"), "レジで消えた商品");
    sold(&mut w, "v001");
    assert_eq!(
        (w.items()["v001"].product_code.as_ref(), product(&w)),
        (None, None)
    );
    w.link("v002", "p").unwrap();
    assert_eq!(
        (w.current("p").as_deref(), product(&w)),
        (Some("v002"), None)
    );
    // 番号か印で結んだとき、作った返事を後から受けたとき
    for way in ["番号", "印", "返事"] {
        let mut w = World::empty();
        w.add("p", "赤", 100, Some("J1"));
        if way == "番号" {
            w.hand(values("赤", 100, Some("J1"), None), Some("p"));
        } else {
            w.step(Fate::Lost);
        }
        sold(&mut w, "v001");
        assert_eq!(product(&w), None);
        if way == "返事" {
            assert!(matches!(w.step(Fate::Ok).step, Step::Create(_)));
        } else {
            w.now += MINUTE;
            w.pull();
        }
        assert_eq!(product(&w).as_deref(), Some("p"), "{way}");
        // 消えた品も、過去の会計がたどれる
        w.delete("v001", 0);
        w.now += MINUTE;
        w.pull();
        assert!(w.items()["v001"].gone);
        assert_eq!(links(&w.conn).unwrap()["v001"], "p");
    }
}

// ---- T8

#[test]
fn test_register_items_req402_lost_reply_never_creates_twice() {
    // REQ-402 / SPEC-RITEM-D5・D6 / T8: 返事を失っても、同じキー・同じ中身で返し、7 分を過ぎれば止める
    let begin = |fate: Fate, lag: i64| {
        let mut w = World::empty();
        w.add("p", "赤", 100, Some("J1"));
        let first = w.take().unwrap();
        assert_eq!(w.sends()["p"].tried_order, 1, "空の表なら 1");
        w.send_at(&first, fate, lag, 0, &[0]);
        (w, first)
    };
    // 続く NotSent と Refused は、前の回が届いたかもしれないので、行を残す。直した名前は、まだ送らない
    for again in [Fate::NotSent, Fate::Refused] {
        let (mut w, first) = begin(Fate::Lost, 9 * MINUTE);
        w.reopen();
        w.rename("p", "紅");
        for fate in [again, Fate::Ok] {
            w.now += 2 * MINUTE;
            let second = w.step(fate);
            assert_eq!(second, first, "同じキー・同じ中身・同じ期限");
        }
        w.rest();
        assert_eq!((w.live().len(), w.reg["v001"].v.name.as_str()), (1, "紅"));
    }
    // 1 回だけなら、NotSent は行を消し、次は新しいキー
    let (mut w, first) = begin(Fate::NotSent, 0);
    assert!(w.sends().is_empty());
    assert_ne!(w.step(Fate::Ok).send_key, first.send_key);
    w.rest();

    // 期限は、初めに選んだ時から 7 分。ちょうどは出してよく、過ぎれば止める
    let (mut w, first) = begin(Fate::Lost, 30 * MINUTE);
    let sent_at = w.clock();
    assert_eq!(
        first.within,
        Some(sent_at..=sent_at + TimeDelta::minutes(7))
    );
    w.now += 7 * MINUTE;
    let again = w.take().unwrap();
    assert_eq!(again.within, first.within);
    // 中の送り直しが 2 分後に届いても、期限の外なので出ない
    w.send_at(&again, Fate::Lost, 30 * MINUTE, 2 * MINUTE, &[2 * MINUTE]);
    assert_eq!(w.take(), None);
    assert_eq!(w.state("p"), "unknown");
    // 値を直しても、作り直さない
    w.reprice("p", 120);
    w.replace("p");
    w.calm(2);
    assert_eq!((w.live().len(), w.state("p").as_str()), (1, "unknown"));
    // 止まった行への答えと、もう無いキーへの答えは捨てる
    let sends = w.sends();
    let item = w.reg["v001"].v.clone();
    for key in [&first.send_key, "無いキー"] {
        let item = RegisterItem {
            external_id: "v001".to_string(),
            mark: Some("p".to_string()),
            values: Some(item.clone()),
        };
        assert!(!done(&mut w.conn, key, Answer::Accepted(item)).unwrap());
    }
    assert_eq!((w.sends(), w.items().len()), (sends, 0));
    // 後で読めれば、印で結び、止めた行も消える
    w.now += 30 * MINUTE;
    w.rest();
    assert_eq!((w.live().len(), w.sends().len()), (1, 0));

    // 選んでから出すまでに眠れば、出さない。初めての送信なら、起きた後に新しいキーで送る
    for sleep in [15, 600] {
        let (mut w, _) = begin(Fate::Lost, 30 * MINUTE);
        w.now += MINUTE;
        let again = w.take().unwrap();
        w.now += sleep * MINUTE;
        w.send(&again, Fate::Ok);
        assert_eq!(w.live().len(), 1);
        w.now += 30 * MINUTE;
        w.rest();
        assert_eq!((w.live().len(), w.state("p").as_str()), (1, ""));
    }
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let sending = w.take().unwrap();
    w.now += 600 * MINUTE;
    w.send(&sending, Fate::Ok);
    assert!(w.sends().is_empty());
    w.rest();
    assert_eq!(w.live().len(), 1);
    // 時計が戻れば、過ぎたとみなす。直しは、時計に関わらず届く
    for fate in [Fate::Gone, Fate::Lost] {
        let (mut w, _) = begin(fate, 0);
        w.skew = 720 * MINUTE;
        w.calm(2);
        let state = if fate == Fate::Gone { "unknown" } else { "" };
        assert_eq!(w.state("p"), state);
        w.look_over();
        let mut w = World::sent();
        w.reprice("p", 120);
        w.replace("p");
        w.step(fate);
        w.skew = 720 * MINUTE;
        w.calm(2);
        assert_eq!(w.at("v001"), Some(120));
        w.rest();
    }

    // 直しの返事を失えば、保存した中身を送り直さず、番号で読んでから求め直す
    let mut w = World::sent();
    w.reprice("p", 120);
    w.replace("p");
    let update = w.step(Fate::Crash);
    assert_eq!(update.within, None, "直しは、いつ出してもよい");
    w.undo("p");
    let look = w.step(Fate::Ok);
    let external_id = "v001".to_string();
    assert_eq!((look.step, look.within), (Step::Look { external_id }, None));
    assert_eq!(look.send_key, update.send_key);
    w.rest();
    assert_eq!(w.at("v001"), Some(100));
    // 返事を失った間に店がレジで直した値は、残して聞く
    let (mut w, _) = begin(Fate::Lost, 9 * MINUTE);
    w.shop_edit_late("v001", "price_yen", json!(110), 8 * MINUTE);
    w.now += 2 * MINUTE;
    w.step(Fate::Ok);
    w.now += 9 * MINUTE;
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(110), "ask"));
    w.choose_now("p", Side::App).unwrap();
    w.rest();
    assert_eq!(w.at("v001"), Some(100));

    // 値の無い `Accepted` と、作る送信への `NotWritten` は、分からないのと同じ
    let answer = |external_id: &str, values: Option<ItemValues>| RegisterItem {
        external_id: external_id.to_string(),
        mark: Some("p".to_string()),
        values,
    };
    let mut w = World::sent();
    w.rename("p", "紅");
    let update = w.take().unwrap();
    let (sends, items) = (w.sends(), w.items());
    let empty = Answer::Accepted(answer("v001", None));
    assert!(!done(&mut w.conn, &update.send_key, empty).unwrap());
    assert_eq!((w.sends(), w.items()), (sends, items));
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let create = w.take().unwrap();
    let sends = w.sends();
    let red = values("赤", 100, Some("J1"), Some("J1"));
    let read_only = Answer::NotWritten(answer("v001", Some(red)));
    assert!(!done(&mut w.conn, &create.send_key, read_only).unwrap());
    assert_eq!((w.sends(), w.items().len()), (sends, 0));

    // 消えた品は外せない。外すと、作り直した送信の行が消え、届いていた品をもう 1 つ作る
    let mut w = World::sent();
    w.delete("v001", 0);
    w.calm(1);
    refused_with(w.unlink("v001"), "もう一度送る");
    w.retry("p").unwrap();
    let again = w.take().unwrap();
    w.send_at(&again, Fate::Lost, 30 * MINUTE, 0, &[0]);
    w.now += 8 * MINUTE;
    assert_eq!((w.take(), w.state("p").as_str()), (None, "unknown"));
    refused_with(w.unlink("v001"), "もう一度送る");
    assert_eq!((w.take(), w.sends().len()), (None, 1));
    w.now += 30 * MINUTE;
    w.rest();
    assert_eq!(w.live(), ["v002"]);

    // 別の商品に結んである品の番号が返っても、付け替えない
    let mut w = World::sent();
    w.add("q", "青", 100, Some("J2"));
    let sending = w.take().unwrap();
    let item = RegisterItem {
        external_id: "v001".to_string(),
        mark: None,
        values: Some(w.reg["v001"].v.clone()),
    };
    assert!(!done(&mut w.conn, &sending.send_key, Answer::Accepted(item)).unwrap());
    assert_eq!(
        (w.current("p").as_deref(), w.counts()),
        (Some("v001"), (0, 1))
    );
}

// ---- T9

#[test]
fn test_register_items_req402_stopped_product_does_not_block_others() {
    // REQ-402 / SPEC-RITEM-D5・D6 / T9: 1 商品が失敗し続けている最中に、ほかの直しと新しい商品が届く
    let arrived = |w: &World, p: &str| {
        let name = w.current(p).map(|i| w.reg[&i].v.name.clone());
        name == Some(format!("{p}2"))
    };
    for how in [
        Stuck::Gone,
        Stuck::Lost,
        Stuck::Refused,
        Stuck::Read,
        Stuck::Write,
    ] {
        let mut w = World::sent_all(&["x", "a", "b"]);
        w.add("bad", "bad", 100, None);
        w.stuck.insert("x".to_string(), how);
        w.stuck.insert("bad".to_string(), how);
        for p in ["x", "a", "b"] {
            w.rename(p, &format!("{p}2"));
        }
        for p in ["c", "d", "e"] {
            w.add(p, &format!("{p}2"), 100, None);
        }
        w.calm(6);
        for p in ["a", "b", "c", "d", "e"] {
            assert!(arrived(&w, p), "{how:?}: {p} が届かない");
        }
        for p in ["x", "bad"] {
            let shown =
                !w.state(p).is_empty() || w.sends().contains_key(p) || w.current(p).is_some();
            assert!(shown, "{how:?}: {p} がどこにも出ない");
        }
        w.look_over();
        w.rest();
    }
    // 先に待ち始めた q が、後から失敗し続ける p の後ろで待たされない。時計が戻っても順は同じ
    for how in [Stuck::Gone, Stuck::Write, Stuck::Read, Stuck::Refused] {
        for skew in [0, 720 * MINUTE] {
            let mut w = World::sent_all(&["q", "x"]);
            w.rename("q", "q2");
            w.stuck.insert("q".to_string(), Stuck::Read);
            w.calm(2);
            w.skew = skew;
            w.stuck.clear();
            w.stuck.insert("x".to_string(), how);
            w.rename("x", "x2");
            w.calm(3);
            assert!(arrived(&w, "q"), "{how:?} {skew}");
        }
    }
    // 3 商品が失敗し続け、毎分新しい商品が入っても、回復した商品は届く
    let mut w = World::sent_all(&["x", "y", "z", "q"]);
    for (p, how) in [("x", Stuck::Write), ("y", Stuck::Gone), ("z", Stuck::Read)] {
        w.stuck.insert(p.to_string(), how);
        w.rename(p, &format!("{p}2"));
    }
    w.stuck.insert("q".to_string(), Stuck::Read);
    w.rename("q", "q2");
    w.calm(5);
    assert_eq!(w.counts(), (0, 4), "4 つとも返事を待つ");
    w.stuck.remove("q");
    for n in 0..8 {
        w.add(&format!("n{n}"), &format!("n{n}2"), 100, None);
        if n % 2 == 0 {
            w.reopen();
        }
        w.calm(1);
    }
    assert!(arrived(&w, "q"));
    assert!((0..7).all(|n| arrived(&w, &format!("n{n}"))));
    w.stuck.clear();
    w.calm(4);
    assert!(["x", "y", "z"].iter().all(|p| arrived(&w, p)));

    // `done` が続けてよいと返すのは、行が無くなるか、止まったときだけ
    for (fate, again, go) in [
        (Fate::Ok, false, true),
        (Fate::Refused, false, true),
        (Fate::NotSent, false, false),
        (Fate::Gone, false, false),
        (Fate::Ok, true, true),
        (Fate::Refused, true, false),
        (Fate::NotSent, true, false),
    ] {
        let mut w = World::empty();
        w.add("p", "赤", 100, Some("J1"));
        if again {
            w.step(Fate::Gone);
        }
        let sending = w.take().unwrap();
        assert_eq!(w.send(&sending, fate), go, "作る {fate:?} {again}");
        let mut w = World::sent();
        w.rename("p", "紅");
        if again {
            w.step(Fate::Gone);
        }
        let sending = w.take().unwrap();
        let go = go || again && fate == Fate::Refused;
        assert_eq!(w.send(&sending, fate), go, "直す {fate:?} {again}");
    }

    // 未送信 1・返事待ち 1・断られた 1。断られた値を直せば、`next` の前に、これから送る数に入る
    let mut w = World::sent_all(&["a", "b", "c"]);
    w.rename("a", "a2");
    w.step(Fate::Gone);
    w.rename("b", "!b");
    w.step(Fate::Ok);
    w.rename("c", "c2");
    assert_eq!((w.counts(), w.state("b").as_str()), ((1, 1), "refused"));
    w.rename("b", "b2");
    assert_eq!((w.counts(), w.state("b").as_str()), ((2, 1), ""));
    w.rest();
    assert_eq!(w.counts(), (0, 0));
    // 断られた直しを元に戻せば、行も表示も消える。値を変えずに「もう一度送る」こともできる
    let mut w = World::sent();
    w.rename("p", "!紅");
    w.calm(2);
    assert_eq!(w.state("p"), "refused");
    w.rename("p", "赤");
    assert_eq!(w.state("p"), "");
    w.calm(1);
    assert!(w.sends().is_empty());
    w.stuck.insert("p".to_string(), Stuck::Refused);
    w.rename("p", "紅");
    w.calm(2);
    assert_eq!((w.state("p").as_str(), w.take()), ("refused", None));
    w.stuck.clear();
    w.retry("p").unwrap();
    w.calm(1);
    assert_eq!(w.reg["v001"].v.name, "紅");
    let mut w = World::empty();
    w.add("p", "!赤", 100, Some("J1"));
    w.step(Fate::Ok);
    assert_eq!((w.take(), w.state("p").as_str()), (None, "refused"));
    w.rename("p", "赤");
    w.rest();
    assert_eq!(w.live().len(), 1);
    // 番号で読めない商品は、待ち続けずに止まって見える
    let mut w = World::sent();
    w.rename("p", "紅");
    w.step(Fate::Gone);
    w.step(Fate::Refused);
    assert_eq!(w.state("p"), "refused");

    // SKU が違って返れば、同じ品を送り続けない
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let sending = w.take().unwrap();
    let i = w.put(
        values("赤", 100, Some("J1"), Some("替わった")),
        Some("p"),
        Some("p"),
        true,
        0,
    );
    let item = RegisterItem {
        external_id: i.clone(),
        mark: Some("p".to_string()),
        values: Some(w.reg[&i].v.clone()),
    };
    assert!(w.answered(&sending, Answer::Accepted(item)));
    assert_eq!((w.take(), w.state("p").as_str()), (None, "refused"));
    w.retry("p").unwrap();
    w.rest();
    assert_eq!(w.reg[&i].v.sku, Some(number("J1")));

    // 店が消した品は、黙って作り直さない。廃番から戻したときも同じ。「もう一度送る」で作る
    let mut w = World::sent();
    w.discontinue("p");
    w.delete("v001", 0);
    w.calm(2);
    assert_eq!(w.state("p"), "");
    w.discontinue("p");
    w.rest();
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "gone"));
    w.retry("p").unwrap();
    assert_eq!((w.state("p").as_str(), w.counts()), ("", (1, 0)));
    w.rest();
    assert_eq!(w.current("p").as_deref(), Some("v002"));
    // 直す直前に消えたと、番号で読んで分かる
    let mut w = World::sent();
    w.rename("p", "紅");
    let sending = w.take().unwrap();
    w.delete("v001", 9 * MINUTE);
    assert!(w.send(&sending, Fate::Ok));
    assert_eq!((w.take(), w.state("p").as_str()), (None, "gone"));
    // 止まっていた直しも、返事を待つ直しも、品が消えたと読めば、その時に消える
    for fate in [Fate::Refused, Fate::Gone] {
        let mut w = World::sent();
        w.rename("p", "紅");
        w.step(fate);
        w.delete("v001", 0);
        w.now += MINUTE;
        w.pull();
        assert_eq!((w.sends().len(), w.state("p").as_str()), (0, "gone"));
    }
}

// ---- T10

#[test]
fn test_register_items_req402_choice_uses_the_shown_values() {
    // REQ-402 / SPEC-RITEM-D7 / T10: 見せた両側が今と違えば断り、選んだ側の値にする
    let begin = || {
        let mut w = World::sent();
        w.shop_edit("v001", "price_yen", json!(110));
        w.calm(1);
        w
    };
    type Change = fn(&mut World);
    let changes: [Change; 5] = [
        |w| w.reprice("p", 130), // 貼ってある額は同じなので、送る値は変わらない
        |w| w.rename("p", "紅"),
        |w| w.shop_edit("v001", "price_yen", json!(115)),
        |w| w.shop_edit("v001", "name", json!("青")),
        |w| w.share("v001", true),
    ];
    for change in changes {
        for side in [Side::App, Side::Register] {
            let mut w = begin();
            let shown = w.shown("p").unwrap();
            change(&mut w);
            let got = w.fetch();
            w.store(got);
            let before = w.items();
            refused_with(w.choose("p", side, &shown), "見ている間に値が変わりました");
            assert_eq!(w.items(), before);
        }
    }
    // アプリに合わせる
    let mut w = begin();
    let shown = w.shown("p").unwrap();
    w.choose_now("p", Side::App).unwrap();
    assert_eq!((w.state("p").as_str(), w.counts()), ("", (1, 0)));
    // もう答えた画面から選んでも、何も変えない
    let before = crate::db::test_support::all_tables(&w.conn);
    refused_with(
        w.choose("p", Side::Register, &shown),
        "見ている間に値が変わりました",
    );
    assert_eq!(crate::db::test_support::all_tables(&w.conn), before);
    w.rest();
    assert_eq!(w.at("v001"), Some(100));
    // レジに合わせる。値札を替えるまで、レジは貼ってある額に戻る
    let mut w = begin();
    w.choose_now("p", Side::Register).unwrap();
    assert_eq!((w.price("p"), w.tag("p")), (110, Some(100)));
    w.calm(2);
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "tag"));
    w.replace("p");
    w.rest();
    assert_eq!(w.at("v001"), Some(110));
    let sql = "SELECT COUNT(*) FROM price_history WHERE new_selling = 110";
    let history: i64 = w.conn.query_row(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(history, 1, "商品の変更と同じ記録");
    // 4 つの項目の全部に、1 つの答え
    for side in [Side::App, Side::Register] {
        let mut w = World::sent();
        w.sell_out("p");
        w.shop_edit("v001", "name", json!("青"));
        w.shop_edit("v001", "price_yen", json!(110));
        w.shop_edit("v001", "tax_rate", json!("8"));
        w.shop_edit("v001", "jan", json!(number("J2")));
        w.calm(1);
        w.choose_now("p", side).unwrap();
        w.rest();
        assert_eq!(w.state("p"), "");
        let expected = match side {
            Side::App => values("赤", 100, Some("J1"), Some("J1")),
            Side::Register => ItemValues {
                tax_rate: Some("8".to_string()),
                ..values("青", 110, Some("J2"), Some("J2"))
            },
        };
        assert_eq!(w.reg["v001"].v, expected);
    }
    // レジで JAN を消した。レジに合わせると、店内コードが付く
    let mut w = World::sent();
    w.shop_edit("v001", "jan", json!(null));
    w.calm(1);
    w.choose_now("p", Side::Register).unwrap();
    w.rest();
    assert!(w.reg["v001"].v.sku.as_ref().unwrap().starts_with("24"));

    // 空の売価と税、検査に通らない値、別の商品と同じ JAN は、何も変えずに断る
    for (field, value, part) in [
        ("price_yen", json!(null), "売価が空"),
        ("tax_rate", json!(null), "どれでもない"),
        ("tax_rate", json!("5"), "どれでもない"),
        ("jan", json!("123"), "13桁または8桁"),
        ("name", json!(""), "商品名は必須"),
        (
            "jan",
            json!(number("J2")),
            "商品の画面で JAN を直してください",
        ),
    ] {
        let mut w = World::sent();
        w.add("q", "青", 100, Some("J2"));
        w.calm(1);
        w.shop_edit("v001", field, value.clone());
        w.shop_edit(
            "v001",
            "name",
            json!(if field == "name" { "" } else { "新しい名" }),
        );
        w.calm(1);
        let before = crate::db::test_support::all_tables(&w.conn);
        refused_with(w.choose_now("p", Side::Register), part);
        assert_eq!(crate::db::test_support::all_tables(&w.conn), before);
        w.calm(1);
        assert_eq!(w.state("p"), "ask");
        w.choose_now("p", Side::App).unwrap();
        w.rest();
        assert_eq!(w.reg["v001"].v, values("赤", 100, Some("J1"), Some("J1")));
    }
}

// ---- T11

#[test]
fn test_register_items_req402_restart_and_restored_copy() {
    // REQ-402 / SPEC-RITEM-D8 / T11: 控えを戻した後は、全部を読み終えるまで送らず、違う項目は店が選ぶ
    let mut w = World::sent();
    let old = w.backup();
    w.reprice("p", 120);
    w.replace("p");
    w.calm(1);
    w.restore(&old);
    assert_eq!(last_read(&w.conn).unwrap(), None);
    assert_eq!(w.take(), None);
    w.calm(1);
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(120), "ask"));
    // 受け入れた穴: 値札の記録も戻る。「替えた」をもう一度押すまで、前の額
    w.choose_now("p", Side::Register).unwrap();
    w.calm(1);
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "tag"));
    w.replace("p");
    w.rest();
    assert_eq!(w.at("v001"), Some(120));
    // 控えの前の額へ、偶然に戻っていても聞く
    let mut w = World::sent();
    w.reprice("p", 120);
    w.replace("p");
    let old = w.backup();
    w.calm(1);
    w.reprice("p", 100);
    w.replace("p");
    w.calm(1);
    w.restore(&old);
    w.rest();
    assert_eq!((w.at("v001"), w.state("p").as_str()), (Some(100), "ask"));
    // 番号を直した後。JAN を選ぶまで、SKU も前へ戻さない
    let mut w = World::sent();
    let old = w.backup();
    w.set_jan("p", "J9");
    w.calm(1);
    w.restore(&old);
    w.rest();
    assert_eq!(w.reg["v001"].v.sku, Some(number("J9")));
    w.choose_now("p", Side::App).unwrap();
    w.rest();
    let v = &w.reg["v001"].v;
    assert_eq!((&v.jan, &v.sku), (&Some(number("J1")), &Some(number("J1"))));

    // 返事を待っていた直しは消し、作る送信は「分からない」で止める。戻す前の答えは捨てる
    let mut w = World::sent();
    w.add("q", "青", 100, Some("J2"));
    w.reprice("p", 120);
    w.replace("p");
    let update = w.take().unwrap();
    let create = w.take().unwrap();
    assert_eq!(create.product_code, "q");
    let old = w.backup();
    let answers = [&create, &update].map(|sending| w.deliver(sending, 0));
    w.restore(&old);
    assert_eq!(w.sends().into_keys().collect::<Vec<_>>(), ["q"]);
    assert_eq!(w.sends()["q"].stopped.as_deref(), Some("unknown"));
    for (sending, answer) in [&create, &update].into_iter().zip(answers) {
        assert!(!w.answered(sending, answer));
    }
    assert_eq!(w.items().len(), 1);
    w.rest();
    assert_eq!((w.live().len(), w.state("q").as_str()), (2, ""), "印で結ぶ");

    // 読んでいる間に戻せば、その読取りを保存しない。古い読取りが後から来ても同じ
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let old = w.backup();
    w.calm(1);
    w.now += 9 * MINUTE;
    let got = w.fetch();
    w.restore(&old);
    w.store(got);
    assert_eq!((last_read(&w.conn).unwrap(), w.items().len()), (None, 0));
    w.rest();
    assert_eq!(w.live().len(), 1);
    let mut w = World::sent();
    w.now += MINUTE;
    let got = w.fetch();
    w.shop_edit("v001", "price_yen", json!(110));
    w.now += MINUTE;
    w.pull();
    let read_to = last_read(&w.conn).unwrap();
    w.store(got);
    assert_eq!(last_read(&w.conn).unwrap(), read_to);
    assert_eq!(w.seen("v001").price_yen, Some(110));
    // 続けて送っている間に戻し、ほかの読取りが済んでも、古い回の印では選ばない
    let mut w = World::sent();
    w.add("q", "青", 100, Some("J2"));
    let mark = last_read(&w.conn).unwrap().unwrap();
    let old = w.backup();
    w.restore(&old);
    let now = w.clock();
    assert_eq!(next(&mut w.conn, &mark, now).unwrap(), None);
    w.now += MINUTE;
    w.pull();
    let now = w.clock();
    assert_eq!(next(&mut w.conn, &mark, now).unwrap(), None);
    assert!(w.take().is_some());

    // 消えた品: 対応の在る控えなら「レジに無い」。前の「もう一度送る」の答えは使わない
    let mut w = World::sent();
    let old = w.backup();
    w.delete("v001", 0);
    w.calm(3);
    w.restore(&old);
    w.rest();
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "gone"));
    w.retry("p").unwrap();
    let old = w.backup();
    w.calm(1);
    w.delete("v002", 0);
    w.calm(3);
    w.restore(&old);
    w.rest();
    assert_eq!((w.live().len(), w.state("p").as_str()), (0, "gone"));
    // 受け入れた穴: 対応の無い控えへ戻せば、店が消した品を作り直す
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    let old = w.backup();
    w.calm(1);
    w.delete("v001", 0);
    w.restore(&old);
    w.rest();
    assert_eq!(w.live().len(), 1);
}

// ---- T12: 残りの固定の列

#[test]
fn test_register_items_req402_fixed_operations_keep_the_rules() {
    // REQ-402 / SPEC-RITEM-D1〜D8 / T12: 受け入れた穴の形と、組み合わせ
    // 直しの返事を失い、読み直す前に店がレジで元の値へ戻すと、もう一度送る
    let mut w = World::sent();
    w.reprice("p", 120);
    w.replace("p");
    w.step(Fate::Lost);
    w.shop_edit("v001", "price_yen", json!(100));
    w.rest();
    assert_eq!(w.at("v001"), Some(120));
    // 作った返事を失い、送り直すまでに店が消すと、次に開いたときに分かる
    let mut w = World::empty();
    w.add("p", "赤", 100, Some("J1"));
    w.step(Fate::Lost);
    w.delete("v001", 0);
    w.now += 5 * MINUTE;
    w.pull();
    w.step(Fate::Ok);
    assert_eq!(w.state("p"), "");
    w.reopen();
    w.calm(1);
    assert_eq!(w.state("p"), "gone");
    // 重ねる幅より遅く出た直しと削除も、次に開いたときに分かる
    for gone in [false, true] {
        let mut w = World::sent();
        w.now += 5 * MINUTE;
        if gone {
            w.delete("v001", 3 * MINUTE);
        } else {
            w.shop_edit_late("v001", "price_yen", json!(110), 3 * MINUTE);
        }
        w.calm(6);
        assert_eq!(w.state("p"), "");
        w.reopen();
        w.calm(1);
        assert_eq!(w.state("p"), if gone { "gone" } else { "ask" });
    }
    // 受け入れた穴: 在庫が 0 と間違っている間の仕入れで、前の札の額が消える
    let mut w = World::sent();
    w.reprice("p", 120);
    w.mistake("p");
    w.restock("p");
    assert_eq!(w.tag("p"), None);
    w.rest();
    // 名前も番号も単位も同じになった別の品は、人にも分けられない。正しい相手は書き替えずに数える
    let mut w = World::new();
    w.add("p", "赤", 100, Some("J1"));
    w.add("q", "青", 100, Some("J1"));
    w.hand(values("赤", 100, Some("J1"), Some("J1")), Some("q"));
    w.pull();
    assert_eq!((w.owner["v001"].as_deref(), w.twin_count), (Some("q"), 1));
    // 全部の表の試験データも、照合が読める
    let mut conn = crate::db::init_database(":memory:").unwrap();
    crate::db::test_support::seed_every_table(&conn);
    let found = differences(&mut conn).unwrap();
    assert_eq!(found.open_items[0].candidates, ["2402000010016"]);
    // 乱数の回の見張りは、売価の問いが在っても、まだ届いていない改名を見逃さない
    let mut w = World::sent();
    w.shop_edit("v001", "price_yen", json!(110));
    w.pull();
    w.rename("p", "紅");
    assert_eq!(w.state("p"), "ask");
    let missed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.look_over()));
    assert!(missed.is_err());
    w.rest();
    // 名前の問いが在っても、0 円の表示漏れを見逃さない
    let mut w = World::empty();
    w.add_as("p", "赤", 100, Some("J1"), 0, "10", false);
    w.calm(1);
    w.shop_edit("v001", "name", json!("青"));
    w.reprice("p", 0);
    w.calm(1);
    let mut states = w.states();
    assert_eq!(w.state("p"), "ask zero");
    w.look_over_shown(&states);
    states.get_mut("p").unwrap().remove("zero");
    let look = std::panic::AssertUnwindSafe(|| w.look_over_shown(&states));
    let missed = std::panic::catch_unwind(look).expect_err("見逃した");
    let said = missed.downcast_ref::<String>().unwrap();
    assert!(said.contains("違うのに出ない: p の price_yen"), "{said}");
    // 売価そのものを店が選ぶなら、0 円は出なくてよい
    let mut w = World::empty();
    w.add_as("p", "赤", 100, Some("J1"), 0, "10", false);
    w.calm(1);
    w.shop_edit("v001", "price_yen", json!(110));
    w.reprice("p", 0);
    w.calm(1);
    assert_eq!(w.state("p"), "ask");
    w.look_over();
    // 店がレジだけの商品にしていない品と、結んだ品と、待つ送信が混ざっていても、数が合う
    let mut w = World::sent_all(&["p", "q", "r"]);
    w.rename("p", "p2");
    w.step(Fate::Gone);
    w.hand(values("よその品", 1, None, None), None);
    w.shop_edit("v002", "name", json!("レジの名"));
    w.reprice("r", 120);
    w.pull();
    let found = w.found();
    assert_eq!(found.open_items.len(), 1);
    assert!(found.open_items[0].candidates.is_empty());
    let asks: Vec<&str> = found.to_choose.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!((asks, found.waiting, found.old_tags), (vec!["q"], 1, 1));
    w.rest();
}
