//! 商品 CSV の各行を、店の商品と並べて読む（30 §4.8.1）。DB は変えない。
use super::*;
use crate::biz::jan_code::{self, JanCodeValidationError};
use std::collections::{HashMap, HashSet};

/// 店の商品と並べる、CSV の 1 行
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ProductCsvRow {
    pub line_no: usize,
    pub name: String,
    pub jan_code: Option<String>,
    pub department_id: i64,
    /// 空欄は null（0 にしない）
    pub selling_price: Option<i64>,
    pub cost_price_centi: i64,
    pub tax_rate: ProductTaxRate,
    pub stock_unit: ProductStockUnit,
    pub initial_stock: Option<i64>,
    pub maker_code: Option<String>,
    pub supplier_id: Option<i64>,
    /// この行と同じと決まった店の商品
    pub same: Option<String>,
    /// 同じ商品かを聞く相手。`same` も `near` も無い行は新しい商品
    pub near: Vec<String>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
pub struct ProductCsvPreview {
    pub rows: Vec<ProductCsvRow>,
    /// `same` と `near` が指す店の商品（1 商品 1 回）
    pub shop: Vec<ProductWithRelations>,
    pub error_rows: Vec<ImportErrorRow>,
}

/// 品名を比べる形: 空白を除き、全角の英数と記号（`￥` を含む）を半角にし、英字を小文字にする
// ponytail: 半角カナと濁点の合成はそろえない。店の CSV で候補が漏れたら NFKC の crate を入れる
fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '￥' => '¥',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn preview_product_csv(
    conn: &DbConnection,
    file_bytes: &[u8],
) -> Result<ProductCsvPreview, BizError> {
    let parsed = parse_import_file(file_bytes)?;
    let dept_ids: HashSet<i64> = product_repo::list_departments(conn)?
        .iter()
        .map(|department| department.id)
        .collect();
    let supplier_ids: HashSet<i64> = product_repo::list_suppliers(conn)?
        .iter()
        .map(|supplier| supplier.id)
        .collect();
    let mut shop: Vec<(String, ProductWithRelations)> = product_repo::list_with_relations(conn)?
        .into_iter()
        .map(|found| (name_key(&found.product.name), found))
        .collect();

    let mut rows = Vec::new();
    let mut error_rows: Vec<ImportErrorRow> = parsed
        .parse_errors
        .iter()
        .map(|error| ImportErrorRow {
            line_no: error.line_no,
            raw_data: HashMap::new(),
            errors: vec![error.error_message.clone()],
        })
        .collect();

    for row in &parsed.rows {
        let mut errors = Vec::new();
        let cells = read_main_cells(row, &dept_ids, true, &mut errors);
        let jan = instore_csv::field(row, instore_csv::COL_JAN);
        let code = instore_csv::field(row, instore_csv::COL_INSTORE);
        if !jan.is_empty() {
            match jan_code::validate(jan) {
                Ok(()) => {}
                Err(JanCodeValidationError::InvalidLengthOrCharacters) => {
                    errors.push(format!("JANコードが8桁か13桁の数字ではありません: {jan}"))
                }
                Err(JanCodeValidationError::InvalidCheckDigit) => {
                    errors.push(format!("JANコードの最後の桁が合いません: {jan}"));
                }
            }
        }
        let supplier_id = read_supplier_cell(row, &supplier_ids, &mut errors);

        let name = name_key(&cells.name);
        let mut near: Vec<&(String, ProductWithRelations)> = shop
            .iter()
            .filter(|(shop_name, found)| {
                let own_code = found.product.instore_code.as_deref();
                if !code.is_empty() {
                    own_code == Some(code)
                } else if !jan.is_empty() {
                    found.product.jan_code.as_deref() == Some(jan) || own_code == Some(jan)
                } else {
                    shop_name.starts_with(&name) || name.starts_with(shop_name)
                }
            })
            .collect();
        if !code.is_empty() && near.is_empty() {
            errors.push(format!("店内コード {code} の商品が店にありません"));
        }
        if !errors.is_empty() {
            error_rows.push(ImportErrorRow {
                line_no: row.line_no,
                raw_data: row.fields.clone(),
                errors,
            });
            continue;
        }

        // 品名も同じか、店内コードが当たった商品が 1 つだけなら、同じ商品とする。ほかは聞く
        let mut sure = near.iter().filter(|(shop_name, found)| {
            let own_code = found.product.instore_code.as_deref();
            *shop_name == name || own_code.is_some_and(|own| own == code || own == jan)
        });
        let same = match (sure.next(), sure.next()) {
            (Some((_, found)), None) => Some(found.product.product_code.clone()),
            _ => None,
        };
        if same.is_some() {
            near.clear();
        }
        let optional = |value: &str| (!value.is_empty()).then(|| value.to_string());
        rows.push(ProductCsvRow {
            line_no: row.line_no,
            name: cells.name,
            jan_code: optional(jan),
            department_id: cells.department_id.unwrap(),
            selling_price: cells.selling_price,
            cost_price_centi: cells.cost_price_centi.unwrap(),
            tax_rate: cells.tax_rate.unwrap(),
            stock_unit: cells.unit.unwrap_or(ProductStockUnit::Pcs),
            initial_stock: cells.initial_stock,
            maker_code: optional(instore_csv::field(row, "メーカー品番")),
            supplier_id,
            same,
            near: near
                .iter()
                .map(|(_, found)| found.product.product_code.clone())
                .collect(),
        });
    }

    error_rows.sort_by_key(|row| row.line_no);
    let shown: HashSet<&String> = rows
        .iter()
        .flat_map(|row| row.same.iter().chain(&row.near))
        .collect();
    shop.retain(|(_, found)| shown.contains(&found.product.product_code));
    Ok(ProductCsvPreview {
        rows,
        shop: shop.into_iter().map(|(_, found)| found).collect(),
        error_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::product_service::tests::{instore, jan, make_csv, seed_jan_product};
    use crate::db::init_database;

    const HEADER: &str =
        "商品コード,商品名,部門ID,売価,原価,税率,JANコード,店内コード,取引先ID,初期在庫";

    fn shop() -> DbConnection {
        let conn = init_database(":memory:").unwrap();
        let (a, b, d) = (jan(1), jan(2), jan(4));
        for (key, number, name) in [
            ("K-A", Some(&a), "ＡＢ糸 赤"),
            ("K-B1", Some(&b), "毛糸 赤"),
            ("K-B2", Some(&b), "毛糸 青"),
            ("K-5", None, "かぎ針 5号"),
            ("K-6", None, "かぎ針 6号"),
            ("K-D1", Some(&d), "ボタン"),
            ("K-D2", Some(&d), "ボタン"),
            ("K-Y", None, "¥玉"),
            ("K-Z", None, "はさみ"),
        ] {
            seed_jan_product(&conn, key, number.map(String::as_str));
            conn.execute(
                "UPDATE products SET name = ?2 WHERE product_code = ?1",
                [key, name],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE products SET instore_code = ?1 WHERE product_code = 'K-5'",
            [instore(1, 5, 1)],
        )
        .unwrap();
        conn.execute(
            "UPDATE products SET is_discontinued = 1 WHERE product_code = 'K-6'",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn test_preview_product_csv_req104_places_each_row_beside_shop_products() {
        // REQ-104 / BIZ-01-D15
        let conn = shop();
        let (a, b, c, d) = (jan(1), jan(2), jan(3), jan(4));
        let code = instore(1, 5, 1);
        let csv = make_csv(
            HEADER,
            &[
                &format!(",AB糸 青,1,520,300,10,{a},,,"),
                &format!(",毛糸　赤,1,520,300,10,{b},,,"),
                &format!(",毛糸 緑,1,520,300,10,{b},,,"),
                &format!(",別の名前,1,520,300,10,,{code},,"),
                &format!(",別の名前,1,520,300,10,{code},,,"),
                ",かぎ針,1,,300,10,,,,",
                ",かぎ針 ６号,1,600,300,10,,,,",
                &format!(",かぎ針,1,600,300,10,{c},,,"),
                "K-A,丸ゴム,1,600,300,10,,,,3",
                &format!(",ボタン,1,600,300,10,{d},,,"),
                ",ab糸赤,1,600,300,10,,,,",
                ",かぎ針 5号 竹,1,600,300,10,,,,",
                &format!(",AB糸 赤,1,600,300,10,{a},{code},,"),
                ",￥玉,1,600,300,10,,,,",
            ],
        );
        let preview = preview_product_csv(&conn, &csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let found: Vec<_> = preview
            .rows
            .iter()
            .map(|row| (row.line_no, row.same.as_deref(), row.near.join(" ")))
            .collect();
        let expected = [
            (2, None, "K-A"),
            (3, Some("K-B1"), ""),
            (4, None, "K-B1 K-B2"),
            (5, Some("K-5"), ""),
            (6, Some("K-5"), ""),
            (7, None, "K-5 K-6"),
            (8, Some("K-6"), ""),
            (9, None, ""),
            (10, None, ""),
            // 品名も番号も同じ商品が 2 つあれば、どちらかを聞く
            (11, None, "K-D1 K-D2"),
            (12, Some("K-A"), ""),
            (13, None, "K-5"),
            (14, Some("K-5"), ""),
            (15, Some("K-Y"), ""),
        ];
        assert_eq!(found, expected.map(|(l, s, n)| (l, s, n.to_string())));
        assert_eq!(preview.rows[0].selling_price, Some(520));
        assert_eq!(preview.rows[5].selling_price, None);
        assert_eq!(preview.rows[8].initial_stock, Some(3));
        assert_eq!(preview.rows[8].stock_unit, ProductStockUnit::Pcs);
        // 何行が指しても 1 商品 1 回。どの行も指さない商品は入れない
        let mut shown: Vec<_> = preview
            .shop
            .iter()
            .map(|found| found.product.product_code.as_str())
            .collect();
        shown.sort();
        assert_eq!(
            shown,
            ["K-5", "K-6", "K-A", "K-B1", "K-B2", "K-D1", "K-D2", "K-Y"]
        );
    }

    #[test]
    fn test_preview_product_csv_req104_returns_every_cell() {
        // REQ-104 / BIZ-01-D15: どの欄も既定でない値にして、手で書いた期待値と比べる
        let conn = shop();
        let maker = product_repo::find_or_create_supplier(&conn, "取引先", None)
            .unwrap()
            .id;
        let csv = make_csv(
            "商品コード,商品名,部門ID,売価,原価,税率,在庫単位,初期在庫,JANコード,メーカー品番,取引先ID",
            &[
                ",布,2,520,不明,8,m,1.5,,M-1,",
                &format!(",布,2,520,83.33,8,m,1.5,{},M-1,{maker}", jan(3)),
                "短い行",
            ],
        );
        let preview = preview_product_csv(&conn, &csv).unwrap();
        assert_eq!(
            serde_json::to_value(&preview.rows).unwrap(),
            serde_json::json!([{
                "line_no": 3, "name": "布", "jan_code": jan(3), "department_id": 2,
                "selling_price": 520, "cost_price_centi": 8333, "tax_rate": "8",
                "stock_unit": "m", "initial_stock": 150, "maker_code": "M-1",
                "supplier_id": maker, "same": null, "near": [],
            }])
        );
        let stopped: Vec<_> = preview.error_rows.iter().map(|row| row.line_no).collect();
        assert_eq!(stopped, [2, 4]);
        assert_eq!(preview.error_rows[0].raw_data["原価"], "不明");
    }

    #[test]
    fn test_preview_product_csv_req104_stops_misread_rows() {
        // REQ-104 / BIZ-01-D15: 誤りを 1 行に 1 つずつ置く
        let conn = shop();
        let good = jan(9);
        let last = good[12..].parse::<u8>().unwrap();
        let bad = format!("{}{}", &good[..12], (last + 1) % 10);
        let code = instore(1, 99, 1);
        let with_jan = |jan: &str| format!(",糸,1,500,300,10,{jan},,,");
        let cases = [
            (with_jan("4.90123E+12"), "JANコードが8桁か13桁"),
            (with_jan("1234567"), "JANコードが8桁か13桁"),
            (with_jan("123456789012"), "JANコードが8桁か13桁"),
            (
                with_jan("４９０１２３４５６７８９４"),
                "JANコードが8桁か13桁",
            ),
            (with_jan(&bad), "JANコードの最後の桁"),
            (with_jan("01234566"), "JANコードの最後の桁"),
            (",糸,1,約500,300,10,,,,".into(), "売価が不正です"),
            (",糸,1,500,不明,10,,,,".into(), "原価は0以上"),
            (",糸,1,500,300,10,,,,約10".into(), "初期在庫の値が不正です"),
            (format!(",糸,1,500,300,10,,{code},,"), "店内コード"),
            (",糸,999,500,300,10,,,,".into(), "部門ID 999"),
            (",糸,1,500,300,10,,,99,".into(), "取引先ID 99"),
        ];
        let (good, short) = (with_jan(&good), with_jan("01234565"));
        let mut lines: Vec<&str> = cases.iter().map(|(line, _)| line.as_str()).collect();
        lines.extend([good.as_str(), short.as_str()]);
        let preview = preview_product_csv(&conn, &make_csv(HEADER, &lines)).unwrap();
        let read: Vec<_> = preview.rows.iter().map(|row| row.line_no).collect();
        assert_eq!(read, [14, 15]);
        assert_eq!(preview.error_rows.len(), cases.len());
        for (i, (row, (_, start))) in preview.error_rows.iter().zip(&cases).enumerate() {
            assert_eq!((row.line_no, row.errors.len()), (i + 2, 1), "{row:?}");
            assert!(row.errors[0].starts_with(start), "{}", row.errors[0]);
        }
    }
}
