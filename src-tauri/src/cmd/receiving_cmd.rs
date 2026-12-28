//! CMD-02: 入庫コマンド群
//!
//! 44-cmd-inventory.md §23.1〜§23.2 に基づく実装。

use crate::biz::inventory_service::drafts;
use crate::biz::{
    inventory_service, ListQuery, PaginatedResult, ReceivingRecordDetail,
    ReceivingRecordWithSupplier,
};
use crate::cmd::{AppState, CmdError};
use tauri::State;

#[tauri::command(async)]
#[specta::specta]
pub fn list_receiving_drafts(
    state: State<AppState>,
    view: String,
    page: u32,
) -> Result<Vec<drafts::DraftSummary>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    drafts::list_receiving_drafts(&conn, &view, page).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn get_receiving_draft(
    state: State<AppState>,
    id: String,
) -> Result<drafts::ReceivingDraft, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    drafts::get_receiving_draft(&conn, &id).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn save_receiving_draft(
    state: State<AppState>,
    req: drafts::DraftSave,
) -> Result<i64, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    drafts::save_receiving_draft(&mut conn, req).map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn set_receiving_draft_deleted(
    state: State<AppState>,
    id: String,
    revision: i64,
    deleted: bool,
) -> Result<i64, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    drafts::set_receiving_draft_deleted(&mut conn, &id, revision, deleted)
        .map_err(CmdError::from_batch)
}

#[tauri::command(async)]
#[specta::specta]
pub fn commit_receiving_draft(
    state: State<AppState>,
    req: drafts::DraftCommit,
) -> Result<drafts::CommittedReceipt, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|e| CmdError::internal("DB接続エラー", e))?;
    drafts::commit_receiving_draft(&mut conn, req).map_err(CmdError::from_batch)
}

#[test]
fn test_batch_req201_draft_commands_are_async() {
    crate::cmd::assert_commands_run_off_main_thread(
        include_str!("receiving_cmd.rs"),
        &[
            "list_receiving_drafts",
            "get_receiving_draft",
            "save_receiving_draft",
            "set_receiving_draft_deleted",
            "commit_receiving_draft",
            "read_receiving_questions",
            "list_receivings",
            "get_receiving_record",
        ],
    );
}

/// 仕入れを在庫に入れる前に聞くことを返す（読取りだけ。44 §23.4、31 §12.3）
#[tauri::command(async)]
#[specta::specta]
pub fn read_receiving_questions(
    state: State<AppState>,
    wholesaler_id: Option<i64>,
    receiving_date: String,
    product_codes: Vec<String>,
) -> Result<inventory_service::ReceivingQuestions, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    inventory_service::receiving_questions(
        &conn,
        wholesaler_id,
        &receiving_date,
        product_codes.iter().map(String::as_str),
    )
    .map_err(CmdError::from)
}

/// 入庫記録を作成する
///
/// 44-cmd-inventory.md §23.1 create_receiving
#[tauri::command]
#[specta::specta]
pub fn create_receiving(
    state: State<AppState>,
    req: inventory_service::ReceivingCreateRequest,
) -> Result<inventory_service::ReceivingCreateResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    inventory_service::create_receiving(&mut conn, req).map_err(CmdError::from)
}

/// 入庫記録一覧を返す
///
/// 44-cmd-inventory.md §23.2 list_receivings
#[tauri::command(async)]
#[specta::specta]
pub fn list_receivings(
    state: State<AppState>,
    page: u32,
    per_page: u32,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<PaginatedResult<ReceivingRecordWithSupplier>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let query = ListQuery {
        page,
        per_page,
        date_from,
        date_to,
    };
    inventory_service::list_receivings(&conn, &query).map_err(CmdError::from)
}

/// 入庫記録詳細を返す
///
/// 65-inventory-record-traceability.md §65.7 getReceivingRecord
#[tauri::command(async)]
#[specta::specta]
pub fn get_receiving_record(
    state: State<AppState>,
    record_id: i64,
) -> Result<ReceivingRecordDetail, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    inventory_service::get_receiving_record(&conn, record_id).map_err(CmdError::from)
}

#[cfg(test)]
mod tests {
    use crate::biz::BizError;
    use crate::cmd::{CmdError, CmdErrorKind};
    use crate::db;

    fn setup_db() -> db::DbConnection {
        let conn = db::init_database(":memory:").unwrap();
        db::migration::migrate(&conn).unwrap();
        conn
    }

    /// list_receivings: 個別パラメータ→ListQuery組み立て→BIZ呼び出しの統合テスト
    #[test]
    fn test_list_receivings_req201_via_biz() {
        let conn = setup_db();
        let query = crate::biz::ListQuery {
            page: 1,
            per_page: 20,
            date_from: None,
            date_to: None,
        };
        let result = crate::biz::inventory_service::list_receivings(&conn, &query).unwrap();
        assert_eq!(result.total_count, 0);
        assert_eq!(result.page, 1);
        assert_eq!(result.per_page, 20);
    }

    /// BizError::ValidationFailed → CmdError { kind: "validation" }
    #[test]
    fn test_biz_validation_req201_to_cmd_error() {
        // REQ-201: 入庫記録
        let biz_err = BizError::ValidationFailed("ページパラメータが不正です".to_string());
        let cmd_err: CmdError = biz_err.into();
        assert_eq!(cmd_err.kind, CmdErrorKind::Validation);
        assert!(cmd_err.message.contains("ページパラメータ"));
    }
}
