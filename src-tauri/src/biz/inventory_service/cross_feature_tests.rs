//! docs/diagrams/cross-feature-verification.md XFA-D1〜D5。
//! 実BIZを有限の操作列で実行する。期待値は合成業務イベントだけから更新する。

use super::test_support::{create_test_product, stock_of};
use super::{create_disposal, create_receiving, ReceivingCreateRequest};
use crate::biz::stocktake_service::{self, CompletionBlockReason};
use crate::biz::{integrity_service, BizError};
use crate::db::inventory_repo::{self, MovementType, NewMovement};
use crate::db::{self, DbConnection};
use rusqlite::types::Value;
use serde_json::json;

const DATE: &str = "2026-09-16";
const CODES: [&str; 2] = ["XFA-MOVED", "XFA-STILL"];
const INITIAL: [i64; 2] = [10, 20];

#[derive(Clone, Copy, Debug)]
enum Operation {
    Receive,
    Dispose,
    Reopen,
}

const OPERATIONS: [Operation; 3] = [Operation::Receive, Operation::Dispose, Operation::Reopen];

struct World {
    // 接続を先にdropしてから一時directoryを消す（Windowsのopen-file制約にも従う）。
    conn: Option<DbConnection>,
    dir: tempfile::TempDir,
    /// 期待する在庫（現物の数と同じ）
    stock: [i64; 2],
    receiving: Option<ReceivingCreateRequest>,
    trace: Vec<String>,
}

impl World {
    fn new() -> Self {
        let (dir, conn) = db::test_support::setup_test_db();
        for (code, stock) in CODES.iter().zip(INITIAL) {
            create_test_product(&conn, code, stock);
        }
        Self {
            dir,
            conn: Some(conn),
            stock: INITIAL,
            receiving: None,
            trace: Vec::new(),
        }
    }

    fn conn(&self) -> &DbConnection {
        self.conn.as_ref().unwrap()
    }
    fn conn_mut(&mut self) -> &mut DbConnection {
        self.conn.as_mut().unwrap()
    }

    fn perform(&mut self, operation: Operation) {
        self.trace.push(format!("{operation:?}"));
        let key = format!("xfa-{}", self.trace.len());
        match operation {
            Operation::Receive => {
                let request = serde_json::from_value::<ReceivingCreateRequest>(json!({
                    "idempotency_key":key, "supplier_id":null, "receiving_date":DATE, "note":null,
                    "items":[{"product_code":CODES[0],"quantity":3,"cost_price_centi":50}]
                }))
                .unwrap();
                assert!(
                    create_receiving(self.conn_mut(), request.clone())
                        .unwrap()
                        .created
                );
                self.receiving = Some(request);
                self.stock[0] += 3;
            }
            Operation::Dispose => {
                let request = serde_json::from_value(json!({
                    "idempotency_key":key, "disposal_date":DATE,
                    "items":[{"product_code":CODES[0],"disposal_type":"disposal",
                        "quantity":1,"cost_price_centi":50,"reason":"合成検証"}]
                }))
                .unwrap();
                assert!(create_disposal(self.conn_mut(), request).unwrap().created);
                self.stock[0] -= 1;
            }
            Operation::Reopen => {
                drop(self.conn.take());
                self.conn = Some(
                    db::init_database(self.dir.path().join("test.db").to_str().unwrap()).unwrap(),
                );
            }
        }
    }

    fn repeat_receiving(&mut self, conflict: bool) {
        self.trace
            .push(format!("RepeatReceiving(conflict={conflict})"));
        let before = self.business_snapshot();
        let mut request = self.receiving.as_ref().unwrap().clone();
        if conflict {
            request.items[0].quantity += 1;
        }
        let result = create_receiving(self.conn_mut(), request);
        if conflict {
            assert!(matches!(result, Err(BizError::IdempotencyConflict(_))));
        } else {
            let result = result.unwrap();
            assert!(result.idempotent_replay && !result.created);
        }
        assert_eq!(before, self.business_snapshot(), "prefix={:?}", self.trace);
    }

    fn mismatch(&self) -> Option<String> {
        let stocks = CODES.map(|code| stock_of(self.conn(), code));
        let sums = CODES.map(|code| {
            self.conn()
                .query_row(
                    "SELECT COALESCE(SUM(quantity),0) FROM inventory_movements
                     WHERE product_code=?1 AND is_voided=0",
                    [code],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap()
        });
        (stocks != self.stock || sums != self.stock).then(|| {
            format!(
                "expected={:?}; actual stock={stocks:?}, ledger={sums:?}",
                self.stock
            )
        })
    }

    fn check(&self) {
        if let Some(error) = self.mismatch() {
            panic!("prefix={:?}\n{error}", self.trace);
        }
    }

    fn business_snapshot(&self) -> Vec<Vec<Vec<Value>>> {
        // 操作ログは拒否理由を記録してよい。業務データは全列比較し、件数だけにしない。
        [
            "products",
            "receiving_records",
            "receiving_items",
            "disposal_records",
            "disposal_items",
            "inventory_movements",
        ]
        .iter()
        .map(|table| {
            let mut stmt = self
                .conn()
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
                .unwrap();
            let width = stmt.column_count();
            stmt.query_map([], |row| (0..width).map(|col| row.get(col)).collect())
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .collect()
    }
}

#[test]
fn test_cross_feature_req201_req204_model() {
    // REQ-201 / REQ-204: XFA-D1,D3。
    for first in OPERATIONS {
        for second in OPERATIONS {
            let mut world = World::new();
            world.check();
            for operation in [first, second, Operation::Receive, Operation::Reopen] {
                world.perform(operation);
                world.check();
            }
            world.repeat_receiving(false);
            world.check();
            world.repeat_receiving(true);
            world.check();
            world.perform(Operation::Reopen);
            world.check();
        }
    }
}

// --- 棚卸しと入出庫の前後（XFA-D2。ADR SPEC-STK-CNT-D3・D6、35） ---
//
// DATE を今日とする。
// oracle: (a) SKU0 が要再確認なら範囲が現物の数を含み、そうでなければ写しが現物の数と同じ（黙ってずれない）、
// (b) 完了が通ったら写しが完了の前と同じで現物の数と同じ、(c) trace ごとの completion_blocked の列が期待と同じ。

#[derive(Clone, Copy, Debug)]
enum Temporal {
    /// 棚卸しを開始する
    Start,
    /// SKU0 の既定の計数（日付 DATE、値は現物の数）
    Count,
    /// SKU0 の fresh な計数（今日 DATE）
    Recount,
    /// 業務日 DATE の入出庫
    Move(Operation),
    /// もう一方の商品を 0 にしてから完了する。completion_blocked なら理由を積んで続ける
    Complete,
}

struct TemporalWorld {
    world: World,
    stocktake: i64,
    zeroed: bool,
    blocked: Vec<Vec<CompletionBlockReason>>,
    completed: bool,
}

impl TemporalWorld {
    /// SKU0 の写し（在庫・要再確認の印・範囲）
    fn copy(&self) -> (i64, bool, Option<i64>, Option<i64>) {
        self.world
            .conn()
            .query_row(
                "SELECT stock_quantity, stock_recheck, stock_range_low, stock_range_high
                 FROM products WHERE product_code=?1",
                [CODES[0]],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
    }

    fn save(&mut self, fresh: bool) {
        let item = self
            .world
            .conn()
            .query_row(
                "SELECT id FROM stocktake_items WHERE stocktake_id=?1 AND product_code=?2",
                (self.stocktake, CODES[0]),
                |r| r.get(0),
            )
            .unwrap();
        let count_value = self.world.stock[0];
        stocktake_service::save_stock_count(
            self.world.conn_mut(),
            &stocktake_service::SaveStockCountRequest {
                product_code: CODES[0].to_string(),
                count_value,
                fresh,
                business_date: DATE.to_string(),
                stocktake_item_id: Some(item),
            },
            DATE,
        )
        .unwrap();
    }

    fn act(&mut self, action: Temporal) -> Option<String> {
        match action {
            Temporal::Start => {
                self.stocktake = stocktake_service::start_stocktake(self.world.conn_mut())
                    .unwrap()
                    .stocktake_id;
                // 開始日を DATE の年に揃える（実時計のままだと年が変わると基準日の下限が DATE より後になる。D-167）
                self.world
                    .conn()
                    .execute(
                        "UPDATE stocktakes SET started_at = '2026-09-01T09:00:00' WHERE id = ?1",
                        [self.stocktake],
                    )
                    .unwrap();
            }
            Temporal::Count => self.save(false),
            Temporal::Recount => self.save(true),
            Temporal::Move(operation) => self.world.perform(operation),
            Temporal::Complete => {
                let stocktake_id = self.stocktake;
                if !self.zeroed {
                    stocktake_service::zero_uncounted_items(
                        self.world.conn_mut(),
                        stocktake_id,
                        &[CODES[1].to_string()],
                        DATE,
                        DATE,
                    )
                    .unwrap();
                    self.zeroed = true;
                }
                let before = self.copy();
                let result = stocktake_service::complete_stocktake(
                    self.world.conn_mut(),
                    &stocktake_service::CompleteStocktakeRequest {
                        stocktake_id,
                        today: DATE.to_string(),
                        base_date: DATE.to_string(),
                        ..Default::default()
                    },
                );
                match result {
                    Ok(_) => {
                        self.completed = true;
                        let after = self.copy();
                        if after != before || after != (self.world.stock[0], false, None, None) {
                            return Some(format!("(b) before={before:?} after={after:?}"));
                        }
                    }
                    Err(BizError::StocktakeGuard { recovery, .. }) => self.blocked.push(
                        recovery
                            .targets
                            .iter()
                            .filter_map(|target| target.block_reason)
                            .collect(),
                    ),
                    Err(error) => panic!("fixture/BIZ completion error: {error:?}"),
                }
            }
        }
        let physical = self.world.stock[0];
        let ok = match self.copy() {
            (_, true, Some(low), Some(high)) => low <= physical && physical <= high,
            (stock, false, None, None) => stock == physical,
            _ => false,
        };
        (!ok).then(|| format!("(a) copy={:?} physical={physical}", self.copy()))
    }
}

/// trace を走らせ、completion_blocked の理由の列を返す。oracle (a)(b) が破れたら Err
fn temporal_trace(actions: &[Temporal]) -> Result<Vec<Vec<CompletionBlockReason>>, String> {
    let mut world = TemporalWorld {
        world: World::new(),
        stocktake: 0,
        zeroed: false,
        blocked: Vec::new(),
        completed: false,
    };
    for (index, action) in actions.iter().enumerate() {
        if let Some(failure) = world.act(*action) {
            let internal = integrity_service::run_integrity_check(world.world.conn()).unwrap();
            return Err(format!(
                "prefix={:?}; {failure}; internal mismatches={}",
                &actions[..=index],
                internal.mismatch_count
            ));
        }
    }
    assert!(
        world.completed,
        "fixture must complete the stocktake: {actions:?}"
    );
    Ok(world.blocked)
}

#[test]
fn test_cross_feature_req205_controls() {
    // REQ-205: XFA-D2。数えて動かずに終える列と、動かした後に入れ直して終える列は、一度も止まらない
    use Temporal::*;
    for actions in [
        vec![Start, Count, Complete],
        vec![Start, Count, Move(Operation::Receive), Recount, Complete],
        vec![Start, Count, Move(Operation::Dispose), Recount, Complete],
    ] {
        assert_eq!(temporal_trace(&actions), Ok(vec![]), "{actions:?}");
    }
}

#[test]
fn test_cross_feature_req205_count_then_movement_is_kept() {
    // REQ-205 / REQ-201 / REQ-204: XFA-D2,D4。数えた後の入出庫が完了で打ち消されない。
    // 同じ日の記録は決まらないので 1 回目の完了は要再確認で止まり、入れ直しの後に通る
    use Temporal::*;
    for operation in [Operation::Receive, Operation::Dispose] {
        let actions = [Start, Count, Move(operation), Complete, Recount, Complete];
        assert_eq!(
            temporal_trace(&actions),
            Ok(vec![vec![CompletionBlockReason::Recheck]]),
            "{actions:?}"
        );
    }
}

#[test]
fn test_cross_feature_req904_model_detects_consistent_corruption() {
    // REQ-904: XFA-D1,D3。棚卸し処理ではなく検査モデルの健全性を確認する。
    let world = World::new();
    world.check();
    world
        .conn()
        .execute(
            "UPDATE products SET stock_quantity=stock_quantity+1 WHERE product_code=?1",
            [CODES[0]],
        )
        .unwrap();
    inventory_repo::insert_movement(
        world.conn(),
        &NewMovement {
            product_code: CODES[0].into(),
            movement_type: MovementType::Receiving,
            quantity: 1,
            stock_after: INITIAL[0] + 1,
            reference_type: None,
            reference_id: None,
            note: Some("合成mutation".into()),
            business_date: "2026-04-01".to_string(),
        },
    )
    .unwrap();
    assert_eq!(
        integrity_service::run_integrity_check(world.conn())
            .unwrap()
            .mismatch_count,
        0
    );
    assert!(
        world.mismatch().is_some(),
        "independent model must reject coherent wrong data"
    );
}
