//! 共通ヘルパー: apply_stock_change + fingerprint 計算

use crate::biz::stock_ledger::recompute_stock;
use crate::biz::unit_amount::{format_length_m, stock_unit_kind, StockUnitKind};
use crate::biz::BizError;
use crate::constants::MAX_STOCK_QUANTITY;
use crate::db::inventory_repo::{self, MovementType, NewMovement, ReferenceType};
use crate::db::product_repo::{self, ProductStockUnit, ProductUpdates};
use sha2::{Digest, Sha256};

/// 冪等性キーの最大長（UUID v4 = 36文字だが、余裕を持って255）
pub(crate) const IDEMPOTENCY_KEY_MAX_LEN: usize = 255;

/// 共通在庫変動の結果（31-biz-inventory-service.md §12.2）
#[derive(Debug)]
pub struct StockChangeOutcome {
    pub product_name: String,
    pub stock_after: i64,
    pub negative_stock_warning: bool,
    pub stock_unit: ProductStockUnit,
}

/// 保存の結果の在庫警告の文。長さの商品の在庫は m の形で入れる（SPEC-UNIT-D3 の表の 10）
pub(super) fn negative_stock_warning_message(outcome: &StockChangeOutcome) -> String {
    let stock = match stock_unit_kind(outcome.stock_unit) {
        StockUnitKind::Length => format_length_m(outcome.stock_after),
        StockUnitKind::Count => outcome.stock_after.to_string(),
    };
    format!(
        "{}: 在庫がマイナスになりました（{stock}）",
        outcome.product_name
    )
}

/// request_fingerprint を計算する（31-biz-inventory-service.md §12.8。商品の登録の再送も同じ計算を使う。30 §4.2）
///
/// ヘッダ行 + ソート済みアイテム行を "\n" で結合し、SHA-256 hex digest を返す。
/// アイテム行は辞書順 ASC でソートする。
pub(crate) fn compute_fingerprint(header: &str, items: &[String]) -> String {
    let mut sorted_items = items.to_vec();
    sorted_items.sort();
    let mut hasher = Sha256::new();
    hasher.update(header.as_bytes());
    for item in &sorted_items {
        hasher.update(b"\n");
        hasher.update(item.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// 冪等キーの前後の空白を除き、空と長さ（byte）を確かめる
pub(super) fn normalize_idempotency_key(key: &str) -> Result<String, BizError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(BizError::ValidationFailed(
            "冪等性キーは必須です".to_string(),
        ));
    }
    if key.len() > IDEMPOTENCY_KEY_MAX_LEN {
        return Err(BizError::ValidationFailed(format!(
            "冪等性キーは{IDEMPOTENCY_KEY_MAX_LEN}文字以内です"
        )));
    }
    Ok(key.to_string())
}

/// 同じ冪等キーの保存済みの指紋と今の指紋を比べる（31 §12.8）。同じなら再送、違えば `IdempotencyConflict`
pub(super) fn check_replay_fingerprint(
    existing_fingerprint: &str,
    fingerprint: &str,
) -> Result<(), BizError> {
    if existing_fingerprint == fingerprint {
        Ok(())
    } else {
        Err(BizError::IdempotencyConflict(
            "同じ冪等キーで異なる内容のリクエストです".to_string(),
        ))
    }
}

/// 在庫（計算の後の値を含む）が絶対値の上限の中かを確かめる（共通規則「入力の上限と安全な整数の範囲」(a)、X3）
///
/// 在庫を書く所が書く前に通す。TX の中で外れたら、呼び出し元が TX 全体を戻す。
pub(crate) fn check_stock_range(stock: i64) -> Result<i64, BizError> {
    if (-MAX_STOCK_QUANTITY..=MAX_STOCK_QUANTITY).contains(&stock) {
        Ok(stock)
    } else {
        Err(BizError::ValidationFailed(
            "在庫数が大きすぎます".to_string(),
        ))
    }
}

/// 業務日の形と暦の検査（31「業務日の形と暦の検査」。業務日を書く側の唯一の置き場）
///
/// (1) 形: 長さ 10 バイトの ASCII の `YYYY-MM-DD`。(2) 暦: chrono で読めること。
/// 形を先に見る（chrono の `%Y-%m-%d` は `2026-4-7`・`+2026-04-07` を読み、
/// `-0001-04-07`・`+10000-04-07` は同じ文字列に書き戻すので、読めることでは形を保証しない。Contract Probe P6）
pub(crate) fn validate_business_date(date: &str) -> Result<(), BizError> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return Err(BizError::ValidationFailed(
            "日付の形式が不正です（YYYY-MM-DD）".to_string(),
        ));
    }
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| BizError::ValidationFailed("存在しない日付です".to_string()))
}

/// 商品の在庫を変動させる: movement を並びの鍵付きで INSERT し、その商品を記録から求め直す
///
/// 引数の型（借りた transaction）で TX の内側に限る。TX は呼び出し元の create_* が管理する。
/// 入庫・廃棄・振替の 3 つだけが呼ぶ。`stock_after` は、この呼出しが
/// INSERT した movement だけに、直後の求め直しの写しの値を書く（同じ要求の同じ商品の明細は途中の値）。
///
/// `in_count_id` は仕入れの「もう数えてあるか」の答えで、仕入れのほかは None（日付で決める。§12.3）。
///
/// 31-biz-inventory-service.md §12.2 と「計数の置き場と在庫の求め直しの契約」
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_stock_change(
    conn: &rusqlite::Transaction<'_>,
    product_code: &str,
    business_date: &str,
    quantity: i64,
    movement_type: MovementType,
    reference_type: ReferenceType,
    reference_id: i64,
    note: Option<&str>,
    in_count_id: Option<i64>,
) -> Result<StockChangeOutcome, BizError> {
    // 1. 商品存在確認
    let product = product_repo::find_by_product_code(conn, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;

    // 売り切れの後に入った品には、今の売価の値札が付いている（37 の D3）
    let most_stock = product
        .stock_range_high
        .unwrap_or(product.product.stock_quantity);
    if quantity > 0 && most_stock <= 0 {
        let updates = ProductUpdates {
            old_tag_price: Some(None),
            ..Default::default()
        };
        product_repo::update_product(conn, product_code, &updates)?;
    }

    // 2. movement を仮の stock_after（今の写し）で INSERT
    let movement_id = inventory_repo::insert_movement(
        conn,
        &NewMovement {
            product_code: product_code.to_string(),
            movement_type,
            quantity,
            stock_after: product.product.stock_quantity,
            reference_type: Some(reference_type),
            reference_id: Some(reference_id),
            note: note.map(|s| s.to_string()),
            business_date: business_date.to_string(),
            in_count_id,
        },
    )?;

    // 3. 記録から求め直して写しを書き（上限の検査はここ）、その movement の stock_after を写しの値にする
    let stock_after = recompute_stock(conn, product_code)?.stock;
    inventory_repo::update_movement_stock_after(conn, movement_id, stock_after)?;

    // 4. 負在庫警告（INV-3: 処理は止めない）
    Ok(StockChangeOutcome {
        product_name: product.product.name,
        stock_after,
        negative_stock_warning: stock_after < 0,
        stock_unit: product.product.stock_unit,
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::db::product_repo;

    // -----------------------------------------------------------------------
    // fingerprint テスト
    // -----------------------------------------------------------------------

    #[test]
    fn test_fingerprint_req201_deterministic() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.8: request_fingerprint 正規化仕様 — 同じ入力 → 同じハッシュ
        let h1 = compute_fingerprint("a|b", &["x|1".to_string(), "y|2".to_string()]);
        let h2 = compute_fingerprint("a|b", &["x|1".to_string(), "y|2".to_string()]);
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64); // SHA-256 hex
    }

    #[test]
    fn test_fingerprint_req201_sort_order() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.8: request_fingerprint 正規化仕様 — アイテム順序が異なっても同じハッシュ
        let h1 = compute_fingerprint("h", &["b|2".to_string(), "a|1".to_string()]);
        let h2 = compute_fingerprint("h", &["a|1".to_string(), "b|2".to_string()]);
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_fingerprint_req201_different_input() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.8: request_fingerprint 正規化仕様 — 異なる入力 → 異なるハッシュ
        let h1 = compute_fingerprint("a|b", &["x|1".to_string()]);
        let h2 = compute_fingerprint("a|c", &["x|1".to_string()]);
        assert_ne!(h1, h2);
    }

    // -----------------------------------------------------------------------
    // 冪等キーの検査と再送の判定
    // -----------------------------------------------------------------------

    #[test]
    fn test_normalize_idempotency_key_req201_trims_and_checks_byte_length() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        let max = "a".repeat(255);
        // 「あ」は 3 byte なので 85 文字で 255 byte
        let max_multibyte = "あ".repeat(85);
        for (key, expected) in [
            (" \tkey-1\n ", "key-1"),
            (max.as_str(), max.as_str()),
            (max_multibyte.as_str(), max_multibyte.as_str()),
            (&format!(" {max} "), max.as_str()),
        ] {
            assert_eq!(normalize_idempotency_key(key).unwrap(), expected);
        }

        for (key, message) in [
            ("", "冪等性キーは必須です"),
            (" \t\n", "冪等性キーは必須です"),
            (&"a".repeat(256), "冪等性キーは255文字以内です"),
            (&"あ".repeat(86), "冪等性キーは255文字以内です"),
        ] {
            assert!(
                matches!(normalize_idempotency_key(key), Err(BizError::ValidationFailed(m)) if m == message),
                "key: {key:?}"
            );
        }
    }

    #[test]
    fn test_check_replay_fingerprint_req201_match_and_conflict() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.8: 指紋が同じなら再送、違えば conflict
        assert!(check_replay_fingerprint("fp-a", "fp-a").is_ok());
        assert!(matches!(
            check_replay_fingerprint("fp-a", "fp-b"),
            Err(BizError::IdempotencyConflict(m)) if m == "同じ冪等キーで異なる内容のリクエストです"
        ));
    }

    // -----------------------------------------------------------------------
    // apply_stock_change テスト
    // -----------------------------------------------------------------------

    #[test]
    fn test_apply_stock_change_req201_increase() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — 在庫増加: 10 + 5 = 15
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();
        create_test_product(&tx, "ASC-001", 10);

        let result = apply_stock_change(
            &tx,
            "ASC-001",
            "2026-04-01",
            5,
            MovementType::Receiving,
            ReferenceType::ReceivingRecord,
            1,
            None,
            None,
        )
        .unwrap();

        assert_eq!(result.stock_after, 15);
        assert!(!result.negative_stock_warning);

        // DB確認
        let p = product_repo::find_by_product_code(&tx, "ASC-001")
            .unwrap()
            .unwrap();
        assert_eq!(p.product.stock_quantity, 15);
    }

    #[test]
    fn test_apply_stock_change_req201_decrease() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — 在庫減少: 10 - 3 = 7
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();
        create_test_product(&tx, "ASC-002", 10);

        let result = apply_stock_change(
            &tx,
            "ASC-002",
            "2026-04-01",
            -3,
            MovementType::Disposal,
            ReferenceType::DisposalRecord,
            1,
            None,
            None,
        )
        .unwrap();

        assert_eq!(result.stock_after, 7);
        assert!(!result.negative_stock_warning);
    }

    #[test]
    fn test_apply_stock_change_req201_negative_warning() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — 在庫マイナス → 警告フラグ true、処理は続行（INV-3）
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();
        create_test_product(&tx, "ASC-003", 2);

        let result = apply_stock_change(
            &tx,
            "ASC-003",
            "2026-04-01",
            -5,
            MovementType::Disposal,
            ReferenceType::DisposalRecord,
            1,
            None,
            None,
        )
        .unwrap();

        assert_eq!(result.stock_after, -3);
        assert!(result.negative_stock_warning);

        // DB にも反映されていること
        let p = product_repo::find_by_product_code(&tx, "ASC-003")
            .unwrap()
            .unwrap();
        assert_eq!(p.product.stock_quantity, -3);
    }

    #[test]
    fn test_apply_stock_change_req201_product_not_found() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — 存在しない商品 → NotFound
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();

        let result = apply_stock_change(
            &tx,
            "NONEXISTENT",
            "2026-04-01",
            5,
            MovementType::Receiving,
            ReferenceType::ReceivingRecord,
            1,
            None,
            None,
        );

        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    #[test]
    fn test_apply_stock_change_req201_movement_recorded() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — inventory_movements にレコードが記録されること
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();
        create_test_product(&tx, "ASC-005", 10);

        apply_stock_change(
            &tx,
            "ASC-005",
            "2026-04-01",
            5,
            MovementType::Receiving,
            ReferenceType::ReceivingRecord,
            42,
            Some("テストメモ"),
            None,
        )
        .unwrap();

        // movement レコード確認
        let (qty, stock_after, mt, rt, ri, note): (i64, i64, String, String, i64, String) = tx
            .query_row(
                "SELECT quantity, stock_after, movement_type, reference_type, reference_id, note
                 FROM inventory_movements WHERE product_code = 'ASC-005'
                   AND reference_type = 'receiving_record'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(qty, 5);
        assert_eq!(stock_after, 15);
        assert_eq!(mt, "receiving");
        assert_eq!(rt, "receiving_record");
        assert_eq!(ri, 42);
        assert_eq!(note, "テストメモ");
    }

    #[test]
    fn test_apply_stock_change_req201_update_returns_false() {
        // REQ-201: 共通在庫操作（入庫/廃棄/振替で使用）
        // Covers: REQ-201, REQ-204, REQ-210
        // FUNC-12.2: 共通在庫変動処理 — update_stock_quantity が false を返す場合（race condition のエッジケース）
        // find→update の間に商品が削除された場合を想定
        // 直接テストは難しいので、無い商品の NotFound（文にキーを出さない）を見る
        let (_dir, mut conn) = setup_test_db();
        let tx = conn.transaction().unwrap();

        let result = apply_stock_change(
            &tx,
            "NO-SUCH-PRODUCT",
            "2026-04-01",
            1,
            MovementType::Receiving,
            ReferenceType::ReceivingRecord,
            1,
            None,
            None,
        );
        assert!(
            matches!(result, Err(BizError::NotFound(message)) if message == "商品が見つかりません")
        );
    }

    #[test]
    fn test_validate_business_date_req301_shape_then_calendar() {
        // REQ-301 / 31「業務日の形と暦の検査」（形 → 暦の順）/ Contract Probe P6 / Matrix W5
        for date in ["2026-04-07", "0000-01-01", "2024-02-29", "9999-12-31"] {
            assert!(validate_business_date(date).is_ok(), "{date}");
        }
        for date in [
            "2026-4-7",
            "-0001-04-07",
            "+10000-04-07",
            "２０２６-04-07",
            "2026/04/07",
            "2026-ab-07",
            "",
            " 2026-04-07",
            "2026-04-07 ",
            "02026-04-07",
            "+2026-04-07",
        ] {
            assert!(
                matches!(validate_business_date(date), Err(BizError::ValidationFailed(ref m)) if m == "日付の形式が不正です（YYYY-MM-DD）"),
                "{date:?}"
            );
        }
        for date in ["2026-02-30", "2026-13-01", "2026-00-10", "2026-04-31"] {
            assert!(
                matches!(validate_business_date(date), Err(BizError::ValidationFailed(ref m)) if m == "存在しない日付です"),
                "{date}"
            );
        }
    }

    #[test]
    fn test_inventory_req201_req204_recompute_matches_previous_stock_and_stock_after() {
        // REQ-201〜REQ-204 / SPEC-STK-CNT-D2・Y4（計数の無い DB では写しと stock_after が「写し + 差分」の列と同じ）/ Matrix E1
        use super::super::disposal::{create_disposal, DisposalCreateRequest, DisposalItemInput};
        use super::super::receiving::{
            create_receiving, ReceivingCreateRequest, ReceivingItemInput,
        };

        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "E1", 5);
        let date = "2026-04-07".to_string();
        create_receiving(
            &mut conn,
            ReceivingCreateRequest {
                idempotency_key: "e1-rcv".into(),
                supplier_id: None,
                receiving_date: date.clone(),
                wholesaler_id: None,
                note: None,
                items: [2, 3]
                    .map(|quantity| ReceivingItemInput {
                        product_code: "E1".into(),
                        quantity,
                        cost_price_centi: 100,
                    })
                    .into(),
                year_answer: None,
                count_answers: vec![],
            },
        )
        .unwrap();
        create_disposal(
            &mut conn,
            DisposalCreateRequest {
                idempotency_key: "e1-dsp".into(),
                disposal_date: date.clone(),
                items: vec![DisposalItemInput {
                    product_code: "E1".into(),
                    quantity: 1,
                    cost_price_centi: 100,
                }],
            },
        )
        .unwrap();
        let stock_afters: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT stock_after FROM inventory_movements
                     WHERE product_code = 'E1' AND reference_type IS NOT NULL ORDER BY id",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(stock_afters, vec![7, 10, 9]);
        assert_eq!(stock_of(&conn, "E1"), 9);
    }
}
