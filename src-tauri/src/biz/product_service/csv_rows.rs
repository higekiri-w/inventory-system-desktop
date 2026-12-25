//! 商品 CSV の各行を、店の商品と並べて読む（30 §4.8.1）。DB は変えない。
use super::*;
use crate::biz::jan_code::{self, JanCodeValidationError};
use crate::io::product_csv_importer::ParsedRow;
use std::collections::{HashMap, HashSet};

const COL_JAN: &str = "JANコード";
const COL_INSTORE: &str = "店内コード";

/// CSV の行の欄の値（列なしと空欄は同じ空文字）
pub(super) fn field<'a>(row: &'a ParsedRow, column: &str) -> &'a str {
    row.fields
        .get(column)
        .map(String::as_str)
        .unwrap_or_default()
}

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
        let cells = read_main_cells(row, &dept_ids, &mut errors);
        let jan = field(row, COL_JAN);
        let code = field(row, COL_INSTORE);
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
            maker_code: optional(field(row, "メーカー品番")),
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

    const UNIT_HEADER: &str = "商品名,部門ID,売価,原価,税率,在庫単位,初期在庫";

    /// `在庫単位,初期在庫` の組を 1 行ずつの CSV にして読む
    fn read_units(cells: &[&str]) -> ProductCsvPreview {
        let lines: Vec<String> = cells
            .iter()
            .map(|cell| format!("合成の商品,1,500,300,10,{cell}"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let conn = init_database(":memory:").unwrap();
        preview_product_csv(&conn, &make_csv(UNIT_HEADER, &lines)).unwrap()
    }

    fn errors(preview: &ProductCsvPreview) -> Vec<Vec<&str>> {
        preview
            .error_rows
            .iter()
            .map(|row| row.errors.iter().map(String::as_str).collect())
            .collect()
    }

    #[test]
    fn test_import_req104_reports_every_bad_cell_in_column_order() {
        // REQ-104: 1 行に誤りがいくつあっても、欄の順に全部の理由を返す
        let conn = init_database(":memory:").unwrap();
        let csv = make_csv(
            "商品名,部門ID,売価,原価,税率,在庫単位,初期在庫,JANコード,取引先ID",
            &[
                ",x,約,不明,5,箱入り,x,123,x",
                "商品,999,-1,-1,10,pcs,約10,,99",
            ],
        );
        let preview = preview_product_csv(&conn, &csv).unwrap();
        assert_eq!(
            errors(&preview),
            [
                vec![
                    "商品名が空です",
                    "部門IDが不正です",
                    "売価が不正です",
                    "原価は0以上で、小数は2桁までで入力してください",
                    "税率は '10', '8', '0' のいずれかで入力してください",
                    "在庫単位が正しくありません: 箱入り",
                    "JANコードが8桁か13桁の数字ではありません: 123",
                    "取引先IDの値が不正です: 'x'",
                ],
                vec![
                    "部門ID 999 が存在しません",
                    "売価は0以上で入力してください",
                    "原価は0以上で入力してください",
                    "初期在庫の値が不正です: '約10'",
                    "取引先ID 99 が存在しません",
                ],
            ]
        );
    }

    #[test]
    fn test_preview_import_req104_missing_headers() {
        // REQ-104: 必須列の不足と大きさの上限は、CMD を通さなくても断る。任意の列は無くてよい
        let conn = init_database(":memory:").unwrap();
        let read = |bytes: &[u8]| preview_product_csv(&conn, bytes);
        for (header, missing) in [
            ("商品名", "部門ID, 売価, 原価, 税率"),
            ("商品コード,部門ID,売価,原価,税率", "商品名"),
        ] {
            let error = read(&make_csv(header, &[])).unwrap_err();
            assert!(
                matches!(&error, BizError::ImportError(message)
                    if *message == format!("必須列が不足しています: {missing}")),
                "{error:?}"
            );
        }
        let oversize = vec![0; crate::constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1];
        assert!(matches!(
            read(&oversize),
            Err(BizError::ImportError(message))
                if message == "ファイルサイズが上限（20MB）を超えています"
        ));

        let minimum = make_csv("商品名,部門ID,売価,原価,税率", &["糸,1,500,300,10"]);
        assert_eq!(
            serde_json::to_value(read(&minimum).unwrap().rows).unwrap(),
            serde_json::json!([{
                "line_no": 2, "name": "糸", "jan_code": null, "department_id": 1,
                "selling_price": 500, "cost_price_centi": 30000, "tax_rate": "10",
                "stock_unit": "pcs", "initial_stock": null, "maker_code": null,
                "supplier_id": null, "same": null, "near": [],
            }])
        );
    }

    #[test]
    fn test_import_req104_stock_unit_accepts_ten_codes_and_words() {
        // REQ-104 / SPEC-UNIT-D10・D-128 / Matrix U4: 10 個の code と語は通り、外した巻・cm は直し方を添えた行の error
        let ten = [
            "pcs,",
            "個,",
            "sheet,",
            "枚,",
            "hon,",
            "本,",
            "bag,",
            "袋,",
            "box,",
            "箱,",
            "kumi,",
            "組,",
            "set,",
            "セット,",
            "ball,",
            "玉,",
            "cho,",
            "丁,",
            "m,",
        ];
        let preview = read_units(&ten);
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert_eq!(preview.rows.len(), ten.len());

        assert_eq!(
            errors(&read_units(&["cm,130", "巻,3", "roll,3", "kg,3"])),
            [
                ["在庫単位が正しくありません: cm（長さは m で入れてください。初期在庫も m の数〈cm の数を 100 で割る〉にしてください）"],
                ["在庫単位が正しくありません: 巻（巻で数える商品は 個 で入れてください。数は変わりません）"],
                ["在庫単位が正しくありません: roll（巻で数える商品は 個 で入れてください。数は変わりません）"],
                ["在庫単位が正しくありません: kg"],
            ]
        );
    }

    #[test]
    fn test_preview_import_req104_stock_unit_code_and_label_normalized() {
        // REQ-104 / SPEC-UNIT-D10 / BIZ-01-D8（X12）: code か表示の語を code に正規化する。空は個
        let units = |cells: &[&str]| -> Vec<&'static str> {
            read_units(cells)
                .rows
                .iter()
                .map(|row| row.stock_unit.as_str())
                .collect()
        };
        assert_eq!(
            units(&["玉,", " m ,", "pcs,", "セット,", ","]),
            ["ball", "m", "pcs", "set", "pcs"]
        );
        for (code, label) in [
            ("pcs", "個"),
            ("sheet", "枚"),
            ("hon", "本"),
            ("bag", "袋"),
            ("box", "箱"),
            ("kumi", "組"),
            ("set", "セット"),
            ("ball", "玉"),
            ("cho", "丁"),
            ("m", "m"),
        ] {
            assert_eq!(
                units(&[&format!("{code},"), &format!("{label},")]),
                [code, code]
            );
        }
    }

    #[test]
    fn test_preview_import_req104_initial_stock_in_meters_for_m_rows() {
        // REQ-104 / SPEC-UNIT-D3 / BIZ-01-D8（X3）: m の行だけ初期在庫を m の数として cm にする
        let accepted = [
            ("m,25", 2500),
            ("m,26.15", 2615),
            ("m,0", 0),
            ("m,0.05", 5),
            ("m,1.15", 115), // f64 で掛けると 114
            ("m,9999999.99", 999_999_999),
            ("pcs,25", 25),
            (",25", 25),
            ("pcs,999999999", 999_999_999),
            ("pcs,0", 0),
        ];
        let preview = read_units(&accepted.map(|(cell, _)| cell));
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        let stocks: Vec<_> = preview.rows.iter().map(|row| row.initial_stock).collect();
        assert_eq!(stocks, accepted.map(|(_, stock)| Some(stock)));

        let rejected = [
            ("m,10000000", "在庫数が大きすぎます"),
            ("m,25.155", "初期在庫の値が不正です: '25.155'"),
            ("m,-1", "初期在庫の値が不正です: '-1'"),
            ("m,1e2", "初期在庫の値が不正です: '1e2'"),
            ("m,.5", "初期在庫の値が不正です: '.5'"),
            ("m,1.", "初期在庫の値が不正です: '1.'"),
            ("pcs,25.5", "初期在庫の値が不正です: '25.5'"),
            (",25.5", "初期在庫の値が不正です: '25.5'"),
            ("pcs,-1", "初期在庫の値が不正です: '-1'"),
            ("pcs,1000000000", "在庫数が大きすぎます"),
        ];
        let mut cells = rejected.map(|(cell, _)| cell).to_vec();
        cells.push("pcs,3");
        let preview = read_units(&cells);
        assert_eq!(preview.rows.len(), 1, "ほかの行は読める");
        assert_eq!(errors(&preview), rejected.map(|(_, message)| [message]));
    }

    #[test]
    fn test_import_req104_cost_column_parses_two_decimals() {
        // REQ-104 / SPEC-UNIT-D5・D10 / Y2 / Matrix C7: 原価は小数 2 桁までの円を浮動小数を通さず 1/100 円にする
        let accepted = [
            ("83.33", 8333),
            ("1000", 100_000),
            ("0", 0),
            ("0.5", 50),
            ("0.29", 29), // f64 で掛けると 28
            ("999999.99", 99_999_999),
        ];
        let format_error = "原価は0以上で、小数は2桁までで入力してください";
        let rejected = [
            ("83.333", format_error),
            ("1e3", format_error),
            ("+5", format_error),
            (".5", format_error),
            ("5.", format_error),
            ("", format_error),
            ("-1", "原価は0以上で入力してください"),
            ("-0", "原価は0以上で入力してください"),
            ("1000000", "原価が大きすぎます"),
            ("99999999999999999999", "原価が大きすぎます"),
        ];
        let lines: Vec<String> = accepted
            .iter()
            .map(|(cost, _)| cost)
            .chain(rejected.iter().map(|(cost, _)| cost))
            .map(|cost| format!("合成の商品,1,500,{cost},10"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let conn = init_database(":memory:").unwrap();
        let csv = make_csv("商品名,部門ID,売価,原価,税率", &lines);
        let preview = preview_product_csv(&conn, &csv).unwrap();
        let costs: Vec<_> = preview
            .rows
            .iter()
            .map(|row| row.cost_price_centi)
            .collect();
        assert_eq!(costs, accepted.map(|(_, centi)| centi));
        assert_eq!(errors(&preview), rejected.map(|(_, message)| [message]));
    }

    #[test]
    fn test_import_req104_price_limits_in_preview_and_commit() {
        // REQ-104 / 共通規則 (a)（X5・X6）/ BIZ-01-D8 / Matrix C3: 売価は 0 以上 999999、原価は 0 以上 999999.99 円
        let mut conn = init_database(":memory:").unwrap();
        let csv = make_csv(
            "商品名,部門ID,売価,原価,税率",
            &[
                "上限の端,1,999999,999999.99,10",
                "売価が外,1,1000000,300,10",
                "売価が負,1,-100,300,10",
                "原価が外,1,500,1000000,10",
            ],
        );
        let preview = preview_product_csv(&conn, &csv).unwrap();
        assert_eq!(preview.rows.len(), 1);
        assert_eq!(
            errors(&preview),
            [
                ["売価が大きすぎます"],
                ["売価は0以上で入力してください"],
                ["原価が大きすぎます"],
            ]
        );

        // 登録は、読んだ値を信じずに同じ範囲で確かめ、1 行でも外れれば何も書かない
        let mut request = batch::tests::example(None);
        for (selling_price, cost_price_centi, message) in [
            (1_000_000, 300, "売価が大きすぎます"),
            (500, 100_000_000, "原価が大きすぎます"),
            (-1, 300, "売価は0以上で入力してください"),
            (500, -1, "原価は0以上で入力してください"),
        ] {
            request.rows[1].selling_price = selling_price;
            request.rows[1].cost_price_centi = cost_price_centi;
            let error = batch::create_product_batch(&mut conn, request.clone()).unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
            let count = |table: &str| -> i64 {
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
            };
            assert_eq!([count("products"), count("inventory_movements")], [0, 0]);
        }
        request.rows[1].selling_price = preview.rows[0].selling_price.unwrap();
        request.rows[1].cost_price_centi = preview.rows[0].cost_price_centi;
        let saved = batch::create_product_batch(&mut conn, request).unwrap();
        let product = get_product(&conn, &saved.rows[1].product_code)
            .unwrap()
            .product;
        assert_eq!(
            (product.selling_price, product.cost_price_centi),
            (999_999, 99_999_999)
        );
    }

    #[test]
    fn test_csv_prepare_req104_rejects_duplicate_column() {
        // REQ-104 / BIZ-01-D8: 同じ名の列と、名前の無い列の値は、file ごと断る
        let conn = init_database(":memory:").unwrap();
        let read =
            |header: &str, line: &str| preview_product_csv(&conn, &make_csv(header, &[line]));
        let header = "商品名,部門ID,売価,原価,税率,JANコード";
        let error = read(&format!("{header},売価"), "合成の品,1,1200,300,10,,500").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("「売価」が 3 列目と 7 列目にあります"),
            "{error}"
        );
        let unnamed = format!("{header},,");
        let error = read(&unnamed, "合成の品,1,1200,300,10,,合成メモ,").unwrap_err();
        assert!(error.to_string().contains("7 列目と 8 列目に、列の名前が無いまま値が入っています。列に名前を付けるか、要らない列を消してから読み直してください"), "{error}");
        // 名前も値も空の末尾の列は通す
        assert_eq!(
            read(&unnamed, "合成の品,1,1200,300,10,,,")
                .unwrap()
                .rows
                .len(),
            1
        );
    }

    #[test]
    fn test_csv_prepare_req104_shift_into_unnamed_columns_is_field_count_error() {
        // REQ-104: 列がずれた行は、名前の無い列に当てず、列の数の誤りとして止める
        let conn = init_database(":memory:").unwrap();
        let csv = make_csv(
            "商品名,部門ID,売価,原価,税率,JANコード,,",
            &[
                &format!("正常な品,1,500,300,10,{},,", jan(9)),
                &format!("ずれた,品,1,500,300,10,{},,", jan(10)),
            ],
        );
        let preview = preview_product_csv(&conn, &csv).unwrap();
        let read: Vec<_> = preview.rows.iter().map(|row| row.line_no).collect();
        assert_eq!(read, [2]);
        assert_eq!(preview.error_rows[0].line_no, 3);
        assert_eq!(
            errors(&preview),
            [["行3: フィールド数が不一致です（期待8, 実際9）"]]
        );
    }
}
