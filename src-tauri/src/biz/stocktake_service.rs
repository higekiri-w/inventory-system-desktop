//! BIZ-06: 棚卸しロジック
//!
//! 棚卸しの開始・計数の保存・完了を管理し、仕入原価総額を固定する。
//! 年末の長期作業（10月〜大晦日）で、4000商品を順次カウントする。
//!
//! docs/function-design/35-biz-stocktake-service.md「計数の置き場と在庫の求め直しの契約」
//! （ADR SPEC-STK-CNT-D3・D5・D6）に基づく実装。計数は `stock_counts` に保存し（消さない・書き換えない）、
//! 写しは `biz::stock_ledger` が記録から求め直す。完了は在庫を動かさず評価額を固定する。

use std::collections::HashMap;

use crate::biz::csv_import_service::{missing_ranges, AffectedStocktake, SettlementGap};
use crate::biz::inventory_service::validate_business_date;
use crate::biz::stock_ledger::{
    self, is_after, read_ledger, recompute_stock, representative_count, settlement_no_within,
    usable_cursor, BaseDate, DerivedStock, Ledger, RecheckReason,
};
use crate::biz::unit_amount::{
    check_safe_integer, cost_line_centi, cost_total_yen, price_basis_quantity,
};
use crate::biz::BizError;
use crate::constants::MAX_STOCK_QUANTITY;
use crate::db::inventory_repo::{self, NewStockCount, StockCountRow};
use crate::db::product_repo::ProductStockUnit;
use crate::db::sales_repo::{self, SettlementRow};
use crate::db::stocktake_repo::{StockCopyRow, StocktakeCutoff, StocktakeItemRow};
use crate::db::{
    stocktake_repo, system_repo, DbConnection, DbError, NewOperationLog, NewStocktakeItem,
};

// ---------------------------------------------------------------------------
// 型定義（wire。42・40）
// ---------------------------------------------------------------------------

/// 計数の種類（「数を保存」「0 にする」= default、「入れ直す」= fresh）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StockCountKind {
    Default,
    Fresh,
}

/// 要再確認の理由（40。ADR D3 の理由 1〜3、この順）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum RecountReason {
    UndeterminedSettlement,
    SameDateMovement,
    ConflictingCounts,
}

impl From<RecheckReason> for RecountReason {
    fn from(reason: RecheckReason) -> Self {
        match reason {
            RecheckReason::UndeterminedSettlement => Self::UndeterminedSettlement,
            RecheckReason::SameDateMovement => Self::SameDateMovement,
            RecheckReason::ConflictingCounts => Self::ConflictingCounts,
        }
    }
}

/// 回復先（40）。進行中の棚卸しの明細で数える / 棚卸しの外で今の数を入れる
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CountRecoveryAction {
    ActiveCount,
    CountNow,
}

/// 完了を拒む理由（35 の表）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CompletionBlockReason {
    Recheck,
    Uncounted,
    SettlementPending,
    /// 登録日が基準日より後の初期在庫に店の選択が無い（TD-934。D-167）
    InitialStockAfterBaseDate,
}

/// 回復型の code（40）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StocktakeRecoveryCode {
    RecountRequired,
    CompletionBlocked,
    /// 完了の確認の窓で見せた翌年の分が、完了の TX で求め直したものと違う（targets は空。D-178）
    NextYearChanged,
}

/// 要再確認・完了の拒否・在庫連動の拒否の対象（40）。参照なしは null（架空の ID を使わない）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CountRecoveryTarget {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    /// 写しの在庫（target を作った TX の求め直しの後）
    pub stock: i64,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
    pub stocktake_item_id: Option<i64>,
    pub stocktake_id: Option<i64>,
    pub action: CountRecoveryAction,
    pub block_reason: Option<CompletionBlockReason>,
    /// 要再確認の対象のときだけ。重複なし、ADR D3 の順
    pub recount_reasons: Vec<RecountReason>,
}

/// 「取り込んでいない精算がある」の直し方（40）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SettlementPendingHint {
    /// (ii) に当たった取り込まれていない精算回数の区間（昇順）
    pub missing: Vec<SettlementGap>,
    /// (i) に当たった明細の効く計数の日付と基準日の最大
    pub on_or_after: Option<String>,
    /// (iii) に当たった明細の効く計数の日付と基準日の最小
    pub before: Option<String>,
}

/// 拒否の回復型（40。`BizError::StocktakeGuard` が運ぶ）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StocktakeRecovery {
    pub code: StocktakeRecoveryCode,
    pub targets: Vec<CountRecoveryTarget>,
    pub settlement_pending: Option<SettlementPendingHint>,
}

/// 計数の保存の要求（42）
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct SaveStockCountRequest {
    pub product_code: String,
    pub count_value: i64,
    pub fresh: bool,
    pub business_date: String,
    pub stocktake_item_id: Option<i64>,
}

/// 計数の保存の結果（42）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StockCountSaveResult {
    pub id: i64,
    pub count_kind: StockCountKind,
    pub stock: i64,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
    pub recount_reasons: Vec<RecountReason>,
    pub later_count_exists: bool,
}

/// 後入力の確認と計数の欄の商品の文脈（42・35）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CountPlacementPreview {
    pub later_count_exists: bool,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub stock: i64,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
    pub recount_reasons: Vec<RecountReason>,
    pub count_value: Option<i64>,
    pub count_kind: Option<StockCountKind>,
    pub count_business_date: Option<String>,
}

/// 棚卸し開始結果
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct StartStocktakeResult {
    pub stocktake_id: i64,
    pub item_count: usize,
}

/// 棚卸し完了リクエスト（`today` は CMD が渡す PC の今日。BIZ は時計で日付を判定しない）
#[derive(Debug, Default)]
pub struct CompleteStocktakeRequest {
    pub stocktake_id: i64,
    pub today: String,
    /// 基準日（評価額をこの日の終わりの在庫で求める。D-167）
    pub base_date: String,
    /// 登録日が基準日より後の初期在庫の選択（商品コード → true = 評価に入れる、false = 外す。TD-934）
    pub initial_stock_choices: HashMap<String, bool>,
    /// 確認の窓で見せた翌年の候補の全部と、店の「年内の仕入れ」の選択（D-178）
    pub next_year_choices: Vec<NextYearChoice>,
    /// 確認の窓で名指した、問屋を選んでいない入庫（`receiving_records`）の id
    pub next_year_unassigned_ids: Vec<i64>,
    /// 確認の窓で見せた、年内の境のある問屋の有無
    pub next_year_cutoff_exists: bool,
}

/// 翌年の候補 1 つの選択（完了の要求。42）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct NextYearChoice {
    /// 入庫の明細（`receiving_items`）の id
    pub receiving_item_id: i64,
    /// true = 年内の仕入れ（評価に入れる）
    pub in_year: bool,
}

/// 翌年の候補の明細（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NextYearCandidate {
    pub receiving_item_id: i64,
    pub receiving_record_id: i64,
    pub wholesaler_name: String,
    /// 伝票の日付（NULL を届いた日で埋めた後）
    pub slip_date: String,
    pub receiving_date: String,
    pub product_code: String,
    pub product_name: String,
    /// 保存値（個・cm）
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

/// 翌年の分が基準日の時点の在庫より多く、評価数量を 0 で止める品（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NextYearClampedItem {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub stock_at_base_date: i64,
    pub next_year_quantity: i64,
}

/// 問屋を選んでいない入庫の明細（35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NextYearUnassignedItem {
    pub product_code: String,
    pub product_name: String,
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

/// 問屋を選んでいない入庫（年内として評価に入れ、確認の窓で名指す。35 §20.4a）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NextYearUnassignedReceiving {
    pub receiving_record_id: i64,
    pub receiving_date: String,
    pub items: Vec<NextYearUnassignedItem>,
}

/// 翌年の分の読取りの結果（42 `preview_next_year_purchases`）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NextYearPreview {
    /// 選択に依らず候補の全部（届いた日・明細 id の順）
    pub candidates: Vec<NextYearCandidate>,
    /// その選択で 0 で止まる品（商品コードの順）
    pub clamped: Vec<NextYearClampedItem>,
    pub unassigned: Vec<NextYearUnassignedReceiving>,
    pub cutoff_exists: bool,
}

/// 棚卸し完了結果（在庫を動かさないので補正の一覧は持たない）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct StocktakeResult {
    pub total_cost: i64,
    pub total_items: usize,
    /// D-2統合: 完了後の整合性チェック結果。失敗時はNone
    pub integrity_result: Option<crate::biz::integrity_service::IntegrityResult>,
}

/// 棚卸し明細（一覧と検索。35「読取り」）
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct StocktakeItemDetail {
    pub id: i64,
    pub stocktake_id: i64,
    pub product_code: String,
    pub name: String,
    pub department_name: String,
    pub system_stock: i64,
    pub actual_count: Option<i64>,
    pub counted_at: Option<String>,
    /// 写しの在庫
    pub current_stock: i64,
    pub is_discontinued: bool,
    pub stock_unit: ProductStockUnit,
    /// 効く計数（衝突のときは写しの土台の計数）
    pub count_value: Option<i64>,
    pub count_kind: Option<StockCountKind>,
    pub count_business_date: Option<String>,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
    pub recount_reasons: Vec<RecountReason>,
    /// 効く計数の値 − その計数に入っている記録だけから求めた帳簿。計数が無ければ null
    pub difference: Option<i64>,
}

/// 棚卸し進捗（BIZ版）
#[derive(Debug, serde::Serialize, specta::Type)]
#[cfg_attr(not(test), expect(dead_code))]
pub struct StocktakeProgressBiz {
    pub stocktake_id: i64,
    pub status: String,
    pub total_items: usize,
    pub counted_items: usize,
    pub uncounted_items: usize,
}

/// 棚卸し記録詳細の状態（有限 wire 値）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum StocktakeStatus {
    InProgress,
    Completed,
}

/// 棚卸し記録詳細の明細（65。完了した棚卸しは完了の時点のカーソルの効く計数）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StocktakeRecordDetailItem {
    pub product_code: String,
    pub product_name: String,
    pub department_name: String,
    pub stock_unit: ProductStockUnit,
    pub count_value: Option<i64>,
    pub count_kind: Option<StockCountKind>,
    pub count_business_date: Option<String>,
    pub difference: Option<i64>,
    pub valuation_quantity: Option<i64>,
    pub valuation_cost_price_centi: Option<i64>,
    /// 差異が負で評価原価があるときの行のロス原価（1/100 円の十進の文字列。SPEC-UNIT-D6）
    pub loss_cost_centi: Option<String>,
    /// 登録日が基準日より後の初期在庫の選択（true = 評価に入れた、false = 外した、null = 当たらない。TD-934）
    pub initial_stock_included: Option<bool>,
    /// 完了で固定した翌年の分（0 で止める前。候補の無い品は 0、翌年の分を持つ版より前の完了と進行中は null。D-178）
    pub next_year_quantity: Option<i64>,
}

/// 完了の後に入った記録による差の明細（参考。35「完了」）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AfterCompletionDiffItem {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub valuation_quantity: i64,
    /// 基準日の時点の在庫（基準日が null の完了済みの行は完了の時点の在庫）。翌年の分を持つ完了は、
    /// 今の翌年の分を引いて 0 で止めた後の数（範囲の両端も。D-178）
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
    /// 基準日（この版より前に完了した棚卸しと進行中は null。D-167）
    pub base_date: Option<String>,
    pub item_count: i64,
    pub items: Vec<StocktakeRecordDetailItem>,
    pub after_completion: Option<AfterCompletionDiff>,
}

// ---------------------------------------------------------------------------
// 共通
// ---------------------------------------------------------------------------

const COMPLETION_BLOCKED_MESSAGE: &str =
    "棚卸しを完了できません。数え直し・未計数・取り込んでいない精算のある商品があります";
const NEXT_YEAR_CHANGED_MESSAGE: &str =
    "翌年の仕入れの確認内容が変わりました。一覧を読み直してから確定してください";

/// 進行中の棚卸しの header（無ければ NotFound、完了済みは StocktakeNotInProgress）
fn in_progress_stocktake(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<stocktake_repo::Stocktake, BizError> {
    let stocktake = stocktake_repo::find_stocktake_by_id(conn, stocktake_id)?
        .ok_or_else(|| BizError::NotFound(format!("棚卸しが見つかりません: ID {stocktake_id}")))?;
    if stocktake.status != "in_progress" {
        return Err(BizError::StocktakeNotInProgress(
            "この棚卸しは既に完了しています".to_string(),
        ));
    }
    Ok(stocktake)
}

/// 登録日が基準日より後の初期在庫があるかと、あるときの店の選択（選んでいなければ None。TD-934）
fn initial_stock_choice(
    ledger: &Ledger,
    base_date: &str,
    product_code: &str,
    choices: &HashMap<String, bool>,
) -> (bool, Option<bool>) {
    let after_base = ledger
        .movements
        .iter()
        .any(|m| m.initial_stock && m.business_date.as_str() > base_date);
    let choice = after_base
        .then(|| choices.get(product_code).copied())
        .flatten();
    (after_base, choice)
}

/// 翌年の分（ADR SPEC-STK-CNT-D6 の「翌年の分」。35「完了」）
struct NextYearBreakdown {
    /// 店の選択に依らず候補の全部（届いた日・明細 id の順）
    candidates: Vec<NextYearCandidate>,
    /// 商品コード → N(p)（候補のうち「年内の仕入れ」と選んでいない明細の数量の和）
    quantities: HashMap<String, i64>,
    unassigned: Vec<NextYearUnassignedReceiving>,
    cutoff_exists: bool,
}

impl NextYearBreakdown {
    /// N(p)。候補の無い品は 0
    fn quantity(&self, product_code: &str) -> i64 {
        self.quantities.get(product_code).copied().unwrap_or(0)
    }

    /// 評価数量 `max(基準日の時点の在庫 − N(p), 0)`
    fn valuation_quantity(&self, product_code: &str, stock: i64) -> Result<i64, BizError> {
        let net = stock
            .checked_sub(self.quantity(product_code))
            .ok_or_else(|| BizError::ValidationFailed("在庫数計算オーバーフロー".to_string()))?;
        Ok(net.max(0))
    }
}

/// 翌年の候補・N(p)・問屋の決まらない入庫・境のある問屋の有無を、今の記録と今の境から求める。
/// 翌年の分の読取り・完了・完了の後の差の 3 つが呼び、この規則をほかに書かない（D-178）。
/// `in_year` は店が「年内の仕入れ」と選んだ入庫の明細の id。日付は `YYYY-MM-DD` の文字列の比べ
fn next_year_breakdown(
    conn: &DbConnection,
    base_date: &str,
    in_year: &[i64],
) -> Result<NextYearBreakdown, BizError> {
    // 年内の境（MM-DD）は基準日の年の月日として読む（完了の日の年ではない。O1-9）
    let year = base_date.get(..4).unwrap_or(base_date);
    let cutoff_date = |cutoff: &str| format!("{year}-{cutoff}");

    let mut candidates = Vec::new();
    let mut quantities: HashMap<String, i64> = HashMap::new();
    for row in stocktake_repo::list_next_year_candidate_rows(conn)? {
        let cutoff = cutoff_date(&row.year_end_cutoff);
        let slip_date = row.slip_date.unwrap_or_else(|| row.receiving_date.clone());
        // 届いた日が基準日以前、伝票の日付が境より後、境が基準日より前
        // （3 つ目は入庫の検査が伝票の日付 <= 届いた日を保証するので候補では届かない。DB に直に書かれた行への備えとして残す）
        let next_year = row.receiving_date.as_str() <= base_date
            && slip_date > cutoff
            && cutoff.as_str() < base_date;
        if !next_year {
            continue;
        }
        if !in_year.contains(&row.receiving_item_id) {
            let quantity = quantities.entry(row.product_code.clone()).or_insert(0);
            *quantity = quantity.checked_add(row.quantity).ok_or_else(|| {
                BizError::ValidationFailed("在庫数計算オーバーフロー".to_string())
            })?;
        }
        candidates.push(NextYearCandidate {
            receiving_item_id: row.receiving_item_id,
            receiving_record_id: row.receiving_record_id,
            wholesaler_name: row.wholesaler_name,
            slip_date,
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
        quantities,
        unassigned,
        cutoff_exists: !cutoffs.is_empty(),
    })
}

/// 基準日の検査（形と暦 → 今日より後 → 開始日の前年の 12/31 より前。TD-935。BIZ は時計を読まない）
fn validate_base_date(base_date: &str, started_at: &str, today: &str) -> Result<(), BizError> {
    validate_business_date(base_date)?;
    if base_date > today {
        return Err(BizError::ValidationFailed(
            "基準日に未来の日付は選べません".to_string(),
        ));
    }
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

fn count_kind(count: &StockCountRow) -> StockCountKind {
    if count.fresh {
        StockCountKind::Fresh
    } else {
        StockCountKind::Default
    }
}

fn reasons(derived: &DerivedStock) -> Vec<RecountReason> {
    derived
        .recheck_reasons
        .iter()
        .map(|reason| RecountReason::from(*reason))
        .collect()
}

fn range_ends(range: Option<(i64, i64)>) -> (Option<i64>, Option<i64>) {
    (range.map(|r| r.0), range.map(|r| r.1))
}

fn product_not_found(product_code: &str) -> BizError {
    BizError::NotFound(format!("商品が見つかりません: {product_code}"))
}

/// 日付の検査（形と暦 → 今日との比べ。Z2。BIZ は時計を読まず、CMD が渡す今日と比べる）
fn validate_count_date(business_date: &str, fresh: bool, today: &str) -> Result<(), BizError> {
    validate_business_date(business_date)?;
    if fresh && business_date != today {
        return Err(BizError::ValidationFailed(
            "入れ直す数の日付は今日だけです".to_string(),
        ));
    }
    if business_date > today {
        return Err(BizError::ValidationFailed(
            "未来の日付には保存できません".to_string(),
        ));
    }
    Ok(())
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

/// 要再確認の対象・拒否の対象を作る（40。値は写し。理由は写しが要再確認のときだけ）
fn recovery_target(
    conn: &DbConnection,
    copy: &StockCopyRow,
    block_reason: Option<CompletionBlockReason>,
) -> Result<CountRecoveryTarget, BizError> {
    let item = stocktake_repo::find_active_item_for_product(conn, &copy.product_code)?;
    let recount_reasons = if copy.stock_recheck {
        reasons(&stock_ledger::derive_stock(conn, &copy.product_code)?)
    } else {
        Vec::new()
    };
    Ok(CountRecoveryTarget {
        product_code: copy.product_code.clone(),
        product_name: copy.name.clone(),
        stock_unit: copy.stock_unit,
        stock: copy.stock_quantity,
        stock_range_low: copy.stock_range_low,
        stock_range_high: copy.stock_range_high,
        stocktake_item_id: item.map(|(item_id, _)| item_id),
        stocktake_id: item.map(|(_, stocktake_id)| stocktake_id),
        action: if item.is_some() {
            CountRecoveryAction::ActiveCount
        } else {
            CountRecoveryAction::CountNow
        },
        block_reason,
        recount_reasons,
    })
}

/// 商品コードの一覧のうち写しが要再確認の商品の対象（取込み・取消の結果、要再確認の一覧。40）
pub(crate) fn recheck_targets(
    conn: &DbConnection,
    product_codes: &[String],
) -> Result<Vec<CountRecoveryTarget>, BizError> {
    let mut targets = Vec::new();
    for code in product_codes {
        let copy =
            stocktake_repo::find_stock_copy(conn, code)?.ok_or_else(|| product_not_found(code))?;
        if copy.stock_recheck {
            targets.push(recovery_target(conn, &copy, None)?);
        }
    }
    Ok(targets)
}

/// 在庫連動を始める保存の拒否（30・40、ADR D8）。回復先は進行中の棚卸しに明細があれば `active_count`、
/// なければ `count_now`
pub(crate) fn recount_required(
    conn: &DbConnection,
    product_code: &str,
    message: &str,
) -> Result<BizError, BizError> {
    let copy = stocktake_repo::find_stock_copy(conn, product_code)?
        .ok_or_else(|| product_not_found(product_code))?;
    Ok(BizError::StocktakeGuard {
        message: message.to_string(),
        recovery: Box::new(StocktakeRecovery {
            code: StocktakeRecoveryCode::RecountRequired,
            targets: vec![recovery_target(conn, &copy, None)?],
            settlement_pending: None,
        }),
    })
}

/// 明細の表示用の写し（`actual_count`・`counted_at`）を効く計数に合わせる（35）
fn sync_item_copy(conn: &DbConnection, item_id: i64, product_code: &str) -> Result<(), BizError> {
    let ledger = read_ledger(conn, product_code)?;
    if let Some((rep, _)) = representative_count(&ledger)? {
        stocktake_repo::update_stocktake_item_count(
            conn,
            item_id,
            rep.count_value,
            &rep.counted_at,
        )?;
    }
    Ok(())
}

fn save_result(
    conn: &DbConnection,
    id: i64,
    product_code: &str,
    derived: &DerivedStock,
) -> Result<StockCountSaveResult, BizError> {
    let counts = inventory_repo::list_stock_counts_for_product(conn, product_code)?;
    let saved = counts
        .iter()
        .find(|count| count.id == id)
        .ok_or(BizError::DatabaseError(DbError::NotFound))?;
    let (low, high) = range_ends(derived.range);
    Ok(StockCountSaveResult {
        id,
        count_kind: count_kind(saved),
        stock: derived.stock,
        stock_range_low: low,
        stock_range_high: high,
        recount_reasons: reasons(derived),
        later_count_exists: counts
            .iter()
            .any(|other| other.id != id && is_after(other, saved)),
    })
}

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// 進行中の棚卸しを取得する（読み取り専用、TX不要）
///
/// UI-10-D1 / CMD-10 get_active_stocktake 用。IO層の薄いラッパー。
pub fn get_active_stocktake(
    conn: &DbConnection,
) -> Result<Option<stocktake_repo::Stocktake>, BizError> {
    Ok(stocktake_repo::find_active_stocktake(conn)?)
}

/// 明細の行に効く計数・差異・範囲・理由を足す（35「読取り」）
fn item_detail(
    conn: &DbConnection,
    row: StocktakeItemRow,
) -> Result<StocktakeItemDetail, BizError> {
    let ledger = read_ledger(conn, &row.product_code)?;
    let derived = stock_ledger::derive_ledger(&ledger)?;
    let rep = representative_count(&ledger)?;
    Ok(StocktakeItemDetail {
        id: row.id,
        stocktake_id: row.stocktake_id,
        product_code: row.product_code,
        name: row.name,
        department_name: row.department_name,
        system_stock: row.system_stock,
        actual_count: row.actual_count,
        counted_at: row.counted_at,
        current_stock: row.current_stock,
        is_discontinued: row.is_discontinued,
        stock_unit: row.stock_unit,
        count_value: rep.as_ref().map(|(count, _)| count.count_value),
        count_kind: rep.as_ref().map(|(count, _)| count_kind(count)),
        count_business_date: rep.as_ref().map(|(count, _)| count.business_date.clone()),
        stock_range_low: row.stock_range_low,
        stock_range_high: row.stock_range_high,
        recount_reasons: reasons(&derived),
        difference: rep.map(|(_, difference)| difference),
    })
}

/// 棚卸しアイテム一覧を取得する（読み取り専用、TX不要）
///
/// CMD-10 get_stocktake_items 用。BIZ-06-VAL-D1のページ下限を検証してIO層を呼ぶ。
/// items + progress を返す。
pub fn get_stocktake_items(
    conn: &DbConnection,
    stocktake_id: i64,
    department_id: Option<i64>,
    counted_only: Option<bool>,
    page: u32,
    per_page: u32,
) -> Result<
    (
        crate::db::PaginatedResult<StocktakeItemDetail>,
        stocktake_repo::StocktakeProgress,
    ),
    BizError,
> {
    if page < 1 {
        return Err(BizError::ValidationFailedAt {
            message: "ページ番号は1以上で指定してください".to_string(),
            field: "page".to_string(),
        });
    }
    if per_page < 1 {
        return Err(BizError::ValidationFailedAt {
            message: "1ページあたりの件数は1以上で指定してください".to_string(),
            field: "per_page".to_string(),
        });
    }

    let paginated = stocktake_repo::list_stocktake_items(
        conn,
        stocktake_id,
        department_id,
        counted_only,
        page,
        per_page,
    )?;
    let progress = stocktake_repo::get_stocktake_progress(conn, stocktake_id)?;
    let items = paginated
        .items
        .into_iter()
        .map(|row| item_detail(conn, row))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        crate::db::PaginatedResult {
            items,
            total_count: paginated.total_count,
            page: paginated.page,
            per_page: paginated.per_page,
        },
        progress,
    ))
}

/// 棚卸しの読取りの入力（35 §20.4、42 CMD-10）。読んだ番号と、指定済みの商品キーを分ける
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StocktakeItemQuery {
    /// バーコードの読取り・番号の入力（番号から品を引く。30 §4.3）
    Number { number: String },
    /// 指定済みの商品キー（候補の click・品名で 1 件に絞った結果・直リンク）。番号として引かず、完全一致
    ProductCode { product_code: String },
}

/// 棚卸しの読取りの結果（単一の明細・共有の元JAN の候補・なし・割当の不一致を分ける。35 §20.4）
#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StocktakeItemLookup {
    /// 明細 1 件（固有の番号・指定済みの商品キー）
    Item { item: StocktakeItemDetail },
    /// 共有の元JAN の候補（同じ棚卸しの中に明細のある品だけ。選ぶまで数えない）
    Candidates {
        candidates: Vec<crate::biz::instore_code::NumberCandidate>,
    },
    /// この棚卸しに無い
    NotFound,
    /// 割当の合わない番号（品名〈無ければ商品キー〉・番号・原因。数えない）
    Refused {
        issue: crate::biz::instore_code::AllocationIssue,
    },
}

/// 棚卸しの明細を引く（読み取り専用、TX不要。UI-10-D2 / CMD-10 find_stocktake_item 用）
pub fn find_stocktake_item(
    conn: &DbConnection,
    stocktake_id: i64,
    query: &StocktakeItemQuery,
) -> Result<StocktakeItemLookup, BizError> {
    use crate::biz::instore_code::{self, NumberCandidate, SalesNumberLookup};
    let in_stocktake = |product_code: &str| {
        stocktake_repo::find_stocktake_item_by_code(conn, stocktake_id, product_code)
    };
    let products = match query {
        StocktakeItemQuery::ProductCode { product_code } => {
            return Ok(match in_stocktake(product_code)? {
                Some(row) => StocktakeItemLookup::Item {
                    item: item_detail(conn, row)?,
                },
                None => StocktakeItemLookup::NotFound,
            })
        }
        StocktakeItemQuery::Number { number } => {
            match instore_code::find_products_by_sales_number(conn, number)? {
                SalesNumberLookup::Refused(refusal) => {
                    return Ok(StocktakeItemLookup::Refused {
                        issue: instore_code::refusal_issue(conn, &refusal)?,
                    })
                }
                SalesNumberLookup::Products(products) => products,
            }
        }
    };
    if let [only] = products.as_slice() {
        return Ok(match in_stocktake(&only.product_code)? {
            Some(row) => StocktakeItemLookup::Item {
                item: item_detail(conn, row)?,
            },
            None => StocktakeItemLookup::NotFound,
        });
    }
    let mut candidates = Vec::new();
    for product in &products {
        if in_stocktake(&product.product_code)?.is_some() {
            candidates.push(NumberCandidate::from(product));
        }
    }
    Ok(if candidates.is_empty() {
        StocktakeItemLookup::NotFound
    } else {
        StocktakeItemLookup::Candidates { candidates }
    })
}

/// 最後に完了した棚卸しを取得する（読み取り専用、TX不要）
///
/// UI-10-D5 / CMD-10 get_last_completed_stocktake 用。IO層の薄いラッパー。
pub fn get_last_completed_stocktake(
    conn: &DbConnection,
) -> Result<Option<stocktake_repo::LastStocktakeSummary>, BizError> {
    Ok(stocktake_repo::find_last_completed_stocktake(conn)?)
}

/// 精算が完了の時点の入力に入るか（精算回数 ≤ 完了の時点の精算の n。`after` が完了日なら、精算日 < 完了日の
/// 精算も入る = 完了の後の比較の範囲。35「完了」、ADR D6）
fn settlement_kept(
    settlement: &SettlementRow,
    settlement_n: Option<i64>,
    after: Option<&str>,
) -> bool {
    settlement_n.is_some_and(|no| settlement.settlement_no <= no)
        || after.is_some_and(|date| settlement.settlement_date.as_str() < date)
}

/// 完了した棚卸しのうち、指定の精算が完了の後の比較の範囲に入るもの（完了の日時の昇順）。
/// 範囲による候補で、記録の詳細のどの数が実際に変わるかは見ない（BIZ-03 の取消の前の読取り。32 §15.6b）
pub(crate) fn completed_stocktakes_comparing_settlement(
    conn: &DbConnection,
    settlement: &SettlementRow,
) -> Result<Vec<AffectedStocktake>, BizError> {
    let settlements = sales_repo::list_active_settlements(conn)?;
    Ok(stocktake_repo::list_completed_stocktake_cutoffs(conn)?
        .into_iter()
        .filter(|(_, completed_at, cutoff)| {
            settlement_kept(
                settlement,
                settlement_no_within(&settlements, cutoff.import_id),
                Some(completed_at.get(..10).unwrap_or(completed_at)),
            )
        })
        .map(|(stocktake_id, completed_at, _)| AffectedStocktake {
            stocktake_id,
            completed_at,
        })
        .collect())
}

/// 完了の時点の入力に絞る（計数・movement・精算をカーソル以下に。`after` があれば、完了の後に入れた
/// 完了の前の入出庫・初期在庫・精算の記録を足す。計数はカーソル以下だけ。35「完了」）。
/// 精算は完了の時点の精算の n（取込みのカーソル以下の今 active な取込みの最大の精算回数。ADR D6）以下で決める
fn ledger_at_cutoff(ledger: &Ledger, cutoff: StocktakeCutoff, after: Option<&str>) -> Ledger {
    let settlement_n = settlement_no_within(&ledger.settlements, cutoff.import_id);
    let settlements: Vec<SettlementRow> = ledger
        .settlements
        .iter()
        .filter(|settlement| settlement_kept(settlement, settlement_n, after))
        .cloned()
        .collect();
    let movements = ledger
        .movements
        .iter()
        .filter(|movement| match movement.settlement_no {
            Some(no) => settlements.iter().any(|s| s.settlement_no == no),
            None => {
                cutoff.movement_id.is_some_and(|id| movement.id <= id)
                    || after.is_some_and(|date| movement.business_date.as_str() <= date)
            }
        })
        .cloned()
        .collect();
    Ledger {
        counts: ledger
            .counts
            .iter()
            .filter(|count| cutoff.count_id.is_some_and(|id| count.id <= id))
            .cloned()
            .collect(),
        movements,
        linked_sale_imports: ledger
            .linked_sale_imports
            .iter()
            .filter(|import_id| settlements.iter().any(|s| s.import_id == **import_id))
            .copied()
            .collect(),
        settlements,
    }
}

/// 評価額（円。§20.5a の関数を 1 行に当て、丸めた後の総額）
fn valuation_yen(
    cost_price_centi: i64,
    quantity: i64,
    stock_unit: ProductStockUnit,
    product_code: &str,
) -> Result<i64, BizError> {
    let line = cost_line_centi(
        i128::from(cost_price_centi),
        quantity,
        price_basis_quantity(stock_unit),
        product_code,
    )?;
    cost_total_yen(&[line])
}

/// 完了の後の差（35「完了」、ADR D6）。読取りで求め、保存しない
fn after_completion_diff(
    conn: &DbConnection,
    stocktake_id: i64,
    items: &[stocktake_repo::StocktakeRecordItemRow],
    cutoff: StocktakeCutoff,
    completion_date: &str,
    base_date: Option<&str>,
) -> Result<AfterCompletionDiff, BizError> {
    // 翌年の分を持つ完了は、今の記録と今の境から求め直した N(p)（保存した「年内の仕入れ」の明細は除く）を
    // 在庫と範囲の両端から引いて 0 で止めてから比べる（D-178）
    let next_year = match base_date {
        Some(date) if items.iter().any(|item| item.next_year_quantity.is_some()) => {
            let in_year = stocktake_repo::list_stocktake_in_year_receiving_ids(conn, stocktake_id)?;
            Some(next_year_breakdown(conn, date, &in_year)?)
        }
        _ => None,
    };
    let (mut confirmed, mut recheck) = (Vec::new(), Vec::new());
    let mut confirmed_total: i128 = 0;
    for item in items {
        let (Some(valuation_quantity), Some(cost)) =
            (item.valuation_quantity, item.valuation_cost_price_centi)
        else {
            continue;
        };
        let ledger = ledger_at_cutoff(
            &read_ledger(conn, &item.product_code)?,
            cutoff,
            Some(completion_date),
        );
        // 基準日が null の完了済みの行（この版より前の完了）は今のまま完了の時点の在庫と比べる（VAL-D6）
        let derived = match base_date {
            Some(date) => stock_ledger::derive_at_base_date(
                &ledger,
                BaseDate {
                    date,
                    initial_stock_included: item.initial_stock_included,
                },
            )?,
            None => stock_ledger::derive_ledger(&ledger)?,
        };
        let yen = |quantity: i64| {
            valuation_yen(cost, quantity.max(0), item.stock_unit, &item.product_code)
        };
        let base = i128::from(yen(valuation_quantity)?);
        let diff =
            |quantity: i64| -> Result<i128, BizError> { Ok(i128::from(yen(quantity)?) - base) };
        // 基準日か翌年の分が NULL の明細（前の版の完了）は引かずに前のまま
        let net = |quantity: i64| match (&next_year, item.next_year_quantity) {
            (Some(next_year), Some(_)) => {
                next_year.valuation_quantity(&item.product_code, quantity)
            }
            _ => Ok(quantity),
        };
        let stock = net(derived.stock)?;
        let (low, high) = range_ends(derived.range);
        let (low, high) = (low.map(net).transpose()?, high.map(net).transpose()?);
        let quantity_differs = [Some(stock), low, high]
            .into_iter()
            .flatten()
            .any(|quantity| quantity.max(0) != valuation_quantity);
        if !quantity_differs {
            continue;
        }
        let stock_diff = diff(stock)?;
        let entry = AfterCompletionDiffItem {
            product_code: item.product_code.clone(),
            product_name: item.product_name.clone(),
            stock_unit: item.stock_unit,
            valuation_quantity,
            stock_at_base_date: stock,
            stock_at_base_date_low: low,
            stock_at_base_date_high: high,
            valuation_diff_yen: stock_diff.to_string(),
            valuation_diff_low_yen: low.map(diff).transpose()?.map(|v| v.to_string()),
            valuation_diff_high_yen: high.map(diff).transpose()?.map(|v| v.to_string()),
        };
        if derived.range.is_some() {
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

/// 棚卸し記録詳細を wire DTO として返す（65。明細と header から読み、補正の movement の節を持たない）。
///
/// 35-biz-stocktake-service.md「完了」/ REQ-206 / REQ-207
pub fn get_stocktake_record(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<StocktakeRecordDetail, BizError> {
    let core = match stocktake_repo::get_stocktake_record_detail(conn, stocktake_id) {
        Ok(core) => core,
        Err(DbError::NotFound) => {
            return Err(BizError::NotFound(format!(
                "棚卸し記録が見つかりません: {stocktake_id}"
            )))
        }
        Err(error) => return Err(BizError::DatabaseError(error)),
    };

    let status = match core.header.status.as_str() {
        "in_progress" => StocktakeStatus::InProgress,
        "completed" => StocktakeStatus::Completed,
        unexpected => {
            return Err(BizError::DatabaseError(DbError::QueryFailed(format!(
                "unexpected stocktake status: {unexpected}"
            ))))
        }
    };
    let completed = status == StocktakeStatus::Completed;
    let mut items = Vec::with_capacity(core.items.len());
    for row in &core.items {
        let mut ledger = read_ledger(conn, &row.product_code)?;
        if completed {
            ledger = ledger_at_cutoff(&ledger, core.cutoff, None);
        }
        let rep = representative_count(&ledger)?;
        let difference = rep.as_ref().map(|(_, difference)| *difference);
        let loss_cost_centi = match (difference, row.valuation_cost_price_centi) {
            (Some(difference), Some(cost)) if difference < 0 => Some(
                cost_line_centi(
                    i128::from(cost),
                    -difference,
                    price_basis_quantity(row.stock_unit),
                    &row.product_code,
                )?
                .to_string(),
            ),
            _ => None,
        };
        items.push(StocktakeRecordDetailItem {
            product_code: row.product_code.clone(),
            product_name: row.product_name.clone(),
            department_name: row.department_name.clone(),
            stock_unit: row.stock_unit,
            count_value: rep.as_ref().map(|(count, _)| count.count_value),
            count_kind: rep.as_ref().map(|(count, _)| count_kind(count)),
            count_business_date: rep.as_ref().map(|(count, _)| count.business_date.clone()),
            difference,
            valuation_quantity: row.valuation_quantity,
            valuation_cost_price_centi: row.valuation_cost_price_centi,
            loss_cost_centi,
            initial_stock_included: row.initial_stock_included,
            next_year_quantity: row.next_year_quantity,
        });
    }
    let after_completion = match (&core.header.completed_at, completed) {
        (Some(completed_at), true) => Some(after_completion_diff(
            conn,
            stocktake_id,
            &core.items,
            core.cutoff,
            completed_at.get(..10).unwrap_or(completed_at),
            core.base_date.as_deref(),
        )?),
        _ => None,
    };

    Ok(StocktakeRecordDetail {
        id: core.header.id,
        started_at: core.header.started_at,
        completed_at: core.header.completed_at,
        status,
        total_cost: core.header.total_cost,
        base_date: core.base_date,
        item_count: core.item_count,
        items,
        after_completion,
    })
}

/// 棚卸し進捗を取得する（読み取り専用、TX不要。計数済み = 明細を参照する計数がある）
///
/// 35-biz-stocktake-service.md §20.6
#[cfg_attr(not(test), expect(dead_code))]
pub fn get_stocktake_progress(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<StocktakeProgressBiz, BizError> {
    // 1. 棚卸し存在チェック
    let stocktake = stocktake_repo::find_stocktake_by_id(conn, stocktake_id)?.ok_or_else(|| {
        BizError::NotFound(format!("棚卸しが見つかりません: ID {}", stocktake_id))
    })?;

    // 2. DB進捗取得
    let db_progress = stocktake_repo::get_stocktake_progress(conn, stocktake_id)?;

    // 3. BIZ型に変換
    Ok(StocktakeProgressBiz {
        stocktake_id,
        status: stocktake.status,
        total_items: db_progress.total_items as usize,
        counted_items: db_progress.counted_items as usize,
        uncounted_items: db_progress.uncounted_items as usize,
    })
}

/// 計数を保存する（35「計数の保存」、ADR D5）。1 商品 1 TX で INSERT し写しを求め直す。
///
/// 検査の順: 形と暦 → 今日との比べ → 値の範囲 → TX の中で明細の進行中と商品の一致 → INSERT →
/// `recompute_stock` → 明細の写し。`today` は CMD が渡す PC の今日
pub fn save_stock_count(
    conn: &mut DbConnection,
    req: &SaveStockCountRequest,
    today: &str,
) -> Result<StockCountSaveResult, BizError> {
    validate_count_date(&req.business_date, req.fresh, today)?;
    validate_count_value(req.count_value)?;

    let tx = conn.transaction().map_err(DbError::from)?;
    if stocktake_repo::find_stock_copy(&tx, &req.product_code)?.is_none() {
        return Err(product_not_found(&req.product_code));
    }
    if let Some(item_id) = req.stocktake_item_id {
        let matches = stocktake_repo::find_stocktake_item_with_parent_status(&tx, item_id)?
            .is_some_and(|(item, status)| {
                status == "in_progress" && item.product_code == req.product_code
            });
        if !matches {
            return Err(BizError::ValidationFailed(
                "この明細は別の商品です".to_string(),
            ));
        }
    }
    // fresh のカーソルは INSERT と同じ TX で読む（ADR D3・D9。精算回数は鍵の n、判定の n は取込みのカーソルから）
    let (settlement_no, seen_movement_id, seen_import_id) = if req.fresh {
        (
            sales_repo::list_active_settlements(&tx)?
                .last()
                .map(|settlement| settlement.settlement_no),
            Some(inventory_repo::max_movement_id(&tx)?),
            sales_repo::max_csv_import_id(&tx)?,
        )
    } else {
        (None, None, None)
    };
    let id = inventory_repo::insert_stock_count(
        &tx,
        &NewStockCount {
            product_code: req.product_code.clone(),
            count_value: req.count_value,
            fresh: req.fresh,
            business_date: req.business_date.clone(),
            settlement_no,
            seen_movement_id,
            seen_import_id,
            stocktake_item_id: req.stocktake_item_id,
        },
    )?;
    let derived = recompute_stock(&tx, &req.product_code)?;
    if let Some(item_id) = req.stocktake_item_id {
        sync_item_copy(&tx, item_id, &req.product_code)?;
    }
    let result = save_result(&tx, id, &req.product_code, &derived)?;
    tx.commit().map_err(DbError::from)?;
    Ok(result)
}

/// 後入力の確認と計数の欄の商品の文脈（読取りだけ。35・42）
pub fn preview_stock_count_placement(
    conn: &DbConnection,
    product_code: &str,
    business_date: &str,
    today: &str,
) -> Result<CountPlacementPreview, BizError> {
    validate_count_date(business_date, false, today)?;
    let copy = stocktake_repo::find_stock_copy(conn, product_code)?
        .ok_or_else(|| product_not_found(product_code))?;
    let ledger = read_ledger(conn, product_code)?;
    // これから保存する既定の計数（どの計数よりも後に保存される）
    let planned = StockCountRow {
        id: i64::MAX,
        count_value: 0,
        fresh: false,
        business_date: business_date.to_string(),
        seen_movement_id: None,
        seen_import_id: None,
        counted_at: String::new(),
    };
    let later_count_exists = ledger.counts.iter().any(|count| is_after(count, &planned));
    let derived = stock_ledger::derive_ledger(&ledger)?;
    let rep = representative_count(&ledger)?;
    Ok(CountPlacementPreview {
        later_count_exists,
        product_name: copy.name,
        stock_unit: copy.stock_unit,
        stock: copy.stock_quantity,
        stock_range_low: copy.stock_range_low,
        stock_range_high: copy.stock_range_high,
        recount_reasons: reasons(&derived),
        count_value: rep.as_ref().map(|(count, _)| count.count_value),
        count_kind: rep.as_ref().map(|(count, _)| count_kind(count)),
        count_business_date: rep.map(|(count, _)| count.business_date),
    })
}

/// 未計数の明細を値 0 の既定の計数でまとめて片付ける（35「完了」の未計数を片付ける操作）。
/// 1 TX、商品ごとに求め直す。各計数は進行中の棚卸しの当該明細を参照する
pub fn zero_uncounted_items(
    conn: &mut DbConnection,
    stocktake_id: i64,
    product_codes: &[String],
    business_date: &str,
    today: &str,
) -> Result<Vec<StockCountSaveResult>, BizError> {
    validate_count_date(business_date, false, today)?;
    let tx = conn.transaction().map_err(DbError::from)?;
    // 書く前に全ての商品の明細を確かめる（1 つでも無ければ何も書かない）
    let mut items = Vec::with_capacity(product_codes.len());
    for code in product_codes {
        match stocktake_repo::find_active_item_for_product(&tx, code)? {
            Some((item_id, active_id)) if active_id == stocktake_id => items.push((code, item_id)),
            _ => {
                return Err(BizError::ValidationFailed(format!(
                    "この商品は棚卸しの対象にありません: {code}"
                )))
            }
        }
    }
    let mut results = Vec::with_capacity(items.len());
    for (code, item_id) in items {
        let id = inventory_repo::insert_stock_count(
            &tx,
            &NewStockCount {
                product_code: code.clone(),
                count_value: 0,
                fresh: false,
                business_date: business_date.to_string(),
                settlement_no: None,
                seen_movement_id: None,
                seen_import_id: None,
                stocktake_item_id: Some(item_id),
            },
        )?;
        let derived = recompute_stock(&tx, code)?;
        sync_item_copy(&tx, item_id, code)?;
        results.push(save_result(&tx, id, code, &derived)?);
    }
    tx.commit().map_err(DbError::from)?;
    Ok(results)
}

/// 要再確認の一覧（写しが要再確認の商品。棚卸しが無いときも読める。35「読取り」）
pub fn list_recheck_products(conn: &DbConnection) -> Result<Vec<CountRecoveryTarget>, BizError> {
    recheck_targets(conn, &stocktake_repo::list_recheck_product_codes(conn)?)
}

/// 棚卸しを開始する（TX + operation_log TX外。自動の 0 の入力は持たない。35「開始と明細」）
///
/// 35-biz-stocktake-service.md §20.3
pub fn start_stocktake(conn: &mut DbConnection) -> Result<StartStocktakeResult, BizError> {
    // 1. TX外: 進行中チェック
    if let Some(existing) = stocktake_repo::find_active_stocktake(conn)? {
        return Err(BizError::StocktakeInProgress(format!(
            "進行中の棚卸しがあります（ID: {}、開始日: {}）。完了してから新しい棚卸しを開始してください",
            existing.id, existing.started_at
        )));
    }

    // 2. TX外: 対象商品の取得（全商品、フィルタなし）
    let products = stocktake_repo::find_stocktake_eligible_products(conn)?;
    if products.is_empty() {
        return Err(BizError::ValidationFailed(
            "棚卸し対象の商品がありません".to_string(),
        ));
    }

    // 3. TX: header と明細（system_stock は作成時の写し、actual_count は NULL）
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let tx = conn.transaction().map_err(DbError::from)?;
    let stocktake_id = stocktake_repo::insert_stocktake(&tx, &now)?;
    for product in &products {
        stocktake_repo::insert_stocktake_item(
            &tx,
            &NewStocktakeItem {
                stocktake_id,
                product_code: product.product_code.clone(),
                system_stock: product.stock_quantity,
                actual_count: None,
            },
        )?;
    }
    tx.commit().map_err(DbError::from)?;

    // 4. TX外: 操作ログ記録（失敗は警告だけ）
    let item_count = products.len();
    let detail = serde_json::json!({
        "stocktake_id": stocktake_id,
        "item_count": item_count,
    })
    .to_string();
    let log = NewOperationLog {
        operation_type: "stocktake_start".to_string(),
        summary: format!("棚卸しを開始しました（対象: {}件）", item_count),
        detail_json: Some(detail),
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }

    Ok(StartStocktakeResult {
        stocktake_id,
        item_count,
    })
}

/// 効く計数ごとの `settlement_pending` の判定（35 の表の (i)〜(iii)）。当たった条件を hint に積む。
/// (ii) は計数の日付と基準日の間（両端を含む）と欠けの両隣の精算日が重なる欠けで、fresh の n で切らない（D-167）
fn settlement_pending(
    counts: &[&StockCountRow],
    base_date: &str,
    settlements: &[SettlementRow],
    hint: &mut SettlementPendingHint,
) -> bool {
    let present: Vec<i64> = settlements.iter().map(|s| s.settlement_no).collect();
    let mut pending = false;
    for count in counts {
        let x = count.business_date.as_str();
        let n = usable_cursor(count, settlements);
        // (i) 精算日が X 以上の取り込み済みの精算が無い
        if !settlements.iter().any(|s| s.settlement_date.as_str() >= x) {
            pending = true;
            if hint.on_or_after.as_deref().is_none_or(|max| x > max) {
                hint.on_or_after = Some(x.to_string());
            }
        }
        // (ii) 取り込まれていない k の隣の精算日の区間 [d_a, d_b] が、X と基準日の間に重なる
        let (low, high) = if x <= base_date {
            (x, base_date)
        } else {
            (base_date, x)
        };
        for gap in missing_ranges(&present) {
            let date_of = |no: i64| {
                settlements
                    .iter()
                    .find(|s| s.settlement_no == no)
                    .map(|s| s.settlement_date.as_str())
            };
            let (Some(before), Some(after)) = (date_of(gap.from - 1), date_of(gap.to + 1)) else {
                continue;
            };
            if before <= high && low <= after {
                pending = true;
                if !hint.missing.contains(&gap) {
                    hint.missing.push(gap);
                }
            }
        }
        // (iii) 既定の計数（と n が NULL の fresh）で、精算日が X より前の取り込み済みの精算が無い
        if n.is_none() && !settlements.iter().any(|s| s.settlement_date.as_str() < x) {
            pending = true;
            if hint.before.as_deref().is_none_or(|min| x < min) {
                hint.before = Some(x.to_string());
            }
        }
    }
    pending
}

/// 翌年の分の読取り（35 §20.4a。完了の確認の窓が確定の前に出す。何も書かない）。
/// 完了を止める理由があっても返す。0 で止まる品は初期在庫と年内の選択・今の計数で変わる
pub fn preview_next_year_purchases(
    conn: &DbConnection,
    stocktake_id: i64,
    base_date: &str,
    initial_stock_choices: &HashMap<String, bool>,
    in_year_receiving_item_ids: &[i64],
    today: &str,
) -> Result<NextYearPreview, BizError> {
    let stocktake = in_progress_stocktake(conn, stocktake_id)?;
    validate_base_date(base_date, &stocktake.started_at, today)?;
    let next_year = next_year_breakdown(conn, base_date, in_year_receiving_item_ids)?;

    let mut clamped = Vec::new();
    for item in stocktake_repo::list_items_for_completion(conn, stocktake_id)? {
        let next_year_quantity = next_year.quantity(&item.product_code);
        // N(p) > 0 の品には候補がある（名前は候補から取る）
        let Some(candidate) = next_year
            .candidates
            .iter()
            .find(|c| next_year_quantity > 0 && c.product_code == item.product_code)
        else {
            continue;
        };
        let ledger = read_ledger(conn, &item.product_code)?;
        let (_, choice) = initial_stock_choice(
            &ledger,
            base_date,
            &item.product_code,
            initial_stock_choices,
        );
        let at = BaseDate {
            date: base_date,
            initial_stock_included: choice,
        };
        let stock_at_base_date = stock_ledger::derive_at_base_date(&ledger, at)?.stock;
        if stock_at_base_date < next_year_quantity {
            clamped.push(NextYearClampedItem {
                product_code: item.product_code,
                product_name: candidate.product_name.clone(),
                stock_unit: item.stock_unit,
                stock_at_base_date,
                next_year_quantity,
            });
        }
    }
    clamped.sort_by(|a, b| a.product_code.cmp(&b.product_code));
    Ok(NextYearPreview {
        candidates: next_year.candidates,
        clamped,
        unassigned: next_year.unassigned,
        cutoff_exists: next_year.cutoff_exists,
    })
}

/// 棚卸しを完了する（35「完了」、ADR D6）。基準日を検査し、理由を全部調べてから拒み（何も書かない）、
/// 通れば、確認の窓で見せた翌年の分が今と同じかを確かめてから（違えば `next_year_changed` で拒む）、
/// 評価数量・翌年の分・評価原価・総額・カーソル・基準日・初期在庫の選択・「年内の仕入れ」の明細を固定する。
/// 在庫を動かさず、movement を作らない
pub fn complete_stocktake(
    conn: &mut DbConnection,
    req: &CompleteStocktakeRequest,
) -> Result<StocktakeResult, BizError> {
    let stocktake = in_progress_stocktake(conn, req.stocktake_id)?;
    let base_date = req.base_date.as_str();
    validate_base_date(base_date, &stocktake.started_at, &req.today)?;

    let tx = conn.transaction().map_err(DbError::from)?;
    let items = stocktake_repo::list_items_for_completion(&tx, req.stocktake_id)?;
    let settlements = sales_repo::list_active_settlements(&tx)?;

    // 1. 拒否の理由を全部集める。基準日は「日付が基準日の既定の計数」として条件 1 を当てる（商品に依らない）
    let mut hint = SettlementPendingHint {
        missing: Vec::new(),
        on_or_after: None,
        before: None,
    };
    let base_count = StockCountRow {
        id: 0,
        count_value: 0,
        fresh: false,
        business_date: base_date.to_string(),
        seen_movement_id: None,
        seen_import_id: None,
        counted_at: String::new(),
    };
    let base_pending = settlement_pending(&[&base_count], base_date, &settlements, &mut hint);
    let mut targets = Vec::new();
    let mut valuations = Vec::with_capacity(items.len());
    let mut differences = 0_usize;
    for item in &items {
        let ledger = read_ledger(&tx, &item.product_code)?;
        let (effective, _) = stock_ledger::effective_counts(&ledger.counts)?;
        let mut blocks = Vec::new();
        if item.stock_recheck {
            blocks.push(CompletionBlockReason::Recheck);
        }
        if !(item.counted || item.is_discontinued && item.stock_quantity == 0) {
            blocks.push(CompletionBlockReason::Uncounted);
        }
        if settlement_pending(&effective, base_date, &settlements, &mut hint) {
            blocks.push(CompletionBlockReason::SettlementPending);
        }
        // 登録日が基準日より後の初期在庫（計数の有無に依らない）は店の選択が要る（TD-934）
        let (initial_after_base, choice) = initial_stock_choice(
            &ledger,
            base_date,
            &item.product_code,
            &req.initial_stock_choices,
        );
        if initial_after_base && choice.is_none() {
            blocks.push(CompletionBlockReason::InitialStockAfterBaseDate);
        }
        if blocks.is_empty() {
            let at = BaseDate {
                date: base_date,
                initial_stock_included: choice,
            };
            valuations.push((
                stock_ledger::derive_at_base_date(&ledger, at)?.stock,
                choice,
            ));
        } else {
            let copy = stocktake_repo::find_stock_copy(&tx, &item.product_code)?
                .ok_or_else(|| product_not_found(&item.product_code))?;
            for block in blocks {
                targets.push(recovery_target(&tx, &copy, Some(block))?);
            }
        }
        if representative_count(&ledger)?.is_some_and(|(_, difference)| difference != 0) {
            differences += 1;
        }
    }
    if !targets.is_empty() || base_pending {
        hint.missing.sort_by_key(|gap| (gap.from, gap.to));
        let has_pending = base_pending
            || targets
                .iter()
                .any(|t| t.block_reason == Some(CompletionBlockReason::SettlementPending));
        return Err(BizError::StocktakeGuard {
            message: COMPLETION_BLOCKED_MESSAGE.to_string(),
            recovery: Box::new(StocktakeRecovery {
                code: StocktakeRecoveryCode::CompletionBlocked,
                targets,
                settlement_pending: has_pending.then_some(hint),
            }),
        });
    }

    // 2. 確認の窓で見せた翌年の分（候補・問屋の決まらない入庫・境のある問屋の有無）が今と同じか。
    //    欠け・余り・重複・有無の違いはどれも、理由を分けずに何も書かずに拒む（D-178）
    let in_year: Vec<i64> = req
        .next_year_choices
        .iter()
        .filter(|choice| choice.in_year)
        .map(|choice| choice.receiving_item_id)
        .collect();
    let next_year = next_year_breakdown(&tx, base_date, &in_year)?;
    let sorted = |mut ids: Vec<i64>| {
        ids.sort_unstable();
        ids
    };
    let candidate_ids = next_year.candidates.iter().map(|c| c.receiving_item_id);
    let chosen_ids = req.next_year_choices.iter().map(|c| c.receiving_item_id);
    let unassigned_ids = next_year.unassigned.iter().map(|r| r.receiving_record_id);
    if sorted(candidate_ids.collect()) != sorted(chosen_ids.collect())
        || sorted(unassigned_ids.collect()) != sorted(req.next_year_unassigned_ids.clone())
        || next_year.cutoff_exists != req.next_year_cutoff_exists
    {
        return Err(BizError::StocktakeGuard {
            message: NEXT_YEAR_CHANGED_MESSAGE.to_string(),
            recovery: Box::new(StocktakeRecovery {
                code: StocktakeRecoveryCode::NextYearChanged,
                targets: Vec::new(),
                settlement_pending: None,
            }),
        });
    }

    // 3. 評価数量・翌年の分・評価原価・総額（§20.5a の後に安全な整数の範囲）と「年内の仕入れ」の明細
    let mut line_centis: Vec<i128> = Vec::with_capacity(items.len());
    for (item, (stock, choice)) in items.iter().zip(valuations) {
        let valuation_quantity = next_year.valuation_quantity(&item.product_code, stock)?;
        stocktake_repo::update_stocktake_item_valuation(
            &tx,
            item.id,
            item.cost_price_centi,
            valuation_quantity,
            choice,
            next_year.quantity(&item.product_code),
        )?;
        line_centis.push(cost_line_centi(
            i128::from(item.cost_price_centi),
            valuation_quantity,
            price_basis_quantity(item.stock_unit),
            &item.product_code,
        )?);
    }
    let total_cost = check_safe_integer(i128::from(cost_total_yen(&line_centis)?), "合計金額")?;
    for receiving_item_id in &in_year {
        stocktake_repo::insert_stocktake_in_year_receiving(
            &tx,
            req.stocktake_id,
            *receiving_item_id,
        )?;
    }

    // 4. カーソルと header（完了日は CMD が渡す今日）
    let cutoff = StocktakeCutoff {
        import_id: sales_repo::max_csv_import_id(&tx)?,
        count_id: inventory_repo::max_stock_count_id(&tx)?,
        movement_id: Some(inventory_repo::max_movement_id(&tx)?),
    };
    let completed_at = format!("{}T{}", req.today, chrono::Local::now().format("%H:%M:%S"));
    stocktake_repo::complete_stocktake(
        &tx,
        req.stocktake_id,
        total_cost,
        &completed_at,
        cutoff,
        base_date,
    )?;
    tx.commit().map_err(DbError::from)?;

    // 5. TX外: 操作ログ（差異の件数は差異が null でなく 0 でない明細の数）
    let total_items = items.len();
    let detail = serde_json::json!({
        "stocktake_id": req.stocktake_id,
        "total_cost": total_cost,
        "total_items": total_items,
        "difference_count": differences,
    })
    .to_string();
    let log = NewOperationLog {
        operation_type: "stocktake_complete".to_string(),
        summary: format!(
            "棚卸しを確定しました（差異: {}件、仕入原価総額: ¥{}）",
            differences, total_cost
        ),
        detail_json: Some(detail),
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::stock_ledger::settlement_support::{roll_back, settlement, z004_movement};
    use crate::db::init_database;
    use crate::db::product_repo::{self, NewProduct};

    /// 計数の日付・完了の今日（D）と前後の日
    const D: &str = "2026-10-15";
    const D1: &str = "2026-10-14";
    const D2: &str = "2026-10-13";
    const D_NEXT: &str = "2026-10-16";

    fn save(
        conn: &mut DbConnection,
        code: &str,
        value: i64,
        date: &str,
        fresh: bool,
        item: Option<i64>,
    ) -> Result<StockCountSaveResult, BizError> {
        save_stock_count(
            conn,
            &SaveStockCountRequest {
                product_code: code.to_string(),
                count_value: value,
                fresh,
                business_date: date.to_string(),
                stocktake_item_id: item,
            },
            D,
        )
    }

    fn item_id(conn: &DbConnection, stocktake_id: i64, code: &str) -> i64 {
        conn.query_row(
            "SELECT id FROM stocktake_items WHERE stocktake_id = ?1 AND product_code = ?2",
            rusqlite::params![stocktake_id, code],
            |row| row.get(0),
        )
        .unwrap()
    }

    /// 業務日 `date` の入庫の movement を入れ（写しは求め直さない）、id を返す
    fn receive(conn: &DbConnection, code: &str, quantity: i64, date: &str) -> i64 {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 reference_type, reference_id, created_at, business_date, phase)
             VALUES (?1, 'receiving', ?2, 0, 'receiving_record', 1, ?3 || 'T12:00:00', ?3, 0)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn recompute(conn: &mut DbConnection, code: &str) {
        let tx = conn.transaction().unwrap();
        recompute_stock(&tx, code).unwrap();
        tx.commit().unwrap();
    }

    fn count_rows(conn: &DbConnection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM stock_counts", [], |row| row.get(0))
            .unwrap()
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

    fn complete(conn: &mut DbConnection, stocktake_id: i64) -> Result<StocktakeResult, BizError> {
        complete_stocktake(
            conn,
            &CompleteStocktakeRequest {
                stocktake_id,
                today: D.to_string(),
                base_date: D.to_string(),
                initial_stock_choices: Default::default(),
                ..Default::default()
            },
        )
    }

    fn header_status(conn: &DbConnection, stocktake_id: i64) -> String {
        conn.query_row(
            "SELECT status FROM stocktakes WHERE id = ?1",
            [stocktake_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn setup_test_db() -> (tempfile::TempDir, DbConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        (dir, conn)
    }

    fn seed_product(conn: &DbConnection, product_code: &str, stock_quantity: i64) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: None,
            name: format!("商品{}", product_code),
            department_id: 1,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity,
            stock_unit: "pcs".to_string(),
            is_discontinued: false,
            plu_dirty: true,
            plu_exported_at: None,
            plu_target: true,
            pos_stock_sync: true,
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

    fn create_stocktake(conn: &DbConnection, status: &str) -> i64 {
        conn.execute(
            "INSERT INTO stocktakes (started_at, status) VALUES ('2026-10-01T09:00:00', ?1)",
            rusqlite::params![status],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn seed_stocktake_item(
        conn: &DbConnection,
        stocktake_id: i64,
        product_code: &str,
        system_stock: i64,
        actual_count: Option<i64>,
    ) -> i64 {
        conn.execute(
            "INSERT INTO stocktake_items (stocktake_id, product_code, system_stock, actual_count)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![stocktake_id, product_code, system_stock, actual_count],
        )
        .unwrap();
        let item_id = conn.last_insert_rowid();
        // 計数済みは明細を参照する計数があること（35）。数のある明細には同じ値の計数を入れる
        if let Some(value) = actual_count {
            conn.execute(
                "INSERT INTO stock_counts (product_code, count_value, count_kind, business_date,
                     stocktake_item_id, counted_at)
                 VALUES (?1, ?2, 'default', '2026-10-01', ?3, '2026-10-01T10:00:00')",
                rusqlite::params![product_code, value, item_id],
            )
            .unwrap();
        }
        item_id
    }

    fn seed_product_with_jan(
        conn: &DbConnection,
        product_code: &str,
        jan_code: Option<&str>,
        stock_quantity: i64,
    ) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: jan_code.map(str::to_string),
            name: format!("商品{}", product_code),
            department_id: 1,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity,
            stock_unit: "pcs".to_string(),
            is_discontinued: false,
            plu_dirty: true,
            plu_exported_at: None,
            plu_target: true,
            pos_stock_sync: true,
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
    fn test_find_stocktake_item_req205_passes_through_repo_result() {
        // REQ-205: 棚卸し（BIZ find_stocktake_item は IO 結果を加工せず返す）
        let (_dir, conn) = setup_test_db();
        seed_product_with_jan(&conn, "BF-001", Some("4900000000101"), 12);
        let st_id = create_stocktake(&conn, "in_progress");
        let item_id = seed_stocktake_item(&conn, st_id, "BF-001", 12, Some(11));

        let result = find_stocktake_item(
            &conn,
            st_id,
            &StocktakeItemQuery::Number {
                number: "4900000000101".to_string(),
            },
        )
        .unwrap();

        let StocktakeItemLookup::Item { item } = result else {
            panic!("固有の元JAN の明細が返るべき: {result:?}");
        };
        assert_eq!(item.id, item_id);
        assert_eq!(item.actual_count, Some(11));
    }

    #[test]
    fn test_stocktake_lookup_req205_number_query_separates_item_candidates_and_refusal() {
        // REQ-205 / 35 §20.4 / 42 CMD-10 / AC7 / AC9 の 3: 固有の店内コードと単独の JAN は明細 1 件、共有の元JAN は
        // 同じ棚卸しに明細のある仲間だけの候補、割当の合わない番号は品名（無ければ商品キー）・番号・原因（元JAN で救わない）。
        // 指定済みの商品キーは、同じ数字を元JAN に持つ別の品が居てもその商品キーの明細。読取りで計数は増えない
        use crate::biz::instore_code::{
            reserve_for_test, AllocationCause, AllocationIssue, NumberCandidate,
        };
        let (_dir, conn) = setup_test_db();
        seed_product_with_jan(&conn, "SL-SOLO", Some("4900000000011"), 5);
        for code in ["SL-BLUE", "SL-GREEN", "SL-RED"] {
            seed_product_with_jan(&conn, code, Some("4900000000028"), 5);
        }
        let blue = reserve_for_test(&conn, "SL-BLUE", 1, 1, 1);
        let red = reserve_for_test(&conn, "SL-RED", 1, 1, 2);
        seed_product_with_jan(&conn, "SL-OWN", None, 5);
        let own = reserve_for_test(&conn, "SL-OWN", 1, 2, 1);
        let gone = reserve_for_test(&conn, "SL-GONE", 1, 3, 1);
        seed_product_with_jan(&conn, "SL-RESCUE", Some(&gone), 5);
        seed_product_with_jan(&conn, "4900000000035", Some("4900000000042"), 5);
        seed_product_with_jan(&conn, "SL-KEYDUP", Some("4900000000035"), 5);
        let st_id = create_stocktake(&conn, "in_progress");
        // SL-GREEN は仲間だが、この棚卸しに明細が無い
        for code in [
            "SL-SOLO",
            "SL-BLUE",
            "SL-RED",
            "SL-OWN",
            "SL-RESCUE",
            "4900000000035",
            "SL-KEYDUP",
        ] {
            seed_stocktake_item(&conn, st_id, code, 5, None);
        }
        let counts = |conn: &DbConnection| -> i64 {
            conn.query_row("SELECT COUNT(*) FROM stock_counts", [], |row| row.get(0))
                .unwrap()
        };
        let before = counts(&conn);
        let number = |value: &str| {
            find_stocktake_item(
                &conn,
                st_id,
                &StocktakeItemQuery::Number {
                    number: value.to_string(),
                },
            )
            .unwrap()
        };
        let item_code = |lookup: StocktakeItemLookup| match lookup {
            StocktakeItemLookup::Item { item } => item.product_code,
            other => panic!("明細 1 件でない: {other:?}"),
        };
        assert_eq!(item_code(number(&own)), "SL-OWN");
        assert_eq!(item_code(number("4900000000011")), "SL-SOLO");
        assert_eq!(item_code(number("4900000000035")), "SL-KEYDUP");
        match number("4900000000028") {
            StocktakeItemLookup::Candidates { candidates } => assert_eq!(
                candidates,
                [
                    NumberCandidate {
                        product_code: "SL-BLUE".into(),
                        name: "商品SL-BLUE".into(),
                        instore_code: Some(blue),
                    },
                    NumberCandidate {
                        product_code: "SL-RED".into(),
                        name: "商品SL-RED".into(),
                        instore_code: Some(red),
                    },
                ]
            ),
            other => panic!("候補でない: {other:?}"),
        }
        match number(&gone) {
            StocktakeItemLookup::Refused { issue } => assert_eq!(
                issue,
                AllocationIssue {
                    product_code: "SL-GONE".into(),
                    product_name: None,
                    number: Some(gone.clone()),
                    counterpart: None,
                    cause: AllocationCause::ProductMissing,
                }
            ),
            other => panic!("割当の不一致でない: {other:?}"),
        }
        assert!(matches!(
            number("4900000000097"),
            StocktakeItemLookup::NotFound
        ));
        let by_key = find_stocktake_item(
            &conn,
            st_id,
            &StocktakeItemQuery::ProductCode {
                product_code: "4900000000035".to_string(),
            },
        )
        .unwrap();
        assert_eq!(item_code(by_key), "4900000000035");
        assert_eq!(counts(&conn), before);
    }

    #[test]
    fn test_find_stocktake_item_req205_converts_db_error_to_biz_error() {
        // REQ-205: 棚卸し（BIZ find_stocktake_item は DbError を BizError::DatabaseError に変換）
        let (_dir, conn) = setup_test_db();
        conn.execute("DROP TABLE products", []).unwrap();

        let result = find_stocktake_item(
            &conn,
            1,
            &StocktakeItemQuery::Number {
                number: "BROKEN".to_string(),
            },
        );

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

    // ===== get_stocktake_progress テスト =====

    #[test]
    fn test_get_progress_req205_normal() {
        // REQ-205: 棚卸し（進捗取得 — 正常）
        // BIZ-06 §20.6: 正常な進捗取得
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "PG-001", 10);
        seed_product(&conn, "PG-002", 5);
        seed_product(&conn, "PG-003", 3);
        let st_id = create_stocktake(&conn, "in_progress");
        seed_stocktake_item(&conn, st_id, "PG-001", 10, Some(10));
        seed_stocktake_item(&conn, st_id, "PG-002", 5, None);
        seed_stocktake_item(&conn, st_id, "PG-003", 3, Some(3));

        let progress = get_stocktake_progress(&conn, st_id).unwrap();
        assert_eq!(progress.stocktake_id, st_id);
        assert_eq!(progress.status, "in_progress");
        assert_eq!(progress.total_items, 3);
        assert_eq!(progress.counted_items, 2);
        assert_eq!(progress.uncounted_items, 1);
    }

    #[test]
    fn test_get_progress_req205_not_found() {
        // REQ-205: 棚卸し（進捗取得 — 存在しないID → NotFound）
        // BIZ-06 §20.6: 存在しないID → NotFound
        let (_dir, conn) = setup_test_db();
        let result = get_stocktake_progress(&conn, 9999);
        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    // ===== 計数の保存のテスト =====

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
            plu_dirty: true,
            plu_exported_at: None,
            plu_target: true,
            pos_stock_sync: true,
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
        // REQ-205: 棚卸し（棚卸し開始 — 正常開始 + item_count）
        // BIZ-06 §20.3: 正常開始 + item_count + system_stock値DB検証
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "SS-001", 10);
        seed_product(&conn, "SS-002", 5);

        let result = start_stocktake(&mut conn).unwrap();
        assert!(result.stocktake_id > 0);
        assert_eq!(result.item_count, 2);

        // DBクエリで stocktake_items を検証
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stocktake_items WHERE stocktake_id = ?1",
                rusqlite::params![result.stocktake_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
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
        // REQ-205: 棚卸し（棚卸し開始 — operation_log記録）
        // BIZ-06 §20.3: operation_log記録確認
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "SOL-001", 10);

        start_stocktake(&mut conn).unwrap();

        let (op_type, summary): (String, String) = conn
            .query_row(
                "SELECT operation_type, summary FROM operation_logs ORDER BY id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(op_type, "stocktake_start");
        assert!(
            summary.contains("1件"),
            "summaryに件数を含むべき: {}",
            summary
        );
        // detail の key は stocktake_id・item_count の 2 つちょうど（35「操作ログ」、Matrix K8）
        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs WHERE operation_type = 'stocktake_start'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        let mut keys: Vec<&String> = detail.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["item_count", "stocktake_id"]);
    }

    // テストヘルパー: start_stocktake + 明細ごとに save_stock_count（既定、日付 D、明細つき）+
    // 35 の完了の (i)(iii) を満たす正常な行が全て 0 の Z004 を 2 本（精算日 D−1 と D。Matrix T2）
    fn start_and_count_all(
        conn: &mut DbConnection,
        counts: &[(&str, i64)], // [(product_code, count_value)]
    ) -> i64 {
        let stocktake_id = start(conn);
        for (pc, count) in counts {
            let item = item_id(conn, stocktake_id, pc);
            save(conn, pc, *count, D, false, Some(item)).unwrap();
        }
        settlement(conn, 1, D1);
        settlement(conn, 2, D);
        stocktake_id
    }

    /// 開始して、開始日を完了日（D）の年に揃える。実時計の開始日のままだと、年が変わると基準日の下限
    /// （開始日の前年の 12/31）が D より後になる（D-167、packet AC6）
    fn start(conn: &mut DbConnection) -> i64 {
        start_on(conn, "2026-10-01T09:00:00")
    }

    fn start_on(conn: &mut DbConnection, started_at: &str) -> i64 {
        let stocktake_id = start_stocktake(conn).unwrap().stocktake_id;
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
        let req = CompleteStocktakeRequest {
            stocktake_id: 9999,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req);
        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    #[test]
    fn test_complete_req205_already_completed() {
        // REQ-205: 棚卸し（確定 — 完了済みへの二重確定 → StocktakeNotInProgress）
        // BIZ-06 §20.5: 完了済み → StocktakeNotInProgress
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "CAC-001", 10);
        let st_id = start_and_count_all(&mut conn, &[("CAC-001", 10)]);

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        complete_stocktake(&mut conn, &req).unwrap(); // 1回目

        let result = complete_stocktake(&mut conn, &req); // 2回目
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req).unwrap();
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req);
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req).unwrap();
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
        for (actual_count, expected) in [(50, 1), (49, 0)] {
            let (_dir, mut conn) = setup_test_db();
            seed_product_with_unit(&conn, "LEN-001", "m", 100, 100); // 1 m あたり 1 円
            let st_id = start_and_count_all(&mut conn, &[("LEN-001", actual_count)]);

            let req = CompleteStocktakeRequest {
                stocktake_id: st_id,
                today: D.to_string(),
                base_date: D.to_string(),
                initial_stock_choices: Default::default(),
                ..Default::default()
            };
            let result = complete_stocktake(&mut conn, &req).unwrap();
            assert_eq!(result.total_cost, expected, "実カウント {actual_count} cm");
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req);
        assert!(
            matches!(result, Err(BizError::ValidationFailed(ref msg)) if msg.contains("NG-002")),
            "負の原価は ValidationFailed（商品コード入り）: {:?}",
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req);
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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        complete_stocktake(&mut conn, &req).unwrap();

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

        let req = CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D.to_string(),
            base_date: D.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let result = complete_stocktake(&mut conn, &req).unwrap();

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
    // b1: 計数の保存と読取り（Matrix の C。ADR D5、35）
    // =====================================================================

    #[test]
    fn test_save_stock_count_req205_default_saves_and_recomputes() {
        // REQ-205 / SPEC-STK-CNT-D5 / 35「計数の保存」/ Matrix C1
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C1-A", 10);
        let result = save(&mut conn, "C1-A", 8, D, false, None).unwrap();
        assert!(result.id > 0);
        assert_eq!(
            result,
            StockCountSaveResult {
                id: result.id,
                count_kind: StockCountKind::Default,
                stock: 8,
                stock_range_low: None,
                stock_range_high: None,
                recount_reasons: vec![],
                later_count_exists: false,
            }
        );
        let row: (String, i64, String, String, Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT product_code, count_value, count_kind, business_date, settlement_no, seen_movement_id
                 FROM stock_counts WHERE id = ?1",
                [result.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            ("C1-A".into(), 8, "default".into(), D.into(), None, None)
        );
        assert_eq!(copy(&conn, "C1-A"), (8, false, None, None));
    }

    #[test]
    fn test_save_stock_count_req205_fresh_stores_cursor_in_same_tx() {
        // REQ-205 / SPEC-STK-CNT-D3・D9 / Matrix C2: fresh は今日だけ、カーソルは最大の精算回数（無ければ NULL。
        // 鍵の n）と MAX(id) と取り消したものを含む MAX(csv_imports.id)（無ければ NULL。Codex の closure の Gated Amendment）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C2-A", 10);
        type Cursor = (String, Option<i64>, Option<i64>, Option<i64>);
        let cursor = |conn: &DbConnection, id: i64| -> Cursor {
            conn.query_row(
                "SELECT count_kind, settlement_no, seen_movement_id, seen_import_id
                 FROM stock_counts WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
        };
        // 取込みの無い DB: settlement_no は NULL（0 にしない）
        let max_id: i64 = conn
            .query_row("SELECT MAX(id) FROM inventory_movements", [], |r| r.get(0))
            .unwrap();
        let first = save(&mut conn, "C2-A", 9, D, true, None).unwrap();
        assert_eq!(first.count_kind, StockCountKind::Fresh);
        assert_eq!(
            cursor(&conn, first.id),
            ("fresh".into(), None, Some(max_id), None)
        );
        // 取込みと movement のある DB
        settlement(&conn, 7, D1);
        let moved = receive(&conn, "C2-A", 1, D1);
        let last_import = settlement(&conn, 3, D2);
        let second = save(&mut conn, "C2-A", 9, D, true, None).unwrap();
        assert_eq!(
            cursor(&conn, second.id),
            ("fresh".into(), Some(7), Some(moved), Some(last_import))
        );
        // 今日以外の日付は拒む
        assert!(matches!(
            save(&mut conn, "C2-A", 9, D1, true, None),
            Err(BizError::ValidationFailed(_))
        ));

        // 列: 精算 100 = I1 → 99（A × −1）= I2 → fresh（c = I2）→ 100 を取消で、判定の n = 99（99 は入る）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C2-B", 10);
        let i1 = settlement(&conn, 100, D);
        let i2 = settlement(&conn, 99, D);
        let sold = z004_movement(&conn, "C2-B", -1, i2);
        let saved = save(&mut conn, "C2-B", 9, D, true, None).unwrap();
        assert_eq!(
            cursor(&conn, saved.id),
            ("fresh".into(), Some(100), Some(sold), Some(i2))
        );
        roll_back(&conn, i1);
        recompute(&mut conn, "C2-B");
        assert_eq!(copy(&conn, "C2-B"), (9, false, None, None));
        // 最大の id の取込みが取り消されていても、取込みのカーソルはその id（取り消したものを含む MAX）
        let i3 = settlement(&conn, 101, D);
        roll_back(&conn, i3);
        let again = save(&mut conn, "C2-B", 9, D, true, None).unwrap();
        assert_eq!(cursor(&conn, again.id).3, Some(i3));
    }

    #[test]
    fn test_save_stock_count_req205_rejects_future_or_invalid_dates() {
        // REQ-205 / Z2 / Matrix C3: 未来・形の違う日付・実在しない日付は何も書かずに拒む
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C3-A", 10);
        for date in [D_NEXT, "2026-4-7", "2026-02-30"] {
            assert!(
                matches!(
                    save(&mut conn, "C3-A", 5, date, false, None),
                    Err(BizError::ValidationFailed(_))
                ),
                "{date}"
            );
        }
        assert!(matches!(
            save(&mut conn, "C3-A", 5, D_NEXT, false, None),
            Err(BizError::ValidationFailed(message)) if message == "未来の日付には保存できません"
        ));
        assert_eq!(count_rows(&conn), 0);
        assert_eq!(copy(&conn, "C3-A"), (10, false, None, None));
    }

    #[test]
    fn test_save_stock_count_req205_count_value_range() {
        // REQ-205 / Z1 / Matrix C4: 0 と 999999999 は保存でき、負と 1000000000 は拒む
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C4-A", 10);
        for bad in [-1, 1_000_000_000] {
            assert!(matches!(
                save(&mut conn, "C4-A", bad, D, false, None),
                Err(BizError::ValidationFailed(_))
            ));
        }
        assert_eq!(count_rows(&conn), 0);
        assert_eq!(save(&mut conn, "C4-A", 0, D, false, None).unwrap().stock, 0);
        assert_eq!(
            save(&mut conn, "C4-A", 999_999_999, D, true, None)
                .unwrap()
                .stock,
            999_999_999
        );
        assert_eq!(count_rows(&conn), 2);
    }

    #[test]
    fn test_save_stock_count_req205_rejects_mismatched_stocktake_item() {
        // REQ-205 / 35「計数の保存」/ Matrix C5: 進行中でない・存在しない・別の商品の明細は書く前に拒む
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C5-A", 10);
        seed_product(&conn, "C5-B", 10);
        let st_id = start(&mut conn);
        let item_b = item_id(&conn, st_id, "C5-B");
        let done = create_stocktake(&conn, "completed");
        let done_item = seed_stocktake_item(&conn, done, "C5-A", 10, None);
        for item in [item_b, 999_999, done_item] {
            assert!(
                matches!(
                    save(&mut conn, "C5-A", 3, D, false, Some(item)),
                    Err(BizError::ValidationFailed(message)) if message == "この明細は別の商品です"
                ),
                "{item}"
            );
        }
        assert_eq!(count_rows(&conn), 0);
    }

    #[test]
    fn test_save_stock_count_req205_item_copy_follows_effective_count() {
        // REQ-205 / 35「計数の保存」/ Matrix C6: 明細の actual_count・counted_at は効く計数に揃う
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C6-A", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "C6-A");
        let copy = |conn: &DbConnection| -> (Option<i64>, Option<String>) {
            conn.query_row(
                "SELECT actual_count, counted_at FROM stocktake_items WHERE id = ?1",
                [item],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        let counted_at = |conn: &DbConnection, id: i64| -> String {
            conn.query_row(
                "SELECT counted_at FROM stock_counts WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        // 効く計数（今日の 8）。保存の時刻を後の入力の時刻と区別できる過去の時刻にする
        conn.execute(
            "INSERT INTO stock_counts (product_code, count_value, count_kind, business_date,
                 stocktake_item_id, counted_at)
             VALUES ('C6-A', 8, 'default', ?1, ?2, '2026-10-15T10:00:00')",
            rusqlite::params![D, item],
        )
        .unwrap();
        // 後入力の古い日付の計数は効かない（値も時刻も先の効く計数のまま）
        let back = save(&mut conn, "C6-A", 9, D1, false, Some(item)).unwrap();
        assert!(back.later_count_exists);
        assert_eq!(
            copy(&conn),
            (Some(8), Some("2026-10-15T10:00:00".to_string()))
        );
        // fresh は先の計数を置き換える
        let fresh = save(&mut conn, "C6-A", 7, D, true, Some(item)).unwrap();
        assert_eq!(copy(&conn), (Some(7), Some(counted_at(&conn, fresh.id))));
        // 今日の既定の計数は後の計数として効く
        let latest = save(&mut conn, "C6-A", 6, D, false, Some(item)).unwrap();
        assert_eq!(copy(&conn), (Some(6), Some(counted_at(&conn, latest.id))));
    }

    #[test]
    fn test_preview_stock_count_placement_req205_later_count_exists() {
        // REQ-205 / SPEC-STK-CNT-D3「計数どうし」・D5 / Matrix C7（保存は拒まない。読取りだけ）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C7-A", 10);
        seed_product(&conn, "C7-F", 10);
        save(&mut conn, "C7-A", 8, D, false, None).unwrap();
        save(&mut conn, "C7-F", 8, D, true, None).unwrap();
        let rows = count_rows(&conn);
        let later = |conn: &DbConnection, code: &str, date: &str| {
            preview_stock_count_placement(conn, code, date, D)
                .unwrap()
                .later_count_exists
        };
        assert!(later(&conn, "C7-A", D1));
        assert!(!later(&conn, "C7-A", D), "同じ日付の既定どうしは重なる");
        assert!(
            later(&conn, "C7-F", D1),
            "fresh の後の前の日の既定は fresh が後"
        );
        assert!(
            !later(&conn, "C7-F", D),
            "fresh の後の同じ日付の既定は重なる"
        );
        assert_eq!(count_rows(&conn), rows);
    }

    #[test]
    fn test_zero_uncounted_items_req205_one_tx_per_request() {
        // REQ-205 / SPEC-STK-CNT-D6 / 35「未計数を片付ける操作」/ Matrix C8
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C8-A", 5);
        seed_product(&conn, "C8-B", 3);
        let st_id = start(&mut conn);
        seed_product(&conn, "C8-C", 0); // 開始の後に登録（明細なし）
        let codes = |list: &[&str]| list.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        // 明細の無い商品が 1 つでもあれば何も書かない
        assert!(matches!(
            zero_uncounted_items(&mut conn, st_id, &codes(&["C8-A", "C8-C"]), D, D),
            Err(BizError::ValidationFailed(message)) if message == "この商品は棚卸しの対象にありません: C8-C"
        ));
        assert_eq!(count_rows(&conn), 0);
        // 未来の日付は拒む
        assert!(matches!(
            zero_uncounted_items(&mut conn, st_id, &codes(&["C8-A"]), D_NEXT, D),
            Err(BizError::ValidationFailed(_))
        ));
        let results =
            zero_uncounted_items(&mut conn, st_id, &codes(&["C8-A", "C8-B"]), D1, D).unwrap();
        assert_eq!(results.len(), 2);
        assert!(results
            .iter()
            .all(|r| r.stock == 0 && r.count_kind == StockCountKind::Default));
        let referenced: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_counts sc JOIN stocktake_items si ON si.id = sc.stocktake_item_id
                 WHERE si.stocktake_id = ?1 AND sc.count_value = 0 AND sc.business_date = ?2",
                rusqlite::params![st_id, D1],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(referenced, 2);
        // ほかの理由が無ければ完了できる（精算日 D−2 と D の取込み）
        settlement(&conn, 1, D2);
        settlement(&conn, 2, D);
        complete(&mut conn, st_id).unwrap();
    }

    /// 業務日 D の入出庫と同じ日付 D の既定の計数で要再確認にする（理由 2）
    fn make_recheck(conn: &mut DbConnection, code: &str, item: Option<i64>) {
        receive(conn, code, 2, D);
        save(conn, code, 10, D, false, item).unwrap();
    }

    #[test]
    fn test_list_recheck_products_req205_actions_reasons_and_range() {
        // REQ-205 / 35「読取り」/ 40 CountRecoveryTarget / Matrix C9
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C9-A", 0);
        let st_id = start(&mut conn);
        let item_a = item_id(&conn, st_id, "C9-A");
        seed_product(&conn, "C9-B", 0);
        seed_product(&conn, "C9-C", 4);
        seed_product_with_unit(&conn, "C9-L", "m", 0, 100);
        make_recheck(&mut conn, "C9-A", Some(item_a));
        make_recheck(&mut conn, "C9-B", None);
        make_recheck(&mut conn, "C9-L", None);
        let rows = count_rows(&conn);
        let targets = list_recheck_products(&conn).unwrap();
        let reasons = vec![RecountReason::SameDateMovement];
        assert_eq!(
            targets,
            vec![
                CountRecoveryTarget {
                    product_code: "C9-A".into(),
                    product_name: "商品C9-A".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    stock: 12,
                    stock_range_low: Some(10),
                    stock_range_high: Some(12),
                    stocktake_item_id: Some(item_a),
                    stocktake_id: Some(st_id),
                    action: CountRecoveryAction::ActiveCount,
                    block_reason: None,
                    recount_reasons: reasons.clone(),
                },
                CountRecoveryTarget {
                    product_code: "C9-B".into(),
                    product_name: "商品C9-B".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    stock: 12,
                    stock_range_low: Some(10),
                    stock_range_high: Some(12),
                    stocktake_item_id: None,
                    stocktake_id: None,
                    action: CountRecoveryAction::CountNow,
                    block_reason: None,
                    recount_reasons: reasons.clone(),
                },
                CountRecoveryTarget {
                    product_code: "C9-L".into(),
                    product_name: "商品C9-L".into(),
                    stock_unit: ProductStockUnit::M,
                    stock: 12,
                    stock_range_low: Some(10),
                    stock_range_high: Some(12),
                    stocktake_item_id: None,
                    stocktake_id: None,
                    action: CountRecoveryAction::CountNow,
                    block_reason: None,
                    recount_reasons: reasons,
                },
            ]
        );
        assert_eq!(count_rows(&conn), rows);
    }

    #[test]
    fn test_get_stocktake_items_req205_effective_count_and_difference() {
        // REQ-205 / 35「読取り」/ Matrix C10: 差異 = 効く計数 − その計数に入っている記録だけの帳簿、
        // 計数済み = 明細を参照する計数がある
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "C10-A", 10);
        seed_product(&conn, "C10-B", 4);
        let st_id = start(&mut conn);
        let item_a = item_id(&conn, st_id, "C10-A");
        // 開始の後、計数の前の日の入庫（帳簿 13。system_stock は 10 のまま）
        receive(&conn, "C10-A", 3, D1);
        recompute(&mut conn, "C10-A");
        save(&mut conn, "C10-A", 12, D, false, Some(item_a)).unwrap();
        // B は明細の写しだけに数がある（計数なし）→ 未計数
        conn.execute(
            "UPDATE stocktake_items SET actual_count = 4 WHERE product_code = 'C10-B'",
            [],
        )
        .unwrap();
        let (page, progress) = get_stocktake_items(&conn, st_id, None, None, 1, 50).unwrap();
        let a = &page.items[0];
        assert_eq!(
            (
                a.count_value,
                a.count_kind,
                a.count_business_date.as_deref(),
                a.current_stock,
                a.difference,
                a.stock_unit,
                a.recount_reasons.clone()
            ),
            (
                Some(12),
                Some(StockCountKind::Default),
                Some(D),
                12,
                Some(-1),
                ProductStockUnit::Pcs,
                vec![]
            )
        );
        let b = &page.items[1];
        assert_eq!((b.count_value, b.difference), (None, None));
        assert_eq!((progress.counted_items, progress.uncounted_items), (1, 1));
        let query = StocktakeItemQuery::ProductCode {
            product_code: "C10-A".to_string(),
        };
        let StocktakeItemLookup::Item { item: found } =
            find_stocktake_item(&conn, st_id, &query).unwrap()
        else {
            panic!("指定済みの商品キーの明細が返るべき");
        };
        assert_eq!(found.difference, Some(-1));
    }

    #[test]
    fn test_preview_stock_count_placement_req205_returns_count_context_without_stocktake() {
        // REQ-205 / 35・42 / Matrix C11: 棚卸しの明細が無くても計数の欄の文脈を返す
        let (_dir, mut conn) = setup_test_db();
        seed_product_with_unit(&conn, "C11-L", "m", 0, 100);
        seed_product(&conn, "C11-N", 7);
        make_recheck(&mut conn, "C11-L", None);
        let preview = preview_stock_count_placement(&conn, "C11-L", D, D).unwrap();
        assert_eq!(
            preview,
            CountPlacementPreview {
                later_count_exists: false,
                product_name: "商品C11-L".into(),
                stock_unit: ProductStockUnit::M,
                stock: 12,
                stock_range_low: Some(10),
                stock_range_high: Some(12),
                recount_reasons: vec![RecountReason::SameDateMovement],
                count_value: Some(10),
                count_kind: Some(StockCountKind::Default),
                count_business_date: Some(D.into()),
            }
        );
        let none = preview_stock_count_placement(&conn, "C11-N", D, D).unwrap();
        assert_eq!(
            (
                none.stock,
                none.count_value,
                none.count_kind,
                none.count_business_date
            ),
            (7, None, None, None)
        );
    }

    #[test]
    fn test_save_stock_count_req205_uses_today_argument_not_clock() {
        // REQ-205 / 35（BIZ は時計を読まない）/ Matrix W3
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "W3-A", 10);
        let request = |date: &str, fresh: bool| SaveStockCountRequest {
            product_code: "W3-A".into(),
            count_value: 5,
            fresh,
            business_date: date.into(),
            stocktake_item_id: None,
        };
        save_stock_count(&mut conn, &request("2000-01-05", true), "2000-01-05").unwrap();
        assert!(matches!(
            save_stock_count(&mut conn, &request("2000-01-06", false), "2000-01-05"),
            Err(BizError::ValidationFailed(message)) if message == "未来の日付には保存できません"
        ));
    }

    // =====================================================================
    // b1: 開始・完了（Matrix の K。ADR D6、35、§20.5a）
    // =====================================================================

    #[test]
    fn test_start_stocktake_req205_creates_items_without_auto_fill() {
        // REQ-205 / 35「開始と明細」/ Matrix K7: 廃番かつ在庫 0 も自動の 0 で埋めない
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "K7-A", false, 10, 300);
        seed_product_custom(&conn, "K7-Z", true, 0, 100);
        let result = start_stocktake(&mut conn).unwrap();
        assert_eq!(result.item_count, 2);
        let actuals: Vec<Option<i64>> = conn
            .prepare("SELECT actual_count FROM stocktake_items ORDER BY product_code")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(actuals, vec![None, None]);
        assert_eq!(count_rows(&conn), 0);
    }

    #[test]
    fn test_complete_stocktake_req205_freezes_valuation_without_movements() {
        // REQ-205 / SPEC-STK-CNT-D6 / Matrix K1: 評価数量・カーソル・completed、movement を作らず写しを変えない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K1-A", 10);
        seed_product(&conn, "K1-B", 5);
        let st_id = start_and_count_all(&mut conn, &[("K1-A", 8), ("K1-B", 5)]);
        // 取込みのカーソルは取り消したものを含む MAX(csv_imports.id)（最大の精算回数 2 と値を離す）
        let rolled = settlement(&conn, 9, D2);
        roll_back(&conn, rolled);
        // 写しをわざと記録から食い違わせる（求め直すと 8 に戻る）
        conn.execute(
            "UPDATE products SET stock_quantity = 99 WHERE product_code = 'K1-A'",
            [],
        )
        .unwrap();
        let movements_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM inventory_movements", [], |r| r.get(0))
            .unwrap();
        let max_movement: i64 = conn
            .query_row("SELECT MAX(id) FROM inventory_movements", [], |r| r.get(0))
            .unwrap();
        let max_count: i64 = conn
            .query_row("SELECT MAX(id) FROM stock_counts", [], |r| r.get(0))
            .unwrap();

        complete(&mut conn, st_id).unwrap();

        let movements_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM inventory_movements", [], |r| r.get(0))
            .unwrap();
        assert_eq!(movements_after, movements_before);
        assert_eq!(copy(&conn, "K1-A").0, 99);
        let valuations: Vec<(String, i64, i64)> = conn
            .prepare(
                "SELECT product_code, valuation_quantity, valuation_cost_price_centi
                 FROM stocktake_items WHERE stocktake_id = ?1 ORDER BY product_code",
            )
            .unwrap()
            .query_map([st_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // 評価数量は写し（99）でなく記録から求めた基準日の時点の在庫（期待を変える。D-167）
        assert_eq!(
            valuations,
            vec![("K1-A".into(), 8, 300), ("K1-B".into(), 5, 300)]
        );
        let header: (
            String,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT status, cutoff_import_id, cutoff_count_id, cutoff_movement_id, completed_at
                 FROM stocktakes WHERE id = ?1",
                [st_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            (&header.0[..], header.1, header.2, header.3),
            (
                "completed",
                Some(rolled),
                Some(max_count),
                Some(max_movement)
            )
        );
        assert!(header.4.unwrap().starts_with(D), "完了日は CMD が渡す今日");

        // 取込みの無い DB の完了は、基準日の (i)・(iii) で拒む（商品の理由が無くても。期待を変える。D-167）
        let (_dir, mut conn) = setup_test_db();
        seed_product_custom(&conn, "K1-Z", true, 0, 100);
        let st_id = start(&mut conn);
        let recovery = guard(complete(&mut conn, st_id));
        assert!(recovery.targets.is_empty());
        assert_eq!(
            recovery.settlement_pending,
            Some(SettlementPendingHint {
                missing: vec![],
                on_or_after: Some(D.into()),
                before: Some(D.into()),
            })
        );
        assert_nothing_written(&conn, st_id);
        // カーソルが NULL・NULL・0 の旧記録（基準日が NULL。この版より前の完了）の読みは今のまま
        conn.execute(
            "UPDATE stocktakes SET status = 'completed', completed_at = ?1 || 'T18:00:00',
                 total_cost = 0, cutoff_movement_id = 0 WHERE id = ?2",
            rusqlite::params![D, st_id],
        )
        .unwrap();
        let detail = record(&conn, st_id);
        assert_eq!(detail.base_date, None);
        assert_eq!(
            stocktake_repo::get_stocktake_record_detail(&conn, st_id)
                .unwrap()
                .cutoff,
            StocktakeCutoff {
                import_id: None,
                count_id: None,
                movement_id: Some(0),
            }
        );
    }

    fn pending_hint(recovery: &StocktakeRecovery) -> SettlementPendingHint {
        assert!(recovery
            .targets
            .iter()
            .any(|t| t.block_reason == Some(CompletionBlockReason::SettlementPending)));
        recovery.settlement_pending.clone().unwrap()
    }

    fn assert_nothing_written(conn: &DbConnection, st_id: i64) {
        assert_eq!(header_status(conn, st_id), "in_progress");
        let valued: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stocktake_items WHERE stocktake_id = ?1
                 AND (valuation_quantity IS NOT NULL OR valuation_cost_price_centi IS NOT NULL)",
                [st_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(valued, 0);
    }

    #[test]
    fn test_complete_stocktake_req205_settlement_pending_three_conditions_and_hint() {
        // REQ-205 / SPEC-STK-CNT-D6 / 35 の表 settlement_pending (i)〜(iii) / 40 SettlementPendingHint / Matrix K2
        let setup = |settlements: &[(i64, &str)]| {
            let (dir, mut conn) = setup_test_db();
            seed_product(&conn, "K2-A", 10);
            let st_id = start(&mut conn);
            let item = item_id(&conn, st_id, "K2-A");
            save(&mut conn, "K2-A", 10, D, false, Some(item)).unwrap();
            for (no, date) in settlements {
                settlement(&conn, *no, date);
            }
            (dir, conn, st_id)
        };
        // (i) 精算日が X 以上の精算が無い
        let (_d, mut conn, st_id) = setup(&[(1, D2)]);
        let hint = pending_hint(&guard(complete(&mut conn, st_id)));
        assert_eq!(
            hint,
            SettlementPendingHint {
                missing: vec![],
                on_or_after: Some(D.into()),
                before: None
            }
        );
        assert_nothing_written(&conn, st_id);
        // (iii) 精算日が X より前の精算が無い
        let (_d, mut conn, st_id) = setup(&[(1, D)]);
        let hint = pending_hint(&guard(complete(&mut conn, st_id)));
        assert_eq!(
            hint,
            SettlementPendingHint {
                missing: vec![],
                on_or_after: None,
                before: Some(D.into())
            }
        );
        // (ii) 取り込まれていない 2 の隣の精算 1（D−1）・3（D+1）が X を挟む
        let (_d, mut conn, st_id) = setup(&[(1, D1), (3, D_NEXT)]);
        let hint = pending_hint(&guard(complete(&mut conn, st_id)));
        assert_eq!(
            hint,
            SettlementPendingHint {
                missing: vec![SettlementGap { from: 2, to: 2 }],
                on_or_after: None,
                before: None
            }
        );
        // fresh で n があっても、欠け 2 の両隣（D−1・D）が基準日 D を挟むので拒む（期待を変える。D-167:
        // 基準日の条件 1 は商品に依らず、計数と基準日の間の区間の検査は n で切らない）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K2-F", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "K2-F");
        settlement(&conn, 1, D1);
        settlement(&conn, 3, D);
        save(&mut conn, "K2-F", 10, D, true, Some(item)).unwrap();
        let hint = pending_hint(&guard(complete(&mut conn, st_id)));
        assert_eq!(hint.missing, vec![SettlementGap { from: 2, to: 2 }]);
        assert_nothing_written(&conn, st_id);
    }

    #[test]
    fn test_complete_stocktake_req205_settlement_pending_fresh_cursor_uses_import_ids() {
        // REQ-205 / SPEC-STK-CNT-D3・D6・D7（完了の (iii) の判定の n は取込みのカーソルから求める。
        // Codex の closure の Gated Amendment）/ Matrix K2 の列
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K2N-A", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "K2N-A");
        let i1 = settlement(&conn, 100, D);
        save(&mut conn, "K2N-A", 10, D, true, Some(item)).unwrap();
        let pending = |conn: &DbConnection| -> bool {
            let ledger = read_ledger(conn, "K2N-A").unwrap();
            let (effective, _) = stock_ledger::effective_counts(&ledger.counts).unwrap();
            let mut hint = SettlementPendingHint {
                missing: vec![],
                on_or_after: None,
                before: None,
            };
            settlement_pending(&effective, D, &ledger.settlements, &mut hint)
        };
        // 99 を後追いで取り込んでも判定の n = 100 なので (iii) は出ない
        settlement(&conn, 99, D);
        assert!(!pending(&conn));
        // 100 を取り消すと判定の n は NULL（99 は保存の後の取込み）で (iii)
        roll_back(&conn, i1);
        recompute(&mut conn, "K2N-A");
        let expect_pending = |conn: &mut DbConnection| {
            let recovery = guard(complete(conn, st_id));
            assert_eq!(
                recovery
                    .targets
                    .iter()
                    .map(|t| t.block_reason)
                    .collect::<Vec<_>>(),
                vec![Some(CompletionBlockReason::SettlementPending)],
                "A は 99・100 に行が無いので要再確認にならない"
            );
            assert_eq!(
                pending_hint(&recovery),
                SettlementPendingHint {
                    missing: vec![],
                    on_or_after: None,
                    before: Some(D.into())
                }
            );
        };
        expect_pending(&mut conn);
        // 100 を取り込み直しても、取り込み直した取込みは保存の後なので (iii) が残る
        settlement(&conn, 100, D);
        recompute(&mut conn, "K2N-A");
        expect_pending(&mut conn);
        // 入れ直すと判定の n = 100 になり完了できる（基準日 D の (iii) のために前の日の精算も取り込む。D-167）
        settlement(&conn, 98, D1);
        save(&mut conn, "K2N-A", 10, D, true, Some(item)).unwrap();
        complete(&mut conn, st_id).unwrap();
    }

    #[test]
    fn test_complete_stocktake_req205_blocks_on_recheck() {
        // REQ-205 / SPEC-STK-CNT-D6 の 2 / Matrix K3
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "K3-A", 0);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "K3-A");
        make_recheck(&mut conn, "K3-A", Some(item));
        settlement(&conn, 1, D1);
        settlement(&conn, 2, D);
        let recovery = guard(complete(&mut conn, st_id));
        assert_eq!(recovery.targets.len(), 1);
        let target = &recovery.targets[0];
        assert_eq!(target.block_reason, Some(CompletionBlockReason::Recheck));
        assert_eq!(
            target.recount_reasons,
            vec![RecountReason::SameDateMovement]
        );
        assert_eq!(target.stocktake_item_id, Some(item));
        assert_eq!(recovery.settlement_pending, None);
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
        let item = item_id(&conn, st_id, "K4-A");
        make_recheck(&mut conn, "K4-A", Some(item));
        settlement(&conn, 1, D1);
        settlement(&conn, 2, D);
        let recovery = guard(complete(&mut conn, st_id));
        let got: Vec<(String, Option<CompletionBlockReason>)> = recovery
            .targets
            .iter()
            .map(|t| (t.product_code.clone(), t.block_reason))
            .collect();
        assert_eq!(
            got,
            vec![
                ("K4-A".into(), Some(CompletionBlockReason::Recheck)),
                ("K4-B".into(), Some(CompletionBlockReason::Uncounted)),
                ("K4-D".into(), Some(CompletionBlockReason::Uncounted)),
            ]
        );
        assert!(recovery.targets[1].recount_reasons.is_empty());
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
    // b1: 記録の詳細と完了の後の差（Matrix の R。ADR D6、35、65）
    // =====================================================================

    fn record(conn: &DbConnection, st_id: i64) -> StocktakeRecordDetail {
        get_stocktake_record(conn, st_id).unwrap()
    }

    #[test]
    fn test_get_stocktake_record_req206_items_at_cutoff_with_loss_cost() {
        // REQ-206 / 35「完了」・65 / SPEC-UNIT-D6 / Matrix R1
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R1-A", 10);
        seed_product_with_unit(&conn, "R1-L", "m", 200, 38_500);
        let st_id = start_and_count_all(&mut conn, &[("R1-A", 8), ("R1-L", 150)]);
        complete(&mut conn, st_id).unwrap();
        // 完了の後の計数はカーソルの外
        save(&mut conn, "R1-A", 3, D, true, None).unwrap();
        let detail = record(&conn, st_id);
        assert_eq!(detail.status, StocktakeStatus::Completed);
        assert_eq!(
            detail.items,
            vec![
                StocktakeRecordDetailItem {
                    product_code: "R1-A".into(),
                    product_name: "商品R1-A".into(),
                    department_name: detail.items[0].department_name.clone(),
                    stock_unit: ProductStockUnit::Pcs,
                    count_value: Some(8),
                    count_kind: Some(StockCountKind::Default),
                    count_business_date: Some(D.into()),
                    difference: Some(-2),
                    valuation_quantity: Some(8),
                    valuation_cost_price_centi: Some(300),
                    loss_cost_centi: Some("600".into()),
                    initial_stock_included: None,
                    next_year_quantity: Some(0),
                },
                StocktakeRecordDetailItem {
                    product_code: "R1-L".into(),
                    product_name: "商品R1-L".into(),
                    department_name: detail.items[1].department_name.clone(),
                    stock_unit: ProductStockUnit::M,
                    count_value: Some(150),
                    count_kind: Some(StockCountKind::Default),
                    count_business_date: Some(D.into()),
                    difference: Some(-50),
                    valuation_quantity: Some(150),
                    valuation_cost_price_centi: Some(38_500),
                    loss_cost_centi: Some("19250".into()),
                    initial_stock_included: None,
                    next_year_quantity: Some(0),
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
        let (item_a, item_b) = (item_id(&conn, st_id, "R2-A"), item_id(&conn, st_id, "R2-B"));
        save(&mut conn, "R2-A", 8, D1, false, Some(item_a)).unwrap();
        save(&mut conn, "R2-B", 5, D, false, Some(item_b)).unwrap();
        settlement(&conn, 1, D2);
        settlement(&conn, 2, D);
        complete(&mut conn, st_id).unwrap();
        // 完了の後に入れた完了日以前の日付の記録（A は計数の後で確定、B は計数と同じ日で決まらない）と、
        // 完了日より後の記録（範囲に入らない）
        receive(&conn, "R2-A", 2, D);
        receive(&conn, "R2-B", 1, D);
        receive(&conn, "R2-A", 4, D_NEXT);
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
        // REQ-206 / SPEC-STK-CNT-D6（完了の後の比較の範囲 = 完了の時点にあった記録 + 完了の後に入れた
        // 完了の前の記録。計数はカーソル以下だけ）/ Matrix R2 (a)〜(d)
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R2S-A", 10);
        seed_product(&conn, "R2S-B", 10);
        let st_id = start(&mut conn);
        let (item_a, item_b) = (
            item_id(&conn, st_id, "R2S-A"),
            item_id(&conn, st_id, "R2S-B"),
        );
        // 基準日 D の (iii) のために前の日の精算も取り込む（D-167）
        settlement(&conn, 99, D1);
        settlement(&conn, 100, D);
        save(&mut conn, "R2S-A", 5, D, true, Some(item_a)).unwrap();
        save(&mut conn, "R2S-B", 5, D, true, Some(item_b)).unwrap();
        // (a) 未来の日付の精算 101（A × 1）を完了の前に取り込む
        let s101 = settlement(&conn, 101, D_NEXT);
        z004_movement(&conn, "R2S-A", -1, s101);
        recompute(&mut conn, "R2S-A");
        // (b) 完了の前に業務日 T+1 の入庫（B × 2）
        receive(&conn, "R2S-B", 2, D_NEXT);
        recompute(&mut conn, "R2S-B");
        assert_eq!((copy(&conn, "R2S-A").0, copy(&conn, "R2S-B").0), (4, 7));
        complete(&mut conn, st_id).unwrap();
        // 評価数量は基準日 D の時点の在庫で、D より後の (a)(b) は入らない（4・7 → 5・5。期待を変える。D-167）
        let valued: Vec<Option<i64>> = record(&conn, st_id)
            .items
            .iter()
            .map(|item| item.valuation_quantity)
            .collect();
        assert_eq!(valued, vec![Some(5), Some(5)]);
        let empty = AfterCompletionDiff {
            confirmed: vec![],
            recheck: vec![],
            confirmed_total_yen: "0".into(),
        };
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), empty);
        // (c) 完了の後に業務日 T+1 の入庫を入れても差は出ない
        receive(&conn, "R2S-A", 2, D_NEXT);
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), empty);
        // (d) 完了の後に保存した計数（日付 T = 完了日）は範囲に入らない
        save(&mut conn, "R2S-A", 3, D, false, None).unwrap();
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), empty);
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
    fn test_get_stocktake_record_req206_after_completion_includes_backfilled_settlement() {
        // REQ-206 / SPEC-STK-CNT-D6（完了の後に埋めた欠けは、完了の時点の精算の n 以下なら範囲に入る。
        // 精算日を完了日と同じにして「精算日 < 完了日」の項では入らないようにする）/ Matrix R2 (e)
        const D3: &str = "2026-10-18";
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R2E-C", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "R2E-C");
        save(&mut conn, "R2E-C", 5, D, false, Some(item)).unwrap();
        for (no, date) in [(4, D1), (5, D), (6, D_NEXT), (8, D3)] {
            settlement(&conn, no, date);
        }
        recompute(&mut conn, "R2E-C");
        // 基準日 = 完了日 D3 では、欠け 7 の両隣（D+1・D3）が基準日を挟むので完了の前に拒む（D-167）
        let request = |base_date: &str| CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: D3.to_string(),
            base_date: base_date.to_string(),
            initial_stock_choices: Default::default(),
            ..Default::default()
        };
        let hint = pending_hint(&guard(complete_stocktake(&mut conn, &request(D3))));
        assert_eq!(hint.missing, vec![SettlementGap { from: 7, to: 7 }]);
        // 完了の後に埋めた欠けの差は、基準日が NULL の旧記録（完了の時点の在庫と比べる）で確かめる
        complete_stocktake(&mut conn, &request(D)).unwrap();
        conn.execute(
            "UPDATE stocktakes SET base_date = NULL WHERE id = ?1",
            [st_id],
        )
        .unwrap();
        // 欠けた 7（精算日 D3、C × 1）を後追いで取り込む。7 は A1 で計数に入らない
        let s7 = settlement(&conn, 7, D3);
        z004_movement(&conn, "R2E-C", -1, s7);
        assert_eq!(
            record(&conn, st_id).after_completion.unwrap(),
            AfterCompletionDiff {
                confirmed: vec![AfterCompletionDiffItem {
                    product_code: "R2E-C".into(),
                    product_name: "商品R2E-C".into(),
                    stock_unit: ProductStockUnit::Pcs,
                    valuation_quantity: 5,
                    stock_at_base_date: 4,
                    stock_at_base_date_low: None,
                    stock_at_base_date_high: None,
                    valuation_diff_yen: "-3".into(),
                    valuation_diff_low_yen: None,
                    valuation_diff_high_yen: None,
                }],
                recheck: vec![],
                confirmed_total_yen: "-3".into(),
            }
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_ignores_reused_settlement_numbers() {
        // REQ-206 / SPEC-STK-CNT-D6（完了の後の差の範囲の精算は完了の時点の精算の n で決め、取消の後に
        // 同じ番号を使う取込みを数えない。Codex の closure の Gated Amendment）/ Matrix R6
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R6-A", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "R6-A");
        save(&mut conn, "R6-A", 5, D, false, Some(item)).unwrap();
        let i1 = settlement(&conn, 1, D1);
        let i2 = settlement(&conn, 2, D);
        complete(&mut conn, st_id).unwrap();
        // 完了の前の取込みを全て取り消し、初期化の後の新しい系列の精算 1・2 を取り込む
        roll_back(&conn, i1);
        roll_back(&conn, i2);
        let i3 = settlement(&conn, 1, D_NEXT);
        z004_movement(&conn, "R6-A", -1, i3);
        let i4 = settlement(&conn, 2, "2026-10-17");
        z004_movement(&conn, "R6-A", -1, i4);
        assert_eq!(
            record(&conn, st_id).after_completion.unwrap(),
            AfterCompletionDiff {
                confirmed: vec![],
                recheck: vec![],
                confirmed_total_yen: "0".into(),
            }
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_clamps_negative() {
        // REQ-206 / SPEC-STK-CNT-D6（負の数量を評価の関数に渡さない）/ Matrix R5
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "R5-A", 0);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "R5-A");
        save(&mut conn, "R5-A", 0, D1, false, Some(item)).unwrap();
        receive(&conn, "R5-A", -2, D);
        recompute(&mut conn, "R5-A");
        settlement(&conn, 1, D2);
        settlement(&conn, 2, D);
        complete(&mut conn, st_id).unwrap();
        receive(&conn, "R5-A", 1, D);
        let detail = record(&conn, st_id);
        assert_eq!(detail.items[0].valuation_quantity, Some(0));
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

    /// 今日 `today` の画面からの計数の保存
    fn save_on(
        conn: &mut DbConnection,
        code: &str,
        value: i64,
        date: &str,
        fresh: bool,
        item: i64,
        today: &str,
    ) {
        save_stock_count(
            conn,
            &SaveStockCountRequest {
                product_code: code.to_string(),
                count_value: value,
                fresh,
                business_date: date.to_string(),
                stocktake_item_id: Some(item),
            },
            today,
        )
        .unwrap();
    }

    /// 登録日 `date` の初期在庫の movement（商品の登録と同じ形）
    fn initial_on(conn: &DbConnection, code: &str, quantity: i64, date: &str) {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 note, created_at, business_date, phase)
             VALUES (?1, 'receiving', ?2, ?2, '初期在庫投入', ?3 || 'T09:00:00', ?3, 0)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
    }

    fn complete_at(
        conn: &mut DbConnection,
        stocktake_id: i64,
        today: &str,
        base_date: &str,
        choices: &[(&str, bool)],
    ) -> Result<StocktakeResult, BizError> {
        complete_stocktake(
            conn,
            &CompleteStocktakeRequest {
                stocktake_id,
                today: today.to_string(),
                base_date: base_date.to_string(),
                initial_stock_choices: choices
                    .iter()
                    .map(|(code, included)| (code.to_string(), *included))
                    .collect(),
                ..Default::default()
            },
        )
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
        // REQ-205 / SPEC-STK-CNT-D6 評価数量・SPEC-STK-VAL-D3 / D-167（Test Plan T1）: 基準日より後の入出庫と
        // 精算日が基準日より後の精算は評価に入らず、基準日当日の記録は入る
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T1-A", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T1-A");
        save_on(
            &mut conn,
            "T1-A",
            10,
            "2026-12-28",
            false,
            item,
            "2026-12-28",
        );
        settlement(&conn, 1, "2026-12-26");
        settlement(&conn, 2, "2026-12-28");
        let s3 = settlement(&conn, 3, B);
        z004_movement(&conn, "T1-A", -1, s3);
        let s4 = settlement(&conn, 4, J2);
        z004_movement(&conn, "T1-A", -2, s4);
        receive(&conn, "T1-A", 3, B);
        receive(&conn, "T1-A", 5, J3);
        recompute(&mut conn, "T1-A");
        assert_eq!(copy(&conn, "T1-A"), (15, false, None, None));
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        // 10 + 基準日当日の入庫 3 − 基準日の精算 1（1/2 の精算と 1/3 の入庫は入らない）
        assert_eq!(valuation_of(&conn, st_id, "T1-A"), (12, None));
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(36))
        );
        assert_eq!(copy(&conn, "T1-A").0, 15, "完了は在庫を動かさない");
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_back_calculates_through_later_count() {
        // REQ-205 / SPEC-STK-CNT-D6 / D-167（Test Plan T2）: 基準日より後の計数（既定・fresh）は、計数に入っている
        // 基準日より後の記録を戻して基準日の時点の在庫にする。計数に入っている基準日当日の記録は戻さない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T2-A", 10);
        seed_product(&conn, "T2-F", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        settlement(&conn, 1, B1);
        settlement(&conn, 2, B);
        let s3 = settlement(&conn, 3, J2);
        for code in ["T2-A", "T2-F"] {
            receive(&conn, code, 2, B);
            z004_movement(&conn, code, -2, s3);
            receive(&conn, code, 4, J2);
            recompute(&mut conn, code);
        }
        let (item_a, item_f) = (item_id(&conn, st_id, "T2-A"), item_id(&conn, st_id, "T2-F"));
        save_on(&mut conn, "T2-A", 10, J3, false, item_a, J3);
        save_on(&mut conn, "T2-F", 10, J3, true, item_f, J3);
        settlement(&conn, 4, J3);
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        // 10 + 1/2 の精算 2 − 1/2 の入庫 4（12/31 の入庫 2 は基準日の在庫に入るので戻さない）
        assert_eq!(valuation_of(&conn, st_id, "T2-A").0, 8);
        assert_eq!(valuation_of(&conn, st_id, "T2-F").0, 8);
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_keeps_initial_voided_and_prearrival() {
        // REQ-205 / SPEC-STK-CNT-D3・D7 / D-167（Test Plan T3）: 初期在庫・取消済みの記録・届く前に入れた記録
        // （計数に入っていて日付が計数より後）は、基準日より後の日付でも引かない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T3-A", 5);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T3-A");
        settlement(&conn, 1, B1);
        settlement(&conn, 2, B);
        settlement(&conn, 3, J2);
        let voided = receive(&conn, "T3-A", 2, J1);
        conn.execute(
            "UPDATE inventory_movements SET is_voided = 1 WHERE id = ?1",
            [voided],
        )
        .unwrap();
        receive(&conn, "T3-A", 3, "2027-01-04");
        recompute(&mut conn, "T3-A");
        save_on(&mut conn, "T3-A", 9, J2, true, item, J2);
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
        let item = item_id(&conn, st_id, "T4-A");
        save_on(&mut conn, "T4-A", 10, B1, false, item, B1);
        for (base, message) in [
            ("2026-1-01", "日付の形式が不正です（YYYY-MM-DD）"),
            ("2026-02-30", "存在しない日付です"),
            ("2027-01-06", "基準日に未来の日付は選べません"),
            ("2025-12-30", "基準日は 2025-12-31 以降の日にしてください"),
        ] {
            assert!(
                matches!(
                    complete_at(&mut conn, st_id, J5, base, &[]),
                    Err(BizError::ValidationFailed(m)) if m == message
                ),
                "{base}"
            );
            assert_nothing_written(&conn, st_id);
        }
        // 12/31 ちょうど・今日・年 2 回目の棚卸しの 12/31 より後の日は通る
        for (base, started_at) in [
            ("2025-12-31", "2026-12-01T09:00:00"),
            (J5, "2026-12-01T09:00:00"),
            ("2026-06-30", "2026-06-01T09:00:00"),
        ] {
            assert!(validate_base_date(base, started_at, J5).is_ok(), "{base}");
        }
    }

    #[test]
    fn test_complete_stocktake_req205_base_date_settlement_pending() {
        // REQ-205 / SPEC-STK-CNT-D6 完了の条件 1 / 40 SettlementPendingHint / D-167（Test Plan T5）
        let empty_hint = SettlementPendingHint {
            missing: vec![],
            on_or_after: None,
            before: None,
        };
        // 計数（12/28）と基準日（12/31）の間の欠け 102（両隣 12/29・12/30）は、どちらの日も挟まないが拒む
        let (_d, mut conn) = setup_test_db();
        seed_product(&conn, "T5-A", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T5-A");
        save_on(
            &mut conn,
            "T5-A",
            10,
            "2026-12-28",
            false,
            item,
            "2026-12-28",
        );
        for (no, date) in [
            (100, "2026-12-27"),
            (101, "2026-12-29"),
            (103, B1),
            (104, B),
        ] {
            settlement(&conn, no, date);
        }
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[]));
        assert_eq!(
            recovery.settlement_pending,
            Some(SettlementPendingHint {
                missing: vec![SettlementGap { from: 102, to: 102 }],
                ..empty_hint.clone()
            })
        );
        assert_eq!(recovery.targets[0].product_code, "T5-A");
        assert_nothing_written(&conn, st_id);
        let s102 = settlement(&conn, 102, B1);
        z004_movement(&conn, "T5-A", -3, s102);
        recompute(&mut conn, "T5-A");
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(valuation_of(&conn, st_id, "T5-A").0, 7);

        // 商品の理由を全部満たしたまま基準日の (i) だけが落ちる: targets は空で hint だけで拒む
        let (_d, mut conn) = setup_test_db();
        seed_product(&conn, "T5-B", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T5-B");
        save_on(
            &mut conn,
            "T5-B",
            10,
            "2026-12-28",
            false,
            item,
            "2026-12-28",
        );
        settlement(&conn, 1, "2026-12-27");
        settlement(&conn, 2, "2026-12-28");
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[]));
        assert!(recovery.targets.is_empty());
        assert_eq!(
            recovery.settlement_pending,
            Some(SettlementPendingHint {
                on_or_after: Some(B.into()),
                ..empty_hint.clone()
            })
        );
        assert_nothing_written(&conn, st_id);
        // 基準日までを取り込めば通る
        settlement(&conn, 3, B);
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();

        // 基準日の (iii) だけが落ちる（計数 1/2 には前の精算がある）
        let (_d, mut conn) = setup_test_db();
        seed_product(&conn, "T5-C", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T5-C");
        settlement(&conn, 1, B);
        settlement(&conn, 2, J2);
        save_on(&mut conn, "T5-C", 10, J2, false, item, J2);
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[]));
        assert!(recovery.targets.is_empty());
        assert_eq!(
            recovery.settlement_pending,
            Some(SettlementPendingHint {
                before: Some(B.into()),
                ..empty_hint.clone()
            })
        );

        // 計数が基準日より後: k = 106 ≤ n = 107 の欠けも、区間 12/31〜1/3 と [1/1, 1/2] が重なるので拒む
        let (_d, mut conn) = setup_test_db();
        seed_product(&conn, "T5-E", 10);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        let item = item_id(&conn, st_id, "T5-E");
        for (no, date) in [(103, B1), (104, B), (105, J1), (107, J2)] {
            settlement(&conn, no, date);
        }
        save_on(&mut conn, "T5-E", 10, J3, true, item, J3);
        settlement(&conn, 108, J3);
        let recovery = guard(complete_at(&mut conn, st_id, J5, B, &[]));
        assert_eq!(
            recovery.settlement_pending,
            Some(SettlementPendingHint {
                missing: vec![SettlementGap { from: 106, to: 106 }],
                ..empty_hint
            })
        );
        assert_eq!(recovery.targets.len(), 1);
        assert_nothing_written(&conn, st_id);
        let s106 = settlement(&conn, 106, J2);
        z004_movement(&conn, "T5-E", -3, s106);
        recompute(&mut conn, "T5-E");
        complete_at(&mut conn, st_id, J5, B, &[]).unwrap();
        assert_eq!(valuation_of(&conn, st_id, "T5-E").0, 13);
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
            receive(&conn, "T12-Q", -5, J3);
            for code in ["T12-P", "T12-Q", "T12-S"] {
                recompute(&mut conn, code);
            }
            let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
            for (code, value) in [("T12-P", 8), ("T12-R", 3), ("T12-S", 2)] {
                let item = item_id(&conn, st_id, code);
                save_on(&mut conn, code, value, J2, false, item, J3);
            }
            settlement(&conn, 1, B1);
            settlement(&conn, 2, B);
            settlement(&conn, 3, J2);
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
        assert_eq!(recovery.settlement_pending, None);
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
        for (no, date) in [(1, "2026-12-29"), (2, B1), (3, B), (4, J2)] {
            settlement(&conn, no, date);
        }
        let (item_a, item_b) = (item_id(&conn, st_id, "T6-A"), item_id(&conn, st_id, "T6-B"));
        save_on(&mut conn, "T6-A", 10, J2, false, item_a, J2);
        save_on(&mut conn, "T6-B", 5, B1, false, item_b, J2);
        complete_at(&mut conn, st_id, J2, B, &[]).unwrap();
        // A: 計数と同じ日（1/2）の入庫 +4 は決まらない → 入っていれば引いて 6、入っていなければ 10。
        // B: 基準日当日の入庫 +2 は入り、1/2 の入庫 +3 は入らない
        receive(&conn, "T6-A", 4, J2);
        receive(&conn, "T6-B", 2, B);
        receive(&conn, "T6-B", 3, J2);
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

    #[test]
    fn test_get_stocktake_record_req206_null_base_date_keeps_completion_values() {
        // REQ-206 / SPEC-STK-VAL-D6 非遡及 / D-167（Test Plan T7）: 基準日が NULL の完了済みの行（この版より前の
        // 完了。評価数量は完了の時点の写し）は、今のまま完了の時点の在庫と比べる
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T7-A", 10);
        let st_id = start(&mut conn);
        let item = item_id(&conn, st_id, "T7-A");
        save(&mut conn, "T7-A", 10, D, false, Some(item)).unwrap();
        // 完了の前に登録した翌日の入庫（カーソルに入り、日付は完了日より後）
        receive(&conn, "T7-A", 4, D_NEXT);
        recompute(&mut conn, "T7-A");
        settlement(&conn, 1, D1);
        settlement(&conn, 2, D);
        complete(&mut conn, st_id).unwrap();
        // 前の版の完了の形にする（基準日 NULL、評価数量は完了の時点の写し 14）
        conn.execute_batch(&format!(
            "UPDATE stocktakes SET base_date = NULL WHERE id = {st_id};
             UPDATE stocktake_items SET valuation_quantity = 14 WHERE stocktake_id = {st_id};"
        ))
        .unwrap();
        let detail = record(&conn, st_id);
        assert_eq!(detail.base_date, None);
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
    // 翌年の仕入れ（D-178。ADR SPEC-STK-CNT-D6 の「翌年の分」、35「完了」・§20.4a）
    // =====================================================================

    /// 年末の精算（12/19・12/28・基準日・1/2）
    fn year_end_settlements(conn: &DbConnection) {
        for (no, date) in [(1, "2026-12-19"), (2, "2026-12-28"), (3, B), (4, J2)] {
            settlement(conn, no, date);
        }
    }

    /// 問屋（境は MM-DD。None は境なし）
    fn wholesaler(conn: &DbConnection, name: &str, cutoff: Option<&str>) -> i64 {
        crate::biz::product_service::create_wholesaler(conn, name, cutoff)
            .unwrap()
            .id
    }

    /// 入庫の画面からの 1 明細の入庫。戻りは (入庫の id, 明細の id)
    fn receive_from(
        conn: &mut DbConnection,
        code: &str,
        quantity: i64,
        receiving_date: &str,
        slip_date: Option<&str>,
        wholesaler_id: Option<i64>,
    ) -> (i64, i64) {
        let saved: i64 = conn
            .query_row("SELECT COUNT(*) FROM receiving_records", [], |r| r.get(0))
            .unwrap();
        let request = serde_json::from_value(serde_json::json!({
            "idempotency_key": format!("next-year-{saved}"),
            "supplier_id": null,
            "receiving_date": receiving_date,
            "slip_date": slip_date,
            "wholesaler_id": wholesaler_id,
            "note": null,
            "items": [{ "product_code": code, "quantity": quantity, "cost_price_centi": 300 }],
        }))
        .unwrap();
        let record_id = crate::biz::inventory_service::create_receiving(conn, request)
            .unwrap()
            .record_id;
        let item_id = conn
            .query_row(
                "SELECT id FROM receiving_items WHERE receiving_record_id = ?1",
                [record_id],
                |r| r.get(0),
            )
            .unwrap();
        (record_id, item_id)
    }

    fn cancel_receiving(conn: &mut DbConnection, record_id: i64) {
        crate::biz::inventory_service::cancel_inventory_record(
            conn,
            crate::biz::inventory_service::ReferenceType::ReceivingRecord,
            record_id,
            "合成の取消",
        )
        .unwrap();
    }

    fn choice_map(choices: &[(&str, bool)]) -> HashMap<String, bool> {
        choices
            .iter()
            .map(|(code, included)| (code.to_string(), *included))
            .collect()
    }

    /// 1/5 に基準日 12/31 で開いた確認の窓の読取り
    fn preview(
        conn: &DbConnection,
        st_id: i64,
        choices: &[(&str, bool)],
        in_year: &[i64],
    ) -> NextYearPreview {
        preview_next_year_purchases(conn, st_id, B, &choice_map(choices), in_year, J5).unwrap()
    }

    /// 窓が `shown` を見せ、`in_year` の明細を「年内の仕入れ」と選んだときの完了の要求
    fn next_year_request(
        st_id: i64,
        choices: &[(&str, bool)],
        shown: &NextYearPreview,
        in_year: &[i64],
    ) -> CompleteStocktakeRequest {
        CompleteStocktakeRequest {
            stocktake_id: st_id,
            today: J5.to_string(),
            base_date: B.to_string(),
            initial_stock_choices: choice_map(choices),
            next_year_choices: shown
                .candidates
                .iter()
                .map(|candidate| NextYearChoice {
                    receiving_item_id: candidate.receiving_item_id,
                    in_year: in_year.contains(&candidate.receiving_item_id),
                })
                .collect(),
            next_year_unassigned_ids: shown
                .unassigned
                .iter()
                .map(|receiving| receiving.receiving_record_id)
                .collect(),
            next_year_cutoff_exists: shown.cutoff_exists,
        }
    }

    /// 確認の窓と同じ流れ: 翌年の分を読み、その応答のとおりに確定する
    fn complete_as_previewed(
        conn: &mut DbConnection,
        st_id: i64,
        choices: &[(&str, bool)],
        in_year: &[i64],
    ) -> Result<StocktakeResult, BizError> {
        let shown = preview(conn, st_id, choices, in_year);
        complete_stocktake(conn, &next_year_request(st_id, choices, &shown, in_year))
    }

    /// 明細の (評価数量, 翌年の分)
    fn next_year_of(conn: &DbConnection, st_id: i64, code: &str) -> (Option<i64>, Option<i64>) {
        conn.query_row(
            "SELECT valuation_quantity, next_year_quantity FROM stocktake_items
             WHERE stocktake_id = ?1 AND product_code = ?2",
            rusqlite::params![st_id, code],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    fn in_year_rows(conn: &DbConnection, st_id: i64) -> Vec<i64> {
        stocktake_repo::list_stocktake_in_year_receiving_ids(conn, st_id).unwrap()
    }

    fn candidate_ids(shown: &NextYearPreview) -> Vec<i64> {
        shown
            .candidates
            .iter()
            .map(|candidate| candidate.receiving_item_id)
            .collect()
    }

    /// 商品 1 つを 12/28 に数える棚卸し（12/1 開始）
    fn start_counted(conn: &mut DbConnection, code: &str, count: i64) -> i64 {
        let st_id = start_on(conn, "2026-12-01T09:00:00");
        year_end_settlements(conn);
        let item = item_id(conn, st_id, code);
        save_on(conn, code, count, "2026-12-28", false, item, "2026-12-28");
        st_id
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_cutoff_boundary() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量（翌年の分）/ D-178（Test Plan T1）: 伝票の日付が境の当日は年内、
        // 翌日は翌年。評価数量は基準日の時点の在庫 − 翌年の分
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T1N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        receive_from(
            &mut conn,
            "T1N-A",
            2,
            "2026-12-21",
            Some("2026-12-20"),
            Some(w20),
        );
        let (_, next) = receive_from(
            &mut conn,
            "T1N-A",
            3,
            "2026-12-21",
            Some("2026-12-21"),
            Some(w20),
        );
        let st_id = start_counted(&mut conn, "T1N-A", 15);

        let shown = preview(&conn, st_id, &[], &[]);
        assert_eq!(candidate_ids(&shown), [next]);
        complete_as_previewed(&mut conn, st_id, &[], &[]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T1N-A"), (Some(12), Some(3)));
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(36))
        );
        assert_eq!(in_year_rows(&conn, st_id), Vec::<i64>::new());
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_skips_null_voided_and_after_base() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量・D7 取消 / D-170 届いた日 / D-178（Test Plan T2）: 境なしの問屋・
        // 問屋を選んでいない入庫・取り消した入庫・届いた日が基準日より後の入庫は引かない
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T2N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let no_cutoff = wholesaler(&conn, "問屋 B", None);
        let (_, next) = receive_from(&mut conn, "T2N-A", 1, "2026-12-22", None, Some(w20));
        receive_from(&mut conn, "T2N-A", 2, "2026-12-22", None, Some(no_cutoff));
        let (unassigned, _) = receive_from(&mut conn, "T2N-A", 4, "2026-12-22", None, None);
        let (voided, _) = receive_from(&mut conn, "T2N-A", 8, "2026-12-23", None, Some(w20));
        cancel_receiving(&mut conn, voided);
        // 伝票の日付は年内の境より後だが、届いたのは基準日より後（基準日の在庫に入っていない）
        receive_from(&mut conn, "T2N-A", 16, J2, Some("2026-12-25"), Some(w20));
        let st_id = start_counted(&mut conn, "T2N-A", 17);

        let shown = preview(&conn, st_id, &[], &[]);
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
        complete_as_previewed(&mut conn, st_id, &[], &[]).unwrap();
        // 17 − 境の後の 1 だけ
        assert_eq!(next_year_of(&conn, st_id, "T2N-A"), (Some(16), Some(1)));
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_slip_date_fallback_and_cutoff_year() {
        // REQ-205 / SPEC-STK-CNT-D6 評価数量 / D-178 の O1-3・O1-9（Test Plan T3）: 伝票の日付が NULL の入庫は
        // 届いた日で読む。境は基準日の年の月日として読む（前年の 12/31 を基準日に 1/5 に完了する）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T3N-A", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let (record, by_receiving_date) =
            receive_from(&mut conn, "T3N-A", 3, "2026-12-21", None, Some(w20));
        // 届いたのは境の後でも、伝票の日付が境より前なら年内
        receive_from(
            &mut conn,
            "T3N-A",
            2,
            "2026-12-22",
            Some("2026-12-19"),
            Some(w20),
        );
        let st_id = start_counted(&mut conn, "T3N-A", 15);

        assert_eq!(
            preview(&conn, st_id, &[], &[]).candidates,
            vec![NextYearCandidate {
                receiving_item_id: by_receiving_date,
                receiving_record_id: record,
                wholesaler_name: "問屋 A".into(),
                slip_date: "2026-12-21".into(),
                receiving_date: "2026-12-21".into(),
                product_code: "T3N-A".into(),
                product_name: "商品T3N-A".into(),
                quantity: 3,
                stock_unit: ProductStockUnit::Pcs,
            }]
        );
        complete_as_previewed(&mut conn, st_id, &[], &[]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T3N-A"), (Some(12), Some(3)));
    }

    #[test]
    fn test_complete_stocktake_req205_next_year_clamp_unassigned_and_choice() {
        // REQ-205 / SPEC-STK-CNT-D6 完了の確認 / 35 §20.4a / D-178 の O1-5〜O1-7（Test Plan T4）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T4N-A", 0);
        seed_product(&conn, "T4N-B", 10);
        seed_product(&conn, "T4N-C", 0);
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        year_end_settlements(&conn);
        let nothing = |cutoff_exists| NextYearPreview {
            candidates: vec![],
            clamped: vec![],
            unassigned: vec![],
            cutoff_exists,
        };

        // 境のある問屋が 1 つも無い: 範囲が定まらないので入庫は名指さず、無いことを返す
        let (unassigned, _) = receive_from(&mut conn, "T4N-B", 1, "2026-12-23", None, None);
        assert_eq!(preview(&conn, st_id, &[], &[]), nothing(false));
        // 境はあっても基準日より前の境が無い: 引く物が無いので名指さない
        let month_end = wholesaler(&conn, "問屋 月末", Some("12-31"));
        receive_from(&mut conn, "T4N-B", 1, "2026-12-24", None, Some(month_end));
        assert_eq!(preview(&conn, st_id, &[], &[]), nothing(true));

        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let (_, a1) = receive_from(&mut conn, "T4N-A", 3, "2026-12-21", None, Some(w20));
        let (_, b1) = receive_from(&mut conn, "T4N-B", 4, "2026-12-22", None, Some(w20));
        let (_, c1) = receive_from(&mut conn, "T4N-C", 4, "2026-12-21", None, Some(w20));
        // C は登録日が基準日より後の初期在庫 5 を持ち、1/2 に 8 と数える
        initial_on(&conn, "T4N-C", 5, J1);
        recompute(&mut conn, "T4N-C");
        for (code, count, date) in [
            ("T4N-A", 2, "2026-12-28"),
            ("T4N-B", 16, "2026-12-28"),
            ("T4N-C", 8, J2),
        ] {
            let item = item_id(&conn, st_id, code);
            save_on(&mut conn, code, count, date, false, item, date);
        }

        // 候補は選択に依らず全部（届いた日・明細 id の順）。在庫 2 に翌年の分 3 の A を名指す
        let clamped = |code: &str, stock_at_base_date, next_year_quantity| NextYearClampedItem {
            product_code: code.into(),
            product_name: format!("商品{code}"),
            stock_unit: ProductStockUnit::Pcs,
            stock_at_base_date,
            next_year_quantity,
        };
        let shown = preview(&conn, st_id, &[], &[]);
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
        // 0 で止まる品は初期在庫の選択（C の初期在庫を外すと 8 − 5 = 3 < 4）と年内の選択（A の 3 を年内に）で変わる
        let excluded = preview(&conn, st_id, &[("T4N-C", false)], &[]);
        assert_eq!(
            excluded.clamped,
            [clamped("T4N-A", 2, 3), clamped("T4N-C", 3, 4)]
        );
        let in_year_a = preview(&conn, st_id, &[("T4N-C", false)], &[a1]);
        assert_eq!(in_year_a.clamped, [clamped("T4N-C", 3, 4)]);
        assert_eq!(candidate_ids(&in_year_a), [a1, c1, b1]);

        // 完了を止める理由（C の初期在庫の選択が無い）は、翌年の分の食い違いより先に返す
        guard(complete_stocktake(
            &mut conn,
            &next_year_request(st_id, &[], &nothing(false), &[]),
        ));

        // 窓で見せた内容が今と違う完了は、どれも書かずに next_year_changed で拒む
        let choices = [("T4N-C", true)];
        let stale = |change: &dyn Fn(&mut CompleteStocktakeRequest)| {
            let mut req = next_year_request(st_id, &choices, &shown, &[b1]);
            change(&mut req);
            req
        };
        let stale_requests = [
            // 候補が欠ける（一覧の後に増えた）・余る（消えた）・重複する
            stale(&|req| {
                req.next_year_choices.pop();
            }),
            stale(&|req| {
                req.next_year_choices.push(NextYearChoice {
                    receiving_item_id: 99_999,
                    in_year: false,
                })
            }),
            stale(&|req| {
                let first = req.next_year_choices[0];
                req.next_year_choices.push(first)
            }),
            // 候補は同じで、問屋の決まらない入庫が違う（入庫の id で比べ、明細の id と混ぜない）
            stale(&|req| req.next_year_unassigned_ids.clear()),
            stale(&|req| req.next_year_unassigned_ids.push(99_999)),
            // 候補は同じで、境のある問屋の有無が違う
            stale(&|req| req.next_year_cutoff_exists = false),
        ];
        for req in stale_requests {
            match complete_stocktake(&mut conn, &req) {
                Err(BizError::StocktakeGuard { message, recovery }) => {
                    assert_eq!(message, NEXT_YEAR_CHANGED_MESSAGE);
                    assert_eq!(
                        *recovery,
                        StocktakeRecovery {
                            code: StocktakeRecoveryCode::NextYearChanged,
                            targets: vec![],
                            settlement_pending: None,
                        }
                    );
                }
                other => panic!("next_year_changed を期待: {other:?} / {req:?}"),
            }
            assert_nothing_written(&conn, st_id);
            assert_eq!(in_year_rows(&conn, st_id), Vec::<i64>::new());
        }
        // 一覧の後に入れた入庫（候補が増える）と、その取消（候補が消える）も同じ
        let (added, _) = receive_from(&mut conn, "T4N-B", 1, "2026-12-22", None, Some(w20));
        let before_added = next_year_request(st_id, &choices, &shown, &[b1]);
        assert!(matches!(
            complete_stocktake(&mut conn, &before_added),
            Err(BizError::StocktakeGuard { .. })
        ));
        let with_added = preview(&conn, st_id, &choices, &[b1]);
        assert_eq!(with_added.candidates.len(), 4);
        cancel_receiving(&mut conn, added);
        assert!(matches!(
            complete_stocktake(
                &mut conn,
                &next_year_request(st_id, &choices, &with_added, &[b1])
            ),
            Err(BizError::StocktakeGuard { .. })
        ));
        assert_nothing_written(&conn, st_id);

        // 読み直した内容で、B の 4 を年内の仕入れとして確定する
        complete_as_previewed(&mut conn, st_id, &choices, &[b1]).unwrap();
        // A: max(2 − 3, 0) = 0 で、翌年の分は 0 で止める前の 3
        assert_eq!(next_year_of(&conn, st_id, "T4N-A"), (Some(0), Some(3)));
        // B: 年内に選んだ 4 と、問屋を選んでいない 1 は評価に入る
        assert_eq!(next_year_of(&conn, st_id, "T4N-B"), (Some(16), Some(0)));
        assert_eq!(next_year_of(&conn, st_id, "T4N-C"), (Some(4), Some(4)));
        assert_eq!(valuation_of(&conn, st_id, "T4N-C"), (4, Some(true)));
        assert_eq!(in_year_rows(&conn, st_id), [b1]);
        assert_eq!(
            stocktake_header(&conn, st_id),
            ("completed".into(), Some(60))
        );
    }

    #[test]
    fn test_get_stocktake_record_req206_after_completion_diff_with_next_year() {
        // REQ-206 / SPEC-STK-CNT-D6 完了の後の差 / 35 §20.6a・65 / D-178（Test Plan T6）
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T6N-P1", 4);
        seed_product(&conn, "T6N-P2", 4);
        seed_product(&conn, "T6N-R", 10);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let st_id = start_on(&mut conn, "2026-12-01T09:00:00");
        for (no, date) in [(1, "2026-12-19"), (2, "2026-12-20"), (3, B), (4, J2)] {
            settlement(&conn, no, date);
        }
        // P1・P2: 12/20 に 4 と数えた後に、同じ品の翌年の候補 a・b（各 2）が届く（基準日の在庫 8）
        for code in ["T6N-P1", "T6N-P2"] {
            let item = item_id(&conn, st_id, code);
            save_on(&mut conn, code, 4, "2026-12-20", false, item, "2026-12-20");
        }
        let (a1_record, a1) = receive_from(&mut conn, "T6N-P1", 2, "2026-12-21", None, Some(w20));
        receive_from(&mut conn, "T6N-P1", 2, "2026-12-22", None, Some(w20));
        let (a2_record, _) = receive_from(&mut conn, "T6N-P2", 2, "2026-12-21", None, Some(w20));
        let (_, b2) = receive_from(&mut conn, "T6N-P2", 2, "2026-12-22", None, Some(w20));
        // R: 翌年の候補 3 を含めて 1/2 に 13 と数える
        receive_from(&mut conn, "T6N-R", 3, "2026-12-21", None, Some(w20));
        let item_r = item_id(&conn, st_id, "T6N-R");
        save_on(&mut conn, "T6N-R", 13, J2, false, item_r, J2);

        // P1 は a を、P2 は b を年内の仕入れに選んで確定する
        complete_as_previewed(&mut conn, st_id, &[], &[a1, b2]).unwrap();
        assert_eq!(next_year_of(&conn, st_id, "T6N-P1"), (Some(6), Some(2)));
        assert_eq!(next_year_of(&conn, st_id, "T6N-P2"), (Some(6), Some(2)));
        assert_eq!(next_year_of(&conn, st_id, "T6N-R"), (Some(10), Some(3)));
        // 確定の直後は差が無い（翌年の分を引いて比べ、年内に選んだ明細をまた引かない）
        let no_diff = AfterCompletionDiff {
            confirmed: vec![],
            recheck: vec![],
            confirmed_total_yen: "0".into(),
        };
        assert_eq!(record(&conn, st_id).after_completion.unwrap(), no_diff);

        // 完了の後に、P1 は年内に選んだ a を、P2 は翌年として引いた a を取り消す。
        // R には計数と同じ日（1/2）の入庫 4 を入れる（決まらない記録）
        cancel_receiving(&mut conn, a1_record);
        cancel_receiving(&mut conn, a2_record);
        receive_from(&mut conn, "T6N-R", 4, J2, None, None);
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
    }

    #[test]
    fn test_get_stocktake_record_req206_next_year_frozen_and_null_unchanged() {
        // REQ-206 / SPEC-STK-VAL-D6 非遡及 / D-178（Test Plan T7）: 完了の後の取消と境の変更で、評価数量・
        // 翌年の分・総額は変わらない。翌年の分が NULL の完了（この版より前）は翌年の分を引かずに比べる
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "T7N-P", 10);
        seed_product(&conn, "T7N-Q", 0);
        let w20 = wholesaler(&conn, "問屋 A", Some("12-20"));
        let (p_record, _) = receive_from(&mut conn, "T7N-P", 3, "2026-12-21", None, Some(w20));
        receive_from(&mut conn, "T7N-Q", 3, "2026-12-21", None, Some(w20));
        let st_id = start_counted(&mut conn, "T7N-P", 13);
        let item_q = item_id(&conn, st_id, "T7N-Q");
        save_on(
            &mut conn,
            "T7N-Q",
            2,
            "2026-12-28",
            false,
            item_q,
            "2026-12-28",
        );
        complete_as_previewed(&mut conn, st_id, &[], &[]).unwrap();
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
        let values = (Some(30), vec![(Some(10), Some(3)), (Some(0), Some(3))]);
        let (total, items, diff) = frozen(&conn);
        assert_eq!((total, items), values);
        assert!(diff.confirmed.is_empty() && diff.recheck.is_empty());

        // 完了の後に P の入庫を取り消し、問屋の境を外す
        cancel_receiving(&mut conn, p_record);
        crate::biz::product_service::update_wholesaler(&conn, w20, "問屋 A", None).unwrap();
        let (total, items, diff) = frozen(&conn);
        assert_eq!((total, items), values, "保存した値は変わらない");
        assert_eq!(next_year_of(&conn, st_id, "T7N-Q"), (Some(0), Some(3)));
        // 参考の差は今の記録と今の境で出る（境が無いので引かない: P 13 − 10、Q 2 − 0）
        let stocks: Vec<_> = diff
            .confirmed
            .iter()
            .map(|item| (item.product_code.as_str(), item.stock_at_base_date))
            .collect();
        assert_eq!(stocks, [("T7N-P", 13), ("T7N-Q", 2)]);
        assert_eq!(diff.confirmed_total_yen, "15");

        // この版より前の完了の形（翌年の分 NULL、評価数量は基準日の時点の在庫）は、境を戻しても引かない
        crate::biz::product_service::update_wholesaler(&conn, w20, "問屋 A", Some("12-20"))
            .unwrap();
        conn.execute_batch(&format!(
            "UPDATE stocktake_items SET next_year_quantity = NULL,
                 valuation_quantity = CASE product_code WHEN 'T7N-P' THEN 13 ELSE 2 END
             WHERE stocktake_id = {st_id};"
        ))
        .unwrap();
        let detail = record(&conn, st_id);
        assert!(detail
            .items
            .iter()
            .all(|item| item.next_year_quantity.is_none()));
        let diff = detail.after_completion.unwrap();
        assert!(
            diff.confirmed.is_empty() && diff.recheck.is_empty(),
            "{diff:?}"
        );
    }
}
