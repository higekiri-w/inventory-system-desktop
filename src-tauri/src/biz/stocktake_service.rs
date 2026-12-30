//! BIZ-06: 棚卸しロジック
//!
//! 棚卸しの開始・計数の保存・完了を管理し、仕入原価総額を固定する。
//! 年末の長期作業（10月〜大晦日）で、4000商品を順次カウントする。
//!
//! docs/function-design/35-biz-stocktake-service.md「計数の置き場と在庫の求め直しの契約」
//! （ADR SPEC-STK-CNT-D3・D5・D6・D9）に基づく実装。計数は `stock_counts` に保存し
//! （消さない。後から書くのは取り消した日時だけ）、写しは `biz::stock_ledger` が記録から求め直す。
//! 棚卸しは始めた時の印だけを置き、終えるときに評価を 1 度だけ書く。完了は在庫を動かさない。

use std::collections::HashMap;

use crate::biz::inventory_service::{
    recompute_for_cancel, validate_business_date, CancelStock, YearAnswer,
};
use crate::biz::stock_ledger::{self, recompute_stock, BaseDate, DerivedStock};
use crate::biz::unit_amount::{
    check_safe_integer, cost_line_centi, cost_total_yen, price_basis_quantity,
};
use crate::biz::BizError;
use crate::constants::MAX_STOCK_QUANTITY;
use crate::db::inventory_repo::{self, LedgerMovementRow, NewStockCount, StockCountRow};
use crate::db::product_repo::ProductStockUnit;
use crate::db::stocktake_repo::{
    LastStocktakeSummary, NewStocktakeItem, StockCopyRow, Stocktake, StocktakeTarget,
};
use crate::db::{stocktake_repo, system_repo, DbConnection, DbError, NewOperationLog};

// ---------------------------------------------------------------------------
// 型定義（wire。42・40）
// ---------------------------------------------------------------------------

/// 完了を拒む理由（35 の表）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CompletionBlockReason {
    Recheck,
    Uncounted,
    /// 登録日が基準日より後の初期在庫に店の選択が無い（TD-934。D-167）
    InitialStockAfterBaseDate,
}

/// 回復型の code（40）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StocktakeRecoveryCode {
    CompletionBlocked,
    /// 終える前に見せた一覧が、完了の TX で求め直したものと違う（targets は空。35「完了」）
    ConfirmationChanged,
}

/// 進行中の棚卸しの一覧の 1 行（42）。商品の名前や在庫は、商品の一覧が持つ
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StocktakeBoardItem {
    pub product_code: String,
    /// 前回の棚卸しの評価数量
    pub previous_quantity: Option<i64>,
    /// この棚卸しで数えた数と日
    pub count_value: Option<i64>,
    pub count_date: Option<String>,
    pub difference: Option<i64>,
    /// `CompletionBlockReason` の `uncounted`・`recheck` と同じ
    pub uncounted: bool,
    pub recheck: bool,
}

/// 要再確認・完了の拒否の対象（40）。数え直しが要るのは、範囲があるとき
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CountRecoveryTarget {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    /// 写しの在庫（target を作った TX の求め直しの後）
    pub stock: i64,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
    pub block_reason: Option<CompletionBlockReason>,
}

/// 拒否の回復型（40。`BizError::StocktakeGuard` が運ぶ）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StocktakeRecovery {
    pub code: StocktakeRecoveryCode,
    pub targets: Vec<CountRecoveryTarget>,
}

/// 計数の保存の要求（42）
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct SaveStockCountRequest {
    pub product_code: String,
    pub count_value: i64,
    /// 数えた日。今日でなければ断る（日をまたいで残った数を、今の数として保存しない）
    pub business_date: String,
}

/// 計数の保存の結果（42）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StockCountSaveResult {
    pub id: i64,
    pub stock: i64,
}

/// 棚卸し完了リクエスト（`today` は CMD が渡す PC の今日。BIZ は時計で日付を判定しない）
#[derive(Debug, Default)]
pub struct CompleteStocktakeRequest {
    pub stocktake_id: i64,
    pub today: String,
    /// 基準日（評価額をこの日の終わりの在庫で求める。D-167）
    pub base_date: String,
    /// 登録日が基準日より後の初期在庫の選択（商品のキー → true = 評価に入れる、false = 外す。TD-934）
    pub initial_stock_choices: HashMap<String, bool>,
    /// 終える前に見せた一覧（`preview_completion` の応答）。今と 1 つでも違えば書かない
    pub shown: CompletionPreview,
}

/// 戻した棚卸しで、変わった商品の選び（TD-1766・1768）。載せない商品は、初めの選びのまま
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct StocktakeChangeChoice {
    pub product_code: String,
    pub use_current_count: bool,
    pub use_current_cost: bool,
}

/// 問屋の今の境より後に届いた仕入れの明細（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NextYearCandidate {
    pub receiving_item_id: i64,
    pub receiving_record_id: i64,
    pub wholesaler_name: String,
    /// 問屋の今の境（`MM-DD`）。答えと一緒に `set_receiving_item_year` へ返す
    pub year_end_cutoff: String,
    /// 今の境への答え（true = 翌年に払う、false = 年内）。None は答えが無く、答えるまで終えられない
    pub next_year: Option<bool>,
    pub receiving_date: String,
    pub product_code: String,
    pub product_name: String,
    /// 保存値（個・cm）
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

/// 翌年の分が基準日の時点の在庫より多く、評価数量を 0 で止める品（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NextYearClampedItem {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub stock_at_base_date: i64,
    pub next_year_quantity: i64,
}

/// 問屋を選んでいない入庫の明細（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NextYearUnassignedItem {
    pub product_code: String,
    pub product_name: String,
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

/// 問屋を選んでいない入庫（年内として評価に入れ、確認の窓で名指す。35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct NextYearUnassignedReceiving {
    pub receiving_record_id: i64,
    pub receiving_date: String,
    pub items: Vec<NextYearUnassignedItem>,
}

/// 終える前の一覧（42 `preview_completion`）
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type,
)]
pub struct CompletionPreview {
    pub stocktake_id: i64,
    pub base_date: String,
    /// 今の選びで終えたときの合計（円）。終えられない理由があれば None
    pub total_cost: Option<i64>,
    /// 答えに依らず候補の全部（届いた日・明細 id の順）
    pub candidates: Vec<NextYearCandidate>,
    /// その答えで 0 で止まる品（商品名の順）
    pub clamped: Vec<NextYearClampedItem>,
    pub unassigned: Vec<NextYearUnassignedReceiving>,
    pub cutoff_exists: bool,
    /// 戻した棚卸しで、前に終えたときと違う商品（商品名の順）
    pub changes: Vec<StocktakeChange>,
}

/// 前に終えたときか今の、数と原価と評価額
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct StocktakeBasis {
    pub count_id: Option<i64>,
    pub count_value: Option<i64>,
    pub count_business_date: Option<String>,
    /// この計数で評価する数（基準日の時点の在庫から、翌年の分を引いた後）
    pub quantity: i64,
    /// 数え直しが要るときの範囲。要らなければ None
    pub quantity_low: Option<i64>,
    pub quantity_high: Option<i64>,
    pub cost_price_centi: i64,
    /// この数とこの原価での評価額。数え直しが要るなら None
    pub yen: Option<i64>,
}

/// 前に終えたときと数か原価が違う商品と、その選び（TD-1766・1768）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct StocktakeChange {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    /// None = 終えた後に登録した
    pub previous: Option<StocktakeBasis>,
    pub current: StocktakeBasis,
    /// 後から登録した商品では、この棚卸しに入れるか
    pub use_current_count: bool,
    pub use_current_cost: bool,
    /// この選びでの評価額。None = この棚卸しに入れないか、数え直しが要る
    pub yen: Option<i64>,
}

/// 棚卸し完了結果（在庫を動かさないので補正の一覧は持たない）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct StocktakeResult {
    pub total_cost: i64,
    pub total_items: usize,
    /// D-2統合: 完了後の整合性チェック結果。失敗時はNone
    pub integrity_result: Option<crate::biz::integrity_service::IntegrityResult>,
}

/// 棚卸し記録詳細の状態（有限 wire 値）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StocktakeStatus {
    InProgress,
    Completed,
}

/// 棚卸し記録詳細の明細（65。数・原価は終えたときに書いた値）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StocktakeRecordDetailItem {
    pub product_code: String,
    pub product_name: String,
    pub department_name: String,
    pub stock_unit: ProductStockUnit,
    pub count_value: Option<i64>,
    pub count_business_date: Option<String>,
    pub difference: Option<i64>,
    pub valuation_quantity: i64,
    pub valuation_cost_price_centi: i64,
    /// 差異が負のときの行のロス原価（1/100 円の十進の文字列。SPEC-UNIT-D6）
    pub loss_cost_centi: Option<String>,
    /// 登録日が基準日より後の初期在庫の選択（true = 評価に入れた、false = 外した、null = 当たらない。TD-934）
    pub initial_stock_included: Option<bool>,
    /// 完了で固定した翌年の分（0 で止める前。候補の無い品は 0。D-178）
    pub next_year_quantity: i64,
}

/// 完了の後に入った記録による差の明細（参考。35「完了」）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AfterCompletionDiffItem {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub valuation_quantity: i64,
    /// 基準日の時点の在庫から、今の翌年の分を引いて 0 で止めた後の数（範囲の両端も。D-178）
    pub stock_at_base_date: i64,
    pub stock_at_base_date_low: Option<i64>,
    pub stock_at_base_date_high: Option<i64>,
    /// 円の十進の文字列（範囲の決まらない読取りの金額）
    pub valuation_diff_yen: String,
    pub valuation_diff_low_yen: Option<String>,
    pub valuation_diff_high_yen: Option<String>,
}

/// 完了の後の差（確定の差と要再確認の差を分け、確定の差だけを合計する）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AfterCompletionDiff {
    pub confirmed: Vec<AfterCompletionDiffItem>,
    pub recheck: Vec<AfterCompletionDiffItem>,
    pub confirmed_total_yen: String,
}

/// 棚卸し記録詳細の wire DTO。
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct StocktakeRecordDetail {
    pub id: i64,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub status: StocktakeStatus,
    pub total_cost: Option<i64>,
    /// 基準日（進行中は null。D-167）
    pub base_date: Option<String>,
    /// 差し替える前に終えた棚卸し（紙と画面で、前の額を並べる）
    pub replaces: Option<LastStocktakeSummary>,
    /// この棚卸しを差し替えて終えた棚卸し
    pub replaced_by: Option<i64>,
    pub item_count: i64,
    pub items: Vec<StocktakeRecordDetailItem>,
    pub after_completion: Option<AfterCompletionDiff>,
}

// ---------------------------------------------------------------------------
// 共通
// ---------------------------------------------------------------------------

const COMPLETION_BLOCKED_MESSAGE: &str =
    "棚卸しを完了できません。数え直し・未計数のある商品があります";
const CONFIRMATION_CHANGED_MESSAGE: &str =
    "確かめた内容が変わりました。一覧を読み直してから終えてください";

/// 進行中の棚卸し（無ければ NotFound、完了済みは StocktakeNotInProgress）
fn in_progress_stocktake(conn: &DbConnection, stocktake_id: i64) -> Result<Stocktake, BizError> {
    let stocktake = stocktake_repo::find_stocktake_by_id(conn, stocktake_id)?
        .ok_or_else(|| BizError::NotFound(format!("棚卸しが見つかりません: ID {stocktake_id}")))?;
    if stocktake.status != "in_progress" {
        return Err(BizError::StocktakeNotInProgress(
            "この棚卸しは既に完了しています".to_string(),
        ));
    }
    Ok(stocktake)
}

/// 差し替える棚卸し（差し替えでなければ None）
fn replaced_stocktake(
    conn: &DbConnection,
    stocktake: &Stocktake,
) -> Result<Option<Stocktake>, BizError> {
    let Some(id) = stocktake.replaces_id else {
        return Ok(None);
    };
    Ok(stocktake_repo::find_stocktake_by_id(conn, id)?)
}

/// 登録日が基準日より後の初期在庫があるかと、あるときの店の選択（選んでいなければ、前に終えたときの答え。
/// それも無ければ None。TD-934）
fn initial_stock_choice(
    movements: &[LedgerMovementRow],
    base_date: &str,
    target: &StocktakeTarget,
    choices: &HashMap<String, bool>,
) -> (bool, Option<bool>) {
    let after_base = movements
        .iter()
        .any(|m| m.initial_stock && m.business_date.as_str() > base_date);
    if !after_base {
        return (false, None);
    }
    let previous = target.previous.as_ref();
    let choice = choices
        .get(&target.product_code)
        .copied()
        .or_else(|| previous.and_then(|p| p.initial_stock_included));
    (true, choice)
}

/// 翌年の分（ADR SPEC-STK-CNT-D6 の「翌年の分」。35「完了」）
struct NextYearBreakdown {
    /// 答えに依らず候補の全部（届いた日・明細 id の順）
    candidates: Vec<NextYearCandidate>,
    unassigned: Vec<NextYearUnassignedReceiving>,
    cutoff_exists: bool,
}

impl NextYearBreakdown {
    /// 商品の候補のうち、答えが `answer` の明細の数量の和（`Some(true)` = 引く数 N(p)、None = 答えの無い分）
    fn quantity(&self, product_code: &str, answer: Option<bool>) -> Result<i64, BizError> {
        self.candidates
            .iter()
            .filter(|c| c.product_code == product_code && c.next_year == answer)
            .try_fold(0_i64, |sum, c| sum.checked_add(c.quantity))
            .ok_or_else(|| BizError::ValidationFailed("在庫数計算オーバーフロー".to_string()))
    }

    /// 評価数量 `max(基準日の時点の在庫 − N(p), 0)`
    fn valuation_quantity(&self, product_code: &str, stock: i64) -> Result<i64, BizError> {
        let net = stock
            .checked_sub(self.quantity(product_code, Some(true))?)
            .ok_or_else(|| BizError::ValidationFailed("在庫数計算オーバーフロー".to_string()))?;
        Ok(net.max(0))
    }
}

/// 翌年の候補・問屋の決まらない入庫・境のある問屋の有無を、今の記録と今の境から求める。
/// 終えるときの評価と完了の後の差が呼び、この規則をほかに書かない（D-178・D-204）。日付は `YYYY-MM-DD` の文字列の比べ
fn next_year_breakdown(
    conn: &DbConnection,
    base_date: &str,
) -> Result<NextYearBreakdown, BizError> {
    // 年内の境（MM-DD）は基準日の年の月日として読む（完了の日の年ではない。O1-9）
    let year = base_date.get(..4).unwrap_or(base_date);
    let cutoff_date = |cutoff: &str| format!("{year}-{cutoff}");

    let mut candidates = Vec::new();
    for row in stocktake_repo::list_next_year_candidate_rows(conn)? {
        // 届いた日が今の境より後で、基準日まで（だから基準日と同じ年）
        if row.receiving_date <= cutoff_date(&row.year_end_cutoff)
            || row.receiving_date.as_str() > base_date
        {
            continue;
        }
        // 前の境について聞いた答えは使わない。境が元に戻れば、また使う
        let answered = row.asked_cutoff.as_ref() == Some(&row.year_end_cutoff);
        candidates.push(NextYearCandidate {
            receiving_item_id: row.receiving_item_id,
            receiving_record_id: row.receiving_record_id,
            wholesaler_name: row.wholesaler_name,
            year_end_cutoff: row.year_end_cutoff,
            next_year: row.next_year.filter(|_| answered),
            receiving_date: row.receiving_date,
            product_code: row.product_code,
            product_name: row.product_name,
            quantity: row.quantity,
            stock_unit: row.stock_unit,
        });
    }

    // 問屋の決まらない入庫: 届いた日が「基準日より前の境」のいちばん早い日の翌日から基準日まで（O1-7）。
    // 基準日より前の境が無ければ引く物が無いので名指さない
    let cutoffs = stocktake_repo::list_wholesaler_cutoffs(conn)?;
    let earliest = cutoffs
        .iter()
        .map(|cutoff| cutoff_date(cutoff))
        .filter(|date| date.as_str() < base_date)
        .min();
    let mut unassigned: Vec<NextYearUnassignedReceiving> = Vec::new();
    if let Some(after) = earliest {
        for row in stocktake_repo::list_unassigned_receiving_items(conn, &after, base_date)? {
            let item = NextYearUnassignedItem {
                product_code: row.product_code,
                product_name: row.product_name,
                quantity: row.quantity,
                stock_unit: row.stock_unit,
            };
            match unassigned.last_mut() {
                Some(last) if last.receiving_record_id == row.receiving_record_id => {
                    last.items.push(item)
                }
                _ => unassigned.push(NextYearUnassignedReceiving {
                    receiving_record_id: row.receiving_record_id,
                    receiving_date: row.receiving_date,
                    items: vec![item],
                }),
            }
        }
    }
    Ok(NextYearBreakdown {
        candidates,
        unassigned,
        cutoff_exists: !cutoffs.is_empty(),
    })
}

/// 基準日の検査（形と暦 → 今日より後 → 開始日の前年の 12/31 より前。TD-935。BIZ は時計を読まない）。
/// 戻した棚卸しは、前と同じ日だけ
fn validate_base_date(
    conn: &DbConnection,
    base_date: &str,
    stocktake: &Stocktake,
    today: &str,
) -> Result<(), BizError> {
    validate_business_date(base_date)?;
    if base_date > today {
        return Err(BizError::ValidationFailed(
            "基準日に未来の日付は選べません".to_string(),
        ));
    }
    if let Some(replaced) = replaced_stocktake(conn, stocktake)? {
        if replaced.base_date.as_deref() != Some(base_date) {
            return Err(BizError::ValidationFailed(
                "戻した棚卸しは、前と同じ基準日で終えてください".to_string(),
            ));
        }
        return Ok(());
    }
    let started_at = stocktake.started_at.as_str();
    let start_year: i32 = started_at
        .get(..4)
        .and_then(|year| year.parse().ok())
        .ok_or_else(|| {
            BizError::DatabaseError(DbError::QueryFailed(format!(
                "棚卸しの開始日を読めません: {started_at}"
            )))
        })?;
    let lowest = format!("{:04}-12-31", start_year - 1);
    if base_date < lowest.as_str() {
        return Err(BizError::ValidationFailed(format!(
            "基準日は {lowest} 以降の日にしてください"
        )));
    }
    Ok(())
}

fn range_ends(range: Option<(i64, i64)>) -> (Option<i64>, Option<i64>) {
    (range.map(|r| r.0), range.map(|r| r.1))
}

fn product_not_found() -> BizError {
    BizError::NotFound("商品が見つかりません".to_string())
}

/// 計数の値の範囲（Z1: 0 以上、在庫の上限 999999999 以下）
fn validate_count_value(count_value: i64) -> Result<(), BizError> {
    if count_value < 0 {
        return Err(BizError::ValidationFailed(
            "数は0以上で入力してください".to_string(),
        ));
    }
    if count_value > MAX_STOCK_QUANTITY {
        return Err(BizError::ValidationFailed("数が大きすぎます".to_string()));
    }
    Ok(())
}

/// 数え直し・拒否の対象を作る（40。値は写し）
fn recovery_target(
    copy: &StockCopyRow,
    block_reason: Option<CompletionBlockReason>,
) -> CountRecoveryTarget {
    CountRecoveryTarget {
        product_code: copy.product_code.clone(),
        product_name: copy.name.clone(),
        stock_unit: copy.stock_unit,
        stock: copy.stock_quantity,
        stock_range_low: copy.stock_range_low,
        stock_range_high: copy.stock_range_high,
        block_reason,
    }
}

/// 商品のキーの一覧のうち写しが要再確認の商品の対象（取消の結果、要再確認の一覧。40）
pub(crate) fn recheck_targets(
    conn: &DbConnection,
    product_codes: &[String],
) -> Result<Vec<CountRecoveryTarget>, BizError> {
    let mut targets = Vec::new();
    for code in product_codes {
        let copy = stocktake_repo::find_stock_copy(conn, code)?.ok_or_else(product_not_found)?;
        if copy.stock_recheck {
            targets.push(recovery_target(&copy, None));
        }
    }
    Ok(targets)
}

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// 進行中の棚卸しを取得する（読み取り専用、TX不要）
///
/// UI-10-D1 / CMD-10 get_active_stocktake 用。IO層の薄いラッパー。
pub fn get_active_stocktake(conn: &DbConnection) -> Result<Option<Stocktake>, BizError> {
    Ok(stocktake_repo::find_active_stocktake(conn)?)
}

/// 最後に完了した棚卸しを取得する（読み取り専用、TX不要）。進行中なら、それより前に終えたもの。
/// 戻した棚卸しなら、初めの棚卸しより前に終えたもの
///
/// UI-10-D5 / CMD-10 get_last_completed_stocktake 用。
pub fn get_last_completed_stocktake(
    conn: &DbConnection,
) -> Result<Option<LastStocktakeSummary>, BizError> {
    let before = match stocktake_repo::find_active_stocktake(conn)? {
        Some(active) => Some(stocktake_repo::first_of_chain(conn, active.id)?.0),
        None => None,
    };
    Ok(stocktake_repo::find_last_completed_stocktake(conn, before)?)
}

/// 評価額（円。§20.5a の関数を 1 行に当て、丸めた後の総額）
fn valuation_yen(
    cost_price_centi: i64,
    quantity: i64,
    stock_unit: ProductStockUnit,
    product_name: &str,
) -> Result<i64, BizError> {
    let line = cost_line_centi(
        i128::from(cost_price_centi),
        quantity,
        price_basis_quantity(stock_unit),
        product_name,
    )?;
    cost_total_yen(&[line])
}

/// 終えた後に入った記録で、評価がいくら変わるか（35「完了」、ADR D6）。読取りで求め、保存しない
fn after_completion_diff(
    conn: &DbConnection,
    items: &[stocktake_repo::StocktakeRecordItemRow],
    base_date: &str,
) -> Result<AfterCompletionDiff, BizError> {
    let next_year = next_year_breakdown(conn, base_date)?;
    let (mut confirmed, mut recheck) = (Vec::new(), Vec::new());
    let mut confirmed_total: i128 = 0;
    for item in items {
        // 評価に使った計数を土台にするので、後で数え直しても動かない
        let movements =
            inventory_repo::list_ledger_movements_for_product(conn, &item.product_code)?;
        let at = BaseDate {
            date: base_date,
            initial_stock_included: item.initial_stock_included,
        };
        let derived = stock_ledger::derive_ledger(item.count.as_ref(), &movements, Some(at))?;
        let net = |quantity: i64| next_year.valuation_quantity(&item.product_code, quantity);
        let stock = net(derived.stock)?;
        // 今の境への答えが無い分は、引いた場合と引かない場合の幅にする
        let range = match next_year.quantity(&item.product_code, None)? {
            0 => derived.range,
            unanswered => {
                let (low, high) = derived.range.unwrap_or((derived.stock, derived.stock));
                let low = low.checked_sub(unanswered).ok_or_else(|| {
                    BizError::ValidationFailed("在庫数計算オーバーフロー".to_string())
                })?;
                Some((low, high))
            }
        };
        let (low, high) = range_ends(range);
        let (low, high) = (low.map(net).transpose()?, high.map(net).transpose()?);
        if [Some(stock), low, high]
            .into_iter()
            .flatten()
            .all(|quantity| quantity == item.valuation_quantity)
        {
            continue;
        }
        let yen = |quantity: i64| {
            valuation_yen(
                item.valuation_cost_price_centi,
                quantity,
                item.stock_unit,
                &item.product_name,
            )
        };
        let base = i128::from(yen(item.valuation_quantity)?);
        let diff =
            |quantity: i64| -> Result<i128, BizError> { Ok(i128::from(yen(quantity)?) - base) };
        let stock_diff = diff(stock)?;
        let entry = AfterCompletionDiffItem {
            product_code: item.product_code.clone(),
            product_name: item.product_name.clone(),
            stock_unit: item.stock_unit,
            valuation_quantity: item.valuation_quantity,
            stock_at_base_date: stock,
            stock_at_base_date_low: low,
            stock_at_base_date_high: high,
            valuation_diff_yen: stock_diff.to_string(),
            valuation_diff_low_yen: low.map(diff).transpose()?.map(|v| v.to_string()),
            valuation_diff_high_yen: high.map(diff).transpose()?.map(|v| v.to_string()),
        };
        if range.is_some() {
            recheck.push(entry);
        } else {
            confirmed_total += stock_diff;
            confirmed.push(entry);
        }
    }
    Ok(AfterCompletionDiff {
        confirmed,
        recheck,
        confirmed_total_yen: confirmed_total.to_string(),
    })
}

/// 棚卸し記録詳細を wire DTO として返す（65。明細は終えたときに書いた値で、進行中の棚卸しには無い）
///
/// 35-biz-stocktake-service.md「完了」/ REQ-206 / REQ-207
pub fn get_stocktake_record(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<StocktakeRecordDetail, BizError> {
    let header = stocktake_repo::find_stocktake_by_id(conn, stocktake_id)?
        .ok_or_else(|| BizError::NotFound(format!("棚卸し記録が見つかりません: {stocktake_id}")))?;
    let rows = stocktake_repo::list_stocktake_items(conn, stocktake_id)?;
    let after_completion = match &header.base_date {
        Some(base_date) => Some(after_completion_diff(conn, &rows, base_date)?),
        None => None,
    };
    let items = rows
        .into_iter()
        .map(|row| {
            let loss_cost_centi = match row.difference {
                Some(difference) if difference < 0 => Some(
                    cost_line_centi(
                        i128::from(row.valuation_cost_price_centi),
                        -difference,
                        price_basis_quantity(row.stock_unit),
                        &row.product_name,
                    )?
                    .to_string(),
                ),
                _ => None,
            };
            Ok(StocktakeRecordDetailItem {
                product_code: row.product_code,
                product_name: row.product_name,
                department_name: row.department_name,
                stock_unit: row.stock_unit,
                count_value: row.count.as_ref().map(|count| count.count_value),
                count_business_date: row.count.map(|count| count.business_date),
                difference: row.difference,
                valuation_quantity: row.valuation_quantity,
                valuation_cost_price_centi: row.valuation_cost_price_centi,
                loss_cost_centi,
                initial_stock_included: row.initial_stock_included,
                next_year_quantity: row.next_year_quantity,
            })
        })
        .collect::<Result<Vec<_>, BizError>>()?;
    let replaces = replaced_stocktake(conn, &header)?.and_then(|replaced| {
        Some(LastStocktakeSummary {
            stocktake_id: replaced.id,
            completed_at: replaced.completed_at?,
            total_cost: replaced.total_cost?,
        })
    });
    let status = match header.status.as_str() {
        "in_progress" => StocktakeStatus::InProgress,
        "completed" => StocktakeStatus::Completed,
        unexpected => {
            return Err(BizError::DatabaseError(DbError::QueryFailed(format!(
                "unexpected stocktake status: {unexpected}"
            ))))
        }
    };
    Ok(StocktakeRecordDetail {
        id: header.id,
        started_at: header.started_at,
        status,
        completed_at: header.completed_at,
        total_cost: header.total_cost,
        base_date: header.base_date,
        replaces,
        replaced_by: stocktake_repo::find_completed_replacement(conn, stocktake_id)?,
        item_count: items.len() as i64,
        items,
        after_completion,
    })
}

/// 今の数を 1 商品だけ書く（保存と「0 にする」が呼ぶ。カーソルは INSERT と同じ TX で読む。ADR D3）。
/// 直前の在庫との差（`stock_change`）は、写しが替わる前に読んで一緒に書く（35「計数の保存」）
fn insert_count(
    tx: &rusqlite::Transaction<'_>,
    product_code: &str,
    count_value: i64,
    today: &str,
) -> Result<StockCountSaveResult, BizError> {
    let before =
        stocktake_repo::find_stock_copy(tx, product_code)?.ok_or_else(product_not_found)?;
    let id = inventory_repo::insert_stock_count(
        tx,
        &NewStockCount {
            product_code: product_code.to_string(),
            count_value,
            business_date: today.to_string(),
            seen_movement_id: inventory_repo::max_movement_id(tx)?,
            stock_change: (!before.stock_recheck).then(|| count_value - before.stock_quantity),
        },
    )?;
    // これより後の記録はまだ無いので、範囲は出ない
    let stock = recompute_stock(tx, product_code)?.stock;
    Ok(StockCountSaveResult { id, stock })
}

/// 今、棚にある数を保存する（35「計数の保存」、ADR D5）。1 商品 1 TX
pub fn save_stock_count(
    conn: &mut DbConnection,
    req: &SaveStockCountRequest,
    today: &str,
) -> Result<StockCountSaveResult, BizError> {
    if req.business_date != today {
        return Err(BizError::ValidationFailed(
            "日付が変わりました。棚を見て、もう一度数を打ってください".to_string(),
        ));
    }
    validate_count_value(req.count_value)?;
    let tx = conn.transaction().map_err(DbError::from)?;
    let result = insert_count(&tx, &req.product_code, req.count_value, today)?;
    tx.commit().map_err(DbError::from)?;
    Ok(result)
}

/// 選んだ商品のうち「まだ」のものを 0 にする（1 TX。数えた商品は変えず、結果にも入れない）。
/// 戻した棚卸しに「まだ」の商品は無いので、何も変えない（35「完了」）
pub fn zero_uncounted_items(
    conn: &mut DbConnection,
    stocktake_id: i64,
    product_codes: &[String],
    today: &str,
) -> Result<Vec<StockCountSaveResult>, BizError> {
    let tx = conn.transaction().map_err(DbError::from)?;
    let stocktake = in_progress_stocktake(&tx, stocktake_id)?;
    let mut counted: HashMap<String, bool> = stocktake_repo::list_targets(&tx, &stocktake)?
        .into_iter()
        .map(|target| {
            let counted = stocktake.replaces_id.is_some() || target.counted_after_start;
            (target.product_code, counted)
        })
        .collect();
    let mut results = Vec::new();
    for code in product_codes {
        // 要求に 2 回入った商品の 2 回目には書かない
        match counted.insert(code.clone(), true) {
            Some(false) => results.push(insert_count(&tx, code, 0, today)?),
            Some(true) => {}
            None => return Err(product_not_found()),
        }
    }
    tx.commit().map_err(DbError::from)?;
    Ok(results)
}

/// 要再確認の一覧（写しが要再確認の商品。棚卸しが無いときも読める。35「読取り」）
pub fn list_recheck_products(conn: &DbConnection) -> Result<Vec<CountRecoveryTarget>, BizError> {
    recheck_targets(conn, &stocktake_repo::list_recheck_product_codes(conn)?)
}

/// 計数を 1 つ取り消す（35「計数の取り消し」）。もう取り消してあれば何もしない
pub fn cancel_stock_count(conn: &mut DbConnection, count_id: i64) -> Result<(), BizError> {
    let tx = conn.transaction().map_err(DbError::from)?;
    cancel_count_in(&tx, count_id)?;
    tx.commit().map_err(DbError::from)?;
    Ok(())
}

/// 計数を取り消したら在庫がいくつになるかを、書かずに返す（取り消す前のダイアログが使う。UI-WRITE-D12）。
/// 取り消しと同じ手順を流して TX を戻す。もう取り消してある数だけは、見せる物が無いので断る
pub fn preview_stock_count_cancel(
    conn: &mut DbConnection,
    count_id: i64,
) -> Result<CancelStock, BizError> {
    let tx = conn.transaction().map_err(DbError::from)?;
    let stock = cancel_count_in(&tx, count_id)?;
    tx.rollback().map_err(DbError::from)?;
    stock.ok_or_else(|| BizError::ValidationFailed("この記録は取り消し済みです".to_string()))
}

/// 計数の取り消しの中身。もう取り消してあれば None。書き終えるか戻すかは、TX を開いた側が決める
fn cancel_count_in(
    tx: &rusqlite::Transaction<'_>,
    count_id: i64,
) -> Result<Option<CancelStock>, BizError> {
    if stocktake_repo::is_count_valued(tx, count_id)? {
        return Err(BizError::ValidationFailed(
            "終えた棚卸しの数なので、取り消せません。今の数を打ってください".to_string(),
        ));
    }
    let canceled =
        inventory_repo::mark_stock_count_canceled(tx, count_id).map_err(|error| match error {
            DbError::NotFound => BizError::NotFound(format!("数が見つかりません: ID {count_id}")),
            error => BizError::DatabaseError(error),
        })?;
    let Some(count) = canceled else {
        return Ok(None);
    };
    let (_, stock) = recompute_for_cancel(tx, &count.product_code)?;
    let detail = serde_json::json!({
        "count_id": count_id,
        "product_code": count.product_code,
        "count_value": count.count_value,
        "business_date": count.business_date,
    });
    system_repo::insert_operation_log(
        tx,
        &NewOperationLog {
            operation_type: "stock_count_cancel".to_string(),
            summary: "数を取り消しました".to_string(),
            detail_json: Some(detail.to_string()),
        },
    )?;
    Ok(Some(stock))
}

/// TX の外で操作ログを書く（失敗は警告だけ）
fn write_log(
    conn: &DbConnection,
    operation_type: &str,
    summary: String,
    detail: serde_json::Value,
) {
    let log = NewOperationLog {
        operation_type: operation_type.to_string(),
        summary,
        detail_json: Some(detail.to_string()),
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }
}

/// 始めた時の印だけを置く（`replaces` があれば、その棚卸しを差し替える）
fn begin(conn: &mut DbConnection, replaces: Option<i64>) -> Result<Stocktake, BizError> {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let tx = conn.transaction().map_err(DbError::from)?;
    if let Some(existing) = stocktake_repo::find_active_stocktake(&tx)? {
        return Err(BizError::StocktakeInProgress(format!(
            "進行中の棚卸しがあります（{} に開始）。終えるか、やめてから操作してください",
            existing
                .started_at
                .get(..10)
                .unwrap_or(&existing.started_at)
        )));
    }
    if !stocktake_repo::any_product(&tx)? {
        return Err(BizError::ValidationFailed(
            "棚卸し対象の商品がありません".to_string(),
        ));
    }
    if let Some(id) = replaces {
        let last = stocktake_repo::find_last_completed_stocktake(&tx, None)?;
        if last.is_none_or(|last| last.stocktake_id != id) {
            return Err(BizError::ValidationFailed(
                "戻せるのは、いちばん新しく終えた棚卸しだけです".to_string(),
            ));
        }
    }
    let start_count_id = inventory_repo::max_stock_count_id(&tx)?;
    let id = stocktake_repo::insert_stocktake(&tx, &now, start_count_id, replaces)?;
    let started = in_progress_stocktake(&tx, id)?;
    tx.commit().map_err(DbError::from)?;
    Ok(started)
}

/// 棚卸しを始める（35「開始」）。商品ごとの行は作らない
pub fn start_stocktake(conn: &mut DbConnection) -> Result<Stocktake, BizError> {
    let started = begin(conn, None)?;
    write_log(
        conn,
        "stocktake_start",
        "棚卸しを開始しました".to_string(),
        serde_json::json!({ "stocktake_id": started.id }),
    );
    Ok(started)
}

/// いちばん新しく終えた棚卸しを戻す。終えた記録は変えず、差し替える棚卸しを始める（35、TD-1758）
pub fn reopen_stocktake(conn: &mut DbConnection, stocktake_id: i64) -> Result<Stocktake, BizError> {
    let started = begin(conn, Some(stocktake_id))?;
    write_log(
        conn,
        "stocktake_reopen",
        "終えた棚卸しを戻しました".to_string(),
        serde_json::json!({ "stocktake_id": started.id, "replaces_id": stocktake_id }),
    );
    Ok(started)
}

/// 進行中の棚卸しをやめる。計数は残る。戻した棚卸しなら、前に終えた記録がそのまま有効に戻る（35）
pub fn cancel_stocktake(conn: &mut DbConnection, stocktake_id: i64) -> Result<(), BizError> {
    let stocktake = in_progress_stocktake(conn, stocktake_id)?;
    stocktake_repo::delete_active_stocktake(conn, stocktake_id)?;
    write_log(
        conn,
        "stocktake_cancel",
        "棚卸しをやめました".to_string(),
        serde_json::json!({
            "stocktake_id": stocktake_id,
            "replaces_id": stocktake.replaces_id,
        }),
    );
    Ok(())
}

/// 評価の材料（数と原価）と、その数で求めた基準日の時点の在庫
struct Basis {
    count: Option<StockCountRow>,
    cost_price_centi: i64,
    derived: DerivedStock,
}

impl Basis {
    fn shown(
        &self,
        target: &StocktakeTarget,
        next_year: &NextYearBreakdown,
    ) -> Result<StocktakeBasis, BizError> {
        let code = target.product_code.as_str();
        let net = |stock: i64| next_year.valuation_quantity(code, stock);
        let quantity = net(self.derived.stock)?;
        let (low, high) = range_ends(self.derived.range);
        let yen = match self.derived.range {
            None => Some(valuation_yen(
                self.cost_price_centi,
                quantity,
                target.stock_unit,
                &target.product_name,
            )?),
            Some(_) => None,
        };
        Ok(StocktakeBasis {
            count_id: self.count.as_ref().map(|count| count.id),
            count_value: self.count.as_ref().map(|count| count.count_value),
            count_business_date: self.count.as_ref().map(|count| count.business_date.clone()),
            quantity,
            quantity_low: low.map(net).transpose()?,
            quantity_high: high.map(net).transpose()?,
            cost_price_centi: self.cost_price_centi,
            yen,
        })
    }
}

/// 戻した棚卸しの 1 商品の材料と、一覧の行（TD-1766・1768）。前と同じ数・同じ原価になる商品は、
/// 選ぶものが無いので一覧に出さない。材料が None の商品は、この棚卸しに入れない
fn choose_basis(
    target: &StocktakeTarget,
    previous: Option<Basis>,
    current: Basis,
    choice: Option<&StocktakeChangeChoice>,
    next_year: &NextYearBreakdown,
) -> Result<(Option<Basis>, Option<StocktakeChange>), BizError> {
    let count_changed = previous
        .as_ref()
        .is_none_or(|previous| previous.derived != current.derived);
    let cost_changed = previous
        .as_ref()
        .is_some_and(|previous| previous.cost_price_centi != current.cost_price_centi);
    if !count_changed && !cost_changed {
        return Ok((previous, None));
    }
    let use_current_count =
        count_changed && choice.map_or(target.counted_after_start, |c| c.use_current_count);
    // 後から登録した商品には、前の原価が無い
    let use_current_cost =
        previous.is_none() || cost_changed && choice.is_some_and(|c| c.use_current_cost);
    let mut change = StocktakeChange {
        product_code: target.product_code.clone(),
        product_name: target.product_name.clone(),
        stock_unit: target.stock_unit,
        previous: match &previous {
            Some(previous) => Some(previous.shown(target, next_year)?),
            None => None,
        },
        current: current.shown(target, next_year)?,
        use_current_count,
        use_current_cost,
        yen: None,
    };
    let used = match previous {
        None => use_current_count.then_some(current),
        Some(previous) => {
            let cost_price_centi = if use_current_cost {
                current.cost_price_centi
            } else {
                previous.cost_price_centi
            };
            let count = if use_current_count { current } else { previous };
            Some(Basis {
                cost_price_centi,
                ..count
            })
        }
    };
    if let Some(used) = &used {
        change.yen = used.shown(target, next_year)?.yen;
    }
    Ok((used, Some(change)))
}

/// 差は、この棚卸しで数えた数を、初めに始める前の計数から求めた帳簿と比べる（打ち直す前の数とは比べない）。
/// 始める前の数か、数が無ければ None
fn difference_from_start(
    conn: &DbConnection,
    product_code: &str,
    count: Option<&StockCountRow>,
    movements: &[LedgerMovementRow],
    first_count_id: i64,
) -> Result<Option<i64>, BizError> {
    let Some(count) = count.filter(|count| count.id > first_count_id) else {
        return Ok(None);
    };
    let before = inventory_repo::find_latest_stock_count(conn, product_code, Some(first_count_id))?;
    stock_ledger::difference(count, before.as_ref(), movements).map(Some)
}

/// 廃番で在庫 0 の商品は、数えなくても終えられる
fn may_skip_count(target: &StocktakeTarget) -> bool {
    target.is_discontinued && target.stock_quantity == 0
}

/// 進行中の棚卸しの全商品を、商品名の順で返す（35「読取り」）。数は、選びを変えずに終えたときに使うもの
pub fn read_stocktake_board(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<Vec<StocktakeBoardItem>, BizError> {
    let stocktake = in_progress_stocktake(conn, stocktake_id)?;
    let reopened = stocktake.replaces_id.is_some();
    let (_, first_count_id) = stocktake_repo::first_of_chain(conn, stocktake_id)?;
    let mut last: HashMap<String, i64> = match get_last_completed_stocktake(conn)? {
        Some(last) => stocktake_repo::list_stocktake_items(conn, last.stocktake_id)?
            .into_iter()
            .map(|item| (item.product_code, item.valuation_quantity))
            .collect(),
        None => HashMap::new(),
    };
    let mut items = Vec::new();
    // ponytail: 商品ごとに入出庫と始める前の計数を読む。4,000 商品で遅ければ、まとめて読む
    for target in stocktake_repo::list_targets(conn, &stocktake)? {
        let code = target.product_code.as_str();
        let movements = inventory_repo::list_ledger_movements_for_product(conn, code)?;
        let uncounted = !reopened && !target.counted_after_start && !may_skip_count(&target);
        let used = if reopened && !target.counted_after_start {
            target.previous.and_then(|previous| previous.count)
        } else {
            target.latest
        };
        let recheck = stock_ledger::derive_ledger(used.as_ref(), &movements, None)?
            .range
            .is_some();
        let count = used.filter(|count| count.id > first_count_id);
        let difference =
            difference_from_start(conn, code, count.as_ref(), &movements, first_count_id)?;
        items.push(StocktakeBoardItem {
            previous_quantity: last.remove(code),
            product_code: target.product_code,
            count_value: count.as_ref().map(|count| count.count_value),
            count_date: count.map(|count| count.business_date),
            difference,
            uncounted,
            recheck,
        });
    }
    Ok(items)
}

/// 評価する 1 商品（終えるときに書く明細と、完了を止める理由）
struct Valued {
    item: NewStocktakeItem,
    product_name: String,
    stock_unit: ProductStockUnit,
    blocks: Vec<CompletionBlockReason>,
}

/// 評価額の合計（§20.5a の後に安全な整数の範囲）
fn total_of(items: &[Valued]) -> Result<i64, BizError> {
    let lines = items
        .iter()
        .map(
            |Valued {
                 item,
                 product_name,
                 stock_unit,
                 ..
             }| {
                cost_line_centi(
                    i128::from(item.valuation_cost_price_centi),
                    item.valuation_quantity,
                    price_basis_quantity(*stock_unit),
                    product_name,
                )
            },
        )
        .collect::<Result<Vec<_>, _>>()?;
    check_safe_integer(i128::from(cost_total_yen(&lines)?), "合計金額")
}

/// 終えるときの評価の全部と、終える前に見せる一覧（35「完了」）。読取りと完了の両方がこれを使う（何も書かない）
fn evaluate(
    conn: &DbConnection,
    stocktake: &Stocktake,
    base_date: &str,
    initial_stock_choices: &HashMap<String, bool>,
    choices: &[StocktakeChangeChoice],
) -> Result<(Vec<Valued>, CompletionPreview), BizError> {
    let reopened = stocktake.replaces_id.is_some();
    let next_year = next_year_breakdown(conn, base_date)?;
    let (_, first_count_id) = stocktake_repo::first_of_chain(conn, stocktake.id)?;
    let choices: HashMap<&str, &StocktakeChangeChoice> = choices
        .iter()
        .map(|choice| (choice.product_code.as_str(), choice))
        .collect();
    let (mut items, mut clamped, mut changes) = (Vec::new(), Vec::new(), Vec::new());
    for target in stocktake_repo::list_targets(conn, stocktake)? {
        let code = target.product_code.as_str();
        let movements = inventory_repo::list_ledger_movements_for_product(conn, code)?;
        let (initial_after_base, initial_stock_included) =
            initial_stock_choice(&movements, base_date, &target, initial_stock_choices);
        let at = BaseDate {
            date: base_date,
            initial_stock_included,
        };
        let basis = |count: Option<StockCountRow>, cost_price_centi: i64| {
            let derived = stock_ledger::derive_ledger(count.as_ref(), &movements, Some(at))?;
            Ok::<_, BizError>(Basis {
                count,
                cost_price_centi,
                derived,
            })
        };
        let mut used = basis(target.latest.clone(), target.current_cost_price_centi)?;
        if reopened {
            let previous = match &target.previous {
                Some(previous) => Some(basis(previous.count.clone(), previous.cost_price_centi)?),
                None => None,
            };
            let current = used.derived;
            let (chosen, change) = choose_basis(
                &target,
                previous,
                used,
                choices.get(code).copied(),
                &next_year,
            )?;
            changes.extend(change);
            match chosen {
                Some(chosen) => used = chosen,
                None => continue,
            }
            // 戻した後に数え直しても基準日の在庫が同じなら、数は選ばせない。明細には、数え直した計数を残す
            if target.counted_after_start && used.derived == current {
                used.count = target.latest.clone();
            }
        }

        let next_year_quantity = next_year.quantity(code, Some(true))?;
        if next_year_quantity > 0 && used.derived.stock < next_year_quantity {
            clamped.push(NextYearClampedItem {
                product_code: target.product_code.clone(),
                product_name: target.product_name.clone(),
                stock_unit: target.stock_unit,
                stock_at_base_date: used.derived.stock,
                next_year_quantity,
            });
        }
        let difference =
            difference_from_start(conn, code, used.count.as_ref(), &movements, first_count_id)?;
        // 戻した棚卸しで前に評価した商品は、数えてある。後から登録した商品を入れるには、数が要る
        let uncounted = if reopened {
            target.previous.is_none() && used.count.is_none()
        } else {
            !target.counted_after_start
        };
        let mut blocks = Vec::new();
        if used.derived.range.is_some() {
            blocks.push(CompletionBlockReason::Recheck);
        }
        if uncounted && !may_skip_count(&target) {
            blocks.push(CompletionBlockReason::Uncounted);
        }
        // 登録日が基準日より後の初期在庫（計数の有無に依らない）は店の選択が要る（TD-934）
        if initial_after_base && initial_stock_included.is_none() {
            blocks.push(CompletionBlockReason::InitialStockAfterBaseDate);
        }
        items.push(Valued {
            item: NewStocktakeItem {
                count_id: used.count.map(|count| count.id),
                difference,
                valuation_quantity: next_year.valuation_quantity(code, used.derived.stock)?,
                valuation_cost_price_centi: used.cost_price_centi,
                initial_stock_included,
                next_year_quantity,
                product_code: target.product_code,
            },
            product_name: target.product_name,
            stock_unit: target.stock_unit,
            blocks,
        });
    }
    let blocked = items.iter().any(|valued| !valued.blocks.is_empty())
        || next_year.candidates.iter().any(|c| c.next_year.is_none());
    let preview = CompletionPreview {
        stocktake_id: stocktake.id,
        base_date: base_date.to_string(),
        total_cost: if blocked {
            None
        } else {
            Some(total_of(&items)?)
        },
        candidates: next_year.candidates,
        clamped,
        unassigned: next_year.unassigned,
        cutoff_exists: next_year.cutoff_exists,
        changes,
    };
    Ok((items, preview))
}

/// 終える前に見せる一覧（35 §20.4a。何も書かない）。完了を止める理由があっても返す
pub fn preview_completion(
    conn: &DbConnection,
    stocktake_id: i64,
    base_date: &str,
    initial_stock_choices: &HashMap<String, bool>,
    choices: &[StocktakeChangeChoice],
    today: &str,
) -> Result<CompletionPreview, BizError> {
    let stocktake = in_progress_stocktake(conn, stocktake_id)?;
    validate_base_date(conn, base_date, &stocktake, today)?;
    let (_, preview) = evaluate(conn, &stocktake, base_date, initial_stock_choices, choices)?;
    Ok(preview)
}

/// 棚卸しを完了する（35「完了」、ADR D6）。理由を全部調べてから拒み（何も書かない）、通れば、見せた一覧が
/// 今と同じかを確かめてから（違えば `confirmation_changed` で拒む）、評価を固定する。在庫を動かさない
pub fn complete_stocktake(
    conn: &mut DbConnection,
    req: &CompleteStocktakeRequest,
) -> Result<StocktakeResult, BizError> {
    let base_date = req.base_date.as_str();
    let tx = conn.transaction().map_err(DbError::from)?;
    let stocktake = in_progress_stocktake(&tx, req.stocktake_id)?;
    validate_base_date(&tx, base_date, &stocktake, &req.today)?;
    let choices: Vec<StocktakeChangeChoice> = req
        .shown
        .changes
        .iter()
        .map(|change| StocktakeChangeChoice {
            product_code: change.product_code.clone(),
            use_current_count: change.use_current_count,
            use_current_cost: change.use_current_cost,
        })
        .collect();
    let (items, preview) = evaluate(
        &tx,
        &stocktake,
        base_date,
        &req.initial_stock_choices,
        &choices,
    )?;

    // 1. 拒否の理由を全部集める
    let mut targets = Vec::new();
    for Valued { item, blocks, .. } in &items {
        for block in blocks {
            let copy = stocktake_repo::find_stock_copy(&tx, &item.product_code)?
                .ok_or_else(product_not_found)?;
            targets.push(recovery_target(&copy, Some(*block)));
        }
    }
    if !targets.is_empty() {
        return Err(BizError::StocktakeGuard {
            message: COMPLETION_BLOCKED_MESSAGE.to_string(),
            recovery: Box::new(StocktakeRecovery {
                code: StocktakeRecoveryCode::CompletionBlocked,
                targets,
            }),
        });
    }

    // 2. 見せた一覧が今と同じか。今の境への答えが無い仕入れがあれば合計が無く、ここで断る
    let total_cost = match preview.total_cost {
        Some(total_cost) if preview == req.shown => total_cost,
        _ => {
            return Err(BizError::StocktakeGuard {
                message: CONFIRMATION_CHANGED_MESSAGE.to_string(),
                recovery: Box::new(StocktakeRecovery {
                    code: StocktakeRecoveryCode::ConfirmationChanged,
                    targets: Vec::new(),
                }),
            })
        }
    };

    // 3. 明細
    for Valued { item, .. } in &items {
        stocktake_repo::insert_stocktake_item(&tx, req.stocktake_id, item)?;
    }
    // 4. header（完了日は CMD が渡す今日）
    let completed_at = format!("{}T{}", req.today, chrono::Local::now().format("%H:%M:%S"));
    stocktake_repo::complete_stocktake(
        &tx,
        req.stocktake_id,
        total_cost,
        &completed_at,
        base_date,
    )?;
    tx.commit().map_err(DbError::from)?;

    // 5. TX外: 操作ログ（差異の件数は差異が null でなく 0 でない明細の数）
    let total_items = items.len();
    let differences = items
        .iter()
        .filter(|valued| {
            valued
                .item
                .difference
                .is_some_and(|difference| difference != 0)
        })
        .count();
    write_log(
        conn,
        "stocktake_complete",
        format!("棚卸しを確定しました（差異: {differences}件、仕入原価総額: ¥{total_cost}）"),
        serde_json::json!({
            "stocktake_id": req.stocktake_id,
            "total_cost": total_cost,
            "total_items": total_items,
            "difference_count": differences,
        }),
    );

    // 6. TX外: 整合性チェック自動実行（D-2統合）
    let integrity_result = match crate::biz::integrity_service::run_integrity_check(conn) {
        Ok(result) => Some(result),
        Err(e) => {
            tracing::warn!(error = %e, "整合性チェックに失敗");
            None
        }
    };

    Ok(StocktakeResult {
        total_cost,
        total_items,
        integrity_result,
    })
}

/// 仕入れの明細の「翌年／年内」の答えを替える（終える前の一覧から。35 §20.4a）。取り消した仕入れと、
/// 聞いた境が問屋の今の境でない答えは断る。終えた棚卸しの額は変わらず、記録の詳細に差として出る
pub fn set_receiving_item_year(
    conn: &DbConnection,
    receiving_item_id: i64,
    answer: &YearAnswer,
) -> Result<(), BizError> {
    let updated = stocktake_repo::update_receiving_item_year(
        conn,
        receiving_item_id,
        &answer.cutoff,
        answer.next_year,
    )?;
    if updated {
        Ok(())
    } else {
        Err(BizError::ValidationFailed(
            "仕入れが取り消されたか、問屋の締めの日が変わりました。一覧を開き直してください"
                .to_string(),
        ))
    }
}

/// 終える前に見せた一覧のとおりに終える（ほかの module の試験も使う）
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// 見せた一覧 `shown` のまま送る完了の要求
    pub(crate) fn request(
        today: &str,
        choices: &HashMap<String, bool>,
        shown: CompletionPreview,
    ) -> CompleteStocktakeRequest {
        CompleteStocktakeRequest {
            stocktake_id: shown.stocktake_id,
            today: today.to_string(),
            base_date: shown.base_date.clone(),
            initial_stock_choices: choices.clone(),
            shown,
        }
    }

    /// 一覧を読み、そのまま終える。一覧を読めない要求も、終える関数が自分で断る
    pub(crate) fn complete_as_shown(
        conn: &mut DbConnection,
        stocktake_id: i64,
        base_date: &str,
        today: &str,
    ) -> Result<StocktakeResult, BizError> {
        let choices = HashMap::new();
        let shown = preview_completion(conn, stocktake_id, base_date, &choices, &[], today)
            .unwrap_or_else(|_| CompletionPreview {
                stocktake_id,
                base_date: base_date.to_string(),
                ..Default::default()
            });
        complete_stocktake(conn, &request(today, &choices, shown))
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{complete_as_shown, request};
    use super::*;
    use crate::db::init_database;
    use crate::db::product_repo::{self, NewProduct};

    /// 計数の日付・完了の今日（D）と前後の日
    const D: &str = "2026-10-15";
    const D1: &str = "2026-10-14";
    const D2: &str = "2026-10-13";
    const D_NEXT: &str = "2026-10-16";

    /// 日付 `date` を今日とする画面からの保存
    fn save(
        conn: &mut DbConnection,
        code: &str,
        value: i64,
        date: &str,
    ) -> Result<StockCountSaveResult, BizError> {
        save_as_of(conn, code, value, date, date)
    }

    fn save_as_of(
        conn: &mut DbConnection,
        code: &str,
        value: i64,
        date: &str,
        today: &str,
    ) -> Result<StockCountSaveResult, BizError> {
        save_stock_count(
            conn,
            &SaveStockCountRequest {
                product_code: code.to_string(),
                count_value: value,
                business_date: date.to_string(),
            },
            today,
        )
    }

    /// 業務日 `date` の振替の movement を入れ（負の数は減る側。計数との前後は日付で決まる）、写しも求め直して id を返す
    fn transfer(conn: &mut DbConnection, code: &str, quantity: i64, date: &str) -> i64 {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 reference_type, reference_id, created_at, business_date)
             VALUES (?1, 'transfer', ?2, 0, 'transfer_record', 1, ?3 || 'T12:00:00', ?3)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        recompute(conn, code);
        id
    }

    fn recompute(conn: &mut DbConnection, code: &str) {
        let tx = conn.transaction().unwrap();
        recompute_stock(&tx, code).unwrap();
        tx.commit().unwrap();
    }

    fn table_rows(conn: &DbConnection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    fn count_rows(conn: &DbConnection) -> i64 {
        table_rows(conn, "stock_counts")
    }

    fn copy(conn: &DbConnection, code: &str) -> (i64, bool, Option<i64>, Option<i64>) {
        conn.query_row(
            "SELECT stock_quantity, stock_recheck, stock_range_low, stock_range_high
             FROM products WHERE product_code = ?1",
            [code],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
    }

    fn guard(result: Result<StocktakeResult, BizError>) -> StocktakeRecovery {
        match result {
            Err(BizError::StocktakeGuard { message, recovery }) => {
                assert_eq!(message, COMPLETION_BLOCKED_MESSAGE);
                assert_eq!(recovery.code, StocktakeRecoveryCode::CompletionBlocked);
                *recovery
            }
            other => panic!("StocktakeGuard を期待: {other:?}"),
        }
    }

    /// 完了を止めた商品と理由
    fn blocked(result: Result<StocktakeResult, BizError>) -> Vec<(String, CompletionBlockReason)> {
        guard(result)
            .targets
            .into_iter()
            .map(|target| (target.product_code, target.block_reason.unwrap()))
            .collect()
    }

    fn uncounted(codes: &[&str]) -> Vec<(String, CompletionBlockReason)> {
        codes
            .iter()
            .map(|code| (code.to_string(), CompletionBlockReason::Uncounted))
            .collect()
    }

    /// 見せた一覧が古いので断り、何も書いていない
    fn assert_stale(
        conn: &DbConnection,
        stocktake_id: i64,
        result: Result<StocktakeResult, BizError>,
    ) {
        match result {
            Err(BizError::StocktakeGuard { message, recovery }) => {
                assert_eq!(message, CONFIRMATION_CHANGED_MESSAGE);
                assert_eq!(
                    *recovery,
                    StocktakeRecovery {
                        code: StocktakeRecoveryCode::ConfirmationChanged,
                        targets: vec![],
                    }
                );
            }
            other => panic!("confirmation_changed を期待: {other:?}"),
        }
        assert_nothing_written(conn, stocktake_id);
    }

    fn complete(conn: &mut DbConnection, stocktake_id: i64) -> Result<StocktakeResult, BizError> {
        complete_as_shown(conn, stocktake_id, D, D)
    }

    fn setup_test_db() -> (tempfile::TempDir, DbConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        (dir, conn)
    }

    fn seed_product(conn: &DbConnection, product_code: &str, stock_quantity: i64) {
        seed_product_custom(conn, product_code, false, stock_quantity, 300);
    }

    fn create_stocktake(conn: &DbConnection, status: &str) -> i64 {
        conn.execute(
            "INSERT INTO stocktakes (started_at, start_count_id, status)
             VALUES ('2026-10-01T09:00:00', 0, ?1)",
            rusqlite::params![status],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    // ===== UI-10 T-R3: 新規 BIZ 薄ラッパー =====

    #[test]
    fn test_get_active_stocktake_req205_passes_through_repo_result() {
        // REQ-205: 棚卸し（BIZ get_active_stocktake は IO 結果を加工せず返す）
        let (_dir, conn) = setup_test_db();
        let st_id = create_stocktake(&conn, "in_progress");

        let result = get_active_stocktake(&conn).unwrap();

        let stocktake = result.expect("進行中棚卸しが返るべき");
        assert_eq!(stocktake.id, st_id);
        assert_eq!(stocktake.status, "in_progress");
    }

    #[test]
    fn test_get_active_stocktake_req205_converts_db_error_to_biz_error() {
        // REQ-205: 棚卸し（BIZ get_active_stocktake は DbError を BizError::DatabaseError に変換）
        let (_dir, conn) = setup_test_db();
        conn.execute("DROP TABLE stocktakes", []).unwrap();

        let result = get_active_stocktake(&conn);

        assert!(matches!(result, Err(BizError::DatabaseError(_))));
    }

    #[test]
    fn test_get_last_completed_stocktake_req205_passes_through_none() {
        // REQ-205: 棚卸し（BIZ get_last_completed_stocktake は完了済みなしを None で返す）
        let (_dir, conn) = setup_test_db();

        let result = get_last_completed_stocktake(&conn).unwrap();

        assert!(result.is_none());
    }

    #[test]
    fn test_get_last_completed_stocktake_req205_converts_db_error_to_biz_error() {
        // REQ-205: 棚卸し（BIZ get_last_completed_stocktake は DbError を BizError::DatabaseError に変換）
        let (_dir, conn) = setup_test_db();
        conn.execute("DROP TABLE stocktakes", []).unwrap();

        let result = get_last_completed_stocktake(&conn);

        assert!(matches!(result, Err(BizError::DatabaseError(_))));
    }

    // ===== 計数の保存のテスト =====

    // テストヘルパー: カスタム商品seed
    // テストヘルパー: カスタム商品seed
    fn seed_product_custom(
        conn: &DbConnection,
        product_code: &str,
        is_discontinued: bool,
        stock_quantity: i64,
        cost_price_centi: i64,
    ) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: None,
            name: format!("商品{}", product_code),
            department_id: 1,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity,
            stock_unit: "pcs".to_string(),
            is_discontinued,
        };
        product_repo::insert_product(conn, &product).unwrap();
        // 写しは記録から求め直すので、同じ値の初期在庫の movement も入れる（Matrix T3）
        if stock_quantity != 0 {
            crate::db::test_support::insert_initial_stock_movement(
                conn,
                product_code,
                stock_quantity,
                stock_quantity,
            );
        }
    }

    // テストヘルパー: 在庫単位を指定する商品seed（評価額の基準数量 SPEC-STK-VAL-D1）
    // テストヘルパー: 在庫単位を指定する商品seed（評価額の基準数量 SPEC-STK-VAL-D1）
    fn seed_product_with_unit(
        conn: &DbConnection,
        product_code: &str,
        stock_unit: &str,
        stock_quantity: i64,
        cost_price_centi: i64,
    ) {
        seed_product_custom(conn, product_code, false, stock_quantity, cost_price_centi);
        conn.execute(
            "UPDATE products SET stock_unit = ?1 WHERE product_code = ?2",
            rusqlite::params![stock_unit, product_code],
        )
        .unwrap();
    }

    // ===== start_stocktake テスト =====

    #[test]
    fn test_start_stocktake_req205_normal() {
        // REQ-205 / 35「開始」: 始めた時の印（それまでの計数の最大の ID）だけを置き、商品ごとの行は作らない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "SS-001", 10);
        seed_product_custom(&conn, "SS-002", true, 0, 100);
        let counted = save(&mut conn, "SS-001", 10, D).unwrap().id;

        let started = start_stocktake(&mut conn).unwrap();
        assert_eq!(
            (started.status.as_str(), started.start_count_id),
            ("in_progress", counted)
        );
        assert_eq!((started.replaces_id, started.total_cost), (None, None));
        assert_eq!(table_rows(&conn, "stocktake_items"), 0);
        assert_eq!(count_rows(&conn), 1, "自動の 0 で埋めない");
    }

    #[test]
    fn test_start_stocktake_req205_already_in_progress() {
        // REQ-205: 棚卸し（棚卸し開始 — 進行中あり → StocktakeInProgress）
        // BIZ-06 §20.3: 進行中あり → StocktakeInProgress
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "SAI-001", 10);

        start_stocktake(&mut conn).unwrap(); // 1回目
        let result = start_stocktake(&mut conn); // 2回目
        assert!(matches!(result, Err(BizError::StocktakeInProgress(_))));
    }

    #[test]
    fn test_start_stocktake_req205_no_eligible() {
        // REQ-205: 棚卸し（棚卸し開始 — 商品0件 → ValidationFailed）
        // BIZ-06 §20.3: 商品0件 → ValidationFailed
        let (_dir, mut conn) = setup_test_db();
        let result = start_stocktake(&mut conn);
        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_start_stocktake_req205_operation_log() {
        // REQ-205 / 35「操作ログ」: 始める・戻す・やめるの種類と、detail の key ちょうど
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "SOL-001", true, 0, 100);
        let first = start(&mut conn);
        complete(&mut conn, first).unwrap();
        let second = reopen_stocktake(&mut conn, first).unwrap().id;
        cancel_stocktake(&mut conn, second).unwrap();

        let logs: Vec<(String, serde_json::Value)> = conn
            .prepare(
                "SELECT operation_type, detail_json FROM operation_logs
                 WHERE operation_type LIKE 'stocktake_%' AND operation_type != 'stocktake_complete'
                 ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    serde_json::from_str(&row.get::<_, String>(1)?).unwrap(),
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let replacing = serde_json::json!({ "stocktake_id": second, "replaces_id": first });
        assert_eq!(
            logs,
            [
                (
                    "stocktake_start".to_string(),
                    serde_json::json!({ "stocktake_id": first })
                ),
                ("stocktake_reopen".to_string(), replacing.clone()),
                ("stocktake_cancel".to_string(), replacing),
            ]
        );
    }

    // テストヘルパー: 始めて、商品ごとに日付 D で数える
    fn start_and_count_all(
        conn: &mut DbConnection,
        counts: &[(&str, i64)], // [(product_code, count_value)]
    ) -> i64 {
        let stocktake_id = start(conn);
        for (code, count) in counts {
            save(conn, code, *count, D).unwrap();
        }
        stocktake_id
    }

    /// 開始して、開始日を完了日（D）の年に揃える。実時計の開始日のままだと、年が変わると基準日の下限
    /// （開始日の前年の 12/31）が D より後になる（D-167、packet AC6）
    fn start(conn: &mut DbConnection) -> i64 {
        start_on(conn, "2026-10-01T09:00:00")
    }

    fn start_on(conn: &mut DbConnection, started_at: &str) -> i64 {
        let stocktake_id = start_stocktake(conn).unwrap().id;
        conn.execute(
            "UPDATE stocktakes SET started_at = ?1 WHERE id = ?2",
            rusqlite::params![started_at, stocktake_id],
        )
        .unwrap();
        stocktake_id
    }

    // ===== complete_stocktake テスト =====

    #[test]
    fn test_complete_req205_not_found() {
        // REQ-205: 棚卸し（確定 — 存在しないID → NotFound）
        // BIZ-06 §20.5: 存在しないID → NotFound
        let (_dir, mut conn) = setup_test_db();
        let result = complete(&mut conn, 9999);
        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    #[test]
    fn test_complete_req205_already_completed() {
        // REQ-205: 棚卸し（確定 — 完了済みへの二重確定 → StocktakeNotInProgress）
        // BIZ-06 §20.5: 完了済み → StocktakeNotInProgress
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "CAC-001", 10);
        let st_id = start_and_count_all(&mut conn, &[("CAC-001", 10)]);

        complete(&mut conn, st_id).unwrap(); // 1回目

        let result = complete(&mut conn, st_id); // 2回目
        assert!(matches!(result, Err(BizError::StocktakeNotInProgress(_))));
    }

    #[test]
    fn test_complete_req205_total_cost_multiple_products() {
        // REQ-205: 棚卸し（確定 — 複数商品のtotal_cost計算）
        // BIZ-06 §20.5: 複数商品のtotal_cost計算
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "TC-001", false, 10, 50_000);
        seed_product_custom(&conn, "TC-002", false, 5, 100_000);
        let st_id = start_and_count_all(&mut conn, &[("TC-001", 3), ("TC-002", 2)]);

        let result = complete(&mut conn, st_id).unwrap();
        // 500 円*3 + 1000 円*2 = 3500（原価は 1/100 円の 50000・100000）
        assert_eq!(result.total_cost, 3500);
    }

    #[test]
    fn test_complete_req205_total_cost_overflow() {
        // REQ-205: 棚卸し（確定 — total_costオーバーフロー → ValidationFailed）
        // BIZ-06 §20.5: オーバーフロー → ValidationFailed。原価は 1/100 円として読み、
        // 円の合計が i64 を越える条件を数量の × 100 で保つ（Matrix T2b）
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "OV-001", false, 10, i64::MAX / 2 + 1);
        let st_id = start_and_count_all(&mut conn, &[("OV-001", 200)]);

        let result = complete(&mut conn, st_id);
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref msg)) if msg.contains("オーバーフロー")),
            "オーバーフローでValidationFailed: {:?}",
            result
        );
    }

    // ===== 評価額の計算（35 §20.5a SPEC-STK-VAL-D1〜D6） =====

    fn is_overflow<T: std::fmt::Debug>(result: &Result<T, BizError>) -> bool {
        matches!(result, Err(BizError::ValidationFailed(msg)) if msg.contains("オーバーフロー"))
    }

    fn stocktake_header(conn: &DbConnection, st_id: i64) -> (String, Option<i64>) {
        conn.query_row(
            "SELECT status, total_cost FROM stocktakes WHERE id = ?1",
            rusqlite::params![st_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn test_complete_req205_total_cost_length_product_per_meter() {
        // REQ-205 / SPEC-STK-VAL-D1・D4 / §20.5 ステップ 5c-d・8: 長さ商品の原価は 1 m あたり
        let (_dir, mut conn) = setup_test_db();
        seed_product_with_unit(&conn, "LEN-001", "m", 200, 38_500);
        seed_product_with_unit(&conn, "PCS-001", "pcs", 5, 30_000);
        let st_id = start_and_count_all(&mut conn, &[("LEN-001", 153), ("PCS-001", 5)]);

        let result = complete(&mut conn, st_id).unwrap();
        // 385 円 × 1.53 = 589.05、300 円 × 5 = 1500、合計 2089.05 → 2089
        assert_eq!(result.total_cost, 2089);
        assert_eq!(stocktake_header(&conn, st_id).1, Some(2089));

        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs
                 WHERE operation_type = 'stocktake_complete' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        assert_eq!(detail["total_cost"], 2089);

        let valuation: i64 = conn
            .query_row(
                "SELECT valuation_cost_price_centi FROM stocktake_items
                 WHERE stocktake_id = ?1 AND product_code = 'LEN-001'",
                rusqlite::params![st_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            valuation, 38_500,
            "valuation_cost_price_centi は基準数量あたりの原価のまま"
        );
    }

    #[test]
    fn test_complete_req205_total_cost_rounds_half_up_at_yen() {
        // REQ-205 / SPEC-STK-VAL-D4: 保存値の総額は円未満を四捨五入（0.50 円 → 1、0.49 円 → 0）
        for (counted, expected) in [(50, 1), (49, 0)] {
            let (_dir, mut conn) = setup_test_db();
            seed_product_with_unit(&conn, "LEN-001", "m", 100, 100); // 1 m あたり 1 円
            let st_id = start_and_count_all(&mut conn, &[("LEN-001", counted)]);

            let result = complete(&mut conn, st_id).unwrap();
            assert_eq!(result.total_cost, expected, "実カウント {counted} cm");
            assert_eq!(stocktake_header(&conn, st_id).1, Some(expected));
        }
    }

    #[test]
    fn test_complete_req205_negative_cost_rolls_back() {
        // REQ-205 / SPEC-STK-VAL-D5: 負の原価は確定を止め、header・明細・在庫を変えない
        let (_dir, mut conn) = setup_test_db();
        seed_product_with_unit(&conn, "NG-001", "pcs", 10, 300);
        seed_product_with_unit(&conn, "NG-002", "pcs", 10, 300);
        let st_id = start_and_count_all(&mut conn, &[("NG-001", 7), ("NG-002", 7)]);
        conn.execute(
            "UPDATE products SET cost_price_centi = -1 WHERE product_code = 'NG-002'",
            [],
        )
        .unwrap();

        let result = complete(&mut conn, st_id);
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref msg)) if msg.contains("（商品NG-002）")),
            "負の原価は ValidationFailed（商品名入り）: {:?}",
            result
        );

        assert_eq!(
            stocktake_header(&conn, st_id),
            ("in_progress".to_string(), None)
        );
        let valued: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stocktake_items
                 WHERE stocktake_id = ?1 AND valuation_cost_price_centi IS NOT NULL",
                rusqlite::params![st_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            valued, 0,
            "明細の valuation_cost_price_centi は NULL のまま"
        );
        let stocks: Vec<i64> = conn
            .prepare("SELECT stock_quantity FROM products ORDER BY product_code")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // 計数 7 の保存が写しを 7 に求め直す（ADR D5）。拒否で写しが変わらない（期待を変える。Matrix T2）
        assert_eq!(stocks, vec![7, 7], "在庫は確定前のまま");
    }

    #[test]
    fn test_complete_req205_total_cost_yen_overflow() {
        // REQ-205 / SPEC-STK-VAL-D5: i128 の合計は収まるが円額が i64 を越える → ValidationFailed。
        // 原価は 1/100 円として読み、数量を × 100 にして条件を保つ（Matrix T2b）
        let (_dir, mut conn) = setup_test_db();
        seed_product_with_unit(&conn, "YO-001", "pcs", 1, i64::MAX / 2 + 1);
        seed_product_with_unit(&conn, "YO-002", "pcs", 1, i64::MAX / 2 + 1);
        let st_id = start_and_count_all(&mut conn, &[("YO-001", 100), ("YO-002", 100)]);

        let result = complete(&mut conn, st_id);
        assert!(is_overflow(&result), "円額の桁あふれ: {:?}", result);
        assert_eq!(stocktake_header(&conn, st_id).0, "in_progress");
    }

    #[test]
    fn test_complete_req205_operation_log() {
        // REQ-205 / 35「操作ログ」（期待を変える。Matrix K8・T2）: summary の差異の件数は差異のある明細の数、
        // detail の key は stocktake_id・total_cost・total_items・difference_count の 4 つちょうど
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "OL-001", 10);
        seed_product(&conn, "OL-002", 5);
        let st_id = start_and_count_all(&mut conn, &[("OL-001", 8), ("OL-002", 5)]);

        complete(&mut conn, st_id).unwrap();

        let (op_type, summary, detail): (String, String, Option<String>) = conn
            .query_row(
                "SELECT operation_type, summary, detail_json FROM operation_logs
                 WHERE operation_type = 'stocktake_complete' ORDER BY id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(op_type, "stocktake_complete");
        assert!(summary.contains("差異: 1件"), "{summary}");
        let detail: serde_json::Value = serde_json::from_str(&detail.unwrap()).unwrap();
        let mut keys: Vec<&String> = detail.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "difference_count",
                "stocktake_id",
                "total_cost",
                "total_items"
            ]
        );
        assert_eq!(detail["stocktake_id"], st_id);
        assert_eq!(detail["difference_count"], 1);
    }

    // ===== D-2統合テスト =====

    #[test]
    fn test_complete_stocktake_req205_includes_integrity_result() {
        // REQ-205: 棚卸し（確定 — IntegrityResult が返る）
        // BIZ-06 D-2: 確定後に IntegrityResult が返る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "D2-001", 10);
        let st_id = start_and_count_all(&mut conn, &[("D2-001", 10)]);

        let result = complete(&mut conn, st_id).unwrap();

        assert!(
            result.integrity_result.is_some(),
            "D-2: integrity_result が返るべき"
        );
        let ir = result.integrity_result.unwrap();
        assert!(ir.checked_count > 0, "checked_count > 0");
    }

    #[test]
    fn test_get_stocktake_record_req206_not_found_message() {
        let (_dir, conn) = setup_test_db();

        let result = get_stocktake_record(&conn, 99_999);

        assert!(matches!(
            result,
            Err(BizError::NotFound(message)) if message.contains("棚卸し記録が見つかりません")
        ));
    }

    #[test]
    fn test_get_stocktake_record_req206_status_enum_and_fail_fast() {
        let (_dir, conn) = setup_test_db();
        let in_progress_id = create_stocktake(&conn, "in_progress");
        let completed_id = create_stocktake(&conn, "completed");

        let in_progress = get_stocktake_record(&conn, in_progress_id).unwrap();
        let completed = get_stocktake_record(&conn, completed_id).unwrap();
        assert_eq!(in_progress.status, StocktakeStatus::InProgress);
        assert_eq!(completed.status, StocktakeStatus::Completed);

        conn.execute_batch("PRAGMA ignore_check_constraints = ON;")
            .unwrap();
        let invalid_id = create_stocktake(&conn, "unexpected");
        let result = get_stocktake_record(&conn, invalid_id);
        assert!(matches!(result, Err(BizError::DatabaseError(_))));
    }

    // =====================================================================
    // 計数の保存と読取り（ADR D5、35）
    // =====================================================================

    #[test]
    fn test_save_stock_count_req205_latest_count_wins() {
        // REQ-205 / SPEC-STK-CNT-D3・D5 / 35「計数の保存」（T1）: いちばん新しい計数だけが効く。棚卸しは要らない
        const DAY: &str = "2026-12-24";
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T1-A", 5);
        transfer(&mut conn, "T1-A", 3, DAY);
        let first = save(&mut conn, "T1-A", 8, DAY).unwrap();
        assert_eq!(first.stock, 8);
        assert_eq!(copy(&conn, "T1-A"), (8, false, None, None));
        // 44 と打ち間違え、同じ日に 4 と打ち直す
        save(&mut conn, "T1-A", 44, DAY).unwrap();
        assert_eq!(save(&mut conn, "T1-A", 4, DAY).unwrap().stock, 4);
        assert_eq!(copy(&conn, "T1-A"), (4, false, None, None));
        // 前の日の数は、今の数として保存しない
        assert!(matches!(
            save_as_of(&mut conn, "T1-A", 9, "2026-12-23", DAY),
            Err(BizError::ValidationFailed(_))
        ));
        assert_eq!(count_rows(&conn), 3);
        assert_eq!(copy(&conn, "T1-A").0, 4);
        let row: (String, i64, String) = conn
            .query_row(
                "SELECT product_code, count_value, business_date FROM stock_counts WHERE id = ?1",
                [first.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, ("T1-A".into(), 8, DAY.into()));
    }

    #[test]
    fn test_save_stock_count_req205_stores_cursor_in_same_tx() {
        // REQ-205 / SPEC-STK-CNT-D3・D9: カーソルは保存と同じ TX の MAX(inventory_movements.id)
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C2-A", 10);
        let moved = transfer(&mut conn, "C2-A", 1, D);
        let saved = save(&mut conn, "C2-A", 9, D).unwrap();
        let cursor: i64 = conn
            .query_row(
                "SELECT seen_movement_id FROM stock_counts WHERE id = ?1",
                [saved.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cursor, moved);
        assert_eq!(copy(&conn, "C2-A"), (9, false, None, None));
    }

    #[test]
    fn test_save_stock_count_req205_rejects_dates_other_than_today() {
        // REQ-205 / 35「計数の保存」: 前の日・未来・形の違う日付は、何も書かずに断る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C3-A", 10);
        for date in [D1, D_NEXT, "2026-4-7", ""] {
            assert!(
                matches!(
                    save_as_of(&mut conn, "C3-A", 5, date, D),
                    Err(BizError::ValidationFailed(message))
                        if message == "日付が変わりました。棚を見て、もう一度数を打ってください"
                ),
                "{date}"
            );
        }
        assert_eq!(count_rows(&conn), 0);
        assert_eq!(copy(&conn, "C3-A"), (10, false, None, None));
    }

    #[test]
    fn test_save_stock_count_req205_count_value_range() {
        // REQ-205 / Z1 / Matrix C4: 0 と 999999999 は保存でき、負と 1000000000 は拒む。無い商品も断る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C4-A", 10);
        for bad in [-1, 1_000_000_000] {
            assert!(matches!(
                save(&mut conn, "C4-A", bad, D),
                Err(BizError::ValidationFailed(_))
            ));
        }
        assert!(matches!(
            save(&mut conn, "C4-NONE", 1, D),
            Err(BizError::NotFound(_))
        ));
        assert_eq!(count_rows(&conn), 0);
        for value in [0, 999_999_999] {
            assert_eq!(save(&mut conn, "C4-A", value, D).unwrap().stock, value);
        }
        assert_eq!(count_rows(&conn), 2);
    }

    #[test]
    fn test_save_stock_count_req205_uses_today_argument_not_clock() {
        // REQ-205 / 35（BIZ は時計を読まない）/ Matrix W3
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "W3-A", 10);
        save(&mut conn, "W3-A", 5, "2000-01-05").unwrap();
        assert!(matches!(
            save_as_of(&mut conn, "W3-A", 5, "2000-01-06", "2000-01-05"),
            Err(BizError::ValidationFailed(_))
        ));
    }

    #[test]
    fn test_start_stocktake_req205_counts_only_after_start() {
        // REQ-205 / SPEC-STK-CNT-D9 / 35「開始」（T3）: 「数えた」は、始めた後の計数があること
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T3-A", 5);
        seed_product(&conn, "T3-B", 3);
        save(&mut conn, "T3-A", 5, D1).unwrap();
        let st_id = start(&mut conn);
        save(&mut conn, "T3-B", 3, D).unwrap();
        // 始めた後に登録した商品も「まだ」。登録で明細は増えない
        let product = serde_json::json!({
            "jan_code": null, "name": "始めた後の商品", "department_id": 1, "selling_price": 500,
            "cost_price_centi": 300, "tax_rate": "10", "stock_unit": "pcs", "initial_stock": 0,
            "maker_code": null, "supplier_id": null, "idempotency_key": "t3-x",
            "confirmed_candidate_keys": null, "reregister": null,
        });
        crate::biz::product_service::create_product(
            &mut conn,
            serde_json::from_value(product).unwrap(),
        )
        .unwrap();
        let added: String = conn
            .query_row(
                "SELECT product_code FROM products WHERE name = '始めた後の商品'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blocked(complete(&mut conn, st_id)),
            uncounted(&["T3-A", &added])
        );
        assert_eq!(table_rows(&conn, "stocktake_items"), 0);

        // やめると計数と在庫は残り、始め直すと 3 つとも「まだ」
        let stocks = |conn: &DbConnection| ["T3-A", "T3-B"].map(|code| copy(conn, code));
        let (rows, before) = (count_rows(&conn), stocks(&conn));
        cancel_stocktake(&mut conn, st_id).unwrap();
        assert_eq!(table_rows(&conn, "stocktakes"), 0);
        let again = start(&mut conn);
        assert_eq!(
            blocked(complete(&mut conn, again)),
            uncounted(&["T3-A", "T3-B", &added])
        );
        assert_eq!((count_rows(&conn), stocks(&conn)), (rows, before));

        // 商品が 1 つも無ければ始められない
        let (_dir, mut conn) = setup_test_db();
        assert!(matches!(
            start_stocktake(&mut conn),
            Err(BizError::ValidationFailed(_))
        ));
        assert_eq!(table_rows(&conn, "stocktakes"), 0);
    }

    #[test]
    fn test_zero_uncounted_items_req205_one_tx_per_request() {
        // REQ-205 / SPEC-STK-CNT-D6 / 35「未計数を片付ける操作」/ Matrix C8
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C8-A", 5);
        seed_product(&conn, "C8-B", 3);
        let st_id = start(&mut conn);
        let codes = |list: &[&str]| list.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        // 無い商品が 1 つでもあれば何も書かない
        assert!(matches!(
            zero_uncounted_items(&mut conn, st_id, &codes(&["C8-A", "C8-NONE"]), D),
            Err(BizError::NotFound(_))
        ));
        assert_eq!(count_rows(&conn), 0);
        assert_eq!(copy(&conn, "C8-A").0, 5);
        let results = zero_uncounted_items(&mut conn, st_id, &codes(&["C8-A", "C8-B"]), D).unwrap();
        assert_eq!(results.iter().map(|r| r.stock).collect::<Vec<_>>(), [0, 0]);
        // ほかの理由が無ければ完了できる
        complete(&mut conn, st_id).unwrap();
    }

    /// 商品の写しと計数の id。0 の一括で何かが変わったかを比べる
    type ZeroState = ((i64, bool, Option<i64>, Option<i64>), Vec<i64>);

    fn zero_state(conn: &DbConnection, code: &str) -> ZeroState {
        let counts = conn
            .prepare("SELECT id FROM stock_counts WHERE product_code = ?1 ORDER BY id")
            .unwrap()
            .query_map([code], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (copy(conn, code), counts)
    }

    #[test]
    fn test_zero_uncounted_items_req205_keeps_counted_products() {
        // REQ-205 / SPEC-STK-CNT-D6 / 35「未計数を片付ける操作」（T4）: 始めた後に数えた商品は変えない
        let (_dir, mut conn) = setup_test_db();
        let all = ["Z-COUNTED", "Z-RECHECK", "Z-BEFORE", "Z-NONE", "Z-REST"];
        for code in all {
            seed_product(&conn, code, 9);
        }
        save(&mut conn, "Z-BEFORE", 8, D1).unwrap();
        let st_id = start(&mut conn);
        save(&mut conn, "Z-COUNTED", 7, D1).unwrap();
        make_recheck(&mut conn, "Z-RECHECK");

        let states = |conn: &DbConnection| all.map(|code| zero_state(conn, code));
        let before = states(&conn);
        assert_eq!(before.each_ref().map(|s| s.0 .0), [7, 12, 8, 9, 9]);
        assert!(before[1].0 .1, "Z-RECHECK は数えて要再確認になっている");
        // Z-REST は要求に入れない。Z-NONE は 2 回入れる
        let request =
            ["Z-COUNTED", "Z-NONE", "Z-BEFORE", "Z-NONE", "Z-RECHECK"].map(str::to_string);
        let results = zero_uncounted_items(&mut conn, st_id, &request, D).unwrap();

        let after = states(&conn);
        for kept in [0, 1, 4] {
            assert_eq!(after[kept], before[kept], "{}", all[kept]);
        }
        let mut added = Vec::new();
        for zeroed in [3, 2] {
            let (stock, counts) = &after[zeroed];
            assert_eq!(*stock, (0, false, None, None), "{}", all[zeroed]);
            let new_counts = &counts[before[zeroed].1.len()..];
            assert_eq!(new_counts.len(), 1, "{}", all[zeroed]);
            added.extend_from_slice(new_counts);
        }
        // 戻り値は今回 0 にした商品（Z-NONE・Z-BEFORE）の計数だけ
        let ids =
            |results: &[StockCountSaveResult]| results.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&results), added);

        // 応答を失って同じ要求を送り直しても、何も書かずに成功する
        let again = zero_uncounted_items(&mut conn, st_id, &request, D).unwrap();
        assert!(again.is_empty(), "{again:?}");
        assert_eq!(states(&conn), after);

        // 終えた棚卸しと無い棚卸しは、空の一覧でも断る
        save(&mut conn, "Z-RECHECK", 12, D).unwrap();
        save(&mut conn, "Z-REST", 9, D).unwrap();
        complete(&mut conn, st_id).unwrap();
        assert!(matches!(
            zero_uncounted_items(&mut conn, st_id, &[], D),
            Err(BizError::StocktakeNotInProgress(_))
        ));
        assert!(matches!(
            zero_uncounted_items(&mut conn, 99_999, &[], D),
            Err(BizError::NotFound(_))
        ));

        // 戻した棚卸しには「まだ」の商品が無い。後から登録した商品も 0 にしない
        seed_product(&conn, "Z-LATE", 4);
        let reopened = reopen_stocktake(&mut conn, st_id).unwrap().id;
        let rows = count_rows(&conn);
        let codes = ["Z-NONE", "Z-LATE"].map(str::to_string);
        assert_eq!(
            zero_uncounted_items(&mut conn, reopened, &codes, D).unwrap(),
            []
        );
        assert_eq!((count_rows(&conn), copy(&conn, "Z-LATE").0), (rows, 4));
    }

    #[test]
    fn test_zero_uncounted_items_req205_second_insert_failure_writes_nothing() {
        // REQ-205 / 35 §20.4: 1 TX。2 つ目の計数の保存に失敗したら、1 つ目の商品も元のまま
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "ZF-A", 5);
        seed_product(&conn, "ZF-B", 3);
        let st_id = start(&mut conn);
        conn.execute_batch(
            "CREATE TEMP TRIGGER fail_second_count BEFORE INSERT ON stock_counts
             WHEN NEW.product_code = 'ZF-B' BEGIN SELECT RAISE(ABORT, 'fail_second_count'); END;",
        )
        .unwrap();
        let states = |conn: &DbConnection| ["ZF-A", "ZF-B"].map(|code| zero_state(conn, code));
        let before = states(&conn);
        let request = ["ZF-A", "ZF-B"].map(str::to_string);
        let error = zero_uncounted_items(&mut conn, st_id, &request, D).unwrap_err();
        assert!(
            format!("{error:?}").contains("fail_second_count"),
            "{error:?}"
        );
        assert_eq!(states(&conn), before);
    }

    /// 10 と数えた後に、同じ業務日 D の振替 +2 を入れて数え直しにする（10〜12）
    fn make_recheck(conn: &mut DbConnection, code: &str) {
        save(conn, code, 10, D).unwrap();
        transfer(conn, code, 2, D);
    }

    #[test]
    fn test_list_recheck_products_req205_targets_and_range() {
        // REQ-205 / 35「読取り」/ 40 CountRecoveryTarget / Matrix C9
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C9-A", 0);
        seed_product(&conn, "C9-C", 4);
        seed_product_with_unit(&conn, "C9-L", "m", 0, 100);
        make_recheck(&mut conn, "C9-A");
        make_recheck(&mut conn, "C9-L");
        let target = |code: &str, stock_unit| CountRecoveryTarget {
            product_code: code.into(),
            product_name: format!("商品{code}"),
            stock_unit,
            stock: 12,
            stock_range_low: Some(10),
            stock_range_high: Some(12),
            block_reason: None,
        };
        let rows = count_rows(&conn);
        assert_eq!(
            list_recheck_products(&conn).unwrap(),
            [
                target("C9-A", ProductStockUnit::Pcs),
                target("C9-L", ProductStockUnit::M),
            ]
        );
        assert_eq!(count_rows(&conn), rows, "一覧は計数を足さない");
    }

    // =====================================================================
    // 完了（ADR D6、35、§20.5a）
    // =====================================================================

    #[test]
    fn test_complete_stocktake_req205_freezes_valuation_without_movements() {
        // REQ-205 / SPEC-STK-CNT-D6 / Matrix K1: 評価数量と completed を書き、movement を作らず写しを変えない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K1-A", 10);
        seed_product(&conn, "K1-B", 5);
        let st_id = start_and_count_all(&mut conn, &[("K1-A", 8), ("K1-B", 5)]);
        // 写しをわざと記録から食い違わせる（求め直すと 8 に戻る）
        conn.execute(
            "UPDATE products SET stock_quantity = 99 WHERE product_code = 'K1-A'",
            [],
        )
        .unwrap();
        let movements = table_rows(&conn, "inventory_movements");

        complete(&mut conn, st_id).unwrap();

        assert_eq!(table_rows(&conn, "inventory_movements"), movements);
        assert_eq!(copy(&conn, "K1-A").0, 99);
        // 評価数量は写し（99）でなく記録から求めた基準日の時点の在庫（D-167）
        let valuations: Vec<_> = record(&conn, st_id)
            .items
            .into_iter()
            .map(|i| {
                (
                    i.product_code,
                    i.valuation_quantity,
                    i.valuation_cost_price_centi,
                )
            })
            .collect();
        assert_eq!(
            valuations,
            [("K1-A".to_string(), 8, 300), ("K1-B".to_string(), 5, 300)]
        );
        assert_eq!(stocktake_header(&conn, st_id).0, "completed");
        let completed_at = record(&conn, st_id).completed_at.unwrap();
        assert!(
            completed_at.starts_with(D),
            "完了日は CMD が渡す今日: {completed_at}"
        );

        // 計数も入出庫も無い DB（廃番で在庫 0 の品だけ）も終えられる
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "K1-Z", true, 0, 100);
        let st_id = start(&mut conn);
        complete(&mut conn, st_id).unwrap();
        let items = record(&conn, st_id).items;
        assert_eq!(
            (items[0].count_value, items[0].valuation_quantity),
            (None, 0)
        );
    }

    #[test]
    fn test_complete_stocktake_req205_without_any_sales_completes() {
        // REQ-205 / SPEC-STK-CNT-D6: 売上の記録が 1 件も無くても、開始・計数・完了まで進める。数える前は未計数だけを
        // 理由に断り、評価数量は基準日で切った在庫（基準日より後の振替は入らない）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "S1", 0);
        transfer(&mut conn, "S1", 5, D2);
        let st_id = start(&mut conn);
        assert_eq!(blocked(complete(&mut conn, st_id)), uncounted(&["S1"]));
        assert_nothing_written(&conn, st_id);

        save(&mut conn, "S1", 4, D1).unwrap();
        transfer(&mut conn, "S1", 2, D);
        transfer(&mut conn, "S1", 9, D_NEXT);
        complete(&mut conn, st_id).unwrap();
        assert_eq!(valuation_of(&conn, st_id, "S1").0, 6);
    }

    fn assert_nothing_written(conn: &DbConnection, st_id: i64) {
        assert_eq!(
            stocktake_header(conn, st_id),
            ("in_progress".to_string(), None)
        );
        let written: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stocktake_items WHERE stocktake_id = ?1",
                [st_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(written, 0);
    }

    #[test]
    fn test_complete_stocktake_req205_blocks_on_recheck() {
        // REQ-205 / SPEC-STK-CNT-D6 の 2 / Matrix K3
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K3-A", 0);
        let st_id = start(&mut conn);
        make_recheck(&mut conn, "K3-A");
        let recovery = guard(complete(&mut conn, st_id));
        assert_eq!(recovery.targets.len(), 1);
        let target = &recovery.targets[0];
        assert_eq!(target.block_reason, Some(CompletionBlockReason::Recheck));
        assert_eq!(
            (
                target.stock,
                target.stock_range_low,
                target.stock_range_high
            ),
            (12, Some(10), Some(12))
        );
        assert_nothing_written(&conn, st_id);
    }

    #[test]
    fn test_complete_stocktake_req205_uncounted_except_discontinued_zero() {
        // REQ-205 / SPEC-STK-CNT-D6 の 3 / Matrix K4: 理由は全部集めてから返す
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "K4-A", false, 0, 300);
        seed_product_custom(&conn, "K4-B", false, 3, 300);
        seed_product_custom(&conn, "K4-C", true, 0, 300);
        seed_product_custom(&conn, "K4-D", true, 5, 300);
        let st_id = start(&mut conn);
        make_recheck(&mut conn, "K4-A");
        let mut expected = vec![("K4-A".to_string(), CompletionBlockReason::Recheck)];
        expected.extend(uncounted(&["K4-B", "K4-D"]));
        assert_eq!(blocked(complete(&mut conn, st_id)), expected);
        assert_nothing_written(&conn, st_id);
    }

    #[test]
    fn test_complete_stocktake_req205_total_cost_safe_integer_range() {
        // REQ-205 / 共通規則「入力の上限と安全な整数の範囲」(c) / Matrix K5
        let run = |products: usize| {
            let (dir, mut conn) = setup_test_db();
            let mut counts = Vec::new();
            for index in 0..products {
                let code = format!("K5-{index:02}");
                seed_product_custom(&conn, &code, false, 0, 99_999_999);
                counts.push(code);
            }
            let counts: Vec<(&str, i64)> =
                counts.iter().map(|c| (c.as_str(), 999_999_999)).collect();
            let st_id = start_and_count_all(&mut conn, &counts);
            let result = complete(&mut conn, st_id);
            (dir, conn, st_id, result)
        };
        let (_d, conn, st_id, result) = run(10);
        assert!(matches!(
            result,
            Err(BizError::ValidationFailed(message)) if message == "合計金額が大きすぎます"
        ));
        assert_nothing_written(&conn, st_id);
        let (_d, _conn, _st, result) = run(9);
        assert_eq!(result.unwrap().total_cost, 8_999_999_901_000_000);
    }

    // =====================================================================
    // 記録の詳細と完了の後の差（ADR D6、35、65）
    // =====================================================================

    fn record(conn: &DbConnection, st_id: i64) -> StocktakeRecordDetail {
        get_stocktake_record(conn, st_id).unwrap()
    }

    #[test]
    fn test_get_stocktake_record_req206_items_as_completed_with_loss_cost() {
        // REQ-206 / 35「完了」・65 / SPEC-UNIT-D6 / Matrix R1
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R1-A", 10);
        seed_product_with_unit(&conn, "R1-L", "m", 200, 38_500);
        // 始める前に 0 と数えた廃番の商品。この棚卸しでは数えない
        seed_product_custom(&conn, "R1-Z", true, 0, 300);
        save(&mut conn, "R1-Z", 0, D1).unwrap();
        let st_id = start_and_count_all(&mut conn, &[("R1-A", 8), ("R1-L", 150)]);
        complete(&mut conn, st_id).unwrap();
        // 完了の後の計数は明細を変えない
        save(&mut conn, "R1-A", 3, D).unwrap();
        let detail = record(&conn, st_id);
        assert_eq!(detail.id, st_id);
        assert_eq!(detail.status, StocktakeStatus::Completed);
        assert_eq!(
            detail.items,
            vec![
                StocktakeRecordDetailItem {
                    product_code: "R1-A".into(),
                    product_name: "商品R1-A".into(),
                    department_name: "その他小物".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    count_value: Some(8),
                    count_business_date: Some(D.into()),
                    difference: Some(-2),
                    valuation_quantity: 8,
                    valuation_cost_price_centi: 300,
                    loss_cost_centi: Some("600".into()),
                    initial_stock_included: None,
                    next_year_quantity: 0,
                },
                StocktakeRecordDetailItem {
                    product_code: "R1-L".into(),
                    product_name: "商品R1-L".into(),
                    department_name: "その他小物".into(),
                    stock_unit: ProductStockUnit::M,
                    count_value: Some(150),
                    count_business_date: Some(D.into()),
                    difference: Some(-50),
                    valuation_quantity: 150,
                    valuation_cost_price_centi: 38_500,
                    loss_cost_centi: Some("19250".into()),
                    initial_stock_included: None,
                    next_year_quantity: 0,
                },
                StocktakeRecordDetailItem {
                    product_code: "R1-Z".into(),
                    product_name: "商品R1-Z".into(),
                    department_name: "その他小物".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    count_value: Some(0),
                    count_business_date: Some(D1.into()),
                    difference: None,
                    valuation_quantity: 0,
                    valuation_cost_price_centi: 300,
                    loss_cost_centi: None,
                    initial_stock_included: None,
                    next_year_quantity: 0,
                },
            ]
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_split() {
        // REQ-206 / SPEC-STK-CNT-D6 / 35「完了」/ Matrix R2: 確定の差と要再確認の差を分け、確定の差だけを合計
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R2-A", 10);
        seed_product(&conn, "R2-B", 5);
        let st_id = start(&mut conn);
        save(&mut conn, "R2-A", 8, D1).unwrap();
        save(&mut conn, "R2-B", 5, D).unwrap();
        complete(&mut conn, st_id).unwrap();
        // 完了の後に入れた完了日以前の日付の記録（A は計数の後で確定、B は計数と同じ日で決まらない）と、
        // 完了日より後の記録（範囲に入らない）
        transfer(&mut conn, "R2-A", 2, D);
        transfer(&mut conn, "R2-B", 1, D);
        transfer(&mut conn, "R2-A", 4, D_NEXT);
        let diff = record(&conn, st_id).after_completion.unwrap();
        assert_eq!(
            diff,
            AfterCompletionDiff {
                confirmed: vec![AfterCompletionDiffItem {
                    product_code: "R2-A".into(),
                    product_name: "商品R2-A".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 8,
                    stock_at_base_date: 10,
                    stock_at_base_date_low: None,
                    stock_at_base_date_high: None,
                    valuation_diff_yen: "6".into(),
                    valuation_diff_low_yen: None,
                    valuation_diff_high_yen: None,
                }],
                recheck: vec![AfterCompletionDiffItem {
                    product_code: "R2-B".into(),
                    product_name: "商品R2-B".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 5,
                    stock_at_base_date: 6,
                    stock_at_base_date_low: Some(5),
                    stock_at_base_date_high: Some(6),
                    valuation_diff_yen: "3".into(),
                    valuation_diff_low_yen: Some("0".into()),
                    valuation_diff_high_yen: Some("3".into()),
                }],
                confirmed_total_yen: "6".into(),
            }
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_same_range_as_valuation() {
        // REQ-206 / SPEC-STK-CNT-D6: 完了の後の比較は、評価に使った計数と、基準日までの記録で行う
        // （後の計数と、基準日より後の記録は入らない）/ Matrix R2
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R2S-A", 10);
        seed_product(&conn, "R2S-B", 10);
        let st_id = start_and_count_all(&mut conn, &[("R2S-A", 5), ("R2S-B", 5)]);
        // 完了の前に、業務日が基準日の翌日の振替（A −1 と B +2）
        transfer(&mut conn, "R2S-A", -1, D_NEXT);
        transfer(&mut conn, "R2S-B", 2, D_NEXT);
        assert_eq!((copy(&conn, "R2S-A").0, copy(&conn, "R2S-B").0), (4, 7));
        complete(&mut conn, st_id).unwrap();
        let valued: Vec<i64> = record(&conn, st_id)
            .items
            .iter()
            .map(|item| item.valuation_quantity)
            .collect();
        assert_eq!(valued, [5, 5]);
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), no_diff());
        // 完了の後に、翌日の業務日の振替を入れても、数え直しても、差は出ない
        transfer(&mut conn, "R2S-A", 2, D_NEXT);
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), no_diff());
        save(&mut conn, "R2S-A", 3, D).unwrap();
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), no_diff());
    }

    fn no_diff() -> AfterCompletionDiff {
        AfterCompletionDiff {
            confirmed: vec![],
            recheck: vec![],
            confirmed_total_yen: "0".into(),
        }
    }

    #[test]
    fn test_list_inventory_records_req206_stocktake_count_is_item_count() {
        // REQ-206 / 65（棚卸しの件数は明細の数。記録の詳細は補正の movement の節を持たない）/ Matrix R3
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R3-A", 10);
        seed_product(&conn, "R3-B", 4);
        seed_product(&conn, "R3-C", 0);
        let st_id = start_and_count_all(&mut conn, &[("R3-A", 8), ("R3-B", 4), ("R3-C", 0)]);
        complete(&mut conn, st_id).unwrap();
        let query = crate::db::InventoryRecordQuery {
            record_type: Some("stocktake".to_string()),
            date_from: None,
            date_to: None,
            record_id: None,
            product_keyword: None,
            department_id: None,
            status: None,
            page: 1,
            per_page: 50,
        };
        let result = crate::db::disposal_repo::list_inventory_records(&conn, &query).unwrap();
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].item_count, 3);
        assert_eq!(record(&conn, st_id).item_count, 3);
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_clamps_negative() {
        // REQ-206 / SPEC-STK-CNT-D6（負の数量を評価の関数に渡さない）/ Matrix R5
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R5-A", 0);
        let st_id = start(&mut conn);
        save(&mut conn, "R5-A", 0, D1).unwrap();
        transfer(&mut conn, "R5-A", -2, D);
        recompute(&mut conn, "R5-A");
        complete(&mut conn, st_id).unwrap();
        transfer(&mut conn, "R5-A", 1, D);
        let detail = record(&conn, st_id);
        assert_eq!(detail.items[0].valuation_quantity, 0);
        assert_eq!(
            detail.after_completion.unwrap(),
            AfterCompletionDiff {
                confirmed: vec![],
                recheck: vec![],
                confirmed_total_yen: "0".into(),
            }
        );
    }

    // =====================================================================
    // 基準日（D-167、packet 2026-11-24-stocktake-base-date の T1〜T7・T12）
    // =====================================================================

    /// 年末の基準日と前後の日
    const B: &str = "2026-12-31";
    const B1: &str = "2026-12-30";
    const J1: &str = "2027-01-01";
    const J2: &str = "2027-01-02";
    const J3: &str = "2027-01-03";
    const J5: &str = "2027-01-05";

    /// 登録日 `date` の初期在庫の movement（商品の登録と同じ形）
    fn initial_on(conn: &DbConnection, code: &str, quantity: i64, date: &str) {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 note, created_at, business_date)
             VALUES (?1, 'receiving', ?2, ?2, '初期在庫投入', ?3 || 'T09:00:00', ?3)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
    }

    /// 初期在庫の選択つきで一覧を読み、そのまま終える
    fn complete_at(
        conn: &mut DbConnection,
        stocktake_id: i64,
        today: &str,
        base_date: &str,
        choices: &[(&str, bool)],
    ) -> Result<StocktakeResult, BizError> {
        let choices = choice_map(choices);
        let shown = preview_completion(conn, stocktake_id, base_date, &choices, &[], today)?;
        complete_stocktake(conn, &request(today, &choices, shown))
    }

    fn valuation_of(conn: &DbConnection, stocktake_id: i64, code: &str) -> (i64, Option<bool>) {
        conn.query_row(
            "SELECT valuation_quantity, initial_stock_included FROM stocktake_items
             WHERE stocktake_id = ?1 AND product_code = ?2",
            rusqlite::params![stocktake_id, code],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_excludes_later_records() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量・SPEC-STK-VAL-D3 / D-167（Test Plan T1）: 基準日より後の入出庫は
        // 評価に入らず、基準日当日の記録は入る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T1-A", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        save(&mut conn, "T1-A", 10, "2026-12-28").unwrap();
        transfer(&mut conn, "T1-A", -1, B);
        transfer(&mut conn, "T1-A", -2, J2);
        transfer(&mut conn, "T1-A", 3, B);
        transfer(&mut conn, "T1-A", 5, J3);
        recompute(&mut conn, "T1-A");
        assert_eq!(copy(&conn, "T1-A"), (15, false, None, None));
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        // 10 + 基準日当日の振替 3 − 1（1/2 の −2 と 1/3 の +5 は入らない）
        assert_eq!(valuation_of(&conn, st_id, "T1-A"), (12, None));
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(36))
        );
        assert_eq!(copy(&conn, "T1-A").0, 15, "完了は在庫を動かさない");
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_back_calculates_through_later_count() {
        // REQ-205 / SPEC-STK-CNT-D6 / D-167（Test Plan T2）: 基準日より後の計数は、計数に入っている
        // 基準日より後の記録を戻して基準日の時点の在庫にする。計数に入っている基準日当日の記録は戻さない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T2-A", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        transfer(&mut conn, "T2-A", 2, B);
        transfer(&mut conn, "T2-A", -2, J2);
        transfer(&mut conn, "T2-A", 4, J2);
        save(&mut conn, "T2-A", 10, J3).unwrap();
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        // 10 + 1/2 に減った 2 − 1/2 に増えた 4（12/31 に増えた 2 は基準日の在庫に入るので戻さない）
        assert_eq!(valuation_of(&conn, st_id, "T2-A").0, 8);
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_keeps_initial_voided_and_prearrival() {
        // REQ-205 / SPEC-STK-CNT-D3・D7 / D-167（Test Plan T3）: 初期在庫・取消済みの記録・届く前に入れた記録
        // （計数に入っていて日付が計数より後）は、基準日より後の日付でも引かない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T3-A", 5);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let voided = transfer(&mut conn, "T3-A", 2, J1);
        conn.execute(
            "UPDATE inventory_movements SET is_voided = 1 WHERE id = ?1",
            [voided],
        )
        .unwrap();
        transfer(&mut conn, "T3-A", 3, "2027-01-04");
        recompute(&mut conn, "T3-A");
        save(&mut conn, "T3-A", 9, J2).unwrap();
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(valuation_of(&conn, st_id, "T3-A").0, 9);
    }

    #[test]
    fn test_complete_stocktake_req205_rejects_invalid_or_future_base_date() {
        // REQ-205 / D-167・TD-935（Test Plan T4）: 形の誤り・暦に無い日・未来・開始日の前年の 12/31 より前の
        // 基準日は、何も書かずに ValidationFailed
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T4-A", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        save(&mut conn, "T4-A", 10, B1).unwrap();
        for (base, message) in [
            ("2026-1-01", "日付の形式が不正です（YYYY-MM-DD）"),
            ("2026-02-30", "存在しない日付です"),
            ("2027-01-06", "基準日に未来の日付は選べません"),
            ("2025-12-30", "基準日は 2025-12-31 以降の日にしてください"),
        ] {
            // 一覧の読取りと、終える関数の両方が断る
            let refused = |result: Result<(), BizError>| matches!(result, Err(BizError::ValidationFailed(m)) if m == message);
            let shown = preview_completion(&conn, st_id, base, &HashMap::new(), &[], J5);
            assert!(refused(shown.map(|_| ())), "{base}");
            let completed = complete_as_shown(&mut conn, st_id, base, J5);
            assert!(refused(completed.map(|_| ())), "{base}");
            assert_nothing_written(&conn, st_id);
        }
        // 12/31 ちょうど・今日・年 2 回目の棚卸しの 12/31 より後の日は通る
        for (base, started_at) in [
            ("2025-12-31", "2026-12-01T09:00:00"),
            (J5, "2026-12-01T09:00:00"),
            ("2026-06-30", "2026-06-01T09:00:00"),
        ] {
            let mut stocktake = in_progress_stocktake(&conn, st_id).unwrap();
            stocktake.started_at = started_at.to_string();
            assert!(
                validate_base_date(&conn, base, &stocktake, J5).is_ok(),
                "{base}"
            );
        }
    }

    #[test]
    fn test_complete_stocktake_req205_initial_stock_after_base_date_requires_choice() {
        // REQ-205 / SPEC-STK-CNT-D6 初期在庫の確かめ / D-167・TD-934（Test Plan T12）: 登録日が基準日より後の
        // 初期在庫の品（計数の有無に依らない）は選択が無ければ名指して拒み、選択どおりに評価して明細に残す。
        // 登録日が基準日当日の品（S）は問わない
        let setup = || {
            let (dir, mut conn) = setup_test_db();
            seed_product(&conn, "T12-P", 0);
            seed_product_custom(&conn, "T12-Q", true, 0, 300);
            seed_product(&conn, "T12-R", 3);
            seed_product(&conn, "T12-S", 0);
            initial_on(&conn, "T12-P", 5, J2);
            initial_on(&conn, "T12-S", 2, B);
            initial_on(&conn, "T12-Q", 5, J2);
            transfer(&mut conn, "T12-Q", -5, J3);
            for code in ["T12-P", "T12-Q", "T12-S"] {
                recompute(&mut conn, code);
            }
            let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
            for (code, value) in [("T12-P", 8), ("T12-R", 3), ("T12-S", 2)] {
                save(&mut conn, code, value, J2).unwrap();
            }
            (dir, conn, st_id)
        };
        let (_d, mut conn, st_id) = setup();
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[("T12-P", true)]));
        let got: Vec<(String, Option<CompletionBlockReason>)> = recovery
            .targets
            .iter()
            .map(|t| (t.product_code.clone(), t.block_reason))
            .collect();
        assert_eq!(
            got,
            vec![(
                "T12-Q".into(),
                Some(CompletionBlockReason::InitialStockAfterBaseDate)
            )]
        );
        assert_nothing_written(&conn, st_id);
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[]));
        assert_eq!(recovery.targets.len(), 2, "計数のある P と計数の無い Q");

        // 「入れる」: P は 8、Q は初期在庫 5（1/3 の廃棄は基準日より後）。当たらない R の選択は書かない
        let choices = [("T12-P", true), ("T12-Q", true), ("T12-R", false)];
        complete_at(&mut conn, st_id, J5, B, &choices).unwrap();
        assert_eq!(valuation_of(&conn, st_id, "T12-P"), (8, Some(true)));
        assert_eq!(valuation_of(&conn, st_id, "T12-Q"), (5, Some(true)));
        assert_eq!(valuation_of(&conn, st_id, "T12-R"), (3, None));
        assert_eq!(valuation_of(&conn, st_id, "T12-S"), (2, None));

        // 「外す」: P は 8 − 5、Q は 0。読み直した記録の詳細は選択を出し、保存した選択で比べるので差は空
        let (_d, mut conn, st_id) = setup();
        complete_at(
            &mut conn,
            st_id,
            J5,
            B,
            &[("T12-P", false), ("T12-Q", false)],
        )
        .unwrap();
        assert_eq!(valuation_of(&conn, st_id, "T12-P"), (3, Some(false)));
        assert_eq!(valuation_of(&conn, st_id, "T12-Q"), (0, Some(false)));
        let detail = record(&conn, st_id);
        let chosen: Vec<Option<bool>> = detail
            .items
            .iter()
            .map(|item| item.initial_stock_included)
            .collect();
        assert_eq!(chosen, vec![Some(false), Some(false), None, None]);
        assert_eq!(
            detail.after_completion.unwrap(),
            AfterCompletionDiff {
                confirmed: vec![],
                recheck: vec![],
                confirmed_total_yen: "0".into(),
            }
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_at_base_date() {
        // REQ-206 / SPEC-STK-CNT-D6 完了の後の差 / 65 / D-167（Test Plan T6）: 完了の後に入れた記録の差は
        // 基準日の時点の在庫と比べる。決まらない記録の範囲も同じ定義で求める
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T6-A", 10);
        seed_product(&conn, "T6-B", 5);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        save(&mut conn, "T6-A", 10, J2).unwrap();
        save(&mut conn, "T6-B", 5, B1).unwrap();
        complete_at(&mut conn, st_id, J2, B, &[]).unwrap();
        // A: 計数と同じ日（1/2）の振替 +4 は決まらない → 入っていれば引いて 6、入っていなければ 10。
        // B: 基準日当日の振替 +2 は入り、1/2 の振替 +3 は入らない
        transfer(&mut conn, "T6-A", 4, J2);
        transfer(&mut conn, "T6-B", 2, B);
        transfer(&mut conn, "T6-B", 3, J2);
        let detail = record(&conn, st_id);
        assert_eq!(detail.base_date.as_deref(), Some(B));
        assert_eq!(
            detail.after_completion.unwrap(),
            AfterCompletionDiff {
                confirmed: vec![AfterCompletionDiffItem {
                    product_code: "T6-B".into(),
                    product_name: "商品T6-B".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 5,
                    stock_at_base_date: 7,
                    stock_at_base_date_low: None,
                    stock_at_base_date_high: None,
                    valuation_diff_yen: "6".into(),
                    valuation_diff_low_yen: None,
                    valuation_diff_high_yen: None,
                }],
                recheck: vec![AfterCompletionDiffItem {
                    product_code: "T6-A".into(),
                    product_name: "商品T6-A".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 10,
                    stock_at_base_date: 10,
                    stock_at_base_date_low: Some(6),
                    stock_at_base_date_high: Some(10),
                    valuation_diff_yen: "0".into(),
                    valuation_diff_low_yen: Some("-12".into()),
                    valuation_diff_high_yen: Some("0".into()),
                }],
                confirmed_total_yen: "6".into(),
            }
        );
    }

    // =====================================================================
    // 翌年の仕入れ（D-178・D-204。ADR SPEC-STK-CNT-D6 の「翌年の分」、35「完了」・§20.4a）
    // =====================================================================

    /// 問屋（境は MM-DD。None は境なし）
    fn wholesaler(conn: &DbConnection, name: &str, cutoff: Option<&str>) -> i64 {
        crate::biz::product_service::create_wholesaler(conn, name, cutoff)
            .unwrap()
            .id
    }

    /// 入庫の画面からの 1 明細の入庫。戻りは (入庫の id, 明細の id)。`next_year` と `included` は、聞かれたときの答えで、
    /// 聞かれないはずなら None
    fn receive_from(
        conn: &mut DbConnection,
        code: &str,
        quantity: i64,
        receiving_date: &str,
        wholesaler_id: Option<i64>,
        next_year: Option<bool>,
        included: Option<bool>,
    ) -> (i64, i64) {
        use crate::biz::inventory_service::{create_receiving, receiving_questions};
        let asked = receiving_questions(conn, wholesaler_id, receiving_date, [code]).unwrap();
        assert_eq!(
            (asked.year_end_cutoff.is_some(), asked.counted.len()),
            (next_year.is_some(), usize::from(included.is_some())),
            "{asked:?}"
        );
        let request = serde_json::from_value(serde_json::json!({
            "idempotency_key": format!("next-year-{}", table_rows(conn, "receiving_records")),
            "supplier_id": null,
            "receiving_date": receiving_date,
            "wholesaler_id": wholesaler_id,
            "note": null,
            "items": [{ "product_code": code, "quantity": quantity, "cost_price_centi": 300 }],
            "year_answer": asked.year_end_cutoff.map(|cutoff| {
                serde_json::json!({ "cutoff": cutoff, "next_year": next_year })
            }),
            "count_answers": asked.counted.iter().map(|count| {
                serde_json::json!({ "count_id": count.count_id, "included": included })
            }).collect::<Vec<_>>(),
        }))
        .unwrap();
        let record_id = create_receiving(conn, request).unwrap().record_id;
        let item_id = conn
            .query_row(
                "SELECT id FROM receiving_items WHERE receiving_record_id = ?1",
                [record_id],
                |r| r.get(0),
            )
            .unwrap();
        (record_id, item_id)
    }

    /// 一覧から「翌年／年内」を替える
    fn answer_year(
        conn: &DbConnection,
        item_id: i64,
        cutoff: &str,
        next_year: bool,
    ) -> Result<(), BizError> {
        let answer = YearAnswer {
            cutoff: cutoff.to_string(),
            next_year,
        };
        set_receiving_item_year(conn, item_id, &answer)
    }

    fn set_cutoff(conn: &DbConnection, wholesaler_id: i64, cutoff: Option<&str>) {
        crate::biz::product_service::update_wholesaler(conn, wholesaler_id, "問屋 A", cutoff)
            .unwrap();
    }

    fn cancel_receiving(conn: &mut DbConnection, record_id: i64) {
        crate::biz::inventory_service::cancel_inventory_record(
            conn,
            crate::biz::inventory_service::ReferenceType::ReceivingRecord,
            record_id,
        )
        .unwrap();
    }

    fn choice_map(choices: &[(&str, bool)]) -> HashMap<String, bool> {
        choices
            .iter()
            .map(|(code, included)| (code.to_string(), *included))
            .collect()
    }

    /// 1/5 に基準日 12/31 で読む一覧
    fn preview(conn: &DbConnection, st_id: i64, choices: &[(&str, bool)]) -> CompletionPreview {
        preview_completion(conn, st_id, B, &choice_map(choices), &[], J5).unwrap()
    }

    /// 明細の (評価数量, 翌年の分)
    fn next_year_of(conn: &DbConnection, st_id: i64, code: &str) -> (i64, i64) {
        conn.query_row(
            "SELECT valuation_quantity, next_year_quantity FROM stocktake_items
             WHERE stocktake_id = ?1 AND product_code = ?2",
            rusqlite::params![st_id, code],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    fn candidate_ids(shown: &CompletionPreview) -> Vec<i64> {
        shown
            .candidates
            .iter()
            .map(|candidate| candidate.receiving_item_id)
            .collect()
    }

    /// 商品 1 つを 12/28 に数える棚卸し（12/1 開始）
    fn start_counted(conn: &mut DbConnection, code: &str, count: i64) -> i64 {
        let st_id = start_on(conn, "2026-12-01T09:00:00");
        save(conn, code, count, "2026-12-28").unwrap();
        st_id
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_cutoff_boundary() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量（翌年の分）/ D-178・D-204: 境の当日に届いた分は一覧に出ず年内、
        // 翌日に届いた分は一覧に出る。評価数量は基準日の時点の在庫 − 翌年の分
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T1N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        receive_from(&mut conn, "T1N-A", 2, "2026-12-20", Some(w20), None, None);
        let (_, next) = receive_from(
            &mut conn,
            "T1N-A",
            3,
            "2026-12-21",
            Some(w20),
            Some(true),
            None,
        );
        let st_id = start_counted(&mut conn, "T1N-A", 15);

        assert_eq!(candidate_ids(&preview(&conn, st_id, &[])), [next]);
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T1N-A"), (12, 3));
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(36))
        );
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_skips_null_voided_and_after_base() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量・D7 取消 / D-170 届いた日 / D-178: 境なしの問屋・
        // 問屋を選んでいない入庫・取り消した入庫・届いた日が基準日より後の入庫は引かない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T2N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let no_cutoff = wholesaler(&conn, "問屋 B", None);
        let year = Some(true);
        let (_, next) = receive_from(&mut conn, "T2N-A", 1, "2026-12-22", Some(w20), year, None);
        receive_from(
            &mut conn,
            "T2N-A",
            2,
            "2026-12-22",
            Some(no_cutoff),
            None,
            None,
        );
        let (unassigned, _) = receive_from(&mut conn, "T2N-A", 4, "2026-12-22", None, None, None);
        let (voided, _) = receive_from(&mut conn, "T2N-A", 8, "2026-12-23", Some(w20), year, None);
        cancel_receiving(&mut conn, voided);
        // 届いたのは基準日より後（基準日の在庫に入っていない）
        receive_from(&mut conn, "T2N-A", 16, J2, Some(w20), None, None);
        let st_id = start_counted(&mut conn, "T2N-A", 17);

        let shown = preview(&conn, st_id, &[]);
        assert_eq!(candidate_ids(&shown), [next]);
        assert_eq!(
            shown.unassigned,
            vec![NextYearUnassignedReceiving {
                receiving_record_id: unassigned,
                receiving_date: "2026-12-22".into(),
                items: vec![NextYearUnassignedItem {
                    product_code: "T2N-A".into(),
                    product_name: "商品T2N-A".into(),
                    quantity: 4,
                    stock_unit: ProductStockUnit::Pcs,
                }],
            }]
        );
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        // 17 − 境の後の 1 だけ
        assert_eq!(next_year_of(&conn, st_id, "T2N-A"), (16, 1));
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_candidate_and_cutoff_year() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量 / D-178 の O1-9・D-204: 候補の行の中身。境は基準日の年の月日として読む
        // （前年の 12/31 を基準日に 1/5 に完了する）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T3N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let (record, item) = receive_from(
            &mut conn,
            "T3N-A",
            3,
            "2026-12-21",
            Some(w20),
            Some(true),
            None,
        );
        let st_id = start_counted(&mut conn, "T3N-A", 13);

        assert_eq!(
            preview(&conn, st_id, &[]).candidates,
            vec![NextYearCandidate {
                receiving_item_id: item,
                receiving_record_id: record,
                wholesaler_name: "問屋 A".into(),
                year_end_cutoff: "12-20".into(),
                next_year: Some(true),
                receiving_date: "2026-12-21".into(),
                product_code: "T3N-A".into(),
                product_name: "商品T3N-A".into(),
                quantity: 3,
                stock_unit: ProductStockUnit::Pcs,
            }]
        );
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T3N-A"), (10, 3));
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_clamp_unassigned_and_choice() {
        // REQ-205 / SPEC-STK-CNT-D6 完了の確認 / 35 §20.4a / D-178 の O1-5〜O1-7・D-204
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T4N-A", 0);
        seed_product(&conn, "T4N-B", 10);
        seed_product(&conn, "T4N-C", 0);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let assert_nothing = |shown: CompletionPreview, cutoff_exists: bool| {
            assert_eq!((shown.candidates, shown.clamped), (vec![], vec![]));
            assert_eq!(
                (shown.unassigned, shown.cutoff_exists),
                (vec![], cutoff_exists)
            );
        };

        // 境のある問屋が 1 つも無い: 範囲が定まらないので入庫は名指さず、無いことを返す
        let (unassigned, _) = receive_from(&mut conn, "T4N-B", 1, "2026-12-23", None, None, None);
        assert_nothing(preview(&conn, st_id, &[]), false);
        // 境はあっても基準日より前の境が無い: 引く物が無いので名指さない
        let month_end = wholesaler(&conn, "問屋 月末", Some("12-31"));
        receive_from(
            &mut conn,
            "T4N-B",
            1,
            "2026-12-24",
            Some(month_end),
            None,
            None,
        );
        assert_nothing(preview(&conn, st_id, &[]), true);

        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let [a1, b1, c1] = [
            ("T4N-A", 3, "2026-12-21"),
            ("T4N-B", 4, "2026-12-22"),
            ("T4N-C", 4, "2026-12-21"),
        ]
        .map(|(code, quantity, date)| {
            receive_from(&mut conn, code, quantity, date, Some(w20), Some(true), None).1
        });
        // C は登録日が基準日より後の初期在庫 5 を持ち、1/2 に 8 と数える
        initial_on(&conn, "T4N-C", 5, J1);
        recompute(&mut conn, "T4N-C");
        for (code, count, date) in [
            ("T4N-A", 2, "2026-12-28"),
            ("T4N-B", 16, "2026-12-28"),
            ("T4N-C", 8, J2),
        ] {
            save(&mut conn, code, count, date).unwrap();
        }

        // 候補は答えに依らず全部（届いた日・明細 id の順）。在庫 2 に翌年の分 3 の A を名指す
        let clamped = |code: &str, stock_at_base_date, next_year_quantity| NextYearClampedItem {
            product_code: code.into(),
            product_name: format!("商品{code}"),
            stock_unit: ProductStockUnit::Pcs,
            stock_at_base_date,
            next_year_quantity,
        };
        let shown = preview(&conn, st_id, &[]);
        assert_eq!(candidate_ids(&shown), [a1, c1, b1]);
        assert_eq!(shown.clamped, [clamped("T4N-A", 2, 3)]);
        assert_eq!(
            shown.unassigned,
            vec![NextYearUnassignedReceiving {
                receiving_record_id: unassigned,
                receiving_date: "2026-12-23".into(),
                items: vec![NextYearUnassignedItem {
                    product_code: "T4N-B".into(),
                    product_name: "商品T4N-B".into(),
                    quantity: 1,
                    stock_unit: ProductStockUnit::Pcs,
                }],
            }]
        );
        assert!(shown.cutoff_exists);
        // 0 で止まる品は初期在庫の選択（C の初期在庫を外すと 8 − 5 = 3 < 4）と、答え（A の 3 を年内に）で変わる
        let excluded = preview(&conn, st_id, &[("T4N-C", false)]);
        assert_eq!(
            excluded.clamped,
            [clamped("T4N-A", 2, 3), clamped("T4N-C", 3, 4)]
        );
        answer_year(&conn, a1, "12-20", false).unwrap();
        let in_year_a = preview(&conn, st_id, &[("T4N-C", false)]);
        assert_eq!(in_year_a.clamped, [clamped("T4N-C", 3, 4)]);
        assert_eq!(candidate_ids(&in_year_a), [a1, c1, b1]);
        answer_year(&conn, a1, "12-20", true).unwrap();
        answer_year(&conn, b1, "12-20", false).unwrap();

        // 完了を止める理由（C の初期在庫の選択が無い）は、一覧の食い違いより先に返す
        let nothing_shown = CompletionPreview {
            stocktake_id: st_id,
            base_date: B.to_string(),
            ..Default::default()
        };
        guard(finish(&mut conn, &[], nothing_shown));

        // 窓で見せた内容が今と違う完了は、どれも書かずに confirmation_changed で拒む
        let choices = [("T4N-C", true)];
        let shown = preview(&conn, st_id, &choices);
        let stale = |change: &dyn Fn(&mut CompletionPreview)| {
            let mut shown = shown.clone();
            change(&mut shown);
            shown
        };
        for shown in [
            // 候補が欠ける（一覧の後に増えた）・答えが違う
            stale(&|shown| {
                shown.candidates.pop();
            }),
            stale(&|shown| shown.candidates[0].next_year = Some(false)),
            // 候補は同じで、問屋の決まらない入庫が違う
            stale(&|shown| shown.unassigned.clear()),
            stale(&|shown| shown.unassigned[0].receiving_record_id = 99_999),
            // 候補は同じで、境のある問屋の有無が違う
            stale(&|shown| shown.cutoff_exists = false),
        ] {
            let result = finish(&mut conn, &choices, shown);
            assert_stale(&conn, st_id, result);
        }
        // 一覧の後に入れた入庫（候補が増える）と、その取消（候補が消える）も同じ。数は動かない
        let (added, _) = receive_from(
            &mut conn,
            "T4N-B",
            1,
            "2026-12-22",
            Some(w20),
            Some(false),
            Some(true),
        );
        let result = finish(&mut conn, &choices, shown);
        assert_stale(&conn, st_id, result);
        let with_added = preview(&conn, st_id, &choices);
        assert_eq!(with_added.candidates.len(), 4);
        cancel_receiving(&mut conn, added);
        let result = finish(&mut conn, &choices, with_added);
        assert_stale(&conn, st_id, result);

        // 読み直した内容で、B の 4 を年内として確定する
        complete_at(&mut conn, st_id, J5, B, &choices).unwrap();
        // A: max(2 − 3, 0) = 0 で、翌年の分は 0 で止める前の 3
        assert_eq!(next_year_of(&conn, st_id, "T4N-A"), (0, 3));
        // B: 年内と答えた 4 と、問屋を選んでいない 1 は評価に入る
        assert_eq!(next_year_of(&conn, st_id, "T4N-B"), (16, 0));
        assert_eq!(next_year_of(&conn, st_id, "T4N-C"), (4, 4));
        assert_eq!(valuation_of(&conn, st_id, "T4N-C"), (4, Some(true)));
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(60))
        );
    }

    #[test]
    fn test_partner_req108_req205_merge_fills_an_empty_cutoff() {
        // REQ-108・205 / 30 §4.7.5 / SPEC-STK-CNT-D6: 残した側の境が空なら、消した側の境を引き継ぐ。取り消すと空に戻るが、
        // 店が打ち直した境は残る。今の境について聞いていなければ、答えるまで終えられない
        use crate::biz::product_service::{merge_partners, undo_partner_merge, PartnerKind};
        const A: Option<&str> = Some("12-20");
        const END: Option<&str> = Some("12-31");
        // (消す側, 残す側, まとめた後の打ち直し, まとめた後の残す側, 翌年の分, 取り消した後の残す側)
        for (source, target, retyped, merged, after, undone) in [
            (A, None, None, A, 3, None),
            (None, A, None, A, 3, A),
            (A, END, None, END, 0, END),
            (A, A, None, A, 3, A),
            (None, None, None, None, 0, None),
            (A, None, Some(END), A, 3, END),
            (A, None, Some(None), A, 3, None),
        ] {
            let case = format!("{source:?} {target:?} {retyped:?}");
            let (_dir, mut conn) = setup_test_db();
            seed_product(&conn, "NY-MERGE", 0);
            let old = wholesaler(&conn, "旧", source);
            let kept = wholesaler(&conn, "問屋 A", target);
            let (_, item) = receive_from(
                &mut conn,
                "NY-MERGE",
                3,
                "2026-12-22",
                Some(old),
                source.map(|_| true),
                None,
            );
            let st_id = start_counted(&mut conn, "NY-MERGE", 3);
            // (境, 翌年の分, 終えられるか)
            let state = |conn: &DbConnection, id: i64| {
                let row = crate::db::product_repo::find_wholesaler_by_id(conn, id).unwrap();
                let next_year = next_year_breakdown(conn, B).unwrap();
                (
                    row.and_then(|row| row.year_end_cutoff),
                    next_year.quantity("NY-MERGE", Some(true)).unwrap(),
                    preview(conn, st_id, &[]).total_cost.is_some(),
                )
            };
            let owned = |cutoff: Option<&str>| cutoff.map(str::to_string);
            let before = state(&conn, old);
            assert_eq!(
                before,
                (owned(source), source.map_or(0, |_| 3), true),
                "{case}"
            );

            merge_partners(&mut conn, PartnerKind::Wholesaler, old, kept).unwrap();
            if source.is_none() && target.is_some() {
                assert_eq!(state(&conn, kept), (owned(target), 0, false), "{case}");
                answer_year(&conn, item, "12-20", true).unwrap();
            }
            assert_eq!(state(&conn, kept), (owned(merged), after, true), "{case}");
            if let Some(cutoff) = retyped {
                set_cutoff(&conn, kept, cutoff);
            }

            undo_partner_merge(&mut conn).unwrap();
            assert_eq!(state(&conn, kept).0, owned(undone), "{case}");
            assert_eq!(state(&conn, old), before, "{case}");
        }
    }

    /// 棚に 5 つある A（原価 100 円）と、境 12/20 の問屋から 12/24 に届いた 3 つを合わせて、12/28 に 8 と数えた
    /// 棚卸し。戻りは (棚卸し, 問屋, 明細)
    fn eight_with_box(next_year: bool) -> (tempfile::TempDir, DbConnection, i64, i64, i64) {
        let (dir, mut conn) = setup_test_db();
        seed_100(&conn, "A", 5);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let (_, item) = receive_from(
            &mut conn,
            "A",
            3,
            "2026-12-24",
            Some(w20),
            Some(next_year),
            None,
        );
        let st_id = start_counted(&mut conn, "A", 8);
        (dir, conn, st_id, w20, item)
    }

    /// 一覧に出る明細と答え、合計
    fn listed(conn: &DbConnection, st_id: i64) -> (Vec<(i64, Option<bool>)>, Option<i64>) {
        let shown = preview(conn, st_id, &[]);
        let answers = shown.candidates.iter();
        (
            answers
                .map(|c| (c.receiving_item_id, c.next_year))
                .collect(),
            shown.total_cost,
        )
    }

    #[test]
    fn test_complete_stocktake_req205_subtracts_next_year_once() {
        // REQ-205 / SPEC-STK-CNT-D6 の翌年の分 / D-178・D-204 / TD-1014・1759: 翌年に払う箱は、その年だけ引く
        let (_dir, mut conn, st_id, w20, _) = eight_with_box(true);
        let result = complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(result.total_cost, 500);
        assert_eq!(next_year_of(&conn, st_id, "A"), (5, 3));
        // 年明けに 2 つ届く。次の年の棚卸しは、前の年の箱を引かず、答えも聞き直さない
        receive_from(&mut conn, "A", 2, J5, Some(w20), None, None);
        let next = start_on(&mut conn, "2027-12-01T09:00:00");
        save(&mut conn, "A", 9, "2027-12-28").unwrap();
        for cutoff in ["12-20", "11-30"] {
            set_cutoff(&conn, w20, Some(cutoff));
            let shown = preview_completion(
                &conn,
                next,
                "2027-12-31",
                &HashMap::new(),
                &[],
                "2027-12-31",
            )
            .unwrap();
            assert_eq!((shown.candidates.len(), shown.total_cost), (0, Some(900)));
        }
        let result = complete_at(&mut conn, next, "2027-12-31", "2027-12-31", &[]).unwrap();
        assert_eq!(result.total_cost, 900);

        // 同じ日に届いても、伝票が境までなら年内で、引かない
        let (_dir, mut conn, st_id, _, _) = eight_with_box(false);
        let result = complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(result.total_cost, 800);
        assert_eq!(next_year_of(&conn, st_id, "A"), (8, 0));
    }

    #[test]
    fn test_complete_stocktake_req205_needs_year_answers() {
        // REQ-205 / SPEC-STK-CNT-D6 の翌年の分 / D-204 / TD-1759: 今の境への答えだけを使う
        let (_dir, mut conn, st_id, w20, item) = eight_with_box(false);
        assert_eq!(listed(&conn, st_id), (vec![(item, Some(false))], Some(800)));

        // 境を直すと、前の境への答えは使わない。答えるまで合計が出ず、終えられない
        set_cutoff(&conn, w20, Some("11-30"));
        assert_eq!(listed(&conn, st_id), (vec![(item, None)], None));
        let result = complete_at(&mut conn, st_id, J5, B, &[]);
        assert_stale(&conn, st_id, result);
        // 答え直していなければ、境が元に戻ると、前の答えがまた効く
        set_cutoff(&conn, w20, Some("12-20"));
        assert_eq!(listed(&conn, st_id), (vec![(item, Some(false))], Some(800)));
        // 店が境を空にすると、一覧に出ず、引かない
        set_cutoff(&conn, w20, None);
        assert_eq!(listed(&conn, st_id), (vec![], Some(800)));

        // 前の境への答えは書けない。今の境へ答えると終えられ、何度替えても一覧に残る
        set_cutoff(&conn, w20, Some("11-30"));
        assert!(matches!(
            answer_year(&conn, item, "12-20", true),
            Err(BizError::ValidationFailed(_))
        ));
        assert_eq!(listed(&conn, st_id), (vec![(item, None)], None));
        for (next_year, total) in [(true, 500), (false, 800), (true, 500)] {
            answer_year(&conn, item, "11-30", next_year).unwrap();
            assert_eq!(
                listed(&conn, st_id),
                (vec![(item, Some(next_year))], Some(total))
            );
        }
        // 見せた後に答えが変わった一覧では終えない
        let shown = preview(&conn, st_id, &[]);
        answer_year(&conn, item, "11-30", false).unwrap();
        let result = finish(&mut conn, &[], shown);
        assert_stale(&conn, st_id, result);

        // 聞かずに入れた仕入れ（境を後から付けた問屋）も、答えるまで終えられない
        let late = wholesaler(&conn, "後で締め", None);
        let (late_record, late_item) = receive_from(
            &mut conn,
            "A",
            1,
            "2026-12-26",
            Some(late),
            None,
            Some(true),
        );
        assert_eq!(listed(&conn, st_id), (vec![(item, Some(false))], Some(800)));
        crate::biz::product_service::update_wholesaler(&conn, late, "後で締め", Some("12-20"))
            .unwrap();
        assert_eq!(
            listed(&conn, st_id),
            (vec![(item, Some(false)), (late_item, None)], None)
        );
        // 取り消した仕入れは一覧に出ず、引かず、答えられない
        answer_year(&conn, late_item, "12-20", true).unwrap();
        assert_eq!(listed(&conn, st_id).1, Some(700));
        cancel_receiving(&mut conn, late_record);
        assert_eq!(listed(&conn, st_id), (vec![(item, Some(false))], Some(800)));
        assert!(answer_year(&conn, late_item, "12-20", false).is_err());

        answer_year(&conn, item, "11-30", true).unwrap();
        let result = complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(result.total_cost, 500);
    }

    #[test]
    fn test_stocktake_record_req206_year_switch_shows_difference() {
        // REQ-206 / SPEC-STK-CNT-D6 の完了の後 / SPEC-STK-VAL-D6 非遡及 / D-204
        // (答え, 終えた額, 答えの無い分の差の両端, 逆の答えの差)
        for (answer, total, ends, reversed) in [
            (true, 500, ("0", "300"), "300"),
            (false, 800, ("-300", "0"), "-300"),
        ] {
            let (_dir, mut conn, st_id, w20, item) = eight_with_box(answer);
            complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
            let kept = next_year_of(&conn, st_id, "A");
            let after = |conn: &DbConnection| {
                let detail = record(conn, st_id);
                assert_eq!(detail.total_cost, Some(total), "終えた額は変わらない");
                assert_eq!(
                    next_year_of(conn, st_id, "A"),
                    kept,
                    "終えた明細も変わらない"
                );
                detail.after_completion.unwrap()
            };
            let no_diff = AfterCompletionDiff {
                confirmed: vec![],
                recheck: vec![],
                confirmed_total_yen: "0".into(),
            };
            assert_eq!(after(&conn), no_diff);

            // 境を直すと答えが無くなり、確かな差でなく、数え直しが要る差の側に幅で出る
            set_cutoff(&conn, w20, Some("11-30"));
            let diff = after(&conn);
            assert!(diff.confirmed.is_empty());
            assert_eq!(diff.confirmed_total_yen, "0");
            let [entry] = &diff.recheck[..] else {
                panic!("{diff:?}")
            };
            assert_eq!(
                (
                    entry.stock_at_base_date_low,
                    entry.stock_at_base_date_high,
                    entry.valuation_diff_low_yen.as_deref(),
                    entry.valuation_diff_high_yen.as_deref(),
                ),
                (Some(5), Some(8), Some(ends.0), Some(ends.1))
            );
            // 同じ答えを付け直すと差が消え、逆の答えは確かな差になる
            answer_year(&conn, item, "11-30", answer).unwrap();
            assert_eq!(after(&conn), no_diff);
            answer_year(&conn, item, "11-30", !answer).unwrap();
            let diff = after(&conn);
            assert!(diff.recheck.is_empty());
            assert_eq!(diff.confirmed_total_yen, reversed);
        }

        // 12/30 に 10 と数えて 1,000 円で終え、12/29 に届いた 2 つを「まだ」で入れると、戻した評価に足される
        let (_dir, mut conn, st_id) = completed(&[("A", 10)]);
        assert_eq!(total(&conn, st_id), 1_000);
        receive_from(&mut conn, "A", 2, "2026-12-29", None, None, Some(false));
        let diff = record(&conn, st_id).after_completion.unwrap();
        assert_eq!(
            (diff.recheck.len(), diff.confirmed_total_yen.as_str()),
            (0, "200")
        );
        let st_id = reopen(&mut conn, st_id);
        assert_eq!(finish_with(&mut conn, st_id, &[], &[]), 1_200);

        // 2 と数えて終え、年明けに 3 と数え、12/29 に届いた 1 つを「はい」で入れて戻す。「はい」は 3 の数への答えで、
        // 前の 2 とは日付で決める。1 本目の一覧に 2 と 3 が出て、今の数を選ぶと 300 円
        let (_dir, mut conn, st_id) = completed(&[("A", 2)]);
        save(&mut conn, "A", 3, J3).unwrap();
        receive_from(&mut conn, "A", 1, "2026-12-29", None, None, Some(true));
        let st_id = reopen(&mut conn, st_id);
        let shown = pick(&conn, st_id, &[], &[]);
        assert_eq!(shown.total_cost, Some(200));
        let [change] = &shown.changes[..] else {
            panic!("{shown:?}")
        };
        assert_eq!(
            (
                change.previous.as_ref().unwrap().quantity,
                change.current.quantity
            ),
            (2, 3)
        );
        assert_eq!(
            finish_with(&mut conn, st_id, &[], &[("A", true, false)]),
            300
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_with_next_year() {
        // REQ-206 / SPEC-STK-CNT-D6 完了の後の差 / 35 §20.6a・65 / D-178・D-204
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T6N-P1", 4);
        seed_product(&conn, "T6N-P2", 4);
        seed_product(&conn, "T6N-R", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        // P1・P2: 12/20 に 4 と数えた後に、同じ品の翌年の候補 a・b（各 2）が届く（基準日の在庫 8）
        for code in ["T6N-P1", "T6N-P2"] {
            save(&mut conn, code, 4, "2026-12-20").unwrap();
        }
        // P1 は a を、P2 は b を年内と答える
        let [a1_record, _, a2_record, _] = [
            ("T6N-P1", "2026-12-21", false),
            ("T6N-P1", "2026-12-22", true),
            ("T6N-P2", "2026-12-21", true),
            ("T6N-P2", "2026-12-22", false),
        ]
        .map(|(code, date, next_year)| {
            receive_from(&mut conn, code, 2, date, Some(w20), Some(next_year), None).0
        });
        // R: 翌年の候補 3 を含めて 1/2 に 13 と数える
        let year = Some(true);
        receive_from(&mut conn, "T6N-R", 3, "2026-12-21", Some(w20), year, None);
        save(&mut conn, "T6N-R", 13, J2).unwrap();
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T6N-P1"), (6, 2));
        assert_eq!(next_year_of(&conn, st_id, "T6N-P2"), (6, 2));
        assert_eq!(next_year_of(&conn, st_id, "T6N-R"), (10, 3));
        // 確定の直後は差が無い（翌年の分を引いて比べ、年内と答えた明細をまた引かない）
        let no_diff = AfterCompletionDiff {
            confirmed: vec![],
            recheck: vec![],
            confirmed_total_yen: "0".into(),
        };
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), no_diff);

        // 完了の後に、P1 は年内の a を、P2 は翌年として引いた a を取り消す。
        // R には計数と同じ日（1/2）の振替 4 を入れる（決まらない記録）
        cancel_receiving(&mut conn, a1_record);
        cancel_receiving(&mut conn, a2_record);
        transfer(&mut conn, "T6N-R", 4, J2);
        assert_eq!(
            record(&conn, st_id).after_completion.unwrap(),
            AfterCompletionDiff {
                // P1: 在庫 6 から残った翌年の分 b の 2 を引いて 4（評価数量 6 との差 −2）。
                // P2: 在庫 6、残った b は年内なので引かず 6（差なし。翌年の分の取消で偽の差を出さない）
                confirmed: vec![AfterCompletionDiffItem {
                    product_code: "T6N-P1".into(),
                    product_name: "商品T6N-P1".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 6,
                    stock_at_base_date: 4,
                    stock_at_base_date_low: None,
                    stock_at_base_date_high: None,
                    valuation_diff_yen: "-6".into(),
                    valuation_diff_low_yen: None,
                    valuation_diff_high_yen: None,
                }],
                // R: 範囲 9〜13 の両端と在庫 13 から翌年の分 3 を引く（表示の欄も円の差も引いた後の数）
                recheck: vec![AfterCompletionDiffItem {
                    product_code: "T6N-R".into(),
                    product_name: "商品T6N-R".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 10,
                    stock_at_base_date: 10,
                    stock_at_base_date_low: Some(6),
                    stock_at_base_date_high: Some(10),
                    valuation_diff_yen: "0".into(),
                    valuation_diff_low_yen: Some("-12".into()),
                    valuation_diff_high_yen: Some("0".into()),
                }],
                confirmed_total_yen: "-6".into(),
            }
        );
        // 境を直して R の 3 の答えも無くなると、範囲 9〜13 の下の端からだけ 3 を引く
        set_cutoff(&conn, w20, Some("11-30"));
        let diff = record(&conn, st_id).after_completion.unwrap();
        let ends = |item: &AfterCompletionDiffItem| {
            (
                item.product_code.clone(),
                item.stock_at_base_date_low,
                item.stock_at_base_date_high,
            )
        };
        assert_eq!(
            diff.recheck.iter().map(ends).collect::<Vec<_>>(),
            [
                ("T6N-P1".to_string(), Some(4), Some(6)),
                ("T6N-P2".to_string(), Some(4), Some(6)),
                ("T6N-R".to_string(), Some(6), Some(13)),
            ]
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_next_year_frozen() {
        // REQ-206 / SPEC-STK-VAL-D6 非遡及 / D-178（Test Plan T7）: 完了の後の取消と境の変更で、評価数量・
        // 翌年の分・総額は変わらない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T7N-P", 10);
        seed_product(&conn, "T7N-Q", 0);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let [p_record, _] = ["T7N-P", "T7N-Q"].map(|code| {
            receive_from(
                &mut conn,
                code,
                3,
                "2026-12-21",
                Some(w20),
                Some(true),
                None,
            )
            .0
        });
        let st_id = start_counted(&mut conn, "T7N-P", 13);
        save(&mut conn, "T7N-Q", 2, "2026-12-28").unwrap();
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        let frozen = |conn: &DbConnection| {
            let detail = record(conn, st_id);
            let items: Vec<_> = detail
                .items
                .iter()
                .map(|item| (item.valuation_quantity, item.next_year_quantity))
                .collect();
            (detail.total_cost, items, detail.after_completion.unwrap())
        };
        // Q は在庫 2 に翌年の分 3: 評価数量 0、翌年の分は 0 で止める前の 3
        let values = (Some(30), vec![(10, 3), (0, 3)]);
        let (total, items, diff) = frozen(&conn);
        assert_eq!((total, items), values);
        assert!(diff.confirmed.is_empty() && diff.recheck.is_empty());

        // 完了の後に P の入庫を取り消し、問屋の境を外す
        cancel_receiving(&mut conn, p_record);
        set_cutoff(&conn, w20, None);
        let (total, items, diff) = frozen(&conn);
        assert_eq!((total, items), values, "保存した値は変わらない");
        assert_eq!(next_year_of(&conn, st_id, "T7N-Q"), (0, 3));
        // 参考の差は今の記録と今の境で出る（境が無いので引かない: P 13 − 10、Q 2 − 0）
        let stocks: Vec<_> = diff
            .confirmed
            .iter()
            .map(|item| (item.product_code.as_str(), item.stock_at_base_date))
            .collect();
        assert_eq!(stocks, [("T7N-P", 13), ("T7N-Q", 2)]);
        assert_eq!(diff.confirmed_total_yen, "15");
    }

    // =====================================================================
    // 戻す・やめる・見せた一覧（TD-1758・1766・1768、35「完了」。原価はどれも 100 円）
    // =====================================================================

    /// 原価 100 円の商品
    fn seed_100(conn: &DbConnection, code: &str, stock: i64) {
        seed_product_custom(conn, code, false, stock, 10_000);
    }

    /// 日付 `date` に登録した商品（初期在庫の日付も登録日）
    fn seed_late(conn: &mut DbConnection, code: &str, stock: i64, cost_centi: i64, date: &str) {
        seed_product_custom(conn, code, false, 0, cost_centi);
        initial_on(conn, code, stock, date);
        recompute(conn, code);
    }

    /// 商品の画面の「原価を替える」（履歴も書く）
    fn set_cost(conn: &mut DbConnection, code: &str, yen: i64) {
        let input = serde_json::json!({
            "product_code": code, "new_selling_price": 500, "new_cost_price_centi": yen * 100,
            "assign_supplier_id": null,
        });
        crate::biz::product_service::revise_product_price(
            conn,
            serde_json::from_value(input).unwrap(),
        )
        .unwrap();
    }

    /// 12/30 に商品を全部数えて、1/5 に基準日 12/31 で終えた棚卸し
    fn completed(products: &[(&str, i64)]) -> (tempfile::TempDir, DbConnection, i64) {
        let (dir, mut conn) = setup_test_db();
        for (code, stock) in products {
            seed_100(&conn, code, *stock);
        }
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        for (code, stock) in products {
            save(&mut conn, code, *stock, B1).unwrap();
        }
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        (dir, conn, st_id)
    }

    fn total(conn: &DbConnection, st_id: i64) -> i64 {
        record(conn, st_id).total_cost.unwrap()
    }

    fn reopen(conn: &mut DbConnection, st_id: i64) -> i64 {
        reopen_stocktake(conn, st_id).unwrap().id
    }

    /// 商品ごとの選び（商品, 今の数を使う, 今の原価を使う）で読む一覧。載せない商品は初めの選び
    fn pick(
        conn: &DbConnection,
        st_id: i64,
        initial: &[(&str, bool)],
        picks: &[(&str, bool, bool)],
    ) -> CompletionPreview {
        let picks: Vec<_> = picks
            .iter()
            .map(|(code, count, cost)| StocktakeChangeChoice {
                product_code: code.to_string(),
                use_current_count: *count,
                use_current_cost: *cost,
            })
            .collect();
        preview_completion(conn, st_id, B, &choice_map(initial), &picks, J5).unwrap()
    }

    /// 見せた一覧 `shown` のまま終える（画面との往復と同じに、JSON を通す）
    fn finish(
        conn: &mut DbConnection,
        initial: &[(&str, bool)],
        shown: CompletionPreview,
    ) -> Result<StocktakeResult, BizError> {
        let shown = serde_json::from_value(serde_json::to_value(shown).unwrap()).unwrap();
        complete_stocktake(conn, &request(J5, &choice_map(initial), shown))
    }

    /// 選んで終えたときの総額
    fn finish_with(
        conn: &mut DbConnection,
        st_id: i64,
        initial: &[(&str, bool)],
        picks: &[(&str, bool, bool)],
    ) -> i64 {
        let shown = pick(conn, st_id, initial, picks);
        finish(conn, initial, shown).unwrap().total_cost
    }

    /// 一覧の（商品, 前の数, 今の数, 今の数を使うか）
    fn count_changes(shown: &CompletionPreview) -> Vec<(&str, Option<i64>, i64, bool)> {
        shown
            .changes
            .iter()
            .map(|change| {
                (
                    change.product_code.as_str(),
                    change.previous.as_ref().map(|previous| previous.quantity),
                    change.current.quantity,
                    change.use_current_count,
                )
            })
            .collect()
    }

    /// 原価が前と違う商品の（商品, 前の額, 今の額）
    fn cost_changes(shown: &CompletionPreview) -> Vec<(&str, i64, i64)> {
        shown
            .changes
            .iter()
            .filter_map(|change| {
                let (previous, current) = (change.previous.as_ref()?, &change.current);
                (previous.cost_price_centi != current.cost_price_centi).then(|| {
                    (
                        change.product_code.as_str(),
                        previous.yen.unwrap(),
                        current.yen.unwrap(),
                    )
                })
            })
            .collect()
    }

    /// T5・T6: 10・100・7 で終えた後、年明けに A を 4 と数え直し、C を 2 つ捨て、D を足し、原価を 9 倍にして戻す
    fn reopened_after_changes() -> (tempfile::TempDir, DbConnection, i64, i64) {
        let (dir, mut conn, first) = completed(&[("A", 10), ("B", 100), ("C", 7)]);
        assert_eq!(total(&conn, first), 11_700);
        save(&mut conn, "A", 4, "2027-01-10").unwrap();
        transfer(&mut conn, "C", -2, "2027-01-11");
        seed_late(&mut conn, "D", 50, 10_000, "2027-01-11");
        conn.execute("UPDATE products SET cost_price_centi = 90000", [])
            .unwrap();
        let second = reopen(&mut conn, first);
        (dir, conn, first, second)
    }

    #[test]
    fn test_reopen_stocktake_req205_same_total_without_changes() {
        // REQ-205 / TD-1758（T5）: 何も選ばずに終えると、前と同じ額。今の在庫と前の記録は変わらない
        let (_dir, mut conn, first, second) = reopened_after_changes();
        let before = serde_json::to_value(record(&conn, first)).unwrap();
        assert_eq!(finish_with(&mut conn, second, &[], &[]), 11_700);
        assert_eq!((copy(&conn, "A").0, copy(&conn, "C").0), (4, 5));
        let last = record(&conn, second);
        assert_eq!(last.items.len(), 3);
        let replaces = last.replaces.unwrap();
        assert_eq!(
            (replaces.stocktake_id, replaces.total_cost),
            (first, 11_700)
        );
        let mut after = serde_json::to_value(record(&conn, first)).unwrap();
        assert_eq!(after["replaced_by"], second);
        after["replaced_by"] = serde_json::Value::Null;
        assert_eq!(after, before);
    }

    #[test]
    fn test_reopen_stocktake_req205_uses_counts_after_reopen() {
        // REQ-205 / TD-1766（T6）: 戻した後に数えた商品は、選ばなくても今の数で終える
        let (_dir, mut conn, _first, second) = reopened_after_changes();
        finish_with(&mut conn, second, &[], &[]);
        let third = reopen(&mut conn, second);
        save(&mut conn, "B", 10, "2027-01-13").unwrap();
        assert_eq!(finish_with(&mut conn, third, &[], &[]), 2_700);
        // 差は、初めの棚卸しを始める前の数と比べる（B は前に打った 100 との差でも −90 になるので、
        // 打ち直しの比べは下の P で見分ける）
        let differences: Vec<_> = record(&conn, third)
            .items
            .into_iter()
            .map(|item| (item.product_code, item.count_value, item.difference))
            .collect();
        assert_eq!(
            differences,
            [
                ("A".to_string(), Some(10), Some(0)),
                ("B".to_string(), Some(10), Some(-90)),
                ("C".to_string(), Some(7), Some(0)),
            ]
        );

        // 始める前に 6 と数え、始めた後に 1 つ捨て、44、4 の順に打つ。差は 5 と比べて −1（44 と比べた −40 でない）
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "P", 9);
        save(&mut conn, "P", 6, D2).unwrap();
        let st_id = start(&mut conn);
        transfer(&mut conn, "P", -1, D1);
        save(&mut conn, "P", 44, D).unwrap();
        save(&mut conn, "P", 4, D).unwrap();
        complete(&mut conn, st_id).unwrap();
        assert_eq!(record(&conn, st_id).items[0].difference, Some(-1));
        // 戻して 3 と打ち直しても、初めの棚卸しを始める前の数と比べる
        let again = reopen(&mut conn, st_id);
        save(&mut conn, "P", 3, D).unwrap();
        complete(&mut conn, again).unwrap();
        assert_eq!(record(&conn, again).items[0].difference, Some(-2));
    }

    #[test]
    fn test_reopen_stocktake_req205_only_latest_and_same_base_date() {
        // REQ-205 / TD-1758（T7）: 戻せるのは、いちばん新しく終えた棚卸しだけ。基準日は前と同じ日だけ
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let second = start_on(&mut conn, "2027-12-01T09:00:00");
        let refused_while_active = reopen_stocktake(&mut conn, first);
        assert!(matches!(
            refused_while_active,
            Err(BizError::StocktakeInProgress(_))
        ));
        save(&mut conn, "A", 9, "2027-12-30").unwrap();
        complete_as_shown(&mut conn, second, "2027-12-31", "2028-01-05").unwrap();
        for id in [first, 99_999] {
            assert!(matches!(
                reopen_stocktake(&mut conn, id),
                Err(BizError::ValidationFailed(_))
            ));
        }
        assert_eq!(table_rows(&conn, "stocktakes"), 2);

        let third = reopen(&mut conn, second);
        assert!(matches!(
            reopen_stocktake(&mut conn, second),
            Err(BizError::StocktakeInProgress(_))
        ));
        assert!(matches!(
            complete_as_shown(&mut conn, third, "2027-12-30", "2028-01-06"),
            Err(BizError::ValidationFailed(message))
                if message == "戻した棚卸しは、前と同じ基準日で終えてください"
        ));
        assert_nothing_written(&conn, third);
        // 進行中の間の「前回」は、戻した棚卸しでも、その前の年に終えたもの
        let last = |conn: &DbConnection| {
            get_last_completed_stocktake(conn)
                .unwrap()
                .unwrap()
                .stocktake_id
        };
        assert_eq!(last(&conn), first);
        // 戻した日の年から求める下限は当てない。3 年後に戻しても、前と同じ日で終えられる
        conn.execute(
            "UPDATE stocktakes SET started_at = '2030-03-01T09:00:00' WHERE id = ?1",
            [third],
        )
        .unwrap();
        complete_as_shown(&mut conn, third, "2027-12-31", "2030-03-01").unwrap();
        assert_eq!(last(&conn), third);

        // D-167: PC の日付を 12/30 に戻すと、前と同じ 12/31 でも、一覧の読取りと終える関数の両方が断る
        let fourth = reopen(&mut conn, third);
        let (base, today) = ("2027-12-31", "2027-12-30");
        let refused = |result: Result<(), BizError>| matches!(result, Err(BizError::ValidationFailed(m)) if m == "基準日に未来の日付は選べません");
        let shown = preview_completion(&conn, fourth, base, &HashMap::new(), &[], today);
        assert!(refused(shown.map(|_| ())));
        let completed = complete_as_shown(&mut conn, fourth, base, today);
        assert!(refused(completed.map(|_| ())));
        assert_nothing_written(&conn, fourth);
    }

    /// 記録の一覧での棚卸しの状態
    fn listed_status(conn: &DbConnection, st_id: i64) -> String {
        let query = crate::db::InventoryRecordQuery {
            record_type: Some("stocktake".to_string()),
            date_from: None,
            date_to: None,
            record_id: Some(st_id),
            product_keyword: None,
            department_id: None,
            status: None,
            page: 1,
            per_page: 50,
        };
        let result = crate::db::disposal_repo::list_inventory_records(conn, &query).unwrap();
        result.items[0].status.clone()
    }

    #[test]
    fn test_cancel_stocktake_req205_reopened_restores_previous() {
        // REQ-205・REQ-206 / TD-1758（T8）: 戻してやめると、前に終えた記録がそのまま有効に残り、また戻せる
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let second = reopen(&mut conn, first);
        assert_eq!(listed_status(&conn, first), "active");
        assert_eq!(record(&conn, first).replaced_by, None);
        cancel_stocktake(&mut conn, second).unwrap();
        assert_eq!(table_rows(&conn, "stocktakes"), 1);
        assert_eq!((total(&conn, first), count_rows(&conn)), (1_000, 1));
        assert_eq!(record(&conn, first).items.len(), 1);
        assert_eq!(listed_status(&conn, first), "active");

        let third = reopen(&mut conn, first);
        finish_with(&mut conn, third, &[], &[]);
        assert_eq!(listed_status(&conn, first), "replaced");
        assert_eq!(listed_status(&conn, third), "active");
        // 終えた棚卸しと無い棚卸しは、やめられない
        assert!(matches!(
            cancel_stocktake(&mut conn, third),
            Err(BizError::StocktakeNotInProgress(_))
        ));
        assert!(matches!(
            cancel_stocktake(&mut conn, 99_999),
            Err(BizError::NotFound(_))
        ));
        assert_eq!(table_rows(&conn, "stocktakes"), 2);
    }

    #[test]
    fn test_stocktake_record_req206_stays_fixed_and_shows_late_records() {
        // REQ-206・REQ-207 / SPEC-STK-CNT-D6 完了の後の差 / 35・65（T9）
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let fixed = |conn: &DbConnection, st_id: i64| {
            let item = record(conn, st_id).items.remove(0);
            (item.count_value, item.valuation_quantity, item.difference)
        };
        let late = |conn: &DbConnection| {
            record(conn, first)
                .after_completion
                .unwrap()
                .confirmed_total_yen
        };
        // 12/31 の振替で増えた 2 つを後で入れ、年明けに数え直す
        transfer(&mut conn, "A", 2, B);
        assert_eq!(
            (late(&conn).as_str(), fixed(&conn, first)),
            ("200", (Some(10), 10, Some(0)))
        );
        save(&mut conn, "A", 99, J5).unwrap();
        assert_eq!(
            (late(&conn).as_str(), fixed(&conn, first)),
            ("200", (Some(10), 10, Some(0)))
        );
        // 戻して、前の計数のまま終える
        let second = reopen(&mut conn, first);
        assert_eq!(finish_with(&mut conn, second, &[], &[]), 1_200);
        assert_eq!(fixed(&conn, second), (Some(10), 12, Some(0)));
        // 2 回の評価に使った計数は履歴で 1 行のままで、後の記録を指す
        let query = serde_json::json!({
            "product_codes": ["A"], "date_from": null, "date_to": null,
            "group": null, "page": 1, "per_page": 50,
        });
        let history = crate::biz::inventory_service::list_stock_history(
            &conn,
            &serde_json::from_value(query).unwrap(),
        )
        .unwrap();
        let counts: Vec<_> = history
            .items
            .iter()
            .filter_map(|row| row.item.count.as_ref())
            .map(|count| (count.count_value, count.stocktake_id))
            .collect();
        assert_eq!(counts, [(99, None), (10, Some(second))]);
    }

    #[test]
    fn test_reopen_stocktake_req205_lists_and_applies_changes() {
        // REQ-205 / TD-1766・1768（T11）: 前と違う商品だけを一覧に出し、数と原価を別々に選べる
        // --- 原価の選び。A は 1,000 円と打ち間違えて終えた
        let (_dir, mut conn) = setup_test_db();
        let products = [("A", 5), ("B", 3), ("C", 2), ("E", 1), ("F", 4)];
        for (code, stock) in products {
            seed_100(&conn, code, stock);
        }
        set_cost(&mut conn, "A", 1_000);
        let first = start_on(&mut conn, "2026-12-01T09:00:00");
        for (code, stock) in products {
            save(&mut conn, code, stock, B1).unwrap();
        }
        assert_eq!(finish_with(&mut conn, first, &[], &[]), 6_000);
        set_cost(&mut conn, "A", 100); // 直した
        set_cost(&mut conn, "B", 130); // 値上げ
        set_cost(&mut conn, "C", 200); // 変えて元に戻した
        set_cost(&mut conn, "C", 100);
        // 商品の表に直に書いた原価（履歴なし）も拾う
        conn.execute(
            "UPDATE products SET cost_price_centi = 12000 WHERE product_code = 'F'",
            [],
        )
        .unwrap();
        seed_late(&mut conn, "D", 7, 30_000, "2027-01-04");
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!(
            cost_changes(&shown),
            [("A", 5_000, 500), ("B", 300, 390), ("F", 400, 480)]
        );
        assert_eq!(
            count_changes(&shown),
            [
                ("A", Some(5), 5, false),
                ("B", Some(3), 3, false),
                ("D", None, 7, false),
                ("F", Some(4), 4, false),
            ]
        );
        assert_eq!(finish(&mut conn, &[], shown).unwrap().total_cost, 6_000);
        // A だけ今の原価にし、D を数えて、基準日にあったと答える
        let third = reopen(&mut conn, second);
        save(&mut conn, "D", 7, J5).unwrap();
        let only_a = [("A", false, true)];
        let shown = pick(&conn, third, &[], &only_a);
        assert_eq!(shown.total_cost, None);
        assert_eq!(
            blocked(finish(&mut conn, &[], shown)),
            [(
                "D".to_string(),
                CompletionBlockReason::InitialStockAfterBaseDate
            )]
        );
        assert_eq!(
            finish_with(&mut conn, third, &[("D", true)], &only_a),
            3_600
        );
        // もう一度戻すと、選んだ商品は消え、前の答えも引き継ぐ
        let fourth = reopen(&mut conn, third);
        let shown = pick(&conn, fourth, &[], &[]);
        assert_eq!(cost_changes(&shown), [("B", 300, 390), ("F", 400, 480)]);
        assert_eq!(shown.changes.len(), 2);
        // 「基準日には無かった」と選び直すと、前の答えに勝ち、D の 7 × 300 円が抜ける
        let without_d = pick(&conn, fourth, &[("D", false)], &[]);
        assert_eq!(without_d.total_cost, Some(1_500));
        assert_eq!(finish(&mut conn, &[], shown).unwrap().total_cost, 3_600);

        // --- 長さの商品は 1 m あたりの原価
        let (_dir, mut conn) = setup_test_db();
        seed_product_with_unit(&conn, "M", "m", 250, 10_000);
        let first = start_on(&mut conn, "2026-12-01T09:00:00");
        save(&mut conn, "M", 250, B1).unwrap();
        assert_eq!(finish_with(&mut conn, first, &[], &[]), 250);
        set_cost(&mut conn, "M", 200);
        let second = reopen(&mut conn, first);
        assert_eq!(
            cost_changes(&pick(&conn, second, &[], &[])),
            [("M", 250, 500)]
        );
        assert_eq!(
            finish_with(&mut conn, second, &[], &[("M", false, true)]),
            500
        );

        // --- 戻す前に直した数も出る。選ぶと入る
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        save(&mut conn, "A", 12, J2).unwrap();
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!(count_changes(&shown), [("A", Some(10), 12, false)]);
        assert_eq!(shown.total_cost, Some(1_000));
        assert_eq!(
            finish_with(&mut conn, second, &[], &[("A", true, false)]),
            1_200
        );

        // --- 数と原価の両方が変わった 1 商品（前 10 個・100 円、今 4 個・130 円）。片方だけを選べる
        for (use_count, use_cost, quantity, cost_centi, yen) in [
            (false, false, 10, 10_000, 1_000),
            (true, false, 4, 10_000, 400),
            (false, true, 10, 13_000, 1_300),
            (true, true, 4, 13_000, 520),
        ] {
            let (_dir, mut conn, first) = completed(&[("A", 10)]);
            save(&mut conn, "A", 4, J2).unwrap();
            set_cost(&mut conn, "A", 130);
            let second = reopen(&mut conn, first);
            let shown = pick(&conn, second, &[], &[("A", use_count, use_cost)]);
            assert_eq!(
                (shown.changes[0].yen, shown.total_cost),
                (Some(yen), Some(yen))
            );
            assert_eq!(finish(&mut conn, &[], shown).unwrap().total_cost, yen);
            let item = &record(&conn, second).items[0];
            assert_eq!(
                (
                    item.count_value,
                    item.valuation_quantity,
                    item.valuation_cost_price_centi
                ),
                (Some(quantity), quantity, cost_centi)
            );
        }

        // --- 戻した後に直すと初めから今の数。やめてまた戻すと、戻す前に直した数になる
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let second = reopen(&mut conn, first);
        save(&mut conn, "A", 12, J2).unwrap();
        assert_eq!(
            count_changes(&pick(&conn, second, &[], &[])),
            [("A", Some(10), 12, true)]
        );
        cancel_stocktake(&mut conn, second).unwrap();
        let third = reopen(&mut conn, first);
        assert_eq!(
            count_changes(&pick(&conn, third, &[], &[])),
            [("A", Some(10), 12, false)]
        );
        assert_eq!(
            finish_with(&mut conn, third, &[], &[("A", true, false)]),
            1_200
        );

        // --- 終えた後に登録した商品。入れるなら、数と、基準日にあったかの答えが要る
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        seed_late(&mut conn, "D", 7, 10_000, J2);
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!(count_changes(&shown), [("D", None, 7, false)]);
        assert_eq!(
            (shown.changes[0].yen, shown.total_cost),
            (None, Some(1_000))
        );
        let shown = pick(&conn, second, &[], &[("D", true, true)]);
        assert_eq!(
            blocked(finish(&mut conn, &[], shown)),
            [
                ("D".to_string(), CompletionBlockReason::Uncounted),
                (
                    "D".to_string(),
                    CompletionBlockReason::InitialStockAfterBaseDate
                ),
            ]
        );
        save(&mut conn, "D", 7, J3).unwrap();
        assert_eq!(finish_with(&mut conn, second, &[("D", true)], &[]), 1_700);
        let third = reopen(&mut conn, second);
        let shown = pick(&conn, third, &[], &[]);
        assert_eq!((shown.changes.len(), shown.total_cost), (0, Some(1_700)));

        // --- 戻した後の普段の数え直しは、前のままを選んで外せる
        let (_dir, mut conn, first) = completed(&[("A", 7)]);
        let second = reopen(&mut conn, first);
        save(&mut conn, "A", 6, J5).unwrap();
        assert_eq!(
            count_changes(&pick(&conn, second, &[], &[])),
            [("A", Some(7), 6, true)]
        );
        assert_eq!(
            finish_with(&mut conn, second, &[], &[("A", false, false)]),
            700
        );
        assert_eq!(copy(&conn, "A").0, 6);

        // --- 基準日の時点の在庫が同じになる数え直しは出さない
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        transfer(&mut conn, "A", -3, J2);
        save(&mut conn, "A", 7, J3).unwrap();
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!((shown.changes, shown.total_cost), (vec![], Some(1_000)));

        // --- 前の数だけが数え直しになる: 前は 9〜10 で額なし、今は 9 で 900 円
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        transfer(&mut conn, "A", -1, B1);
        save(&mut conn, "A", 9, J3).unwrap();
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        let change = &shown.changes[0];
        let side = |basis: &StocktakeBasis| {
            (
                basis.quantity,
                basis.quantity_low,
                basis.quantity_high,
                basis.yen,
            )
        };
        assert_eq!(
            side(change.previous.as_ref().unwrap()),
            (9, Some(9), Some(10), None)
        );
        assert_eq!(side(&change.current), (9, None, None, Some(900)));
        assert_eq!((change.yen, shown.total_cost), (None, None));
        assert_eq!(
            blocked(finish(&mut conn, &[], shown)),
            [("A".to_string(), CompletionBlockReason::Recheck)]
        );
        assert_eq!(
            finish_with(&mut conn, second, &[], &[("A", true, false)]),
            900
        );
    }

    #[test]
    fn test_complete_stocktake_req205_refuses_a_stale_list() {
        // REQ-205 / 35「完了」（T12）: 見せた一覧と今が 1 つでも違えば、書かずに読み直させる。読み直せば終えられる
        // --- 110 円と見せて今の原価を選び、130 円に変えてから終える
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        set_cost(&mut conn, "A", 110);
        let second = reopen(&mut conn, first);
        let current_cost = [("A", false, true)];
        let shown = pick(&conn, second, &[], &current_cost);
        assert_eq!(shown.total_cost, Some(1_100));
        set_cost(&mut conn, "A", 130);
        let result = finish(&mut conn, &[], shown);
        assert_stale(&conn, second, result);
        assert_eq!(finish_with(&mut conn, second, &[], &current_cost), 1_300);

        // --- 一覧に出ない商品の廃棄（12/31 の 1 つ）で額が変わる
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let second = reopen(&mut conn, first);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!((shown.changes.len(), shown.total_cost), (0, Some(1_000)));
        transfer(&mut conn, "A", -1, B);
        let result = finish(&mut conn, &[], shown);
        assert_stale(&conn, second, result);
        assert_eq!(finish_with(&mut conn, second, &[], &[]), 900);

        // --- 始めた棚卸しで、見せた後に数と原価を直す
        let counted = || {
            let (dir, mut conn) = setup_test_db();
            seed_100(&conn, "A", 10);
            let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
            save(&mut conn, "A", 10, B1).unwrap();
            (dir, conn, st_id)
        };
        let (_dir, mut conn, st_id) = counted();
        let shown = pick(&conn, st_id, &[], &[]);
        set_cost(&mut conn, "A", 130);
        save(&mut conn, "A", 9, B1).unwrap();
        let result = finish(&mut conn, &[], shown);
        assert_stale(&conn, st_id, result);
        assert_eq!(finish_with(&mut conn, st_id, &[], &[]), 1_170);

        // --- やめる前の棚卸しの一覧を、戻し直した棚卸しに送る（中身は ID のほか同じ）
        let (_dir, mut conn, first) = completed(&[("A", 10)]);
        let second = reopen(&mut conn, first);
        let old = pick(&conn, second, &[], &[]);
        cancel_stocktake(&mut conn, second).unwrap();
        let third = reopen(&mut conn, first);
        assert_ne!(second, third, "ID を使い回さない");
        let mut stale = request(J5, &HashMap::new(), old);
        stale.stocktake_id = third;
        let result = complete_stocktake(&mut conn, &stale);
        assert_stale(&conn, third, result);
        assert_eq!(finish_with(&mut conn, third, &[], &[]), 1_000);

        // --- 見せた後に、同じ日に同じ数をもう一度打つ（違うのは計数の ID だけ）
        let (_dir, mut conn, first) = completed(&[("A", 8)]);
        let second = reopen(&mut conn, first);
        save(&mut conn, "A", 6, J5).unwrap();
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!(shown.total_cost, Some(600));
        let seen = shown.changes[0].current.count_id.unwrap();
        save(&mut conn, "A", 6, J5).unwrap();
        let result = finish(&mut conn, &[], shown);
        assert_stale(&conn, second, result);
        let shown = pick(&conn, second, &[], &[]);
        assert_eq!(shown.changes[0].current.count_id, Some(seen + 1));
        assert_eq!(finish(&mut conn, &[], shown).unwrap().total_cost, 600);
        let used: i64 = conn
            .query_row(
                "SELECT count_id FROM stocktake_items WHERE stocktake_id = ?1",
                [second],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(used, seen + 1);

        // --- 12/31 を基準日にして見た一覧を、12/30 を基準日にして送る
        let (_dir, mut conn, st_id) = counted();
        let mut stale = request(J5, &HashMap::new(), pick(&conn, st_id, &[], &[]));
        stale.base_date = B1.to_string();
        let result = complete_stocktake(&mut conn, &stale);
        assert_stale(&conn, st_id, result);
        let result = complete_at(&mut conn, st_id, J5, B1, &[]).unwrap();
        assert_eq!(result.total_cost, 1_000);
    }

    // =====================================================================
    // 進行中の一覧と、数の取り消し（35「読取り」「計数の取り消し」、42 §22.5）
    // =====================================================================

    const X: &str = "2026-12-24";

    /// 一覧の 1 商品（数・差・「まだ」・「数え直す」）
    type Row = (Option<i64>, Option<i64>, bool, bool);

    /// 一覧と終えた明細で同じになる所（商品・数・数えた日・差）
    type ShownCount = (String, Option<i64>, Option<String>, Option<i64>);

    fn board(conn: &DbConnection, st_id: i64) -> HashMap<String, StocktakeBoardItem> {
        let items = read_stocktake_board(conn, st_id).unwrap();
        items
            .into_iter()
            .map(|item| (item.product_code.clone(), item))
            .collect()
    }

    fn board_row(conn: &DbConnection, st_id: i64, code: &str) -> Row {
        let item = board(conn, st_id).remove(code).unwrap();
        assert_eq!(item.count_date.is_some(), item.count_value.is_some());
        (
            item.count_value,
            item.difference,
            item.uncounted,
            item.recheck,
        )
    }

    fn discontinue(conn: &DbConnection, code: &str) {
        conn.execute(
            "UPDATE products SET is_discontinued = 1 WHERE product_code = ?1",
            [code],
        )
        .unwrap();
    }

    /// 完了が止める商品と理由が一覧の印と同じことを確かめ、印の数を返す
    fn assert_marks_match_completion(conn: &mut DbConnection, st_id: i64) -> usize {
        let mut marks = Vec::new();
        for item in read_stocktake_board(conn, st_id).unwrap() {
            if item.recheck {
                marks.push((item.product_code.clone(), CompletionBlockReason::Recheck));
            }
            if item.uncounted {
                marks.push((item.product_code, CompletionBlockReason::Uncounted));
            }
        }
        assert_eq!(blocked(complete_at(conn, st_id, J5, B, &[])), marks);
        marks.len()
    }

    #[test]
    fn test_read_stocktake_board_req205_difference_and_uncounted() {
        // REQ-205 / 35「読取り」（T1）: 差は始める前の数と比べ、始める前に直した数は「数えた」にしない
        let (_dir, mut conn) = setup_test_db();
        for (code, stock) in [("A", 5), ("P", 5), ("Q", 9)] {
            seed_product(&conn, code, stock);
        }
        save(&mut conn, "P", 7, X).unwrap();
        save(&mut conn, "Q", 6, X).unwrap();
        let st_id = start(&mut conn);
        for code in ["A", "Q"] {
            save(&mut conn, code, 44, X).unwrap();
            save(&mut conn, code, 4, X).unwrap();
        }
        assert_eq!(
            board(&conn, st_id)["A"],
            StocktakeBoardItem {
                product_code: "A".to_string(),
                previous_quantity: None,
                count_value: Some(4),
                count_date: Some(X.to_string()),
                difference: Some(-1),
                uncounted: false,
                recheck: false,
            }
        );
        assert_eq!(
            board_row(&conn, st_id, "Q"),
            (Some(4), Some(-2), false, false)
        );
        assert_eq!(board_row(&conn, st_id, "P"), (None, None, true, false));
    }

    #[test]
    fn test_read_stocktake_board_req205_marks_match_completion() {
        // REQ-205 / SPEC-STK-CNT-D6（T2）: 印は、終えるときに止まる商品と理由に一致する
        let (_dir, mut conn) = setup_test_db();
        for (code, stock) in [
            ("again", 10),
            ("before", 5),
            ("both", 10),
            ("counted", 5),
            ("gone0", 0),
            ("gone0again", 2),
            ("gone1", 1),
            ("todo", 5),
            ("todo0", 0),
        ] {
            seed_product(&conn, code, stock);
        }
        save(&mut conn, "before", 5, X).unwrap();
        save(&mut conn, "both", 10, X).unwrap();
        transfer(&mut conn, "both", -2, X);
        save(&mut conn, "gone0again", 2, X).unwrap();
        transfer(&mut conn, "gone0again", -2, X);
        for code in ["gone0", "gone0again", "gone1"] {
            discontinue(&conn, code);
        }
        let st_id = start(&mut conn);
        save(&mut conn, "counted", 5, X).unwrap();
        save(&mut conn, "again", 10, X).unwrap();
        transfer(&mut conn, "again", -2, X);
        let marks = |code| {
            let row = board_row(&conn, st_id, code);
            (row.2, row.3)
        };
        assert_eq!(
            [
                "counted",
                "gone0",
                "todo",
                "todo0",
                "before",
                "gone1",
                "again",
                "both",
                "gone0again"
            ]
            .map(marks),
            [
                (false, false),
                (false, false),
                (true, false),
                (true, false),
                (true, false),
                (true, false),
                (false, true),
                (true, true),
                (false, true),
            ]
        );
        assert_eq!(assert_marks_match_completion(&mut conn, st_id), 8);
    }

    /// T3・T4: 10・100・5 と数えて終え、年明けに A を 4 と数え、C に数えた日の廃棄を入れ、N を足して数えてから戻す
    fn reopened_with_late_records() -> (tempfile::TempDir, DbConnection, i64) {
        let (dir, mut conn, first) = completed(&[("A", 10), ("B", 100), ("C", 5)]);
        save(&mut conn, "A", 4, "2027-01-10").unwrap();
        transfer(&mut conn, "C", -1, B1);
        seed_late(&mut conn, "N", 3, 10_000, "2027-01-10");
        save(&mut conn, "N", 3, "2027-01-10").unwrap();
        transfer(&mut conn, "N", -1, "2027-01-10");
        let second = reopen(&mut conn, first);
        (dir, conn, second)
    }

    #[test]
    fn test_read_stocktake_board_req205_reopened_uses_previous_counts() {
        // REQ-205 / 35「戻した棚卸しの評価」（T3）: 戻した後に数えた商品だけ今の数、ほかは前に終えたときの数
        let (_dir, mut conn, st_id) = reopened_with_late_records();
        assert_eq!(
            ["A", "B", "C", "N"].map(|code| board_row(&conn, st_id, code)),
            [
                (Some(10), Some(0), false, false),
                (Some(100), Some(0), false, false),
                (Some(5), Some(0), false, true),
                (None, None, false, false),
            ]
        );
        assert_eq!(assert_marks_match_completion(&mut conn, st_id), 1);
        save(&mut conn, "B", 10, "2027-01-12").unwrap();
        save(&mut conn, "B", 9, "2027-01-12").unwrap();
        assert_eq!(
            board_row(&conn, st_id, "B"),
            (Some(9), Some(-91), false, false)
        );
    }

    #[test]
    fn test_read_stocktake_board_req205_previous_quantity() {
        // REQ-205 / UI-10-D5（T4）: 前回は、進行中の棚卸しより前に終えたもの。差し替えられたものは使わない
        let (_dir, mut conn, st_id) = reopened_with_late_records();
        let previous = |conn: &DbConnection, st_id| {
            let board = board(conn, st_id);
            ["A", "B", "N"].map(|code| board[code].previous_quantity)
        };
        assert_eq!(previous(&conn, st_id), [None, None, None]);
        save(&mut conn, "B", 9, "2027-01-12").unwrap();
        save(&mut conn, "C", 4, "2027-01-12").unwrap();
        assert_eq!(finish_with(&mut conn, st_id, &[], &[]), 2_300);
        assert!(matches!(
            read_stocktake_board(&conn, st_id),
            Err(BizError::StocktakeNotInProgress(_))
        ));
        let next = start(&mut conn);
        assert_eq!(previous(&conn, next), [Some(10), Some(9), None]);

        // 数えた数でなく、評価した数。8 と数えた後に、まだ数えていない 3 つを入れて終える
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "A", 8);
        let first = start_on(&mut conn, "2026-12-01T09:00:00");
        save(&mut conn, "A", 8, X).unwrap();
        receive_from(&mut conn, "A", 3, X, None, None, Some(false));
        assert_eq!(finish_with(&mut conn, first, &[], &[]), 1_100);
        let next = start(&mut conn);
        assert_eq!(board(&conn, next)["A"].previous_quantity, Some(11));
    }

    #[test]
    fn test_read_stocktake_board_req205_recount_with_same_stock_is_recorded() {
        // REQ-205 / 35「戻した棚卸しの評価」「読取り」: 戻した後に数え直し、基準日の在庫が前と同じになる商品も、
        // 終えた明細は一覧と同じ計数・日・差を持ち、その数は取り消せない。額と選びは変わらない
        fn shown_on_board(conn: &DbConnection, st_id: i64) -> Vec<ShownCount> {
            let items = read_stocktake_board(conn, st_id).unwrap();
            items
                .into_iter()
                .map(|item| {
                    (
                        item.product_code,
                        item.count_value,
                        item.count_date,
                        item.difference,
                    )
                })
                .collect()
        }
        fn recorded(conn: &DbConnection, st_id: i64) -> Vec<ShownCount> {
            let items = record(conn, st_id).items;
            items
                .into_iter()
                .map(|item| {
                    (
                        item.product_code,
                        item.count_value,
                        item.count_business_date,
                        item.difference,
                    )
                })
                .collect()
        }
        let row = |code: &str, value: i64, date: &str, difference: i64| {
            (
                code.to_string(),
                Some(value),
                Some(date.to_string()),
                Some(difference),
            )
        };

        // A・B は 10 と数えて終え、年明けに 3 つ増えてから戻し、13 と数え直す（B は原価も替わる）。
        // C は戻す前に 13 と数えた。D は 7 を 6 に数え直すが、前のままを選ぶ
        let (_dir, mut conn, first) = completed(&[("A", 10), ("B", 10), ("C", 10), ("D", 7)]);
        for code in ["A", "B", "C"] {
            transfer(&mut conn, code, 3, J2);
        }
        save(&mut conn, "C", 13, J2).unwrap();
        set_cost(&mut conn, "B", 130);
        let second = reopen(&mut conn, first);
        let recounts = ["A", "B"].map(|code| save(&mut conn, code, 13, J3).unwrap().id);
        let unused = save(&mut conn, "D", 6, J3).unwrap().id;
        let on_board = shown_on_board(&conn, second);
        assert_eq!(
            on_board,
            [
                row("A", 13, J3, 0),
                row("B", 13, J3, 0),
                row("C", 10, B1, 0),
                row("D", 6, J3, -1),
            ]
        );
        let shown = pick(&conn, second, &[], &[("D", false, false)]);
        let changes: Vec<_> = shown
            .changes
            .iter()
            .map(|change| {
                (
                    change.product_code.as_str(),
                    change.previous.as_ref().unwrap().count_value,
                    change.current.count_value,
                    change.use_current_count,
                )
            })
            .collect();
        assert_eq!(
            changes,
            [
                ("B", Some(10), Some(13), false),
                ("D", Some(7), Some(6), false)
            ]
        );
        assert_eq!(finish(&mut conn, &[], shown).unwrap().total_cost, 3_700);
        let items = recorded(&conn, second);
        assert_eq!(items[..3], on_board[..3]);
        assert_eq!(items[3], row("D", 7, B1, 0));
        assert_eq!(
            ["A", "B", "C", "D"].map(|code| valuation_of(&conn, second, code).0),
            [10, 10, 10, 7]
        );
        assert_eq!(
            record(&conn, second).items[1].valuation_cost_price_centi,
            10_000
        );
        assert_eq!(record(&conn, second).after_completion.unwrap(), no_diff());
        for id in recounts {
            assert!(matches!(
                cancel_stock_count(&mut conn, id),
                Err(BizError::ValidationFailed(_))
            ));
        }
        cancel_stock_count(&mut conn, unused).unwrap();

        // 在庫 0 の廃番を数えずに終え、廃番をやめて 3 つ増えてから戻し、3 と数える
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "Z", 0);
        discontinue(&conn, "Z");
        let first = start_on(&mut conn, "2026-12-01T09:00:00");
        assert_eq!(finish_with(&mut conn, first, &[], &[]), 0);
        assert_eq!(
            recorded(&conn, first),
            [("Z".to_string(), None, None, None)]
        );
        conn.execute("UPDATE products SET is_discontinued = 0", [])
            .unwrap();
        transfer(&mut conn, "Z", 3, J2);
        let second = reopen(&mut conn, first);
        let recount = save(&mut conn, "Z", 3, J3).unwrap().id;
        assert_eq!(shown_on_board(&conn, second), [row("Z", 3, J3, 0)]);
        assert_eq!(finish_with(&mut conn, second, &[], &[]), 0);
        assert_eq!(recorded(&conn, second), [row("Z", 3, J3, 0)]);
        assert!(matches!(
            cancel_stock_count(&mut conn, recount),
            Err(BizError::ValidationFailed(_))
        ));
    }

    fn history(conn: &DbConnection, code: &str) -> Vec<i64> {
        let query = serde_json::json!({
            "product_code": code, "date_from": null, "date_to": null, "movement_type": null,
            "page": 1, "per_page": 50,
        });
        let query = serde_json::from_value(query).unwrap();
        crate::biz::inventory_service::list_movements(conn, &query)
            .unwrap()
            .items
            .into_iter()
            .filter_map(|item| item.count.map(|count| count.count_value))
            .collect()
    }

    /// 取り消しの操作ログの中身（古い順）
    fn cancel_logs(conn: &DbConnection) -> Vec<serde_json::Value> {
        conn.prepare(
            "SELECT detail_json FROM operation_logs WHERE operation_type = 'stock_count_cancel' ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|detail| serde_json::from_str(&detail.unwrap()).unwrap())
        .collect()
    }

    /// 計数の表の全部（id・商品・値・日・印・保存の時刻・取り消しの日時）
    type CountRow = (i64, String, i64, String, i64, String, Option<String>);

    fn all_counts(conn: &DbConnection) -> Vec<CountRow> {
        conn.prepare(
            "SELECT id, product_code, count_value, business_date, seen_movement_id, counted_at, canceled_at
             FROM stock_counts ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    #[test]
    fn test_cancel_stock_count_req205_returns_to_remaining_records() {
        // REQ-205 / SPEC-STK-CNT-D2・D7（T5）: 取り消すと、その数を入れなかった在庫になる。行は残し、間の入出庫も残る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "A", 10);
        seed_product(&conn, "X", 6);
        let first = save(&mut conn, "A", 8, "2026-12-20").unwrap().id;
        transfer(&mut conn, "A", 5, "2026-12-21");
        let second = save(&mut conn, "A", 20, "2026-12-22").unwrap().id;
        transfer(&mut conn, "A", -1, "2026-12-23");
        let saved = all_counts(&conn);
        let state = |conn: &DbConnection| {
            (
                copy(conn, "A"),
                copy(conn, "X"),
                history(conn, "A"),
                cancel_logs(conn),
                all_counts(conn),
            )
        };
        let before = state(&conn);
        assert_eq!((before.0 .0, before.2.clone()), (19, vec![20, 8]));

        // 操作ログを書けなければ、何も変わらない。無い番号も同じ
        conn.execute_batch(
            "CREATE TEMP TRIGGER fail_log BEFORE INSERT ON operation_logs
             BEGIN SELECT RAISE(ABORT, 'x'); END;",
        )
        .unwrap();
        assert!(cancel_stock_count(&mut conn, second).is_err());
        conn.execute_batch("DROP TRIGGER fail_log;").unwrap();
        assert_eq!(state(&conn), before);
        assert!(matches!(
            cancel_stock_count(&mut conn, second + 1),
            Err(BizError::NotFound(_))
        ));
        assert_eq!(state(&conn), before);

        cancel_stock_count(&mut conn, first).unwrap();
        assert_eq!(
            (copy(&conn, "A").0, history(&conn, "A")),
            (19, vec![20]),
            "効いていない前の数"
        );
        cancel_stock_count(&mut conn, second).unwrap();
        assert_eq!(copy(&conn, "A"), (14, false, None, None));
        assert_eq!(copy(&conn, "X"), before.1);
        assert_eq!(history(&conn, "A"), Vec::<i64>::new());
        let log = |id: i64, value: i64, date: &str| {
            serde_json::json!({
                "count_id": id, "product_code": "A", "count_value": value, "business_date": date,
            })
        };
        assert_eq!(
            cancel_logs(&conn),
            [log(first, 8, "2026-12-20"), log(second, 20, "2026-12-22")]
        );

        // 計数の行は、取り消しの日時のほか変わらない。送り直しは日時も変えない
        conn.execute(
            "UPDATE stock_counts SET canceled_at = 'x' WHERE canceled_at IS NOT NULL",
            [],
        )
        .unwrap();
        let canceled: Vec<_> = saved
            .into_iter()
            .map(|mut row| {
                row.6 = Some("x".to_string());
                row
            })
            .collect();
        assert_eq!(all_counts(&conn), canceled);
        let done = state(&conn);
        cancel_stock_count(&mut conn, second).unwrap();
        assert_eq!(state(&conn), done);
    }

    #[test]
    fn test_preview_stock_count_cancel_req205_matches_cancel_and_writes_nothing() {
        // REQ-205 / 35「計数の取り消し」/ UI-WRITE-D12: 見せる今と後は、取り消しの前と後の写しと同じで、
        // 見るだけでは何も書かれない
        use crate::db::test_support::{all_tables, dump};
        // 次に振る番号も見る
        let everything = |conn: &DbConnection| {
            (
                all_tables(conn),
                dump(conn, "SELECT * FROM sqlite_sequence"),
            )
        };
        let value = |stock: &crate::biz::inventory_service::CancelStockValue| {
            let (low, high) = (stock.stock_range_low, stock.stock_range_high);
            (stock.stock_quantity, low.is_some(), low, high)
        };
        let settled = |stock| (stock, false, None, None);

        // 数え直し: 8 と数えた日に 1 つ出て、次の日に 11
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "OTHER", 3);
        seed_product(&conn, "SUM", 10);
        let sum = save(&mut conn, "SUM", 4, X).unwrap().id;
        seed_product(&conn, "PREV", 10);
        save(&mut conn, "PREV", 5, "2026-12-20").unwrap();
        transfer(&mut conn, "PREV", 2, "2026-12-21");
        let prev = save(&mut conn, "PREV", 1, X).unwrap().id;
        seed_product(&conn, "RANGE", 8);
        save(&mut conn, "RANGE", 8, "2026-12-20").unwrap();
        transfer(&mut conn, "RANGE", -1, "2026-12-20");
        let range = save(&mut conn, "RANGE", 11, X).unwrap().id;
        transfer(&mut conn, "RANGE", -2, X);
        start(&mut conn);
        seed_product(&conn, "OPEN", 9);
        let open = save(&mut conn, "OPEN", 0, X).unwrap().id;
        for (code, id, before, after) in [
            ("SUM", sum, settled(4), settled(10)),
            ("PREV", prev, settled(1), settled(7)),
            (
                "RANGE",
                range,
                (9, true, Some(9), Some(11)),
                (5, true, Some(5), Some(6)),
            ),
            ("OPEN", open, settled(0), settled(9)),
        ] {
            let untouched = everything(&conn);
            let shown = preview_stock_count_cancel(&mut conn, id).unwrap();
            assert_eq!(everything(&conn), untouched, "{code}: 見るだけで変わった");
            assert_eq!(shown.product_code, code);
            assert_eq!((value(&shown.before), value(&shown.after)), (before, after));
            assert_eq!(copy(&conn, code), before);
            cancel_stock_count(&mut conn, id).unwrap();
            assert_eq!(copy(&conn, code), after);

            // もう取り消した数は、取り消しは成功し、見るほうは断る
            cancel_stock_count(&mut conn, id).unwrap();
            let untouched = everything(&conn);
            match preview_stock_count_cancel(&mut conn, id) {
                Err(BizError::ValidationFailed(message)) => {
                    assert_eq!(message, "この記録は取り消し済みです")
                }
                other => panic!("断りを期待: {other:?}"),
            }
            assert_eq!(everything(&conn), untouched);
        }

        // 無い番号と、終えた棚卸しの数は、取り消しと同じに断る
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "A", 10);
        let st_id = start(&mut conn);
        let used = save(&mut conn, "A", 6, X).unwrap().id;
        assert_eq!(finish_with(&mut conn, st_id, &[], &[]), 600);
        let untouched = everything(&conn);
        for (id, message) in [
            (
                used,
                "終えた棚卸しの数なので、取り消せません。今の数を打ってください",
            ),
            (used + 1, "数が見つかりません: ID 2"),
        ] {
            for result in [
                preview_stock_count_cancel(&mut conn, id).map(|_| ()),
                cancel_stock_count(&mut conn, id),
            ] {
                match result {
                    Err(BizError::ValidationFailed(shown) | BizError::NotFound(shown)) => {
                        assert_eq!(shown, message)
                    }
                    other => panic!("断りを期待: {other:?}"),
                }
            }
            assert_eq!(everything(&conn), untouched);
        }
    }

    #[test]
    fn test_save_stock_count_req205_keeps_the_stock_change() {
        // REQ-205 / 35「計数の保存」/ UI-HIST-D7: 保存した時に在庫が動いた数を覚え、後の出来事で替えない
        use crate::biz::inventory_service::{
            cancel_inventory_record, create_disposal, list_stock_history, ReferenceType,
        };
        let changes = |conn: &DbConnection| -> Vec<(String, i64, Option<i64>)> {
            let query = serde_json::json!({
                "product_codes": null, "date_from": "2026-12-01", "date_to": "2027-01-31",
                "group": null, "page": 1, "per_page": 200,
            });
            let mut rows: Vec<_> =
                list_stock_history(conn, &serde_json::from_value(query).unwrap())
                    .unwrap()
                    .items
                    .into_iter()
                    .filter_map(|row| {
                        let count = row.item.count?;
                        Some((
                            count.id,
                            (row.product_code, count.count_value, count.change),
                        ))
                    })
                    .collect();
            rows.sort_by_key(|(id, _)| *id);
            rows.into_iter().map(|(_, row)| row).collect()
        };
        let dispose = |conn: &mut DbConnection, code: &str, quantity: i64, date: &str| {
            let req = serde_json::json!({
                "idempotency_key": format!("{code}-{quantity}-{date}"),
                "disposal_date": date,
                "items": [{ "product_code": code, "quantity": quantity, "cost_price_centi": 0 }],
            });
            create_disposal(conn, serde_json::from_value(req).unwrap())
                .unwrap()
                .record_id
        };
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "A", 2);
        seed_100(&conn, "B", 7);
        let early = dispose(&mut conn, "A", 1, "2026-12-20");
        save(&mut conn, "A", 5, X).unwrap(); // 初めの数。1 → 5
        save(&mut conn, "A", 3, X).unwrap(); // 減る
        save(&mut conn, "A", 3, X).unwrap(); // 同じ
        dispose(&mut conn, "A", 1, X); // 数えた日の廃棄で、2〜3 の範囲になる
        assert_eq!(copy(&conn, "A"), (2, true, Some(2), Some(3)));
        save(&mut conn, "A", 6, "2026-12-25").unwrap(); // 直前が範囲
        let st_id = start(&mut conn);
        let zeroed =
            zero_uncounted_items(&mut conn, st_id, &["A".to_string(), "B".to_string()], B).unwrap();
        assert_eq!(zeroed.len(), 2); // 6 → 0、7 → 0
        finish_with(&mut conn, st_id, &[], &[]);
        let expected: Vec<_> = [
            ("A", 5, Some(4)),
            ("A", 3, Some(-2)),
            ("A", 3, Some(0)),
            ("A", 6, None),
            ("A", 0, Some(-6)),
            ("B", 0, Some(-7)),
        ]
        .map(|(code, value, change)| (code.to_string(), value, change))
        .into();
        assert_eq!(changes(&conn), expected);

        cancel_inventory_record(&mut conn, ReferenceType::DisposalRecord, early).unwrap();
        dispose(&mut conn, "A", 2, "2026-12-19");
        assert_eq!(changes(&conn), expected);
    }

    #[test]
    fn test_cancel_stock_count_req205_can_need_recount() {
        // REQ-205 / SPEC-STK-CNT-D2（T6）: 戻った数が決まらなければ、数え直しの範囲も書く
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "A", 8);
        save(&mut conn, "A", 8, X).unwrap();
        transfer(&mut conn, "A", -1, X);
        let id = save(&mut conn, "A", 11, "2026-12-25").unwrap().id;
        assert_eq!(copy(&conn, "A"), (11, false, None, None));
        cancel_stock_count(&mut conn, id).unwrap();
        assert_eq!(copy(&conn, "A"), (7, true, Some(7), Some(8)));
    }

    #[test]
    fn test_cancel_stock_count_req205_returns_item_to_uncounted() {
        // REQ-205 / 35「開始・やめる・戻す」（T7）: この棚卸しの数を全部取り消した商品は「まだ」に戻る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "A", 9);
        save(&mut conn, "A", 5, "2026-12-20").unwrap();
        let st_id = start(&mut conn);
        let seven = save(&mut conn, "A", 7, X).unwrap().id;
        let six = save(&mut conn, "A", 6, X).unwrap().id;
        cancel_stock_count(&mut conn, six).unwrap();
        assert_eq!(copy(&conn, "A").0, 7);
        assert_eq!(
            board_row(&conn, st_id, "A"),
            (Some(7), Some(2), false, false)
        );
        cancel_stock_count(&mut conn, seven).unwrap();
        assert_eq!(copy(&conn, "A").0, 5);
        assert_eq!(board_row(&conn, st_id, "A"), (None, None, true, false));
        assert_eq!(assert_marks_match_completion(&mut conn, st_id), 1);
        let zeroed = zero_uncounted_items(&mut conn, st_id, &["A".to_string()], X).unwrap();
        assert_eq!((zeroed.len(), copy(&conn, "A").0), (1, 0));

        // 始める前の数を取り消すと、差は、その数を除いた帳簿（初めの 9）と比べる
        seed_product(&conn, "B", 9);
        cancel_stocktake(&mut conn, st_id).unwrap();
        let typo = save(&mut conn, "B", 6, "2026-12-20").unwrap().id;
        let st_id = start(&mut conn);
        cancel_stock_count(&mut conn, typo).unwrap();
        save(&mut conn, "B", 4, X).unwrap();
        assert_eq!(
            board_row(&conn, st_id, "B"),
            (Some(4), Some(-5), false, false)
        );
    }

    #[test]
    fn test_cancel_stock_count_req205_refuses_only_valued_counts() {
        // REQ-205 / SPEC-STK-CNT-D6（T8）: 終えた棚卸し（差し替えられたものも）が使った数だけを断る
        let refused = |conn: &mut DbConnection, id: i64| {
            let state =
                |conn: &DbConnection| (copy(conn, "A"), cancel_logs(conn), all_counts(conn));
            let before = state(conn);
            match cancel_stock_count(conn, id) {
                Err(BizError::ValidationFailed(message)) => assert_eq!(
                    message,
                    "終えた棚卸しの数なので、取り消せません。今の数を打ってください"
                ),
                other => panic!("断りを期待: {other:?}"),
            }
            assert_eq!(state(conn), before);
        };
        let (_dir, mut conn) = setup_test_db();
        seed_100(&conn, "A", 10);
        let first = start(&mut conn);
        let typo = save(&mut conn, "A", 7, X).unwrap().id;
        let used = save(&mut conn, "A", 6, X).unwrap().id;
        assert_eq!(finish_with(&mut conn, first, &[], &[]), 600);
        let read = |conn: &DbConnection| serde_json::to_value(record(conn, first)).unwrap();
        let before = read(&conn);
        refused(&mut conn, used);
        cancel_stock_count(&mut conn, typo).unwrap();
        let after = save(&mut conn, "A", 9, "2027-01-10").unwrap().id;
        cancel_stock_count(&mut conn, after).unwrap();
        assert_eq!((read(&conn), copy(&conn, "A").0), (before, 6));

        // 戻して数え直した数は取り消せて、前のままに戻る
        let second = reopen(&mut conn, first);
        let recount = save(&mut conn, "A", 9, "2027-01-11").unwrap().id;
        assert_eq!(
            board_row(&conn, second, "A"),
            (Some(9), Some(-1), false, false)
        );
        cancel_stock_count(&mut conn, recount).unwrap();
        assert_eq!(
            board_row(&conn, second, "A"),
            (Some(6), Some(-4), false, false)
        );
        assert_eq!(finish_with(&mut conn, second, &[], &[]), 600);

        // もう一度戻し、9 で終える。差し替えられた棚卸しが使う 6 も断る
        let third = reopen(&mut conn, second);
        let nine = save(&mut conn, "A", 9, "2027-01-11").unwrap().id;
        assert_eq!(finish_with(&mut conn, third, &[], &[]), 900);
        refused(&mut conn, used);
        refused(&mut conn, nine);
    }
}
