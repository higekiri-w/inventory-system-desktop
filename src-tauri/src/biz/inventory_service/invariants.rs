//! 不変条件テスト + pub use リーク検出

#[cfg(test)]
mod tests {
    use super::super::disposal::{create_disposal, DisposalCreateRequest, DisposalItemInput};
    use super::super::receiving::{create_receiving, ReceivingCreateRequest, ReceivingItemInput};
    use super::super::test_support::*;
    use crate::db::disposal_repo::DisposalType;

    fn make_receiving_req(key: &str, items: Vec<ReceivingItemInput>) -> ReceivingCreateRequest {
        ReceivingCreateRequest {
            idempotency_key: key.to_string(),
            supplier_id: None,
            receiving_date: "2026-04-07".to_string(),
            wholesaler_id: None,
            note: None,
            items,
            year_answer: None,
            count_answers: vec![],
        }
    }

    fn receiving_item(code: &str, qty: i64, cost: i64) -> ReceivingItemInput {
        ReceivingItemInput {
            product_code: code.to_string(),
            quantity: qty,
            cost_price_centi: cost,
        }
    }

    fn make_disposal_req(key: &str, items: Vec<DisposalItemInput>) -> DisposalCreateRequest {
        DisposalCreateRequest {
            idempotency_key: key.to_string(),
            disposal_date: "2026-04-07".to_string(),
            items,
        }
    }

    fn disposal_item(code: &str, qty: i64, cost: i64, reason: &str) -> DisposalItemInput {
        DisposalItemInput {
            product_code: code.to_string(),
            disposal_type: DisposalType::Disposal,
            quantity: qty,
            cost_price_centi: cost,
            reason: reason.to_string(),
        }
    }

    // -----------------------------------------------------------------------
    // 結果フラグ不変条件テスト
    // -----------------------------------------------------------------------

    #[test]
    fn test_result_flags_req201_receiving() {
        // REQ-201: 入庫記録 — INV-5: 冪等性 — 結果フラグ不変条件（入庫）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "FLAG-R1", 10);

        let req = make_receiving_req("flag-r1", vec![receiving_item("FLAG-R1", 1, 100)]);
        let r1 = create_receiving(&mut conn, req.clone()).unwrap();
        assert!(r1.created && !r1.idempotent_replay);

        let r2 = create_receiving(&mut conn, req).unwrap();
        assert!(!r2.created && r2.idempotent_replay);
    }

    #[test]
    fn test_result_flags_req204_disposal() {
        // REQ-204: 廃棄・破損記録 — INV-5: 冪等性 — 結果フラグ不変条件（廃棄）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "FLAG-D1", 10);

        let req = make_disposal_req("flag-d1", vec![disposal_item("FLAG-D1", 1, 100, "テスト")]);
        let r1 = create_disposal(&mut conn, req.clone()).unwrap();
        assert!(r1.created && !r1.idempotent_replay);

        let r2 = create_disposal(&mut conn, req).unwrap();
        assert!(!r2.created && r2.idempotent_replay);
    }

    /// pub use リーク検出テスト
    ///
    /// mod.rs が re-export する全てのパブリックシンボルをインポートし、
    /// コンパイルが通ることで「公開 API に漏れがない」ことを保証する。
    #[test]
    fn test_pub_use_req201_leak_detection() {
        // REQ-201: 入庫記録 — pub use リーク検出: 公開APIに漏れがないこと
        // 型のインポートが通ればOK（実行時チェックは不要）
        use crate::biz::inventory_service::common::apply_stock_change;
        use crate::biz::inventory_service::{
            create_disposal,
            create_receiving,
            // 一覧取得
            list_disposals,
            list_receivings,
            // disposal
            DisposalCreateRequest,
            DisposalCreateResult,
            // receiving
            ReceivingCreateRequest,
            ReceivingCreateResult,
            // common
            StockChangeOutcome,
        };

        // 型が存在することのコンパイル時検証（実行時は何もしない）
        let _ = std::mem::size_of::<StockChangeOutcome>();
        let _ = std::mem::size_of::<ReceivingCreateRequest>();
        let _ = std::mem::size_of::<ReceivingItemInput>();
        let _ = std::mem::size_of::<ReceivingCreateResult>();
        let _ = std::mem::size_of::<DisposalCreateRequest>();
        let _ = std::mem::size_of::<DisposalItemInput>();
        let _ = std::mem::size_of::<DisposalCreateResult>();

        // 関数シンボルの存在確認
        // 31 §12.2: 第 1 引数は借りた transaction に限る（通常の接続に戻すとここでコンパイルが止まる）
        let _ = apply_stock_change as fn(&rusqlite::Transaction<'_>, _, _, _, _, _, _, _, _) -> _;
        let _ = create_receiving as fn(_, _) -> _;
        let _ = create_disposal as fn(_, _) -> _;
        let _ = list_receivings as fn(_, _) -> _;
        let _ = list_disposals as fn(_, _) -> _;
    }
}
