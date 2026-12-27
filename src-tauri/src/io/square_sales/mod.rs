//! Square の会計を読み、会計の芯の型に直す（28、SPEC-SQR-D1〜D5。D-194 の L4b）
//!
//! 通信はしない。呼ぶ側が渡す関数に任せる。1 回分を最後まで読み終えたときだけ、記録と印を返す。

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;
mod translate;

use crate::io::register_document::{Age, RegisterDocument};
use crate::io::square_api::Request;
use chrono::{DateTime, Days, NaiveDate, SecondsFormat, TimeDelta, Utc};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// 重ねて読む幅と、古い範囲の 1 回分
const WEEK: TimeDelta = TimeDelta::days(7);
/// 番号のまとめ読みの、1 回の件数
const BATCH: usize = 100;

pub(crate) struct Shop<'a> {
    pub location: &'a str,
    /// これより前の会計は無いとみなす時刻（SPEC-SQR-D1）
    pub start: DateTime<Utc>,
    /// この回の読み始めの日。読めない日の幅だけに使う
    pub today: NaiveDate,
}

pub(crate) struct Reading {
    pub docs: Vec<RegisterDocument>,
    /// 読み終えた印。中身はこの module だけが読む
    pub mark: String,
    /// 読めない記録がある日の、始まり（`None` = 分からない）と終わり
    pub unreadable: Vec<Span>,
}

/// 応答が、知っている形でない。中身を持たない
#[derive(Debug)]
pub(crate) struct BadReply;

impl From<translate::Bad> for BadReply {
    fn from(_: translate::Bad) -> Self {
        Self
    }
}

type Span = (Option<NaiveDate>, NaiveDate);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Order,
    Payment,
    Refund,
}

impl Kind {
    /// 読む順。先に注文を読むので、読む間に済んだ会計は、支払いが指す注文を足せる
    const ALL: [Self; 3] = [Self::Order, Self::Payment, Self::Refund];

    /// 応答の一覧と、印の欄の名
    fn name(self) -> &'static str {
        match self {
            Self::Order => "orders",
            Self::Payment => "payments",
            Self::Refund => "refunds",
        }
    }
}

// ---- 読み終えた印

#[derive(Default)]
struct Mark {
    /// 種類ごとの、一覧で受け取った一番新しい更新時刻
    newest: BTreeMap<Kind, DateTime<Utc>>,
    /// 調べた古い範囲の先頭
    older: Option<DateTime<Utc>>,
    /// 読めなかった記録
    skipped: BTreeMap<(Kind, String), Skipped>,
}

struct Skipped {
    days: Span,
    /// 外した内容の新旧。このどれよりも古くない内容が読めれば、直ったとみなす
    ages: Vec<Age>,
}

impl Mark {
    /// 読めない印は、無いものとする
    fn parse(mark: &str) -> Option<Self> {
        let saved: Value = serde_json::from_str(mark).ok()?;
        let at = |name: &str| match &saved[name] {
            Value::Null => Some(None),
            at => instant(at).map(Some),
        };
        let day = |day: &Value| day.as_str()?.parse::<NaiveDate>().ok();
        let mut mark = Self {
            older: at("older")?,
            ..Self::default()
        };
        for kind in Kind::ALL {
            mark.newest.extend(at(kind.name())?.map(|at| (kind, at)));
        }
        for one in saved["skipped"].as_array()? {
            let kind = Kind::ALL.into_iter().find(|kind| one[0] == kind.name())?;
            let from = match &one[2] {
                Value::Null => None,
                from => Some(day(from)?),
            };
            let key = (kind, one[1].as_str()?.to_string());
            let ages = one[4].as_array()?.iter().map(|age| Age {
                settled: age[0].as_bool(),
                version: age[1].as_i64(),
                updated_at: instant(&age[2]),
            });
            let skipped = Skipped {
                days: (from, day(&one[3])?),
                ages: ages.collect(),
            };
            mark.skipped.insert(key, skipped);
        }
        Some(mark)
    }

    fn to_text(&self) -> String {
        let newest = |kind| self.newest.get(&kind).map(utc_text);
        let skipped = self.skipped.iter();
        let skipped = skipped.map(|((kind, id), Skipped { days, ages })| {
            let (from, to) = (days.0.map(|day| day.to_string()), days.1.to_string());
            let ages = ages.iter().map(|age| {
                let updated_at = age.updated_at.as_ref().map(utc_text);
                json!([age.settled, age.version, updated_at])
            });
            json!([kind.name(), id, from, to, ages.collect::<Vec<_>>()])
        });
        json!({
            "orders": newest(Kind::Order),
            "payments": newest(Kind::Payment),
            "refunds": newest(Kind::Refund),
            "older": self.older.as_ref().map(utc_text),
            "skipped": skipped.collect::<Vec<_>>(),
        })
        .to_string()
    }
}

fn instant(at: &Value) -> Option<DateTime<Utc>> {
    let at = DateTime::parse_from_rfc3339(at.as_str()?).ok()?;
    Some(at.with_timezone(&Utc))
}

fn utc_text(at: &DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// 日本の日付
fn jst_day(at: DateTime<Utc>) -> NaiveDate {
    (at.naive_utc() + TimeDelta::hours(9)).date()
}

// ---- 読む範囲（SPEC-SQR-D1）

/// 前に読み終えた所の 7 日前から先を読む
pub(crate) fn read_new<E: From<BadReply>>(
    call: &mut dyn FnMut(&Request) -> Result<Value, E>,
    shop: &Shop,
    mark: Option<&str>,
) -> Result<Reading, E> {
    let mut mark = mark.and_then(Mark::parse).unwrap_or_default();
    let mut rows = Vec::new();
    for kind in Kind::ALL {
        let newest = mark.newest.get(&kind);
        let from = newest.map_or(shop.start, |at| shop.start.max(*at - WEEK));
        for row in list(call, shop, kind, from, None)? {
            if let Some(at) = instant(&row["updated_at"]) {
                let newest = mark.newest.entry(kind).or_insert(at);
                *newest = at.max(*newest);
            }
            rows.push((kind, row));
        }
    }
    finish(call, shop, mark, rows)
}

/// 7 日分の古い範囲を 1 つ読む。古い範囲が無ければ `None`
pub(crate) fn read_older<E: From<BadReply>>(
    call: &mut dyn FnMut(&Request) -> Result<Value, E>,
    shop: &Shop,
    mark: &str,
) -> Result<Option<Reading>, E> {
    let Some(mut mark) = Mark::parse(mark) else {
        return Ok(None);
    };
    // 一番古い印から始めると、どちらの関数も読まない範囲ができる
    let newest = mark.newest.values().max().map(|at| *at - WEEK);
    let before = mark.older.filter(|at| *at > shop.start).or(newest);
    let Some(to) = before.filter(|at| *at > shop.start) else {
        return Ok(None);
    };
    let from = shop.start.max(to - WEEK);
    let mut rows = Vec::new();
    for kind in Kind::ALL {
        let found = list(call, shop, kind, from, Some(to))?;
        rows.extend(found.into_iter().map(|row| (kind, row)));
    }
    mark.older = (from > shop.start).then_some(from);
    finish(call, shop, mark, rows).map(Some)
}

/// 更新時刻が `from` から `to` までの、全ページ。境の時刻も入る
fn list<E: From<BadReply>>(
    call: &mut dyn FnMut(&Request) -> Result<Value, E>,
    shop: &Shop,
    kind: Kind,
    from: DateTime<Utc>,
    to: Option<DateTime<Utc>>,
) -> Result<Vec<Value>, E> {
    let mut rows = Vec::new();
    let mut cursor = None;
    loop {
        let reply = call(&page(shop, kind, from, to, cursor))?;
        let (found, next) = opened(&reply, kind, shop)?;
        rows.extend(found);
        if next.is_none() {
            return Ok(rows);
        }
        cursor = next;
    }
}

fn page(
    shop: &Shop,
    kind: Kind,
    from: DateTime<Utc>,
    to: Option<DateTime<Utc>>,
    cursor: Option<String>,
) -> Request {
    let (from, to) = (utc_text(&from), to.as_ref().map(utc_text));
    let location = shop.location.to_string();
    let path = match kind {
        Kind::Order => {
            let mut body = json!({
                "location_ids": [location],
                "query": {
                    "filter": { "date_time_filter": { "updated_at": { "start_at": from } } },
                    "sort": { "sort_field": "UPDATED_AT", "sort_order": "ASC" },
                },
                "limit": 500,
            });
            if let Some(to) = to {
                body["query"]["filter"]["date_time_filter"]["updated_at"]["end_at"] = to.into();
            }
            if let Some(cursor) = cursor {
                body["cursor"] = cursor.into();
            }
            return post("/v2/orders/search", body);
        }
        Kind::Payment => "/v2/payments",
        Kind::Refund => "/v2/refunds",
    };
    let mut query = vec![
        ("location_id", location),
        ("begin_time", utc_text(&shop.start)),
        ("updated_at_begin_time", from),
        ("sort_field", "UPDATED_AT".to_string()),
        ("sort_order", "ASC".to_string()),
        ("limit", "100".to_string()),
    ];
    query.extend(to.map(|to| ("updated_at_end_time", to)));
    query.extend(cursor.map(|cursor| ("cursor", cursor)));
    Request {
        path,
        query,
        body: None,
    }
}

fn post(path: &'static str, body: Value) -> Request {
    Request {
        path,
        query: Vec::new(),
        body: Some(body),
    }
}

/// 応答の一覧と、続きの印。一覧の欄が無くても 0 件と読むのは、中身が何も無い応答だけ。続きの印は、欄が無いか空の文字なら終わり。
/// よその店舗の行は、ここだけで除く。残すと、自店の日計にも印にも入る
fn opened(
    reply: &Value,
    kind: Kind,
    shop: &Shop,
) -> Result<(Vec<Value>, Option<String>), BadReply> {
    if *reply == json!({}) {
        return Ok((Vec::new(), None));
    }
    if reply.get("errors").is_some() {
        return Err(BadReply);
    }
    let mut ours = Vec::new();
    for row in translate::need(reply, kind.name(), Value::as_array)? {
        translate::need(row, "id", translate::text)?;
        // 店舗の番号が文字でなければ、自店の行か分からない。無いか空の行は残す。注文なら、訳が読めない記録にする
        match translate::field(row, "location_id", Value::as_str)? {
            Some(other) if !other.is_empty() && other != shop.location => {}
            _ => ours.push(row.clone()),
        }
    }
    let next = translate::field(reply, "cursor", Value::as_str)?;
    let next = next.filter(|next| !next.is_empty()).map(str::to_string);
    Ok((ours, next))
}

fn id_of(row: &Value) -> &str {
    row["id"].as_str().unwrap_or_default()
}

// ---- 指す先の注文（SPEC-SQR-D2）

/// 支払いが指す会計か、返金が指す返品の注文
fn paid_order(kind: Kind, row: &Value) -> Option<String> {
    match kind {
        Kind::Order => None,
        Kind::Payment => translate::text(&row["order_id"]),
        Kind::Refund => translate::returning_sale(row).ok()?,
    }
}

/// 指す先の注文を足し、読めない記録を外して、1 回分にまとめる
fn finish<E: From<BadReply>>(
    call: &mut dyn FnMut(&Request) -> Result<Value, E>,
    shop: &Shop,
    mut mark: Mark,
    mut rows: Vec<(Kind, Value)>,
) -> Result<Reading, E> {
    let paid = rows.iter().filter_map(|(kind, row)| paid_order(*kind, row));
    let paid = paid.collect();
    add_orders(call, shop, &mut rows, paid)?;
    let orders = rows.iter().filter(|(kind, _)| *kind == Kind::Order);
    let returns = orders.filter_map(|(_, order)| order["returns"].as_array());
    let sources = returns.flatten().map(|back| &back["source_order_id"]);
    let sources = sources.filter_map(translate::text).collect();
    add_orders(call, shop, &mut rows, sources)?;
    let docs = sort_out(shop, &mut mark, &rows);
    Ok(Reading {
        docs,
        mark: mark.to_text(),
        unreadable: mark.skipped.into_values().map(|one| one.days).collect(),
    })
}

/// 完了した内容で受け取っていない注文だけを、番号で読んで足す。読んでも無ければ、無いままにする
fn add_orders<E: From<BadReply>>(
    call: &mut dyn FnMut(&Request) -> Result<Value, E>,
    shop: &Shop,
    rows: &mut Vec<(Kind, Value)>,
    mut wanted: BTreeSet<String>,
) -> Result<(), E> {
    for (kind, row) in rows.iter() {
        if *kind == Kind::Order && row["state"] == "COMPLETED" {
            wanted.remove(id_of(row));
        }
    }
    let wanted: Vec<_> = wanted.into_iter().collect();
    for ids in wanted.chunks(BATCH) {
        let body = json!({ "location_id": shop.location, "order_ids": ids });
        let reply = call(&post("/v2/orders/batch-retrieve", body))?;
        let (orders, _) = opened(&reply, Kind::Order, shop)?;
        rows.extend(orders.into_iter().map(|order| (Kind::Order, order)));
    }
    Ok(())
}

// ---- 読めない記録（SPEC-SQR-D4）

/// 訳せた記録を返し、訳せない記録を `mark.skipped` に残す
fn sort_out(shop: &Shop, mark: &mut Mark, rows: &[(Kind, Value)]) -> Vec<RegisterDocument> {
    let mut docs = Vec::new();
    for (kind, row) in rows {
        let key = (*kind, id_of(row).to_string());
        let age = translate::age(*kind, row);
        let doc = match *kind == Kind::Order && !in_scope(shop, row) {
            true => Ok(None),
            false => translate::document(*kind, &key.1, row).map(Some),
        };
        match (doc, mark.skipped.get_mut(&key)) {
            (Ok(doc), before) => {
                docs.extend(doc);
                if let Some(before) = before {
                    before.ages.retain(|skipped| age.is_older(skipped));
                    if before.ages.is_empty() {
                        mark.skipped.remove(&key);
                    }
                }
            }
            (Err(_), Some(before)) => {
                // 同じ会計の支払いが、この回の範囲に無いことがある。前に分かった日を狭めない
                let (from, to) = days_of(shop, *kind, row, rows);
                before.days = (from.min(before.days.0), to.max(before.days.1));
                if !before.ages.contains(&age) {
                    before.ages.push(age);
                }
            }
            (Err(field), None) => {
                tracing::warn!(kind = kind.name(), field, "読めない会計の記録を外した");
                let days = days_of(shop, *kind, row, rows);
                let ages = vec![age];
                mark.skipped.insert(key, Skipped { days, ages });
            }
        }
    }
    docs
}

/// `start` から後に閉じたか、まだ閉じていない注文
fn in_scope(shop: &Shop, order: &Value) -> bool {
    instant(&order["closed_at"]).is_none_or(|at| at >= shop.start)
}

/// 外した記録が入るはずの日の幅。オフラインの会計は、つないだ後の時刻で作られる（SPEC-REG-D5 の 3 日）
fn days_of(shop: &Shop, kind: Kind, row: &Value, rows: &[(Kind, Value)]) -> Span {
    let sale = match kind {
        Kind::Order => Some(id_of(row).to_string()),
        Kind::Payment | Kind::Refund => paid_order(kind, row),
    };
    let device_day = |(kind, other): &(Kind, Value)| {
        let same = *kind == Kind::Payment && sale.is_some() && paid_order(*kind, other) == sale;
        // 注文の番号も読めない支払いは、自分の端末の日だけを使う
        if !same && !std::ptr::eq(other, row) {
            return None;
        }
        match translate::offline(other) {
            Ok((true, at)) => instant(&at?.into()).map(jst_day),
            _ => None,
        }
    };
    let device_day = rows.iter().filter_map(device_day).min();
    let made = instant(&row["created_at"]).map(jst_day);
    let from = made.map(|made| {
        let day = made - Days::new(3);
        device_day.map_or(day, |device_day| device_day.min(day))
    });
    let updated = instant(&row["updated_at"]).map_or(shop.today, jst_day);
    (from, made.map_or(updated, |made| made.max(updated)))
}
