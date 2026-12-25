//! レジの会計を読む adapter が、会計の芯へ渡す型（34「adapter が渡す型」、SPEC-SQ-D1）
//!
//! 会計・支払い・返金の 1 件ずつを、レジの言葉からアプリの言葉に直した形。`DocumentBody` は
//! `register_documents.body` に JSON で 7 年残るので、項目は足すだけにし、名前を変えるときは移し替える。
//! 日時は RFC 3339 の文字で受ける（今の `chrono` は serde の機能を入れていない）。

use serde::{Deserialize, Serialize};

/// レジから読んだ記録の 1 件。新旧は SPEC-REG-D1 が決める
#[derive(Debug, Clone, PartialEq)]
pub struct RegisterDocument {
    pub external_id: String,
    pub version: Option<i64>,
    pub updated_at: String,
    pub body: DocumentBody,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentBody {
    Sale(SaleBody),
    Payment(PaymentBody),
    Refund(RefundBody),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaleBody {
    pub state: SaleState,
    /// Completed なら必ずある
    pub completed_at: Option<String>,
    /// 紙から後で打った印
    pub late_entry: bool,
    pub lines: Vec<LineBody>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaleState {
    Open,
    Completed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineBody {
    /// 会計の中で一意
    pub line_id: String,
    pub direction: Direction,
    /// 戻った行だけ
    pub original: Option<OriginalLine>,
    /// レジ側の商品の番号。金額だけなら None
    pub item_id: Option<String>,
    pub name: String,
    pub jan: Option<String>,
    /// レジの書いた文字のまま
    pub quantity: String,
    pub unit: RegisterUnit,
    /// 割引の後の税込の額。0 以上
    pub amount_yen: i64,
    /// 割引の額。0 以上
    pub discount_yen: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// 渡した行
    HandedOver,
    /// 戻った行
    Returned,
}

/// 戻った行の、元の会計と、分かれば元の行
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalLine {
    pub sale_id: String,
    pub line_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegisterUnit {
    Count,
    Meter,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaymentBody {
    pub state: MoneyState,
    /// レジが記録を作った日時。後から動かない
    pub created_at: String,
    pub sale_id: Option<String>,
    /// 0 以上
    pub amount_yen: i64,
    /// None は不明
    pub method: Option<PaymentMethod>,
    /// オフラインで受けた印
    pub offline: bool,
    /// 端末の時刻
    pub device_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefundBody {
    pub state: MoneyState,
    /// レジが記録を作った日時。後から動かない
    pub created_at: String,
    pub sale_id: Option<String>,
    /// 0 以上。負にするのは `sale_payments` に書くとき
    pub amount_yen: i64,
    /// None は不明
    pub method: Option<PaymentMethod>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoneyState {
    Pending,
    Settled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    Card,
    Voucher,
    Other(String),
}
