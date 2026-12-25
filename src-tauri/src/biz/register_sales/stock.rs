//! 在庫と棚卸しの側へ渡す読取り（34「在庫の側へ渡す型」）
//!
//! 数えた前か後かは判定しない。初めて読んだ番号と日の幅をそのまま渡す。

use super::book::sale_days;
use crate::biz::BizError;
use crate::db::register_sales_repo as repo;
use crate::db::DbConnection;
use chrono::NaiveDate;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LineKey {
    pub sale: String,
    pub line: String,
}

/// 日の幅。`from` が `None` なら、始まりが分からない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DaySpan {
    pub from: Option<NaiveDate>,
    pub to: NaiveDate,
}

/// 会計と品ごとに 1 つ
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SaleEffect {
    pub sale: String,
    pub lines: Vec<LineKey>,
    /// 会計を初めて完了で保存した順の番号
    pub no: i64,
    pub product: String,
    pub delta: i64,
    pub day: DaySpan,
}

/// まだ決まらない行
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenLine {
    pub line: LineKey,
    pub no: i64,
    pub day: DaySpan,
    pub reason: AskReason,
}

/// まだ決まらない理由
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskReason {
    UnknownItem,
    QuantityMismatch,
    QuantityTooLarge,
    OriginalUndecided,
}

impl AskReason {
    const ALL: [Self; 4] = [
        Self::UnknownItem,
        Self::QuantityMismatch,
        Self::QuantityTooLarge,
        Self::OriginalUndecided,
    ];

    /// `sale_lines.ask_reason`
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::UnknownItem => "unknown_item",
            Self::QuantityMismatch => "quantity_mismatch",
            Self::QuantityTooLarge => "quantity_too_large",
            Self::OriginalUndecided => "original_undecided",
        }
    }
}

/// 会計と品ごとに足した増減。差引き 0 の組は出さない
pub(crate) fn sale_effects(
    conn: &DbConnection,
    product: Option<&str>,
) -> Result<Vec<SaleEffect>, BizError> {
    let mut sums: BTreeMap<(String, String), (i64, Vec<LineKey>)> = BTreeMap::new();
    for row in repo::list_moves(conn, product)? {
        let (delta, lines) = sums
            .entry((row.sale_id.clone(), row.product_code))
            .or_default();
        *delta += row.delta; // 1 行は MAX_LINE_QUANTITY まで。i64 には届かない
        lines.push(LineKey {
            sale: row.sale_id,
            line: row.line_id,
        });
    }
    let mut effects = Vec::new();
    for ((sale, product), (delta, lines)) in sums {
        if delta == 0 {
            continue;
        }
        let (no, day) = no_and_span(conn, &sale)?;
        effects.push(SaleEffect {
            sale,
            lines,
            no,
            product,
            delta,
            day,
        });
    }
    Ok(effects)
}

/// まだ決まらない行。会計と行の番号の順
pub(crate) fn open_lines(conn: &DbConnection) -> Result<Vec<OpenLine>, BizError> {
    let mut open = Vec::new();
    for row in repo::list_ask_lines(conn)? {
        let reason = AskReason::ALL
            .into_iter()
            .find(|reason| Some(reason.code()) == row.ask_reason.as_deref())
            .ok_or_else(super::unreadable)?;
        let (no, day) = no_and_span(conn, &row.sale_id)?;
        open.push(OpenLine {
            line: LineKey {
                sale: row.sale_id,
                line: row.line_id,
            },
            no,
            day,
            reason,
        });
    }
    Ok(open)
}

fn no_and_span(conn: &DbConnection, sale_id: &str) -> Result<(i64, DaySpan), BizError> {
    let (no, days) = sale_days(conn, sale_id)?;
    Ok((no, days.span()))
}

/// 期間の（始まり、終わり）。今の `chrono` は serde の機能を入れていないので文字にする
type SavedSpan = (Option<String>, String);

pub(super) fn spans_to_json(spans: &[DaySpan]) -> Vec<SavedSpan> {
    let spans = spans.iter();
    spans
        .map(|span| (span.from.map(|day| day.to_string()), span.to.to_string()))
        .collect()
}

pub(super) fn spans_from_json(spans: Vec<SavedSpan>) -> Result<Vec<DaySpan>, BizError> {
    let day = |text: String| text.parse::<NaiveDate>().map_err(|_| super::unreadable());
    let spans = spans.into_iter();
    spans
        .map(|(from, to)| {
            Ok(DaySpan {
                from: from.map(day).transpose()?,
                to: day(to)?,
            })
        })
        .collect()
}
