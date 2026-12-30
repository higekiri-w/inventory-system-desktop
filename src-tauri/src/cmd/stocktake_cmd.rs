//! CMD-10: 棚卸しコマンド群
//!
//! docs/function-design/42-cmd-sales-stocktake.md §22.5 に基づく実装。

use crate::biz::inventory_service::{CancelStock, YearAnswer};
use crate::biz::stocktake_service::StocktakeRecordDetail;
use crate::biz::stocktake_service::{
    self, CompleteStocktakeRequest, CompletionPreview, CountRecoveryTarget, SaveStockCountRequest,
    StockCountSaveResult, StocktakeBoardItem, StocktakeChangeChoice,
};
use crate::biz::{LastStocktakeSummary, Stocktake};
use crate::cmd::{AppState, CmdError};
use std::collections::HashMap;
use tauri::State;

/// PC の今日（ローカルの日付）。BIZ は時計を読まず、CMD がここから 1 か所で渡す（42）
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

// ---------------------------------------------------------------------------
// コマンド
// ---------------------------------------------------------------------------

/// 進行中の棚卸しを取得する
///
/// BIZ層（stocktake_service）経由で呼び出す。読み取り専用。
#[tauri::command]
#[specta::specta]
pub fn get_active_stocktake(state: State<AppState>) -> Result<Option<Stocktake>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::get_active_stocktake(&conn).map_err(CmdError::from)
}

/// 新しい棚卸しを開始する
///
/// 進行中の棚卸しが既にある場合は stocktake_in_progress エラー。
#[tauri::command]
#[specta::specta]
pub fn start_stocktake(state: State<AppState>) -> Result<Stocktake, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::start_stocktake(&mut conn).map_err(CmdError::from)
}

/// いちばん新しく終えた棚卸しを戻す（終えた記録は変わらない。42）
#[tauri::command]
#[specta::specta]
pub fn reopen_stocktake(state: State<AppState>, stocktake_id: i64) -> Result<Stocktake, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::reopen_stocktake(&mut conn, stocktake_id).map_err(CmdError::from)
}

/// 進行中の棚卸しをやめる（数えた数は残る。42）
#[tauri::command]
#[specta::specta]
pub fn cancel_stocktake(state: State<AppState>, stocktake_id: i64) -> Result<(), CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::cancel_stocktake(&mut conn, stocktake_id).map_err(CmdError::from)
}

/// 進行中の棚卸しの一覧（全商品の数・差・前回・印。読取りだけ。42）
#[tauri::command]
#[specta::specta]
pub fn read_stocktake_board(
    state: State<AppState>,
    stocktake_id: i64,
) -> Result<Vec<StocktakeBoardItem>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::read_stocktake_board(&conn, stocktake_id).map_err(CmdError::from)
}

/// 最後に完了した棚卸しを取得する
///
/// 完了済みがない場合は None を返す。読み取り専用。
#[tauri::command]
#[specta::specta]
pub fn get_last_completed_stocktake(
    state: State<AppState>,
) -> Result<Option<LastStocktakeSummary>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::get_last_completed_stocktake(&conn).map_err(CmdError::from)
}

/// 棚卸し記録詳細を取得する。
///
/// docs/function-design/42-cmd-sales-stocktake.md §22.5 / REQ-206 / REQ-207
#[tauri::command]
#[specta::specta]
pub fn get_stocktake_record(
    state: State<AppState>,
    stocktake_id: i64,
) -> Result<StocktakeRecordDetail, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::get_stocktake_record(&conn, stocktake_id).map_err(CmdError::from)
}

/// 終える前に見せる一覧（評価額・戻した棚卸しの変わった所・翌年の分。読取りだけ。42、35 §20.4a）。
/// CMD は PC の今日を BIZ へ渡す
#[tauri::command]
#[specta::specta]
pub fn preview_completion(
    state: State<AppState>,
    stocktake_id: i64,
    base_date: String,
    initial_stock_choices: HashMap<String, bool>,
    choices: Vec<StocktakeChangeChoice>,
) -> Result<CompletionPreview, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::preview_completion(
        &conn,
        stocktake_id,
        &base_date,
        &initial_stock_choices,
        &choices,
        &today(),
    )
    .map_err(CmdError::from)
}

/// 棚卸しを完了する（基準日と初期在庫の選択と、終える前に見せた一覧を受ける。拒否は `stocktake_guard` の
/// `completion_blocked` か `confirmation_changed`。42）
///
/// 完了後に整合性チェック（D-2統合）を自動実行し、結果を含めて返す。CMD は PC の今日を BIZ へ渡す。
#[tauri::command]
#[specta::specta]
pub fn complete_stocktake(
    state: State<AppState>,
    stocktake_id: i64,
    base_date: String,
    initial_stock_choices: HashMap<String, bool>,
    shown: CompletionPreview,
) -> Result<stocktake_service::StocktakeResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    let req = CompleteStocktakeRequest {
        stocktake_id,
        today: today(),
        base_date,
        initial_stock_choices,
        shown,
    };
    stocktake_service::complete_stocktake(&mut conn, &req).map_err(CmdError::from)
}

/// 仕入れの明細の「翌年／年内」の答えを替える（42、35 §20.4a）
#[tauri::command]
#[specta::specta]
pub fn set_receiving_item_year(
    state: State<AppState>,
    receiving_item_id: i64,
    answer: YearAnswer,
) -> Result<(), CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::set_receiving_item_year(&conn, receiving_item_id, &answer)
        .map_err(CmdError::from)
}

/// 今の数を保存する（棚卸しが無いときも使う。42、35「計数の保存」）。CMD は PC の今日を BIZ へ渡す
#[tauri::command(async)]
#[specta::specta]
pub fn save_stock_count(
    state: State<AppState>,
    request: SaveStockCountRequest,
) -> Result<StockCountSaveResult, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::save_stock_count(&mut conn, &request, &today()).map_err(CmdError::from)
}

/// 保存した数を 1 つ取り消す（42、35「計数の取り消し」）
#[tauri::command(async)]
#[specta::specta]
pub fn cancel_stock_count(state: State<AppState>, count_id: i64) -> Result<(), CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::cancel_stock_count(&mut conn, count_id).map_err(CmdError::from)
}

/// 保存した数を取り消したら在庫がいくつになるかを、書かずに返す（42、35「計数の取り消し」）
#[tauri::command(async)]
#[specta::specta]
pub fn preview_stock_count_cancel(
    state: State<AppState>,
    count_id: i64,
) -> Result<CancelStock, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::preview_stock_count_cancel(&mut conn, count_id).map_err(CmdError::from)
}

/// 選んだ商品のうち、まだ数えていないものをまとめて 0 にする（42、35「完了」）
#[tauri::command]
#[specta::specta]
pub fn zero_uncounted_items(
    state: State<AppState>,
    stocktake_id: i64,
    product_codes: Vec<String>,
) -> Result<Vec<StockCountSaveResult>, CmdError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::zero_uncounted_items(&mut conn, stocktake_id, &product_codes, &today())
        .map_err(CmdError::from)
}

/// 要再確認の一覧（棚卸しが無いときも読める。42）
#[tauri::command]
#[specta::specta]
pub fn list_recheck_products(state: State<AppState>) -> Result<Vec<CountRecoveryTarget>, CmdError> {
    let conn = state
        .db
        .lock()
        .map_err(|error| CmdError::internal("DB接続エラー", error))?;
    stocktake_service::list_recheck_products(&conn).map_err(CmdError::from)
}

// ---------------------------------------------------------------------------
// テスト
// ---------------------------------------------------------------------------

#[test]
fn test_stock_count_req205_runs_off_main_thread() {
    crate::cmd::assert_commands_run_off_main_thread(
        include_str!("stocktake_cmd.rs"),
        &[
            "save_stock_count",
            "cancel_stock_count",
            "preview_stock_count_cancel",
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::CmdErrorKind;
    use crate::db::test_support::{seed_product, setup_test_db};
    use std::sync::Mutex;
    use tauri::Manager;

    fn app_state_for_test(conn: crate::db::DbConnection) -> AppState {
        AppState {
            db: Mutex::new(conn),
        }
    }

    const INSERT_IN_PROGRESS: &str = "INSERT INTO stocktakes (started_at, start_count_id, status)
         VALUES ('2026-10-01T09:00:00', 0, 'in_progress')";

    fn setup_in_progress_stocktake() -> (tempfile::TempDir, crate::db::DbConnection, i64) {
        let (dir, conn) = setup_test_db();
        seed_product(&conn, "COUNT-001");
        conn.execute(INSERT_IN_PROGRESS, []).unwrap();
        let stocktake_id = conn.last_insert_rowid();
        (dir, conn, stocktake_id)
    }

    #[test]
    fn test_get_last_completed_stocktake_req205_cmd_calls_command_and_returns_none() {
        // REQ-205: 棚卸し（CMD — 最終完了棚卸しは存在しない状態をエラーにしない）
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let result = get_last_completed_stocktake(app.state::<AppState>()).unwrap();

        assert!(result.is_none());
    }

    #[test]
    fn test_get_active_stocktake_req205_cmd_calls_command_and_returns_active() {
        // REQ-205: 棚卸し（CMD — get_active_stocktake は DB の進行中棚卸しを返す）
        let (_dir, conn) = setup_test_db();
        conn.execute(INSERT_IN_PROGRESS, []).unwrap();
        let stocktake_id = conn.last_insert_rowid();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let result = get_active_stocktake(app.state::<AppState>()).unwrap();

        let stocktake = result.expect("進行中棚卸しが返るべき");
        assert_eq!(stocktake.id, stocktake_id);
        assert_eq!(stocktake.status, "in_progress");
    }

    #[test]
    fn test_get_stocktake_record_cmd_req206_not_found_kind() {
        let (_dir, conn) = setup_test_db();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();

        let error = get_stocktake_record(app.state::<AppState>(), 99_999).unwrap_err();

        assert_eq!(error.kind, CmdErrorKind::NotFound);
        assert_eq!(error.message, "棚卸し記録が見つかりません: 99999");
        assert_eq!(error.field, None);
    }

    #[test]
    fn test_stocktake_cmd_req205_new_commands_registered() {
        // REQ-205 / 42 / Registration Obligations（b1 Matrix W2）: lib.rs の 2 つの一覧（collect_commands と
        // generate_handler）の棚卸しの command が 42 の表と完全一致する（足した command があり、外した command が無い）
        let source = include_str!("../lib.rs");
        let commands = |anchor: &str| -> Vec<&str> {
            let start = source.find(anchor).expect(anchor);
            let end = source[start..].find("])").expect("list end") + start;
            source[start..end]
                .lines()
                .filter_map(|line| line.trim().strip_prefix("cmd::stocktake_cmd::"))
                .map(|name| name.trim_end_matches(','))
                .collect()
        };
        let expected = vec![
            "get_active_stocktake",
            "start_stocktake",
            "reopen_stocktake",
            "cancel_stocktake",
            "read_stocktake_board",
            "get_last_completed_stocktake",
            "get_stocktake_record",
            "set_receiving_item_year",
            "save_stock_count",
            "cancel_stock_count",
            "preview_stock_count_cancel",
            "zero_uncounted_items",
            "list_recheck_products",
            "preview_completion",
            "complete_stocktake",
        ];
        assert_eq!(commands("collect_commands!["), expected);
        assert_eq!(commands("tauri::generate_handler!["), expected);
    }

    fn preview(app: &tauri::App<tauri::test::MockRuntime>, stocktake_id: i64) -> CompletionPreview {
        preview_completion(
            app.state::<AppState>(),
            stocktake_id,
            BASE.to_string(),
            HashMap::new(),
            Vec::new(),
        )
        .unwrap()
    }

    #[test]
    fn test_complete_stocktake_cmd_req205_completion_blocked_wire() {
        // REQ-205 / 42・40（b1 Matrix W4）: complete_stocktake の completion_blocked の wire が完全一致
        let (_dir, conn, stocktake_id) = setup_in_progress_stocktake();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let error = complete_stocktake(
            app.state::<AppState>(),
            stocktake_id,
            BASE.to_string(),
            HashMap::new(),
            preview(&app, stocktake_id),
        )
        .unwrap_err();
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            serde_json::json!({
                "kind": "stocktake_guard",
                "message": "棚卸しを完了できません。数え直し・未計数のある商品があります",
                "field": null,
                "error_id": null,
                "jan_candidates": null,
                "stocktake_recovery": {
                    "code": "completion_blocked",
                    "targets": [{
                        "product_code": "COUNT-001",
                        "product_name": "テスト商品",
                        "stock_unit": "pcs",
                        "stock": 0,
                        "stock_range_low": null,
                        "stock_range_high": null,
                        "block_reason": "uncounted",
                    }],
                },
            })
        );
    }

    /// 固定の基準日（開始日 2026-10-01 の前年の 12/31 以降で、PC の今日より前）
    const BASE: &str = "2026-10-01";

    #[test]
    fn test_complete_stocktake_cmd_req205_base_date_wire() {
        // REQ-205 / 42・40 / D-167（Test Plan T9）: complete_stocktake(stocktake_id, base_date,
        // initial_stock_choices, shown) の拒否の wire（initial_stock_after_base_date）と、
        // get_stocktake_record の base_date・initial_stock_included
        let (_dir, conn, stocktake_id) = setup_in_progress_stocktake();
        // 基準日より後に登録した初期在庫 5 と、基準日の計数 5
        conn.execute_batch(&format!(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 note, created_at, business_date)
             VALUES ('COUNT-001', 'receiving', 5, 5, '初期在庫投入', '2026-10-05T09:00:00', '2026-10-05');
             INSERT INTO stock_counts (product_code, count_value, business_date, seen_movement_id, counted_at)
             VALUES ('COUNT-001', 5, '{BASE}', 1, '{BASE}T10:00:00');"
        ))
        .unwrap();
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let complete = |choices: HashMap<String, bool>| {
            let shown = preview_completion(
                app.state::<AppState>(),
                stocktake_id,
                BASE.to_string(),
                choices.clone(),
                Vec::new(),
            )
            .unwrap();
            complete_stocktake(
                app.state::<AppState>(),
                stocktake_id,
                BASE.to_string(),
                choices,
                shown,
            )
        };
        // 形の誤りは validation
        let error = complete_stocktake(
            app.state::<AppState>(),
            stocktake_id,
            "2026-13-01".to_string(),
            HashMap::new(),
            preview(&app, stocktake_id),
        )
        .unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        // 初期在庫の選択が無い
        let error = complete(HashMap::new()).unwrap_err();
        let recovery = &serde_json::to_value(&error).unwrap()["stocktake_recovery"];
        let reasons: Vec<&serde_json::Value> = recovery["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|target| &target["block_reason"])
            .collect();
        assert_eq!(
            reasons,
            [&serde_json::json!("initial_stock_after_base_date")]
        );
        // 「基準日の後に届いた」を選ぶと確定し、記録の詳細に基準日と選択が出る
        let result = complete(HashMap::from([("COUNT-001".to_string(), false)])).unwrap();
        assert_eq!(result.total_cost, 0, "計数 5 − 外した初期在庫 5");
        let record = serde_json::to_value(
            get_stocktake_record(app.state::<AppState>(), stocktake_id).unwrap(),
        )
        .unwrap();
        assert_eq!(record["base_date"], serde_json::json!(BASE));
        assert_eq!(
            record["items"][0]["initial_stock_included"],
            serde_json::json!(false)
        );
        assert_eq!(
            record["items"][0]["valuation_quantity"],
            serde_json::json!(0)
        );
    }

    #[test]
    fn test_complete_stocktake_cmd_req205_next_year_wire() {
        // REQ-205 / 42 §22.5・40 の回復型・35 §20.4a / D-178・D-204: 聞くことと答え、読取りの応答の wire、
        // complete_stocktake が見せた一覧を BIZ の照合まで渡すこと、詳細の next_year_quantity
        let (_dir, mut conn, stocktake_id) = setup_in_progress_stocktake();
        // 境 9/20 の問屋の 9/25 の入庫 2（境より後）と、問屋を選んでいない 9/26 の入庫 1（名指し）
        let wholesaler_id =
            crate::biz::product_service::create_wholesaler(&conn, "問屋 A", Some("09-20"))
                .unwrap()
                .id;
        for (key, date, quantity, wholesaler) in [
            ("t9-1", "2026-09-25", 2, Some(wholesaler_id)),
            ("t9-2", "2026-09-26", 1, None),
        ] {
            let request = serde_json::from_value(serde_json::json!({
                "idempotency_key": key,
                "supplier_id": null,
                "receiving_date": date,
                "wholesaler_id": wholesaler,
                "note": null,
                "items": [{ "product_code": "COUNT-001", "quantity": quantity, "cost_price_centi": 300 }],
                "year_answer": wholesaler.map(|_| serde_json::json!({ "cutoff": "09-20", "next_year": true })),
                "count_answers": [],
            }))
            .unwrap();
            crate::biz::inventory_service::create_receiving(&mut conn, request).unwrap();
        }
        crate::biz::stock_ledger::test_support::insert_count(&conn, "COUNT-001", 5, BASE, 2);
        let app = tauri::test::mock_builder()
            .manage(app_state_for_test(conn))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        // 完了を止める理由が無くても一覧を返し、何も書かない
        let shown = serde_json::to_value(preview(&app, stocktake_id)).unwrap();
        let candidate = &shown["candidates"][0];
        assert_eq!(shown["candidates"].as_array().unwrap().len(), 1);
        assert_eq!(candidate["receiving_item_id"], serde_json::json!(1));
        assert_eq!(candidate["receiving_record_id"], serde_json::json!(1));
        assert_eq!(candidate["wholesaler_name"], serde_json::json!("問屋 A"));
        assert_eq!(candidate["year_end_cutoff"], serde_json::json!("09-20"));
        assert_eq!(candidate["next_year"], serde_json::json!(true));
        assert_eq!(candidate["receiving_date"], serde_json::json!("2026-09-25"));
        assert_eq!(candidate["product_code"], serde_json::json!("COUNT-001"));
        assert_eq!(candidate["quantity"], serde_json::json!(2));
        assert_eq!(candidate["stock_unit"], serde_json::json!("pcs"));
        assert_eq!(shown["clamped"], serde_json::json!([]));
        assert_eq!(shown["unassigned"].as_array().unwrap().len(), 1);
        assert_eq!(
            shown["unassigned"][0]["receiving_record_id"],
            serde_json::json!(2)
        );
        assert_eq!(
            shown["unassigned"][0]["receiving_date"],
            serde_json::json!("2026-09-26")
        );
        assert_eq!(
            shown["unassigned"][0]["items"][0]["quantity"],
            serde_json::json!(1)
        );
        assert_eq!(shown["cutoff_exists"], serde_json::json!(true));
        assert_eq!(shown["stocktake_id"], serde_json::json!(stocktake_id));
        assert_eq!(shown["base_date"], serde_json::json!(BASE));
        assert_eq!(
            shown["total_cost"],
            serde_json::json!(9),
            "3 個 × 3 円（1/100 円で 300）"
        );
        assert_eq!(shown["changes"], serde_json::json!([]));
        {
            let state = app.state::<AppState>();
            let conn = state.db.lock().unwrap();
            let written: (String, i64) = conn
                .query_row(
                    "SELECT status, (SELECT COUNT(*) FROM stocktake_items) FROM stocktakes",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!(written, ("in_progress".to_string(), 0));
        }

        // 仕入れの前に聞くことと、一覧での答え直しの wire
        let asked = |date: &str| {
            crate::cmd::receiving_cmd::read_receiving_questions(
                app.state::<AppState>(),
                Some(wholesaler_id),
                date.to_string(),
                vec!["COUNT-001".to_string()],
            )
        };
        assert_eq!(
            serde_json::to_value(asked("2026-09-25").unwrap()).unwrap(),
            serde_json::json!({
                "year_end_cutoff": "09-20",
                "counted": [{
                    "product_code": "COUNT-001",
                    "count_id": 1,
                    "count_value": 5,
                    "business_date": BASE,
                }],
            })
        );
        assert_eq!(
            asked("2026-13-01").unwrap_err().kind,
            CmdErrorKind::Validation
        );
        let answer = |cutoff: &str, next_year: bool| {
            let answer = serde_json::json!({ "cutoff": cutoff, "next_year": next_year });
            set_receiving_item_year(
                app.state::<AppState>(),
                1,
                serde_json::from_value(answer).unwrap(),
            )
        };
        let error = answer("09-10", false).unwrap_err();
        assert_eq!(error.kind, CmdErrorKind::Validation);
        for (next_year, total) in [(false, 15), (true, 9)] {
            answer("09-20", next_year).unwrap();
            let shown = preview(&app, stocktake_id);
            assert_eq!(shown.candidates[0].next_year, Some(next_year));
            assert_eq!(shown.total_cost, Some(total));
        }

        // 見せた一覧は wire の形のまま返ってくる
        let complete = |shown: &serde_json::Value| {
            complete_stocktake(
                app.state::<AppState>(),
                stocktake_id,
                BASE.to_string(),
                HashMap::new(),
                serde_json::from_value(shown.clone()).unwrap(),
            )
        };
        // 名指した入庫か、境の有無のどちらかが今と違えば書かずに拒む（CMD が見せた一覧を落とさない）
        for (field, value) in [
            ("unassigned", serde_json::json!([])),
            ("cutoff_exists", serde_json::json!(false)),
        ] {
            let mut stale = shown.clone();
            stale[field] = value;
            let error = serde_json::to_value(complete(&stale).unwrap_err()).unwrap();
            assert_eq!(error["kind"], serde_json::json!("stocktake_guard"));
            assert_eq!(
                error["stocktake_recovery"],
                serde_json::json!({
                    "code": "confirmation_changed",
                    "targets": []
                })
            );
        }
        complete(&shown).unwrap();
        let record = serde_json::to_value(
            get_stocktake_record(app.state::<AppState>(), stocktake_id).unwrap(),
        )
        .unwrap();
        assert_eq!(
            record["items"][0]["next_year_quantity"],
            serde_json::json!(2)
        );
        assert_eq!(
            record["items"][0]["valuation_quantity"],
            serde_json::json!(3),
            "基準日の計数 5 − 翌年の分 2"
        );
    }

    #[test]
    fn test_list_recheck_products_req205_target_wire() {
        // REQ-205 / 40（b1 Matrix W8）: 要再確認の対象は範囲を持ち、完了の拒否でないので block_reason は null
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "REF-001");
        // 3 と数えた後に、数えた日の廃棄 1 を入れた
        crate::biz::stock_ledger::test_support::insert_count(&conn, "REF-001", 3, "2026-04-01", 0);
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 reference_type, reference_id, created_at, business_date)
             VALUES ('REF-001', 'disposal', -1, 2, 'disposal_record', 1, '2026-04-02T09:00:00', '2026-04-01')",
            [],
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        crate::biz::stock_ledger::recompute_stock(&tx, "REF-001").unwrap();
        tx.commit().unwrap();
        let targets = crate::biz::stocktake_service::list_recheck_products(&conn).unwrap();
        assert_eq!(
            serde_json::to_value(&targets).unwrap(),
            serde_json::json!([{
                "product_code": "REF-001",
                "product_name": "テスト商品",
                "stock_unit": "pcs",
                "stock": 2,
                "stock_range_low": 2,
                "stock_range_high": 3,
                "block_reason": null,
            }])
        );
    }
}
