//! BIZ-02: 旧レジの精算（Z004）で計数の前後を決める判定と、精算の一覧が変わったときの求め直し
//!
//! ADR SPEC-STK-CNT-D3 の「精算 k」の行・要再確認の理由 1 と、D8（連動を始めてよいか）。
//! 計数どうしと入出庫の判定、範囲の計算は親の `stock_ledger` が持つ。

use super::{
    by_date, effective_counts, read_ledger, recompute_stock, DerivedStock, Ledger, Window,
};
use crate::biz::BizError;
use crate::db::inventory_repo::{self, StockCountRow};
use crate::db::sales_repo::{self, SettlementRow};
use crate::db::DbConnection;

/// 取込みのカーソル以下の取込みID を持つ active な取込みの最大の精算回数（ADR D3 の判定の n と、
/// D6 の完了の時点の精算の n）。カーソルが NULL か、その中に active な取込みが無ければ None。
/// 取込みID は使い回されないので、取消の後に同じ番号を使う取込みを数えない
pub(crate) fn settlement_no_within(
    settlements: &[SettlementRow],
    import_cursor: Option<i64>,
) -> Option<i64> {
    let cursor = import_cursor?;
    settlements
        .iter()
        .filter(|s| s.import_id <= cursor)
        .map(|s| s.settlement_no)
        .max()
}

/// fresh な計数の判定の n（ADR D3）。保存した `settlement_no`（D1 の鍵の n）は使わない
pub(crate) fn usable_cursor(count: &StockCountRow, settlements: &[SettlementRow]) -> Option<i64> {
    if !count.fresh {
        return None;
    }
    settlement_no_within(settlements, count.seen_import_id)
}

/// 計数に対する精算 k（精算日 d_k）の判定（ADR D3 の「精算 k」の行と A1）。
/// 「D に精算があるか」「最初の 1 本」は取り込み済み（active）の精算で決める
pub(crate) fn judge_settlement(
    count: &StockCountRow,
    settlement_no: i64,
    settlement_date: &str,
    settlements: &[SettlementRow],
) -> Window {
    let n = usable_cursor(count, settlements);
    if n.is_some_and(|n| settlement_no <= n) {
        return Window::Included;
    }
    let date = count.business_date.as_str();
    match by_date(settlement_date, date) {
        std::cmp::Ordering::Less => Window::Included,
        std::cmp::Ordering::Equal => Window::Undetermined,
        std::cmp::Ordering::Greater => {
            if settlements.iter().any(|s| s.settlement_date == date) {
                return Window::NotIncluded;
            }
            let first = settlements
                .iter()
                .filter(|s| {
                    n.is_none_or(|n| s.settlement_no > n) && s.settlement_date.as_str() > date
                })
                .map(|s| s.settlement_no)
                .min();
            if first == Some(settlement_no) {
                Window::Undetermined
            } else {
                Window::NotIncluded
            }
        }
    }
}

/// 決まらない精算に連動の売上の行があるか（理由 1 の行: movement の無い売上〈数量 0 で金額 ≠ 0 ほか〉も含む）
pub(super) fn undetermined_linked_sale(count: &StockCountRow, ledger: &Ledger) -> bool {
    ledger.linked_sale_imports.iter().any(|import_id| {
        ledger
            .settlements
            .iter()
            .find(|s| s.import_id == *import_id)
            .is_some_and(|settlement| {
                judge_settlement(
                    count,
                    settlement.settlement_no,
                    &settlement.settlement_date,
                    &ledger.settlements,
                ) == Window::Undetermined
            })
    })
}

/// 在庫連動を始めてよいか（ADR SPEC-STK-CNT-D8、30）: 連動なしで取り込んだ Z004 の売上が全て、効く計数に
/// 「入る」ときだけ true。「入らない」「決まらない」売上・効く計数の衝突・効く計数が無く売上があるときは false
pub(crate) fn unlinked_sales_counted(
    conn: &DbConnection,
    product_code: &str,
) -> Result<bool, BizError> {
    let imports = sales_repo::list_sale_import_ids(conn, product_code, false)?;
    if imports.is_empty() {
        return Ok(true);
    }
    let ledger = read_ledger(conn, product_code)?;
    let (effective, conflicting) = effective_counts(&ledger.counts)?;
    let Some(count) = effective.first().filter(|_| !conflicting) else {
        return Ok(false);
    };
    Ok(imports.iter().all(|import_id| {
        ledger
            .settlements
            .iter()
            .find(|s| s.import_id == *import_id)
            .is_some_and(|s| {
                judge_settlement(
                    count,
                    s.settlement_no,
                    &s.settlement_date,
                    &ledger.settlements,
                ) == Window::Included
            })
    }))
}

/// 精算の一覧が変わる TX（Z004 の確定・取消）の求め直し: 計数を持つ全ての商品と、
/// その取込みの売上か movement を持つ全ての商品（在庫連動の on / off を問わない。ADR の横断の表）。
/// 求め直した商品コードと結果を商品コードの順で返す
pub(crate) fn recompute_for_settlement_change(
    tx: &rusqlite::Transaction<'_>,
    import_id: i64,
) -> Result<Vec<(String, DerivedStock)>, BizError> {
    let mut targets = inventory_repo::list_counted_product_codes(tx)?;
    targets.extend(sales_repo::list_import_product_codes(tx, import_id)?);
    targets.sort();
    targets.dedup();
    // ponytail: 商品ごとに精算の一覧を読み直す（O(商品 × 取込み)）。数千商品で遅ければ一覧を 1 回だけ読む
    targets
        .into_iter()
        .map(|code| recompute_stock(tx, &code).map(|derived| (code, derived)))
        .collect()
}
