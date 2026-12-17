//! BIZ-02: 在庫変動ロジック
//!
//! ARCHITECTURE.md タスク仕様 BIZ-02 + 31-biz-inventory-service.md §12 に基づく実装。
//! apply_stock_change（共通在庫変動）+ 5業務関数（入庫/返品/手動販売/廃棄/振替）+ 記録の取消。

//! CMD-02〜05 が全シンボルを使用。

mod cancel;
mod common;
mod disposal;
pub(crate) mod drafts;
mod list;
mod manual_sale;
mod receiving;
mod returns;
mod transfer;

#[cfg(test)]
mod invariants;
#[cfg(test)]
mod test_support;

// --- 公開シンボル ---

// 共通型（StockChangeOutcome はテスト内不変条件チェックでのみ使用）
#[cfg(test)]
pub(crate) use common::StockChangeOutcome;
// 商品の登録の再送（30 §4.2）が同じ指紋の計算と鍵の長さの上限を使う
pub(crate) use common::{compute_fingerprint, IDEMPOTENCY_KEY_MAX_LEN};

// apply_stock_change は pub(crate) を維持（BIZ-03 CSV取込みから呼び出し可）
pub(crate) use common::{check_stock_range, validate_business_date};
pub(crate) use list::resolve_movement_source;

// 入庫
#[allow(unused_imports)] // generated wire 型として公開する
pub use receiving::CostDiff;
pub use receiving::{create_receiving, ReceivingCreateRequest, ReceivingCreateResult};

// 返品
pub use returns::{create_return, save_receipt_image, ReturnCreateRequest, ReturnCreateResult};
// 返品の明細を直に組むのは、返品と Z004 の確定を組で見る試験だけ
#[cfg(test)]
pub(crate) use returns::ReturnItemInput;

// 手動販売
pub use manual_sale::{create_manual_sale, ManualSaleCreateRequest, ManualSaleCreateResult};

// 廃棄
pub use disposal::{create_disposal, DisposalCreateRequest, DisposalCreateResult};

// 振替（詰め替え・切り分け。D-143）
pub use transfer::{
    create_transfer, get_transfer_record, TransferCreateRequest, TransferCreateResult,
};
// 詳細の型は IO の型（21 §10.5a）。CMD が db を直に参照しないよう BIZ から出す
pub use crate::db::transfer_repo::TransferRecordDetail;

// 記録の取消（D-163、31 §12.6c）。種類は IO の enum（44 §23.7b の入力型）で、CMD が db を直に参照しないよう BIZ から出す
pub use crate::db::inventory_repo::ReferenceType;
pub use cancel::{cancel_inventory_record, RecordCancelResult};

// 一覧取得
#[allow(unused_imports)]
// generated wire 型として公開する（finite_enum_contract_tests が読む）
pub use list::StockHistoryKind;
pub use list::{
    get_disposal_record, get_manual_sale_record, get_receiving_record, get_return_record,
    list_disposals, list_inventory_records, list_movements, list_receivings, list_returns,
    StockHistoryItem,
};
