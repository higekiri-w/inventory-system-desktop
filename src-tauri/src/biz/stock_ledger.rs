//! BIZ-02: 在庫数の求め直し（記録が正、`products.stock_quantity` ほかは写し）
//!
//! docs/function-design/31-biz-inventory-service.md「計数の置き場と在庫の求め直しの契約」と
//! ADR SPEC-STK-CNT-D2・D3 に基づく実装。計数・入出庫・初期在庫の窓と「計数どうし」、
//! 範囲の計算、要再確認の理由を持つ。

use crate::biz::inventory_service::check_stock_range;
use crate::biz::BizError;
use crate::db::inventory_repo::{self, LedgerMovementRow, StockCountRow};
use crate::db::{DbConnection, DbError};

/// 要再確認の理由（ADR D3。wire の `RecountReason` と同じ順）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RecheckReason {
    /// 効く計数にとって決まらない入出庫の movement がある
    SameDateMovement,
    /// 効く計数の候補が重なり、値が違う
    ConflictingCounts,
}

/// 記録から求め直した在庫（写しの値・要再確認のときの最小と最大・理由）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DerivedStock {
    pub stock: i64,
    pub range: Option<(i64, i64)>,
    pub recheck_reasons: Vec<RecheckReason>,
}

/// 求め直しの入力（1 商品の計数と有効な movement）
#[derive(Debug, Clone, Default)]
pub(crate) struct Ledger {
    pub counts: Vec<StockCountRow>,
    pub movements: Vec<LedgerMovementRow>,
}

fn overflow() -> BizError {
    BizError::ValidationFailed("在庫数計算オーバーフロー".to_string())
}

fn add(a: i64, b: i64) -> Result<i64, BizError> {
    a.checked_add(b).ok_or_else(overflow)
}

/// 計数 `a` の窓が `b` の窓より完全に後か（ADR D3 の「計数どうし」）
pub(crate) fn is_after(a: &StockCountRow, b: &StockCountRow) -> bool {
    match (a.fresh, b.fresh) {
        // fresh はそれより先に保存された全ての計数より後。後に保存された fresh には負ける
        (true, true) => a.id > b.id,
        // fresh の後に保存された既定の計数（日付 D、fresh の今日 T）: D < T なら fresh が後
        (true, false) => b.id < a.id || b.business_date < a.business_date,
        (false, true) => b.id < a.id && a.business_date > b.business_date,
        // 既定どうしは日付で決め、同じ日付は重なる
        (false, false) => a.business_date > b.business_date,
    }
}

/// 記録が計数に入っているか（ADR D3 の判定表）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Window {
    Included,
    Undetermined,
    NotIncluded,
}

/// 計数に対する movement の判定
fn judge(count: &StockCountRow, movement: &LedgerMovementRow) -> Window {
    // 初期在庫は窓を持たない申告で、どの計数よりも前
    if movement.initial_stock {
        return Window::Included;
    }
    if count.fresh && movement.id <= count.seen_movement_id.unwrap_or(0) {
        return Window::Included;
    }
    match movement.business_date.cmp(&count.business_date) {
        std::cmp::Ordering::Less => Window::Included,
        std::cmp::Ordering::Equal => Window::Undetermined,
        std::cmp::Ordering::Greater => Window::NotIncluded,
    }
}

/// 基準日で切るときの入力（ADR SPEC-STK-CNT-D6。35「完了」）
#[derive(Debug, Clone, Copy)]
pub(crate) struct BaseDate<'a> {
    pub date: &'a str,
    /// 登録日が基準日より後の初期在庫の店の選択（`Some(false)` = 基準日の後に届いた。TD-934）
    pub initial_stock_included: Option<bool>,
}

/// movement が計数に入っているとき・入っていないときに土台へ足す数（`at` が None なら今の在庫: 0 と数量）。
/// 基準日で切るとき、入っている記録は日付が基準日より後で計数の日付以前なら引き、入っていない記録は日付が
/// 基準日以前なら足す。初期在庫は足しも引きもせず、外す選択の初期在庫だけを基準日より後の記録とする（ADR D6）
fn shifts(
    movement: &LedgerMovementRow,
    count_date: &str,
    at: Option<BaseDate>,
) -> Result<(i64, i64), BizError> {
    let Some(at) = at else {
        return Ok((0, movement.quantity));
    };
    let quantity = movement.quantity;
    let minus = 0_i64.checked_sub(quantity).ok_or_else(overflow)?;
    let date = movement.business_date.as_str();
    if movement.initial_stock {
        let excluded = at.initial_stock_included == Some(false) && date > at.date;
        return Ok(if excluded { (minus, 0) } else { (0, quantity) });
    }
    let included = if date > at.date && date <= count_date {
        minus
    } else {
        0
    };
    let not_included = if date <= at.date { quantity } else { 0 };
    Ok((included, not_included))
}

/// 1 つの計数を土台にした値（写し・最小・最大）と、同じ日の入出庫の有無
struct FromCount {
    stock: i64,
    low: i64,
    high: i64,
    undetermined_movement: bool,
}

fn from_count(
    count: &StockCountRow,
    ledger: &Ledger,
    at: Option<BaseDate>,
) -> Result<FromCount, BizError> {
    let mut base = count.count_value;
    // 決まらない記録を入っていないとした分（写し）と、両方のうち小さい方・大きい方の和
    let (mut stock, mut low, mut high) = (0_i64, 0_i64, 0_i64);
    let mut undetermined_movement = false;
    for movement in &ledger.movements {
        let (included, not_included) = shifts(movement, &count.business_date, at)?;
        match judge(count, movement) {
            Window::Included => base = add(base, included)?,
            Window::NotIncluded => base = add(base, not_included)?,
            Window::Undetermined => {
                undetermined_movement = true;
                stock = add(stock, not_included)?;
                low = add(low, included.min(not_included))?;
                high = add(high, included.max(not_included))?;
            }
        }
    }
    Ok(FromCount {
        stock: add(base, stock)?,
        low: add(base, low)?,
        high: add(base, high)?,
        undetermined_movement,
    })
}

/// 効く計数（ほかのどの計数よりも前でない計数）。値の小さい順、同じ値なら fresh を先にする。
/// 衝突が無ければ代表の 1 つだけ。計数があるのに決まらない（前後の循環）は誤り
pub(crate) fn effective_counts(
    counts: &[StockCountRow],
) -> Result<(Vec<&StockCountRow>, bool), BizError> {
    let mut effective: Vec<&StockCountRow> = counts
        .iter()
        .filter(|count| !counts.iter().any(|other| is_after(other, count)))
        .collect();
    // 計数があるのに効く計数が無いのは前後が循環するとき（既定の日付 ≤ 保存の日 ≤ fresh の今日なので
    // 保存の経路からは起きない）。和へ黙って倒さずに止める
    if effective.is_empty() && !counts.is_empty() {
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "計数の前後を決められません".to_string(),
        )));
    }
    effective.sort_by_key(|count| (count.count_value, !count.fresh, count.id));
    let conflicting = effective
        .iter()
        .any(|count| count.count_value != effective[0].count_value);
    if !conflicting {
        effective.truncate(1);
    }
    Ok((effective, conflicting))
}

/// 入力から在庫を求める（読取りだけ。完了の時点の在庫は入力を絞って呼ぶ。35）
pub(crate) fn derive_ledger(ledger: &Ledger) -> Result<DerivedStock, BizError> {
    derive(ledger, None)
}

/// 入力から基準日の終わりの時点の在庫を求める（読取りだけ。完了の評価数量と完了の後の差が呼ぶ。ADR D6、35）
pub(crate) fn derive_at_base_date(ledger: &Ledger, at: BaseDate) -> Result<DerivedStock, BizError> {
    derive(ledger, Some(at))
}

fn derive(ledger: &Ledger, at: Option<BaseDate>) -> Result<DerivedStock, BizError> {
    let (effective, conflicting) = effective_counts(&ledger.counts)?;
    if effective.is_empty() {
        // 効く計数が無ければ、全ての有効な movement の和（基準日で切るなら基準日以前の記録と初期在庫）
        let mut stock = 0_i64;
        for movement in &ledger.movements {
            stock = add(stock, shifts(movement, "", at)?.1)?;
        }
        return Ok(DerivedStock {
            stock,
            range: None,
            recheck_reasons: Vec::new(),
        });
    }
    let mut result: Option<(i64, i64, i64)> = None;
    let mut reasons = Vec::new();
    for count in &effective {
        let part = from_count(count, ledger, at)?;
        if part.undetermined_movement {
            reasons.push(RecheckReason::SameDateMovement);
        }
        result = Some(match result {
            None => (part.stock, part.low, part.high),
            Some((first, lo, hi)) => (first, lo.min(part.low), hi.max(part.high)),
        });
    }
    if conflicting {
        reasons.push(RecheckReason::ConflictingCounts);
    }
    reasons.sort();
    reasons.dedup();
    let (stock, low, high) = result.ok_or_else(overflow)?;
    Ok(DerivedStock {
        stock,
        range: (!reasons.is_empty()).then_some((low, high)),
        recheck_reasons: reasons,
    })
}

/// 効く計数の代表（衝突のときは写しの土台の計数）と差異（代表の値 − その計数に入っている記録だけから
/// 求めた帳簿。35「読取り」）。計数が無ければ None
pub(crate) fn representative_count(
    ledger: &Ledger,
) -> Result<Option<(StockCountRow, i64)>, BizError> {
    let (effective, _) = effective_counts(&ledger.counts)?;
    let Some(rep) = effective.first().map(|count| (*count).clone()) else {
        return Ok(None);
    };
    let book = derive_ledger(&Ledger {
        counts: ledger
            .counts
            .iter()
            .filter(|count| is_after(&rep, count))
            .cloned()
            .collect(),
        movements: ledger
            .movements
            .iter()
            .filter(|movement| judge(&rep, movement) == Window::Included)
            .cloned()
            .collect(),
    })?
    .stock;
    let difference = rep.count_value.checked_sub(book).ok_or_else(overflow)?;
    Ok(Some((rep, difference)))
}

/// 1 商品の求め直しの入力を読む（21）
pub(crate) fn read_ledger(conn: &DbConnection, product_code: &str) -> Result<Ledger, BizError> {
    Ok(Ledger {
        counts: inventory_repo::list_stock_counts_for_product(conn, product_code)?,
        movements: inventory_repo::list_ledger_movements_for_product(conn, product_code)?,
    })
}

/// 記録から在庫を求める（読取りだけ。整合性の検査が使う。31）
pub(crate) fn derive_stock(
    conn: &DbConnection,
    product_code: &str,
) -> Result<DerivedStock, BizError> {
    derive_ledger(&read_ledger(conn, product_code)?)
}

/// `derive_stock` と同じ規則で求め、写しの 4 項目を同じ TX で書く。
/// 上限の検査は書く直前のここだけ（求めた値と範囲の両端。Y2・Y3）。外れたら呼出し元の TX 全体が戻る
pub(crate) fn recompute_stock(
    tx: &rusqlite::Transaction<'_>,
    product_code: &str,
) -> Result<DerivedStock, BizError> {
    let derived = derive_stock(tx, product_code)?;
    check_stock_range(derived.stock)?;
    if let Some((low, high)) = derived.range {
        check_stock_range(low)?;
        check_stock_range(high)?;
    }
    if !inventory_repo::update_stock_quantity(tx, product_code, derived.stock, derived.range)? {
        return Err(BizError::NotFound(format!(
            "商品が見つかりません: {product_code}"
        )));
    }
    Ok(derived)
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::db::DbConnection;

    /// 計数を直に入れる（(a) には保存の経路が無い。test だけ）。fresh なら `seen` を持つ
    pub(crate) fn insert_count(
        conn: &DbConnection,
        product_code: &str,
        value: i64,
        date: &str,
        fresh_seen: Option<i64>,
    ) -> i64 {
        conn.execute(
            "INSERT INTO stock_counts (product_code, count_value, count_kind, business_date,
                 seen_movement_id, counted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '2026-04-01T10:00:00')",
            rusqlite::params![
                product_code,
                value,
                if fresh_seen.is_some() {
                    "fresh"
                } else {
                    "default"
                },
                date,
                fresh_seen
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::insert_count;
    use super::*;
    use crate::db::test_support::{seed_product, setup_test_db};

    const D: &str = "2026-05-10";

    /// 業務日 `date` の入出庫の movement（初期在庫なら reference_type NULL）を入れ、id を返す
    fn movement(conn: &DbConnection, code: &str, quantity: i64, date: &str) -> i64 {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 reference_type, reference_id, created_at, business_date)
             VALUES (?1, 'receiving', ?2, 0, 'receiving_record', 1, '2026-05-20T10:00:00', ?3)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn initial(conn: &DbConnection, code: &str, quantity: i64, date: &str) {
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 created_at, business_date)
             VALUES (?1, 'receiving', ?2, ?2, '2026-05-20T10:00:00', ?3)",
            rusqlite::params![code, quantity, date],
        )
        .unwrap();
    }

    fn derived(stock: i64, range: Option<(i64, i64)>, reasons: &[RecheckReason]) -> DerivedStock {
        DerivedStock {
            stock,
            range,
            recheck_reasons: reasons.to_vec(),
        }
    }

    fn copy_of(conn: &DbConnection, code: &str) -> (i64, bool, Option<i64>, Option<i64>) {
        conn.query_row(
            "SELECT stock_quantity, stock_recheck, stock_range_low, stock_range_high
             FROM products WHERE product_code = ?1",
            [code],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
    }

    #[test]
    fn test_stock_ledger_req201_no_counts_equals_sum_of_valid_movements() {
        // REQ-201 / SPEC-STK-CNT-D2（効く計数が無ければ全ての有効な movement の和）/ Matrix L1・T6
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L1");
        seed_product(&conn, "L1-EMPTY");
        initial(&conn, "L1", 6, "2026-05-01");
        movement(&conn, "L1", -2, "2026-05-02");
        movement(&conn, "L1", 9, "2026-05-03");
        let voided = movement(&conn, "L1", 40, "2026-05-04");
        conn.execute(
            "UPDATE inventory_movements SET is_voided = 1 WHERE id = ?1",
            [voided],
        )
        .unwrap();
        assert_eq!(derive_stock(&conn, "L1").unwrap(), derived(13, None, &[]));
        // movement なし → 0
        assert_eq!(
            derive_stock(&conn, "L1-EMPTY").unwrap(),
            derived(0, None, &[])
        );
    }

    #[test]
    fn test_stock_ledger_req205_default_count_vs_movement_dates() {
        // REQ-205 / SPEC-STK-CNT-D3（既定の計数 × 入出庫: E < D 入る、E = D 決まらない、E > D 入らない）/ Matrix L2
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L2");
        movement(&conn, "L2", 3, "2026-05-09");
        movement(&conn, "L2", -2, "2026-05-11");
        insert_count(&conn, "L2", 10, D, None);
        movement(&conn, "L2", 4, D);
        assert_eq!(
            derive_stock(&conn, "L2").unwrap(),
            derived(12, Some((8, 12)), &[RecheckReason::SameDateMovement])
        );
    }

    #[test]
    fn test_stock_ledger_req205_fresh_count_cursor_boundary() {
        // REQ-205 / SPEC-STK-CNT-D3（fresh の計数 × 入出庫: i ≤ m 入る、i > m は日付で）/ Matrix L3
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L3");
        // id m（カーソル）の movement は日付が T でも入る
        let m = movement(&conn, "L3", 5, D);
        insert_count(&conn, "L3", 20, D, Some(m));
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(20, None, &[]));
        // id m+1 で業務日 T−1 は入る
        movement(&conn, "L3", 7, "2026-05-09");
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(20, None, &[]));
        // 業務日 T+1 は入らない（足す）
        movement(&conn, "L3", -3, "2026-05-11");
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(17, None, &[]));
        // id m+1 以降で業務日 T は決まらない（写しで足し、範囲を持つ）
        movement(&conn, "L3", 2, D);
        assert_eq!(
            derive_stock(&conn, "L3").unwrap(),
            derived(19, Some((17, 19)), &[RecheckReason::SameDateMovement])
        );

        // カーソル 0（movement の無い時点の fresh）: どの movement も日付で決まる
        seed_product(&conn, "L3-0");
        insert_count(&conn, "L3-0", 4, D, Some(0));
        movement(&conn, "L3-0", 1, "2026-05-09");
        assert_eq!(derive_stock(&conn, "L3-0").unwrap(), derived(4, None, &[]));
        movement(&conn, "L3-0", 6, D);
        assert_eq!(
            derive_stock(&conn, "L3-0").unwrap(),
            derived(10, Some((4, 10)), &[RecheckReason::SameDateMovement])
        );
    }

    #[test]
    fn test_stock_ledger_req205_initial_stock_always_included() {
        // REQ-205 / SPEC-STK-CNT-D3（初期在庫はどの計数にも入る）/ Matrix L4
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L4");
        insert_count(&conn, "L4", 3, D, None);
        insert_count(&conn, "L4", 3, "2026-05-09", Some(0));
        // 計数の日付より後に登録した初期在庫
        initial(&conn, "L4", 8, "2026-05-15");
        assert_eq!(derive_stock(&conn, "L4").unwrap(), derived(3, None, &[]));
        seed_product(&conn, "L4-F");
        insert_count(&conn, "L4-F", 2, D, Some(0));
        initial(&conn, "L4-F", 8, D);
        assert_eq!(derive_stock(&conn, "L4-F").unwrap(), derived(2, None, &[]));
    }

    #[test]
    fn test_stock_ledger_req205_later_default_count_wins() {
        // REQ-205 / SPEC-STK-CNT-D3（既定どうしは日付で決める）/ Matrix L5
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L5");
        // 後の日付の計数を先に保存しても、日付の後の計数が効く
        insert_count(&conn, "L5", 9, "2026-05-12", None);
        insert_count(&conn, "L5", 30, "2026-05-08", None);
        assert_eq!(derive_stock(&conn, "L5").unwrap(), derived(9, None, &[]));
    }

    #[test]
    fn test_stock_ledger_req205_fresh_replaces_earlier_counts() {
        // REQ-205 / SPEC-STK-CNT-D3（fresh はそれより先に保存された全ての計数より後）/ Matrix L6
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L6");
        insert_count(&conn, "L6", 12, D, None);
        insert_count(&conn, "L6", 12, "2026-05-11", None);
        insert_count(&conn, "L6", 5, D, Some(0));
        assert_eq!(derive_stock(&conn, "L6").unwrap(), derived(5, None, &[]));
        // fresh どうしは保存の順
        insert_count(&conn, "L6", 6, D, Some(0));
        assert_eq!(derive_stock(&conn, "L6").unwrap(), derived(6, None, &[]));
    }

    #[test]
    fn test_stock_ledger_req205_default_after_fresh_three_cases() {
        // REQ-205 / SPEC-STK-CNT-D3（fresh の後に保存した既定の計数: D < T / D = T / D > T）/ Matrix L7
        let (_dir, conn) = setup_test_db();
        // D < T: fresh が後で、既定は効かない
        seed_product(&conn, "L7-LT");
        insert_count(&conn, "L7-LT", 5, D, Some(0));
        insert_count(&conn, "L7-LT", 9, "2026-05-09", None);
        assert_eq!(derive_stock(&conn, "L7-LT").unwrap(), derived(5, None, &[]));
        // D > T: 既定が後
        seed_product(&conn, "L7-GT");
        insert_count(&conn, "L7-GT", 5, D, Some(0));
        insert_count(&conn, "L7-GT", 9, "2026-05-11", None);
        assert_eq!(derive_stock(&conn, "L7-GT").unwrap(), derived(9, None, &[]));
        // D = T: 重なる。値が違えば衝突
        seed_product(&conn, "L7-EQ");
        insert_count(&conn, "L7-EQ", 5, D, Some(0));
        insert_count(&conn, "L7-EQ", 9, D, None);
        assert_eq!(
            derive_stock(&conn, "L7-EQ").unwrap(),
            derived(5, Some((5, 9)), &[RecheckReason::ConflictingCounts])
        );
        // D = T で同値: fresh を代表にし、その窓とカーソルで判定する（カーソル以前の同じ日付の記録は入る）
        seed_product(&conn, "L7-SAME");
        let m = movement(&conn, "L7-SAME", 4, D);
        insert_count(&conn, "L7-SAME", 7, D, Some(m));
        insert_count(&conn, "L7-SAME", 7, D, None);
        assert_eq!(
            derive_stock(&conn, "L7-SAME").unwrap(),
            derived(7, None, &[])
        );
    }

    #[test]
    fn test_stock_ledger_req205_cyclic_counts_are_error_not_sum() {
        // REQ-205 / SPEC-STK-CNT-D3（計数どうしの前後が循環する DB の直の編集は、和へ倒さず誤りで止める）
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "LC");
        movement(&conn, "LC", 4, "2026-05-01");
        insert_count(&conn, "LC", 1, "2026-05-12", None); // C0: fresh より先に保存（F が後）
        insert_count(&conn, "LC", 2, D, Some(0)); // F（今日 D）
        insert_count(&conn, "LC", 3, "2026-05-11", None); // C1: F の後で D より後（F より後）、C0 より前
        assert!(matches!(
            derive_stock(&conn, "LC"),
            Err(BizError::DatabaseError(DbError::QueryFailed(message))) if message == "計数の前後を決められません"
        ));
    }

    #[test]
    fn test_stock_ledger_req205_conflicting_counts_range_and_min_base() {
        // REQ-205 / SPEC-STK-CNT-D2・D3 の理由 3（衝突は各土台の範囲を合わせ、最小の値を写しの土台）/ Matrix L8
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L8");
        insert_count(&conn, "L8", 11, D, None);
        insert_count(&conn, "L8", 8, D, None);
        movement(&conn, "L8", -1, "2026-05-12");
        assert_eq!(
            derive_stock(&conn, "L8").unwrap(),
            derived(7, Some((7, 10)), &[RecheckReason::ConflictingCounts])
        );
    }

    #[test]
    fn test_stock_ledger_req205_equal_overlapping_counts_not_conflict() {
        // REQ-205 / SPEC-STK-CNT-D3（重なる同値は 1 つとみなす）/ Matrix L9
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L9");
        insert_count(&conn, "L9", 9, D, None);
        insert_count(&conn, "L9", 9, D, None);
        assert_eq!(derive_stock(&conn, "L9").unwrap(), derived(9, None, &[]));
    }

    #[test]
    fn test_stock_ledger_req205_range_with_positive_and_negative_undetermined() {
        // REQ-205 / SPEC-STK-CNT-D2（範囲は決まらない記録を適用する・しないの最小と最大）/ Matrix L10
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L10");
        insert_count(&conn, "L10", 10, D, None);
        movement(&conn, "L10", 3, D);
        movement(&conn, "L10", -2, D);
        assert_eq!(
            derive_stock(&conn, "L10").unwrap(),
            derived(11, Some((8, 13)), &[RecheckReason::SameDateMovement])
        );
    }

    #[test]
    fn test_stock_ledger_req205_reasons_dedup_and_order() {
        // REQ-205 / SPEC-STK-CNT-D3（理由は重複なし、same_date_movement → conflicting_counts の順）/ Matrix L11
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L11");
        insert_count(&conn, "L11", 6, D, None);
        insert_count(&conn, "L11", 4, D, None);
        movement(&conn, "L11", 1, D);
        movement(&conn, "L11", 2, D);
        assert_eq!(
            derive_stock(&conn, "L11").unwrap(),
            derived(
                7,
                Some((4, 9)),
                &[
                    RecheckReason::SameDateMovement,
                    RecheckReason::ConflictingCounts
                ]
            )
        );
    }

    #[test]
    fn test_stock_ledger_req903_recompute_rejects_out_of_range_value_and_range_end() {
        // REQ-903 / Y2・Y3（上限は写しを書く直前、値と範囲の両端）/ Matrix L13
        let (_dir, mut conn) = setup_test_db();
        let expect_rejected = |conn: &mut DbConnection, code: &str| {
            let tx = conn.transaction().unwrap();
            match recompute_stock(&tx, code) {
                Err(BizError::ValidationFailed(message)) => {
                    assert_eq!(message, "在庫数が大きすぎます", "{code}")
                }
                other => panic!("{code}: ValidationFailed を期待: {other:?}"),
            }
            drop(tx);
            assert_eq!(copy_of(conn, code), (0, false, None, None), "{code}");
        };
        seed_product(&conn, "L13-V");
        initial(&conn, "L13-V", 999_999_999, "2026-05-01");
        movement(&conn, "L13-V", 1, "2026-05-02");
        expect_rejected(&mut conn, "L13-V");
        // 範囲の上の端だけが外れる（写しは上限の中）
        seed_product(&conn, "L13-R");
        insert_count(&conn, "L13-R", 0, D, None);
        movement(&conn, "L13-R", 1_000_000_000, D);
        movement(&conn, "L13-R", -1, D);
        assert_eq!(
            derive_stock(&conn, "L13-R").unwrap(),
            derived(
                999_999_999,
                Some((-1, 1_000_000_000)),
                &[RecheckReason::SameDateMovement]
            )
        );
        expect_rejected(&mut conn, "L13-R");
        // 範囲の下の端だけが外れる
        seed_product(&conn, "L13-LOW");
        insert_count(&conn, "L13-LOW", 0, D, None);
        movement(&conn, "L13-LOW", -1_000_000_000, D);
        movement(&conn, "L13-LOW", 1, D);
        assert_eq!(
            derive_stock(&conn, "L13-LOW").unwrap(),
            derived(
                -999_999_999,
                Some((-1_000_000_000, 1)),
                &[RecheckReason::SameDateMovement]
            )
        );
        expect_rejected(&mut conn, "L13-LOW");
        // 端の 999999999・−999999999 は通る
        seed_product(&conn, "L13-OK");
        insert_count(&conn, "L13-OK", 0, D, None);
        movement(&conn, "L13-OK", -999_999_999, D);
        movement(&conn, "L13-OK", 999_999_999, D);
        let tx = conn.transaction().unwrap();
        recompute_stock(&tx, "L13-OK").unwrap();
        tx.commit().unwrap();
        assert_eq!(
            copy_of(&conn, "L13-OK"),
            (0, true, Some(-999_999_999), Some(999_999_999))
        );
        // i64 の和の溢れも書かずに止まる
        seed_product(&conn, "L13-OVF");
        initial(&conn, "L13-OVF", i64::MAX, "2026-05-01");
        initial(&conn, "L13-OVF", 1, "2026-05-01");
        assert!(matches!(
            derive_stock(&conn, "L13-OVF"),
            Err(BizError::ValidationFailed(message)) if message == "在庫数計算オーバーフロー"
        ));
    }

    #[test]
    fn test_stock_ledger_req205_recompute_writes_quantity_flag_and_range() {
        // REQ-205 / SPEC-STK-CNT-D2（recompute_stock が写しの 4 項目を書く）/ Matrix L14
        let (_dir, mut conn) = setup_test_db();
        seed_product(&conn, "L14");
        insert_count(&conn, "L14", 8, D, None);
        insert_count(&conn, "L14", 11, D, None);
        let tx = conn.transaction().unwrap();
        let result = recompute_stock(&tx, "L14").unwrap();
        tx.commit().unwrap();
        assert_eq!(
            result,
            derived(8, Some((8, 11)), &[RecheckReason::ConflictingCounts])
        );
        assert_eq!(copy_of(&conn, "L14"), (8, true, Some(8), Some(11)));
        // 「入れ直す」で解けたら 0・NULL に戻る
        insert_count(&conn, "L14", 10, D, Some(0));
        let tx = conn.transaction().unwrap();
        recompute_stock(&tx, "L14").unwrap();
        tx.commit().unwrap();
        assert_eq!(copy_of(&conn, "L14"), (10, false, None, None));
        // 対象の無い商品は NotFound
        let tx = conn.transaction().unwrap();
        assert!(matches!(
            recompute_stock(&tx, "L14-NONE"),
            Err(BizError::NotFound(_))
        ));
    }

    // ---- 参照の無い入出庫 ----

    #[test]
    fn test_stock_ledger_req205_disposal_without_reference_is_windowed() {
        // REQ-205 / SPEC-STK-CNT-D9（初期在庫の印は reference_type NULL かつ receiving。
        // 参照の無いほかの種類は業務日で窓を持つ）/ b1 Matrix L8
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "SL8");
        insert_count(&conn, "SL8", 10, D, None);
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 created_at, business_date)
             VALUES ('SL8', 'disposal', -1, 0, '2026-05-11T10:00:00', '2026-05-11')",
            [],
        )
        .unwrap();
        initial(&conn, "SL8", 4, "2026-05-11");
        assert_eq!(derive_stock(&conn, "SL8").unwrap(), derived(9, None, &[]));
    }

    // ---- 性質の総当たり（小さな入力の全部の組合せ。DB を使わず derive_ledger を直に呼ぶ） ----

    const DATES: [&str; 3] = ["2026-05-09", "2026-05-10", "2026-05-11"];
    /// どの入力の日付よりも後の日付（性質 e の movement q）
    const LATER: &str = "2026-05-12";

    fn mv(id: i64, quantity: i64, date: &str) -> LedgerMovementRow {
        LedgerMovementRow {
            id,
            quantity,
            business_date: date.to_string(),
            initial_stock: false,
        }
    }

    fn count_row(id: i64, value: i64, fresh: bool, date: &str, seen: i64) -> StockCountRow {
        StockCountRow {
            id,
            count_value: value,
            fresh,
            business_date: date.to_string(),
            seen_movement_id: fresh.then_some(seen),
            counted_at: format!("{date}T10:00:00"),
        }
    }

    /// 日付 3 値、計数 0〜2 件（fresh / 既定、値 4・7）、入出庫の movement 0〜2 件（−2・+3）の全部の組合せのうち、
    /// 保存の経路で起きうるもの（fresh な計数より先に保存した記録の日付 ≤ その今日 T、fresh どうしは T とカーソルが
    /// 保存の順に増える）を `check` に渡し、回した件数を返す
    fn for_each_small_ledger(mut check: impl FnMut(&Ledger)) -> usize {
        let mut movement_sets: Vec<Vec<(usize, i64)>> = vec![vec![]];
        for d1 in 0..3 {
            for q1 in [-2, 3] {
                movement_sets.push(vec![(d1, q1)]);
                for d2 in 0..3 {
                    for q2 in [-2, 3] {
                        movement_sets.push(vec![(d1, q1), (d2, q2)]);
                    }
                }
            }
        }
        let mut cases = 0;
        for movement_set in &movement_sets {
            // 計数 1 件の全部の候補: (fresh, 日付, 値, movement のカーソル)
            let mut one = Vec::new();
            for date in 0..3 {
                for value in [4, 7] {
                    one.push((false, date, value, 0));
                    for m in 0..=movement_set.len() {
                        if movement_set[..m].iter().all(|r| r.0 <= date) {
                            one.push((true, date, value, m));
                        }
                    }
                }
            }
            let mut count_sets = vec![vec![]];
            for a in &one {
                count_sets.push(vec![*a]);
                for b in &one {
                    // b は a の後に保存: b が fresh なら a は b の今日以前、a も fresh ならカーソルが増える
                    if !b.0 || (a.1 <= b.1 && (!a.0 || a.3 <= b.3)) {
                        count_sets.push(vec![*a, *b]);
                    }
                }
            }
            for count_set in &count_sets {
                let mut ledger = Ledger::default();
                for (i, (date, quantity)) in movement_set.iter().enumerate() {
                    ledger
                        .movements
                        .push(mv(i as i64 + 1, *quantity, DATES[*date]));
                }
                for (i, (fresh, date, value, m)) in count_set.iter().enumerate() {
                    ledger.counts.push(count_row(
                        i as i64 + 1,
                        *value,
                        *fresh,
                        DATES[*date],
                        *m as i64,
                    ));
                }
                check(&ledger);
                cases += 1;
            }
        }
        cases
    }

    fn movement_sum(ledger: &Ledger) -> i64 {
        ledger.movements.iter().map(|m| m.quantity).sum()
    }

    #[test]
    fn test_stock_ledger_req201_prop_no_counts_is_movement_sum() {
        // REQ-201 / SPEC-STK-CNT-D2（効く計数が無ければ全ての有効な movement の和で、範囲は無い）/ 性質 a
        let mut checked = 0;
        for_each_small_ledger(|ledger| {
            if !ledger.counts.is_empty() {
                return;
            }
            checked += 1;
            let got = derive_ledger(ledger).unwrap();
            assert_eq!(got, derived(movement_sum(ledger), None, &[]), "{ledger:?}");
        });
        assert!(checked > 0);
    }

    #[test]
    fn test_stock_ledger_req205_prop_input_order_does_not_matter() {
        // REQ-205 / SPEC-STK-CNT-D2・D3（結果は記録の集合で決まり、入力の並びに依らない。窓と計数どうしは
        // id・日付で決め、並びを使わない）/ 性質 b。各列は 2 件までなので、3 列を同時に逆順にすると
        // どの列も恒等でない唯一の並べ替えになる（列ごとの 8 通りは同じ判定を 7 倍回すだけ）
        for_each_small_ledger(|ledger| {
            let mut shuffled = ledger.clone();
            shuffled.counts.reverse();
            shuffled.movements.reverse();
            assert_eq!(
                derive_ledger(&shuffled).unwrap(),
                derive_ledger(ledger).unwrap(),
                "{ledger:?}"
            );
        });
    }

    #[test]
    fn test_stock_ledger_req205_prop_range_only_with_reason_and_contains_stock() {
        // REQ-205 / SPEC-STK-CNT-D2（範囲は決まらない記録か衝突があるときだけ、写しは範囲の中）/ 性質 c。
        // 保存の経路で起きうる入力は誤り（計数の前後の循環）にならない。件数は入力の空間を黙って縮めない印
        let cases = for_each_small_ledger(|ledger| {
            let got = derive_ledger(ledger).unwrap_or_else(|e| panic!("{e:?}: {ledger:?}"));
            match got.range {
                Some((low, high)) => {
                    assert!(!got.recheck_reasons.is_empty(), "{got:?}: {ledger:?}");
                    assert!(low <= got.stock && got.stock <= high, "{got:?}: {ledger:?}");
                }
                None => assert!(got.recheck_reasons.is_empty(), "{got:?}: {ledger:?}"),
            }
        });
        assert_eq!(cases, 11_679);
    }

    #[test]
    fn test_stock_ledger_req205_prop_fresh_count_after_everything_resolves() {
        // REQ-205 / SPEC-STK-CNT-D3（解け方: 全ての記録の保存の後に、最後の日付 T で「入れ直す」と、
        // 先に保存された全ての記録を含む数になり、要再確認が解ける）/ 性質 d
        for_each_small_ledger(|ledger| {
            // 値は判定に使わない。売り切れの 0（ADR の解け方）で入れ直す
            let mut resolved = ledger.clone();
            resolved.counts.push(count_row(
                ledger.counts.len() as i64 + 1,
                0,
                true,
                DATES[2],
                ledger.movements.len() as i64,
            ));
            assert_eq!(
                derive_ledger(&resolved).unwrap(),
                derived(0, None, &[]),
                "{ledger:?}"
            );
        });
    }

    #[test]
    fn test_stock_ledger_req205_prop_later_movement_shifts_stock_and_range() {
        // REQ-205 / SPEC-STK-CNT-D2・D3（どの計数の日付より後の業務日で、最大の id の入出庫 q は、
        // どの効く計数にも入らない。写しと範囲の両端が q だけ動き、理由は変わらない）/ 性質 e
        for_each_small_ledger(|ledger| {
            let before = derive_ledger(ledger).unwrap();
            for q in [-2, 3] {
                let mut after = ledger.clone();
                after.movements.push(mv(1000, q, LATER));
                let expected = DerivedStock {
                    stock: before.stock + q,
                    range: before.range.map(|(low, high)| (low + q, high + q)),
                    recheck_reasons: before.recheck_reasons.clone(),
                };
                assert_eq!(
                    derive_ledger(&after).unwrap(),
                    expected,
                    "q {q}: {ledger:?}"
                );
            }
        });
    }
}
