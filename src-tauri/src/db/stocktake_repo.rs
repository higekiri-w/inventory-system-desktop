//! 棚卸しヘッダ・棚卸し明細の読み書き（明細は終えるときに 1 度だけ書く）
//!
//! 20-io-product-repo.md §2.9 に基づく実装。
//! IO-01: SQLiteデータアクセス層（stocktake_repository）

use super::inventory_repo::StockCountRow;
use super::product_repo::{parse_stock_unit, ProductStockUnit};
use super::{DbConnection, DbError};

// ---------------------------------------------------------------------------
// 型定義
// ---------------------------------------------------------------------------

/// 棚卸しヘッダの行マッピング
///
/// db-design/tracking-system-tables.md stocktakes
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct Stocktake {
    pub id: i64,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub status: String,
    pub total_cost: Option<i64>,
    pub base_date: Option<String>,
    /// 始めた時までに保存された計数の最大の ID（無ければ 0）
    pub start_count_id: i64,
    /// 戻して差し替える、前に終えた棚卸し
    pub replaces_id: Option<i64>,
}

/// 評価しうる商品 1 つと、選べる材料
#[derive(Debug, Clone)]
pub(crate) struct StocktakeTarget {
    pub product_code: String,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub is_discontinued: bool,
    pub stock_quantity: i64,
    pub current_cost_price_centi: i64,
    /// いちばん新しい計数
    pub latest: Option<StockCountRow>,
    /// 始めた（戻した）後に数えたか
    pub counted_after_start: bool,
    /// 差し替える棚卸しで評価したときの材料。無ければ、終えた後に登録した商品か、戻した棚卸しでない
    pub previous: Option<PreviousValuation>,
}

/// 差し替える棚卸しの明細
#[derive(Debug, Clone)]
pub(crate) struct PreviousValuation {
    pub count: Option<StockCountRow>,
    pub cost_price_centi: i64,
    pub initial_stock_included: Option<bool>,
}

/// 終えるときに書く評価の 1 行
#[derive(Debug, Clone)]
pub(crate) struct NewStocktakeItem {
    pub product_code: String,
    /// 評価に使った計数。評価に使う計数が無い商品は None
    pub count_id: Option<i64>,
    pub difference: Option<i64>,
    pub valuation_quantity: i64,
    pub valuation_cost_price_centi: i64,
    pub initial_stock_included: Option<bool>,
    pub next_year_quantity: i64,
}

/// 商品の写し（要再確認の対象と計数の欄の文脈。40 の CountRecoveryTarget）
#[derive(Debug, Clone)]
pub struct StockCopyRow {
    pub product_code: String,
    pub name: String,
    pub stock_unit: ProductStockUnit,
    pub stock_quantity: i64,
    pub stock_recheck: bool,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
}

/// 前回完了棚卸しサマリ（UI-10-D5）
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct LastStocktakeSummary {
    pub stocktake_id: i64,
    pub completed_at: String,
    pub total_cost: i64,
}

/// 終えた棚卸しの評価の 1 行と、評価に使った計数
#[derive(Debug, Clone)]
pub(crate) struct StocktakeRecordItemRow {
    pub product_code: String,
    pub product_name: String,
    pub department_name: String,
    pub stock_unit: ProductStockUnit,
    pub count: Option<StockCountRow>,
    pub difference: Option<i64>,
    pub valuation_quantity: i64,
    pub valuation_cost_price_centi: i64,
    pub initial_stock_included: Option<bool>,
    pub next_year_quantity: i64,
}

/// 翌年の候補の元の行（取り消していない入庫の明細 × 境のある問屋。日付の比べは BIZ-06。D-178）
#[derive(Debug, Clone)]
pub(crate) struct NextYearCandidateRow {
    pub receiving_item_id: i64,
    pub receiving_record_id: i64,
    pub wholesaler_name: String,
    pub year_end_cutoff: String,
    /// 聞いた境と、その答え（聞いていなければ両方 None。D-204）
    pub asked_cutoff: Option<String>,
    pub next_year: Option<bool>,
    pub receiving_date: String,
    pub product_code: String,
    pub product_name: String,
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

/// 問屋を選んでいない入庫の明細の行（D-178）
#[derive(Debug, Clone)]
pub(crate) struct UnassignedReceivingItemRow {
    pub receiving_record_id: i64,
    pub receiving_date: String,
    pub product_code: String,
    pub product_name: String,
    pub quantity: i64,
    pub stock_unit: ProductStockUnit,
}

// ---------------------------------------------------------------------------
// 関数
// ---------------------------------------------------------------------------

/// status='in_progress' の棚卸しを取得する
///
/// 複数存在する不整合時は started_at DESC, id DESC で最新を返す。
///
/// 20-io-product-repo.md §2.9
pub fn find_active_stocktake(conn: &DbConnection) -> Result<Option<Stocktake>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, started_at, completed_at, status, total_cost, base_date, start_count_id, replaces_id
         FROM stocktakes
         WHERE status = 'in_progress'
         ORDER BY started_at DESC, id DESC
         LIMIT 1",
    )?;
    let mut rows = stmt.query([])?;
    rows.next()?.map(stocktake_row).transpose()
}

fn stocktake_row(row: &rusqlite::Row) -> Result<Stocktake, DbError> {
    Ok(Stocktake {
        id: row.get(0)?,
        started_at: row.get(1)?,
        completed_at: row.get(2)?,
        status: row.get(3)?,
        total_cost: row.get(4)?,
        base_date: row.get(5)?,
        start_count_id: row.get(6)?,
        replaces_id: row.get(7)?,
    })
}

/// 評価の 1 行を書く（終えるときだけ。書き換える関数は持たない。20 §2.11）
pub(crate) fn insert_stocktake_item(
    conn: &DbConnection,
    stocktake_id: i64,
    item: &NewStocktakeItem,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO stocktake_items (stocktake_id, product_code, count_id, difference, valuation_quantity,
             valuation_cost_price_centi, initial_stock_included, next_year_quantity)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            stocktake_id,
            item.product_code,
            item.count_id,
            item.difference,
            item.valuation_quantity,
            item.valuation_cost_price_centi,
            item.initial_stock_included,
            item.next_year_quantity,
        ],
    )?;
    Ok(())
}

/// 棚卸しを始める（`replaces_id` があれば、その棚卸しを差し替える。20 §2.11）
pub(crate) fn insert_stocktake(
    conn: &DbConnection,
    started_at: &str,
    start_count_id: i64,
    replaces_id: Option<i64>,
) -> Result<i64, DbError> {
    conn.execute(
        "INSERT INTO stocktakes (started_at, start_count_id, replaces_id, status)
         VALUES (?1, ?2, ?3, 'in_progress')",
        rusqlite::params![started_at, start_count_id, replaces_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 進行中の棚卸しをやめる（始めた印だけを消す。評価の行はまだ無い。20 §2.11）
pub(crate) fn delete_active_stocktake(conn: &DbConnection, id: i64) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM stocktakes WHERE id = ?1 AND status = 'in_progress'",
        [id],
    )?;
    Ok(())
}

/// IDで棚卸しヘッダを取得する
///
/// 20-io-product-repo.md §2.11
pub fn find_stocktake_by_id(conn: &DbConnection, id: i64) -> Result<Option<Stocktake>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, started_at, completed_at, status, total_cost, base_date, start_count_id, replaces_id
         FROM stocktakes
         WHERE id = ?1",
    )?;
    let mut rows = stmt.query([id])?;
    rows.next()?.map(stocktake_row).transpose()
}

/// `before` より前に始めた、最後に終えた棚卸し（`None` なら全部から）。進行中は 1 つだけなので、始めた順が
/// 終えた順で、差し替えた方が差し替えられた方より後になる
pub fn find_last_completed_stocktake(
    conn: &DbConnection,
    before: Option<i64>,
) -> Result<Option<LastStocktakeSummary>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT id, completed_at, total_cost
         FROM stocktakes
         WHERE status = 'completed' AND (?1 IS NULL OR id < ?1)
         ORDER BY id DESC
         LIMIT 1",
    )?;
    let mut rows = stmt.query([before])?;
    match rows.next()? {
        Some(row) => Ok(Some(LastStocktakeSummary {
            stocktake_id: row.get(0)?,
            completed_at: row.get(1)?,
            total_cost: row.get(2)?,
        })),
        None => Ok(None),
    }
}

/// 差し替えをたどった、初めの棚卸し（差し替えでなければ自分）の ID と、始めた時の計数の印
pub(crate) fn first_of_chain(conn: &DbConnection, id: i64) -> Result<(i64, i64), DbError> {
    Ok(conn.query_row(
        "WITH RECURSIVE chain(id, start_count_id, replaces_id) AS (
             SELECT id, start_count_id, replaces_id FROM stocktakes WHERE id = ?1
             UNION ALL
             SELECT s.id, s.start_count_id, s.replaces_id
             FROM stocktakes s JOIN chain c ON s.id = c.replaces_id)
         SELECT id, start_count_id FROM chain WHERE replaces_id IS NULL",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

/// この棚卸しを差し替えて、終えた棚卸し
pub(crate) fn find_completed_replacement(
    conn: &DbConnection,
    id: i64,
) -> Result<Option<i64>, DbError> {
    let mut stmt =
        conn.prepare("SELECT id FROM stocktakes WHERE replaces_id = ?1 AND status = 'completed'")?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

/// 棚卸しを確定する（status='completed'に更新）
///
/// in_progress 状態のみ更新可能。二重確定を防止する。基準日も書く（D-167）。
/// affected_rows=0 の場合は DbError::NotFound を返す。
///
/// 20-io-product-repo.md §2.11
pub fn complete_stocktake(
    conn: &DbConnection,
    id: i64,
    total_cost: i64,
    completed_at: &str,
    base_date: &str,
) -> Result<(), DbError> {
    let affected = conn.execute(
        "UPDATE stocktakes SET status = 'completed', total_cost = ?1, completed_at = ?2, base_date = ?3
         WHERE id = ?4 AND status = 'in_progress'",
        rusqlite::params![total_cost, completed_at, base_date, id],
    )?;
    if affected == 0 {
        return Err(DbError::NotFound);
    }
    Ok(())
}

/// 取り消していない入庫の明細のうち、入庫の問屋に年内の境があるものを、届いた日・明細 id の順で返す。
/// 日付の比べ（翌年の候補の規則）は BIZ-06 の `next_year_breakdown` が持つ（20 §2.11、D-178）
// ponytail: 全期間の入庫の明細を読む（単店舗の年数千行を想定）。重くなったら届いた日の下限を引数で足す
pub(crate) fn list_next_year_candidate_rows(
    conn: &DbConnection,
) -> Result<Vec<NextYearCandidateRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT ri.id, rr.id, w.name, w.year_end_cutoff, ri.asked_cutoff, ri.next_year, rr.receiving_date,
                ri.product_code, p.name, ri.quantity, p.stock_unit
         FROM receiving_items ri
         JOIN receiving_records rr ON rr.id = ri.receiving_record_id
         JOIN wholesalers w ON w.id = rr.wholesaler_id
         JOIN products p ON p.product_code = ri.product_code
         WHERE rr.canceled_at IS NULL AND w.year_end_cutoff IS NOT NULL
         ORDER BY rr.receiving_date, ri.id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(NextYearCandidateRow {
                receiving_item_id: row.get(0)?,
                receiving_record_id: row.get(1)?,
                wholesaler_name: row.get(2)?,
                year_end_cutoff: row.get(3)?,
                asked_cutoff: row.get(4)?,
                next_year: row.get(5)?,
                receiving_date: row.get(6)?,
                product_code: row.get(7)?,
                product_name: row.get(8)?,
                quantity: row.get(9)?,
                stock_unit: parse_stock_unit(row.get(10)?)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 境のある問屋の `year_end_cutoff`（`MM-DD`）の全部
pub(crate) fn list_wholesaler_cutoffs(conn: &DbConnection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT year_end_cutoff FROM wholesalers WHERE year_end_cutoff IS NOT NULL ORDER BY id",
    )?;
    let rows = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 取り消していない、問屋を選んでいない入庫のうち `after < 届いた日 <= base_date` のものの明細
/// （届いた日・入庫 id・明細 id の順）
pub(crate) fn list_unassigned_receiving_items(
    conn: &DbConnection,
    after: &str,
    base_date: &str,
) -> Result<Vec<UnassignedReceivingItemRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT rr.id, rr.receiving_date, ri.product_code, p.name, ri.quantity, p.stock_unit
         FROM receiving_items ri
         JOIN receiving_records rr ON rr.id = ri.receiving_record_id
         JOIN products p ON p.product_code = ri.product_code
         WHERE rr.canceled_at IS NULL AND rr.wholesaler_id IS NULL
           AND rr.receiving_date > ?1 AND rr.receiving_date <= ?2
         ORDER BY rr.receiving_date, rr.id, ri.id",
    )?;
    let rows = stmt
        .query_map([after, base_date], |row| {
            Ok(UnassignedReceivingItemRow {
                receiving_record_id: row.get(0)?,
                receiving_date: row.get(1)?,
                product_code: row.get(2)?,
                product_name: row.get(3)?,
                quantity: row.get(4)?,
                stock_unit: parse_stock_unit(row.get(5)?)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 入庫の明細の「翌年／年内」の答えを書く。明細が無い・仕入れが取り消してある・`cutoff` が問屋の今の境でないなら、
/// 書かずに false
pub(crate) fn update_receiving_item_year(
    conn: &DbConnection,
    receiving_item_id: i64,
    cutoff: &str,
    next_year: bool,
) -> Result<bool, DbError> {
    let affected = conn.execute(
        "UPDATE receiving_items SET next_year = ?3, asked_cutoff = ?2
         WHERE id = ?1 AND EXISTS (
             SELECT 1 FROM receiving_records rr JOIN wholesalers w ON w.id = rr.wholesaler_id
             WHERE rr.id = receiving_items.receiving_record_id
               AND rr.canceled_at IS NULL AND w.year_end_cutoff = ?2)",
        rusqlite::params![receiving_item_id, cutoff, next_year],
    )?;
    Ok(affected == 1)
}

/// 商品が 1 つでもあるか
pub(crate) fn any_product(conn: &DbConnection) -> Result<bool, DbError> {
    Ok(
        conn.query_row("SELECT EXISTS (SELECT 1 FROM products)", [], |row| {
            row.get(0)
        })?,
    )
}

/// 終えた棚卸しの明細が、その計数で評価しているか（20 §2.11）
pub(crate) fn is_count_valued(conn: &DbConnection, count_id: i64) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM stocktake_items WHERE count_id = ?1)",
        [count_id],
        |row| row.get(0),
    )?)
}

/// 全部の商品と、取り消していないいちばん新しい計数と、差し替える棚卸しの明細を、商品名の順で返す（20 §2.11、35）
pub(crate) fn list_targets(
    conn: &DbConnection,
    stocktake: &Stocktake,
) -> Result<Vec<StocktakeTarget>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT p.product_code, p.name, p.stock_unit, p.is_discontinued, p.stock_quantity, p.cost_price_centi,
                c.id, c.count_value, c.business_date, c.seen_movement_id,
                pc.id, pc.count_value, pc.business_date, pc.seen_movement_id,
                prev.valuation_cost_price_centi, prev.initial_stock_included
         FROM products p
         LEFT JOIN (SELECT product_code, MAX(id) AS id FROM stock_counts
                    WHERE canceled_at IS NULL GROUP BY product_code) latest
           ON latest.product_code = p.product_code
         LEFT JOIN stock_counts c ON c.id = latest.id
         LEFT JOIN stocktake_items prev
           ON prev.stocktake_id = ?1 AND prev.product_code = p.product_code
         LEFT JOIN stock_counts pc ON pc.id = prev.count_id
         ORDER BY p.name, p.product_code",
    )?;
    let rows = stmt
        .query_map([stocktake.replaces_id], |row| {
            let latest = count_row(row, 6)?;
            let counted_after_start = latest
                .as_ref()
                .is_some_and(|count| count.id > stocktake.start_count_id);
            let previous = match row.get(14)? {
                Some(cost_price_centi) => Some(PreviousValuation {
                    count: count_row(row, 10)?,
                    cost_price_centi,
                    initial_stock_included: row.get(15)?,
                }),
                None => None,
            };
            Ok(StocktakeTarget {
                product_code: row.get(0)?,
                product_name: row.get(1)?,
                stock_unit: parse_stock_unit(row.get(2)?)?,
                is_discontinued: row.get(3)?,
                stock_quantity: row.get(4)?,
                current_cost_price_centi: row.get(5)?,
                latest,
                counted_after_start,
                previous,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// `at` 列目から 4 列の計数（外部結合で無ければ None）
fn count_row(row: &rusqlite::Row, at: usize) -> rusqlite::Result<Option<StockCountRow>> {
    let Some(id) = row.get(at)? else {
        return Ok(None);
    };
    Ok(Some(StockCountRow {
        id,
        count_value: row.get(at + 1)?,
        business_date: row.get(at + 2)?,
        seen_movement_id: row.get(at + 3)?,
    }))
}

/// 終えた棚卸しの評価の行を、商品名の順で返す（進行中なら空。20 §2.11）
pub(crate) fn list_stocktake_items(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<Vec<StocktakeRecordItemRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT si.product_code, p.name, d.name, p.stock_unit,
                c.id, c.count_value, c.business_date, c.seen_movement_id, si.difference,
                si.valuation_quantity, si.valuation_cost_price_centi, si.initial_stock_included,
                si.next_year_quantity
         FROM stocktake_items si
         JOIN products p ON p.product_code = si.product_code
         JOIN departments d ON d.id = p.department_id
         LEFT JOIN stock_counts c ON c.id = si.count_id
         WHERE si.stocktake_id = ?1
         ORDER BY p.name, si.product_code",
    )?;
    let rows = stmt
        .query_map([stocktake_id], |row| {
            Ok(StocktakeRecordItemRow {
                product_code: row.get(0)?,
                product_name: row.get(1)?,
                department_name: row.get(2)?,
                stock_unit: parse_stock_unit(row.get(3)?)?,
                count: count_row(row, 4)?,
                difference: row.get(8)?,
                valuation_quantity: row.get(9)?,
                valuation_cost_price_centi: row.get(10)?,
                initial_stock_included: row.get(11)?,
                next_year_quantity: row.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// 商品の写し（名前・単位・在庫・要再確認の印と範囲）。無ければ None
pub(crate) fn find_stock_copy(
    conn: &DbConnection,
    product_code: &str,
) -> Result<Option<StockCopyRow>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT product_code, name, stock_unit, stock_quantity, stock_recheck,
                stock_range_low, stock_range_high
         FROM products WHERE product_code = ?1",
    )?;
    let mut rows = stmt.query([product_code])?;
    match rows.next()? {
        Some(row) => Ok(Some(StockCopyRow {
            product_code: row.get(0)?,
            name: row.get(1)?,
            stock_unit: parse_stock_unit(row.get(2)?)?,
            stock_quantity: row.get(3)?,
            stock_recheck: row.get(4)?,
            stock_range_low: row.get(5)?,
            stock_range_high: row.get(6)?,
        })),
        None => Ok(None),
    }
}

/// 写しが要再確認（`stock_recheck = 1`）の商品のキーを商品名の順で返す（35「読取り」）
pub(crate) fn list_recheck_product_codes(conn: &DbConnection) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT product_code FROM products WHERE stock_recheck = 1 ORDER BY name, product_code",
    )?;
    let rows = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::stock_ledger::test_support::insert_count;
    use crate::db::init_database;
    use crate::db::product_repo::{self, NewProduct};

    fn setup_test_db() -> (tempfile::TempDir, DbConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();
        (dir, conn)
    }

    fn seed_product(conn: &DbConnection, product_code: &str) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: None,
            name: "テスト商品".to_string(),
            department_id: 1,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity: 0,
            stock_unit: "pcs".to_string(),
            is_discontinued: false,
        };
        product_repo::insert_product(conn, &product).unwrap();
    }

    fn seed_product_custom(
        conn: &DbConnection,
        product_code: &str,
        is_discontinued: bool,
        stock_quantity: i64,
        cost_price_centi: i64,
        department_id: i64,
    ) {
        let product = NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: None,
            name: format!("商品{}", product_code),
            department_id,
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
    }

    /// テスト用に棚卸しヘッダを直接SQLで作成するヘルパー
    fn create_stocktake(conn: &DbConnection, status: &str, started_at: &str) -> i64 {
        conn.execute(
            "INSERT INTO stocktakes (started_at, start_count_id, status) VALUES (?1, 0, ?2)",
            [started_at, status],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn create_completed_stocktake(
        conn: &DbConnection,
        started_at: &str,
        completed_at: &str,
        total_cost: i64,
    ) -> i64 {
        let id = create_stocktake(conn, "in_progress", started_at);
        complete_stocktake(conn, id, total_cost, completed_at, "2026-12-31").unwrap();
        id
    }

    fn item(product_code: &str, count_id: Option<i64>) -> NewStocktakeItem {
        NewStocktakeItem {
            product_code: product_code.to_string(),
            count_id,
            difference: Some(-2),
            valuation_quantity: 8,
            valuation_cost_price_centi: 300,
            initial_stock_included: Some(false),
            next_year_quantity: 1,
        }
    }

    #[test]
    fn test_find_active_stocktake_req205_none() {
        // REQ-205: 棚卸し（進行中棚卸しなし → None）
        // FUNC-2.9: find_active_stocktake — 棚卸しなしでNone
        let (_dir, conn) = setup_test_db();
        let result = find_active_stocktake(&conn).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_find_active_stocktake_req205_in_progress() {
        // REQ-205: 棚卸し（進行中棚卸しあり → Some）
        // FUNC-2.9: find_active_stocktake — 進行中あり
        let (_dir, conn) = setup_test_db();
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");

        let result = find_active_stocktake(&conn).unwrap();
        assert!(result.is_some());
        let stocktake = result.unwrap();
        assert_eq!(stocktake.id, id);
        assert_eq!(stocktake.status, "in_progress");
        assert!(stocktake.completed_at.is_none());
        assert!(stocktake.total_cost.is_none());
    }

    #[test]
    fn test_find_active_stocktake_req205_only_completed() {
        // REQ-205: 棚卸し（completedのみ → None）
        // FUNC-2.9: find_active_stocktake — completedのみでNone
        let (_dir, conn) = setup_test_db();
        create_stocktake(&conn, "completed", "2026-09-01T09:00:00");

        let result = find_active_stocktake(&conn).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_find_active_stocktake_req205_returns_latest_by_id() {
        // REQ-205: 棚卸し（複数進行中 → id DESC で最新を返す）
        // FUNC-2.9: find_active_stocktake — 同一started_atの2件でid DESCの方を返す
        let (_dir, conn) = setup_test_db();
        let id1 = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");
        let id2 = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");
        assert!(id2 > id1);

        let result = find_active_stocktake(&conn).unwrap().unwrap();
        assert_eq!(result.id, id2, "id DESCで新しい方を返すべき");
    }

    // ===== FUNC-2.9: insert_stocktake_item / FUNC-2.11: list_stocktake_items テスト =====

    #[test]
    fn test_insert_stocktake_item_req205_normal() {
        // REQ-205: 終えるときに書いた値と、評価に使った計数が読める
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "ST-001");
        let stocktake_id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");
        let count_id = insert_count(&conn, "ST-001", 9, "2026-10-01", 3);
        insert_stocktake_item(&conn, stocktake_id, &item("ST-001", Some(count_id))).unwrap();

        let rows = list_stocktake_items(&conn, stocktake_id).unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.product_code, "ST-001");
        assert_eq!(row.product_name, "テスト商品");
        assert_eq!(
            row.count,
            Some(StockCountRow {
                id: count_id,
                count_value: 9,
                business_date: "2026-10-01".to_string(),
                seen_movement_id: 3,
            })
        );
        assert_eq!(row.difference, Some(-2));
        assert_eq!(row.valuation_quantity, 8);
        assert_eq!(row.valuation_cost_price_centi, 300);
        assert_eq!(row.initial_stock_included, Some(false));
        assert_eq!(row.next_year_quantity, 1);
    }

    #[test]
    fn test_insert_stocktake_item_req205_fk_violation_stocktake() {
        // REQ-205: 棚卸し（存在しないstocktake_id → FK違反）
        // FUNC-2.9: insert_stocktake_item — 存在しないstocktake_idでFK違反
        let (_dir, conn) = setup_test_db();
        seed_product(&conn, "ST-FK1");

        let result = insert_stocktake_item(&conn, 9999, &item("ST-FK1", None));
        assert!(
            matches!(result, Err(DbError::ForeignKeyViolation(_))),
            "不正なstocktake_idで ForeignKeyViolation が返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_insert_stocktake_item_req205_fk_violation_product() {
        // REQ-205: 棚卸し（存在しないproduct_code → FK違反）
        // FUNC-2.9: insert_stocktake_item — 存在しないproduct_codeでFK違反
        let (_dir, conn) = setup_test_db();
        let stocktake_id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");

        let result = insert_stocktake_item(&conn, stocktake_id, &item("NONEXISTENT", None));
        assert!(
            matches!(result, Err(DbError::ForeignKeyViolation(_))),
            "不正なproduct_codeで ForeignKeyViolation が返るべき: {:?}",
            result
        );
    }

    #[test]
    fn test_list_stocktake_items_req205_basic() {
        // REQ-205: 商品名の順で、その棚卸しの明細だけを返す（数えていない廃番は計数なし）
        let (_dir, conn) = setup_test_db();
        for code in ["LS-001", "LS-002", "LS-003"] {
            seed_product(&conn, code);
        }
        let other = create_stocktake(&conn, "completed", "2026-09-01T09:00:00");
        insert_stocktake_item(&conn, other, &item("LS-002", None)).unwrap();
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");
        for code in ["LS-003", "LS-001"] {
            insert_stocktake_item(&conn, id, &item(code, None)).unwrap();
        }

        let rows = list_stocktake_items(&conn, id).unwrap();
        let codes: Vec<&str> = rows.iter().map(|row| row.product_code.as_str()).collect();
        assert_eq!(codes, ["LS-001", "LS-003"]);
        assert!(rows.iter().all(|row| row.count.is_none()));
    }

    #[test]
    fn test_find_last_completed_stocktake_req205_returns_latest_completed() {
        // REQ-205: 棚卸し（最後に完了した棚卸しを ID の降順で取得。`before` があれば、それより前から）
        let (_dir, conn) = setup_test_db();
        let first_id =
            create_completed_stocktake(&conn, "2026-09-01T09:00:00", "2026-09-30T18:00:00", 1000);
        let latest_id =
            create_completed_stocktake(&conn, "2026-10-01T09:00:00", "2026-10-31T18:00:00", 2000);
        create_stocktake(&conn, "in_progress", "2026-11-01T09:00:00");

        let result = find_last_completed_stocktake(&conn, None).unwrap();

        let stocktake = result.expect("完了済み棚卸しが返るべき");
        assert_eq!(stocktake.stocktake_id, latest_id);
        assert_eq!(stocktake.completed_at, "2026-10-31T18:00:00");
        assert_eq!(stocktake.total_cost, 2000);

        let before = find_last_completed_stocktake(&conn, Some(latest_id)).unwrap();
        assert_eq!(before.map(|s| s.stocktake_id), Some(first_id));
    }

    #[test]
    fn test_find_last_completed_stocktake_req205_none() {
        // REQ-205: 棚卸し（完了済みがない場合は None）
        let (_dir, conn) = setup_test_db();
        create_stocktake(&conn, "in_progress", "2026-11-01T09:00:00");

        let result = find_last_completed_stocktake(&conn, None).unwrap();

        assert!(result.is_none());
    }

    #[test]
    fn test_insert_stocktake_req205() {
        // REQ-205: 棚卸し（棚卸しヘッダ正常作成 — status='in_progress'）
        // FUNC-2.11: insert_stocktake — 正常作成、status='in_progress'
        let (_dir, conn) = setup_test_db();
        let id = insert_stocktake(&conn, "2026-10-01T09:00:00", 5, None).unwrap();
        assert!(id > 0);

        let st = find_stocktake_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(st.status, "in_progress");
        assert_eq!(st.started_at, "2026-10-01T09:00:00");
        assert!(st.completed_at.is_none());
        assert!(st.total_cost.is_none());
        assert_eq!((st.start_count_id, st.replaces_id), (5, None));
    }

    #[test]
    fn test_find_stocktake_by_id_req205_found() {
        // REQ-205: 棚卸し（存在するID → Some）
        // FUNC-2.11: find_stocktake_by_id — 存在するIDでSome
        let (_dir, conn) = setup_test_db();
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");

        let result = find_stocktake_by_id(&conn, id).unwrap();
        assert!(result.is_some());
        assert_eq!(result.unwrap().id, id);
    }

    #[test]
    fn test_find_stocktake_by_id_req205_not_found() {
        // REQ-205: 棚卸し（存在しないID → None）
        // FUNC-2.11: find_stocktake_by_id — 存在しないIDでNone
        let (_dir, conn) = setup_test_db();
        let result = find_stocktake_by_id(&conn, 9999).unwrap();
        assert!(result.is_none());
    }

    // ===== 差し替えと、やめる =====

    #[test]
    fn test_stocktake_chain_req205_first_and_completed_replacement() {
        // REQ-205: 2 回戻しても、初めの棚卸しの印を返す。差し替えは、終えたものだけを返す
        let (_dir, conn) = setup_test_db();
        let first = insert_stocktake(&conn, "2026-10-01T09:00:00", 5, None).unwrap();
        let second = insert_stocktake(&conn, "2026-10-02T09:00:00", 8, Some(first)).unwrap();
        assert_eq!(find_completed_replacement(&conn, first).unwrap(), None);
        complete_stocktake(&conn, second, 1, "2026-10-02T18:00:00", "2026-10-01").unwrap();
        let third = insert_stocktake(&conn, "2026-10-03T09:00:00", 9, Some(second)).unwrap();

        for id in [first, second, third] {
            assert_eq!(first_of_chain(&conn, id).unwrap(), (first, 5));
        }
        assert_eq!(
            find_completed_replacement(&conn, first).unwrap(),
            Some(second)
        );
        assert_eq!(find_completed_replacement(&conn, second).unwrap(), None);
    }

    #[test]
    fn test_delete_active_stocktake_req205_keeps_completed() {
        // REQ-205: やめるのは進行中だけ。終えた棚卸しは消えない
        let (_dir, conn) = setup_test_db();
        let completed = create_stocktake(&conn, "completed", "2026-10-01T09:00:00");
        let active = create_stocktake(&conn, "in_progress", "2026-10-02T09:00:00");
        delete_active_stocktake(&conn, completed).unwrap();
        delete_active_stocktake(&conn, active).unwrap();
        assert!(find_stocktake_by_id(&conn, completed).unwrap().is_some());
        assert!(find_stocktake_by_id(&conn, active).unwrap().is_none());
    }

    #[test]
    fn test_complete_stocktake_req205() {
        // REQ-205: 棚卸し（確定 — in_progress → completed）
        // FUNC-2.11: complete_stocktake — in_progress → completed
        let (_dir, conn) = setup_test_db();
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");

        complete_stocktake(&conn, id, 150000, "2026-12-31T18:00:00", "2026-12-31").unwrap();

        let st = find_stocktake_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(st.status, "completed");
        assert_eq!(st.total_cost, Some(150000));
        assert_eq!(st.completed_at, Some("2026-12-31T18:00:00".to_string()));
        assert_eq!(st.base_date, Some("2026-12-31".to_string()));
    }

    #[test]
    fn test_complete_stocktake_req205_already_completed() {
        // REQ-205: 棚卸し（完了済みへの二重確定 → NotFound）
        // FUNC-2.11 R-4: complete_stocktake — 完了済みへの呼出し → NotFound
        let (_dir, conn) = setup_test_db();
        let id = create_stocktake(&conn, "completed", "2026-10-01T09:00:00");

        let result = complete_stocktake(&conn, id, 100, "2026-12-31T18:00:00", "2026-12-31");
        assert!(
            matches!(result, Err(DbError::NotFound)),
            "完了済みの棚卸しに対して NotFound が返るべき: {:?}",
            result
        );
    }

    // ===== FUNC-2.11: list_targets テスト =====

    fn targets_of(conn: &DbConnection, stocktake_id: i64) -> Vec<StocktakeTarget> {
        let stocktake = find_stocktake_by_id(conn, stocktake_id).unwrap().unwrap();
        list_targets(conn, &stocktake).unwrap()
    }

    #[test]
    fn test_list_targets_req205_all_products() {
        // REQ-205: 通常・廃番・廃番で在庫 0 の全部が対象になり、商品名の順で返る
        let (_dir, conn) = setup_test_db();
        assert!(!any_product(&conn).unwrap());
        seed_product_custom(&conn, "EP-003", true, 0, 100, 1);
        seed_product_custom(&conn, "EP-001", false, 10, 300, 1);
        seed_product_custom(&conn, "EP-002", true, 5, 200, 1);
        assert!(any_product(&conn).unwrap());
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");

        let rows: Vec<_> = targets_of(&conn, id)
            .into_iter()
            .map(|t| {
                assert_eq!((t.latest, t.previous.is_none()), (None, true));
                assert!(!t.counted_after_start);
                (
                    t.product_code,
                    t.is_discontinued,
                    t.stock_quantity,
                    t.current_cost_price_centi,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("EP-001".to_string(), false, 10, 300),
                ("EP-002".to_string(), true, 5, 200),
                ("EP-003".to_string(), true, 0, 100),
            ]
        );
    }

    #[test]
    fn test_list_targets_req205_latest_count_and_previous_valuation() {
        // REQ-205: いちばん新しい計数と、始めた印より後かどうか。前の評価は差し替える棚卸しからだけ読む
        let (_dir, conn) = setup_test_db();
        for code in ["LT-A", "LT-B"] {
            seed_product(&conn, code);
        }
        let used = insert_count(&conn, "LT-A", 9, "2026-10-01", 0);
        let first = insert_stocktake(&conn, "2026-10-01T09:00:00", 0, None).unwrap();
        insert_stocktake_item(&conn, first, &item("LT-A", Some(used))).unwrap();
        complete_stocktake(&conn, first, 1, "2026-10-01T18:00:00", "2026-10-01").unwrap();
        let later = insert_count(&conn, "LT-A", 4, "2026-10-02", 0);
        let second = insert_stocktake(&conn, "2026-10-03T09:00:00", later, Some(first)).unwrap();
        insert_count(&conn, "LT-B", 6, "2026-10-03", 0);

        let targets = targets_of(&conn, second);
        let latest = |t: &StocktakeTarget| t.latest.as_ref().map(|c| c.count_value);
        assert_eq!(latest(&targets[0]), Some(4));
        assert!(!targets[0].counted_after_start);
        let previous = targets[0].previous.as_ref().unwrap();
        assert_eq!(previous.count.as_ref().map(|c| c.id), Some(used));
        assert_eq!(previous.cost_price_centi, 300);
        assert_eq!(previous.initial_stock_included, Some(false));
        assert_eq!(latest(&targets[1]), Some(6));
        assert!(targets[1].counted_after_start);
        assert!(targets[1].previous.is_none());
    }

    /// `run` の間に接続で流れた SQL を順に返す（関数が使う SQL そのものを見る。写しを試験に置かない）
    fn executed_sql(conn: &DbConnection, run: impl FnOnce()) -> Vec<String> {
        use rusqlite::ffi;
        use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

        unsafe extern "C" fn record(
            _event: c_uint,
            sink: *mut c_void,
            _stmt: *mut c_void,
            sql: *mut c_void,
        ) -> c_int {
            // SAFETY: SQLITE_TRACE_STMT の 4 つ目は NUL 終端の SQL。sink は下で渡す Vec で、外すまで生きている
            let (sink, sql) = unsafe {
                (
                    &mut *sink.cast::<Vec<String>>(),
                    CStr::from_ptr(sql.cast::<c_char>()),
                )
            };
            sink.push(sql.to_string_lossy().into_owned());
            0
        }

        let mut sink: Vec<String> = Vec::new();
        // SAFETY: 接続は借りている間は閉じない。sink より先に記録を外す
        unsafe {
            ffi::sqlite3_trace_v2(
                conn.handle(),
                ffi::SQLITE_TRACE_STMT as c_uint,
                Some(record),
                std::ptr::addr_of_mut!(sink).cast(),
            );
        }
        run();
        // SAFETY: 上で付けた記録を外す
        unsafe { ffi::sqlite3_trace_v2(conn.handle(), 0, None, std::ptr::null_mut()) };
        sink
    }

    #[test]
    fn test_list_targets_req205_does_not_scan_counts_per_product() {
        // REQ-205 / 35・20 §2.11: 商品ごとに stock_counts を頭から探さない
        let (_dir, conn) = setup_test_db();
        let id = create_stocktake(&conn, "in_progress", "2026-10-01T09:00:00");
        let stocktake = find_stocktake_by_id(&conn, id).unwrap().unwrap();
        let sqls = executed_sql(&conn, || {
            list_targets(&conn, &stocktake).unwrap();
        });
        assert_eq!(sqls.len(), 1, "{sqls:#?}");
        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", sqls[0]))
            .unwrap();
        let mut rows = stmt.raw_query();
        let mut plan: Vec<String> = Vec::new();
        while let Some(row) = rows.next().unwrap() {
            plan.push(row.get(3).unwrap());
        }
        let plan = plan.join("\n");
        assert!(!plan.contains("CORRELATED"), "{plan}");
    }
}
