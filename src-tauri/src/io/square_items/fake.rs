//! 版・再送のキー・検索の遅れ・ページ・失敗を持つ、偽の Square（試験だけ）
//!
//! 動きは、sandbox の試し（ADR の「Square の挙動」）と同じにする。正しい値は、製品の訳を使わずに読む。
//! 決まりが破れたら `broken` に残す。別の thread で動くので、panic は試験に届かない。

use super::{CallError, Request, Within};
use crate::io::register_item::ItemValues;
use crate::io::square_api::RefusedReason;
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) const LOCATION: &str = "L1";
pub(crate) const LOCATIONS: &str = "/v2/locations";
pub(crate) const SEARCH: &str = "/v2/catalog/search";
pub(crate) const RETRIEVE: &str = "/v2/catalog/batch-retrieve";
pub(crate) const WRITE: &str = "/v2/catalog/object";
/// 同じキーを見分けると確かめた時間。過ぎたら、別の物を作ると置く
const PROVEN: TimeDelta = TimeDelta::minutes(10);

/// 1 回の要求に起こす失敗
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fault {
    /// 届いて、返事だけを失う
    Lost,
    /// 届かず、返事も無い
    Gone,
    /// 何もせずに、この失敗を返す
    Refused(u16, &'static str),
    /// 届いて、代わりにこの応答を返す
    Instead(u16, &'static str),
}

/// 要求が届く前に呼ぶ。店の操作を起こすか、失敗を返す
type Hook = Box<dyn FnMut(&mut Square, &str, &Value) -> Option<Fault> + Send>;

struct Saved {
    object: Value,
    at: DateTime<Utc>,
    shown_at: DateTime<Utc>,
    /// 検索に出る前に、全部の読取りが返す物
    before: Option<(Value, DateTime<Utc>)>,
}

/// アプリが商品を書いた 1 回
#[derive(Debug, Clone)]
pub(crate) struct Written {
    pub external_id: String,
    pub mark: Option<String>,
    /// 作ったときは None
    pub before: Option<ItemValues>,
    pub after: ItemValues,
}

pub(crate) struct Square {
    /// 本当の時刻。要求のたびに進む
    pub now: DateTime<Utc>,
    /// この後に変える物が、検索に出るまで
    pub lag: TimeDelta,
    pub hook: Option<Hook>,
    /// 1 ページの件数の上限
    pub page: usize,
    pub received: Vec<(String, Value)>,
    pub written: Vec<Written>,
    pub broken: Vec<String>,
    /// もう 1 つ作ってよいと、店が答えた商品
    pub allowed: BTreeSet<String>,
    objects: BTreeMap<String, Saved>,
    versions: HashMap<(String, i64), Value>,
    keys: HashMap<String, (Value, Value, DateTime<Utc>)>,
    /// アプリが作った商品の番号 → 印
    by_app: BTreeMap<String, String>,
    serial: i64,
}

fn errors(code: &str) -> Value {
    json!({ "errors": [{ "category": "SYNTHETIC", "code": code, "detail": "合成の説明" }] })
}

fn deleted(object: &Value) -> bool {
    object["is_deleted"] == true
}

fn colors(item: &Value) -> impl Iterator<Item = &Value> {
    item["item_data"]["variations"]
        .as_array()
        .into_iter()
        .flatten()
}

/// 競合を見る単位。商品の欄と、色ごとの欄
fn fields(item: &Value) -> BTreeMap<String, Value> {
    let mut fields = BTreeMap::new();
    let mut add = |at: &str, object: &Value| {
        for (key, value) in object.as_object().into_iter().flatten() {
            let own = ["version", "updated_at", "variations", "item_variation_data"];
            if !own.contains(&key.as_str()) && key != "item_data" {
                fields.insert(format!("{at}.{key}"), value.clone());
            }
        }
    };
    add("商品", item);
    add("商品", &item["item_data"]);
    for color in colors(item) {
        let id = color["id"].as_str().unwrap();
        add(id, color);
        add(id, &color["item_variation_data"]);
    }
    fields
}

impl Square {
    pub(crate) fn new() -> Self {
        Self {
            now: DateTime::from_timestamp(1_800_000_000, 0).unwrap(),
            lag: TimeDelta::zero(),
            hook: None,
            page: 1_000,
            received: Vec::new(),
            written: Vec::new(),
            broken: Vec::new(),
            allowed: BTreeSet::new(),
            objects: BTreeMap::new(),
            versions: HashMap::new(),
            keys: HashMap::new(),
            by_app: BTreeMap::new(),
            serial: 0,
        }
    }

    fn id(&mut self, kind: &str) -> String {
        self.serial += 1;
        format!("{kind}{:05}", self.serial)
    }

    fn save(&mut self, mut object: Value) -> Value {
        self.serial += 1;
        object["version"] = json!(self.serial);
        object["updated_at"] = json!(self.now.to_rfc3339_opts(SecondsFormat::Millis, true));
        // 添字で引くと、税にも空の `item_data` ができる
        let colors = object.pointer_mut("/item_data/variations");
        for color in colors.and_then(Value::as_array_mut).into_iter().flatten() {
            color["version"] = json!(self.serial);
        }
        if let Some(name) = object["item_data"]["name"].as_str() {
            object["item_data"]["name"] = json!(name.trim());
        }
        let id = object["id"].as_str().unwrap().to_string();
        self.versions
            .insert((id.clone(), self.serial), object.clone());
        let now = self.now;
        let lag = match object["item_data"].is_null() && object["item_variation_data"].is_null() {
            true => TimeDelta::zero(), // 税と単位は、すぐ出る
            false => self.lag,
        };
        let old = self.objects.remove(&id);
        let before = old.and_then(|old| match old.shown_at <= now {
            true => Some((old.object, old.at)),
            false => old.before,
        });
        let saved = Saved {
            object: object.clone(),
            at: now,
            shown_at: now + lag,
            before,
        };
        self.objects.insert(id, saved);
        object
    }

    // ---- 要求

    /// 1 回の要求。None なら返事が無い
    pub(crate) fn serve(&mut self, path: &str, body: &Value) -> Option<(u16, Value)> {
        self.received.push((path.to_string(), body.clone()));
        let hook = self.hook.take();
        let fault = hook.and_then(|mut hook| {
            let fault = hook(self, path, body);
            self.hook.get_or_insert(hook);
            fault
        });
        self.now += TimeDelta::milliseconds(match path {
            SEARCH => 290,
            RETRIEVE => 250,
            _ => 450,
        });
        match fault {
            Some(Fault::Gone) => {
                self.now += TimeDelta::seconds(30);
                return None;
            }
            Some(Fault::Refused(status, code)) => return Some((status, errors(code))),
            _ => {}
        }
        let reply = match path {
            SEARCH => (200, self.search(body)),
            RETRIEVE => (200, self.retrieve(body)),
            WRITE => self.write(body),
            LOCATIONS => {
                let shop = json!({ "id": LOCATION, "name": "店", "status": "ACTIVE" });
                (200, json!({ "locations": [shop] }))
            }
            _ => panic!("使うと決めていない操作: {path}"),
        };
        match fault {
            Some(Fault::Lost) => {
                self.now += TimeDelta::seconds(30);
                None
            }
            Some(Fault::Instead(status, text)) => {
                Some((status, serde_json::from_str(text).unwrap()))
            }
            _ => Some(reply),
        }
    }

    /// 45 の `Link::call` の代わり。送り直さない
    pub(crate) fn call(&mut self, request: &Request, within: &Within) -> Result<Value, CallError> {
        if within
            .as_ref()
            .is_some_and(|within| !within.contains(&self.now))
        {
            return Err(CallError::NotSent);
        }
        match self.serve(request.path, request.body.as_ref().unwrap()) {
            Some((200, body)) => Ok(body),
            Some((401, _)) => Err(CallError::NeedsReconnect),
            Some((status, body)) if status < 500 => Err(CallError::Refused {
                status,
                errors: serde_json::from_value::<Vec<RefusedReason>>(body["errors"].clone())
                    .unwrap(),
            }),
            _ => Err(CallError::Unanswered),
        }
    }

    fn search(&self, body: &Value) -> Value {
        let begin = body["begin_time"].as_str();
        let begin = begin.map(|at| at.parse::<DateTime<Utc>>().unwrap());
        let types: Vec<&str> = body["object_types"]
            .as_array()
            .unwrap()
            .iter()
            .collect::<Vec<_>>()
            .into_iter()
            .map(|kind| kind.as_str().unwrap())
            .collect();
        let mut rows = BTreeMap::new();
        for saved in self.objects.values() {
            let shown = if saved.shown_at <= self.now {
                Some((&saved.object, saved.at))
            } else {
                let before = saved.before.as_ref().filter(|_| begin.is_none());
                before.map(|(object, at)| (object, *at))
            };
            let Some((object, at)) = shown else { continue };
            if begin.is_some_and(|begin| at <= begin) {
                continue;
            }
            for object in std::iter::once(object.clone()).chain(self.live_colors(object)) {
                let wanted = types.contains(&object["type"].as_str().unwrap())
                    && (!deleted(&object) || body["include_deleted_objects"] == true);
                if wanted {
                    rows.insert(object["id"].as_str().unwrap().to_string(), object);
                }
            }
        }
        if let Some(cursor) = body["cursor"].as_str() {
            rows = rows.split_off(&format!("{cursor}\0"));
        }
        let limit = self.page.min(body["limit"].as_u64().unwrap() as usize);
        let more = rows.len() > limit;
        let page: Vec<(String, Value)> = rows.into_iter().take(limit).collect();
        let latest = self.objects.values().map(|saved| saved.at).max();
        let latest = latest.unwrap_or(DateTime::UNIX_EPOCH);
        let mut reply = json!({
            "latest_time": latest.to_rfc3339_opts(SecondsFormat::Millis, true),
        });
        if more {
            reply["cursor"] = json!(page.last().unwrap().0);
        }
        // 0 件なら、欄ごと無い
        if !page.is_empty() {
            reply["objects"] = page.into_iter().map(|(_, object)| object).collect();
        }
        reply
    }

    /// 在る商品の色を、別の物として
    fn live_colors(&self, item: &Value) -> Vec<Value> {
        let live = colors(item).filter(|_| !deleted(item));
        live.map(|color| {
            let mut color = color.clone();
            color["version"] = item["version"].clone();
            color
        })
        .collect()
    }

    fn retrieve(&self, body: &Value) -> Value {
        let mut found = Vec::new();
        for id in body["object_ids"].as_array().unwrap() {
            let object = self.objects.get(id.as_str().unwrap());
            let object = object.map(|saved| saved.object.clone()).or_else(|| {
                let mut colors = self
                    .objects
                    .values()
                    .flat_map(|saved| self.live_colors(&saved.object));
                colors.find(|color| color["id"] == *id)
            });
            found.extend(
                object.filter(|object| !deleted(object) || body["include_deleted_objects"] == true),
            );
        }
        match found.is_empty() {
            true => json!({}),
            false => json!({ "objects": found }),
        }
    }

    fn write(&mut self, body: &Value) -> (u16, Value) {
        let (key, object) = (body["idempotency_key"].as_str().unwrap(), &body["object"]);
        if let Some((sent, reply, at)) = self.keys.get(key) {
            if self.now - at <= PROVEN {
                return match sent == object {
                    true => (200, reply.clone()),
                    false => (400, errors("IDEMPOTENCY_KEY_REUSED")),
                };
            }
        }
        let id = object["id"].as_str().unwrap();
        let written = match (object["type"].as_str().unwrap(), id.starts_with('#')) {
            ("ITEM", true) => self.create_item(object.clone()),
            ("ITEM", false) => self.update_item(object),
            ("TAX", true) => {
                let id = self.id("TAX");
                Ok(self.save(json_with(object, "id", json!(id))))
            }
            ("MEASUREMENT_UNIT", true) => {
                // m の単位は、2 つ作れない
                let mut units = self.live_of("MEASUREMENT_UNIT");
                if units.next().is_some() {
                    return (400, errors("INVALID_VALUE"));
                }
                drop(units);
                let id = self.id("UNIT");
                Ok(self.save(json_with(object, "id", json!(id))))
            }
            other => {
                self.broken.push(format!("書くと決めていない物: {other:?}"));
                Err((400, "INVALID_VALUE"))
            }
        };
        match written {
            Ok(written) => {
                let reply = json!({ "catalog_object": written });
                let kept = (object.clone(), reply.clone(), self.now);
                self.keys.insert(key.to_string(), kept);
                (200, reply)
            }
            Err((status, code)) => (status, errors(code)),
        }
    }

    fn live_of(&self, kind: &'static str) -> impl Iterator<Item = &Value> {
        let objects = self.objects.values().map(|saved| &saved.object);
        objects.filter(move |object| object["type"] == kind && !deleted(object))
    }

    /// 店が受けない中身。税の番号が無くても、税とは言わない
    fn refuses(&self, item: &Value) -> Option<(u16, &'static str)> {
        let data = &item["item_data"];
        let live = |id: &Value| {
            let saved = self.objects.get(id.as_str().unwrap());
            saved.is_some_and(|saved| !deleted(&saved.object))
        };
        let taxes = data["tax_ids"].as_array();
        if data["name"].as_str().unwrap().starts_with('!') {
            Some((400, "INVALID_VALUE"))
        } else if taxes.is_some_and(|taxes| !taxes.iter().all(live)) {
            Some((400, "MISSING_REQUIRED_PARAMETER"))
        } else {
            None
        }
    }

    fn create_item(&mut self, mut item: Value) -> Result<Value, (u16, &'static str)> {
        if let Some(refused) = self.refuses(&item) {
            return Err(refused);
        }
        let own = &item["item_data"]["variations"][0]["item_variation_data"];
        let mark = own["user_data"].as_str().unwrap().to_string();
        let twin = self.by_app.iter().any(|(id, made)| {
            let saved = &self.objects[id];
            *made == mark && !deleted(&saved.object)
        });
        if twin && !self.allowed.remove(&mark) {
            self.broken.push(format!("二重に作った: {mark}"));
        }
        let (id, color) = (self.id("ITEM"), self.id("COLOR"));
        item["id"] = json!(id);
        item["item_data"]["variations"][0]["id"] = json!(color);
        item["item_data"]["variations"][0]["item_variation_data"]["item_id"] = json!(id);
        self.by_app.insert(id, mark.clone());
        let item = self.save(item);
        self.written.push(Written {
            after: self.values(&color).unwrap(),
            external_id: color,
            mark: Some(mark),
            before: None,
        });
        Ok(item)
    }

    /// 送った全体と、送った版の中身との違いだけを当てる。違う欄が先に変わっていれば、競合で断る
    fn update_item(&mut self, sent: &Value) -> Result<Value, (u16, &'static str)> {
        let id = sent["id"].as_str().unwrap();
        let Some(now) = self.objects.get(id).map(|saved| saved.object.clone()) else {
            return Err((404, "NOT_FOUND"));
        };
        if deleted(&now) {
            return Err((404, "NOT_FOUND"));
        }
        if let Some(refused) = self.refuses(sent) {
            return Err(refused);
        }
        let version = sent["version"].as_i64();
        let read = version.and_then(|version| self.versions.get(&(id.to_string(), version)));
        let Some(read) = read.map(fields) else {
            self.broken.push(format!("版を付けずに直した: {id}"));
            return Err((400, "INVALID_VALUE"));
        };
        let (want, has) = (fields(sent), fields(&now));
        let keys: BTreeSet<&String> = want.keys().chain(read.keys()).collect();
        let changed: Vec<&String> = keys
            .into_iter()
            .filter(|key| want.get(*key) != read.get(*key))
            .collect();
        let mut touched = BTreeSet::new();
        for key in &changed {
            let (at, field) = key.split_once('.').unwrap();
            let mine = match at {
                "商品" => ["name", "is_taxable", "tax_ids"].contains(&field),
                _ => {
                    touched.insert(at);
                    let own = ["price_money", "pricing_type", "upc", "sku"];
                    own.contains(&field) || field == "location_overrides"
                }
            };
            if !mine || touched.len() > 1 {
                self.broken
                    .push(format!("アプリの物でない欄を替えた: {key}"));
            }
            let other = has.get(*key) != read.get(*key) && has.get(*key) != want.get(*key);
            if other {
                return Err((400, "VERSION_MISMATCH"));
            }
        }
        let before: Vec<_> = colors(&now)
            .map(|color| color["id"].as_str().unwrap().to_string())
            .map(|color| (self.values(&color), color))
            .collect();
        let mut merged = now;
        for key in &changed {
            let (at, field) = key.split_once('.').unwrap();
            let place = if at == "商品" {
                Some(&mut merged["item_data"])
            } else {
                let colors = merged["item_data"]["variations"].as_array_mut().unwrap();
                let mut colors = colors.iter_mut().filter(|color| color["id"] == at);
                colors.next().map(|color| &mut color["item_variation_data"])
            };
            let place = place.unwrap().as_object_mut().unwrap();
            match want.get(*key) {
                Some(value) => place.insert(field.to_string(), value.clone()),
                None => place.remove(field),
            };
        }
        let merged = self.save(merged);
        for (before, external_id) in before {
            let after = self.values(&external_id).unwrap();
            if before.as_ref() != Some(&after) {
                self.written.push(Written {
                    mark: self.by_app.get(id).cloned(),
                    external_id,
                    before,
                    after,
                });
            }
        }
        Ok(merged)
    }

    /// 遅れている物が、検索に出そろう
    pub(crate) fn catch_up(&mut self) {
        self.lag = TimeDelta::zero();
        for saved in self.objects.values_mut() {
            saved.shown_at = saved.shown_at.min(self.now);
        }
    }

    // ---- 見る

    /// 在る色の全部の番号
    pub(crate) fn live(&self) -> Vec<String> {
        let items = self.live_of("ITEM").flat_map(colors);
        items
            .map(|color| color["id"].as_str().unwrap().to_string())
            .collect()
    }

    /// アプリがその商品のために作り、今も在る色
    pub(crate) fn made(&self, mark: &str) -> Vec<String> {
        let items = self.live_of("ITEM");
        let mine = items.filter(|item| {
            let made = self.by_app.get(item["id"].as_str().unwrap());
            made.is_some_and(|made| made == mark)
        });
        mine.flat_map(colors)
            .map(|color| color["id"].as_str().unwrap().to_string())
            .collect()
    }

    pub(crate) fn count(&self, kind: &'static str) -> usize {
        self.live_of(kind).count()
    }

    fn home(&self, external_id: &str) -> Option<(&Value, &Value)> {
        self.live_of("ITEM").find_map(|item| {
            let mut found = colors(item).filter(|color| color["id"] == external_id);
            found.next().map(|color| (item, color))
        })
    }

    pub(crate) fn object(&self, id: &str) -> Value {
        match self.objects.get(id) {
            Some(saved) => saved.object.clone(),
            None => self.home(id).unwrap().1.clone(),
        }
    }

    /// アプリが作った品か
    pub(crate) fn is_by_app(&self, external_id: &str) -> bool {
        let item = self.home(external_id);
        item.is_some_and(|(item, _)| self.by_app.contains_key(item["id"].as_str().unwrap()))
    }

    /// 商品に付いた税の番号
    pub(crate) fn tax_ids(&self, external_id: &str) -> Vec<String> {
        let (item, _) = self.home(external_id).unwrap();
        serde_json::from_value(item["item_data"]["tax_ids"].clone()).unwrap()
    }

    /// 商品の番号
    pub(crate) fn parent(&self, external_id: &str) -> String {
        let (item, _) = self.home(external_id).unwrap();
        item["id"].as_str().unwrap().to_string()
    }

    /// レジが会計に使う、本当の値。消えていれば None
    pub(crate) fn values(&self, external_id: &str) -> Option<ItemValues> {
        let (item, color) = self.home(external_id)?;
        let (data, own) = (&item["item_data"], &color["item_variation_data"]);
        let words = |value: &Value| value.as_str().map(str::to_string);
        let shared = colors(item).count() > 1;
        let here = own["location_overrides"].as_array().into_iter().flatten();
        let mut here = here.filter(|at| at["location_id"] == LOCATION);
        let place = here.next().unwrap_or(own);
        let free = place["pricing_type"] == "VARIABLE_PRICING";
        let taxes = data["tax_ids"].as_array().cloned().unwrap_or_default();
        let tax_rate = if data["is_taxable"] == false {
            Some("0")
        } else {
            let mut rates = taxes.iter().map(|id| self.rate(id.as_str().unwrap()));
            rates.next().flatten().filter(|_| taxes.len() == 1)
        };
        let color_name = own["name"].as_str().unwrap_or_default();
        let name = data["name"].as_str().unwrap();
        Some(ItemValues {
            name: if shared {
                format!("{name} {color_name}").trim().to_string()
            } else {
                name.to_string()
            },
            price_yen: place["price_money"]["amount"]
                .as_i64()
                .filter(|_| !free && place["price_money"]["currency"] == "JPY"),
            tax_rate: tax_rate.map(str::to_string),
            jan: words(&own["upc"]),
            sku: words(&own["sku"]),
            meter: own["measurement_unit_id"].is_string(),
            shared,
        })
    }

    fn rate(&self, id: &str) -> Option<&'static str> {
        let tax = &self.objects.get(id)?.object;
        let data = &tax["tax_data"];
        let inside = data["enabled"] == true && data["inclusion_type"] == "INCLUSIVE";
        match data["percentage"].as_str()? {
            "10" | "10.0" if inside && !deleted(tax) => Some("10"),
            "8" | "8.0" if inside && !deleted(tax) => Some("8"),
            _ => None,
        }
    }

    // ---- 店が Square の画面でする事

    /// その率の税。無ければ、店が作る
    pub(crate) fn tax(&mut self, rate: &str) -> String {
        let taxes = self.live_of("TAX").map(|tax| tax["id"].as_str().unwrap());
        let mut taxes = taxes.filter(|id| self.rate(id) == Some(rate));
        if let Some(id) = taxes.next() {
            return id.to_string();
        }
        drop(taxes);
        let id = self.id("TAX");
        self.save(json!({
            "type": "TAX", "id": id,
            "tax_data": {
                "name": "店の税", "percentage": rate, "inclusion_type": "INCLUSIVE", "enabled": true,
            },
        }));
        id
    }

    /// 店が先に作った m の単位
    pub(crate) fn add_unit(&mut self, precision: i64) {
        let id = self.id("UNIT");
        self.save(json!({
            "type": "MEASUREMENT_UNIT", "id": id,
            "measurement_unit_data": {
                "measurement_unit": { "length_unit": "METRIC_METER" }, "precision": precision,
            },
        }));
    }

    /// 商品 1 つと色 1 つを作る。税が "0" なら非課税。返すのは、色の番号
    pub(crate) fn hand(
        &mut self,
        name: &str,
        price: i64,
        tax: &str,
        jan: Option<&str>,
        sku: Option<&str>,
    ) -> String {
        let taxes: Vec<String> = match tax {
            "0" => Vec::new(),
            rate => vec![self.tax(rate)],
        };
        let (id, color) = (self.id("ITEM"), self.id("COLOR"));
        let mut own = json!({
            "item_id": id, "name": "定価", "pricing_type": "FIXED_PRICING",
            "price_money": { "amount": price, "currency": "JPY" },
        });
        for (key, value) in [("upc", jan), ("sku", sku)] {
            if let Some(value) = value {
                own[key] = json!(value);
            }
        }
        self.save(json!({
            "type": "ITEM", "id": id,
            "item_data": {
                "name": name, "is_taxable": tax != "0", "tax_ids": taxes,
                "categories": [{ "id": "店の分類" }], "image_ids": ["店の画像"],
                "variations": [{ "type": "ITEM_VARIATION", "id": color, "item_variation_data": own }],
            },
        }));
        color
    }

    /// 物を直す。色の番号なら、親の商品の中の色
    pub(crate) fn edit(&mut self, id: &str, edit: impl FnOnce(&mut Value)) {
        if self.objects.contains_key(id) {
            let mut object = self.object(id);
            edit(&mut object);
            self.save(object);
            return;
        }
        let mut item = self.home(id).unwrap().0.clone();
        let colors = item["item_data"]["variations"].as_array_mut().unwrap();
        let mut colors = colors.iter_mut().filter(|color| color["id"] == id);
        edit(&mut colors.next().unwrap()["item_variation_data"]);
        self.save(item);
    }

    pub(crate) fn set_price(&mut self, external_id: &str, price: i64) {
        self.edit(external_id, |own| {
            own["price_money"] = json!({ "amount": price, "currency": "JPY" });
        });
    }

    pub(crate) fn set_name(&mut self, external_id: &str, name: &str) {
        let item = self.parent(external_id);
        self.edit(&item, |item| item["item_data"]["name"] = json!(name));
    }

    /// 同じ商品に色を足す。返すのは、足した色の番号
    pub(crate) fn add_color(&mut self, external_id: &str, name: &str) -> String {
        let (item, color) = (self.parent(external_id), self.id("COLOR"));
        let added = json!({
            "type": "ITEM_VARIATION", "id": color,
            "item_variation_data": {
                "item_id": item, "name": name, "pricing_type": "FIXED_PRICING",
                "price_money": { "amount": 100, "currency": "JPY" },
            },
        });
        self.edit(&item, |item| {
            let colors = item["item_data"]["variations"].as_array_mut();
            colors.unwrap().push(added);
        });
        color
    }

    /// 商品を丸ごと消す。残るのは、番号と名前だけ
    pub(crate) fn delete(&mut self, external_id: &str) {
        let item = self.object(&self.parent(external_id));
        for color in colors(&item) {
            self.save(json!({
                "type": "ITEM_VARIATION", "id": color["id"], "is_deleted": true,
                "item_variation_data": { "item_id": item["id"], "name": "定価" },
            }));
        }
        self.save(json!({
            "type": "ITEM", "id": item["id"], "is_deleted": true,
            "item_data": { "name": item["item_data"]["name"] },
        }));
    }

    /// 税を消す。付いていた商品から番号が外れ、更新時刻が動く
    pub(crate) fn delete_tax(&mut self, id: &str) {
        self.edit(id, |tax| tax["is_deleted"] = json!(true));
        let items: Vec<Value> = self.live_of("ITEM").cloned().collect();
        for mut item in items {
            let taxes = item["item_data"]["tax_ids"].as_array_mut();
            let Some(taxes) = taxes.filter(|taxes| taxes.iter().any(|tax| tax == id)) else {
                continue;
            };
            taxes.retain(|tax| tax != id);
            self.save(item);
        }
    }
}

fn json_with(object: &Value, key: &str, value: Value) -> Value {
    let mut object = object.clone();
    object[key] = value;
    object
}
