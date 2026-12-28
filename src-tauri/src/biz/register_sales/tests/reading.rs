//! 合成の Square から読んで芯に保存する、通しの試験（28 の SPEC-SQR-D1〜D5、ADR の X の例）。
//!
//! 期待は手で書く。乱数の試験だけは、何も起きない Square を 1 度で読んだ結果と比べる。

use super::*;
use crate::io::square_sales::fake::{
    back, gift_card, line, meter, money, offline, open, order, payment, refund, returns, utc, with,
    List, Square, Stop, LOCATION,
};
use crate::io::square_sales::{self, Reading};
use crate::test_tracing::capture;
use chrono::TimeDelta;
use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};
use serde_json::{json, Value};
use List::{Orders, Payments, Refunds};

type Instant = DateTime<Utc>;

/// 日本時間の日と時
fn jst(day: &str, hour: u32) -> Instant {
    utc(&at(day, hour))
}

/// 合成の Square と、それを読む店
struct Till {
    square: Square,
    shop: Shop,
    start: Instant,
    /// PC の時計の進み
    clock_ahead: TimeDelta,
}

impl Till {
    fn new(start: Instant) -> Self {
        Self {
            square: Square::default(),
            shop: Shop::new(),
            start,
            clock_ahead: TimeDelta::zero(),
        }
    }

    fn mark(&self) -> Option<String> {
        last_read(&self.shop.conn).unwrap().map(|end| end.mark)
    }

    fn save(&mut self, reading: Reading) -> Result<(), BizError> {
        let days = reading.unreadable.into_iter();
        let end = ReadEnd {
            mark: reading.mark,
            unreadable: days.map(|(from, to)| DaySpan { from, to }).collect(),
            read_at: String::new(),
        };
        receive(&mut self.shop.conn, reading.docs, &end, &self.shop.links)
    }

    /// `older` なら古い範囲を読む。読むだけで、保存しない
    fn fetch(&mut self, older: bool) -> Result<Option<Reading>, Stop> {
        let mark = self.mark();
        let shop = square_sales::Shop {
            location: LOCATION,
            start: self.start,
            today: (self.square.now + self.clock_ahead + TimeDelta::hours(9)).date_naive(),
        };
        let mut call = |request: &_| self.square.call(request);
        match mark {
            Some(mark) if older => square_sales::read_older(&mut call, &shop, &mark),
            mark => square_sales::read_new(&mut call, &shop, mark.as_deref()).map(Some),
        }
    }

    /// `now` に新しい分を読んで保存する
    fn read(&mut self, now: Instant) {
        self.square.now = now;
        let reading = self.fetch(false).unwrap().unwrap();
        self.save(reading).unwrap();
        self.shop.audit();
    }

    /// 続けて、古い範囲を 1 つ読んで保存する
    fn read_older(&mut self) {
        if let Some(reading) = self.fetch(true).unwrap() {
            self.save(reading).unwrap();
            self.shop.audit();
        }
    }

    /// 保存した原記録の、番号・状態・額
    fn docs(&self) -> String {
        let docs = saved(&self.shop.conn).into_iter().map(|((_, id), doc)| {
            let (state, yen) = match doc.body {
                DocumentBody::Sale(sale) => {
                    let lines = sale.lines.iter().map(|line| match line.direction {
                        Direction::HandedOver => line.amount_yen,
                        Direction::Returned => -line.amount_yen,
                    });
                    (format!("{:?}", sale.state), lines.sum())
                }
                DocumentBody::Payment(payment) => {
                    (format!("{:?}", payment.state), payment.amount_yen)
                }
                DocumentBody::Refund(refund) => (format!("{:?}", refund.state), -refund.amount_yen),
            };
            format!("{id} {state} {yen}")
        });
        docs.collect::<Vec<_>>().join(" / ")
    }

    /// 印の、注文・支払い・返金の一番新しい更新時刻と、古い範囲の先頭
    fn marked(&self) -> String {
        let mark: Value = serde_json::from_str(&self.mark().unwrap()).unwrap();
        let at = |name: &&str| {
            mark[*name]
                .as_str()
                .map_or("-", |at| &at[5..19])
                .to_string()
        };
        let names = ["orders", "payments", "refunds", "older"];
        names.iter().map(at).collect::<Vec<_>>().join(" ")
    }

    /// 読めない記録がある日
    fn unreadable(&self) -> String {
        let end = last_read(&self.shop.conn).unwrap().unwrap();
        let days = end.unreadable.into_iter().map(show_span);
        days.collect::<Vec<_>>().join(" / ")
    }

    fn state(&self) -> [String; 4] {
        let totals = self.shop.totals("all");
        [self.docs(), self.marked(), totals, self.shop.stock()]
    }
}

type Saved = BTreeMap<(String, String), RegisterDocument>;

/// 更新時刻が `since` から後の原記録
fn saved_since(conn: &DbConnection, since: &str) -> Saved {
    let sql = "SELECT kind, external_id, version, updated_at, body FROM register_documents
        WHERE updated_at >= ?1";
    let mut statement = conn.prepare(sql).unwrap();
    let rows = statement.query_map([since], |row| {
        let external_id: String = row.get(1)?;
        let doc = RegisterDocument {
            external_id: external_id.clone(),
            version: row.get(2)?,
            updated_at: row.get(3)?,
            body: serde_json::from_str(&row.get::<_, String>(4)?).unwrap(),
        };
        Ok(((row.get(0)?, external_id), doc))
    });
    rows.unwrap().map(Result::unwrap).collect()
}

fn saved(conn: &DbConnection) -> Saved {
    saved_since(conn, "")
}

/// 赤を 1 個売った会計
fn red(id: &str, yen: i64, at: Instant) -> Value {
    order(id, at, vec![line("a", "RED", yen)], vec![])
}

/// 赤を売った会計 `source` の、行 a の返品
fn red_back(id: &str, source: &str, yen: i64, at: Instant) -> Value {
    let lines = vec![back("b", "RED", yen, "a")];
    order(id, at, vec![], vec![returns("r", source, lines)])
}

fn seconds(n: i64) -> TimeDelta {
    TimeDelta::seconds(n)
}

// ---- 固定の場面

#[test]
fn test_register_sales_req401_reading_fixed_cases() {
    // REQ-401 / SPEC-SQR-D1・D2、SPEC-REG-D1: 保存するたびの原記録・印・額・在庫が、手で書いた期待と同じ
    let first = jst("2026-12-01", 0);
    let noon = jst("2026-12-22", 12); // 12-22T03:00:00Z
    let one = |yen: i64| format!("計{yen} / 現金+{yen} / 赤 {yen}円 1個 / 部1 {yen}円 1個");
    let two = |yen: i64| format!("計{yen} / 現金+{yen} / 赤 {yen}円 2個 / 部1 {yen}円 2個");

    // 読む間に会計が済む: 注文の検索では未完了、支払いの一覧では成立
    let mut till = Till::new(first);
    let held = red("O", 200, noon - seconds(11));
    till.square.put(Orders, open(held));
    till.square.put(Orders, red("O", 200, noon));
    till.square.put(Payments, payment("P", "O", 200, noon));
    till.read(noon - TimeDelta::milliseconds(600));
    assert_eq!(
        till.state(),
        [
            "P Settled 200 / O Completed 200",
            "12-22T02:59:49 12-22T03:00:00 - -",
            &one(200),
            "赤-1"
        ]
    );

    // 検索には未完了の注文だけが出ている
    let mut till = Till::new(first);
    till.square.put(Orders, open(red("O", 500, noon)));
    let paid_at = noon + seconds(3600);
    let done = till.square.put(Orders, red("O", 500, paid_at));
    done.late(seconds(3600));
    till.square.put(Payments, payment("P", "O", 500, paid_at));
    for (now, mark) in [
        (paid_at + seconds(60), "12-22T03:00:00 12-22T04:00:00 - -"),
        (paid_at + seconds(7200), "12-22T04:00:00 12-22T04:00:00 - -"),
    ] {
        till.read(now);
        let docs = "P Settled 500 / O Completed 500";
        assert_eq!(till.state(), [docs, mark, &one(500), "赤-1"]);
    }

    // 始める前の保留を、始めた後に会計する
    let mut till = Till::new(noon);
    let held = red("O", 500, noon - TimeDelta::days(2));
    let paid_at = noon + TimeDelta::days(1);
    till.square.put(Orders, open(held.clone()));
    let paid_text = red("", 0, paid_at)["updated_at"].clone();
    let done = json!({ "updated_at": paid_text, "closed_at": paid_text });
    till.square.put(Orders, with(held, done));
    till.square.put(Payments, payment("P", "O", 500, paid_at));
    till.read(noon + seconds(60));
    assert_eq!(till.state(), ["", "- - - -", "計0", ""]);
    till.read(paid_at + seconds(60));
    let docs = "P Settled 500 / O Completed 500";
    let mark = "12-23T03:00:00 12-23T03:00:00 - -";
    assert_eq!(till.state(), [docs, mark, &one(500), "赤-1"]);

    // 始める前に済んだ会計の返品。元の会計は、返品で更新されても、番号で読んでも入らない
    for updated in [false, true] {
        let mut till = Till::new(noon);
        let sold = red("S", 300, noon - TimeDelta::days(1));
        till.square.put(Orders, sold.clone());
        if updated {
            let fields = json!({ "updated_at": paid_text });
            till.square.put(Orders, with(sold, fields));
        }
        till.square.put(Orders, red_back("R", "S", 300, paid_at));
        till.square.put(Refunds, refund("F", "R", 300, paid_at));
        till.read(paid_at + seconds(60));
        assert_eq!(
            till.state(),
            [
                "F Settled -300 / R Completed -300",
                "12-23T03:00:00 - 12-23T03:00:00 -",
                "計-300 / 現金-300 / 赤 -300円 -1個 / 部1 -300円 -1個",
                ""
            ]
        );
        assert_eq!(till.shop.open(), r#"R/["r","b"] OriginalUndecided 12-23"#);
    }

    // 古い版が、新しい時刻で届く。印は進む
    let mut till = Till::new(first);
    let version = |yen, at, version: i64| with(red("O", yen, at), json!({ "version": version }));
    till.square.put(Orders, version(100, noon, 2));
    till.square.put(Orders, version(999, noon + seconds(9), 1));
    till.square.put(Payments, payment("P", "O", 100, noon));
    for (now, mark) in [
        (1, "12-22T03:00:00 12-22T03:00:00 - -"),
        (60, "12-22T03:00:09 12-22T03:00:00 - -"),
    ] {
        till.read(noon + seconds(now));
        let docs = "P Settled 100 / O Completed 100";
        assert_eq!(till.state(), [docs, mark, &one(100), "赤-1"]);
    }

    // 更新時刻が同じまま、支払方法が直る
    let mut till = Till::new(first);
    till.square.put(Orders, red("O", 100, noon));
    let paid = payment("P", "O", 100, noon);
    let unknown = with(paid.clone(), json!({ "source_type": "EXTERNAL" }));
    till.square.put(Payments, unknown);
    let known = till.square.put(Payments, gift_card(paid));
    known.changed_at(noon + seconds(60));
    for (now, method) in [(1, "不明"), (120, "商品券")] {
        till.read(noon + seconds(now));
        let docs = "P Settled 100 / O Completed 100";
        let totals = format!("計100 / {method}+100 / 赤 100円 1個 / 部1 100円 1個");
        let mark = "12-22T03:00:00 12-22T03:00:00 - -";
        assert_eq!(till.state(), [docs, mark, &totals, "赤-1"]);
    }

    // 前に読んだ一番新しい時刻の、ちょうど 7 日前の注文が、後から検索に出る。1 秒でも前なら入らない
    let mut till = Till::new(first);
    let week_ago = noon - TimeDelta::days(7);
    for (id, at) in [("A", week_ago), ("Z", week_ago - seconds(1))] {
        let late = till.square.put(Orders, red(id, 1, at));
        late.late(TimeDelta::days(7) + seconds(3600));
    }
    till.square.put(Orders, red("B", 2, noon));
    let mark = "12-22T03:00:00 - - -";
    till.read(noon + seconds(60));
    let unpaid = |yen: i64, n: i64| {
        format!("計{yen} / 不明+{yen} / 赤 {yen}円 {n}個 / 部1 {yen}円 {n}個 / 仮{n}件")
    };
    assert_eq!(till.state(), ["B Completed 2", mark, &unpaid(2, 1), "赤-1"]);
    till.read(noon + seconds(7200));
    let docs = "A Completed 1 / B Completed 2";
    assert_eq!(till.state(), [docs, mark, &unpaid(3, 2), "赤-2"]);

    // 新しい分を保存した後、古い範囲の途中で切れる。新しい分は残り、次の回は同じ古い範囲を読む
    let mut till = Till::new(first);
    let before = jst("2026-12-10", 12);
    let late = till.square.put(Orders, red("A", 100, before));
    late.late(TimeDelta::days(13));
    till.square
        .put(Payments, payment("PA", "A", 100, before))
        .late(TimeDelta::days(13));
    till.square.put(Orders, red("B", 200, noon));
    till.square.put(Payments, payment("PB", "B", 200, noon));
    till.read(noon + seconds(60));
    till.square.cut = Some(1);
    assert_eq!(till.fetch(true).err(), Some(Stop::Cut));
    let kept = [
        "PB Settled 200 / B Completed 200",
        "12-22T03:00:00 12-22T03:00:00 - -",
        &one(200),
        "赤-1",
    ];
    assert_eq!(till.state(), kept);
    till.read(noon + TimeDelta::days(2));
    assert_eq!(till.state(), kept, "7 日より前なので、新しい分には入らない");
    till.read_older();
    assert_eq!(
        till.state(),
        [
            "PA Settled 100 / PB Settled 200 / A Completed 100 / B Completed 200",
            "12-22T03:00:00 12-22T03:00:00 - 12-08T03:00:00",
            &two(300),
            "赤-2"
        ]
    );

    // 9 日遅れて出た返金は、古い範囲が一巡すれば入る
    let mut till = Till::new(first);
    till.square.put(Orders, red("S", 100, noon));
    till.square.put(Payments, payment("P", "S", 100, noon));
    till.square.put(Orders, red_back("R", "S", 100, noon));
    till.square
        .put(Refunds, refund("F", "R", 100, noon))
        .late(TimeDelta::days(9));
    let later = noon + TimeDelta::days(8);
    till.square.put(Orders, red("B", 200, later));
    till.square.put(Payments, payment("PB", "B", 200, later));
    // 返金の印も進める、処理中の返金
    let waiting = with(refund("G", "R", 1, later), json!({ "status": "PENDING" }));
    till.square.put(Refunds, waiting);
    let returned = "計300 / 現金+300 / 赤 300円 2個 / 部1 300円 2個";
    let expected = [
        (later, "12-16T03:00:00"),
        (later + TimeDelta::days(2), "12-09T03:00:00"),
        (later + TimeDelta::days(2), "12-02T03:00:00"),
        (later + TimeDelta::days(2), "-"),
    ];
    for (now, older) in expected {
        till.read(now + seconds(60));
        till.read_older();
        assert_eq!(
            till.state(),
            [
                "P Settled 100 / PB Settled 200 / G Pending -1 / B Completed 200 / R Completed -100 / S Completed 100",
                &format!("12-30T03:00:00 12-30T03:00:00 12-30T03:00:00 {older}"),
                returned,
                "赤-1"
            ]
        );
    }
    till.read(later + TimeDelta::days(3));
    till.read_older();
    assert_eq!(
        till.state(),
        [
            "P Settled 100 / PB Settled 200 / F Settled -100 / G Pending -1 / B Completed 200 / R Completed -100 / S Completed 100",
            "12-30T03:00:00 12-30T03:00:00 12-30T03:00:00 12-16T03:00:00",
            "計200 / 現金+300-100 / 赤 200円 1個 / 部1 200円 1個",
            "赤-1"
        ]
    );
}

// ---- 読めない記録

/// 記録に入れておき、log にも error の文にも出ないことを見る言葉
const SECRETS: [&str; 7] = [
    "ひみつ",
    "ばんごう",
    "98765",
    "RED",
    "赤い糸",
    "よけい",
    "2026-12",
];

#[test]
fn test_register_sales_req401_reading_one_bad_record() {
    // REQ-401 / SPEC-SQR-D4: 1 件だけを外し、ほかは入る。その日は、直るまで「読めない日」に残る
    // 朝 8 時は、世界時ではまだ前の日。日の幅を日本の日付で作らないと、1 日ずれる
    let morning = jst("2026-12-22", 8);
    let id = |name: &str| format!("ばんごう{name}");
    let world = |list: List, broken: &str, fields: &Value| {
        let mut till = Till::new(jst("2026-12-01", 0));
        let lines = |note: &str, yen| vec![with(line("a", "RED", yen), json!({ "note": note }))];
        let records = [
            (
                Orders,
                order(&id("A"), morning, lines("ひみつ", 100), vec![]),
            ),
            (Payments, payment(&id("PA"), &id("A"), 100, morning)),
            (
                Orders,
                order(&id("B"), morning, lines("ひみつ", 98765), vec![]),
            ),
            (Payments, payment(&id("PB"), &id("B"), 98765, morning)),
            (Orders, red_back(&id("R"), &id("A"), 100, morning)),
            (Refunds, refund(&id("F"), &id("R"), 100, morning)),
        ];
        for (of, body) in records {
            let version = till.square.put(of, body);
            if of == list && version.body["id"] == id(broken) {
                version.body = with(version.body.clone(), fields.clone());
            }
        }
        till
    };
    let whole = "計98765 / 現金+98865-100 / 赤 98765円 1個 / 部1 98765円 1個";
    let whole_stock = "赤-1";
    // 注文: 額は支払いから。支払い: 額は行から、方法は不明。返金: 引かれず、品だけが戻る
    let no_order = "計98765 / 現金+98865-100 / 差98765";
    let no_payment =
        "計98765 / 不明+98765 / 現金+100-100 / 赤 98765円 1個 / 部1 98765円 1個 / 仮1件";
    let no_refund = "計98865 / 現金+98865 / 赤 98865円 2個 / 部1 98865円 2個";
    let secret_line = with(
        line("a", "RED", 98765),
        json!({ "uid": null, "note": "ひみつ" }),
    );
    let twice = vec![line("a", "RED", 1), line("a", "RED", 1)];
    let half = json!([returns("r", &id("A"), vec![back("b", "RED", 1, "")])]);
    let usd = json!({ "amount": 98765, "currency": "USD" });
    let minus = money(-98765);
    let orders = [
        ("state", json!({ "state": "ひみつの状態" }), "12-19~12-22"),
        ("closed_at", json!({ "closed_at": null }), "12-19~12-22"),
        ("location_id", json!({ "location_id": null }), "12-19~12-22"),
        ("location_id", json!({ "location_id": "" }), "12-19~12-22"),
        ("uid", json!({ "line_items": [secret_line] }), "12-19~12-22"),
        ("uid", json!({ "line_items": twice }), "12-19~12-22"),
        (
            "source_line_item_uid",
            json!({ "returns": half }),
            "12-19~12-22",
        ),
        (
            "updated_at",
            json!({ "updated_at": "ひみつの日" }),
            "12-19~12-25",
        ),
        (
            "state",
            json!({ "state": null, "created_at": "ひみつの日" }),
            "?~12-22",
        ),
        (
            "updated_at",
            json!({ "state": null, "updated_at": null, "created_at": null }),
            "?~12-25",
        ),
        // 更新時刻が、作った日より前になっている。作った日も読めない日に入る
        (
            "state",
            json!({ "state": null, "updated_at": "2026-12-02T03:00:00Z" }),
            "12-19~12-22",
        ),
    ];
    let payments = [
        ("status", json!({ "status": null }), "12-19~12-22"),
        ("total_money", json!({ "total_money": usd }), "12-19~12-22"),
        (
            "total_money",
            json!({ "total_money": minus }),
            "12-19~12-22",
        ),
        ("order_id", json!({ "order_id": null }), "12-19~12-22"),
        ("order_id", json!({ "order_id": "" }), "12-19~12-22"),
        (
            "client_created_at",
            offline(json!({}), "ひみつの日"),
            "12-19~12-22",
        ),
        ("created_at", json!({ "created_at": null }), "?~12-22"),
    ];
    let refunds = [
        ("status", json!({ "status": "ひみつの状態" }), "12-19~12-22"),
        (
            "amount_money",
            json!({ "amount_money": null }),
            "12-19~12-22",
        ),
        ("order_id", json!({ "order_id": "" }), "12-19~12-22"),
        ("updated_at", json!({ "updated_at": null }), "12-19~12-25"),
    ];
    let of = |list, broken, name, cases: &[(&'static str, Value, &'static str)], totals, stock| {
        let cases = cases.iter().cloned();
        let cases =
            cases.map(|(field, edit, days)| (list, broken, name, field, edit, days, totals, stock));
        cases.collect::<Vec<_>>()
    };
    let mut cases = of(Orders, "B", "orders", &orders, no_order, "");
    cases.extend(of(
        Payments, "PB", "payments", &payments, no_payment, "赤-1",
    ));
    cases.extend(of(Refunds, "F", "refunds", &refunds, no_refund, "赤-1"));
    for (list, broken, name, field, edit, days, totals, stock) in cases {
        let what = format!("{name} {field} {edit}");
        let mut till = world(list, broken, &edit);
        let now = jst("2026-12-25", 9);
        let ((), log) = capture(|| till.read(now));
        assert_eq!(till.shop.totals("all"), totals, "{what}");
        assert_eq!(till.shop.stock(), stock, "{what}");
        assert_eq!(till.unreadable(), days, "{what}");
        assert!(
            log.contains(&format!("kind=\"{name}\" field=\"{field}\"")),
            "{what}: {log}"
        );
        for secret in SECRETS {
            assert!(!log.contains(secret), "{what}: {log}");
        }

        // 同じ物をまた読んでも、日は残り、log は増えない
        let ((), log) = capture(|| till.read(now));
        assert_eq!(till.unreadable(), days, "{what} 読み直し");
        assert_eq!(log, "", "{what}");
        // 7 日より後の会計が進み、読む範囲から外れても残る。ほかの会計は入る
        let later = jst("2027-01-10", 12);
        till.square.put(Orders, red("N", 50, later));
        till.square.put(Payments, payment("PN", "N", 50, later));
        till.read(later);
        match field {
            // 更新時刻が読めなければ、終わりは読んだ日まで伸びる
            "updated_at" => assert!(till.unreadable().starts_with(&days[..2]), "{what}"),
            _ => assert_eq!(till.unreadable(), days, "{what} 読む範囲の外"),
        }
        assert!(till.docs().contains("N Completed 50"), "{what}");
        till.square.records.remove(&(Orders, "N".to_string()));
        till.square.records.remove(&(Payments, "PN".to_string()));

        // 直って更新されれば入り、日も消える
        let mut fixed = world(list, "", &json!({}));
        let key = (list, id(broken));
        let mut version = fixed.square.records.remove(&key).unwrap().remove(0);
        version.updated = later;
        version.body["updated_at"] = "2027-01-10T03:00:00.000Z".into();
        till.square.records.insert(key, vec![version]);
        till.read(later + seconds(60));
        assert_eq!(till.unreadable(), "", "{what} 直った後");
        let day = till.shop.totals("2026-12-22");
        assert_eq!(day, whole, "{what} 直った後");
        assert_eq!(
            till.shop.stock(),
            "赤-2",
            "{what} N の 1 個と {whole_stock}"
        );
    }

    // 300 円の品を 500 円の品に替えた交換の、行の一覧だけが null。空と読むと、200 円の日計が 500 円になる
    let (sold, traded) = (jst("2026-12-21", 12), jst("2026-12-22", 11));
    let mut wrong = Vec::new();
    for place in ["/returns", "/returns/0/return_line_items", "/line_items"] {
        let mut till = Till::new(jst("2026-12-01", 0));
        till.square.put(Orders, red("O", 300, sold));
        till.square.put(Payments, payment("P", "O", 300, sold));
        let source = vec![returns("r", "O", vec![back("b", "RED", 300, "a")])];
        let trade = order("X", traded, vec![line("a", "RED", 500)], source);
        till.square.put(Orders, trade.clone());
        till.square.put(Payments, payment("PX", "X", 200, traded));
        let seen = |till: &Till| {
            let day = till.shop.sum("2026-12-22");
            (day.total_yen, day.gap_yen, till.unreadable())
        };
        let mut days = Vec::new();
        for broken in [false, true, false] {
            let given = till.square.put(Orders, trade.clone());
            if broken {
                *given.body.pointer_mut(place).unwrap() = Value::Null;
            }
            till.read(jst("2026-12-23", 9));
            days.push(seen(&till));
        }
        let whole = || (200, 0, String::new());
        if days != [whole(), (200, 0, "12-19~12-22".to_string()), whole()] {
            wrong.push((place, days));
        }
    }
    assert_eq!(wrong, vec![]);

    // 応答の全体が知らない形なら、その回は何も残らない。error は中身を持たない
    let mut till = world(Orders, "B", &json!({ "id": null }));
    till.square.now = morning + seconds(60);
    let (stopped, log) = capture(|| till.fetch(false).err());
    assert_eq!(
        (format!("{stopped:?}").as_str(), log.as_str()),
        ("Some(Bad)", "")
    );
    assert_eq!(last_read(&till.shop.conn).unwrap(), None);
}

#[test]
fn test_register_sales_req401_reading_unreadable_days() {
    // REQ-401 / SPEC-SQR-D4・SPEC-REG-D5: オフラインの会計が読めない日は、実際に売れた日を含む
    let first = jst("2026-12-01", 0);
    let broken = json!({ "state": null, "status": null });
    // 12/31 か 12/28 にオフラインで売り、年明けに届く。注文と支払いの片方だけが読めない
    for (arrived, device_at, days) in [
        ("2027-01-01", "2026-12-31T14:50:00Z", "12-29~01-01"),
        ("2027-01-03", "2026-12-28T03:00:00Z", "12-28~01-03"),
    ] {
        for order_is_broken in [true, false] {
            let mut till = Till::new(first);
            let at = jst(arrived, 10);
            let sold = red("O", 100, at);
            let paid = offline(payment("P", "O", 100, at), device_at);
            let [sold, paid] = match order_is_broken {
                true => [with(sold, broken.clone()), paid],
                false => [sold, with(paid, broken.clone())],
            };
            for (list, body) in [(Orders, sold), (Payments, paid)] {
                till.square.put(list, body);
            }
            till.read(at + seconds(60));
            assert_eq!(till.unreadable(), days, "{arrived} 注文: {order_is_broken}");
        }
    }

    // 180 円を 90 円ずつ払い、12/21 の側の額が壊れている。会計は 12/20 に入るので、12/20 も読めない日になる
    let mut till = Till::new(first);
    let at = jst("2026-12-26", 10);
    till.square.put(Orders, red("O", 180, at));
    let half = |id, device_at| offline(payment(id, "O", 90, at), device_at);
    till.square
        .put(Payments, half("P1", "2026-12-20T03:00:00Z"));
    let bad = with(
        half("P2", "2026-12-21T03:00:00Z"),
        json!({ "total_money": null }),
    );
    till.square.put(Payments, bad.clone());
    // 同じ日に届いた、ほかの会計の端末の日は混ざらない
    till.square.put(Orders, red("X", 50, at));
    let other = offline(payment("PX", "X", 50, at), "2026-12-11T03:00:00Z");
    till.square.put(Payments, other);
    till.read(at + seconds(60));
    assert_eq!(till.unreadable(), "12-20~12-26");
    // 注文の番号も読めない支払いは、自分の端末の日を使う
    let mut alone = Till::new(first);
    let nowhere = with(
        half("P", "2026-12-20T03:00:00Z"),
        json!({ "order_id": null }),
    );
    alone.square.put(Payments, nowhere);
    alone.read(at + seconds(60));
    assert_eq!(alone.unreadable(), "12-20~12-26");
    // もう片方の支払いが読む範囲から外れても、前に分かった日は狭まらない
    let later = jst("2027-01-10", 10);
    till.square.put(Payments, payment("PN", "無い", 1, later));
    till.read(later);
    let again = with(bad, json!({ "updated_at": "2027-01-10T01:30:00Z" }));
    till.square.put(Payments, again);
    till.read(later + seconds(3600));
    assert_eq!(till.unreadable(), "12-20~01-10");
}

#[test]
fn test_register_sales_req401_reading_stale_content_keeps_days() {
    // REQ-401 / SPEC-SQR-D4: 新しい内容を読めなかった返金は、古い内容が読めても、読めない日から消えない
    let mut till = Till::new(jst("2026-12-01", 0));
    let (sold, settled) = (jst("2026-12-22", 12), jst("2026-12-31", 12));
    till.square.put(Orders, red("S", 500, sold));
    till.square.put(Payments, payment("P", "S", 500, sold));
    let waiting = with(refund("F", "R", 100, sold), json!({ "status": "PENDING" }));
    till.square.put(Refunds, waiting.clone());
    till.read(sold + seconds(60));
    assert_eq!(till.unreadable(), "");

    // 成立した内容の、状態が無い。もう一度読むと、更新時刻も無い
    let done = with(
        refund("F", "R", 100, sold),
        json!({ "updated_at": "2026-12-31T03:00:00.000Z" }),
    );
    let broken = till
        .square
        .put(Refunds, with(done.clone(), json!({ "status": null })));
    assert_eq!(broken.updated, settled);
    till.read(settled + seconds(60));
    assert_eq!(till.unreadable(), "12-19~12-31");
    let key = (Refunds, "F".to_string());
    let versions = till.square.records.get_mut(&key).unwrap();
    versions[1].body = with(versions[1].body.clone(), json!({ "updated_at": null }));
    till.read(settled + seconds(120));
    assert_eq!(till.unreadable(), "12-19~12-31");

    // 古い範囲で、成立する前の内容がまた返る
    till.square.records.get_mut(&key).unwrap().pop();
    till.read_older();
    let day = |till: &Till| till.shop.sum("2026-12-22").total_yen;
    assert_eq!(
        (day(&till), till.unreadable().as_str()),
        (500, "12-19~12-31")
    );
    // 外した時と同じ更新時刻でも、読めれば消える
    till.square.put(Refunds, done);
    till.read(settled + seconds(600));
    assert_eq!((day(&till), till.unreadable().as_str()), (400, ""));
}

#[test]
fn test_register_sales_req401_reading_same_order_as_saving() {
    // REQ-401 / SPEC-SQR-D4・SPEC-REG-D1: 読めない日が消えるのは、外したどの内容よりも古くない内容が読めた時だけ。
    // 新旧は、保存する時と同じ、成立・版・更新時刻の順
    let noon = jst("2026-12-22", 12);
    let sale = |version: Value, minute: i64| {
        let at = refund("", "", 0, noon + TimeDelta::minutes(minute))["updated_at"].clone();
        let fields = json!({ "version": version, "updated_at": at });
        (Orders, with(red("A", 100, noon), fields))
    };
    let back = |status: &str, minute: i64| {
        let at = refund("", "", 0, noon + TimeDelta::minutes(minute))["updated_at"].clone();
        let fields = json!({ "status": status, "updated_at": at });
        (Refunds, with(refund("A", "R", 100, noon), fields))
    };
    // 決まった形でない欄、読めない額、始める前に閉じた注文
    let lacking =
        |(list, body): (List, Value), name: &str| (list, with(body, json!({ name: true })));
    let no_yen = |given: (List, Value)| match given.0 {
        Orders => lacking(given, "line_items"),
        _ => lacking(given, "amount_money"),
    };
    let old = |(list, body)| {
        let closed = json!({ "closed_at": "2026-11-30T14:59:59Z" });
        (list, with(body, closed))
    };
    // 欄は在るが、中身が null
    let null = |(list, mut body): (List, Value), name: &str| {
        body[name] = Value::Null;
        (list, body)
    };
    let v = |version: i64, minute| sale(json!(version), minute);
    let (done, waiting) = ("COMPLETED", "PENDING");
    // 渡す順の内容と、その後に読めない日が残るか
    let cases = [
        (
            "古い版では消えない",
            vec![
                (no_yen(v(2, 0)), true),
                (v(1, 0), true),
                (v(1, 9), true),
                (v(2, 0), false),
            ],
        ),
        (
            "正しい版が読めれば、更新時刻が前でも消える",
            vec![(v(2, 0), false), (no_yen(v(1, 9)), true), (v(2, 0), false)],
        ),
        (
            "成立した返金は、処理中の内容では消えない",
            vec![
                (back(waiting, 0), false),
                (no_yen(back(done, 0)), true),
                (back(waiting, 0), true),
                (back(waiting, 9), true),
                (back(done, 0), false),
            ],
        ),
        (
            "処理中の内容は、成立した内容が読めれば、更新時刻が前でも消える",
            vec![(no_yen(back(waiting, 9)), true), (back(done, 0), false)],
        ),
        (
            "状態が読めなければ、版と更新時刻で比べる",
            vec![
                (lacking(v(2, 0), "state"), true),
                (v(1, 9), true),
                (v(2, 0), false),
                (lacking(back(done, 9), "status"), true),
                (back(done, 0), true),
                (back(waiting, 9), false),
            ],
        ),
        (
            "版が読めなければ、更新時刻で比べる",
            vec![
                (lacking(v(2, 9), "version"), true),
                (v(2, 0), true),
                (v(2, 9), false),
            ],
        ),
        (
            "版の無い内容は、版のある内容より古い",
            vec![
                (no_yen(sale(json!(null), 9)), true),
                (v(1, 0), false),
                (no_yen(v(1, 0)), true),
                (sale(json!(null), 9), true),
                (v(1, 0), false),
            ],
        ),
        (
            "更新時刻が読めなければ、成立したかと版で比べる",
            vec![
                (lacking(back(done, 0), "updated_at"), true),
                (back(waiting, 9), true),
                (back(done, 0), false),
            ],
        ),
        (
            "違う欄が読めない内容を 2 つ外したら、どちらか 1 つより古い間は消えない",
            vec![
                (lacking(back(done, 0), "updated_at"), true),
                (lacking(back(done, 9), "status"), true),
                (back(done, 0), true),
                (back(done, 9), false),
            ],
        ),
        (
            "同じ 2 つを外して、処理中の内容が先に読める",
            vec![
                (lacking(back(done, 0), "updated_at"), true),
                (lacking(back(done, 9), "status"), true),
                (back(waiting, 9), true),
                (back(done, 9), false),
            ],
        ),
        (
            "外した内容に別々の回で 1 つずつ勝っても、どれよりも古くない内容が読めるまで消えない",
            vec![
                (null(v(2, 0), "line_items"), true),
                (null(v(3, 9), "version"), true),
                (v(2, 0), true),
                (v(1, 9), true),
                (v(3, 9), false),
            ],
        ),
        (
            "始める前に閉じた注文も、古い内容か、版の読めない内容では消えない",
            vec![
                (no_yen(v(4, 0)), true),
                (old(v(3, 9)), true),
                (old(lacking(v(4, 9), "version")), true),
                (old(v(4, 0)), false),
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (name, steps) in cases {
        let mut till = Till::new(jst("2026-12-01", 0));
        let (mut got, mut want) = (Vec::new(), Vec::new());
        for ((list, mut body), left) in steps {
            // 一覧に出る時刻は、更新時刻が読めない内容でも要る
            let at = body["updated_at"].clone();
            if !at.is_string() {
                body["updated_at"] = body["created_at"].clone();
            }
            till.square.put(list, body).body["updated_at"] = at;
            till.read(noon + TimeDelta::hours(1));
            got.push(till.unreadable());
            want.push(if left { "12-19~12-22" } else { "" });
        }
        if got != want {
            wrong.push(format!("{name}: {got:?}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn test_register_sales_req401_reading_unreadable_over_midnight() {
    // REQ-401 / SPEC-SQR-D4: 読み始めた後の、日が替わってから作った返金も、その日が読めない日に入る
    let mut till = Till::new(jst("2026-12-01", 0));
    let midnight = jst("2027-01-01", 0);
    let given = till.square.put(Refunds, refund("F", "R", 100, midnight));
    given.body["updated_at"] = json!("");
    till.read(midnight - TimeDelta::milliseconds(500));
    assert_eq!(till.unreadable(), "12-29~01-01");
    // 更新時刻が、作った日より前を指していても同じ
    let mut till = Till::new(jst("2026-12-01", 0));
    let given = json!({ "status": null, "updated_at": "2026-12-31T03:00:00Z" });
    let given = with(refund("F", "R", 100, midnight), given);
    till.square.put(Refunds, given);
    till.read(midnight + seconds(60));
    assert_eq!(till.unreadable(), "12-29~01-01");
}

// ---- 乱数の 40 日

/// 7 日以内か、それより遅れて検索に出る、40 日分の会計・返品・返金
fn trade(rng: &mut StdRng, first: Instant) -> Square {
    let mut square = Square::default();
    let hours = |rng: &mut StdRng, from: f64, to: f64| {
        TimeDelta::milliseconds((rng.gen_range(from..to) * 3_600_000.0) as i64)
    };
    let lag = |rng: &mut StdRng| {
        let usual = rng.gen_bool(0.97);
        let choices: &[i64] = match usual {
            true => &[0, 0, 2, 3, 7],
            false => &[3600, 6 * 3600, 3 * 86400, 9 * 86400],
        };
        seconds(*choices.choose(rng).unwrap())
    };
    let mut n = 0;
    for day in 0..40 {
        for _ in 0..rng.gen_range(1..=4) {
            n += 1;
            let sold_at = first + TimeDelta::days(day) + hours(rng, 10.0, 19.0);
            let is_offline = rng.gen_bool(0.1);
            let at = match is_offline {
                true => sold_at + hours(rng, 1.0, 72.0),
                false => sold_at,
            };
            let (o, p, r, f) = (
                format!("O{n}"),
                format!("P{n}"),
                format!("R{n}"),
                format!("F{n}"),
            );
            let item = ["RED", "BLUE", "CLOTH", "店に無い"][rng.gen_range(0..4)];
            let sized = |row| match item {
                "CLOTH" => meter(row, "0.5"),
                _ => row,
            };
            let versioned = rng.gen_bool(0.5);
            let version = |order, version: i64| {
                with(order, json!({ "version": versioned.then_some(version) }))
            };
            let held = rng.gen_bool(0.3);
            let made = match held {
                true => at - seconds(*[11, 60, 3 * 86400].choose(rng).unwrap()),
                false => at,
            };
            let sold = order(&o, made, vec![sized(line("a", item, n))], vec![]);
            if held {
                square
                    .put(Orders, version(open(sold.clone()), 1))
                    .late(lag(rng));
            }
            let text = |at: Instant| red("", 0, at)["updated_at"].clone();
            let done = json!({ "updated_at": text(at), "closed_at": text(at) });
            let sold = version(with(sold, done), 2);
            square.put(Orders, sold.clone()).late(lag(rng));
            let mut paid = payment(&p, &o, n, at);
            if is_offline {
                paid = offline(paid, sold_at.to_rfc3339().as_str());
            }
            let unknown = with(paid.clone(), json!({ "source_type": "EXTERNAL" }));
            square.put(Payments, unknown).late(lag(rng));
            if rng.gen_bool(0.1) {
                let later = at + hours(rng, 0.1, 24.0);
                let known = square.put(Payments, gift_card(paid));
                known.changed_at(later).late(lag(rng));
            }
            let returned_at = at + hours(rng, 0.1, 480.0);
            if rng.gen_bool(0.25) && returned_at < first + TimeDelta::days(40) {
                if rng.gen_bool(0.5) {
                    let touched = with(sold, json!({ "updated_at": text(returned_at) }));
                    square.put(Orders, version(touched, 3)).late(lag(rng));
                }
                let line = sized(back("b", item, n, "a"));
                let order = order(&r, returned_at, vec![], vec![returns("r", &o, vec![line])]);
                let hidden = match rng.gen_bool(0.5) {
                    true => seconds(3600),
                    false => lag(rng),
                };
                square.put(Orders, order).late(hidden);
                let given = refund(&f, &r, n, returned_at);
                if rng.gen_bool(0.3) {
                    let waiting = with(given.clone(), json!({ "status": "PENDING" }));
                    square.put(Refunds, waiting).late(lag(rng));
                }
                let settled = json!({ "updated_at": text(returned_at + seconds(2)) });
                square.put(Refunds, with(given, settled)).late(lag(rng));
            }
        }
    }
    square
}

/// 新旧（SPEC-REG-D1）。Square の欄から直に作る。同じ新旧なら、支払方法が分かったほうが新しい
type Age = (bool, Option<i64>, Instant, bool);

fn age_in_square(list: List, body: &Value) -> Age {
    let state = if list == Orders { "state" } else { "status" };
    (
        body[state] == "COMPLETED",
        body["version"].as_i64().filter(|_| list == Orders),
        utc(body["updated_at"].as_str().unwrap()),
        body["external_details"]["type"].is_string(),
    )
}

fn age_saved(doc: &RegisterDocument) -> Age {
    let (done, known) = match &doc.body {
        DocumentBody::Sale(sale) => (sale.state == SaleState::Completed, false),
        DocumentBody::Payment(payment) => (
            payment.state == MoneyState::Settled,
            payment.method.is_some(),
        ),
        DocumentBody::Refund(refund) => (refund.state == MoneyState::Settled, false),
    };
    (done, doc.version, utc(&doc.updated_at), known)
}

/// 読み始めた時点で検索に出ていた記録のうち、足りないか、それより古い物
fn missed(seen: &[((String, String), Age)], since: Instant, till: &Till) -> Vec<String> {
    let docs = saved_since(&till.shop.conn, &since.to_rfc3339());
    let missed = seen.iter();
    let missed = missed.filter(|(key, age)| docs.get(key).is_none_or(|doc| age_saved(doc) < *age));
    missed.map(|(key, _)| format!("{key:?}")).collect()
}

/// 途中で止まった回数を返す
fn forty_days(seed: u64) -> u32 {
    let mut rng = StdRng::seed_from_u64(seed);
    let first = jst("2026-12-01", 0);
    let start = first + TimeDelta::days(3) + TimeDelta::hours(12);
    let mut till = Till::new(start);
    till.square = trade(&mut rng, first);
    let records = till.square.records.clone();
    // 一番遅い記録（43 日目）が出そろう日と、その後に古い範囲が一巡する日
    let calm = first + TimeDelta::days(52);
    let end = calm + TimeDelta::days(6);
    let (mut now, mut stops) = (start, 0);
    while now < end {
        till.square.now = now.max(till.square.now);
        // 比べるのは、7 日以内（ちょうどを含む）の記録
        let week_ago = till.square.now - TimeDelta::days(7);
        let in_scope = |list, body: &Value| {
            let name = if list == Orders {
                "closed_at"
            } else {
                "created_at"
            };
            body[name].as_str().is_none_or(|at| utc(at) >= start)
        };
        let kinds = |list| match list {
            Orders => "sale",
            Payments => "payment",
            Refunds => "refund",
        };
        let listed = till.square.listed().into_iter();
        let listed = listed.filter(|((list, _), version)| {
            version.updated >= start.max(week_ago) && in_scope(*list, &version.body)
        });
        let seen: Vec<_> = listed
            .map(|((list, id), version)| {
                let key = (kinds(list).to_string(), id.to_string());
                (key, age_in_square(list, &version.body))
            })
            .collect();
        for older in [false, true] {
            // 通信の途中か、保存の途中で止める
            till.square.cut = (now < calm && rng.gen_bool(0.1)).then(|| rng.gen_range(0..6));
            let fetched = till.fetch(older);
            till.square.cut = None;
            let Ok(reading) = fetched else {
                stops += 1;
                break;
            };
            let Some(reading) = reading else { break };
            if now < calm && rng.gen_bool(0.05) {
                let place = [
                    "register_documents WHEN NEW.kind = 'payment'",
                    "app_settings",
                ];
                let place = place.choose(&mut rng).unwrap();
                let trigger = format!(
                    "CREATE TEMP TRIGGER stop BEFORE INSERT ON {place}
                     BEGIN SELECT RAISE(ABORT, 'わざと止める'); END;"
                );
                till.shop.conn.execute_batch(&trigger).unwrap();
                let stopped = till.save(reading).is_err();
                till.shop.conn.execute_batch("DROP TRIGGER stop").unwrap();
                if stopped {
                    stops += 1;
                    break;
                }
            } else {
                till.save(reading).unwrap();
            }
            assert_eq!(missed(&seen, week_ago, &till), [""; 0], "種 {seed} {now}");
        }
        now += TimeDelta::hours(*[1, 6, 9, 14].choose(&mut rng).unwrap());
        if now < calm && rng.gen_bool(0.02) {
            now += TimeDelta::days(rng.gen_range(2..=15));
        }
    }
    till.shop.audit();

    // 何も起きない Square を、1 度で読んだ結果と同じ
    let mut once = Till::new(start);
    once.square.records = records;
    once.read(end);
    let (got, want) = (saved(&till.shop.conn), saved(&once.shop.conn));
    let keys = got.keys().chain(want.keys());
    let wrong: Vec<_> = keys.filter(|key| got.get(*key) != want.get(*key)).collect();
    assert!(wrong.is_empty(), "種 {seed}: {wrong:?}");
    assert_eq!(till.shop.state(), once.shop.state(), "種 {seed}");
    assert_eq!(till.unreadable(), "", "種 {seed}");
    stops
}

#[test]
fn test_register_sales_req401_reading_random_days() {
    // REQ-401 / SPEC-SQR-D1・SPEC-REG-D1: どこで止まっても、遅れて出ても、抜けも二重も無い
    let stops: u32 = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..20)
            .map(|seed| scope.spawn(move || forty_days(seed)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).sum()
    });
    assert!(stops > 200, "止まった回数: {stops}");
}

// ---- バックアップを戻した後

#[test]
fn test_register_sales_req401_reading_after_older_backup() {
    // REQ-401・REQ-901 / SPEC-SQR-D1: 印は記録と一緒に戻るので、戻した所から読み直せば、間の会計が 1 回ずつ入る
    let mut till = Till::new(jst("2026-12-01", 0));
    let day = |n: i64| jst("2026-12-02", 12) + TimeDelta::days(n);
    for n in 0..30 {
        let id = format!("{n:02}");
        till.square.put(Orders, red(&format!("S{id}"), 100, day(n)));
        let paid = payment(&format!("P{id}"), &format!("S{id}"), 100, day(n));
        till.square.put(Payments, paid);
    }
    // 戻した後に読む範囲の中で、前の会計が返品される
    till.square.put(Orders, red_back("R", "S01", 100, day(20)));
    till.square.put(Refunds, refund("F", "R", 100, day(20)));

    for n in 0..5 {
        till.read(day(n) + seconds(60));
    }
    let dir = tempfile::tempdir().unwrap();
    let backup = dir.path().join("backup.db");
    let copy = [backup.to_str().unwrap()];
    till.shop.conn.execute("VACUUM INTO ?1", copy).unwrap();
    for n in 5..30 {
        till.read(day(n) + seconds(60));
        till.read_older();
    }
    let whole = "計2900 / 現金+3000-100 / 赤 2900円 29個 / 部1 2900円 29個";
    assert_eq!(till.shop.totals("all"), whole);
    let (docs, state) = (saved(&till.shop.conn), till.shop.state());

    till.shop.conn = DbConnection::open(&backup).unwrap();
    assert_eq!(
        till.shop.totals("all"),
        "計500 / 現金+500 / 赤 500円 5個 / 部1 500円 5個"
    );
    till.read(day(29) + seconds(120));
    assert_eq!(saved(&till.shop.conn), docs);
    assert_eq!(till.shop.state(), state);
}

// ---- ADR の例。番号は ADR の X の番号

impl Till {
    fn put_all(&mut self, records: Vec<(List, Value)>) {
        for (list, body) in records {
            self.square.put(list, body);
        }
    }

    /// 期間ごとの和・在庫・決まらない行
    fn check(&self, what: &str, sums: &[(&str, &str)], effects: &str, open: &str) {
        for (period, want) in sums {
            assert_eq!(self.shop.totals(period), *want, "{what} {period}");
        }
        assert_eq!(self.shop.effects(), effects, "{what} 在庫");
        assert_eq!(self.shop.open(), open, "{what} 決まらない行");
    }
}

/// 渡した行だけの会計と、現金の支払い
fn sold(id: &str, lines: Vec<Value>, yen: i64, at: Instant) -> Vec<(List, Value)> {
    let paid = payment(&format!("P{id}"), id, yen, at);
    vec![(Orders, order(id, at, lines, vec![])), (Payments, paid)]
}

#[test]
fn test_register_sales_req401_reading_adr_examples() {
    // REQ-401・REQ-202 / SPEC-SQ-D4・D5・D8: Square の応答から始めても、ADR の「決まりから出る結果」になる
    let first = jst("2026-12-01", 0);
    let noon = jst(D, 12);
    let new = || Till::new(first);
    let soon = noon + seconds(60);
    let reds =
        |yen: i64, n: i64| format!("計{yen} / 現金+{yen} / 赤 {yen}円 {n}個 / 部1 {yen}円 {n}個");
    let one_red = |id: &str| format!("{id} 赤-1 12-22 [a]");
    let red_line = |yen| vec![line("a", "RED", yen)];

    // X10
    let mut till = new();
    till.put_all(sold("A", red_line(100), 100, noon));
    till.read(soon);
    till.check("X10", &[(D, &reds(100, 1))], &one_red("A"), "");

    // X11: 読む途中と保存の途中なら何も残らず、保存の後なら読み直しても増えない。遅れて出た会計は 1 回入る
    let mut till = new();
    till.put_all(sold("A", red_line(100), 100, noon));
    let late = [
        ("B", noon - TimeDelta::days(3)),
        ("C", noon - TimeDelta::days(10)),
    ];
    for (id, at) in late {
        for (list, body) in sold(id, red_line(100), 100, at) {
            let version = till.square.put(list, body);
            version.late(noon + TimeDelta::days(1) - at);
        }
    }
    till.square.now = soon;
    for calls in 0..3 {
        till.square.cut = Some(calls);
        assert_eq!(till.fetch(false).err(), Some(Stop::Cut));
    }
    let reading = till.fetch(false).unwrap().unwrap();
    let stop = "CREATE TEMP TRIGGER stop BEFORE INSERT ON app_settings
                BEGIN SELECT RAISE(ABORT, 'わざと止める'); END;";
    till.shop.conn.execute_batch(stop).unwrap();
    assert!(till.save(reading).is_err());
    till.shop.conn.execute_batch("DROP TRIGGER stop").unwrap();
    assert_eq!((till.docs().as_str(), till.mark()), ("", None));
    for _ in 0..2 {
        till.read(soon);
        till.check("X11 再開", &[("all", &reds(100, 1))], &one_red("A"), "");
    }
    till.read(noon + TimeDelta::days(2));
    let effects = "A 赤-1 12-22 [a] / B 赤-1 12-19 [a]";
    till.check("X11 3 日前の会計", &[("all", &reds(200, 2))], effects, "");
    till.read_older();
    let effects = "A 赤-1 12-22 [a] / B 赤-1 12-19 [a] / C 赤-1 12-12 [a]";
    till.check("X11 10 日前の会計", &[("all", &reds(300, 3))], effects, "");

    // X12: 更新時刻が同じ A・B が別のページにある。A を読んだ所で止まる
    let both = "A 赤-1 12-22 [a] / B 赤-1 12-22 [a]";
    let mut till = new();
    till.square.page = Some(1);
    till.put_all(sold("A", red_line(100), 100, noon));
    till.put_all(sold("B", red_line(100), 100, noon));
    till.square.now = soon;
    till.square.cut = Some(1);
    assert_eq!(till.fetch(false).err(), Some(Stop::Cut));
    for _ in 0..2 {
        till.read(soon);
        till.check("X12 止まった後", &[(D, &reds(200, 2))], both, "");
    }
    // A だけが出た回を保存し、B は次の回に出る
    let mut till = new();
    till.put_all(sold("A", red_line(100), 100, noon));
    for (list, body) in sold("B", red_line(100), 100, noon) {
        till.square.put(list, body).late(seconds(600));
    }
    till.read(soon);
    till.check("X12 A だけ", &[(D, &reds(100, 1))], &one_red("A"), "");
    till.read(noon + seconds(1200));
    till.check("X12 次の回", &[(D, &reds(200, 2))], both, "");

    // X13: PC の時計が 10 分進んでいても、その間の会計が入る
    let mut till = new();
    till.clock_ahead = seconds(600);
    till.put_all(sold("A", red_line(100), 100, noon));
    till.read(noon + seconds(10));
    till.put_all(sold("B", red_line(100), 100, noon + seconds(300)));
    till.read(noon + seconds(310));
    till.check("X13", &[(D, &reds(200, 2))], both, "");
    assert_eq!(till.marked(), "12-22T03:05:00 12-22T03:05:00 - -");

    // X15: 元の会計の更新が 2 回届く
    let next = jst("2026-12-23", 12);
    let mut till = new();
    till.put_all(sold("A", red_line(100), 100, noon));
    till.square.put(Orders, red_back("B", "A", 100, next));
    till.square.put(Refunds, refund("R", "B", 100, next));
    let returned = "計-100 / 現金-100 / 赤 -100円 -1個 / 部1 -100円 -1個";
    for (version, updated_at) in [(5, "2026-12-23T04:00:00Z"), (6, "2026-12-23T05:00:00Z")] {
        let touched = json!({ "version": version, "updated_at": updated_at });
        till.square.put(Orders, with(red("A", 100, noon), touched));
        till.read(utc(updated_at) + seconds(60));
        let sums = [(D, reds(100, 1)), ("2026-12-23", returned.to_string())];
        let sums = sums.each_ref().map(|(day, want)| (*day, want.as_str()));
        let effects = r#"A 赤-1 12-22 [a] / B 赤+1 12-23 [["r","b"]]"#;
        till.check("X15", &sums, effects, "");
    }

    // X16: 金額だけの返金は、成立したときだけ引く。古い状態に戻さず、品は戻らない
    let amount_back = |id: &str, at| {
        let lines = vec![back("b", "", 20, "")];
        order(id, at, vec![], vec![returns("r", "A", lines)])
    };
    let kept = reds(100, 1);
    let less = "計80 / 現金+100-20 / ? -20円 / 赤 100円 1個 / 部? -20円 / 部1 100円 1個";
    for (status, want) in [("COMPLETED", less), ("FAILED", &kept), ("REJECTED", &kept)] {
        let mut till = new();
        till.put_all(sold("A", red_line(100), 100, noon));
        till.square.put(Orders, amount_back("B", noon));
        let waiting = with(refund("R", "B", 20, noon), json!({ "status": "PENDING" }));
        till.square.put(Refunds, waiting.clone());
        till.read(soon);
        till.check("X16 処理中", &[(D, &kept)], &one_red("A"), "");
        let ended = json!({ "status": status, "updated_at": "2026-12-22T05:00:00Z" });
        till.square.put(Refunds, with(waiting.clone(), ended));
        till.read(noon + seconds(3 * 3600));
        till.check(status, &[(D, want)], &one_red("A"), "");
        let stale = till.square.put(Refunds, waiting);
        stale.changed_at(noon + seconds(4 * 3600));
        till.read(noon + seconds(5 * 3600));
        till.check("X16 古い応答", &[(D, want)], &one_red("A"), "");
    }
    // 12/31 に返品し、返金は 1/1 に作る。別に、12/31 に作った返金が 1/1 に成立する
    let (dec, jan) = (jst("2026-12-31", 12), jst("2027-01-01", 12));
    for made_in_january in [true, false] {
        let mut till = new();
        till.put_all(sold("A", red_line(100), 100, noon));
        till.square.put(Orders, red_back("B", "A", 100, dec));
        till.read(dec + seconds(60));
        let given = refund("R", "B", 100, if made_in_january { jan } else { dec });
        till.square
            .put(Refunds, with(given.clone(), json!({ "status": "PENDING" })));
        till.square.put(
            Refunds,
            with(given, json!({ "updated_at": "2027-01-01T04:00:00Z" })),
        );
        till.read(jan + seconds(7200));
        let (december, january) = match made_in_january {
            true => ("計0", returned),
            false => (returned, "計0"),
        };
        let effects = r#"A 赤-1 12-22 [a] / B 赤+1 12-31 [["r","b"]]"#;
        till.check(
            "X16 年またぎ",
            &[("2026-12-31", december), ("2027-01", january)],
            effects,
            "",
        );
    }

    // X17: 完了の後に、古い保留の応答が届く。版が無くても、更新時刻が同じでも、戻らない。印も戻らない
    for (version, held_at) in [
        (Some(1), "2026-12-22T02:00:00Z"),
        (None, "2026-12-22T03:00:00Z"),
    ] {
        let mut till = new();
        let fields = json!({ "version": version.map(|version: i64| version + 1) });
        let sale = with(red("A", 120, noon), fields);
        till.square.put(Orders, sale.clone());
        till.square.put(Payments, payment("P", "A", 120, noon));
        till.read(soon);
        let held = json!({ "version": version, "updated_at": held_at });
        let stale = till.square.put(Orders, open(with(sale, held)));
        stale.changed_at(noon + seconds(120));
        till.read(noon + seconds(180));
        till.check("X17", &[(D, &reds(120, 1))], &one_red("A"), "");
        assert_eq!(till.marked(), "12-22T03:00:00 12-22T03:00:00 - -");
        // 版も更新時刻も同じで、中身が違う
        let fixed = with(
            red("A", 90, noon),
            json!({ "version": version.map(|version| version + 1) }),
        );
        till.square
            .put(Orders, fixed)
            .changed_at(noon + seconds(240));
        let paid = till.square.put(Payments, payment("P", "A", 90, noon));
        paid.changed_at(noon + seconds(240));
        till.read(noon + seconds(300));
        till.check(
            "X17 後から読んだほう",
            &[(D, &reds(90, 1))],
            &one_red("A"),
            "",
        );
    }

    // X18: PC を 5 週間閉じる。間の 35 件が 1 回ずつ入る
    let mut till = new();
    till.square.page = Some(10);
    till.read(first + seconds(60));
    for n in 0..36 {
        let at = first + TimeDelta::days(n) + seconds(3600);
        till.put_all(sold(&format!("S{n}"), red_line(100), 100, at));
        if n == 0 {
            till.read(at + seconds(60));
        }
    }
    till.read(first + TimeDelta::days(36));
    let mut sold_days: Vec<_> = (0..36)
        .map(|n| {
            let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap() + TimeDelta::days(n);
            format!("S{n} 赤-1 {} [a]", day.format("%m-%d"))
        })
        .collect();
    sold_days.sort();
    for _ in 0..6 {
        let sums = [
            ("all", reds(3600, 36)),
            ("2026-12-20", reds(100, 1)),
            ("2027-01-05", reds(100, 1)),
        ];
        let sums = sums.each_ref().map(|(day, want)| (*day, want.as_str()));
        till.check("X18", &sums, &sold_days.join(" / "), "");
        assert_eq!(till.shop.stock(), "赤-36");
        till.read_older();
    }

    // X19: 同じ版の読み直しで、商品券と分かる
    let mut till = new();
    till.square
        .put(Orders, order("A", noon, red_line(200), vec![]));
    till.square.put(Payments, payment("P1", "A", 100, noon));
    let gift = payment("P2", "A", 100, noon);
    let unknown = with(gift.clone(), json!({ "source_type": "EXTERNAL" }));
    till.square.put(Payments, unknown);
    till.square
        .put(Payments, gift_card(gift))
        .changed_at(noon + seconds(600));
    for (now, methods) in [(60, "不明+100 / 現金+100"), (1200, "現金+100 / 商品券+100")] {
        till.read(noon + seconds(now));
        let want = format!("計200 / {methods} / 赤 200円 1個 / 部1 200円 1個");
        till.check("X19", &[(D, &want)], &one_red("A"), "");
    }

    // X22: 端数も、整数 1 の単位違いも丸めずに残し、店が答える。読み直しても答えが残る
    let mut till = new();
    let lines = vec![
        meter(line("a", "CLOTH", 100), "1.555"),
        with(line("b", "RED", 200), json!({ "quantity": "1.5" })),
        meter(line("c", "RED", 300), "1"),
        line("d", "CLOTH", 400),
    ];
    till.put_all(sold("A", lines, 1000, noon));
    till.read(soon);
    till.check(
        "X22",
        &[(D, "計1000 / 現金+1000 / 生地 500円 不明2 / 赤 500円 不明2 / 部1 500円 不明2 / 部3 500円 不明2")],
        "",
        "A/a QuantityMismatch 12-22 / A/b QuantityMismatch 12-22 / A/c QuantityMismatch 12-22 / A/d QuantityMismatch 12-22",
    );
    for (line, product, delta) in [
        ("A/a", "生地", -155),
        ("A/b", "赤", -1),
        ("A/c", "赤", -1),
        ("A/d", "生地", -100),
    ] {
        till.shop.answer(line, &[(product, delta)]);
    }
    till.read(noon + seconds(120));
    till.check(
        "X22 答えた後",
        &[(D, "計1000 / 現金+1000 / 生地 500円 255cm / 赤 500円 2個 / 部1 500円 2個 / 部3 500円 255cm")],
        "A 生地-255 12-22 [a,d] / A 赤-2 12-22 [b,c]",
        "",
    );

    // X24: 午前に売り、昼に届く
    let mut till = new();
    till.square.put(Orders, red("A", 100, noon));
    let paid = offline(payment("P", "A", 100, noon), &at(D, 10));
    till.square.put(Payments, paid);
    for _ in 0..2 {
        till.read(soon);
        let want = format!("{} / 仮1件", reds(100, 1));
        till.check(
            "X24",
            &[(D, &want), ("all", &want)],
            "A 赤-1 12-19~12-22 [a]",
            "",
        );
    }

    // X43: 同じ支払いへの、別々の 20 円の返金。数量 1 を個数にしない
    let mut till = new();
    till.put_all(sold("A", red_line(100), 100, noon));
    for (sale, given) in [("B", "R"), ("C", "S")] {
        till.square.put(Orders, amount_back(sale, noon));
        till.square.put(Refunds, refund(given, sale, 20, noon));
    }
    for _ in 0..2 {
        till.read(soon);
        let want = "計60 / 現金+100-40 / ? -40円 / 赤 100円 1個 / 部? -40円 / 部1 100円 1個";
        till.check("X43", &[(D, want)], &one_red("A"), "");
    }

    // X52: 1.5 m のうち 0.5 m だけを、交換で戻す。全行の返品なら 1.5 m が戻る
    let cloth_sold = || sold("A", vec![meter(line("a", "CLOTH", 900), "1.5")], 900, noon);
    let cloth_back = || {
        vec![returns(
            "r",
            "A",
            vec![meter(back("b", "CLOTH", 900, "a"), "1.5")],
        )]
    };
    let sold_cloth = "計900 / 現金+900 / 生地 900円 150cm / 部3 900円 150cm";
    let exchanged = "計-300 / 現金-300 / 生地 -300円 -50cm / 部3 -300円 -50cm";
    let whole = "計-900 / 現金-900 / 生地 -900円 -150cm / 部3 -900円 -150cm";
    let taken = vec![meter(line("s", "CLOTH", 600), "1.0")];
    for (lines, yen, want, effect) in [
        (taken, 300, exchanged, r#"B 生地+50 12-23 [["r","b"],s]"#),
        (vec![], 900, whole, r#"B 生地+150 12-23 [["r","b"]]"#),
    ] {
        let mut till = new();
        till.put_all(cloth_sold());
        till.square
            .put(Orders, order("B", next, lines, cloth_back()));
        till.square.put(Refunds, refund("R", "B", yen, next));
        till.read(next + seconds(60));
        let effects = format!("A 生地-150 12-22 [a] / {effect}");
        till.check(
            "X52",
            &[(D, sold_cloth), ("2026-12-23", want)],
            &effects,
            "",
        );
    }

    // X53: 別の部門の、同じ額の品へ交換する。支払いの行が無い場合と、0 円の行が付く場合
    let swap = |id: &str, yen, back_yen, at| {
        let given = vec![returns("r", "A", vec![back("b", "RED", back_yen, "a")])];
        order(id, at, vec![line("x", "BLUE", yen)], given)
    };
    let before = jst("2026-12-30", 12);
    let sums = [
        (
            "2026-12-30",
            "計500 / 現金+500 / 赤 500円 1個 / 部1 500円 1個",
        ),
        (
            "2026-12-31",
            "計0 / 赤 -500円 -1個 / 青 500円 1個 / 部1 -500円 -1個 / 部2 500円 1個",
        ),
        ("2026-12", "計500 / 現金+500 / 青 500円 1個 / 部2 500円 1個"),
    ];
    let effects = r#"A 赤-1 12-30 [a] / B 赤+1 12-31 [["r","b"]] / B 青-1 12-31 [x]"#;
    for zero_payment in [false, true] {
        let mut till = new();
        till.put_all(sold("A", red_line(500), 500, before));
        till.square.put(Orders, swap("B", 500, 500, dec));
        if zero_payment {
            till.square.put(Payments, payment("P0", "B", 0, dec));
        }
        till.read(dec + seconds(60));
        till.check("X53", &sums, effects, "");
    }

    // X54: 高い品へ。差額の 200 円だけを足す
    let mut till = new();
    till.put_all(sold("A", red_line(500), 500, before));
    till.square.put(Orders, swap("B", 700, 500, dec));
    till.square.put(Payments, payment("P2", "B", 200, dec));
    till.read(dec + seconds(60));
    let more = "計200 / 現金+200 / 赤 -500円 -1個 / 青 700円 1個 / 部1 -500円 -1個 / 部2 700円 1個";
    till.check(
        "X54 高い品へ",
        &[sums[0], ("2026-12-31", more)],
        effects,
        "",
    );
    // 安い品へ。差額は 1/1 に返す。返金だけが先に届いても、失敗しても、二重にも欠けにもならない
    let less = "計0 / 赤 -700円 -1個 / 青 500円 1個 / 部1 -700円 -1個 / 部2 500円 1個 / 差200";
    for (settled, order_is_late) in [(true, false), (true, true), (false, false)] {
        let mut till = new();
        till.put_all(sold("A", red_line(700), 700, before));
        let exchange = till.square.put(Orders, swap("B", 500, 700, dec));
        if order_is_late {
            exchange.changed_at(jan + seconds(3600)); // 番号で読んでも、まだ無い
        }
        let status = if settled { "COMPLETED" } else { "FAILED" };
        let given = with(refund("R", "B", 200, jan), json!({ "status": status }));
        till.square.put(Refunds, given);
        till.read(jan + seconds(60));
        let january = if settled {
            "計-200 / 現金-200 / 差-200"
        } else {
            "計0"
        };
        if order_is_late {
            let sums = [("2026-12-31", "計0"), ("2027-01-01", january)];
            till.check("X54 返金が先", &sums, "A 赤-1 12-30 [a]", "");
        }
        for _ in 0..2 {
            till.read(jan + seconds(7200));
            let first_day = "計700 / 現金+700 / 赤 700円 1個 / 部1 700円 1個";
            let sums = [
                ("2026-12-30", first_day),
                ("2026-12-31", less),
                ("2027-01-01", january),
            ];
            till.check("X54 安い品へ", &sums, effects, "");
        }
    }
}
