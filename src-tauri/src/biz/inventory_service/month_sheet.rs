//! 月の仕入れと廃棄の紙（31-biz-inventory-service.md §12.6d）

use super::common::validate_business_date;
use crate::biz::unit_amount::{
    check_safe_integer, cost_line_centi, cost_total_yen, price_basis_quantity,
};
use crate::biz::BizError;
use crate::db::month_sheet_repo::{self, MonthStockLine};
use crate::db::DbConnection;

/// 月の仕入れと廃棄の紙
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct MonthStockSheet {
    pub receivings: Vec<MonthStockLine>,
    /// 仕入れの合計（円、税抜）
    pub receiving_total: i64,
    pub disposals: Vec<MonthStockLine>,
    /// 廃棄の合計（円、税抜）
    pub disposal_total: i64,
}

/// 行の金額を埋めて、合計（円）を返す（SPEC-UNIT-D6）
fn fill_amounts(lines: &mut [MonthStockLine]) -> Result<i64, BizError> {
    let mut centis = Vec::with_capacity(lines.len());
    for line in lines {
        let centi = cost_line_centi(
            i128::from(line.cost_price_centi),
            line.quantity,
            price_basis_quantity(line.stock_unit),
            &line.product_name,
        )?;
        line.line_cost_centi = centi.to_string();
        centis.push(centi);
    }
    check_safe_integer(i128::from(cost_total_yen(&centis)?), "合計金額")
}

/// 月（`YYYY-MM`）の、取り消していない入庫と廃棄の明細と合計を返す
///
/// 31-biz-inventory-service.md §12.6d
pub fn get_month_stock_sheet(
    conn: &DbConnection,
    month: &str,
) -> Result<MonthStockSheet, BizError> {
    validate_business_date(&format!("{month}-01"))?;
    let mut receivings = month_sheet_repo::list_month_receiving_lines(conn, month)?;
    let mut disposals = month_sheet_repo::list_month_disposal_lines(conn, month)?;
    Ok(MonthStockSheet {
        receiving_total: fill_amounts(&mut receivings)?,
        disposal_total: fill_amounts(&mut disposals)?,
        receivings,
        disposals,
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::biz::inventory_service::{
        cancel_inventory_record, create_disposal, create_receiving, ReferenceType,
    };
    use serde_json::json;

    type Row = (String, Option<String>, String, i64, i64, String);

    fn items(items: &[(&str, i64, i64)]) -> serde_json::Value {
        items
            .iter()
            .map(|(code, quantity, cost)| {
                json!({ "product_code": code, "quantity": quantity, "cost_price_centi": cost })
            })
            .collect()
    }

    fn receive(
        conn: &mut DbConnection,
        date: &str,
        supplier_id: Option<i64>,
        wholesaler_id: Option<i64>,
        lines: &[(&str, i64, i64)],
    ) -> i64 {
        let request = serde_json::from_value(json!({
            "idempotency_key": format!("r-{date}"), "receiving_date": date,
            "supplier_id": supplier_id, "wholesaler_id": wholesaler_id, "note": null,
            "count_answers": [], "items": items(lines),
        }))
        .unwrap();
        create_receiving(conn, request).unwrap().record_id
    }

    fn dispose(conn: &mut DbConnection, key: &str, date: &str, lines: &[(&str, i64, i64)]) -> i64 {
        let request = serde_json::from_value(json!({
            "idempotency_key": key, "disposal_date": date, "items": items(lines),
        }))
        .unwrap();
        create_disposal(conn, request).unwrap().record_id
    }

    fn rows(lines: Vec<MonthStockLine>) -> Vec<Row> {
        lines
            .into_iter()
            .map(|line| {
                (
                    line.business_date,
                    line.partner_name,
                    line.product_name,
                    line.quantity,
                    line.cost_price_centi,
                    line.line_cost_centi,
                )
            })
            .collect()
    }

    fn row(date: &str, partner: Option<&str>, name: &str, line: (i64, i64), centi: &str) -> Row {
        let partner = partner.map(str::to_string);
        (
            date.into(),
            partner,
            name.into(),
            line.0,
            line.1,
            centi.into(),
        )
    }

    #[test]
    fn test_get_month_stock_sheet_req201_req204_lines_and_totals() {
        // REQ-201 / REQ-204 / 31 §12.6d / SPEC-UNIT-D6（Test Plan T1）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 10);
        create_test_product_with_unit(&conn, "B", 1000, "m");
        create_test_product(&conn, "C", 0);
        conn.execute_batch(
            "UPDATE products SET name = product_code;
             INSERT INTO suppliers (id, name, created_at) VALUES (900, 'メーカー', 'x');
             INSERT INTO wholesalers (id, name, created_at) VALUES (901, '問屋', 'x');",
        )
        .unwrap();
        let (maker, wholesaler) = (Some(900), Some(901));

        receive(
            &mut conn,
            "2026-12-31",
            maker,
            None,
            &[("C", 1, 46), ("C", 1, 100)],
        );
        receive(
            &mut conn,
            "2026-12-01",
            maker,
            wholesaler,
            &[("B", 153, 38_500), ("A", 3, 8_333)],
        );
        receive(&mut conn, "2026-11-30", None, None, &[("A", 9, 100)]);
        receive(&mut conn, "2027-01-01", None, None, &[("A", 9, 100)]);
        let mixed = receive(
            &mut conn,
            "2027-01-04",
            None,
            None,
            &[("A", 1, 100), ("C", 2, 50)],
        );
        conn.execute(
            "UPDATE inventory_movements SET business_date = '2026-12-30'
             WHERE reference_type = 'receiving_record' AND reference_id = ?1 AND product_code = 'C'",
            [mixed],
        )
        .unwrap();
        let canceled = receive(&mut conn, "2026-12-05", None, None, &[("A", 7, 100)]);
        cancel_inventory_record(&mut conn, ReferenceType::ReceivingRecord, canceled).unwrap();
        dispose(
            &mut conn,
            "d1",
            "2026-12-20",
            &[("A", 2, 8_333), ("B", 7, 38_500)],
        );
        dispose(&mut conn, "d2", "2026-11-30", &[("A", 1, 100)]);
        let canceled = dispose(&mut conn, "d3", "2026-12-20", &[("A", 1, 100)]);
        cancel_inventory_record(&mut conn, ReferenceType::DisposalRecord, canceled).unwrap();
        // 前の日の廃棄を後から記録しても、紙では日付の順に並ぶ
        dispose(&mut conn, "d4", "2026-12-19", &[("A", 1, 100)]);
        // 後で原価を変えても、廃番にしても、前の月の行と金額は変わらない。廃番は B だけにして、現役の商品の原価の誤りも見つける
        conn.execute(
            "UPDATE products
             SET cost_price_centi = 99900, is_discontinued = (product_code = 'B')",
            [],
        )
        .unwrap();

        let sheet = get_month_stock_sheet(&conn, "2026-12").unwrap();
        assert_eq!(sheet.receivings[0].stock_unit.as_str(), "m");
        assert_eq!(
            rows(sheet.receivings),
            [
                row("2026-12-01", Some("問屋"), "B", (153, 38_500), "58905"),
                row("2026-12-01", Some("問屋"), "A", (3, 8_333), "24999"),
                row("2026-12-30", None, "C", (2, 50), "100"),
                row("2026-12-31", Some("メーカー"), "C", (1, 46), "46"),
                row("2026-12-31", Some("メーカー"), "C", (1, 100), "100"),
            ]
        );
        assert_eq!(sheet.receiving_total, 842);
        assert_eq!(
            rows(sheet.disposals),
            [
                row("2026-12-19", None, "A", (1, 100), "100"),
                row("2026-12-20", None, "A", (2, 8_333), "16666"),
                row("2026-12-20", None, "B", (7, 38_500), "2695"),
            ]
        );
        assert_eq!(sheet.disposal_total, 195);

        let january = get_month_stock_sheet(&conn, "2027-01").unwrap();
        assert_eq!(
            rows(january.receivings),
            [
                row("2027-01-01", None, "A", (9, 100), "900"),
                row("2027-01-04", None, "A", (1, 100), "100"),
            ]
        );
        let empty = get_month_stock_sheet(&conn, "2020-02").unwrap();
        assert!(empty.receivings.is_empty() && empty.disposals.is_empty());
        assert_eq!((empty.receiving_total, empty.disposal_total), (0, 0));
    }

    #[test]
    fn test_get_month_stock_sheet_req201_req204_rejects_invalid_month() {
        // REQ-201 / REQ-204 / 31 §12.6d（Test Plan T2）
        let (_dir, conn) = setup_test_db();
        for month in ["2026-13", "2026-1", "2026/12", "", "abcé-1", "2026-12-01"] {
            let result = get_month_stock_sheet(&conn, month);
            assert!(
                matches!(result, Err(BizError::ValidationFailed(_))),
                "{month}: {result:?}"
            );
        }
    }
}
