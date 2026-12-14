//! REQ-201 / D-191。下書きの入力と確定を分け、確定待ちの同じ要求から再開する。
use super::common::{validate_business_date, IDEMPOTENCY_KEY_MAX_LEN};
use super::receiving::{self, ReceivingCreateRequest, ReceivingCreateResult, ReceivingItemInput};
use crate::biz::{
    product_service::{
        self,
        batch::{self, BatchConfirmation, BatchProduct, ProductBatchResult},
    },
    BizError,
};
use crate::db::{
    product_repo::{ProductStockUnit, ProductTaxRate},
    receiving_draft_repo as repo, receiving_repo, system_repo, DbConnection, DbError,
};
use rusqlite::{Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct DraftNewProduct {
    pub jan_code: String,
    pub no_jan: bool,
    pub department_id: Option<i64>,
    pub selling_price: String,
    pub normal_cost: String,
    pub manual_cost: bool,
    pub maker_code: String,
    pub supplier_id: Option<i64>,
    pub tax_rate: ProductTaxRate,
    pub pos_stock_sync: bool,
    pub plu_target: bool,
    pub editing: bool,
}
#[derive(Debug, Clone, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct DraftLine {
    pub row_id: String,
    pub product_code: Option<String>,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub quantity: String,
    pub cost_price: String,
    pub new_product: Option<DraftNewProduct>,
    // v22 の下書きには自動追加の記録がない。保存済みの明細からは推測しない。
    #[serde(default)]
    pub auto_numbers: Vec<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct DraftInput {
    pub receiving_date: String,
    pub slip_date: Option<String>,
    pub wholesaler_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub note: String,
    pub rows: Vec<DraftLine>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DraftSave {
    pub draft_id: String,
    pub revision: i64,
    pub input: DraftInput,
}
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct DraftCommit {
    pub draft_id: String,
    pub revision: i64,
    pub idempotency_key: String,
    pub confirmations: Vec<BatchConfirmation>,
}
#[derive(Debug, Serialize, Deserialize)]
struct Pending {
    request: DraftCommit,
    fingerprint: String,
}
#[derive(Debug, Serialize, Deserialize, Type)]
pub struct CommittedReceipt {
    pub receipt: ReceivingCreateResult,
    pub products: ProductBatchResult,
}
#[derive(Debug, Serialize, Type)]
pub struct ReceivingDraft {
    pub draft_id: String,
    pub revision: i64,
    pub state: String,
    pub updated_at: String,
    pub input: DraftInput,
    pub pending: Option<DraftCommit>,
    #[serde(default)]
    #[specta(optional)]
    pub committed_request: Option<DraftCommit>,
    pub result: Option<CommittedReceipt>,
    /// None は候補の読取り失敗。照合した結果の空配列と区別する。
    pub review_row_ids: Option<Vec<String>>,
}
#[derive(Debug, Serialize, Type)]
pub struct DraftSummary {
    pub draft_id: String,
    pub revision: i64,
    pub state: String,
    pub updated_at: String,
    pub receiving_date: String,
    pub wholesaler_id: Option<i64>,
    pub names: Vec<String>,
    pub count: usize,
}
fn error(msg: &str) -> BizError {
    BizError::ValidationFailed(msg.into())
}
fn conflict() -> BizError {
    BizError::IdempotencyConflict("入庫の状態が変わりました。保存結果を確認してください".into())
}
fn changed(ok: bool) -> Result<(), BizError> {
    if ok {
        Ok(())
    } else {
        Err(conflict())
    }
}
fn encode<T: Serialize>(input: &T) -> Result<String, BizError> {
    serde_json::to_string(input).map_err(|_| error("入庫の入力を保存できません"))
}
fn decode<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, BizError> {
    serde_json::from_str(json)
        .map_err(|_| DbError::QueryFailed("入庫の保存形式を読み取れません".into()).into())
}
fn begin(conn: &mut DbConnection) -> Result<Transaction<'_>, BizError> {
    Ok(conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(DbError::from)?)
}
fn load(conn: &DbConnection, id: &str) -> Result<repo::Saved, BizError> {
    let row = repo::load(conn, id)?
        .ok_or_else(|| BizError::NotFound("入庫の下書きが見つかりません".into()))?;
    if row.format != 1 {
        return Err(error("この下書きの形式に対応したアプリで開いてください"));
    }
    Ok(row)
}
fn changed_selection(conn: &DbConnection, line: &DraftLine) -> Result<bool, BizError> {
    for number in &line.auto_numbers {
        let matches = batch::lookup_product_number(conn, number)?;
        let mut active = matches
            .iter()
            .map(|p| &p.product)
            .filter(|p| !p.is_discontinued);
        if active.next().map(|p| &p.product_code) != line.product_code.as_ref()
            || active.next().is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn review_rows(conn: &DbConnection, input: &DraftInput) -> Result<Vec<String>, BizError> {
    let mut ids = Vec::new();
    for line in &input.rows {
        if changed_selection(conn, line)? {
            ids.push(line.row_id.clone());
        }
    }
    Ok(ids)
}

fn saved_request(id: &str, row: &repo::Saved) -> Result<Pending, BizError> {
    // 保存した版から確定待ち、確定済みへ進むたびに版が一つ増える。
    let steps = match row.state.as_str() {
        "pending" => 1,
        "committed" => 2,
        _ => return Err(conflict()),
    };
    let saved: Pending = decode(row.request.as_deref().ok_or_else(conflict)?)?;
    let req = &saved.request;
    if req.draft_id != id
        || req.revision < 1
        || req.revision != row.revision - steps
        || row.request_key.as_ref() != Some(&req.idempotency_key)
        // v22 の入力に今の既定値を補う前の、保存当時の JSON を使う。
        || saved.fingerprint != batch::fingerprint(&(req, &row.payload))?
    {
        return Err(conflict());
    }
    Ok(saved)
}

fn matching_request(row: &repo::Saved, req: &DraftCommit) -> Result<Pending, BizError> {
    let saved = saved_request(&req.draft_id, row)?;
    if encode(&saved.request)? != encode(req)? {
        return Err(conflict());
    }
    Ok(saved)
}

fn saved_receipt(row: &repo::Saved) -> Result<CommittedReceipt, BizError> {
    let result: CommittedReceipt = decode(row.result.as_deref().ok_or_else(conflict)?)?;
    if row.record_id != Some(result.receipt.record_id) {
        return Err(conflict());
    }
    Ok(result)
}

pub(crate) fn get_receiving_draft(
    conn: &DbConnection,
    id: &str,
) -> Result<ReceivingDraft, BizError> {
    let row = load(conn, id)?;
    let (pending, committed_request, result) = match row.state.as_str() {
        "pending" => (Some(saved_request(id, &row)?.request), None, None),
        "committed" => {
            let saved = saved_request(id, &row)?;
            let result = saved_receipt(&row)?;
            (None, Some(saved.request), Some(result))
        }
        _ => (None, None, None),
    };
    let input = decode(&row.payload)?;
    // 照合の失敗で保存済みの入力まで隠さない。確定時には書込みロック下で改めて調べる。
    let review_row_ids = if row.state == "editing" {
        review_rows(conn, &input).ok()
    } else {
        Some(Vec::new())
    };
    Ok(ReceivingDraft {
        review_row_ids,
        draft_id: id.into(),
        state: row.state,
        revision: row.revision,
        updated_at: row.updated_at,
        input,
        pending,
        committed_request,
        result,
    })
}

pub(crate) fn list_receiving_drafts(
    conn: &DbConnection,
    view: &str,
    page: u32,
) -> Result<Vec<DraftSummary>, BizError> {
    let (state, additional) = match view {
        "active" => ("editing", Some("pending")),
        "deleted" | "committed" => (view, None),
        _ => return Err(error("下書き一覧の種類が違います")),
    };
    let limit = i64::from(crate::constants::PAGINATION_MAX_PER_PAGE);
    let offset = i64::from(
        page.checked_sub(1)
            .ok_or_else(|| error("ページ番号を確認してください"))?,
    ) * limit;
    repo::list_ids(conn, state, additional, offset, limit)?
        .into_iter()
        .map(|id| {
            let d = load(conn, &id)?;
            let input: DraftInput = decode(&d.payload)?;
            let names = input
                .rows
                .iter()
                .take(3)
                .map(|l| format!("{} {}", l.product_name, l.quantity))
                .collect();
            Ok(DraftSummary {
                draft_id: id,
                revision: d.revision,
                state: d.state,
                updated_at: d.updated_at,
                receiving_date: input.receiving_date,
                wholesaler_id: input.wholesaler_id,
                names,
                count: input.rows.len(),
            })
        })
        .collect()
}

fn valid_draft_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 128
}

fn valid_draft_product(line: &DraftLine) -> bool {
    match (&line.product_code, &line.new_product) {
        (None, Some(_)) => line.auto_numbers.is_empty(),
        (Some(_), None) => {
            let numbers = &line.auto_numbers;
            numbers.iter().all(|n| {
                !n.is_empty()
                    && n.len() <= crate::constants::PRODUCT_CODE_MAX_LEN
                    && n.bytes().all(|b| b.is_ascii_digit())
            }) && numbers.iter().collect::<BTreeSet<_>>().len() == numbers.len()
        }
        _ => false,
    }
}

fn validate_draft_save(req: &DraftSave) -> Result<(), BizError> {
    let invalid = || error("下書きの行を確認してください");
    if !valid_draft_id(&req.draft_id) {
        return Err(invalid());
    }
    let mut ids = BTreeSet::new();
    for line in &req.input.rows {
        if !valid_draft_id(&line.row_id) || !valid_draft_product(line) {
            return Err(invalid());
        }
        if !ids.insert(&line.row_id) {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(crate) fn save_receiving_draft(
    conn: &mut DbConnection,
    req: DraftSave,
) -> Result<i64, BizError> {
    validate_draft_save(&req)?;
    let payload = encode(&req.input)?;
    if payload.len() > 4 * 1024 * 1024 {
        return Err(error("下書きが大きすぎます。明細を分けてください"));
    }
    let tx = begin(conn)?;
    if req.revision > 0 {
        let saved = load(&tx, &req.draft_id)?;
        // 同じ形式番号でも、未知の項目を含む入力を上書きしない。
        if saved.state == "editing" && saved.revision == req.revision {
            decode::<DraftInput>(&saved.payload)?;
        }
    }
    if !repo::save(&tx, &req.draft_id, req.revision, &payload)? {
        let row = load(&tx, &req.draft_id)?;
        if row.state != "editing"
            || row.revision.checked_sub(1) != Some(req.revision)
            || row.payload != payload
        {
            return Err(conflict());
        }
    }
    tx.commit().map_err(DbError::from)?;
    Ok(req.revision + 1)
}

pub(crate) fn set_receiving_draft_deleted(
    conn: &mut DbConnection,
    id: &str,
    revision: i64,
    deleted: bool,
) -> Result<i64, BizError> {
    let (from, to, kind, label) = if deleted {
        (
            "editing",
            "deleted",
            "receiving_draft_delete",
            "入庫下書きを削除しました",
        )
    } else {
        (
            "deleted",
            "editing",
            "receiving_draft_restore",
            "入庫下書きを復帰しました",
        )
    };
    let tx = begin(conn)?;
    changed(repo::transition(&tx, id, revision, from, to, None)?)?;
    system_repo::insert_operation_log(
        &tx,
        &system_repo::NewOperationLog {
            operation_type: kind.into(),
            summary: label.into(),
            detail_json: Some(serde_json::json!({"draft_id":id}).to_string()),
        },
    )?;
    tx.commit().map_err(DbError::from)?;
    Ok(revision + 1)
}

fn integer(text: &str) -> Option<i64> {
    let s = text.trim();
    s.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| s.parse().ok())
        .flatten()
}
fn hundredths(text: &str) -> Option<i64> {
    product_service::parse_hundredths(text.trim()).flatten()
}

fn line_error(row: &DraftLine, new_index: usize, message: &str) -> BizError {
    let label = match &row.product_code {
        Some(code) => format!("商品 {code}"),
        None => format!("新商品{new_index}行目"),
    };
    error(&format!("{label}「{}」: {message}", row.product_name))
}

fn prepare(tx: &Transaction<'_>, input: &DraftInput) -> Result<Vec<BatchProduct>, BizError> {
    validate_business_date(&input.receiving_date)?;
    if let Some(slip) = &input.slip_date {
        validate_business_date(slip)?;
        if slip > &input.receiving_date {
            return Err(error("伝票の日付は届いた日より後にできません"));
        }
    }
    if input.rows.is_empty() {
        return Err(error("入庫する明細を追加してください"));
    }
    let mut new = Vec::new();
    let mut codes = BTreeSet::new();
    for (i, row) in input.rows.iter().enumerate() {
        let next = new.len() + 1;
        let bad = |msg: &str| line_error(row, next, msg);
        match (&row.product_code, &row.new_product) {
            (Some(code), None) => {
                if !codes.insert(code) {
                    return Err(bad("同じ商品が複数の行にあります"));
                }
                if changed_selection(tx, row)? {
                    return Err(bad(
                        "番号に一致する商品が変わりました。商品を確認してください",
                    ));
                }
                let product = product_service::get_product(tx, code)
                    .map_err(|e| match e {
                        BizError::NotFound(msg) => BizError::NotFound(format!(
                            "{}行目「{}」: {msg}",
                            i + 1,
                            row.product_name
                        )),
                        other => other,
                    })?
                    .product;
                if product.is_discontinued
                    || row.stock_unit != product.stock_unit
                    || product.name != row.product_name
                {
                    return Err(bad("商品の内容が変わりました。選び直してください"));
                }
            }
            (None, Some(p)) => {
                if p.editing {
                    return Err(bad("新商品の入力を終えて明細に追加してください"));
                }
                let jan = p.jan_code.trim();
                new.push(BatchProduct {
                    row_id: row.row_id.clone(),
                    name: row.product_name.trim().into(),
                    jan_code: (!jan.is_empty()).then(|| jan.into()),
                    no_jan: p.no_jan,
                    stock_unit: row.stock_unit,
                    department_id: p.department_id.ok_or_else(|| bad("部門を選んでください"))?,
                    selling_price: integer(&p.selling_price)
                        .ok_or_else(|| bad("売価を確認してください"))?,
                    cost_price_centi: hundredths(&p.normal_cost)
                        .ok_or_else(|| bad("通常原価を確認してください"))?,
                    initial_stock: None,
                    maker_code: (!p.maker_code.trim().is_empty())
                        .then(|| p.maker_code.trim().into()),
                    supplier_id: p.supplier_id,
                    tax_rate: p.tax_rate,
                    pos_stock_sync: p.pos_stock_sync,
                    plu_target: p.plu_target,
                });
            }
            _ => return Err(bad("商品の指定に誤りがあります")),
        }
    }
    Ok(new)
}

fn receipt(
    input: &DraftInput,
    products: &ProductBatchResult,
    key: &str,
) -> Result<ReceivingCreateRequest, BizError> {
    let codes: BTreeMap<_, _> = products
        .rows
        .iter()
        .map(|a| (&a.row_id, &a.product_code))
        .collect();
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    let mut new_index = 0;
    for l in &input.rows {
        if l.product_code.is_none() {
            new_index += 1;
        }
        let code = l
            .product_code
            .as_ref()
            .or_else(|| codes.get(&l.row_id).copied())
            .ok_or_else(conflict)?;
        if !seen.insert(code) {
            return Err(error("同じ商品の行をまとめてください"));
        }
        let quantity = if l.stock_unit == ProductStockUnit::M {
            hundredths(&l.quantity)
        } else {
            integer(&l.quantity)
        };
        items.push(ReceivingItemInput {
            product_code: code.clone(),
            quantity: quantity.ok_or_else(|| line_error(l, new_index, "数量を確認してください"))?,
            cost_price_centi: hundredths(&l.cost_price)
                .ok_or_else(|| line_error(l, new_index, "実原価を確認してください"))?,
        });
    }
    Ok(ReceivingCreateRequest {
        idempotency_key: key.into(),
        supplier_id: input.supplier_id,
        receiving_date: input.receiving_date.clone(),
        slip_date: input.slip_date.clone(),
        wholesaler_id: input.wholesaler_id,
        note: (!input.note.trim().is_empty()).then(|| input.note.trim().into()),
        items,
    })
}

// 確定待ちを先に残す。応答を失っても同じ版・同じ要求以外では確定できない。
fn reserve(
    conn: &mut DbConnection,
    req: &DraftCommit,
) -> Result<Option<CommittedReceipt>, BizError> {
    let key = &req.idempotency_key;
    if key.trim().is_empty() || key.trim() != key || key.len() > IDEMPOTENCY_KEY_MAX_LEN {
        return Err(error("入庫の再送キーを確認してください"));
    }
    let tx = begin(conn)?;
    let row = load(&tx, &req.draft_id)?;
    if matches!(row.state.as_str(), "pending" | "committed") {
        matching_request(&row, req)?;
        if row.state == "committed" {
            let mut result = saved_receipt(&row)?;
            result.receipt.created = false;
            result.receipt.idempotent_replay = true;
            result.receipt.cost_diffs.clear();
            return Ok(Some(result));
        }
        return Ok(None);
    }
    if row.state != "editing"
        || req.revision != row.revision
        || repo::has_request(&tx, key)?
        || receiving_repo::find_receiving_by_idempotency_key(&tx, key)?.is_some()
    {
        return Err(conflict());
    }
    let pending = encode(&Pending {
        request: req.clone(),
        fingerprint: batch::fingerprint(&(req, &row.payload))?,
    })?;
    changed(repo::transition(
        &tx,
        &req.draft_id,
        req.revision,
        "editing",
        "pending",
        Some((key, &pending)),
    )?)?;
    tx.commit().map_err(DbError::from)?;
    Ok(None)
}

fn apply(conn: &mut DbConnection, req: &DraftCommit) -> Result<CommittedReceipt, BizError> {
    let tx = begin(conn)?;
    let row = load(&tx, &req.draft_id)?;
    if row.state != "pending" {
        return Err(conflict());
    }
    let fp = matching_request(&row, req)?.fingerprint;
    let input: DraftInput = decode(&row.payload)?;
    let lines = prepare(&tx, &input)?;
    let products = match batch::register_rows(&tx, &lines, &req.confirmations)? {
        Ok(result) => result,
        Err(violation) => {
            tx.rollback().map_err(DbError::from)?;
            return Err(violation.describe(conn)?);
        }
    };
    let req_data = receipt(&input, &products, &req.idempotency_key)?;
    receiving::validate_receipt(&tx, &req_data)?;
    let receipt = receiving::write_receipt(
        &tx,
        &req_data,
        req.idempotency_key.clone(),
        format!("draft-v1:{fp}"),
    )?;
    if !receipt.created {
        return Err(conflict());
    }
    let mut result = CommittedReceipt { receipt, products };
    let id = result.receipt.record_id;
    changed(repo::finish(
        &tx,
        &req.draft_id,
        row.revision,
        &req.idempotency_key,
        id,
        &encode(&result)?,
    )?)?;
    tx.commit().map_err(DbError::from)?;
    result.receipt.cost_diffs = receiving::detect_cost_diffs(conn, &req_data, id);
    Ok(result)
}

pub(crate) fn commit_receiving_draft(
    conn: &mut DbConnection,
    mut req: DraftCommit,
) -> Result<CommittedReceipt, BizError> {
    batch::normalize_confirmations(&mut req.confirmations);
    if let Some(previous) = reserve(conn, &req)? {
        return Ok(previous);
    }
    match apply(conn, &req) {
        Ok(result) => Ok(result),
        Err(e) => {
            // 失敗が返っても、別の実行が確定済みなら入力中に戻してはならない。
            let tx = begin(conn)?;
            let row = load(&tx, &req.draft_id)?;
            if row.state == "pending" {
                matching_request(&row, &req)?;
                changed(repo::transition(
                    &tx,
                    &req.draft_id,
                    row.revision,
                    "pending",
                    "editing",
                    None,
                )?)?;
                tx.commit().map_err(DbError::from)?;
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests;
