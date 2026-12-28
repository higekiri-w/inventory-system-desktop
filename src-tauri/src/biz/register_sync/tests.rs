//! 1 回分の試験（39、SPEC-RSYNC-D1〜D4）。偽の Square と、試験ごとの DB。データは全部合成で、外へ通信しない。
//!
//! 商品がレジで 2 つになっていないか、店の直しを消していないかは、偽の Square の側で見る。

use super::*;
use crate::biz::instore_code;
use crate::biz::product_service::{update_product, ProductUpdateRequest};
use crate::biz::register_items::{
    choose, differences, forget_base, link, links, retry, set_register_only, Differences, Side,
    Stopped,
};
use crate::biz::register_link::{test_support::Pc, LINK_KEY};
use crate::biz::BizError;
use crate::db::product_repo::{self, NewProduct, ProductTaxRate};
use crate::db::register_items_repo as repo;
use crate::db::system_repo;
use crate::db::test_support::{all_tables, new_product, setup_test_db};
use crate::db::DbError;
use crate::io::register_item::ItemValues;
use crate::io::secret_store;
use crate::io::square_api::fake::{cut, status, FakeSquare, Reply};
use crate::io::square_items::fake::{Fault, Square, LOCATION, LOCATIONS, RETRIEVE, SEARCH, WRITE};
use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, MutexGuard};

const MINUTE: TimeDelta = TimeDelta::minutes(1);
const GARBLED: Fault = Fault::Instead(200, r#"{"catalog_object":{}}"#);
const TIMEOUT: Fault = Fault::Instead(408, r#"{"errors":[{"code":"REQUEST_TIMEOUT"}]}"#);
const CONFLICT: Fault = Fault::Refused(400, "VERSION_MISMATCH");
/// 1 回の `call` の全部の回が、届いたのに返事を失う
const ALL_LOST: [Fault; 4] = [Fault::Lost, Fault::Gone, Fault::Gone, Fault::Gone];
const ALL_GONE: [Fault; 4] = [Fault::Gone; 4];

type Tables = Vec<(String, Vec<Vec<rusqlite::types::Value>>)>;
/// 合成の時計だけを進める予定。商品の送信を選んだ後、出す前に眠る
type Nap = Arc<Mutex<Option<(String, TimeDelta)>>>;

/// 店の PC 1 台と、偽の Square
struct Store {
    pc: Pc,
    square: Arc<Mutex<Square>>,
    fake: FakeSquare,
    state: LinkState,
    opened: bool,
    /// PC の時計の進み
    skew: TimeDelta,
    nap: Nap,
    /// アプリが止まった時の DB
    crashed: Arc<Mutex<Option<PathBuf>>>,
    /// アプリの商品が一度でも持った値と、店が上書きしてよいと答えた値
    known: BTreeMap<String, BTreeSet<(&'static str, String)>>,
    /// レジの番号 → 一度でも結んだ商品
    owners: BTreeMap<String, String>,
    copies: usize,
}

fn answer(square: &Mutex<Square>, request: &str) -> Reply {
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    let path = head.split(' ').nth(1).unwrap();
    let body = serde_json::from_str(body).unwrap_or(Value::Null);
    match square.lock().unwrap().serve(path, &body) {
        Some((code, body)) => status(code, body.to_string()),
        None => cut(),
    }
}

/// DB の今の中身を、1 つの file に写す
fn copy_db(db: &Mutex<DbConnection>, path: &Path) {
    let conn = db.lock().unwrap();
    let path = path.to_str().unwrap();
    conn.execute("VACUUM INTO ?1", [path]).unwrap();
}

/// 比べるための文
fn field(values: &ItemValues, name: &str) -> String {
    let value = match name {
        "name" => json!(values.name),
        "price" => json!(values.price_yen),
        "tax" => json!(values.tax_rate),
        _ => json!(values.jan),
    };
    value.to_string()
}

const FIELDS: [&str; 4] = ["name", "price", "tax", "jan"];

/// 商品を書く要求か
fn writes_item(path: &str, body: &Value) -> bool {
    path == WRITE && body["object"]["type"] == "ITEM"
}

impl Store {
    /// つないだばかりの、空の店
    fn new() -> Self {
        let pc = Pc::new();
        let record = json!({"location_id": LOCATION, "seller": "事業者", "shop": "店"});
        system_repo::upsert_setting(&pc.db.lock().unwrap(), LINK_KEY, &record.to_string()).unwrap();
        let key = secret_store::parse("synthetic-key-sync").unwrap();
        secret_store::save(&pc.key_name, &key).unwrap();
        let square = Arc::new(Mutex::new(Square::new()));
        let fake = {
            let square = Arc::clone(&square);
            FakeSquare::answering(move |request| answer(&square, request))
        };
        Self {
            state: pc.start(&fake),
            pc,
            square,
            fake,
            opened: false,
            skew: TimeDelta::zero(),
            nap: Nap::default(),
            crashed: Arc::default(),
            known: BTreeMap::new(),
            owners: BTreeMap::new(),
            copies: 0,
        }
    }

    /// 100 円・10% の商品を送り終えた店
    fn with(products: &[&str]) -> Self {
        let mut s = Self::new();
        s.minute();
        for p in products {
            s.add(p, p, 100, "10");
        }
        s.minute();
        for p in products {
            assert_eq!(s.sq().made(p).len(), 1, "初めの登録");
        }
        s
    }

    fn sq(&self) -> MutexGuard<'_, Square> {
        self.square.lock().unwrap()
    }

    fn db(&self) -> MutexGuard<'_, DbConnection> {
        self.pc.db.lock().unwrap()
    }

    // ---- 時計

    fn run(&mut self) -> Result<bool, LinkError> {
        let (square, skew) = (Arc::clone(&self.square), self.skew);
        let (nap, db) = (Arc::clone(&self.nap), Arc::clone(&self.pc.db));
        let now = move || {
            let mut square = square.lock().unwrap();
            let mut nap = nap.lock().unwrap();
            // DB を放している間に送信の行が在れば、選んだ後で、まだ出していない
            if let (Some((p, long)), Ok(conn)) = (nap.clone(), db.try_lock()) {
                let sends = repo::list_sends(&conn).unwrap();
                if sends.iter().any(|send| send.product_code == p) {
                    square.now += long;
                    *nap = None;
                }
            }
            square.now + skew
        };
        let go = run_once(&self.pc.db, &self.state, &mut self.opened, &now);
        let crashed = self.crashed.lock().unwrap().take();
        if let Some(path) = crashed {
            // 開き直す。止まった時に DB に在った物だけが残る
            self.swap(&path);
            self.reopen();
        }
        self.look();
        go
    }

    /// 1 分。返すのは、続けてよいか
    fn minute(&mut self) -> bool {
        let start = self.sq().now;
        let go = self.run();
        let mut square = self.sq();
        square.now = square.now.max(start + MINUTE);
        go.unwrap_or(false)
    }

    fn minutes(&mut self, count: usize) {
        for _ in 0..count {
            self.minute();
        }
    }

    fn reopen(&mut self) {
        self.opened = false;
        self.state = self.pc.start(&self.fake);
    }

    // ---- DB の差し替え

    fn copy(&mut self) -> PathBuf {
        self.copies += 1;
        let path = self.pc.dir.path().join(format!("copy{}.db", self.copies));
        copy_db(&self.pc.db, &path);
        path
    }

    fn swap(&self, path: &Path) {
        *self.db() = crate::db::init_database(path.to_str().unwrap()).unwrap();
    }

    /// バックアップを戻す。`forget` は、戻した後の後始末（37 の D8）を呼ぶか
    fn restore(&mut self, old: &Path, forget: bool) {
        self.copies += 1;
        let path = self.pc.dir.path().join(format!("copy{}.db", self.copies));
        std::fs::copy(old, &path).unwrap();
        self.swap(&path);
        if forget {
            let mut conn = self.db();
            let tx = conn.transaction().unwrap();
            forget_base(&tx).unwrap();
            tx.commit().unwrap();
        }
    }

    // ---- 店のアプリの操作

    fn add(&mut self, p: &str, name: &str, price: i64, tax: &str) {
        self.add_as(p, name, price, tax, false);
    }

    fn add_as(&mut self, p: &str, name: &str, price: i64, tax: &str, meter: bool) {
        let product = NewProduct {
            name: name.to_string(),
            jan_code: Some(format!("J{p}")),
            selling_price: price,
            tax_rate: tax.to_string(),
            stock_unit: if meter { "m" } else { "pcs" }.to_string(),
            ..new_product(p)
        };
        product_repo::insert_product(&self.db(), &product).unwrap();
        self.remember(p);
    }

    fn change(&mut self, p: &str, request: ProductUpdateRequest) {
        update_product(&mut self.db(), p, &request).unwrap();
        self.remember(p);
    }

    fn rename(&mut self, p: &str, name: &str) {
        let name = Some(name.to_string());
        self.change(
            p,
            ProductUpdateRequest {
                name,
                ..Default::default()
            },
        );
    }

    fn reprice(&mut self, p: &str, price: i64) {
        let selling_price = Some(price);
        self.change(
            p,
            ProductUpdateRequest {
                selling_price,
                ..Default::default()
            },
        );
    }

    fn set_tax(&mut self, p: &str, tax: ProductTaxRate) {
        let tax_rate = Some(tax);
        self.change(
            p,
            ProductUpdateRequest {
                tax_rate,
                ..Default::default()
            },
        );
    }

    /// 店の商品の値。製品の `values_of` を使わない。在庫は 0 なので、値札は待たない
    fn facts(&self, p: &str) -> Option<ItemValues> {
        let sql = "SELECT name, selling_price, tax_rate, jan_code, stock_unit = 'm'
                   FROM products WHERE product_code = ?1";
        let found = self.db().query_row(sql, [p], |row| {
            let jan: Option<String> = row.get(3)?;
            Ok(ItemValues {
                name: row.get::<_, String>(0)?.trim().to_string(),
                price_yen: row.get(1)?,
                tax_rate: row.get(2)?,
                jan: jan.clone(),
                sku: jan,
                meter: row.get(4)?,
                shared: false,
            })
        });
        found.ok()
    }

    fn remember(&mut self, p: &str) {
        let values = self.facts(p).unwrap();
        let known = self.known.entry(p.to_string()).or_default();
        known.extend(FIELDS.map(|name| (name, field(&values, name))));
    }

    fn products(&self) -> Vec<String> {
        let conn = self.db();
        let sql = "SELECT product_code FROM products ORDER BY rowid";
        let mut statement = conn.prepare(sql).unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn found(&self) -> Differences {
        differences(&mut self.db()).unwrap()
    }

    /// 商品に出る訳の全部。空白で区切る
    fn state(&self, p: &str) -> String {
        let found = self.found();
        let has = |list: &[String]| list.iter().any(|code| code == p);
        let stopped = |what: Stopped| found.stopped.contains(&(p.to_string(), what));
        let candidate = found.open_items.iter().any(|open| has(&open.candidates));
        let states = [
            ("ask", found.to_choose.iter().any(|(code, _)| code == p)),
            ("candidate", candidate),
            ("gone", has(&found.gone)),
            ("refused", stopped(Stopped::Refused)),
            ("unknown", stopped(Stopped::Unknown)),
            ("zero", has(&found.zero_price)),
        ];
        let shown = states.iter().filter(|(_, shown)| *shown);
        shown.map(|(what, _)| *what).collect::<Vec<_>>().join(" ")
    }

    fn unknown(&self) -> Vec<String> {
        let stopped = self.found().stopped.into_iter();
        let unknown = stopped.filter(|(_, what)| *what == Stopped::Unknown);
        unknown.map(|(p, _)| p).collect()
    }

    fn sends(&self) -> usize {
        repo::list_sends(&self.db()).unwrap().len()
    }

    /// 商品に結んである、消えていない色の番号
    fn current(&self, p: &str) -> Option<String> {
        let items = repo::list_items(&self.db(), None).unwrap().into_iter();
        let mut mine = items.filter(|item| !item.gone && item.product_code.as_deref() == Some(p));
        mine.next().map(|item| item.external_id)
    }

    fn choose(&mut self, p: &str, side: Side) {
        let asks = self.found().to_choose.into_iter();
        let Some((_, sides)) = asks.into_iter().find(|(code, _)| code == p) else {
            return;
        };
        let external_id = self.current(p).unwrap();
        if choose(&mut self.db(), p, side, &sides).is_err() {
            return; // レジの税が空で、レジに合わせられない
        }
        self.remember(p);
        let known = self.known.get_mut(p).unwrap();
        known.extend(FIELDS.map(|name| (name, field(&sides.register, name))));
        self.owners.insert(external_id, p.to_string());
    }

    // ---- 確かめ

    /// レジの商品の値
    fn at(&self, p: &str) -> ItemValues {
        let external_id = self.current(p).expect(p);
        self.sq().values(&external_id).expect(p)
    }

    /// レジに 1 つだけ在り、値が同じで、画面に何も出ない
    #[track_caller]
    fn arrived(&self, p: &str) {
        assert_eq!(self.state(p), "", "{p}");
        assert_eq!(Some(self.at(p)), self.facts(p), "{p}");
        assert!(self.sq().made(p).len() <= 1, "{p}");
    }

    /// アプリが書いた物を、偽の Square の側で見る
    fn look(&mut self) {
        let linked = links(&self.db()).unwrap();
        self.owners.extend(linked);
        let mut square = self.sq();
        assert_eq!(square.broken, Vec::<String>::new());
        let written = std::mem::take(&mut square.written);
        drop(square);
        for one in written {
            let price = one.after.price_yen;
            let Some(before) = &one.before else {
                assert!(
                    price.is_some_and(|price| price > 0),
                    "0 円で作った: {one:?}"
                );
                continue;
            };
            let owner = self.owners.get(&one.external_id).or(one.mark.as_ref());
            let known = &self.known[owner.expect("結んでいない商品を直した")];
            for name in FIELDS {
                let (old, new) = (field(before, name), field(&one.after, name));
                if old != new {
                    let mine = known.contains(&(name, old));
                    assert!(mine, "店の直しを、聞かずに上書きした: {name} {one:?}");
                    let grouped = before.shared && ["name", "tax"].contains(&name);
                    assert!(!grouped, "まとまった商品の {name} を替えた: {one:?}");
                }
            }
        }
    }

    /// 全部の商品が、届いているか、画面に出ているか
    fn look_over(&self, stuck: Option<&str>) {
        for p in self.products() {
            let (state, facts) = (self.state(&p), self.facts(&p).unwrap());
            assert!(
                !state.contains("refused") || facts.name.starts_with('!'),
                "直せば済む物を、断られたで止めた: {p}"
            );
            let made = self.sq().made(&p);
            assert!(
                !state.contains("unknown") || made.is_empty(),
                "在るのに分からない: {p}"
            );
            if stuck == Some(&p) {
                continue;
            }
            let Some(external_id) = self.current(&p) else {
                assert_ne!(state, "", "黙って落ちた: {p} {facts:?}");
                continue;
            };
            let Some(sold) = self.sq().values(&external_id) else {
                panic!("消えた品を、送れているとした: {p}");
            };
            for name in FIELDS {
                let grouped = sold.shared && ["name", "tax"].contains(&name);
                let same = field(&sold, name) == field(&facts, name);
                assert!(
                    same || grouped || !state.is_empty(),
                    "違うのに出ない: {p} の {name}。レジ {sold:?}、店 {facts:?}"
                );
            }
        }
    }

    // ---- 失敗を起こす

    /// 商品を書く要求か、`path` の要求が、続けてこの失敗になる
    fn fail(&self, path: &'static str, faults: &[Fault]) {
        let mut faults: VecDeque<Fault> = faults.iter().copied().collect();
        self.sq().hook = Some(Box::new(move |_, asked, body| {
            let hit = asked == path && (path != WRITE || writes_item(asked, body));
            hit.then(|| faults.pop_front()).flatten()
        }));
    }

    /// `path` の、`nth` 番目（0 から）の要求の直前に、店が何かをする
    fn before(
        &self,
        path: &'static str,
        nth: usize,
        act: impl FnOnce(&mut Square) + Send + 'static,
    ) {
        let (mut act, mut count) = (Some(act), 0);
        self.sq().hook = Some(Box::new(move |square, asked, _| {
            if asked == path {
                count += 1;
                if let Some(act) = act.take_if(|_| count == nth + 1) {
                    act(square);
                }
            }
            None
        }));
    }

    /// 商品を書き始めてから、全部の要求がこの失敗になる
    fn down_from_write(&self, fault: Fault) {
        let mut down = false;
        self.sq().hook = Some(Box::new(move |_, path, body| {
            down |= writes_item(path, body);
            down.then_some(fault)
        }));
    }

    fn mend(&self) {
        self.sq().hook = None;
    }

    /// 読む 2 回の後の、`nth` 番目の要求で、アプリが止まる。`reached` は、その要求が届くか
    fn crash(&self, nth: usize, reached: bool) {
        let (db, at) = (Arc::clone(&self.pc.db), Arc::clone(&self.crashed));
        let path = self.pc.dir.path().join(format!("crash{nth}{reached}.db"));
        let (mut count, mut died) = (0, false);
        self.sq().hook = Some(Box::new(move |_, asked, _| {
            count += usize::from([RETRIEVE, WRITE].contains(&asked));
            if died {
                return Some(Fault::Gone);
            }
            (count == nth).then(|| {
                died = true;
                copy_db(&db, &path);
                *at.lock().unwrap() = Some(path.clone());
                if reached {
                    Fault::Lost
                } else {
                    Fault::Gone
                }
            })
        }));
    }

    fn asked(&self, path: &str) -> usize {
        let square = self.sq();
        square.received.iter().filter(|(at, _)| at == path).count()
    }

    fn wrote_items(&self) -> usize {
        let square = self.sq();
        let items = square.received.iter();
        items.filter(|(path, body)| writes_item(path, body)).count()
    }
}

#[test]
fn test_register_sync_req402_fixed_cases() {
    // REQ-402 / SPEC-RSYNC-D1〜D4: 失敗と店の操作が重なっても、1 つずつ届くか、違いとして出る
    type Case = (&'static str, fn());
    let cases: [Case; 24] = [
        ("初めの登録と、要る税だけ", first_sends),
        ("作れたのに返事だけが無い", lost_replies),
        (
            "応答を読めないか 408 の間に、名前を直す",
            unreadable_then_edited,
        ),
        ("書く前と後で止まり、開き直す", crashes),
        ("送る前か、読んだ後に、店が直すか消す", shop_is_first),
        ("30 分つながらない", offline),
        ("書く要求だけが 30 分断られる", writes_refused),
        ("鍵が途中で断られる", key_refused),
        ("403 が続く", forbidden),
        ("税が消える、率が変わって戻る", taxes_change),
        ("使わない税が付いた商品が断られる", unusable_tax),
        ("読む間にバックアップを戻す", restored_while_reading),
        ("続けて送る間にバックアップを戻す", restored_while_sending),
        ("1 商品だけが失敗し続ける", one_product_fails),
        ("先に返事を待つ直しが在る", older_wait_goes_first),
        ("変わった商品が 0 件の間に足す", nothing_changed),
        ("選んでから出すまでに PC が眠る", sleeps_before_sending),
        ("読取りに 60 秒より長くかかる", slow_reading),
        ("遅れて検索に出た直しと削除", seen_late),
        ("全部を読む間に前のページが直される", edited_while_paging),
        ("形の変わった商品が在る", odd_items),
        ("店舗ごとの額と、ほかの色", override_and_other_colors),
        ("桁の足りない m", coarse_meter),
        ("7 分を過ぎてから見つかる", found_after_unknown),
    ];
    let mut broken = Vec::new();
    for (name, case) in cases {
        if catch_unwind(case).is_err() {
            broken.push(name);
        }
    }
    assert!(broken.is_empty(), "期待と違う場面: {broken:?}");
}

fn first_sends() {
    let mut s = Store::new();
    s.add_as("m", "布", 100, "10", true);
    s.add("a", " 赤\u{3000}", 100, "8");
    s.add("b", "青", 100, "0");
    assert!(s.minute());
    for p in ["m", "a", "b"] {
        s.arrived(p);
    }
    s.rename("a", "紅");
    s.reprice("b", 120);
    s.set_tax("b", ProductTaxRate::Rate8);
    s.minute();
    s.arrived("a");
    s.arrived("b");
    let square = s.sq();
    assert_eq!(
        (square.count("TAX"), square.count("MEASUREMENT_UNIT")),
        (2, 1)
    );
    drop(square);
    // つながらない間は、何も変えずに終わる
    let closed = FakeSquare::start(Vec::new());
    s.state = s.pc.start(&closed);
    s.rename("a", "赤");
    assert!(matches!(s.run(), Err(LinkError::Unreachable)));
    assert_eq!(s.sends(), 0);
    s.reopen();
    s.minute();
    s.arrived("a");
}

fn lost_replies() {
    for faults in [vec![Fault::Lost], ALL_LOST.to_vec(), ALL_GONE.to_vec()] {
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        s.fail(WRITE, &faults);
        assert_eq!(s.minute(), faults.len() == 1, "返事が無ければ、続けない");
        s.minutes(3);
        s.arrived("q");
        s.rename("p", "p2");
        s.fail(WRITE, &faults);
        s.minutes(4);
        s.arrived("p");
    }
}

fn unreadable_then_edited() {
    for fault in [GARBLED, TIMEOUT] {
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        s.fail(WRITE, &[fault]);
        s.sq().lag = TimeDelta::seconds(200);
        s.minute();
        assert_eq!((s.sends(), s.found().waiting), (1, 1));
        s.sq().lag = TimeDelta::zero();
        s.rename("q", "直した");
        s.minutes(12);
        s.arrived("q");
        assert_eq!(s.sq().made("q").len(), 1);
    }
}

fn crashes() {
    for reached in [false, true] {
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        s.crash(1, reached);
        s.minute();
        assert!(!s.opened, "止まった");
        s.mend();
        assert_eq!(s.sends(), 1, "送る前の行が残る");
        s.minutes(4);
        s.arrived("q");
        // 番号で読む 2 回と、書く 1 回
        for nth in 1..=3 {
            let mut s = Store::with(&["p"]);
            s.rename("p", "p2");
            s.crash(nth, reached);
            s.minute();
            assert!(!s.opened, "止まった");
            s.mend();
            s.minutes(4);
            s.arrived("p");
        }
    }
}

fn shop_is_first() {
    // 番号で読む前と、読んだ後
    for path in [RETRIEVE, WRITE] {
        let mut s = Store::with(&["p"]);
        let external_id = s.current("p").unwrap();
        s.reprice("p", 120);
        s.before(path, 0, move |square| square.set_price(&external_id, 90));
        s.minute();
        if path == WRITE {
            // 版の競合は、断られたでなく、返事を待つ。その場で読み直さない
            assert_eq!((s.state("p").as_str(), s.found().waiting), ("", 1));
            assert_eq!(s.asked(RETRIEVE), 2);
        }
        s.minute();
        assert_eq!(
            (s.at("p").price_yen, s.state("p").as_str()),
            (Some(90), "ask"),
            "{path}"
        );
        s.choose("p", Side::App);
        s.minute();
        s.arrived("p");

        let mut s = Store::with(&["p"]);
        let external_id = s.current("p").unwrap();
        s.reprice("p", 120);
        s.before(path, 0, move |square| square.delete(&external_id));
        s.minutes(2);
        assert_eq!(
            (s.sq().live().len(), s.state("p").as_str()),
            (0, "gone"),
            "{path}"
        );
    }
    // 改名だけを書く直前に、店が売価もアプリと同じにし、次を選ぶ前に回が終わる。店が戻した額を、聞かずに書き戻さない
    let mut s = Store::with(&["p"]);
    let external_id = s.current("p").unwrap();
    s.sq().set_price(&external_id, 110);
    s.reprice("p", 120);
    s.rename("p", "p2");
    let color = external_id.clone();
    s.before(WRITE, 0, move |square| {
        square.set_price(&color, 120);
        square.now += MINUTE;
    });
    s.minute();
    s.arrived("p");
    s.sq().set_price(&external_id, 100);
    s.minutes(2);
    assert_eq!(
        (s.at("p").price_yen, s.state("p").as_str()),
        (Some(100), "ask")
    );
}

fn offline() {
    let mut s = Store::with(&["p"]);
    for n in 0..8 {
        s.add(&format!("q{n}"), &format!("q{n}"), 100, "10");
    }
    s.down_from_write(Fault::Gone);
    let before = (s.asked(LOCATIONS), s.wrote_items());
    s.minutes(30);
    let after = (s.asked(LOCATIONS), s.wrote_items());
    // 初めの 1 回だけが商品を 4 回送り、後は、店舗の確かめで終わる
    assert_eq!((after.0 - before.0, after.1 - before.1), (30, 4));
    s.mend();
    s.minutes(2);
    assert_eq!(
        s.unknown(),
        ["q7"],
        "在るか分からないのは、返事を待った 1 商品だけ"
    );
    retry(&mut s.db(), "q7").unwrap();
    s.minute();
    for n in 0..8 {
        s.arrived(&format!("q{n}"));
    }
}

fn writes_refused() {
    let mut s = Store::with(&["p"]);
    let products: Vec<String> = (0..60).map(|n| format!("q{n}")).collect();
    for p in &products {
        s.add(p, p, 100, "10");
    }
    s.sq().hook = Some(Box::new(|_, path, _| {
        (path == WRITE).then_some(Fault::Refused(500, "INTERNAL_SERVER_ERROR"))
    }));
    s.minutes(30);
    s.mend();
    s.minutes(3);
    let unknown = s.unknown();
    println!(
        "書く要求だけが 30 分断られた後の「分からない」: {} 商品",
        unknown.len()
    );
    assert!((1..=30).contains(&unknown.len()), "{unknown:?}");
    for p in products.iter().filter(|p| !unknown.contains(p)) {
        s.arrived(p);
    }
    for p in &unknown {
        assert_eq!(s.sq().made(p).len(), 0);
        retry(&mut s.db(), p).unwrap();
    }
    s.minutes(2);
    products.iter().for_each(|p| s.arrived(p));
}

fn key_refused() {
    let mut s = Store::with(&["p"]);
    s.add("q", "q", 100, "10");
    s.add("r", "r", 100, "10");
    s.rename("p", "p2");
    s.down_from_write(Fault::Refused(401, "UNAUTHORIZED"));
    s.minutes(5);
    assert_eq!(s.sends(), 0, "届いていないので、行は残らない");
    s.mend();
    s.minutes(2);
    ["p", "q", "r"].iter().for_each(|p| s.arrived(p));
}

fn forbidden() {
    let mut s = Store::with(&["p"]);
    let products: Vec<String> = (0..5).map(|n| format!("q{n}")).collect();
    for p in &products {
        s.add(p, p, 100, "10");
    }
    s.down_from_write(Fault::Refused(403, "FORBIDDEN"));
    s.minutes(3);
    assert!(s.found().stopped.is_empty(), "商品 1 つずつの問題にしない");
    assert_eq!(s.found().waiting, 1);
    s.mend();
    s.minutes(3);
    products.iter().for_each(|p| s.arrived(p));
}

fn taxes_change() {
    // 送る直前に、店が税を消す。次の回に作り直す
    let mut s = Store::with(&["p"]);
    s.add("q", "q", 100, "10");
    let tax = s.sq().tax("10");
    s.before(WRITE, 0, move |square| square.delete_tax(&tax));
    s.minute();
    assert_eq!((s.sends(), s.state("q").as_str()), (0, ""));
    s.minutes(2);
    s.arrived("q");
    assert_eq!(s.state("p"), "ask", "前の商品の税が消えたことも出る");
    s.choose("p", Side::App);
    s.minute();
    s.arrived("p");
    // 率を直しても、商品の更新時刻は動かない。戻せば、違いも消える
    let mut s = Store::with(&["p"]);
    s.minutes(3);
    let tax = s.sq().tax("10");
    for (rate, state) in [("5", "ask"), ("10.0", ""), ("8", "ask"), ("10", "")] {
        s.sq()
            .edit(&tax, |tax| tax["tax_data"]["percentage"] = json!(rate));
        s.minutes(2);
        assert_eq!(s.state("p"), state, "{rate}%");
    }
    // 読んだ後の同じ 1 分に、店が税を消し、アプリが非課税にすると、気づかずに書く（39 の受け入れる穴）
    let mut s = Store::with(&["p"]);
    s.set_tax("p", ProductTaxRate::Rate0);
    let tax = s.sq().tax("10");
    s.before(WRITE, 0, move |square| square.delete_tax(&tax));
    let known = s.known.get_mut("p").unwrap();
    known.insert(("tax", "null".to_string()));
    s.minute();
    s.arrived("p");
}

fn unusable_tax() {
    let mut s = Store::new();
    let external_id = s.sq().hand("p", 100, "10", Some("Jp"), Some("Jp"));
    let square = s.sq();
    let mut outside = square.object(&square.tax_ids(&external_id)[0]);
    drop(square);
    outside["tax_data"]["inclusion_type"] = json!("ADDITIVE");
    let id = outside["id"].as_str().unwrap().to_string();
    s.sq().edit(&id, |tax| *tax = outside);
    s.add("p", "p", 100, "10");
    s.minute();
    assert_eq!(s.current("p"), Some(external_id));
    s.rename("p", "!だめ");
    s.add("q", "q", 100, "10");
    s.minutes(3);
    s.arrived("q");
    assert_eq!(
        s.state("p"),
        "ask refused",
        "税が在るので、その商品が断られた"
    );
}

fn restored_while_reading() {
    let cases = [(true, true), (true, false), (false, true), (false, false)];
    for (forget, opened) in cases {
        let mut s = Store::with(&["p"]);
        let old = s.copy();
        s.add("q", "q", 100, "10");
        s.minutes(3);
        let external_id = s.current("p").unwrap();
        s.sq().set_price(&external_id, 90);
        s.minute();
        s.sq().now += TimeDelta::minutes(15);
        s.sq().hand("別", 1, "10", None, None);
        s.minute();
        // 商品を読む要求の間に戻す。読んだ物も、進んだ印も、戻した DB に入れない
        let restored = s.pc.dir.path().join("restored.db");
        std::fs::copy(&old, &restored).unwrap();
        let conn = crate::db::init_database(restored.to_str().unwrap()).unwrap();
        let mut conn = Some(conn);
        if forget {
            let conn = conn.as_mut().unwrap();
            let tx = conn.transaction().unwrap();
            forget_base(&tx).unwrap();
            tx.commit().unwrap();
        }
        let db = Arc::clone(&s.pc.db);
        s.before(SEARCH, 1, move |_| {
            *db.lock().unwrap() = conn.take().unwrap()
        });
        let before = all_tables(&crate::db::init_database(restored.to_str().unwrap()).unwrap());
        if !opened {
            s.reopen();
        }
        assert!(!s.minute(), "保存していない回は、続けない");
        assert_eq!(s.opened, opened, "保存していない回を、読み終えたとしない");
        assert_eq!(all_tables(&s.db()), before);
        s.mend();
        s.minutes(2);
        assert_eq!(
            (s.at("p").price_yen, s.state("p").as_str()),
            (Some(90), "ask")
        );
        // 戻す前に登録した商品は、アプリに無い。入れ直せば、印で結ぶ
        s.add("q", "q", 100, "10");
        s.minutes(2);
        s.arrived("q");
        assert_eq!(s.sq().made("q").len(), 1);
    }
}

fn restored_while_sending() {
    for forget in [true, false] {
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        let old = s.copy();
        s.add("r", "r", 100, "10");
        s.add("t", "t", 100, "10");
        let conn = crate::db::init_database(old.to_str().unwrap()).unwrap();
        let mut conn = Some(conn);
        if forget {
            let conn = conn.as_mut().unwrap();
            let tx = conn.transaction().unwrap();
            forget_base(&tx).unwrap();
            tx.commit().unwrap();
        }
        // t と r を送り、q を送っている間に戻す
        let db = Arc::clone(&s.pc.db);
        s.before(WRITE, 2, move |_| {
            *db.lock().unwrap() = conn.take().unwrap()
        });
        assert!(!s.minute(), "もう無い行への答えの後は、続けない");
        s.mend();
        s.minutes(3);
        s.arrived("q");
        assert_eq!(s.sq().live().len(), 4);
    }
}

/// `about` のどれかに触れる要求だけが、この失敗になる
fn stick(s: &Store, about: Vec<String>, read: Option<Fault>, write: Option<Fault>) {
    s.sq().hook = Some(Box::new(move |_, path, body| {
        let text = body.to_string();
        let mine = about.iter().any(|id| text.contains(&format!("\"{id}\"")));
        match path {
            RETRIEVE if mine => read,
            WRITE if mine => write,
            _ => None,
        }
    }));
}

/// 1 商品だけの失敗の形。読む要求と、書く要求
const STUCK: [(Option<Fault>, Option<Fault>); 8] = [
    (Some(Fault::Refused(500, "DOWN")), None),
    (Some(Fault::Refused(409, "CONFLICT")), None),
    (None, Some(Fault::Refused(500, "DOWN"))),
    (None, Some(Fault::Refused(403, "FORBIDDEN"))),
    (None, Some(CONFLICT)),
    (Some(Fault::Gone), Some(Fault::Gone)),
    (None, Some(Fault::Lost)),
    (None, Some(Fault::Refused(400, "INVALID_VALUE"))),
];

fn one_product_fails() {
    for (read, write) in STUCK {
        let mut s = Store::with(&["p", "a"]);
        let external_id = s.current("p").unwrap();
        let about = ["bad".to_string(), external_id.clone()];
        stick(&s, about.to_vec(), read, write);
        s.rename("p", "p2");
        s.rename("a", "a2");
        s.add("bad", "bad", 100, "10");
        for n in 0..3 {
            s.add(&format!("q{n}"), &format!("q{n}"), 100, "10");
        }
        s.minutes(6);
        for p in ["a", "q0", "q1", "q2"] {
            s.arrived(p);
        }
        let waiting = repo::list_sends(&s.db()).unwrap();
        for p in ["p", "bad"] {
            let waits = waiting.iter().any(|send| send.product_code == p);
            let shown = waits || !s.state(p).is_empty();
            let same = s.current(p).is_some() && Some(s.at(p)) == s.facts(p);
            assert!(shown || same, "{read:?} {write:?}: {p} がどこにも出ない");
        }
        // 読み書きを、同じ回の中で繰り返さない
        let sent = s.asked(RETRIEVE);
        s.minutes(3);
        assert!(s.asked(RETRIEVE) - sent <= 3 * 4 * 4, "{read:?} {write:?}");
    }
}

fn older_wait_goes_first() {
    for (read, write) in STUCK {
        let mut s = Store::with(&["q", "x"]);
        let (q, x) = (s.current("q").unwrap(), s.current("x").unwrap());
        s.rename("q", "q2");
        stick(&s, vec![q], Some(Fault::Refused(409, "CONFLICT")), None);
        s.minutes(2);
        assert_eq!(s.found().waiting, 1);
        // q は回復し、今度は x だけが失敗し続ける
        stick(&s, vec![x], read, write);
        s.rename("x", "x2");
        s.minutes(4);
        s.arrived("q");
    }
}

fn nothing_changed() {
    let mut s = Store::new();
    s.minute();
    assert!(s.opened, "空の店でも、読み終える");
    s.add("p", "p", 100, "10");
    s.minutes(9);
    s.arrived("p");
    s.add("q", "q", 100, "10");
    s.minute();
    s.arrived("q");
}

fn sleeps_before_sending() {
    for minutes in [15, 600] {
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        let before = s.wrote_items();
        *s.nap.lock().unwrap() = Some(("q".to_string(), TimeDelta::minutes(minutes)));
        s.minute();
        assert_eq!(*s.nap.lock().unwrap(), None, "眠った");
        assert_eq!(s.wrote_items(), before, "起きた後は、出さない");
        assert_eq!(s.sends(), 0, "1 度も出していないので、行は残らない");
        s.minute();
        assert_eq!(s.wrote_items(), before + 1);
        s.arrived("q");

        // 返事を失った後の、同じキーの送信。検索にもまだ出ない
        let mut s = Store::with(&["p"]);
        s.add("q", "q", 100, "10");
        s.sq().lag = TimeDelta::minutes(minutes + 30);
        s.fail(WRITE, &ALL_LOST);
        s.minute();
        s.mend();
        s.sq().lag = TimeDelta::zero();
        let before = s.wrote_items();
        *s.nap.lock().unwrap() = Some(("q".to_string(), TimeDelta::minutes(minutes)));
        s.minute();
        assert_eq!(
            (s.wrote_items(), s.sends()),
            (before, 1),
            "出さずに、行を残す"
        );
        s.minute();
        assert_eq!(s.state("q"), "unknown");
        s.sq().now += TimeDelta::minutes(40);
        s.reopen();
        s.minute();
        s.arrived("q");
        assert_eq!(s.sq().made("q").len(), 1);
    }
}

fn slow_reading() {
    let mut s = Store::with(&["p"]);
    s.add("q", "q", 100, "10");
    s.sq().hook = Some(Box::new(|square, path, _| {
        if path == SEARCH {
            square.now += TimeDelta::seconds(32);
        }
        None
    }));
    s.minute();
    s.arrived("q");
    // 送り始めてから 60 秒で、読み直す
    let mut s = Store::with(&["p"]);
    for n in 0..5 {
        s.add(&format!("q{n}"), "q", 100, "10");
    }
    s.sq().hook = Some(Box::new(|square, path, _| {
        if path == WRITE {
            square.now += TimeDelta::seconds(25);
        }
        None
    }));
    assert!(s.minute(), "区切っただけなので、続けてよい");
    assert_eq!(s.sq().live().len(), 1 + 3);
}

fn seen_late() {
    for gone in [false, true] {
        let mut s = Store::with(&["p", "a"]);
        s.minutes(3);
        let external_id = s.current("p").unwrap();
        {
            let mut square = s.sq();
            square.lag = TimeDelta::minutes(3);
            if gone {
                square.delete(&external_id);
            } else {
                square.set_price(&external_id, 110);
            }
            square.lag = TimeDelta::zero();
            square.now += MINUTE;
            square.hand("別", 1, "10", None, None);
        }
        s.minutes(6);
        assert_eq!(s.state("p"), "", "その日は出ない（受け入れる穴）");
        s.reopen();
        s.minute();
        assert_eq!(s.state("p"), if gone { "gone" } else { "ask" });
    }
    // 重ねて読む 60 秒の中なら、その日に出る
    let mut s = Store::with(&["p"]);
    s.minutes(3);
    let external_id = s.current("p").unwrap();
    {
        let mut square = s.sq();
        square.lag = TimeDelta::seconds(50);
        square.set_price(&external_id, 110);
        square.lag = TimeDelta::zero();
        square.hand("別", 1, "10", None, None);
    }
    s.minutes(3);
    assert_eq!(s.state("p"), "ask");
}

fn edited_while_paging() {
    let mut s = Store::new();
    let first = s.sq().hand("n0", 100, "10", Some("Jp"), Some("Jp"));
    for n in 1..9 {
        s.sq().hand(&format!("n{n}"), 100, "10", None, None);
    }
    s.sq().page = 3;
    s.add("p", "n0", 100, "10");
    // 税の 1 ページ、色の 3 ページ、商品の 1 ページ目を読んだ後に、読み終えた商品を直す
    s.before(SEARCH, 5, move |square| {
        square.now += TimeDelta::minutes(6);
        square.set_name(&first, "直した");
        square.now += TimeDelta::minutes(6);
        square.hand("別", 1, "10", None, None);
    });
    s.minute();
    assert_eq!(s.state("p"), "", "この回では、直す前の名前を読んだ");
    s.minute();
    assert_eq!(
        (s.state("p").as_str(), s.at("p").name.as_str()),
        ("ask", "直した")
    );
}

fn odd_items() {
    let mut s = Store::new();
    let mut square = s.sq();
    let dollar = square.hand("ドル", 5, "10", Some("Jq"), None);
    square.edit(&dollar, |own| own["price_money"]["currency"] = json!("USD"));
    let free = square.hand("時価", 5, "10", None, None);
    square.edit(&free, |own| {
        own["pricing_type"] = json!("VARIABLE_PRICING");
        own.as_object_mut().unwrap().remove("price_money");
    });
    let weighed = square.hand("量り", 5, "10", None, None);
    square.edit(&weighed, |own| {
        own["measurement_unit_id"] = json!("知らない単位")
    });
    drop(square);
    s.add("p", "p", 100, "10");
    s.add("q", "q", 100, "10");
    s.minutes(3);
    s.arrived("p");
    assert_eq!(
        (s.sq().made("q").len(), s.state("q").as_str()),
        (0, "candidate")
    );
    link(&mut s.db(), &dollar, "q").unwrap();
    s.minute();
    assert_eq!(s.state("q"), "ask", "名前と額は、店が選ぶ");
    s.choose("q", Side::App);
    s.minute();
    s.arrived("q");
}

fn override_and_other_colors() {
    // 会計に使われる、この店舗の額を直す
    let mut s = Store::new();
    let external_id = s.sq().hand("p", 100, "10", Some("Jp"), Some("Jp"));
    s.sq().edit(&external_id, |own| {
        own["location_overrides"] = json!([{"location_id": LOCATION,
            "price_money": {"amount": 150, "currency": "JPY"}}]);
    });
    s.add("p", "p", 150, "10");
    s.minute();
    s.reprice("p", 160);
    s.minute();
    s.arrived("p");
    let own = s.sq().object(&external_id)["item_variation_data"].clone();
    assert_eq!(own["price_money"]["amount"], 100, "全体の額は変えない");
    // まとまった商品の売価は、自分の色だけ。名前と税は送らない
    let mut s = Store::with(&["p"]);
    let external_id = s.current("p").unwrap();
    let blue = s.sq().add_color(&external_id, "青");
    s.rename("p", "p2");
    s.reprice("p", 130);
    s.minutes(2);
    assert_eq!(s.at("p").price_yen, Some(130));
    let blue = s.sq().values(&blue).unwrap();
    assert_eq!((blue.name.as_str(), blue.price_yen), ("p 青", Some(100)));
    // 選んだ後、番号で読む前にまとめられたら、名前を書かない
    let mut s = Store::with(&["p"]);
    let external_id = s.current("p").unwrap();
    s.rename("p", "p2");
    s.before(RETRIEVE, 0, move |square| {
        square.add_color(&external_id, "青");
    });
    s.minutes(2);
    assert_eq!(s.at("p").name, "p 定価");
}

fn coarse_meter() {
    let mut s = Store::new();
    s.sq().add_unit(1);
    s.add_as("m", "布", 100, "10", true);
    s.add("p", "p", 100, "10");
    s.minutes(3);
    assert_eq!(
        (s.state("m").as_str(), s.sq().made("m").len()),
        ("refused", 0)
    );
    s.arrived("p");
}

fn found_after_unknown() {
    let mut s = Store::with(&["p"]);
    s.add("q", "q", 100, "10");
    s.sq().lag = TimeDelta::minutes(20);
    s.fail(WRITE, &ALL_LOST);
    s.minute();
    s.sq().lag = TimeDelta::zero();
    // 読取りもできないうちに、送り直してよい 7 分を過ぎる
    s.sq().hook = Some(Box::new(|_, _, _| Some(Fault::Gone)));
    s.minutes(9);
    s.mend();
    s.minute();
    assert_eq!(s.state("q"), "unknown");
    s.reprice("q", 120);
    s.minutes(2);
    assert_eq!(
        (s.state("q").as_str(), s.sq().made("q").len()),
        ("unknown", 1)
    );
    s.sq().now += TimeDelta::minutes(20);
    s.reopen();
    s.minutes(2);
    // 印で結ぶ。送った値を「一致した値」とみなさないので、違う売価は店が選ぶ
    assert_eq!((s.state("q").as_str(), s.sq().made("q").len()), ("ask", 1));
}

/// 今の DB の写しの、店舗だけを替えた DB に差し替える。その時の中身を `kept` に残す
fn change_shop(db: &Mutex<DbConnection>, path: &Path, kept: &Mutex<Option<Tables>>) {
    let other = json!({"location_id": "L2", "seller": "別の事業者", "shop": "別の店"});
    copy_db(db, path);
    let conn = crate::db::init_database(path.to_str().unwrap()).unwrap();
    system_repo::upsert_setting(&conn, LINK_KEY, &other.to_string()).unwrap();
    *kept.lock().unwrap() = Some(all_tables(&conn));
    *db.lock().unwrap() = conn;
}

#[test]
fn test_register_sync_req402_stops_when_shop_changed() {
    // REQ-402 / SPEC-RSYNC-D1、45 SPEC-LINK-D3: DB を持つ 4 か所のどれでも、店舗が違えば、書かずに終わる
    // 前の印を読む・読んだ物を保存する・次を選ぶ・結果を受ける、の直前に替わる。
    let store = || {
        let mut s = Store::with(&["p"]);
        for p in ["q", "r", "t"] {
            s.add(p, p, 100, "10");
        }
        s.sq().hand("別", 1, "10", None, None);
        s
    };
    let places = [
        ("前の印", Some((LOCATIONS, 0)), (0, 0)),
        ("保存", Some((SEARCH, 1)), (2, 0)),
        ("次", None, (2, 0)),
        ("結果", Some((WRITE, 0)), (2, 1)),
        ("2 つ目の結果", Some((WRITE, 1)), (2, 2)),
    ];
    for (name, place, sent) in places {
        let mut s = store();
        let path = s.pc.dir.path().join("other.db");
        let kept: Arc<Mutex<Option<Tables>>> = Arc::default();
        let keep = Arc::clone(&kept);
        let before = (s.asked(SEARCH), s.wrote_items());
        let db = Arc::clone(&s.pc.db);
        let go = if let Some((request, nth)) = place {
            s.before(request, nth, move |_| change_shop(&db, &path, &keep));
            s.run()
        } else {
            // 読んだ物を保存した後、時計が初めて見られるのは、次を選ぶ前
            let (square, changed) = (Arc::clone(&s.square), std::cell::Cell::new(false));
            let now = move || {
                if db.try_lock().is_ok() && !changed.replace(true) {
                    change_shop(&db, &path, &keep);
                }
                square.lock().unwrap().now
            };
            run_once(&s.pc.db, &s.state, &mut s.opened, &now)
        };
        assert!(matches!(go, Ok(false)), "{name}: {go:?}");
        let asked = (s.asked(SEARCH) - before.0, s.wrote_items() - before.1);
        assert_eq!(asked, sent, "{name}");
        let kept = kept.lock().unwrap().take();
        let same = kept == Some(all_tables(&s.db()));
        assert!(same, "{name}: 替わっていないか、別の店舗の DB に書いた");
    }
    let mut s = store();
    // つないでいなければ、通信もしない
    s.db()
        .execute("DELETE FROM app_settings WHERE key = ?1", [LINK_KEY])
        .unwrap();
    let asked = s.sq().received.len();
    assert!(matches!(s.run(), Err(LinkError::NotConnected)));
    assert_eq!(s.sq().received.len(), asked);
}

#[test]
fn test_register_sync_req402_releases_db_while_calling() {
    // REQ-402 / SPEC-RSYNC-D1、ADR SPEC-SQ-D1: どの要求の間も、DB の Mutex を持たない
    let mut s = Store::with(&["p"]);
    s.rename("p", "p2");
    s.add_as("m", "布", 100, "8", true);
    let (tell, told) = mpsc::channel();
    let db = Arc::clone(&s.pc.db);
    s.sq().hook = Some(Box::new(move |_, path, _| {
        tell.send((path.to_string(), db.try_lock().is_ok()))
            .unwrap();
        None
    }));
    s.minute();
    s.mend();
    let asked: Vec<(String, bool)> = told.try_iter().collect();
    assert!(asked.iter().all(|(_, free)| *free), "{asked:?}");
    let paths: BTreeSet<&str> = asked.iter().map(|(path, _)| &**path).collect();
    assert_eq!(paths, BTreeSet::from([LOCATIONS, SEARCH, RETRIEVE, WRITE]));
    s.arrived("p");
    s.arrived("m");
}

#[test]
fn test_register_sync_req402_panic_keeps_db() {
    // REQ-402 / SPEC-RSYNC-D1、71 MNT-01-D16: DB を持つ間の panic で、DB を使う画面を止めない
    let mut s = Store::with(&["p"]);
    s.add("q", "q", 100, "10");
    // 次を選ぶ間に見る時計が panic する
    let (square, db) = (Arc::clone(&s.square), Arc::clone(&s.pc.db));
    let now = move || {
        assert!(db.try_lock().is_ok(), "合成の panic");
        square.lock().unwrap().now
    };
    let failed = run_once(&s.pc.db, &s.state, &mut s.opened, &now);
    assert!(matches!(failed, Err(LinkError::Db(_))), "{failed:?}");
    assert!(!s.pc.db.is_poisoned());
    assert_eq!(s.sends(), 0, "途中の行は残らない");
    s.minute();
    s.arrived("q");
    // 37 の断りは、文だけを渡す
    let link = register_link::open(&s.pc.db, &s.state).unwrap();
    let refused = with_db(&s.pc.db, &link, |_| -> Result<(), _> {
        Err(BizError::ValidationFailed("合成の断り".to_string()))
    });
    assert!(
        matches!(refused, Err(LinkError::Db(DbError::QueryFailed(text))) if text.contains("合成の断り"))
    );
}

/// 番号・消えたか・まとまっているか・名前・SKU
type Color = (String, bool, bool, String, Value);

/// 赤と青の 2 色の商品を読んだ後、`changed` を読む。返すのは、DB に残る色と、次に付く店内コード
fn read_after_two_colors(changed: Vec<Value>) -> (Vec<Color>, String) {
    let (_dir, mut conn) = setup_test_db();
    for objects in [vec![item_of(vec![red(), blue()])], changed] {
        let page = json!({"objects": objects, "latest_time": "2026-12-26T03:00:00Z"});
        let no_kinds = json!({"latest_time": "2026-12-26T03:00:00Z"});
        let mut replies = VecDeque::from([no_kinds, page]);
        let mut call = |_: &Request, _: Within| Ok(replies.pop_front().unwrap());
        let reading = square_items::read(&mut call, LOCATION, None).expect("読める");
        let started = register_items::last_read(&conn).unwrap();
        register_items::read(&mut conn, reading.items, &reading.mark, started.as_deref()).unwrap();
    }
    let rows = repo::list_items(&conn, None).unwrap().into_iter();
    let mut rows: Vec<_> = rows
        .map(|row| {
            let seen: ItemValues = serde_json::from_str(&row.seen).unwrap();
            let sku = json!(seen.sku);
            (row.external_id, row.gone, seen.shared, seen.name, sku)
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    (rows, instore_code::issue(&conn, 1).unwrap())
}

fn item_of(colors: Vec<Value>) -> Value {
    json!({"type": "ITEM", "id": "I1", "version": 1,
        "item_data": {"name": "糸", "is_taxable": false, "variations": colors}})
}

/// 店内コードの形の、1 番目の番号を持つ色
fn red() -> Value {
    json!({"type": "ITEM_VARIATION", "id": "V1", "version": 1,
        "item_variation_data": {"item_id": "I1", "name": "赤", "sku": "2401000000010"}})
}

fn blue() -> Value {
    json!({"type": "ITEM_VARIATION", "id": "V2", "version": 1,
        "item_variation_data": {"item_id": "I1", "name": "青", "sku": "4900000000023"}})
}

#[test]
fn test_register_sync_req402_color_deleted_inside_an_item() {
    // REQ-402・REQ-101 / SPEC-RSYNC-D2・D3、30 §4.3: 消えた色は、商品の中に在っても消えたと読み、前の番号を残す
    let gone = |id: &str| json!({"type": "ITEM_VARIATION", "id": id, "is_deleted": true});
    let mut whole = red();
    whole["is_deleted"] = json!(true);
    let red_row = || {
        (
            "V1".to_string(),
            true,
            true,
            "糸 赤".to_string(),
            json!("2401000000010"),
        )
    };
    let blue_row = |gone: bool, shared: bool, name: &str| {
        (
            "V2".to_string(),
            gone,
            shared,
            name.to_string(),
            json!("4900000000023"),
        )
    };
    let one = || vec![red_row(), blue_row(false, false, "糸")];
    let both = || vec![red_row(), blue_row(true, true, "糸 青")];
    let mut wrong = Vec::new();
    for (name, changed, expected) in [
        ("単独だけ", vec![item_of(vec![blue()]), gone("V1")], one()),
        (
            "商品の中だけ",
            vec![item_of(vec![gone("V1"), blue()])],
            one(),
        ),
        (
            "商品の中だけ、中身つき",
            vec![item_of(vec![whole, blue()])],
            one(),
        ),
        (
            "両方",
            vec![item_of(vec![gone("V1"), blue()]), gone("V1")],
            one(),
        ),
        (
            "両方、単独が先",
            vec![gone("V1"), item_of(vec![gone("V1"), blue()])],
            one(),
        ),
        (
            "全部の色が、商品の中で",
            vec![item_of(vec![gone("V1"), gone("V2")])],
            both(),
        ),
    ] {
        // 消えた色の番号は、次に登録する商品に付かない
        let expected = (expected, "2401000000027".to_string());
        let found = read_after_two_colors(changed);
        if found != expected {
            wrong.push((name, found));
        }
    }
    assert!(wrong.is_empty(), "期待と違う形: {wrong:#?}");
}

// ---- 乱数

#[test]
fn test_register_sync_req402_random() {
    // REQ-402 / SPEC-RSYNC-D1〜D4: 決まった種の 500 通り。どこかで決まりが破れれば、その種を出す
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8) as u64);
    let run = |first: u64| -> Vec<u64> {
        let seeds = (first..500).step_by(threads as usize);
        seeds
            .filter(|seed| catch_unwind(|| random(*seed)).is_err())
            .collect()
    };
    let mut broken = Vec::new();
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..threads)
            .map(|first| scope.spawn(move || run(first)))
            .collect();
        for run in runs {
            broken.extend(run.join().unwrap());
        }
    });
    broken.sort_unstable();
    assert!(broken.is_empty(), "決まりが破れた種: {broken:?}");
}

/// 要求ごとの失敗。同じ `call` の送り直しは、1 つの筋書きに従う
fn random_faults(s: &Store, seed: u64) {
    let mut rng = StdRng::seed_from_u64(seed);
    let (db, crashed) = (Arc::clone(&s.pc.db), Arc::clone(&s.crashed));
    let dir = s.pc.dir.path().to_path_buf();
    let (mut last, mut plan) = (Value::Null, VecDeque::new());
    s.sq().hook = Some(Box::new(move |square, path, body| {
        if crashed.lock().unwrap().is_some() {
            return Some(Fault::Gone); // 止まった後に出る要求は無い
        }
        let asked = json!([path, body]);
        if asked != last {
            last = asked;
            plan.clear();
            let failures: [&[Fault]; 9] = [
                &[Fault::Lost],
                &ALL_LOST,
                &ALL_GONE,
                &[Fault::Refused(429, "RATE_LIMITED"); 4],
                &[Fault::Refused(500, "DOWN"); 4],
                &[Fault::Refused(401, "UNAUTHORIZED")],
                &[Fault::Refused(403, "FORBIDDEN")],
                &[TIMEOUT],
                &[GARBLED],
            ];
            match rng.gen_range(0..100) {
                0..=11 => plan.extend(*failures.choose(&mut rng).unwrap()),
                12..=14 if path == WRITE || path == RETRIEVE => {
                    let copy = dir.join(format!("crash{}.db", rng.gen::<u64>()));
                    copy_db(&db, &copy);
                    *crashed.lock().unwrap() = Some(copy);
                    return Some(*[Fault::Lost, Fault::Gone].choose(&mut rng).unwrap());
                }
                // 選んでから届くまでに、店がレジの側を直す
                15..=19 => random_shop(square, &mut rng, false),
                _ => {}
            }
        }
        plan.pop_front()
    }));
}

/// 店が Square の画面でする事。値は、アプリの商品が持たない物にする。`between` は、回の間か
fn random_shop(square: &mut Square, rng: &mut StdRng, between: bool) {
    let live = square.live();
    let Some(external_id) = live.choose(rng) else {
        return;
    };
    square.lag = TimeDelta::seconds(*[0, 0, 0, 18, 42, 180].choose(rng).unwrap());
    let unique = square.now.timestamp() - 1_800_000_000 + 10_000;
    match rng.gen_range(0..19) {
        0..=7 => square.set_price(external_id, unique),
        8..=12 => square.set_name(external_id, &format!("店{unique}")),
        13..=14 => square.delete(external_id),
        // 読んでから書くまでに色を足すと、名前と税も書く（39 の受け入れる穴）
        15 if between => {
            let color = format!("色{unique}");
            square.add_color(external_id, &color);
        }
        // 読んでから書くまでに税を消し、アプリが非課税にすると、気づかずに書く（同じ穴）
        16 if between => {
            let tax = square.tax("8");
            square.delete_tax(&tax);
        }
        _ => square.edit(external_id, |own| {
            own["pricing_type"] = json!("VARIABLE_PRICING");
            own.as_object_mut().unwrap().remove("price_money");
        }),
    }
    square.lag = TimeDelta::zero();
}

/// 店がアプリでする事
fn random_app(s: &mut Store, rng: &mut StdRng, backups: &mut Vec<PathBuf>, made: &mut usize) {
    let products = s.products();
    let product = products.choose(rng).cloned();
    let at = rng.gen_range(0..100);
    let Some(p) = product.filter(|_| at >= 22 || products.len() >= 8) else {
        *made += 1;
        let (p, tax) = (
            format!("P{made}"),
            *["10", "10", "8", "0"].choose(rng).unwrap(),
        );
        let name = if rng.gen_bool(0.05) {
            format!("!{p}")
        } else {
            format!("n{p}")
        };
        if rng.gen_bool(0.2) && !name.starts_with('!') {
            // 店が先にレジで作った品。半分は番号が無いので、候補になる
            let number = format!("J{p}");
            let number = rng.gen_bool(0.5).then_some(number.as_str());
            s.sq().hand(&name, 500, tax, number, number);
        }
        let price = 100 + *made as i64;
        return s.add_as(&p, &name, price, tax, rng.gen_bool(0.15));
    };
    *made += 1;
    match at {
        0..=39 => s.reprice(
            &p,
            if rng.gen_bool(0.1) {
                0
            } else {
                100 + *made as i64
            },
        ),
        40..=51 => s.rename(&p, &format!("n{made}")),
        52..=56 => {
            let rates = [
                ProductTaxRate::Rate10,
                ProductTaxRate::Rate8,
                ProductTaxRate::Rate0,
            ];
            s.set_tax(&p, *rates.choose(rng).unwrap());
        }
        57..=70 => {
            let sides = [Side::App, Side::Register];
            for (p, _) in s.found().to_choose {
                s.choose(&p, *sides.choose(rng).unwrap());
            }
        }
        71..=78 => press_again(s),
        79..=84 => {
            for open in s.found().open_items {
                match open.candidates.first() {
                    Some(p) if rng.gen_bool(0.5) => {
                        let _ = link(&mut s.db(), &open.external_id, p);
                    }
                    // アプリが作った品には、「レジだけに置く」を押さない
                    _ if s.sq().is_by_app(&open.external_id) => {}
                    _ => set_register_only(&mut s.db(), &open.external_id).unwrap(),
                }
            }
        }
        85..=88 => {
            let copy = s.copy();
            backups.push(copy);
        }
        89..=91 => {
            if let Some(old) = backups.choose(rng) {
                s.sq().catch_up(); // 出そろわないうちに戻す場合は、37 の残る限界
                s.restore(old, true);
            }
        }
        92..=95 => s.reopen(),
        _ => s.sq().now += TimeDelta::minutes(*[3, 9, 600].choose(rng).unwrap()),
    }
}

/// 「もう一度送る」。2 本目が先に印で探すので、ここでは、在る品には押さない
fn press_again(s: &mut Store) {
    for p in s.products() {
        let state = s.state(&p);
        let made = !s.sq().made(&p).is_empty();
        if state.contains("gone") || state.contains("unknown") && !made {
            retry(&mut s.db(), &p).unwrap();
        }
    }
}

fn random(seed: u64) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut s = Store::new();
    s.skew = TimeDelta::hours(*[0, 0, 12, -12].choose(&mut rng).unwrap());
    s.sq().page = rng.gen_range(2..20);
    let (mut backups, mut made) = (Vec::new(), 0);
    random_faults(&s, seed);
    for _ in 0..25 {
        for _ in 0..rng.gen_range(1..4) {
            random_app(&mut s, &mut rng, &mut backups, &mut made);
        }
        if rng.gen_bool(0.3) {
            random_shop(&mut s.sq(), &mut rng, true);
        }
        if rng.gen_bool(0.05) {
            // 税の率を直すのは、回の間だけ。読んだ後の同じ 1 分の中なら、気づかずに書く（39 の受け入れる穴）
            let mut square = s.sq();
            let tax = square.tax("10");
            let rate = *["5", "10.0"].choose(&mut rng).unwrap();
            square.edit(&tax, |tax| tax["tax_data"]["percentage"] = json!(rate));
        }
        if rng.gen_bool(0.03) {
            let long = TimeDelta::minutes(*[5, 15, 600].choose(&mut rng).unwrap());
            let p = s.products().choose(&mut rng).cloned();
            *s.nap.lock().unwrap() = p.map(|p| (p, long));
        }
        s.minute();
    }
    // 失敗を止め、全部を読み直す
    let calm = |s: &mut Store, minutes: usize| {
        s.sq().catch_up();
        *s.nap.lock().unwrap() = None;
        s.reopen();
        s.minutes(minutes);
    };
    s.mend();
    calm(&mut s, 9);
    s.look_over(None);
    // 1 商品だけが失敗し続けても、ほかの直しと新しい商品は届く
    let products = s.products();
    let stuck = products.choose(&mut rng).unwrap().clone();
    let about = [Some(stuck.clone()), s.current(&stuck)];
    let (read, write) = *STUCK.choose(&mut rng).unwrap();
    if write != Some(Fault::Refused(400, "INVALID_VALUE")) {
        stick(&s, about.into_iter().flatten().collect(), read, write);
    }
    for p in &products {
        made += 1;
        s.reprice(p, 100 + made as i64);
    }
    s.add("last", "last", 100, "10");
    s.minutes(7);
    s.look_over(Some(&stuck));
    s.arrived("last");
    s.mend();
    calm(&mut s, 9);
    press_again(&mut s);
    s.minutes(3);
    s.look_over(None);
}
