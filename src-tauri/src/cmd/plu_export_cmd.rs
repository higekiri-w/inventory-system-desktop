//! CMD-08: PLU書出しコマンド群
//!
//! docs/function-design/41-cmd-pos.md §17.6 に基づく実装。

use crate::biz::instore_code::{self, InstoreBarcodes};
use crate::biz::plu_export_service::{
    self, ExportMode, PluExcludedReason, PluExportConfirmRequest, PluExportPrepareRequest,
    PluPreparedRow, PluRegisterSnapshotSummary, PluRemainingProduct,
};
use crate::biz::ProductStockUnit;
use crate::cmd::{AppState, CmdError};
use base64::{engine::general_purpose, Engine as _};
use tauri::State;

// ---------------------------------------------------------------------------
// レスポンス型
// ---------------------------------------------------------------------------

/// PLUファイル生成レスポンス（フロントエンド返却用）
///
/// PluFileOutput の bytes を base64 エンコードして返す。
/// フロントエンド側で base64デコード → native save dialog の保存先へ書き込む。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PluExportPrepareResponse {
    /// CP932バイト列のbase64エンコード
    pub bytes_base64: String,
    /// 推奨ファイル名（例: "PLU_20260408.txt"）
    pub suggested_filename: String,
    /// MIMEタイプ
    pub content_type: String,
    /// 文字エンコーディング名
    pub encoding: String,
    /// 書出し件数
    pub count: usize,
    /// PLUファイルに含めた商品コード一覧
    pub target_product_codes: Vec<String>,
    pub prepared_rows: Vec<PluPreparedRow>,
    /// PLUファイルに含めなかった商品一覧
    pub excluded: Vec<PluExcludedProductResponse>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PluExcludedProductResponse {
    pub product_code: String,
    pub jan_code: Option<String>,
    pub name: String,
    pub memory_no: Option<i64>,
    pub reason: String,
}

/// PLU保存済み確認レスポンス（フロントエンド返却用）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PluExportConfirmResponse {
    pub updated_count: usize,
    pub confirmed_at: String,
    /// 保存の後に出力の行が変わっていて、未反映のまま残した商品（33 §16.5）
    pub remaining_products: Vec<PluRemainingProduct>,
}

/// PLU dirty 商品レスポンス（フロントエンド返却用）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ProductResponse {
    pub product_code: String,
    pub jan_code: Option<String>,
    pub name: String,
    pub department_id: i64,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    /// 商品の単位。`stock_quantity` は在庫の数量（長さは cm）で、表示は単位で決める（SPEC-UNIT-D3 の表の 9）
    pub stock_unit: ProductStockUnit,
    pub stock_quantity: i64,
    pub plu_dirty: bool,
    pub plu_exported_at: Option<String>,
}

// ---------------------------------------------------------------------------
// コマンド
// ---------------------------------------------------------------------------

/// PLUファイルを生成して返す。DB状態は更新しない。
///
/// docs/function-design/41-cmd-pos.md §17.6 prepare_plu_export
#[tauri::command]
#[specta::specta]
pub fn prepare_plu_export(
    state: State<AppState>,
    mode: ExportMode,
) -> Result<PluExportPrepareResponse, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let req = PluExportPrepareRequest { mode };
    let result = plu_export_service::prepare_plu_export(&mut conn, req).map_err(CmdError::from)?;

    Ok(PluExportPrepareResponse {
        bytes_base64: general_purpose::STANDARD.encode(&result.plu_output.bytes),
        suggested_filename: result.plu_output.suggested_filename,
        content_type: result.plu_output.content_type.to_string(),
        encoding: result.plu_output.encoding.to_string(),
        count: result.count,
        target_product_codes: result.target_product_codes,
        prepared_rows: result.prepared_rows,
        excluded: result
            .excluded
            .into_iter()
            .map(|excluded| PluExcludedProductResponse {
                product_code: excluded.product_code,
                jan_code: excluded.jan_code,
                name: excluded.name,
                memory_no: excluded.memory_no,
                reason: excluded_reason_to_snake_case(&excluded.reason).to_string(),
            })
            .collect(),
    })
}

/// PLUファイル保存済み確認を受け、対象商品を未反映から外す
///
/// docs/function-design/41-cmd-pos.md §17.6 confirm_plu_export_saved
#[tauri::command]
#[specta::specta]
pub fn confirm_plu_export_saved(
    state: State<AppState>,
    product_codes: Vec<String>,
    prepared_rows: Vec<PluPreparedRow>,
) -> Result<PluExportConfirmResponse, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let req = PluExportConfirmRequest {
        product_codes,
        prepared_rows,
    };
    let result =
        plu_export_service::confirm_plu_export_saved(&mut conn, req).map_err(CmdError::from)?;

    Ok(PluExportConfirmResponse {
        updated_count: result.updated_count,
        confirmed_at: result.confirmed_at,
        remaining_products: result.remaining_products,
    })
}

#[tauri::command]
#[specta::specta]
pub fn get_plu_slot_summary(
    state: State<AppState>,
) -> Result<PluRegisterSnapshotSummary, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    plu_export_service::get_plu_slot_summary(&conn).map_err(CmdError::from)
}

/// PLU書出しが必要な商品一覧を返す
///
/// docs/function-design/41-cmd-pos.md §17.6 list_plu_dirty
#[tauri::command]
#[specta::specta]
pub fn list_plu_dirty(state: State<AppState>) -> Result<Vec<ProductResponse>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let products = plu_export_service::list_plu_dirty(&conn).map_err(CmdError::from)?;

    // Product → ProductResponse 変換
    let responses = products
        .into_iter()
        .map(|p| ProductResponse {
            product_code: p.product_code,
            jan_code: p.jan_code,
            name: p.name,
            department_id: p.department_id,
            selling_price: p.selling_price,
            cost_price_centi: p.cost_price_centi,
            stock_unit: p.stock_unit,
            stock_quantity: p.stock_quantity,
            plu_dirty: p.plu_dirty,
            plu_exported_at: p.plu_exported_at,
        })
        .collect();

    Ok(responses)
}

/// 選んだ品の店内コードを照合し、表とラベルに刷る品と除く品を返す。読むだけで、番号を振らない
///
/// docs/function-design/41-cmd-pos.md §17.6 get_instore_barcodes
#[tauri::command]
#[specta::specta]
pub fn get_instore_barcodes(
    state: State<AppState>,
    product_codes: Vec<String>,
) -> Result<InstoreBarcodes, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    instore_code::get_instore_barcodes(&conn, &product_codes).map_err(CmdError::from)
}

fn excluded_reason_to_snake_case(reason: &PluExcludedReason) -> &'static str {
    match reason {
        PluExcludedReason::MissingJan => "missing_jan",
        PluExcludedReason::InvalidJanFormat => "invalid_jan_format",
        PluExcludedReason::InvalidCheckDigit => "invalid_check_digit",
        PluExcludedReason::GroupPriceMismatch => "group_price_mismatch",
        PluExcludedReason::NoFreeSlot => "no_free_slot",
    }
}

#[cfg(test)]
mod tests {
    use crate::biz::instore_code::{
        AssignmentRefusal, AssignmentRefusalReason, InstoreBarcodeExcluded,
        InstoreBarcodeExcludedReason, InstoreBarcodeVerified, InstoreBarcodes,
    };

    #[test]
    fn test_wire_roundtrip_req101_instore_barcodes_keys_stay_strings_and_empty_fields_are_null() {
        // REQ-101 / 41 §17.6（Test Plan wire_roundtrip）: 要求のキーは文字列の配列で、先頭の 0 を落とさない。
        // 数の要素は受けない。応答の空の欄は JSON の null で出る
        let keys: Vec<String> = serde_json::from_value(serde_json::json!(["0012", "A-1"])).unwrap();
        assert_eq!(keys, ["0012", "A-1"]);
        assert!(serde_json::from_value::<Vec<String>>(serde_json::json!(["A-1", 12])).is_err());

        let response = InstoreBarcodes {
            verified: vec![InstoreBarcodeVerified {
                product_code: "0012".to_string(),
                name: "合成".to_string(),
                original_jan: None,
                instore_code: "2401000010019".to_string(),
            }],
            excluded: vec![
                InstoreBarcodeExcluded {
                    product_code: "K-1".to_string(),
                    name: None,
                    original_jan: None,
                    instore_code: None,
                    reason: InstoreBarcodeExcludedReason::ProductMissing,
                    assignment: None,
                },
                InstoreBarcodeExcluded {
                    product_code: "K-2".to_string(),
                    name: Some("合成".to_string()),
                    original_jan: Some("01234565".to_string()),
                    instore_code: Some("2401000020018".to_string()),
                    reason: InstoreBarcodeExcludedReason::AssignmentMismatch,
                    assignment: Some(AssignmentRefusal {
                        reason: AssignmentRefusalReason::ReservationMissing,
                        product_code: "K-2".to_string(),
                        instore_code: "2401000020018".to_string(),
                    }),
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            serde_json::json!({
                "verified": [{ "product_code": "0012", "name": "合成", "original_jan": null,
                               "instore_code": "2401000010019" }],
                "excluded": [
                    { "product_code": "K-1", "name": null, "original_jan": null, "instore_code": null,
                      "reason": "product_missing", "assignment": null },
                    { "product_code": "K-2", "name": "合成", "original_jan": "01234565",
                      "instore_code": "2401000020018", "reason": "assignment_mismatch",
                      "assignment": { "reason": "reservation_missing", "product_code": "K-2",
                                      "instore_code": "2401000020018" } },
                ],
            })
        );
    }
}
