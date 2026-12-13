//! D-190: 単独表と入庫で共用する商品登録。行ごとの再送や確定は行わない。
use super::*;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct BatchProduct {
    pub row_id: String,
    pub jan_code: Option<String>,
    pub no_jan: bool,
    pub name: String,
    pub department_id: i64,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: ProductTaxRate,
    pub stock_unit: ProductStockUnit,
    pub initial_stock: Option<i64>,
    pub maker_code: Option<String>,
    pub supplier_id: Option<i64>,
    pub pos_stock_sync: bool,
    pub plu_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct BatchConfirmation {
    pub jan_code: String,
    pub existing: Vec<String>,
    pub rows: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct ProductBatchRequest {
    pub idempotency_key: String,
    pub rows: Vec<BatchProduct>,
    pub confirmations: Vec<BatchConfirmation>,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct BatchAssignment {
    pub row_id: String,
    pub product_code: String,
    pub instore_code: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, Type)]
pub struct ProductBatchResult {
    pub rows: Vec<BatchAssignment>,
    pub reassigned: Vec<BatchAssignment>,
    pub warnings: Vec<String>,
}

pub(crate) fn lookup_product_number(
    conn: &DbConnection,
    number: &str,
) -> Result<Vec<ProductWithRelations>, BizError> {
    if number.trim().is_empty() {
        return Err(BizError::ValidationFailed("番号を入力してください".into()));
    }
    Ok(product_repo::lookup_product_number(conn, number.trim())?)
}

fn invalid(row: &str, field: &str, message: &str) -> BizError {
    BizError::ValidationFailedAt {
        field: format!("{row}.{field}"),
        message: message.into(),
    }
}

impl BatchProduct {
    fn as_create(&self) -> Result<ProductCreateRequest, BizError> {
        if self.row_id.trim().is_empty() || self.row_id.len() > 128 {
            return Err(BizError::ValidationFailed(
                "商品の行を識別できません".into(),
            ));
        }
        if self.no_jan == self.jan_code.is_some() {
            return Err(invalid(
                &self.row_id,
                "jan_code",
                "現物のJANを入力するか「番号なし」を選んでください",
            ));
        }
        Ok(ProductCreateRequest {
            name: self.name.clone(),
            jan_code: self.jan_code.clone(),
            department_id: self.department_id,
            stock_unit: self.stock_unit,
            selling_price: self.selling_price,
            cost_price_centi: self.cost_price_centi,
            tax_rate: self.tax_rate,
            maker_code: self.maker_code.clone(),
            supplier_id: self.supplier_id,
            initial_stock: self.initial_stock.unwrap_or_default(),
            pos_stock_sync: self.pos_stock_sync,
            plu_target: self.plu_target,
            reregister: None,
            idempotency_key: String::new(),
            confirmed_candidate_keys: None,
        })
    }
}

pub(crate) fn normalize_confirmations(confirmations: &mut [BatchConfirmation]) {
    for group in confirmations.iter_mut() {
        group.existing.sort();
        group.rows.sort();
    }
    confirmations.sort_by(|a, b| a.jan_code.cmp(&b.jan_code));
}

pub(crate) fn fingerprint<T: Serialize>(value: &T) -> Result<String, BizError> {
    let json = serde_json::to_string(value)
        .map_err(|_| BizError::ValidationFailed("登録内容を照合できません".into()))?;
    Ok(compute_fingerprint(&json, &[]))
}

pub(crate) fn create_product_batch(
    conn: &mut DbConnection,
    mut req: ProductBatchRequest,
) -> Result<ProductBatchResult, BizError> {
    let key = req.idempotency_key.trim();
    if key.is_empty() || key.len() > IDEMPOTENCY_KEY_MAX_LEN || req.rows.is_empty() {
        return Err(BizError::ValidationFailed(
            "登録する商品と再送の鍵が必要です".into(),
        ));
    }
    normalize_confirmations(&mut req.confirmations);
    let fp = format!(
        "batch-v1:{}",
        fingerprint(&(&req.rows, &req.confirmations))?
    );
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(DbError::from)?;
    if let Some((saved, json)) = instore_code_repo::find_create_request(&tx, key)? {
        if saved != fp {
            return Err(BizError::IdempotencyConflict(
                "登録内容が前回と異なります".into(),
            ));
        }
        return serde_json::from_str(&json)
            .map_err(|_| DbError::QueryFailed("表の登録結果を読めません".into()).into());
    }
    let result = match register_rows(&tx, &req.rows, &req.confirmations)? {
        Ok(result) => result,
        Err(conflict) => {
            tx.rollback().map_err(DbError::from)?;
            return Err(conflict.describe(conn)?);
        }
    };
    let json = serde_json::to_string(&result)
        .map_err(|_| DbError::QueryFailed("表の登録結果を記録できません".into()))?;
    instore_code_repo::insert_create_request(&tx, key, &fp, &json)?;
    tx.commit().map_err(DbError::from)?;
    Ok(result)
}

// 競合の説明は書く前の商品から作るため、呼出元が全体を戻してから引く。
pub(crate) struct BatchConflict {
    violation: instore_code::NumberViolation,
    product_code: String,
    jan: Option<String>,
}
impl BatchConflict {
    pub(crate) fn describe(self, conn: &DbConnection) -> Result<BizError, BizError> {
        create_number_error(
            conn,
            &self.violation,
            &self.product_code,
            self.jan.as_deref(),
        )
    }
}

fn group_candidates(
    tx: &DbConnection,
    rows: &[BatchProduct],
    groups: &[BatchConfirmation],
) -> Result<BTreeMap<String, Vec<String>>, BizError> {
    let mut by_jan = BTreeMap::<String, Vec<String>>::new();
    for row in rows {
        if let Some(jan) = &row.jan_code {
            by_jan
                .entry(jan.clone())
                .or_default()
                .push(row.row_id.clone());
        }
    }
    let mut remaining = groups.len();
    for (jan, ids) in &mut by_jan {
        ids.sort();
        let found = product_repo::find_by_jan_code(tx, jan)?;
        let existing: Vec<_> = found.iter().map(|p| p.product_code.clone()).collect();
        let shown = groups.iter().find(|c| c.jan_code == *jan);
        if !existing.is_empty() || ids.len() > 1 || shown.is_some() {
            if !shown.is_some_and(|c| c.existing == existing && c.rows == *ids) {
                return Err(BizError::JanCandidates {
                    message: format!("元JAN {jan} の商品をもう一度確認してください"),
                    candidates: found
                        .into_iter()
                        .map(|p| JanCandidate {
                            product_code: p.product_code,
                            name: p.name,
                        })
                        .collect(),
                });
            }
            remaining -= 1;
        }
        *ids = existing;
    }
    if remaining != 0 {
        return Err(BizError::ValidationFailed(
            "確認した商品と登録内容が異なります".into(),
        ));
    }
    Ok(by_jan)
}

pub(crate) fn register_rows(
    tx: &rusqlite::Transaction<'_>,
    rows: &[BatchProduct],
    groups: &[BatchConfirmation],
) -> Result<Result<ProductBatchResult, BatchConflict>, BizError> {
    let mut ids = BTreeSet::new();
    let mut inputs = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if !ids.insert(&row.row_id) {
            return Err(invalid(&row.row_id, "row_id", "行が重複しています"));
        }
        let req = row.as_create()?;
        validate_create_request(&req, tx).map_err(|e| match e {
            BizError::ValidationFailed(message) => {
                invalid(&row.row_id, "product", &format!("{}行目: {message}", i + 1))
            }
            other => other,
        })?;
        inputs.push(req);
    }
    let mut candidates = group_candidates(tx, rows, groups)?;
    let mut result = ProductBatchResult::default();
    if rows.is_empty() {
        return Ok(Ok(result));
    }
    let before = instore_code::read_number_uses(tx)?;
    let mut occupied = before.clone();
    for jan in candidates.keys() {
        occupied.entry(jan.clone()).or_default();
    }
    let mut changed = BTreeSet::new();
    for (row, mut req) in rows.iter().zip(inputs) {
        if let Some(jan) = &req.jan_code {
            req.confirmed_candidate_keys = candidates.get(jan).cloned();
        }
        let saved = insert_valid_product(tx, &req, &occupied)?;
        if let Some(jan) = &req.jan_code {
            candidates
                .entry(jan.clone())
                .or_default()
                .push(saved.product_code.clone());
        }
        changed.extend(saved.reassigned_product_codes);
        result.warnings.extend(saved.warnings);
        result.rows.push(BatchAssignment {
            row_id: row.row_id.clone(),
            product_code: saved.product_code,
            instore_code: saved.instore_code,
        });
    }
    let after = instore_code::read_number_uses(tx)?;
    if let Some(violation) = instore_code::new_violations(&before, &after)
        .into_iter()
        .next()
    {
        let entry = result.rows.iter().zip(rows).find(|(a, r)| {
            r.jan_code.as_ref() == Some(&violation.number)
                || a.instore_code.as_ref() == Some(&violation.number)
        });
        let (product_code, jan) = entry
            .map(|(a, r)| (a.product_code.clone(), r.jan_code.clone()))
            .unwrap_or_default();
        return Ok(Err(BatchConflict {
            violation,
            product_code,
            jan,
        }));
    }
    for row in &mut result.rows {
        if changed.remove(&row.product_code) {
            row.instore_code = get_product(tx, &row.product_code)?.product.instore_code;
        }
    }
    for key in changed {
        let p = get_product(tx, &key)?.product;
        result.reassigned.push(BatchAssignment {
            row_id: key.clone(),
            product_code: key,
            instore_code: p.instore_code,
        });
    }
    Ok(Ok(result))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(crate) fn example(jan: Option<&str>) -> ProductBatchRequest {
        let rows = ["赤", "青"]
            .into_iter()
            .map(|name| BatchProduct {
                row_id: name.into(),
                name: name.into(),
                jan_code: jan.map(str::to_owned),
                no_jan: jan.is_none(),
                department_id: 1,
                selling_price: 500,
                cost_price_centi: 30000,
                tax_rate: ProductTaxRate::Rate10,
                stock_unit: ProductStockUnit::Ball,
                initial_stock: (name == "赤").then_some(4),
                maker_code: None,
                supplier_id: None,
                plu_target: jan.is_some(),
                pos_stock_sync: true,
            })
            .collect();
        ProductBatchRequest {
            idempotency_key: "batch-replay".into(),
            rows,
            confirmations: jan
                .map(|j| BatchConfirmation {
                    jan_code: j.into(),
                    existing: vec![],
                    rows: vec!["赤".into(), "青".into()],
                })
                .into_iter()
                .collect(),
        }
    }

    #[test]
    fn batch_req101_shared_jan_final_numbers_and_replay() {
        let mut conn = crate::db::init_database(":memory:").unwrap();
        let req = example(Some("01234565"));
        let mut stale = req.clone();
        stale.confirmations.clear();
        assert!(matches!(
            create_product_batch(&mut conn, stale),
            Err(BizError::JanCandidates { .. })
        ));
        let res = create_product_batch(&mut conn, req.clone()).unwrap();
        assert_eq!(res.rows.len(), 2);
        assert!(res.reassigned.is_empty());
        assert_ne!(res.rows[0].instore_code, res.rows[1].instore_code);
        for (i, row) in res.rows.iter().enumerate() {
            let p = get_product(&conn, &row.product_code).unwrap().product;
            assert!(row.instore_code.is_some());
            assert_eq!(row.instore_code, p.instore_code);
            assert_eq!(p.name, ["赤", "青"][i]);
            assert_eq!(p.stock_quantity, [4, 0][i]);
        }
        assert_eq!(lookup_product_number(&conn, "01234565").unwrap().len(), 2);
        let replay = create_product_batch(&mut conn, req.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(res).unwrap(),
            serde_json::to_value(replay).unwrap()
        );
        let mut conflict = req;
        conflict.rows[0].name = "緑".into();
        assert!(matches!(
            create_product_batch(&mut conn, conflict),
            Err(BizError::IdempotencyConflict(_))
        ));
    }
    #[test]
    fn batch_req101_no_jan_requires_explicit_choice() {
        let mut conn = crate::db::init_database(":memory:").unwrap();
        let mut req = example(None);
        req.rows[0].no_jan = false;
        assert!(create_product_batch(&mut conn, req.clone()).is_err());
        req.rows[0].no_jan = true;
        let first = create_product_batch(&mut conn, req.clone()).unwrap();
        let again = create_product_batch(&mut conn, req).unwrap();
        assert_eq!(first.rows[0].product_code, again.rows[0].product_code);
        assert_ne!(first.rows[0].product_code, first.rows[1].product_code);
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM products", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
