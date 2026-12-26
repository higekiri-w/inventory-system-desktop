//! レジの商品を読み書きする adapter と、照合の芯が受け渡す型（37「型」、SPEC-SQ-D1）
//!
//! `ItemValues` は `register_items`・`register_sends` に JSON で残るので、項目の名前を変えるときは移し替える。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// レジの、売る単位 1 つ
#[derive(Debug, Clone, PartialEq)]
pub struct RegisterItem {
    /// 商品でなく、色ごとの番号
    pub external_id: String,
    /// アプリが作ったときの印
    pub mark: Option<String>,
    /// None = レジで消えた
    pub values: Option<ItemValues>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemValues {
    pub name: String,
    /// None = 会計のときに決める。店舗ごとの売価があれば、その額
    pub price_yen: Option<i64>,
    /// "10"・"8"・"0"。None = どれでもない
    pub tax_rate: Option<String>,
    pub jan: Option<String>,
    pub sku: Option<String>,
    /// m で売る
    pub meter: bool,
    /// レジで、ほかの色と 1 つの商品にまとまっている
    pub shared: bool,
}

/// 次に送る 1 つ
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sending {
    pub send_key: String,
    pub product_code: String,
    pub step: Step,
    /// この間だけ出してよい（37 の D5）。None = いつでも
    pub within: Option<RangeInclusive<DateTime<Utc>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// 新しく作る。印は product_code
    Create(ItemValues),
    /// `seen` は、直す前に見ていた値
    Update {
        external_id: String,
        seen: ItemValues,
        body: ItemValues,
    },
    /// 書かずに、番号で 1 件読む
    Look { external_id: String },
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(test), expect(dead_code))] // 作るのは L3b の adapter
pub(crate) enum Answer {
    /// レジが受け、入った値を返した
    Accepted(RegisterItem),
    /// 書かずに、番号で読んだ物を返した
    NotWritten(RegisterItem),
    /// その商品が断られ、書かれていないのが確か
    Refused,
    /// 店の全体の都合で、この 1 回が受け付けられていないのが確か
    NotSent,
    /// ほかの全部。届いたかも、直るかも分からない
    Unknown,
}
