//! commit_csv_import — Stage 4（Commit）
//!
//! 32「計数の置き場と在庫の求め直しの契約」の確定: TX の中で順 1〜5 と番号の候補を取り直し、行を分け直して回答を当て、
//! 精算の鍵つきで取込み・売上（`stock_linked`）・在庫が動く行の movement（`phase = 1`）を書き、
//! 計数を持つ全ての商品とその取込みの商品を求め直す。

use crate::biz::csv_import_service::parse::{
    check_settlement_identity, check_settlement_rules, settlement_gaps,
};
use crate::biz::csv_import_service::rows::{lookup, write_row, Written};
use crate::biz::csv_import_service::{
    classify_rows, offset_window, CachedPreview, CommitRequest, ImportResult, RowAnswer, RowClass,
};
use crate::biz::stock_ledger::recompute_for_settlement_change;
use crate::biz::stocktake_service::recheck_targets;
use crate::biz::BizError;
use crate::db::inventory_repo;
use crate::db::sales_repo::{self, NewCsvImport, NewCsvImportError};
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::{DbConnection, DbError};

/// プレビュー済みデータをDBに書き込む（CMD層から受け取ったキャッシュデータを使いTX内で一括実行する）
///
/// docs/function-design/32-biz-csv-import-service.md §15.4 と「計数の置き場と在庫の求め直しの契約」の確定
pub fn commit_csv_import(
    conn: &mut DbConnection,
    req: CommitRequest,
) -> Result<ImportResult, BizError> {
    let result = execute_commit(conn, &req);

    // TX失敗時: csv_import_failed ログを記録（設計書§15.4）
    if let Err(ref e) = result {
        let fail_log = NewOperationLog {
            operation_type: "csv_import_failed".to_string(),
            summary: format!("CSV取込みに失敗しました: {}", e),
            detail_json: None,
        };
        if let Err(log_err) = system_repo::insert_operation_log(conn, &fail_log) {
            tracing::warn!(error = %log_err, "操作ログ記録に失敗");
        }
    }

    result
}

fn registration_changed() -> BizError {
    BizError::PreviewChanged {
        cause: "商品の登録が読み込みの後に変わりました。",
        fix: "ファイルを選び直してください",
    }
}

/// 確定の TX の確かめ直し（32 §15.4 手順 3）。全部の行の番号を引き直し、preview の時と違えば書く前に拒む
/// （候補の増減・入れ替わり・割当の変化。候補が 0 件だった行と 0 個 0 円の行を含む）。同じなら、行を分ける関数で
/// 分け直し、回答を当てる。相殺の疑いは確定の時点の有効な取込みで求め直す（疑いの有無だけの違いは拒まない）
fn recheck_rows(
    tx: &DbConnection,
    cached: &CachedPreview,
    answers: &[RowAnswer],
) -> Result<Vec<RowClass>, BizError> {
    for row in &cached.matched_rows {
        if lookup(tx, &row.normalized_jan)? != row.candidates {
            return Err(registration_changed());
        }
    }
    let settlement = &cached.settlement;
    let window = offset_window(
        tx,
        settlement.settlement_no,
        &settlement.settlement_date,
        &[],
    )?;
    classify_rows(tx, &cached.matched_rows, &window, Some(answers))
}

/// TX処理本体
fn execute_commit(conn: &mut DbConnection, req: &CommitRequest) -> Result<ImportResult, BizError> {
    let cached = &req.cached_data;
    let file_info = &cached.preview_data.file_info;
    let settlement = &cached.settlement;

    let tx = conn.transaction().map_err(DbError::from)?;

    // 1. 順 1〜5 を cache の精算の識別メタで取り直す（file を読み直さない）
    check_settlement_identity(settlement)?;
    check_settlement_rules(&tx, settlement, &file_info.file_hash, true)?;

    // 2. 番号を引き直して比べ、行を分け直して回答を当てる
    let classes = recheck_rows(&tx, cached, &req.answers)?;

    // 3. csv_imports（精算の鍵つき）
    let import_id = sales_repo::insert_csv_import(
        &tx,
        &NewCsvImport {
            filename: file_info.filename.clone(),
            settlement_date: settlement.settlement_date.clone(),
            settled_at: settlement.settled_at.clone(),
            file_hash: file_info.file_hash.clone(),
            total_items: 0,
            total_amount: 0,
            skipped_count: 0,
            status: "completed".to_string(),
            machine_no: settlement.machine_no.clone(),
            settlement_no: settlement.settlement_no,
        },
    )?;

    // 4. 行を 1 つずつ書く（付いた行は売上と在庫が動く行の movement、行エラーはまとめて手順 5 で）
    let mut written = Written::default();
    for (row, class) in cached.matched_rows.iter().zip(&classes) {
        write_row(&tx, import_id, settlement, row, class, &mut written)?;
    }

    // 5. 行エラーの記録（分けた行のエラーと、解析の行エラー）
    let mut error_rows = written.errors;
    error_rows.extend(cached.error_rows.iter().cloned());
    if !error_rows.is_empty() {
        let errors: Vec<NewCsvImportError> = error_rows
            .iter()
            .map(|e| NewCsvImportError {
                csv_import_id: import_id,
                source_line_no: e.line_no as i64,
                normalized_jan: e.normalized_jan.clone(),
                raw_name: e.name.clone(),
                raw_quantity: e.raw_quantity.clone(),
                raw_amount: e.raw_amount.clone(),
                error_type: e.error_type.as_str().to_string(),
                error_message: e.error_message.clone(),
            })
            .collect();
        sales_repo::insert_csv_import_errors(&tx, &errors)?;
    }

    // 6. 集計値の確定
    let total_items = written.sales;
    let total_amount = written.amount;
    let skipped_count = error_rows.len() as i64;
    let status = if error_rows.is_empty() {
        sales_repo::CsvImportStatus::Completed
    } else {
        sales_repo::CsvImportStatus::CompletedPartial
    };
    sales_repo::update_csv_import_totals(
        &tx,
        import_id,
        total_items,
        total_amount,
        skipped_count,
        status.as_str(),
    )?;

    // 7. 精算の一覧が変わるので、計数を持つ全ての商品とこの取込みの商品を求め直す（ADR D2）
    let recomputed = recompute_for_settlement_change(&tx, import_id)?;
    for (code, derived) in &recomputed {
        for movement_id in written.movements.get(code).into_iter().flatten() {
            inventory_repo::update_movement_stock_after(&tx, *movement_id, derived.stock)?;
        }
    }
    let codes: Vec<String> = recomputed.into_iter().map(|(code, _)| code).collect();
    let targets = recheck_targets(&tx, &codes)?;
    let gaps = settlement_gaps(&tx, settlement.settlement_no)?;

    tx.commit().map_err(DbError::from)?;

    // 8. TX外: 操作ログ記録（best-effort）
    let detail = serde_json::json!({
        "import_id": import_id,
        "filename": file_info.filename,
        "settlement_date": settlement.settlement_date,
        "total_items": total_items,
        "total_amount": total_amount,
        "skipped_count": skipped_count,
        "status": status.as_str(),
    })
    .to_string();
    let log = NewOperationLog {
        operation_type: "csv_import".to_string(),
        summary: format!(
            "CSV取込み完了: {}（{}件, ¥{}）",
            file_info.filename, total_items, total_amount
        ),
        detail_json: Some(detail),
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }

    Ok(ImportResult {
        csv_import_id: import_id,
        status,
        total_items,
        total_amount,
        skipped_count,
        settlement_gaps: gaps,
        settlement_date_after_today: settlement.settlement_date.as_str() > req.today.as_str(),
        recheck_targets: targets,
    })
}
