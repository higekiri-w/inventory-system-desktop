//! 1 回分の試験（28、SPEC-SQR-D6）。偽の Square と、試験ごとの DB。データは全部合成で、外へ通信しない。
//!
//! 期待は手で書く。

use super::*;
use crate::biz::register_link::{test_support::Pc, LINK_KEY};
use crate::db::register_sales_repo::LAST_READ_KEY;
use crate::db::test_support::{dump, new_product};
use crate::db::{product_repo, system_repo};
use crate::io::register_item::{ItemValues, RegisterItem};
use crate::io::secret_store;
use crate::io::square_api::fake::{cut, error, status, FakeSquare, Reply};
use crate::io::square_sales::fake::{
    back, line, order, payment, refund, returns, utc, with, List, Square, LOCATION, LOCATIONS,
};
use chrono::TimeDelta;
use rusqlite::types::Value as Cell;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, MutexGuard, TryLockError};
use std::time::Duration;

const SEARCH: &str = "/v2/orders/search";
const BY_NUMBER: &str = "/v2/orders/batch-retrieve";
const PAYMENTS: &str = "/v2/payments";
const REFUNDS: &str = "/v2/refunds";

type Instant = DateTime<Utc>;

/// 日本時間の日と時刻
fn jst(at: &str) -> Instant {
    utc(&format!("{at}+09:00"))
}

/// 店の PC 1 台と、偽の Square。赤（RED）は商品 P1 に結んである
pub(crate) struct Till {
    pub pc: Pc,
    pub square: Arc<Mutex<Square>>,
    pub state: LinkState,
    pub fake: FakeSquare,
    /// PC の時計の進み
    ahead: TimeDelta,
}

/// つないだ店舗の記録と、商品 P1
fn furnish(conn: &DbConnection, location: &str) {
    let record = json!({ "location_id": location, "seller": "事業者", "shop": "店" });
    system_repo::upsert_setting(conn, LINK_KEY, &record.to_string()).unwrap();
    product_repo::insert_product(conn, &new_product("P1")).unwrap();
}

/// レジの商品 RED を読む。`mark` が商品の番号なら結ばれる
fn see_red(conn: &mut DbConnection, mark: Option<&str>) {
    let values = ItemValues {
        name: "赤い糸".to_string(),
        price_yen: Some(500),
        tax_rate: Some("10".to_string()),
        jan: None,
        sku: None,
        meter: false,
        shared: false,
    };
    let red = RegisterItem {
        external_id: "RED".to_string(),
        mark: mark.map(str::to_string),
        values: Some(values),
    };
    register_items::read(conn, vec![red], "読んだ", None).unwrap();
}

/// 日の短い書き方。`12-22`
fn short(cell: &Cell) -> String {
    match cell {
        Cell::Text(text) if text.len() == 10 => text[5..].to_string(),
        Cell::Text(text) => text.clone(),
        Cell::Integer(number) => number.to_string(),
        Cell::Null => "?".to_string(),
        other => panic!("{other:?}"),
    }
}

impl Till {
    pub(crate) fn new() -> Self {
        Self::behind(|_, reply| reply)
    }

    /// `gate` は、届いた要求と、返すはずの応答を受けて、返す物を決める
    fn behind(mut gate: impl FnMut(&str, Reply) -> Reply + Send + 'static) -> Self {
        let pc = Pc::new();
        furnish(&pc.db.lock().unwrap(), LOCATION);
        see_red(&mut pc.db.lock().unwrap(), Some("P1"));
        let key = secret_store::parse("synthetic-key-sales").unwrap();
        secret_store::save(&pc.key_name, &key).unwrap();
        let square = Arc::new(Mutex::new(Square::default()));
        let fake = {
            let square = Arc::clone(&square);
            FakeSquare::answering(move |request| {
                let reply = square.lock().unwrap().serve(request);
                gate(request, reply)
            })
        };
        Self {
            state: pc.start(&fake),
            pc,
            square,
            fake,
            ahead: TimeDelta::zero(),
        }
    }

    pub(crate) fn sq(&self) -> MutexGuard<'_, Square> {
        self.square.lock().unwrap()
    }

    fn db(&self) -> MutexGuard<'_, DbConnection> {
        self.pc.db.lock().unwrap()
    }

    /// 赤を 1 個、現金で売る
    pub(crate) fn sell(&self, id: &str, yen: i64, at: Instant) {
        let mut square = self.sq();
        let lines = vec![line("a", "RED", yen)];
        square.put(List::Orders, order(id, at, lines, vec![]));
        let paid = format!("P{id}");
        square.put(List::Payments, payment(&paid, id, yen, at));
    }

    fn try_read(&self, part: Part, at: Instant) -> Result<(), LinkError> {
        self.sq().now = at;
        read_once(&self.pc.db, &self.state, part, &|| {
            self.sq().now + self.ahead
        })
    }

    /// `at` に新しい分を読む
    fn read(&self, at: Instant) {
        self.try_read(Part::New, at).unwrap();
    }

    /// 要求のたびに `hook` を呼び、店の操作を起こすか、代わりの応答を返す
    pub(crate) fn hook(
        &self,
        hook: impl FnMut(&mut Square, &str, &Value) -> Option<Reply> + Send + 'static,
    ) {
        self.sq().hook = Some(Box::new(hook));
    }

    /// `path` の要求が初めて届いた時に、1 度だけ `act` をする
    fn during(&self, path: &'static str, act: impl FnOnce(&mut Square) + Send + 'static) {
        let mut act = Some(act);
        self.hook(move |square, asked, _| {
            if asked == path {
                if let Some(act) = act.take() {
                    act(square);
                }
            }
            None
        });
    }

    /// 前に見てから届いた要求
    pub(crate) fn asked(&self) -> Vec<(&'static str, Value)> {
        std::mem::take(&mut self.sq().asked)
    }

    fn rows(&self, sql: &str, between: &str) -> String {
        let rows = dump(&self.db(), sql).into_iter().map(|row| {
            let cells: Vec<_> = row.iter().map(short).collect();
            cells.join(between)
        });
        rows.collect::<Vec<_>>().join(" / ")
    }

    /// 保存した物の全部: 原記録、日ごとの額、対応する品、印（注文・支払い・返金・古い範囲）、`read_at`、読めない日
    fn saved(&self) -> [String; 6] {
        let end = register_sales::last_read(&self.db()).unwrap();
        let (mark, read_at, days) = end.map_or_else(Default::default, |end| {
            let mark: Value = serde_json::from_str(&end.mark).unwrap();
            let names = ["orders", "payments", "refunds", "older"];
            let at = names.map(|name| mark[name].as_str().map_or("-", |at| &at[5..16]).to_string());
            let days = end.unreadable.iter().map(|days| {
                let day = |day: NaiveDate| day.format("%m-%d").to_string();
                format!(
                    "{}~{}",
                    days.from.map_or("?".to_string(), day),
                    day(days.to)
                )
            });
            let days = days.collect::<Vec<_>>().join(" / ");
            (at.join(" "), end.read_at, days)
        });
        [
            self.rows(
                "SELECT external_id FROM register_documents ORDER BY external_id",
                "",
            ),
            self.rows(
                "SELECT paid_on, SUM(amount_yen) FROM sale_payments GROUP BY 1 ORDER BY 1",
                " ",
            ),
            self.rows(
                "SELECT sale_id, product_code FROM sale_lines ORDER BY 1, line_id",
                ":",
            ),
            mark,
            read_at,
            days,
        ]
    }

    /// DB の今の中身を 1 つの file に写す
    fn copy(&self) -> PathBuf {
        let path = self.pc.dir.path().join("copy.db");
        let to = path.to_str().unwrap();
        self.db().execute("VACUUM INTO ?1", [to]).unwrap();
        path
    }
}

fn swap(db: &Mutex<DbConnection>, path: &Path) {
    *db.lock().unwrap() = crate::db::init_database(path.to_str().unwrap()).unwrap();
}

/// 注文の一覧を頼んだ時の、始まりの時刻
fn searched_from(asked: &[(&'static str, Value)]) -> Vec<String> {
    let updated = |body: &Value| body["query"]["filter"]["date_time_filter"]["updated_at"].clone();
    let asked = asked.iter().filter(|(path, _)| *path == SEARCH);
    let from = asked.map(|(_, body)| updated(body)["start_at"].as_str().unwrap().to_string());
    from.collect()
}

#[test]
fn test_register_sales_sync_req401_fixed_cases() {
    // REQ-401 / SPEC-SQR-D6、SPEC-REG-D1、X11・X13・X18: 何が起きても、次に読めば 1 回分ずつ残る
    type Case = (&'static str, fn());
    let cases: [Case; 14] = [
        ("一度も読んでいない所から読み、2 度読む", first_then_again),
        ("日本時間の 0 時をまたぐ", over_midnight),
        ("2 ページ目が全部切れる", second_page_is_cut),
        ("つながらない・断られる・形が違う", failures),
        ("PC の時計が 10 分進んでいる", clock_is_ahead),
        ("開き直す、3 週間閉じる", reopened),
        ("読めない記録が 1 件在り、直る", unreadable_then_fixed),
        ("古い範囲だけを読む、失敗する", older_range),
        ("読む間に商品を結ぶ", linked_while_reading),
        ("読む間にバックアップを戻す", restored_while_reading),
        ("読む間に別の店舗の DB に替わる", another_shop_db),
        ("2026-12-01 より前の会計", before_the_start),
        ("よその店舗の記録が混ざる", other_shop_is_mixed),
        ("まだつないでいない", not_connected),
    ];
    let mut broken = Vec::new();
    for (name, case) in cases {
        if catch_unwind(case).is_err() {
            broken.push(name);
        }
    }
    assert_eq!(broken, Vec::<&str>::new());
}

fn first_then_again() {
    let till = Till::new();
    till.sell("S", 500, jst("2026-12-21T11:00:00"));
    let returned = jst("2026-12-22T11:00:00");
    let source = vec![returns("r", "S", vec![back("b", "RED", 200, "a")])];
    let mut square = till.sq();
    square.put(List::Orders, order("R", returned, vec![], source));
    square.put(List::Refunds, refund("F", "R", 200, returned));
    drop(square);
    assert_eq!(till.saved(), ["", "", "", "", "", ""]);

    till.read(jst("2026-12-22T12:00:00"));
    let want = |read_at| {
        [
            "F / PS / R / S",
            "12-21 500 / 12-22 -200",
            "R:P1 / S:P1",
            "12-22T02:00 12-21T02:00 12-22T02:00 -",
            read_at,
            "",
        ]
    };
    assert_eq!(till.saved(), want("2026-12-22T12:00:00+09:00"));
    // 初めは、店が Square に替えると決めた月の初めから。次は、前に読み終えた所の 7 日前から
    let asked = till.asked();
    assert_eq!(searched_from(&asked), ["2026-11-30T15:00:00Z"]);
    assert_eq!(asked[2].0, PAYMENTS);
    assert_eq!(asked[2].1["begin_time"], "2026-11-30T15:00:00Z");
    assert_eq!(asked[2].1["location_id"], LOCATION);
    till.read(jst("2026-12-22T12:10:00"));
    assert_eq!(till.saved(), want("2026-12-22T12:10:00+09:00"));
    assert_eq!(searched_from(&till.asked()), ["2026-12-15T02:00:00Z"]);
}

fn over_midnight() {
    let till = Till::new();
    till.sell("A", 500, jst("2026-12-22T23:50:00"));
    till.during(SEARCH, |square| square.now += TimeDelta::minutes(2));
    till.read(jst("2026-12-22T23:59:00"));
    assert!(till.sq().now > jst("2026-12-23T00:01:00"));
    let want = [
        "A / PA",
        "12-22 500",
        "A:P1",
        "12-22T14:50 12-22T14:50 - -",
        "2026-12-22T23:59:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn second_page_is_cut() {
    let till = Till::new();
    till.sell("A", 100, jst("2026-12-22T11:00:00"));
    till.read(jst("2026-12-22T12:00:00"));
    let before = till.saved();
    till.sell("B", 200, jst("2026-12-22T13:00:00"));
    till.sq().page = Some(1);
    till.asked();
    // 初めの 1 回と、送り直しの 3 回の全部
    till.hook(|_, _, asked| asked.get("cursor").map(|_| cut()));
    let failed = till.try_read(Part::New, jst("2026-12-22T14:00:00"));
    assert!(matches!(failed, Err(LinkError::Unreachable)), "{failed:?}");
    let asked = till.asked();
    let second = asked
        .iter()
        .filter(|(_, asked)| asked["cursor"].is_string());
    assert_eq!(second.count(), 4);
    assert_eq!(till.saved(), before);

    till.sq().hook = None;
    till.read(jst("2026-12-22T14:10:00"));
    let want = [
        "A / B / PA / PB",
        "12-22 300",
        "A:P1 / B:P1",
        "12-22T04:00 12-22T04:00 - -",
        "2026-12-22T14:10:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn failures() {
    let shape = || status(200, r#"{"payments":{"ひみつ":98765}}"#);
    // 欄の無い `{}` は 0 件でも、`null` は 0 件と読まない。読むと、返金の抜けた額が出る
    let null = || status(200, r#"{"refunds":null}"#);
    let only_errors = || status(200, r#"{"errors":[{"code":"ひみつ"}]}"#);
    // 次のページの返金が抜ける
    let null_cursor = || status(200, r#"{"refunds":[],"cursor":null}"#);
    // 自店の行か分からない
    let shop_is_number = || {
        let paid = payment("ひみつ", "A", 98765, jst("2026-12-22T13:30:00"));
        let paid = with(paid, json!({ "location_id": 750 }));
        status(200, json!({ "payments": [paid] }).to_string())
    };
    type Answer = fn() -> Reply;
    let cases: [(&str, &str, Answer, bool, usize); 10] = [
        ("つながらない", PAYMENTS, cut, false, 4),
        ("鍵が断られる", PAYMENTS, || error(401, "NO"), true, 1),
        ("権限が無い", REFUNDS, || error(403, "NO"), true, 1),
        (
            "店舗の確かめで断られる",
            LOCATIONS,
            || error(401, "NO"),
            true,
            1,
        ),
        (
            "店舗の確かめで落ちる",
            LOCATIONS,
            || error(503, "NO"),
            false,
            1,
        ),
        ("形が違う", PAYMENTS, shape, false, 1),
        ("形が違う: 一覧が null", REFUNDS, null, false, 1),
        ("形が違う: errors だけ", REFUNDS, only_errors, false, 1),
        ("形が違う: 続きの印が null", REFUNDS, null_cursor, false, 1),
        (
            "形が違う: 店舗の番号が数",
            PAYMENTS,
            shop_is_number,
            false,
            1,
        ),
    ];
    for (name, at, answer, reconnect, times) in cases {
        let till = Till::new();
        till.sell("A", 100, jst("2026-12-22T11:00:00"));
        // 読めないと分かっている日も消えない
        let bad = order("X", jst("2026-12-22T11:00:00"), vec![], vec![]);
        let bad = with(bad, json!({ "state": null }));
        till.sq().put(List::Orders, bad);
        till.read(jst("2026-12-22T12:00:00"));
        let before = till.saved();
        assert_eq!(before[4..], ["2026-12-22T12:00:00+09:00", "12-19~12-22"]);
        till.sell("B", 200, jst("2026-12-22T13:00:00"));
        till.asked();

        till.hook(move |_, path, _| (path == at).then(answer));
        let read = || till.try_read(Part::New, jst("2026-12-22T14:00:00"));
        let (failed, log) = crate::test_tracing::capture(read);
        match failed {
            Err(LinkError::NeedsReconnect) => assert!(reconnect, "{name}"),
            Err(LinkError::Unreachable) => assert!(!reconnect, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
        assert_eq!(till.saved(), before, "{name}");
        let asked = till.asked();
        let stopped = asked.iter().filter(|(path, _)| *path == at);
        assert_eq!(stopped.count(), times, "{name}");
        if name.starts_with("形が違う") {
            assert_eq!(log.lines().count(), 1, "{log}");
            assert!(log.contains("知っている形ではありません"), "{log}");
            assert!(!log.contains("ひみつ") && !log.contains("98765"), "{log}");
        }

        // 同じ所から読む
        till.sq().hook = None;
        till.read(jst("2026-12-22T14:10:00"));
        assert_eq!(
            searched_from(&till.asked()),
            ["2026-12-15T02:00:00Z"],
            "{name}"
        );
        let want = [
            "A / B / PA / PB",
            "12-22 300",
            "A:P1 / B:P1",
            "12-22T04:00 12-22T04:00 - -",
            "2026-12-22T14:10:00+09:00",
            "12-19~12-22",
        ];
        assert_eq!(till.saved(), want, "{name}");
    }
}

fn clock_is_ahead() {
    let mut till = Till::new();
    till.ahead = TimeDelta::minutes(10);
    // 更新時刻の読めない記録。読めない日の終わりは、PC の時計の、日本の日付
    let made = jst("2026-12-31T23:50:00");
    let mut square = till.sq();
    let bad = square.put(List::Orders, order("X", made, vec![], vec![]));
    bad.body["updated_at"] = json!("");
    drop(square);
    till.read(jst("2026-12-31T23:55:00"));
    let first = [
        "",
        "",
        "",
        "- - - -",
        "2027-01-01T00:05:00+09:00",
        "12-28~01-01",
    ];
    assert_eq!(till.saved(), first);

    till.sell("A", 500, jst("2026-12-31T23:58:00"));
    till.hook(|_, _, _| Some(cut()));
    let failed = till.try_read(Part::New, jst("2026-12-31T23:59:00"));
    assert!(matches!(failed, Err(LinkError::Unreachable)), "{failed:?}");
    assert_eq!(till.saved(), first);

    till.sq().hook = None;
    till.read(jst("2027-01-01T00:20:00"));
    let want = [
        "A / PA",
        "12-31 500",
        "A:P1",
        "12-31T14:58 12-31T14:58 - -",
        "2027-01-01T00:30:00+09:00",
        "12-28~01-01",
    ];
    assert_eq!(till.saved(), want);
}

fn reopened() {
    let mut till = Till::new();
    till.sell("A", 100, jst("2026-12-10T11:00:00"));
    till.read(jst("2026-12-10T12:00:00"));
    let before = till.saved();
    // 開き直しても、前に読み終えた所から
    let path = till.pc.dir.path().join("test.db");
    swap(&till.pc.db, &path);
    till.state = till.pc.start(&till.fake);
    assert_eq!(till.saved(), before);
    till.asked();
    till.sell("B", 200, jst("2026-12-10T13:00:00"));
    till.read(jst("2026-12-10T14:00:00"));
    assert_eq!(searched_from(&till.asked()), ["2026-12-03T02:00:00Z"]);
    // 3 週間閉じる。間の会計は 1 回で全部入る
    for (id, day) in [("C", 11), ("D", 20), ("E", 30)] {
        till.sell(id, 1000, jst(&format!("2026-12-{day}T11:00:00")));
    }
    till.read(jst("2026-12-31T12:00:00"));
    let want = [
        "A / B / C / D / E / PA / PB / PC / PD / PE",
        "12-10 300 / 12-11 1000 / 12-20 1000 / 12-30 1000",
        "A:P1 / B:P1 / C:P1 / D:P1 / E:P1",
        "12-30T02:00 12-30T02:00 - -",
        "2026-12-31T12:00:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn unreadable_then_fixed() {
    let till = Till::new();
    let sold = jst("2026-12-22T11:00:00");
    till.sell("A", 100, sold);
    let made = order("X", sold, vec![line("a", "RED", 200)], vec![]);
    let mut square = till.sq();
    square.put(List::Orders, with(made.clone(), json!({ "state": null })));
    square.put(List::Payments, payment("PX", "X", 200, sold));
    drop(square);
    let mark = "12-22T02:00 12-22T02:00 - -";
    for at in ["2026-12-22T12:00:00", "2026-12-24T12:00:00"] {
        till.read(jst(at));
        let read_at = format!("{at}+09:00");
        // 額は支払いから入り、品は決まらない
        let want = [
            "A / PA / PX",
            "12-22 300",
            "A:P1",
            mark,
            &read_at,
            "12-19~12-22",
        ];
        assert_eq!(till.saved(), want);
    }
    let fixed = json!({ "updated_at": "2026-12-24T04:00:00.000Z" });
    till.sq().put(List::Orders, with(made, fixed));
    till.read(jst("2026-12-24T14:00:00"));
    let want = [
        "A / PA / PX / X",
        "12-22 300",
        "A:P1 / X:P1",
        "12-24T04:00 12-22T02:00 - -",
        "2026-12-24T14:00:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn older_range() {
    let till = Till::new();
    // 一度も読んでいなければ、店舗を確かめるだけで終わる
    till.try_read(Part::Older, jst("2026-12-22T10:00:00"))
        .unwrap();
    assert_eq!(till.saved(), ["", "", "", "", "", ""]);
    let asked: Vec<_> = till.asked().into_iter().map(|(path, _)| path).collect();
    assert_eq!(asked, [LOCATIONS]);

    till.sell("B", 200, jst("2026-12-22T11:00:00"));
    till.read(jst("2026-12-22T12:00:00"));
    // 12-10 の会計が、読み終えた後に出る
    till.sell("A", 100, jst("2026-12-10T11:00:00"));
    let new_part = [
        "B / PB",
        "12-22 200",
        "B:P1",
        "12-22T02:00 12-22T02:00 - -",
        "2026-12-22T12:00:00+09:00",
        "",
    ];
    till.hook(|_, path, _| (path == REFUNDS).then(cut));
    let failed = till.try_read(Part::Older, jst("2026-12-22T12:05:00"));
    assert!(matches!(failed, Err(LinkError::Unreachable)), "{failed:?}");
    assert_eq!(till.saved(), new_part, "新しい分は残る");
    till.sq().hook = None;
    till.try_read(Part::Older, jst("2026-12-22T12:10:00"))
        .unwrap();
    let want = [
        "A / B / PA / PB",
        "12-10 100 / 12-22 200",
        "A:P1 / B:P1",
        "12-22T02:00 12-22T02:00 - 12-08T02:00",
        "2026-12-22T12:00:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want, "`read_at` は進まない");
}

fn linked_while_reading() {
    let till = Till::new();
    {
        // 赤が、まだどの商品とも結ばれていない
        let mut conn = till.db();
        conn.execute_batch(
            "DELETE FROM register_items; DELETE FROM app_settings WHERE key = 'register_items_read'",
        )
        .unwrap();
        see_red(&mut conn, None);
        assert!(register_items::links(&conn).unwrap().is_empty());
    }
    till.sell("A", 500, jst("2026-12-22T11:00:00"));
    let db = Arc::clone(&till.pc.db);
    till.during(PAYMENTS, move |_| {
        register_items::link(&mut db.lock().unwrap(), "RED", "P1").unwrap();
    });
    till.read(jst("2026-12-22T12:00:00"));
    assert_eq!(till.saved()[..3], ["A / PA", "12-22 500", "A:P1"]);
}

fn restored_while_reading() {
    let till = Till::new();
    till.sell("A", 100, jst("2026-12-10T11:00:00"));
    till.read(jst("2026-12-10T12:00:00"));
    let backup = till.copy();
    let before = till.saved();
    till.sell("B", 200, jst("2026-12-11T11:00:00"));
    till.read(jst("2026-12-11T12:00:00"));
    till.sell("C", 300, jst("2026-12-29T11:00:00"));
    let db = Arc::clone(&till.pc.db);
    till.during(PAYMENTS, move |_| swap(&db, &backup));
    till.read(jst("2026-12-29T12:00:00"));
    assert_eq!(till.saved(), before, "何も書かない");
    till.read(jst("2026-12-29T12:10:00"));
    let want = [
        "A / B / C / PA / PB / PC",
        "12-10 100 / 12-11 200 / 12-29 300",
        "A:P1 / B:P1 / C:P1",
        "12-29T02:00 12-29T02:00 - -",
        "2026-12-29T12:10:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want, "間の会計が入る");
}

fn another_shop_db() {
    let till = Till::new();
    till.sell("A", 100, jst("2026-12-22T11:00:00"));
    // どちらの DB も、まだ一度も読んでいない。印の比べでは見分けられない
    let path = till.pc.dir.path().join("other.db");
    let other = crate::db::init_database(path.to_str().unwrap()).unwrap();
    furnish(&other, "よそ");
    drop(other);
    let db = Arc::clone(&till.pc.db);
    till.during(PAYMENTS, move |_| swap(&db, &path));
    till.read(jst("2026-12-22T12:00:00"));
    assert_eq!(till.saved(), ["", "", "", "", "", ""]);
}

fn before_the_start() {
    let till = Till::new();
    till.sell("A", 100, jst("2026-11-30T23:59:59"));
    till.sell("B", 200, jst("2026-12-01T00:00:00"));
    // 更新だけが 12 月に入ってからの、前の会計
    let touched = json!({ "updated_at": "2026-12-05T02:00:00.000Z" });
    let old = jst("2026-11-20T11:00:00");
    let mut square = till.sq();
    let made = order("C", old, vec![line("a", "RED", 400)], vec![]);
    square.put(List::Orders, with(made, touched.clone()));
    let paid = with(payment("PC", "C", 400, old), touched);
    square.put(List::Payments, paid);
    drop(square);
    till.read(jst("2026-12-05T12:00:00"));
    let want = [
        "B / PB",
        "12-01 200",
        "B:P1",
        "12-05T02:00 11-30T15:00 - -",
        "2026-12-05T12:00:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn other_shop_is_mixed() {
    let till = Till::new();
    let later = jst("2026-12-22T11:30:00");
    till.sell("A", 100, jst("2026-12-22T11:00:00"));
    let elsewhere = |row| with(row, json!({ "location_id": "よそ" }));
    let mut square = till.sq();
    square.mixed = true;
    let sold = order("X", later, vec![line("a", "RED", 900)], vec![]);
    square.put(List::Orders, elsewhere(sold));
    square.put(List::Payments, elsewhere(payment("PX", "X", 900, later)));
    square.put(List::Refunds, elsewhere(refund("F", "X", 50, later)));
    drop(square);
    till.read(jst("2026-12-22T12:00:00"));
    let want = [
        "A / PA",
        "12-22 100",
        "A:P1",
        "12-22T02:00 12-22T02:00 - -",
        "2026-12-22T12:00:00+09:00",
        "",
    ];
    assert_eq!(till.saved(), want);
}

fn not_connected() {
    let till = Till::new();
    let forget = "DELETE FROM app_settings WHERE key = ?1";
    till.db().execute(forget, [LINK_KEY]).unwrap();
    for part in [Part::New, Part::Older] {
        let refused = till.try_read(part, jst("2026-12-22T12:00:00"));
        assert!(matches!(refused, Err(LinkError::NotConnected)));
    }
    assert!(till.asked().is_empty());
    let saved = system_repo::get_setting(&till.db(), LAST_READ_KEY).unwrap();
    assert_eq!(saved, None);
}

#[test]
fn test_register_sales_sync_req401_one_at_a_time() {
    // REQ-401 / SPEC-SQR-D6 の 1、X17: 重なった要求は、前の回が終わってから自分で読む
    let (stopped, at_orders) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let mut gate = Some((stopped, wait));
    // 初めの回の、注文の一覧の応答だけを止める
    let till = Till::behind(move |request, reply| {
        if !request.starts_with("POST /v2/orders/search") {
            return reply;
        }
        let Some((stopped, wait)) = gate.take() else {
            return reply;
        };
        Box::new(move |stream| {
            stopped.send(()).unwrap();
            // 試験の側が先に落ちても、ここで止まったままにしない
            let _ = wait.recv_timeout(Duration::from_secs(60));
            reply(stream);
        })
    });
    let noon = jst("2026-12-22T12:00:00");
    till.sell("A", 100, jst("2026-12-22T11:00:00"));
    till.sq().now = noon;
    let now = || till.sq().now;
    let read = || read_once(&till.pc.db, &till.state, Part::New, &now);
    let (arrived, held, results) = std::thread::scope(|scope| {
        let first = scope.spawn(read);
        let arrived = at_orders.recv_timeout(Duration::from_secs(20));
        let second = scope.spawn(read);
        let held = matches!(TURN.try_lock(), Err(TryLockError::WouldBlock));
        // 前の回の残りの要求（1.8 秒まで）には出ず、2 つ目の注文の一覧（2.7 秒）には出る
        till.sell("B", 200, noon + TimeDelta::seconds(2));
        // 放してから比べる。止めたまま落とすと、読む thread が終わらない
        drop(go);
        (arrived, held, [first.join(), second.join()])
    });
    assert_eq!(arrived, Ok(()));
    assert!(held, "読む間、順番を持っていない");
    for result in results {
        result.unwrap().unwrap();
    }
    let asked: Vec<_> = till.asked().into_iter().map(|(path, _)| path).collect();
    let one = [LOCATIONS, SEARCH, PAYMENTS, REFUNDS];
    assert_eq!(asked, [one, one].concat());
    assert_eq!(till.saved()[..2], ["A / B / PA / PB", "12-22 300"]);

    // 前の回が panic した後も読める
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        read_once(&till.pc.db, &till.state, Part::New, &|| {
            panic!("合成の panic")
        })
    }));
    assert!(panicked.is_err());
    till.sell("C", 400, jst("2026-12-22T13:00:00"));
    till.read(jst("2026-12-22T14:00:00"));
    assert_eq!(till.saved()[1], "12-22 700");
}

#[test]
fn test_register_sales_sync_req401_releases_db_while_calling() {
    // REQ-401 / SPEC-SQR-D6、ADR SPEC-SQ-D1: どの要求の間も、DB の Mutex を持たない
    let till = Till::new();
    let at = jst("2026-12-22T11:00:00");
    till.sell("A", 100, at);
    // 一覧に無い注文を指すので、番号でも読む
    till.sq().put(List::Payments, payment("Z", "無い", 1, at));
    let (tell, told) = mpsc::channel();
    let db = Arc::clone(&till.pc.db);
    till.hook(move |_, path, asked| {
        let older = asked.to_string().contains("end_");
        let free = db.try_lock().is_ok();
        tell.send((path.to_string(), older, free)).unwrap();
        None
    });
    for part in [Part::New, Part::Older] {
        till.try_read(part, jst("2026-12-22T12:00:00")).unwrap();
    }
    till.sq().hook = None;
    let told: Vec<(String, bool, bool)> = told.try_iter().collect();
    assert!(told.iter().all(|(_, _, free)| *free), "{told:?}");
    let paths: BTreeSet<_> = told.iter().map(|(path, _, _)| path.as_str()).collect();
    let all = [LOCATIONS, SEARCH, PAYMENTS, REFUNDS, BY_NUMBER];
    assert_eq!(paths, BTreeSet::from(all));
    assert!(told.iter().any(|(_, older, _)| *older));
}
