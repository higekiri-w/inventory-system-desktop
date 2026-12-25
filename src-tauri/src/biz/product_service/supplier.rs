//! 取引先と問屋の管理（BIZ-01 §4.7）

use crate::biz::BizError;
use crate::db::product_repo::PartnerKind;
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::{product_repo, DbConnection, DbError};

/// UI-15 一覧用の取引先と利用件数。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct SupplierWithUsage {
    pub id: i64,
    pub name: String,
    pub product_count: i64,
    pub receiving_record_count: i64,
    /// いつもの問屋。None は直接
    pub default_wholesaler_id: Option<i64>,
}

/// 取引先選択候補を全件取得する（30 §4.7.1）
///
/// BIZ層では追加の業務ロジックなし。商品や検索結果から候補を派生せず、IO層の取引先 master data を返す。
pub fn list_suppliers(conn: &DbConnection) -> Result<Vec<product_repo::Supplier>, BizError> {
    product_repo::list_suppliers(conn).map_err(BizError::from)
}

fn check_wholesaler(conn: &DbConnection, id: Option<i64>) -> Result<(), BizError> {
    if let Some(id) = id {
        product_repo::find_wholesaler_by_id(conn, id)?
            .ok_or_else(|| BizError::NotFound("問屋が見つかりません".to_string()))?;
    }
    Ok(())
}

/// 取引先名を正規化し、同名がなければ、いつもの問屋つきで作成する。同名があれば変えずに返す。
pub fn create_supplier(
    conn: &DbConnection,
    name: String,
    default_wholesaler_id: Option<i64>,
) -> Result<product_repo::Supplier, BizError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(BizError::ValidationFailed(
            "取引先名を入力してください".to_string(),
        ));
    }
    check_wholesaler(conn, default_wholesaler_id)?;
    product_repo::find_or_create_supplier(conn, trimmed, default_wholesaler_id)
        .map_err(BizError::from)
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
            "同じ名前の取引先があります。重複している場合は「まとめる」を使ってください。"
                .to_string(),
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
                "同じ名前の取引先があります。重複している場合は「まとめる」を使ってください。"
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

/// 同じメーカーか問屋の重複を、残す側へまとめる（30 §4.7.5）
pub fn merge_partners(
    conn: &mut DbConnection,
    kind: PartnerKind,
    source_id: i64,
    target_id: i64,
) -> Result<(), BizError> {
    if source_id == target_id {
        return Err(BizError::ValidationFailed(
            "同じ相手どうしはまとめられません".to_string(),
        ));
    }
    let tx = conn.transaction().map_err(DbError::from)?;
    let merged = product_repo::merge_partner(&tx, kind, source_id, target_id)?
        .ok_or_else(|| BizError::NotFound("まとめる相手が見つかりません".to_string()))?;
    system_repo::insert_operation_log(
        &tx,
        &NewOperationLog {
            operation_type: "partner_merge".to_string(),
            summary: format!(
                "{}を{}にまとめました",
                merged.source_name, merged.target_name
            ),
            detail_json: Some(serde_json::json!(merged).to_string()),
        },
    )?;
    tx.commit().map_err(DbError::from)?;
    Ok(())
}

/// 直前のまとめを取り消す（30 §4.7.5）
pub fn undo_partner_merge(conn: &mut DbConnection) -> Result<(), BizError> {
    let refuse = |message: &str| BizError::ValidationFailed(message.to_string());
    let tx = conn.transaction().map_err(DbError::from)?;
    let merged: product_repo::Merged = match system_repo::latest_partner_log(&tx)? {
        Some((kind, Some(detail))) if kind == "partner_merge" => serde_json::from_str(&detail)
            .map_err(|_| DbError::QueryFailed("まとめの記録を読めません".to_string()))?,
        _ => return Err(refuse("取り消せるまとめがありません")),
    };
    product_repo::unmerge_partner(&tx, &merged).map_err(|error| match error {
        DbError::DuplicateKey(_) => {
            refuse("まとめる前の名前が、もう使われています。先にその名前を直してください")
        }
        other => other.into(),
    })?;
    system_repo::insert_operation_log(
        &tx,
        &NewOperationLog {
            operation_type: "partner_merge_undo".to_string(),
            summary: format!("{}のまとめを取り消しました", merged.source_name),
            detail_json: None,
        },
    )?;
    tx.commit().map_err(DbError::from)?;
    Ok(())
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
            default_wholesaler_id: row.default_wholesaler_id,
        })
        .collect())
}

/// いつもの問屋を決める。None は直接（30 §4.7.6）
pub fn set_supplier_default_wholesaler(
    conn: &DbConnection,
    supplier_id: i64,
    wholesaler_id: Option<i64>,
) -> Result<(), BizError> {
    check_wholesaler(conn, wholesaler_id)?;
    if !product_repo::set_supplier_default_wholesaler(conn, supplier_id, wholesaler_id)? {
        return Err(BizError::NotFound("取引先が見つかりません".to_string()));
    }
    Ok(())
}
