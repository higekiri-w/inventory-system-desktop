//! CMD-01: 商品コマンド群
//!
//! docs/function-design/40-cmd-product.md §5.4 + 42-cmd-sales-stocktake.md §22.6 に基づく実装。

use crate::biz::instore_csv;
use crate::biz::product_service::batch;
use crate::biz::product_service::{self, ImportRow, PartnerKind};
use crate::biz::{
    Department, PaginatedResult, ProductSearchQuery, ProductWithRelations, Supplier, Wholesaler,
};
use crate::cmd::{AppState, CmdError};
use crate::constants;
use tauri::State;

#[tauri::command(async)]
#[specta::specta]
pub fn lookup_product_number(
    state: State<AppState>,
    number: String,
) -> Result<Vec<ProductWithRelations>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    batch::lookup_product_number(&conn, &number).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn create_product_batch(
    state: State<AppState>,
    req: batch::ProductBatchRequest,
) -> Result<batch::ProductBatchResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    batch::create_product_batch(&mut conn, req).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn get_unconfirmed_product_batch(
    state: State<AppState>,
) -> Result<Option<batch::UnconfirmedProductBatch>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    batch::get_unconfirmed_product_batch(&conn).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn acknowledge_product_batch(
    state: State<AppState>,
    idempotency_key: String,
) -> Result<(), CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    batch::acknowledge_product_batch(&conn, &idempotency_key).map_err(CmdError::from_batch)
}

#[test]
fn test_batch_req201_draft_commands_are_async() {
    crate::cmd::assert_commands_run_off_main_thread(
        include_str!("product_cmd.rs"),
        &[
            "lookup_product_number",
            "create_product_batch",
            "get_unconfirmed_product_batch",
            "acknowledge_product_batch",
            "preview_product_csv",
            "search_products",
        ],
    );
}

// ---------------------------------------------------------------------------
// 商品CRUD（§5.4）
// ---------------------------------------------------------------------------

/// 商品を新規登録する
#[tauri::command]
#[specta::specta]
pub fn create_product(
    state: State<AppState>,
    req: product_service::ProductCreateRequest,
) -> Result<product_service::ProductCreateResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::create_product(&mut conn, req).map_err(CmdError::from)
}

/// 商品情報を更新する
#[tauri::command]
#[specta::specta]
pub fn update_product(
    state: State<AppState>,
    product_code: String,
    req: product_service::ProductUpdateRequest,
) -> Result<product_service::ProductUpdateResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::update_product(&mut conn, &product_code, &req).map_err(CmdError::from)
}

/// 商品価格を改定する。
#[tauri::command]
#[specta::specta]
pub fn revise_product_price(
    state: State<AppState>,
    input: product_service::PriceRevisionInput,
) -> Result<product_service::PriceRevisionResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::revise_product_price(&mut conn, input).map_err(CmdError::from)
}

/// 廃番状態を切り替える
///
/// 戻り値は is_discontinued の新しい値。
#[tauri::command]
#[specta::specta]
pub fn toggle_discontinue(state: State<AppState>, product_code: String) -> Result<bool, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::toggle_discontinue(&mut conn, &product_code).map_err(CmdError::from)
}

/// 商品を検索する（ページング対応）
#[tauri::command(async)]
#[specta::specta]
pub fn search_products(
    state: State<AppState>,
    query: ProductSearchQuery,
) -> Result<PaginatedResult<ProductWithRelations>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::search_products(&conn, query).map_err(CmdError::from)
}

/// 部門選択候補を全件取得する
#[tauri::command]
#[specta::specta]
pub fn list_departments(state: State<AppState>) -> Result<Vec<Department>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::list_departments(&conn).map_err(CmdError::from)
}

/// 取引先選択候補を全件取得する
#[tauri::command]
#[specta::specta]
pub fn list_suppliers(state: State<AppState>) -> Result<Vec<Supplier>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::list_suppliers(&conn).map_err(CmdError::from)
}

/// 取引先を作成する（同名は既存行を返す）。
#[tauri::command]
#[specta::specta]
pub fn create_supplier(
    state: State<AppState>,
    name: String,
    default_wholesaler_id: Option<i64>,
) -> Result<Supplier, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::create_supplier(&conn, name, default_wholesaler_id).map_err(CmdError::from)
}

/// 取引先名を変更する。
#[tauri::command]
#[specta::specta]
pub fn rename_supplier(
    state: State<AppState>,
    supplier_id: i64,
    name: String,
) -> Result<Supplier, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::rename_supplier(&mut conn, supplier_id, name).map_err(CmdError::from)
}

/// メーカーか問屋の重複を残す側へまとめる。
#[tauri::command]
#[specta::specta]
pub fn merge_partners(
    state: State<AppState>,
    kind: PartnerKind,
    source_id: i64,
    target_id: i64,
) -> Result<(), CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::merge_partners(&mut conn, kind, source_id, target_id).map_err(CmdError::from)
}

/// 直前のまとめを取り消す。
#[tauri::command]
#[specta::specta]
pub fn undo_partner_merge(state: State<AppState>) -> Result<(), CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::undo_partner_merge(&mut conn).map_err(CmdError::from)
}

/// メーカーのいつもの問屋を決める。null は直接。
#[tauri::command]
#[specta::specta]
pub fn set_supplier_default_wholesaler(
    state: State<AppState>,
    supplier_id: i64,
    wholesaler_id: Option<i64>,
) -> Result<(), CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::set_supplier_default_wholesaler(&conn, supplier_id, wholesaler_id)
        .map_err(CmdError::from)
}

/// 取引先全件を関連商品数・入庫記録数付きで返す。
#[tauri::command]
#[specta::specta]
pub fn list_suppliers_with_usage(
    state: State<AppState>,
) -> Result<Vec<product_service::SupplierWithUsage>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::list_suppliers_with_usage(&conn).map_err(CmdError::from)
}

/// 問屋を全件返す（40。D-178 / REQ-108）
#[tauri::command]
#[specta::specta]
pub fn list_wholesalers(state: State<AppState>) -> Result<Vec<Wholesaler>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::list_wholesalers(&conn).map_err(CmdError::from)
}

/// 問屋を作る（年内の境は `MM-DD`。null と空は境なし）
#[tauri::command]
#[specta::specta]
pub fn create_wholesaler(
    state: State<AppState>,
    name: String,
    year_end_cutoff: Option<String>,
) -> Result<Wholesaler, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::create_wholesaler(&conn, &name, year_end_cutoff.as_deref())
        .map_err(CmdError::from)
}

/// 問屋の名前と年内の境を変える
#[tauri::command]
#[specta::specta]
pub fn update_wholesaler(
    state: State<AppState>,
    wholesaler_id: i64,
    name: String,
    year_end_cutoff: Option<String>,
) -> Result<Wholesaler, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::update_wholesaler(&conn, wholesaler_id, &name, year_end_cutoff.as_deref())
        .map_err(CmdError::from)
}

/// 商品の価格履歴を取得する。
#[tauri::command]
#[specta::specta]
pub fn list_price_history(
    state: State<AppState>,
    product_code: String,
    limit: u32,
) -> Result<Vec<product_service::PriceHistoryEntry>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::list_price_history(&conn, product_code, limit).map_err(CmdError::from)
}

/// 商品詳細を取得する
///
/// BIZ層（product_service）経由で呼び出す。
#[tauri::command]
#[specta::specta]
pub fn get_product(
    state: State<AppState>,
    product_code: String,
) -> Result<ProductWithRelations, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::get_product(&conn, &product_code).map_err(CmdError::from)
}

// ---------------------------------------------------------------------------
// 一括インポート（§22.6）
// ---------------------------------------------------------------------------

/// 商品マスタCSVのプレビューを返す（読み取り専用）
///
/// ファイル内容を解析し、有効行・エラー行・重複行に分類して返す。
/// DB書込みは行わない。
#[tauri::command]
#[specta::specta]
pub fn preview_import(
    state: State<AppState>,
    file_bytes: Vec<u8>,
) -> Result<product_service::ImportPreview, CmdError> {
    if file_bytes.len() > constants::CSV_IMPORT_FILE_SIZE_LIMIT {
        return Err(CmdError::import_file_too_large());
    }
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::preview_import(&conn, &file_bytes).map_err(CmdError::from)
}

/// 商品 CSV の各行を、店の商品と並べて返す（読み取り専用。30 §4.8.1）
#[tauri::command(async)]
#[specta::specta]
pub fn preview_product_csv(
    state: State<AppState>,
    file_bytes: Vec<u8>,
) -> Result<product_service::csv_rows::ProductCsvPreview, CmdError> {
    if file_bytes.len() > constants::CSV_IMPORT_FILE_SIZE_LIMIT {
        return Err(CmdError::import_file_too_large());
    }
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::csv_rows::preview_product_csv(&conn, &file_bytes).map_err(CmdError::from)
}

/// アプリのデータの保存先（番号入りCSV の置き場の親）
fn app_data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, CmdError> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .map_err(|error| CmdError::internal("アプリデータの保存先を取得できません", error))
}

/// 番号入りCSV を準備する（要採番行に店内コードを入れた写しを保存し、読み戻して照合する）
///
/// 40-cmd-product.md §5.4 / 30 §4.8。`external_numbers` は元表の対象外の行の外部番号（1 行 1 番号。照合だけに使う）。
/// 成功時はファイル名・照合した行数・写しの SHA-256（copy_sha256）を返す
#[tauri::command]
#[specta::specta]
pub fn prepare_instore_code_csv(
    state: State<AppState>,
    app: tauri::AppHandle,
    file_bytes: Vec<u8>,
    external_numbers: String,
) -> Result<instore_csv::PreparedInstoreCsv, CmdError> {
    let app_data_dir = app_data_dir(&app)?;
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    instore_csv::prepare_instore_code_csv(&mut conn, &app_data_dir, &file_bytes, &external_numbers)
        .map_err(CmdError::from)
}

/// 準備に成功した番号入りCSV の一覧（新しい順）
///
/// 40-cmd-product.md §5.4
#[tauri::command]
#[specta::specta]
pub fn list_prepared_instore_csvs(
    app: tauri::AppHandle,
) -> Result<Vec<instore_csv::PreparedInstoreCsvEntry>, CmdError> {
    instore_csv::list_prepared_instore_csvs(&app_data_dir(&app)?).map_err(CmdError::from)
}

/// 準備直後または一覧で選んだ番号入りCSV を読み直して preview する（DB書込みなし）
///
/// 40-cmd-product.md §5.4
#[tauri::command]
#[specta::specta]
pub fn preview_prepared_instore_csv(
    state: State<AppState>,
    app: tauri::AppHandle,
    file_name: String,
    expected_sha256: Option<String>,
) -> Result<product_service::ImportPreview, CmdError> {
    let file_bytes = instore_csv::read_prepared_instore_csv(
        &app_data_dir(&app)?,
        &file_name,
        expected_sha256.as_deref(),
    )
    .map_err(CmdError::from)?;
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::preview_import(&conn, &file_bytes).map_err(CmdError::from)
}

/// 一覧で選んだ番号入りCSV と同じバイト列を、利用者が選んだ保存先へ写す（「USB などへ書き出す」）
///
/// 40-cmd-product.md §5.4
#[tauri::command]
#[specta::specta]
pub fn export_prepared_instore_csv(
    app: tauri::AppHandle,
    file_name: String,
    destination_path: String,
) -> Result<(), CmdError> {
    instore_csv::export_prepared_instore_csv(
        &app_data_dir(&app)?,
        &file_name,
        std::path::Path::new(&destination_path),
    )
    .map_err(CmdError::from)
}

/// プレビュー済みの一括インポートを確定する
///
/// valid_rows の INSERT/UPDATE と、overwrite_codes の上書き処理をトランザクション内で実行。
#[tauri::command]
#[specta::specta]
pub fn commit_import(
    state: State<AppState>,
    valid_rows: Vec<ImportRow>,
    overwrite_codes: Vec<String>,
    external_numbers: String,
) -> Result<product_service::ProductImportResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    product_service::commit_import(&mut conn, valid_rows, overwrite_codes, &external_numbers)
        .map_err(CmdError::from)
}

// ---------------------------------------------------------------------------
// テスト
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::CmdErrorKind;
    use crate::db::test_support::setup_test_db;
    use std::sync::Mutex;
    use tauri::Manager;

    #[test]
    fn test_wire_revisit_req101_req104_numbers_keep_leading_zero_and_null_and_reject_numeric_input()
    {
        // REQ-101・REQ-104 / 40 §5.4、43 §43.9（Test Plan wire_revisit）: 番号は wire でも文字列。先頭の 0 と null は
        // そのまま往復し、数値で来た番号は受けない（JS の数値にすると先頭の 0 が落ち、13 桁の比較が壊れる）
        let create = |jan_code: serde_json::Value, reregister: serde_json::Value| {
            serde_json::from_value::<product_service::ProductCreateRequest>(serde_json::json!({
                "jan_code": jan_code, "name": "合成", "department_id": 1, "selling_price": 500,
                "cost_price_centi": 300, "tax_rate": "10", "stock_unit": "pcs", "initial_stock": 0,
                "maker_code": null, "supplier_id": null,
                "idempotency_key": "k", "confirmed_candidate_keys": null, "reregister": reregister,
            }))
        };
        let null = serde_json::Value::Null;
        let target =
            serde_json::json!({ "product_code": "2402000010016", "instore_code": "2402000010016" });
        let kept = create("01234565".into(), target).unwrap();
        assert_eq!(kept.jan_code.as_deref(), Some("01234565"));
        assert_eq!(kept.reregister.unwrap().instore_code, "2402000010016");
        assert_eq!(create(null.clone(), null.clone()).unwrap().jan_code, None);
        assert!(create(1234565.into(), null.clone()).is_err());
        let numeric =
            serde_json::json!({ "product_code": "K-1", "instore_code": 2402000010016_i64 });
        assert!(create(null.clone(), numeric).is_err());

        // 取込みの行: preview が返した値を、確定がそのまま受ける
        let row = serde_json::json!({
            "line_no": 2, "product_code": "01234565", "name": "合成", "department_id": 1,
            "selling_price": 500, "cost_price_centi": 300, "tax_rate": "10", "stock_unit": null,
            "initial_stock": null, "jan_code": null, "maker_code": null, "supplier_id": null,
            "instore_code": "2402000010016", "warnings": [],
        });
        let parsed: product_service::ImportRow = serde_json::from_value(row.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), row);
        let mut numeric_row = row.clone();
        numeric_row["instore_code"] = 2402000010016_i64.into();
        assert!(serde_json::from_value::<product_service::ImportRow>(numeric_row).is_err());

        // 復元の欠落品: 画面が保存し直す JSON（43 §43.9）と同じ形で、元JAN の先頭の 0 と null、
        // 入れ子の復元の前の値の 1 組（43 §43.9 の `RestorePreviousProduct`）を保つ
        let missing = serde_json::json!([
            { "product_code": "K-1", "instore_code": "2402000010016", "has_reservation": true,
              "previous": {
                  "name": "合成", "jan_code": "01234565", "department_name": "ヘア雑貨",
                  "supplier_name": null, "selling_price": 500, "cost_price_centi": 8333,
                  "tax_rate": "8", "stock_unit": "m", "stock_quantity": -130,
                  "stock_range": { "low": -200, "high": 0 }, "maker_code": null,
                  "is_discontinued": true,
              } },
            { "product_code": "2402000020015", "instore_code": "2402000020015", "has_reservation": false,
              "previous": null },
        ]);
        let parsed: Vec<crate::mnt::backup::RestoreMissingProduct> =
            serde_json::from_value(missing.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), missing);

        // 復元で元JAN を空にした品（71 §71.7、TD-1278）: 画面が読む JSON と同じ形で、番号は文字列、品名の null を保つ
        let cleared = serde_json::json!([
            { "product_code": "A-1", "name": "合成A", "number": "2402000010016",
              "holder_product_code": "K-1", "holder_name": "合成B" },
            { "product_code": "A-2", "name": "合成C", "number": "2402000020015",
              "holder_product_code": "2402000020015", "holder_name": null },
        ]);
        let parsed: Vec<crate::mnt::backup::RestoreJanClearedProduct> =
            serde_json::from_value(cleared.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), cleared);
    }

    #[test]
    fn test_preview_import_req104_empty_file_validation() {
        // REQ-104 / BIZ-01-VAL-D1: 実CMDを空bytesで呼び、wire tripleを独立転記で固定する。
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(AppState {
                db: Mutex::new(conn),
            })
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let err = preview_import(app.state::<AppState>(), vec![]).unwrap_err();

        assert_eq!(err.kind, CmdErrorKind::Validation);
        assert_eq!(err.message, "ファイルが空です");
        assert_eq!(err.field, None);
    }

    #[test]
    fn test_import_products_req104_rejects_oversize_file() {
        // REQ-104 / UI-01c-D15: 上限ちょうどは CMD guard を通過し、+1 は CMD で早期拒否する。
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(AppState {
                db: Mutex::new(conn),
            })
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let mut boundary = vec![0xEF, 0xBB, 0xBF];
        boundary.extend_from_slice(
            "商品コード,商品名,部門ID,売価,原価,税率\nPI-001,商品,1,500,300,10\n".as_bytes(),
        );
        boundary.resize(crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT, b'\n');
        let boundary_result = preview_import(app.state::<AppState>(), boundary);
        assert!(
            boundary_result.is_ok(),
            "上限ちょうどの有効CSVは受理されるべき: {boundary_result:?}"
        );

        let err = preview_import(
            app.state::<AppState>(),
            vec![0; crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1],
        )
        .unwrap_err();
        assert_eq!(err.kind, CmdErrorKind::Validation);
        assert_eq!(err.message, "ファイルサイズが上限(20MB)を超えています");
        assert_eq!(err.field, None);
    }

    #[test]
    fn test_preview_product_csv_req104_rejects_empty_and_oversize_file() {
        // REQ-104 / BIZ-01-D15: 空・大きすぎる・同じ名の列のある file は、file ごと断る
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(AppState {
                db: Mutex::new(conn),
            })
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let read = |bytes: Vec<u8>| preview_product_csv(app.state::<AppState>(), bytes);
        let header = "商品コード,商品名,部門ID,売価,原価,税率";

        assert_eq!(read(vec![]).unwrap_err().message, "ファイルが空です");

        let mut boundary = format!("\u{feff}{header}\n,商品,1,500,300,10\n").into_bytes();
        boundary.resize(constants::CSV_IMPORT_FILE_SIZE_LIMIT, b'\n');
        assert_eq!(read(boundary.clone()).unwrap().rows.len(), 1);
        boundary.push(b'\n');
        let err = read(boundary).unwrap_err();
        assert_eq!(err.kind, CmdErrorKind::Validation);
        assert_eq!(err.message, "ファイルサイズが上限(20MB)を超えています");

        let twice = format!("\u{feff}{header},売価\n,商品,1,500,300,10,520\n").into_bytes();
        let err = read(twice).unwrap_err();
        assert!(
            err.message.contains("「売価」が 4 列目と 7 列目"),
            "{}",
            err.message
        );
    }
}
