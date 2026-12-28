//! 試験だけが使う、合成の Square。検索に出るまでの遅れ・ページ・失敗を持つ。
//!
//! 記録の欄は、試し用アカウントを読んだ結果（2026-12-26、TD-1937）の名と型にそろえる。無い欄は欄ごと省く。
//! 訳が読まない欄には、読んだら気づける値（`よけい`・999 円・1999 年）を入れる。

use super::{BadReply, Request, Shop};
use crate::io::square_api::fake::{shops, status, Reply};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub(crate) const LOCATION: &str = "店";
pub(crate) const LOCATIONS: &str = "/v2/locations";
const PATHS: [&str; 5] = [
    LOCATIONS,
    "/v2/orders/search",
    "/v2/payments",
    "/v2/refunds",
    "/v2/orders/batch-retrieve",
];

pub(crate) fn utc(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// Square の書き方（ミリ秒まで）
fn written(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub(crate) fn shop(start: DateTime<Utc>) -> Shop<'static> {
    Shop {
        location: LOCATION,
        start,
        today: NaiveDate::from_ymd_opt(2027, 3, 31).unwrap(),
    }
}

// ---- 記録

pub(crate) fn money(yen: i64) -> Value {
    json!({ "amount": yen, "currency": "JPY" })
}

/// `base` に欄を重ねる。null を渡した欄は、欄ごと省く
pub(crate) fn with(mut base: Value, fields: Value) -> Value {
    let Value::Object(fields) = fields else {
        panic!("欄の組でない")
    };
    let record: &mut Map<_, _> = base.as_object_mut().unwrap();
    for (name, value) in fields {
        match value {
            Value::Null => record.remove(&name),
            value => record.insert(name, value),
        };
    }
    base
}

/// 渡した行。`item` が空なら、商品を選ばずに金額だけを打った行
pub(crate) fn line(uid: &str, item: &str, yen: i64) -> Value {
    let base = json!({
        "uid": uid,
        "item_type": "ITEM",
        "catalog_object_id": item,
        "catalog_version": 1,
        "name": "赤い糸",
        "variation_name": "通常",
        "quantity": "1",
        "base_price_money": money(999),
        "gross_sales_money": money(999),
        "variation_total_price_money": money(999),
        "total_tax_money": money(999),
        "total_service_charge_money": money(0),
        "total_card_surcharge_money": money(0),
        "total_discount_money": money(0),
        "total_money": money(yen),
    });
    match item {
        "" => with(
            base,
            json!({
                "item_type": "CUSTOM_AMOUNT",
                "catalog_object_id": null, "catalog_version": null,
                "name": null, "variation_name": null,
            }),
        ),
        _ => base,
    }
}

/// m で売る行
pub(crate) fn meter(line: Value, quantity: &str) -> Value {
    let unit = json!({
        "catalog_object_id": "よけい",
        "catalog_version": 1,
        "measurement_unit": { "length_unit": "METRIC_METER", "type": "TYPE_LENGTH" },
        "precision": 2,
    });
    with(line, json!({ "quantity": quantity, "quantity_unit": unit }))
}

/// 戻った行。`original` が空なら、元の行が分からない
pub(crate) fn back(uid: &str, item: &str, yen: i64, original: &str) -> Value {
    let original = (!original.is_empty()).then_some(original);
    with(
        line(uid, item, yen),
        json!({
            "source_line_item_uid": original,
            "gross_sales_money": null,
            "gross_return_money": money(999),
        }),
    )
}

/// 戻った行の組。`source` は元の会計
pub(crate) fn returns(uid: &str, source: &str, lines: Vec<Value>) -> Value {
    json!({
        "uid": uid,
        "source_order_id": source,
        "return_line_items": lines,
        "return_amounts": { "total_money": money(999) },
    })
}

/// `at` に作って閉じた会計。`lines` と `returns` は、空なら欄ごと省く
pub(crate) fn order(id: &str, at: DateTime<Utc>, lines: Vec<Value>, returns: Vec<Value>) -> Value {
    let some = |rows: Vec<Value>| (!rows.is_empty()).then_some(rows);
    // 会計の中の返金は、番号も状態の言葉も一覧と違う。訳は読まない
    let refunds = json!([{ "id": "よけい", "status": "APPROVED", "amount_money": money(999) }]);
    let refunds = (!returns.is_empty()).then_some(refunds);
    with(
        json!({
            "id": id,
            "location_id": LOCATION,
            "state": "COMPLETED",
            "version": 4,
            "created_at": written(at),
            "updated_at": written(at),
            "closed_at": written(at),
            "created_by_team_member_id": "よけい",
            "customer_id": "よけい",
            "ticket_name": "よけい",
            "source": {},
            "net_amounts": { "total_money": money(999) },
            "total_money": money(999),
        }),
        json!({ "line_items": some(lines), "returns": some(returns), "refunds": refunds }),
    )
}

/// まだ閉じていない会計にする
pub(crate) fn open(order: Value) -> Value {
    with(order, json!({ "state": "OPEN", "closed_at": null }))
}

/// `at` に作って成立した、現金の支払い
pub(crate) fn payment(id: &str, order: &str, yen: i64, at: DateTime<Utc>) -> Value {
    json!({
        "id": id,
        "order_id": order,
        "location_id": LOCATION,
        "status": "COMPLETED",
        "source_type": "CASH",
        "created_at": written(at),
        "updated_at": written(at),
        "amount_money": money(yen),
        "total_money": money(yen),
        "cash_details": { "buyer_supplied_money": money(999), "change_back_money": money(0) },
        "device_details": { "device_id": "よけい", "device_name": "よけい" },
        "customer_id": "よけい",
        "receipt_number": "よけい",
        "receipt_url": "よけい",
        "version_token": "よけい",
    })
}

/// 端末の時刻 `device_at` に、オフラインで受けた支払いにする
pub(crate) fn offline(payment: Value, device_at: &str) -> Value {
    let details =
        json!({ "client_created_at": device_at, "uploaded_at": "1999-01-01T00:00:00.000Z" });
    let fields = json!({ "is_offline_payment": true, "offline_payment_details": details });
    with(payment, fields)
}

/// `at` に作って成立した、現金の返金。`order` は返品の注文
pub(crate) fn refund(id: &str, order: &str, yen: i64, at: DateTime<Utc>) -> Value {
    json!({
        "id": id,
        "order_id": order,
        "payment_id": "よけい",
        "location_id": LOCATION,
        "status": "COMPLETED",
        "destination_type": "CASH",
        "created_at": written(at),
        "updated_at": written(at),
        "amount_money": money(yen),
        "reason": "よけい",
        "device_details": { "device_id": "よけい", "device_name": "よけい" },
    })
}

/// 商品券で払ったと分かった支払いにする
pub(crate) fn gift_card(payment: Value) -> Value {
    let details = json!({ "type": "OTHER_GIFT_CARD", "source": "よけい" });
    let fields = json!({
        "source_type": "EXTERNAL", "external_details": details, "cash_details": null,
    });
    with(payment, fields)
}

// ---- 合成の Square

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum List {
    Orders,
    Payments,
    Refunds,
}

/// 1 件の、ある時からの中身
#[derive(Clone)]
pub(crate) struct Version {
    /// 記録を作った時と、更新時刻（中身の欄が壊れていても、一覧はこれで選ぶ）
    made: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    /// この中身になった時。同じ更新時刻のまま中身が替わることがある
    from: DateTime<Utc>,
    /// 一覧に出る時。番号で読めば、待たずに出る
    listed: DateTime<Utc>,
    pub body: Value,
}

/// 読取りが途中で終わった理由
#[derive(Debug, PartialEq)]
pub(crate) enum Stop {
    /// 通信が切れた
    Cut,
    /// 応答が、知っている形でない
    Bad,
}

impl From<BadReply> for Stop {
    fn from(_: BadReply) -> Self {
        Self::Bad
    }
}

/// 届いた要求に答える前に、path と中身を見て呼ぶ。店の操作を起こすか、代わりの応答を返す
type Hook = Box<dyn FnMut(&mut Square, &str, &Value) -> Option<Reply> + Send>;

#[derive(Default)]
pub(crate) struct Square {
    pub records: BTreeMap<(List, String), Vec<Version>>,
    pub now: DateTime<Utc>,
    /// 1 ページの件数を、頼まれた数より小さくする
    pub page: Option<usize>,
    /// 何回目の通信で切るか。0 が次の 1 回
    pub cut: Option<usize>,
    /// 受けた要求（path と、query か body）
    pub asked: Vec<(&'static str, Value)>,
    /// よその店舗の行も、一覧に混ぜて返す
    pub mixed: bool,
    /// `serve` だけが呼ぶ
    pub hook: Option<Hook>,
}

impl Square {
    /// 欄の時刻のとおりに作られ、すぐ一覧に出る記録
    pub fn put(&mut self, list: List, body: Value) -> &mut Version {
        let at = |name: &str| utc(body[name].as_str().unwrap());
        let (made, updated) = (at("created_at"), at("updated_at"));
        let id = body["id"].as_str().unwrap().to_string();
        let versions = self.records.entry((list, id)).or_default();
        versions.push(Version {
            made,
            updated,
            from: updated,
            listed: updated,
            body,
        });
        versions.last_mut().unwrap()
    }

    /// 今、一覧に出ている記録
    pub fn listed(&self) -> Vec<((List, &str), &Version)> {
        let records = self.records.iter();
        let shown = records.filter_map(|((list, id), versions)| {
            let mut versions = versions.iter().rev();
            let version = versions.find(|version| version.listed <= self.now)?;
            Some(((*list, id.as_str()), version))
        });
        shown.collect()
    }

    pub fn call(&mut self, request: &Request) -> Result<Value, Stop> {
        let asked = request.body.clone().unwrap_or_else(|| {
            let query = request.query.iter();
            query.map(|(name, value)| (*name, value.as_str())).collect()
        });
        self.answer(request.path, request.body.is_none(), asked)
    }

    /// 偽の Square に届いた、要求の頭と中身に答える。店舗の一覧も返す
    pub fn serve(&mut self, request: &str) -> Reply {
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        let mut words = head.split(' ');
        let (method, target) = (words.next().unwrap(), words.next().unwrap());
        let url = reqwest::Url::parse(&format!("http://fake{target}")).unwrap();
        let asked = serde_json::from_str(body).unwrap_or_else(|_| {
            let query = url.query_pairs();
            query
                .map(|(name, value)| (name, value.into_owned()))
                .collect()
        });
        let hook = self.hook.take();
        let instead = hook.and_then(|mut hook| {
            let instead = hook(self, url.path(), &asked);
            self.hook.get_or_insert(hook);
            instead
        });
        let path = PATHS.into_iter().find(|path| *path == url.path()).unwrap();
        if path == LOCATIONS {
            self.asked.push((path, asked));
            self.now += TimeDelta::milliseconds(450);
            return instead.unwrap_or_else(|| shops(&[(LOCATION, "ACTIVE")]));
        }
        let answer = self.answer(path, method == "GET", asked).unwrap();
        instead.unwrap_or_else(|| status(200, answer.to_string()))
    }

    fn answer(&mut self, path: &'static str, get: bool, asked: Value) -> Result<Value, Stop> {
        self.asked.push((path, asked.clone()));
        match self.cut {
            Some(0) => {
                self.cut = None;
                return Err(Stop::Cut);
            }
            Some(left) => self.cut = Some(left - 1),
            None => {}
        }
        self.now += TimeDelta::milliseconds(450);
        Ok(match path {
            "/v2/orders/search" => {
                let updated = &asked["query"]["filter"]["date_time_filter"]["updated_at"];
                let at = |name: &str| updated[name].as_str().map(utc);
                let limit = asked["limit"].as_u64().unwrap();
                let cursor = asked["cursor"].as_str();
                self.page_of(
                    List::Orders,
                    at("start_at"),
                    at("end_at"),
                    None,
                    limit,
                    cursor,
                )
            }
            "/v2/payments" | "/v2/refunds" if get => {
                let at = |name: &str| asked[name].as_str().map(utc);
                let list = match path {
                    "/v2/payments" => List::Payments,
                    _ => List::Refunds,
                };
                let limit = asked["limit"].as_str().unwrap().parse().unwrap();
                let (from, to) = (at("updated_at_begin_time"), at("updated_at_end_time"));
                let cursor = asked["cursor"].as_str();
                self.page_of(list, from, to, at("begin_time"), limit, cursor)
            }
            "/v2/orders/batch-retrieve" => {
                let ids = asked["order_ids"].as_array().unwrap();
                assert!(ids.len() <= 100, "1 回に 100 件まで");
                let ids = ids.iter().map(|id| id.as_str().unwrap().to_string());
                let found = ids.filter_map(|id| {
                    let versions = self.records.get(&(List::Orders, id))?;
                    let mut versions = versions.iter().rev();
                    let version = versions.find(|version| version.from <= self.now)?;
                    Some(version.body.clone())
                });
                reply(List::Orders, found.collect(), None)
            }
            path => panic!("知らない要求: {path}"),
        })
    }

    fn page_of(
        &self,
        list: List,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        made_from: Option<DateTime<Utc>>,
        limit: u64,
        cursor: Option<&str>,
    ) -> Value {
        let mut rows = self.listed();
        rows.retain(|((of, _), version)| {
            *of == list
                && from.is_none_or(|from| version.updated >= from)
                && to.is_none_or(|to| version.updated <= to)
                && made_from.is_none_or(|from| version.made >= from)
                && (self.mixed
                    || matches!(
                        version.body["location_id"].as_str(),
                        None | Some("" | LOCATION)
                    ))
        });
        // 続きの印は、前のページの最後の行を指す。読む間に行が動いても、残りを飛ばさない
        let mut rows: Vec<_> = rows
            .into_iter()
            .map(|((_, id), version)| {
                let place = format!("{:015} {id}", version.updated.timestamp_millis());
                (place, &version.body)
            })
            .filter(|(place, _)| cursor.is_none_or(|cursor| place.as_str() > cursor))
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let limit = usize::try_from(limit).unwrap();
        let limit = self.page.map_or(limit, |page| page.min(limit));
        let next = (rows.len() > limit).then(|| rows[limit - 1].0.clone());
        rows.truncate(limit);
        let rows = rows.into_iter().map(|(_, body)| body.clone());
        reply(list, rows.collect(), next)
    }
}

/// 0 件なら、一覧の欄ごと無い
fn reply(list: List, rows: Vec<Value>, cursor: Option<String>) -> Value {
    let name = match list {
        List::Orders => "orders",
        List::Payments => "payments",
        List::Refunds => "refunds",
    };
    let rows = (!rows.is_empty()).then_some(rows);
    with(json!({}), json!({ name: rows, "cursor": cursor }))
}

impl Version {
    /// 更新時刻のままで、`from` から中身が替わったことにする
    pub fn changed_at(&mut self, from: DateTime<Utc>) -> &mut Self {
        (self.from, self.listed) = (from, from);
        self
    }

    /// 一覧に出るのを遅らせる
    pub fn late(&mut self, lag: TimeDelta) -> &mut Self {
        self.listed += lag;
        self
    }
}
