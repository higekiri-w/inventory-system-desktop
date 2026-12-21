//! 取引先と問屋の管理（BIZ-01 §4.7）

use crate::biz::BizError;
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::{product_repo, DbConnection, DbError};

/// 取引先統合で付け替えた参照件数。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct SupplierMergeResult {
    pub products_updated: i64,
    pub receiving_records_updated: i64,
}

/// UI-15 一覧用の取引先と利用件数。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct SupplierWithUsage {
    pub id: i64,
    pub name: String,
    pub product_count: i64,
    pub receiving_record_count: i64,
}

/// 取引先選択候補を全件取得する（FUNC-4.7.1 / UI-01b-D7）
///
/// BIZ層では追加の業務ロジックなし。商品や検索結果から候補を派生せず、IO層の取引先 master data を返す。
pub fn list_suppliers(conn: &DbConnection) -> Result<Vec<product_repo::Supplier>, BizError> {
    product_repo::list_suppliers(conn).map_err(BizError::from)
}

/// 取引先名を正規化し、同名がなければ作成する。
pub fn create_supplier(
    conn: &DbConnection,
    name: String,
) -> Result<product_repo::Supplier, BizError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(BizError::ValidationFailed(
            "取引先名を入力してください".to_string(),
        ));
    }
    product_repo::find_or_create_supplier(conn, trimmed).map_err(BizError::from)
}

/// 取引先名を改名し、同一 transaction で監査ログを記録する。
pub fn rename_supplier(
    conn: &mut DbConnection,
    supplier_id: i64,
    name: String,
) -> Result<product_repo::Supplier, BizError> {
    let existing = product_repo::find_supplier_by_id(conn, supplier_id)?
        .ok_or_else(|| BizError::NotFound("取引先が見つかりません".to_string()))?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(BizError::ValidationFailed(
            "取引先名を入力してください".to_string(),
        ));
    }
    if trimmed == existing.name {
        return Ok(existing);
    }
    if product_repo::list_suppliers(conn)?
        .iter()
        .any(|supplier| supplier.id != supplier_id && supplier.name == trimmed)
    {
        return Err(BizError::ValidationFailed(
            "同じ名前の取引先があります。重複している場合は「統合」を使ってください。".to_string(),
        ));
    }

    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let tx = conn
        .transaction()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    let renamed = match product_repo::rename_supplier(&tx, supplier_id, trimmed, &now) {
        Ok(supplier) => supplier,
        Err(DbError::DuplicateKey(_)) => {
            return Err(BizError::ValidationFailed(
                "同じ名前の取引先があります。重複している場合は「統合」を使ってください。"
                    .to_string(),
            ))
        }
        Err(error) => return Err(BizError::from(error)),
    };
    let detail = serde_json::json!({
        "supplier_id": supplier_id,
        "old_name": existing.name,
        "new_name": renamed.name,
    });
    system_repo::insert_operation_log(
        &tx,
        &NewOperationLog {
            operation_type: "supplier_rename".to_string(),
            summary: format!("取引先名を変更しました: {}", supplier_id),
            detail_json: Some(detail.to_string()),
        },
    )?;
    tx.commit()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    Ok(renamed)
}

/// 問屋を全件返す（30 §4.7.7、D-178 / REQ-108）
pub fn list_wholesalers(conn: &DbConnection) -> Result<Vec<product_repo::Wholesaler>, BizError> {
    product_repo::list_wholesalers(conn).map_err(BizError::from)
}

/// 問屋の名前（trim・空・同名の別の行）と年内の境（`MM-DD` の暦の日。空は境なし）を検査して整える
fn normalize_wholesaler(
    conn: &DbConnection,
    own_id: Option<i64>,
    name: &str,
    year_end_cutoff: Option<&str>,
) -> Result<(String, Option<String>), BizError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(BizError::ValidationFailed(
            "問屋名を入力してください".to_string(),
        ));
    }
    if product_repo::find_wholesaler_by_name(conn, name)?
        .is_some_and(|other| Some(other.id) != own_id)
    {
        return Err(BizError::ValidationFailed(
            "同じ名前の問屋が既にあります".to_string(),
        ));
    }
    let cutoff = year_end_cutoff.map(str::trim).filter(|c| !c.is_empty());
    if let Some(cutoff) = cutoff {
        let bytes = cutoff.as_bytes();
        let shaped = bytes.len() == 5
            && bytes[2] == b'-'
            && [0, 1, 3, 4].iter().all(|i| bytes[*i].is_ascii_digit());
        // 閏年でない年で読むので 02-29 は通らない（年で有無が変わる日を境にしない）
        if !shaped
            || chrono::NaiveDate::parse_from_str(&format!("2001-{cutoff}"), "%Y-%m-%d").is_err()
        {
            return Err(BizError::ValidationFailed(
                "年内の境は 12-20 のように月と日を 2 桁ずつで入力してください（2 月 29 日は使えません）"
                    .to_string(),
            ));
        }
    }
    Ok((name.to_string(), cutoff.map(str::to_string)))
}

/// 問屋を作る（30 §4.7.7）
pub fn create_wholesaler(
    conn: &DbConnection,
    name: &str,
    year_end_cutoff: Option<&str>,
) -> Result<product_repo::Wholesaler, BizError> {
    let (name, cutoff) = normalize_wholesaler(conn, None, name, year_end_cutoff)?;
    product_repo::insert_wholesaler(conn, &name, cutoff.as_deref()).map_err(BizError::from)
}

/// 問屋の名前と年内の境を変える（同値は書かない。30 §4.7.7）
pub fn update_wholesaler(
    conn: &DbConnection,
    wholesaler_id: i64,
    name: &str,
    year_end_cutoff: Option<&str>,
) -> Result<product_repo::Wholesaler, BizError> {
    let existing = product_repo::find_wholesaler_by_id(conn, wholesaler_id)?
        .ok_or_else(|| BizError::NotFound(format!("問屋が見つかりません: {wholesaler_id}")))?;
    let (name, cutoff) = normalize_wholesaler(conn, Some(wholesaler_id), name, year_end_cutoff)?;
    let updated = product_repo::Wholesaler {
        id: wholesaler_id,
        name,
        year_end_cutoff: cutoff,
    };
    if updated != existing {
        product_repo::update_wholesaler(
            conn,
            wholesaler_id,
            &updated.name,
            updated.year_end_cutoff.as_deref(),
        )?;
    }
    Ok(updated)
}

/// 重複した取引先を残す側へ統合し、同一 transaction で監査ログを記録する。
pub fn merge_suppliers(
    conn: &mut DbConnection,
    source_id: i64,
    target_id: i64,
) -> Result<SupplierMergeResult, BizError> {
    if source_id == target_id {
        return Err(BizError::ValidationFailed(
            "同じ取引先同士は統合できません".to_string(),
        ));
    }
    let source = product_repo::find_supplier_by_id(conn, source_id)?
        .ok_or_else(|| BizError::NotFound("統合元の取引先が見つかりません".to_string()))?;
    let target = product_repo::find_supplier_by_id(conn, target_id)?
        .ok_or_else(|| BizError::NotFound("統合先の取引先が見つかりません".to_string()))?;

    let tx = conn
        .transaction()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    let (products_updated, receiving_records_updated) =
        product_repo::merge_suppliers(&tx, source_id, target_id)?;
    let detail = serde_json::json!({
        "source_id": source.id,
        "source_name": source.name,
        "target_id": target.id,
        "target_name": target.name,
        "products_updated": products_updated,
        "receiving_records_updated": receiving_records_updated,
    });
    system_repo::insert_operation_log(
        &tx,
        &NewOperationLog {
            operation_type: "supplier_merge".to_string(),
            summary: format!("取引先を統合しました: {} -> {}", source_id, target_id),
            detail_json: Some(detail.to_string()),
        },
    )?;
    tx.commit()
        .map_err(|error| BizError::DatabaseError(DbError::from(error)))?;
    Ok(SupplierMergeResult {
        products_updated,
        receiving_records_updated,
    })
}

/// 取引先全件を利用件数付きで name 昇順に返す。
pub fn list_suppliers_with_usage(conn: &DbConnection) -> Result<Vec<SupplierWithUsage>, BizError> {
    Ok(product_repo::list_suppliers_with_usage(conn)?
        .into_iter()
        .map(|row| SupplierWithUsage {
            id: row.supplier.id,
            name: row.supplier.name,
            product_count: row.product_count,
            receiving_record_count: row.receiving_record_count,
        })
        .collect())
}
