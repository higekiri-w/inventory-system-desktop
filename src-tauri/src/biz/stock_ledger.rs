//! BIZ-02: 在庫数の求め直し（記録が正、`products.stock_quantity` ほかは写し）
//!
//! docs/function-design/31-biz-inventory-service.md「計数の置き場と在庫の求め直しの契約」と
//! ADR SPEC-STK-CNT-D2・D3 に基づく実装。土台はいちばん新しい計数 1 つで、入出庫・初期在庫が
//! その数に入っているかと、範囲の計算を持つ。

use crate::biz::inventory_service::check_stock_range;
use crate::biz::BizError;
use crate::db::inventory_repo::{self, LedgerMovementRow, StockCountRow};
use crate::db::DbConnection;

/// 記録から求め直した在庫。`range` があるときだけ、数え直しが要る
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DerivedStock {
    pub stock: i64,
    pub range: Option<(i64, i64)>,
}

fn overflow() -> BizError {
    BizError::ValidationFailed("在庫数計算オーバーフロー".to_string())
}

fn add(a: i64, b: i64) -> Result<i64, BizError> {
    a.checked_add(b).ok_or_else(overflow)
}

/// 記録が計数に入っているか（ADR D3 の判定表）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Window {
    Included,
    Undetermined,
    NotIncluded,
}

/// 計数に対する movement の判定
fn judge(count: &StockCountRow, movement: &LedgerMovementRow) -> Window {
    // 初期在庫は窓を持たない申告で、どの計数よりも前
    if movement.initial_stock || movement.id <= count.seen_movement_id {
        return Window::Included;
    }
    // 仕入れを入れるときの「もう数えてあるか」の答え（31 §12.3）。「はい」は、答えた計数にだけ効く
    match movement.in_count_id {
        Some(0) => return Window::NotIncluded,
        Some(id) if id == count.id => return Window::Included,
        _ => {}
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

/// 土台の計数と有効な movement から在庫を求める。`at` があれば、その基準日の終わりの時点の在庫（ADR D6、35「完了」）。
/// 計数が無ければ、全ての有効な movement の和（基準日で切るなら基準日以前の記録と初期在庫）
pub(crate) fn derive_ledger(
    count: Option<&StockCountRow>,
    movements: &[LedgerMovementRow],
    at: Option<BaseDate>,
) -> Result<DerivedStock, BizError> {
    let mut stock = count.map_or(0, |count| count.count_value);
    let count_date = count.map_or("", |count| count.business_date.as_str());
    // 決まらない記録は、写しでは入っていないとし、範囲では両方のうち小さい方・大きい方を取る
    let (mut low, mut high, mut undetermined) = (stock, stock, false);
    for movement in movements {
        let (included, not_included) = shifts(movement, count_date, at)?;
        let (shift, lower, upper) =
            match count.map_or(Window::NotIncluded, |count| judge(count, movement)) {
                Window::Included => (included, included, included),
                Window::NotIncluded => (not_included, not_included, not_included),
                Window::Undetermined => {
                    undetermined = true;
                    (
                        not_included,
                        included.min(not_included),
                        included.max(not_included),
                    )
                }
            };
        stock = add(stock, shift)?;
        low = add(low, lower)?;
        high = add(high, upper)?;
    }
    Ok(DerivedStock {
        stock,
        range: undetermined.then_some((low, high)),
    })
}

/// 数えた数と、数えた時点の帳簿の差（35「読取り」）。帳簿は、`before` の計数と、`count` に入っている記録から求める
pub(crate) fn difference(
    count: &StockCountRow,
    before: Option<&StockCountRow>,
    movements: &[LedgerMovementRow],
) -> Result<i64, BizError> {
    let included: Vec<LedgerMovementRow> = movements
        .iter()
        .filter(|movement| judge(count, movement) == Window::Included)
        .cloned()
        .collect();
    let book = derive_ledger(before, &included, None)?.stock;
    count.count_value.checked_sub(book).ok_or_else(overflow)
}

/// 記録から在庫を求める（読取りだけ。整合性の検査が使う。31）
pub(crate) fn derive_stock(
    conn: &DbConnection,
    product_code: &str,
) -> Result<DerivedStock, BizError> {
    let count = inventory_repo::find_latest_stock_count(conn, product_code, None)?;
    let movements = inventory_repo::list_ledger_movements_for_product(conn, product_code)?;
    derive_ledger(count.as_ref(), &movements, None)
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

    /// 計数を直に入れる（日付とカーソルを選べる保存の経路は無い。test だけ）
    pub(crate) fn insert_count(
        conn: &DbConnection,
        product_code: &str,
        value: i64,
        date: &str,
        seen: i64,
    ) -> i64 {
        conn.execute(
            "INSERT INTO stock_counts (product_code, count_value, business_date,
                 seen_movement_id, counted_at)
             VALUES (?1, ?2, ?3, ?4, '2026-04-01T10:00:00')",
            rusqlite::params![product_code, value, date, seen],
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

    fn derived(stock: i64, range: Option<(i64, i64)>) -> DerivedStock {
        DerivedStock { stock, range }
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
        assert_eq!(derive_stock(&conn, "L1").unwrap(), derived(13, None));
        // movement なし → 0
        assert_eq!(derive_stock(&conn, "L1-EMPTY").unwrap(), derived(0, None));
    }

    #[test]
    fn test_stock_ledger_req205_count_vs_movement_dates() {
        // REQ-205 / SPEC-STK-CNT-D3（計数の後に入れた入出庫: E < D 入る、E = D 決まらない、E > D 入らない）/ Matrix L2
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L2");
        movement(&conn, "L2", 3, "2026-05-09");
        movement(&conn, "L2", -2, "2026-05-11");
        insert_count(&conn, "L2", 10, D, 0);
        movement(&conn, "L2", 4, D);
        assert_eq!(
            derive_stock(&conn, "L2").unwrap(),
            derived(12, Some((8, 12)))
        );
    }

    #[test]
    fn test_stock_ledger_req205_count_cursor_boundary() {
        // REQ-205 / SPEC-STK-CNT-D3（計数 × 入出庫: i ≤ m 入る、i > m は日付で）/ Matrix L3
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L3");
        // id m（カーソル）の movement は日付が T でも入る
        let m = movement(&conn, "L3", 5, D);
        insert_count(&conn, "L3", 20, D, m);
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(20, None));
        // id m+1 で業務日 T−1 は入る
        movement(&conn, "L3", 7, "2026-05-09");
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(20, None));
        // 業務日 T+1 は入らない（足す）
        movement(&conn, "L3", -3, "2026-05-11");
        assert_eq!(derive_stock(&conn, "L3").unwrap(), derived(17, None));
        // id m+1 以降で業務日 T は決まらない（写しで足し、範囲を持つ）
        movement(&conn, "L3", 2, D);
        assert_eq!(
            derive_stock(&conn, "L3").unwrap(),
            derived(19, Some((17, 19)))
        );

        // カーソル 0（movement の無い時点の計数）: どの movement も日付で決まる
        seed_product(&conn, "L3-0");
        insert_count(&conn, "L3-0", 4, D, 0);
        movement(&conn, "L3-0", 1, "2026-05-09");
        assert_eq!(derive_stock(&conn, "L3-0").unwrap(), derived(4, None));
        movement(&conn, "L3-0", 6, D);
        assert_eq!(
            derive_stock(&conn, "L3-0").unwrap(),
            derived(10, Some((4, 10)))
        );
    }

    #[test]
    fn test_stock_ledger_req205_initial_stock_always_included() {
        // REQ-205 / SPEC-STK-CNT-D3（初期在庫はどの計数にも入る）/ Matrix L4
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L4");
        insert_count(&conn, "L4", 3, D, 0);
        // 計数の日付より後に登録した初期在庫
        initial(&conn, "L4", 8, "2026-05-15");
        assert_eq!(derive_stock(&conn, "L4").unwrap(), derived(3, None));
        seed_product(&conn, "L4-F");
        insert_count(&conn, "L4-F", 2, D, 0);
        initial(&conn, "L4-F", 8, D);
        assert_eq!(derive_stock(&conn, "L4-F").unwrap(), derived(2, None));
    }

    #[test]
    fn test_stock_ledger_req205_latest_saved_count_wins() {
        // REQ-205 / SPEC-STK-CNT-D3（土台は取り消していない最後の計数 1 つ。前の計数の値と日付は使わない）
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L5");
        insert_count(&conn, "L5", 44, D, 0);
        insert_count(&conn, "L5", 4, D, 0);
        assert_eq!(derive_stock(&conn, "L5").unwrap(), derived(4, None));
        // PC の時計を戻して日付が前になっても、後に保存した数が効く
        insert_count(&conn, "L5", 9, "2026-05-08", 0);
        assert_eq!(derive_stock(&conn, "L5").unwrap(), derived(9, None));
    }

    #[test]
    fn test_stock_ledger_req205_range_with_positive_and_negative_undetermined() {
        // REQ-205 / SPEC-STK-CNT-D2（範囲は決まらない記録を適用する・しないの最小と最大）/ Matrix L10
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "L10");
        insert_count(&conn, "L10", 10, D, 0);
        movement(&conn, "L10", 3, D);
        movement(&conn, "L10", -2, D);
        assert_eq!(
            derive_stock(&conn, "L10").unwrap(),
            derived(11, Some((8, 13)))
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
        insert_count(&conn, "L13-R", 0, D, 0);
        movement(&conn, "L13-R", 1_000_000_000, D);
        movement(&conn, "L13-R", -1, D);
        assert_eq!(
            derive_stock(&conn, "L13-R").unwrap(),
            derived(999_999_999, Some((-1, 1_000_000_000)))
        );
        expect_rejected(&mut conn, "L13-R");
        // 範囲の下の端だけが外れる
        seed_product(&conn, "L13-LOW");
        insert_count(&conn, "L13-LOW", 0, D, 0);
        movement(&conn, "L13-LOW", -1_000_000_000, D);
        movement(&conn, "L13-LOW", 1, D);
        assert_eq!(
            derive_stock(&conn, "L13-LOW").unwrap(),
            derived(-999_999_999, Some((-1_000_000_000, 1)))
        );
        expect_rejected(&mut conn, "L13-LOW");
        // 端の 999999999・−999999999 は通る
        seed_product(&conn, "L13-OK");
        insert_count(&conn, "L13-OK", 0, D, 0);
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
        insert_count(&conn, "L14", 8, D, 0);
        let late = movement(&conn, "L14", 3, D);
        let tx = conn.transaction().unwrap();
        let result = recompute_stock(&tx, "L14").unwrap();
        tx.commit().unwrap();
        assert_eq!(result, derived(11, Some((8, 11))));
        assert_eq!(copy_of(&conn, "L14"), (11, true, Some(8), Some(11)));
        // 数え直しで解けたら 0・NULL に戻る
        insert_count(&conn, "L14", 10, D, late);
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
        insert_count(&conn, "SL8", 10, D, 0);
        conn.execute(
            "INSERT INTO inventory_movements (product_code, movement_type, quantity, stock_after,
                 created_at, business_date)
             VALUES ('SL8', 'disposal', -1, 0, '2026-05-11T10:00:00', '2026-05-11')",
            [],
        )
        .unwrap();
        initial(&conn, "SL8", 4, "2026-05-11");
        assert_eq!(derive_stock(&conn, "SL8").unwrap(), derived(9, None));
    }

    // ---- 性質の総当たり（小さな入力の全部の組合せ。DB を使わず derive_ledger を直に呼ぶ） ----

    const DATES: [&str; 3] = ["2026-05-09", "2026-05-10", "2026-05-11"];
    /// どの入力の日付よりも後の日付（性質 e の movement q）
    const LATER: &str = "2026-05-12";

    #[derive(Debug, Clone)]
    struct Ledger {
        count: Option<StockCountRow>,
        movements: Vec<LedgerMovementRow>,
    }

    impl Ledger {
        fn derive(&self) -> DerivedStock {
            derive_ledger(self.count.as_ref(), &self.movements, None).unwrap()
        }
    }

    fn mv(id: i64, quantity: i64, date: &str) -> LedgerMovementRow {
        LedgerMovementRow {
            id,
            quantity,
            business_date: date.to_string(),
            initial_stock: false,
            in_count_id: None,
        }
    }

    fn count_row(id: i64, value: i64, date: &str, seen: i64) -> StockCountRow {
        StockCountRow {
            id,
            count_value: value,
            business_date: date.to_string(),
            seen_movement_id: seen,
        }
    }

    /// 日付 3 値、計数 0〜1 件（値 4・7）、入出庫の movement 0〜2 件（−2・+3）の全部の組合せのうち、
    /// 保存の経路で起きうるもの（計数より先に保存した記録の日付 ≤ 数えた日）を `check` に渡し、回した件数を返す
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
            let mut counts = vec![None];
            for (date, business_date) in DATES.iter().enumerate() {
                for value in [4, 7] {
                    for seen in 0..=movement_set.len() {
                        if movement_set[..seen].iter().all(|m| m.0 <= date) {
                            counts.push(Some(count_row(1, value, business_date, seen as i64)));
                        }
                    }
                }
            }
            for count in counts {
                let movements = movement_set
                    .iter()
                    .enumerate()
                    .map(|(i, (date, quantity))| mv(i as i64 + 1, *quantity, DATES[*date]))
                    .collect();
                check(&Ledger { count, movements });
                cases += 1;
            }
        }
        cases
    }

    #[test]
    fn test_stock_ledger_req201_prop_no_counts_is_movement_sum() {
        // REQ-201 / SPEC-STK-CNT-D2（計数が無ければ全ての有効な movement の和で、範囲は無い）/ 性質 a
        let mut checked = 0;
        for_each_small_ledger(|ledger| {
            if ledger.count.is_some() {
                return;
            }
            checked += 1;
            let sum = ledger.movements.iter().map(|m| m.quantity).sum();
            let got = ledger.derive();
            assert_eq!(got, derived(sum, None), "{ledger:?}");
        });
        assert_eq!(checked, 43);
    }

    #[test]
    fn test_stock_ledger_req205_prop_input_order_does_not_matter() {
        // REQ-205 / SPEC-STK-CNT-D2・D3（結果は記録の集合で決まり、入力の並びに依らない）/ 性質 b
        for_each_small_ledger(|ledger| {
            let mut reversed = ledger.clone();
            reversed.movements.reverse();
            assert_eq!(reversed.derive(), ledger.derive(), "{ledger:?}");
        });
    }

    #[test]
    fn test_stock_ledger_req205_prop_range_only_with_same_day_record_and_contains_stock() {
        // REQ-205 / SPEC-STK-CNT-D2・D3（範囲があるのは、数えた日と同じ日付の記録を数えた後に入れたときだけ。
        // 写しは範囲の中）/ 性質 c。件数は入力の空間を黙って縮めない印
        let cases = for_each_small_ledger(|ledger| {
            let got = ledger.derive();
            let same_day = ledger.count.as_ref().is_some_and(|count| {
                ledger.movements.iter().any(|m| {
                    m.id > count.seen_movement_id && m.business_date == count.business_date
                })
            });
            assert_eq!(got.range.is_some(), same_day, "{got:?}: {ledger:?}");
            if let Some((low, high)) = got.range {
                assert!(low <= got.stock && got.stock <= high, "{got:?}: {ledger:?}");
            }
        });
        assert_eq!(cases, 581);
    }

    #[test]
    fn test_stock_ledger_req205_prop_count_after_everything_resolves() {
        // REQ-205 / SPEC-STK-CNT-D3（解け方: 全ての記録の保存の後に、最後の日付で数え直すと、
        // 打った数がそのまま在庫になり、範囲が消える）/ 性質 d
        for_each_small_ledger(|ledger| {
            // 値は判定に使わない。売り切れの 0（ADR の解け方）で数え直す
            let mut resolved = ledger.clone();
            resolved.count = Some(count_row(2, 0, DATES[2], ledger.movements.len() as i64));
            assert_eq!(resolved.derive(), derived(0, None), "{ledger:?}");
        });
    }

    #[test]
    fn test_stock_ledger_req205_prop_later_movement_shifts_stock_and_range() {
        // REQ-205 / SPEC-STK-CNT-D2・D3（計数の日付より後の業務日で、最大の id の入出庫 q は、
        // 計数に入らない。写しと範囲の両端が q だけ動く）/ 性質 e
        for_each_small_ledger(|ledger| {
            let before = ledger.derive();
            for q in [-2, 3] {
                let mut after = ledger.clone();
                after.movements.push(mv(1000, q, LATER));
                let expected = derived(
                    before.stock + q,
                    before.range.map(|(low, high)| (low + q, high + q)),
                );
                assert_eq!(after.derive(), expected, "q {q}: {ledger:?}");
            }
        });
    }
}
