//! 行の結論（SPEC-REG-D2）と、集計する品・数量（SPEC-REG-D3）。DB を読まない。
//!
//! 在庫の増減の符号を決めるのはここだけ（INV-1a）。渡したら負、戻ったら正。

use super::stock::AskReason;
use crate::biz::product_service::parse_hundredths;
use crate::biz::unit_amount::StockUnitKind;
use crate::constants::MAX_LINE_QUANTITY;
use crate::io::register_document::{Direction, LineBody, RegisterUnit};

/// 動いた品と数。渡したら負、戻ったら正
pub(super) type Moves = Vec<(String, i64)>;

pub(super) struct Item {
    pub code: String,
    pub kind: StockUnitKind,
}

/// 結論を出す行。`item` は商品の番号から分かる品、`answer` は効いている店の答え
pub(super) struct SoldLine {
    pub sale_id: String,
    pub body: LineBody,
    pub item: Option<Item>,
    pub answer: Option<Moves>,
}

pub(super) struct Outcome {
    /// 動いた品と数（在庫が動かなければ空）か、まだ決まらない理由
    pub moves: Result<Moves, AskReason>,
    /// 額と数量を集計する品
    pub product: Option<String>,
    /// 個か cm に直した数量。直せなければ `None`
    pub quantity: Option<i64>,
}

/// 返品が指す、完了した会計の渡した行
pub(super) struct Source {
    pub item: Option<Item>,
    /// `sale_lines.outcome`
    pub outcome: String,
}

fn undecided(reason: AskReason, product: Option<String>, quantity: Option<i64>) -> Outcome {
    Outcome {
        moves: Err(reason),
        product,
        quantity,
    }
}

fn no_stock() -> Outcome {
    Outcome {
        moves: Ok(Vec::new()),
        product: None,
        quantity: None,
    }
}

/// 店の答え。1 品なら、その品と数を集計にも使う
fn answered(moves: &Moves) -> Outcome {
    let (product, quantity) = match moves.as_slice() {
        [(product, delta)] => (Some(product.clone()), Some(delta.abs())),
        _ => (None, None),
    };
    Outcome {
        moves: Ok(moves.clone()),
        product,
        quantity,
    }
}

/// 個か cm の整数。端数を丸めず、単位の種類が違えば直さない（SPEC-UNIT-D2〜D4）
fn whole_quantity(line: &LineBody, kind: StockUnitKind) -> Option<i64> {
    let decimals = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let text = match line.quantity.split_once('.') {
        // `1.0.0` や `1.` は落とさずに渡し、`parse_hundredths` が断る
        Some((_, fraction)) if decimals(fraction) => {
            let text = line.quantity.trim_end_matches('0');
            text.strip_suffix('.').unwrap_or(text)
        }
        _ => &line.quantity,
    };
    let hundredths = parse_hundredths(text)??;
    let quantity = match (kind, &line.unit) {
        (StockUnitKind::Length, RegisterUnit::Meter) => hundredths,
        (StockUnitKind::Count, RegisterUnit::Count) if hundredths % 100 == 0 => hundredths / 100,
        _ => return None,
    };
    (quantity > 0).then_some(quantity)
}

/// 品が決まった行
fn measured(line: &LineBody, item: &Item) -> Outcome {
    let product = Some(item.code.clone());
    match whole_quantity(line, item.kind) {
        None => undecided(AskReason::QuantityMismatch, product, None),
        Some(quantity) if quantity > MAX_LINE_QUANTITY => {
            undecided(AskReason::QuantityTooLarge, product, Some(quantity))
        }
        Some(quantity) => {
            let delta = match line.direction {
                Direction::HandedOver => -quantity,
                Direction::Returned => quantity,
            };
            Outcome {
                moves: Ok(vec![(item.code.clone(), delta)]),
                product,
                quantity: Some(quantity),
            }
        }
    }
}

/// 渡した行と、元の行の番号が無い戻った行
pub(super) fn of_line(line: &SoldLine) -> Outcome {
    if let Some(moves) = &line.answer {
        return answered(moves);
    }
    let body = &line.body;
    match &line.item {
        Some(item) => measured(body, item),
        // 金額だけの返金
        None if body.direction == Direction::Returned && body.item_id.is_none() => no_stock(),
        None => undecided(AskReason::UnknownItem, None, None),
    }
}

/// 元の行の番号がある戻った行。`source` は、完了した会計の渡した行が無ければ `None`
pub(super) fn of_return(line: &SoldLine, source: Option<&Source>) -> Outcome {
    if let Some(moves) = &line.answer {
        return answered(moves);
    }
    // 品は、元の行が分かれば元の行の品、無ければ商品の番号から
    let item = match source {
        Some(source) => source.item.as_ref(),
        None => line.item.as_ref(),
    };
    match (source.map(|source| source.outcome.as_str()), item) {
        (Some("no_stock"), _) => no_stock(),
        (Some("moves"), Some(item)) => measured(&line.body, item),
        // 元の行が無い、未決、品が 1 つに決まらない
        _ => undecided(
            AskReason::OriginalUndecided,
            item.map(|item| item.code.clone()),
            item.and_then(|item| whole_quantity(&line.body, item.kind)),
        ),
    }
}
