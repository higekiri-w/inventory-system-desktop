//! Square の商品を読み、37 が選んだ 1 点を送る（39、SPEC-RSYNC-D2〜D4。D-194 の L3b）
//!
//! 通信はしない。呼ぶ側が渡す `Call`（45 の `Link::call`）に任せる。DB を知らない。

#![allow(clippy::result_large_err)] // 失敗も `Answer` で返す。1 秒に数回なので、写す大きさは効かない

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;
mod translate;

use crate::io::register_item::{Answer, ItemValues, RegisterItem, Sending, Step};
use crate::io::square_api::{CallError, Request};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ops::RangeInclusive;
pub(crate) use translate::Kinds;
use translate::Meaning;

const SEARCH: &str = "/v2/catalog/search";
const RETRIEVE: &str = "/v2/catalog/batch-retrieve";
const WRITE: &str = "/v2/catalog/object";
/// 前に読んだ所と重ねる幅
const OVERLAP: TimeDelta = TimeDelta::seconds(60);

/// 出してよい時刻の範囲。37 の `Sending` から、そのまま渡す
pub(crate) type Within = Option<RangeInclusive<DateTime<Utc>>>;
pub(crate) type Call<'a> = &'a mut dyn FnMut(&Request, Within) -> Result<Value, CallError>;

pub(crate) struct Reading {
    pub items: Vec<RegisterItem>,
    pub kinds: Kinds,
    /// 読み終えた印。中身はこの module だけが読む
    pub mark: String,
}

#[derive(Serialize, Deserialize)]
struct Mark {
    /// 初めのページの `latest_time`
    at: String,
    kinds: Kinds,
}

fn post(path: &'static str, body: Value) -> Request {
    Request {
        path,
        query: Vec::new(),
        body: Some(body),
    }
}

/// 応答の物の一覧。0 件なら、Square は欄ごと省く。知らない形なら None
fn objects(reply: &mut Value) -> Option<Vec<Value>> {
    match reply["objects"].take() {
        Value::Null => Some(Vec::new()),
        Value::Array(objects) => Some(objects),
        _ => None,
    }
}

// ---- 読む（SPEC-RSYNC-D2）

/// `mark` の後に変わった商品か、`mark` が無ければ全部を読む。途中で失敗したら、何も渡さない
pub(crate) fn read(call: Call, location: &str, mark: Option<&str>) -> Option<Reading> {
    let kinds = read_kinds(call)?;
    let mut body = json!({
        "object_types": ["ITEM", "ITEM_VARIATION"],
        "include_deleted_objects": true,
    });
    if let Some(from) = mark.and_then(|mark| since(mark, &kinds)) {
        body["begin_time"] = json!(from);
    }
    let (found, at) = search(call, body)?;
    let mut items = Vec::new();
    for object in &found {
        let external_id = translate::text(&object["id"])?;
        match (object["type"].as_str(), object["is_deleted"] == true) {
            (Some("ITEM"), false) => {
                for color in translate::colors(object) {
                    items.push(translate::color_item(location, &kinds, object, color)?);
                }
            }
            // 37 が持つのは色の番号なので、消えた商品でなく、消えた色を見る
            (Some("ITEM_VARIATION"), true) => items.push(translate::gone(external_id)),
            _ => {}
        }
    }
    let mark = json!(Mark {
        at,
        kinds: kinds.clone()
    });
    Some(Reading {
        items,
        kinds,
        mark: mark.to_string(),
    })
}

/// 変わった分の始まり。印を読めないか、税か単位の意味が変わっていれば、全部を読む
fn since(mark: &str, kinds: &Kinds) -> Option<String> {
    let mark: Mark = serde_json::from_str(mark).ok()?;
    let at = DateTime::parse_from_rfc3339(&mark.at).ok()?.to_utc();
    // 店が税の率を直しても、付いた商品は、変わった分に出ない
    (!kinds.redefines(&mark.kinds))
        .then(|| (at - OVERLAP).to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn read_kinds(call: Call) -> Option<Kinds> {
    let (found, _) = search(call, json!({ "object_types": ["TAX", "MEASUREMENT_UNIT"] }))?;
    Some(Kinds::new(&found))
}

/// 続きが無くなるまで読む。返すのは、物の全部と、初めのページの `latest_time`。
/// どのページにも時刻が在る。無い応答を 0 件と読むと、残りの商品が在ることに気づかず、もう 1 つ作る
fn search(call: Call, mut body: Value) -> Option<(Vec<Value>, String)> {
    body["limit"] = json!(1_000);
    let (mut found, mut at) = (Vec::new(), None);
    loop {
        let mut reply = call(&post(SEARCH, body.clone()), None).ok()?;
        let time = translate::text(&reply["latest_time"])?;
        at.get_or_insert(time);
        found.extend(objects(&mut reply)?);
        match translate::text(&reply["cursor"]) {
            Some(cursor) => body["cursor"] = json!(cursor),
            None => return Some((found, at?)),
        }
    }
}

// ---- 送る（SPEC-RSYNC-D4）

pub(crate) fn send(call: Call, location: &str, kinds: &mut Kinds, sending: &Sending) -> Answer {
    try_send(call, location, kinds, sending).unwrap_or_else(|answer| answer)
}

fn try_send(
    call: Call,
    location: &str,
    kinds: &mut Kinds,
    sending: &Sending,
) -> Result<Answer, Answer> {
    let (external_id, object) = match &sending.step {
        Step::Create(body) => {
            make_missing_kinds(call, kinds, None, body)?;
            let object = translate::new_item(kinds, &sending.product_code, body);
            (None, object)
        }
        Step::Look { external_id } => {
            let (_, now) = look(call, location, kinds, external_id)?;
            return Ok(Answer::NotWritten(now));
        }
        Step::Update {
            external_id,
            seen,
            body,
        } => {
            let (item, now) = look(call, location, kinds, external_id)?;
            // 消えたか、見ていた値と違えば書かない
            let Some(mut item) = item.filter(|_| now.values.as_ref() == Some(seen)) else {
                return Ok(Answer::NotWritten(now));
            };
            make_missing_kinds(call, kinds, Some(seen), body)?;
            translate::edit(&mut item, external_id, location, kinds, seen, body);
            (Some(external_id.as_str()), item)
        }
    };
    let taxes = object["item_data"]["tax_ids"].clone();
    let body = json!({ "idempotency_key": sending.send_key, "object": object });
    let reply = call(&post(WRITE, body), sending.within.clone());
    let reply = reply.map_err(|error| match failed(&error) {
        Answer::Refused => refused_by_tax(call, &taxes),
        answer => answer,
    })?;
    let written = &reply["catalog_object"];
    let color = color_of(written, external_id).ok_or(Answer::Unknown)?;
    let written = translate::color_item(location, kinds, written, color);
    written.map(Answer::Accepted).ok_or(Answer::Unknown)
}

/// 失敗を、商品の答えに直す。読む・商品を書く・税を作るの、どの要求にも当てる
fn failed(error: &CallError) -> Answer {
    match error {
        CallError::NeedsReconnect | CallError::NotSent => Answer::NotSent,
        CallError::Refused {
            status: 400,
            errors,
        } if errors.iter().all(|error| error.code != "VERSION_MISMATCH") => Answer::Refused,
        // 届いたかもしれない。版の競合も、次の回に読み直す
        CallError::Refused { .. } | CallError::Unanswered => Answer::Unknown,
    }
}

/// 消えた税で断られたときのエラーは、税が原因だと分からない。送った税が今も在るかを読み直す
fn refused_by_tax(call: Call, taxes: &Value) -> Answer {
    let taxes = taxes.as_array().map_or(&[][..], Vec::as_slice);
    if taxes.is_empty() {
        return Answer::Refused;
    }
    match read_kinds(call) {
        None => Answer::Unknown,
        Some(kinds) if taxes.iter().all(|id| kinds.has(id)) => Answer::Refused,
        Some(_) => Answer::NotSent,
    }
}

/// 色を番号で読み、その親の商品を番号で読む。消えていれば、商品は None
fn look(
    call: Call,
    location: &str,
    kinds: &Kinds,
    external_id: &str,
) -> Result<(Option<Value>, RegisterItem), Answer> {
    let color = retrieve(call, external_id)?;
    if color["is_deleted"] == true {
        return Ok((None, translate::gone(external_id.to_string())));
    }
    let item_id = translate::text(&color["item_variation_data"]["item_id"]);
    let item = retrieve(call, &item_id.ok_or(Answer::Unknown)?)?;
    // 親の中に無ければ、店がほかの商品へ移した。消えたとは言わず、次に色から読み直す
    let now = color_of(&item, Some(external_id))
        .and_then(|color| translate::color_item(location, kinds, &item, color))
        .ok_or(Answer::Unknown)?;
    Ok((Some(item), now))
}

fn retrieve(call: Call, id: &str) -> Result<Value, Answer> {
    let body = json!({ "object_ids": [id], "include_deleted_objects": true });
    let mut reply = call(&post(RETRIEVE, body), None).map_err(|error| failed(&error))?;
    let found = objects(&mut reply).into_iter().flatten();
    let mut found = found.filter(|object| object["id"] == id);
    found.next().ok_or(Answer::Unknown)
}

/// 版と中身のそろった商品の、頼んだ番号の色。作ったときは、ただ 1 つの色
fn color_of<'a>(item: &'a Value, external_id: Option<&str>) -> Option<&'a Value> {
    let whole = item["version"].is_i64() && item["is_deleted"] != true;
    let mut colors = translate::colors(item).iter().filter(|color| {
        let asked = external_id.is_none_or(|external_id| color["id"] == external_id);
        asked && color["item_variation_data"].is_object()
    });
    colors.next().filter(|_| whole)
}

/// この商品に要る税と単位のうち、無い物だけを作る。`seen` は、直すときに見ていた値
fn make_missing_kinds(
    call: Call,
    kinds: &mut Kinds,
    seen: Option<&ItemValues>,
    body: &ItemValues,
) -> Result<(), Answer> {
    let same_tax = seen.is_some_and(|seen| seen.tax_rate == body.tax_rate);
    let tax = Meaning::of_rate(body.tax_rate.as_deref()).filter(|_| !same_tax);
    let meter = (seen.is_none() && body.meter).then_some(Meaning::Meter);
    for want in [tax, meter].into_iter().flatten() {
        if kinds.find(want).is_some() {
            continue;
        }
        let body = json!({
            "idempotency_key": uuid::Uuid::new_v4().to_string(),
            "object": translate::new_kind(want),
        });
        let reply = call(&post(WRITE, body), None).map_err(|error| failed(&error))?;
        let made = &reply["catalog_object"];
        if !made["version"].is_i64() || kinds.add(made) != Some(want) {
            return Err(Answer::Unknown);
        }
    }
    Ok(())
}
