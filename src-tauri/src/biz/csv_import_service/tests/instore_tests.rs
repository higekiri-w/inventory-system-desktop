//! ③ 売上・返品の店内コード対応（D-188。Plan Packet instore-code-sales（docs/plans、2026-12-16） の Test Plan）

use crate::biz::csv_import_service::test_support::*;
use crate::biz::csv_import_service::*;
use crate::biz::instore_code::{reserve_for_test, NumberCandidate};
use crate::biz::inventory_service::{create_return, ReturnCreateRequest, ReturnItemInput};
use crate::biz::BizError;
use crate::db::return_repo::{ReturnDirection, ReturnExchangeType};
use crate::db::sales_repo::CsvImportStatus;
use crate::db::test_support::setup_test_db;
use crate::db::DbConnection;

const L: usize = LAYOUT_A_FIRST_DATA_LINE;

/// 品を作る（`jan` が None なら元JAN の無い品）
fn product(conn: &DbConnection, code: &str, jan: Option<&str>, stock: i64, linked: bool) {
    create_test_product_with_jan(conn, code, jan.unwrap_or("4999999999999"), stock, linked);
    if jan.is_none() {
        conn.execute(
            "UPDATE products SET jan_code = NULL WHERE product_code = ?1",
            [code],
        )
        .unwrap();
    }
}

fn stock(conn: &DbConnection, code: &str) -> i64 {
    stock_copy(conn, code).0
}

/// 書く表の行数と、全部の品の在庫の写し（確定を拒んだ前後で同じかを見る）
fn surface(conn: &DbConnection) -> Vec<i64> {
    let mut values: Vec<i64> = [
        "csv_imports",
        "sale_records",
        "inventory_movements",
        "csv_import_errors",
    ]
    .iter()
    .map(|table| {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    })
    .collect();
    let mut stmt = conn
        .prepare("SELECT stock_quantity FROM products ORDER BY product_code")
        .unwrap();
    values.extend(
        stmt.query_map([], |row| row.get::<_, i64>(0))
            .unwrap()
            .map(Result::unwrap),
    );
    values
}

/// 返品・交換を保存する（明細は (商品, 向き, レジで読んだか)。渡しがあれば交換）
fn save_return(
    conn: &mut DbConnection,
    key: &str,
    date: &str,
    lines: &[(&str, ReturnDirection, bool)],
) -> Vec<String> {
    let exchange = lines
        .iter()
        .any(|(_, direction, _)| matches!(direction, ReturnDirection::Out));
    create_return(
        conn,
        ReturnCreateRequest {
            idempotency_key: key.to_string(),
            return_type: if exchange {
                ReturnExchangeType::Exchange
            } else {
                ReturnExchangeType::Return
            },
            return_date: date.to_string(),
            receipt_image_path: None,
            note: None,
            items: lines
                .iter()
                .map(|(code, direction, read)| ReturnItemInput {
                    product_code: code.to_string(),
                    direction: *direction,
                    quantity: 1,
                    register_processed: *read,
                })
                .collect(),
        },
    )
    .unwrap()
    .stock_applied_lines
    .into_iter()
    .map(|line| line.product_code)
    .collect()
}

fn read_in(conn: &mut DbConnection, key: &str, date: &str, code: &str) {
    save_return(conn, key, date, &[(code, ReturnDirection::In, true)]);
}

fn preview(
    conn: &DbConnection,
    settlement_no: i64,
    date: &str,
    rows: &[(&str, &str, i32, i32)],
) -> ParseValidateResult {
    parse_and_build_cache(conn, make_z004_bytes(settlement_no, date, rows), "Z004.CSV")
}

fn commit(
    conn: &mut DbConnection,
    pv: ParseValidateResult,
    answers: Vec<RowAnswer>,
) -> Result<ImportResult, BizError> {
    commit_csv_import(
        conn,
        CommitRequest {
            cached_data: build_cached(pv),
            answers,
            today: TEST_TODAY.to_string(),
        },
    )
}

/// 取込みの行エラー（行番号・種別・文）を記録の詳細から読む
fn recorded_errors(
    conn: &DbConnection,
    import_id: i64,
) -> Vec<(usize, CsvImportErrorType, String)> {
    get_csv_import_record(conn, import_id)
        .unwrap()
        .error_rows
        .into_iter()
        .map(|row| (row.line_no, row.error_type, row.error_message))
        .collect()
}

/// 有効な売上（商品コード・行番号・数量・stock_linked）の取込みID ごとの一覧
fn sales_of(conn: &DbConnection, import_id: i64) -> Vec<(String, i64, i64, bool)> {
    let mut stmt = conn
        .prepare(
            "SELECT product_code, source_line_no, quantity, stock_linked FROM sale_records
             WHERE csv_import_id = ?1 AND is_voided = 0 ORDER BY source_line_no",
        )
        .unwrap();
    stmt.query_map([import_id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn movements_of(conn: &DbConnection, import_id: i64) -> Vec<(String, i64)> {
    let mut stmt = conn
        .prepare(
            "SELECT product_code, quantity FROM inventory_movements
             WHERE reference_type = 'csv_import' AND reference_id = ?1 AND is_voided = 0
             ORDER BY product_code",
        )
        .unwrap();
    stmt.query_map([import_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn candidate(code: &str, instore: Option<&str>) -> NumberCandidate {
    NumberCandidate {
        product_code: code.to_string(),
        name: format!("テスト商品 {code}"),
        instore_code: instore.map(str::to_string),
    }
}

// --- z004_classify（packet の「行の分け方」の表の全行、32 §15.3 手順 4）---

#[test]
fn test_z004_classify_req401_rows_follow_the_table() {
    // REQ-401 / 32 §15.3 手順 4 / AC9 の 1・3: 割当の合わない番号は行エラー、候補 0 は未登録、候補 1 はその品、
    // 候補 2 以上は選ぶ行（候補は不変キー・品名・店内コード）、共有の 0/0 は期間の中のレジで読んだ戻りで相殺の疑い、
    // ほかの 0/0 は除く、換えた数量が上限を越える行は行エラー。店内コードの行は元JAN の候補より先に決まる。
    // 選ぶ前の行は紐付け成功の件数と金額に数えない
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "C-SOLO", Some("4900000000011"), 10, true);
    product(&conn, "C-RED", Some("4900000000028"), 10, true);
    product(&conn, "C-BLUE", Some("4900000000028"), 10, true);
    let red = reserve_for_test(&conn, "C-RED", 1, 1, 1);
    let blue = reserve_for_test(&conn, "C-BLUE", 1, 1, 2);
    product(&conn, "C-OWN", None, 10, true);
    let own = reserve_for_test(&conn, "C-OWN", 1, 2, 1);
    // 店内コードと同じ数字を元JAN に持つ別の品（番号は店内コードを先に照合する）
    product(&conn, "C-JANDUP", Some(&own), 10, true);
    let gone = reserve_for_test(&conn, "C-GONE", 1, 3, 1);
    // 割当の合わない番号を元JAN に持つ品（元JAN で救済しない）
    product(&conn, "C-RESCUE", Some(&gone), 10, true);
    product(&conn, "C-LEN", Some("4900000000035"), 1000, true);
    conn.execute(
        "UPDATE products SET stock_unit = 'm' WHERE product_code = 'C-LEN'",
        [],
    )
    .unwrap();
    product(&conn, "C-ZERO-A", Some("4900000000042"), 10, true);
    product(&conn, "C-ZERO-B", Some("4900000000042"), 10, true);
    product(&conn, "C-OFF-A", Some("4900000000059"), 10, true);
    product(&conn, "C-OFF-B", Some("4900000000059"), 10, true);
    read_in(&mut conn, "off", "2026-03-20", "C-OFF-A");

    let pv = preview(
        &conn,
        1,
        "2026-03-21",
        &[
            ("4900000000011", "単独", 2, 200),
            (&own, "固有", 1, 300),
            ("4900000000028", "共有", 1, 500),
            (&gone, "欠け", 1, 100),
            ("4900000000066", "未登録", 1, 100),
            ("4900000000042", "共有0", 0, 0),
            ("4900000000059", "相殺", 0, 0),
            ("4900000000011", "単独0", 0, 0),
            (&gone, "欠け0", 0, 0),
            ("4900000000035", "長さ", 100_000, 100),
            ("4900000000035", "長さ", 3, 300),
        ],
    );
    assert_eq!(
        attached(&conn, &pv),
        [
            ("C-SOLO".to_string(), 2, 200),
            ("C-OWN".to_string(), 1, 300),
            ("C-LEN".to_string(), 300, 300),
        ]
    );
    assert_eq!(
        pv.preview_data.unresolved_rows,
        [UnresolvedRow {
            line_no: L + 2,
            normalized_jan: "4900000000028".to_string(),
            quantity: 1,
            amount: 500,
            candidates: vec![
                candidate("C-BLUE", Some(&blue)),
                candidate("C-RED", Some(&red))
            ],
        }]
    );
    let errors: Vec<(usize, CsvImportErrorType)> = all_errors(&conn, &pv)
        .into_iter()
        .map(|e| (e.line_no, e.error_type))
        .collect();
    assert_eq!(
        errors,
        [
            (L + 3, CsvImportErrorType::AssignmentMismatch),
            (L + 4, CsvImportErrorType::UnmatchedProduct),
            (L + 6, CsvImportErrorType::PossibleOffset),
            (L + 9, CsvImportErrorType::InvalidNumber),
        ]
    );
    let mismatch = &all_errors(&conn, &pv)[0];
    assert!(
        mismatch.error_message.contains("C-GONE") && mismatch.error_message.contains(&gone),
        "{}",
        mismatch.error_message
    );
    assert_eq!(pv.preview_data.matched_summary.count, 3);
    assert_eq!(pv.preview_data.matched_summary.total_amount, 800);
    assert_eq!(pv.preview_data.error_summary.possible_offset_count, 1);
}

// --- z004_commit_answers（確定の確かめ直し、32 §15.4 手順 3）---

/// 共有の行・単独の行・未登録の行・候補 1 の 0/0 の行・固有の店内コードの行・割当の合わない行の Z004
fn answers_db() -> (tempfile::TempDir, DbConnection, String, String) {
    let (dir, conn) = setup_test_db();
    product(&conn, "A-RED", Some("4900000000028"), 10, true);
    product(&conn, "A-BLUE", Some("4900000000028"), 10, true);
    product(&conn, "A-SOLO", Some("4900000000011"), 10, true);
    product(&conn, "A-ZERO", Some("4900000000042"), 10, true);
    product(&conn, "A-OWN", None, 10, true);
    let own = reserve_for_test(&conn, "A-OWN", 1, 1, 1);
    let gone = reserve_for_test(&conn, "A-GONE", 1, 2, 1);
    (dir, conn, own, gone)
}

fn answers_rows<'a>(own: &'a str, gone: &'a str) -> [(&'a str, &'a str, i32, i32); 6] {
    [
        ("4900000000028", "共有", 1, 100),
        ("4900000000011", "単独", 1, 100),
        ("4900000000066", "未登録", 1, 100),
        ("4900000000042", "候補1の0/0", 0, 0),
        (own, "固有", 1, 100),
        (gone, "欠け", 1, 100),
    ]
}

#[test]
fn test_z004_commit_answers_req401_rejects_answer_and_lookup_changes_before_writing() {
    // REQ-401 / 32 §15.4 手順 3 / BIZ-03-D1 / AC2: 回答の欠け・余り・重複・候補に無い品・false の決められない、
    // 候補の入れ替わり（[A,B] → [A,C]）、候補 1 の 0/0 の行が 2 品になる、未登録の行に品ができる、予約だけが
    // 変わる（消す・発行先を変える）は、書く前に拒み、表の行と在庫の写しを変えない
    let (_dir, mut conn, own, gone) = answers_db();
    let rows = answers_rows(&own, &gone);
    let rejects = |conn: &mut DbConnection, answers: Vec<RowAnswer>| {
        let pv = preview(conn, 1, "2026-03-21", &rows);
        let before = surface(conn);
        let result = commit(conn, pv, answers);
        assert!(
            matches!(result, Err(BizError::PreviewChanged { .. })),
            "{result:?}"
        );
        assert_eq!(surface(conn), before);
    };
    rejects(&mut conn, Vec::new());
    rejects(&mut conn, vec![choose(L, "A-RED"), choose(L + 1, "A-SOLO")]);
    rejects(&mut conn, vec![choose(L, "A-RED"), undecidable(L)]);
    rejects(&mut conn, vec![choose(L, "A-SOLO")]);
    rejects(
        &mut conn,
        vec![RowAnswer::Undecidable(UndecidableAnswer {
            line_no: L,
            undecidable: false,
        })],
    );

    // 番号を引いた結果が preview の時と違えば、回答が今の候補に合っていても拒む
    let lookup_changed = |conn: &mut DbConnection, change: &dyn Fn(&DbConnection)| {
        let pv = preview(conn, 1, "2026-03-21", &rows);
        change(conn);
        let before = surface(conn);
        let result = commit(conn, pv, vec![choose(L, "A-RED")]);
        assert!(
            matches!(result, Err(BizError::PreviewChanged { .. })),
            "{result:?}"
        );
        assert_eq!(surface(conn), before);
    };
    // 候補の入れ替わり（選んだ A は残る）
    lookup_changed(&mut conn, &|conn| {
        conn.execute(
            "UPDATE products SET jan_code = '4900000000097' WHERE product_code = 'A-BLUE'",
            [],
        )
        .unwrap();
        product(conn, "A-GREEN", Some("4900000000028"), 10, true);
    });
    conn.execute(
        "UPDATE products SET jan_code = '4900000000028' WHERE product_code = 'A-BLUE'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE products SET jan_code = '4900000000097' WHERE product_code = 'A-GREEN'",
        [],
    )
    .unwrap();
    // 読んだ時は候補が 1 品だった 0/0 の行に、同じ元JAN の品を登録した
    lookup_changed(&mut conn, &|conn| {
        product(conn, "A-ZERO-2", Some("4900000000042"), 10, true);
    });
    // そのあと読み直すと、期間の中のレジで読んだ戻りで相殺の疑いが出る
    read_in(&mut conn, "zero-read", "2026-03-20", "A-ZERO");
    let reread = preview(&conn, 1, "2026-03-21", &rows);
    assert_eq!(reread.preview_data.error_summary.possible_offset_count, 1);
    conn.execute(
        "UPDATE products SET jan_code = '4900000000080' WHERE product_code = 'A-ZERO-2'",
        [],
    )
    .unwrap();
    // 未登録だった行に品ができた
    lookup_changed(&mut conn, &|conn| {
        product(conn, "A-NEW", Some("4900000000066"), 10, true);
    });
    conn.execute(
        "UPDATE products SET jan_code = '4900000000073' WHERE product_code = 'A-NEW'",
        [],
    )
    .unwrap();
    // 予約だけを消す（品の元JAN と店内コードは同じ）
    lookup_changed(&mut conn, &|conn| {
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = 'A-OWN'",
            [],
        )
        .unwrap();
    });
    reserve_for_test(&conn, "A-OWN", 1, 1, 1);
    // 予約の発行先を変える
    lookup_changed(&mut conn, &|conn| {
        conn.execute(
            "UPDATE instore_code_reservations SET product_code = 'A-SOLO' WHERE product_code = 'A-OWN'",
            [],
        )
        .unwrap();
    });
    conn.execute(
        "UPDATE instore_code_reservations SET product_code = 'A-OWN' WHERE instore_code = ?1",
        [&own],
    )
    .unwrap();

    // 元に戻した登録で、回答のそろった確定は書く（共有の行は選んだ品、割当の合わない行は部分取込みの行エラー）
    let pv = preview(&conn, 1, "2026-03-21", &rows);
    let result = commit(&mut conn, pv, vec![choose(L, "A-RED")]).unwrap();
    assert_eq!(result.status, CsvImportStatus::CompletedPartial);
    assert_eq!(stock(&conn, "A-RED"), 9);
    assert_eq!(stock(&conn, "A-BLUE"), 10);
    assert_eq!(stock(&conn, "A-OWN"), 9);
}

#[test]
fn test_z004_commit_answers_req401_offset_only_change_is_recomputed_not_rejected() {
    // REQ-401 / 32 §15.4 手順 3 / AC2: 相殺の疑いの有無だけが preview の時と違うときは拒まず、確定の時点で
    // 求め直した結果を書く（疑いが出れば行エラー 1 件、消えれば何も書かない。どちらも売上と在庫の動きは 0）
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "O-A", Some("4900000000059"), 10, true);
    product(&conn, "O-B", Some("4900000000059"), 10, true);
    let rows = [("4900000000059", "相殺", 0, 0)];
    let pv = preview(&conn, 1, "2026-03-21", &rows);
    assert_eq!(pv.preview_data.error_summary.possible_offset_count, 0);
    read_in(&mut conn, "late", "2026-03-21", "O-A");
    let result = commit(&mut conn, pv, Vec::new()).unwrap();
    assert_eq!(result.status, CsvImportStatus::CompletedPartial);
    assert_eq!(
        recorded_errors(&conn, result.csv_import_id)
            .into_iter()
            .map(|(line, error_type, _)| (line, error_type))
            .collect::<Vec<_>>(),
        [(L, CsvImportErrorType::PossibleOffset)]
    );
    assert!(sales_of(&conn, result.csv_import_id).is_empty());
    assert!(movements_of(&conn, result.csv_import_id).is_empty());
}

// --- z004_write_rows（AC1、32 §15.4 手順 5・6）---

#[test]
fn test_z004_write_rows_req401_one_sale_per_attached_row_and_typed_errors() {
    // REQ-401 / AC1 / 32 §15.4 手順 5・6 / AC9 の 2: 売上は付いた行の数だけ、選んだ品の商品キーで入る。在庫の動きは
    // 在庫連動の品の行にだけある。決められない行・相殺の疑いの行・未登録の行・割当の合わない行は種別つきの行エラーで、
    // 売上も在庫の動きも無い。ほかの行は確定し、状態は completed_partial。長さの品は選んだ品の単位で換える
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "W-OWN", None, 10, true);
    let own = reserve_for_test(&conn, "W-OWN", 1, 1, 1);
    product(&conn, "W-SOLO", Some("4900000000011"), 10, false);
    product(&conn, "W-RED", Some("4900000000028"), 10, true);
    product(&conn, "W-BLUE", Some("4900000000028"), 10, true);
    let gone = reserve_for_test(&conn, "W-GONE", 1, 2, 1);
    product(&conn, "W-OFF-A", Some("4900000000059"), 10, true);
    product(&conn, "W-OFF-B", Some("4900000000059"), 10, true);
    read_in(&mut conn, "w-off", "2026-03-21", "W-OFF-A");
    product(&conn, "W-LEN-A", Some("4900000000035"), 1000, true);
    product(&conn, "W-LEN-B", Some("4900000000035"), 1000, true);
    conn.execute(
        "UPDATE products SET stock_unit = 'm' WHERE product_code LIKE 'W-LEN-%'",
        [],
    )
    .unwrap();

    let pv = preview(
        &conn,
        1,
        "2026-03-21",
        &[
            (&own, "固有", 1, 100),
            ("4900000000011", "単独", 1, 100),
            ("4900000000028", "共有1", 1, 100),
            ("4900000000028", "共有2", 1, 100),
            ("4900000000066", "未登録", 1, 100),
            (&gone, "欠け", 1, 100),
            ("4900000000059", "相殺", 0, 0),
            ("4900000000035", "長さ", 2, 400),
        ],
    );
    let result = commit(
        &mut conn,
        pv,
        vec![
            choose(L + 2, "W-RED"),
            undecidable(L + 3),
            choose(L + 7, "W-LEN-B"),
        ],
    )
    .unwrap();
    assert_eq!(result.status, CsvImportStatus::CompletedPartial);
    assert_eq!((result.total_items, result.total_amount), (4, 700));
    assert_eq!(result.skipped_count, 4);
    let id = result.csv_import_id;
    assert_eq!(
        sales_of(&conn, id),
        [
            ("W-OWN".to_string(), (L) as i64, 1, true),
            ("W-SOLO".to_string(), (L + 1) as i64, 1, false),
            ("W-RED".to_string(), (L + 2) as i64, 1, true),
            ("W-LEN-B".to_string(), (L + 7) as i64, 200, true),
        ]
    );
    assert_eq!(
        movements_of(&conn, id),
        [
            ("W-LEN-B".to_string(), -200),
            ("W-OWN".to_string(), -1),
            ("W-RED".to_string(), -1),
        ]
    );
    assert_eq!(
        recorded_errors(&conn, id)
            .into_iter()
            .map(|(line, error_type, _)| (line, error_type))
            .collect::<Vec<_>>(),
        [
            (L + 3, CsvImportErrorType::Undecidable),
            (L + 4, CsvImportErrorType::UnmatchedProduct),
            (L + 5, CsvImportErrorType::AssignmentMismatch),
            (L + 6, CsvImportErrorType::PossibleOffset),
        ]
    );
    assert_eq!(
        (stock(&conn, "W-RED"), stock(&conn, "W-BLUE")),
        (9, 10),
        "決められない行は在庫を動かさない"
    );
}

// --- z004_error_types（pos-tables §12a、32 §15.6a。単独の経路。SD は daily_report_import_service の試験）---

#[test]
fn test_z004_error_types_req401_new_types_round_trip_and_keep_commit_time_text() {
    // REQ-401 / 32 §15.6a / 24 §14.13a: 新しい 3 種と前からある種別（未登録・JAN 不正）の行が見分けられて読み戻せ、
    // 正常な行は確定する。割当の合わない行の品名・番号・原因は確定の時点の値で、後で品を直しても変わらない
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "E-OK", Some("4900000000011"), 10, true);
    product(&conn, "E-RED", Some("4900000000028"), 10, true);
    product(&conn, "E-BLUE", Some("4900000000028"), 10, true);
    product(&conn, "E-OFF-A", Some("4900000000059"), 10, true);
    product(&conn, "E-OFF-B", Some("4900000000059"), 10, true);
    read_in(&mut conn, "e-off", "2026-03-21", "E-OFF-A");
    product(&conn, "E-MIS", None, 10, true);
    let mis = reserve_for_test(&conn, "E-MIS", 1, 1, 1);
    conn.execute(
        "DELETE FROM instore_code_reservations WHERE product_code = 'E-MIS'",
        [],
    )
    .unwrap();
    let bytes = layout_a_bytes(
        "0001",
        "0001",
        "2026-03-21",
        &[
            "\"1\",\"4900000000011\",\"正常\",\"1\",\"100\"".to_string(),
            "\"2\",\"4900000000028\",\"共有\",\"1\",\"100\"".to_string(),
            "\"3\",\"4900000000059\",\"相殺\",\"0\",\"0\"".to_string(),
            format!("\"4\",\"{mis}\",\"欠け\",\"1\",\"100\""),
            "\"5\",\"4900000000066\",\"未登録\",\"1\",\"100\"".to_string(),
            "\"6\",\"00000000000000\",\"\",\"1\",\"100\"".to_string(),
        ],
    );
    let result =
        commit_bytes_with_answers(&mut conn, bytes, "Z004.CSV", vec![undecidable(L + 1)]).unwrap();
    let id = result.csv_import_id;
    assert_eq!(result.total_items, 1);
    let errors = recorded_errors(&conn, id);
    assert_eq!(
        errors
            .iter()
            .map(|(line, error_type, _)| (*line, *error_type))
            .collect::<Vec<_>>(),
        [
            (L + 1, CsvImportErrorType::Undecidable),
            (L + 2, CsvImportErrorType::PossibleOffset),
            (L + 3, CsvImportErrorType::AssignmentMismatch),
            (L + 4, CsvImportErrorType::UnmatchedProduct),
            (L + 5, CsvImportErrorType::InvalidJan),
        ]
    );
    let message = errors[2].2.clone();
    assert!(
        message.contains("テスト商品 E-MIS") && message.contains(&mis),
        "{message}"
    );
    // 品を直しても、記録の文は確定の時点のまま
    conn.execute(
        "UPDATE products SET name = '直した名前' WHERE product_code = 'E-MIS'",
        [],
    )
    .unwrap();
    assert_eq!(recorded_errors(&conn, id)[2].2, message);
}

// --- z004_offset（相殺の疑いの期間と対象、32 §15.3 手順 4b、21 §10.3。単独の経路）---

/// 共有の群（G-A・G-B）と別の品で、精算 12（2026-03-12）の preview の相殺の疑いの件数を数える。
/// `previous` が Some なら、先に精算 10 をその日に取り込む
fn offset_count(
    previous: Option<&str>,
    returns: &[(&str, &str, ReturnDirection, bool, bool)],
) -> usize {
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "G-A", Some("4900000000059"), 10, true);
    product(&conn, "G-B", Some("4900000000059"), 10, true);
    product(&conn, "G-OTHER", Some("4900000000011"), 10, true);
    if let Some(date) = previous {
        commit_bytes(
            &mut conn,
            make_z004_bytes(10, date, &[("4900000000011", "前", 1, 100)]),
            "prev",
        )
        .unwrap();
    }
    for (index, (code, date, direction, read, canceled)) in returns.iter().enumerate() {
        let mut lines = vec![(*code, *direction, *read)];
        if matches!(direction, ReturnDirection::Out) {
            lines.insert(0, ("G-OTHER", ReturnDirection::In, false));
        }
        save_return(&mut conn, &format!("r{index}"), date, &lines);
        if *canceled {
            conn.execute(
                "UPDATE return_records SET canceled_at = '2026-03-12T10:00:00', cancel_reason = '誤り'
                 WHERE idempotency_key = ?1",
                [format!("r{index}")],
            )
            .unwrap();
        }
    }
    preview(&conn, 12, "2026-03-12", &[("4900000000059", "相殺", 0, 0)])
        .preview_data
        .error_summary
        .possible_offset_count
}

#[test]
fn test_z004_offset_req401_window_and_targets() {
    // REQ-401 / 32 §15.3 手順 4b / 21 §10.3 / AC3: 期間は前の締めの精算日から今回の精算日まで（両端を含む）。
    // 前の有効な精算が無ければ今回の精算日以前の全部。別の群・読んでいない・取り消した・渡しだけの明細は数えない
    use ReturnDirection::{In, Out};
    assert_eq!(
        offset_count(None, &[("G-A", "2026-01-05", In, true, false)]),
        1
    );
    assert_eq!(
        offset_count(None, &[("G-A", "2026-03-13", In, true, false)]),
        0
    );
    let prev = Some("2026-03-10");
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-09", In, true, false)]),
        0
    );
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-10", In, true, false)]),
        1
    );
    assert_eq!(
        offset_count(prev, &[("G-B", "2026-03-12", In, true, false)]),
        1
    );
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-13", In, true, false)]),
        0
    );
    assert_eq!(
        offset_count(prev, &[("G-OTHER", "2026-03-11", In, true, false)]),
        0
    );
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-11", In, false, false)]),
        0
    );
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-11", In, true, true)]),
        0
    );
    assert_eq!(
        offset_count(prev, &[("G-A", "2026-03-11", Out, true, false)]),
        0
    );
}

#[test]
fn test_z004_offset_req401_judged_with_active_imports_at_each_time() {
    // REQ-401 / 32 §15.3 手順 4b・§15.4 手順 3 / AC3: 取り消して取り込み直したときは、その時点の有効な取込みで
    // 前の締めを決める。preview の後に保存・取消した返品は、確定の時点で求め直す（状態・行エラー・売上・在庫の動き）
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "H-A", Some("4900000000059"), 10, true);
    product(&conn, "H-B", Some("4900000000059"), 10, true);
    product(&conn, "H-OTHER", Some("4900000000011"), 10, true);
    let ten = commit_bytes(
        &mut conn,
        make_z004_bytes(10, "2026-03-10", &[("4900000000011", "前", 1, 100)]),
        "ten",
    )
    .unwrap();
    read_in(&mut conn, "early", "2026-03-05", "H-A");
    let rows = [("4900000000059", "相殺", 0, 0)];
    let count = |conn: &DbConnection| {
        preview(conn, 12, "2026-03-12", &rows)
            .preview_data
            .error_summary
            .possible_offset_count
    };
    assert_eq!(count(&conn), 0, "前の締め（精算 10）より前の返品");
    rollback_csv_import(&mut conn, ten.csv_import_id).unwrap();
    assert_eq!(
        count(&conn),
        1,
        "精算 10 を取り消すと、今回の精算日以前の全部を見る"
    );
    conn.execute(
        "UPDATE return_records SET canceled_at = '2026-03-12T09:00:00', cancel_reason = '誤り'
         WHERE idempotency_key = 'early'",
        [],
    )
    .unwrap();

    // preview の時は疑いが無く、確定の前に対象の返品を保存した → 確定が疑いを残す
    let pv = preview(&conn, 12, "2026-03-12", &rows);
    read_in(&mut conn, "late", "2026-03-11", "H-B");
    let result = commit(&mut conn, pv, Vec::new()).unwrap();
    assert_eq!(result.status, CsvImportStatus::CompletedPartial);
    assert_eq!(
        recorded_errors(&conn, result.csv_import_id)[0].1,
        CsvImportErrorType::PossibleOffset
    );
    assert!(sales_of(&conn, result.csv_import_id).is_empty());
    assert!(movements_of(&conn, result.csv_import_id).is_empty());

    // preview の時にあった返品を取り消して確定 → 疑いは残らない
    let (_dir2, mut conn) = setup_test_db();
    product(&conn, "H-A", Some("4900000000059"), 10, true);
    product(&conn, "H-B", Some("4900000000059"), 10, true);
    read_in(&mut conn, "there", "2026-03-11", "H-A");
    let pv = preview(&conn, 12, "2026-03-12", &rows);
    assert_eq!(pv.preview_data.error_summary.possible_offset_count, 1);
    conn.execute(
        "UPDATE return_records SET canceled_at = '2026-03-12T09:00:00', cancel_reason = '誤り'",
        [],
    )
    .unwrap();
    let result = commit(&mut conn, pv, Vec::new()).unwrap();
    assert_eq!(result.status, CsvImportStatus::Completed);
    assert!(recorded_errors(&conn, result.csv_import_id).is_empty());
}

// --- z004_rollback_reselect（AC4、32 §15.5・§15.6a、ADR D7）---

#[test]
fn test_z004_rollback_reselect_req401_rollback_then_choose_again() {
    // REQ-401 / AC4 / ADR SPEC-STK-CNT-D7: 取消はその取込みの行だけを戻し、別の取込みは残す。同じ file を取り込み直して
    // 決められないとした行に品を選ぶと、選んだ品から一度だけ減る。取消の前の取込みの行エラーは種別と元の行つきで残り、
    // 前からある種別の読み戻しも変わらない。知らない種別は黙って読まない
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "R-RED", Some("4900000000028"), 10, true);
    product(&conn, "R-BLUE", Some("4900000000028"), 10, true);
    product(&conn, "R-SOLO", Some("4900000000011"), 10, true);
    let bytes = make_z004_bytes(
        1,
        "2026-03-21",
        &[
            ("4900000000028", "共有1", 1, 100),
            ("4900000000028", "共有2", 1, 100),
            ("4900000000066", "未登録", 1, 100),
        ],
    );
    let first = commit_bytes_with_answers(
        &mut conn,
        bytes.clone(),
        "Z004.CSV",
        vec![choose(L, "R-BLUE"), undecidable(L + 1)],
    )
    .unwrap();
    let other = commit_bytes(
        &mut conn,
        make_z004_bytes(2, "2026-03-22", &[("4900000000011", "単独", 1, 100)]),
        "other",
    )
    .unwrap();
    assert_eq!(
        (
            stock(&conn, "R-BLUE"),
            stock(&conn, "R-RED"),
            stock(&conn, "R-SOLO")
        ),
        (9, 10, 9)
    );
    rollback_csv_import(&mut conn, first.csv_import_id).unwrap();
    assert_eq!(
        (
            stock(&conn, "R-BLUE"),
            stock(&conn, "R-RED"),
            stock(&conn, "R-SOLO")
        ),
        (10, 10, 9)
    );
    assert_eq!(sales_of(&conn, other.csv_import_id).len(), 1);
    let kept: Vec<(usize, CsvImportErrorType)> = recorded_errors(&conn, first.csv_import_id)
        .into_iter()
        .map(|(line, error_type, _)| (line, error_type))
        .collect();
    assert_eq!(
        kept,
        [
            (L + 1, CsvImportErrorType::Undecidable),
            (L + 2, CsvImportErrorType::UnmatchedProduct),
        ]
    );

    let again = commit_bytes_with_answers(
        &mut conn,
        bytes,
        "Z004.CSV",
        vec![choose(L, "R-BLUE"), choose(L + 1, "R-RED")],
    )
    .unwrap();
    assert_eq!((stock(&conn, "R-BLUE"), stock(&conn, "R-RED")), (9, 9));
    assert_eq!(movements_of(&conn, again.csv_import_id).len(), 2);
    assert_eq!(recorded_errors(&conn, first.csv_import_id).len(), 2);

    // 知らない種別の行は読み戻しの失敗にする（DB の CHECK を外して入れた壊れた行）
    conn.execute_batch("PRAGMA ignore_check_constraints = ON;")
        .unwrap();
    conn.execute(
        "INSERT INTO csv_import_errors (csv_import_id, source_line_no, normalized_jan, raw_name,
             raw_quantity, raw_amount, error_type, error_message, created_at)
         VALUES (?1, 99, NULL, 'x', '1', '1', 'mystery', 'x', '2026-03-22T00:00:00')",
        [again.csv_import_id],
    )
    .unwrap();
    assert!(get_csv_import_record(&conn, again.csv_import_id).is_err());
}

// --- z004_stock_linked（31 §12.4、D-166、32 §15.4 手順 5）---

#[test]
fn test_z004_stock_linked_req401_return_save_and_commit_agree() {
    // REQ-401 / REQ-202 / D-166 / 31 §12.4: 検査数字の合わない元JAN の連動の品（在庫 10）で、レジで読んだ戻りの
    // 保存の直後は 10、その負の行の確定の後は 11、その売上の stock_linked は 1。売上の stock_linked は付いた品の
    // 確定の時点の pos_stock_sync で、共有の元JAN の連動の品を選んだ行は 1、連動しない品を選んだ行は 0 で在庫は動かない
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "K-BAD", Some("4901234567880"), 10, true);
    read_in(&mut conn, "k-bad", "2026-03-20", "K-BAD");
    assert_eq!(stock(&conn, "K-BAD"), 10);
    let result = commit_bytes(
        &mut conn,
        make_z004_bytes(1, "2026-03-21", &[("4901234567880", "戻り", -1, -100)]),
        "bad",
    )
    .unwrap();
    assert_eq!(stock(&conn, "K-BAD"), 11);
    assert_eq!(
        sales_of(&conn, result.csv_import_id),
        [("K-BAD".to_string(), L as i64, -1, true)]
    );

    product(&conn, "K-LINK", Some("4900000000028"), 10, true);
    product(&conn, "K-NOSYNC", Some("4900000000028"), 10, false);
    let shared = commit_bytes_with_answers(
        &mut conn,
        make_z004_bytes(
            2,
            "2026-03-22",
            &[
                ("4900000000028", "共有1", 1, 100),
                ("4900000000028", "共有2", 1, 100),
            ],
        ),
        "shared",
        vec![choose(L, "K-LINK"), choose(L + 1, "K-NOSYNC")],
    )
    .unwrap();
    assert_eq!(
        sales_of(&conn, shared.csv_import_id),
        [
            ("K-LINK".to_string(), L as i64, 1, true),
            ("K-NOSYNC".to_string(), (L + 1) as i64, 1, false),
        ]
    );
    assert_eq!(
        movements_of(&conn, shared.csv_import_id),
        [("K-LINK".to_string(), -1)]
    );
    assert_eq!((stock(&conn, "K-LINK"), stock(&conn, "K-NOSYNC")), (9, 10));
}

// --- return_register（AC6、31 §12.4、63 UI-03-D25）---

#[test]
fn test_return_register_req202_read_lines_restore_once_at_close() {
    // REQ-202 / AC6 / D-148・D-182・D-188: レジで読んだ在庫連動の品の戻り（ふつうの JAN・共有の元JAN・店内コードだけ）は
    // 保存では在庫が変わらず、その負の行を持つ Z004 の確定で一度だけ増える。読んでいない行と、連動しない品・番号の無い
    // 品の行は保存で動く。stock_applied_lines は保存で動かした明細だけ。締めで「決められない」とした行は戻さない
    let (_dir, mut conn) = setup_test_db();
    product(&conn, "T-PLAIN", Some("4900000000011"), 10, true);
    product(&conn, "T-RED", Some("4900000000028"), 10, true);
    product(&conn, "T-BLUE", Some("4900000000028"), 10, true);
    product(&conn, "T-OWN", None, 10, true);
    let own = reserve_for_test(&conn, "T-OWN", 1, 1, 1);
    product(&conn, "T-NOSYNC", Some("4900000000035"), 10, false);
    product(&conn, "T-BARE", None, 10, true);
    product(&conn, "T-NOTREAD", Some("4900000000042"), 10, true);

    let applied = save_return(
        &mut conn,
        "t-ret",
        "2026-03-21",
        &[
            ("T-PLAIN", ReturnDirection::In, true),
            ("T-RED", ReturnDirection::In, true),
            ("T-OWN", ReturnDirection::In, true),
            ("T-NOSYNC", ReturnDirection::In, true),
            ("T-BARE", ReturnDirection::In, true),
            ("T-NOTREAD", ReturnDirection::In, false),
        ],
    );
    assert_eq!(applied, ["T-BARE", "T-NOSYNC", "T-NOTREAD"]);
    for (code, expected) in [
        ("T-PLAIN", 10),
        ("T-RED", 10),
        ("T-OWN", 10),
        ("T-NOSYNC", 11),
        ("T-BARE", 11),
        ("T-NOTREAD", 11),
    ] {
        assert_eq!(stock(&conn, code), expected, "保存の直後 {code}");
    }
    commit_bytes_with_answers(
        &mut conn,
        make_z004_bytes(
            1,
            "2026-03-21",
            &[
                ("4900000000011", "戻り", -1, -100),
                ("4900000000028", "戻り", -1, -100),
                (&own, "戻り", -1, -100),
            ],
        ),
        "close",
        vec![choose(L + 1, "T-RED")],
    )
    .unwrap();
    for (code, expected) in [
        ("T-PLAIN", 11),
        ("T-RED", 11),
        ("T-BLUE", 10),
        ("T-OWN", 11),
        ("T-NOSYNC", 11),
        ("T-BARE", 11),
        ("T-NOTREAD", 11),
    ] {
        assert_eq!(stock(&conn, code), expected, "締めの確定の後 {code}");
    }

    // 締めで「決められない」とした負の行は在庫を戻さない
    read_in(&mut conn, "t-ret-2", "2026-03-22", "T-BLUE");
    commit_bytes_with_answers(
        &mut conn,
        make_z004_bytes(2, "2026-03-22", &[("4900000000028", "戻り", -1, -100)]),
        "close2",
        vec![undecidable(L)],
    )
    .unwrap();
    assert_eq!((stock(&conn, "T-RED"), stock(&conn, "T-BLUE")), (11, 10));
}

// --- csv_unresolved の Rust の組（32 §15.2 の ErrorSummary、55 §55.5。closure r5 の P3-1）---

fn invalid_jan_row(index: usize) -> String {
    format!("\"{index}\",\"00000000000000\",\"\",\"1\",\"100\"")
}

fn row(index: usize, number: &str, qty: i32, amount: i32) -> String {
    format!("\"{index}\",\"{number}\",\"品\",\"{qty}\",\"{amount}\"")
}

/// 既存の種別のエラー 100 件（invalid_jan 50 件と未登録 50 件）の後ろに `tail` の行を置いた preview
fn after_hundred(conn: &DbConnection, tail: &[(&str, i32, i32)]) -> ParseValidateResult {
    let mut rows: Vec<String> = (0..50).map(invalid_jan_row).collect();
    rows.extend((50..100).map(|i| row(i, &format!("49100000{i:05}"), 1, 100)));
    rows.extend(
        tail.iter()
            .enumerate()
            .map(|(i, (number, qty, amount))| row(100 + i, number, *qty, *amount)),
    );
    parse_and_build_cache(
        conn,
        layout_a_bytes("0001", "0001", "2026-03-21", &rows),
        "Z004.CSV",
    )
}

fn unresolved_db() -> (tempfile::TempDir, DbConnection, String, String) {
    let (dir, mut conn) = setup_test_db();
    product(&conn, "U-OFF-A", Some("4900000000059"), 10, true);
    product(&conn, "U-OFF-B", Some("4900000000059"), 10, true);
    product(&conn, "U-OFF-C", Some("4900000000042"), 10, true);
    product(&conn, "U-OFF-D", Some("4900000000042"), 10, true);
    read_in(&mut conn, "u-off", "2026-03-20", "U-OFF-A");
    read_in(&mut conn, "u-off-2", "2026-03-20", "U-OFF-C");
    // 品 A は予約が欠ける（品名がある）、品 B は品が欠ける（商品キーで示す）
    product(&conn, "U-A", None, 10, true);
    let a = reserve_for_test(&conn, "U-A", 1, 1, 1);
    conn.execute(
        "DELETE FROM instore_code_reservations WHERE product_code = 'U-A'",
        [],
    )
    .unwrap();
    let b = reserve_for_test(&conn, "U-B-KEY", 1, 2, 1);
    (dir, conn, a, b)
}

fn first_hundred_kept(pv: &ParseValidateResult) {
    let items = &pv.preview_data.error_summary.items;
    assert_eq!(items.len(), 100);
    assert_eq!(
        items.iter().map(|e| e.line_no).collect::<Vec<_>>(),
        (L..L + 100).collect::<Vec<_>>()
    );
    assert_eq!(
        items
            .iter()
            .filter(|e| e.error_type == CsvImportErrorType::InvalidJan)
            .count(),
        50
    );
}

#[test]
fn test_csv_unresolved_req401_items_cap_keeps_offset_count_and_unlisted_mismatch() {
    // REQ-401 / 32 §15.2・§15.3 手順 5c / 55 §55.5: items は 100 件で invalid_jan を先に選ぶ今の形のまま。
    // (a) 相殺の疑い・品 A の割当の不一致を後ろに置くと、相殺の疑いの件数は 1、A の品名と番号は items の外の行で渡る。
    // (b) 最後の行を品 B に替えると、渡るのは B の商品キーと番号。(c) 相殺の疑い 2 つでは件数が 2 で、割当の行は渡らない
    let (_dir, conn, a, b) = unresolved_db();
    let pv = after_hundred(&conn, &[("4900000000059", 0, 0), (&a, 1, 100)]);
    first_hundred_kept(&pv);
    let summary = &pv.preview_data.error_summary;
    assert_eq!((summary.count, summary.possible_offset_count), (102, 1));
    let [only] = summary.unlisted_assignment_mismatches.as_slice() else {
        panic!("{:?}", summary.unlisted_assignment_mismatches);
    };
    assert_eq!(only.line_no, L + 101);
    assert!(
        only.error_message.contains("テスト商品 U-A") && only.error_message.contains(&a),
        "{}",
        only.error_message
    );

    let pv = after_hundred(&conn, &[("4900000000059", 0, 0), (&b, 1, 100)]);
    first_hundred_kept(&pv);
    let [only] = pv
        .preview_data
        .error_summary
        .unlisted_assignment_mismatches
        .as_slice()
    else {
        panic!();
    };
    assert!(
        only.error_message.contains("U-B-KEY") && only.error_message.contains(&b),
        "{}",
        only.error_message
    );

    let pv = after_hundred(&conn, &[("4900000000059", 0, 0), ("4900000000042", 0, 0)]);
    first_hundred_kept(&pv);
    assert_eq!(pv.preview_data.error_summary.possible_offset_count, 2);
    assert!(pv
        .preview_data
        .error_summary
        .unlisted_assignment_mismatches
        .is_empty());
    assert!(pv.preview_data.unresolved_rows.is_empty());
}

#[test]
fn test_csv_unresolved_req401_unlisted_mismatches_are_not_capped() {
    // REQ-401 / 32 §15.2 / closure r5 P3-1: 別々の店内コードの割当の不一致 102 件の後ろに invalid_jan 99 件を置くと、
    // items は invalid_jan 99 件と先頭の不一致 1 件。items の外の不一致 101 件は 100 件で切らずに全部渡り、
    // 102 件の番号が重複も欠けもなくそろう
    let (_dir, conn) = setup_test_db();
    let numbers: Vec<String> = (0..102)
        .map(|i| reserve_for_test(&conn, &format!("P-GONE-{i:03}"), 1, 100 + i, 1))
        .collect();
    let mut rows: Vec<String> = numbers
        .iter()
        .enumerate()
        .map(|(i, number)| row(i, number, 1, 100))
        .collect();
    rows.extend((102..201).map(invalid_jan_row));
    let pv = parse_and_build_cache(
        &conn,
        layout_a_bytes("0001", "0001", "2026-03-21", &rows),
        "Z004.CSV",
    );
    let summary = &pv.preview_data.error_summary;
    assert_eq!(summary.count, 201);
    assert_eq!(summary.items.len(), 100);
    let listed: Vec<&ErrorRow> = summary
        .items
        .iter()
        .filter(|e| e.error_type == CsvImportErrorType::AssignmentMismatch)
        .collect();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].line_no, L);
    assert_eq!(
        summary
            .unlisted_assignment_mismatches
            .iter()
            .map(|e| e.line_no)
            .collect::<Vec<_>>(),
        (L + 1..L + 102).collect::<Vec<_>>()
    );
    let mut seen: Vec<&str> = listed
        .iter()
        .chain(
            summary
                .unlisted_assignment_mismatches
                .iter()
                .collect::<Vec<_>>()
                .iter(),
        )
        .map(|e| e.normalized_jan.as_deref().unwrap())
        .collect();
    seen.sort_unstable();
    let mut expected: Vec<&str> = numbers.iter().map(String::as_str).collect();
    expected.sort_unstable();
    assert_eq!(seen, expected);
    // 102 行のどれも、その行の品の商品キー（品が欠けたので品名の代わり）・番号・原因を持つ
    for row in listed
        .iter()
        .copied()
        .chain(summary.unlisted_assignment_mismatches.iter())
    {
        let i = row.line_no - L;
        assert!(
            row.error_message.contains(&format!("P-GONE-{i:03}"))
                && row.error_message.contains(numbers[i].as_str())
                && row.error_message.contains("発行先の商品がありません"),
            "{}",
            row.error_message
        );
    }
}

// --- wire_roundtrip（41 §17.5・45 §45.6a・§45.6c・42 CMD-10 の wire。生成の型は bindings.ts）---

#[test]
fn test_wire_roundtrip_req401_answers_lookup_and_retry_shapes() {
    // REQ-401 / 41 §17.5 / 45 §45.6c / 42 CMD-10: 回答は `{line_no, product_code}` と `{line_no, undecidable}` の
    // どちらか一方だけを受ける（両方・どちらも無い・知らない欄は拒む）。番号の先頭の 0 と null は往復で保つ。
    // やり直し方と棚卸しの読取りの形は決めた値だけ
    use crate::biz::daily_report_import_service::{FileAnswers, RetryKind};
    use crate::biz::stocktake_service::StocktakeItemQuery;
    let answer = |json: &str| serde_json::from_str::<RowAnswer>(json);
    assert_eq!(
        answer(r#"{"line_no":8,"product_code":"0012"}"#).unwrap(),
        choose(8, "0012")
    );
    assert_eq!(
        answer(r#"{"line_no":9,"undecidable":true}"#).unwrap(),
        undecidable(9)
    );
    for rejected in [
        r#"{"line_no":8,"product_code":"A","undecidable":true}"#,
        r#"{"line_no":8}"#,
        r#"{"line_no":8,"product_code":"A","quantity":3}"#,
        r#"{"product_code":"A"}"#,
    ] {
        assert!(answer(rejected).is_err(), "{rejected}");
    }
    assert!(
        serde_json::from_str::<FileAnswers>(r#"{"file_hash":"h","answers":[],"x":1}"#).is_err()
    );
    let candidate = NumberCandidate {
        product_code: "0001".into(),
        name: "品".into(),
        instore_code: None,
    };
    assert_eq!(
        serde_json::to_value(&candidate).unwrap(),
        serde_json::json!({"product_code": "0001", "name": "品", "instore_code": null})
    );
    assert_eq!(serde_json::to_value(RetryKind::Reread).unwrap(), "reread");
    assert_eq!(
        serde_json::to_value(RetryKind::PressAgain).unwrap(),
        "press_again"
    );
    assert_eq!(
        serde_json::from_str::<StocktakeItemQuery>(r#"{"kind":"number","number":"0049"}"#).unwrap(),
        StocktakeItemQuery::Number {
            number: "0049".into()
        }
    );
    assert!(serde_json::from_str::<StocktakeItemQuery>(r#"{"kind":"jan","number":"1"}"#).is_err());
}
