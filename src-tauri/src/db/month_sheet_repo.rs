//! 月の仕入れと廃棄の紙の読取り（21-io-inventory-repo.md §10.5c）

use super::product_repo::{parse_stock_unit, ProductStockUnit};
use super::{DbConnection, DbError};

/// 月の紙の 1 行（入庫か廃棄の明細 1 つ）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct MonthStockLine {
    /// 在庫に入れた日か、捨てた日
    pub business_date: String,
    /// 仕入れ先（問屋、無ければメーカー）。廃棄と、相手の無い入庫は None
    pub partner_name: Option<String>,
    pub product_name: String,
    pub stock_unit: ProductStockUnit,
    pub quantity: i64,
    /// 記録した時の原価
    pub cost_price_centi: i64,
    /// 行の金額（1/100 円の整数の十進の文字列。SPEC-UNIT-D6）
    // repo は空で返し、BIZ が必ず埋める
    pub line_cost_centi: String,
}

/// 仕入れの明細（`ri`・`rr`）を在庫に入れた日。動きと直に結ぶと、同じ商品の明細が 2 つある記録で行が増える
const ENTERED_ON: &str = "(SELECT m.business_date FROM inventory_movements m
              WHERE m.reference_type = 'receiving_record' AND m.reference_id = rr.id
                AND m.product_code = ri.product_code LIMIT 1)";

fn list_lines(conn: &DbConnection, sql: &str, month: &str) -> Result<Vec<MonthStockLine>, DbError> {
    let mut stmt = conn.prepare(sql)?;
    let lines = stmt
        .query_map([month], |row| {
            Ok(MonthStockLine {
                business_date: row.get(0)?,
                partner_name: row.get(1)?,
                product_name: row.get(2)?,
                stock_unit: parse_stock_unit(row.get(3)?)?,
                quantity: row.get(4)?,
                cost_price_centi: row.get(5)?,
                line_cost_centi: String::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(lines)
}

/// その月（`YYYY-MM`）に在庫に入れた、取り消していない入庫の明細
pub fn list_month_receiving_lines(
    conn: &DbConnection,
    month: &str,
) -> Result<Vec<MonthStockLine>, DbError> {
    list_lines(
        conn,
        &format!(
            "SELECT {ENTERED_ON} AS entered_on, COALESCE(w.name, s.name), p.name, p.stock_unit,
                    ri.quantity, ri.cost_price_centi
             FROM receiving_records rr
             JOIN receiving_items ri ON ri.receiving_record_id = rr.id
             JOIN products p ON p.product_code = ri.product_code
             LEFT JOIN wholesalers w ON w.id = rr.wholesaler_id
             LEFT JOIN suppliers s ON s.id = rr.supplier_id
             WHERE rr.canceled_at IS NULL AND substr(entered_on, 1, 7) = ?1
             ORDER BY entered_on, ri.id"
        ),
        month,
    )
}

/// その月（`YYYY-MM`）に捨てた、取り消していない廃棄の明細
pub fn list_month_disposal_lines(
    conn: &DbConnection,
    month: &str,
) -> Result<Vec<MonthStockLine>, DbError> {
    list_lines(
        conn,
        "SELECT r.disposal_date, NULL, p.name, p.stock_unit, i.quantity, i.cost_price_centi
         FROM disposal_records r
         JOIN disposal_items i ON i.disposal_record_id = r.id
         JOIN products p ON p.product_code = i.product_code
         WHERE r.canceled_at IS NULL AND substr(r.disposal_date, 1, 7) = ?1
         ORDER BY r.disposal_date, i.id",
        month,
    )
}
