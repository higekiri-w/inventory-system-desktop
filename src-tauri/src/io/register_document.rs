//! レジの会計を読む adapter が、会計の芯へ渡す型（34「adapter が渡す型」、SPEC-SQ-D1）
//!
//! 会計・支払い・返金の 1 件ずつを、レジの言葉からアプリの言葉に直した形。`DocumentBody` は
//! `register_documents.body` に JSON で 7 年残るので、項目は足すだけにし、名前を変えるときは移し替える。
//! 日時は RFC 3339 の文字で受ける（今の `chrono` は serde の機能を入れていない）。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// レジから読んだ記録の 1 件。新旧は SPEC-REG-D1 が決める
#[derive(Debug, Clone, PartialEq)]
pub struct RegisterDocument {
    pub external_id: String,
    pub version: Option<i64>,
    pub updated_at: String,
    pub body: DocumentBody,
}

/// 内容の新旧（SPEC-REG-D1）。芯が保存するときも、adapter が読めない日を消すときも、これで比べる。
/// `None` は、読めなかった欄
#[derive(Debug, Clone, PartialEq)]
pub struct Age {
    /// 完了・成立した内容か
    pub settled: Option<bool>,
    /// 版の無い内容は `NO_VERSION`
    pub version: Option<i64>,
    pub updated_at: Option<DateTime<Utc>>,
}

impl Age {
    /// 版の無い内容は、版のある内容より古い
    pub const NO_VERSION: i64 = i64::MIN;

    pub fn of(body: &DocumentBody, version: Option<i64>, updated_at: &str) -> Self {
        let updated_at = DateTime::parse_from_rfc3339(updated_at).ok();
        Self {
            settled: Some(match body {
                DocumentBody::Sale(sale) => sale.state.is_settled(),
                DocumentBody::Payment(payment) => payment.state.is_settled(),
                DocumentBody::Refund(refund) => refund.state.is_settled(),
            }),
            version: Some(version.unwrap_or(Self::NO_VERSION)),
            updated_at: updated_at.map(|at| at.with_timezone(&Utc)),
        }
    }

    /// 完了・成立した内容か、版、更新時刻の順に比べる。`other` で読めなかった欄は飛ばす。
    /// `other` で読めた欄がこちらで読めなければ、古いとみなす
    pub fn is_older(&self, other: &Self) -> bool {
        fn by<T: Ord>(one: &Option<T>, other: &Option<T>) -> Ordering {
            match other {
                None => Ordering::Equal,
                Some(_) => one.cmp(other),
            }
        }
        by(&self.settled, &other.settled)
            .then(by(&self.version, &other.version))
            .then(by(&self.updated_at, &other.updated_at))
            .is_lt()
    }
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

impl SaleState {
    pub fn is_settled(self) -> bool {
        self == Self::Completed
    }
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

impl MoneyState {
    pub fn is_settled(self) -> bool {
        self == Self::Settled
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    Card,
    Voucher,
    Other(String),
}
