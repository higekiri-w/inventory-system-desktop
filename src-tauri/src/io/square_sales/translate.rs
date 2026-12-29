//! Square の 1 件ずつを、会計の芯の型に直す（28 の SPEC-SQR-D3・D5）
//!
//! 直せない記録は、足りない欄の名だけを返す。値を error にもログにも出さない。

use super::{instant, Kind};
use crate::io::register_document::{
    Age, Direction, DocumentBody, LineBody, MoneyState, OriginalLine, PaymentBody, PaymentMethod,
    RefundBody, RegisterDocument, RegisterUnit, SaleBody, SaleState,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// 直せない欄の名
pub(super) type Bad = &'static str;

// ---- 端末でしか確かめられない決めごと（SPEC-SQR-D5）。答えが違えば、その関数だけを直す

/// 紙から後で打った印。付け方が決まるまで見分けない
fn late_entry(_order: &Value) -> bool {
    false
}

/// オフラインで受けた印と、端末の時刻
pub(super) fn offline(payment: &Value) -> Result<(bool, Option<String>), Bad> {
    let offline = field(payment, "is_offline_payment", Value::as_bool)?;
    let details = field(payment, "offline_payment_details", Some)?;
    let device_at = field(details, "client_created_at", time)?;
    Ok((offline.unwrap_or(false), device_at))
}

fn unit(line: &Value) -> Result<RegisterUnit, Bad> {
    let unit = field(line, "quantity_unit", Some)?;
    let unit = field(unit, "measurement_unit", Some)?;
    if unit.is_none() {
        return Ok(RegisterUnit::Count);
    }
    for name in [
        "length_unit",
        "area_unit",
        "weight_unit",
        "volume_unit",
        "generic_unit",
        "time_unit",
    ] {
        match field(unit, name, text)? {
            Some(word) if (name, word.as_str()) == ("length_unit", "METRIC_METER") => {
                return Ok(RegisterUnit::Meter);
            }
            Some(word) => return Ok(RegisterUnit::Other(word)),
            None => {}
        }
    }
    let name = field(field(unit, "custom_unit", Some)?, "name", text)?;
    Ok(RegisterUnit::Other(name.unwrap_or_default()))
}

/// 支払いの `source_type` と返金の `destination_type`。`EXTERNAL` と `WALLET` は、`details` の中の種類で決める
fn method(kind: Option<String>, details: Option<&Value>) -> Result<Option<PaymentMethod>, Bad> {
    Ok(match kind.as_deref() {
        None => None,
        Some("CASH") => Some(PaymentMethod::Cash),
        Some("CARD") => Some(PaymentMethod::Card),
        Some("EXTERNAL") => {
            let external = field(details, "external_details", Some)?;
            field(external, "type", text)?.map(|word| match word.as_str() {
                "OTHER_GIFT_CARD" => PaymentMethod::Voucher,
                _ => PaymentMethod::Other(word),
            })
        }
        Some("WALLET") => {
            let wallet = field(details, "wallet_details", Some)?;
            let brand = field(wallet, "brand", text)?;
            brand.or(kind).map(PaymentMethod::Other)
        }
        Some(_) => kind.map(PaymentMethod::Other),
    })
}

/// 返金が指す、返品の注文
pub(super) fn returning_sale(refund: &Value) -> Result<Option<String>, Bad> {
    field(refund, "order_id", text)
}

// ---- 欄の読み方

/// 訳と、応答の一覧・続きの印は、これで読む。欄が無ければ `None`、在れば決まった形だけ。`null` は「無い」とみなさない。
/// 入れ子は、外側の欄が無ければ、中の欄も無い
pub(super) fn field<'a, T>(
    row: impl Into<Option<&'a Value>>,
    name: Bad,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<Option<T>, Bad> {
    let Some(row) = row.into() else {
        return Ok(None);
    };
    let value = row.as_object().ok_or(name)?.get(name);
    value.map(|value| read(value).ok_or(name)).transpose()
}

/// 無ければ読めない欄
pub(super) fn need<'a, T>(
    row: &'a Value,
    name: Bad,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> Result<T, Bad> {
    field(row, name, read)?.ok_or(name)
}

/// 空でない文字
pub(super) fn text(value: &Value) -> Option<String> {
    let text = value.as_str().filter(|text| !text.is_empty());
    text.map(str::to_string)
}

fn time(value: &Value) -> Option<String> {
    instant(value).and(text(value))
}

/// 行の一覧。欄が無ければ空
fn rows(row: &Value, name: Bad) -> Result<impl Iterator<Item = &Value>, Bad> {
    let rows = field(row, name, Value::as_array)?;
    Ok(rows.into_iter().flatten())
}

/// 0 円以上の額
fn yen(money: &Value) -> Option<i64> {
    let amount = money["amount"].as_i64().filter(|amount| *amount >= 0);
    amount.filter(|_| money["currency"] == "JPY")
}

// ---- 新旧（SPEC-SQR-D4）

/// 訳せない記録でも、読めた分だけを持つ
pub(super) fn age(kind: Kind, row: &Value) -> Age {
    let settled = match kind {
        Kind::Order => sale_state(row).map(SaleState::is_settled),
        Kind::Payment => payment_state(row).map(MoneyState::is_settled),
        Kind::Refund => refund_state(row).map(MoneyState::is_settled),
    };
    let version = version(kind, row);
    Age {
        settled: settled.ok(),
        version: version.ok().map(|it| it.unwrap_or(Age::NO_VERSION)),
        updated_at: need(row, "updated_at", instant).ok(),
    }
}

/// 支払いと返金には、番号の順に並ぶ版が無い
fn version(kind: Kind, row: &Value) -> Result<Option<i64>, Bad> {
    match kind {
        Kind::Order => field(row, "version", Value::as_i64),
        Kind::Payment | Kind::Refund => Ok(None),
    }
}

fn sale_state(order: &Value) -> Result<SaleState, Bad> {
    match need(order, "state", Value::as_str)? {
        "COMPLETED" => Ok(SaleState::Completed),
        "CANCELED" => Ok(SaleState::Canceled),
        "OPEN" | "DRAFT" => Ok(SaleState::Open),
        _ => Err("state"),
    }
}

fn payment_state(payment: &Value) -> Result<MoneyState, Bad> {
    match need(payment, "status", Value::as_str)? {
        "COMPLETED" => Ok(MoneyState::Settled),
        "APPROVED" | "PENDING" => Ok(MoneyState::Pending),
        "CANCELED" | "FAILED" => Ok(MoneyState::Failed),
        _ => Err("status"),
    }
}

fn refund_state(refund: &Value) -> Result<MoneyState, Bad> {
    match need(refund, "status", Value::as_str)? {
        "COMPLETED" => Ok(MoneyState::Settled),
        "PENDING" => Ok(MoneyState::Pending),
        "REJECTED" | "FAILED" => Ok(MoneyState::Failed),
        _ => Err("status"),
    }
}

// ---- 訳（SPEC-SQR-D3）

pub(super) fn document(kind: Kind, id: &str, row: &Value) -> Result<RegisterDocument, Bad> {
    Ok(RegisterDocument {
        external_id: id.to_string(),
        version: version(kind, row)?,
        updated_at: need(row, "updated_at", time)?,
        body: match kind {
            Kind::Order => DocumentBody::Sale(sale(row)?),
            Kind::Payment => DocumentBody::Payment(payment(row)?),
            Kind::Refund => DocumentBody::Refund(refund(row)?),
        },
    })
}

fn sale(order: &Value) -> Result<SaleBody, Bad> {
    need(order, "location_id", text)?;
    let state = sale_state(order)?;
    let mut lines = Vec::new();
    for line in rows(order, "line_items")? {
        lines.push(shared(line, Direction::HandedOver)?);
    }
    for back in rows(order, "returns")? {
        for line in rows(back, "return_line_items")? {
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
            SaleState::Completed => Some(need(order, "closed_at", time)?),
            SaleState::Open | SaleState::Canceled => None,
        },
        late_entry: late_entry(order),
        lines,
    })
}

fn returned(back: &Value, line: &Value) -> Result<LineBody, Bad> {
    let body = shared(line, Direction::Returned)?;
    let sale_id = field(back, "source_order_id", text)?;
    let line_id = field(line, "source_line_item_uid", text)?;
    let goods =
        || field(line, "item_type", Value::as_str).map(|kind| kind != Some("CUSTOM_AMOUNT"));
    let original = match (sale_id, line_id) {
        (Some(_), None) if goods()? => return Err("source_line_item_uid"),
        (Some(sale_id), line_id) => Some(OriginalLine { sale_id, line_id }),
        (None, Some(_)) => return Err("source_order_id"),
        // 品の返品を金額だけの返金として渡すと、品が戻らないことに誰も気づけない
        (None, None) if body.item_id.is_none() && goods()? => return Err("catalog_object_id"),
        (None, None) => None,
    };
    Ok(LineBody {
        line_id: json!([need(back, "uid", text)?, body.line_id]).to_string(),
        original,
        ..body
    })
}

/// 名の欄。空の文字は、無いとみなす
fn word(line: &Value, name: Bad) -> Result<Option<&str>, Bad> {
    Ok(field(line, name, Value::as_str)?.filter(|word| !word.is_empty()))
}

/// 渡した行と戻った行で同じ欄
fn shared(line: &Value, direction: Direction) -> Result<LineBody, Bad> {
    let item_id = field(line, "catalog_object_id", text)?;
    let name = if direction == Direction::HandedOver && item_id.is_none() {
        // 商品を選ばずに渡した行だけは、レジで打ったメモを名として残す（TD-1927）
        match word(line, "note")? {
            Some(memo) => memo.to_string(),
            None => word(line, "name")?.unwrap_or_default().to_string(),
        }
    } else {
        let names = [word(line, "name")?, word(line, "variation_name")?];
        names.into_iter().flatten().collect::<Vec<_>>().join(" ")
    };
    Ok(LineBody {
        line_id: need(line, "uid", text)?,
        direction,
        original: None,
        item_id,
        name,
        jan: None,
        quantity: need(line, "quantity", text)?,
        unit: unit(line)?,
        amount_yen: need(line, "total_money", yen)?,
        discount_yen: field(line, "total_discount_money", yen)?.unwrap_or(0),
    })
}

fn payment(payment: &Value) -> Result<PaymentBody, Bad> {
    let (offline, device_at) = offline(payment)?;
    Ok(PaymentBody {
        state: payment_state(payment)?,
        created_at: need(payment, "created_at", time)?,
        // 無いまま渡すと、支払いの額と、会計の「まだ届いていない受取」とで二重に入る
        sale_id: Some(need(payment, "order_id", text)?),
        amount_yen: need(payment, "total_money", yen)?,
        method: method(field(payment, "source_type", text)?, Some(payment))?,
        offline,
        device_at,
    })
}

fn refund(refund: &Value) -> Result<RefundBody, Bad> {
    Ok(RefundBody {
        state: refund_state(refund)?,
        created_at: need(refund, "created_at", time)?,
        sale_id: returning_sale(refund)?,
        amount_yen: need(refund, "amount_money", yen)?,
        method: method(
            field(refund, "destination_type", text)?,
            field(refund, "destination_details", Some)?,
        )?,
    })
}
