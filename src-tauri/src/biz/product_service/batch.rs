//! D-191: 単独表と入庫で共用する商品登録。行ごとの再送や確定は行わない。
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
    pub price_changes: Vec<BatchPriceChange>,
}

/// 店の商品 1 つの売価・原価の直し。null の項目には触れない（BIZ-01-D14）
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct BatchPriceChange {
    pub product_code: String,
    pub selling_price: Option<i64>,
    pub cost_price_centi: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct BatchPriceResult {
    pub product_code: String,
    pub product_name: String,
    pub old_selling_price: i64,
    pub new_selling_price: i64,
    pub old_cost_price_centi: i64,
    pub new_cost_price_centi: i64,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct BatchAssignment {
    pub row_id: String,
    pub product_code: String,
    pub product_name: String,
    pub instore_code: Option<String>,
    pub sales_number: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, Type)]
pub struct ProductBatchResult {
    pub rows: Vec<BatchAssignment>,
    pub reassigned: Vec<BatchAssignment>,
    pub warnings: Vec<String>,
    pub price_changes: Vec<BatchPriceResult>,
}

#[derive(Debug, Serialize, Type)]
pub struct UnconfirmedProductBatch {
    pub idempotency_key: String,
    pub created_at: String,
    pub result: ProductBatchResult,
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
    fn row_error(&self, index: usize, err: BizError) -> BizError {
        let prefix =
            |message: String| format!("新商品{}行目「{}」: {message}", index + 1, self.name);
        match err {
            BizError::ValidationFailed(message) => {
                invalid(&self.row_id, "product", &prefix(message))
            }
            BizError::ValidationFailedAt { message, field } => BizError::ValidationFailedAt {
                message: prefix(message),
                field,
            },
            BizError::NotFound(message) => BizError::NotFound(prefix(message)),
            BizError::DuplicateProductCode(message) => {
                BizError::DuplicateProductCode(prefix(message))
            }
            other => other,
        }
    }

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

fn read_batch_result(json: &str) -> Result<ProductBatchResult, BizError> {
    serde_json::from_str(json)
        .map_err(|_| DbError::QueryFailed("表の登録結果を読めません".into()).into())
}

pub(crate) fn get_unconfirmed_product_batch(
    conn: &DbConnection,
) -> Result<Option<UnconfirmedProductBatch>, BizError> {
    let Some((idempotency_key, created_at, json)) =
        instore_code_repo::find_unconfirmed_batch(conn)?
    else {
        return Ok(None);
    };
    Ok(Some(UnconfirmedProductBatch {
        idempotency_key,
        created_at,
        result: read_batch_result(&json)?,
    }))
}

pub(crate) fn acknowledge_product_batch(conn: &DbConnection, key: &str) -> Result<(), BizError> {
    if key.trim().is_empty()
        || key.len() > IDEMPOTENCY_KEY_MAX_LEN
        || !instore_code_repo::acknowledge_batch(conn, key)?
    {
        return Err(BizError::ValidationFailed(
            "対象の登録結果が見つかりません。まとめて登録の結果を読み直してください".into(),
        ));
    }
    Ok(())
}

pub(crate) fn create_product_batch(
    conn: &mut DbConnection,
    mut req: ProductBatchRequest,
) -> Result<ProductBatchResult, BizError> {
    let key = req.idempotency_key.trim();
    if key.is_empty()
        || key.len() > IDEMPOTENCY_KEY_MAX_LEN
        || (req.rows.is_empty() && req.price_changes.is_empty())
    {
        return Err(BizError::ValidationFailed(
            "登録する商品と再送の鍵が必要です".into(),
        ));
    }
    normalize_confirmations(&mut req.confirmations);
    let fp = format!(
        "{}{}",
        instore_code_repo::BATCH_FINGERPRINT_PREFIX,
        fingerprint(&(&req.rows, &req.confirmations, &req.price_changes))?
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
        return read_batch_result(&json);
    }
    if instore_code_repo::find_unconfirmed_batch(&tx)?.is_some() {
        return Err(BizError::ValidationFailed(
            "前回のまとめて登録の結果が未確認です。結果を確認してから登録してください".into(),
        ));
    }
    let price_changes = revise_prices(&tx, &req.price_changes)?;
    let mut result = match register_rows(&tx, &req.rows, &req.confirmations)? {
        Ok(result) => result,
        Err(conflict) => {
            tx.rollback().map_err(DbError::from)?;
            return Err(conflict.describe(conn)?);
        }
    };
    result.price_changes = price_changes;
    let json = serde_json::to_string(&result)
        .map_err(|_| DbError::QueryFailed("表の登録結果を記録できません".into()))?;
    instore_code_repo::insert_create_request(&tx, key, &fp, &json)?;
    tx.commit().map_err(DbError::from)?;
    Ok(result)
}

/// 選んだ項目だけを、1 商品の改定と同じ関数で書く。今と同じ値の直しは結果に入れない（30 §4.8.1）
fn revise_prices(
    tx: &rusqlite::Transaction<'_>,
    changes: &[BatchPriceChange],
) -> Result<Vec<BatchPriceResult>, BizError> {
    let mut seen = BTreeSet::new();
    let mut results = Vec::new();
    for change in changes {
        let code = &change.product_code;
        let product = product_repo::find_by_product_code(tx, code)?
            .ok_or_else(|| invalid(code, "price", "商品が見つかりません"))?
            .product;
        let stop =
            |message: &str| invalid(code, "price", &format!("「{}」: {message}", product.name));
        if !seen.insert(code) {
            return Err(stop("2 行で変えようとしています"));
        }
        let new_selling_price = change.selling_price.unwrap_or(product.selling_price);
        let new_cost_price_centi = change.cost_price_centi.unwrap_or(product.cost_price_centi);
        let revised = revise_price_in(
            tx,
            PriceRevisionInput {
                product_code: code.clone(),
                new_selling_price,
                new_cost_price_centi,
                assign_supplier_id: None,
            },
        )
        .map_err(|error| match error {
            BizError::ValidationFailed(message) => stop(&message),
            other => other,
        })?;
        if revised.changed {
            results.push(BatchPriceResult {
                product_code: code.clone(),
                product_name: product.name,
                old_selling_price: product.selling_price,
                new_selling_price,
                old_cost_price_centi: product.cost_price_centi,
                new_cost_price_centi,
            });
        }
    }
    Ok(results)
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
                    message: format!(
                        "元JAN {jan}（{}）の商品をもう一度確認してください",
                        rows.iter()
                            .filter(|row| row.jan_code.as_ref() == Some(jan))
                            .map(|row| row.name.as_str())
                            .collect::<Vec<_>>()
                            .join("、")
                    ),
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
        let req = row.as_create().map_err(|e| row.row_error(i, e))?;
        validate_create_request(&req, tx).map_err(|e| row.row_error(i, e))?;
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
    for (i, (row, mut req)) in rows.iter().zip(inputs).enumerate() {
        if let Some(jan) = &req.jan_code {
            req.confirmed_candidate_keys = candidates.get(jan).cloned();
        }
        let saved = insert_valid_product(tx, &req, &occupied).map_err(|e| row.row_error(i, e))?;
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
            product_name: req.name,
            instore_code: saved.instore_code,
            sales_number: None,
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
    for (row, source) in result.rows.iter_mut().zip(rows) {
        if changed.remove(&row.product_code) {
            row.instore_code = get_product(tx, &row.product_code)?.product.instore_code;
        }
        row.sales_number = row
            .instore_code
            .as_ref()
            .or(source.jan_code.as_ref())
            .filter(|number| instore_code::is_valid_sales_number(number))
            .cloned();
    }
    for key in changed {
        let p = get_product(tx, &key)?.product;
        result.reassigned.push(BatchAssignment {
            row_id: key.clone(),
            product_code: key,
            product_name: p.name,
            sales_number: p
                .instore_code
                .as_ref()
                .or(p.jan_code.as_ref())
                .filter(|number| instore_code::is_valid_sales_number(number))
                .cloned(),
            instore_code: p.instore_code,
        });
    }
    Ok(Ok(result))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::biz::product_service::tests::{
        allocation_state, default_create_request, instore, seed_jan_product,
    };
    use crate::db::{init_database, test_support::setup_test_db};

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
            price_changes: vec![],
        }
    }

    #[test]
    fn test_batch_req101_restart_after_lost_registration_and_acknowledgement() {
        // REQ-101 / TD-1453: 登録直後と確認直後の応答を失い、どちらも再起動する。
        let (dir, mut db) = setup_test_db();
        let reopen = || init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
        let req = example(None);
        let saved = create_product_batch(&mut db, req.clone()).unwrap();
        db.execute("UPDATE products SET name='変更後'", []).unwrap();
        drop(db);
        let db = reopen();
        let pending = get_unconfirmed_product_batch(&db).unwrap().unwrap();
        assert_eq!(pending.idempotency_key, req.idempotency_key);
        assert!(!pending.created_at.is_empty());
        assert_eq!(pending.result.rows.len(), 2);
        for (row, name, group) in [
            (&pending.result.rows[0], "赤", 1),
            (&pending.result.rows[1], "青", 2),
        ] {
            assert_eq!(row.product_name, name);
            assert_eq!(row.instore_code, Some(instore(1, group, 1)));
        }
        assert_eq!(
            serde_json::to_value(pending.result).unwrap(),
            serde_json::to_value(&saved).unwrap()
        );
        assert!(get_unconfirmed_product_batch(&db).unwrap().is_some());
        acknowledge_product_batch(&db, &req.idempotency_key).unwrap();
        drop(db);
        let mut db = reopen();
        acknowledge_product_batch(&db, &req.idempotency_key).unwrap();
        assert!(get_unconfirmed_product_batch(&db).unwrap().is_none());
        let mut next = req.clone();
        next.idempotency_key = "next".into();
        create_product_batch(&mut db, next).unwrap();
        let replay = create_product_batch(&mut db, req).unwrap();
        assert_eq!(
            serde_json::to_value(replay).unwrap(),
            serde_json::to_value(saved).unwrap()
        );
        acknowledge_product_batch(&db, &pending.idempotency_key).unwrap();
        assert_eq!(
            get_unconfirmed_product_batch(&db)
                .unwrap()
                .unwrap()
                .idempotency_key,
            "next"
        );
        assert_eq!(allocation_state(&db), (5, 4, 4, 4, 2));
    }

    #[test]
    fn test_batch_req101_wrong_key_failed_ack_or_unreadable_result_does_not_clear_pending() {
        let mut db = init_database(":memory:").unwrap();
        let single = default_create_request();
        let key = single.idempotency_key.clone();
        create_product(&mut db, single).unwrap();
        assert!(get_unconfirmed_product_batch(&db).unwrap().is_none());
        let req = example(None);
        create_product_batch(&mut db, req.clone()).unwrap();
        for wrong in [key.as_str(), "unknown", ""] {
            assert!(acknowledge_product_batch(&db, wrong).is_err());
        }
        db.execute_batch(
            "CREATE TRIGGER fail_ack BEFORE UPDATE OF batch_unconfirmed ON product_create_requests
             BEGIN SELECT RAISE(ABORT,'blocked'); END;",
        )
        .unwrap();
        assert!(acknowledge_product_batch(&db, &req.idempotency_key).is_err());
        assert_eq!(
            get_unconfirmed_product_batch(&db)
                .unwrap()
                .unwrap()
                .idempotency_key,
            req.idempotency_key
        );
        db.execute(
            "UPDATE product_create_requests SET result_json='{' WHERE batch_unconfirmed=1",
            [],
        )
        .unwrap();
        assert!(get_unconfirmed_product_batch(&db).is_err());
        assert!(create_product_batch(&mut db, req).is_err());
    }

    #[test]
    fn test_batch_req101_failed_result_write_rolls_back_products_and_numbers() {
        let mut db = init_database(":memory:").unwrap();
        db.execute_batch(
            "CREATE TRIGGER fail_save AFTER INSERT ON product_create_requests
             WHEN NEW.batch_unconfirmed = 1 BEGIN SELECT RAISE(ABORT,'blocked'); END;",
        )
        .unwrap();
        assert!(matches!(
            create_product_batch(&mut db, example(None)),
            Err(BizError::DatabaseError(_))
        ));
        assert!(get_unconfirmed_product_batch(&db).unwrap().is_none());
        assert_eq!(allocation_state(&db), (1, 0, 0, 0, 0));
    }

    #[test]
    fn test_batch_req101_issue_skips_later_rows_external_jan() {
        // BIZ-01-D12: 先頭行の発番候補を、まだ書いていない次の行が元JANとして使う。
        let mut db = init_database(":memory:").unwrap();
        let mut req = example(None);
        let external = instore(1, 1, 1);
        req.rows[1].jan_code = Some(external.clone());
        req.rows[1].no_jan = false;

        let result = create_product_batch(&mut db, req).unwrap();
        let issued = &result.rows[0];
        let scanned = &result.rows[1];
        assert_eq!(issued.instore_code, Some(instore(1, 1, 2)));
        assert_eq!(issued.sales_number, issued.instore_code);
        assert_eq!(scanned.product_code, external);
        assert_eq!(scanned.instore_code, None);
        assert_eq!(scanned.sales_number, Some(external));
        assert_eq!(allocation_state(&db), (2, 1, 1, 2, 1));
    }

    #[test]
    fn test_batch_req103_lookup_keeps_all_matches_beyond_first_page() {
        let mut db = init_database(":memory:").unwrap();
        for i in 0..=10 {
            let key = format!("P{i:02}");
            seed_jan_product(&db, &key, Some("01234565"));
            if (1..10).contains(&i) {
                toggle_discontinue(&mut db, &key).unwrap();
            }
        }
        let found = lookup_product_number(&db, "01234565").unwrap();
        assert_eq!(found.len(), 11);
        let active: Vec<_> = found
            .iter()
            .filter(|row| !row.product.is_discontinued)
            .map(|row| row.product.product_code.as_str())
            .collect();
        assert_eq!(active, ["P00", "P10"]);
    }

    #[test]
    fn test_batch_req101_confirmed_set_includes_discontinued_and_ignores_order() {
        let mut db = init_database(":memory:").unwrap();
        let jan = "01234565";
        for key in ["B", "OLD", "A"] {
            seed_jan_product(&db, key, Some(jan));
        }
        toggle_discontinue(&mut db, "OLD").unwrap();
        let mut req = example(Some(jan));
        req.confirmations[0].existing = vec!["B".into(), "A".into()];
        let before = allocation_state(&db);
        assert!(matches!(
            create_product_batch(&mut db, req.clone()),
            Err(BizError::JanCandidates { candidates, .. })
                if candidates.iter().any(|p| p.product_code == "OLD")
        ));
        assert_eq!(allocation_state(&db), before);

        req.confirmations[0].existing.insert(0, "OLD".into());
        let result = create_product_batch(&mut db, req.clone()).unwrap();
        assert_eq!(result.rows.len(), 2);
        assert_eq!(result.reassigned.len(), 3);
        assert!(get_product(&db, "OLD").unwrap().product.is_discontinued);
        req.confirmations[0].existing.reverse();
        let replay = create_product_batch(&mut db, req).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::to_value(replay).unwrap()
        );
    }

    #[test]
    fn test_batch_req101_shared_jan_final_numbers_and_replay() {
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
            assert_eq!(row.sales_number, p.instore_code);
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
    fn test_batch_req101_zero_jan_is_not_a_sales_number_even_after_reopening() {
        let mut db = crate::db::init_database(":memory:").unwrap();
        let mut req = example(Some("00000000"));
        req.rows.truncate(1);
        req.confirmations.clear();
        let result = create_product_batch(&mut db, req).unwrap();
        let restored = get_unconfirmed_product_batch(&db).unwrap().unwrap().result;
        for row in [&result.rows[0], &restored.rows[0]] {
            assert_eq!(row.product_code, "00000000");
            assert_eq!(row.sales_number, None);
        }
    }

    #[test]
    fn test_batch_req101_no_jan_requires_explicit_choice() {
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

    fn price_change(
        code: &str,
        selling_price: Option<i64>,
        cost_price_centi: Option<i64>,
    ) -> BatchPriceChange {
        BatchPriceChange {
            product_code: code.into(),
            selling_price,
            cost_price_centi,
        }
    }

    /// 売価 500 円・原価 83.33 円の店の商品 3 つ
    fn seed_priced(conn: &DbConnection) {
        for code in ["P-1", "P-2", "P-3"] {
            seed_jan_product(conn, code, None);
            conn.execute(
                "UPDATE products SET name = '白', maker_code = 'M-1', selling_price = 500,
                        cost_price_centi = 8333, updated_at = '2026-01-01T00:00:00'
                 WHERE product_code = ?1",
                [code],
            )
            .unwrap();
        }
    }

    fn history(conn: &DbConnection, code: &str) -> Vec<(i64, i64, i64, i64)> {
        list_price_history(conn, code.into(), 10)
            .unwrap()
            .iter()
            .map(|h| {
                (
                    h.old_selling_price,
                    h.new_selling_price,
                    h.old_cost_price_centi,
                    h.new_cost_price_centi,
                )
            })
            .collect()
    }

    #[test]
    fn test_batch_req104_price_change_touches_only_the_chosen_field() {
        // REQ-104 / BIZ-01-D14
        let (dir, mut conn) = setup_test_db();
        seed_priced(&conn);
        let [mut one, mut two, three] =
            ["P-1", "P-2", "P-3"].map(|code| get_product(&conn, code).unwrap());
        let mut req = example(None);
        req.rows.clear();
        req.price_changes = vec![
            price_change("P-1", Some(520), None),
            price_change("P-3", Some(500), None),
            price_change("P-2", None, Some(9000)),
        ];
        let saved = create_product_batch(&mut conn, req.clone()).unwrap();
        let changed: Vec<_> = saved
            .price_changes
            .iter()
            .map(|c| (c.product_code.as_str(), c.product_name.as_str()))
            .collect();
        assert_eq!(changed, [("P-1", "白"), ("P-2", "白")]);

        // 商品の全部の列のうち、違うのは選んだ項目と更新日時だけ
        let now = ["P-1", "P-2", "P-3"].map(|code| get_product(&conn, code).unwrap());
        assert_ne!(now[0].product.updated_at, one.product.updated_at);
        assert_ne!(now[1].product.updated_at, two.product.updated_at);
        one.product.selling_price = 520;
        one.product.updated_at = now[0].product.updated_at.clone();
        two.product.cost_price_centi = 9000;
        two.product.updated_at = now[1].product.updated_at.clone();
        assert_eq!(format!("{now:?}"), format!("{:?}", [one, two, three]));

        // 同じ内容をもう一度送ると同じ結果が返り、履歴とログは増えない
        let replay = create_product_batch(&mut conn, req.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(replay).unwrap(),
            serde_json::to_value(&saved).unwrap()
        );
        assert_eq!(history(&conn, "P-1"), [(500, 520, 8333, 8333)]);
        assert_eq!(history(&conn, "P-2"), [(500, 500, 8333, 9000)]);
        assert_eq!(history(&conn, "P-3"), []);
        let logs: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'product_price_revise'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(logs, 2);

        // 起動し直しても、未確認の結果から前と後の値を読める
        drop(conn);
        let mut conn = init_database(dir.path().join("test.db").to_str().unwrap()).unwrap();
        let kept = get_unconfirmed_product_batch(&conn)
            .unwrap()
            .unwrap()
            .result
            .price_changes;
        assert_eq!(kept.len(), 2);
        let (selling, cost) = (&kept[0], &kept[1]);
        assert_eq!(
            (selling.old_selling_price, selling.new_selling_price),
            (500, 520)
        );
        assert_eq!(
            (cost.old_cost_price_centi, cost.new_cost_price_centi),
            (8333, 9000)
        );

        // 同じ鍵で、売価か原価の片方だけを替えた要求は断る
        let mut other_selling = req.clone();
        other_selling.price_changes[0].selling_price = Some(530);
        let mut other_cost = req.clone();
        other_cost.price_changes[2].cost_price_centi = Some(9001);
        for other in [other_selling, other_cost] {
            assert!(matches!(
                create_product_batch(&mut conn, other),
                Err(BizError::IdempotencyConflict(_))
            ));
        }

        // 前の結果が未確認の間は、直しだけの新しい要求も断る
        req.idempotency_key = "next".into();
        assert!(matches!(
            create_product_batch(&mut conn, req),
            Err(BizError::ValidationFailed(_))
        ));
    }

    #[test]
    fn test_batch_req104_price_change_writes_both_prices() {
        // REQ-104 / BIZ-01-D14
        let mut conn = init_database(":memory:").unwrap();
        seed_priced(&conn);
        let mut expected = get_product(&conn, "P-1").unwrap();
        let mut req = example(None);
        req.rows.clear();
        req.price_changes = vec![price_change("P-1", Some(525), Some(8001))];
        let saved = create_product_batch(&mut conn, req).unwrap();
        assert_eq!(
            serde_json::to_value(saved.price_changes).unwrap(),
            serde_json::json!([{
                "product_code": "P-1",
                "product_name": "白",
                "old_selling_price": 500,
                "new_selling_price": 525,
                "old_cost_price_centi": 8333,
                "new_cost_price_centi": 8001,
            }])
        );
        let now = get_product(&conn, "P-1").unwrap();
        expected.product.selling_price = 525;
        expected.product.cost_price_centi = 8001;
        expected.product.updated_at = now.product.updated_at.clone();
        assert_eq!(format!("{now:?}"), format!("{expected:?}"));
        assert_eq!(history(&conn, "P-1"), [(500, 525, 8333, 8001)]);
    }

    #[test]
    fn test_batch_req104_bad_price_change_undoes_everything() {
        // REQ-104 / BIZ-01-D14
        let (_dir, mut conn) = setup_test_db();
        seed_priced(&conn);
        let state = |conn: &DbConnection| {
            let products = ["P-1", "P-2", "P-3"].map(|code| get_product(conn, code).unwrap());
            let written: i64 = conn
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM price_history) + (SELECT COUNT(*) FROM operation_logs)",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            (allocation_state(conn), written, format!("{products:?}"))
        };
        let before = state(&conn);
        let mut good = example(None);
        good.price_changes = vec![price_change("P-1", Some(520), None)];

        for (bad, text) in [
            (price_change("P-2", Some(-1), None), "「白」: 売価は0以上"),
            (price_change("P-2", None, Some(-1)), "「白」: 原価は0以上"),
            (
                price_change("P-1", Some(530), None),
                "「白」: 2 行で変えようとしています",
            ),
            (price_change("P-9", Some(520), None), "商品が見つかりません"),
        ] {
            let mut req = good.clone();
            let expected_field = format!("{}.price", bad.product_code);
            req.price_changes.push(bad);
            match create_product_batch(&mut conn, req) {
                Err(BizError::ValidationFailedAt { field, message }) => {
                    assert_eq!(field, expected_field);
                    assert!(message.starts_with(text), "{message}");
                    assert!(!message.contains("P-"), "{message}");
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(state(&conn), before);
        }

        // 新しい商品の行が断られても、先に書いた売価が戻る
        let mut req = good.clone();
        req.rows[1].name = " ".into();
        assert!(create_product_batch(&mut conn, req).is_err());
        assert_eq!(state(&conn), before);

        // どちらも空なら断る
        let mut req = good.clone();
        req.rows.clear();
        req.price_changes.clear();
        assert!(create_product_batch(&mut conn, req).is_err());

        let saved = create_product_batch(&mut conn, good).unwrap();
        assert_eq!((saved.rows.len(), saved.price_changes.len()), (2, 1));
    }
}
