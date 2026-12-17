//! 行を分ける関数と、行を書く関数（32 §15.3 手順 4・§15.4 手順 3・5・6、D-188）。
//!
//! 番号を引くのは `instore_code::find_products_by_sales_number` だけ（`lookup`）。単独の preview・確定の TX の
//! 確かめ直し・SD の読取りと一括の確定は、どれも `classify_rows` で行を分け、確定は `write_row` で 1 行ずつ書く。
//! 次の lane（復元の後の在庫）は、この 3 つの中に判定を足す（packet の「次の lane との境」）。

use std::collections::{BTreeMap, HashMap};

use crate::biz::csv_import_service::{
    z004_moves_stock, CachedSettlement, CsvImportErrorType, ErrorRow, MatchedRow, RowAnswer,
    RowCandidates, UnresolvedRow,
};
use crate::biz::instore_code::{self, NumberCandidate, SalesNumberLookup};
use crate::biz::unit_amount::{stock_unit_kind, StockUnitKind};
use crate::biz::BizError;
use crate::constants;
use crate::db::inventory_repo::{self, MovementType, NewMovement, ReferenceType};
use crate::db::product_repo::{self, Product};
use crate::db::sales_repo::{self, NewSaleRecord};
use crate::db::{return_repo, DbConnection};
use crate::io::z004_parser::ParsedRow;

/// 番号を引いて候補の形にする（30 §4.3。割当の合わない番号は元JAN の検索で救済しない）
pub(crate) fn lookup(conn: &DbConnection, number: &str) -> Result<RowCandidates, BizError> {
    Ok(
        match instore_code::find_products_by_sales_number(conn, number)? {
            SalesNumberLookup::Products(products) => {
                RowCandidates::Products(products.iter().map(NumberCandidate::from).collect())
            }
            SalesNumberLookup::Refused(refusal) => RowCandidates::Refused(refusal),
        },
    )
}

/// 読んだ全部の行の番号を引く（preview と SD の読取り。0 個 0 円の行も、確定の確かめ直しのために残す）
pub(crate) fn lookup_rows(
    conn: &DbConnection,
    parsed: &[ParsedRow],
) -> Result<Vec<MatchedRow>, BizError> {
    parsed
        .iter()
        .map(|row| {
            Ok(MatchedRow {
                line_no: row.line_no,
                normalized_jan: row.normalized_jan.clone(),
                name: row.name.clone(),
                quantity: row.quantity,
                amount: row.amount,
                candidates: lookup(conn, &row.normalized_jan)?,
            })
        })
        .collect()
}

/// 相殺の疑いを調べる返品日の範囲（両端を含む。32 §15.3 手順 4b）。`from` が None なら今回の精算日以前の全部
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OffsetWindow {
    pub from: Option<String>,
    pub to: String,
}

/// 範囲の下の端は前の締めの精算日。前の締めは、有効な取込みと `planned`（同じ SD で先に確定する予定の精算。
/// 37 §37.9）のうち、精算回数が今回より小さくて最も大きいもの
pub(crate) fn offset_window(
    conn: &DbConnection,
    settlement_no: i64,
    settlement_date: &str,
    planned: &[(i64, String)],
) -> Result<OffsetWindow, BizError> {
    let active = sales_repo::list_active_settlements(conn)?;
    let from = active
        .into_iter()
        .map(|row| (row.settlement_no, row.settlement_date))
        .chain(planned.iter().cloned())
        .filter(|(no, _)| *no < settlement_no)
        .max_by_key(|(no, _)| *no)
        .map(|(_, date)| date);
    Ok(OffsetWindow {
        from,
        to: settlement_date.to_string(),
    })
}

/// 1 行の分け方（packet の「行の分け方」の表）
#[derive(Debug, Clone)]
pub(crate) enum RowClass {
    /// 品に付いた行（`quantity` はその品の単位で換えた在庫の数量。売上帳票視点）
    Attached { product: Product, quantity: i64 },
    /// 選ぶ行（候補が 2 品以上で、数量か金額が 0 でない）
    Unresolved(Vec<NumberCandidate>),
    /// 行エラー 1 件
    Error(ErrorRow),
    /// 何も書かない
    Excluded,
}

fn error_row(row: &MatchedRow, error_type: CsvImportErrorType, message: String) -> ErrorRow {
    ErrorRow {
        line_no: row.line_no,
        normalized_jan: Some(row.normalized_jan.clone()),
        name: row.name.clone(),
        raw_quantity: row.quantity.to_string(),
        raw_amount: row.amount.to_string(),
        error_type,
        error_message: message,
    }
}

fn answers_changed() -> BizError {
    BizError::PreviewChanged {
        cause: "選ぶ行の答えが、読み込んだ時の行と合いません。",
        fix: "ファイルを選び直してください",
    }
}

/// 品に付ける。数量はその品の単位で換え（長さの単位は × 100 の cm。SPEC-UNIT-D4・D8）、上限を越えれば行エラー
fn attach(conn: &DbConnection, row: &MatchedRow, product_code: &str) -> Result<RowClass, BizError> {
    let product = product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(answers_changed)?
        .product;
    let per_register_unit = match stock_unit_kind(product.stock_unit) {
        StockUnitKind::Length => 100,
        _ => 1,
    };
    let quantity = i64::from(row.quantity) * per_register_unit;
    // POS 由来の数量は換えた後の絶対値の上限まで（共通規則 (a)、X2）
    if quantity.abs() > constants::MAX_LINE_QUANTITY {
        return Ok(RowClass::Error(error_row(
            row,
            CsvImportErrorType::InvalidNumber,
            "数量が大きすぎます".to_string(),
        )));
    }
    Ok(RowClass::Attached { product, quantity })
}

fn classify_row(
    conn: &DbConnection,
    row: &MatchedRow,
    window: &OffsetWindow,
) -> Result<RowClass, BizError> {
    if row.quantity == 0 && row.amount == 0 {
        // 共有の元JAN の 0 個 0 円の行だけ、期間の中に同じ群のレジで読んだ取消なしの戻りがあれば相殺の疑い
        return Ok(match &row.candidates {
            RowCandidates::Products(candidates) if candidates.len() >= 2 => {
                let group: Vec<String> =
                    candidates.iter().map(|c| c.product_code.clone()).collect();
                if return_repo::exists_register_read_return(
                    conn,
                    &group,
                    window.from.as_deref(),
                    &window.to,
                )? {
                    RowClass::Error(error_row(
                        row,
                        CsvImportErrorType::PossibleOffset,
                        "同じ元JAN の品にレジで読んだ戻りがあり、箱の売上と返品が相殺された疑いがあります。「箱の売上と返品・交換の確認」で確かめてください".to_string(),
                    ))
                } else {
                    RowClass::Excluded
                }
            }
            _ => RowClass::Excluded,
        });
    }
    Ok(match &row.candidates {
        RowCandidates::Refused(refusal) => {
            let issue = instore_code::refusal_issue(conn, refusal)?;
            RowClass::Error(error_row(
                row,
                CsvImportErrorType::AssignmentMismatch,
                format!(
                    "控えを戻した後の店内コードの割当が合わないため、取り込みません。{}。復元の画面で確かめてください",
                    instore_code::describe_issue(&issue)
                ),
            ))
        }
        RowCandidates::Products(candidates) => match candidates.as_slice() {
            [] => RowClass::Error(error_row(
                row,
                CsvImportErrorType::UnmatchedProduct,
                format!("JAN {} に該当する商品がありません", row.normalized_jan),
            )),
            [only] => attach(conn, row, &only.product_code)?,
            _ => RowClass::Unresolved(candidates.clone()),
        },
    })
}

/// 行を分ける（32 §15.3 手順 4。単独の preview・SD の読取り・確定の TX の確かめ直しが呼ぶ）。
///
/// `answers` が Some（確定）なら、選ぶ行のどれにもちょうど 1 つの回答（その行の今の候補の 1 品か「この行は決められない」）
/// があり、選ぶ行でない行に回答が無いときだけ回答を当てる。それ以外は書く前に拒む（32 §15.4 手順 3）
pub(crate) fn classify_rows(
    conn: &DbConnection,
    rows: &[MatchedRow],
    window: &OffsetWindow,
    answers: Option<&[RowAnswer]>,
) -> Result<Vec<RowClass>, BizError> {
    let classes = rows
        .iter()
        .map(|row| classify_row(conn, row, window))
        .collect::<Result<Vec<_>, _>>()?;
    let Some(answers) = answers else {
        return Ok(classes);
    };
    let mut by_line: HashMap<usize, &RowAnswer> = HashMap::new();
    for answer in answers {
        if by_line.insert(answer.line_no(), answer).is_some() {
            return Err(answers_changed());
        }
    }
    let mut resolved = Vec::with_capacity(classes.len());
    for (row, class) in rows.iter().zip(classes) {
        let RowClass::Unresolved(candidates) = class else {
            resolved.push(class);
            continue;
        };
        resolved.push(
            match by_line.remove(&row.line_no).ok_or_else(answers_changed)? {
                RowAnswer::Product(answer)
                    if candidates
                        .iter()
                        .any(|candidate| candidate.product_code == answer.product_code) =>
                {
                    attach(conn, row, &answer.product_code)?
                }
                RowAnswer::Undecidable(answer) if answer.undecidable => RowClass::Error(error_row(
                    row,
                    CsvImportErrorType::Undecidable,
                    "この行は決められないと答えたため、どの品の売上にも在庫にも入れていません"
                        .to_string(),
                )),
                _ => return Err(answers_changed()),
            },
        );
    }
    if !by_line.is_empty() {
        return Err(answers_changed());
    }
    Ok(resolved)
}

/// 分けた行のうち選ぶ行（行番号の昇順。preview と SD の読取りが画面へ返す）
pub(crate) fn unresolved_rows(rows: &[MatchedRow], classes: &[RowClass]) -> Vec<UnresolvedRow> {
    rows.iter()
        .zip(classes)
        .filter_map(|(row, class)| match class {
            RowClass::Unresolved(candidates) => Some(UnresolvedRow {
                line_no: row.line_no,
                normalized_jan: row.normalized_jan.clone(),
                quantity: row.quantity,
                amount: row.amount,
                candidates: candidates.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// 行を書いた結果（集計と、求め直しの後に stock_after を写す movement と、まとめて書く行エラー）
#[derive(Debug, Default)]
pub(super) struct Written {
    pub sales: i64,
    pub amount: i64,
    pub movements: BTreeMap<String, Vec<i64>>,
    pub errors: Vec<ErrorRow>,
}

/// 分けた 1 行を書く（32 §15.4 手順 5・6）。付いた行は売上 1 件（`stock_linked` は付いた品の確定の時点の
/// `pos_stock_sync`）と、在庫が動く行（`z004_moves_stock`）で数量が 0 でなければ movement 1 件。行エラーは 1 件
pub(super) fn write_row(
    tx: &DbConnection,
    import_id: i64,
    settlement: &CachedSettlement,
    row: &MatchedRow,
    class: &RowClass,
    written: &mut Written,
) -> Result<(), BizError> {
    match class {
        RowClass::Attached { product, quantity } => {
            sales_repo::insert_sale_record(
                tx,
                &NewSaleRecord {
                    csv_import_id: Some(import_id),
                    product_code: product.product_code.clone(),
                    sale_date: settlement.settlement_date.clone(),
                    quantity: *quantity,
                    amount: i64::from(row.amount),
                    source: "auto".to_string(),
                    source_line_no: Some(row.line_no as i64),
                    reason: None,
                    note: None,
                    stock_linked: product.pos_stock_sync,
                    manual_sale_id: None,
                },
            )?;
            written.sales += 1;
            written.amount += i64::from(row.amount);
            if z004_moves_stock(product) && *quantity != 0 {
                // INV-1: 売上帳票視点→在庫視点。常に符号反転。stock_after は仮の値で、求め直しの後に写しの値へ
                let movement_id = inventory_repo::insert_movement(
                    tx,
                    &NewMovement {
                        product_code: product.product_code.clone(),
                        movement_type: MovementType::SaleAuto,
                        quantity: -quantity,
                        stock_after: product.stock_quantity,
                        reference_type: Some(ReferenceType::CsvImport),
                        reference_id: Some(import_id),
                        note: None,
                        business_date: settlement.settlement_date.clone(),
                        settlement_no: Some(settlement.settlement_no),
                    },
                )?;
                written
                    .movements
                    .entry(product.product_code.clone())
                    .or_default()
                    .push(movement_id);
            }
        }
        RowClass::Error(error) => written.errors.push(error.clone()),
        RowClass::Excluded => {}
        RowClass::Unresolved(_) => {
            return Err(BizError::ImportError(format!(
                "{} 行目は選ぶ行のまま確定に来ました。ファイルを選び直してください",
                row.line_no
            )))
        }
    }
    Ok(())
}
