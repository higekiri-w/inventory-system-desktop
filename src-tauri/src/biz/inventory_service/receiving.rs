//! 入庫記録（create_receiving）

use crate::biz::unit_amount::{
    check_safe_integer, cost_line_centi, cost_total_yen, price_basis_quantity,
};
use crate::biz::BizError;
use crate::constants::{MAX_COST_PRICE_CENTI, MAX_LINE_QUANTITY};
use crate::db::inventory_repo::{self, MovementType, ReferenceType};
use crate::db::product_repo;
use crate::db::receiving_repo;
use crate::db::system_repo;
use crate::db::{DbConnection, DbError};

use std::collections::{BTreeMap, BTreeSet};

use super::common::{
    apply_stock_change, check_replay_fingerprint, compute_fingerprint,
    negative_stock_warning_message, normalize_idempotency_key, validate_business_date,
};

/// 入庫記録リクエスト（31-biz-inventory-service.md §12.3）
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct ReceivingCreateRequest {
    pub idempotency_key: String,
    pub supplier_id: Option<i64>,
    pub receiving_date: String,
    /// 納品書の問屋。None は選んでいない（D-178）
    pub wholesaler_id: Option<i64>,
    pub note: Option<String>,
    pub items: Vec<ReceivingItemInput>,
    /// `receiving_questions` が境を返したときの答え
    pub year_answer: Option<YearAnswer>,
    /// `receiving_questions` が返した計数ごとの答え
    pub count_answers: Vec<CountAnswer>,
}

/// 年内に払うか、翌年に払うか。どの境について聞いた答えかを持つ（D-204）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct YearAnswer {
    /// 聞いた境（`MM-DD`）
    pub cutoff: String,
    pub next_year: bool,
}

/// もう数えてあるか。どの計数について聞いた答えかを持つ（D-204）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct CountAnswer {
    pub count_id: i64,
    /// true = その数に入れて数えた
    pub included: bool,
}

/// 仕入れを在庫に入れる前に聞くこと（31 §12.3）
#[derive(Debug, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ReceivingQuestions {
    /// 年内か翌年かを聞くときの、問屋の境（`MM-DD`）。聞かないなら None
    pub year_end_cutoff: Option<String>,
    /// もう数えてあるかを聞く商品（受けた順。同じ商品は 1 回）
    pub counted: Vec<CountedProduct>,
}

/// もう数えてあるかを聞く商品と、そのいちばん新しい計数
#[derive(Debug, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CountedProduct {
    pub product_code: String,
    pub count_id: i64,
    pub count_value: i64,
    pub business_date: String,
}

#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct ReceivingItemInput {
    pub product_code: String,
    pub quantity: i64,
    pub cost_price_centi: i64,
}

/// 入庫記録の結果
#[derive(Debug, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ReceivingCreateResult {
    pub record_id: i64,
    pub created: bool,
    pub idempotent_replay: bool,
    pub stock_warnings: Vec<String>,
    pub cost_diffs: Vec<CostDiff>,
}

/// 入庫実原価と商品マスタ原価の差分（SPEC-PRV-D8 / REQ-209）
#[derive(Debug, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct CostDiff {
    pub product_code: String,
    pub product_name: String,
    pub master_cost_price_centi: i64,
    pub received_cost_price_centi: i64,
}

fn replay_or_conflict(
    existing: (i64, String),
    fingerprint: &str,
) -> Result<ReceivingCreateResult, BizError> {
    let (existing_id, existing_fp) = existing;
    check_replay_fingerprint(&existing_fp, fingerprint)?;
    Ok(ReceivingCreateResult {
        record_id: existing_id,
        created: false,
        idempotent_replay: true,
        stock_warnings: vec![],
        cost_diffs: vec![],
    })
}

/// 仕入れを在庫に入れる前に聞くことを返す。画面の読取りと、書く前の確かめ（`write_receipt`）が同じこれを使う。
///
/// 年内か翌年か: 問屋に境があり、届いた日の月日が境より後のとき。
/// もう数えてあるか: 商品のいちばん新しい計数の日が、届いた日か、それより後のとき。
///
/// 31-biz-inventory-service.md §12.3
pub fn receiving_questions<'a>(
    conn: &DbConnection,
    wholesaler_id: Option<i64>,
    receiving_date: &str,
    product_codes: impl IntoIterator<Item = &'a str>,
) -> Result<ReceivingQuestions, BizError> {
    validate_business_date(receiving_date)?;
    let cutoff = match wholesaler_id {
        Some(id) => find_wholesaler(conn, id)?.year_end_cutoff,
        None => None,
    };
    let mut counted = Vec::new();
    let mut seen = BTreeSet::new();
    for product_code in product_codes {
        if !seen.insert(product_code) {
            continue;
        }
        let count = inventory_repo::find_latest_stock_count(conn, product_code, None)?;
        if let Some(count) = count.filter(|c| c.business_date.as_str() >= receiving_date) {
            counted.push(CountedProduct {
                product_code: product_code.to_string(),
                count_id: count.id,
                count_value: count.count_value,
                business_date: count.business_date,
            });
        }
    }
    Ok(ReceivingQuestions {
        year_end_cutoff: cutoff.filter(|cutoff| &receiving_date[5..] > cutoff.as_str()),
        counted,
    })
}

fn find_wholesaler(conn: &DbConnection, id: i64) -> Result<product_repo::Wholesaler, BizError> {
    product_repo::find_wholesaler_by_id(conn, id)?
        .ok_or_else(|| BizError::NotFound(format!("問屋が見つかりません: {id}")))
}

/// 入庫記録ヘッダと明細を登録し、各明細について在庫を増加させる
///
/// 31-biz-inventory-service.md §12.3
pub fn create_receiving(
    conn: &mut DbConnection,
    req: ReceivingCreateRequest,
) -> Result<ReceivingCreateResult, BizError> {
    // idempotency_key 正規化 + 長さ制限
    let normalized_key = normalize_idempotency_key(&req.idempotency_key)?;

    // 明細空チェック（fingerprint 計算より先に実行）
    if req.items.is_empty() {
        return Err(BizError::ValidationFailed(
            "明細が1件以上必要です".to_string(),
        ));
    }

    // 業務日の形と暦の検査（DB を見ない検証の段。冪等の再送の判定と TX より前。31）
    validate_business_date(&req.receiving_date)?;

    // fingerprint 算出（リクエストフィールドのみ使用、DB参照不要）
    let or_null = |id: Option<i64>| id.map_or_else(|| "null".to_string(), |id| id.to_string());
    let header = format!(
        "{}|{}|{}|{}",
        or_null(req.supplier_id),
        req.receiving_date,
        or_null(req.wholesaler_id),
        req.year_answer.as_ref().map_or_else(
            || "null".to_string(),
            |a| format!("{}:{}", a.cutoff, a.next_year)
        ),
    );
    let mut item_lines: Vec<String> = req
        .items
        .iter()
        .map(|i| format!("{}|{}|{}", i.product_code, i.quantity, i.cost_price_centi))
        .collect();
    item_lines.extend(
        req.count_answers
            .iter()
            .map(|a| format!("count|{}|{}", a.count_id, a.included)),
    );
    let fingerprint = compute_fingerprint(&header, &item_lines);

    // 冪等性チェック（楽観パス — バリデーションより先に実行）
    if let Some(existing) =
        receiving_repo::find_receiving_by_idempotency_key(conn, &normalized_key)?
    {
        return replay_or_conflict(existing, &fingerprint);
    }

    validate_receipt(conn, &req)?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(DbError::from)?;
    let mut result = write_receipt(&tx, &req, normalized_key, fingerprint)?;
    tx.commit().map_err(DbError::from)?;
    if result.created {
        result.cost_diffs = detect_cost_diffs(conn, &req, result.record_id);
    }
    Ok(result)
}

pub(super) fn validate_receipt(
    conn: &DbConnection,
    req: &ReceivingCreateRequest,
) -> Result<(), BizError> {
    // バリデーション（DB参照あり）
    let mut line_centis = Vec::with_capacity(req.items.len());
    for (i, item) in req.items.iter().enumerate() {
        if item.quantity <= 0 {
            return Err(BizError::ValidationFailed(format!(
                "明細{}: 数量は1以上必要です",
                i + 1
            )));
        }
        if item.quantity > MAX_LINE_QUANTITY {
            return Err(BizError::ValidationFailed(format!(
                "明細{}: 数量が大きすぎます",
                i + 1
            )));
        }
        if item.cost_price_centi < 0 {
            return Err(BizError::ValidationFailed(format!(
                "明細{}: 原価は0以上必要です",
                i + 1
            )));
        }
        if item.cost_price_centi > MAX_COST_PRICE_CENTI {
            return Err(BizError::ValidationFailed(format!(
                "明細{}: 原価が大きすぎます",
                i + 1
            )));
        }
        let product = product_repo::find_by_product_code(conn, &item.product_code)?
            .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;
        line_centis.push(cost_line_centi(
            i128::from(item.cost_price_centi),
            item.quantity,
            price_basis_quantity(product.product.stock_unit),
            &product.product.name,
        )?);
    }
    // 円の合計は最初の書込みの前に安全な整数の範囲で確かめる（共通規則 (c)、X8）
    check_safe_integer(i128::from(cost_total_yen(&line_centis)?), "合計金額")?;
    if let Some(sid) = req.supplier_id {
        if product_repo::find_supplier_by_id(conn, sid)?.is_none() {
            return Err(BizError::NotFound(format!(
                "取引先が見つかりません: {}",
                sid
            )));
        }
    }
    if let Some(wid) = req.wholesaler_id {
        find_wholesaler(conn, wid)?;
    }

    Ok(())
}

pub(super) fn write_receipt(
    tx: &rusqlite::Transaction<'_>,
    req: &ReceivingCreateRequest,
    normalized_key: String,
    fingerprint: String,
) -> Result<ReceivingCreateResult, BizError> {
    // ヘッダ INSERT（race condition 対策: DuplicateKey ハンドリング）
    let record_id = match receiving_repo::insert_receiving_record(
        tx,
        &crate::db::receiving_repo::NewReceivingRecord {
            supplier_id: req.supplier_id,
            receiving_date: req.receiving_date.clone(),
            wholesaler_id: req.wholesaler_id,
            note: req.note.clone(),
            idempotency_key: normalized_key.clone(),
            request_fingerprint: fingerprint.clone(),
        },
    ) {
        Ok(id) => id,
        Err(DbError::DuplicateKey(_)) => {
            // Race condition: 別スレッドが先に INSERT した
            let existing = receiving_repo::find_receiving_by_idempotency_key(tx, &normalized_key)?
                .ok_or_else(|| {
                    BizError::DatabaseError(DbError::QueryFailed(
                        "DuplicateKey後にレコードが見つかりません".to_string(),
                    ))
                })?;
            return replay_or_conflict(existing, &fingerprint);
        }
        Err(e) => return Err(BizError::DatabaseError(e)),
    };

    // 聞くことを取引の中で求め直し、答えと過不足も重なりも無く一致しなければ何も書かない（31 §12.3）
    let questions = receiving_questions(
        tx,
        req.wholesaler_id,
        &req.receiving_date,
        req.items.iter().map(|item| item.product_code.as_str()),
    )?;
    let mut asked: Vec<i64> = questions.counted.iter().map(|c| c.count_id).collect();
    let mut answered: Vec<i64> = req.count_answers.iter().map(|a| a.count_id).collect();
    asked.sort_unstable();
    answered.sort_unstable();
    if asked != answered
        || questions.year_end_cutoff.as_ref() != req.year_answer.as_ref().map(|a| &a.cutoff)
    {
        return Err(BizError::ValidationFailedAt {
            message: "在庫に入れる前に、確かめることがあります".to_string(),
            field: "receiving_questions".to_string(),
        });
    }
    let included: BTreeSet<i64> = req
        .count_answers
        .iter()
        .filter(|a| a.included)
        .map(|a| a.count_id)
        .collect();
    // 商品 → その分がもう入っている計数
    let in_count: BTreeMap<&str, i64> = questions
        .counted
        .iter()
        .filter(|c| included.contains(&c.count_id))
        .map(|c| (c.product_code.as_str(), c.count_id))
        .collect();

    // 明細 INSERT + 在庫変動
    let mut stock_warnings_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for item in &req.items {
        receiving_repo::insert_receiving_item(
            tx,
            &crate::db::receiving_repo::NewReceivingItem {
                receiving_record_id: record_id,
                product_code: item.product_code.clone(),
                quantity: item.quantity,
                cost_price_centi: item.cost_price_centi,
                next_year: req.year_answer.as_ref().map(|a| a.next_year),
                asked_cutoff: req.year_answer.as_ref().map(|a| a.cutoff.clone()),
            },
        )?;
        let outcome = apply_stock_change(
            tx,
            &item.product_code,
            &req.receiving_date,
            item.quantity,
            MovementType::Receiving,
            ReferenceType::ReceivingRecord,
            record_id,
            None,
            Some(
                in_count
                    .get(item.product_code.as_str())
                    .copied()
                    .unwrap_or(0),
            ),
        )?;
        if outcome.negative_stock_warning {
            let message = negative_stock_warning_message(&outcome);
            stock_warnings_map.insert((outcome.product_name, item.product_code.clone()), message);
        }
    }

    // 商品名の順、同じ名はキーの順。同じ商品は最後の 1 つ
    let stock_warnings: Vec<String> = stock_warnings_map.into_values().collect();

    // 操作ログ
    let detail = serde_json::json!({
        "record_type": "receiving_record",
        "record_id": record_id,
        "item_count": req.items.len(),
        "warning_count": stock_warnings.len(),
        "idempotency_key": normalized_key,
    });
    system_repo::insert_operation_log(
        tx,
        &crate::db::system_repo::NewOperationLog {
            operation_type: "receiving_create".to_string(),
            summary: format!("入庫記録作成（{}明細）", req.items.len()),
            detail_json: Some(detail.to_string()),
        },
    )?;

    Ok(ReceivingCreateResult {
        record_id,
        created: true,
        idempotent_replay: false,
        stock_warnings,
        cost_diffs: vec![],
    })
}

pub(super) fn detect_cost_diffs(
    conn: &DbConnection,
    req: &ReceivingCreateRequest,
    record_id: i64,
) -> Vec<CostDiff> {
    // SPEC-PRV-D8 / REQ-209: 保存済み入庫に影響させない COMMIT 後の差分検出。
    // 1 件でも読取りに失敗した場合は部分結果を返さず、警告を記録して空配列にする。
    let mut detected_cost_diffs = Vec::new();
    let mut detection_failed = false;
    for (index, item) in req.items.iter().enumerate() {
        match product_repo::find_by_product_code(conn, &item.product_code) {
            Ok(Some(product)) => {
                if item.cost_price_centi != product.product.cost_price_centi {
                    detected_cost_diffs.push(CostDiff {
                        product_code: item.product_code.clone(),
                        product_name: product.product.name,
                        master_cost_price_centi: product.product.cost_price_centi,
                        received_cost_price_centi: item.cost_price_centi,
                    });
                }
            }
            Ok(None) => {
                tracing::warn!(
                    line = index + 1,
                    record_id,
                    "入庫保存後の原価差分検出で商品が見つかりませんでした"
                );
                detection_failed = true;
                break;
            }
            Err(error) => {
                tracing::warn!(
                    kind = error.category(),
                    line = index + 1,
                    record_id,
                    "入庫保存後の原価差分検出に失敗しました"
                );
                detection_failed = true;
                break;
            }
        }
    }
    if detection_failed {
        vec![]
    } else {
        detected_cost_diffs
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::db::product_repo;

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

    #[test]
    fn test_create_receiving_req201_normal() {
        // REQ-201: 入庫記録 — 正常な入庫記録作成
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-001", 10);
        let supplier_id = create_test_supplier(&conn);

        let mut req = make_receiving_req("recv-key-1", vec![receiving_item("RCV-001", 5, 300)]);
        req.supplier_id = Some(supplier_id);

        let result = create_receiving(&mut conn, req).unwrap();
        assert!(result.created);
        assert!(!result.idempotent_replay);
        assert!(result.stock_warnings.is_empty());
        assert!(result.record_id > 0);

        // 在庫増加確認
        let p = product_repo::find_by_product_code(&conn, "RCV-001")
            .unwrap()
            .unwrap();
        assert_eq!(p.product.stock_quantity, 15);
    }

    #[test]
    fn test_create_receiving_req201_wholesaler_and_answers_are_saved_and_compared() {
        // REQ-201 / 31 §12.3・§12.8 / D-178・D-204: 問屋は一覧と詳細に出る。問屋と 2 つの答えは照合値に入る
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-W", 0);
        let wholesaler_id = wholesaler(&conn, Some("12-20"));
        count(&mut conn, "RCV-W", 2, "2026-12-24");

        // 無い問屋
        let mut req = make_receiving_req("no-wholesaler", vec![receiving_item("RCV-W", 2, 300)]);
        req.wholesaler_id = Some(99_999);
        assert!(matches!(
            create_receiving(&mut conn, req),
            Err(BizError::NotFound(_))
        ));
        assert_eq!(write_surface(&conn, &["receiving_records"])[0], 0);

        let asked = Some(wholesaler_id);
        let req = answered(
            &conn,
            "key",
            "RCV-W",
            2,
            "2026-12-24",
            asked,
            Some(true),
            Some(true),
        );
        let saved = create_receiving(&mut conn, req.clone()).unwrap();
        let detail =
            crate::biz::inventory_service::get_receiving_record(&conn, saved.record_id).unwrap();
        assert_eq!(detail.wholesaler_name.as_deref(), Some("問屋 A"));
        let plain = answered(&conn, "plain", "RCV-W", 1, "2026-12-25", None, None, None);
        let plain = create_receiving(&mut conn, plain).unwrap();
        let listed = receiving_repo::list_receiving_records(
            &conn,
            &crate::db::ListQuery {
                page: 1,
                per_page: 10,
                date_from: None,
                date_to: None,
            },
        )
        .unwrap()
        .items;
        let name = |id: i64| {
            let row = listed.iter().find(|r| r.id == id).unwrap();
            row.wholesaler_name.as_deref()
        };
        assert_eq!(name(saved.record_id), Some("問屋 A"));
        assert_eq!(name(plain.record_id), None);

        // 同じ key の再送: 同じ内容は、後で数え直しても前の結果を返す。問屋か答えが違えば拒む
        count(&mut conn, "RCV-W", 7, "2026-12-26");
        let replay = create_receiving(&mut conn, req.clone()).unwrap();
        assert_eq!(
            (replay.idempotent_replay, replay.record_id),
            (true, saved.record_id)
        );
        let changes: [fn(&mut ReceivingCreateRequest); 7] = [
            |req| req.wholesaler_id = None,
            |req| req.year_answer = None,
            |req| req.year_answer.as_mut().unwrap().next_year = false,
            |req| req.year_answer.as_mut().unwrap().cutoff = "11-30".into(),
            |req| req.count_answers.clear(),
            |req| req.count_answers[0].included = false,
            |req| req.count_answers[0].count_id += 1,
        ];
        for (index, change) in changes.iter().enumerate() {
            let mut other = req.clone();
            change(&mut other);
            assert!(
                matches!(
                    create_receiving(&mut conn, other),
                    Err(BizError::IdempotencyConflict(_))
                ),
                "{index}"
            );
        }
    }

    /// 明細の、入れた時の前と後
    fn around(conn: &DbConnection, id: i64) -> Vec<(String, Option<i64>, Option<i64>)> {
        let detail = crate::biz::inventory_service::get_receiving_record(conn, id).unwrap();
        let items = detail.items.into_iter();
        items
            .map(|i| (i.product_code, i.stock_before, i.stock_after))
            .collect()
    }

    #[test]
    fn test_receiving_record_req201_before_equals_after_when_already_counted() {
        // REQ-201 / 21 §10.2 / D-204: もう数えた分は、入れても在庫が増えない。前と後は同じ
        let (_dir, mut conn) = setup_test_db();
        for code in ["A", "B"] {
            create_test_product(&conn, code, 2);
            count(&mut conn, code, 5, "2026-12-26");
        }
        let plain = make_receiving_req("plain", vec![receiving_item("A", 1, 300)]);
        let plain = ReceivingCreateRequest {
            receiving_date: "2026-12-27".into(),
            ..plain
        };
        let first = create_receiving(&mut conn, plain).unwrap().record_id;
        let yes = answered(&conn, "yes", "A", 3, "2026-12-25", None, None, Some(true));
        let yes = create_receiving(&mut conn, yes).unwrap().record_id;
        let no = answered(&conn, "no", "B", 3, "2026-12-25", None, None, Some(false));
        let no = create_receiving(&mut conn, no).unwrap().record_id;
        assert_eq!(around(&conn, first), [("A".into(), Some(5), Some(6))]);
        assert_eq!(around(&conn, yes), [("A".into(), Some(6), Some(6))]);
        assert_eq!(around(&conn, no), [("B".into(), Some(5), Some(8))]);
    }

    #[test]
    fn test_receiving_record_req208_canceled_keeps_stock_at_entry() {
        // REQ-208 / 21 §10.2: 取り消した記録でも、入れた時の前と後を出す
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 2);
        let req = make_receiving_req("key", vec![receiving_item("A", 3, 300)]);
        let id = create_receiving(&mut conn, req).unwrap().record_id;
        crate::biz::inventory_service::cancel_inventory_record(
            &mut conn,
            crate::biz::inventory_service::ReferenceType::ReceivingRecord,
            id,
        )
        .unwrap();
        assert_eq!(around(&conn, id), [("A".into(), Some(2), Some(5))]);
    }

    fn wholesaler(conn: &DbConnection, cutoff: Option<&str>) -> i64 {
        crate::biz::product_service::create_wholesaler(conn, "問屋 A", cutoff)
            .unwrap()
            .id
    }

    /// `date` に `value` と数える。戻りは計数の id
    fn count(conn: &mut DbConnection, code: &str, value: i64, date: &str) -> i64 {
        use crate::biz::stocktake_service::{save_stock_count, SaveStockCountRequest};
        let request = SaveStockCountRequest {
            product_code: code.to_string(),
            count_value: value,
            business_date: date.to_string(),
        };
        save_stock_count(conn, &request, date).unwrap();
        inventory_repo::find_latest_stock_count(conn, code, None)
            .unwrap()
            .unwrap()
            .id
    }

    /// 聞かれたことに答えた 1 明細の要求。聞かれないはずの答えは None
    #[allow(clippy::too_many_arguments)]
    fn answered(
        conn: &DbConnection,
        key: &str,
        code: &str,
        quantity: i64,
        date: &str,
        wholesaler_id: Option<i64>,
        next_year: Option<bool>,
        included: Option<bool>,
    ) -> ReceivingCreateRequest {
        let asked = receiving_questions(conn, wholesaler_id, date, [code]).unwrap();
        assert_eq!(
            (asked.year_end_cutoff.is_some(), asked.counted.len()),
            (next_year.is_some(), usize::from(included.is_some())),
            "{asked:?}"
        );
        ReceivingCreateRequest {
            receiving_date: date.to_string(),
            wholesaler_id,
            year_answer: asked
                .year_end_cutoff
                .zip(next_year)
                .map(|(cutoff, next_year)| YearAnswer { cutoff, next_year }),
            count_answers: asked
                .counted
                .iter()
                .zip(included)
                .map(|(count, included)| CountAnswer {
                    count_id: count.count_id,
                    included,
                })
                .collect(),
            ..make_receiving_req(key, vec![receiving_item(code, quantity, 10_000)])
        }
    }

    /// 在庫と、数え直しの範囲
    fn stock(conn: &DbConnection, code: &str) -> (i64, Option<(i64, i64)>) {
        let derived = crate::biz::stock_ledger::derive_stock(conn, code).unwrap();
        assert_eq!(stock_of(conn, code), derived.stock);
        (derived.stock, derived.range)
    }

    fn dispose(conn: &mut DbConnection, code: &str, date: &str) {
        let request = serde_json::from_value(serde_json::json!({
            "idempotency_key": format!("dispose-{date}"), "disposal_date": date,
            "items": [{ "product_code": code, "quantity": 1,
                "cost_price_centi": 10_000 }],
        }))
        .unwrap();
        crate::biz::inventory_service::create_disposal(conn, request).unwrap();
    }

    #[test]
    fn test_receiving_req201_included_answer_does_not_add_again() {
        // REQ-201・205 / SPEC-STK-CNT-D3 の入庫の行 / 31 §12.3 / D-204・TD-1769
        use crate::biz::stocktake_service::{
            get_stocktake_record, start_stocktake, test_support::complete_as_shown,
        };
        // 1 つを先に棚へ出して 3 と数え、次の日に、届いた日で入れる（入れる日で聞くと聞かれないよう、過ぎた年の日付）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 2);
        let id = count(&mut conn, "A", 3, "2025-12-26");
        let asked = receiving_questions(&conn, None, "2025-12-24", ["A", "A"]).unwrap();
        assert_eq!(
            asked,
            ReceivingQuestions {
                year_end_cutoff: None,
                counted: vec![CountedProduct {
                    product_code: "A".into(),
                    count_id: id,
                    count_value: 3,
                    business_date: "2025-12-26".into(),
                }],
            }
        );
        let req = answered(&conn, "in", "A", 1, "2025-12-24", None, None, Some(true));
        create_receiving(&mut conn, req).unwrap();
        assert_eq!(stock(&conn, "A"), (3, None));
        // 聞く順は、受けた順（伝票の行の順）。同じ商品は 1 回だけ
        create_test_product(&conn, "B", 2);
        count(&mut conn, "B", 2, "2025-12-26");
        let asked = receiving_questions(&conn, None, "2025-12-24", ["B", "A", "B"]).unwrap();
        let order: Vec<_> = asked
            .counted
            .iter()
            .map(|c| c.product_code.as_str())
            .collect();
        assert_eq!(order, ["B", "A"]);
        // その後に数え直すと、答えは新しい数に影響しない
        count(&mut conn, "A", 5, "2025-12-27");
        assert_eq!(stock(&conn, "A"), (5, None));

        // 棚の 5 つと、箱のままの翌年の 3 つを合わせて 8 と数え、後で 12/24 着で入れる
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "B", 5);
        conn.execute("UPDATE products SET cost_price_centi = 10000", [])
            .unwrap();
        let house = Some(wholesaler(&conn, Some("12-20")));
        let st_id = start_stocktake(&mut conn).unwrap().id;
        conn.execute(
            "UPDATE stocktakes SET started_at = '2026-12-01T09:00:00'",
            [],
        )
        .unwrap();
        count(&mut conn, "B", 8, "2026-12-28");
        let yes = Some(true);
        let req = answered(&conn, "box", "B", 3, "2026-12-24", house, yes, yes);
        create_receiving(&mut conn, req).unwrap();
        assert_eq!(stock(&conn, "B"), (8, None));
        complete_as_shown(&mut conn, st_id, "2026-12-31", "2027-01-05").unwrap();
        let total = get_stocktake_record(&conn, st_id).unwrap().total_cost;
        assert_eq!(total, Some(500));

        // 残る限界（ADR D3）: 先に棚へ出した 1 つが売れてから 3 と数えて「まだ」と答えると、1 つ多い。打ち直すと直る
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "C", 3);
        count(&mut conn, "C", 3, "2026-12-26");
        let no = Some(false);
        let req = answered(&conn, "sold", "C", 1, "2026-12-24", None, None, no);
        create_receiving(&mut conn, req).unwrap();
        assert_eq!(stock(&conn, "C"), (4, None));
        count(&mut conn, "C", 3, "2026-12-27");
        assert_eq!(stock(&conn, "C"), (3, None));
    }

    #[test]
    fn test_receiving_req201_reentry_after_count_asks_again() {
        // REQ-201・208 / 31 §12.3 / D-204: 数えた後に取り消して入れ直すと、もう一度聞く
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 3);
        let first = make_receiving_req("first", vec![receiving_item("A", 1, 10_000)]);
        let first = create_receiving(&mut conn, first).unwrap();
        count(&mut conn, "A", 4, "2026-12-26");
        crate::biz::inventory_service::cancel_inventory_record(
            &mut conn,
            ReferenceType::ReceivingRecord,
            first.record_id,
        )
        .unwrap();
        assert_eq!(stock(&conn, "A"), (4, None));
        let yes = Some(true);
        let again = answered(&conn, "again", "A", 1, "2026-04-07", None, None, yes);
        create_receiving(&mut conn, again).unwrap();
        assert_eq!(stock(&conn, "A"), (4, None));
    }

    #[test]
    fn test_receiving_req201_not_included_answer_adds_without_recheck() {
        // REQ-201 / 31 §12.3 / D-204: 「まだ」の分は、数えた日より前でも同じ日でも足す。数え直しにしない
        for (counted, included, quantity, arrived, expected) in [
            // 開けていない箱の 1 つ
            (2, false, 1, "2026-12-24", 3),
            // 数えた日に 5 つ入れる
            (3, false, 5, "2026-12-26", 8),
            (3, true, 5, "2026-12-26", 3),
        ] {
            let (_dir, mut conn) = setup_test_db();
            create_test_product(&conn, "A", 2);
            count(&mut conn, "A", counted, "2026-12-26");
            let answer = Some(included);
            let req = answered(&conn, "in", "A", quantity, arrived, None, None, answer);
            create_receiving(&mut conn, req).unwrap();
            assert_eq!(stock(&conn, "A"), (expected, None), "{arrived} {included}");
        }
        // 数えた日の次の日に届いた分と、数えたことの無い品は、聞かずに足す
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 2);
        create_test_product(&conn, "N", 2);
        count(&mut conn, "A", 3, "2026-12-26");
        for (code, expected) in [("A", 4), ("N", 3)] {
            let req = answered(&conn, code, code, 1, "2026-12-27", None, None, None);
            create_receiving(&mut conn, req).unwrap();
            assert_eq!(stock(&conn, code), (expected, None));
        }
    }

    #[test]
    fn test_receiving_req201_each_product_gets_its_own_answer() {
        // REQ-201・205 / SPEC-STK-CNT-D3 / 31 §12.3 / D-204: 1 つの仕入れに「はい」の A・「まだ」の B・聞かれない C が
        // 混ざっても、答えは商品ごとに当たる
        use crate::biz::stocktake_service::{preview_completion, start_stocktake};
        let (_dir, mut conn) = setup_test_db();
        for code in ["A", "B", "C"] {
            create_test_product(&conn, code, 5);
        }
        conn.execute("UPDATE products SET cost_price_centi = 10000", [])
            .unwrap();
        let house = wholesaler(&conn, Some("12-20"));
        let stocktake_id = start_stocktake(&mut conn).unwrap().id;
        conn.execute(
            "UPDATE stocktakes SET started_at = '2026-12-01T09:00:00'",
            [],
        )
        .unwrap();
        // A は棚の 5 つと箱の 3 つを数えた。B の箱は数えていない。C は届く前に数えた
        let a = count(&mut conn, "A", 8, "2026-12-28");
        let b = count(&mut conn, "B", 5, "2026-12-28");
        count(&mut conn, "C", 5, "2026-12-20");

        // 答えは、商品の順と逆に渡す
        let answer = |count_id, included| CountAnswer { count_id, included };
        let items = [("A", 3), ("B", 3), ("C", 4)];
        let req = ReceivingCreateRequest {
            receiving_date: "2026-12-24".into(),
            wholesaler_id: Some(house),
            year_answer: Some(YearAnswer {
                cutoff: "12-20".into(),
                next_year: true,
            }),
            count_answers: vec![answer(b, false), answer(a, true)],
            ..make_receiving_req(
                "mixed",
                items
                    .map(|(code, quantity)| receiving_item(code, quantity, 10_000))
                    .to_vec(),
            )
        };
        create_receiving(&mut conn, req).unwrap();

        let stocks = ["A", "B", "C"].map(|code| stock(&conn, code));
        assert_eq!(stocks, [(8, None), (8, None), (9, None)]);
        let in_counts = conn
            .prepare(
                "SELECT product_code, in_count_id FROM inventory_movements
                 WHERE reference_type = 'receiving_record' ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<(String, Option<i64>)>, _>>()
            .unwrap();
        assert_eq!(
            in_counts,
            [
                ("A".into(), Some(a)),
                ("B".into(), Some(0)),
                ("C".into(), Some(0))
            ]
        );
        // 翌年の 3・3・4 を引いて、5 個ずつ × 100 円
        let shown = preview_completion(
            &conn,
            stocktake_id,
            "2026-12-31",
            &Default::default(),
            &[],
            "2027-01-05",
        )
        .unwrap();
        assert_eq!(shown.total_cost, Some(1_500));
    }

    #[test]
    fn test_receiving_req205_answer_belongs_to_its_count() {
        // REQ-205 / SPEC-STK-CNT-D3 / D-204: 「はい」はその計数への答え。計数を取り消せば、前の計数とは日付で決める
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 0);
        count(&mut conn, "A", 2, "2026-12-25");
        let second = count(&mut conn, "A", 3, "2026-12-27");
        let yes = Some(true);
        let req = answered(&conn, "in", "A", 1, "2026-12-26", None, None, yes);
        create_receiving(&mut conn, req).unwrap();
        assert_eq!(stock(&conn, "A"), (3, None));

        crate::biz::stocktake_service::cancel_stock_count(&mut conn, second).unwrap();
        // 前の 2 には、次の日に届いた 1 つが入っていない。1 つ捨てて 2
        dispose(&mut conn, "A", "2026-12-28");
        assert_eq!(stock(&conn, "A"), (2, None));
        // 届いた日が前の計数と同じ日なら、前後が決まらない
        conn.execute(
            "UPDATE inventory_movements SET business_date = '2026-12-25'
             WHERE movement_type = 'receiving'",
            [],
        )
        .unwrap();
        let derived = crate::biz::stock_ledger::derive_stock(&conn, "A").unwrap();
        assert_eq!(derived.range, Some((1, 2)));
    }

    #[test]
    fn test_receiving_req201_refuses_unanswered_questions() {
        // REQ-201 / 31 §12.3 / D-204: 聞くことと答えが、過不足も重なりも無く一致しなければ、何も書かない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "A", 2);
        create_test_product(&conn, "N", 2);
        let house = wholesaler(&conn, Some("12-20"));
        let old = count(&mut conn, "A", 3, "2026-12-25");
        let latest = count(&mut conn, "A", 3, "2026-12-26");
        let yes = Some(true);
        let good = answered(&conn, "in", "A", 1, "2026-12-24", Some(house), yes, yes);
        let not_asked = answered(&conn, "in", "N", 1, "2026-12-20", Some(house), None, None);
        let count_answer = |count_id, included| CountAnswer { count_id, included };
        let year = |cutoff: &str| {
            Some(YearAnswer {
                cutoff: cutoff.to_string(),
                next_year: true,
            })
        };
        let with_year = |year_answer| ReceivingCreateRequest {
            year_answer,
            ..good.clone()
        };
        let with_counts = |count_answers| ReceivingCreateRequest {
            count_answers,
            ..good.clone()
        };
        let tables = [
            "receiving_records",
            "receiving_items",
            "inventory_movements",
            "operation_logs",
        ];
        let before = write_surface(&conn, &tables);
        for (case, req) in [
            ("年の答えが無い", with_year(None)),
            ("違う境への答え", with_year(year("11-30"))),
            ("数の答えが無い", with_counts(vec![])),
            (
                "前の計数への答え",
                with_counts(vec![count_answer(old, true)]),
            ),
            (
                "両方の答え",
                with_counts(vec![
                    count_answer(latest, true),
                    count_answer(latest, false),
                ]),
            ),
            (
                "余った数の答え",
                with_counts(vec![count_answer(latest, true), count_answer(old, true)]),
            ),
            (
                "聞いていない年の答え",
                ReceivingCreateRequest {
                    year_answer: year("12-20"),
                    ..not_asked.clone()
                },
            ),
            (
                "聞いていない数の答え",
                ReceivingCreateRequest {
                    count_answers: vec![count_answer(latest, false)],
                    ..not_asked.clone()
                },
            ),
        ] {
            let result = create_receiving(&mut conn, req);
            assert!(
                matches!(&result, Err(BizError::ValidationFailedAt { field, .. })
                    if field == "receiving_questions"),
                "{case}: {result:?}"
            );
            assert_eq!(write_surface(&conn, &tables), before, "{case}");
        }

        // 聞いた後に数え直すか、店が境を直すと、前の答えでは入らない
        let again = count(&mut conn, "A", 3, "2026-12-27");
        assert!(create_receiving(&mut conn, good.clone()).is_err());
        let recounted = with_counts(vec![count_answer(again, true)]);
        crate::biz::product_service::update_wholesaler(&conn, house, "問屋 A", Some("11-30"))
            .unwrap();
        assert!(create_receiving(&mut conn, recounted.clone()).is_err());
        assert_eq!(write_surface(&conn, &tables), before);
        let now = ReceivingCreateRequest {
            year_answer: year("11-30"),
            ..recounted
        };
        create_receiving(&mut conn, now).unwrap();
        assert_eq!(stock(&conn, "A"), (3, None));
    }

    #[test]
    fn test_receiving_req201_asks_year_only_after_cutoff() {
        // REQ-201 / 31 §12.3 / D-178・D-204: 年内か翌年かは、届いた日の月日が問屋の境より後のときだけ聞く
        let (_dir, conn) = setup_test_db();
        let house = wholesaler(&conn, Some("12-20"));
        let asked = |wholesaler_id, date: &str| {
            receiving_questions(&conn, wholesaler_id, date, [])
                .unwrap()
                .year_end_cutoff
        };
        assert_eq!(asked(Some(house), "2026-12-20"), None);
        assert_eq!(asked(Some(house), "2026-12-21").as_deref(), Some("12-20"));
        assert_eq!(asked(Some(house), "2026-12-31").as_deref(), Some("12-20"));
        assert_eq!(asked(Some(house), "2027-01-01"), None);
        assert_eq!(asked(None, "2026-12-31"), None);
        crate::biz::product_service::update_wholesaler(&conn, house, "問屋 A", None).unwrap();
        assert_eq!(asked(Some(house), "2026-12-31"), None);
        assert!(matches!(
            receiving_questions(&conn, Some(99_999), "2026-12-31", []),
            Err(BizError::NotFound(_))
        ));
        for bad in ["2026/12/31", "2026-02-30", ""] {
            assert!(matches!(
                receiving_questions(&conn, None, bad, []),
                Err(BizError::ValidationFailed(_))
            ));
        }
    }

    #[test]
    fn test_create_receiving_req201_idempotent_replay() {
        // REQ-201: 入庫記録 — 同じキー+同じ内容 → replay（副作用ゼロ）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-002", 10);

        let req = make_receiving_req("recv-key-2", vec![receiving_item("RCV-002", 3, 200)]);
        let r1 = create_receiving(&mut conn, req.clone()).unwrap();
        assert!(r1.created);

        // 操作ログ数を記録
        let log_count_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM operation_logs", [], |r| r.get(0))
            .unwrap();

        let r2 = create_receiving(&mut conn, req).unwrap();
        assert!(!r2.created);
        assert!(r2.idempotent_replay);
        assert_eq!(r2.record_id, r1.record_id);
        assert!(r2.stock_warnings.is_empty());

        // 副作用ゼロ: 在庫は1回目の+3のみ
        let p = product_repo::find_by_product_code(&conn, "RCV-002")
            .unwrap()
            .unwrap();
        assert_eq!(p.product.stock_quantity, 13);

        // 副作用ゼロ: operation_logs 増えていないこと
        let log_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM operation_logs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(log_count_before, log_count_after);
    }

    #[test]
    fn test_create_receiving_req201_idempotency_conflict() {
        // REQ-201: 入庫記録 — 同じキー+異なる内容 → IdempotencyConflict
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-003", 10);

        let req1 = make_receiving_req("recv-key-3", vec![receiving_item("RCV-003", 3, 200)]);
        create_receiving(&mut conn, req1).unwrap();

        let req2 = make_receiving_req("recv-key-3", vec![receiving_item("RCV-003", 5, 200)]);
        let result = create_receiving(&mut conn, req2);
        assert!(matches!(result, Err(BizError::IdempotencyConflict(_))));
    }

    #[test]
    fn test_receiving_req209_cost_diff_compares_centi() {
        // REQ-209 / 31 §12.3 / Matrix C8: 原価差分は 1/100 円どうしの完全一致（83.33 と 83.34 を区別する）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "C8-A", 10);
        conn.execute(
            "UPDATE products SET cost_price_centi = 8333 WHERE product_code = 'C8-A'",
            [],
        )
        .unwrap();
        let diff = create_receiving(
            &mut conn,
            make_receiving_req("c8-diff", vec![receiving_item("C8-A", 1, 8334)]),
        )
        .unwrap();
        assert_eq!(diff.cost_diffs.len(), 1);
        assert_eq!(diff.cost_diffs[0].master_cost_price_centi, 8333);
        assert_eq!(diff.cost_diffs[0].received_cost_price_centi, 8334);
        let same = create_receiving(
            &mut conn,
            make_receiving_req("c8-same", vec![receiving_item("C8-A", 1, 8333)]),
        )
        .unwrap();
        assert!(same.cost_diffs.is_empty());
    }

    #[test]
    fn test_receiving_req201_fingerprint_distinguishes_centi_cost() {
        // REQ-201 / 31 §12.8 / Matrix C9: fingerprint は 1/100 円の原価を区別し、冪等の再送と扱わない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "C9-A", 10);
        let req = |cost: i64| make_receiving_req("c9-key", vec![receiving_item("C9-A", 1, cost)]);
        create_receiving(&mut conn, req(8333)).unwrap();
        let result = create_receiving(&mut conn, req(8334));
        assert!(
            matches!(result, Err(BizError::IdempotencyConflict(_))),
            "{result:?}"
        );
    }

    #[test]
    fn test_create_receiving_req201_validation_empty_key() {
        // REQ-201: 入庫記録 — バリデーション: 空白のみの冪等性キー → エラー
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-004", 10);

        let req = make_receiving_req("   ", vec![receiving_item("RCV-004", 1, 100)]);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_create_receiving_req201_validation_empty_items() {
        // REQ-201: 入庫記録 — バリデーション: 空の明細 → エラー
        let (_dir, mut conn) = setup_test_db();

        let req = make_receiving_req("recv-key-5", vec![]);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_create_receiving_req201_validation_quantity_zero() {
        // REQ-201: 入庫記録 — バリデーション: 数量 <= 0 → エラー
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-006", 10);

        let req = make_receiving_req("recv-key-6", vec![receiving_item("RCV-006", 0, 100)]);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_create_receiving_req201_validation_negative_cost() {
        // REQ-201: 入庫記録 — バリデーション: 原価 < 0 → エラー
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-007", 10);

        let req = make_receiving_req("recv-key-7", vec![receiving_item("RCV-007", 1, -1)]);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    }

    #[test]
    fn test_create_receiving_req201_validation_product_not_found() {
        // REQ-201: 入庫記録 — バリデーション: 存在しない商品 → NotFound
        let (_dir, mut conn) = setup_test_db();

        let req = make_receiving_req("recv-key-8", vec![receiving_item("NONEXIST", 1, 100)]);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    #[test]
    fn test_create_receiving_req201_validation_supplier_not_found() {
        // REQ-201: 入庫記録 — バリデーション: 存在しない取引先 → NotFound
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-009", 10);

        let mut req = make_receiving_req("recv-key-9", vec![receiving_item("RCV-009", 1, 100)]);
        req.supplier_id = Some(99999);
        let result = create_receiving(&mut conn, req);
        assert!(matches!(result, Err(BizError::NotFound(_))));
    }

    #[test]
    fn test_create_receiving_req201_operation_log() {
        // REQ-201 / UI-11c-D7: 入庫記録の operation_log が関連記録 contract を満たすこと
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-010", 10);

        let req = make_receiving_req("recv-key-10", vec![receiving_item("RCV-010", 3, 200)]);
        let result = create_receiving(&mut conn, req).unwrap();

        let (op_type, detail_str): (String, String) = conn
            .query_row(
                "SELECT operation_type, detail_json FROM operation_logs ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(op_type, "receiving_create");

        let detail: serde_json::Value = serde_json::from_str(&detail_str).unwrap();
        assert_eq!(detail["record_type"], "receiving_record");
        assert!(detail["record_id"].is_number());
        assert_eq!(detail["record_id"].as_i64(), Some(result.record_id));
        assert_eq!(detail["item_count"], 1);
        assert_eq!(detail["warning_count"], 0);
        assert_eq!(detail["idempotency_key"], "recv-key-10");
    }

    #[test]
    fn test_create_receiving_req201_idempotent_replay_after_product_change() {
        // REQ-201: 入庫記録 — P2-1回帰: 初回成功後にマスタが変わっても冪等リプレイが成立する
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "REPLAY-P1", 10);
        let supplier_id = create_test_supplier(&conn);

        let mut req = make_receiving_req(
            "replay-after-change",
            vec![receiving_item("REPLAY-P1", 5, 200)],
        );
        req.supplier_id = Some(supplier_id);

        // 初回成功
        let r1 = create_receiving(&mut conn, req.clone()).unwrap();
        assert!(r1.created);

        // 子テーブルから順に削除して find_by_product_code が None を返す状態を作る
        // 順序が正しくなければ NotFound エラーになるため、回帰検知が確実
        conn.execute(
            "DELETE FROM inventory_movements WHERE product_code = ?1",
            rusqlite::params!["REPLAY-P1"],
        )
        .unwrap();
        conn.execute(
            "DELETE FROM receiving_items WHERE product_code = ?1",
            rusqlite::params!["REPLAY-P1"],
        )
        .unwrap();
        let deleted = conn
            .execute(
                "DELETE FROM products WHERE product_code = ?1",
                rusqlite::params!["REPLAY-P1"],
            )
            .unwrap();
        assert_eq!(deleted, 1);
        assert!(product_repo::find_by_product_code(&conn, "REPLAY-P1")
            .unwrap()
            .is_none());

        // 同一キーで再送 → replay が成立する（NotFound にならない）
        let r2 = create_receiving(&mut conn, req).unwrap();
        assert!(!r2.created);
        assert!(r2.idempotent_replay);
        assert_eq!(r2.record_id, r1.record_id);
    }

    #[test]
    fn test_create_receiving_req201_stock_increase_multiple_items() {
        // REQ-201: 入庫記録 — 複数明細の在庫増加が正しく反映されること
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "RCV-011A", 5);
        create_test_product(&conn, "RCV-011B", 3);

        let req = make_receiving_req(
            "recv-key-11",
            vec![
                receiving_item("RCV-011A", 10, 100),
                receiving_item("RCV-011B", 7, 200),
            ],
        );
        let result = create_receiving(&mut conn, req).unwrap();
        assert!(result.created);

        let pa = product_repo::find_by_product_code(&conn, "RCV-011A")
            .unwrap()
            .unwrap();
        assert_eq!(pa.product.stock_quantity, 15);

        let pb = product_repo::find_by_product_code(&conn, "RCV-011B")
            .unwrap()
            .unwrap();
        assert_eq!(pb.product.stock_quantity, 10);
    }

    #[test]
    fn test_receiving_req209_req700_cost_warning_omits_input() {
        let (_dir, conn) = setup_test_db();
        let req = make_receiving_req("warn", vec![receiving_item("PRIVATE-MISSING", 1, 500)]);
        let (diffs, log) = crate::test_tracing::capture(|| detect_cost_diffs(&conn, &req, 73));
        assert!(diffs.is_empty());
        assert!(log.contains("record_id=73") && !log.contains("PRIVATE-MISSING"));
        let empty_db = rusqlite::Connection::open_in_memory().unwrap();
        let (diffs, log) = crate::test_tracing::capture(|| detect_cost_diffs(&empty_db, &req, 74));
        assert!(diffs.is_empty());
        assert!(log.contains("QueryFailed") && !log.contains("PRIVATE-MISSING"));
    }

    #[test]
    fn test_create_receiving_req209_detects_cost_diff() {
        // REQ-209 / SPEC-PRV-D8: マスタ原価との差を完全一致比較で検出する
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "PRVC-A", 10);
        create_test_product(&conn, "PRVC-B", 20);
        conn.execute(
            "UPDATE products SET cost_price_centi = 50000 WHERE product_code IN ('PRVC-A', 'PRVC-B')",
            [],
        )
        .unwrap();

        let req = make_receiving_req(
            "req209-detect",
            vec![
                receiving_item("PRVC-A", 2, 50100),
                receiving_item("PRVC-B", 3, 49900),
            ],
        );
        let result = create_receiving(&mut conn, req).unwrap();

        assert!(result.created);
        assert!(!result.idempotent_replay);
        assert_eq!(result.cost_diffs.len(), 2);
        assert_eq!(result.cost_diffs[0].product_code, "PRVC-A");
        assert_eq!(result.cost_diffs[0].product_name, "テスト商品 PRVC-A");
        assert_eq!(result.cost_diffs[0].master_cost_price_centi, 50000);
        assert_eq!(result.cost_diffs[0].received_cost_price_centi, 50100);
        assert_eq!(result.cost_diffs[1].product_code, "PRVC-B");
        assert_eq!(result.cost_diffs[1].product_name, "テスト商品 PRVC-B");
        assert_eq!(result.cost_diffs[1].master_cost_price_centi, 50000);
        assert_eq!(result.cost_diffs[1].received_cost_price_centi, 49900);

        let record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM receiving_records WHERE id = ?1",
                [result.record_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(record_count, 1);
        assert_eq!(
            product_repo::find_by_product_code(&conn, "PRVC-A")
                .unwrap()
                .unwrap()
                .product
                .stock_quantity,
            12
        );
        assert_eq!(
            product_repo::find_by_product_code(&conn, "PRVC-B")
                .unwrap()
                .unwrap()
                .product
                .stock_quantity,
            23
        );
    }

    #[test]
    fn test_create_receiving_req209_no_diff_when_cost_matches() {
        // REQ-209 / SPEC-PRV-D8: 原価が完全一致する商品は差分に含めない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "PRVC-MATCH", 10);
        conn.execute(
            "UPDATE products SET cost_price_centi = 50000 WHERE product_code = 'PRVC-MATCH'",
            [],
        )
        .unwrap();

        let result = create_receiving(
            &mut conn,
            make_receiving_req("req209-match", vec![receiving_item("PRVC-MATCH", 1, 50000)]),
        )
        .unwrap();

        assert!(result.created);
        assert!(result.cost_diffs.is_empty());
    }

    #[test]
    fn test_create_receiving_req209_empty_on_idempotent_replay() {
        // REQ-209 / SPEC-PRV-D8: 冪等 replay では原価差分を再提示しない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "PRVC-REPLAY", 10);
        conn.execute(
            "UPDATE products SET cost_price_centi = 50000 WHERE product_code = 'PRVC-REPLAY'",
            [],
        )
        .unwrap();
        let req = make_receiving_req(
            "req209-replay",
            vec![receiving_item("PRVC-REPLAY", 1, 50100)],
        );

        let created = create_receiving(&mut conn, req.clone()).unwrap();
        assert!(created.created);
        assert_eq!(created.cost_diffs.len(), 1);

        let replay = create_receiving(&mut conn, req).unwrap();
        assert!(!replay.created);
        assert!(replay.idempotent_replay);
        assert!(replay.cost_diffs.is_empty());
    }

    #[test]
    fn test_create_receiving_req209_cost_diff_detection_does_not_affect_save_tx() {
        // REQ-209 / SPEC-PRV-D8: 差分があっても入庫保存の成果物はすべて確定する
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "PRVC-TX", 10);
        conn.execute(
            "UPDATE products SET cost_price_centi = 50000 WHERE product_code = 'PRVC-TX'",
            [],
        )
        .unwrap();

        let result = create_receiving(
            &mut conn,
            make_receiving_req("req209-tx", vec![receiving_item("PRVC-TX", 4, 50100)]),
        )
        .unwrap();

        assert!(result.created);
        assert_eq!(result.cost_diffs.len(), 1);
        let record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM receiving_records WHERE id = ?1",
                [result.record_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(record_count, 1);
        let item_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM receiving_items WHERE receiving_record_id = ?1 AND product_code = 'PRVC-TX' AND quantity = 4 AND cost_price_centi = 50100",
                [result.record_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(item_count, 1);
        assert_eq!(
            product_repo::find_by_product_code(&conn, "PRVC-TX")
                .unwrap()
                .unwrap()
                .product
                .stock_quantity,
            14
        );
        let log_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'receiving_create'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(log_count, 1);
    }

    // -----------------------------------------------------------------------
    // 入力の上限と安全な整数の範囲（共通規則 SPEC-UNIT-D11 の続き、X1・X3・X6・X8）
    // -----------------------------------------------------------------------

    const RECEIVING_TABLES: [&str; 4] = [
        "receiving_records",
        "receiving_items",
        "inventory_movements",
        "operation_logs",
    ];

    #[test]
    fn test_create_receiving_req201_quantity_and_cost_limits() {
        // REQ-201 / X1・X6: 1 明細の数量は 9999999、原価は 999999 まで。1 つ外は何も書かない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "LIM-R", 0);
        create_receiving(
            &mut conn,
            make_receiving_req(
                "lim-r-ok",
                vec![receiving_item("LIM-R", 9_999_999, 99_999_999)],
            ),
        )
        .unwrap();
        assert_eq!(stock_of(&conn, "LIM-R"), 9_999_999);

        for (key, quantity, cost, message) in [
            ("lim-r-qty", 10_000_000, 300, "明細2: 数量が大きすぎます"),
            ("lim-r-cost", 1, 100_000_000, "明細2: 原価が大きすぎます"),
        ] {
            let before = write_surface(&conn, &RECEIVING_TABLES);
            let result = create_receiving(
                &mut conn,
                make_receiving_req(
                    key,
                    vec![
                        receiving_item("LIM-R", 1, 300),
                        receiving_item("LIM-R", quantity, cost),
                    ],
                ),
            );
            assert_rejected_without_writes(&conn, &RECEIVING_TABLES, &before, result, message);
        }
    }

    #[test]
    fn test_create_receiving_req201_stock_limit_rolls_back_whole_tx() {
        // REQ-201 / X3: 計算の後の在庫が 999999999 を超えたら TX 全体を戻す
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "STK-FULL", 999_999_999);
        create_test_product(&conn, "STK-NEAR", 999_999_998);
        create_test_product(&conn, "STK-OTHER", 0);
        let before = write_surface(&conn, &RECEIVING_TABLES);
        let result = create_receiving(
            &mut conn,
            make_receiving_req(
                "stk-over",
                vec![
                    receiving_item("STK-OTHER", 5, 300),
                    receiving_item("STK-FULL", 1, 300),
                ],
            ),
        );
        assert_rejected_without_writes(
            &conn,
            &RECEIVING_TABLES,
            &before,
            result,
            "在庫数が大きすぎます",
        );
        assert_eq!(stock_of(&conn, "STK-OTHER"), 0);

        create_receiving(
            &mut conn,
            make_receiving_req("stk-edge", vec![receiving_item("STK-NEAR", 1, 300)]),
        )
        .unwrap();
        assert_eq!(stock_of(&conn, "STK-NEAR"), 999_999_999);
    }

    /// X8 の fixture: 上限に近い明細（原価 99999900〈999999 円〉・数量 9999999）を A1〜A9 に 100 行ずつ（900 行、8999990100000900 円）
    fn limit_lines_900() -> Vec<(String, i64, i64)> {
        (1..=9)
            .flat_map(|product| {
                std::iter::repeat_n((format!("X8-A{product}"), 9_999_999, 99_999_900), 100)
            })
            .collect()
    }

    fn receiving_items_from(lines: &[(String, i64, i64)]) -> Vec<ReceivingItemInput> {
        lines
            .iter()
            .map(|(code, quantity, cost)| receiving_item(code, *quantity, *cost))
            .collect()
    }

    fn setup_total_limit_db() -> (tempfile::TempDir, DbConnection) {
        let (dir, conn) = setup_test_db();
        for product in 1..=9 {
            create_test_product(&conn, &format!("X8-A{product}"), 0);
        }
        create_test_product(&conn, "X8-B", 0);
        (dir, conn)
    }

    #[test]
    fn test_create_receiving_req201_total_cost_safe_integer_limit() {
        // REQ-201 / X8: 円の合計は最初の書込みの前に ±9007199254740991 で確かめる
        // 900 行（8999990100000900 円）は成功
        let (_dir, mut conn) = setup_total_limit_db();
        let lines = limit_lines_900();
        let result = create_receiving(
            &mut conn,
            make_receiving_req("x8-900", receiving_items_from(&lines)),
        )
        .unwrap();
        assert_eq!(stock_of(&conn, "X8-A1"), 999_999_900);
        assert_eq!(stock_of(&conn, "X8-A9"), 999_999_900);
        let detail =
            crate::biz::inventory_service::get_receiving_record(&conn, result.record_id).unwrap();
        assert_eq!(detail.total_cost, 8_999_990_100_000_900);

        // 902 行でちょうど 9007199254740991 円は成功し、記録詳細も同じ合計を返す
        let (_dir, mut conn) = setup_total_limit_db();
        let mut edge = limit_lines_900();
        edge.push(("X8-B".to_string(), 7_209_161, 99_999_900));
        edge.push(("X8-B".to_string(), 1, 94_925_200));
        let result = create_receiving(
            &mut conn,
            make_receiving_req("x8-edge", receiving_items_from(&edge)),
        )
        .unwrap();
        assert_eq!(stock_of(&conn, "X8-B"), 7_209_162);
        let detail =
            crate::biz::inventory_service::get_receiving_record(&conn, result.record_id).unwrap();
        assert_eq!(detail.total_cost, 9_007_199_254_740_991);

        // 1 円外（最後の行の原価 949253）と、上限の明細 901 行は拒み、何も書かない
        let mut one_over = limit_lines_900();
        one_over.push(("X8-B".to_string(), 7_209_161, 99_999_900));
        one_over.push(("X8-B".to_string(), 1, 94_925_300));
        let mut lines_901 = limit_lines_900();
        lines_901.push(("X8-B".to_string(), 9_999_999, 99_999_900));
        for (key, lines) in [("x8-over", one_over), ("x8-901", lines_901)] {
            let (_dir, mut conn) = setup_total_limit_db();
            let before = write_surface(&conn, &RECEIVING_TABLES);
            let result = create_receiving(
                &mut conn,
                make_receiving_req(key, receiving_items_from(&lines)),
            );
            assert_rejected_without_writes(
                &conn,
                &RECEIVING_TABLES,
                &before,
                result,
                "合計金額が大きすぎます",
            );
        }
    }

    #[test]
    fn test_create_receiving_req201_stock_warning_formats_length_in_meters() {
        // REQ-201 / SPEC-UNIT-D3 の表の 10: 在庫警告の文は、長さの商品（m）の在庫を m の形で入れる
        let (_dir, mut conn) = setup_test_db();
        create_test_product_with_unit(&conn, "W-M", -130, "m");
        create_test_product_with_unit(&conn, "W-CM", -130, "m");
        create_test_product_with_unit(&conn, "W-PCS", -3, "pcs");
        let result = create_receiving(
            &mut conn,
            make_receiving_req(
                "warn-len",
                vec![
                    receiving_item("W-M", 100, 300),
                    receiving_item("W-CM", 100, 300),
                    receiving_item("W-PCS", 1, 300),
                ],
            ),
        )
        .unwrap();
        assert_eq!(
            result.stock_warnings,
            vec![
                "テスト商品 W-CM: 在庫がマイナスになりました（-0.3 m）".to_string(),
                "テスト商品 W-M: 在庫がマイナスになりました（-0.3 m）".to_string(),
                "テスト商品 W-PCS: 在庫がマイナスになりました（-2）".to_string(),
            ]
        );
    }

    #[test]
    fn test_create_receiving_req201_rejects_noncanonical_date() {
        // REQ-201 / Y1・31「業務日の形と暦の検査」/ Contract Probe P6 / Matrix W1: 形の違う日付は何も書かない
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "W1-RCV", 3);
        let dates = [
            "2026-4-7",
            " 2026-04-07",
            "+2026-04-07",
            "-0001-04-07",
            "+10000-04-07",
            "2026/04/07",
            "",
        ];
        for (i, date) in dates.iter().enumerate() {
            let before = write_surface(&conn, &RECEIVING_TABLES);
            let mut req =
                make_receiving_req(&format!("w1-{i}"), vec![receiving_item("W1-RCV", 2, 100)]);
            req.receiving_date = date.to_string();
            let result = create_receiving(&mut conn, req);
            assert_rejected_without_writes(
                &conn,
                &RECEIVING_TABLES,
                &before,
                result,
                "日付の形式が不正です（YYYY-MM-DD）",
            );
        }
    }

    #[test]
    fn test_create_receiving_req201_rejects_nonexistent_date() {
        // REQ-201 / Y1（実在） / Matrix W2
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "W2-RCV", 3);
        let before = write_surface(&conn, &RECEIVING_TABLES);
        let mut req = make_receiving_req("w2", vec![receiving_item("W2-RCV", 2, 100)]);
        req.receiving_date = "2026-02-30".to_string();
        let result = create_receiving(&mut conn, req);
        assert_rejected_without_writes(
            &conn,
            &RECEIVING_TABLES,
            &before,
            result,
            "存在しない日付です",
        );
    }

    #[test]
    fn test_create_receiving_req201_movement_business_date_is_header_date() {
        // REQ-201 / 31（業務日は header の日付）/ SPEC-STK-CNT-D1 / Matrix W6
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "W6-RCV", 0);
        let mut req = make_receiving_req("w6", vec![receiving_item("W6-RCV", 2, 100)]);
        req.receiving_date = "2026-05-03".to_string();
        create_receiving(&mut conn, req).unwrap();
        let business_date: String = conn
            .query_row(
                "SELECT business_date FROM inventory_movements
                 WHERE product_code = 'W6-RCV' AND reference_type = 'receiving_record'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(business_date, "2026-05-03");
    }
}
