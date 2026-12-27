//! Square の商品・税・単位と、37 の型の間の訳（39、SPEC-RSYNC-D3）
//!
//! 色の番号が在る商品は、必ず訳せる。知らない形の欄は、その欄だけを「無い」にする。

use crate::io::register_item::{ItemValues, RegisterItem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// 税か単位の意味。印の JSON に残る
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Meaning {
    /// 有効な内税の 10%
    Tax10,
    /// 有効な内税の 8%
    Tax8,
    /// 小数 2 桁（1 cm）以上の m
    Meter,
    /// 桁の足りない m。作るときは使わない
    CoarseMeter,
    /// ほか。付いた商品は、違いとして店に見える
    Other,
}

impl Meaning {
    /// 37 の `tax_rate` → 要る税。非課税なら無い
    pub fn of_rate(rate: Option<&str>) -> Option<Self> {
        match rate {
            Some("10") => Some(Self::Tax10),
            Some("8") => Some(Self::Tax8),
            _ => None,
        }
    }

    fn of(object: &Value) -> Self {
        let (tax, unit) = (&object["tax_data"], &object["measurement_unit_data"]);
        if tax["enabled"] == true && tax["inclusion_type"] == "INCLUSIVE" {
            // `10.0` の形で返る
            let rate = tax["percentage"].as_str().map(str::parse::<f64>);
            if rate == Some(Ok(10.0)) {
                return Self::Tax10;
            }
            if rate == Some(Ok(8.0)) {
                return Self::Tax8;
            }
        }
        if unit["measurement_unit"]["length_unit"] != "METRIC_METER" {
            Self::Other
        } else if unit["precision"].as_i64() >= Some(2) {
            Self::Meter
        } else {
            Self::CoarseMeter
        }
    }
}

/// 在る税と単位の全部の番号と、その意味
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kinds(BTreeMap<String, Meaning>);

impl Kinds {
    /// 読めない物が 1 つでも在れば None。飛ばすと、店に在る税をもう 1 つ作る
    pub(super) fn new(objects: &[Value]) -> Option<Self> {
        let mut kinds = Self::default();
        for object in objects {
            kinds.add(object)?;
        }
        Some(kinds)
    }

    /// 消えた物は足さない。番号か種類が無いか、消えていないのに中身が無ければ、読めないので None
    pub(super) fn add(&mut self, object: &Value) -> Option<()> {
        let data = match object["type"].as_str()? {
            "TAX" => &object["tax_data"],
            "MEASUREMENT_UNIT" => &object["measurement_unit_data"],
            _ => return None,
        };
        let id = text(&object["id"])?;
        if object["is_deleted"] != true {
            let meaning = data.is_object().then(|| Meaning::of(object))?;
            self.0.insert(id, meaning);
        }
        Some(())
    }

    /// その意味の物の番号。2 つ在れば小さいほう
    pub(super) fn find(&self, want: Meaning) -> Option<&str> {
        let mut kinds = self.0.iter();
        kinds.find(|(_, has)| **has == want).map(|(id, _)| &**id)
    }

    pub(super) fn has(&self, id: &Value) -> bool {
        self.meaning(id).is_some()
    }

    /// 前に在った物の意味が変わったか。消えた物は、付いていた商品が変わった分に出る
    pub(super) fn redefines(&self, before: &Self) -> bool {
        let mut before = before.0.iter();
        before.any(|(id, was)| self.0.get(id).is_some_and(|now| now != was))
    }

    fn meaning(&self, id: &Value) -> Option<Meaning> {
        self.0.get(id.as_str()?).copied()
    }
}

/// 空は「無い」とみなす
pub(super) fn text(value: &Value) -> Option<String> {
    let text = value.as_str().filter(|text| !text.is_empty())?;
    Some(text.to_string())
}

/// 商品の中の色の全部
pub(super) fn colors(item: &Value) -> &[Value] {
    let colors = item["item_data"]["variations"].as_array();
    colors.map_or(&[], Vec::as_slice)
}

pub(super) fn live_colors(item: &Value) -> impl Iterator<Item = &Value> {
    let colors = colors(item).iter();
    colors.filter(|color| color["is_deleted"] != true)
}

pub(super) fn gone(external_id: String) -> RegisterItem {
    RegisterItem {
        external_id,
        mark: None,
        values: None,
    }
}

// ---- 読む

/// 商品の中の色 1 つ。色の番号が無ければ None
pub(super) fn color_item(
    location: &str,
    kinds: &Kinds,
    item: &Value,
    color: &Value,
) -> Option<RegisterItem> {
    let (data, own) = (&item["item_data"], &color["item_variation_data"]);
    let shared = live_colors(item).count() > 1;
    let mut name = text(&data["name"]).unwrap_or_default();
    if let (true, Some(color)) = (shared, text(&own["name"])) {
        name = format!("{name} {color}");
    }
    let place = match price_override(own, location) {
        Some(at) => &own["location_overrides"][at],
        None => own,
    };
    let money = &place["price_money"];
    let fixed = place["pricing_type"] != "VARIABLE_PRICING" && money["currency"] == "JPY";
    let tax_rate = match data["tax_ids"].as_array().map(Vec::as_slice) {
        _ if data["is_taxable"] == false => Some("0"),
        Some([id]) => match kinds.meaning(id) {
            Some(Meaning::Tax10) => Some("10"),
            Some(Meaning::Tax8) => Some("8"),
            _ => None,
        },
        _ => None,
    };
    let unit = kinds.meaning(&own["measurement_unit_id"]);
    Some(RegisterItem {
        external_id: text(&color["id"])?,
        mark: text(&own["user_data"]),
        values: Some(ItemValues {
            name,
            price_yen: money["amount"].as_i64().filter(|_| fixed),
            tax_rate: tax_rate.map(str::to_string),
            jan: text(&own["upc"]),
            sku: text(&own["sku"]),
            meter: matches!(unit, Some(Meaning::Meter | Meaning::CoarseMeter)),
            shared,
        }),
    })
}

/// この店舗だけの決め方か額が在る欄の位置。会計にはそちらが使われる
fn price_override(own: &Value, location: &str) -> Option<usize> {
    own["location_overrides"].as_array()?.iter().position(|at| {
        let priced = !at["pricing_type"].is_null() || !at["price_money"].is_null();
        at["location_id"] == location && priced
    })
}

// ---- 書く

/// 商品 1 つと色 1 つ
pub(super) fn new_item(kinds: &Kinds, product_code: &str, body: &ItemValues) -> Value {
    let mut own = json!({
        "item_id": "#item",
        "name": "定価",
        "user_data": product_code,
    });
    set_price(&mut own, body.price_yen);
    set_text(&mut own, "upc", &body.jan);
    set_text(&mut own, "sku", &body.sku);
    if body.meter {
        own["measurement_unit_id"] = json!(kinds.find(Meaning::Meter));
    }
    let mut data = json!({
        "name": body.name,
        "variations": [{
            "type": "ITEM_VARIATION",
            "id": "#color",
            "present_at_all_locations": true,
            "item_variation_data": own,
        }],
    });
    set_tax(&mut data, body, kinds);
    json!({
        "type": "ITEM",
        "id": "#item",
        "present_at_all_locations": true,
        "item_data": data,
    })
}

/// 読んだ商品の全体のうち、`seen` と `body` が違う欄だけを替える。ほかを省くと消える
pub(super) fn edit(
    item: &mut Value,
    external_id: &str,
    location: &str,
    kinds: &Kinds,
    seen: &ItemValues,
    body: &ItemValues,
) {
    let data = &mut item["item_data"];
    if seen.name != body.name {
        data["name"] = json!(body.name);
    }
    if seen.tax_rate != body.tax_rate {
        set_tax(data, body, kinds);
    }
    let colors = data["variations"].as_array_mut().into_iter().flatten();
    for color in colors.filter(|color| color["id"] == external_id) {
        let own = &mut color["item_variation_data"];
        if seen.price_yen != body.price_yen {
            let place = match price_override(own, location) {
                Some(at) => &mut own["location_overrides"][at],
                None => &mut *own,
            };
            set_price(place, body.price_yen);
        }
        if seen.jan != body.jan {
            set_text(own, "upc", &body.jan);
        }
        if seen.sku != body.sku {
            set_text(own, "sku", &body.sku);
        }
    }
}

/// 店の Square に作る税か単位。`calculation_phase` は sandbox で通った形
pub(super) fn new_kind(want: Meaning) -> Value {
    let (name, percentage) = match want {
        Meaning::Tax8 => ("消費税8%", "8"),
        Meaning::Tax10 => ("消費税10%", "10"),
        _ => {
            return json!({
                "type": "MEASUREMENT_UNIT",
                "id": "#kind",
                "present_at_all_locations": true,
                "measurement_unit_data": {
                    "measurement_unit": { "length_unit": "METRIC_METER" },
                    "precision": 2,
                },
            })
        }
    };
    json!({
        "type": "TAX",
        "id": "#kind",
        "present_at_all_locations": true,
        "tax_data": {
            "name": name,
            "percentage": percentage,
            "inclusion_type": "INCLUSIVE",
            "calculation_phase": "TAX_SUBTOTAL_PHASE",
            // 書かないと、8% も金額だけの会計に付く
            "applies_to_custom_amounts": want == Meaning::Tax10,
            "enabled": true,
        },
    })
}

fn set_price(place: &mut Value, price_yen: Option<i64>) {
    place["pricing_type"] = json!("FIXED_PRICING");
    place["price_money"] = json!({ "amount": price_yen, "currency": "JPY" });
}

fn set_tax(data: &mut Value, body: &ItemValues, kinds: &Kinds) {
    let rate = body.tax_rate.as_deref();
    let id = Meaning::of_rate(rate).and_then(|want| kinds.find(want));
    data["is_taxable"] = json!(rate != Some("0"));
    data["tax_ids"] = json!(id.into_iter().collect::<Vec<_>>());
}

/// 空なら欄ごと外す
fn set_text(own: &mut Value, key: &str, value: &Option<String>) {
    match (own.as_object_mut(), value) {
        (Some(own), Some(value)) => {
            own.insert(key.to_string(), json!(value));
        }
        (Some(own), None) => {
            own.remove(key);
        }
        (None, _) => {}
    }
}
