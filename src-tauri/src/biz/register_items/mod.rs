//! レジの商品との照合（37、SPEC-RITEM-D1〜D8。D-194 の L3a）
//!
//! 店の商品とレジの商品を結び、違いを求め、次に送る 1 つを選び、送った結果を受ける。`register_sync`（39）が呼ぶ。製品の動きからは、まだ呼ばない。
//! 通信と時計（L3b）・画面（L3c）は、この module の関数を使う側が持つ。

mod judge;
#[cfg(test)]
mod tests;

use crate::biz::product_service::{update_product_in, ProductUpdateRequest, TAG_FIRST, TAG_UNSURE};
use crate::biz::register_sales::{settle_open, ItemLinks};
use crate::biz::BizError;
use crate::db::product_repo::{
    self, ProductStockUnit, ProductTaxRate, ProductUpdates, RegisterProduct,
};
use crate::db::register_items_repo::{self as repo, ItemRow, SendRow};
use crate::db::{system_repo, DbConnection, DbError};
use crate::io::register_item::{Answer, ItemValues, RegisterItem, Sending, Step};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use judge::{judge, Base, Field};
use rusqlite::Transaction;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;

/// 新しく作る送信を出してよい時間（D5）。同じキーで品が増えないと確かめた 10 分から、時計のずれと届くまでの
/// 時間に 3 分を空けてある
const RESEND_WINDOW: TimeDelta = TimeDelta::minutes(7);

fn within(sent_at: DateTime<Utc>) -> RangeInclusive<DateTime<Utc>> {
    sent_at..=sent_at + RESEND_WINDOW
}

fn refused(message: &str) -> BizError {
    BizError::ValidationFailed(message.to_string())
}

/// 保存した値を読めない。中身を文に入れない
fn unreadable() -> BizError {
    DbError::QueryFailed("保存したレジの商品の記録を読めません".to_string()).into()
}

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, BizError> {
    serde_json::from_str(json).map_err(|_| unreadable())
}

fn json(value: &impl serde::Serialize) -> Result<String, BizError> {
    serde_json::to_string(value).map_err(|_| unreadable())
}

fn begin(conn: &mut DbConnection) -> Result<Transaction<'_>, BizError> {
    Ok(conn.transaction().map_err(DbError::from)?)
}

fn commit(tx: Transaction<'_>) -> Result<(), BizError> {
    Ok(tx.commit().map_err(DbError::from)?)
}

// ---- 店の商品の側の値

/// まだ貼ってある、前の売価の値札の額。負の印は額でない。在庫が無ければ、替える値札も無い（D3）
fn old_tag(product: &RegisterProduct) -> Option<i64> {
    product
        .old_tag_price
        .filter(|old| *old > 0 && product.most_stock > 0)
}

/// 「値札がまだ」。棚の札が分からない時も、今の売価の札はまだ貼っていない（D3）
fn tag_waits(product: &RegisterProduct) -> bool {
    let unsure = product.old_tag_price == Some(TAG_UNSURE) && product.selling_price > 0;
    old_tag(product).is_some() || (unsure && product.most_stock > 0)
}

/// レジにあるべき値（37「型」）
fn values_of(product: &RegisterProduct) -> ItemValues {
    ItemValues {
        name: product.name.trim().to_string(),
        price_yen: Some(old_tag(product).unwrap_or(product.selling_price)),
        tax_rate: Some(product.tax_rate.clone()),
        jan: product.jan_code.clone(),
        sku: product
            .instore_code
            .clone()
            .or_else(|| product.jan_code.clone()),
        meter: product.stock_unit == ProductStockUnit::M,
        shared: false,
    }
}

/// 個数の商品と m の商品を結ばない
fn same_meter(product: &RegisterProduct, values: &ItemValues) -> bool {
    (product.stock_unit == ProductStockUnit::M) == values.meter
}

// ---- 2 つの表と商品を読んだ物

#[derive(Debug, Clone, PartialEq)]
struct Item {
    product_code: Option<String>,
    mark: Option<String>,
    seen: ItemValues,
    base: Base,
    /// 候補になった商品。まだ結んでいない間だけ使う（D4）
    candidates: BTreeSet<String>,
    register_only: bool,
    gone: bool,
    remake: bool,
}

/// 送信が止まった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// 断られた
    Refused,
    /// レジに在るか分からない
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
struct Attempt {
    send_key: String,
    /// 直す相手の番号と、直す前に見ていた値。None なら新しく作る
    target: Option<(String, ItemValues)>,
    body: ItemValues,
    sent_at: DateTime<Utc>,
    tries: i64,
    tried_order: i64,
    /// None なら返事を待っている
    stopped: Option<Stopped>,
}

type Items = BTreeMap<String, Item>;
/// `product_code` → 送信
type Sends = BTreeMap<String, Attempt>;

struct Shelf {
    /// 登録の順
    products: Vec<RegisterProduct>,
    items: Items,
    sends: Sends,
    /// 読んだ時のまま。`save` が比べる
    loaded: (Items, Sends),
}

/// 全部か、番号の 1 件
fn load_items(conn: &DbConnection, external_id: Option<&str>) -> Result<Items, BizError> {
    let item = |row: ItemRow| {
        let item = Item {
            product_code: row.product_code,
            mark: row.mark,
            seen: parse(&row.seen)?,
            base: parse(&row.base)?,
            candidates: parse(&row.candidates)?,
            register_only: row.register_only,
            gone: row.gone,
            remake: row.remake,
        };
        Ok((row.external_id, item))
    };
    repo::list_items(conn, external_id)?
        .into_iter()
        .map(item)
        .collect()
}

fn load_sends(conn: &DbConnection) -> Result<Sends, BizError> {
    let attempt = |row: SendRow| {
        let attempt = Attempt {
            send_key: row.send_key,
            target: match (row.external_id, row.expected) {
                (Some(external_id), Some(expected)) => Some((external_id, parse(&expected)?)),
                _ => None,
            },
            body: parse(&row.body)?,
            sent_at: DateTime::parse_from_rfc3339(&row.sent_at)
                .map_err(|_| unreadable())?
                .with_timezone(&Utc),
            tries: row.tries,
            tried_order: row.tried_order,
            stopped: match row.stopped.as_deref() {
                None => None,
                Some("refused") => Some(Stopped::Refused),
                Some("unknown") => Some(Stopped::Unknown),
                Some(_) => return Err(unreadable()),
            },
        };
        Ok((row.product_code, attempt))
    };
    repo::list_sends(conn)?.into_iter().map(attempt).collect()
}

impl Shelf {
    fn load(conn: &DbConnection) -> Result<Self, BizError> {
        let products = product_repo::list_register_products(conn, None)?;
        Self::with(conn, products, load_items(conn, None)?)
    }

    /// 答えを受けるときの、その 1 件だけ。大量に送る間、1 回ごとに全部を読まない。商品は、`done` が足す
    fn load_one(conn: &DbConnection, external_id: &str) -> Result<Self, BizError> {
        Self::with(conn, Vec::new(), load_items(conn, Some(external_id))?)
    }

    fn with(
        conn: &DbConnection,
        products: Vec<RegisterProduct>,
        items: Items,
    ) -> Result<Self, BizError> {
        let sends = load_sends(conn)?;
        Ok(Self {
            products,
            loaded: (items.clone(), sends.clone()),
            items,
            sends,
        })
    }

    /// 前と違う行だけを書く
    fn save(&self, tx: &Transaction<'_>) -> Result<(), BizError> {
        let (items, sends) = &self.loaded;
        for product_code in sends.keys().filter(|code| !self.sends.contains_key(*code)) {
            repo::delete_send(tx, product_code)?;
        }
        for (product_code, attempt) in &self.sends {
            if sends.get(product_code) == Some(attempt) {
                continue;
            }
            let (external_id, expected) = match &attempt.target {
                Some((external_id, expected)) => (Some(external_id.clone()), Some(json(expected)?)),
                None => (None, None),
            };
            repo::save_send(
                tx,
                &SendRow {
                    product_code: product_code.clone(),
                    send_key: attempt.send_key.clone(),
                    external_id,
                    expected,
                    body: json(&attempt.body)?,
                    sent_at: attempt.sent_at.to_rfc3339_opts(SecondsFormat::AutoSi, true),
                    tries: attempt.tries,
                    tried_order: attempt.tried_order,
                    stopped: attempt.stopped.map(|stopped| match stopped {
                        Stopped::Refused => "refused".to_string(),
                        Stopped::Unknown => "unknown".to_string(),
                    }),
                },
            )?;
        }
        // 消えた品を先に書く。同じ商品を、消えた品から新しい品へ結び替えても、一意の索引に当たらない
        let mut changed: Vec<_> = self
            .items
            .iter()
            .filter(|(external_id, item)| items.get(*external_id) != Some(item))
            .collect();
        changed.sort_by_key(|(_, item)| !item.gone);
        for (external_id, item) in changed {
            repo::save_item(
                tx,
                &ItemRow {
                    external_id: external_id.clone(),
                    product_code: item.product_code.clone(),
                    mark: item.mark.clone(),
                    seen: json(&item.seen)?,
                    base: json(&item.base)?,
                    candidates: json(&item.candidates)?,
                    register_only: item.register_only,
                    gone: item.gone,
                    remake: item.remake,
                },
            )?;
        }
        Ok(())
    }

    /// 変わった行を書き、新しく結んだ物が在れば、先に読んだ会計を求め直す
    fn save_links(&self, tx: &Transaction<'_>, linked: bool) -> Result<(), BizError> {
        self.save(tx)?;
        if linked {
            settle_open(tx, &links(tx)?)?;
        }
        Ok(())
    }

    /// 店の商品とレジで同じ項目の `base` を進める（D2 の 1）
    fn agree(&mut self) {
        let products: HashMap<&str, &RegisterProduct> = self
            .products
            .iter()
            .map(|product| (product.product_code.as_str(), product))
            .collect();
        for item in self.items.values_mut().filter(|item| !item.gone) {
            let product = item
                .product_code
                .as_deref()
                .and_then(|code| products.get(code));
            let Some(app) = product.map(|product| values_of(product)) else {
                continue;
            };
            for field in Field::ALL {
                if field.compared(&item.seen) && field.same(&app, &item.seen) {
                    item.base.insert(field.key().to_string(), field.of(&app));
                }
            }
        }
    }

    /// レジから受けた 1 件を写す。消えた品は、行の在る物だけに当てる
    fn saw(&mut self, item: RegisterItem) {
        let Some(values) = item.values else {
            if let Some(row) = self.items.get_mut(&item.external_id) {
                row.gone = true;
                self.sends.retain(|_, attempt| {
                    let target = attempt.target.as_ref();
                    target.is_none_or(|(external_id, _)| *external_id != item.external_id)
                });
            }
            return;
        };
        let row = self.items.entry(item.external_id).or_insert_with(|| Item {
            product_code: None,
            mark: None,
            seen: values.clone(),
            base: Base::new(),
            candidates: BTreeSet::new(),
            register_only: false,
            gone: false,
            remake: false,
        });
        row.mark = row.mark.take().or(item.mark);
        row.seen = values;
    }

    /// 別の商品に結んである品か。レジの番号は付け替えない（D4）
    fn is_taken(&self, item: &RegisterItem, product_code: &str) -> bool {
        let owner = self.items.get(&item.external_id);
        let owner = owner.and_then(|row| row.product_code.as_deref());
        owner.is_some_and(|owner| owner != product_code)
    }

    /// レジが受けた値を写す。送った項目は、返った値が送った値と同じときだけ、`base` を進める。新しく結んだか
    fn accept(&mut self, product_code: &str, attempt: &Attempt, item: RegisterItem) -> bool {
        let external_id = item.external_id.clone();
        self.saw(item);
        let Some(row) = self.items.get_mut(&external_id) else {
            return false;
        };
        let linked = row.product_code.is_none();
        row.product_code = Some(product_code.to_string());
        row.register_only = false;
        // 送った項目は、この後の決まりが優先する
        self.agree();
        let Some(row) = self.items.get_mut(&external_id) else {
            return false;
        };
        let body = &attempt.body;
        for field in Field::ALL {
            let before = attempt.target.as_ref().map(|(_, seen)| seen);
            if before.is_some_and(|seen| field.same(seen, body)) {
                continue;
            }
            if field.same(&row.seen, body) {
                row.base.insert(field.key().to_string(), field.of(body));
            } else {
                row.base.remove(field.key());
            }
        }
        if Field::Sku.same(&row.seen, body) {
            self.sends.remove(product_code);
        } else {
            // 店が選べない項目なので、止めないと同じ品を送り続ける
            self.stop(product_code);
        }
        linked
    }

    fn stop(&mut self, product_code: &str) {
        if let Some(attempt) = self.sends.get_mut(product_code) {
            attempt.stopped = Some(Stopped::Refused);
        }
    }

    /// 結ぶ。返事を待つ行か、止まった行は消す
    fn attach(&mut self, external_id: &str, product_code: &str) {
        self.sends.remove(product_code);
        if let Some(item) = self.items.get_mut(external_id) {
            item.product_code = Some(product_code.to_string());
            item.register_only = false;
            item.base = Base::new();
        }
    }

    /// まだ結んでいない品を、同じだと分かる商品に結ぶ（D4）。結んだ物が在るか
    fn join(&mut self) -> bool {
        let by_mark = View::new(self).links_by_mark();
        for (external_id, product_code) in &by_mark {
            self.attach(external_id, product_code);
        }
        let by_number = View::new(self).links_by_number();
        for (external_id, product_code) in &by_number {
            self.attach(external_id, product_code);
        }
        !by_mark.is_empty() || !by_number.is_empty()
    }

    /// 今の値で候補になる組を、品の行に書き足す（D4）。後で値が変わっても、店が答えるまで消さない
    fn add_candidates(&mut self) {
        let found = View::new(self).find_candidates();
        if found.is_empty() {
            return; // まだ結んでいない品が無い
        }
        for (external_id, product_codes) in found {
            if let Some(item) = self.items.get_mut(&external_id) {
                item.candidates.extend(product_codes);
            }
        }
        // 断られた作る送信は、送った値でも候補を探した後に消す。残すと、答えた後に送り直すかが、呼ぶ順で変わる
        let held = View::new(self).held;
        let held: HashSet<String> = held.into_iter().map(str::to_string).collect();
        self.sends.retain(|code, attempt| {
            let refused = attempt.target.is_none() && attempt.stopped == Some(Stopped::Refused);
            !(refused && held.contains(code))
        });
    }
}

/// 名前・JAN・m が同じかを比べる組。JAN が無ければ、代わりに店内コードと SKU を比べる
type Same<'a> = (&'a str, bool, bool, &'a str);

fn same_key<'a>(
    name: &'a str,
    meter: bool,
    jan: &'a Option<String>,
    code: &'a Option<String>,
) -> Option<Same<'a>> {
    let number = jan.as_deref().or(code.as_deref())?;
    Some((name, meter, jan.is_some(), number))
}

/// `Shelf` から求めた索引
struct View<'a> {
    shelf: &'a Shelf,
    products: HashMap<&'a str, &'a RegisterProduct>,
    /// 商品 → レジの今の品
    current: HashMap<&'a str, (&'a str, &'a Item)>,
    /// 消えた品が在り、「もう一度送る」の答えが無い商品
    lost: HashSet<&'a str>,
    /// 候補になっている商品。店が答えるまで作らない
    held: HashSet<&'a str>,
}

impl<'a> View<'a> {
    fn new(shelf: &'a Shelf) -> Self {
        let mut view = Self {
            shelf,
            products: HashMap::new(),
            current: HashMap::new(),
            lost: HashSet::new(),
            held: HashSet::new(),
        };
        for product in &shelf.products {
            view.products.insert(&product.product_code, product);
        }
        for (external_id, item) in &shelf.items {
            match &item.product_code {
                Some(code) if !item.gone => {
                    view.current.insert(code, (external_id, item));
                }
                Some(code) if !item.remake => {
                    view.lost.insert(code);
                }
                _ => {}
            }
        }
        let held = view.open().flat_map(|(_, item)| view.candidates(item));
        view.held = held.map(String::as_str).collect();
        view
    }

    /// 店が選ぶ候補の商品。ほかの品に結んだ商品は除く
    fn candidates(&self, item: &'a Item) -> impl Iterator<Item = &'a String> + '_ {
        let free = |code: &&String| !self.current.contains_key(code.as_str());
        item.candidates.iter().filter(free)
    }

    /// まだ結んでいない品
    fn open(&self) -> impl Iterator<Item = (&'a String, &'a Item)> {
        let open = |item: &Item| item.product_code.is_none() && !item.register_only && !item.gone;
        self.shelf.items.iter().filter(move |(_, item)| open(item))
    }

    /// 名前・番号・印のどれかが同じ商品。作る送信の行が在る商品は、送った値でも見る（D4 の 3）
    fn find_candidates(&self) -> Vec<(String, Vec<String>)> {
        if self.open().next().is_none() {
            return Vec::new(); // ふだんはこちら。全部の名前と番号の索引を作らない
        }
        let mut by_name: HashMap<&str, Vec<&'a str>> = HashMap::new();
        let mut by_number: HashMap<&str, Vec<&'a str>> = HashMap::new();
        let mut add = |code: &'a str, name: &'a str, numbers: [&'a Option<String>; 2]| {
            by_name.entry(name).or_default().push(code);
            for number in numbers.into_iter().flatten() {
                by_number.entry(number).or_default().push(code);
            }
        };
        for product in &self.shelf.products {
            let numbers = [&product.instore_code, &product.jan_code];
            add(&product.product_code, product.name.trim(), numbers);
        }
        for (code, attempt) in &self.shelf.sends {
            let body = &attempt.body;
            if attempt.target.is_none() {
                add(code, &body.name, [&body.sku, &body.jan]);
            }
        }
        self.open()
            .map(|(external_id, item)| {
                let marked = item.mark.as_deref();
                let marked = marked.and_then(|mark| self.products.get_key_value(mark));
                let numbers = [&item.seen.jan, &item.seen.sku].into_iter().flatten();
                let numbered = numbers.filter_map(|number| by_number.get(number.as_str()));
                let named = by_name.get(item.seen.name.as_str());
                let found = marked
                    .map(|(code, _)| *code)
                    .into_iter()
                    .chain(numbered.chain(named).flatten().copied())
                    .filter(|code| !self.current.contains_key(code))
                    .map(str::to_string)
                    .collect();
                (external_id.clone(), found)
            })
            .collect()
    }

    fn links_by_mark(&self) -> Vec<(String, String)> {
        let mut marked: HashMap<&str, Vec<(&String, &Item)>> = HashMap::new();
        for (external_id, item) in self.open() {
            if let Some(mark) = &item.mark {
                marked.entry(mark).or_default().push((external_id, item));
            }
        }
        let link = |(mark, items): (&str, Vec<(&String, &Item)>)| match items[..] {
            [(external_id, item)]
                if !self.current.contains_key(mark)
                    && same_meter(self.products.get(mark)?, &item.seen) =>
            {
                Some((external_id.clone(), mark.to_string()))
            }
            _ => None,
        };
        marked.into_iter().filter_map(link).collect()
    }

    /// 双方向に 1 つだけの組。レジの品が一度でも在った商品と、送信の行が在る商品は結ばない
    fn links_by_number(&self) -> Vec<(String, String)> {
        let mut products: HashMap<Same, Vec<&str>> = HashMap::new();
        for product in &self.shelf.products {
            let meter = product.stock_unit == ProductStockUnit::M;
            let (jan, code) = (&product.jan_code, &product.instore_code);
            if let Some(key) = same_key(product.name.trim(), meter, jan, code) {
                products.entry(key).or_default().push(&product.product_code);
            }
        }
        let mut items: HashMap<Same, Vec<(&String, &Item)>> = HashMap::new();
        for (external_id, item) in self.open() {
            let seen = &item.seen;
            if let Some(key) = same_key(&seen.name, seen.meter, &seen.jan, &seen.sku) {
                items.entry(key).or_default().push((external_id, item));
            }
        }
        let known: HashSet<&str> = self
            .shelf
            .items
            .values()
            .filter_map(|item| item.product_code.as_deref())
            .chain(self.shelf.sends.keys().map(String::as_str))
            .collect();
        let link = |(key, items): (Same, Vec<(&String, &Item)>)| {
            let ([(external_id, item)], [code]) = (&items[..], &products.get(&key)?[..]) else {
                return None;
            };
            (item.mark.is_none() && !known.contains(code))
                .then(|| (external_id.to_string(), code.to_string()))
        };
        items.into_iter().filter_map(link).collect()
    }

    /// 今送る値の全部。送る物が無ければ None
    fn want(&self, product: &RegisterProduct) -> Option<ItemValues> {
        let (app, code) = (values_of(product), product.product_code.as_str());
        if let Some((_, item)) = self.current.get(code) {
            return judge(&app, &item.seen, &item.base).body;
        }
        let ready = !product.is_discontinued
            && app.price_yen != Some(0)
            && !self.held.contains(code)
            && !self.lost.contains(code);
        ready.then_some(app)
    }

    /// 断られた後に送る値が変わったか、送る物が無くなり、もう効かない行
    fn is_stale(&self, product_code: &str, attempt: &Attempt) -> bool {
        attempt.stopped == Some(Stopped::Refused)
            && self
                .products
                .get(product_code)
                .and_then(|product| self.want(product))
                .as_ref()
                != Some(&attempt.body)
    }

    /// 次に送る商品（D5）。送る値が None なら、返事を待つ行をもう一度試す
    fn pick(&self) -> Option<(String, Option<ItemValues>)> {
        let sends = &self.shelf.sends;
        let fresh = |product: &&RegisterProduct| {
            let attempt = sends.get(&product.product_code);
            attempt.is_none_or(|attempt| self.is_stale(&product.product_code, attempt))
        };
        let start = |product: &RegisterProduct| {
            Some((product.product_code.clone(), Some(self.want(product)?)))
        };
        let on_register =
            |product: &&RegisterProduct| self.current.contains_key(product.product_code.as_str());
        let products = &self.shelf.products;
        let again = || {
            sends
                .iter()
                .filter(|(_, attempt)| attempt.stopped.is_none())
                .filter(|(code, attempt)| {
                    attempt.target.is_some() || !self.held.contains(code.as_str())
                })
                .min_by_key(|(_, attempt)| attempt.tried_order)
                .map(|(code, _)| (code.clone(), None))
        };
        products
            .iter()
            .filter(|product| on_register(product) && fresh(product))
            .find_map(start)
            .or_else(|| {
                let new = products.iter().rev();
                new.filter(|product| !on_register(product) && fresh(product))
                    .find_map(start)
            })
            .or_else(again)
    }
}

// ---- 読取りと送信

/// どこまで読んだかの印。None なら全部を読む
pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<String>, BizError> {
    Ok(system_repo::get_setting(conn, repo::ITEMS_READ_KEY)?)
}

/// 最後まで読み終えた 1 回分を、全部か無しで保存し、印を進める。
/// 読む間に印が変わっていれば（控えを戻したか、別の読取りが済んだ）、何も保存しない
pub(crate) fn read(
    conn: &mut DbConnection,
    items: Vec<RegisterItem>,
    read_to: &str,
    started: Option<&str>,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    if last_read(&tx)?.as_deref() != started {
        return Ok(());
    }
    let mut shelf = Shelf::load(&tx)?;
    for item in items {
        shelf.saw(item);
    }
    let linked = shelf.join();
    shelf.agree();
    shelf.add_candidates();
    shelf.save_links(&tx, linked)?;
    system_repo::upsert_setting(&tx, repo::ITEMS_READ_KEY, read_to)?;
    commit(tx)
}

/// 次に送る 1 つを選び、送信の行を保存してから返す（D5）
pub(crate) fn next(
    conn: &mut DbConnection,
    read_to: &str,
    now: DateTime<Utc>,
) -> Result<Option<Sending>, BizError> {
    let tx = begin(conn)?;
    if last_read(&tx)?.as_deref() != Some(read_to) {
        return Ok(None);
    }
    let mut shelf = Shelf::load(&tx)?;
    shelf.agree();
    shelf.add_candidates();
    for attempt in shelf.sends.values_mut() {
        let waits_to_create = attempt.target.is_none() && attempt.stopped.is_none();
        if waits_to_create && !within(attempt.sent_at).contains(&now) {
            attempt.stopped = Some(Stopped::Unknown);
        }
    }
    let view = View::new(&shelf);
    let picked = view.pick();
    let stale: Vec<String> = shelf
        .sends
        .iter()
        .filter(|(code, attempt)| view.is_stale(code, attempt))
        .map(|(code, _)| code.clone())
        .collect();
    let target = picked.as_ref().and_then(|(code, _)| {
        let (external_id, item) = view.current.get(code.as_str())?;
        Some((external_id.to_string(), item.seen.clone()))
    });
    for code in &stale {
        shelf.sends.remove(code);
    }
    let sending = picked.map(|(product_code, body)| {
        let last = shelf.sends.values().map(|attempt| attempt.tried_order);
        let tried_order = last.max().unwrap_or(0) + 1;
        let first = body.is_some();
        if let Some(body) = body {
            let attempt = Attempt {
                send_key: uuid::Uuid::new_v4().to_string(),
                target,
                body,
                sent_at: now,
                tries: 0,
                tried_order,
                stopped: None,
            };
            shelf.sends.insert(product_code.clone(), attempt);
        }
        let attempt = shelf.sends.get_mut(&product_code)?;
        attempt.tries += 1;
        attempt.tried_order = tried_order;
        let (step, within) = match attempt.target.clone() {
            None => (
                Step::Create(attempt.body.clone()),
                Some(within(attempt.sent_at)),
            ),
            Some((external_id, seen)) if first => {
                let body = attempt.body.clone();
                let step = Step::Update {
                    external_id,
                    seen,
                    body,
                };
                (step, None)
            }
            // 待つ間に送る値が変わっているかもしれないので、読んだ後に求め直す
            Some((external_id, _)) => (Step::Look { external_id }, None),
        };
        Some(Sending {
            send_key: attempt.send_key.clone(),
            product_code,
            step,
            within,
        })
    });
    shelf.save(&tx)?;
    commit(tx)?;
    Ok(sending.flatten())
}

/// 送った結果を受ける（D6）。返すのは、この回を続けてよいか
pub(crate) fn done(
    conn: &mut DbConnection,
    send_key: &str,
    answer: Answer,
) -> Result<bool, BizError> {
    let tx = begin(conn)?;
    let external_id = match &answer {
        Answer::Accepted(item) | Answer::NotWritten(item) => item.external_id.as_str(),
        _ => "",
    };
    let mut shelf = Shelf::load_one(&tx, external_id)?;
    let waiting = shelf
        .sends
        .iter()
        .find(|(_, attempt)| attempt.send_key == send_key && attempt.stopped.is_none());
    let Some((product_code, attempt)) =
        waiting.map(|(code, attempt)| (code.clone(), attempt.clone()))
    else {
        return Ok(false);
    };
    // 新しく作る送信の 2 回目からは、前の回が届いたかもしれない
    let surely_not_written = attempt.target.is_some() || attempt.tries == 1;
    let not_sent = answer == Answer::NotSent;
    // 一致の記録を次の `next` に任せると、その前に回が終わったときに忘れる
    shelf.products = product_repo::list_register_products(&tx, Some(&product_code))?;
    let mut linked = false;
    match answer {
        Answer::Accepted(item)
            if item.values.is_some() && !shelf.is_taken(&item, &product_code) =>
        {
            linked = shelf.accept(&product_code, &attempt, item);
        }
        Answer::NotWritten(item) if attempt.target.is_some() => {
            shelf.saw(item);
            shelf.sends.remove(&product_code);
            shelf.agree();
        }
        Answer::Refused if surely_not_written => shelf.stop(&product_code),
        Answer::NotSent if surely_not_written => {
            shelf.sends.remove(&product_code);
        }
        _ => {}
    }
    shelf.save_links(&tx, linked)?;
    commit(tx)?;
    let waits = shelf.sends.get(&product_code);
    Ok(!not_sent && waits.is_none_or(|attempt| attempt.stopped.is_some()))
}

/// 控えを戻した後、次に全部を読み終えるまで送らない形にする（D8）。返事を待っていた作る送信は、在るか分からない
pub(crate) fn forget_base(tx: &Transaction<'_>) -> Result<(), BizError> {
    Ok(repo::forget(tx)?)
}

// ---- 画面に出す物

/// 店に見せる両側。`choose` へそのまま返す
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sides {
    pub app: ItemValues,
    pub selling_price: i64,
    pub register: ItemValues,
}

/// まだ結んでいない品と、候補の商品
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenItem {
    pub external_id: String,
    pub values: ItemValues,
    pub candidates: Vec<String>,
}

/// 商品は `product_code`、登録の順。どれも無ければ、画面は何も出さない
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Differences {
    pub open_items: Vec<OpenItem>,
    /// 店が選ぶ商品
    pub to_choose: Vec<(String, Sides)>,
    pub stopped: Vec<(String, Stopped)>,
    /// レジに無い商品
    pub gone: Vec<String>,
    /// 送る売価が 0 円なので送っていない商品
    pub zero_price: Vec<String>,
    /// これから送る商品の数
    pub unsent: usize,
    /// 返事を待つ商品の数
    pub waiting: usize,
    /// 「値札がまだ」の商品の数
    pub old_tags: usize,
}

/// レジの商品の番号 → `product_code`。消えた品も入れる
pub(crate) fn links(conn: &DbConnection) -> Result<ItemLinks, BizError> {
    Ok(repo::list_links(conn)?)
}

/// 画面に出す物。新しい候補を保存する。画面に出した候補が、次に読む前の直しで消えると、もう 1 つ作る（D4）
pub(crate) fn differences(conn: &mut DbConnection) -> Result<Differences, BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    shelf.add_candidates();
    shelf.save(&tx)?;
    commit(tx)?;
    let view = View::new(&shelf);
    let mut found = Differences::default();
    for (external_id, item) in view.open() {
        found.open_items.push(OpenItem {
            external_id: external_id.clone(),
            values: item.seen.clone(),
            candidates: view.candidates(item).cloned().collect(),
        });
    }
    for product in &shelf.products {
        let code = &product.product_code;
        let (app, body) = (values_of(product), view.want(product));
        let attempt = shelf.sends.get(code);
        let stopped = attempt.and_then(|attempt| attempt.stopped);
        // 断られた後に送る値を直せば、もう止まっていない
        let edited = attempt.map(|attempt| &attempt.body) != body.as_ref();
        if let Some(stopped) = stopped.filter(|stopped| *stopped == Stopped::Unknown || !edited) {
            found.stopped.push((code.clone(), stopped));
        }
        let free = attempt.is_none() || stopped == Some(Stopped::Refused) && edited;
        found.unsent += usize::from(free && body.is_some());
        found.waiting += usize::from(attempt.is_some() && stopped.is_none());
        found.old_tags += usize::from(tag_waits(product));
        let zero = match view.current.get(code.as_str()) {
            Some((_, item)) => {
                let verdict = judge(&app, &item.seen, &item.base);
                if !verdict.ask.is_empty() {
                    let sides = sides_of(product, item);
                    found.to_choose.push((code.clone(), sides));
                }
                verdict.zero
            }
            None => {
                if view.lost.contains(code.as_str()) && !product.is_discontinued {
                    found.gone.push(code.clone());
                }
                app.price_yen == Some(0) && !product.is_discontinued
            }
        };
        if zero {
            found.zero_price.push(code.clone());
        }
    }
    Ok(found)
}

fn sides_of(product: &RegisterProduct, item: &Item) -> Sides {
    Sides {
        app: values_of(product),
        selling_price: product.selling_price,
        register: item.seen.clone(),
    }
}

// ---- 店の答え

/// 店が、レジの品を商品に結ぶ
pub(crate) fn link(
    conn: &mut DbConnection,
    external_id: &str,
    product_code: &str,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    let view = View::new(&shelf);
    let item = shelf.items.get(external_id).ok_or_else(no_item)?;
    let product = view.products.get(product_code).ok_or_else(no_product)?;
    if item.product_code.is_some() || view.current.contains_key(product_code) {
        return Err(refused(
            "もう結んであります。画面を開き直して、もう一度確かめてください",
        ));
    }
    if item.gone {
        // 結ぶと外せず、後で届いた会計が、この商品に付く
        return Err(refused(
            "レジで消えた商品なので、結べません。画面を開き直して、もう一度確かめてください",
        ));
    }
    if !same_meter(product, &item.seen) {
        return Err(refused(
            "個数で売る商品と m で売る商品は、同じ商品にできません",
        ));
    }
    if is_waiting(&shelf, product_code) {
        return Err(waiting());
    }
    shelf.attach(external_id, product_code);
    shelf.save_links(&tx, true)?;
    commit(tx)
}

/// 間違えて結んだ品を外し、レジだけの品にする
pub(crate) fn unlink(conn: &mut DbConnection, external_id: &str) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    let item = shelf.items.get(external_id).ok_or_else(no_item)?;
    let product_code = item.product_code.clone().ok_or_else(no_product)?;
    if item.gone {
        // 通すと、作り直した送信の行まで消え、届いていた品をもう 1 つ作る
        return Err(refused(
            "レジに無い品なので、外せません。もう一度作るなら、「もう一度送る」を押してください",
        ));
    }
    if is_waiting(&shelf, &product_code) {
        return Err(waiting());
    }
    if repo::is_item_sold(&tx, external_id)? {
        return Err(refused("この商品で会計した記録があるので、外せません"));
    }
    shelf.sends.remove(&product_code);
    if let Some(item) = shelf.items.get_mut(external_id) {
        item.product_code = None;
        item.register_only = true;
    }
    shelf.save(&tx)?;
    commit(tx)
}

/// 店が「レジだけに置く」と答える。やめるときは、商品に結ぶ
pub(crate) fn set_register_only(
    conn: &mut DbConnection,
    external_id: &str,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    let item = shelf.items.get_mut(external_id).ok_or_else(no_item)?;
    if item.product_code.is_some() {
        return Err(refused("店の商品に結んであります。先に外してください"));
    }
    item.register_only = true;
    shelf.save(&tx)?;
    commit(tx)
}

/// 店が選んだ側
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    App,
    Register,
}

/// 店が選ぶ項目の全部に、1 つの答えを当てる（D7）
pub(crate) fn choose(
    conn: &mut DbConnection,
    product_code: &str,
    side: Side,
    shown: &Sides,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    let view = View::new(&shelf);
    let product = view.products.get(product_code).ok_or_else(no_product)?;
    let (external_id, item) = view.current.get(product_code).ok_or_else(no_item)?;
    let (external_id, seen) = (external_id.to_string(), &item.seen);
    let ask = judge(&shown.app, seen, &item.base).ask;
    // 選ぶ項目がもう無いのも、見せた画面が古い
    if sides_of(product, item) != *shown || ask.is_empty() {
        return Err(refused(
            "見ている間に値が変わりました。もう一度確かめてください",
        ));
    }
    if side == Side::Register {
        take_register_values(&tx, product_code, &ask, seen)?;
    }
    if let Some(item) = shelf.items.get_mut(&external_id) {
        for field in ask {
            let value = field.of(&item.seen);
            item.base.insert(field.key().to_string(), value);
        }
    }
    shelf.save(&tx)?;
    commit(tx)
}

/// 店が選ぶ項目を、商品の変更と同じ検査と記録を通して、レジの値に直す
fn take_register_values(
    tx: &Transaction<'_>,
    product_code: &str,
    ask: &[Field],
    seen: &ItemValues,
) -> Result<(), BizError> {
    let mut request = ProductUpdateRequest::default();
    for field in ask {
        match field {
            Field::Name => request.name = Some(seen.name.clone()),
            // 商品の変更では、空は「変えない」になる。通すと、アプリの値を書き戻す
            Field::Price if seen.price_yen.is_none() => {
                return Err(refused(
                    "レジの売価が空なので、レジに合わせられません。アプリに合わせてください",
                ));
            }
            Field::Price => request.selling_price = seen.price_yen,
            Field::Tax => {
                let rates = [
                    ProductTaxRate::Rate10,
                    ProductTaxRate::Rate8,
                    ProductTaxRate::Rate0,
                ];
                let rate = rates
                    .into_iter()
                    .find(|rate| seen.tax_rate.as_deref() == Some(rate.as_str()));
                request.tax_rate = Some(rate.ok_or_else(|| {
                    refused(
                        "レジの税が 10%・8%・0% のどれでもないので、レジに合わせられません。アプリに合わせてください",
                    )
                })?);
            }
            Field::Jan => request.jan_code = Some(seen.jan.clone()),
            Field::Sku => {}
        }
    }
    match update_product_in(tx, product_code, &request) {
        Err(BizError::JanCandidates { .. }) => Err(refused(
            "レジの JAN と同じ JAN の商品が、ほかにあります。商品の画面で JAN を直してください",
        )),
        result => result.map(|_| ()),
    }
}

/// 「もう一度送る」。止めた行を消し、消えた品の代わりを作ってよいことにする
pub(crate) fn retry(conn: &mut DbConnection, product_code: &str) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let mut shelf = Shelf::load(&tx)?;
    let stopped = shelf.sends.get(product_code);
    if stopped.is_some_and(|attempt| attempt.stopped.is_some()) {
        shelf.sends.remove(product_code);
    }
    for item in shelf.items.values_mut() {
        if item.gone && item.product_code.as_deref() == Some(product_code) {
            item.remake = true;
        }
    }
    shelf.save(&tx)?;
    commit(tx)
}

fn no_item() -> BizError {
    BizError::NotFound("レジの商品が見つかりません".to_string())
}

fn no_product() -> BizError {
    BizError::NotFound("商品が見つかりません".to_string())
}

fn waiting() -> BizError {
    refused("この商品はレジへ送っている途中です。少し待ってから、もう一度押してください")
}

fn is_waiting(shelf: &Shelf, product_code: &str) -> bool {
    let attempt = shelf.sends.get(product_code);
    attempt.is_some_and(|attempt| attempt.stopped.is_none())
}

// ---- 値札（D3）

fn find_product(conn: &DbConnection, product_code: &str) -> Result<RegisterProduct, BizError> {
    let products = product_repo::list_register_products(conn, Some(product_code))?;
    products.into_iter().next().ok_or_else(no_product)
}

fn set_old_tag(
    tx: &Transaction<'_>,
    product_code: &str,
    price: Option<i64>,
) -> Result<(), BizError> {
    let updates = ProductUpdates {
        old_tag_price: Some(price),
        ..Default::default()
    };
    product_repo::update_product(tx, product_code, &updates)?;
    Ok(())
}

/// 値札を今の売価の物に替えた。返すのは、消した前の額か `TAG_UNSURE` で、取り消すときに渡す。
/// 額とは限らないので、画面に額として出さない
pub(crate) fn tag_replaced(
    conn: &mut DbConnection,
    product_code: &str,
    shown_price: i64,
) -> Result<Option<i64>, BizError> {
    let tx = begin(conn)?;
    let product = find_product(&tx, product_code)?;
    if product.selling_price != shown_price {
        return Err(refused("売価が変わりました。もう一度確かめてください"));
    }
    if product.old_tag_price.is_some() {
        set_old_tag(&tx, product_code, None)?;
    }
    commit(tx)?;
    Ok(product.old_tag_price.filter(|old| *old != TAG_FIRST))
}

/// 「替えた」を取り消す。`selling_price` は、消したときの売価
pub(crate) fn undo_tag_replaced(
    conn: &mut DbConnection,
    product_code: &str,
    old_tag_price: i64,
    selling_price: i64,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let product = find_product(&tx, product_code)?;
    // 売価と同じ額と、`TAG_UNSURE` のほかの 0 以下は、`tag_replaced` が返さない
    let real = old_tag_price == TAG_UNSURE || old_tag_price > 0 && old_tag_price != selling_price;
    if product.selling_price != selling_price || product.old_tag_price.is_some() || !real {
        return Err(refused("売価が変わったので、取り消せません"));
    }
    set_old_tag(&tx, product_code, Some(old_tag_price))?;
    commit(tx)
}
