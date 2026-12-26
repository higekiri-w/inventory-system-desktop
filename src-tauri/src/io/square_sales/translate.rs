//! Square の 1 件ずつを、会計の芯の型に直す（28 の SPEC-SQR-D3・D5）
//!
//! 直せない記録は、足りない欄の名だけを返す。値を error にもログにも出さない。

use super::{instant, Kind};
use crate::io::register_document::{
    Direction, DocumentBody, LineBody, MoneyState, OriginalLine, PaymentBody, PaymentMethod,
    RefundBody, RegisterDocument, RegisterUnit, SaleBody, SaleState,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// 直せない欄の名
type Bad = &'static str;

// ---- 端末でしか確かめられない決めごと（SPEC-SQR-D5）。答えが違えば、その関数だけを直す

/// 紙から後で打った印。付け方が決まるまで見分けない
fn late_entry(_order: &Value) -> bool {
    false
}

/// オフラインで受けた印と、端末の時刻
pub(super) fn offline(payment: &Value) -> Result<(bool, Option<String>), Bad> {
    let offline = match &payment["is_offline_payment"] {
        Value::Null => false,
        Value::Bool(offline) => *offline,
        _ => return Err("is_offline_payment"),
    };
    let device_at = &payment["offline_payment_details"]["client_created_at"];
    Ok((offline, optional(device_at, "client_created_at", time)?))
}

fn unit(line: &Value) -> RegisterUnit {
    let unit = &line["quantity_unit"]["measurement_unit"];
    if unit.is_null() {
        return RegisterUnit::Count;
    }
    if unit["length_unit"] == "METRIC_METER" {
        return RegisterUnit::Meter;
    }
    let names = ["length", "area", "weight", "volume", "generic", "time"];
    let name = names
        .iter()
        .find_map(|name| unit[format!("{name}_unit")].as_str())
        .or(unit["custom_unit"]["name"].as_str());
    RegisterUnit::Other(name.unwrap_or_default().to_string())
}

/// 支払いの `source_type` と返金の `destination_type`。`EXTERNAL` は、その種類で決める
fn method(kind: &Value, external_details: &Value) -> Option<PaymentMethod> {
    let other = |word: &str| PaymentMethod::Other(word.to_string());
    match kind.as_str()? {
        "CASH" => Some(PaymentMethod::Cash),
        "CARD" => Some(PaymentMethod::Card),
        "EXTERNAL" => match external_details["type"].as_str()? {
            "OTHER_GIFT_CARD" => Some(PaymentMethod::Voucher),
            word => Some(other(word)),
        },
        word => Some(other(word)),
    }
}

/// 返金が指す、返品の注文
pub(super) fn returning_sale(refund: &Value) -> Result<Option<String>, Bad> {
    optional(&refund["order_id"], "order_id", text)
}

// ---- 欄の読み方。無い欄と null は同じに扱う

fn optional<T>(
    value: &Value,
    name: Bad,
    read: fn(&Value, Bad) -> Result<T, Bad>,
) -> Result<Option<T>, Bad> {
    match value {
        Value::Null => Ok(None),
        value => read(value, name).map(Some),
    }
}

/// 空でない文字
pub(super) fn text(value: &Value, name: Bad) -> Result<String, Bad> {
    match value.as_str() {
        None | Some("") => Err(name),
        Some(text) => Ok(text.to_string()),
    }
}

fn time(value: &Value, name: Bad) -> Result<String, Bad> {
    instant(value).ok_or(name)?;
    text(value, name)
}

fn integer(value: &Value, name: Bad) -> Result<i64, Bad> {
    value.as_i64().ok_or(name)
}

/// 0 円以上の額
fn yen(money: &Value, name: Bad) -> Result<i64, Bad> {
    let amount = money["amount"].as_i64().filter(|amount| *amount >= 0);
    amount.filter(|_| money["currency"] == "JPY").ok_or(name)
}

fn list(value: &Value, name: Bad) -> Result<&[Value], Bad> {
    match value {
        Value::Null => Ok(&[]),
        Value::Array(rows) => Ok(rows),
        _ => Err(name),
    }
}

// ---- 訳（SPEC-SQR-D3）

pub(super) fn document(kind: Kind, id: &str, row: &Value) -> Result<RegisterDocument, Bad> {
    Ok(RegisterDocument {
        external_id: id.to_string(),
        version: match kind {
            Kind::Order => optional(&row["version"], "version", integer)?,
            Kind::Payment | Kind::Refund => None,
        },
        updated_at: time(&row["updated_at"], "updated_at")?,
        body: match kind {
            Kind::Order => DocumentBody::Sale(sale(row)?),
            Kind::Payment => DocumentBody::Payment(payment(row)?),
            Kind::Refund => DocumentBody::Refund(refund(row)?),
        },
    })
}

fn sale(order: &Value) -> Result<SaleBody, Bad> {
    text(&order["location_id"], "location_id")?;
    let state = match order["state"].as_str() {
        Some("COMPLETED") => SaleState::Completed,
        Some("CANCELED") => SaleState::Canceled,
        Some("OPEN" | "DRAFT") => SaleState::Open,
        _ => return Err("state"),
    };
    let mut lines = Vec::new();
    for line in list(&order["line_items"], "line_items")? {
        lines.push(handed_over(line)?);
    }
    for back in list(&order["returns"], "returns")? {
        for line in list(&back["return_line_items"], "return_line_items")? {
            lines.push(returned(back, line)?);
        }
    }
    let mut ids = BTreeSet::new();
    if !lines.iter().all(|line| ids.insert(&line.line_id)) {
        return Err("uid");
    }
    Ok(SaleBody {
        state,
        completed_at: match state {
            SaleState::Completed => Some(time(&order["closed_at"], "closed_at")?),
            SaleState::Open | SaleState::Canceled => None,
        },
        late_entry: late_entry(order),
        lines,
    })
}

fn handed_over(line: &Value) -> Result<LineBody, Bad> {
    let mut body = shared(line)?;
    if body.item_id.is_none() {
        // 商品を選ばない行だけは、レジで打ったメモを名として残す（TD-1927）
        let name = filled([&line["note"], &line["name"]]).next();
        body.name = name.unwrap_or_default().to_string();
    }
    Ok(body)
}

fn returned(back: &Value, line: &Value) -> Result<LineBody, Bad> {
    let body = shared(line)?;
    let sale_id = optional(&back["source_order_id"], "source_order_id", text)?;
    let line_id = optional(&line["source_line_item_uid"], "source_line_item_uid", text)?;
    let only_money = line["item_type"] == "CUSTOM_AMOUNT";
    let original = match (sale_id, line_id) {
        (Some(_), None) if !only_money => return Err("source_line_item_uid"),
        (Some(sale_id), line_id) => Some(OriginalLine { sale_id, line_id }),
        (None, Some(_)) => return Err("source_order_id"),
        // 品の返品を金額だけの返金として渡すと、品が戻らないことに誰も気づけない
        (None, None) if !only_money && body.item_id.is_none() => return Err("catalog_object_id"),
        (None, None) => None,
    };
    Ok(LineBody {
        line_id: json!([text(&back["uid"], "uid")?, body.line_id]).to_string(),
        direction: Direction::Returned,
        original,
        ..body
    })
}

/// 空でない文字だけ
fn filled(names: [&Value; 2]) -> impl Iterator<Item = &str> {
    let names = names.into_iter().filter_map(Value::as_str);
    names.filter(|name| !name.is_empty())
}

/// 渡した行と戻った行で同じ欄
fn shared(line: &Value) -> Result<LineBody, Bad> {
    let names = filled([&line["name"], &line["variation_name"]]);
    Ok(LineBody {
        line_id: text(&line["uid"], "uid")?,
        direction: Direction::HandedOver,
        original: None,
        item_id: optional(&line["catalog_object_id"], "catalog_object_id", text)?,
        name: names.collect::<Vec<_>>().join(" "),
        jan: None,
        quantity: text(&line["quantity"], "quantity")?,
        unit: unit(line),
        amount_yen: yen(&line["total_money"], "total_money")?,
        discount_yen: optional(&line["total_discount_money"], "total_discount_money", yen)?
            .unwrap_or(0),
    })
}

fn payment(payment: &Value) -> Result<PaymentBody, Bad> {
    let (offline, device_at) = offline(payment)?;
    Ok(PaymentBody {
        state: match payment["status"].as_str() {
            Some("COMPLETED") => MoneyState::Settled,
            Some("APPROVED" | "PENDING") => MoneyState::Pending,
            Some("CANCELED" | "FAILED") => MoneyState::Failed,
            _ => return Err("status"),
        },
        created_at: time(&payment["created_at"], "created_at")?,
        // 無いまま渡すと、支払いの額と、会計の「まだ届いていない受取」とで二重に入る
        sale_id: Some(text(&payment["order_id"], "order_id")?),
        amount_yen: yen(&payment["total_money"], "total_money")?,
        method: method(&payment["source_type"], &payment["external_details"]),
        offline,
        device_at,
    })
}

fn refund(refund: &Value) -> Result<RefundBody, Bad> {
    Ok(RefundBody {
        state: match refund["status"].as_str() {
            Some("COMPLETED") => MoneyState::Settled,
            Some("PENDING") => MoneyState::Pending,
            Some("REJECTED" | "FAILED") => MoneyState::Failed,
            _ => return Err("status"),
        },
        created_at: time(&refund["created_at"], "created_at")?,
        sale_id: returning_sale(refund)?,
        amount_yen: yen(&refund["amount_money"], "amount_money")?,
        method: method(
            &refund["destination_type"],
            &refund["destination_details"]["external_details"],
        ),
    })
}
