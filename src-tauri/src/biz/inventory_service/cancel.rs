//! 入出庫の記録の取消（cancel_inventory_record）と、取り消した後の在庫の先読み（preview_record_cancel）
//!
//! 31-biz-inventory-service.md §12.6c に基づく実装（D-163）。
//! 記録を消さず、header に取消の日時を書き、その記録の movement を無効にして、
//! 触れた商品を求め直す（逆向きの movement は作らない）。

use crate::biz::stock_ledger::recompute_stock;
use crate::biz::BizError;
use crate::db::inventory_common::{get_record_cancel, mark_record_canceled};
use crate::db::inventory_repo::{self, ReferenceType};
use crate::db::stocktake_repo::{self, StockCopyRow};
use crate::db::{system_repo, DbConnection, DbError};

use std::collections::{BTreeMap, BTreeSet};

use super::common::{negative_stock_warning_message, StockChangeOutcome};

/// 記録の取消の結果（31 §12.6c）
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct RecordCancelResult {
    /// 取消で在庫が負になった商品の文（作成と同じ文。商品名の順・重複なし）
    pub stock_warnings: Vec<String>,
    /// 触れた商品の、取り消す前と後の在庫（商品のキーの順・重複なし）
    pub stocks: Vec<CancelStock>,
}

/// 1 商品の、取り消す前と後の在庫
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct CancelStock {
    pub product_code: String,
    pub before: CancelStockValue,
    pub after: CancelStockValue,
}

/// 在庫の写し。範囲は、数え直しが要るときだけ在る
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct CancelStockValue {
    pub stock_quantity: i64,
    pub stock_range_low: Option<i64>,
    pub stock_range_high: Option<i64>,
}

/// 取り消せる 3 つの記録の header の表と、文に出す記録の名前。ほかの種類は断る。
/// 取り消せる種類の集合はこの match だけが持つ（D-061・D-064）
fn cancelable(record_type: ReferenceType) -> Result<(&'static str, &'static str), BizError> {
    match record_type {
        ReferenceType::ReceivingRecord => Ok(("receiving_records", "入庫記録")),
        ReferenceType::DisposalRecord => Ok(("disposal_records", "廃棄・破損記録")),
        ReferenceType::TransferRecord => Ok(("transfer_records", "詰め替え・切り分けの記録")),
        // 棚卸しは取消を持たない
        ReferenceType::Stocktake => Err(BizError::ValidationFailed(
            "この種類の記録は取り消せません".to_string(),
        )),
    }
}

/// 有効な記録か（無ければ `NotFound`、取消済みなら `ValidationFailed`）
fn ensure_active(
    tx: &rusqlite::Transaction<'_>,
    table: &'static str,
    label: &str,
    record_id: i64,
) -> Result<(), BizError> {
    match get_record_cancel(tx, table, record_id) {
        Ok(None) => Ok(()),
        Ok(Some(canceled_at)) => Err(BizError::ValidationFailed(format!(
            "この記録は {canceled_at} に取り消し済みです"
        ))),
        Err(DbError::NotFound) => Err(BizError::NotFound(format!(
            "{label}が見つかりません: {record_id}"
        ))),
        Err(e) => Err(BizError::DatabaseError(e)),
    }
}

/// 入庫・廃棄・振替の記録を取り消す（全て 1 つの TX）
///
/// 31-biz-inventory-service.md §12.6c
pub fn cancel_inventory_record(
    conn: &mut DbConnection,
    record_type: ReferenceType,
    record_id: i64,
) -> Result<RecordCancelResult, BizError> {
    // 1. 種類（TX を開く前）
    let header = cancelable(record_type)?;
    // 以後の失敗は TX ごと戻る（tx を commit せずに落とす）
    let tx = conn.transaction().map_err(DbError::from)?;
    let result = cancel_in(&tx, record_type, header, record_id)?;
    // 7. COMMIT
    tx.commit().map_err(DbError::from)?;
    Ok(result)
}

/// 取り消したら在庫がいくつになるかを、書かずに返す（取り消す前のダイアログが使う。UI-WRITE-D12）。
/// 取消と同じ手順を流して TX を戻すので、断る条件も同じ
///
/// 31-biz-inventory-service.md §12.6c
pub fn preview_record_cancel(
    conn: &mut DbConnection,
    record_type: ReferenceType,
    record_id: i64,
) -> Result<RecordCancelResult, BizError> {
    let header = cancelable(record_type)?;
    let tx = conn.transaction().map_err(DbError::from)?;
    let result = cancel_in(&tx, record_type, header, record_id)?;
    tx.rollback().map_err(DbError::from)?;
    Ok(result)
}

/// 1 商品の在庫を求め直し、前と後を返す（計数の取り消しも使う。35「計数の取り消し」）。
/// 前の在庫は、求め直しが写しを書き替える前に読む
pub(crate) fn recompute_for_cancel(
    tx: &rusqlite::Transaction<'_>,
    product_code: &str,
) -> Result<(StockCopyRow, CancelStock), BizError> {
    let copy = stocktake_repo::find_stock_copy(tx, product_code)?
        .ok_or_else(|| BizError::NotFound("商品が見つかりません".to_string()))?;
    let after = recompute_stock(tx, product_code)?;
    let stock = CancelStock {
        product_code: product_code.to_string(),
        before: CancelStockValue {
            stock_quantity: copy.stock_quantity,
            stock_range_low: copy.stock_range_low,
            stock_range_high: copy.stock_range_high,
        },
        after: CancelStockValue {
            stock_quantity: after.stock,
            stock_range_low: after.range.map(|(low, _)| low),
            stock_range_high: after.range.map(|(_, high)| high),
        },
    };
    Ok((copy, stock))
}

/// 取消の手順 2〜6。書き終えるか戻すかは、TX を開いた側が決める
fn cancel_in(
    tx: &rusqlite::Transaction<'_>,
    record_type: ReferenceType,
    (table, label): (&'static str, &'static str),
    record_id: i64,
) -> Result<RecordCancelResult, BizError> {
    // 2. header（無い記録・取消済みを拒む）
    ensure_active(tx, table, label, record_id)?;

    // 3. header に取消の日時（created_at と同じ形）を書く
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    if mark_record_canceled(tx, table, record_id, &now)? != 1 {
        // 同じ TX の中なので通常は届かない。届いたら手順 2 と同じ文で拒む
        ensure_active(tx, table, label, record_id)?;
        return Err(BizError::DatabaseError(DbError::QueryFailed(
            "取消の列を書けませんでした".to_string(),
        )));
    }

    // 4. movement を無効にし、その商品を重複なく求め直す。
    //    求め直しの上限の error は TX 全体を戻す
    let voided = inventory_repo::void_movements_by_reference(tx, record_type, record_id)?;
    let codes: BTreeSet<&str> = voided.iter().map(String::as_str).collect();
    // 5. 求め直した在庫が負の商品を知らせる（止めない。INV-3）
    let mut stock_warnings = BTreeMap::new();
    let mut stocks = Vec::new();
    for code in codes {
        let (copy, stock) = recompute_for_cancel(tx, code)?;
        let stock_after = stock.after.stock_quantity;
        stocks.push(stock);
        if stock_after < 0 {
            let outcome = StockChangeOutcome {
                product_name: copy.name,
                stock_after,
                negative_stock_warning: true,
                stock_unit: copy.stock_unit,
            };
            let message = negative_stock_warning_message(&outcome);
            stock_warnings.insert((outcome.product_name, code), message);
        }
    }

    // 6. 操作ログ
    let detail = serde_json::json!({
        "record_type": record_type.as_str(),
        "record_id": record_id,
        "voided_movement_count": voided.len(),
    });
    system_repo::insert_operation_log(
        tx,
        &system_repo::NewOperationLog {
            operation_type: "inventory_record_cancel".to_string(),
            summary: format!("{label}を取り消しました: ID {record_id}"),
            detail_json: Some(detail.to_string()),
        },
    )?;

    Ok(RecordCancelResult {
        // 商品名の順、同じ名はキーの順
        stock_warnings: stock_warnings.into_values().collect(),
        stocks,
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::biz::integrity_service::run_integrity_check;
    use crate::biz::inventory_service::disposal::DisposalItemInput;
    use crate::biz::inventory_service::receiving::ReceivingItemInput;
    use crate::biz::inventory_service::transfer::TransferItemInput;
    use crate::biz::inventory_service::{
        create_disposal, create_receiving, create_transfer, get_disposal_record,
        get_receiving_record, get_transfer_record, list_disposals, list_inventory_records,
        list_movements, list_receivings, receiving_questions, CountAnswer, DisposalCreateRequest,
        ReceivingCreateRequest, TransferCreateRequest,
    };
    use crate::biz::product_service::get_stock_detail;
    use crate::biz::stock_ledger::{derive_stock, DerivedStock};
    use crate::biz::stocktake_service::{
        get_stocktake_record, save_stock_count, start_stocktake, test_support::complete_as_shown,
        SaveStockCountRequest,
    };
    use crate::constants::MAX_STOCK_QUANTITY;
    use crate::db::disposal_repo::InventoryRecordQuery;
    use crate::db::inventory_common::ListQuery;
    use crate::db::inventory_repo::MovementQuery;
    use crate::db::test_support::{all_tables, dump};
    use crate::db::transfer_repo::TransferDirection;
    use rusqlite::types::Value;

    const D: &str = "2026-11-18";
    const D_NEXT: &str = "2026-11-19";
    const ALL_TYPES: [ReferenceType; 3] = [
        ReferenceType::ReceivingRecord,
        ReferenceType::DisposalRecord,
        ReferenceType::TransferRecord,
    ];

    // --- 保存の helper（合成の値。key は test の中で一意にする） ---

    fn receive(conn: &mut DbConnection, key: &str, code: &str, quantity: i64, date: &str) -> i64 {
        receive_answered(conn, key, code, quantity, date, None)
    }

    /// `included` は、もう数えてあるかを聞かれたときの答え。聞かれないはずなら None（31 §12.3）
    fn receive_answered(
        conn: &mut DbConnection,
        key: &str,
        code: &str,
        quantity: i64,
        date: &str,
        included: Option<bool>,
    ) -> i64 {
        let asked = receiving_questions(conn, None, date, [code]).unwrap();
        assert_eq!(asked.counted.len(), usize::from(included.is_some()));
        let count_answers = asked.counted.iter().zip(included);
        let count_answers = count_answers
            .map(|(count, included)| CountAnswer {
                count_id: count.count_id,
                included,
            })
            .collect();
        create_receiving(
            conn,
            ReceivingCreateRequest {
                idempotency_key: key.to_string(),
                supplier_id: None,
                receiving_date: date.to_string(),
                wholesaler_id: None,
                note: None,
                items: vec![ReceivingItemInput {
                    product_code: code.to_string(),
                    quantity,
                    cost_price_centi: 300,
                }],
                year_answer: None,
                count_answers,
            },
        )
        .unwrap()
        .record_id
    }

    fn dispose(conn: &mut DbConnection, key: &str, code: &str, quantity: i64, date: &str) -> i64 {
        create_disposal(
            conn,
            DisposalCreateRequest {
                idempotency_key: key.to_string(),
                disposal_date: date.to_string(),
                items: vec![DisposalItemInput {
                    product_code: code.to_string(),
                    quantity,
                    cost_price_centi: 300,
                }],
            },
        )
        .unwrap()
        .record_id
    }

    fn transfer(
        conn: &mut DbConnection,
        key: &str,
        items: &[(&str, TransferDirection, i64)],
    ) -> i64 {
        create_transfer(
            conn,
            TransferCreateRequest {
                idempotency_key: key.to_string(),
                transfer_date: D.to_string(),
                items: items
                    .iter()
                    .map(|(code, direction, quantity)| TransferItemInput {
                        product_code: code.to_string(),
                        direction: *direction,
                        quantity: *quantity,
                    })
                    .collect(),
            },
        )
        .unwrap()
        .record_id
    }

    fn count(conn: &mut DbConnection, code: &str, value: i64, date: &str) {
        save_stock_count(
            conn,
            &SaveStockCountRequest {
                product_code: code.to_string(),
                count_value: value,
                business_date: date.to_string(),
            },
            date,
        )
        .unwrap();
    }

    fn cancel(conn: &mut DbConnection, record_type: ReferenceType, id: i64) -> RecordCancelResult {
        cancel_inventory_record(conn, record_type, id).unwrap()
    }

    // --- 読取りの helper ---

    fn rows(conn: &DbConnection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    /// その記録の movement の `is_voided`（id の順）
    fn voided(conn: &DbConnection, record_type: ReferenceType, id: i64) -> Vec<bool> {
        conn.prepare(
            "SELECT is_voided FROM inventory_movements
             WHERE reference_type = ?1 AND reference_id = ?2 ORDER BY id",
        )
        .unwrap()
        .query_map(rusqlite::params![record_type.as_str(), id], |row| {
            row.get(0)
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    fn canceled_at(conn: &DbConnection, table: &'static str, id: i64) -> Option<String> {
        get_record_cancel(conn, table, id).unwrap()
    }

    /// 取消の操作ログの detail（新しい順の先頭）
    fn last_cancel_log(conn: &DbConnection) -> serde_json::Value {
        let detail: String = conn
            .query_row(
                "SELECT detail_json FROM operation_logs
                 WHERE operation_type = 'inventory_record_cancel' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str(&detail).unwrap()
    }

    /// 写し（在庫・要再確認・範囲）
    fn copy(conn: &DbConnection, code: &str) -> (i64, bool, Option<i64>, Option<i64>) {
        conn.query_row(
            "SELECT stock_quantity, stock_recheck, stock_range_low, stock_range_high
             FROM products WHERE product_code = ?1",
            [code],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
    }

    /// 取消が書く表の全部の行（拒否の後に何も変わっていないことの比較に使う）
    fn snapshot(conn: &DbConnection) -> Vec<Vec<Vec<Value>>> {
        [
            "receiving_records",
            "disposal_records",
            "transfer_records",
            "inventory_movements",
            "products",
            "operation_logs",
        ]
        .iter()
        .map(|table| dump(conn, &format!("SELECT * FROM {table} ORDER BY rowid")))
        .collect()
    }

    fn assert_rejected(
        conn: &mut DbConnection,
        record_type: ReferenceType,
        id: i64,
        message: &str,
    ) {
        let before = snapshot(conn);
        // 見るほうも、同じ文で断る
        for run in [cancel_inventory_record, preview_record_cancel] {
            let result = run(conn, record_type, id);
            assert!(
                matches!(result, Err(BizError::ValidationFailed(ref m)) if m == message),
                "{message}: {result:?}"
            );
            assert_eq!(snapshot(conn), before, "{message}");
        }
    }

    /// 全部の商品の在庫と範囲。`stocks` の 1 つの値と同じ形
    fn stock_values(conn: &DbConnection) -> BTreeMap<String, serde_json::Value> {
        conn.prepare(
            "SELECT product_code, stock_quantity, stock_range_low, stock_range_high FROM products",
        )
        .unwrap()
        .query_map([], |row| {
            let (low, high): (Option<i64>, Option<i64>) = (row.get(2)?, row.get(3)?);
            Ok((row.get(0)?, stock_value(row.get(1)?, low.zip(high))))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    fn stock_value(stock: i64, range: Option<(i64, i64)>) -> serde_json::Value {
        serde_json::json!({
            "stock_quantity": stock,
            "stock_range_low": range.map(|(low, _)| low),
            "stock_range_high": range.map(|(_, high)| high),
        })
    }

    #[test]
    fn test_preview_record_cancel_req208_matches_cancel_and_writes_nothing() {
        // REQ-208 / 31 §12.6c / UI-WRITE-D12 / D-163
        let (_dir, mut conn) = setup_test_db();
        // キーの順と、入れる順を変える
        for (code, stock) in [
            ("PV-5", 2),
            ("PV-4", 9),
            ("PV-3", 9),
            ("PV-2", 9),
            ("PV-1", 0),
        ] {
            create_test_product(&conn, code, stock);
        }
        create_test_product(&conn, "PV-OTHER", 8);
        // PV-3 は「はい」、PV-4 は「まだ」と答える
        count(&mut conn, "PV-3", 7, D);
        count(&mut conn, "PV-4", 2, D);
        let codes = ["PV-5", "PV-4", "PV-3", "PV-2", "PV-1"];
        let asked = receiving_questions(&conn, None, D, codes).unwrap().counted;
        assert_eq!(asked.len(), 2);
        let receiving = create_receiving(
            &mut conn,
            ReceivingCreateRequest {
                idempotency_key: "pv-receiving".to_string(),
                supplier_id: None,
                receiving_date: D.to_string(),
                wholesaler_id: None,
                note: None,
                items: codes
                    .iter()
                    .zip([10, 3, 5, 6, 3])
                    .map(|(code, quantity)| ReceivingItemInput {
                        product_code: code.to_string(),
                        quantity,
                        cost_price_centi: 300,
                    })
                    .collect(),
                year_answer: None,
                count_answers: asked
                    .iter()
                    .map(|count| CountAnswer {
                        count_id: count.count_id,
                        included: count.product_code == "PV-3",
                    })
                    .collect(),
            },
        )
        .unwrap()
        .record_id;
        count(&mut conn, "PV-2", 4, D);
        dispose(&mut conn, "pv-sold", "PV-1", 2, D);
        let disposal = dispose(&mut conn, "pv-disposal", "PV-4", 4, D);

        let settled = |stock| stock_value(stock, None);
        let ranged = |stock, low, high| stock_value(stock, Some((low, high)));
        for (record_type, id, expected, warnings) in [
            (
                ReferenceType::ReceivingRecord,
                receiving,
                vec![
                    // 入れた後に廃棄し、取り消すとマイナス
                    ("PV-1", settled(1), settled(-2)),
                    // 入れた後で数えた
                    ("PV-2", settled(4), settled(4)),
                    // もう数えてあると答えた
                    ("PV-3", settled(7), settled(7)),
                    // 数えた日の廃棄が決まらず、範囲を持つ
                    ("PV-4", ranged(1, 1, 5), ranged(-2, -2, 2)),
                    // 数えていない
                    ("PV-5", settled(12), settled(2)),
                ],
                vec![
                    "テスト商品 PV-1: 在庫がマイナスになりました（-2）",
                    "テスト商品 PV-4: 在庫がマイナスになりました（-2）",
                ],
            ),
            (
                ReferenceType::DisposalRecord,
                disposal,
                vec![("PV-4", ranged(-2, -2, 2), settled(2))],
                vec![],
            ),
        ] {
            let expected: Vec<serde_json::Value> = expected
                .into_iter()
                .map(|(code, before, after)| {
                    serde_json::json!({ "product_code": code, "before": before, "after": after })
                })
                .collect();
            let expected = serde_json::json!({ "stock_warnings": warnings, "stocks": expected });
            // 次に振る番号も見る
            let everything = |conn: &DbConnection| {
                (
                    all_tables(conn),
                    dump(conn, "SELECT * FROM sqlite_sequence"),
                )
            };
            let untouched = everything(&conn);
            let mut stocks = stock_values(&conn);

            let preview = preview_record_cancel(&mut conn, record_type, id).unwrap();

            assert_eq!(everything(&conn), untouched, "見るだけで変わった");
            assert_eq!(serde_json::to_value(&preview).unwrap(), expected);
            for stock in &preview.stocks {
                let before = serde_json::to_value(&stock.before).unwrap();
                assert_eq!(stocks[&stock.product_code], before);
            }

            let result = cancel(&mut conn, record_type, id);

            assert_eq!(serde_json::to_value(&result).unwrap(), expected);
            // 窓に出た商品は後の数になり、出なかった商品は動かない
            for stock in preview.stocks {
                let after = serde_json::to_value(&stock.after).unwrap();
                stocks.insert(stock.product_code, after);
            }
            assert_eq!(stock_values(&conn), stocks);

            // 取り消した記録は、取消と同じ文で断る
            let canceled_at = canceled_at(&conn, cancelable(record_type).unwrap().0, id).unwrap();
            assert_rejected(
                &mut conn,
                record_type,
                id,
                &format!("この記録は {canceled_at} に取り消し済みです"),
            );
        }
    }

    #[test]
    fn test_cancel_receiving_voids_own_movements_and_recomputes_req208() {
        // REQ-208 / 31 §12.6c / TRACE-D4・D6 / §65.7.2 / D-163（Test Plan T1）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CR-001", 10);
        let other = receive(&mut conn, "cr-other", "CR-001", 2, D);
        let before_save = stock_of(&conn, "CR-001");
        let target = receive(&mut conn, "cr-target", "CR-001", 3, D);
        assert_eq!(stock_of(&conn, "CR-001"), 15);
        let tables = [
            "receiving_records",
            "receiving_items",
            "inventory_movements",
        ];
        let row_counts = tables.map(|table| rows(&conn, table));

        let result = cancel(&mut conn, ReferenceType::ReceivingRecord, target);

        assert!(result.stock_warnings.is_empty());
        // 在庫は「その記録を保存する前」の値。別の入庫は残る
        assert_eq!(stock_of(&conn, "CR-001"), before_save);
        assert_eq!(
            voided(&conn, ReferenceType::ReceivingRecord, target),
            [true]
        );
        assert_eq!(
            voided(&conn, ReferenceType::ReceivingRecord, other),
            [false]
        );
        // 物理削除しない
        assert_eq!(tables.map(|table| rows(&conn, table)), row_counts);
        assert_eq!(
            canceled_at(&conn, "receiving_records", target).map(|at| at.len()),
            Some("2026-11-21T10:00:00".len())
        );
        assert_eq!(canceled_at(&conn, "receiving_records", other), None);
        assert_eq!(
            last_cancel_log(&conn),
            serde_json::json!({
                "record_type": "receiving_record",
                "record_id": target,
                "voided_movement_count": 1,
            })
        );
        // 商品別の在庫変動の履歴に、取り消した記録の行は出ない（別の入庫は出る）
        let history = list_movements(
            &conn,
            &MovementQuery {
                product_code: "CR-001".to_string(),
                date_from: None,
                date_to: None,
                movement_type: None,
                page: 1,
                per_page: 50,
            },
        )
        .unwrap();
        let receiving_ids: Vec<Option<i64>> = history
            .items
            .iter()
            .filter_map(|item| item.movement.as_ref())
            .filter(|movement| movement.reference_type == Some(ReferenceType::ReceivingRecord))
            .map(|movement| movement.reference_id)
            .collect();
        assert_eq!(receiving_ids, [Some(other)]);
    }

    #[test]
    fn test_cancel_disposal_voids_only_saved_movements_req208() {
        // REQ-208 / 31 §12.6c の手順 4 / §65.7.2 / 36（Test Plan T3）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CT-DSP", 10);
        let other = dispose(&mut conn, "ct-other", "CT-DSP", 1, D);
        let disposal = dispose(&mut conn, "ct-disposal", "CT-DSP", 4, D);
        assert_eq!(stock_of(&conn, "CT-DSP"), 5);

        cancel(&mut conn, ReferenceType::DisposalRecord, disposal);

        assert_eq!(stock_of(&conn, "CT-DSP"), 9);
        assert_eq!(
            voided(&conn, ReferenceType::DisposalRecord, disposal),
            [true]
        );
        assert_eq!(voided(&conn, ReferenceType::DisposalRecord, other), [false]);
        // 取消の後も、記録から求め直した在庫と写しが合う
        assert_eq!(run_integrity_check(&conn).unwrap().mismatch_count, 0);
    }

    /// 同じ手順を、対象の記録を保存する DB と保存しない DB に流し、取消の後の求め直し・写しが
    /// 保存しなかった DB と同じことを確かめて、取消の前後の求め直しを返す
    fn cancel_and_compare_with_record_absent(
        scenario: impl Fn(&mut DbConnection, bool) -> Option<(ReferenceType, i64)>,
    ) -> (DerivedStock, DerivedStock) {
        const CODE: &str = "CH-001";
        let (_dir_with, mut with) = setup_test_db();
        let (_dir_without, mut without) = setup_test_db();
        for conn in [&with, &without] {
            create_test_product(conn, CODE, 10);
        }
        let (record_type, id) = scenario(&mut with, true).unwrap();
        assert!(scenario(&mut without, false).is_none());
        let before = derive_stock(&with, CODE).unwrap();
        cancel(&mut with, record_type, id);
        let after = derive_stock(&with, CODE).unwrap();
        assert_eq!(after, derive_stock(&without, CODE).unwrap());
        assert_eq!(copy(&with, CODE), copy(&without, CODE));
        assert_eq!(
            copy(&with, CODE),
            (
                after.stock,
                after.range.is_some(),
                after.range.map(|(low, _)| low),
                after.range.map(|(_, high)| high),
            )
        );
        (before, after)
    }

    fn settled(stock: i64) -> DerivedStock {
        DerivedStock { stock, range: None }
    }

    #[test]
    fn test_cancel_never_adds_recheck_and_matches_record_absent_req208() {
        // REQ-208 / REQ-303 / TRACE-D6 / ADR SPEC-STK-CNT-D2・D3 / D-163（Test Plan T4。H5 の回帰）
        // (a) 入庫の後の計数: 取消で要再確認にならず、在庫は計数の値
        let (before, after) = cancel_and_compare_with_record_absent(|conn, with_record| {
            let id = with_record.then(|| receive(conn, "a", "CH-001", 3, D));
            count(conn, "CH-001", 12, D);
            id.map(|id| (ReferenceType::ReceivingRecord, id))
        });
        assert_eq!((before, after), (settled(12), settled(12)));

        // (b) 計数の後に入れた、同じ日付の廃棄（要再確認）: 取消で要再確認が解ける
        let (before, after) = cancel_and_compare_with_record_absent(|conn, with_record| {
            count(conn, "CH-001", 10, D);
            with_record.then(|| {
                (
                    ReferenceType::DisposalRecord,
                    dispose(conn, "b", "CH-001", 3, D),
                )
            })
        });
        assert_eq!(before.range, Some((7, 10)));
        assert_eq!(after, settled(10));

        // (b2) 同じ日付の入庫は、もう数えてあるかの答えで決まる（D-204）: 取消で要再確認にならない
        for (included, stock) in [(true, 10), (false, 13)] {
            let (before, after) = cancel_and_compare_with_record_absent(|conn, with_record| {
                count(conn, "CH-001", 10, D);
                with_record.then(|| {
                    (
                        ReferenceType::ReceivingRecord,
                        receive_answered(conn, "b2", "CH-001", 3, D, Some(included)),
                    )
                })
            });
            assert_eq!((before, after), (settled(stock), settled(10)));
        }

        // (c) 計数の後の日付の入庫: 取消で在庫がその数だけ戻る
        let (before, after) = cancel_and_compare_with_record_absent(|conn, with_record| {
            count(conn, "CH-001", 10, D);
            with_record.then(|| {
                (
                    ReferenceType::ReceivingRecord,
                    receive(conn, "c", "CH-001", 3, D_NEXT),
                )
            })
        });
        assert_eq!((before, after), (settled(13), settled(10)));

        // (d) 翌日付の出庫 -5 → 計数 10 → 計数 20 → その出庫を取り消す。いちばん新しい計数だけが効き、
        // 出庫はその計数の前に入れてあるので、前後とも 20
        let (before, after) = cancel_and_compare_with_record_absent(|conn, with_record| {
            let id = with_record.then(|| dispose(conn, "d", "CH-001", 5, D_NEXT));
            count(conn, "CH-001", 10, D);
            count(conn, "CH-001", 20, D);
            id.map(|id| (ReferenceType::DisposalRecord, id))
        });
        assert_eq!((before, after), (settled(20), settled(20)));

        // (e) 入れ直しの日付（65 §65.5b の dialog が日付を名指す理由）:
        // 11/18 の入庫 +3 → 11/19 の計数 10 → その入庫を取り消して入れ直す
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CH-002", 0);
        let first = receive(&mut conn, "e-first", "CH-002", 3, D);
        count(&mut conn, "CH-002", 10, D_NEXT);
        cancel(&mut conn, ReferenceType::ReceivingRecord, first);
        assert_eq!(stock_of(&conn, "CH-002"), 10);
        // 元の日付で入れ直すと、もう数えてあるかを聞かれる。「はい」なら在庫は計数の値のまま
        let yes = Some(true);
        let same_date = receive_answered(&mut conn, "e-same-date", "CH-002", 3, D, yes);
        assert_eq!(stock_of(&conn, "CH-002"), 10);
        // 作成の画面の既定の今日（11/21）で入れ直すと、計数の後の入庫になり 3 多い
        cancel(&mut conn, ReferenceType::ReceivingRecord, same_date);
        receive(&mut conn, "e-today", "CH-002", 3, "2026-11-21");
        assert_eq!(stock_of(&conn, "CH-002"), 13);
    }

    #[test]
    fn test_cancel_inventory_record_rejects_and_leaves_db_unchanged_req208() {
        // REQ-208 / 31 §12.6c の手順 1〜4 / TRACE-D4（Test Plan T5）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CN-001", 10);
        create_test_product(&conn, "CN-002", 10);
        let receiving = receive(&mut conn, "cn-receiving", "CN-001", 3, D);

        // 取り消せない種類
        assert_rejected(
            &mut conn,
            ReferenceType::Stocktake,
            1,
            "この種類の記録は取り消せません",
        );
        // 無い ID
        for record_type in ALL_TYPES {
            let before = snapshot(&conn);
            let result = cancel_inventory_record(&mut conn, record_type, 9_999);
            assert!(matches!(result, Err(BizError::NotFound(_))), "{result:?}");
            assert_eq!(snapshot(&conn), before);
        }

        // 上限: 在庫が上限の商品を 1 廃棄し、別の入庫で上限に戻してから、その廃棄を取り消す。
        // header と movement を書いた後の求め直しで上限を 1 超え、TX 全体が戻る
        create_test_product(&conn, "CN-MAX", MAX_STOCK_QUANTITY);
        let disposal = dispose(&mut conn, "cn-max-disposal", "CN-MAX", 1, D);
        receive(&mut conn, "cn-max-receiving", "CN-MAX", 1, D);
        assert_eq!(stock_of(&conn, "CN-MAX"), MAX_STOCK_QUANTITY);
        assert_rejected(
            &mut conn,
            ReferenceType::DisposalRecord,
            disposal,
            "在庫数が大きすぎます",
        );

        // 2 回目の取消（振替でも）: 拒み、取消の日時を変えない
        let transfer_id = transfer(
            &mut conn,
            "cn-transfer",
            &[
                ("CN-001", TransferDirection::Out, 1),
                ("CN-002", TransferDirection::In, 2),
            ],
        );
        for (record_type, table, id) in [
            (
                ReferenceType::ReceivingRecord,
                "receiving_records",
                receiving,
            ),
            (
                ReferenceType::TransferRecord,
                "transfer_records",
                transfer_id,
            ),
        ] {
            cancel(&mut conn, record_type, id);
            let canceled_at = canceled_at(&conn, table, id).unwrap();
            assert_rejected(
                &mut conn,
                record_type,
                id,
                &format!("この記録は {canceled_at} に取り消し済みです"),
            );
        }
    }

    #[test]
    fn cancel_after_stocktake_completion_keeps_valuation() {
        // REQ-208 / ADR SPEC-STK-CNT-D6 / 31 §12.6c の設計判断 / 35「完了」（Test Plan T6）
        const TODAY: &str = "2026-11-19";
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CS-A", 0);
        create_test_product(&conn, "CS-B", 0);
        // (a) 計数に含まれた入庫: 入庫 +3 → その入庫を見た計数 10
        let counted = receive(&mut conn, "cs-a", "CS-A", 3, D);
        let stocktake_id = start_stocktake(&mut conn).unwrap().id;
        // 開始日を完了日の年に揃える（実時計のままだと年が変わると基準日の下限が TODAY より後になる。D-167）
        conn.execute(
            "UPDATE stocktakes SET started_at = '2026-11-01T09:00:00' WHERE id = ?1",
            [stocktake_id],
        )
        .unwrap();
        count(&mut conn, "CS-A", 10, TODAY);
        // (b) 計数の後で完了の日までの日付の入庫: 計数 10（前の日）→ 入庫 +3（完了の日）
        count(&mut conn, "CS-B", 10, D);
        let after_count = receive(&mut conn, "cs-b", "CS-B", 3, TODAY);
        complete_as_shown(&mut conn, stocktake_id, TODAY, TODAY).unwrap();

        // 凍結した評価の列（完了が書いた値）
        let valuation = |conn: &DbConnection| {
            (
                dump(
                    conn,
                    "SELECT product_code, valuation_quantity, valuation_cost_price_centi
                     FROM stocktake_items ORDER BY product_code",
                ),
                dump(conn, "SELECT total_cost FROM stocktakes"),
            )
        };
        let frozen = valuation(&conn);
        assert_eq!(frozen.0[0][1], Value::Integer(10));
        assert_eq!(frozen.0[1][1], Value::Integer(13));
        let difference = |conn: &DbConnection, code: &str| {
            get_stocktake_record(conn, stocktake_id)
                .unwrap()
                .items
                .into_iter()
                .find(|item| item.product_code == code)
                .unwrap()
                .difference
        };
        // 完了の後の差の行（確定と要再確認の両方）の (商品コード, 評価数量, 完了の時点の数)
        let after_completion = |conn: &DbConnection| -> Vec<(String, i64, i64)> {
            let diff = get_stocktake_record(conn, stocktake_id)
                .unwrap()
                .after_completion
                .unwrap();
            diff.confirmed
                .into_iter()
                .chain(diff.recheck)
                .map(|row| {
                    (
                        row.product_code,
                        row.valuation_quantity,
                        row.stock_at_base_date,
                    )
                })
                .collect()
        };
        assert_eq!(difference(&conn, "CS-A"), Some(7));
        assert!(after_completion(&conn).is_empty());

        // (a) を取り消す: 評価も、終えたときに書いた差異 7 も変わらず、求め直した数は 10 のまま、参考の差の行は出ない
        cancel(&mut conn, ReferenceType::ReceivingRecord, counted);
        assert_eq!(valuation(&conn), frozen);
        assert_eq!(stock_of(&conn, "CS-A"), 10);
        assert!(after_completion(&conn).is_empty());
        assert_eq!(difference(&conn, "CS-A"), Some(7));

        // (b) を取り消す: 評価は変わらず、参考の差の行が出て、完了の時点の数は 10
        cancel(&mut conn, ReferenceType::ReceivingRecord, after_count);
        assert_eq!(valuation(&conn), frozen);
        assert_eq!(after_completion(&conn), [("CS-B".to_string(), 13, 10)]);
    }

    #[test]
    fn inventory_records_status_canceled_for_three_record_types() {
        // REQ-208 / §65.4.1 / 31 §12.6a / 21 §10.5a・§10.5b / 44 §23.7b（Test Plan T7）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CL-001", 10);
        create_test_product(&conn, "CL-002", 10);
        let ids = [
            receive(&mut conn, "cl-receiving", "CL-001", 3, "2026-11-20"),
            dispose(&mut conn, "cl-disposal", "CL-001", 1, D),
            transfer(
                &mut conn,
                "cl-transfer",
                &[
                    ("CL-001", TransferDirection::Out, 1),
                    ("CL-002", TransferDirection::In, 2),
                ],
            ),
        ];
        // 有効のまま残す記録（前の日の入庫）
        let active = receive(&mut conn, "cl-active", "CL-001", 2, D);
        for (record_type, id) in ALL_TYPES.into_iter().zip(ids) {
            cancel(&mut conn, record_type, id);
        }

        let list = |conn: &DbConnection, status: Option<&str>| -> Vec<(String, i64, String)> {
            list_inventory_records(
                conn,
                &InventoryRecordQuery {
                    record_type: None,
                    date_from: None,
                    date_to: None,
                    record_id: None,
                    product_keyword: None,
                    department_id: None,
                    status: status.map(str::to_string),
                    page: 1,
                    per_page: 50,
                },
            )
            .unwrap()
            .items
            .into_iter()
            .map(|row| (row.record_type, row.record_id, row.status))
            .collect()
        };
        let mut canceled: Vec<(String, i64, String)> = ALL_TYPES
            .into_iter()
            .zip(ids)
            .map(|(record_type, id)| (record_type.as_str().to_string(), id, "canceled".to_string()))
            .collect();
        let active_row = ("receiving_record".to_string(), active, "active".to_string());
        let sorted = |mut rows: Vec<(String, i64, String)>| {
            rows.sort();
            rows
        };
        canceled.sort();
        assert_eq!(sorted(list(&conn, Some("canceled"))), canceled);
        assert_eq!(list(&conn, Some("active")), vec![active_row.clone()]);
        let mut all = canceled.clone();
        all.push(active_row);
        assert_eq!(sorted(list(&conn, None)), sorted(all));

        // 詳細: 状態・取消の日時
        let details = [
            {
                let d = get_receiving_record(&conn, ids[0]).unwrap();
                (d.status, d.canceled_at, d.movements.len())
            },
            {
                let d = get_disposal_record(&conn, ids[1]).unwrap();
                (d.status, d.canceled_at, d.movements.len())
            },
            {
                let d = get_transfer_record(&conn, ids[2]).unwrap();
                (d.status, d.canceled_at, d.movements.len())
            },
        ];
        for (status, canceled_at, movement_count) in details {
            assert_eq!(status, "canceled");
            assert!(canceled_at.is_some());
            // 無効にした movement は関連 movement に出ない
            assert_eq!(movement_count, 0);
        }
        let kept = get_receiving_record(&conn, active).unwrap();
        assert_eq!((kept.status.as_str(), kept.canceled_at), ("active", None));

        // 作業画面の直近の一覧: 取消済みの行だけ canceled_at を持つ
        let query = ListQuery {
            page: 1,
            per_page: 10,
            date_from: None,
            date_to: None,
        };
        let receivings: Vec<(i64, bool)> = list_receivings(&conn, &query)
            .unwrap()
            .items
            .into_iter()
            .map(|row| (row.id, row.canceled_at.is_some()))
            .collect();
        assert_eq!(receivings, [(ids[0], true), (active, false)]);
        assert!(list_disposals(&conn, &query).unwrap().items[0]
            .canceled_at
            .is_some());

        // 商品の最終入庫日は取り消した入庫（11/20）を数えない
        assert_eq!(
            get_stock_detail(&conn, "CL-001")
                .unwrap()
                .last_receiving_date
                .as_deref(),
            Some(D)
        );
    }

    #[test]
    fn test_cancel_transfer_voids_every_line_and_recomputes_all_products_req208() {
        // REQ-208 / REQ-210 / 31 §12.6c の手順 4・5 / TRACE-D14 / §65.7.2 / D-163（Test Plan T13）
        let (_dir, mut conn) = setup_test_db();
        create_test_product(&conn, "CX-OUT", 10);
        create_test_product(&conn, "CX-IN1", 0);
        create_test_product(&conn, "CX-IN2", 5);
        // 同じ商品の別の振替と入庫（残る側）
        let other_transfer = transfer(
            &mut conn,
            "cx-other",
            &[
                ("CX-OUT", TransferDirection::Out, 1),
                ("CX-IN1", TransferDirection::In, 1),
            ],
        );
        let other_receiving = receive(&mut conn, "cx-receiving", "CX-IN2", 1, D);
        let codes = ["CX-OUT", "CX-IN1", "CX-IN2"];
        let before_save = codes.map(|code| stock_of(&conn, code));
        assert_eq!(before_save, [9, 1, 6]);

        // 減らす 1・増やす 2（明細 3、movement 3）
        let target = transfer(
            &mut conn,
            "cx-target",
            &[
                ("CX-OUT", TransferDirection::Out, 4),
                ("CX-IN1", TransferDirection::In, 2),
                ("CX-IN2", TransferDirection::In, 3),
            ],
        );
        assert_eq!(codes.map(|code| stock_of(&conn, code)), [5, 3, 9]);
        let tables = ["transfer_records", "transfer_items", "inventory_movements"];
        let row_counts = tables.map(|table| rows(&conn, table));

        let result = cancel(&mut conn, ReferenceType::TransferRecord, target);

        assert!(result.stock_warnings.is_empty());
        assert_eq!(codes.map(|code| stock_of(&conn, code)), before_save);
        assert_eq!(
            voided(&conn, ReferenceType::TransferRecord, target),
            [true; 3]
        );
        assert_eq!(
            voided(&conn, ReferenceType::TransferRecord, other_transfer),
            [false; 2]
        );
        assert_eq!(
            voided(&conn, ReferenceType::ReceivingRecord, other_receiving),
            [false]
        );
        assert_eq!(tables.map(|table| rows(&conn, table)), row_counts);
        assert_eq!(last_cancel_log(&conn)["voided_movement_count"], 3);
        assert_eq!(last_cancel_log(&conn)["record_type"], "transfer_record");

        // 増やした商品を廃棄した後の取消: 止めずに、負になった商品を知らせる（INV-3）
        create_test_product(&conn, "CX-SOLD", 0);
        let sold_out = transfer(
            &mut conn,
            "cx-sold",
            &[
                ("CX-OUT", TransferDirection::Out, 1),
                ("CX-SOLD", TransferDirection::In, 2),
            ],
        );
        dispose(&mut conn, "cx-disposal", "CX-SOLD", 2, D);
        let result = cancel(&mut conn, ReferenceType::TransferRecord, sold_out);
        assert_eq!(stock_of(&conn, "CX-SOLD"), -2);
        assert_eq!(
            result.stock_warnings,
            ["テスト商品 CX-SOLD: 在庫がマイナスになりました（-2）"]
        );
    }
}
