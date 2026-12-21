//! 商品管理の業務ロジック（BIZ-01）
//!
//! 30-biz-product-service.md §4 に基づく実装。
//! IO層の関数を組み合わせ、トランザクション制御付きの業務ロジックを提供する。

use crate::db::instore_code_repo::{self, NumberUse, NumberUses};
use crate::db::product_repo::{self, NewPriceHistory, NewProduct, ProductUpdates};
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::{
    inventory_repo, plu_slot_repo, stocktake_repo, DbConnection, DbError, PaginatedResult,
};

use super::instore_code::{self, CodeRefusal};
use super::instore_csv;
use super::inventory_service::{compute_fingerprint, IDEMPOTENCY_KEY_MAX_LEN};
use super::plu_export_service;
use super::stock_ledger::{recompute_stock, unlinked_sales_counted};
use super::stocktake_service;
use super::unit_amount::{stock_unit_kind, StockUnitKind};
use super::{jan_code, BizError};
use crate::constants::{MAX_COST_PRICE_CENTI, MAX_SELLING_PRICE, MAX_STOCK_QUANTITY};
use crate::db::inventory_repo::{MovementType, NewMovement};
use crate::db::product_repo::{
    ProductSearchQuery, ProductStockUnit, ProductTaxRate, ProductWithRelations,
};
use crate::db::stocktake_repo::NewStocktakeItem;

pub use crate::db::product_repo::PriceHistoryEntry;

pub(crate) mod batch;
mod supplier;
#[cfg(test)]
pub(crate) mod tests;

pub use supplier::{
    create_supplier, create_wholesaler, list_suppliers, list_suppliers_with_usage,
    list_wholesalers, merge_suppliers, rename_supplier, update_wholesaler, SupplierMergeResult,
    SupplierWithUsage,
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
    pub pos_stock_sync: bool,
    pub plu_target: bool,
    /// 初回の送信の前に画面が用意した再送の鍵（30 §4.2 手順 2。同じ鍵・同じ内容の再送は同じ結果を返す）
    pub idempotency_key: String,
    /// 別品として足すときに、確認の画面が表示した同じ元JAN の既存品の不変キー（未確認は None。30 §4.2 手順 3）
    pub confirmed_candidate_keys: Option<Vec<String>>,
    /// 復元後の再登録に限り、欠落品の不変キーと予約の店内コードの組（TD-1229）
    pub reregister: Option<ProductReregisterTarget>,
}

/// 復元後の再登録の対象（30 §4.2 手順 3。番号は先頭の 0 を保つ文字列）
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct ProductReregisterTarget {
    pub product_code: String,
    pub instore_code: String,
}

/// 同じ元JAN の既存品（確認の画面が不変キーと品名で示す。40 §5.3）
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
    /// 同じ TX で店内コードが付いた、同じ元JAN の既存品の不変キー
    pub reassigned_product_codes: Vec<String>,
    pub warnings: Vec<String>,
}

/// 商品更新リクエスト（FUNC-4.4）
#[derive(Debug, Default, serde::Deserialize, specta::Type)]
#[serde(default)]
pub struct ProductUpdateRequest {
    pub name: Option<String>,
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
    pub pos_stock_sync: Option<bool>,
    pub plu_target: Option<bool>,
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
    pub plu_dirty_set: bool,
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

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// 登録の要求の fingerprint（30 §4.2 手順 2。再登録で指定したキーと番号も含む）。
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
        req.pos_stock_sync,
        req.plu_target,
        req.confirmed_candidate_keys.is_some(),
        req.reregister
            .as_ref()
            .map(|target| (&target.product_code, &target.instore_code)),
    ])
    .to_string();
    compute_fingerprint(
        &header,
        req.confirmed_candidate_keys.as_deref().unwrap_or_default(),
    )
}

/// フォームの登録が作った番号の一致を、欄と相手を名指して拒む文にする（30 §4.3）。
/// 相手の語は書く前の DB で引くので、TX を戻した後に呼ぶ。入力した欄に写せない一致は、番号と両方の使い方を示す
fn create_number_error(
    conn: &DbConnection,
    violation: &instore_code::NumberViolation,
    product_code: &str,
    jan: Option<&str>,
) -> Result<BizError, BizError> {
    let own = |held: &NumberUse| match held {
        NumberUse::Jan(key) if key == product_code => Some(("jan_code", "元JAN")),
        // 単独品のキーは入力した元JAN
        NumberUse::Key(key) if key == product_code && jan == Some(product_code) => {
            Some(("jan_code", "元JAN"))
        }
        NumberUse::Instore(key) | NumberUse::Reserved(key) if key == product_code => {
            Some(("instore_code", "店内コード"))
        }
        _ => None,
    };
    let (a, b) = (&violation.a, &violation.b);
    let Some(((field, label), other)) = own(a).map(|own| (own, b)).or(own(b).map(|own| (own, a)))
    else {
        return Ok(BizError::ValidationFailed(instore_code::violation_message(
            conn, violation,
        )?));
    };
    Ok(number_conflict_error(
        field,
        label,
        &violation.number,
        &instore_code::describe_use(conn, other)?,
    ))
}

fn number_conflict_error(field: &str, label: &str, number: &str, other: &str) -> BizError {
    BizError::ValidationFailedAt {
        message: format!(
            "この{label}（{number}）は、{other} と同じ番号のため登録できません。元の資料の番号を確かめてください。実際に同じ番号が付いているなら、開発の担当へ連絡してください"
        ),
        field: field.to_string(),
    }
}

/// 復元後の再登録の組を照合する（30 §4.2 手順 3）。新しい番号を振らず、採番位置も進めない。
/// 予約の番号と入力した元JAN の重なりは、通常の登録と同じ関門が書いた後の状態で見る（30 §4.3）
fn check_reregister_target(
    conn: &DbConnection,
    target: &ProductReregisterTarget,
) -> Result<(), BizError> {
    if product_repo::find_by_product_code(conn, &target.product_code)?.is_some() {
        return Err(BizError::ValidationFailed(format!(
            "この商品（{}）は既に登録されています。一覧を開き直してください",
            target.product_code
        )));
    }
    let reserved = instore_code_repo::find_reservation_by_instore_code(conn, &target.instore_code)?
        .is_some_and(|reservation| reservation.product_code == target.product_code);
    if !reserved || !instore_code::is_instore_code_shape(&target.instore_code) {
        return Err(BizError::ValidationFailed(
            MSG_REREGISTER_NO_RESERVATION.to_string(),
        ));
    }
    Ok(())
}

/// 予約の無い欠落品を同じ番号で登録し直せない理由と対処（68 §68.4、51 §7.5）
pub(crate) const MSG_REREGISTER_NO_RESERVATION: &str = "この番号の予約が見つからないため、同じ番号を指定しては登録できません。商品一覧でこの品を探し、無ければ、商品登録の画面で登録してください。登録した品の番号が前の番号と違うときは、ラベルを貼り替えてください";

/// 商品を新規登録する（FUNC-4.2）
///
/// 再送の照合・候補の照合・発番・商品・初期在庫・再送の結果を 1 つの書込み TX に入れる。
/// どこで失敗しても、同じ元JAN の既存品に付けた番号と採番位置を含めて全部戻る。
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

    // 番号の占有の関門（30 §4.3）: 書く前の状態を読み、商品を書いた後の状態と比べる
    let numbers_before = instore_code::read_number_uses(&tx)?;

    let result = insert_valid_product(&tx, &req, &numbers_before)?;
    let numbers_after = instore_code::read_number_uses(&tx)?;
    if let Some(violation) = instore_code::new_violations(&numbers_before, &numbers_after).first() {
        tx.rollback().map_err(DbError::from)?;
        return Err(create_number_error(
            conn,
            violation,
            &result.product_code,
            req.jan_code.as_deref(),
        )?);
    }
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
    occupied: &NumberUses,
) -> Result<ProductCreateResult, BizError> {
    // 3. 不変キーと店内コードの決定（30 §4.2 手順 3、§4.3）
    let jan = req.jan_code.as_deref();
    let mut warnings = Vec::new();
    let mut reassigned_product_codes = Vec::new();
    let (product_code, new_instore_code) = if let Some(target) = &req.reregister {
        check_reregister_target(tx, target)?;
        (
            target.product_code.clone(),
            Some(target.instore_code.clone()),
        )
    } else if let Some(jan) = jan {
        let candidates = product_repo::find_by_jan_code(tx, jan)?;
        let current: std::collections::BTreeSet<&str> = candidates
            .iter()
            .map(|candidate| candidate.product_code.as_str())
            .collect();
        let confirmed: std::collections::BTreeSet<&str> = req
            .confirmed_candidate_keys
            .iter()
            .flatten()
            .map(String::as_str)
            .collect();
        // 表示した候補と、書込みロックの下の候補が違えば、何も書かずに新しい候補で確認し直す
        if current != confirmed {
            return Err(BizError::JanCandidates {
                message: if current.is_empty() {
                    "確認した後に、同じ元JANの商品が変わりました。もう一度登録してください"
                        .to_string()
                } else {
                    format!(
                        "この元JAN（{jan}）の商品が既に登録されています。同じ商品なら既存の商品を開き、別の商品（色違いなど）なら確認して追加してください"
                    )
                },
                candidates: candidates
                    .into_iter()
                    .map(|candidate| JanCandidate {
                        product_code: candidate.product_code,
                        name: candidate.name,
                    })
                    .collect(),
            });
        }
        if candidates.is_empty() {
            // 通常の新規の単独品は元JAN を不変キーにし、店内コードは持たない
            (jan.to_string(), None)
        } else {
            // 共有群の新規行は、既存品の予約を再利用した分も含めて最小の仲間に加える（30 §4.3）。
            instore_code::ensure_issue_open(tx)?;
            let mut group_no = instore_code_repo::min_group_of_jan(tx, jan)?;
            for candidate in candidates
                .iter()
                .filter(|candidate| candidate.instore_code.is_none())
            {
                let reservation = instore_code::issue(
                    tx,
                    candidate.department_id,
                    group_no,
                    Some(&candidate.product_code),
                    None,
                    occupied,
                )?;
                let group = reservation.group_no;
                group_no = Some(group_no.map_or(group, |current| current.min(group)));
                // 販売番号が変わるので未反映にする。既存のキー・元JAN・FK・連動の設定は変えない
                product_repo::update_product(
                    tx,
                    &candidate.product_code,
                    &ProductUpdates {
                        instore_code: Some(reservation.instore_code.clone()),
                        plu_dirty: Some(true),
                        ..Default::default()
                    },
                )?;
                warnings.push(format!(
                    "同じ元JANの商品「{}」に店内コード {} を付けました",
                    candidate.name, reservation.instore_code
                ));
                reassigned_product_codes.push(candidate.product_code.clone());
            }
            let reservation =
                instore_code::issue(tx, req.department_id, group_no, None, None, occupied)?;
            (reservation.product_code, Some(reservation.instore_code))
        }
    } else {
        // 元JAN の無い品は 1 品 1 群。店内コードを不変キーにする
        instore_code::ensure_issue_open(tx)?;
        let reservation = instore_code::issue(tx, req.department_id, None, None, None, occupied)?;
        (reservation.product_code, Some(reservation.instore_code))
    };

    // 4. products INSERT
    let new_product = NewProduct {
        instore_code: new_instore_code.clone(),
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
        plu_dirty: true,
        plu_exported_at: None,
        plu_target: req.plu_target,
        pos_stock_sync: req.pos_stock_sync,
    };

    match product_repo::insert_product(tx, &new_product) {
        Ok(()) => {}
        // 単独品のキーは入力した元JAN。ほかの品の商品コードと同じ番号なら、欄と相手を名指して止める
        Err(DbError::DuplicateKey(_)) if jan == Some(product_code.as_str()) => {
            return Err(number_conflict_error(
                "jan_code",
                "元JAN",
                &product_code,
                &instore_code::describe_use(tx, &NumberUse::Key(product_code.clone()))?,
            ));
        }
        Err(DbError::DuplicateKey(_)) => {
            return Err(BizError::DuplicateProductCode(product_code));
        }
        Err(e) => return Err(BizError::DatabaseError(e)),
    }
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
            settlement_no: None,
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

    // 6. 棚卸し中チェック＋自動追加
    if let Some(stocktake) = stocktake_repo::find_active_stocktake(tx)? {
        let item = NewStocktakeItem {
            stocktake_id: stocktake.id,
            product_code: product_code.clone(),
            system_stock: req.initial_stock,
            actual_count: None,
        };
        stocktake_repo::insert_stocktake_item(tx, &item)?;
    }

    // 7. 操作ログ
    let log = NewOperationLog {
        operation_type: "product_create".to_string(),
        summary: format!("商品を登録しました: {} ({})", req.name, product_code),
        detail_json: None,
    };
    system_repo::insert_operation_log(tx, &log)?;

    Ok(ProductCreateResult {
        product_code,
        instore_code: new_instore_code,
        reassigned_product_codes,
        warnings,
    })
}

/// 商品を更新し、その商品の JAN（更新の前と後）の群がレジへ出す行が変わっていれば、今の代表を未反映にする。
/// 群から商品が抜けうる書込み（廃番の切替・対象外化・JAN の変更）は全部ここを通す（30 §4.4 手順 5a、33 §16.6）。
/// 抜けた商品は対象でなくなるので、残る代表を未反映にしないと、確認を終えた後は次の差分がレジの行を書き直せない。
/// 名称・売価などの変更は、変えた商品が群に残って自分が未反映になるので、ここを通さなくても差分に出る
fn update_product_tracking_plu_rows(
    conn: &DbConnection,
    product_code: &str,
    old_jan: Option<&str>,
    updates: &ProductUpdates,
) -> Result<bool, BizError> {
    let new_jan = updates
        .jan_code
        .as_ref()
        .map_or(old_jan, |jan| jan.as_deref());
    let mut jans: Vec<&str> = old_jan.into_iter().chain(new_jan).collect();
    jans.dedup();
    let rows = || {
        jans.iter()
            .map(|jan| plu_export_service::representative_row(conn, jan))
            .collect::<Result<Vec<_>, _>>()
    };
    let rows_before = rows()?;
    let updated = product_repo::update_product(conn, product_code, updates)?;
    // 行が同じなら、レジの登録はもう正しいので変えない。行を作れない代表は、商品コードで比べる
    // （作れない代表に代わったら未反映にして、次の差分の文字コードの検査に名指させる）
    let output = |rep: plu_export_service::RepresentativeRow| rep.row.ok_or(rep.product_code);
    for (before, after) in rows_before.into_iter().zip(rows()?) {
        if let Some(after) = after {
            let representative = after.product_code.clone();
            if before.map(output) != Some(output(after)) {
                let dirty = ProductUpdates {
                    plu_dirty: Some(true),
                    ..Default::default()
                };
                product_repo::update_product(conn, &representative, &dirty)?;
            }
        }
    }
    Ok(updated)
}

/// 商品情報を更新する（FUNC-4.4）
///
/// 売価/原価が変わった場合は price_history に記録し、売価・名称・部門・税率の変更時は plu_dirty=true。
pub fn update_product(
    conn: &mut DbConnection,
    product_code: &str,
    req: &ProductUpdateRequest,
) -> Result<ProductUpdateResult, BizError> {
    // 1. 既存商品の取得
    let existing = product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    // 2. バリデーション
    validate_update_request(req, existing.product.stock_unit, conn)?;

    // 3. BEGIN
    let tx = conn
        .transaction()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    // 3b. 在庫連動を始める（false → true）保存だけ: 連動しない間の売上（30、ADR D4・D8）。
    // 同じ元JAN の品は各品の連動を保つ（D-188）
    if req.pos_stock_sync == Some(true)
        && !existing.product.pos_stock_sync
        && !unlinked_sales_counted(&tx, product_code)?
    {
        return Err(stocktake_service::recount_required(
            &tx,
            product_code,
            MSG_RECOUNT_REQUIRED,
        )?);
    }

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
        product_repo::insert_price_history(&tx, &history)?;
    }

    #[cfg(test)]
    if failpoint::UPDATE_PRODUCT_AFTER_PRICE_HISTORY.with(|f| f.get()) {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "failpoint: update_product_after_price_history".into(),
        )));
    }

    // 5. products UPDATE（plu_dirty は売価の変更・PLU対象化・PLU の file の欄〈名称・部門・税率〉の変更で true。§4.4 手順 4〜4c）
    let plu_target_enabled = req.plu_target == Some(true) && !existing.product.plu_target;
    let plu_field_changed = req
        .name
        .as_ref()
        .is_some_and(|name| *name != existing.product.name)
        || req
            .department_id
            .is_some_and(|id| id != existing.product.department_id)
        || req
            .tax_rate
            .is_some_and(|rate| rate != existing.product.tax_rate);
    let mut updates = ProductUpdates {
        name: req.name.clone(),
        department_id: req.department_id,
        supplier_id: req.supplier_id,
        selling_price: req.selling_price,
        cost_price_centi: req.cost_price_centi,
        tax_rate: req.tax_rate.map(|rate| rate.as_str().to_string()),
        maker_code: req.maker_code.clone(),
        pos_stock_sync: req.pos_stock_sync,
        plu_target: req.plu_target,
        // 同じ単位なら SET に出さない。単位は plu_dirty の理由にならない（BIZ-01-D8）
        stock_unit: req
            .stock_unit
            .filter(|unit| *unit != existing.product.stock_unit),
        ..Default::default()
    };
    if selling_changed || plu_target_enabled || plu_field_changed {
        updates.plu_dirty = Some(true);
    }

    update_product_tracking_plu_rows(
        &tx,
        product_code,
        existing.product.jan_code.as_deref(),
        &updates,
    )?;
    // 連動の切替の TX はその商品を求め直す（値は変わらない。30）
    if req
        .pos_stock_sync
        .is_some_and(|linked| linked != existing.product.pos_stock_sync)
    {
        recompute_stock(&tx, product_code)?;
    }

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
        "pos_stock_sync",
        json!(prev.pos_stock_sync),
        req.pos_stock_sync.map(|v| json!(v)),
    );
    record(
        "plu_target",
        json!(prev.plu_target),
        req.plu_target.map(|v| json!(v)),
    );
    record(
        "stock_unit",
        json!(prev.stock_unit.as_str()),
        req.stock_unit.map(|v| json!(v.as_str())),
    );
    let detail = (!changes.is_empty()).then(|| serde_json::Value::Object(changes).to_string());
    let log = NewOperationLog {
        operation_type: "product_update".to_string(),
        summary: format!("商品を更新しました: {}", product_code),
        detail_json: detail,
    };
    system_repo::insert_operation_log(&tx, &log)?;

    // 7. COMMIT
    tx.commit()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    Ok(ProductUpdateResult { warnings: vec![] })
}

/// 売価・原価だけを安全に改定し、未紐付けの場合だけ取引先を補完する。
pub fn revise_product_price(
    conn: &mut DbConnection,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, BizError> {
    let existing = product_repo::find_by_product_code(conn, &input.product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    if let Some(message) =
        selling_and_cost_range_error(input.new_selling_price, input.new_cost_price_centi)
    {
        return Err(BizError::ValidationFailed(message));
    }

    if let Some(supplier_id) = input.assign_supplier_id {
        product_repo::find_supplier_by_id(conn, supplier_id)?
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
            plu_dirty_set: false,
            supplier_assigned: false,
        });
    }

    let tx = conn
        .transaction()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;

    if changed {
        product_repo::insert_price_history(
            &tx,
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
        plu_dirty: selling_changed.then_some(true),
        ..Default::default()
    };
    product_repo::update_product(&tx, &input.product_code, &updates)?;

    if changed {
        system_repo::insert_operation_log(
            &tx,
            &NewOperationLog {
                operation_type: "product_price_revise".to_string(),
                summary: format!("商品価格を改定しました: {}", input.product_code),
                detail_json: Some(format!(
                    r#"{{"selling_price":{{"old":{},"new":{}}},"cost_price_centi":{{"old":{},"new":{}}}}}"#,
                    existing.product.selling_price,
                    input.new_selling_price,
                    existing.product.cost_price_centi,
                    input.new_cost_price_centi
                )),
            },
        )?;
    }

    tx.commit()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;

    Ok(PriceRevisionResult {
        product_code: input.product_code,
        changed,
        plu_dirty_set: selling_changed,
        supplier_assigned,
    })
}

/// 商品の廃番フラグを反転する（FUNC-4.5）
pub fn toggle_discontinue(conn: &mut DbConnection, product_code: &str) -> Result<bool, BizError> {
    let existing = product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    let new_status = !existing.product.is_discontinued;

    let tx = conn
        .transaction()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    let updates = ProductUpdates {
        is_discontinued: Some(new_status),
        plu_dirty: new_status.then_some(true),
        plu_target: new_status.then_some(false),
        ..Default::default()
    };
    update_product_tracking_plu_rows(
        &tx,
        product_code,
        existing.product.jan_code.as_deref(),
        &updates,
    )?;

    let action = if new_status { "廃番" } else { "復帰" };
    let log = NewOperationLog {
        operation_type: "product_discontinue".to_string(),
        summary: format!("商品を{}しました: {}", action, product_code),
        detail_json: None,
    };
    system_repo::insert_operation_log(&tx, &log)?;

    tx.commit()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;

    Ok(new_status)
}

/// 商品コードで商品詳細を取得する
///
/// CMD-01 get_product 用。BIZ層ではロジックなし。IO層のラッパー。
pub fn get_product(
    conn: &DbConnection,
    product_code: &str,
) -> Result<ProductWithRelations, BizError> {
    product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound(format!("商品が見つかりません: {}", product_code)))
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

/// 部門選択候補を全件取得する（FUNC-4.7 / UI-01a-D7）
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
        DbError::NotFound => BizError::NotFound(format!("商品が見つかりません: {}", product_code)),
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

/// 販売番号（`instore_code ?? jan_code`）が有効か（30 §4.3。商品キーで補わない）
fn has_valid_sales_number(jan_code: Option<&str>, instore_code: Option<&str>) -> bool {
    instore_code
        .or(jan_code)
        .is_some_and(instore_code::is_valid_sales_number)
}

/// 新規の商品の PLU 対象の既定（BIZ-01-D2、D-189）: 元JAN があり販売番号が有効なら対象、元JAN の無い品は対象外
fn should_default_plu_target(jan_code: Option<&str>, instore_code: Option<&str>) -> bool {
    jan_code.is_some() && has_valid_sales_number(jan_code, instore_code)
}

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

/// 単位を変えてよいか（SPEC-UNIT-D2・BIZ-01-D8）。同じか、どちらも個数の単位。商品修正・CSV の preview・commit が共有する
fn stock_unit_change_allowed(existing: ProductStockUnit, new: ProductStockUnit) -> bool {
    existing == new
        || (stock_unit_kind(existing) == StockUnitKind::Count
            && stock_unit_kind(new) == StockUnitKind::Count)
}

fn stock_unit_changed_message(existing: ProductStockUnit, csv_value: &str) -> String {
    format!(
        "{MSG_STOCK_UNIT_KIND}（登録: {}、CSV: {}）",
        stock_unit_label(existing),
        csv_value
    )
}

/// 上書きが単位だけを変えるか（BIZ-01-D8 の上書きの `plu_dirty`）。
/// UPDATE に渡す `Some` の列のうち単位と plu_dirty の他が全て既存と同じなら真（比べる列は UPDATE が書く列と同じ）
fn overwrite_changes_unit_only(updates: &ProductUpdates, existing: &product_repo::Product) -> bool {
    fn same<T: PartialEq>(new: &Option<T>, old: &T) -> bool {
        new.as_ref().is_none_or(|new| new == old)
    }
    // field を足したら compile error で比べるかを決めさせるため `..` を置かない
    let ProductUpdates {
        jan_code,
        instore_code,
        name,
        department_id,
        supplier_id,
        selling_price,
        cost_price_centi,
        tax_rate,
        maker_code,
        stock_unit,
        is_discontinued,
        plu_dirty: _,
        plu_exported_at,
        plu_target,
        pos_stock_sync,
    } = updates;
    stock_unit.is_some()
        && same(jan_code, &existing.jan_code)
        && instore_code
            .as_ref()
            .is_none_or(|new| existing.instore_code.as_ref() == Some(new))
        && same(name, &existing.name)
        && same(department_id, &existing.department_id)
        && same(supplier_id, &existing.supplier_id)
        && same(selling_price, &existing.selling_price)
        && same(cost_price_centi, &existing.cost_price_centi)
        && same(&tax_rate.as_deref(), &existing.tax_rate.as_str())
        && same(maker_code, &existing.maker_code)
        && same(is_discontinued, &existing.is_discontinued)
        && same(plu_exported_at, &existing.plu_exported_at)
        && same(plu_target, &existing.plu_target)
        && same(pos_stock_sync, &existing.pos_stock_sync)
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

/// 商品 CSV の `在庫単位` の行の error（preview と commit の再検証が同じ文を使う）
fn stock_unit_invalid_message(value: &str) -> String {
    match retired_stock_unit_hint(value) {
        Some(hint) => format!("在庫単位が正しくありません: {value}（{hint}）"),
        None => format!("在庫単位が正しくありません: {value}"),
    }
}

/// 商品 CSV の commit の再検証（wire の行を信頼しない。BIZ-01-D8）。外れた最初の 1 件の文を返す
fn import_row_commit_error(
    row: &ImportRow,
    existing_unit: Option<ProductStockUnit>,
) -> Option<String> {
    if let Some(message) = selling_and_cost_range_error(row.selling_price, row.cost_price_centi) {
        return Some(message);
    }
    // 単位は 10 個の code（新規の行と上書きの行）
    let unit = match row.stock_unit.as_deref() {
        Some(code) => match ProductStockUnit::from_code(code) {
            Some(unit) => Some(unit),
            None => return Some(stock_unit_invalid_message(code)),
        },
        None => None,
    };
    match (existing_unit, unit) {
        // 上書きの行: 単位は個数の単位どうしでだけ変える。初期在庫は読まない
        (Some(existing), Some(unit)) if !stock_unit_change_allowed(existing, unit) => {
            Some(stock_unit_changed_message(existing, unit.as_str()))
        }
        (Some(_), _) => None,
        // 新規の行: 初期在庫は 0 以上で上限まで
        (None, _) => match row.initial_stock {
            Some(stock) if stock < 0 => Some(format!("初期在庫の値が不正です: '{stock}'")),
            Some(stock) if stock > MAX_STOCK_QUANTITY => Some(MSG_STOCK_TOO_LARGE.to_string()),
            _ => None,
        },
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
// 在庫連動を始める検査（30「計数の置き場と在庫の求め直しの契約」、ADR SPEC-STK-CNT-D4・D8）
// ---------------------------------------------------------------------------

/// 在庫連動を始める保存の拒否の文（30。一括 import の行の error も同じ文）
const MSG_RECOUNT_REQUIRED: &str =
    "連動しない間の売上があります。今の数を入れてから在庫連動にしてください";

/// 一括 import の上書きの行が在庫連動を始めるときの検査（30。preview の行の error と確定の拒否で同じ文）。
/// 同じ元JAN の品は各品の連動を保つので、元JAN の重なりでは拒まない
fn import_row_link_error(
    conn: &DbConnection,
    row: &ImportRow,
    existing: &product_repo::Product,
) -> Result<Option<String>, BizError> {
    let starts_link = !existing.pos_stock_sync && row.pos_stock_sync == Some(true);
    if starts_link && !unlinked_sales_counted(conn, &row.product_code)? {
        return Ok(Some(MSG_RECOUNT_REQUIRED.to_string()));
    }
    Ok(None)
}

/// 一括 import の確定の TX で当たった行の拒否（30。最初に当たった行を名指し、確定全体を戻す）
fn import_commit_link_error(product_code: &str, message: &str) -> BizError {
    BizError::ValidationFailed(format!(
        "商品 {product_code} の行: {message}。読み込みの後に登録か売上が変わったか、上書きを選んだほかの行と重なったため、取込みを止めました（どの行も取り込んでいません）。その行をスキップにするか、ファイルを選び直してもう一度読み込んでください"
    ))
}

// ---------------------------------------------------------------------------
// 一括インポート（BIZ-01 §4.7-4.8）
// ---------------------------------------------------------------------------

/// 一括インポート用行データ
///
/// オプション項目は None = CSV に値なし。デフォルト化は commit_import の INSERT 時のみ。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ImportRow {
    pub line_no: usize,
    pub product_code: String,
    pub name: String,
    pub department_id: i64,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: String,
    pub stock_unit: Option<String>,
    pub initial_stock: Option<i64>,
    pub jan_code: Option<String>,
    pub maker_code: Option<String>,
    pub supplier_id: Option<i64>,
    pub pos_stock_sync: Option<bool>,
    #[serde(default)]
    pub plu_target: Option<bool>,
    /// 任意の `店内コード` 列の値（文字列のまま。列なし・空欄は None。30 §4.8）
    #[serde(default)]
    pub instore_code: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// バリデーションエラー行
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ImportErrorRow {
    pub line_no: usize,
    pub raw_data: std::collections::HashMap<String, String>,
    pub errors: Vec<String>,
}

/// 重複行（product_code が既存）
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ImportDuplicateRow {
    pub line_no: usize,
    pub import_row: ImportRow,
    pub existing_product_code: String,
    /// 上書き後の表示用。確定に渡す import_row は列の省略や空欄を維持する。
    pub after_sales_number: Option<String>,
    pub after_plu_target: bool,
    pub after_pos_stock_sync: bool,
}

/// インポートプレビュー結果
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ImportPreview {
    pub valid_rows: Vec<ImportRow>,
    pub error_rows: Vec<ImportErrorRow>,
    pub duplicate_rows: Vec<ImportDuplicateRow>,
    /// 要採番の元行番号（番号入りCSV の準備へ戻す。該当なしは空）
    pub needs_number_lines: Vec<usize>,
    /// §4.3 の衝突・割当不一致を含むときだけ true
    pub has_number_conflict: bool,
}

/// インポート結果
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ProductImportResult {
    pub created_count: usize,
    pub updated_count: usize,
    pub skipped_count: usize,
}

const PRODUCT_CODE_TOO_LONG_MESSAGE: &str = "商品コードは100文字以内で入力してください";

/// 商品コードが上限（BIZ-01-D5、UTF-16 code unit）を超えるか
fn product_code_exceeds_max_len(code: &str) -> bool {
    code.encode_utf16().count() > crate::constants::PRODUCT_CODE_MAX_LEN
}

/// Excel の指数の形（`4.90123E+12`・`5E+12`）か。BIZ-01-D10 F1
fn is_exponent_form(value: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit());
    let Some((mantissa, exponent)) = value.split_once(['E', 'e']) else {
        return false;
    };
    exponent.strip_prefix('+').is_some_and(digits)
        && mantissa
            .split_once('.')
            .map_or(digits(mantissa), |(int, frac)| digits(int) && digits(frac))
}

/// 商品 CSV の商品コードと JANコードの形の行の error（BIZ-01-D10）。
/// preview（§4.8 手順 4）と commit（§4.9 手順 0）が同じ関数を呼ぶ。文の順は表の順（F1〜F4）。
/// `assigned` は、その商品コードが店内コードの割当（行の `店内コード` か登録済みの割当）と一致するか（F2 を通す元JAN 無し品）
fn import_code_shape_errors(
    product_code: &str,
    jan_code: Option<&str>,
    assigned: bool,
) -> Vec<String> {
    let exponent = |column: &str, value: &str| {
        format!(
            "{column}が指数の形です: '{value}'。Excel が桁を落として書いた値です。元の Excel でその列を文字列の値にして（TEXT の列）保存し直してください。セルを選んだときの上の欄（数式バー）に E+ が出るなら、元の資料から全部の桁を入れ直してください"
        )
    };
    let mut errors = Vec::new();
    if is_exponent_form(product_code) {
        errors.push(exponent("商品コード", product_code));
    }
    match jan_code.filter(|jan| !jan.is_empty()) {
        None => {
            if !assigned
                && matches!(product_code.len(), 8 | 13)
                && product_code.bytes().all(|byte| byte.is_ascii_digit())
            {
                errors.push(format!(
                    "商品コードが8桁か13桁の数字でJANコードが空です: '{product_code}'。JANを商品コードにした商品は、元の資料のJANをJANコードの欄に戻してください。店内コードの商品は、番号入りCSVの店内コードの欄を消さずに戻してください"
                ));
            }
        }
        Some(jan) if is_exponent_form(jan) => errors.push(exponent("JANコード", jan)),
        Some(jan) => match jan_code::validate(jan) {
            Ok(()) => {}
            Err(jan_code::JanCodeValidationError::InvalidLengthOrCharacters) => {
                errors.push(format!(
                    "JANコードが8桁か13桁の数字ではありません: '{jan}'。先頭の0が落ちていないかを見て、商品のバーコードの数字を元の資料から文字列で入れ直してください"
                ));
            }
            Err(jan_code::JanCodeValidationError::InvalidCheckDigit) => {
                errors.push(format!(
                    "JANコードのチェックディジットが合いません: '{jan}'。商品のバーコードの数字を元の資料から入れ直してください"
                ));
            }
        },
    }
    errors
}

/// 商品 CSV を読み、大きさ・空・必須列を確かめる（preview と番号入りCSV の準備が共用。30 §4.8 手順 1〜3）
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
    let required_headers = ["商品コード", "商品名", "部門ID", "売価", "原価", "税率"];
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

/// 行の番号の検査で当たった 1 件
struct ImportNumberError {
    message: String,
    /// 上書きの選択や対象外番号の修正など、個別の案内があれば一律に再読込みを求めない
    has_own_guidance: bool,
}

/// 番号の検査に渡す 1 行（30 §4.3・§4.8・§4.9）。preview は CSV の全行、確定は確定の対象の行
pub(crate) struct NumberRow<'a> {
    pub line_no: usize,
    pub key: &'a str,
    pub jan: &'a str,
    pub instore: &'a str,
    /// 確定に入る行（書く行）と、上書きか。None は書かない行（行エラーの行と、キーが空の行）
    pub write: Option<(&'a ImportRow, bool)>,
    /// 行エラーで確定に入らない行。番号は相手として数えるが、同じ元JAN の相手と、元JAN を直す行には数えない
    pub held: bool,
}

/// 重なりの相手（同じ CSV の行のその欄か、書く前からある使い方）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Opponent {
    Row { row: usize, column: &'static str },
    Use(NumberUse),
}

/// 番号の検査で当たったこと（`row` は渡した行の添字）。文にするのは `describe_number_findings`
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumberFinding {
    /// その行のその欄の番号が、相手と重なる
    Overlap {
        row: usize,
        column: &'static str,
        number: String,
        other: Opponent,
    },
    /// 同じ品に別の店内コード、または別の品に同じ（仲間、枝番）が指定された
    ConflictingCodes { row: usize, other_row: usize },
    /// 店内コードの割当を拒んだ
    Refused { row: usize, refusal: CodeRefusal },
    /// CSV に載らない既存品（不変キー）と同じ元JAN の仲間に入る
    ColorOutsideCsv { row: usize, partner: String },
    /// 要採番行（その元JAN の仲間の最小の番号。無ければ新しい仲間）
    Needed { row: usize, group_no: Option<i64> },
}

impl NumberFinding {
    /// 確定を止める番号衝突。案内をまとめる前の検査結果で決める（30 §4.3）。
    fn conflict_row(&self) -> Option<usize> {
        match self {
            Self::Refused {
                refusal: CodeRefusal::BadShape,
                ..
            }
            | Self::ColorOutsideCsv { .. }
            | Self::Needed { .. } => None,
            Self::Overlap { row, .. }
            | Self::ConflictingCodes { row, .. }
            | Self::Refused { row, .. } => Some(*row),
        }
    }
}

/// 番号の検査の結果（当たったことと、書いた件数）
pub(crate) struct NumberCheck {
    pub findings: Vec<NumberFinding>,
    created: usize,
    updated: usize,
}

const COLUMN_KEY: &str = "商品コード";
const COLUMN_JAN: &str = "JANコード";
const COLUMN_INSTORE: &str = "店内コード";

/// 書込みの試し（30 §4.8）。SAVEPOINT を開き、必ず戻す（preview と準備は DB を変えない）。
/// 戻すのは `close`。error で抜ける道は drop が戻す（呼出し側は error を返すので、TX は commit されない）
pub(crate) struct ImportTrial<'c>(&'c DbConnection);

const TRIAL_ROLLBACK: &str = "ROLLBACK TO import_trial; RELEASE import_trial";

impl<'c> ImportTrial<'c> {
    pub(crate) fn open(conn: &'c DbConnection) -> Result<Self, BizError> {
        conn.execute_batch("SAVEPOINT import_trial")
            .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
        Ok(Self(conn))
    }

    /// 試しを戻す。戻せなければ error（準備の TX に試しの行を残したまま commit させない）
    fn close(self) -> Result<(), BizError> {
        let rolled_back = self.0.execute_batch(TRIAL_ROLLBACK);
        std::mem::forget(self);
        rolled_back.map_err(|e| BizError::DatabaseError(DbError::from(e)))
    }
}

impl Drop for ImportTrial<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.0.execute_batch(TRIAL_ROLLBACK) {
            tracing::error!(%error, "商品 CSV の書込みの試しを戻せませんでした");
        }
    }
}

/// 行を書いた結果
enum RowWrite {
    Created,
    Updated,
    Refused,
}

/// 取込みの 1 行を書く（30 §4.9 手順 2）。確定と、preview・準備の試しが同じ関数を通る。
/// 店内コードの割当を拒むときは、その行を何も書かずに理由を返す
fn write_import_row(
    tx: &rusqlite::Transaction<'_>,
    row: &ImportRow,
    overwrite: bool,
    active_stocktake: Option<&stocktake_repo::Stocktake>,
) -> Result<RowWrite, BizError> {
    if overwrite {
        let existing = product_repo::find_by_product_code(tx, &row.product_code)?;
        let missing = || {
            BizError::ValidationFailed(format!(
                "{} 行目の上書き対象「{}」が見つかりません。取り込まずに止めました。登録内容を確かめて、ファイルを選び直してください",
                row.line_no, row.product_code
            ))
        };
        let existing = existing.ok_or_else(missing)?;
        if let Some(message) = import_row_commit_error(row, Some(existing.product.stock_unit)) {
            return Err(BizError::ValidationFailed(message));
        }
        // 在庫連動を始める検査（TX のその時点の状態で、書く前に。30）
        if let Some(message) = import_row_link_error(tx, row, &existing.product)? {
            return Err(import_commit_link_error(&row.product_code, &message));
        }
        // 店内コードの列を省いた行と、既に同じ割当を持つ行は既存の割当を保つ（不変キーは変えない）
        let new_instore_code = row
            .instore_code
            .clone()
            .filter(|_| existing.product.instore_code.is_none());
        if let Some(code) = row.instore_code.as_deref() {
            let refusal = match new_instore_code {
                Some(_) => instore_code::assign(tx, &row.product_code, code)?,
                None => instore_code::assignment_refusal(tx, &row.product_code, code)?,
            };
            if refusal.is_some() {
                return Ok(RowWrite::Refused);
            }
        }
        let toggles_link = row
            .pos_stock_sync
            .is_some_and(|linked| linked != existing.product.pos_stock_sync);
        // 単位の変更（前, 後）。再検証を通った行なので個数の単位どうし（BIZ-01-D8）
        let unit_change = row
            .stock_unit
            .as_deref()
            .and_then(ProductStockUnit::from_code)
            .filter(|unit| *unit != existing.product.stock_unit)
            .map(|unit| (existing.product.stock_unit, unit));
        // UPDATE: ImportRow → ProductUpdates マッピング（R2-1 + R3-1修正）
        let mut updates = ProductUpdates {
            jan_code: Some(row.jan_code.clone()),
            instore_code: new_instore_code,
            name: Some(row.name.clone()),
            department_id: Some(row.department_id),
            selling_price: Some(row.selling_price),
            cost_price_centi: Some(row.cost_price_centi),
            tax_rate: Some(row.tax_rate.clone()),
            supplier_id: row.supplier_id.map(Some),
            maker_code: row.maker_code.clone().map(Some),
            pos_stock_sync: row.pos_stock_sync,
            stock_unit: unit_change.map(|(_, new)| new),
            plu_dirty: Some(true),
            is_discontinued: None,
            plu_exported_at: None,
            plu_target: row.plu_target,
        };
        // 単位だけの上書きは plu_dirty を変えない（BIZ-01-D8）
        if overwrite_changes_unit_only(&updates, &existing.product) {
            updates.plu_dirty = None;
        }
        let old_jan = existing.product.jan_code.as_deref();
        if !update_product_tracking_plu_rows(tx, &row.product_code, old_jan, &updates)? {
            return Err(missing());
        }
        if toggles_link {
            // 連動の切替はその商品を求め直す（値は変わらない。30）
            recompute_stock(tx, &row.product_code)?;
        }
        // 単位を変えた商品ごとに TX の中でログを書く。失敗すれば TX 全体を戻す（BIZ-01-D8）
        if let Some((old, new)) = unit_change {
            let detail = serde_json::json!({
                "stock_unit": { "old": old.as_str(), "new": new.as_str() }
            });
            system_repo::insert_operation_log(
                tx,
                &NewOperationLog {
                    operation_type: "product_update".to_string(),
                    summary: format!("商品を更新しました: {}", row.product_code),
                    detail_json: Some(detail.to_string()),
                },
            )?;
        }
        return Ok(RowWrite::Updated);
    }
    if let Some(message) = import_row_commit_error(row, None) {
        return Err(BizError::ValidationFailed(message));
    }
    if let Some(code) = row.instore_code.as_deref() {
        if instore_code::assign(tx, &row.product_code, code)?.is_some() {
            return Ok(RowWrite::Refused);
        }
    }
    // INSERT: デフォルト化は INSERT 時のみ（R2-5対応）
    let stock_unit = row.stock_unit.clone().unwrap_or_else(|| "pcs".to_string());
    let initial_stock = row.initial_stock.unwrap_or(0);
    let pos_stock_sync = row.pos_stock_sync.unwrap_or(true);

    let new_product = NewProduct {
        instore_code: row.instore_code.clone(),
        product_code: row.product_code.clone(),
        jan_code: row.jan_code.clone(),
        name: row.name.clone(),
        department_id: row.department_id,
        supplier_id: row.supplier_id,
        selling_price: row.selling_price,
        cost_price_centi: row.cost_price_centi,
        tax_rate: row.tax_rate.clone(),
        maker_code: row.maker_code.clone(),
        stock_quantity: initial_stock,
        stock_unit,
        is_discontinued: false,
        plu_dirty: true,
        plu_exported_at: None,
        plu_target: row.plu_target.unwrap_or_else(|| {
            should_default_plu_target(row.jan_code.as_deref(), row.instore_code.as_deref())
        }),
        pos_stock_sync,
    };
    product_repo::insert_product(tx, &new_product)?;

    // 初期在庫 > 0 → movement 記録
    if initial_stock > 0 {
        inventory_repo::insert_movement(
            tx,
            &NewMovement {
                product_code: row.product_code.clone(),
                movement_type: MovementType::Receiving,
                quantity: initial_stock,
                stock_after: initial_stock,
                reference_type: None,
                reference_id: None,
                note: Some("一括インポートによる初期在庫".to_string()),
                business_date: chrono::Local::now().format("%Y-%m-%d").to_string(),
                settlement_no: None,
            },
        )?;
    }
    // 写しは初期在庫の movement から求め直す（30）
    recompute_stock(tx, &row.product_code)?;

    // 進行中棚卸し → stocktake_item 自動追加
    if let Some(stocktake) = active_stocktake {
        stocktake_repo::insert_stocktake_item(
            tx,
            &NewStocktakeItem {
                stocktake_id: stocktake.id,
                product_code: row.product_code.clone(),
                system_stock: initial_stock,
                actual_count: None,
            },
        )?;
    }
    Ok(RowWrite::Created)
}

/// 取込みの番号の検査の芯（30 §4.3・§4.8・§4.9）: 確定に入る行を書き、書いた後の状態で、番号の一致と
/// 同じ元JAN の群を見る。呼出し側が TX（確定）か `ImportTrial`（preview・準備）で包む。
/// 書かない行の番号は「この使い方を足したら」として同じ許す組に通す（行どうしの重なりは、相手が行エラーでも示す）。
/// `external` は準備・確定時の対象外番号（通常のプレビューでは空）
pub(crate) fn check_import_numbers(
    conn: &rusqlite::Transaction<'_>,
    rows: &[NumberRow<'_>],
    external: &std::collections::HashSet<String>,
) -> Result<NumberCheck, BizError> {
    use std::collections::{HashMap, HashSet};
    let before = instore_code::read_number_uses(conn)?;
    // キーが空の行の持ち主は、行ごとに別の仮の名（商品コードに入らない NUL で始める）
    let owners: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| match row.key {
            "" => format!("\0{index}"),
            key => key.to_string(),
        })
        .collect();
    let mut check = NumberCheck {
        findings: Vec::new(),
        created: 0,
        updated: 0,
    };

    // 1. 同一キーへの別番号と、同じ（仲間、枝番）の別品を全行で調べる。13 桁も同じなら欄どうしの照合（4）で示す。
    let mut pairs: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut conflicting = vec![false; rows.len()];
    for (index, row) in rows.iter().enumerate() {
        if !row.key.is_empty() && !row.instore.is_empty() {
            let previous = by_key.entry(row.key).or_default();
            for &peer in previous.iter() {
                if rows[peer].instore != row.instore {
                    for (row, other_row) in [(index, peer), (peer, index)] {
                        conflicting[row] = true;
                        check
                            .findings
                            .push(NumberFinding::ConflictingCodes { row, other_row });
                    }
                }
            }
            previous.push(index);
        }
        if let Some(pair) = instore_code::pair_of(row.instore) {
            pairs.entry(pair).or_default().push(index);
        }
    }
    for members in pairs.values() {
        for &row in members {
            for &other_row in members {
                if owners[row] == owners[other_row] {
                    continue;
                }
                conflicting[row] = true;
                if rows[row].instore != rows[other_row].instore {
                    check
                        .findings
                        .push(NumberFinding::ConflictingCodes { row, other_row });
                }
            }
        }
    }

    // 予約だけが欠けた商品の組も、別部門の品に渡さない。予約のある組は下の割当照合で調べる。
    for (code, uses) in &before {
        let Some(NumberUse::Instore(holder)) =
            uses.iter().find(|u| matches!(u, NumberUse::Instore(_)))
        else {
            continue;
        };
        if uses.contains(&NumberUse::Reserved(holder.clone())) {
            continue;
        }
        let Some(members) = instore_code::pair_of(code).and_then(|pair| pairs.get(&pair)) else {
            continue;
        };
        for &row in members {
            if rows[row].key != holder && rows[row].instore != code {
                conflicting[row] = true;
                check.findings.push(NumberFinding::Refused {
                    row,
                    refusal: CodeRefusal::PairTaken {
                        holder: holder.clone(),
                        other: code.clone(),
                    },
                });
            }
        }
    }

    // 2. 書かない行は試しの割当ができる前に照合する。組の重複があっても既存の予約・割当を調べる。
    let mut written = vec![false; rows.len()];
    let refusals = |row: usize| -> Result<_, BizError> {
        Ok(
            instore_code::assignment_refusals(conn, rows[row].key, rows[row].instore)?
                .into_iter()
                .map(move |refusal| NumberFinding::Refused { row, refusal }),
        )
    };
    for (index, row) in rows.iter().enumerate() {
        if (row.write.is_none() || conflicting[index]) && !row.instore.is_empty() {
            check.findings.extend(refusals(index)?);
        }
    }
    let active_stocktake = stocktake_repo::find_active_stocktake(conn)?;
    for (index, row) in rows.iter().enumerate() {
        let Some((import_row, overwrite)) = row.write.filter(|_| !conflicting[index]) else {
            continue;
        };
        match write_import_row(conn, import_row, overwrite, active_stocktake.as_ref())? {
            RowWrite::Created => check.created += 1,
            RowWrite::Updated => check.updated += 1,
            RowWrite::Refused => {
                check.findings.extend(refusals(index)?);
                continue;
            }
        }
        written[index] = true;
    }

    // 3. 書いた後の状態に、書かない行の番号と対象外の外部番号を足す
    let state = instore_code::read_number_uses(conn)?;
    let mut after = state.clone();
    // （番号、使い方）→ その使い方を持ち込む行
    let mut claims: HashMap<(&str, NumberUse), Vec<usize>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        let owner = &owners[index];
        for (number, held) in [
            (row.key, NumberUse::Key(owner.clone())),
            (row.jan, NumberUse::Jan(owner.clone())),
            (row.instore, NumberUse::Instore(owner.clone())),
        ] {
            if number.is_empty() {
                continue;
            }
            if !written[index] {
                let held_by = after.entry(number.to_string()).or_default();
                if !held_by.contains(&held) {
                    held_by.push(held.clone());
                }
            }
            claims.entry((number, held)).or_default().push(index);
        }
    }
    for number in external {
        after
            .entry(number.clone())
            .or_default()
            .push(NumberUse::External);
    }
    // 同じ元JAN の群は、書いた後の状態（書かない行の番号を足す前）で見る
    let coded: std::collections::HashSet<String> = state
        .values()
        .flatten()
        .filter_map(|held| match held {
            NumberUse::Instore(owner) => Some(owner.clone()),
            _ => None,
        })
        .collect();
    let jan_holders: HashMap<&str, Vec<String>> = rows
        .iter()
        .filter(|row| !row.jan.is_empty())
        .map(|row| {
            let holders = state
                .get(row.jan)
                .into_iter()
                .flatten()
                .filter_map(|held| match held {
                    NumberUse::Jan(owner) => Some(owner.clone()),
                    _ => None,
                });
            (row.jan, holders.collect())
        })
        .collect();

    // 4. 新しい一致を、持ち込んだ行に帰す。両方の使い方がこの CSV の行のものなら、両方の行に相手の行を示す（TD-1277）
    let csv_column = |held: &NumberUse| match held {
        NumberUse::Key(_) => COLUMN_KEY,
        NumberUse::Jan(_) => COLUMN_JAN,
        _ => COLUMN_INSTORE,
    };
    // 予約は、その番号を店内コードとして持ち込んだ行のもの
    let as_claimed = |held: &NumberUse| match held {
        NumberUse::Reserved(owner) => NumberUse::Instore(owner.clone()),
        held => held.clone(),
    };
    // 行エラーで書けなかった「元JAN をキーに戻す」訂正は、他の行の一致を許す根拠にしない。
    // 訂正値自体の衝突も調べるため、その番号だけ訂正あり・なしの両方を見る（30 §4.3）。
    let mut without_correction = NumberUses::new();
    for (index, row) in rows.iter().enumerate() {
        if written[index] || row.key.is_empty() || row.jan != row.key {
            continue;
        }
        let jan = NumberUse::Jan(row.key.to_string());
        if state.get(row.key).is_some_and(|uses| {
            uses.contains(&NumberUse::Key(row.key.to_string())) && !uses.contains(&jan)
        }) {
            let mut uses = after[row.key].clone();
            uses.retain(|held| *held != jan);
            without_correction.insert(row.key.to_string(), uses);
        }
    }
    let mut violations = instore_code::new_violations(&before, &after);
    violations.extend(instore_code::new_violations(&before, &without_correction));
    for violation in violations {
        let number = violation.number.as_str();
        let was = before.get(number).map(Vec::as_slice).unwrap_or(&[]);
        let claimers = |held: &NumberUse| {
            claims
                .get(&(number, as_claimed(held)))
                .map(Vec::as_slice)
                .unwrap_or(&[])
        };
        let mut blamed = false;
        for (mine, other) in [(&violation.a, &violation.b), (&violation.b, &violation.a)] {
            let other_rows = claimers(other);
            if was.contains(mine) && other_rows.is_empty() && *other != NumberUse::External {
                continue;
            }
            for &row in claimers(mine) {
                let mut report = |other| {
                    check.findings.push(NumberFinding::Overlap {
                        row,
                        column: csv_column(mine),
                        number: number.to_string(),
                        other,
                    });
                    blamed = true;
                };
                for &other_row in other_rows {
                    report(Opponent::Row {
                        row: other_row,
                        column: csv_column(other),
                    });
                }
                // 試しの割当は行だけを示す。検査前からある割当・予約は、発行先の行があっても別に残す。
                if other_rows.is_empty()
                    || (was.contains(other)
                        && matches!(other, NumberUse::Instore(_) | NumberUse::Reserved(_)))
                {
                    report(Opponent::Use(other.clone()));
                }
            }
        }
        // 対象外行の外部番号と、この CSV が触れない登録済みの番号の一致は止めない（この取込みが作った重なりではない）
        if !blamed && [&violation.a, &violation.b].contains(&&NumberUse::External) {
            continue;
        }
        if !blamed {
            // どの行の欄にも写せない一致（番号と両方の使い方を示して止める）
            return Err(BizError::ValidationFailed(instore_code::violation_message(
                conn, &violation,
            )?));
        }
    }

    // 5. 同じ元JAN の群（30 §4.8 の冒頭）。行エラーの行は相手に数えない（自分の分類は、書いたとして見る）
    let written_keys: HashSet<&str> = rows
        .iter()
        .enumerate()
        .filter(|(index, _)| written[*index])
        .map(|(_, row)| row.key)
        .collect();
    let mut jan_rows: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        if !row.held && !row.jan.is_empty() {
            jan_rows.entry(row.jan).or_default().insert(&owners[index]);
        }
    }
    let holds_jan = |uses: &NumberUses, number: &str, owner: &str| {
        uses.get(number)
            .is_some_and(|held| held.contains(&NumberUse::Jan(owner.to_string())))
    };
    for (index, row) in rows.iter().enumerate() {
        let owner = owners[index].as_str();
        let has_code = !row.instore.is_empty() || coded.contains(owner);
        if row.jan.is_empty() {
            // ① 商品コードと元JAN がともに空
            if row.key.is_empty() && !has_code {
                check.findings.push(NumberFinding::Needed {
                    row: index,
                    group_no: None,
                });
            }
            continue;
        }
        // その元JAN の仲間に新しく入る行（新しい行と、元JAN が変わる上書きの行）は、仲間の登録済みの品も CSV に要る
        let outside = (!holds_jan(&before, row.jan, owner))
            .then(|| jan_holders.get(row.jan))
            .flatten()
            .into_iter()
            .flatten()
            .find(|partner| {
                partner.as_str() != owner
                    && holds_jan(&before, row.jan, partner)
                    && !written_keys.contains(partner.as_str())
            })
            .cloned();
        if let Some(partner) = outside {
            check.findings.push(NumberFinding::ColorOutsideCsv {
                row: index,
                partner,
            });
            continue;
        }
        // ② 同じ空でない元JAN の別商品が、確定に入る行としてこの CSV にある（商品コード記入済みの行も含む）
        let partners = jan_rows
            .get(row.jan)
            .is_some_and(|members| members.iter().any(|member| *member != owner));
        if !has_code && partners {
            check.findings.push(NumberFinding::Needed {
                row: index,
                group_no: instore_code_repo::min_group_of_jan(conn, row.jan)?,
            });
        }
    }
    Ok(check)
}

/// 行ごとの番号の文（`describe_number_findings` の戻り値）
#[derive(Default)]
pub(crate) struct RowNumberErrors {
    /// CSV に載らない既存品と同じ元JAN の仲間に入る行の文と、相手の行を名指すか
    color: Option<(String, bool)>,
    /// 店内コードの文、次に商品コード・JANコードの文。同じ行に CSV の相手・DB の品・PLU の枠の文を並べる。
    /// 確定を拒むときは最初の行の先頭の文を使う。
    messages: Vec<ImportNumberError>,
    /// 要採番行なら、その元JAN の仲間の最小の番号
    pub needed: Option<Option<i64>>,
}

/// 番号の検査で当たったことを、行ごとの文にする（30 §4.3「行・相手・欄を示す」）。相手の語は書く前の DB で引くので、
/// 試しの書込みを戻した後に呼ぶ。ほかの行が確定に入れば無くなるものは、その行と直し方を名指す
/// （preview は行エラーの行、確定 `commit` は上書きの要る相手の品）
pub(crate) fn describe_number_findings(
    conn: &DbConnection,
    rows: &[NumberRow<'_>],
    findings: &[NumberFinding],
    commit: bool,
) -> Result<std::collections::HashMap<usize, RowNumberErrors>, BizError> {
    let recheck = "元の資料を確かめて直し、もう一度読み込んでください";
    let product = |code: &str| instore_code::describe_product(conn, code);
    let held_row = |code: &str| rows.iter().find(|row| row.held && row.key == code);
    let in_commit = |code: &str| rows.iter().any(|row| row.key == code);
    let exists = |code: &str| -> Result<bool, BizError> {
        Ok(!code.is_empty() && product_repo::find_by_product_code(conn, code)?.is_some())
    };
    let held_correction =
        |overlap: String, row: &NumberRow<'_>| -> Result<ImportNumberError, BizError> {
            Ok(ImportNumberError {
                message: format!(
                    "{overlap}。{} 行目がこの商品の元JAN を直すと重なりは無くなりますが、{}",
                    row.line_no,
                    instore_code::describe_held_row(row.line_no, &product(row.key)?)
                ),
                has_own_guidance: true,
            })
        };
    // 同じ行・番号・原因の欄をまとめる。予約と同じ発行先の割当は 1 件、別の番号や相手は別件。
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Cause<'a> {
        Peer(usize),
        ConflictingCodes(usize),
        BadShape,
        Product(&'a str),
        PairTaken(&'a str, &'a str),
        Reissued(&'a str),
        Jan(&'a str),
        Slot(i64),
        External,
    }
    #[derive(Default)]
    struct Columns {
        mine: Vec<&'static str>,
        other: Vec<&'static str>,
    }
    let mut groups = std::collections::BTreeMap::new();
    let mut described: std::collections::HashMap<usize, RowNumberErrors> = Default::default();
    for finding in findings {
        let (row, number, column, cause, other_column) = match finding {
            NumberFinding::Overlap {
                row,
                column,
                number,
                other,
            } => {
                let (cause, other_column) = match other {
                    Opponent::Row { row, column } => (Cause::Peer(*row), Some(*column)),
                    Opponent::Use(NumberUse::Jan(key)) => (Cause::Jan(key), None),
                    Opponent::Use(NumberUse::Key(key)) => (Cause::Product(key), Some(COLUMN_KEY)),
                    Opponent::Use(NumberUse::Instore(key) | NumberUse::Reserved(key)) => {
                        (Cause::Product(key), Some(COLUMN_INSTORE))
                    }
                    Opponent::Use(NumberUse::Slot(memory)) => (Cause::Slot(*memory), None),
                    Opponent::Use(NumberUse::External) => (Cause::External, None),
                };
                (*row, number.as_str(), *column, cause, other_column)
            }
            NumberFinding::ConflictingCodes { row, other_row } => (
                *row,
                rows[*row].instore,
                COLUMN_INSTORE,
                Cause::ConflictingCodes(*other_row),
                None,
            ),
            NumberFinding::Refused { row, refusal } => {
                let (cause, other_column) = match refusal {
                    CodeRefusal::BadShape => (Cause::BadShape, None),
                    CodeRefusal::Moved { holder } => (Cause::Product(holder), Some(COLUMN_INSTORE)),
                    CodeRefusal::PairTaken { holder, other } => {
                        (Cause::PairTaken(holder, other), None)
                    }
                    CodeRefusal::Reissued { other } => (Cause::Reissued(other), None),
                };
                (
                    *row,
                    rows[*row].instore,
                    COLUMN_INSTORE,
                    cause,
                    other_column,
                )
            }
            NumberFinding::ColorOutsideCsv { row, partner } => {
                let overwrite = exists(rows[*row].key)?;
                let partner_name = product_repo::find_by_product_code(conn, partner)?
                    .map(|found| found.product.name)
                    .unwrap_or_default();
                let color = match held_row(partner) {
                    Some(held) => (
                        format!(
                            "同じ元JANの商品「{partner_name}」の行はこのCSVにありますが、{}",
                            instore_code::describe_held_row(held.line_no, &product(partner)?)
                        ),
                        true,
                    ),
                    // 確定に入っていない相手: preview を通った行なら、相手の行の上書きで通る
                    None if commit => (
                        format!(
                            "同じ元JANの商品 {}の行も一緒に取り込む必要があります。{}",
                            product(partner)?,
                            instore_code::describe_unselected_row(
                                &product(partner)?,
                                instore_csv::color_outside_csv_fix(overwrite)
                            )
                        ),
                        true,
                    ),
                    None => (
                        instore_csv::color_outside_csv_message(&partner_name, overwrite),
                        false,
                    ),
                };
                described.entry(*row).or_default().color = Some(color);
                continue;
            }
            NumberFinding::Needed { row, group_no } => {
                described.entry(*row).or_default().needed = Some(*group_no);
                continue;
            }
        };
        let columns = groups
            .entry((row, cause, number))
            .or_insert_with(Columns::default);
        if !columns.mine.contains(&column) {
            columns.mine.push(column);
        }
        if let Some(other) = other_column {
            if !columns.other.contains(&other) {
                columns.other.push(other);
            }
        }
    }

    // 元JAN の訂正後も残る登録・予約・枠の重なりがあれば、上書きへ誘導しない。
    let mut blocked = std::collections::HashSet::new();
    let order = |column: &&str| match *column {
        COLUMN_INSTORE => 0,
        COLUMN_KEY => 1,
        _ => 2,
    };
    let mut groups: Vec<_> = groups.into_iter().collect();
    for ((row, cause, _), columns) in &mut groups {
        columns.mine.sort_by_key(order);
        columns.other.sort_by_key(order);
        let persists = match cause {
            Cause::Product(_) => {
                columns.other.contains(&COLUMN_INSTORE) || columns.mine.contains(&COLUMN_INSTORE)
            }
            Cause::PairTaken(..) | Cause::Reissued(_) | Cause::Slot(_) | Cause::External => true,
            _ => false,
        };
        if persists {
            blocked.insert(*row);
        }
    }
    groups.sort_by_key(|((row, cause, _), columns)| {
        let first = columns.mine[0];
        (
            *row,
            order(&first),
            first != COLUMN_INSTORE && matches!(cause, Cause::Peer(_)),
        )
    });
    let restore = "番号入りCSVの店内コードの欄を変えずに戻してください";
    let contact = "どちらも正しい番号なら、番号を動かさずに開発の担当へ連絡してください";
    let plain = |message| ImportNumberError {
        message,
        has_own_guidance: false,
    };
    for ((row, cause, number), columns) in groups {
        let column = if columns.mine == [COLUMN_INSTORE, COLUMN_KEY] {
            "商品コードと店内コード".to_string()
        } else {
            columns.mine.join("・")
        };
        let other = columns.other.join("・");
        let error = match cause {
            Cause::Peer(peer) if peer == row => plain(format!(
                "{column} に同じ番号 {number} が入っています。{recheck}"
            )),
            Cause::Peer(peer) => {
                let partner = &rows[peer];
                let overlap = format!(
                    "{column} {number} は {} 行目の「{other}」と重なっています", partner.line_no
                );
                if !blocked.contains(&row)
                    && partner.held
                    && columns.mine == [COLUMN_JAN]
                    && columns.other == [COLUMN_KEY]
                    && partner.jan == number
                    && exists(partner.key)?
                {
                    held_correction(overlap, partner)?
                } else {
                    plain(format!("{overlap}。{recheck}"))
                }
            }
            Cause::ConflictingCodes(peer) if !rows[row].key.is_empty() && rows[row].key == rows[peer].key => plain(format!(
                "商品コード {} の店内コード {number} は {} 行目の店内コード {} と違います。{restore}",
                rows[row].key, rows[peer].line_no, rows[peer].instore
            )),
            Cause::ConflictingCodes(peer) => plain(format!(
                "店内コード {number} は {} 行目の店内コード {} と仲間番号・枝番が同じです。{restore}",
                rows[peer].line_no, rows[peer].instore
            )),
            Cause::BadShape => plain(format!(
                "店内コードが正しい番号ではありません: '{number}'。{restore}"
            )),
            Cause::PairTaken(holder, code) => plain(format!(
                "店内コード {number} は {} の店内コード {code} と仲間番号・枝番が同じです。{restore}", product(holder)?
            )),
            Cause::Reissued(code) => plain(format!(
                "この商品には店内コード {code} を発行済みです。{number} には付け替えられません。{restore}"
            )),
            Cause::Product(holder)
                if columns.mine.contains(&COLUMN_INSTORE)
                    && columns.other.contains(&COLUMN_INSTORE) =>
            {
                plain(format!(
                    "{column} {number} は別の商品（{holder}）に発行した番号です。別の商品へ付け替えることはできません。{restore}"
                ))
            }
            Cause::Jan(key) | Cause::Product(key) => {
                let jan = matches!(cause, Cause::Jan(_));
                let field = if jan { "元JAN" } else { &other };
                let name = product(key)?;
                let overlap = format!("{column} {number} は {name} の{field} と重なっています");
                let correctable = !blocked.contains(&row)
                    && (jan || (columns.other == [COLUMN_KEY] && columns.mine == [COLUMN_JAN]));
                let correction = held_row(key).filter(|r| {
                    correctable && if jan { r.jan != number } else { r.jan == number }
                });
                if let Some(held) = correction {
                    held_correction(overlap, held)?
                } else if correctable && commit && !in_commit(key) {
                    ImportNumberError {
                        message: format!("{overlap}。{}", instore_code::describe_unselected_row(&name, recheck)),
                        has_own_guidance: true,
                    }
                } else {
                    plain(format!("{overlap}。{recheck}。{contact}"))
                }
            }
            Cause::Slot(memory) => {
                let slot = if columns.mine == [COLUMN_KEY] {
                    plu_slot_repo::find_slot_by_memory_no(conn, memory)?
                        .filter(|slot| slot.scanning_code.as_deref() == Some(number))
                } else {
                    None
                };
                plain(match slot {
                    Some(slot) => register_slot_message(
                        number, memory, slot.status == plu_slot_repo::PluSlotStatus::Reserved,
                    ),
                    None => format!(
                        "{column} {number} は {} と重なっています。{recheck}。{contact}",
                        instore_code::describe_use(conn, &NumberUse::Slot(memory))?
                    ),
                })
            }
            Cause::External if commit => ImportNumberError {
                message: format!("{column} {number} が、対象外行の外部番号と重なっています。対象外番号の入力を確かめてください。CSVを直した場合だけファイルを選び直してください。{contact}"),
                has_own_guidance: true,
            },
            Cause::External => plain(format!(
                "{column} {number} が、対象外行の外部番号と重なっています。元の資料を確かめて直してください。{contact}"
            )),
        };
        described.entry(row).or_default().messages.push(error);
    }
    Ok(described)
}

/// 商品コードが、記録にあるレジの枠の番号と重なる行の文（30 §4.3。枠の番号、PLU を書いても残ること、直し方の順）。
/// `reserved` の枠はアプリが確保してまだレジへ書いていないこともあるので、レジに登録が残るとは言わない（33 §16.3・§16.4）
fn register_slot_message(number: &str, memory_no: i64, reserved: bool) -> String {
    let state = if reserved {
        "アプリがこの番号を予約しています".to_string()
    } else {
        format!("PLU をレジへ書いても、レジの {memory_no} 番のこの登録は残ります")
    };
    format!(
        "商品コード {number} は レジの PLU の {memory_no} 番の登録 と重なっています。{state}。この番号がこの商品の JAN なら、JANコードの欄にも同じ番号を入れてください。違うなら、商品コードを別の番号にしてください。直したら、もう一度読み込んでください。どちらにも当たらないときは、開発の担当へ連絡してください"
    )
}

/// 商品マスタCSVファイルをプレビューする（確定と同じ書込みを試して必ず戻す。DB は変わらない）
///
/// 30-biz-product-service.md §4.7 / BIZ-01-VAL-D1
pub fn preview_import(conn: &DbConnection, file_bytes: &[u8]) -> Result<ImportPreview, BizError> {
    let parse_result = parse_import_file(file_bytes)?;
    // 試しの書込みは SAVEPOINT で戻し、この TX も commit しない
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    Ok(preview_parsed(&tx, &parse_result, &Default::default())?.preview)
}

/// preview の芯（30 §4.8）。読み込んだ CSV の全行を検査し、確定に入る行を試しに書いて番号を見る。
/// 準備は、要採番行ごとの仲間の番号と、番号の衝突の文も使う。
/// `external` は対象外行の外部番号。通常の preview では空集合
pub(crate) fn preview_parsed(
    conn: &rusqlite::Transaction<'_>,
    parse_result: &crate::io::product_csv_importer::ImportParseResult,
    external: &std::collections::HashSet<String>,
) -> Result<ParsedPreview, BizError> {
    // 行エラーの行は確定に入らないので、試しに書かない（元JAN を直す行・同じ元JAN の相手に数えない。30 §4.3・§4.8）。
    // それで行エラーが増えたら、増えなくなるまで見直す
    // ponytail: 行エラーのある CSV は全行の検査と試しの書込みを 2 回以上流す。大きい CSV の preview が遅ければ、番号の検査だけを見直す形にする
    let mut known: std::collections::HashMap<usize, Vec<String>> = parse_result
        .parse_errors
        .iter()
        .map(|error| (error.line_no, vec![error.error_message.clone()]))
        .collect();
    loop {
        let checked = preview_rows(conn, parse_result, &known, external)?;
        let before = known.len();
        for row in &checked.preview.error_rows {
            known.insert(row.line_no, row.errors.clone());
        }
        if known.len() == before {
            return Ok(checked);
        }
    }
}

/// preview の芯の結果
pub(crate) struct ParsedPreview {
    pub preview: ImportPreview,
    /// 要採番行の元行番号 → その元JAN の仲間の最小の番号（無ければ新しい仲間）
    pub needed_groups: std::collections::HashMap<usize, Option<i64>>,
    /// 衝突した各行の番号の案内（同時に起きた形式不正を含む。元行番号と文を行順に返す）
    pub conflicts: Vec<(usize, String)>,
}

/// preview の検査を終えた 1 行
struct CheckedRow<'a> {
    row: &'a crate::io::product_csv_importer::ParsedRow,
    /// 番号の検査のほかの行エラー。番号の文は `number_at` の位置に入れる
    errors: Vec<String>,
    number_at: usize,
    /// 行エラーの無い行の取込みの形
    import_row: Option<ImportRow>,
    existing: Option<product_repo::Product>,
}

/// preview の 1 回分。`known` は、行エラーと分かっている行（確定に入らない行）と、その文
fn preview_rows(
    conn: &rusqlite::Transaction<'_>,
    parse_result: &crate::io::product_csv_importer::ImportParseResult,
    known: &std::collections::HashMap<usize, Vec<String>>,
    external: &std::collections::HashSet<String>,
) -> Result<ParsedPreview, BizError> {
    let mut needs_number_lines = Vec::new();
    let mut needed_groups = std::collections::HashMap::new();
    let mut conflicts = Vec::new();
    let mut checked: Vec<CheckedRow<'_>> = Vec::with_capacity(parse_result.rows.len());

    // 部門リストをキャッシュ（N+1回避）
    let departments = product_repo::list_departments(conn)?;
    let dept_ids: std::collections::HashSet<i64> = departments.iter().map(|d| d.id).collect();

    // 取引先リストをキャッシュ
    let suppliers = product_repo::list_suppliers(conn)?;
    let supplier_ids: std::collections::HashSet<i64> = suppliers.iter().map(|s| s.id).collect();

    let mut valid_rows = Vec::new();
    let mut error_rows = Vec::new();
    let mut duplicate_rows = Vec::new();

    // #2 (P1): IO-03 の parse_errors を error_rows にマージ
    for parse_err in &parse_result.parse_errors {
        error_rows.push(ImportErrorRow {
            line_no: parse_err.line_no,
            raw_data: std::collections::HashMap::new(),
            errors: vec![parse_err.error_message.clone()],
        });
    }

    // #5 (P2): CSV内重複検出用
    let mut seen_codes: std::collections::HashSet<String> = std::collections::HashSet::new();

    for row in &parse_result.rows {
        let line_no = row.line_no; // IO-03 が保持する元CSVの行番号
        let mut errors = Vec::new();

        // 3. 各行バリデーション
        let product_code = row.fields.get("商品コード").cloned().unwrap_or_default();
        // 商品コードが空の行は、番号の検査の後で要採番か書き漏れかを決める
        if product_code_exceeds_max_len(&product_code) {
            errors.push(PRODUCT_CODE_TOO_LONG_MESSAGE.to_string());
        }

        // #5 (P2): CSV内重複チェック
        if !product_code.is_empty() && !seen_codes.insert(product_code.clone()) {
            errors.push("CSV内で商品コードが重複しています".to_string());
        }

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

        let tax_rate = row.fields.get("税率").cloned().unwrap_or_default();
        if !["10", "8", "0"].contains(&tax_rate.as_str()) {
            errors.push("税率は '10', '8', '0' のいずれかで入力してください".to_string());
        }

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
        let stock_unit = unit.map(|unit| unit.as_str().to_string());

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

        let jan_code =
            row.fields
                .get("JANコード")
                .and_then(|v| if v.is_empty() { None } else { Some(v.clone()) });
        let instore_code = Some(instore_csv::field(row, instore_csv::COL_INSTORE))
            .filter(|code| !code.is_empty())
            .map(str::to_string);
        // 上書きの候補は既存のキーで比べる（割当・単位）
        let existing = if product_code.is_empty() {
            None
        } else {
            product_repo::find_by_product_code(conn, &product_code)?
        };
        let existing_instore_code = existing
            .as_ref()
            .and_then(|existing| existing.product.instore_code.as_deref());
        // BIZ-01-D10: 重複の分類より前なので上書きの候補の行にも当たる
        errors.extend(import_code_shape_errors(
            &product_code,
            jan_code.as_deref(),
            instore_code.as_deref().or(existing_instore_code) == Some(product_code.as_str()),
        ));
        // §4.3 の番号の文は、全行を試しに書いた後でここへ入れる
        let number_at = errors.len();
        let maker_code = row.fields.get("メーカー品番").and_then(|v| {
            if v.is_empty() {
                None
            } else {
                Some(v.clone())
            }
        });

        let supplier_id = match row.fields.get("取引先ID") {
            Some(v) if !v.is_empty() => match v.parse::<i64>() {
                Ok(n) => Some(n),
                Err(_) => {
                    errors.push(format!("取引先IDの値が不正です: '{}'", v));
                    None
                }
            },
            _ => None,
        };

        let pos_stock_sync = match row.fields.get("POS在庫連動") {
            Some(v) if !v.is_empty() => match v.as_str() {
                "1" | "true" | "はい" => Some(true),
                "0" | "false" | "いいえ" => Some(false),
                _ => {
                    errors.push(format!(
                        "POS在庫連動の値が不正です: '{}' (1/0/true/false)",
                        v
                    ));
                    None
                }
            },
            _ => None,
        };

        let mut warnings = Vec::new();
        let plu_target = match row.fields.get("PLU対象") {
            Some(value) if !value.is_empty() => match value.as_str() {
                "1" if has_valid_sales_number(
                    jan_code.as_deref(),
                    instore_code.as_deref().or(existing_instore_code),
                ) =>
                {
                    Some(true)
                }
                "1" => {
                    warnings.push(
                        "レジで使える番号（JANコードか店内コード）が無いため対象外として取り込みます"
                            .to_string(),
                    );
                    Some(false)
                }
                "0" => Some(false),
                _ => {
                    errors.push(format!("PLU対象の値が不正です: '{}' (1/0/空欄)", value));
                    None
                }
            },
            _ => None,
        };

        // supplier_id 存在確認（R2-6対応）
        if let Some(sid) = supplier_id {
            if !supplier_ids.contains(&sid) {
                errors.push(format!("取引先ID {} が存在しません", sid));
            }
        }

        // 既存の商品の行（上書きの候補）は個数の単位どうしでだけ単位を変えられる（SPEC-UNIT-D2・BIZ-01-D8）
        if let (Some(existing), Some(unit)) = (&existing, unit) {
            if !stock_unit_change_allowed(existing.product.stock_unit, unit) {
                errors.push(stock_unit_changed_message(
                    existing.product.stock_unit,
                    raw_stock_unit,
                ));
            }
        }

        let mut import_row = if errors.is_empty() {
            Some(ImportRow {
                instore_code,
                line_no,
                product_code,
                name,
                department_id: department_id.unwrap(),
                selling_price: selling_price.unwrap(),
                cost_price_centi: cost_price_centi.unwrap(),
                tax_rate,
                stock_unit,
                initial_stock,
                jan_code,
                maker_code,
                supplier_id,
                pos_stock_sync,
                plu_target,
                warnings,
            })
        } else {
            None
        };
        // 在庫連動を始める検査（30）: 上書きの候補で当たる行は error 行にする
        if let (Some(candidate), Some(existing)) = (&import_row, &existing) {
            if let Some(message) = import_row_link_error(conn, candidate, &existing.product)? {
                errors.push(message);
                import_row = None;
            }
        }
        checked.push(CheckedRow {
            row,
            errors,
            number_at,
            import_row,
            existing: existing.map(|found| found.product),
        });
    }

    // 4. 番号の検査（§4.3）: 行エラーの無い行を試しに書き、書いた後の状態で見て、必ず戻す
    let rows: Vec<NumberRow<'_>> = checked
        .iter()
        .map(|checked| {
            let key = instore_csv::field(checked.row, instore_csv::COL_PRODUCT_CODE);
            let held = !checked.errors.is_empty() || known.contains_key(&checked.row.line_no);
            NumberRow {
                line_no: checked.row.line_no,
                key,
                jan: instore_csv::field(checked.row, instore_csv::COL_JAN),
                instore: instore_csv::field(checked.row, instore_csv::COL_INSTORE),
                write: checked
                    .import_row
                    .as_ref()
                    .filter(|_| !held && !key.is_empty())
                    .map(|row| (row, checked.existing.is_some())),
                held,
            }
        })
        .collect();
    let trial = ImportTrial::open(conn)?;
    let check = check_import_numbers(conn, &rows, external)?;
    trial.close()?;
    let conflict_rows: std::collections::HashSet<_> = check
        .findings
        .iter()
        .filter_map(NumberFinding::conflict_row)
        .collect();
    let mut described = describe_number_findings(conn, &rows, &check.findings, false)?;

    // 5. 行を、エラー・要採番・新規・上書きの候補に分ける
    for (index, checked) in checked.iter().enumerate() {
        let line_no = checked.row.line_no;
        let found = described.remove(&index).unwrap_or_default();
        let needs_number = found.needed.is_some();
        // CSV に載らない既存品と同じ元JAN の仲間に入る行
        let mut errors: Vec<String> = found
            .color
            .into_iter()
            .map(|(message, _)| message)
            .collect();
        // 要採番行と色追加の行エラーのどちらでもない空は、キーの書き漏れ
        if rows[index].key.is_empty() && errors.is_empty() && !needs_number {
            errors.push("商品コードが空です".to_string());
        }
        errors.extend_from_slice(&checked.errors[..checked.number_at]);
        for error in found.messages {
            // 衝突のある行は同時に起きた形式の誤りも準備に返す（TD-1338）。
            if conflict_rows.contains(&index) {
                conflicts.push((line_no, error.message.clone()));
            }
            errors.push(error.message);
        }
        errors.extend_from_slice(&checked.errors[checked.number_at..]);
        // 前の見直しで行エラーと分かった行は、確定に入らないままにする
        if errors.is_empty() {
            errors = known.get(&line_no).cloned().unwrap_or_default();
        }
        if !errors.is_empty() {
            error_rows.push(ImportErrorRow {
                line_no,
                raw_data: checked.row.fields.clone(),
                errors,
            });
            continue;
        }
        if needs_number {
            // 番号入りCSV の準備へ戻す行（重複チェックには渡さない）
            needs_number_lines.push(line_no);
            needed_groups.insert(line_no, found.needed.flatten());
            continue;
        }
        let import_row = checked
            .import_row
            .clone()
            .expect("行エラーの無い行は取込みの形を組み立て済み");
        // 重複チェック
        if let Some(existing) = &checked.existing {
            duplicate_rows.push(ImportDuplicateRow {
                line_no,
                existing_product_code: import_row.product_code.clone(),
                after_sales_number: existing
                    .instore_code
                    .as_ref()
                    .or(import_row.instore_code.as_ref())
                    .or(import_row.jan_code.as_ref())
                    .cloned(),
                after_plu_target: import_row.plu_target.unwrap_or(existing.plu_target),
                after_pos_stock_sync: import_row.pos_stock_sync.unwrap_or(existing.pos_stock_sync),
                import_row,
            });
        } else {
            valid_rows.push(import_row);
        }
    }

    Ok(ParsedPreview {
        preview: ImportPreview {
            valid_rows,
            error_rows,
            duplicate_rows,
            needs_number_lines,
            has_number_conflict: !conflict_rows.is_empty(),
        },
        needed_groups,
        conflicts,
    })
}

/// プレビュー済みの行をDBに一括登録する（TX）
///
/// 30-biz-product-service.md §4.9
/// create_product / update_product のBIZ関数はネストTXを発生させるため、
/// 直接 repo 関数を呼ぶ。price_history は記録しない。
pub fn commit_import(
    conn: &mut DbConnection,
    valid_rows: Vec<ImportRow>,
    overwrite_codes: Vec<String>,
    external_numbers: &str,
) -> Result<ProductImportResult, BizError> {
    let external = instore_csv::parse_external_numbers(external_numbers)?;
    // BIZ-01-D5: wire から来る行を信頼せず、TX を開く前に商品コードの上限を再検証する
    if valid_rows
        .iter()
        .any(|row| product_code_exceeds_max_len(&row.product_code))
    {
        return Err(BizError::ValidationFailed(
            PRODUCT_CODE_TOO_LONG_MESSAGE.to_string(),
        ));
    }
    // BIZ-01-D10: 商品コードと JANコードの形も TX の前に。最初に当たった行の最初の文。
    // F2 の割当は、行の店内コードか登録済みの割当と照合する
    for row in &valid_rows {
        if row.product_code.trim().is_empty() {
            return Err(BizError::ValidationFailed(format!(
                "{} 行目の商品コードが空です",
                row.line_no
            )));
        }
        let assigned = match row.instore_code.as_deref() {
            Some(code) => code == row.product_code,
            None => {
                product_repo::find_by_product_code(conn, &row.product_code)?.is_some_and(|found| {
                    found.product.instore_code.as_deref() == Some(row.product_code.as_str())
                })
            }
        };
        if let Some(message) =
            import_code_shape_errors(&row.product_code, row.jan_code.as_deref(), assigned)
                .into_iter()
                .next()
        {
            return Err(BizError::ValidationFailed(message));
        }
    }

    let overwrite_set: std::collections::HashSet<String> = overwrite_codes.into_iter().collect();
    let rows: Vec<NumberRow<'_>> = valid_rows
        .iter()
        .map(|row| NumberRow {
            line_no: row.line_no,
            key: &row.product_code,
            jan: row.jan_code.as_deref().unwrap_or_default(),
            instore: row.instore_code.as_deref().unwrap_or_default(),
            write: Some((row, overwrite_set.contains(&row.product_code))),
            held: false,
        })
        .collect();

    // 1. 書込みロックの下で行を書き、書いた後の状態で番号と同じ元JAN の群を見る（30 §4.9 手順 1・2）。
    // 当たれば最初の行を名指して確定全体を戻す（どの行も書かない）。上書きを選ばなかった行は受け取らないので、
    // その行の上書きで無くなる拒否は、相手の品を名指す
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    let check = check_import_numbers(&tx, &rows, &external)?;
    if check.findings.is_empty() {
        tx.commit()
            .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
    } else {
        tx.rollback()
            .map_err(|e| BizError::DatabaseError(DbError::from(e)))?;
        let mut described = describe_number_findings(conn, &rows, &check.findings, true)?;
        for (index, row) in rows.iter().enumerate() {
            let Some(found) = described.remove(&index) else {
                continue;
            };
            let (message, has_own_guidance) = match (found.messages.into_iter().next(), found.color)
            {
                (Some(error), _) => (error.message, error.has_own_guidance),
                (None, Some(color)) => color,
                (None, None) => (
                    "同じ元JANの商品に店内コードがまだ入っていません。番号入りCSVを準備してから取り込んでください"
                        .to_string(),
                    false,
                ),
            };
            // 個別の案内がないときだけCSVの再読込みを案内する
            let reload = if has_own_guidance {
                ""
            } else {
                "。ファイルを選び直してもう一度読み込んでください"
            };
            return Err(BizError::ValidationFailed(format!(
                "商品 {} の行（{} 行目）: {message}。取込みを止めました（どの行も取り込んでいません）{reload}",
                row.key, row.line_no
            )));
        }
        // 当たったことは必ずどれかの行の文になる
        return Err(BizError::ValidationFailed(
            "取込みを止めました（どの行も取り込んでいません）。ファイルを選び直してもう一度読み込んでください".to_string(),
        ));
    }
    let (created_count, updated_count) = (check.created, check.updated);

    // 4. TX外: 操作ログ記録
    let detail = serde_json::json!({
        "created_count": created_count,
        "updated_count": updated_count,
    })
    .to_string();
    let log = NewOperationLog {
        operation_type: "product_import".to_string(),
        summary: format!(
            "商品一括インポート: 新規{}件、更新{}件",
            created_count, updated_count
        ),
        detail_json: Some(detail),
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }

    Ok(ProductImportResult {
        created_count,
        updated_count,
        skipped_count: 0, // 未選択の行は受け取らず、上書きの競合時は全体を戻す。
    })
}
