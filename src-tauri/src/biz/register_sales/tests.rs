//! 会計の芯の試験（34、SPEC-REG-D1〜D7）。データは全部合成で、アプリの型で組む。
//!
//! 結果は `Shop` の `totals`・`effects`・`open` が短い文にし、手で計算した文と比べる。

mod examples;
mod order;
mod reading;
mod rules;

use super::book::{sales_between, GroupTotal, SalesTotals};
use super::stock::{open_lines, sale_effects, DaySpan, LineKey};
use super::*;
use crate::db::migration::migrate;
use crate::db::product_repo::{insert_product, NewProduct};
use crate::db::test_support::{dump, new_product};
use crate::io::register_document::{
    LineBody, PaymentBody, PaymentMethod, RefundBody, RegisterUnit,
};
use std::collections::BTreeMap;

/// 会計の日の既定
const D: &str = "2026-12-22";

// ---- 記録を短く書く

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// 日本時間の日と時
fn at(day: &str, hour: u32) -> String {
    let jst = date(day).and_hms_opt(hour, 0, 0).unwrap();
    (jst - chrono::Duration::hours(9))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

fn some(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

/// 渡した行。`item` が空なら商品の番号が無い
fn out(line: &str, item: &str, yen: i64) -> LineBody {
    LineBody {
        line_id: line.to_string(),
        direction: Direction::HandedOver,
        original: None,
        item_id: some(item),
        name: "品".to_string(),
        jan: None,
        quantity: "1".to_string(),
        unit: RegisterUnit::Count,
        amount_yen: yen,
        discount_yen: 0,
    }
}

/// 戻った行。`original` は `会計/行` か、行が分からなければ `会計`
fn back(line: &str, item: &str, yen: i64, original: &str) -> LineBody {
    let (sale, original_line) = original.split_once('/').unwrap_or((original, ""));
    LineBody {
        direction: Direction::Returned,
        original: Some(OriginalLine {
            sale_id: sale.to_string(),
            line_id: some(original_line),
        }),
        ..out(line, item, yen)
    }
}

impl LineBody {
    fn count(self, quantity: &str) -> Self {
        Self {
            quantity: quantity.to_string(),
            ..self
        }
    }

    fn meter(self, quantity: &str) -> Self {
        Self {
            unit: RegisterUnit::Meter,
            ..self.count(quantity)
        }
    }

    fn discount(self, yen: i64) -> Self {
        Self {
            discount_yen: yen,
            ..self
        }
    }
}

/// その日の 12 時に完了した会計
fn sale(id: &str, day: &str, lines: Vec<LineBody>) -> RegisterDocument {
    RegisterDocument {
        external_id: id.to_string(),
        version: None,
        updated_at: at(day, 12),
        body: DocumentBody::Sale(SaleBody {
            state: SaleState::Completed,
            completed_at: Some(at(day, 12)),
            late_entry: false,
            lines,
        }),
    }
}

/// その日の 12 時に作って成立した、つながったままの現金の支払い
fn pay(id: &str, sale: &str, yen: i64, day: &str) -> RegisterDocument {
    RegisterDocument {
        external_id: id.to_string(),
        version: None,
        updated_at: at(day, 12),
        body: DocumentBody::Payment(PaymentBody {
            state: MoneyState::Settled,
            created_at: at(day, 12),
            sale_id: some(sale),
            amount_yen: yen,
            method: Some(PaymentMethod::Cash),
            offline: false,
            device_at: None,
        }),
    }
}

/// その日の 13 時に作って成立した、支払方法の分からない返金
fn refund(id: &str, sale: &str, yen: i64, day: &str) -> RegisterDocument {
    RegisterDocument {
        external_id: id.to_string(),
        version: None,
        updated_at: at(day, 13),
        body: DocumentBody::Refund(RefundBody {
            state: MoneyState::Settled,
            created_at: at(day, 13),
            sale_id: some(sale),
            amount_yen: yen,
            method: None,
        }),
    }
}

impl RegisterDocument {
    fn updated(self, day: &str, hour: u32) -> Self {
        Self {
            updated_at: at(day, hour),
            ..self
        }
    }

    fn version(self, version: i64) -> Self {
        Self {
            version: Some(version),
            ..self
        }
    }

    fn with_sale(mut self, edit: impl FnOnce(&mut SaleBody)) -> Self {
        match &mut self.body {
            DocumentBody::Sale(sale) => edit(sale),
            _ => panic!("会計でない"),
        }
        self
    }

    fn with_payment(mut self, edit: impl FnOnce(&mut PaymentBody)) -> Self {
        match &mut self.body {
            DocumentBody::Payment(payment) => edit(payment),
            _ => panic!("支払いでない"),
        }
        self
    }

    fn open(self) -> Self {
        self.with_sale(|sale| {
            sale.state = SaleState::Open;
            sale.completed_at = None;
        })
    }

    fn canceled(self) -> Self {
        self.with_sale(|sale| sale.state = SaleState::Canceled)
    }

    /// 紙から後で打った会計
    fn paper(self) -> Self {
        self.with_sale(|sale| sale.late_entry = true)
    }

    /// 支払いと返金の状態
    fn state(mut self, to: MoneyState) -> Self {
        match &mut self.body {
            DocumentBody::Payment(payment) => payment.state = to,
            DocumentBody::Refund(refund) => refund.state = to,
            DocumentBody::Sale(_) => panic!("お金でない"),
        }
        self
    }

    fn pending(self) -> Self {
        self.state(MoneyState::Pending)
    }

    fn failed(self) -> Self {
        self.state(MoneyState::Failed)
    }

    /// 支払いと返金の支払方法
    fn method(mut self, to: Option<PaymentMethod>) -> Self {
        match &mut self.body {
            DocumentBody::Payment(payment) => payment.method = to,
            DocumentBody::Refund(refund) => refund.method = to,
            DocumentBody::Sale(_) => panic!("お金でない"),
        }
        self
    }

    /// オフラインの支払い。`device_at` は端末の時刻
    fn offline(self, device_at: Option<String>) -> Self {
        self.with_payment(|payment| {
            payment.offline = true;
            payment.device_at = device_at;
        })
    }
}

/// 支払いを書いていない会計に、つながったまま受けた、方法の分からない支払いを足す
fn paid(mut docs: Vec<RegisterDocument>) -> Vec<RegisterDocument> {
    let mut last: BTreeMap<String, RegisterDocument> = BTreeMap::new();
    let mut listed = BTreeSet::new();
    for doc in &docs {
        match &doc.body {
            DocumentBody::Payment(payment) => listed.extend(payment.sale_id.clone()),
            DocumentBody::Sale(sale) if sale.state == SaleState::Completed => {
                let id = doc.external_id.clone();
                let newer = |kept: &RegisterDocument| {
                    (doc.version, &doc.updated_at) >= (kept.version, &kept.updated_at)
                };
                if last.get(&id).is_none_or(newer) {
                    last.insert(id, doc.clone());
                }
            }
            _ => {}
        }
    }
    for (id, doc) in last {
        let DocumentBody::Sale(sale) = &doc.body else {
            continue;
        };
        let signed = |line: &LineBody| match line.direction {
            Direction::HandedOver => line.amount_yen,
            Direction::Returned => -line.amount_yen,
        };
        let yen: i64 = sale.lines.iter().map(signed).sum();
        if yen > 0 && !listed.contains(&id) {
            let mut payment = pay(&format!("{id} の支払い"), &id, yen, D).method(None);
            if let (DocumentBody::Payment(payment), Some(at)) =
                (&mut payment.body, &sale.completed_at)
            {
                payment.created_at.clone_from(at);
            }
            docs.push(payment);
        }
    }
    docs
}

// ---- 店

/// 赤（部門 1、個）・青（部門 2、個）・生地（部門 3、m）・紐（部門 1、m）を登録した店。
/// 会計を入れるか答えるたびに、写しが、全部を求め直した結果と同じかを見る
struct Shop {
    conn: DbConnection,
    links: ItemLinks,
    answers: Vec<(String, i64)>,
    audits: u32,
}

const PRODUCTS: [(&str, &str, i64, &str); 4] = [
    ("RED", "赤", 1, "pcs"),
    ("BLUE", "青", 2, "pcs"),
    ("CLOTH", "生地", 3, "m"),
    ("STRING", "紐", 1, "m"),
];

const COPIES: [&str; 4] = ["sales", "sale_lines", "sale_moves", "sale_payments"];

type Rows = Vec<Vec<rusqlite::types::Value>>;

impl Shop {
    fn new() -> Self {
        let conn = DbConnection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate(&conn).unwrap();
        for (_, code, department_id, stock_unit) in PRODUCTS {
            let product = NewProduct {
                department_id,
                stock_unit: stock_unit.to_string(),
                ..new_product(code)
            };
            insert_product(&conn, &product).unwrap();
        }
        let links = PRODUCTS.map(|(item, code, _, _)| (item.to_string(), code.to_string()));
        Self {
            conn,
            links: links.into(),
            answers: Vec::new(),
            audits: 0,
        }
    }

    fn with(docs: Vec<RegisterDocument>) -> Self {
        let mut shop = Self::new();
        shop.read(paid(docs));
        shop
    }

    /// 会計と答えを全部消し、部門を初めに戻す（migration をやり直さないため）
    fn clear(&mut self) {
        self.conn
            .execute_batch(
                "DELETE FROM sale_moves; DELETE FROM sale_lines; DELETE FROM sale_payments;
                 DELETE FROM sales; DELETE FROM store_answers; DELETE FROM register_documents;
                 DELETE FROM app_settings WHERE key = 'register_last_read';",
            )
            .unwrap();
        for (_, code, department, _) in PRODUCTS {
            self.move_product(code, department);
        }
        self.answers.clear();
    }

    fn move_product(&self, code: &str, department: i64) {
        self.conn
            .execute(
                "UPDATE products SET department_id = ?1 WHERE product_code = ?2",
                (department, code),
            )
            .unwrap();
    }

    fn try_read(&mut self, docs: Vec<RegisterDocument>) -> Result<(), BizError> {
        let end = ReadEnd {
            mark: "H".to_string(),
            unreadable: Vec::new(),
            read_at: String::new(),
        };
        receive(&mut self.conn, docs, &end, &self.links)
    }

    /// 1 回の読取り
    fn read(&mut self, docs: Vec<RegisterDocument>) {
        self.try_read(docs).unwrap();
        self.audit();
    }

    fn try_answer(&mut self, target: &str, moves: &[(&str, i64)]) -> Result<i64, BizError> {
        let (sale, line) = target.split_once('/').unwrap();
        let line = LineKey {
            sale: sale.to_string(),
            line: line.to_string(),
        };
        let moves: Moves = moves.iter().map(|(p, n)| (p.to_string(), *n)).collect();
        let answer = answer_line(&mut self.conn, &line, &moves, &self.links)?;
        self.answers.push((target.to_string(), answer));
        Ok(answer)
    }

    /// 行（`会計/行`）への答え
    fn answer(&mut self, target: &str, moves: &[(&str, i64)]) {
        self.try_answer(target, moves).unwrap();
        self.audit();
    }

    /// 会計への日の答え
    fn moved_on(&mut self, sale: &str, day: &str) {
        let answer = answer_day(&mut self.conn, sale, date(day)).unwrap();
        self.answers.push((sale.to_string(), answer));
        self.audit();
    }

    /// 行か会計への、一番後の答えを取り消す
    fn withdraw(&mut self, target: &str) {
        let last = self.answers.iter().rposition(|(to, _)| to == target);
        let (_, answer) = self.answers.remove(last.unwrap());
        withdraw_answer(&mut self.conn, answer, &self.links).unwrap();
        self.audit();
    }

    fn copies(conn: &DbConnection) -> Vec<(&'static str, Rows)> {
        let rows = |table| dump(conn, &format!("SELECT * FROM {table} ORDER BY 1, 2, 3"));
        COPIES.map(|table| (table, rows(table))).into()
    }

    /// 直に関わる会計だけの求め直しと、全部の求め直しが同じか。支払いと返金の行は求め直しが触らないので、
    /// 原記録から別に作って比べる
    fn audit(&mut self) {
        self.audits += 1;
        let part = Self::copies(&self.conn);
        let sales = dump(
            &self.conn,
            "SELECT external_id FROM register_documents WHERE kind = 'sale'
             UNION SELECT sale_id FROM register_documents WHERE sale_id IS NOT NULL",
        );
        let sales = sales.into_iter().flatten().map(|id| match id {
            rusqlite::types::Value::Text(id) => id,
            other => panic!("{other:?}"),
        });
        let tx = self.conn.transaction().unwrap();
        settle(&tx, &sales.collect(), &self.links).unwrap();
        assert_eq!(part, Self::copies(&tx), "部分と全部の求め直しが違う");
        drop(tx);

        let written = "SELECT kind, external_id, sale_id, paid_on, method, method_name, amount_yen
            FROM sale_payments WHERE kind <> 'unlisted' ORDER BY 1, 2";
        let expected = "SELECT kind, external_id, money ->> 'sale_id',
                date(substr(money ->> 'created_at', 1, 19), '+9 hours'), -- 小数を渡すと丸めて翌日になりうる
                iif(json_type(money, '$.method') = 'object', 'other', money ->> 'method'),
                money ->> '$.method.other',
                iif(kind = 'refund', -1, 1) * (money ->> 'amount_yen')
            FROM (SELECT kind, external_id, body -> ('$.' || kind) AS money FROM register_documents)
            WHERE kind <> 'sale' AND money ->> 'state' = 'settled' AND money ->> 'amount_yen' > 0
            ORDER BY 1, 2";
        assert_eq!(
            dump(&self.conn, written),
            dump(&self.conn, expected),
            "支払いと返金"
        );
    }

    // ---- 結果を短い文にする

    /// 期間は `2026-12-31`（日）、`2026-12`（月）、`all`
    fn sum(&self, period: &str) -> SalesTotals {
        let (from, to) = match period.len() {
            10 => (date(period), date(period)),
            7 => {
                let first = date(&format!("{period}-01"));
                (first, first + chrono::Months::new(1) - chrono::Days::new(1))
            }
            _ => (date("2000-01-01"), date("2099-12-31")),
        };
        sales_between(&self.conn, from, to).unwrap()
    }

    fn totals(&self, period: &str) -> String {
        show_totals(&self.sum(period))
    }

    fn effects(&self) -> String {
        let effects = sale_effects(&self.conn, None).unwrap();
        let effects = effects.iter().map(|effect| {
            let lines: Vec<_> = effect.lines.iter().map(|line| line.line.as_str()).collect();
            format!(
                "{} {}{:+} {} [{}]",
                effect.sale,
                effect.product,
                effect.delta,
                show_span(effect.day),
                lines.join(",")
            )
        });
        effects.collect::<Vec<_>>().join(" / ")
    }

    fn open(&self) -> String {
        let open = open_lines(&self.conn).unwrap();
        let open = open.iter().map(|open| {
            let LineKey { sale, line } = &open.line;
            format!("{sale}/{line} {:?} {}", open.reason, show_span(open.day))
        });
        open.collect::<Vec<_>>().join(" / ")
    }

    /// 品ごとの在庫の増減の和
    fn stock(&self) -> String {
        let mut stock = BTreeMap::new();
        for effect in sale_effects(&self.conn, None).unwrap() {
            *stock.entry(effect.product).or_insert(0) += effect.delta;
        }
        let stock = stock.iter().filter(|(_, delta)| **delta != 0);
        stock
            .map(|(product, delta)| format!("{product}{delta:+}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 3 つの読取りの結果。`no` は着く順で変わるので出さない
    fn state(&self) -> [String; 3] {
        [self.totals("all"), self.effects(), self.open()]
    }
}

fn show_span(day: DaySpan) -> String {
    let short = |day: NaiveDate| day.format("%m-%d").to_string();
    match day.from {
        Some(from) if from == day.to => short(from),
        Some(from) => format!("{}~{}", short(from), short(day.to)),
        None => format!("?~{}", short(day.to)),
    }
}

/// 0 でない所だけを並べる（`計` はいつも出す）
fn show_totals(totals: &SalesTotals) -> String {
    let mut parts = vec![format!("計{}", totals.total_yen)];
    for method in &totals.methods {
        let name = match &method.method {
            None => "不明",
            Some(PaymentMethod::Cash) => "現金",
            Some(PaymentMethod::Card) => "カード",
            Some(PaymentMethod::Voucher) => "商品券",
            Some(PaymentMethod::Other(name)) => name,
        };
        let mut part = name.to_string();
        if method.received_yen != 0 {
            part += &format!("+{}", method.received_yen);
        }
        if method.refunded_yen != 0 {
            part += &format!("-{}", method.refunded_yen);
        }
        parts.push(part);
    }
    parts.extend(show_groups(&totals.products, ""));
    parts.extend(show_groups(&totals.departments, "部"));
    for (name, yen) in [("割引", totals.discount_yen), ("差", totals.gap_yen)] {
        if yen != 0 {
            parts.push(format!("{name}{yen}"));
        }
    }
    if totals.tentative_sales != 0 {
        parts.push(format!("仮{}件", totals.tentative_sales));
    }
    parts.join(" / ")
}

fn show_groups<K: ToString>(groups: &[GroupTotal<K>], prefix: &str) -> Vec<String> {
    let mut shown = Vec::new();
    for group in groups {
        let units = [
            (group.count_points, "", "個"),
            (group.length_cm, "", "cm"),
            (group.unmeasured_lines, "不明", ""),
        ];
        let units: String = units
            .iter()
            .filter(|(count, _, _)| *count != 0)
            .map(|(count, before, after)| format!(" {before}{count}{after}"))
            .collect();
        if group.amount_yen != 0 || !units.is_empty() {
            let key = group.key.as_ref().map_or("?".to_string(), K::to_string);
            shown.push(format!("{prefix}{key} {}円{units}", group.amount_yen));
        }
    }
    shown
}

/// 記録を、全部の順で 1 回の読取りに 1 件ずつ届け（書いていない支払いは先に入れる）、どの順でも `view` が `want` になるかを見る。同じ順でもう一度読んでも同じ。
/// 1 回目の後にも見るのは、読み直しが、初めに落とした内容を補って誤りを隠すからだ
fn in_every_order(
    shop: &mut Shop,
    before: &dyn Fn(&mut Shop),
    docs: &[RegisterDocument],
    view: &dyn Fn(&Shop) -> Vec<String>,
    want: &[&str],
) {
    let payments = &paid(docs.to_vec())[docs.len()..];
    for order in permutations(docs.len()) {
        shop.clear();
        before(shop);
        shop.read(payments.to_vec());
        for reading in ["初めて", "読み直し"] {
            for index in &order {
                shop.read(vec![docs[*index].clone()]);
            }
            assert_eq!(view(shop), want, "{reading} 届いた順: {order:?}");
        }
    }
}

fn permutations(count: usize) -> Vec<Vec<usize>> {
    if count == 0 {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for shorter in permutations(count - 1) {
        for place in 0..count {
            let mut order = shorter.clone();
            order.insert(place, count - 1);
            all.push(order);
        }
    }
    all
}
