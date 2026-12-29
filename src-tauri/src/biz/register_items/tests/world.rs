//! 合成の店とレジ。店の人の操作・レジの動き・失敗を、製品の関数の外から起こす。
//!
//! 現物の札の額・店がレジで直した値・品の正しい相手は、製品の判断と `base` を使わずに、ここで追う。
//! 決まりが破れたら panic する。時刻は秒の整数で持つ。

use super::*;
use crate::biz::inventory_service::{
    cancel_inventory_record, create_disposal, create_receiving, ReferenceType,
};
use crate::biz::product_service::{
    get_product, revise_product_price, set_discontinued, update_product, PriceRevisionInput,
};
use crate::biz::stock_ledger::{recompute_stock, test_support::insert_count};
use crate::db::product_repo::NewProduct;
use crate::db::test_support::{all_tables, insert_initial_stock_movement, new_product};
use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};
use rusqlite::types::Value as Cell;
use serde_json::{json, Value};

pub const MINUTE: i64 = 60;
/// レジが同じキーを見分けると確かめた時間。過ぎたら別の品を作ると置く
const PROVEN: i64 = 10 * MINUTE;
/// 変わった分の読取りを、前と重ねる幅
const OVERLAP: i64 = MINUTE;
/// 店が選びうる項目
const ASK: [&str; 4] = ["name", "price_yen", "tax_rate", "jan"];
const FIELDS: [&str; 5] = ["name", "price_yen", "tax_rate", "jan", "sku"];

/// 全部の表と、その時に店が答えていない候補と、`marks`
type Backup = (
    Vec<(String, Vec<Vec<Cell>>)>,
    BTreeSet<(String, String)>,
    BTreeMap<String, i64>,
);

/// 商品ごとの、画面に出る訳
pub type States = BTreeMap<String, BTreeSet<&'static str>>;

/// 印の文から決まる、検査数字の正しい 13 桁
pub(super) fn number(label: &str) -> String {
    ean(&format!("49{:010}", hash(label) % 10_000_000_000))
}

/// JAN の無い商品の店内コード
pub(super) fn instore(product: &str) -> String {
    ean(&format!("24{:010}", hash(product) % 10_000_000_000))
}

fn hash(label: &str) -> u64 {
    let step = |sum: u64, byte: u8| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    label.bytes().fold(0xcbf2_9ce4_8422_2325, step)
}

fn ean(digits: &str) -> String {
    let digit = |(at, byte): (usize, u8)| u32::from(byte - b'0') * if at % 2 == 0 { 1 } else { 3 };
    let sum: u32 = digits.bytes().enumerate().map(digit).sum();
    format!("{digits}{}", (10 - sum % 10) % 10)
}

pub(super) fn values(name: &str, price: i64, jan: Option<&str>, sku: Option<&str>) -> ItemValues {
    ItemValues {
        name: name.to_string(),
        price_yen: Some(price),
        tax_rate: Some("10".to_string()),
        jan: jan.map(number),
        sku: sku.map(number),
        meter: false,
        shared: false,
    }
}

fn get(values: &ItemValues, field: &str) -> Value {
    match field {
        "name" => json!(values.name),
        "price_yen" => json!(values.price_yen),
        "tax_rate" => json!(values.tax_rate),
        "jan" => json!(values.jan),
        "sku" => json!(values.sku),
        _ => unreachable!("{field}"),
    }
}

fn set(values: &mut ItemValues, field: &str, value: &Value) {
    let text = || value.as_str().map(str::to_string);
    match field {
        "name" => values.name = text().unwrap(),
        "price_yen" => values.price_yen = value.as_i64(),
        "tax_rate" => values.tax_rate = text(),
        "jan" => values.jan = text(),
        "sku" => values.sku = text(),
        _ => unreachable!("{field}"),
    }
}

fn share_number(a: &ItemValues, b: &ItemValues) -> bool {
    let mut numbers = [&a.jan, &a.sku].into_iter().flatten();
    numbers.any(|number| [&b.jan, &b.sku].into_iter().flatten().any(|x| x == number))
}

/// レジの品
pub struct Sold {
    pub v: ItemValues,
    mark: Option<String>,
    dead: bool,
    by_app: bool,
    changed_at: i64,
    /// 読取りに出る時刻
    visible_at: i64,
    /// 出る前に、全部の読取りが返す物。初めてなら None
    before: Option<(ItemValues, bool)>,
}

/// 店の商品の行。製品の `values_of` を使わずに読む
#[derive(Debug, Clone)]
struct Row {
    name: String,
    price: i64,
    tag: Option<i64>,
    /// 額の代わりの印
    mark: Option<i64>,
    tax: String,
    jan: Option<String>,
    code: Option<String>,
    meter: bool,
    disc: bool,
    most: i64,
}

impl Row {
    /// アプリが「今貼ってある」とみなす額
    fn believed(&self) -> i64 {
        self.tag.filter(|_| self.most > 0).unwrap_or(self.price)
    }

    fn tag_waits(&self) -> bool {
        self.most > 0 && (self.tag.is_some() || self.mark == Some(TAG_UNSURE) && self.price > 0)
    }

    fn facts(&self) -> ItemValues {
        ItemValues {
            name: self.name.trim().to_string(),
            price_yen: Some(self.believed()),
            tax_rate: Some(self.tax.clone()),
            jan: self.jan.clone(),
            sku: self.code.clone().or(self.jan.clone()),
            meter: self.meter,
            shared: false,
        }
    }
}

/// 1 回の要求の結末
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fate {
    Ok,
    /// 届いて、返事だけを失う
    Lost,
    /// 届かず、返事も無い
    Gone,
    NotSent,
    Refused,
    /// 返事を受ける前にアプリが止まる
    Crash,
}

/// 1 商品だけ、いつまでも続く失敗
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stuck {
    Gone,
    Lost,
    Refused,
    /// 番号で読む要求だけが失敗する
    Read,
    /// 書く要求だけが失敗する
    Write,
}

const STUCK: [Stuck; 5] = [
    Stuck::Gone,
    Stuck::Lost,
    Stuck::Refused,
    Stuck::Read,
    Stuck::Write,
];

/// 1 回の読取りと、読み始める前の印
pub struct Got {
    items: Vec<RegisterItem>,
    read_to: String,
    started: Option<String>,
}

pub struct World {
    pub conn: DbConnection,
    rng: StdRng,
    /// 乱数で、途中の操作と失敗を混ぜる
    busy: f64,
    pub now: i64,
    /// PC の時計の遅れ（秒）
    pub skew: i64,
    /// 開いてから、全部を 1 回読み終えた
    opened: bool,
    pub reg: BTreeMap<String, Sold>,
    keys: HashMap<String, (RegisterItem, i64)>,
    /// 現物の札の額（無ければ None）
    label: BTreeMap<String, Option<i64>>,
    /// 棚の本当の数
    stock: BTreeMap<String, i64>,
    /// レジの品が、本当はどの商品か
    pub owner: BTreeMap<String, Option<String>>,
    /// 店が外す前の答え
    was: BTreeMap<String, Option<String>>,
    /// 店がレジで直し、選ぶまで守る値
    edits: BTreeSet<(String, &'static str)>,
    /// アプリとレジの両方が同じだった最後の値
    agreed: HashMap<(String, &'static str), Value>,
    /// アプリに届いた最後の値
    last: HashMap<String, ItemValues>,
    /// 店の答えで、もう 1 つ作ってよい商品
    allow: BTreeSet<String>,
    /// アプリが持つはずの印。初めて付けた間は貼ったとみなし、0 円へ戻した後は、札が分からない（`label` は None）
    marks: BTreeMap<String, i64>,
    /// 受け入れた穴で、アプリの札の額が現物と違う商品
    stale: BTreeSet<String>,
    /// 在庫を 0 と打ち間違えている商品
    wrong: BTreeSet<String>,
    /// 「替えた」を押した商品 → 前の現物の札、消した物（額か `TAG_UNSURE`）、売価
    pub pressed: BTreeMap<String, (Option<i64>, i64, i64)>,
    /// 送る物を選んだ時の、現物の札
    at_first: HashMap<String, Option<i64>>,
    pub stuck: BTreeMap<String, Stuck>,
    /// 同じキーの答えが返ったが、もう消えていた品（受け入れた穴）
    ghost: BTreeSet<String>,
    told: BTreeSet<String>,
    only: BTreeSet<String>,
    /// 一度でも候補になった、レジの品と商品の組。店が答えるまで作らない
    asked: BTreeSet<(String, String)>,
    pub twins: BTreeSet<(String, String)>,
    /// 名前も番号も単位も同じで、人にも分けられない組の数
    pub twin_count: usize,
    day: i64,
    most: usize,
    made: usize,
    backups: Vec<Backup>,
    screens: BTreeMap<String, Sides>,
    lost: BTreeMap<String, Row>,
}

impl World {
    pub fn new() -> Self {
        Self::seeded(0)
    }

    pub fn seeded(seed: u64) -> Self {
        Self {
            conn: crate::db::init_database(":memory:").unwrap(),
            rng: StdRng::seed_from_u64(seed),
            busy: 0.0,
            now: MINUTE,
            skew: 0,
            opened: false,
            reg: BTreeMap::new(),
            keys: HashMap::new(),
            label: BTreeMap::new(),
            stock: BTreeMap::new(),
            owner: BTreeMap::new(),
            was: BTreeMap::new(),
            edits: BTreeSet::new(),
            agreed: HashMap::new(),
            last: HashMap::new(),
            allow: BTreeSet::new(),
            marks: BTreeMap::new(),
            stale: BTreeSet::new(),
            wrong: BTreeSet::new(),
            pressed: BTreeMap::new(),
            at_first: HashMap::new(),
            stuck: BTreeMap::new(),
            ghost: BTreeSet::new(),
            told: BTreeSet::new(),
            only: BTreeSet::new(),
            asked: BTreeSet::new(),
            twins: BTreeSet::new(),
            twin_count: 0,
            day: 0,
            most: 12,
            made: 0,
            backups: Vec::new(),
            screens: BTreeMap::new(),
            lost: BTreeMap::new(),
        }
    }

    /// 読み終えた空のレジから始める
    pub fn empty() -> Self {
        let mut w = Self::new();
        w.pull();
        w
    }

    /// 100 円・JAN J1 の「赤」を p として送り終えた所から始める
    pub fn sent() -> Self {
        Self::sent_all(&["p"])
    }

    pub fn sent_all(products: &[&str]) -> Self {
        let mut w = Self::empty();
        for product in products {
            let (name, jan) = match *product {
                "p" => ("赤", "J1".to_string()),
                other => (other, format!("J{other}")),
            };
            w.add(product, name, 100, Some(&jan));
        }
        w.calm(1);
        assert_eq!(w.live().len(), products.len(), "初めの登録");
        w
    }

    // ---- DB の中身

    fn rows(&self) -> Vec<(String, Row)> {
        let mut statement = self
            .conn
            .prepare_cached(
                "SELECT product_code, name, selling_price, old_tag_price, tax_rate, jan_code,
                     instore_code, stock_unit = 'm', is_discontinued,
                     COALESCE(stock_range_high, stock_quantity)
                 FROM products ORDER BY rowid",
            )
            .unwrap();
        let rows = statement.query_map([], |row| {
            let old: Option<i64> = row.get(3)?;
            let product = Row {
                name: row.get(1)?,
                price: row.get(2)?,
                tag: old.filter(|old| *old > 0),
                mark: old.filter(|old| *old <= 0),
                tax: row.get(4)?,
                jan: row.get(5)?,
                code: row.get(6)?,
                meter: row.get(7)?,
                disc: row.get(8)?,
                most: row.get(9)?,
            };
            Ok((row.get(0)?, product))
        });
        rows.unwrap().collect::<Result<_, _>>().unwrap()
    }

    fn find_row(&self, p: &str) -> Option<Row> {
        let mut rows = self.rows().into_iter();
        rows.find(|(code, _)| code == p).map(|(_, row)| row)
    }

    fn row(&self, p: &str) -> Row {
        self.find_row(p).unwrap()
    }

    pub fn price(&self, p: &str) -> i64 {
        self.row(p).price
    }

    /// まだ貼ってある、前の額
    pub fn tag(&self, p: &str) -> Option<i64> {
        self.row(p).tag
    }

    pub fn items(&self) -> BTreeMap<String, ItemRow> {
        let rows = repo::list_items(&self.conn, None).unwrap().into_iter();
        rows.map(|row| (row.external_id.clone(), row)).collect()
    }

    pub fn sends(&self) -> BTreeMap<String, SendRow> {
        let rows = repo::list_sends(&self.conn).unwrap().into_iter();
        rows.map(|row| (row.product_code.clone(), row)).collect()
    }

    /// 商品に結んである、レジの今の品
    pub fn current(&self, p: &str) -> Option<String> {
        let items = self.items().into_values();
        let mut current = items.filter(|row| !row.gone && row.product_code.as_deref() == Some(p));
        current.next().map(|row| row.external_id)
    }

    pub fn seen(&self, i: &str) -> ItemValues {
        serde_json::from_str(&self.items()[i].seen).unwrap()
    }

    pub fn live(&self) -> Vec<String> {
        let live = self.reg.iter().filter(|(_, x)| !x.dead);
        live.map(|(i, _)| i.clone()).collect()
    }

    /// レジの額
    pub fn at(&self, i: &str) -> Option<i64> {
        self.reg[i].v.price_yen
    }

    // ---- 画面に出る物。どれも `differences` を呼び、新しい候補を保存する

    pub fn found(&mut self) -> Differences {
        differences(&mut self.conn).unwrap()
    }

    pub fn counts(&mut self) -> (usize, usize) {
        let found = self.found();
        (found.unsent, found.waiting)
    }

    /// 商品ごとに、画面に出る訳
    pub fn states(&mut self) -> States {
        let found = self.found();
        let mut states = States::new();
        let mut add = |p: &str, what| {
            states.entry(p.to_string()).or_default().insert(what);
        };
        for p in found.open_items.iter().flat_map(|open| &open.candidates) {
            add(p, "candidate");
        }
        for (p, _) in &found.to_choose {
            add(p, "ask");
        }
        for (p, stopped) in &found.stopped {
            let what = match stopped {
                Stopped::Refused => "refused",
                Stopped::Unknown => "unknown",
            };
            add(p, what);
        }
        for p in &found.gone {
            add(p, "gone");
        }
        for p in &found.zero_price {
            add(p, "zero");
        }
        let tags = self.rows().into_iter();
        let tags: Vec<_> = tags.filter(|(_, row)| row.tag_waits()).collect();
        assert_eq!(found.old_tags, tags.len(), "「値札がまだ」の商品の数");
        for (p, _) in &tags {
            add(p, "tag");
        }
        states
    }

    /// 訳を、空白で区切った文で返す
    pub fn state(&mut self, p: &str) -> String {
        let state = self.states().remove(p).unwrap_or_default();
        state.into_iter().collect::<Vec<_>>().join(" ")
    }

    // ---- レジ

    /// 店がレジで作る（`by_app` は、アプリが作った品）。`lag` は、読取りに出るまでの秒
    pub fn put(
        &mut self,
        v: ItemValues,
        mark: Option<&str>,
        owner: Option<&str>,
        by_app: bool,
        lag: i64,
    ) -> String {
        let i = format!("v{:03}", self.reg.len() + 1);
        let sold = Sold {
            v: ItemValues {
                name: v.name.trim().to_string(),
                ..v
            },
            mark: mark.map(str::to_string),
            dead: false,
            by_app,
            changed_at: self.now,
            visible_at: self.now + lag,
            before: None,
        };
        self.reg.insert(i.clone(), sold);
        self.owner.insert(i.clone(), owner.map(str::to_string));
        if !by_app {
            self.edits.extend(ASK.map(|field| (i.clone(), field)));
        }
        i
    }

    /// 店がレジで先に作った品
    pub fn hand(&mut self, v: ItemValues, owner: Option<&str>) -> String {
        self.put(v, None, owner, false, 0)
    }

    fn change(&mut self, i: &str, lag: i64, edit: impl FnOnce(&mut Sold)) {
        let now = self.now;
        let sold = self.reg.get_mut(i).unwrap();
        if sold.visible_at <= now {
            sold.before = Some((sold.v.clone(), sold.dead));
        }
        edit(sold);
        sold.changed_at = now;
        sold.visible_at = now + lag;
    }

    /// 店がレジで、ほかの色とまとめるか分ける
    pub fn share(&mut self, i: &str, shared: bool) {
        self.change(i, 0, |sold| sold.v.shared = shared);
    }

    pub fn shop_edit(&mut self, i: &str, field: &'static str, value: Value) {
        self.shop_edit_late(i, field, value, 0);
    }

    pub fn shop_edit_late(&mut self, i: &str, field: &'static str, value: Value, lag: i64) {
        if get(&self.reg[i].v, field) == value {
            return;
        }
        self.change(i, lag, |sold| set(&mut sold.v, field, &value));
        let key = (i.to_string(), field);
        // 両方が同じだった値へ戻せば、店の直しは無くなった
        if self.agreed.get(&key) == Some(&value) {
            self.edits.remove(&key);
        } else {
            self.edits.insert(key);
        }
    }

    pub fn delete(&mut self, i: &str, lag: i64) {
        if let (true, Some(p)) = (self.reg[i].by_app, &self.owner[i]) {
            self.allow.remove(p);
        }
        self.change(i, lag, |sold| sold.dead = true);
    }

    /// レジが今返す 1 件
    fn item(&self, i: &str) -> RegisterItem {
        let sold = &self.reg[i];
        RegisterItem {
            external_id: i.to_string(),
            mark: sold.mark.clone().filter(|_| !sold.dead),
            values: (!sold.dead).then(|| sold.v.clone()),
        }
    }

    // ---- 時計と読取り

    /// PC の時計
    pub fn clock(&self) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + self.now - self.skew, 0).unwrap()
    }

    /// 開き直す。DB に在る物だけが残り、次は全部を読む
    pub fn reopen(&mut self) {
        self.opened = false;
    }

    pub fn fetch(&mut self) -> Got {
        let started = last_read(&self.conn).unwrap();
        let since = match &started {
            Some(mark) if self.opened => mark.parse::<i64>().unwrap() - OVERLAP,
            _ => -1,
        };
        let full = since < 0;
        let mut items = Vec::new();
        for (i, sold) in &self.reg {
            if sold.visible_at <= self.now {
                if sold.changed_at > since {
                    items.push(self.item(i));
                }
            } else if let (true, Some((v, dead))) = (full, &sold.before) {
                items.push(RegisterItem {
                    external_id: i.clone(),
                    mark: sold.mark.clone(),
                    values: (!dead).then(|| v.clone()),
                });
            }
        }
        Got {
            items,
            read_to: self.now.to_string(),
            started,
        }
    }

    pub fn store(&mut self, got: Got) {
        read(
            &mut self.conn,
            got.items.clone(),
            &got.read_to,
            got.started.as_deref(),
        )
        .unwrap();
        if last_read(&self.conn).unwrap() != Some(got.read_to) {
            return;
        }
        self.opened = true;
        for item in got.items {
            if let Some(v) = item.values {
                self.told.insert(item.external_id.clone());
                self.last.insert(item.external_id, v);
            }
        }
        self.forgive();
        self.check_links();
        self.remember_asked();
    }

    /// 読取りだけを 1 回
    pub fn pull(&mut self) {
        let got = self.fetch();
        self.store(got);
    }

    /// レジに無い商品のうち、今の値か、作る送信で送った値と、名前か番号が同じ品が在る物
    fn remember_asked(&mut self) {
        let (items, sends) = (self.items(), self.sends());
        let read = |json: &str| -> ItemValues { serde_json::from_str(json).unwrap() };
        let open: Vec<(&String, ItemValues)> = items
            .iter()
            .filter(|(_, item)| item.product_code.is_none() && !item.register_only && !item.gone)
            .map(|(i, item)| (i, read(&item.seen)))
            .collect();
        for (p, row) in self.rows() {
            let linked = |item: &ItemRow| !item.gone && item.product_code.as_ref() == Some(&p);
            if items.values().any(linked) {
                continue;
            }
            let send = sends.get(&p).filter(|send| send.external_id.is_none());
            let sent = send.map(|send| read(&send.body));
            for app in [Some(row.facts()), sent].into_iter().flatten() {
                for (i, seen) in &open {
                    if seen.name == app.name || share_number(seen, &app) {
                        self.asked.insert((i.to_string(), p.clone()));
                    }
                }
            }
        }
    }

    fn check_links(&mut self) {
        let rows: HashMap<String, Row> = self.rows().into_iter().collect();
        for (i, item) in self.items() {
            let Some(p) = item.product_code.filter(|_| !item.gone) else {
                continue;
            };
            let row = &rows[&p];
            let seen: ItemValues = serde_json::from_str(&item.seen).unwrap();
            assert_eq!(seen.meter, row.meter, "単位の違う物を結んだ: {p}");
            if self.owner[&i].as_ref() == Some(&p) || self.twins.contains(&(i.clone(), p.clone())) {
                continue;
            }
            let facts = row.facts();
            let alike = ["name", "jan", "sku"]
                .iter()
                .all(|field| get(&seen, field) == get(&facts, field));
            let left = self.was.get(&i).is_some_and(Option::is_some);
            if !self.reg[&i].by_app && !left && alike && seen.meter == row.meter {
                // 正しい相手は書き替えず、件数だけを数える
                self.twins.insert((i, p));
                self.twin_count += 1;
                continue;
            }
            panic!(
                "違う商品に結んだ: {i} と {p}（本当は {:?}）",
                self.owner[&i]
            );
        }
    }

    /// `next` を呼ぶ。送る物を決めた時の札を控える（決めてから届くまでの操作は、受け入れた穴）
    pub fn take(&mut self) -> Option<Sending> {
        let mark = last_read(&self.conn).unwrap().unwrap_or_default();
        self.take_in(&mark)
    }

    fn take_in(&mut self, mark: &str) -> Option<Sending> {
        let now = self.clock();
        let sending = next(&mut self.conn, mark, now).unwrap();
        self.forgive();
        if last_read(&self.conn).unwrap().as_deref() == Some(mark) {
            self.remember_asked();
        }
        if let Some(sending) = &sending {
            let p = &sending.product_code;
            let sure = !self.wrong.contains(p) && !self.stale.contains(p);
            let label = self.label.get(p).copied().flatten().filter(|_| sure);
            self.at_first
                .entry(sending.send_key.clone())
                .or_insert(label);
        }
        sending
    }

    fn check_price(&self, sending: &Sending, price: Option<i64>) {
        let p = &sending.product_code;
        assert!(price.is_some_and(|price| price > 0), "0 円を送った: {p}");
        let label = self.at_first[&sending.send_key];
        if label.is_some() && !self.stale.contains(p) && !self.wrong.contains(p) {
            assert_eq!(price, label, "札と違う額を送った: {p}");
        }
    }

    fn check_create(&self, sending: &Sending, new: &ItemValues) {
        let p = &sending.product_code;
        self.check_price(sending, new.price_yen);
        let items = self.items();
        for (i, sold) in &self.reg {
            let owner = self.owner[i].as_ref();
            if sold.by_app && owner == Some(p) && !self.allow.contains(p) {
                assert!(sold.dead, "二重に作った: {p} と {i}");
                let linked = items.get(i).and_then(|item| item.product_code.as_ref());
                assert_ne!(linked, Some(p), "店が消した品を作り直した: {p}");
            }
            let mine = owner.is_none_or(|owner| owner == p);
            let shown = self.told.contains(i) && !self.only.contains(i);
            if sold.by_app || sold.dead || !mine || !shown {
                continue;
            }
            let Some(item) = items.get(i).filter(|item| item.product_code.is_none()) else {
                continue;
            };
            let seen: ItemValues = serde_json::from_str(&item.seen).unwrap();
            let asked = self.asked.contains(&(i.clone(), p.clone()));
            let same_name = sold.v.name == new.name && seen.name == new.name;
            let same_number = share_number(&sold.v, new) && share_number(&seen, new);
            assert!(
                !asked && !same_name && !same_number,
                "同じ名前か番号の品 {i} が在るのに、聞かずに {p} を作った"
            );
        }
    }

    fn check_update(&self, sending: &Sending, i: &str, old: &ItemValues, new: &ItemValues) {
        let p = &sending.product_code;
        for field in ASK {
            if get(old, field) != get(new, field) {
                let edited = self.edits.contains(&(i.to_string(), field));
                assert!(!edited, "店の直しを上書きした: {p} の {field}");
                let grouped = old.shared && ["name", "tax_rate"].contains(&field);
                assert!(!grouped, "まとめた商品の {field} を替えた: {p}");
            }
        }
        if old.sku != new.sku && self.edits.contains(&(i.to_string(), "jan")) {
            let jan = self.find_row(p).map(|row| row.jan);
            assert!(
                jan.is_none_or(|jan| jan == old.jan),
                "番号を選ぶ前に SKU を替えた: {p}"
            );
        }
        let mine = self.owner[i].as_ref() == Some(p);
        assert!(
            mine || self.twins.contains(&(i.to_string(), p.clone())),
            "外した品を書き換えた: {i}"
        );
        if old.price_yen != new.price_yen {
            self.check_price(sending, new.price_yen);
        }
    }

    /// 1 回の要求がレジに届いた
    pub fn deliver(&mut self, sending: &Sending, lag: i64) -> Answer {
        let key = &sending.send_key;
        if let (Some((reply, at)), false) = (
            self.keys.get(key),
            matches!(sending.step, Step::Look { .. }),
        ) {
            if self.now - at <= PROVEN {
                if self.reg[&reply.external_id].dead {
                    self.ghost.insert(reply.external_id.clone());
                }
                return Answer::Accepted(reply.clone()); // 初めの答えが返る
            }
        }
        let i = match &sending.step {
            Step::Look { external_id } => return Answer::NotWritten(self.item(external_id)),
            Step::Create(body) => {
                if body.name.starts_with('!') {
                    return Answer::Refused;
                }
                self.check_create(sending, body);
                let p = &sending.product_code;
                self.allow.remove(p);
                self.put(body.clone(), Some(p), Some(p), true, lag)
            }
            Step::Update {
                external_id,
                seen,
                body,
            } => {
                let now = self.item(external_id);
                let Some(old) = now.values.clone().filter(|v| v == seen) else {
                    return Answer::NotWritten(now);
                };
                if body.name.starts_with('!') && body.name != old.name {
                    return Answer::Refused;
                }
                self.check_update(sending, external_id, &old, body);
                self.change(external_id, lag, |sold| sold.v = body.clone());
                external_id.clone()
            }
        };
        let reply = self.item(&i);
        self.keys.insert(key.clone(), (reply.clone(), self.now));
        Answer::Accepted(reply)
    }

    /// 答えをアプリが受ける。続けてよいか
    pub fn answered(&mut self, sending: &Sending, answer: Answer) -> bool {
        let sends = self.sends().into_values();
        let mut waiting =
            sends.filter(|row| row.send_key == sending.send_key && row.stopped.is_none());
        let taken = waiting.next().is_some();
        let go = done(&mut self.conn, &sending.send_key, answer.clone()).unwrap();
        if taken {
            let (item, written) = match answer {
                Answer::Accepted(item) => (Some(item), true),
                Answer::NotWritten(item) => (Some(item), false),
                _ => (None, false),
            };
            if let Some((i, v)) = item.and_then(|item| Some((item.external_id, item.values?))) {
                self.last.insert(i.clone(), v.clone());
                let sent = match &sending.step {
                    Step::Create(body) => ASK.map(|field| (field, Some(get(body, field)))),
                    Step::Update { seen, body, .. } => ASK.map(|field| {
                        let value = get(body, field);
                        (field, (value != get(seen, field)).then_some(value))
                    }),
                    Step::Look { .. } => ASK.map(|field| (field, None)),
                };
                let mut judged = Vec::new();
                for (field, value) in sent {
                    let Some(value) = value.filter(|_| written) else {
                        continue;
                    };
                    judged.push(field);
                    let key = (i.clone(), field);
                    if get(&v, field) != value {
                        self.agreed.remove(&key);
                        continue;
                    }
                    if get(&self.reg[&i].v, field) == value {
                        self.edits.remove(&key);
                    }
                    self.agreed.insert(key, value);
                }
                // 送っていない値は、店の商品と同じ項目だけが、両方が同じだった証拠になる
                if let Some(row) = self.find_row(&sending.product_code) {
                    self.same_now(&i, &row, &judged);
                }
            }
        }
        self.check_links();
        go
    }

    /// 1 回の送信。`took` は送り直しを含む長さ、`hits` は届いた回の始まりからの秒。続けてよいか
    pub fn send_at(
        &mut self,
        sending: &Sending,
        fate: Fate,
        lag: i64,
        took: i64,
        hits: &[i64],
    ) -> bool {
        let (start, mut got) = (self.now, None);
        for hit in hits
            .iter()
            .filter(|_| matches!(fate, Fate::Ok | Fate::Lost))
        {
            self.now = start + hit;
            // 出す側が、初めの回も送り直しも、出す直前に見る（45）
            let within = sending.within.as_ref();
            if within.is_none_or(|within| within.contains(&self.clock())) {
                got = Some(self.deliver(sending, lag));
            }
        }
        self.now = start + took;
        self.meanwhile();
        let answer = match fate {
            Fate::Crash => {
                self.reopen();
                return false;
            }
            Fate::Refused => Answer::Refused,
            Fate::NotSent => Answer::NotSent,
            Fate::Lost | Fate::Gone => Answer::Unknown,
            Fate::Ok => got.unwrap_or(Answer::NotSent),
        };
        self.answered(sending, answer)
    }

    pub fn send(&mut self, sending: &Sending, fate: Fate) -> bool {
        self.send_at(sending, fate, 0, 0, &[0])
    }

    /// 次の 1 つを選び、その結末にする
    pub fn step(&mut self, fate: Fate) -> Sending {
        let sending = self.take().expect("送る物が在る");
        self.send(&sending, fate);
        sending
    }

    /// 乱数の途中の操作
    fn meanwhile(&mut self) {
        if self.busy > 0.0 && self.rng.gen_bool(self.busy) {
            self.act();
        }
    }

    /// 時計の 1 回分。読み、送る物が無くなるか、続けられなくなるまで送る
    fn round(&mut self, calm: bool) -> bool {
        let got = self.fetch();
        let mark = got.read_to.clone();
        if !calm {
            // 読んでから保存するまで
            self.meanwhile();
            if self.rng.gen_bool(0.05) && !self.backups.is_empty() {
                let old = self.pick_backup();
                self.restore(&old);
            }
            if self.rng.gen_bool(0.05) {
                self.pull();
            }
        }
        self.store(got);
        let start = self.now;
        while self.now - start < MINUTE {
            let Some(sending) = self.take_in(&mark) else {
                return true;
            };
            if !calm {
                self.poke();
                if self.rng.gen_bool(0.02) {
                    self.now += 600 * MINUTE; // 選んでから出すまでに PC が眠る
                }
            }
            let look = matches!(sending.step, Step::Look { .. });
            let create = matches!(sending.step, Step::Create(_));
            let mut fate = if calm { Fate::Ok } else { self.fate() };
            match self.stuck.get(&sending.product_code) {
                Some(Stuck::Gone) => fate = Fate::Gone,
                Some(Stuck::Lost) => fate = Fate::Lost,
                Some(Stuck::Refused) => fate = Fate::Refused,
                Some(Stuck::Read) if !create => fate = Fate::Gone,
                Some(Stuck::Write) if !look => fate = Fate::Gone,
                _ => {}
            }
            let failed = matches!(fate, Fate::Lost | Fate::Gone);
            let (mut lag, mut took, mut hits) = (0, 1, vec![0]);
            if failed {
                took = 9;
            }
            if !calm {
                lag = self.lag();
                if failed || self.rng.gen_bool(0.2) {
                    took = *[1, 60, 120].choose(&mut self.rng).unwrap();
                    let late = [vec![0], vec![took], vec![0, took]];
                    hits = late.choose(&mut self.rng).unwrap().clone();
                }
                if self.rng.gen_bool(0.02) {
                    (fate, took, hits) = (Fate::Lost, 600 * MINUTE, vec![0, 600 * MINUTE]);
                }
            }
            if !self.send_at(&sending, fate, lag, took, &hits) {
                return false;
            }
        }
        true
    }

    fn fate(&mut self) -> Fate {
        match self.rng.gen_range(0..100) {
            0..=61 => Fate::Ok,
            62..=74 => Fate::Lost,
            75..=81 => Fate::Gone,
            82..=89 => Fate::NotSent,
            90..=92 => Fate::Refused,
            _ => Fate::Crash,
        }
    }

    /// 読取りに出るまでの秒。まれに、重ねる幅より遅い
    fn lag(&mut self) -> i64 {
        *[0, 0, 0, 18, 42, 42, 180].choose(&mut self.rng).unwrap()
    }

    /// 1 分
    fn tick(&mut self, calm: bool) {
        let start = self.now;
        if calm || !self.rng.gen_bool(0.08) {
            for _ in 0..if calm { 5 } else { 2 } {
                if !self.round(calm) || self.found().unsent == 0 {
                    break;
                }
            }
        }
        self.forgive();
        self.now = self.now.max(start + MINUTE);
    }

    /// 失敗の無い `minutes` 分
    pub fn calm(&mut self, minutes: usize) {
        for _ in 0..minutes {
            self.tick(true);
        }
    }

    /// アプリに届いた最後の値が店の商品と同じ項目を、両方が同じだった値として覚える。`judged` は、もう決めた項目
    fn same_now(&mut self, i: &str, row: &Row, judged: &[&str]) {
        let Some(last) = self.last.get(i) else { return };
        let facts = row.facts();
        for field in ASK.into_iter().filter(|field| !judged.contains(field)) {
            let grouped = last.shared && ["name", "tax_rate"].contains(&field);
            let value = get(&facts, field);
            if !grouped && get(last, field) == value {
                if get(&self.reg[i].v, field) == value {
                    self.edits.remove(&(i.to_string(), field));
                }
                self.agreed.insert((i.to_string(), field), value);
            }
        }
    }

    /// 見張りが覚えている、両方が同じだった値
    pub fn agreed(&self, i: &str, field: &'static str) -> Option<&Value> {
        self.agreed.get(&(i.to_string(), field))
    }

    /// 届いた最後の値・レジの値・アプリの値が同じなら、もう守る物でない
    fn forgive(&mut self) {
        let rows: HashMap<String, Row> = self.rows().into_iter().collect();
        if last_read(&self.conn).unwrap().is_some() {
            for (i, item) in self.items() {
                let row = item.product_code.as_ref().and_then(|p| rows.get(p));
                if let (Some(row), false) = (row, item.gone) {
                    self.same_now(&i, row, &[]);
                }
            }
        }
        let reg = &self.reg;
        self.edits.retain(|(i, _)| !reg[i].dead);
        let (wrong, label, marks) = (&self.wrong, &self.label, &self.marks);
        self.stale.retain(|p| {
            rows.get(p).is_some_and(|row| {
                wrong.contains(p)
                    || Some(row.believed()) != label.get(p).copied().flatten()
                    || row.mark != marks.get(p).copied()
            })
        });
    }

    // ---- 店の人の操作

    pub fn add(&mut self, p: &str, name: &str, price: i64, jan: Option<&str>) {
        self.add_as(p, name, price, jan, 5, "10", false);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_as(
        &mut self,
        p: &str,
        name: &str,
        price: i64,
        jan: Option<&str>,
        stock: i64,
        tax: &str,
        meter: bool,
    ) {
        let row = Row {
            name: name.to_string(),
            price,
            tag: None,
            mark: None,
            tax: tax.to_string(),
            jan: jan.map(number),
            code: jan.is_none().then(|| instore(p)),
            meter,
            disc: false,
            most: stock,
        };
        self.stock.insert(p.to_string(), stock);
        self.insert(p, &row);
        let label = (stock > 0 && price > 0).then_some(price);
        self.label.insert(p.to_string(), label);
    }

    fn insert(&mut self, p: &str, row: &Row) {
        let stock = self.stock[p];
        let product = NewProduct {
            jan_code: row.jan.clone(),
            instore_code: row.code.clone(),
            name: row.name.clone(),
            selling_price: row.price,
            tax_rate: row.tax.clone(),
            stock_quantity: stock,
            stock_unit: if row.meter { "m" } else { "pcs" }.to_string(),
            is_discontinued: row.disc,
            ..new_product(p)
        };
        product_repo::insert_product(&self.conn, &product).unwrap();
        if stock != 0 {
            insert_initial_stock_movement(&self.conn, p, stock, stock);
        }
    }

    fn update(&mut self, p: &str, request: ProductUpdateRequest) {
        update_product(&mut self.conn, p, &request).unwrap();
    }

    pub fn rename(&mut self, p: &str, name: &str) {
        let name = Some(name.to_string());
        self.update(
            p,
            ProductUpdateRequest {
                name,
                ..Default::default()
            },
        );
    }

    pub fn set_jan(&mut self, p: &str, jan: &str) {
        let jan_code = Some(Some(number(jan)));
        self.update(
            p,
            ProductUpdateRequest {
                jan_code,
                ..Default::default()
            },
        );
    }

    pub fn set_tax(&mut self, p: &str, tax: ProductTaxRate) {
        let tax_rate = Some(tax);
        self.update(
            p,
            ProductUpdateRequest {
                tax_rate,
                ..Default::default()
            },
        );
    }

    /// 廃番にする。廃番なら、やめる
    pub fn discontinue(&mut self, p: &str) {
        let gone = get_product(&self.conn, p).unwrap().product.is_discontinued;
        set_discontinued(&mut self.conn, p, !gone).unwrap();
    }

    fn first_label(&mut self, p: &str, old: i64) {
        let price = self.price(p);
        match self.marks.get(p) {
            Some(&TAG_FIRST) if price == 0 => {
                self.marks.insert(p.to_string(), TAG_UNSURE);
                self.label.insert(p.to_string(), None);
            }
            Some(&TAG_FIRST) if price != old => {
                self.marks.remove(p);
            }
            None if self.label[p].is_none() && price > 0 => {
                // 0 円で札が無かった品に、初めて付ける
                let label = (self.stock[p] > 0).then_some(price);
                self.label.insert(p.to_string(), label);
                if old == 0 {
                    self.marks.insert(p.to_string(), TAG_FIRST);
                }
            }
            _ => {}
        }
    }

    /// 商品の変更と価格改定を、代わる代わる使う
    pub fn reprice(&mut self, p: &str, price: i64) {
        let old = self.price(p);
        self.while_wrong(p, price);
        self.day += 1;
        if self.day % 2 == 0 {
            let selling_price = Some(price);
            self.update(
                p,
                ProductUpdateRequest {
                    selling_price,
                    ..Default::default()
                },
            );
        } else {
            let input = PriceRevisionInput {
                product_code: p.to_string(),
                new_selling_price: price,
                new_cost_price_centi: 300,
                assign_supplier_id: None,
            };
            revise_product_price(&mut self.conn, input).unwrap();
        }
        self.first_label(p, old);
    }

    fn while_wrong(&mut self, p: &str, price: i64) {
        if self.wrong.contains(p) && self.label[p].is_some() && price != self.price(p) {
            // 数を間違えて 0 にしている間に売価も直した（受け入れた穴）
            self.stale.insert(p.to_string());
        }
    }

    /// 札を替えて「替えた」を押す
    pub fn replace(&mut self, p: &str) {
        self.replace_as(p, self.price(p));
    }

    pub fn replace_as(&mut self, p: &str, shown: i64) -> bool {
        let (price, label) = (self.price(p), self.label[p]);
        let Ok(was) = tag_replaced(&mut self.conn, p, shown) else {
            assert_ne!(shown, price, "今の売価の「替えた」を断った");
            return false;
        };
        assert_eq!(shown, price, "古い画面の「替えた」が通った");
        self.marks.remove(p);
        let Some(was) = was else {
            return true;
        };
        let new = Some(price).filter(|price| *price > 0 && self.stock[p] > 0);
        self.label.insert(p.to_string(), new);
        self.pressed.insert(p.to_string(), (label, was, price));
        self.stale.remove(p);
        true
    }

    /// 「替えた」を取り消し、札も戻す
    pub fn undo(&mut self, p: &str) {
        let (label, was, price) = self.pressed.remove(p).unwrap();
        let still = self.price(p) == price && self.label[p].unwrap_or(0) == price;
        if undo_tag_replaced(&mut self.conn, p, was, price).is_ok() && self.stock[p] > 0 {
            if was == TAG_UNSURE {
                self.marks.insert(p.to_string(), was);
                self.label.insert(p.to_string(), None);
                return;
            }
            if still && label.is_some() {
                self.label.insert(p.to_string(), label);
            }
            let row = self.row(p);
            if Some(row.tag.unwrap_or(row.price)) != self.label[p] {
                // 後の入荷で替わった札は、押し戻せない（表示には出る）
                self.stale.insert(p.to_string());
            }
        }
    }

    fn date(&mut self) -> String {
        self.day += 1;
        let first: chrono::NaiveDate = "2026-06-01".parse().unwrap();
        (first + TimeDelta::days(self.day)).to_string()
    }

    /// 棚卸しで数えて入れる。店の棚は変わらない
    pub fn count(&mut self, p: &str, value: i64) -> i64 {
        let date = self.date();
        self.count_on(p, value, &date)
    }

    fn count_on(&mut self, p: &str, value: i64, date: &str) -> i64 {
        let tx = self.conn.transaction().unwrap();
        let sql = "SELECT COALESCE(MAX(id), 0) FROM inventory_movements";
        let seen = tx.query_row(sql, [], |row| row.get(0)).unwrap();
        let id = insert_count(&tx, p, value, date, seen);
        recompute_stock(&tx, p).unwrap();
        tx.commit().unwrap();
        id
    }

    /// 仕入れ（正）か廃棄（負）を 1 件入れる。返すのは、記録の番号
    fn moved(&mut self, p: &str, quantity: i64) -> i64 {
        let date = self.date();
        self.moved_on(p, quantity, &date)
    }

    fn moved_on(&mut self, p: &str, quantity: i64, date: &str) -> i64 {
        let request = json!({
            "idempotency_key": uuid::Uuid::new_v4().to_string(),
            "receiving_date": date, "disposal_date": date, "count_answers": [],
            "items": [{"product_code": p, "quantity": quantity.abs(), "cost_price_centi": 300}],
        });
        if quantity > 0 {
            let request = serde_json::from_value(request).unwrap();
            create_receiving(&mut self.conn, request).unwrap().record_id
        } else {
            let request = serde_json::from_value(request).unwrap();
            create_disposal(&mut self.conn, request).unwrap().record_id
        }
    }

    /// 本当に売り切れた
    pub fn sell_out(&mut self, p: &str) {
        self.wrong.remove(p);
        self.stock.insert(p.to_string(), 0);
        self.label.insert(p.to_string(), None);
        self.count(p, 0);
    }

    /// 仕入れか、詰め替えで増えた。空の棚に入る品には、今の売価の札が付く
    pub fn restock(&mut self, p: &str) {
        let (row, wrong) = (self.row(p), self.wrong.contains(p));
        if self.stock[p] == 0 {
            let price = Some(row.price).filter(|price| *price > 0);
            self.label.insert(p.to_string(), price);
            self.marks.remove(p);
        }
        *self.stock.get_mut(p).unwrap() += 5;
        self.moved(p, 5);
        if wrong && row.most <= 0 && self.tagged(p) {
            // 0 と打ち間違えたまま仕入れを入れた（受け入れた穴）
            self.stale.insert(p.to_string());
        }
    }

    /// 札が在るか、在るかもしれない
    fn tagged(&self, p: &str) -> bool {
        self.label[p].is_some() || self.marks.contains_key(p)
    }

    /// 数を 0 と打ち間違えた、または廃棄を間違えて入れた
    pub fn mistake(&mut self, p: &str) {
        if self.stock[p] > 0 && self.wrong.insert(p.to_string()) {
            self.count(p, 0);
        }
    }

    /// 間違えて入れた廃棄。返すのは、記録の番号
    pub fn mistaken_disposal(&mut self, p: &str) -> i64 {
        self.wrong.insert(p.to_string());
        self.moved(p, -self.stock[p])
    }

    pub fn cancel_disposal(&mut self, p: &str, record: i64) {
        self.wrong.remove(p);
        cancel_inventory_record(&mut self.conn, ReferenceType::DisposalRecord, record).unwrap();
    }

    pub fn correct(&mut self, p: &str) {
        if self.wrong.remove(p) {
            self.count(p, self.stock[p]);
        }
    }

    /// 間違えて入れた仕入れを、すぐ取り消した
    pub fn ghost_receipt(&mut self, p: &str) {
        let record = self.moved(p, 5);
        cancel_inventory_record(&mut self.conn, ReferenceType::ReceivingRecord, record).unwrap();
        if self.wrong.contains(p) && self.tagged(p) {
            self.stale.insert(p.to_string());
        }
    }

    /// 棚に 1 個残るが、写しは 0、範囲は 0〜1
    pub fn doubt(&mut self, p: &str) {
        if self.stock[p] > 0 {
            self.wrong.remove(p);
            self.stock.insert(p.to_string(), 1);
            let date = self.date();
            self.count_on(p, 1, &date);
            self.moved_on(p, -1, &date);
            assert_eq!(self.row(p).most, 1, "範囲の上");
        }
    }

    pub fn shown(&mut self, p: &str) -> Option<Sides> {
        let mut asks = self.found().to_choose.into_iter();
        asks.find(|(code, _)| code == p).map(|(_, sides)| sides)
    }

    pub fn choose_now(&mut self, p: &str, side: Side) -> Result<(), BizError> {
        let shown = self.shown(p).expect("店が選ぶ物が在る");
        self.choose(p, side, &shown)
    }

    pub fn choose(&mut self, p: &str, side: Side, shown: &Sides) -> Result<(), BizError> {
        let (i, price) = (self.current(p), self.price(p));
        choose(&mut self.conn, p, side, shown)?;
        assert_eq!(shown.selling_price, price, "見せていない売価で決めた");
        let i = i.unwrap();
        let new = self.price(p);
        if new != price && self.wrong.contains(p) && self.label[p].is_some() {
            self.stale.insert(p.to_string());
        }
        self.first_label(p, price);
        for field in ASK {
            let grouped = shown.register.shared && ["name", "tax_rate"].contains(&field);
            if !grouped && get(&shown.app, field) != get(&shown.register, field) {
                let value = get(&shown.register, field);
                if get(&self.reg[&i].v, field) == value {
                    self.edits.remove(&(i.clone(), field));
                }
                self.agreed.insert((i.clone(), field), value);
            }
        }
        Ok(())
    }

    pub fn retry(&mut self, p: &str) -> Result<(), BizError> {
        let state = self.state(p);
        retry(&mut self.conn, p)?;
        if state.contains("unknown") || state.contains("gone") {
            self.allow.insert(p.to_string());
        }
        Ok(())
    }

    /// 店が答えた。この品はこの商品だ
    pub fn link(&mut self, i: &str, p: &str) -> Result<(), BizError> {
        link(&mut self.conn, i, p)?;
        self.owner.insert(i.to_string(), Some(p.to_string()));
        self.only.remove(i);
        Ok(())
    }

    pub fn unlink(&mut self, i: &str) -> Result<(), BizError> {
        let p = self.items()[i].product_code.clone();
        unlink(&mut self.conn, i)?;
        self.owner.insert(i.to_string(), None);
        self.only.insert(i.to_string());
        self.allow.extend(p.clone());
        self.was.insert(i.to_string(), p);
        Ok(())
    }

    /// 店の答え。この品は、アプリの商品とは別の物
    pub fn set_only(&mut self, i: &str) {
        set_register_only(&mut self.conn, i).unwrap();
        let p = self.owner.insert(i.to_string(), None).flatten();
        self.only.insert(i.to_string());
        self.allow.extend(p.clone());
        self.was.insert(i.to_string(), p);
    }

    pub fn backup(&self) -> Backup {
        (
            all_tables(&self.conn),
            self.asked.clone(),
            self.marks.clone(),
        )
    }

    fn pick_backup(&mut self) -> Backup {
        self.backups.choose(&mut self.rng).unwrap().clone()
    }

    /// 控えを戻し、`forget_base` を呼ぶ。在庫は、棚の本当の数に合わせる
    pub fn restore(&mut self, (old, asked, marks): &Backup) {
        self.conn
            .execute_batch("PRAGMA foreign_keys = OFF; BEGIN;")
            .unwrap();
        for (table, rows) in old {
            let sql = format!("DELETE FROM \"{table}\"");
            self.conn.execute(&sql, []).unwrap();
            let Some(columns) = rows.first().map(Vec::len) else {
                continue;
            };
            let marks = vec!["?"; columns].join(",");
            let sql = format!("INSERT INTO \"{table}\" VALUES ({marks})");
            let mut insert = self.conn.prepare_cached(&sql).unwrap();
            for row in rows {
                insert.execute(rusqlite::params_from_iter(row)).unwrap();
            }
        }
        self.conn
            .execute_batch("COMMIT; PRAGMA foreign_keys = ON;")
            .unwrap();
        let rows = self.rows();
        self.wrong.clear();
        self.last.clear();
        self.agreed.clear();
        self.asked.clone_from(asked);
        self.marks.clone_from(marks);
        self.pressed.clear();
        self.stale.clear();
        let items = self.items();
        self.twins
            .retain(|(i, p)| items.get(i).and_then(|item| item.product_code.as_ref()) == Some(p));
        for (i, sold) in &mut self.reg {
            sold.visible_at = sold.visible_at.min(self.now); // 出そろわないうちに戻す場合は、計画の「残る限界」
            if let Some(was) = self.was.get(i) {
                // 外す前に戻れば、結んであった商品の品
                let only = items.get(i).is_some_and(|item| item.register_only);
                self.owner.insert(i.clone(), was.clone().filter(|_| !only));
            }
            self.edits.extend(ASK.map(|field| (i.clone(), field)));
        }
        self.only = items
            .into_values()
            .filter(|item| item.register_only)
            .map(|item| item.external_id)
            .collect();
        for (p, _) in &rows {
            self.count(p, self.stock[p]);
        }
        for (p, row) in self.rows() {
            if self.marks.get(&p) == Some(&TAG_UNSURE) {
                self.label.insert(p.clone(), None);
            } else if self.stock[&p] > 0 && self.label[&p].is_none() {
                let price = Some(row.believed()).filter(|price| *price > 0);
                self.label.insert(p.clone(), price);
            }
            let other = self.label[&p].is_some_and(|label| label != row.believed());
            if other || row.mark != self.marks.get(&p).copied() {
                self.stale.insert(p);
            }
        }
        let tx = self.conn.transaction().unwrap();
        forget_base(&tx).unwrap();
        tx.commit().unwrap();
    }

    // ---- 確かめ

    /// 送り終えたはずの時に、レジ・現物の札・画面に出る物を照らす
    pub fn look_over(&mut self) {
        let states = self.states();
        self.look_over_shown(&states);
    }

    /// 画面に `states` が出ているとして照らす
    pub fn look_over_shown(&self, states: &States) {
        let (items, sends) = (self.items(), self.sends());
        for (p, row) in self.rows() {
            if self.stuck.contains_key(&p) || self.wrong.contains(&p) {
                continue;
            }
            let state = states.get(&p).cloned().unwrap_or_default();
            let shown = |any: &[&str]| any.iter().any(|what| state.contains(what));
            if self.stock[&p] > 0 && !self.stale.contains(&p) {
                let unsure = self.marks.get(&p) == Some(&TAG_UNSURE) && row.price > 0;
                let waits = self.label[&p].map_or(unsure, |label| label != row.price);
                assert_eq!(shown(&["tag"]), waits, "「値札がまだ」が札と合わない: {p}");
                let price = self.label[&p].unwrap_or(row.price);
                assert_eq!(row.believed(), price, "送る額が札と合わない: {p}");
            }
            let made = self
                .reg
                .iter()
                .any(|(i, sold)| sold.by_app && !sold.dead && self.owner[i].as_ref() == Some(&p));
            assert!(
                !shown(&["unknown"]) || shown(&["candidate"]) || !made,
                "在るのに「分からない」のまま: {p}"
            );
            let mut linked = items.values();
            let Some(item) =
                linked.find(|item| !item.gone && item.product_code.as_ref() == Some(&p))
            else {
                let said = shown(&["refused", "unknown", "gone", "candidate", "zero"]);
                assert!(
                    row.disc || said,
                    "黙って落ちた: {p} {row:?} {:?}",
                    sends.get(&p)
                );
                continue;
            };
            let sold = &self.reg[&item.external_id];
            if sold.dead {
                let ghost = self.ghost.contains(&item.external_id);
                assert!(ghost, "消えた品を送れているとした: {p}");
                continue;
            }
            let facts = row.facts();
            // 店が選ぶのは、両方が同じだった最後の値から、レジの値が変わっている項目だけ
            let asked = |field: &'static str| {
                let agreed = self.agreed.get(&(item.external_id.clone(), field));
                shown(&["ask"])
                    && get(&sold.v, field) != get(&facts, field)
                    && agreed != Some(&get(&sold.v, field))
            };
            let said = |field: &'static str| match field {
                _ if shown(&["refused"]) => true,
                "sku" => asked("jan"),
                // ほかの項目の問いが在っても、0 円の表示漏れは見逃さない
                "price_yen" if row.believed() == 0 => shown(&["zero"]) || asked(field),
                _ => asked(field),
            };
            for field in FIELDS {
                let grouped = sold.v.shared && ["name", "tax_rate"].contains(&field);
                let same = get(&sold.v, field) == get(&facts, field);
                assert!(
                    same || grouped || said(field),
                    "違うのに出ない: {p} の {field}。レジ {:?}、店 {facts:?}",
                    sold.v
                );
            }
            let wrong_label = self.label[&p].is_some() && sold.v.price_yen != self.label[&p];
            assert!(
                !wrong_label || said("price_yen") || self.stale.contains(&p),
                "レジの額が札と違うのに出ない: {p}"
            );
        }
    }

    /// 開き直して、送り終えたはずの時に確かめる
    pub fn rest(&mut self) {
        self.now += 4 * MINUTE; // 遅れて出る物が、出そろう
        self.reopen();
        for p in std::mem::take(&mut self.wrong) {
            self.wrong.insert(p.clone());
            self.correct(&p);
        }
        self.settle(12);
        self.look_over();
    }

    /// 3 商品が失敗し続けている最中と、直った後に確かめる
    fn finish(&mut self) {
        self.busy = 0.0;
        self.rest();
        let products: Vec<String> = self.rows().into_iter().map(|(p, _)| p).collect();
        for p in products.choose_multiple(&mut self.rng, 3) {
            self.stuck
                .insert(p.clone(), *STUCK.choose(&mut self.rng).unwrap());
        }
        self.settle(60);
        self.look_over();
        self.stuck.clear();
        self.settle(30);
        self.look_over();
    }

    /// `minutes` 分。送る物も待つ物も無くなれば、時間だけを進める
    fn settle(&mut self, minutes: i64) {
        let end = self.now + minutes * 2 * MINUTE;
        while self.now < end {
            self.now += MINUTE;
            self.tick(true);
            if self.counts() == (0, 0) {
                self.now = end;
                self.tick(true);
            }
        }
    }

    // ---- 乱数

    /// 店の操作を混ぜて 45 回分。名前も番号も単位も同じで分けられない組の数を返す
    pub fn run(seed: u64) -> usize {
        let mut w = Self::seeded(seed);
        // 半分は、少ない商品に操作を集める
        (w.most, w.busy) = if seed % 2 == 1 { (12, 0.1) } else { (3, 0.3) };
        for _ in 0..45 {
            w.now += if w.rng.gen_bool(0.3) {
                w.rng.gen_range(0..MINUTE)
            } else {
                MINUTE
            };
            w.act();
            w.tick(false);
        }
        w.finish();
        w.twin_count
    }

    fn any<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        from.choose(&mut self.rng).cloned()
    }

    fn text(&mut self, texts: &[&'static str]) -> &'static str {
        texts.choose(&mut self.rng).unwrap()
    }

    /// 店がレジで直す
    fn random_edit(&mut self, i: &str, lag: i64) {
        let field = *ASK.choose(&mut self.rng).unwrap();
        let grouped = self.reg[i].v.shared && ["name", "tax_rate"].contains(&field);
        let field = if grouped && self.rng.gen_bool(0.5) {
            "price_yen"
        } else {
            field
        };
        let mut value = match field {
            "name" => json!(format!("s{}", self.now)),
            "price_yen" if self.rng.gen_bool(0.3) => Value::Null,
            "price_yen" => json!(1000 + self.now),
            "jan" => json!(number(&format!("S{}", self.now))),
            _ => json!([None, Some("10"), Some("8"), Some("0")]
                .choose(&mut self.rng)
                .unwrap()),
        };
        let before = self.reg[i].before.clone();
        if let (Some((before, _)), true) = (before, self.rng.gen_bool(0.3)) {
            value = get(&before, field); // 前の値へ戻す
        }
        self.shop_edit_late(i, field, value, lag);
    }

    /// 決めてから届くまでに、店がレジの側を直す
    fn poke(&mut self) {
        let live = self.live();
        let Some(i) = self.any(&live) else { return };
        if !self.rng.gen_bool(self.busy.max(0.01)) {
            return;
        }
        match self.rng.gen_range(0..10) {
            0..=2 => self.share(&i, !self.reg[&i].v.shared),
            3 => self.delete(&i, 0),
            _ => self.random_edit(&i, 0),
        }
    }

    /// 店の操作を 1 つ
    fn act(&mut self) {
        let products: Vec<String> = self.rows().into_iter().map(|(p, _)| p).collect();
        let live = self.live();
        let (at, now, lag) = (self.rng.gen_range(0..1000), self.now, self.lag());
        let (product, item) = (self.any(&products), self.any(&live));
        let Some(p) = product.filter(|_| at >= 130 || products.len() >= self.most) else {
            return self.random_product();
        };
        match at {
            0..=239 => {
                let price = self.any(&[0, 100, 200, 300, 300]).unwrap();
                self.reprice(&p, price);
            }
            240..=269 => {
                // 半分は、候補が出ている商品を直す
                let open = self.found().open_items.into_iter();
                let asked: Vec<String> = open.flat_map(|open| open.candidates).collect();
                let asked = self.any(&asked).filter(|_| self.rng.gen_bool(0.5));
                let p = asked.unwrap_or(p);
                let (head, tail) = (["", "", " ", "\u{3000}"], ["", "", " ", "\u{3000}"]);
                let name = format!("{}r{now}{}", self.text(&head), self.text(&tail));
                self.rename(&p, &name);
            }
            270..=289 => {
                let rates = [
                    ProductTaxRate::Rate10,
                    ProductTaxRate::Rate8,
                    ProductTaxRate::Rate0,
                ];
                let tax = self.any(&rates).unwrap();
                self.set_tax(&p, tax);
            }
            290..=339 => {
                let older = i64::from(self.rng.gen_bool(0.33));
                self.replace_as(&p, self.price(&p) + older);
            }
            340..=369 => {
                let pressed: Vec<String> = self.pressed.keys().cloned().collect();
                match self.any(&pressed) {
                    Some(p) if products.contains(&p) => self.undo(&p),
                    _ => {}
                }
            }
            370..=399 => self.sell_out(&p),
            400..=429 => self.restock(&p),
            430..=449 => self.mistake(&p),
            450..=469 => {
                let wrong: Vec<String> = self.wrong.iter().cloned().collect();
                if let Some(p) = self.any(&wrong) {
                    self.correct(&p);
                }
            }
            470..=474 => self.ghost_receipt(&p),
            475..=489 => self.doubt(&p),
            490..=509 => self.discontinue(&p),
            510..=529 => self.set_jan(&p, &format!("{p}-{now}")),
            530..=609 => {
                if let Some(i) = item {
                    self.random_edit(&i, lag);
                }
            }
            610..=619 => {
                if let Some(i) = item {
                    let shared = !self.reg[&i].v.shared;
                    self.change(&i, lag, |sold| sold.v.shared = shared);
                }
            }
            620..=644 => {
                if let Some(i) = item {
                    self.delete(&i, lag);
                }
            }
            645..=664 => self.random_hand_made(&p, lag),
            665..=674 => {
                // レジの画面で複製する。写るのは JAN だけ
                if let Some(i) = item {
                    let name = format!("写し{now}");
                    let copy = ItemValues {
                        name,
                        sku: None,
                        ..self.reg[&i].v.clone()
                    };
                    self.put(copy, None, None, false, lag);
                }
            }
            675..=729 => {
                for (p, sides) in self.found().to_choose {
                    self.screens.entry(p).or_insert(sides);
                }
                let open: Vec<String> = self.screens.keys().cloned().collect();
                if let Some(p) = self.any(&open).filter(|_| self.rng.gen_bool(0.7)) {
                    let shown = self.screens.remove(&p).unwrap();
                    if products.contains(&p) && self.current(&p).is_some() {
                        let side = self.any(&[Side::App, Side::Register]).unwrap();
                        let _ = self.choose(&p, side, &shown); // 見せた後に変われば断る
                    }
                }
            }
            730..=769 => {
                let state = self.states().remove(&p).unwrap_or_default();
                if ["unknown", "gone", "refused"]
                    .iter()
                    .any(|what| state.contains(what))
                {
                    self.retry(&p).unwrap();
                }
            }
            770..=799 => {
                let links = at < 790;
                let items = self.items().into_values().filter(|item| !item.gone);
                let mine: Vec<(String, String)> = items
                    .filter_map(|item| {
                        let owner = self.owner[&item.external_id].clone();
                        let p = if links {
                            owner.filter(|p| item.product_code.is_none() && products.contains(p))
                        } else {
                            item.product_code
                        };
                        Some((item.external_id, p?))
                    })
                    .collect();
                if let Some((i, p)) = self.any(&mine) {
                    let _ = if links {
                        self.link(&i, &p)
                    } else {
                        self.unlink(&i)
                    };
                }
            }
            800..=839 => {
                let backup = self.backup();
                self.backups.push(backup);
            }
            840..=869 => {
                if !self.backups.is_empty() {
                    let before = self.rows();
                    let old = self.pick_backup();
                    self.restore(&old);
                    self.lost = before.into_iter().collect();
                    for (p, _) in self.rows() {
                        self.lost.remove(&p);
                    }
                    self.screens.clear();
                }
            }
            870..=889 => {
                let lost = self.lost.keys().filter(|p| !products.contains(p));
                let lost: Vec<String> = lost.cloned().collect();
                if let Some(p) = self.any(&lost) {
                    self.enter_again(&p);
                }
            }
            890..=909 => {
                if self.stuck.is_empty() {
                    let how = self.any(&STUCK).unwrap();
                    self.stuck.insert(p, how);
                } else {
                    self.stuck.clear();
                }
            }
            910..=919 => {
                let skews = [0, 0, -720, 720, 5, -5, 3];
                self.skew = self.any(&skews).unwrap() * MINUTE;
            }
            920..=929 => self.now += self.any(&[3, 9, 600]).unwrap() * MINUTE,
            930..=944 => {
                let open = self.items().into_values().filter(|item| {
                    item.product_code.is_none() && !item.gone && !item.register_only
                });
                let open: Vec<String> = open.map(|item| item.external_id).collect();
                if let Some(i) = self.any(&open) {
                    self.set_only(&i);
                }
            }
            945..=964 => {
                // 店が税を消す。付いていた品の全部の、税の直しになる
                let tax = json!(self.text(&["10", "8"]));
                for i in &live {
                    if get(&self.reg[i].v, "tax_rate") == tax {
                        self.shop_edit(i, "tax_rate", Value::Null);
                    }
                }
            }
            965..=974 => self.reopen(),
            _ => {
                // 番号の無い手作りの品
                let facts = self.row(&p).facts();
                let v = ItemValues {
                    price_yen: Some(500),
                    jan: None,
                    sku: None,
                    ..facts
                };
                self.put(v, None, Some(&p), false, lag);
            }
        }
    }

    fn random_product(&mut self) {
        self.made += 1;
        let n = self.made;
        let name = if self.rng.gen_bool(0.1) {
            format!("!{n}")
        } else {
            format!("n{n}")
        };
        let price = if self.rng.gen_bool(0.3) {
            self.any(&[0, 100, 200, 300]).unwrap()
        } else {
            100 + n as i64
        };
        let own = format!("J{n}");
        let jan = self.any(&[None, Some(own.as_str()), Some("J-both")]);
        let stock = self.any(&[0, 5, 5]).unwrap();
        let tax = self.text(&["10", "8", "0"]);
        let meter = self.rng.gen_bool(0.15);
        self.add_as(
            &format!("P{n}"),
            &name,
            price,
            jan.unwrap(),
            stock,
            tax,
            meter,
        );
    }

    /// 店がレジで先に作る。JAN か単位が違えば、別の品
    fn random_hand_made(&mut self, p: &str, lag: i64) {
        let v = ItemValues {
            price_yen: Some(500),
            ..self.row(p).facts()
        };
        match self.rng.gen_range(0..10) {
            0..=3 => {
                self.put(v, None, Some(p), false, lag);
            }
            4..=5 => {
                let empty = v.jan.is_some() && self.rng.gen_bool(0.5);
                let jan = (!empty).then(|| number(&format!("T{}", self.now)));
                self.put(ItemValues { jan, ..v }, None, None, false, lag);
            }
            6..=7 => {
                let meter = !v.meter;
                self.put(ItemValues { meter, ..v }, None, None, false, lag);
            }
            _ => {}
        }
    }

    /// 復元で消えた商品を、同じキーで入れ直す。まれに、番号か単位が前と違う
    fn enter_again(&mut self, p: &str) {
        let before = self.lost.remove(p).unwrap();
        let mut row = Row {
            tag: None,
            mark: None,
            ..before.clone()
        };
        if self.rng.gen_bool(0.3) {
            row.jan = Some(number(&format!("R{}", self.now)));
        }
        if self.rng.gen_bool(0.2) {
            row.meter = !row.meter;
        }
        self.insert(p, &row);
        self.marks.remove(p);
        if self.label[p].is_some() && self.label[p] != Some(row.price) {
            self.stale.insert(p.to_string());
        }
        self.first_label(p, row.price);
    }
}
