//! 商品管理の業務ロジック（BIZ-01）
//!
//! 30-biz-product-service.md §4 に基づく実装。
//! IO層の関数を組み合わせ、トランザクション制御付きの業務ロジックを提供する。

use crate::db::instore_code_repo;
use crate::db::product_repo::{self, NewPriceHistory, NewProduct, ProductUpdates};
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::{inventory_repo, DbConnection, DbError, PaginatedResult};

use super::instore_code;
use super::inventory_service::{compute_fingerprint, IDEMPOTENCY_KEY_MAX_LEN};
use super::stock_ledger::recompute_stock;
use super::unit_amount::{stock_unit_kind, StockUnitKind};
use super::{jan_code, BizError};
use crate::constants::{MAX_COST_PRICE_CENTI, MAX_SELLING_PRICE, MAX_STOCK_QUANTITY};
use crate::db::inventory_repo::{MovementType, NewMovement};
use crate::db::product_repo::{
    Product, ProductSearchQuery, ProductStockUnit, ProductTaxRate, ProductWithRelations,
};

pub use crate::db::product_repo::PriceHistoryEntry;

pub(crate) mod batch;
pub(crate) mod csv_rows;
mod supplier;
#[cfg(test)]
pub(crate) mod tests;

pub use crate::db::product_repo::PartnerKind;
pub use supplier::{
    create_supplier, create_wholesaler, list_suppliers, list_suppliers_with_usage,
    list_wholesalers, merge_partners, rename_supplier, set_supplier_default_wholesaler,
    undo_partner_merge, update_wholesaler, SupplierWithUsage,
};

// ---------------------------------------------------------------------------
// 型定義
// ---------------------------------------------------------------------------

/// 商品登録リクエスト（FUNC-4.2）
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct ProductCreateRequest {
    pub jan_code: Option<String>,
    pub name: String,
    pub department_id: i64,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: ProductTaxRate,
    pub stock_unit: ProductStockUnit,
    pub initial_stock: i64,
    pub maker_code: Option<String>,
    pub supplier_id: Option<i64>,
    /// 初回の送信の前に画面が用意した再送の鍵（30 §4.2 手順 2。同じ鍵・同じ内容の再送は同じ結果を返す）
    pub idempotency_key: String,
    /// 別品として足すときに、確認の画面が表示した同じ元JAN の既存品のキー（未確認は None。30 §4.2 手順 3）
    pub confirmed_candidate_keys: Option<Vec<String>>,
    /// 復元で消えた商品を入れ直すとき、その商品のキー。前の店内コードは保存した一覧から引く（TD-1229）
    pub reregister: Option<String>,
}

/// 同じ元JAN の既存品（確認の画面は品名を見せ、キーは描かずに送り返す。40 §5.3）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct JanCandidate {
    pub product_code: String,
    pub name: String,
}

/// 商品登録結果（FUNC-4.2。再送表に同じ形で保存する）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ProductCreateResult {
    pub product_code: String,
    /// 店内コード（未割当は null）
    pub instore_code: Option<String>,
}

/// 商品更新リクエスト（FUNC-4.4）
#[derive(Debug, Default, serde::Deserialize, specta::Type)]
#[serde(default)]
pub struct ProductUpdateRequest {
    pub name: Option<String>,
    /// null は「JAN がない」（店内コードが無ければ付ける）
    #[serde(default, deserialize_with = "deserialize_nullable_update_field")]
    #[specta(type = Option<Option<String>>)]
    pub jan_code: Option<Option<String>>,
    /// JAN を直すとき、確認の画面が表示した同じ JAN のほかの商品（未確認は None）
    pub confirmed_candidate_keys: Option<Vec<String>>,
    pub department_id: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_nullable_update_field")]
    #[specta(type = Option<Option<i64>>)]
    pub supplier_id: Option<Option<i64>>,
    pub selling_price: Option<i64>,
    pub cost_price_centi: Option<i64>,
    pub tax_rate: Option<ProductTaxRate>,
    #[serde(default, deserialize_with = "deserialize_nullable_update_field")]
    #[specta(type = Option<Option<String>>)]
    pub maker_code: Option<Option<String>>,
    /// 個数の単位どうしの変更だけを許す（SPEC-UNIT-D2・BIZ-01-D8）
    pub stock_unit: Option<ProductStockUnit>,
}

/// 商品更新結果（FUNC-4.4）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ProductUpdateResult {
    pub warnings: Vec<String>,
}

/// 価格改定入力（SPEC-PRV-D5）。
#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct PriceRevisionInput {
    pub product_code: String,
    pub new_selling_price: i64,
    pub new_cost_price_centi: i64,
    pub assign_supplier_id: Option<i64>,
}

/// 価格改定結果（SPEC-PRV-D5）。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PriceRevisionResult {
    pub product_code: String,
    pub changed: bool,
    pub supplier_assigned: bool,
}

fn deserialize_nullable_update_field<'de, D, T>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    <Option<T> as serde::Deserialize>::deserialize(deserializer).map(Some)
}

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// 登録の要求の fingerprint（30 §4.2 手順 2。入れ直す商品のキーも含む）。
/// 既存 5 業務と同じ `compute_fingerprint` を使い、区切りの文字を含む品名でも取り違えないよう header は JSON にする
fn create_fingerprint(req: &ProductCreateRequest) -> String {
    let header = serde_json::json!([
        req.jan_code,
        req.name,
        req.department_id,
        req.selling_price,
        req.cost_price_centi,
        req.tax_rate.as_str(),
        req.stock_unit.as_str(),
        req.initial_stock,
        req.maker_code,
        req.supplier_id,
        req.confirmed_candidate_keys.is_some(),
        req.reregister,
    ])
    .to_string();
    compute_fingerprint(
        &header,
        req.confirmed_candidate_keys.as_deref().unwrap_or_default(),
    )
}

/// 番号を商品に付けてよいかを確かめ、JAN の無い商品には店内コードを 1 つ付ける（30 §4.3。登録・まとめて登録・
/// 入庫の新しい商品・JAN の訂正が通る 1 か所）。
/// 同じ JAN のほかの商品は、画面が見せた集合と同じときだけ通す
fn settle_number(
    conn: &DbConnection,
    jan: Option<&str>,
    confirmed: Option<&[String]>,
    department_id: i64,
) -> Result<Option<String>, BizError> {
    let Some(jan) = jan else {
        return instore_code::issue(conn, department_id).map(Some);
    };
    instore_code::check_jan_is_free(conn, jan)?;
    let candidates = product_repo::find_by_jan_code(conn, jan)?;
    let current: std::collections::BTreeSet<&str> = candidates
        .iter()
        .map(|found| found.product_code.as_str())
        .collect();
    let shown: std::collections::BTreeSet<&str> = confirmed
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .collect();
    if current != shown {
        return Err(jan_candidates_error(jan, candidates));
    }
    Ok(None)
}

fn jan_candidates_error(jan: &str, candidates: Vec<Product>) -> BizError {
    BizError::JanCandidates {
        message: if candidates.is_empty() {
            "確認した後に、同じ元JANの商品が変わりました。もう一度登録してください".to_string()
        } else {
            format!(
                "この元JAN（{jan}）の商品が既に登録されています。同じ商品なら既存の商品を開き、別の商品（色違いなど）なら確認して追加してください"
            )
        },
        candidates: candidates
            .into_iter()
            .map(|found| JanCandidate {
                product_code: found.product_code,
                name: found.name,
            })
            .collect(),
    }
}

/// 商品を新規登録する（FUNC-4.2）
///
/// 再送の照合・候補の照合・発番・商品・初期在庫・再送の結果を 1 つの書込み TX に入れる。
/// どこで失敗しても、次の番号を含めて全部戻る。
pub fn create_product(
    conn: &mut DbConnection,
    req: ProductCreateRequest,
) -> Result<ProductCreateResult, BizError> {
    let idempotency_key = req.idempotency_key.trim().to_string();
    if idempotency_key.is_empty() {
        return Err(BizError::ValidationFailed(
            "冪等性キーは必須です".to_string(),
        ));
    }
    if idempotency_key.len() > IDEMPOTENCY_KEY_MAX_LEN {
        return Err(BizError::ValidationFailed(format!(
            "冪等性キーは{IDEMPOTENCY_KEY_MAX_LEN}文字以内です"
        )));
    }
    let fingerprint = create_fingerprint(&req);

    // 2. 書込みロックを取ってから再送を照合する（同じ鍵・同じ内容は保存済みの結果、別の内容は拒否）
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    if let Some((saved_fingerprint, result_json)) =
        instore_code_repo::find_create_request(&tx, &idempotency_key)?
    {
        if saved_fingerprint != fingerprint {
            return Err(BizError::IdempotencyConflict(
                "同じ冪等キーで異なる内容のリクエストです".to_string(),
            ));
        }
        return serde_json::from_str(&result_json).map_err(|error| {
            BizError::DatabaseError(DbError::QueryFailed(format!(
                "登録の再送表の結果を読めません: {error}"
            )))
        });
    }

    // 1. バリデーション（読み取りのみ）
    validate_create_request(&req, &tx)?;

    let result = insert_valid_product(&tx, &req)?;
    // 8. 再送の鍵・fingerprint・結果を同じ TX で保存して COMMIT
    let result_json = serde_json::to_string(&result).map_err(|error| {
        BizError::DatabaseError(DbError::QueryFailed(format!(
            "登録の結果を保存できません: {error}"
        )))
    })?;
    instore_code_repo::insert_create_request(&tx, &idempotency_key, &fingerprint, &result_json)?;
    tx.commit()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    Ok(result)
}

/// 入力検査と確定・再送はトランザクションの所有者が行う（BIZ-01-D12）。
fn insert_valid_product(
    tx: &rusqlite::Transaction<'_>,
    req: &ProductCreateRequest,
) -> Result<ProductCreateResult, BizError> {
    // 3. 番号の決定（30 §4.2 手順 3、§4.3）。商品のキーは中の ID で、番号から作らず画面に出さない
    let (product_code, kept) = match &req.reregister {
        None => (uuid::Uuid::new_v4().to_string(), None),
        // 復元で消えた商品は、同じキーで入れ直す。前の店内コードは、誰も使っていなければそのまま使う
        Some(key) => {
            if product_repo::find_by_product_code(tx, key)?.is_some() {
                return Err(BizError::ValidationFailed(
                    "この商品は既に登録されています。一覧を開き直してください".to_string(),
                ));
            }
            let Some(before) = instore_code_repo::find_missing_product(tx, key)? else {
                return Err(BizError::ValidationFailed(
                    "この商品は、入れ直す商品の一覧にありません。一覧を開き直してください"
                        .to_string(),
                ));
            };
            let kept = match before {
                Some(code) if !product_repo::is_number_used(tx, &code)? => Some(code),
                _ => None,
            };
            (key.clone(), kept)
        }
    };
    let instore = match (kept, &req.jan_code) {
        (Some(code), None) => Some(code),
        (kept, jan) => settle_number(
            tx,
            jan.as_deref(),
            req.confirmed_candidate_keys.as_deref(),
            req.department_id,
        )?
        .or(kept),
    };

    // 4. products INSERT
    let new_product = NewProduct {
        instore_code: instore.clone(),
        product_code: product_code.clone(),
        jan_code: req.jan_code.clone(),
        name: req.name.clone(),
        department_id: req.department_id,
        supplier_id: req.supplier_id,
        selling_price: req.selling_price,
        cost_price_centi: req.cost_price_centi,
        tax_rate: req.tax_rate.as_str().to_string(),
        maker_code: req.maker_code.clone(),
        stock_quantity: req.initial_stock,
        stock_unit: req.stock_unit.as_str().to_string(),
        is_discontinued: false,
    };

    product_repo::insert_product(tx, &new_product)?;
    #[cfg(test)]
    if failpoint::CREATE_PRODUCT_AFTER_INSERT.with(|f| f.get()) {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "failpoint: create_product_after_insert".into(),
        )));
    }

    // 5. 初期在庫の記録
    if req.initial_stock > 0 {
        let movement = NewMovement {
            product_code: product_code.clone(),
            movement_type: MovementType::Receiving,
            quantity: req.initial_stock,
            stock_after: req.initial_stock,
            reference_type: None,
            reference_id: None,
            note: Some("初期在庫投入".to_string()),
            business_date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            in_count_id: None,
        };
        inventory_repo::insert_movement(tx, &movement)?;
    }
    // 写しは初期在庫の movement から求め直す（初期在庫 0 は movement を作らず、求めた値 0 が INSERT の値と同じ。30）
    recompute_stock(tx, &product_code)?;

    #[cfg(test)]
    if failpoint::CREATE_PRODUCT_AFTER_MOVEMENT.with(|f| f.get()) {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "failpoint: create_product_after_movement".into(),
        )));
    }

    // 6. 操作ログ
    let log = NewOperationLog {
        operation_type: "product_create".to_string(),
        summary: format!("商品を登録しました: {}", req.name),
        detail_json: Some(serde_json::json!({ "product_code": product_code }).to_string()),
    };
    system_repo::insert_operation_log(tx, &log)?;

    Ok(ProductCreateResult {
        product_code,
        instore_code: instore,
    })
}

/// 商品情報を更新する（FUNC-4.4）
///
/// 売価/原価が変わった場合は price_history に記録する。
pub fn update_product(
    conn: &mut DbConnection,
    product_code: &str,
    req: &ProductUpdateRequest,
) -> Result<ProductUpdateResult, BizError> {
    let tx = conn
        .transaction()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    let result = update_product_in(&tx, product_code, req)?;
    tx.commit()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    Ok(result)
}

/// 開いている TX の中で商品を直す（30 §4.4）。確定は呼出元
pub(super) fn update_product_in(
    tx: &rusqlite::Transaction<'_>,
    product_code: &str,
    req: &ProductUpdateRequest,
) -> Result<ProductUpdateResult, BizError> {
    // 1. 既存商品の取得
    let existing = product_repo::find_by_product_code(tx, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    // 2. バリデーション
    validate_update_request(req, existing.product.stock_unit, tx)?;

    // JAN を直す（30 §4.4）。外したときは、店内コードが無ければ付ける。付けた店内コードは JAN を入れても残す
    let own = &existing.product;
    let new_instore_code = match &req.jan_code {
        Some(jan) if *jan != own.jan_code && (jan.is_some() || own.instore_code.is_none()) => {
            settle_number(
                tx,
                jan.as_deref(),
                req.confirmed_candidate_keys.as_deref(),
                req.department_id.unwrap_or(own.department_id),
            )?
        }
        _ => None,
    };

    // 4. 価格変更チェック + price_history
    let new_selling = req.selling_price.unwrap_or(existing.product.selling_price);
    let new_cost_centi = req
        .cost_price_centi
        .unwrap_or(existing.product.cost_price_centi);
    let selling_changed =
        req.selling_price.is_some() && req.selling_price != Some(existing.product.selling_price);
    let cost_changed = req.cost_price_centi.is_some()
        && req.cost_price_centi != Some(existing.product.cost_price_centi);

    if selling_changed || cost_changed {
        let history = NewPriceHistory {
            product_code: product_code.to_string(),
            old_selling: existing.product.selling_price,
            new_selling,
            old_cost_centi: existing.product.cost_price_centi,
            new_cost_centi,
        };
        product_repo::insert_price_history(tx, &history)?;
    }

    #[cfg(test)]
    if failpoint::UPDATE_PRODUCT_AFTER_PRICE_HISTORY.with(|f| f.get()) {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "failpoint: update_product_after_price_history".into(),
        )));
    }

    // 5. products UPDATE
    let updates = ProductUpdates {
        name: req.name.clone(),
        jan_code: req.jan_code.clone(),
        instore_code: new_instore_code.clone(),
        department_id: req.department_id,
        supplier_id: req.supplier_id,
        selling_price: req.selling_price,
        cost_price_centi: req.cost_price_centi,
        tax_rate: req.tax_rate.map(|rate| rate.as_str().to_string()),
        maker_code: req.maker_code.clone(),
        stock_unit: req
            .stock_unit
            .filter(|unit| *unit != existing.product.stock_unit),
        old_tag_price: selling_changed
            .then(|| old_tag_after(tx, product_code, new_selling))
            .transpose()?,
        ..Default::default()
    };
    product_repo::update_product(tx, product_code, &updates)?;

    // 6. 操作ログ
    // 変えた field ごとの変更前後をJSON記録（30-biz-product-service.md §4.4 ステップ6・BIZ-01-D7）
    use serde_json::json;
    let prev = &existing.product;
    let mut changes = serde_json::Map::new();
    let mut record = |key: &str, old: serde_json::Value, new: Option<serde_json::Value>| {
        // request が値を持ち（clear の null を含む）、更新前と違うときだけ書く
        if let Some(new) = new.filter(|new| *new != old) {
            changes.insert(key.to_string(), json!({ "old": old, "new": new }));
        }
    };
    record(
        "name",
        json!(prev.name),
        req.name.as_ref().map(|v| json!(v)),
    );
    record(
        "jan_code",
        json!(prev.jan_code),
        req.jan_code.as_ref().map(|v| json!(v)),
    );
    record(
        "instore_code",
        json!(prev.instore_code),
        new_instore_code.map(|v| json!(v)),
    );
    record(
        "department_id",
        json!(prev.department_id),
        req.department_id.map(|v| json!(v)),
    );
    record(
        "supplier_id",
        json!(prev.supplier_id),
        req.supplier_id.map(|v| json!(v)),
    );
    record(
        "selling_price",
        json!(prev.selling_price),
        req.selling_price.map(|v| json!(v)),
    );
    record(
        "cost_price_centi",
        json!(prev.cost_price_centi),
        req.cost_price_centi.map(|v| json!(v)),
    );
    record(
        "tax_rate",
        json!(prev.tax_rate.as_str()),
        req.tax_rate.map(|v| json!(v.as_str())),
    );
    record(
        "maker_code",
        json!(prev.maker_code),
        req.maker_code.as_ref().map(|v| json!(v)),
    );
    record(
        "stock_unit",
        json!(prev.stock_unit.as_str()),
        req.stock_unit.map(|v| json!(v.as_str())),
    );
    changes.insert("product_code".to_string(), json!(product_code));
    let log = NewOperationLog {
        operation_type: "product_update".to_string(),
        summary: format!("商品を更新しました: {}", existing.product.name),
        detail_json: Some(serde_json::Value::Object(changes).to_string()),
    };
    system_repo::insert_operation_log(tx, &log)?;

    Ok(ProductUpdateResult { warnings: vec![] })
}

/// `old_tag_price` に、額の代わりに入れる印（37 の D3）。今の売価は、0 円の商品に初めて付けた
pub(super) const TAG_FIRST: i64 = -1;
/// 初めて付けた売価を、一度 0 円へ戻した。棚に札が在るか分からない
pub(super) const TAG_UNSURE: i64 = -2;

/// 売価を直した後の `old_tag_price`（37 の D3 の表）。売価を書く前に、売価が変わるときだけ呼ぶ
fn old_tag_after(
    conn: &DbConnection,
    product_code: &str,
    new_selling: i64,
) -> Result<Option<i64>, BizError> {
    let products = product_repo::list_register_products(conn, Some(product_code))?;
    let product = products.first().ok_or(DbError::NotFound)?;
    Ok(match product.old_tag_price {
        None if product.selling_price == 0 => Some(TAG_FIRST),
        Some(TAG_FIRST) if new_selling == 0 => Some(TAG_UNSURE),
        Some(TAG_UNSURE) => Some(TAG_UNSURE),
        old => {
            let real = old.filter(|old| *old != TAG_FIRST);
            let on_shelf = real.unwrap_or(product.selling_price);
            let waits = product.most_stock > 0 && on_shelf != new_selling;
            waits.then_some(on_shelf)
        }
    })
}

/// 売価・原価だけを安全に改定し、未紐付けの場合だけ取引先を補完する。
pub fn revise_product_price(
    conn: &mut DbConnection,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, BizError> {
    let tx = conn
        .transaction()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    let result = revise_price_in(&tx, input)?;
    tx.commit()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    Ok(result)
}

/// 開いている TX の中で 1 商品の売価・原価を改定する（30 §4.4.1）。確定は呼出元
fn revise_price_in(
    tx: &rusqlite::Transaction<'_>,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, BizError> {
    let existing = product_repo::find_by_product_code(tx, &input.product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    if let Some(message) =
        selling_and_cost_range_error(input.new_selling_price, input.new_cost_price_centi)
    {
        return Err(BizError::ValidationFailed(message));
    }

    if let Some(supplier_id) = input.assign_supplier_id {
        product_repo::find_supplier_by_id(tx, supplier_id)?
            .ok_or_else(|| BizError::NotFound("取引先が見つかりません".to_string()))?;
    }

    let selling_changed = input.new_selling_price != existing.product.selling_price;
    let cost_changed = input.new_cost_price_centi != existing.product.cost_price_centi;
    let changed = selling_changed || cost_changed;
    let supplier_assigned =
        existing.product.supplier_id.is_none() && input.assign_supplier_id.is_some();

    if !changed && !supplier_assigned {
        return Ok(PriceRevisionResult {
            product_code: input.product_code,
            changed: false,
            supplier_assigned: false,
        });
    }

    if changed {
        product_repo::insert_price_history(
            tx,
            &NewPriceHistory {
                product_code: input.product_code.clone(),
                old_selling: existing.product.selling_price,
                new_selling: input.new_selling_price,
                old_cost_centi: existing.product.cost_price_centi,
                new_cost_centi: input.new_cost_price_centi,
            },
        )?;
    }

    #[cfg(test)]
    if changed && failpoint::UPDATE_PRODUCT_AFTER_PRICE_HISTORY.with(|f| f.get()) {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "failpoint: update_product_after_price_history".into(),
        )));
    }

    let updates = ProductUpdates {
        selling_price: selling_changed.then_some(input.new_selling_price),
        cost_price_centi: cost_changed.then_some(input.new_cost_price_centi),
        supplier_id: supplier_assigned.then_some(input.assign_supplier_id),
        old_tag_price: selling_changed
            .then(|| old_tag_after(tx, &input.product_code, input.new_selling_price))
            .transpose()?,
        ..Default::default()
    };
    product_repo::update_product(tx, &input.product_code, &updates)?;

    if changed {
        system_repo::insert_operation_log(
            tx,
            &NewOperationLog {
                operation_type: "product_price_revise".to_string(),
                summary: format!("商品価格を改定しました: {}", existing.product.name),
                detail_json: Some(
                    serde_json::json!({
                        "product_code": input.product_code,
                        "selling_price": {
                            "old": existing.product.selling_price, "new": input.new_selling_price,
                        },
                        "cost_price_centi": {
                            "old": existing.product.cost_price_centi,
                            "new": input.new_cost_price_centi,
                        },
                    })
                    .to_string(),
                ),
            },
        )?;
    }

    Ok(PriceRevisionResult {
        product_code: input.product_code,
        changed,
        supplier_assigned,
    })
}

/// 商品を廃番にするか、廃番をやめる（FUNC-4.5）。今と同じ値なら、何も書かない
pub fn set_discontinued(
    conn: &mut DbConnection,
    product_code: &str,
    discontinued: bool,
) -> Result<(), BizError> {
    let existing = product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    if existing.product.is_discontinued == discontinued {
        return Ok(());
    }

    let tx = conn
        .transaction()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    let updates = ProductUpdates {
        is_discontinued: Some(discontinued),
        ..Default::default()
    };
    product_repo::update_product(&tx, product_code, &updates)?;

    let action = if discontinued { "廃番" } else { "復帰" };
    let log = NewOperationLog {
        operation_type: "product_discontinue".to_string(),
        summary: format!("商品を{}しました: {}", action, existing.product.name),
        detail_json: Some(serde_json::json!({ "product_code": product_code }).to_string()),
    };
    system_repo::insert_operation_log(&tx, &log)?;

    tx.commit()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    Ok(())
}

/// 商品のキーで商品詳細を取得する
///
/// CMD-01 get_product 用。BIZ層ではロジックなし。IO層のラッパー。
pub fn get_product(
    conn: &DbConnection,
    product_code: &str,
) -> Result<ProductWithRelations, BizError> {
    product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))
}

/// 検索条件に基づいて商品一覧を取得する（FUNC-4.6）
///
/// BIZ層では追加の業務ロジックなし。IO層のラッパー。
pub fn search_products(
    conn: &DbConnection,
    query: ProductSearchQuery,
) -> Result<PaginatedResult<ProductWithRelations>, BizError> {
    product_repo::search_products(conn, &query).map_err(BizError::from)
}

/// 部門選択候補を全件取得する（30 §4.7）
///
/// BIZ層では追加の業務ロジックなし。検索結果から候補を派生せず、IO層の部門 master data を返す。
pub fn list_departments(conn: &DbConnection) -> Result<Vec<product_repo::Department>, BizError> {
    product_repo::list_departments(conn).map_err(BizError::from)
}

/// 商品の価格履歴を新しい順で取得する。
pub fn list_price_history(
    conn: &DbConnection,
    product_code: String,
    limit: u32,
) -> Result<Vec<PriceHistoryEntry>, BizError> {
    product_repo::list_price_history(conn, &product_code, limit).map_err(BizError::from)
}

/// 商品の在庫詳細を取得する（最終入庫日・最終販売日付き）
///
/// 44-cmd-inventory.md §23.8 get_stock_detail
pub fn get_stock_detail(
    conn: &DbConnection,
    product_code: &str,
) -> Result<product_repo::StockDetail, BizError> {
    product_repo::get_stock_detail(conn, product_code).map_err(|e| match e {
        DbError::NotFound => BizError::NotFound("商品が見つかりません".to_string()),
        other => BizError::from(other),
    })
}

/// 在庫が閾値以下の商品を一覧取得する
///
/// 44-cmd-inventory.md §23.8 list_low_stock
/// 閾値は app_settings から取得し、未設定時はデフォルト値を使用する
pub fn list_low_stock(
    conn: &DbConnection,
    include_discontinued: bool,
) -> Result<Vec<ProductWithRelations>, BizError> {
    let threshold_count = system_repo::get_setting(conn, "stock_low_threshold")?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(3);
    let threshold_length = system_repo::get_setting(conn, "stock_low_threshold_fabric")?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(500);
    // 個数の単位は一般の基準、長さの単位は生地の基準（SPEC-UNIT-D10）。全 variant をどちらかに入れる
    let (count_units, length_units) = low_stock_unit_groups();
    Ok(product_repo::list_low_stock_products(
        conn,
        &count_units,
        threshold_count,
        &length_units,
        threshold_length,
        include_discontinued,
    )?)
}

/// 全単位を数量の種類で個数と長さの 2 つの並びに分ける（在庫少の SQL に渡す）
fn low_stock_unit_groups() -> (Vec<ProductStockUnit>, Vec<ProductStockUnit>) {
    ProductStockUnit::ALL
        .into_iter()
        .partition(|unit| stock_unit_kind(*unit) == StockUnitKind::Count)
}

// ---------------------------------------------------------------------------
// バリデーション（内部関数）
// ---------------------------------------------------------------------------

/// 売価・原価の範囲（共通規則「入力の上限と安全な整数の範囲」(a)）。外れたら利用者向けの文を返す
fn price_range_error(label: &str, value: i64, max: i64) -> Option<String> {
    if value < 0 {
        Some(format!("{label}は0以上で入力してください"))
    } else if value > max {
        Some(format!("{label}が大きすぎます"))
    } else {
        None
    }
}

/// 売価と原価を範囲で確かめ、最初に外れた 1 つの文を返す
fn selling_and_cost_range_error(selling_price: i64, cost_price_centi: i64) -> Option<String> {
    price_range_error("売価", selling_price, MAX_SELLING_PRICE)
        .or_else(|| price_range_error("原価", cost_price_centi, MAX_COST_PRICE_CENTI))
}

const MSG_STOCK_TOO_LARGE: &str = "在庫数が大きすぎます";

/// 単位の表示の語（SPEC-UNIT-D1 の表）。商品 CSV の `在庫単位` の語と error の文に使う
fn stock_unit_label(unit: ProductStockUnit) -> &'static str {
    match unit {
        ProductStockUnit::Pcs => "個",
        ProductStockUnit::Sheet => "枚",
        ProductStockUnit::Hon => "本",
        ProductStockUnit::Bag => "袋",
        ProductStockUnit::Box => "箱",
        ProductStockUnit::Kumi => "組",
        ProductStockUnit::Set => "セット",
        ProductStockUnit::Ball => "玉",
        ProductStockUnit::Cho => "丁",
        ProductStockUnit::M => "m",
    }
}

/// 商品 CSV の `在庫単位`（code か表示の語）を単位にする（SPEC-UNIT-D10）
fn normalize_stock_unit(value: &str) -> Option<ProductStockUnit> {
    ProductStockUnit::from_code(value).or_else(|| {
        ProductStockUnit::ALL
            .into_iter()
            .find(|unit| stock_unit_label(*unit) == value)
    })
}

const MSG_STOCK_UNIT_KIND: &str = "在庫単位は個数の単位どうしでだけ変えられます";

/// 単位を変えてよいか（SPEC-UNIT-D2・BIZ-01-D8）。同じか、どちらも個数の単位
fn stock_unit_change_allowed(existing: ProductStockUnit, new: ProductStockUnit) -> bool {
    existing == new
        || (stock_unit_kind(existing) == StockUnitKind::Count
            && stock_unit_kind(new) == StockUnitKind::Count)
}

/// 小数 2 桁までの数（`^[0-9]+(\.[0-9]{1,2})?$`）を 100 倍の整数にする（浮動小数を通さない）。
/// m の数 → cm（SPEC-UNIT-D3）と、原価の円 → 1/100 円（SPEC-UNIT-D5）が使う。
///
/// 規則に合わなければ `None`、i64 に収まらなければ `Some(None)`。
pub(crate) fn parse_hundredths(value: &str) -> Option<Option<i64>> {
    let (whole, fraction) = match value.split_once('.') {
        Some((whole, fraction)) if (1..=2).contains(&fraction.len()) => (whole, fraction),
        Some(_) => return None,
        None => (value, ""),
    };
    let all_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !all_digits(whole) || !all_digits(fraction) {
        return None;
    }
    // 小数部は右に 0 を埋めた 2 桁（"3" → 30、"" → 0）
    let fraction_hundredths = format!("{fraction:0<2}").parse::<i64>().ok()?;
    Some(
        whole
            .parse::<i64>()
            .ok()
            .and_then(|units| units.checked_mul(100))
            .and_then(|hundredths| hundredths.checked_add(fraction_hundredths)),
    )
}

const MSG_COST_FORMAT: &str = "原価は0以上で、小数は2桁までで入力してください";

/// 商品 CSV の `原価` を 1/100 円にする（SPEC-UNIT-D10、Y2）。外れたら行の error の文
///
/// 先頭が `-` で残りが規則に合えば負の文、規則に合うが i64 に収まらなければ上限の文、
/// それ以外の形の誤り（小数 3 桁・指数・`+`・`.5`・`5.`・空）は形式の文（直し方を名指す）。
fn parse_cost_cell(value: &str) -> Result<i64, String> {
    if value
        .strip_prefix('-')
        .is_some_and(|rest| parse_hundredths(rest).is_some())
    {
        return Err("原価は0以上で入力してください".to_string());
    }
    match parse_hundredths(value) {
        None => Err(MSG_COST_FORMAT.to_string()),
        Some(None) => Err("原価が大きすぎます".to_string()),
        Some(Some(cost)) => match price_range_error("原価", cost, MAX_COST_PRICE_CENTI) {
            Some(message) => Err(message),
            None => Ok(cost),
        },
    }
}

/// vB で外した単位（`cm` と `巻`・`roll`）にだけ添える直し方（SPEC-UNIT-D10・D-128）
fn retired_stock_unit_hint(value: &str) -> Option<&'static str> {
    match value {
        "cm" => Some(
            "長さは m で入れてください。初期在庫も m の数〈cm の数を 100 で割る〉にしてください",
        ),
        "巻" | "roll" => Some("巻で数える商品は 個 で入れてください。数は変わりません"),
        _ => None,
    }
}

/// 商品 CSV の `在庫単位` の行の error
fn stock_unit_invalid_message(value: &str) -> String {
    match retired_stock_unit_hint(value) {
        Some(hint) => format!("在庫単位が正しくありません: {value}（{hint}）"),
        None => format!("在庫単位が正しくありません: {value}"),
    }
}

fn validate_create_request(
    req: &ProductCreateRequest,
    conn: &DbConnection,
) -> Result<(), BizError> {
    if req.name.trim().is_empty() {
        return Err(BizError::ValidationFailed("商品名は必須です".to_string()));
    }
    if let Some(message) = selling_and_cost_range_error(req.selling_price, req.cost_price_centi) {
        return Err(BizError::ValidationFailed(message));
    }
    if req.initial_stock < 0 {
        return Err(BizError::ValidationFailed(
            "初期在庫は0以上で入力してください".to_string(),
        ));
    }
    if req.initial_stock > MAX_STOCK_QUANTITY {
        return Err(BizError::ValidationFailed(MSG_STOCK_TOO_LARGE.to_string()));
    }
    // department 存在チェック
    if product_repo::find_department_by_id(conn, req.department_id)?.is_none() {
        return Err(BizError::ValidationFailed(
            "指定された部門が存在しません".to_string(),
        ));
    }
    // supplier 存在チェック（指定時のみ）
    if let Some(supplier_id) = req.supplier_id {
        let suppliers = product_repo::list_suppliers(conn)?;
        if !suppliers.iter().any(|s| s.id == supplier_id) {
            return Err(BizError::ValidationFailed(
                "指定された取引先が存在しません".to_string(),
            ));
        }
    }
    if let Some(jan_code) = req.jan_code.as_deref() {
        jan_code::validate(jan_code)
            .map_err(|error| BizError::ValidationFailed(error.message().to_string()))?;
    }
    Ok(())
}

fn validate_update_request(
    req: &ProductUpdateRequest,
    existing_unit: ProductStockUnit,
    conn: &DbConnection,
) -> Result<(), BizError> {
    if let Some(ref name) = req.name {
        if name.trim().is_empty() {
            return Err(BizError::ValidationFailed("商品名は必須です".to_string()));
        }
    }
    if let Some(message) = req
        .selling_price
        .and_then(|price| price_range_error("売価", price, MAX_SELLING_PRICE))
        .or_else(|| {
            req.cost_price_centi
                .and_then(|cost| price_range_error("原価", cost, MAX_COST_PRICE_CENTI))
        })
    {
        return Err(BizError::ValidationFailed(message));
    }
    if let Some(Some(jan)) = &req.jan_code {
        jan_code::validate(jan)
            .map_err(|error| BizError::ValidationFailed(error.message().to_string()))?;
    }
    if let Some(dept_id) = req.department_id {
        if product_repo::find_department_by_id(conn, dept_id)?.is_none() {
            return Err(BizError::ValidationFailed(
                "指定された部門が存在しません".to_string(),
            ));
        }
    }
    if let Some(Some(supplier_id)) = req.supplier_id {
        let suppliers = product_repo::list_suppliers(conn)?;
        if !suppliers.iter().any(|s| s.id == supplier_id) {
            return Err(BizError::ValidationFailed(
                "指定された取引先が存在しません".to_string(),
            ));
        }
    }
    // 単位は手順 2 の今の検査の後（BIZ-01-D8）
    if req
        .stock_unit
        .is_some_and(|unit| !stock_unit_change_allowed(existing_unit, unit))
    {
        return Err(BizError::ValidationFailed(MSG_STOCK_UNIT_KIND.to_string()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 商品 CSV の読み方（BIZ-01 §4.8）
// ---------------------------------------------------------------------------

/// バリデーションエラー行
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ImportErrorRow {
    pub line_no: usize,
    pub raw_data: std::collections::HashMap<String, String>,
    pub errors: Vec<String>,
}

/// 商品 CSV を読み、大きさ・空・必須列を確かめる（30 §4.8 手順 1〜3）
pub(super) fn parse_import_file(
    file_bytes: &[u8],
) -> Result<crate::io::product_csv_importer::ImportParseResult, BizError> {
    if file_bytes.len() > crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT {
        return Err(BizError::import_file_too_large());
    }
    if file_bytes.is_empty() {
        return Err(BizError::ValidationFailed("ファイルが空です".to_string()));
    }

    // 1. IO-03 呼出し
    let parse_result = crate::io::product_csv_importer::parse_product_csv(file_bytes)
        .map_err(BizError::ImportError)?;

    // 2. ヘッダ検証
    let mut positions = std::collections::HashMap::new();
    for (index, name) in parse_result.headers.iter().enumerate() {
        let column = index + 1;
        // 名前の空の列の重複は、値を位置で読める IO-03 で確かめる
        if name.is_empty() {
            continue;
        }
        if let Some(first) = positions.insert(name, column) {
            return Err(BizError::ImportError(format!("「{name}」が {first} 列目と {column} 列目にあります。元のCSVで列の名前と内容を確かめ、同じ名前の列を1つにしてから読み直してください")));
        }
    }
    let required_headers = ["商品名", "部門ID", "売価", "原価", "税率"];
    let missing: Vec<&str> = required_headers
        .iter()
        .filter(|h| !parse_result.headers.contains(&h.to_string()))
        .copied()
        .collect();
    if !missing.is_empty() {
        return Err(BizError::ImportError(format!(
            "必須列が不足しています: {}",
            missing.join(", ")
        )));
    }
    Ok(parse_result)
}

/// 商品 CSV の 1 行の、読み方が 1 つに決まる欄（30 §4.8 手順 4）
struct MainCells {
    name: String,
    department_id: Option<i64>,
    selling_price: Option<i64>,
    cost_price_centi: Option<i64>,
    tax_rate: Option<ProductTaxRate>,
    unit: Option<ProductStockUnit>,
    initial_stock: Option<i64>,
}

/// 読めない欄は、欄の順に `errors` へ文を足す。売価の空欄は None のまま error にしない
fn read_main_cells(
    row: &crate::io::product_csv_importer::ParsedRow,
    dept_ids: &std::collections::HashSet<i64>,
    errors: &mut Vec<String>,
) -> MainCells {
    let name = row.fields.get("商品名").cloned().unwrap_or_default();
    if name.is_empty() {
        errors.push("商品名が空です".to_string());
    }

    let department_id = row.fields.get("部門ID").and_then(|v| v.parse::<i64>().ok());
    match department_id {
        None => errors.push("部門IDが不正です".to_string()),
        Some(id) if !dept_ids.contains(&id) => {
            errors.push(format!("部門ID {} が存在しません", id));
        }
        _ => {}
    }

    let selling_price = row.fields.get("売価").and_then(|v| v.parse::<i64>().ok());
    match selling_price {
        None if csv_rows::field(row, "売価").is_empty() => {}
        None => errors.push("売価が不正です".to_string()),
        Some(p) => errors.extend(price_range_error("売価", p, MAX_SELLING_PRICE)),
    }

    // 原価: 小数 2 桁までの円を 1/100 円にする（SPEC-UNIT-D5・D10、Y2）
    let cost_price_centi = match parse_cost_cell(
        row.fields
            .get("原価")
            .map(String::as_str)
            .unwrap_or_default(),
    ) {
        Ok(cost) => Some(cost),
        Err(message) => {
            errors.push(message);
            None
        }
    };

    let tax_rate = match csv_rows::field(row, "税率") {
        "10" => Some(ProductTaxRate::Rate10),
        "8" => Some(ProductTaxRate::Rate8),
        "0" => Some(ProductTaxRate::Rate0),
        _ => {
            errors.push("税率は '10', '8', '0' のいずれかで入力してください".to_string());
            None
        }
    };

    // オプション項目（R2-5: None のまま保持、デフォルト化しない）
    // #3 (P2): 値あり+parse失敗をサイレント None にせずエラー化
    // 在庫単位: code か表示の語を code に正規化する。空は None（INSERT で pcs）。SPEC-UNIT-D10
    let raw_stock_unit = row
        .fields
        .get("在庫単位")
        .map(String::as_str)
        .unwrap_or_default();
    let unit = normalize_stock_unit(raw_stock_unit);
    let unit_invalid = !raw_stock_unit.is_empty() && unit.is_none();
    if unit_invalid {
        errors.push(stock_unit_invalid_message(raw_stock_unit));
    }

    // 初期在庫: 0 以上で在庫の上限まで。m の行だけ m の数として cm にする（SPEC-UNIT-D3、X3）。
    // 単位が決まらない行では読まない
    let initial_stock = match row.fields.get("初期在庫") {
        Some(v) if !v.is_empty() && !unit_invalid => {
            let parsed = if unit == Some(ProductStockUnit::M) {
                parse_hundredths(v)
            } else {
                v.parse::<i64>().ok().filter(|n| *n >= 0).map(Some)
            };
            match parsed {
                Some(Some(n)) if n <= MAX_STOCK_QUANTITY => Some(n),
                Some(_) => {
                    errors.push(MSG_STOCK_TOO_LARGE.to_string());
                    None
                }
                None => {
                    errors.push(format!("初期在庫の値が不正です: '{}'", v));
                    None
                }
            }
        }
        _ => None,
    };

    MainCells {
        name,
        department_id,
        selling_price,
        cost_price_centi,
        tax_rate,
        unit,
        initial_stock,
    }
}

/// 取引先ID の欄（空欄は取引先なし）。数でないか、店に無ければ `errors` へ文を足す
fn read_supplier_cell(
    row: &crate::io::product_csv_importer::ParsedRow,
    supplier_ids: &std::collections::HashSet<i64>,
    errors: &mut Vec<String>,
) -> Option<i64> {
    let value = csv_rows::field(row, "取引先ID");
    if value.is_empty() {
        return None;
    }
    let supplier_id = value.parse::<i64>().ok();
    match supplier_id {
        None => errors.push(format!("取引先IDの値が不正です: '{value}'")),
        Some(id) if !supplier_ids.contains(&id) => {
            errors.push(format!("取引先ID {id} が存在しません"));
        }
        _ => {}
    }
    supplier_id
}

// ---------------------------------------------------------------------------
// Failpoint（テスト専用）
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod failpoint {
    use std::{cell::Cell, thread::LocalKey};

    thread_local! {
        pub static CREATE_PRODUCT_AFTER_INSERT: Cell<bool> = const { Cell::new(false) };
        pub static CREATE_PRODUCT_AFTER_MOVEMENT: Cell<bool> = const { Cell::new(false) };
        pub static UPDATE_PRODUCT_AFTER_PRICE_HISTORY: Cell<bool> = const { Cell::new(false) };
    }

    // test が明示 spawn した thread から BIZ を呼ぶ場合は武装が届かない（意図的に武装するなら spawn 先で arm する）。

    /// RAII ガード — Drop 時にフラグを自動リセット（並列テスト汚染防止）
    pub struct FailpointGuard(&'static LocalKey<Cell<bool>>);
    impl Drop for FailpointGuard {
        fn drop(&mut self) {
            self.0.with(|flag| flag.set(false));
        }
    }
    pub fn arm(flag: &'static LocalKey<Cell<bool>>) -> FailpointGuard {
        flag.with(|flag| flag.set(true));
        FailpointGuard(flag)
    }
}
