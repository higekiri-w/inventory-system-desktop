use super::*;
use crate::biz::BizError;
use crate::constants;
use crate::db::product_repo::{self, NewProduct};
use crate::db::sales_repo;
use crate::db::test_support::setup_test_db;
use std::time::{Duration, Instant};

fn encode_cp932(text: &str) -> Vec<u8> {
    let (encoded, _, _) = encoding_rs::SHIFT_JIS.encode(text);
    encoded.to_vec()
}

fn source_file(filename: &str, text: &str) -> DailyReportInputFile {
    DailyReportInputFile {
        filename: filename.to_string(),
        bytes: encode_cp932(text),
        sd_relative_path: None,
        source_path: None,
    }
}

fn daily_report_preamble(date: &str) -> String {
    format!(
        "\"マシンNo.   \",\"01\",\"\",\"\"\r\n\"ファイル    \",\"synthetic\",\"\",\"\"\r\n\"モード      \",\"精算\",\"\",\"\"\r\n\"精算回数    \",\"0001\",\"\",\"\"\r\n\"日付        \",\"{date}\",\"\",\"\"\r\n\"時刻        \",\"12:34\",\"\",\"\"\r\n\r\n\"レコード    \",\"キャラクター\",\"個数/件数   \",\"金額        \"\r\n"
    )
}

fn z001_with_lines(date: &str, lines: &[(&str, &str, &str, &str)]) -> DailyReportInputFile {
    let mut text = daily_report_preamble(date);
    for (code, label, quantity_or_count, amount) in lines {
        text.push_str(&format!(
            "\"{}\",\"{}\",\"{}\",\"{}\"\r\n",
            code, label, quantity_or_count, amount
        ));
    }
    source_file("Z001_260321.CSV", &text)
}

/// 9 行目（データの 1 行目）が 3 列の Z001。数でない parse の誤り（invalid_format）になる
fn z001_with_three_column_row(date: &str) -> DailyReportInputFile {
    source_file(
        "Z001_260321.CSV",
        &format!(
            "{}\"101\",\"総売\",\"8\"\r\n\"201\",\"純売\",\"7\",\"11000\"\r\n",
            daily_report_preamble(date)
        ),
    )
}

/// 現金の行の金額を替えた Z002
fn z002_with_cash_amount(date: &str, amount: &str) -> DailyReportInputFile {
    source_file(
        "Z002_260321.CSV",
        &format!(
            "{}\"01\",\"現金\",\"7\",\"{amount}\"\r\n\"03\",\"クレジット\",\"1\",\"1000\"\r\n",
            daily_report_preamble(date)
        ),
    )
}

fn z001(date: &str) -> DailyReportInputFile {
    z001_with_lines(
        date,
        &[("101", "総売", "8", "12000"), ("201", "純売", "7", "11000")],
    )
}

fn z002(date: &str) -> DailyReportInputFile {
    source_file(
        "Z002_260321.CSV",
        &format!(
            "{}\"01\",\"現金\",\"7\",\"11000\"\r\n\"03\",\"クレジット\",\"1\",\"1000\"\r\n",
            daily_report_preamble(date)
        ),
    )
}

fn z005_with_department(date: &str, department: &str) -> DailyReportInputFile {
    source_file(
        "Z005_260321.CSV",
        &format!(
            "\"マシンNo.   \",\"01\"\r\n\"ファイル    \",\"synthetic\"\r\n\"モード      \",\"精算\"\r\n\"精算回数    \",\"0001\"\r\n\"日付        \",\"{date}\"\r\n\"時刻        \",\"12:34\"\r\n\r\n\"レコード    \",\"キャラクター\",\"個数        \",\"金額        \"\r\n\"01\",\"{}\",\"4\",\"3000\"\r\n\"02\",\"毛糸\",\"5\",\"8000\"\r\n",
            department
        ),
    )
}

fn z005(date: &str) -> DailyReportInputFile {
    z005_with_department(date, "その他小物")
}

fn valid_files() -> Vec<DailyReportInputFile> {
    vec![z001("2026-03-21"), z002("2026-03-21"), z005("2026-03-21")]
}

fn count_rows(conn: &crate::db::DbConnection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {}", table), [], |row| {
        row.get(0)
    })
    .unwrap()
}

fn write_surface(conn: &crate::db::DbConnection) -> [i64; 7] {
    [
        count_rows(conn, "daily_report_imports"),
        count_rows(conn, "daily_report_summary_lines"),
        count_rows(conn, "daily_report_payment_lines"),
        count_rows(conn, "daily_report_department_lines"),
        count_rows(conn, "sale_records"),
        count_rows(conn, "inventory_movements"),
        conn.query_row(
            "SELECT COALESCE(SUM(stock_quantity), 0) FROM products",
            [],
            |row| row.get(0),
        )
        .unwrap(),
    ]
}

fn seed_product_with_stock(conn: &crate::db::DbConnection, product_code: &str, stock: i64) {
    product_repo::insert_product(
        conn,
        &NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: Some(format!(
                "4900000000{}",
                &product_code[product_code.len() - 3..]
            )),
            name: format!("合成商品 {}", product_code),
            department_id: 1,
            supplier_id: None,
            selling_price: 500,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity: stock,
            stock_unit: "pcs".to_string(),
            is_discontinued: false,
            plu_dirty: true,
            plu_exported_at: None,
            plu_target: true,
            pos_stock_sync: true,
        },
    )
    .unwrap();
}

#[test]
fn test_daily_report_req401_parse_preview_happy_path() {
    // REQ-401 / BIZ-08: previewに対象日、bundle_hash、支払/部門、warningを返す
    let (_dir, conn) = setup_test_db();
    let result = parse_and_validate_daily_report(&conn, valid_files()).unwrap();

    assert_eq!(result.preview_data.file_info.report_date, "2026-03-21");
    assert_eq!(result.preview_data.file_info.bundle_hash.len(), 64);
    assert_eq!(result.preview_data.totals.gross_amount, Some(12000));
    assert_eq!(result.preview_data.totals.net_amount, Some(11000));
    assert_eq!(result.preview_data.payment_summary.len(), 2);
    assert_eq!(result.preview_data.department_summary.len(), 2);
    assert!(result.preview_data.warnings.is_empty());
    assert_eq!(
        result.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
}

#[test]
fn test_daily_report_req401_parse_error_logs_parse_failed() {
    // REQ-401 / BIZ-08-D1: IO parse detailはdiagnostic専用、operator境界は汎用に保つ
    let (_dir, conn) = setup_test_db();
    let malformed_z001 = z001_with_three_column_row("2026-03-21");
    let (result, diagnostic) = crate::test_tracing::capture(|| {
        parse_and_validate_daily_report(
            &conn,
            vec![malformed_z001, z002("2026-03-21"), z005("2026-03-21")],
        )
    });

    match result {
        Err(BizError::ImportError(message)) => {
            assert_eq!(message, "日報ファイルの解析に失敗しました");
        }
        other => panic!("expected generic import error, got {other:?}"),
    }
    assert!(
        diagnostic.contains("source_file=Some(Z001)"),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("filename=None"), "{diagnostic}");
    assert!(diagnostic.contains("line_no=Some(9)"), "{diagnostic}");
    assert!(
        diagnostic.contains("error_type=invalid_format"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("error_message=日報CSVのデータ行が4列ではありません"),
        "{diagnostic}"
    );
    assert_eq!(count_rows(&conn, "daily_report_imports"), 0);
    let (operation_type, summary, detail_json): (String, String, Option<String>) = conn
        .query_row(
            "SELECT operation_type, summary, detail_json
             FROM operation_logs
             WHERE operation_type = 'daily_report_parse_failed'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(operation_type, "daily_report_parse_failed");
    assert_eq!(summary, "日報ファイルの解析に失敗しました");
    assert_eq!(detail_json, None);
}

#[test]
fn test_daily_report_req401_future_date_rejected() {
    // REQ-401 / BIZ-08: 未来日の日報はcommit不可
    let (_dir, conn) = setup_test_db();
    let result = parse_and_validate_daily_report(
        &conn,
        vec![z001("2099-01-01"), z002("2099-01-01"), z005("2099-01-01")],
    );

    assert!(matches!(result, Err(BizError::ImportError(_))));
}

#[test]
fn test_daily_report_req401_bundle_hash_stable_by_source_order() {
    // REQ-401 / BIZ-08: bundle_hashは入力順ではなくZ001→Z002→Z005順で安定する
    let (_dir, conn) = setup_test_db();
    let normal = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let reversed = parse_and_validate_daily_report(
        &conn,
        vec![z005("2026-03-21"), z002("2026-03-21"), z001("2026-03-21")],
    )
    .unwrap();

    assert_eq!(
        normal.preview_data.file_info.bundle_hash,
        reversed.preview_data.file_info.bundle_hash
    );
}

#[test]
fn test_daily_report_req401_duplicate_already_imported() {
    // REQ-401 / I-B1 / SPEC-SDI-D1: active同一bundleはAlreadyImported、rollback後は再preview可能。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();

    let second = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    assert_eq!(
        second.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::AlreadyImported
    );

    rollback_daily_report_import(&mut conn, first.daily_report_import_id).unwrap();
    let retry = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    assert_eq!(
        retry.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
}

#[test]
fn test_daily_report_req401_same_date_different_bundle_without_confirmation() {
    // REQ-401 / I-W3 / SPEC-SDI-D3 / BIZ-08-D8: 同日別bundleは全件・全files/totalsのordered snapshotを持ち、
    // 精算回数のそろう束どうしは追加確認なし（NoDuplicate）。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();

    let second_files = with_settlements(
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
        "0002",
    );
    let second = parse_and_validate_daily_report(&conn, second_files).unwrap();
    let second =
        commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path()).unwrap();
    let third = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[
                        ("101", "総売", "10", "14000"),
                        ("201", "純売", "9", "12500"),
                    ],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0003",
        ),
    )
    .unwrap();
    assert_eq!(
        third.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
    let summaries = &third.preview_data.duplicate_check.same_date_imports;
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].id, second.daily_report_import_id);
    assert_eq!(summaries[1].id, first.daily_report_import_id);
    assert_eq!(summaries[0].source_filenames.len(), 3);
    assert_eq!(summaries[0].gross_amount, Some(13000));
    assert_eq!(summaries[0].net_amount, Some(12000));
    assert!(!summaries[0].imported_at.is_empty());
}

#[test]
fn test_daily_report_req401_corrupt_same_date_source_files_metadata_fails_safe() {
    // REQ-401 / I-W3 / SPEC-SDI-D3: 既存metadata破損時はfilenameを捏造せずpreviewを安全側errorにする。
    let (_dir, conn) = setup_test_db();
    sales_repo::insert_daily_report_import(
        &conn,
        &sales_repo::NewDailyReportImport {
            report_date: "2026-03-21".to_string(),
            source_adapter: "casio_sr_s4000".to_string(),
            bundle_hash: "corrupt-existing-bundle".to_string(),
            source_files_json: "{not-json".to_string(),
            gross_amount: Some(1),
            net_amount: Some(1),
            status: "completed".to_string(),
            note: None,
            settlement_no: None,
        },
    )
    .unwrap();

    let error = parse_and_validate_daily_report(
        &conn,
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(error, BizError::ImportError(ref message) if message == "既存日報のファイル情報を読み取れません")
    );
}

#[test]
fn test_daily_report_req401_unmatched_department_warns_but_previews() {
    // REQ-401 / BIZ-08: 部門名未対応はwarningで、department_id=Noneのままpreview可能
    let (_dir, conn) = setup_test_db();
    let result = parse_and_validate_daily_report(
        &conn,
        vec![
            z001("2026-03-21"),
            z002("2026-03-21"),
            z005_with_department("2026-03-21", "未対応部門"),
        ],
    )
    .unwrap();

    assert!(result
        .preview_data
        .warnings
        .iter()
        .any(|w| w.code == "unmatched_department"
            && w.source_file == Some(DailyReportSourceKind::Z005)));
    assert!(result
        .preview_data
        .department_summary
        .iter()
        .any(|line| line.raw_department_name == "未対応部門" && line.department_id.is_none()));
}

#[test]
fn test_daily_report_req401_commit_inserts_parent_lines_and_log() {
    // REQ-401 / BIZ-08: commitは親/3系統明細/operation_logを作る
    let (_dir, mut conn) = setup_test_db();
    let parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let result =
        commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path()).unwrap();

    assert_eq!(result.status, "completed");
    assert!(result.daily_report_import_id > 0);
    for table in [
        "daily_report_imports",
        "daily_report_summary_lines",
        "daily_report_payment_lines",
        "daily_report_department_lines",
    ] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {}", table), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(count > 0, "{} should have rows", table);
    }
    let log_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'daily_report_import'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(log_count, 1);
}

#[test]
fn test_daily_report_req401_commit_same_date_is_insert_only() {
    // REQ-401 / I-B4 / SPEC-SDI-D1: 追加確定でも既存completedと全childを保持する。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first_result =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();

    let second_files = with_settlements(
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
        "0002",
    );
    let second = parse_and_validate_daily_report(&conn, second_files).unwrap();
    let second_result =
        commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path()).unwrap();

    assert_ne!(
        first_result.daily_report_import_id,
        second_result.daily_report_import_id
    );
    let old_status: String = conn
        .query_row(
            "SELECT status FROM daily_report_imports WHERE id = ?1",
            [first_result.daily_report_import_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(old_status, "completed");
    assert_eq!(first_result.gross_amount, Some(12000));
    assert_eq!(second_result.gross_amount, Some(13000));
    for (import_id, expected_max_summary) in [
        (first_result.daily_report_import_id, 12000_i64),
        (second_result.daily_report_import_id, 13000_i64),
    ] {
        let max_summary: i64 = conn
            .query_row(
                "SELECT MAX(amount) FROM daily_report_summary_lines WHERE daily_report_import_id = ?1",
                [import_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(max_summary, expected_max_summary);
        for table in [
            "daily_report_payment_lines",
            "daily_report_department_lines",
        ] {
            let child_count: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE daily_report_import_id = ?1"),
                    [import_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(child_count > 0, "{table} child rows must remain");
        }
    }
}

#[test]
fn test_daily_report_req401_commit_does_not_write_sale_records_or_stock() {
    // REQ-401 / BIZ-08 / D-025: 日報commit単体はsale_records/movements/products.stock_quantityを汚染しない
    let (_dir, mut conn) = setup_test_db();
    seed_product_with_stock(&conn, "DR-001", 17);
    let parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();

    commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path()).unwrap();

    let stock: i64 = conn
        .query_row(
            "SELECT stock_quantity FROM products WHERE product_code = 'DR-001'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stock, 17);
    assert_eq!(count_rows(&conn, "sale_records"), 0);
    assert_eq!(count_rows(&conn, "inventory_movements"), 0);
}

#[test]
fn test_daily_report_req401_commit_additional_unconfirmed_validation_failed() {
    // REQ-401 / I-B5 / SPEC-SDI-D3 / BIZ-08-D8: 精算回数の無い取込みのある日は追加確認が残り、required + false はValidationFailed。
    let (_dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        _dir.path(),
        bundle_without_settlement("2026-03-21"),
        false,
    );

    let second_files = with_settlements(
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
        "0002",
    );
    let second = parse_and_validate_daily_report(&conn, second_files).unwrap();
    assert_eq!(
        second.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired
    );

    let before = write_surface(&conn);
    let result = commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path());
    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_daily_report_req401_commit_no_duplicate_confirmed_validation_failed() {
    // REQ-401 / I-B5 / SPEC-SDI-D3: NoDuplicate + true は副作用なしValidationFailed。
    let (_dir, mut conn) = setup_test_db();
    let parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();

    let before = write_surface(&conn);
    let result = commit_daily_report_import(&mut conn, parsed.cached_preview, true, _dir.path());

    assert!(matches!(result, Err(BizError::ValidationFailed(_))));
    assert_eq!(count_rows(&conn, "daily_report_imports"), 0);
    assert_eq!(count_rows(&conn, "daily_report_payment_lines"), 0);
    assert_eq!(count_rows(&conn, "daily_report_department_lines"), 0);
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_daily_report_req401_commit_expired_preview_import_error() {
    // REQ-401 / BIZ-08: TTLを過ぎたpreviewはcommit不可
    let (_dir, mut conn) = setup_test_db();
    let mut parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    parsed.cached_preview.created_at =
        Instant::now() - Duration::from_secs(constants::PREVIEW_CACHE_TTL_SECS + 1);

    let result = commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path());
    assert!(matches!(result, Err(BizError::ImportError(_))));
}

#[test]
fn test_daily_report_req401_stale_additional_preview_same_bundle_conflicts() {
    // REQ-401 / I-B2 / SPEC-SDI-D4 / BIZ-08-D8: hash-first recheckでstale previewの同一bundle二重取込みを防ぐ。
    // 前の取込みは精算回数の無い束（追加確認の経路を保つ）
    let (_dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        _dir.path(),
        bundle_without_settlement("2026-03-21"),
        false,
    );

    let second_files = with_settlements(
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
        "0002",
    );
    let stale_second = parse_and_validate_daily_report(&conn, second_files.clone()).unwrap();
    assert_eq!(
        stale_second.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired
    );

    let current_second = parse_and_validate_daily_report(&conn, second_files).unwrap();
    commit_daily_report_import(&mut conn, current_second.cached_preview, true, _dir.path())
        .unwrap();

    let before = write_surface(&conn);
    let result =
        commit_daily_report_import(&mut conn, stale_second.cached_preview, true, _dir.path());
    assert!(matches!(result, Err(BizError::IdempotencyConflict(_))));

    let completed_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM daily_report_imports WHERE report_date = '2026-03-21' AND status = 'completed'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(completed_count, 2);
    let total_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM daily_report_imports WHERE report_date = '2026-03-21'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(total_count, 2);
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_daily_report_req401_snapshot_change_requires_repreview_without_side_effects() {
    // REQ-401 / I-W5 / SPEC-SDI-D4 / BIZ-08-D8: 確認なし（NoDuplicate）の preview でも、active ID snapshot差分は副作用なしで拒否する。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();

    let stale = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0002",
        ),
    )
    .unwrap();
    assert_eq!(
        stale.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
    let concurrent = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[
                        ("101", "総売", "10", "14000"),
                        ("201", "純売", "9", "12500"),
                    ],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0003",
        ),
    )
    .unwrap();
    commit_daily_report_import(&mut conn, concurrent.cached_preview, false, _dir.path()).unwrap();
    let before: i64 = conn
        .query_row("SELECT COUNT(*) FROM daily_report_imports", [], |row| {
            row.get(0)
        })
        .unwrap();
    let before_surface = write_surface(&conn);

    let error = commit_daily_report_import(&mut conn, stale.cached_preview, false, _dir.path())
        .unwrap_err();
    assert!(
        matches!(error, BizError::PreviewChanged { cause, fix } if format!("{cause}{fix}") == "同日の取込み状況が変わりました。再度プレビューしてください")
    );
    let after: i64 = conn
        .query_row("SELECT COUNT(*) FROM daily_report_imports", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(after, before);
    assert_eq!(write_surface(&conn), before_surface);
}

#[test]
fn test_daily_report_req401_snapshot_replace_requires_repreview_without_side_effects() {
    // REQ-401 / I-W5 / SPEC-SDI-D4 / BIZ-08-D8: 確認なし（NoDuplicate）の preview でも、同件数のactive parent ID置換をexact snapshotで検出する。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();
    let stale = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0002",
        ),
    )
    .unwrap();
    assert_eq!(
        stale.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
    rollback_daily_report_import(&mut conn, first.daily_report_import_id).unwrap();
    let replacement = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[
                        ("101", "総売", "10", "14000"),
                        ("201", "純売", "9", "12500"),
                    ],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0003",
        ),
    )
    .unwrap();
    commit_daily_report_import(&mut conn, replacement.cached_preview, false, _dir.path()).unwrap();
    let before = write_surface(&conn);

    let error = commit_daily_report_import(&mut conn, stale.cached_preview, false, _dir.path())
        .unwrap_err();

    assert!(
        matches!(error, BizError::PreviewChanged { cause, fix } if format!("{cause}{fix}") == "同日の取込み状況が変わりました。再度プレビューしてください")
    );
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_daily_report_req401_commit_already_imported_conflict() {
    // REQ-401 / I-B5 / SPEC-SDI-D3: AlreadyImported previewは副作用なしIdempotencyConflict。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();
    let second = parse_and_validate_daily_report(&conn, valid_files()).unwrap();

    let before = write_surface(&conn);
    let result = commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path());
    assert!(matches!(result, Err(BizError::IdempotencyConflict(_))));
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_daily_report_req401_rollback_idempotent_and_no_stock_change() {
    // REQ-401 / I-B8 / SPEC-SDI-D2: rollback冪等再実行は親statusのみで在庫系列を変えない。
    let (_dir, mut conn) = setup_test_db();
    let parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let committed =
        commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path()).unwrap();

    let first = rollback_daily_report_import(&mut conn, committed.daily_report_import_id).unwrap();
    let second = rollback_daily_report_import(&mut conn, committed.daily_report_import_id).unwrap();
    assert_eq!(first.status, "rolled_back");
    assert_eq!(second.status, "rolled_back");
    let rollback_log_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'daily_report_rollback'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rollback_log_count, 1);

    for table in ["sale_records", "inventory_movements"] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {}", table), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0, "{} must stay empty", table);
    }
}

#[test]
fn test_daily_report_req401_rollback_keeps_same_date_sibling() {
    // REQ-401 / I-B8 / SPEC-SDI-D2,D7: 日報rollbackはper-importで同日siblingを保持する。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();
    let second_files = with_settlements(
        vec![
            z001_with_lines(
                "2026-03-21",
                &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
        "0002",
    );
    let second = parse_and_validate_daily_report(&conn, second_files).unwrap();
    let second =
        commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path()).unwrap();

    rollback_daily_report_import(&mut conn, first.daily_report_import_id).unwrap();

    let active = sales_repo::find_daily_report_imports_by_report_date(&conn, "2026-03-21").unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].id, second.daily_report_import_id);
    let aggregate = sales_repo::get_completed_daily_report_aggregate(&conn, "2026-03-21")
        .unwrap()
        .unwrap();
    assert_eq!(aggregate.source_import_count, 1);
    assert_eq!(aggregate.gross_amount, Some(13000));
    assert_eq!(aggregate.net_amount, Some(12000));
    assert!(aggregate
        .payment_lines
        .iter()
        .any(|line| line.payment_key == "cash" && line.amount == Some(11000)));

    rollback_daily_report_import(&mut conn, first.daily_report_import_id).unwrap();
    let repeated = sales_repo::get_completed_daily_report_aggregate(&conn, "2026-03-21")
        .unwrap()
        .unwrap();
    assert_eq!(repeated.gross_amount, Some(13000));
}

#[test]
fn test_daily_report_rollback_req401_logs_exact_selected_id_and_survives_log_failure() {
    // REQ-401 / I-B9 / SPEC-SDI-D2: daily log失敗もbusiness rollbackを戻さず、成功logは選択IDを記録する。
    let (_dir, mut conn) = setup_test_db();
    let first = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    let first =
        commit_daily_report_import(&mut conn, first.cached_preview, false, _dir.path()).unwrap();
    let second = parse_and_validate_daily_report(
        &conn,
        with_settlements(
            vec![
                z001_with_lines(
                    "2026-03-21",
                    &[("101", "総売", "9", "13000"), ("201", "純売", "8", "12000")],
                ),
                z002("2026-03-21"),
                z005("2026-03-21"),
            ],
            "0002",
        ),
    )
    .unwrap();
    let second =
        commit_daily_report_import(&mut conn, second.cached_preview, false, _dir.path()).unwrap();

    conn.execute_batch(
        "CREATE TRIGGER fail_daily_rollback_log
         BEFORE INSERT ON operation_logs
         WHEN NEW.operation_type = 'daily_report_rollback'
         BEGIN SELECT RAISE(FAIL, 'synthetic log failure'); END;",
    )
    .unwrap();
    let result = rollback_daily_report_import(&mut conn, first.daily_report_import_id).unwrap();
    assert_eq!(result.status, "rolled_back");
    let sibling = sales_repo::find_daily_report_import_by_id(&conn, second.daily_report_import_id)
        .unwrap()
        .unwrap();
    assert_eq!(sibling.status, "completed");

    conn.execute_batch("DROP TRIGGER fail_daily_rollback_log;")
        .unwrap();
    rollback_daily_report_import(&mut conn, second.daily_report_import_id).unwrap();
    let (summary, detail): (String, String) = conn
        .query_row(
            "SELECT summary, detail_json FROM operation_logs
             WHERE operation_type = 'daily_report_rollback' ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(summary.contains(&format!("ID {}", second.daily_report_import_id)));
    assert!(detail.contains(&format!(
        r#""daily_report_import_id":{}"#,
        second.daily_report_import_id
    )));
}

#[test]
fn test_daily_report_req401_missing_required_summary() {
    // REQ-401 / BIZ-08: gross_sales/net_salesがともに導出不可ならcommit不可
    let (_dir, conn) = setup_test_db();
    let files = vec![
        z001_with_lines("2026-03-21", &[("999", "客数", "8", "")]),
        z002("2026-03-21"),
        z005("2026-03-21"),
    ];
    let result = parse_and_validate_daily_report(&conn, files);
    assert!(matches!(result, Err(BizError::ImportError(_))));
}

#[test]
fn test_daily_report_req401_list_validation_and_result() {
    // REQ-401 / BIZ-08: listはpage/per_page境界を検証し、repo結果を返す
    let (_dir, mut conn) = setup_test_db();
    let parsed = parse_and_validate_daily_report(&conn, valid_files()).unwrap();
    commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path()).unwrap();

    let page = list_daily_report_imports(
        &conn,
        ListDailyReportImportsQuery {
            page: 1,
            per_page: 10,
            date_from: Some("2026-03-01".to_string()),
            date_to: Some("2026-03-31".to_string()),
            status: None,
        },
    )
    .unwrap();
    assert_eq!(page.total_count, 1);
    assert_eq!(page.items.len(), 1);
    assert_eq!(
        page.items[0].source_filenames,
        ["Z001_260321.CSV", "Z002_260321.CSV", "Z005_260321.CSV"]
    );
    assert_eq!(page.items[0].status, "completed");

    let invalid = list_daily_report_imports(
        &conn,
        ListDailyReportImportsQuery {
            page: 0,
            per_page: 10,
            date_from: None,
            date_to: None,
            status: None,
        },
    );
    assert!(matches!(invalid, Err(BizError::ValidationFailed(_))));
}

const SETTLEMENT_MISMATCH_MESSAGE: &str = "別の精算の日報ファイルが混ざっています。ファイル名の「Z001」「Z002」「Z005」より後ろが同じ 3 つを選び直してください。";

/// 合成ファイルの精算回数（`0001`）を別の値に置き換える
fn with_settlement(file: DailyReportInputFile, number: &str) -> DailyReportInputFile {
    let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&file.bytes);
    let replaced = text.replace(
        "\"精算回数    \",\"0001\"",
        &format!("\"精算回数    \",\"{number}\""),
    );
    assert_ne!(replaced, text, "精算回数の行があること");
    source_file(&file.filename, &replaced)
}

/// 束の 3 本とも精算回数を替える（bytes の違う束ごとに別の精算にする。BIZ-08-D4 に当てない）
fn with_settlements(files: Vec<DailyReportInputFile>, number: &str) -> Vec<DailyReportInputFile> {
    files
        .into_iter()
        .map(|file| with_settlement(file, number))
        .collect()
}

fn assert_settlement_mismatch_rejected(files: Vec<DailyReportInputFile>) {
    let (_dir, conn) = setup_test_db();
    let (result, diagnostic) =
        crate::test_tracing::capture(|| parse_and_validate_daily_report(&conn, files));

    match result {
        Err(BizError::ImportError(message)) => assert_eq!(message, SETTLEMENT_MISMATCH_MESSAGE),
        other => panic!("expected settlement mismatch import error, got {other:?}"),
    }
    assert!(
        diagnostic.contains("error_type=settlement_mismatch"),
        "{diagnostic}"
    );
    let (summary, detail_json): (String, Option<String>) = conn
        .query_row(
            "SELECT summary, detail_json FROM operation_logs
             WHERE operation_type = 'daily_report_parse_failed'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(summary, SETTLEMENT_MISMATCH_MESSAGE);
    assert_eq!(detail_json, None);
    assert_eq!(count_rows(&conn, "daily_report_imports"), 0);
}

#[test]
fn test_daily_report_req401_settlement_mismatch_guides_reselection() {
    // REQ-401 / BIZ-08-D2: 精算回数の違う束は選び直しを案内する固定の文。raw detail は出さない
    assert_settlement_mismatch_rejected(vec![
        z001("2026-03-21"),
        with_settlement(z002("2026-03-21"), "0002"),
        with_settlement(z005("2026-03-21"), "0002"),
    ]);

    // 他の parse error と同時でも BIZ-08-D2 の文を優先する
    assert_settlement_mismatch_rejected(vec![
        z001_with_lines("2026-03-21", &[("101", "総売", "not-a-number", "12000")]),
        with_settlement(z002("2026-03-21"), "0002"),
        with_settlement(z005("2026-03-21"), "0002"),
    ]);
}

#[test]
fn test_daily_report_req401_decimal_quantity_preview_and_commit() {
    // REQ-401 / §37.2: preview は単位の数、cache と commit は 100 倍の整数（wire の f64 から戻さない）
    let (_dir, mut conn) = setup_test_db();
    let z005_decimal = source_file(
        "Z005_260321.CSV",
        &format!(
            "{}\"0001\",\"その他小物\",\"1.3\",\"3000\"\r\n",
            daily_report_preamble("2026-03-21")
        ),
    );
    let files = vec![
        z001_with_lines(
            "2026-03-21",
            &[
                ("0001", "総売", "1.3", "12000"),
                ("0002", "純売", "7", "11000"),
            ],
        ),
        z002("2026-03-21"),
        z005_decimal,
    ];
    let mut parsed = parse_and_validate_daily_report(&conn, files).unwrap();

    assert_eq!(
        parsed.preview_data.department_summary[0].quantity,
        Some(1.3)
    );
    assert_eq!(
        parsed.cached_preview.department_lines[0].quantity_hundredths,
        Some(130)
    );
    assert_eq!(
        parsed.cached_preview.summary_lines[0].quantity_hundredths,
        Some(130)
    );

    parsed.cached_preview.preview_data.department_summary[0].quantity = Some(9.99);
    commit_daily_report_import(&mut conn, parsed.cached_preview, false, _dir.path()).unwrap();

    let department: Option<i64> = conn
        .query_row(
            "SELECT quantity_hundredths FROM daily_report_department_lines
             WHERE raw_department_name = 'その他小物'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(department, Some(130));
    let gross: Option<i64> = conn
        .query_row(
            "SELECT quantity_hundredths FROM daily_report_summary_lines
             WHERE line_key = 'gross_sales'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(gross, Some(130));
}

// ---------------------------------------------------------------------------
// D-111: SD 直読み（BIZ-08-D3〜D6、§37.3 手順 1a・9、§37.4 手順 2a・2b・4a・6）
// 固定の文は設計正本（37 §37.3・§37.9、45 §45.7）から写す
// ---------------------------------------------------------------------------

use crate::io::register_sd::{RegisterSdError, RegisterSdRoot};
use crate::io::REGISTER_SD_FOLDER;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const D4_TEXT: &str = "同じ精算の日報が、別のファイルからすでに取り込まれています。二重に数えないため、取り込みません。取り込み直すときは、前の取込みを取り消してから読み直してください。";
const D6_TEXT: &str =
    "この精算の日報は、SD のファイルから精算回数を確かめられないため、SD からは取り込めません。";

/// 3 本とも同じ精算回数の合成の束（総売上で bytes を変える）
fn bundle(date: &str, settlement: &str, gross: &str) -> Vec<DailyReportInputFile> {
    with_settlements(
        vec![
            z001_with_lines(
                date,
                &[("101", "総売", "8", gross), ("201", "純売", "7", "11000")],
            ),
            z002(date),
            z005(date),
        ],
        settlement,
    )
}

/// Z002・Z005 の精算回数の行を外した束（Z001 だけが読める。settlement_no は None）
fn bundle_without_settlement(date: &str) -> Vec<DailyReportInputFile> {
    let mut files = bundle(date, "0005", "12000");
    for file in files.iter_mut().skip(1) {
        let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&file.bytes);
        let replaced = text
            .replace("\"精算回数    \",\"0005\",\"\",\"\"\r\n", "")
            .replace("\"精算回数    \",\"0005\"\r\n", "");
        assert_ne!(replaced, text);
        *file = source_file(&file.filename, &replaced);
    }
    files
}

fn sd_root_at(base: &Path) -> RegisterSdRoot {
    let path = REGISTER_SD_FOLDER
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part));
    std::fs::create_dir_all(path.join("XZ")).unwrap();
    RegisterSdRoot {
        path,
        volume_label: "T:".to_string(),
    }
}

fn sd_path(root: &RegisterSdRoot, relative: &str) -> PathBuf {
    relative
        .split('\\')
        .fold(root.path.clone(), |path, part| path.join(part))
}

fn put_sd(root: &RegisterSdRoot, relative: &str, bytes: &[u8]) {
    let path = sd_path(root, relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// 束の 3 本を `{folder}\Z00k_{name}` に置く
fn put_bundle(root: &RegisterSdRoot, folder: &str, name: &str, files: &[DailyReportInputFile]) {
    for (kind, file) in ["Z001", "Z002", "Z005"].iter().zip(files) {
        put_sd(root, &format!("{folder}\\{kind}_{name}"), &file.bytes);
    }
}

/// SD の候補から作る入力（§45.6b の snapshot と同じ形）
fn as_sd_files(
    files: Vec<DailyReportInputFile>,
    folder: &str,
    name: &str,
) -> Vec<DailyReportInputFile> {
    files
        .into_iter()
        .zip(["Z001", "Z002", "Z005"])
        .map(|(mut file, kind)| {
            file.filename = format!("{kind}_{name}");
            file.sd_relative_path = Some(format!("{folder}\\{kind}_{name}"));
            file
        })
        .collect()
}

fn scan_selected(
    conn: &crate::db::DbConnection,
    root: &RegisterSdRoot,
    today: chrono::NaiveDate,
) -> Result<DailyReportSdScanResult, BizError> {
    scan::scan_with_roots(
        conn,
        DailyReportSdSelection::Selected(root.path.clone()),
        today,
        None,
        || panic!("Selected では自動の探索を呼ばない"),
    )
}

fn day(text: &str) -> chrono::NaiveDate {
    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn status_of(scan: &DailyReportSdScan) -> Vec<(String, DailyReportSdCandidateStatus)> {
    scan.candidates
        .iter()
        .map(|candidate| (candidate.source_filenames[0].clone(), candidate.status))
        .collect()
}

fn import(
    conn: &mut crate::db::DbConnection,
    dir: &Path,
    files: Vec<DailyReportInputFile>,
    confirmed: bool,
) -> i64 {
    let parsed = parse_and_validate_daily_report(conn, files).unwrap();
    commit_daily_report_import(conn, parsed.cached_preview, confirmed, dir)
        .unwrap()
        .daily_report_import_id
}

fn source_files_json(conn: &crate::db::DbConnection, id: i64) -> serde_json::Value {
    let text: String = conn
        .query_row(
            "SELECT source_files_json FROM daily_report_imports WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn copies_under(app_data_dir: &Path) -> Vec<String> {
    let base = app_data_dir.join("pos-sources");
    let mut out = Vec::new();
    let mut stack = vec![base.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(
                    path.strip_prefix(app_data_dir)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    out.sort();
    out
}

#[test]
fn test_req401_scan_window_from_latest_import_or_30_days() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 2: completed の最大の対象日と today − 30 日の早い方
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let today = day("2026-03-30");
    let from = |conn: &crate::db::DbConnection| {
        scan_selected(conn, &root, today).unwrap().scan.scanned_from
    };
    assert_eq!(from(&conn), "2026-02-28", "取込みなし");
    // rolled_back だけの日は数えない
    let rolled = import(
        &mut conn,
        dir.path(),
        bundle("2026-01-20", "0011", "12000"),
        false,
    );
    rollback_daily_report_import(&mut conn, rolled).unwrap();
    assert_eq!(from(&conn), "2026-02-28", "rolled_back だけ");
    import(
        &mut conn,
        dir.path(),
        bundle("2026-01-29", "0002", "12000"),
        false,
    );
    assert_eq!(from(&conn), "2026-01-29", "60 日前の取込み");
    // 最大が昨日なら today − 30 日（窓の始まりは today − 30 日より遅くならない）
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-29", "0003", "12000"),
        false,
    );
    assert_eq!(from(&conn), "2026-02-28", "最大は昨日");
}

#[test]
fn test_req401_scan_same_day_two_settlements_are_two_candidates() {
    // REQ-401 / BIZ-08-D3 / SD-08: 同じ日の 2 回の精算（接尾字が空白と A）は 2 つの候補
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12000"),
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21A.CSV",
        &bundle("2026-03-21", "0006", "13000"),
    );
    let scan = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    assert_eq!(
        status_of(&scan),
        vec![
            (
                "Z001_21A.CSV".to_string(),
                DailyReportSdCandidateStatus::NotImported
            ),
            (
                "Z001_21 .CSV".to_string(),
                DailyReportSdCandidateStatus::NotImported
            ),
        ]
    );
}

#[test]
fn test_req401_scan_same_bytes_in_both_areas_collapse() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 6: 同じ bytes は 1 つにまとめ、XZ の path を残す
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = bundle("2026-03-21", "0005", "12000");
    put_bundle(&root, "XZ\\2026\\03", "21 .CSV", &files);
    put_bundle(&root, "XZ_BKUP\\2026\\03", "21 _0002.CSV", &files);
    put_bundle(&root, "XZ_BKUP\\2026\\03", "21 _0001.CSV", &files);
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(result.scan.candidates.len(), 1);
    let key = &result.scan.candidates[0].candidate_key;
    assert_eq!(
        result.scan.candidates[0].source_filenames[0],
        "Z001_21 .CSV"
    );
    let paths: Vec<_> = result.snapshot.files_by_candidate[key]
        .iter()
        .map(|file| file.sd_relative_path.clone().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "XZ\\2026\\03\\Z001_21 .CSV",
            "XZ\\2026\\03\\Z002_21 .CSV",
            "XZ\\2026\\03\\Z005_21 .CSV"
        ]
    );

    // XZ が無ければ XZ_BKUP の中の Z001 の相対 path の辞書順で最初の組
    let (dir2, conn2) = setup_test_db();
    let root2 = sd_root_at(&dir2.path().join("sd"));
    put_bundle(&root2, "XZ_BKUP\\2026\\03", "21 _0002.CSV", &files);
    put_bundle(&root2, "XZ_BKUP\\2026\\03", "21 _0001.CSV", &files);
    let result2 = scan_selected(&conn2, &root2, day("2026-03-25")).unwrap();
    assert_eq!(
        result2.scan.candidates[0].source_filenames[0],
        "Z001_21 _0001.CSV"
    );
}

#[test]
fn test_req401_scan_imported_by_hash_and_rolled_back_is_not_imported() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 7: 手で選んで取り込んだ同じ bytes は Imported、取消の後は NotImported
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = bundle("2026-03-21", "0005", "12000");
    put_bundle(&root, "XZ_BKUP\\2026\\03", "21 _0001.CSV", &files);
    let id = import(&mut conn, dir.path(), files, false);
    let scan = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        scan.scan.candidates[0].status,
        DailyReportSdCandidateStatus::Imported
    );
    assert!(scan.snapshot.files_by_candidate.is_empty());
    rollback_daily_report_import(&mut conn, id).unwrap();
    let scan = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        scan.scan.candidates[0].status,
        DailyReportSdCandidateStatus::NotImported
    );
}

#[test]
#[cfg(unix)]
fn test_req401_scan_incomplete_group_is_not_read() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 4: Z002 の無い組は Incomplete で、組の file を読まない
    use std::os::unix::fs::PermissionsExt;
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = bundle("2026-03-21", "0005", "12000");
    put_sd(&root, "XZ\\2026\\03\\Z001_21 .CSV", &files[0].bytes);
    put_sd(&root, "XZ\\2026\\03\\Z005_21 .CSV", &files[2].bytes);
    for name in ["Z001_21 .CSV", "Z005_21 .CSV"] {
        let path = sd_path(&root, &format!("XZ\\2026\\03\\{name}"));
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    let candidate = &result.scan.candidates[0];
    assert_eq!(candidate.status, DailyReportSdCandidateStatus::Incomplete);
    assert_eq!(candidate.candidate_key, "sd:XZ\\2026\\03\\Z001_21 .CSV");
    assert_eq!(candidate.source_filenames, ["Z001_21 .CSV", "Z005_21 .CSV"]);
    assert!(result.snapshot.files_by_candidate.is_empty());
}

#[test]
fn test_req401_scan_logs_unknown_relative_paths() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 3（PR #228 の Gated Amendment 1）: 名前の規則に合わず読まなかった file
    // （Unknown）の相対 path を診断ログに 1 行の INFO で残す。絶対の root と file の中身は残さない。
    // Unknown が 0 本なら出さない
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12000"),
    );
    let scan = || scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    let (clean, log) = crate::test_tracing::capture(scan);
    assert_eq!(clean.skipped_unknown_count, 0);
    assert!(!log.contains("skipped_unknown"), "{log}");

    put_sd(&root, "XZ\\2026\\03\\NOTE.DAT", b"secret-content\r\n");
    put_sd(&root, "XZ\\2026\\03\\Z001_22 .CſV", b"secret-content\r\n");
    let (listed, log) = crate::test_tracing::capture(scan);
    assert_eq!(listed.skipped_unknown_count, 2);
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("skipped_unknown"))
        .collect();
    assert_eq!(lines.len(), 1, "{log}");
    assert!(lines[0].contains("INFO"), "{log}");
    assert!(
        lines[0].contains(
            r#"skipped_unknown=["XZ\\2026\\03\\NOTE.DAT", "XZ\\2026\\03\\Z001_22 .CſV"]"#
        ),
        "{log}"
    );
    for absent in [
        root.path.to_str().unwrap(),
        dir.path().to_str().unwrap(),
        "secret-content",
    ] {
        assert!(!log.contains(absent), "{absent}: {log}");
    }
}

#[test]
fn test_req401_scan_shape_violation_is_unreadable() {
    // REQ-401 / BIZ-08-D3 / IO-09-D4: Z005 だけ BOM 付き・孤立 LF の組は Unreadable で snapshot に入らない
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = bundle("2026-03-21", "0005", "12000");
    let mut bom = files.clone();
    bom[2].bytes = [b"\xEF\xBB\xBF".as_slice(), &bom[2].bytes].concat();
    // Z005 だけ改行が LF（孤立 LF）
    let mut lf = bundle("2026-03-22", "0006", "12000");
    let (text, _, _) = encoding_rs::SHIFT_JIS.decode(&lf[2].bytes);
    lf[2] = source_file(&lf[2].filename, &text.replace("\r\n", "\n"));
    put_bundle(&root, "XZ\\2026\\03", "21 .CSV", &bom);
    put_bundle(&root, "XZ\\2026\\03", "22 .CSV", &lf);
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        status_of(&result.scan),
        vec![
            (
                "Z001_22 .CSV".to_string(),
                DailyReportSdCandidateStatus::Unreadable
            ),
            (
                "Z001_21 .CSV".to_string(),
                DailyReportSdCandidateStatus::Unreadable
            ),
        ]
    );
    assert!(result.snapshot.files_by_candidate.is_empty());
}

#[test]
#[cfg(unix)]
fn test_req401_scan_io_failure_returns_error_without_candidates() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 5: 2 組目の読取りの IO error で全体を失敗にし、途中の候補を返さない
    use std::os::unix::fs::PermissionsExt;
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12000"),
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "22 .CSV",
        &bundle("2026-03-22", "0006", "12000"),
    );
    let path = sd_path(&root, "XZ\\2026\\03\\Z002_22 .CSV");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    match scan_selected(&conn, &root, day("2026-03-25")) {
        Err(BizError::ImportError(message)) => assert_eq!(
            message,
            "SD を読めませんでした。SD を差し直して、もう一度読んでください。"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
#[cfg(unix)]
fn test_req401_scan_root_and_read_failures_use_fixed_texts() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 1・3: root と読取りの失敗は固定の文（推測で選ばない）
    use std::os::unix::fs::PermissionsExt;
    let (dir, conn) = setup_test_db();
    let today = day("2026-03-25");
    let text = |result: Result<DailyReportSdScanResult, BizError>| match result {
        Err(BizError::ImportError(message)) => message,
        other => panic!("{other:?}"),
    };
    let one = sd_root_at(&dir.path().join("one"));
    let two = sd_root_at(&dir.path().join("two"));
    let auto = |roots: Vec<RegisterSdRoot>| {
        scan::scan_with_roots(
            &conn,
            DailyReportSdSelection::Auto,
            today,
            None,
            move || Ok(roots),
        )
    };
    assert_eq!(
        text(auto(vec![])),
        "SD が見つかりません。レジの SD をこの PC に差してから、もう一度読んでください。"
    );
    assert_eq!(
        text(auto(vec![one.clone(), two.clone()])),
        "SD が 2 枚以上見つかりました。売上を読む SD だけを差してください。"
    );
    assert!(auto(vec![one.clone()]).is_ok());
    std::fs::create_dir_all(dir.path().join("plain")).unwrap();
    assert_eq!(
        text(scan::scan_with_roots(
            &conn,
            DailyReportSdSelection::Selected(dir.path().join("plain")),
            today,
            None,
            || panic!("呼ばない"),
        )),
        "選んだ場所はレジの SD ではありません。SD の中の CASIO の folder か、SD そのものを選んでください。"
    );
    std::fs::remove_dir(two.path.join("XZ")).unwrap();
    assert_eq!(
        text(scan_selected(&conn, &two, today)),
        "SD に売上の folder（XZ）がありません。レジの SD か確かめてください。"
    );
    put_bundle(
        &one,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12000"),
    );
    let month = sd_path(&one, "XZ\\2026\\03");
    std::fs::set_permissions(&month, std::fs::Permissions::from_mode(0o000)).unwrap();
    let io_text = text(scan_selected(&conn, &one, today));
    std::fs::set_permissions(&month, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        io_text,
        "SD を読めませんでした。SD を差し直して、もう一度読んでください。"
    );

    let linked = sd_root_at(&dir.path().join("linked"));
    let outside = dir.path().join("outside-xz");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::remove_dir(linked.path.join("XZ")).unwrap();
    std::os::unix::fs::symlink(&outside, linked.path.join("XZ")).unwrap();
    assert_eq!(
        text(scan_selected(&conn, &linked, today)),
        "SD の中に、SD の外の場所を指す folder かファイル（リンク）があるため、読みませんでした。レジの SD そのものを差して読むか、リンクの無い SD の写しを選んでください。"
    );
    // 自動の探索の失敗も読めない文
    assert_eq!(
        text(scan::scan_with_roots(
            &conn,
            DailyReportSdSelection::Auto,
            today,
            None,
            || {
                Err(RegisterSdError::Io {
                    relative_path: String::new(),
                    kind: std::io::ErrorKind::Other,
                })
            }
        )),
        "SD を読めませんでした。SD を差し直して、もう一度読んでください。"
    );
}

#[test]
fn test_req401_scan_candidates_sorted_newest_first() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 8: 新しい日付順、同じ日は精算回数の大きい順
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "05 .CSV",
        &bundle("2026-03-05", "0004", "12000"),
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "06 .CSV",
        &bundle("2026-03-06", "0005", "12000"),
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "06A.CSV",
        &bundle("2026-03-06", "0006", "13000"),
    );
    let scan = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    let names: Vec<_> = status_of(&scan).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Z001_06A.CSV", "Z001_06 .CSV", "Z001_05 .CSV"]);
}

#[test]
fn test_req401_scan_same_settlement_other_bytes_is_same_settlement_imported() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 7 / BIZ-08-D4: 同じ日・同じ精算回数の別の bytes は SameSettlementImported
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12001"),
    );
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        result.scan.candidates[0].status,
        DailyReportSdCandidateStatus::SameSettlementImported
    );
    assert!(result.snapshot.files_by_candidate.is_empty());
}

#[test]
fn test_req401_scan_snapshot_holds_only_not_imported() {
    // REQ-401 / BIZ-08-D3 §37.9 手順 9: snapshot は NotImported の束だけ
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let imported = bundle("2026-03-10", "0011", "12000");
    import(&mut conn, dir.path(), imported.clone(), false);
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-11", "0002", "12000"),
        false,
    );
    put_bundle(&root, "XZ\\2026\\03", "10 .CSV", &imported);
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "11 .CSV",
        &bundle("2026-03-11", "0002", "12001"),
    );
    put_sd(&root, "XZ\\2026\\03\\Z001_12 .CSV", &imported[0].bytes);
    let mut unreadable = bundle("2026-03-13", "0003", "12000");
    unreadable[0].bytes.push(b'\n');
    put_bundle(&root, "XZ\\2026\\03", "13 .CSV", &unreadable);
    let fresh = bundle("2026-03-14", "0004", "12000");
    put_bundle(&root, "XZ\\2026\\03", "14 .CSV", &fresh);
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    use DailyReportSdCandidateStatus::*;
    assert_eq!(
        status_of(&result.scan)
            .into_iter()
            .map(|(_, status)| status)
            .collect::<Vec<_>>(),
        [
            NotImported,
            Unreadable,
            Incomplete,
            SameSettlementImported,
            Imported
        ]
    );
    let keys: Vec<_> = result.snapshot.files_by_candidate.keys().cloned().collect();
    assert_eq!(keys, [result.scan.candidates[0].candidate_key.clone()]);
    assert_eq!(result.snapshot.files_by_candidate[&keys[0]].len(), 3);
}

#[test]
fn test_req401_scan_bundle_without_settlement_no_is_unreadable() {
    // REQ-401 / BIZ-08-D6: 精算回数の読めない束は scan で Unreadable、snapshot に入らない
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle_without_settlement("2026-03-21"),
    );
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        result.scan.candidates[0].status,
        DailyReportSdCandidateStatus::Unreadable
    );
    assert_eq!(
        result.scan.candidates[0].candidate_key.len(),
        64,
        "bundle_hash を作れた束"
    );
    assert!(result.snapshot.files_by_candidate.is_empty());
}

#[test]
fn test_req401_sd_bundle_without_settlement_no_is_rejected() {
    // REQ-401 / BIZ-08-D6 §37.3 手順 4: SD の経路の None の束は preview で止める
    let (_dir, conn) = setup_test_db();
    let files = as_sd_files(
        bundle_without_settlement("2026-03-21"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    match parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(vec![])) {
        Err(BizError::ImportError(message)) => assert_eq!(message, D6_TEXT),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_req401_manual_bundle_without_settlement_no_still_previews() {
    // REQ-401 / BIZ-08-D6: SD の root の外の file を手で選んだ None の束は今どおり preview できる
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let pc = dir.path().join("EcrDatas");
    std::fs::create_dir_all(&pc).unwrap();
    let files: Vec<_> = bundle_without_settlement("2026-03-21")
        .into_iter()
        .map(|mut file| {
            let path = pc.join(&file.filename);
            std::fs::write(&path, &file.bytes).unwrap();
            file.source_path = Some(path);
            file
        })
        .collect();
    let result =
        parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(vec![root])).unwrap();
    assert_eq!(result.cached_preview.settlement_no, None);
    assert!(result.cached_preview.sd_source_files.is_empty());
}

/// SD の root の下に束を置き、その path を source_path に持つ手で選んだ入力
fn manual_sd_files(
    root: &RegisterSdRoot,
    files: Vec<DailyReportInputFile>,
) -> Vec<DailyReportInputFile> {
    files
        .into_iter()
        .zip(["Z001", "Z002", "Z005"])
        .map(|(mut file, kind)| {
            let relative = format!("XZ\\2026\\03\\{kind}_21 .CSV");
            put_sd(root, &relative, &file.bytes);
            file.filename = format!("{kind}_21 .CSV");
            file.source_path = Some(sd_path(root, &relative));
            file
        })
        .collect()
}

#[test]
fn test_req401_manual_sd_bundle_without_settlement_no_is_rejected() {
    // REQ-401 / BIZ-08-D6 / §37.3 手順 1a (ii): 手で選んだ SD の上の None の束も止める
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = manual_sd_files(&root, bundle_without_settlement("2026-03-21"));
    let roots = vec![root];
    match parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(roots)) {
        Err(BizError::ImportError(message)) => assert_eq!(message, D6_TEXT),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_req401_sd_root_lookup_failure_stops_preview() {
    // REQ-401 / §37.3 手順 1a (i): SD 上かを確かめられないときは PC の file として通さない
    let (dir, conn) = setup_test_db();
    let pc = dir.path().join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    let files: Vec<_> = bundle("2026-03-21", "0005", "12000")
        .into_iter()
        .map(|mut file| {
            let path = pc.join(&file.filename);
            std::fs::write(&path, &file.bytes).unwrap();
            file.source_path = Some(path);
            file
        })
        .collect();
    let result = parse_and_validate_daily_report_with_sd_lookup(&conn, files, || {
        Err(RegisterSdError::Io {
            relative_path: String::new(),
            kind: std::io::ErrorKind::Other,
        })
    });
    match result {
        Err(BizError::ImportError(message)) => assert_eq!(
            message,
            "選んだファイルがレジの SD の上にあるかを確かめられませんでした。もう一度選んでください。"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_req401_manual_sd_file_removed_before_preview_is_rejected() {
    // REQ-401 / §37.3 手順 1a (iii): SD を抜いた後の SD の file を PC の file として通さない
    let (dir, conn) = setup_test_db();
    let sd = dir.path().join("sd");
    let root = sd_root_at(&sd);
    let files = manual_sd_files(&root, bundle("2026-03-21", "0005", "12000"));
    std::fs::remove_dir_all(&sd).unwrap();
    match parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(vec![])) {
        Err(BizError::ImportError(message)) => assert_eq!(
            message,
            "選んだファイルが見つからなくなりました。SD から選んだときは、SD をこの PC に差したまま、もう一度選んでください。"
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_req401_commit_rejects_sd_cache_without_settlement_no() {
    // REQ-401 / BIZ-08-D6 §37.4 手順 2a: preview を経ない cache でも、写しも DB も変えずに止める
    let (dir, mut conn) = setup_test_db();
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    let mut cached = parse_and_validate_daily_report(&conn, files)
        .unwrap()
        .cached_preview;
    assert!(!cached.sd_source_files.is_empty());
    cached.settlement_no = None;
    let app = dir.path().join("app");
    let before = write_surface(&conn);
    match commit_daily_report_import(&mut conn, cached, false, &app) {
        Err(BizError::ImportError(message)) => assert_eq!(message, D6_TEXT),
        other => panic!("{other:?}"),
    }
    assert_eq!(write_surface(&conn), before);
    assert!(copies_under(&app).is_empty());
}

#[test]
fn test_req401_same_settlement_different_bytes_is_rejected() {
    // REQ-401 / BIZ-08-D4 §37.3 手順 8: 同じ日・同じ精算回数の別の bytes は追加確認で通さない
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    match parse_and_validate_daily_report(&conn, bundle("2026-03-21", "0005", "12001")) {
        Err(BizError::ImportError(message)) => assert_eq!(message, D4_TEXT),
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_req401_same_date_other_settlement_without_confirmation() {
    // REQ-401 / BIZ-08-D4・D8: 同じ日の別の精算（精算回数 6）は、同じ日の取込みが全部精算回数を持つので追加確認なし
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let preview =
        parse_and_validate_daily_report(&conn, bundle("2026-03-21", "0006", "13000")).unwrap();
    assert_eq!(
        preview.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
}

#[test]
fn test_req401_rolled_back_null_settlement_import_does_not_confirm() {
    // REQ-401 / BIZ-08-D8（Test Plan D5）: 精算回数の無い取込みを取り消した日は、残った精算回数のある
    // completed だけで決まり確認なし。取り消した行は同じ日の一覧（completed だけ）に入らない
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let null_import = import(
        &mut conn,
        dir.path(),
        bundle_without_settlement("2026-03-21"),
        true,
    );
    rollback_daily_report_import(&mut conn, null_import).unwrap();
    let preview =
        parse_and_validate_daily_report(&conn, bundle("2026-03-21", "0006", "13000")).unwrap();
    assert_eq!(
        preview.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::NoDuplicate
    );
}

#[test]
fn test_req401_null_settlement_no_is_not_compared() {
    // REQ-401 / BIZ-08-D4: NULL の既存行と None の束は照合しない
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle_without_settlement("2026-03-21"),
        false,
    );
    let preview =
        parse_and_validate_daily_report(&conn, bundle("2026-03-21", "0005", "13000")).unwrap();
    assert_eq!(
        preview.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired
    );
    let (dir2, mut conn2) = setup_test_db();
    import(
        &mut conn2,
        dir2.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let mut none_bundle = bundle_without_settlement("2026-03-21");
    none_bundle[0] = with_settlement(
        z001_with_lines(
            "2026-03-21",
            &[("101", "総売", "8", "14000"), ("201", "純売", "7", "11000")],
        ),
        "0005",
    );
    let preview = parse_and_validate_daily_report(&conn2, none_bundle).unwrap();
    assert_eq!(preview.cached_preview.settlement_no, None);
    assert_eq!(
        preview.preview_data.duplicate_check.status,
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired
    );
}

#[test]
fn test_req401_commit_rechecks_same_settlement_in_tx() {
    // REQ-401 / BIZ-08-D4 §37.4 手順 4a: preview の後に入った同じ精算を TX の中で止める
    let (dir, mut conn) = setup_test_db();
    let existing = sales_repo::insert_daily_report_import(
        &conn,
        &sales_repo::NewDailyReportImport {
            report_date: "2026-03-21".to_string(),
            source_adapter: "casio_sr_s4000".to_string(),
            bundle_hash: "H1".to_string(),
            source_files_json: "[]".to_string(),
            gross_amount: Some(1),
            net_amount: Some(1),
            status: "completed".to_string(),
            note: None,
            settlement_no: Some(5),
        },
    )
    .unwrap();
    // preview の後に入った形: preview の時点の照合を通った cache を直接作る
    let (dir_p, conn_p) = setup_test_db();
    let mut cached =
        parse_and_validate_daily_report(&conn_p, bundle("2026-03-21", "0005", "12000"))
            .unwrap()
            .cached_preview;
    drop((dir_p, conn_p));
    cached.preview_data.duplicate_check.status =
        DailyReportDuplicateStatus::AdditionalImportConfirmationRequired;
    cached.active_same_date_import_ids = vec![existing];
    let before = write_surface(&conn);
    match commit_daily_report_import(&mut conn, cached, true, dir.path()) {
        Err(BizError::ImportError(message)) => assert_eq!(message, D4_TEXT),
        other => panic!("{other:?}"),
    }
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_req401_commit_stores_settlement_no() {
    // REQ-401 / BIZ-08-D4 §37.4 手順 6: 束の精算回数を保存する
    let (dir, mut conn) = setup_test_db();
    let id = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0007", "12000"),
        false,
    );
    let stored: Option<i64> = conn
        .query_row(
            "SELECT settlement_no FROM daily_report_imports WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, Some(7));
}

#[test]
#[cfg(unix)]
fn test_req401_copy_failure_aborts_commit() {
    // REQ-401 / BIZ-08-D5 §37.4 手順 2b: 写しを書けなければ取り込まない
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut conn) = setup_test_db();
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    let cached = parse_and_validate_daily_report(&conn, files)
        .unwrap()
        .cached_preview;
    let app = dir.path().join("readonly-app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
    let before = write_surface(&conn);
    let result = commit_daily_report_import(&mut conn, cached, false, &app);
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(result, Err(BizError::SourceCopyFailed(_))),
        "{result:?}"
    );
    assert_eq!(write_surface(&conn), before);
}

#[test]
fn test_req401_cached_preview_holds_only_sd_files() {
    // REQ-401 / §37.3 手順 9: sd_source_files は SD の file だけ（source・相対 path・bytes）
    let (dir, conn) = setup_test_db();
    // (a) SD の候補の 3 本
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    let cached = parse_and_validate_daily_report(&conn, files.clone())
        .unwrap()
        .cached_preview;
    let got: Vec<_> = cached
        .sd_source_files
        .iter()
        .map(|file| {
            (
                file.source,
                file.sd_relative_path.clone(),
                file.bytes.clone(),
            )
        })
        .collect();
    let expected: Vec<_> = [
        crate::io::daily_report_parser::DailyReportSourceKind::Z001,
        crate::io::daily_report_parser::DailyReportSourceKind::Z002,
        crate::io::daily_report_parser::DailyReportSourceKind::Z005,
    ]
    .into_iter()
    .zip(&files)
    .map(|(source, file)| {
        (
            source,
            file.sd_relative_path.clone().unwrap(),
            file.bytes.clone(),
        )
    })
    .collect();
    assert_eq!(got, expected);

    // (b) root の外の 3 本は空、(c) 1 本だけ root の下なら 1 件
    let root = sd_root_at(&dir.path().join("sd"));
    let pc = dir.path().join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    let mut files: Vec<_> = bundle("2026-03-21", "0005", "12000")
        .into_iter()
        .map(|mut file| {
            let path = pc.join(&file.filename);
            std::fs::write(&path, &file.bytes).unwrap();
            file.source_path = Some(path);
            file
        })
        .collect();
    let roots = vec![root.clone()];
    let cached =
        parse_and_validate_daily_report_with_sd_lookup(&conn, files.clone(), || Ok(roots.clone()))
            .unwrap()
            .cached_preview;
    assert!(cached.sd_source_files.is_empty());
    put_sd(&root, "XZ\\2026\\03\\Z002_260321.CSV", &files[1].bytes);
    files[1].source_path = Some(sd_path(&root, "XZ\\2026\\03\\Z002_260321.CSV"));
    let cached = parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(roots))
        .unwrap()
        .cached_preview;
    assert_eq!(cached.sd_source_files.len(), 1);
    assert_eq!(
        cached.sd_source_files[0].sd_relative_path,
        "XZ\\2026\\03\\Z002_260321.CSV"
    );
}

#[test]
fn test_req401_rejected_in_tx_leaves_copy_but_no_copy_path() {
    // REQ-401 / BIZ-08-D5 の保証の範囲: TX の中で拒んだ束の写しは残りうるが、DB に copy_path は増えない
    let (dir, mut conn) = setup_test_db();
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    let cached = parse_and_validate_daily_report(&conn, files.clone())
        .unwrap()
        .cached_preview;
    // 同じ bundle_hash の completed を先に入れる（PC から取り込んだ形）
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let app = dir.path().join("app");
    let before = write_surface(&conn);
    let result = commit_daily_report_import(&mut conn, cached, false, &app);
    assert!(
        matches!(result, Err(BizError::IdempotencyConflict(_))),
        "{result:?}"
    );
    assert_eq!(write_surface(&conn), before);
    let all: Vec<String> = conn
        .prepare("SELECT source_files_json FROM daily_report_imports")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    assert!(
        all.iter().all(|json| !json.contains("copy_path")),
        "{all:?}"
    );
}

#[test]
fn test_req401_commit_records_copy_paths() {
    // REQ-401 / BIZ-08-D5 §37.4 手順 6: source_files_json に sd_relative_path と copy_path、写しは束と同じ bytes
    let (dir, mut conn) = setup_test_db();
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    let app = dir.path().join("app");
    let id = import(&mut conn, &app, files.clone(), false);
    let json = source_files_json(&conn, id);
    let items = json.as_array().unwrap();
    assert_eq!(items.len(), 3);
    for (item, file) in items.iter().zip(&files) {
        assert_eq!(
            item["sd_relative_path"],
            file.sd_relative_path.clone().unwrap().as_str()
        );
        let copy_path = item["copy_path"].as_str().unwrap();
        assert_eq!(std::fs::read(app.join(copy_path)).unwrap(), file.bytes);
        // 既存の 4 つの key は変えない
        for key in ["source", "filename", "file_hash", "size_bytes"] {
            assert!(item.get(key).is_some(), "{key}");
        }
    }
    assert_eq!(
        items[0]["copy_path"],
        "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z001_21 .CSV"
    );
}

#[test]
fn test_req401_pc_bundle_has_no_copy() {
    // REQ-401 / BIZ-08-D5: PC 上の file を手で選んだ束は写さない
    let (dir, mut conn) = setup_test_db();
    let app = dir.path().join("app");
    let id = import(
        &mut conn,
        &app,
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    assert!(copies_under(&app).is_empty());
    let json = source_files_json(&conn, id);
    assert!(json
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item.get("copy_path").is_none()));
}

#[test]
fn test_req401_manual_sd_files_are_copied() {
    // REQ-401 / BIZ-08-D5 / §37.3 手順 1a (ii): 手で選んだ SD の上の file は写す
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let files = manual_sd_files(&root, bundle("2026-03-21", "0005", "12000"));
    let roots = vec![root];
    let cached = parse_and_validate_daily_report_with_sd_lookup(&conn, files, || Ok(roots))
        .unwrap()
        .cached_preview;
    let app = dir.path().join("app");
    let id = commit_daily_report_import(&mut conn, cached, false, &app)
        .unwrap()
        .daily_report_import_id;
    assert_eq!(
        copies_under(&app),
        [
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z001_21 .CSV",
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z002_21 .CSV",
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z005_21 .CSV",
        ]
    );
    let json = source_files_json(&conn, id);
    assert!(json
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item.get("copy_path").is_some() && item.get("sd_relative_path").is_some()));
}

#[test]
fn test_req401_first_commit_creates_copy_directory() {
    // REQ-401 / BIZ-08-D5 / IO-10 §29.8.3 手順 3: pos-sources の無い app data でも写しと行ができる
    let (dir, mut conn) = setup_test_db();
    let app = dir.path().join("empty-app");
    std::fs::create_dir_all(&app).unwrap();
    let files = as_sd_files(
        bundle("2026-03-21", "0005", "12000"),
        "XZ\\2026\\03",
        "21 .CSV",
    );
    import(&mut conn, &app, files, false);
    assert_eq!(copies_under(&app).len(), 3);
    assert_eq!(count_rows(&conn, "daily_report_imports"), 1);
}

#[test]
fn test_req401_source_filenames_accepts_missing_copy_fields() {
    // REQ-401 / §37.4 手順 6: copy_path の無い既存の source_files_json でも同日の summary を読める
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let files = as_sd_files(
        bundle("2026-03-21", "0006", "13000"),
        "XZ\\2026\\03",
        "21A.CSV",
    );
    import(&mut conn, &dir.path().join("app"), files, false);
    let preview =
        parse_and_validate_daily_report(&conn, bundle("2026-03-21", "0007", "14000")).unwrap();
    let summaries = &preview.preview_data.duplicate_check.same_date_imports;
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].source_filenames[0], "Z001_21A.CSV");
    assert_eq!(summaries[1].source_filenames[0], "Z001_260321.CSV");
}

fn list_all(conn: &crate::db::DbConnection) -> Vec<DailyReportImportRow> {
    list_daily_report_imports(
        conn,
        ListDailyReportImportsQuery {
            page: 1,
            per_page: 100,
            date_from: None,
            date_to: None,
            status: None,
        },
    )
    .unwrap()
    .items
}

#[test]
fn test_daily_report_req401_list_rows_carry_source_filenames_and_status() {
    // REQ-401 / 37 §37.6 / UI-07-D19: 行は file 名（SD の束も手で選んだ束も）・取消済みを含む全状態・対象日と取込み日時と ID の降順
    let (dir, mut conn) = setup_test_db();
    let app = dir.path().join("app");
    let sd = import(
        &mut conn,
        &app,
        as_sd_files(
            bundle("2026-03-21", "0005", "12000"),
            "XZ\\2026\\03",
            "21 .CSV",
        ),
        false,
    );
    let manual_same_day = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0006", "13000"),
        false,
    );
    let other_day = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-20", "0007", "14000"),
        false,
    );
    let same_time = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0008", "15000"),
        false,
    );
    rollback_daily_report_import(&mut conn, sd).unwrap();
    // 同じ対象日の行に ID の順と逆の取込み日時を置き、取込み日時の段を ID の段と見分ける。
    // same_time は manual_same_day と同じ日時にし、最後の ID の段を見る
    for (id, imported_at) in [
        (sd, "2026-03-21T18:00:00"),
        (manual_same_day, "2026-03-21T09:00:00"),
        (same_time, "2026-03-21T09:00:00"),
    ] {
        conn.execute(
            "UPDATE daily_report_imports SET imported_at = ?1 WHERE id = ?2",
            rusqlite::params![imported_at, id],
        )
        .unwrap();
    }
    assert!(sd < manual_same_day && manual_same_day < same_time);

    let rows = list_all(&conn);
    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    // 対象日の降順 → 同じ日は取込み日時の降順（ID の降順なら manual_same_day が先）
    // → 同じ日時は ID の降順（same_time が manual_same_day の前）
    assert_eq!(ids, [sd, same_time, manual_same_day, other_day]);
    assert_eq!(rows[0].imported_at, "2026-03-21T18:00:00");
    assert_eq!(rows[1].imported_at, "2026-03-21T09:00:00");
    assert_eq!(rows[2].imported_at, "2026-03-21T09:00:00");
    assert_eq!(
        rows[0].source_filenames,
        ["Z001_21 .CSV", "Z002_21 .CSV", "Z005_21 .CSV"]
    );
    assert_eq!(
        rows[2].source_filenames,
        ["Z001_260321.CSV", "Z002_260321.CSV", "Z005_260321.CSV"]
    );
    assert_eq!(rows[0].status, "rolled_back");
    assert!(rows[0].rolled_back_at.is_some());
    assert_eq!(rows[2].status, "completed");
    assert_eq!(rows[2].rolled_back_at, None);
    assert_eq!(rows[2].report_date, "2026-03-21");
    assert_eq!(rows[2].gross_amount, Some(13000));
    assert_eq!(rows[1].gross_amount, Some(15000));
    assert_eq!(rows[3].report_date, "2026-03-20");
}

#[test]
fn test_daily_report_req401_list_rejects_unreadable_source_files_json() {
    // REQ-401 / 37 §37.6: 読めない source_files_json は空の名前にせず一覧全体を ImportError にする
    let (_dir, conn) = setup_test_db();
    sales_repo::insert_daily_report_import(
        &conn,
        &sales_repo::NewDailyReportImport {
            report_date: "2026-03-21".to_string(),
            source_adapter: "casio_sr_s4000".to_string(),
            bundle_hash: "corrupt".to_string(),
            source_files_json: "{not-json".to_string(),
            gross_amount: Some(1),
            net_amount: Some(1),
            status: "completed".to_string(),
            note: None,
            settlement_no: None,
        },
    )
    .unwrap();
    let result = list_daily_report_imports(
        &conn,
        ListDailyReportImportsQuery {
            page: 1,
            per_page: 20,
            date_from: None,
            date_to: None,
            status: None,
        },
    );
    assert!(
        matches!(result, Err(BizError::ImportError(ref message)) if message == "既存日報のファイル情報を読み取れません"),
        "{result:?}"
    );
}

#[test]
fn test_daily_report_req401_list_rows_carry_settlement_no() {
    // REQ-401 / 37 §37.6 / 24 §14.2 / TD-590: 行に精算回数、NULL は None。4 つの SELECT の列の位置がそろう
    let (dir, mut conn) = setup_test_db();
    let first = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0101", "12000"),
        false,
    );
    let second = import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0102", "13000"),
        false,
    );
    let without = sales_repo::insert_daily_report_import(
        &conn,
        &sales_repo::NewDailyReportImport {
            report_date: "2026-03-20".to_string(),
            source_adapter: "casio_sr_s4000".to_string(),
            bundle_hash: "no-settlement".to_string(),
            source_files_json: "[]".to_string(),
            gross_amount: Some(1),
            net_amount: Some(1),
            status: "completed".to_string(),
            note: None,
            settlement_no: None,
        },
    )
    .unwrap();

    let by_id: HashMap<i64, Option<i64>> = list_all(&conn)
        .into_iter()
        .map(|row| (row.id, row.settlement_no))
        .collect();
    assert_eq!(by_id[&first], Some(101));
    assert_eq!(by_id[&second], Some(102));
    assert_eq!(by_id[&without], None);

    for (id, expected) in [(first, Some(101)), (second, Some(102)), (without, None)] {
        let found = sales_repo::find_daily_report_import_by_id(&conn, id)
            .unwrap()
            .unwrap();
        assert_eq!(found.settlement_no, expected);
        assert_eq!(found.note, None);
    }
    let same_date =
        sales_repo::find_daily_report_imports_by_report_date(&conn, "2026-03-21").unwrap();
    let mut same_date: Vec<_> = same_date.iter().map(|row| row.settlement_no).collect();
    same_date.sort();
    assert_eq!(same_date, [Some(101), Some(102)]);
    let hash: String = conn
        .query_row(
            "SELECT bundle_hash FROM daily_report_imports WHERE id = ?1",
            [first],
            |row| row.get(0),
        )
        .unwrap();
    let blocking = sales_repo::find_blocking_daily_report_by_bundle_hash(&conn, &hash)
        .unwrap()
        .unwrap();
    assert_eq!(blocking.settlement_no, Some(101));
}

#[test]
fn test_req401_scan_candidate_carries_settlement_no() {
    // REQ-401 / 37 §37.9 / TD-592: 候補の wire に精算回数。読めなかった束（Incomplete）は None
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let imported = bundle("2026-03-21", "0101", "15000");
    put_bundle(&root, "XZ\\2026\\03", "21A.CSV", &imported);
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21B.CSV",
        &bundle("2026-03-21", "0101", "12000"),
    );
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21C.CSV",
        &bundle("2026-03-21", "0102", "9000"),
    );
    let incomplete = bundle("2026-03-21", "0103", "8000");
    put_sd(&root, "XZ\\2026\\03\\Z001_21D.CSV", &incomplete[0].bytes);
    put_sd(&root, "XZ\\2026\\03\\Z005_21D.CSV", &incomplete[2].bytes);
    import(&mut conn, dir.path(), imported, false);

    let scan = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    let by_name: HashMap<String, (DailyReportSdCandidateStatus, Option<i64>)> = scan
        .candidates
        .iter()
        .map(|candidate| {
            (
                candidate.source_filenames[0].clone(),
                (candidate.status, candidate.settlement_no),
            )
        })
        .collect();
    assert_eq!(
        by_name["Z001_21A.CSV"],
        (DailyReportSdCandidateStatus::Imported, Some(101))
    );
    assert_eq!(
        by_name["Z001_21B.CSV"],
        (
            DailyReportSdCandidateStatus::SameSettlementImported,
            Some(101)
        )
    );
    assert_eq!(
        by_name["Z001_21C.CSV"],
        (DailyReportSdCandidateStatus::NotImported, Some(102))
    );
    assert_eq!(
        by_name["Z001_21D.CSV"],
        (DailyReportSdCandidateStatus::Incomplete, None)
    );
}

#[test]
#[ignore = "INVENTORY_L3_SD_TREE_OUT に出力先を与えて L3 の前に手元で実行する"]
fn write_l3_register_sd_tree() {
    // L3 の合成の SD の tree（sd-direct-read の L3-1・L3-3、xz-bkup-move の L3-1・L3-2）。
    // 日付は生成した日の前日・前々日（scan の窓の中にする）
    let out = std::env::var_os("INVENTORY_L3_SD_TREE_OUT").expect(
        "INVENTORY_L3_SD_TREE_OUT に出力先の folder を与えてください（何も書いていません）",
    );
    let root = sd_root_at(Path::new(&out));
    let today = chrono::Local::now().date_naive();
    let yesterday = today - chrono::Duration::days(1);
    let before = today - chrono::Duration::days(2);
    let folder = |date: chrono::NaiveDate| date.format("XZ\\%Y\\%m").to_string();
    let name = |date: chrono::NaiveDate, suffix: char| format!("{}{suffix}.CSV", date.format("%d"));
    let text = |date: chrono::NaiveDate| date.format("%Y-%m-%d").to_string();
    // L3-1: 3 本そろい、精算回数あり。同じ精算の名前の Z004 と、`XZ` 直下の EJ（L3-1 の片付けで
    // Z004 は一緒に移り、EJ は `XZ` に残る。D-149）
    put_bundle(
        &root,
        &folder(yesterday),
        &name(yesterday, ' '),
        &bundle(&text(yesterday), "0101", "12000"),
    );
    put_sd(
        &root,
        &format!("{}\\Z004_{}", folder(yesterday), name(yesterday, ' ')),
        &z004_bytes("l3"),
    );
    // L3-2: L3-1 の後に取り込む別の 1 行（同じ日の 2 回目の精算、接尾字 A）と同じ名前の Z004
    put_bundle(
        &root,
        &folder(yesterday),
        &name(yesterday, 'A'),
        &bundle(&text(yesterday), "0104", "14000"),
    );
    put_sd(
        &root,
        &format!("{}\\Z004_{}", folder(yesterday), name(yesterday, 'A')),
        &z004_bytes("l3-2"),
    );
    put_sd(
        &root,
        &format!("XZ\\EJ{}.TXT", yesterday.format("%y%m%d")),
        b"synthetic ej\r\n",
    );
    // L3-3: Z002 の無い組
    let incomplete = bundle(&text(before), "0102", "12000");
    put_sd(
        &root,
        &format!("{}\\Z001_{}", folder(before), name(before, 'A')),
        &incomplete[0].bytes,
    );
    put_sd(
        &root,
        &format!("{}\\Z005_{}", folder(before), name(before, 'A')),
        &incomplete[2].bytes,
    );
    // L3-3: Z005 だけ BOM 付きの組
    let mut bom = bundle(&text(before), "0103", "13000");
    bom[2].bytes = [b"\xEF\xBB\xBF".as_slice(), &bom[2].bytes].concat();
    put_bundle(&root, &folder(before), &name(before, 'B'), &bom);
    println!("合成の SD の tree を書きました: {}", root.path.display());
}

#[test]
#[ignore = "INVENTORY_L3_SD_TREE_OUT に出力先を与えて L3 の前に手元で実行する"]
fn write_l3_daily_report_rollback_sd_tree() {
    // PR #235 の L3（判断 7）: 昨日の日付で、精算 0101 の X（A）と Y（B、bytes と金額が違う）、精算 0102 の Z（C）
    let out = std::env::var_os("INVENTORY_L3_SD_TREE_OUT").expect(
        "INVENTORY_L3_SD_TREE_OUT に出力先の folder を与えてください（何も書いていません）",
    );
    let root = sd_root_at(Path::new(&out));
    let yesterday = chrono::Local::now().date_naive() - chrono::Duration::days(1);
    let folder = yesterday.format("XZ\\%Y\\%m").to_string();
    let date = yesterday.format("%Y-%m-%d").to_string();
    let day_of_month = yesterday.format("%d");
    for (suffix, settlement, gross) in [
        ('A', "0101", "15000"),
        ('B', "0101", "12000"),
        ('C', "0102", "9000"),
    ] {
        put_bundle(
            &root,
            &folder,
            &format!("{day_of_month}{suffix}.CSV"),
            &bundle(&date, settlement, gross),
        );
    }
    println!("合成の SD の tree を書きました: {}", root.path.display());
}

/// 37 BIZ-08-D2a から転記した期待の文（production の定数を import しない）
const OVER_LIMIT_Z001_Z005_MESSAGE: &str = "Z001の金額列の値が大きすぎます。Z005の個数列の値が大きすぎます。この日の日報は読めません。管理者に知らせてください。";

fn z005_with_line(date: &str, quantity: &str, amount: &str) -> DailyReportInputFile {
    source_file(
        "Z005_260321.CSV",
        &format!(
            "{}\"0001\",\"部門A\",\"{quantity}\",\"{amount}\"\r\n",
            daily_report_preamble(date)
        ),
    )
}

#[test]
fn test_daily_report_req401_over_limit_names_column_without_raw_value() {
    // REQ-401 / BIZ-08-D2a: 上限の越えは帳票と列を名指し、値・file 名・行番号を出さない
    let (_dir, conn) = setup_test_db();
    let files = vec![
        // Z005 を先に渡しても帳票の順（Z001 → Z005）で並ぶ
        z005_with_line("2026-03-21", "10000000.00", "3000"),
        z001_with_lines(
            "2026-03-21",
            &[
                ("101", "総売", "8", "10000000000"),
                ("201", "純売", "7", "11000"),
            ],
        ),
        z002("2026-03-21"),
    ];
    let result = parse_and_validate_daily_report(&conn, files);

    match result {
        Err(BizError::ImportError(message)) => {
            assert_eq!(message, OVER_LIMIT_Z001_Z005_MESSAGE);
            for leaked in [
                "10000000000",
                "10000000",
                "Z001_260321",
                "Z005_260321",
                "行",
            ] {
                assert!(!message.contains(leaked), "{leaked} in {message}");
            }
        }
        other => panic!("expected over-limit import error, got {other:?}"),
    }
    let (summary, detail_json): (String, Option<String>) = conn
        .query_row(
            "SELECT summary, detail_json FROM operation_logs
             WHERE operation_type = 'daily_report_parse_failed'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(summary, OVER_LIMIT_Z001_Z005_MESSAGE);
    assert_eq!(detail_json, None);
    assert_eq!(count_rows(&conn, "daily_report_imports"), 0);
}

#[test]
fn test_daily_report_req401_settlement_mismatch_wins_over_over_limit() {
    // REQ-401 / BIZ-08-D2・D2a: 精算回数の不一致の文が先。形の誤りと上限の越えは上限の越えの列だけを名指す
    assert_settlement_mismatch_rejected(vec![
        z001_with_lines(
            "2026-03-21",
            &[
                ("101", "総売", "8", "10000000000"),
                ("201", "純売", "7", "11000"),
            ],
        ),
        with_settlement(z002("2026-03-21"), "0002"),
        with_settlement(z005("2026-03-21"), "0002"),
    ]);

    let (_dir, conn) = setup_test_db();
    let result = parse_and_validate_daily_report(
        &conn,
        vec![
            z001_with_lines(
                "2026-03-21",
                &[
                    ("101", "総売", "not-a-number", "12000"),
                    ("201", "純売", "7", "10000000000"),
                ],
            ),
            z002("2026-03-21"),
            z005("2026-03-21"),
        ],
    );
    match result {
        Err(BizError::ImportError(message)) => assert_eq!(
            message,
            "Z001の金額列の値が大きすぎます。この日の日報は読めません。管理者に知らせてください。"
        ),
        other => panic!("expected over-limit import error, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// D-149: 取り込んだ精算の Z を SD の `XZ_BKUP` へ移す（BIZ-08-D11、37 §37.12、24 §14.18d）
// ---------------------------------------------------------------------------

/// 合成の Z004（tidy は中身を解釈しない。写しと移動だけ）
fn z004_bytes(tag: &str) -> Vec<u8> {
    format!("\"Z004\",\"{tag}\"\r\n").into_bytes()
}

/// SD の root の下の全 file（`\` 区切りの相対 path → bytes）
fn sd_tree(root: &RegisterSdRoot) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.path.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path
                    .strip_prefix(&root.path)
                    .unwrap()
                    .to_string_lossy()
                    .replace('/', "\\");
                out.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn scan_auto(
    conn: &crate::db::DbConnection,
    root: &RegisterSdRoot,
    today: chrono::NaiveDate,
    app_data_dir: Option<&Path>,
) -> DailyReportSdScanResult {
    let root = root.clone();
    scan::scan_with_roots(
        conn,
        DailyReportSdSelection::Auto,
        today,
        app_data_dir,
        move || Ok(vec![root]),
    )
    .unwrap()
}

/// 取り込んだ束（2026-03-21、精算 0005）を `XZ\2026\03\Z00k_21 .CSV` に置き、Z004 も置く
fn imported_group_on_sd(
    conn: &mut crate::db::DbConnection,
    dir: &Path,
    root: &RegisterSdRoot,
) -> Vec<DailyReportInputFile> {
    let files = bundle("2026-03-21", "0005", "12000");
    import(conn, dir, files.clone(), false);
    put_bundle(root, "XZ\\2026\\03", "21 .CSV", &files);
    put_sd(root, "XZ\\2026\\03\\Z004_21 .CSV", &z004_bytes("21"));
    files
}

const MOVED_21: [&str; 4] = [
    "XZ_BKUP\\2026\\03\\Z001_21 _0001.CSV",
    "XZ_BKUP\\2026\\03\\Z002_21 _0001.CSV",
    "XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV",
    "XZ_BKUP\\2026\\03\\Z005_21 _0001.CSV",
];

/// 2 月（27 日。Z004 なし）と 3 月（`imported_group_on_sd`）の 2 組の tree で、1 組目が 1 本も移らずに止まったときに
/// まだ移っていない片付けの対象の全部（組の順、組の中は Z004 を先）の元の相対 path
#[cfg(unix)]
const NOT_MOVED_FEB_MAR: [&str; 7] = [
    "XZ\\2026\\02\\Z001_27 .CSV",
    "XZ\\2026\\02\\Z002_27 .CSV",
    "XZ\\2026\\02\\Z005_27 .CSV",
    "XZ\\2026\\03\\Z004_21 .CSV",
    "XZ\\2026\\03\\Z001_21 .CSV",
    "XZ\\2026\\03\\Z002_21 .CSV",
    "XZ\\2026\\03\\Z005_21 .CSV",
];

#[test]
fn test_req401_exists_completed_daily_report_source_file_hash() {
    // REQ-401 / 24 §14.18d: completed の取込みの source_files_json の file_hash だけを数える（rolled_back は数えない）
    let (dir, mut conn) = setup_test_db();
    let files = bundle("2026-03-21", "0005", "12000");
    let hash = |bytes: &[u8]| format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(bytes));
    let id = import(&mut conn, dir.path(), files.clone(), false);
    for file in &files {
        assert!(sales_repo::exists_completed_daily_report_source_file_hash(
            &conn,
            &hash(&file.bytes)
        )
        .unwrap());
    }
    assert!(
        !sales_repo::exists_completed_daily_report_source_file_hash(&conn, &hash(b"other"))
            .unwrap()
    );
    // bundle_hash は file の hash ではない
    let bundle_hash: String = conn
        .query_row(
            "SELECT bundle_hash FROM daily_report_imports WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        !sales_repo::exists_completed_daily_report_source_file_hash(&conn, &bundle_hash).unwrap()
    );
    rollback_daily_report_import(&mut conn, id).unwrap();
    assert!(!sales_repo::exists_completed_daily_report_source_file_hash(
        &conn,
        &hash(&files[0].bytes)
    )
    .unwrap());
}

#[test]
fn test_req401_scan_after_tidy_lists_moved_bundle_as_imported() {
    // REQ-401 / AC1 / BIZ-08-D11・BIZ-08-D3: Auto の scan で取り込んだ組（Z004 を含む 4 本）が
    // `XZ_BKUP\2026\03\` に `_0001` で同じ bytes のまま移り、PC に写しがあり、候補は Imported
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let before = sd_tree(&root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    assert_eq!(
        status_of(&result.scan),
        vec![(
            "Z001_21 _0001.CSV".to_string(),
            DailyReportSdCandidateStatus::Imported
        )]
    );
    let after = sd_tree(&root);
    assert_eq!(
        after.keys().collect::<Vec<_>>(),
        MOVED_21.iter().collect::<Vec<_>>()
    );
    for moved in MOVED_21 {
        let original = moved.replace("XZ_BKUP", "XZ").replace(" _0001", " ");
        assert_eq!(after[moved], before[&original], "{moved}");
        let copy = app
            .join("pos-sources/casio-sr-s4000/sd")
            .join(original.replace('\\', "/"));
        assert_eq!(std::fs::read(copy).unwrap(), before[&original], "{moved}");
    }
}

#[test]
fn test_req401_tidy_moves_only_fully_hash_matched_groups() {
    // REQ-401 / AC2 / BIZ-08-D11 手順 2: 組の Z001・Z002・Z005 の全部が completed の file の hash に当たる組だけを移す
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    let imported = imported_group_on_sd(&mut conn, dir.path(), &root);
    // 取り込んでいない束
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "22 .CSV",
        &bundle("2026-03-22", "0006", "12000"),
    );
    put_sd(&root, "XZ\\2026\\03\\Z004_22 .CSV", &z004_bytes("22"));
    // 取り消した取込みだけの束
    let rolled = bundle("2026-03-20", "0004", "12000");
    let id = import(&mut conn, dir.path(), rolled.clone(), false);
    rollback_daily_report_import(&mut conn, id).unwrap();
    put_bundle(&root, "XZ\\2026\\03", "20 .CSV", &rolled);
    // SameSettlementImported: Z001 だけ bytes が違い、Z002・Z005 は取り込んだ bytes と同じ
    let same_settlement = bundle("2026-03-21", "0005", "12001");
    assert_eq!(same_settlement[1].bytes, imported[1].bytes);
    assert_eq!(same_settlement[2].bytes, imported[2].bytes);
    put_bundle(&root, "XZ\\2026\\03", "21A.CSV", &same_settlement);
    put_sd(&root, "XZ\\2026\\03\\Z004_21A.CSV", &z004_bytes("21A"));
    // 取り込んでいない組で Z005 だけが偶然 completed の file と同じ bytes
    let mut lucky = bundle("2026-03-23", "0007", "12000");
    lucky[2].bytes = imported[2].bytes.clone();
    put_bundle(&root, "XZ\\2026\\03", "23 .CSV", &lucky);
    put_sd(&root, "XZ\\2026\\03\\Z004_23 .CSV", &z004_bytes("23"));
    // Z001・Z002 は取り込んだ bytes と同じで Z005 だけ違う組（24）、Z001・Z005 は同じで Z002 だけ違う組（25）
    for (name, differs) in [("24 .CSV", 2), ("25 .CSV", 1)] {
        let mut files = imported.clone();
        files[differs] = bundle("2026-03-23", "0007", "12000")[differs].clone();
        assert_ne!(files[differs].bytes, imported[differs].bytes);
        put_bundle(&root, "XZ\\2026\\03", name, &files);
        put_sd(
            &root,
            &format!("XZ\\2026\\03\\Z004_{name}"),
            &z004_bytes(name),
        );
    }

    let before = sd_tree(&root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    let after = sd_tree(&root);
    for (path, bytes) in &before {
        if path.starts_with("XZ\\2026\\03\\") && path.ends_with("_21 .CSV") {
            assert!(!after.contains_key(path), "{path}");
        } else {
            assert_eq!(after.get(path), Some(bytes), "動いた: {path}");
        }
    }
    let moved: Vec<_> = after
        .keys()
        .filter(|path| path.starts_with("XZ_BKUP"))
        .collect();
    assert_eq!(moved, MOVED_21.iter().collect::<Vec<_>>());

    // 取り込んだ組でも、Z001・Z002・Z005 の 1 本でも読めなければ Z004 を含めて 1 本も移さない（37 §37.12 手順 2）。
    // 読めない file は mode 000 で作る。root では読めてしまうので効かない（CI の runner と開発の user は root でない）。
    // scan は読めない file で全体が失敗する（§37.9 手順 5）ので、片付けを直接呼ぶ
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let unreadable = bundle("2026-03-19", "0003", "12000");
        import(&mut conn, dir.path(), unreadable.clone(), false);
        put_bundle(&root, "XZ\\2026\\03", "19 .CSV", &unreadable);
        put_sd(&root, "XZ\\2026\\03\\Z004_19 .CSV", &z004_bytes("19"));
        let before = sd_tree(&root);
        for series in ["Z001", "Z002", "Z005"] {
            let path = sd_path(&root, &format!("XZ\\2026\\03\\{series}_19 .CSV"));
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            let failure = tidy::tidy_register_sd_imported(&conn, &root, day("2026-02-23"), &app);
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(failure, None, "{series}");
            assert_eq!(sd_tree(&root), before, "{series} が読めない組が動いた");
        }
        // 読めるようになれば同じ組が移る（移らなかった理由は読めないことだけ）
        let failure = tidy::tidy_register_sd_imported(&conn, &root, day("2026-02-23"), &app);
        assert_eq!(failure, None);
        let after = sd_tree(&root);
        for series in ["Z001", "Z002", "Z004", "Z005"] {
            assert!(!after.contains_key(&format!("XZ\\2026\\03\\{series}_19 .CSV")));
            assert!(after.contains_key(&format!("XZ_BKUP\\2026\\03\\{series}_19 _0001.CSV")));
        }
    }
}

#[test]
fn test_req401_tidy_leaves_files_before_window() {
    // REQ-401 / BIZ-08-D11 手順 1 / D-149 の Guarantee range: 窓（§37.9 手順 2）より前の `XZ` の file は、
    // 取り込んだ組でも列挙しないので移さない。窓の始まりが 1 日早ければ同じ組が移る
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    let old = bundle("2026-02-22", "0003", "12000");
    import(&mut conn, dir.path(), old.clone(), false);
    put_bundle(&root, "XZ\\2026\\02", "22 .CSV", &old);
    put_sd(&root, "XZ\\2026\\02\\Z004_22 .CSV", &z004_bytes("22"));
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let before = sd_tree(&root);

    // 2026-03-25 の 30 日前は 2026-02-23（最後の取込みの対象日 2026-03-21 より前なので、これが窓の始まり）
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    assert_eq!(result.scan.scanned_from, "2026-02-23");
    let after = sd_tree(&root);
    for (path, bytes) in &before {
        if path.starts_with("XZ\\2026\\02\\") {
            assert_eq!(
                after.get(path),
                Some(bytes),
                "窓より前の file が動いた: {path}"
            );
        }
    }
    let moved: Vec<_> = after
        .keys()
        .filter(|path| path.starts_with("XZ_BKUP"))
        .collect();
    assert_eq!(moved, MOVED_21.iter().collect::<Vec<_>>());

    let result = scan_auto(&conn, &root, day("2026-03-24"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    assert_eq!(result.scan.scanned_from, "2026-02-22");
    let after = sd_tree(&root);
    for series in ["Z001", "Z002", "Z004", "Z005"] {
        assert!(!after.contains_key(&format!("XZ\\2026\\02\\{series}_22 .CSV")));
        assert!(after.contains_key(&format!("XZ_BKUP\\2026\\02\\{series}_22 _0001.CSV")));
    }
}

#[test]
fn test_req401_tidy_moves_z004_of_same_settlement_name() {
    // REQ-401 / BIZ-08-D11 手順 2（J1 案 B）: Z004 は同じ folder・日・接尾字の組だけに付けて移す
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    put_sd(
        &root,
        "XZ\\2026\\03\\Z004_21A.CSV",
        &z004_bytes("other suffix"),
    );
    put_sd(
        &root,
        "XZ\\2026\\03\\Z004_22 .CSV",
        &z004_bytes("other day"),
    );
    put_sd(
        &root,
        "XZ\\2026\\02\\Z004_21 .CSV",
        &z004_bytes("other month"),
    );
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    let after = sd_tree(&root);
    assert_eq!(
        after["XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV"],
        z004_bytes("21")
    );
    for stays in [
        "XZ\\2026\\03\\Z004_21A.CSV",
        "XZ\\2026\\03\\Z004_22 .CSV",
        "XZ\\2026\\02\\Z004_21 .CSV",
    ] {
        assert!(after.contains_key(stays), "{stays}");
    }
}

#[test]
fn test_req401_tidy_leaves_ej_and_other_series() {
    // REQ-401 / BIZ-08-D10・D11: EJ・Z003 等・Unknown・`XZ_BKUP` の file は移さない
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let stays = [
        "XZ\\EJ260321.TXT",
        "XZ\\2026\\03\\Z003_21 .CSV",
        "XZ\\2026\\03\\Z006_21 .CSV",
        "XZ\\2026\\03\\NOTE.DAT",
        "XZ_BKUP\\EJ260320_0001.TXT",
        "XZ_BKUP\\2026\\03\\Z001_20 _0001.CSV",
    ];
    for path in stays {
        put_sd(&root, path, b"keep\r\n");
    }
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    let after = sd_tree(&root);
    for path in stays {
        assert_eq!(
            after.get(path).map(Vec::as_slice),
            Some(b"keep\r\n".as_slice()),
            "{path}"
        );
    }
    assert!(MOVED_21.iter().all(|path| after.contains_key(*path)));
}

#[test]
fn test_req401_tidy_copies_group_before_move() {
    // REQ-401 / BIZ-08-D5・D11 手順 3a: 移す前に組の全部（Z004 を含む）を PC に写す
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(result.scan.tidy_failure, None);
    assert_eq!(
        copies_under(&app),
        [
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z001_21 .CSV",
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z002_21 .CSV",
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z004_21 .CSV",
            "pos-sources/casio-sr-s4000/sd/XZ/2026/03/Z005_21 .CSV",
        ]
    );
}

#[test]
#[cfg(unix)]
fn test_req401_tidy_copy_failure_stops() {
    // REQ-401 / AC4 / BIZ-08-D11 手順 3a: 写せなければその組と以後を移さず PcCopy。候補は返る
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let app = dir.path().join("readonly-app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o555)).unwrap();
    let before = sd_tree(&root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        result.scan.tidy_failure,
        Some(RegisterSdTidyFailure::PcCopy)
    );
    assert_eq!(sd_tree(&root), before);
    assert_eq!(result.scan.candidates.len(), 1);

    // 2 組の tree（2 月・3 月）で 1 組目の写しが失敗: 診断ログに、止めた時点でまだ移っていない片付けの対象の
    // 全部（1 組目と、以後の 2 組目の全 file）の元の相対 path が残る（packet の Recovery、37 §37.12 手順 4）
    let (dir2, mut conn2) = setup_test_db();
    let root2 = sd_root_at(&dir2.path().join("sd"));
    let february = bundle("2026-02-27", "0003", "12000");
    import(&mut conn2, dir2.path(), february.clone(), false);
    put_bundle(&root2, "XZ\\2026\\02", "27 .CSV", &february);
    imported_group_on_sd(&mut conn2, dir2.path(), &root2);
    let app2 = dir2.path().join("readonly-app");
    std::fs::create_dir_all(&app2).unwrap();
    std::fs::set_permissions(&app2, std::fs::Permissions::from_mode(0o555)).unwrap();
    let before2 = sd_tree(&root2);
    let (failure, log) = crate::test_tracing::capture(|| {
        tidy::tidy_register_sd_imported(&conn2, &root2, day("2026-02-23"), &app2)
    });
    std::fs::set_permissions(&app2, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(failure, Some(RegisterSdTidyFailure::PcCopy));
    assert_eq!(sd_tree(&root2), before2);
    assert!(
        log.contains(&format!("not_moved={NOT_MOVED_FEB_MAR:?}")),
        "{log}"
    );
}

#[test]
#[cfg(unix)]
fn test_req401_tidy_sd_failure_stops_rest() {
    // REQ-401 / AC4 / BIZ-08-D11 手順 3b: SD の側の失敗（書けない移す先）で以後の組を移さず SdWrite
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    let february = bundle("2026-02-27", "0003", "12000");
    import(&mut conn, dir.path(), february.clone(), false);
    put_bundle(&root, "XZ\\2026\\02", "27 .CSV", &february);
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let blocked = sd_path(&root, "XZ_BKUP\\2026\\02");
    std::fs::create_dir_all(&blocked).unwrap();
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let before = sd_tree(&root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        result.scan.tidy_failure,
        Some(RegisterSdTidyFailure::SdWrite)
    );
    assert_eq!(sd_tree(&root), before, "2 月の組も 3 月の組も移らない");
    assert_eq!(result.scan.candidates.len(), 2);

    // `XZ_BKUP` が file（SD の側の失敗）も SdWrite
    let (dir2, mut conn2) = setup_test_db();
    let root2 = sd_root_at(&dir2.path().join("sd"));
    imported_group_on_sd(&mut conn2, dir2.path(), &root2);
    put_sd(&root2, "XZ_BKUP", b"not a folder");
    let before2 = sd_tree(&root2);
    let result2 = scan_auto(
        &conn2,
        &root2,
        day("2026-03-25"),
        Some(&dir2.path().join("app")),
    );
    assert_eq!(
        result2.scan.tidy_failure,
        Some(RegisterSdTidyFailure::SdWrite)
    );
    assert_eq!(sd_tree(&root2), before2);

    // IO-11 の失敗の種類の写し（37 §37.12 手順 3b）: Io と確かめの食い違い（Verify）は SdWrite、ほかは Other。
    // どれも以後の組（3 月）を移さない。Verify・InvalidPath・NameRule・NoFreeSequence は BIZ が渡す tree からは
    // 作れないので、IO-11 の呼出しを差し替えて返す。診断ログには、止めた時点でまだ移っていない片付けの対象の
    // 全部（止めた 2 月の組と、以後の 3 月の組の全 file）の元の相対 path が残る（D-149 (6)、packet の Recovery）
    use crate::io::register_sd_move::{RegisterSdGroupMove, RegisterSdMoveError};
    let failed_path = "XZ\\2026\\02\\Z001_27 .CSV".to_string();
    let not_moved = format!("not_moved={NOT_MOVED_FEB_MAR:?}");
    for (error, expected) in [
        (
            RegisterSdMoveError::Io {
                relative_path: failed_path.clone(),
                kind: std::io::ErrorKind::PermissionDenied,
            },
            RegisterSdTidyFailure::SdWrite,
        ),
        (
            RegisterSdMoveError::Verify {
                relative_path: failed_path.clone(),
            },
            RegisterSdTidyFailure::SdWrite,
        ),
        (
            RegisterSdMoveError::InvalidPath,
            RegisterSdTidyFailure::Other,
        ),
        (RegisterSdMoveError::NameRule, RegisterSdTidyFailure::Other),
        (
            RegisterSdMoveError::NoFreeSequence,
            RegisterSdTidyFailure::Other,
        ),
    ] {
        let calls = std::cell::Cell::new(0);
        let (failure, log) = crate::test_tracing::capture(|| {
            tidy::tidy_with_mover(&conn, &root, day("2026-02-23"), &app, |_, _| {
                calls.set(calls.get() + 1);
                RegisterSdGroupMove {
                    moved: Vec::new(),
                    error: Some(error.clone()),
                }
            })
        });
        assert_eq!(failure, Some(expected), "{error:?}");
        assert_eq!(calls.get(), 1, "以後の組も移そうとした: {error:?}");
        assert!(log.contains(&not_moved), "{error:?}: {log}");
    }
    assert_eq!(sd_tree(&root), before);
}

#[test]
fn test_req401_tidy_db_failure_moves_nothing() {
    // REQ-401 / AC4 / BIZ-08-D11 手順 2: DB の読取りの失敗は何も移さず Other（対象を先に全部決める）
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    conn.execute_batch("ALTER TABLE daily_report_imports RENAME TO daily_report_imports_gone")
        .unwrap();
    let before = sd_tree(&root);
    let failure = tidy::tidy_register_sd_imported(&conn, &root, day("2026-02-23"), &app);
    assert_eq!(failure, Some(RegisterSdTidyFailure::Other));
    assert_eq!(sd_tree(&root), before);
    assert!(copies_under(&app).is_empty());
}

#[test]
fn test_req401_tidy_listing_error_returns_none() {
    // REQ-401 / BIZ-08-D11 手順 1: 列挙の失敗は片付けの失敗として重ねて出さない（scan の列挙が出す）
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    std::fs::remove_dir(root.path.join("XZ")).unwrap();
    let failure = tidy::tidy_register_sd_imported(&conn, &root, day("2026-02-23"), dir.path());
    assert_eq!(failure, None);
}

#[test]
fn test_req401_tidy_resumes_after_partial_move() {
    // REQ-401 / AC6 / BIZ-08-D11（restart）: 片付けは組を Z004・Z001・Z002・Z005 の順で IO-11 へ渡す。
    // 2 本目（Z001）の移した後の確かめで止まると、Z004 と Z001 だけが移っている。止まった状態の一覧は
    // `XZ` と `XZ_BKUP` に割れた 2 行。次の Auto の scan で残りが同じ連番で移り 1 行に戻る。
    // 移す先に組に無い系列の小さい連番の名前（別の `Z001_21 _0001.CSV`）があっても同じ連番に揃う。
    // 失敗は IO-11 の呼出しを差し替えて注入する: 2 本目の expected_len を違えて本物の IO-11 を呼ぶ
    // （29 §29.9.3 手順 5 の Verify）
    use crate::io::register_sd_move::move_register_sd_group_to_backup;
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    put_sd(&root, "XZ_BKUP\\2026\\03\\Z001_21 _0001.CSV", b"other\r\n");
    let passed = std::cell::RefCell::new(Vec::new());
    let (failure, log) = crate::test_tracing::capture(|| {
        tidy::tidy_with_mover(&conn, &root, day("2026-02-23"), &app, |root, items| {
            passed.borrow_mut().push(
                items
                    .iter()
                    .map(|item| item.relative_path.clone())
                    .collect::<Vec<_>>(),
            );
            let mut items = items.to_vec();
            items[1].expected_len += 1;
            move_register_sd_group_to_backup(root, &items)
        })
    });
    assert_eq!(failure, Some(RegisterSdTidyFailure::SdWrite));
    // 組の中の順は Z004 を先に、続けて Z001・Z002・Z005（37 §37.12 手順 3b）
    let passed = passed.into_inner();
    assert_eq!(passed.len(), 1);
    assert_eq!(
        passed[0],
        [
            "XZ\\2026\\03\\Z004_21 .CSV",
            "XZ\\2026\\03\\Z001_21 .CSV",
            "XZ\\2026\\03\\Z002_21 .CSV",
            "XZ\\2026\\03\\Z005_21 .CSV",
        ]
    );
    // Z004 と Z001 だけが `_0002` で移り、Z002・Z005 は `XZ` に残る
    assert_eq!(
        sd_tree(&root).keys().collect::<Vec<_>>(),
        [
            "XZ\\2026\\03\\Z002_21 .CSV",
            "XZ\\2026\\03\\Z005_21 .CSV",
            "XZ_BKUP\\2026\\03\\Z001_21 _0001.CSV",
            "XZ_BKUP\\2026\\03\\Z001_21 _0002.CSV",
            "XZ_BKUP\\2026\\03\\Z004_21 _0002.CSV",
        ]
    );
    // 診断ログに、移した 2 本の元と先と、移せなかった 2 本の相対 path が残る（D-149 (6)）
    for line in [
        r#"from=XZ\2026\03\Z004_21 .CSV to=XZ_BKUP\2026\03\Z004_21 _0002.CSV"#,
        r#"from=XZ\2026\03\Z001_21 .CSV to=XZ_BKUP\2026\03\Z001_21 _0002.CSV"#,
        r#"not_moved=["XZ\\2026\\03\\Z002_21 .CSV", "XZ\\2026\\03\\Z005_21 .CSV"]"#,
    ] {
        assert!(log.contains(line), "{line}: {log}");
    }
    // 止まった状態の一覧（Selected は片付けない）: 割れた 2 行と、別口の 1 行
    let stopped = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    let incomplete = stopped
        .candidates
        .iter()
        .filter(|candidate| candidate.status == DailyReportSdCandidateStatus::Incomplete)
        .count();
    assert_eq!(incomplete, 3, "{:?}", status_of(&stopped));

    let resumed = scan_auto(&conn, &root, day("2026-03-25"), Some(&app));
    assert_eq!(resumed.scan.tidy_failure, None);
    let after = sd_tree(&root);
    assert!(
        after.keys().all(|path| !path.starts_with("XZ\\2026")),
        "{after:?}"
    );
    for series in ["Z001", "Z002", "Z004", "Z005"] {
        assert!(after.contains_key(&format!("XZ_BKUP\\2026\\03\\{series}_21 _0002.CSV")));
    }
    let statuses = status_of(&resumed.scan);
    assert!(statuses.contains(&(
        "Z001_21 _0002.CSV".to_string(),
        DailyReportSdCandidateStatus::Imported
    )));
    // 「ファイルがそろっていません」は別口の `_0001` の 1 行だけ（組の行は割れない）
    assert_eq!(
        statuses
            .iter()
            .filter(|(_, status)| *status == DailyReportSdCandidateStatus::Incomplete)
            .collect::<Vec<_>>(),
        vec![&(
            "Z001_21 _0001.CSV".to_string(),
            DailyReportSdCandidateStatus::Incomplete
        )]
    );
}

#[test]
fn test_req401_tidy_group_stays_on_one_sequence_with_spelling_variant() {
    // REQ-401 / IO-11-D1・BIZ-08-D11（PR #228 の closure 797 の P2、Gated Amendment 1）: IO-09 の分類
    // （`classify_z`。ASCII の大文字小文字を区別しない）は `z002_21 .csv` も同じ日・接尾字の Z002 と読む。
    // IO-11 は連番の空きと再開を同じ分類で見るので、取り込んだ組の Z002 だけがその綴りで、移す先に同じ綴りの
    // `_0001`（別の bytes）が先に在っても、組の 4 本は 1 つの連番（`_0002`）に揃い、読み直しても割れない
    // （scan の候補と状態が移す前と同じ）。ASCII でない綴りの名前は `test_req401_tidy_leaves_non_ascii_names`
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let app = dir.path().join("app");
    imported_group_on_sd(&mut conn, dir.path(), &root);
    std::fs::rename(
        sd_path(&root, "XZ\\2026\\03\\Z002_21 .CSV"),
        sd_path(&root, "XZ\\2026\\03\\z002_21 .csv"),
    )
    .unwrap();
    let taken = "XZ_BKUP\\2026\\03\\z002_21 _0001.csv";
    put_sd(&root, taken, b"other\r\n");
    let before = sd_tree(&root);
    let lone = (
        "z002_21 _0001.csv".to_string(),
        DailyReportSdCandidateStatus::Incomplete,
    );
    assert_eq!(
        status_of(&scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan),
        vec![
            (
                "Z001_21 .CSV".to_string(),
                DailyReportSdCandidateStatus::Imported
            ),
            lone.clone(),
        ]
    );

    // 3 回読む（1 回目で止まって読み直しで割れる形も、ここで見える）
    let failures: Vec<_> = (0..3)
        .map(|_| {
            scan_auto(&conn, &root, day("2026-03-25"), Some(&app))
                .scan
                .tidy_failure
        })
        .collect();
    let last = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;
    // 候補は移す前と同じ 2 行（取り込んだ組は「取込み済み」の 1 行のまま。別口の 1 本はそのまま）
    assert_eq!(
        status_of(&last),
        vec![
            (
                "Z001_21 _0002.CSV".to_string(),
                DailyReportSdCandidateStatus::Imported
            ),
            lone,
        ]
    );
    assert_eq!(failures, [None, None, None]);
    // 組の 4 本は元の綴りのまま `_0002` で、bytes は同じ。先に在った file は変わらない
    let after = sd_tree(&root);
    let moved = [
        (
            "XZ\\2026\\03\\Z001_21 .CSV",
            "XZ_BKUP\\2026\\03\\Z001_21 _0002.CSV",
        ),
        (
            "XZ\\2026\\03\\z002_21 .csv",
            "XZ_BKUP\\2026\\03\\z002_21 _0002.csv",
        ),
        (
            "XZ\\2026\\03\\Z004_21 .CSV",
            "XZ_BKUP\\2026\\03\\Z004_21 _0002.CSV",
        ),
        (
            "XZ\\2026\\03\\Z005_21 .CSV",
            "XZ_BKUP\\2026\\03\\Z005_21 _0002.CSV",
        ),
    ];
    for (from, to) in moved {
        assert_eq!(after.get(to), before.get(from), "{to}");
    }
    assert_eq!(after.get(taken), before.get(taken));
    assert_eq!(after.len(), before.len());
}

#[test]
fn test_req401_tidy_leaves_non_ascii_names() {
    // REQ-401 / AC7 / IO-09 §29.7.5 手順 4・BIZ-08-D11（PR #228 の Gated Amendment 1）: 取り込んだ組の 1 本が
    // ASCII でない綴りの名前（U+017F の `.CſV`、全角の数字の連番）なら、IO-09 はその名前を Unknown と読み、
    // 片付けはその file を移さない。組の残りの ASCII の file は、Z001・Z002・Z005 の一部が無い組として
    // 1 つの連番で移り（37 §37.12 手順 2）、移した file は全部 IO-09 が `XZ_BKUP` の Z と読む。
    // 候補の状態と読まなかった file の数は移す前と同じで、読み直しても変わらない
    use crate::io::register_sd::{list_register_sd_entries, RegisterSdArea, RegisterSdEntryKind};
    // (元の名前, ASCII でない綴りにした名前, 移す先に先に在る ASCII でない名前, 組の残りの系列)
    let cases = [
        // closure 797 の Codex の probe の tree
        (
            "Z002_21 .CSV",
            "Z002_21 .CſV",
            Some("Z002_21 _0001.CſV"),
            ["Z001", "Z004", "Z005"],
        ),
        // 是正 798 の全角の数字の連番の tree
        (
            "Z001_21 .CSV",
            "Z001_21 _１２３４.CSV",
            None,
            ["Z002", "Z004", "Z005"],
        ),
        // `.CſV` だけ
        (
            "Z002_21 .CSV",
            "Z002_21 .CſV",
            None,
            ["Z001", "Z004", "Z005"],
        ),
    ];
    let statuses = |scan: &DailyReportSdScan| -> Vec<DailyReportSdCandidateStatus> {
        scan.candidates
            .iter()
            .map(|candidate| candidate.status)
            .collect()
    };
    for (ascii, non_ascii, taken, rest) in cases {
        let (dir, mut conn) = setup_test_db();
        let root = sd_root_at(&dir.path().join("sd"));
        let app = dir.path().join("app");
        imported_group_on_sd(&mut conn, dir.path(), &root);
        let mut kept = vec![format!("XZ\\2026\\03\\{non_ascii}")];
        std::fs::rename(
            sd_path(&root, &format!("XZ\\2026\\03\\{ascii}")),
            sd_path(&root, &kept[0]),
        )
        .unwrap();
        if let Some(taken) = taken {
            kept.push(format!("XZ_BKUP\\2026\\03\\{taken}"));
            put_sd(&root, &kept[1], b"other\r\n");
        }
        let before = sd_tree(&root);
        let selected = scan_selected(&conn, &root, day("2026-03-25")).unwrap().scan;

        let first = scan_auto(&conn, &root, day("2026-03-25"), Some(&app)).scan;
        let after = sd_tree(&root);
        // (a) ASCII でない名前の file は名前・場所・bytes が変わらない
        for path in &kept {
            assert_eq!(after.get(path), before.get(path), "{path}");
        }
        // (b) 組の残りは 1 つの連番（`_0001`。先に在る ASCII でない名前は占有にしない）で同じ bytes のまま移り、
        // 移した file は全部 IO-09 が `XZ_BKUP` の Z と読む（Unknown は ASCII でない名前だけ）
        for series in rest {
            let from = format!("XZ\\2026\\03\\{series}_21 .CSV");
            let to = format!("XZ_BKUP\\2026\\03\\{series}_21 _0001.CSV");
            assert_eq!(after.get(&to), before.get(&from), "{to}");
        }
        assert_eq!(after.len(), before.len(), "{after:?}");
        let listing = list_register_sd_entries(&root, day("2026-03-01")).unwrap();
        assert_eq!(listing.entries.len(), after.len());
        for entry in &listing.entries {
            if kept.contains(&entry.relative_path) {
                assert_eq!(
                    entry.kind,
                    RegisterSdEntryKind::Unknown,
                    "{}",
                    entry.relative_path
                );
            } else {
                assert_eq!(
                    entry.area,
                    RegisterSdArea::Backup,
                    "{}",
                    entry.relative_path
                );
                assert!(
                    matches!(
                        entry.kind,
                        RegisterSdEntryKind::Z {
                            backup_seq: Some(1),
                            ..
                        }
                    ),
                    "{}",
                    entry.relative_path
                );
            }
        }
        // (c) 候補の状態（組の残りの「ファイルがそろっていません」の 1 行）と読まなかった file の数は移す前と同じ
        assert_eq!(first.tidy_failure, None, "{non_ascii}");
        assert_eq!(
            statuses(&selected),
            [DailyReportSdCandidateStatus::Incomplete],
            "{non_ascii}"
        );
        assert_eq!(statuses(&first), statuses(&selected), "{non_ascii}");
        assert_eq!(selected.skipped_unknown_count, kept.len() as i64);
        assert_eq!(first.skipped_unknown_count, selected.skipped_unknown_count);
        // (d) 読み直しても tree と候補が変わらない
        for _ in 0..2 {
            let again = scan_auto(&conn, &root, day("2026-03-25"), Some(&app)).scan;
            assert_eq!(again.tidy_failure, None, "{non_ascii}");
            assert_eq!(status_of(&again), status_of(&first), "{non_ascii}");
            assert_eq!(again.skipped_unknown_count, first.skipped_unknown_count);
            assert_eq!(sd_tree(&root), after, "{non_ascii}");
        }
    }
}

#[test]
fn test_req401_scan_selected_does_not_touch_tree() {
    // REQ-401 / AC5 / BIZ-08-D11 手順 2a: Selected の scan は SD の tree を変えず、tidy_failure は None
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let before = sd_tree(&root);
    let result = scan::scan_with_roots(
        &conn,
        DailyReportSdSelection::Selected(root.path.clone()),
        day("2026-03-25"),
        Some(&dir.path().join("app")),
        || panic!("呼ばない"),
    )
    .unwrap();
    assert_eq!(result.scan.tidy_failure, None);
    assert_eq!(sd_tree(&root), before);
    assert!(copies_under(&dir.path().join("app")).is_empty());
}

#[test]
fn test_req401_scan_without_app_data_dir_skips_tidy() {
    // REQ-401 / AC4 / BIZ-08-D11 手順 2a: Auto で app_data_dir が None なら SD の tree を変えず Other。候補は返る
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    imported_group_on_sd(&mut conn, dir.path(), &root);
    let before = sd_tree(&root);
    let result = scan_auto(&conn, &root, day("2026-03-25"), None);
    assert_eq!(result.scan.tidy_failure, Some(RegisterSdTidyFailure::Other));
    assert_eq!(sd_tree(&root), before);
    assert_eq!(
        status_of(&result.scan),
        vec![(
            "Z001_21 .CSV".to_string(),
            DailyReportSdCandidateStatus::Imported
        )]
    );
}

/// 37 BIZ-08-D2a・§37.9 手順 5 から転記した期待の文（production の定数を import しない）
const INVALID_Z002_AMOUNT_MESSAGE: &str =
    "Z002の金額列を変換できません。この日の日報は読めません。管理者に知らせてください。";

/// Z002 の現金の金額が区切りの崩れた `1,23` の束（D-158 で invalid_number）
fn malformed_amount_bundle(date: &str) -> Vec<DailyReportInputFile> {
    vec![z001(date), z002_with_cash_amount(date, "1,23"), z005(date)]
}

fn parse_failed_summary(conn: &crate::db::DbConnection) -> String {
    conn.query_row(
        "SELECT summary FROM operation_logs WHERE operation_type = 'daily_report_parse_failed'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn test_daily_report_req401_invalid_number_names_column_without_raw_value() {
    // REQ-401 / BIZ-08-D2a / D-158: 形の誤りは帳票と列を名指して管理者に知らせるよう伝え、値・行番号を出さない。
    // 上限の越えが一緒なら上限の越えの列だけを名指す
    let (_dir, conn) = setup_test_db();
    match parse_and_validate_daily_report(&conn, malformed_amount_bundle("2026-03-21")) {
        Err(BizError::ImportError(message)) => {
            assert_eq!(message, INVALID_Z002_AMOUNT_MESSAGE);
            for leaked in ["1,23", "9", "Z002_260321", "行"] {
                assert!(!message.contains(leaked), "{leaked} in {message}");
            }
        }
        other => panic!("expected invalid-number import error, got {other:?}"),
    }
    assert_eq!(parse_failed_summary(&conn), INVALID_Z002_AMOUNT_MESSAGE);

    let (_dir, conn) = setup_test_db();
    let result = parse_and_validate_daily_report(
        &conn,
        vec![
            z001_with_lines(
                "2026-03-21",
                &[
                    ("101", "総売", "8", "10000000000"),
                    ("201", "純売", "7", "11000"),
                ],
            ),
            z002_with_cash_amount("2026-03-21", "1,23"),
            z005("2026-03-21"),
        ],
    );
    match result {
        Err(BizError::ImportError(message)) => assert_eq!(
            message,
            "Z001の金額列の値が大きすぎます。この日の日報は読めません。管理者に知らせてください。"
        ),
        other => panic!("expected over-limit import error, got {other:?}"),
    }
}

#[test]
fn test_daily_report_req401_invalid_number_same_column_named_once() {
    // REQ-401 / BIZ-08-D2a / D-158: 同じ列の数の誤りが 2 行あっても、列の文は重複を除いて 1 回だけ出す
    let (_dir, conn) = setup_test_db();
    let date = "2026-03-21";
    let z002_two_bad_amounts = source_file(
        "Z002_260321.CSV",
        &format!(
            "{}\"01\",\"現金\",\"7\",\"1,23\"\r\n\"03\",\"クレジット\",\"1\",\"1,23\"\r\n",
            daily_report_preamble(date)
        ),
    );
    match parse_and_validate_daily_report(&conn, vec![z001(date), z002_two_bad_amounts, z005(date)])
    {
        Err(BizError::ImportError(message)) => assert_eq!(message, INVALID_Z002_AMOUNT_MESSAGE),
        other => panic!("expected invalid-number import error, got {other:?}"),
    }
}

#[test]
fn test_daily_report_req401_rolled_back_lenient_import_rereads_as_invalid_number() {
    // REQ-401 / D-158 / pos-tables §12b: 旧い緩い規則で取り込んだ束（合成の completed の行で再現）は
    // 取り消せて、取消の後の同じ束の読み直しは数の規則で止まる（互換の限界。緩い受理は戻さない）
    let (_dir, mut conn) = setup_test_db();
    let files = malformed_amount_bundle("2026-03-21");
    let parsed = crate::io::daily_report_parser::parse_daily_report_bundle(
        files
            .iter()
            .map(
                |file| crate::io::daily_report_parser::DailyReportSourceFile {
                    filename: file.filename.clone(),
                    bytes: file.bytes.clone(),
                },
            )
            .collect(),
    );
    let id = sales_repo::insert_daily_report_import(
        &conn,
        &sales_repo::NewDailyReportImport {
            report_date: "2026-03-21".to_string(),
            source_adapter: "casio_sr_s4000".to_string(),
            bundle_hash: parse::build_bundle_hash(&parsed.source_files),
            source_files_json: "[]".to_string(),
            gross_amount: Some(12000),
            net_amount: Some(11000),
            status: "completed".to_string(),
            note: None,
            settlement_no: Some(1),
        },
    )
    .unwrap();
    let rows = list_all(&conn);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id, rows[0].status.as_str()), (id, "completed"));

    rollback_daily_report_import(&mut conn, id).unwrap();
    assert_eq!(list_all(&conn)[0].status, "rolled_back");

    match parse_and_validate_daily_report(&conn, files) {
        Err(BizError::ImportError(message)) => assert_eq!(message, INVALID_Z002_AMOUNT_MESSAGE),
        other => panic!("expected invalid-number import error after rollback, got {other:?}"),
    }
}

#[test]
fn test_req401_scan_number_error_unreadable_names_column() {
    // REQ-401 / §37.9 手順 5 / D-127: 数の列の誤りで読めない束だけ、帳票・列を名指して管理者に知らせる文を持つ。
    // 形の外れ・数でない誤り・別の精算の混在の束は理由を持たない
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let malformed = with_settlements(malformed_amount_bundle("2026-03-21"), "0005");
    let mut bom = bundle("2026-03-22", "0006", "12000");
    bom[2].bytes = [b"\xEF\xBB\xBF".as_slice(), &bom[2].bytes].concat();
    let format_error = with_settlements(
        vec![
            z001_with_three_column_row("2026-03-23"),
            z002("2026-03-23"),
            z005("2026-03-23"),
        ],
        "0007",
    );
    let mismatch = vec![
        with_settlement(z001("2026-03-24"), "0008"),
        with_settlement(z002_with_cash_amount("2026-03-24", "1,23"), "0009"),
        with_settlement(z005("2026-03-24"), "0008"),
    ];
    put_bundle(&root, "XZ\\2026\\03", "21 .CSV", &malformed);
    put_bundle(&root, "XZ\\2026\\03", "22 .CSV", &bom);
    put_bundle(&root, "XZ\\2026\\03", "23 .CSV", &format_error);
    put_bundle(&root, "XZ\\2026\\03", "24 .CSV", &mismatch);

    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    let rows: Vec<(&str, DailyReportSdCandidateStatus, Option<&str>)> = result
        .scan
        .candidates
        .iter()
        .map(|candidate| {
            (
                candidate.source_filenames[0].as_str(),
                candidate.status,
                candidate.unreadable_reason.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Z001_24 .CSV",
                DailyReportSdCandidateStatus::Unreadable,
                None
            ),
            (
                "Z001_23 .CSV",
                DailyReportSdCandidateStatus::Unreadable,
                None
            ),
            (
                "Z001_22 .CSV",
                DailyReportSdCandidateStatus::Unreadable,
                None
            ),
            (
                "Z001_21 .CSV",
                DailyReportSdCandidateStatus::Unreadable,
                Some(INVALID_Z002_AMOUNT_MESSAGE)
            ),
        ]
    );
    let reason = rows[3].2.unwrap();
    for leaked in ["1,23", "Z002_21", ".CSV"] {
        assert!(!reason.contains(leaked), "{leaked} in {reason}");
    }
    assert!(result.snapshot.files_by_candidate.is_empty());
}

// -----------------------------------------------------------------------
// BIZ-08-D9: EJ の記録の取込み（37 §37.11、Test Plan E1〜E10）。EJ は合成だけ（TD-296）
// -----------------------------------------------------------------------

use crate::io::ej_parser::synthetic::{
    file as ej_bytes, header as ej_header, item as ej_item, qty as ej_qty, totals as ej_totals,
    NAME_A, NAME_B,
};

use crate::db::ej_repo::EjNumberGap;

const EJ_AT: &str = "2030-01-02 10:15";

/// 合成の取引の記録（明細 2 行、合計 500 円。first で 1 行目の金額を変えると文が変わる）
fn ej_sale_with(at: &str, number: &str, first: i64) -> Vec<String> {
    [
        ej_header("", at, number),
        vec![ej_item(NAME_A, first), ej_item(NAME_B, 500 - first)],
        ej_totals(2, 500),
    ]
    .concat()
}

fn ej_sale(number: &str) -> Vec<String> {
    ej_sale_with(EJ_AT, number, 120)
}

fn ej_lines(numbers: &[&str]) -> Vec<String> {
    numbers.iter().flat_map(|number| ej_sale(number)).collect()
}

fn ej_file(filename: &str, sd_relative_path: Option<&str>, bytes: Vec<u8>) -> EjSourceFile {
    EjSourceFile {
        filename: filename.to_string(),
        sd_relative_path: sd_relative_path.map(str::to_string),
        bytes,
    }
}

fn ej_saved(conn: &crate::db::DbConnection) -> Vec<(String, String)> {
    conn.prepare("SELECT record_no, body_text FROM ej_records ORDER BY record_no")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn ej_numbers(conn: &crate::db::DbConnection) -> Vec<String> {
    ej_saved(conn).into_iter().map(|(no, _)| no).collect()
}

#[test]
fn test_req401_ej_shape_and_date_outliers_are_unreadable() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 1（Test Plan E1）: LF・BOM・暦に無い日時の file は名前だけ返し、1 件も入れない
    let (dir, mut conn) = setup_test_db();
    let good = ej_bytes(&ej_lines(&["000101", "000102"]));
    // CR を全部外して LF だけにする（CP932 の 2 byte 目に CR は無い）
    let lf: Vec<u8> = good.iter().copied().filter(|byte| *byte != b'\r').collect();
    let bom = [b"\xEF\xBB\xBF".as_slice(), &good].concat();
    let bad_date = ej_bytes(
        &[
            ej_sale("000103"),
            ej_sale_with("2026-02-30 12:00", "000104", 120),
        ]
        .concat(),
    );
    let files = vec![
        ej_file("EJ300102_0001.TXT", None, lf),
        ej_file("EJ300102_0002.TXT", None, bom),
        ej_file("EJ300102_0003.TXT", None, bad_date),
    ];
    let plan = plan_ej_records(&conn, &files).unwrap();
    assert_eq!(
        plan.unreadable_files,
        [
            "EJ300102_0001.TXT",
            "EJ300102_0002.TXT",
            "EJ300102_0003.TXT"
        ]
    );
    assert!(plan.new_records.is_empty());
    let result = import_ej_records(&mut conn, files, dir.path()).unwrap();
    assert_eq!(result.inserted_count, 0);
    assert_eq!(result.unreadable_files.len(), 3);
    assert!(ej_saved(&conn).is_empty());
}

#[test]
fn test_req401_ej_last_record_held_by_name_rule() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 2（Test Plan E2・E3）: 連番の無い名前は出所に依らず最後を保留、
    // 連番つきは最後まで入り、最終改行の無い file の最後は保留
    let lines = ej_lines(&["000101", "000102"]);
    for file in [
        ej_file("EJ300102.TXT", Some("XZ\\EJ300102.TXT"), ej_bytes(&lines)),
        ej_file("EJ300102.TXT", None, ej_bytes(&lines)),
        ej_file("ej300102.txt", None, ej_bytes(&lines)),
    ] {
        let (dir, mut conn) = setup_test_db();
        let result = import_ej_records(&mut conn, vec![file], dir.path()).unwrap();
        assert_eq!((result.inserted_count, result.held_count), (1, 1));
        assert_eq!(ej_numbers(&conn), ["000101"]);
    }
    let (dir, mut conn) = setup_test_db();
    let fixed = ej_file("EJ300102_0001.TXT", None, ej_bytes(&lines));
    let result = import_ej_records(&mut conn, vec![fixed], dir.path()).unwrap();
    assert_eq!((result.inserted_count, result.held_count), (2, 0));

    let (dir, mut conn) = setup_test_db();
    let mut cut = ej_bytes(&lines);
    cut.truncate(cut.len() - 2);
    let result = import_ej_records(
        &mut conn,
        vec![ej_file("EJ300102_0002.TXT", None, cut)],
        dir.path(),
    )
    .unwrap();
    assert_eq!((result.inserted_count, result.held_count), (1, 1));
    assert!(result.unreadable_files.is_empty());
}

#[test]
fn test_req401_ej_conflicts_keep_saved_and_store_nothing() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 3 (a)・(d)（Test Plan E4・E5）
    // 2 file の同じ鍵の別の文 → saved false、どちらも入らない
    let (dir, mut conn) = setup_test_db();
    let result = import_ej_records(
        &mut conn,
        vec![
            ej_file("EJ300102_0001.TXT", None, ej_bytes(&ej_sale("000101"))),
            ej_file(
                "EJ300103_0001.TXT",
                None,
                ej_bytes(&ej_sale_with(EJ_AT, "000101", 220)),
            ),
        ],
        dir.path(),
    )
    .unwrap();
    assert_eq!(result.conflict_count, 1);
    assert_eq!(
        result.conflicts,
        vec![EjConflict {
            machine_prefix: "0001".to_string(),
            record_no: "000101".to_string(),
            saved: false
        }]
    );
    assert!(ej_saved(&conn).is_empty());

    // 保存済みと別の文 → saved true、保存済みを上書きしない
    let (dir, mut conn) = setup_test_db();
    let first = ej_file("EJ300102_0001.TXT", None, ej_bytes(&ej_sale("000101")));
    import_ej_records(&mut conn, vec![first], dir.path()).unwrap();
    let before = ej_saved(&conn);
    let result = import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0002.TXT",
            None,
            ej_bytes(&ej_sale_with(EJ_AT, "000101", 220)),
        )],
        dir.path(),
    )
    .unwrap();
    assert_eq!((result.conflict_count, result.inserted_count), (1, 0));
    assert!(result.conflicts[0].saved);
    assert_eq!(ej_saved(&conn), before);

    // 1 file に同じ鍵 2 回（文が同じでも）→ conflict、入らない
    let (dir, mut conn) = setup_test_db();
    let result = import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            None,
            ej_bytes(&ej_lines(&["000101", "000101"])),
        )],
        dir.path(),
    )
    .unwrap();
    assert_eq!((result.conflict_count, result.inserted_count), (1, 0));

    // 保留だけで保存済みと違う → (d)。conflict にしない
    let (dir, mut conn) = setup_test_db();
    import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            None,
            ej_bytes(&ej_lines(&["000101", "000102"])),
        )],
        dir.path(),
    )
    .unwrap();
    let growing = [ej_sale("000101"), ej_sale_with(EJ_AT, "000102", 220)].concat();
    let result = import_ej_records(
        &mut conn,
        vec![ej_file("EJ300102.TXT", None, ej_bytes(&growing))],
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        (
            result.conflict_count,
            result.held_count,
            result.already_count
        ),
        (0, 1, 1)
    );
}

#[test]
fn test_req401_ej_held_record_enters_when_file_grows() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 3 (b)〜(d)（Test Plan E6）: 1 回目は保留、伸びた 2 回目に (c)、3 回目は (b)
    let (dir, mut conn) = setup_test_db();
    let read = |conn: &mut crate::db::DbConnection, numbers: &[&str]| {
        import_ej_records(
            conn,
            vec![ej_file(
                "EJ300102.TXT",
                Some("XZ\\EJ300102.TXT"),
                ej_bytes(&ej_lines(numbers)),
            )],
            &dir.path().join("app"),
        )
        .unwrap()
    };
    let first = read(&mut conn, &["000101", "000102"]);
    assert_eq!((first.inserted_count, first.held_count), (1, 1));
    let second = read(&mut conn, &["000101", "000102", "000103"]);
    assert_eq!(
        (
            second.inserted_count,
            second.already_count,
            second.held_count
        ),
        (1, 1, 1)
    );
    assert_eq!(ej_numbers(&conn), ["000101", "000102"]);
    let third = read(&mut conn, &["000101", "000102", "000103"]);
    assert_eq!(
        (third.inserted_count, third.already_count, third.held_count),
        (0, 2, 1)
    );
}

#[test]
fn test_req401_ej_copy_failure_inserts_nothing() {
    // REQ-401 / BIZ-08-D5・D9 §37.11 手順 4（Test Plan E7）: 写しを書けなければ DB を変えない
    let (dir, mut conn) = setup_test_db();
    let app = dir.path().join("app-as-file");
    std::fs::write(&app, b"x").unwrap();
    let result = import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            Some("XZ_BKUP\\EJ300102_0001.TXT"),
            ej_bytes(&ej_lines(&["000101"])),
        )],
        &app,
    );
    assert!(matches!(result, Err(BizError::SourceCopyFailed(_))));
    assert!(ej_saved(&conn).is_empty());
    // 写しが書ければ同じ file が入り、写しは SD の相対 path の下
    let app = dir.path().join("app");
    import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            Some("XZ_BKUP\\EJ300102_0001.TXT"),
            ej_bytes(&ej_lines(&["000101"])),
        )],
        &app,
    )
    .unwrap();
    assert_eq!(
        copies_under(&app),
        ["pos-sources/casio-sr-s4000/sd/XZ_BKUP/EJ300102_0001.TXT"]
    );
}

#[test]
fn test_req401_ej_second_insert_failure_keeps_nothing() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 4（Final round 1 #7）: 2 件目の INSERT だけが失敗しても 1 件目も残らない（1 つの TX）
    let (dir, mut conn) = setup_test_db();
    conn.execute_batch(
        "CREATE TRIGGER reject_second BEFORE INSERT ON ej_records WHEN NEW.record_no = '000102'
         BEGIN SELECT RAISE(ABORT, 'synthetic'); END;",
    )
    .unwrap();
    let result = import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            None,
            ej_bytes(&ej_lines(&["000101", "000102"])),
        )],
        dir.path(),
    );
    assert!(
        matches!(result, Err(BizError::DatabaseError(_))),
        "{result:?}"
    );
    assert!(ej_saved(&conn).is_empty());
}

fn e8_file() -> EjSourceFile {
    ej_file("EJ300102_0001.TXT", None, ej_bytes(&ej_lines(&["000101"])))
}

/// E8 の差込み: plan の後・TX の中の照合の前に同じ記録を入れる
fn e8_insert_same_record(conn: &crate::db::DbConnection) {
    let plan = plan_ej_records(conn, &[e8_file()]).unwrap();
    crate::db::ej_repo::insert_ej_record(conn, &plan.new_records[0], "2030-01-02T10:20:00")
        .unwrap();
}

#[test]
fn test_req401_ej_rechecks_saved_texts_in_tx() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 4（Test Plan E8）: plan の後に入った同じ記録は TX の中で (b) になる
    let (dir, mut conn) = setup_test_db();
    let _hook = ej::hook::arm(e8_insert_same_record);
    let result = import_ej_records(&mut conn, vec![e8_file()], dir.path()).unwrap();
    assert_eq!((result.inserted_count, result.already_count), (0, 1));
    assert_eq!(ej_numbers(&conn), ["000101"]);
}

#[test]
fn test_req401_ej_gaps_and_log_without_numbers() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 5（Test Plan E9）: 欠けは区間、ej_import のログは件数だけ
    let (dir, mut conn) = setup_test_db();
    let result = import_ej_records(
        &mut conn,
        vec![ej_file(
            "EJ300102_0001.TXT",
            None,
            ej_bytes(&ej_lines(&["000101", "000102", "000105"])),
        )],
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        result.gaps,
        vec![EjNumberGap {
            machine_prefix: "0001".to_string(),
            from_no: "000103".to_string(),
            to_no: "000104".to_string(),
        }]
    );
    let (summary, detail): (String, String) = conn
        .query_row(
            "SELECT summary, detail_json FROM operation_logs WHERE operation_type = 'ej_import'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(detail.contains("\"inserted_count\":3"), "{detail}");
    for text in [&summary, &detail] {
        for forbidden in ["000101", "000105", NAME_A, "EJ300102"] {
            assert!(!text.contains(forbidden), "{text}");
        }
    }
}

#[test]
fn test_req401_ej_saved_body_text_matches_expected_exactly() {
    // REQ-401 / BIZ-08-D9 §37.11 手順 2（Test Plan E10）: 見出し 2 行・行末の空白・"\n" のつなぎを保った文と、
    // 同じ行の mode・kind・total_amount。数量の行は 24 バイトまで右が空白なので、本文の行の行末の空白も見る
    let (dir, mut conn) = setup_test_db();
    let lines = [
        ej_header("", EJ_AT, "000101"),
        vec![ej_qty(2, "60"), ej_item(NAME_A, 120), ej_item(NAME_B, 380)],
        ej_totals(3, 500),
    ]
    .concat();
    import_ej_records(
        &mut conn,
        vec![ej_file("EJ300102_0001.TXT", None, ej_bytes(&lines))],
        dir.path(),
    )
    .unwrap();
    let expected = [
        "     2030-01-02 10:15   ".to_string(),
        format!("{}0001-000101", " ".repeat(13)),
        format!("  2 点   @60{}", " ".repeat(12)),
        format!("ｺﾞｳｾｲｱﾒ{}\\120", " ".repeat(13)),
        format!("ｶｸｳｸｯｷｰ{}\\380", " ".repeat(13)),
        "-".repeat(24),
        format!("{}3 点", " ".repeat(20)),
        format!("対象計{}\\500", " ".repeat(14)),
        format!("内税{}\\45", " ".repeat(17)),
        format!("合  計{}￥５００", " ".repeat(10)),
        format!("お預り{}￥１，０００", " ".repeat(6)),
        format!("お  釣{}￥５００", " ".repeat(10)),
    ]
    .join("\n");
    let row: (String, String, String, Option<i64>) = conn
        .query_row(
            "SELECT body_text, mode, kind, total_amount FROM ej_records",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(row.0, expected);
    assert_eq!(
        (row.1.as_str(), row.2.as_str(), row.3),
        ("normal", "sale", Some(500))
    );
}

// -----------------------------------------------------------------------
// BIZ-08-D7: SD の締めの一括取込みと scan の EJ（37 §37.10、Test Plan B1〜B5・C1〜C3）
// -----------------------------------------------------------------------

fn snapshot_of(
    bundles: Vec<(&str, Vec<DailyReportInputFile>)>,
    ej_files: Vec<SdSourceFile>,
) -> DailyReportSdScanSnapshot {
    DailyReportSdScanSnapshot {
        created_at: Instant::now(),
        files_by_candidate: bundles
            .into_iter()
            .map(|(key, files)| (key.to_string(), files))
            .collect(),
        ej_files,
        ej_unreadable_files: Vec::new(),
        z004_files: Vec::new(),
        z004_unreadable_files: Vec::new(),
        z004_target_hashes: Default::default(),
        z004_rows_by_hash: Default::default(),
        z004_unresolved: Vec::new(),
        committed_z004_hashes: Default::default(),
    }
}

/// 手で組んだ snapshot の、読取りの時の Z004 の対象・行・選ぶ行を、今の DB で scan と同じ `scan_z004` から埋める
/// （読取りの直後に押したのと同じ。DB を読めないときはそのまま返し、一括の DB の失敗を確かめられるようにする）
fn as_scanned(
    conn: &crate::db::DbConnection,
    mut snapshot: DailyReportSdScanSnapshot,
) -> DailyReportSdScanSnapshot {
    if let Ok(scanned) = super::bulk::scan_z004(conn, &snapshot.z004_files) {
        snapshot.z004_target_hashes = scanned.target_hashes;
        snapshot.z004_rows_by_hash = scanned.rows_by_hash;
        snapshot.z004_unresolved = scanned.unresolved;
    }
    snapshot
}

/// 読取りの直後に、回答なしで「まとめて取り込む」を押す
fn bulk(
    conn: &mut crate::db::DbConnection,
    snapshot: &DailyReportSdScanSnapshot,
    app_data_dir: &std::path::Path,
    today: chrono::NaiveDate,
) -> Result<RegisterSdBulkResult, BizError> {
    let snapshot = as_scanned(conn, snapshot.clone());
    commit_register_sd_bulk_import(conn, &snapshot, &[], app_data_dir, today)
}

/// 一括の今日（32 の知らせ。どの fixture の精算日より後）
fn bulk_today() -> chrono::NaiveDate {
    day("2099-12-31")
}

/// 項目ごとの (日報の対象日〈Z004 は精算日か file 名、EJ は "EJ"〉, outcome の種類)
fn bulk_outline(result: &RegisterSdBulkResult) -> Vec<(String, &'static str)> {
    result
        .items
        .iter()
        .map(|item| {
            let source = match &item.source {
                RegisterSdBulkSource::DailyReport { report_date, .. } => {
                    report_date.clone().unwrap_or_else(|| "?".to_string())
                }
                RegisterSdBulkSource::Z004 {
                    sd_relative_path,
                    settlement_date,
                } => settlement_date
                    .clone()
                    .unwrap_or_else(|| scan::last_element(sd_relative_path).to_string()),
                RegisterSdBulkSource::Ej => "EJ".to_string(),
            };
            let outcome = match &item.outcome {
                RegisterSdBulkOutcome::ImportedDailyReport(_) => "imported",
                RegisterSdBulkOutcome::ImportedZ004(_) => "imported_z004",
                RegisterSdBulkOutcome::ImportedEj(_) => "imported_ej",
                RegisterSdBulkOutcome::Skipped { .. } => "skipped",
                RegisterSdBulkOutcome::NeedsIndividualConfirmation => "confirm",
                RegisterSdBulkOutcome::Failed(_) => "failed",
                RegisterSdBulkOutcome::NotAttempted => "not_attempted",
            };
            (source, outcome)
        })
        .collect()
}

fn sd_ej(relative: &str, numbers: &[&str]) -> SdSourceFile {
    SdSourceFile {
        sd_relative_path: relative.to_string(),
        bytes: ej_bytes(&ej_lines(numbers)),
    }
}

#[test]
fn test_req401_bulk_imports_bundles_oldest_settlement_first() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 (a)（Test Plan B1）: 前の日・精算 5・精算 6 の順。parse の失敗は先頭で Skipped
    let (dir, mut conn) = setup_test_db();
    let snapshot = snapshot_of(
        vec![
            (
                "six",
                as_sd_files(
                    bundle("2026-03-21", "0006", "13000"),
                    "XZ\\2026\\03",
                    "21B.CSV",
                ),
            ),
            (
                "five",
                as_sd_files(
                    bundle("2026-03-21", "0005", "12000"),
                    "XZ\\2026\\03",
                    "21A.CSV",
                ),
            ),
            (
                "prev",
                as_sd_files(
                    bundle("2026-03-20", "0004", "11000"),
                    "XZ\\2026\\03",
                    "20 .CSV",
                ),
            ),
            (
                "bad",
                as_sd_files(
                    vec![
                        z001_with_three_column_row("2026-03-21"),
                        z002("2026-03-21"),
                        z005("2026-03-21"),
                    ],
                    "XZ\\2026\\03",
                    "21C.CSV",
                ),
            ),
        ],
        Vec::new(),
    );
    let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-21".to_string(), "skipped"),
            ("2026-03-20".to_string(), "imported"),
            ("2026-03-21".to_string(), "imported"),
            ("2026-03-21".to_string(), "imported"),
        ]
    );
    let settlements: Vec<Option<i64>> = conn
        .prepare("SELECT settlement_no FROM daily_report_imports ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(settlements, [Some(4), Some(5), Some(6)]);
}

#[test]
fn test_req401_bulk_same_settlement_prefers_xz_every_time() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 の「同じ鍵の順」（Test Plan B2）: XZ と XZ_BKUP の同じ精算の別 bytes は
    // 実行ごとに変わらず XZ が入り、XZ_BKUP は D4 で Skipped
    for _ in 0..100 {
        let (dir, mut conn) = setup_test_db();
        let snapshot = snapshot_of(
            vec![
                (
                    "a-backup",
                    as_sd_files(
                        bundle("2026-03-21", "0005", "12001"),
                        "XZ_BKUP\\2026\\03",
                        "21 _0001.CSV",
                    ),
                ),
                (
                    "z-sales",
                    as_sd_files(
                        bundle("2026-03-21", "0005", "12000"),
                        "XZ\\2026\\03",
                        "21 .CSV",
                    ),
                ),
            ],
            Vec::new(),
        );
        let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
        let keys: Vec<&str> = result
            .items
            .iter()
            .map(|item| match &item.source {
                RegisterSdBulkSource::DailyReport { candidate_key, .. } => candidate_key.as_str(),
                RegisterSdBulkSource::Z004 { .. } | RegisterSdBulkSource::Ej => "other",
            })
            .collect();
        assert_eq!(keys, ["z-sales", "a-backup"]);
        assert!(matches!(
            &result.items[1].outcome,
            RegisterSdBulkOutcome::Skipped { message } if message == D4_TEXT
        ));
    }
}

#[test]
fn test_req401_bulk_lowercase_xz_is_the_sales_folder() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 の「同じ鍵の順」（Final round 1 #1）: IO-09 は小文字の `xz` も売上の folder と
    // して受けるので、`xz` と `XZ_BKUP` の同じ精算の別 bytes は `xz` の側が入る
    let (dir, mut conn) = setup_test_db();
    let snapshot = snapshot_of(
        vec![
            (
                "a-backup",
                as_sd_files(
                    bundle("2026-03-21", "0005", "12001"),
                    "XZ_BKUP\\2026\\03",
                    "21 _0001.CSV",
                ),
            ),
            (
                "z-sales",
                as_sd_files(
                    bundle("2026-03-21", "0005", "12000"),
                    "xz\\2026\\03",
                    "21 .CSV",
                ),
            ),
        ],
        Vec::new(),
    );
    let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
    let RegisterSdBulkSource::DailyReport { candidate_key, .. } = &result.items[0].source else {
        panic!("{:?}", result.items[0].source);
    };
    assert_eq!(candidate_key, "z-sales");
    assert!(matches!(
        &result.items[0].outcome,
        RegisterSdBulkOutcome::ImportedDailyReport(imported) if imported.gross_amount == Some(12000)
    ));
    assert!(matches!(
        &result.items[1].outcome,
        RegisterSdBulkOutcome::Skipped { message } if message == D4_TEXT
    ));
}

#[test]
fn test_req401_bulk_business_rejection_continues() {
    // REQ-401 / BIZ-08-D7（Test Plan B3）: D4 で拒まれた束の後の束と EJ も入る
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle("2026-03-21", "0005", "12000"),
        false,
    );
    let snapshot = snapshot_of(
        vec![
            (
                "d4",
                as_sd_files(
                    bundle("2026-03-21", "0005", "12001"),
                    "XZ\\2026\\03",
                    "21 .CSV",
                ),
            ),
            (
                "next",
                as_sd_files(
                    bundle("2026-03-22", "0006", "13000"),
                    "XZ\\2026\\03",
                    "22 .CSV",
                ),
            ),
        ],
        vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])],
    );
    let app = dir.path().join("app");
    let result = bulk(&mut conn, &snapshot, &app, bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-21".to_string(), "skipped"),
            ("2026-03-22".to_string(), "imported"),
            ("EJ".to_string(), "imported_ej"),
        ]
    );
    assert_eq!(ej_numbers(&conn), ["000101"]);
}

#[test]
fn test_req401_bulk_stops_at_commit_stage_failure() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 2・5（Test Plan B4）: 2 つ目の束の写しの失敗で止まり、後と EJ は NotAttempted、
    // 1 つ目は残る
    let (dir, mut conn) = setup_test_db();
    let app = dir.path().join("app");
    // 2 つ目の束の写しの folder の位置に file を置いて、写しを失敗させる
    let blocked = app.join("pos-sources/casio-sr-s4000/sd/XZ/2026/04");
    std::fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    std::fs::write(&blocked, b"x").unwrap();
    let snapshot = snapshot_of(
        vec![
            (
                "first",
                as_sd_files(
                    bundle("2026-03-31", "0005", "12000"),
                    "XZ\\2026\\03",
                    "31 .CSV",
                ),
            ),
            (
                "second",
                as_sd_files(
                    bundle("2026-04-01", "0006", "13000"),
                    "XZ\\2026\\04",
                    "01 .CSV",
                ),
            ),
            (
                "third",
                as_sd_files(
                    bundle("2026-04-02", "0007", "14000"),
                    "XZ\\2026\\03",
                    "02 .CSV",
                ),
            ),
        ],
        vec![sd_ej("XZ_BKUP\\EJ260402_0001.TXT", &["000101"])],
    );
    let result = bulk(&mut conn, &snapshot, &app, bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-31".to_string(), "imported"),
            ("2026-04-01".to_string(), "failed"),
            ("2026-04-02".to_string(), "not_attempted"),
            ("EJ".to_string(), "not_attempted"),
        ]
    );
    assert!(matches!(
        result.items[1].outcome,
        RegisterSdBulkOutcome::Failed(BizError::SourceCopyFailed(_))
    ));
    assert_eq!(count_rows(&conn, "daily_report_imports"), 1);
    assert!(ej_saved(&conn).is_empty());
}

#[test]
fn test_req401_bulk_needs_individual_confirmation_for_null_settlement_day() {
    // REQ-401 / BIZ-08-D8（Test Plan B5）: 精算回数の無い取込みのある日の束は入れず、1 件ずつの確認へ
    let (dir, mut conn) = setup_test_db();
    import(
        &mut conn,
        dir.path(),
        bundle_without_settlement("2026-03-21"),
        false,
    );
    let snapshot = snapshot_of(
        vec![(
            "k",
            as_sd_files(
                bundle("2026-03-21", "0006", "13000"),
                "XZ\\2026\\03",
                "21 .CSV",
            ),
        )],
        Vec::new(),
    );
    let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [("2026-03-21".to_string(), "confirm")]
    );
    assert_eq!(count_rows(&conn, "daily_report_imports"), 1);
}

#[test]
fn test_req401_bulk_ej_log_counts_scan_unreadable_files() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 4・BIZ-08-D9 §37.11 手順 5（Final round 1 #6）: scan で読めなかった EJ も、
    // 結果と同じ数で `ej_import` の操作ログの unreadable_file_count に入る
    let (dir, mut conn) = setup_test_db();
    let mut snapshot = snapshot_of(
        Vec::new(),
        vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])],
    );
    snapshot.ej_unreadable_files = vec!["EJ260320_0001.TXT".to_string()];
    let result = bulk(&mut conn, &snapshot, &dir.path().join("app"), bulk_today()).unwrap();
    let RegisterSdBulkOutcome::ImportedEj(ej) = &result.items[0].outcome else {
        panic!("{:?}", result.items[0].outcome);
    };
    assert_eq!(ej.unreadable_files, ["EJ260320_0001.TXT"]);
    let detail: String = conn
        .query_row(
            "SELECT detail_json FROM operation_logs WHERE operation_type = 'ej_import'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(detail.contains("\"unreadable_file_count\":1"), "{detail}");
}

#[test]
fn test_req401_scan_reads_ej_and_names_unreadable_files() {
    // REQ-401 / 37 §37.10 の「§37.9 に足すもの」(A)（Test Plan C1・C3）: TooLarge の EJ は名前と数 1、
    // 数は plan_ej_records と同じ（新しい控えに保留を足さない）
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_sd(
        &root,
        "XZ\\EJ260321.TXT",
        &ej_bytes(&ej_lines(&["000101", "000102", "000103"])),
    );
    put_sd(
        &root,
        "XZ_BKUP\\EJ260320_0001.TXT",
        &vec![b' '; constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1],
    );
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(result.snapshot.ej_unreadable_files, ["EJ260320_0001.TXT"]);
    assert_eq!(result.snapshot.ej_files.len(), 1);
    let plan = plan_ej_records(
        &conn,
        &[ej_file(
            "EJ260321.TXT",
            Some("XZ\\EJ260321.TXT"),
            result.snapshot.ej_files[0].bytes.clone(),
        )],
    )
    .unwrap();
    assert_eq!(
        result.scan.ej,
        Some(RegisterSdEjSummary {
            new_count: plan.new_records.len() as i64,
            held_count: plan.held_count,
            conflict_count: 0,
            unreadable_file_count: 1,
        })
    );
    assert_eq!((plan.new_records.len(), plan.held_count), (2, 1));
}

#[test]
fn test_req401_scan_without_ej_has_no_ej_item() {
    // REQ-401 / 37 §37.10 手順 1 (c)（Test Plan C2）: EJ の無い SD は ej が None で、一括の結果に EJ の項目が無い
    let (dir, mut conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    put_bundle(
        &root,
        "XZ\\2026\\03",
        "21 .CSV",
        &bundle("2026-03-21", "0005", "12000"),
    );
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(result.scan.ej, None);
    let bulk = bulk(
        &mut conn,
        &result.snapshot,
        &dir.path().join("app"),
        bulk_today(),
    )
    .unwrap();
    assert_eq!(
        bulk_outline(&bulk),
        [("2026-03-21".to_string(), "imported")]
    );
}

// -----------------------------------------------------------------------
// BIZ-08 §37.9 手順 10: 窓の中の Z004 を PLU の占有の照合のために読む（D-117 (3)）
// -----------------------------------------------------------------------

#[test]
fn test_scan_register_sd_req907_collects_window_z004_bytes() {
    // REQ-907・REQ-401 / 37 §37.9 手順 10・§37.10 の「§37.9 に足すもの」(B)（Test Plan Z4）: 窓の中の XZ と XZ_BKUP の
    // Z004 だけを、形の検査（IO-09-D4）を通った分だけ相対 path つきで z004_files に入れ、同じ bytes は XZ の側の 1 つに
    // まとめる。形の外れた file は z004_unreadable_files。DB へは書かない
    let (dir, conn) = setup_test_db();
    let root = sd_root_at(&dir.path().join("sd"));
    let z004 = |body: &str| format!("\"SYNTH Z004\",\"{body}\"\r\n").into_bytes();
    put_sd(&root, "XZ\\2026\\03\\Z004_21 .CSV", &z004("A"));
    put_sd(&root, "XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV", &z004("A"));
    put_sd(&root, "XZ_BKUP\\2026\\03\\Z004_20 _0001.CSV", &z004("B"));
    // 形が外れる（LF だけ）・窓の外（today − 30 日より前）・別の系列
    put_sd(&root, "XZ\\2026\\03\\Z004_22 .CSV", b"\"LF\",\"C\"\n");
    put_sd(&root, "XZ\\2026\\01\\Z004_05 .CSV", &z004("D"));
    put_sd(&root, "XZ_BKUP\\2026\\01\\Z004_06 _0001.CSV", &z004("E"));
    put_sd(&root, "XZ\\2026\\03\\Z006_21 .CSV", &z004("F"));
    let db_state = |conn: &crate::db::DbConnection| {
        ["plu_slots", "app_settings", "operation_logs", "csv_imports"].map(|table| {
            crate::db::test_support::dump(conn, &format!("SELECT * FROM {table} ORDER BY 1"))
        })
    };
    let before = db_state(&conn);

    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();

    let collected: Vec<(&str, Vec<u8>)> = result
        .snapshot
        .z004_files
        .iter()
        .map(|file| (file.sd_relative_path.as_str(), file.bytes.clone()))
        .collect();
    assert_eq!(
        collected,
        [
            ("XZ\\2026\\03\\Z004_21 .CSV", z004("A")),
            ("XZ_BKUP\\2026\\03\\Z004_20 _0001.CSV", z004("B")),
        ]
    );
    assert_eq!(
        result.snapshot.z004_unreadable_files,
        ["XZ\\2026\\03\\Z004_22 .CSV"]
    );
    assert_eq!(db_state(&conn), before);
}

// -----------------------------------------------------------------------
// BIZ-08-D9 の閲覧（37 §37.11「処理ステップ（閲覧）」、UI-09c。Test Plan B1〜B4）
// -----------------------------------------------------------------------

fn ej_insert_at(conn: &crate::db::DbConnection, no: &str, printed_at: &str) -> i64 {
    let record = crate::db::ej_repo::NewEjRecord {
        machine_prefix: "0001".to_string(),
        record_no: no.to_string(),
        printed_at: printed_at.to_string(),
        mode: crate::db::ej_repo::EjRecordModeCode::Normal,
        kind: crate::db::ej_repo::EjRecordKindCode::Sale,
        settlement_report: None,
        settlement_completed: None,
        total_amount: Some(500),
        body_text: format!("control {no}"),
    };
    crate::db::ej_repo::insert_ej_record(conn, &record, "t").unwrap()
}

fn assert_ej_validation(result: Result<impl std::fmt::Debug, BizError>, message: &str) {
    match result {
        Err(BizError::ValidationFailed(actual)) => assert_eq!(actual, message),
        other => panic!("ValidationFailed({message}) でない: {other:?}"),
    }
}

#[test]
fn test_req908_ej_list_b1_default_latest_and_date_shape() {
    // REQ-908 / BIZ-08-D9 §37.11 閲覧（Test Plan B1・M3）: None は最新の日、記録 0 件は date None、暦に無い日・形の外れは BIZ の文
    let (_dir, conn) = setup_test_db();
    let empty = list_ej_records(&conn, None).unwrap();
    assert_eq!(empty.date, None);
    assert!(empty.records.is_empty() && !empty.truncated && empty.gaps.is_empty());
    assert_eq!((empty.prev_date, empty.next_date), (None, None));

    ej_insert_at(&conn, "000101", "2030-01-01 10:00");
    ej_insert_at(&conn, "000102", "2030-01-03 09:00");
    ej_insert_at(&conn, "000103", "2030-01-03 18:00");
    let latest = list_ej_records(&conn, None).unwrap();
    assert_eq!(latest.date.as_deref(), Some("2030-01-03"));
    assert_eq!(
        latest
            .records
            .iter()
            .map(|r| r.record_no.as_str())
            .collect::<Vec<_>>(),
        vec!["000102", "000103"]
    );
    assert_eq!(latest.prev_date.as_deref(), Some("2030-01-01"));
    assert_eq!(latest.next_date, None);
    // 記録の無い日も形が正しければ空の日（隣の日はある）
    let gap_day = list_ej_records(&conn, Some("2030-01-02".to_string())).unwrap();
    assert!(gap_day.records.is_empty());
    assert_eq!(gap_day.prev_date.as_deref(), Some("2030-01-01"));
    assert_eq!(gap_day.next_date.as_deref(), Some("2030-01-03"));

    for bad in ["2026-02-30", "2026-1-1", "", "2026-13-01", "２０２６-01-01"] {
        assert_ej_validation(
            list_ej_records(&conn, Some(bad.to_string())),
            "日付の形が正しくありません",
        );
    }
}

#[test]
fn test_req908_ej_list_b2_truncates_over_1000() {
    // REQ-908 / BIZ-08-D9 §37.11 閲覧（Test Plan B2）: 1001 件は 1000 件と truncated、1000 件は false
    let (_dir, conn) = setup_test_db();
    for no in 1..=1000 {
        ej_insert_at(&conn, &format!("{no:06}"), "2030-01-02 10:00");
    }
    let full = list_ej_records(&conn, Some("2030-01-02".to_string())).unwrap();
    assert_eq!((full.records.len(), full.truncated), (1000, false));
    ej_insert_at(&conn, "001001", "2030-01-02 11:00");
    let over = list_ej_records(&conn, Some("2030-01-02".to_string())).unwrap();
    assert_eq!((over.records.len(), over.truncated), (1000, true));
    assert_eq!(over.records[999].record_no, "001000");
}

#[test]
fn test_req908_ej_find_b3_record_no_shape_and_zero_pad() {
    // REQ-908 / BIZ-08-D9 §37.11 閲覧（Test Plan B3・M4）: 7 桁・数字以外・空・全角は BIZ の文、12 は 000012 で当たる
    let (_dir, conn) = setup_test_db();
    let id = ej_insert_at(&conn, "000012", "2030-01-02 10:00");
    for bad in ["1234567", "12a", "", "１２"] {
        assert_ej_validation(
            find_ej_records_by_no(&conn, bad.to_string()),
            "記録の番号は 6 桁までの数字で入れてください",
        );
    }
    let found = find_ej_records_by_no(&conn, "12".to_string()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].id, found[0].date.as_str()), (id, "2030-01-02"));
    assert!(find_ej_records_by_no(&conn, "000013".to_string())
        .unwrap()
        .is_empty());
}

#[test]
fn test_req908_ej_get_b4_not_found_and_gaps() {
    // REQ-908 / BIZ-08-D9 §37.11 閲覧（Test Plan B4）: 無い id は NotFound、000101・000104 の日は欠け 000102〜000103
    let (_dir, conn) = setup_test_db();
    let id = ej_insert_at(&conn, "000101", "2030-01-02 10:00");
    ej_insert_at(&conn, "000104", "2030-01-02 11:00");
    assert!(matches!(
        get_ej_record(&conn, 999),
        Err(BizError::NotFound(_))
    ));
    assert_eq!(
        get_ej_record(&conn, id).unwrap().body_text,
        "control 000101"
    );
    let day = list_ej_records(&conn, None).unwrap();
    assert_eq!(
        day.gaps,
        vec![EjNumberGap {
            machine_prefix: "0001".to_string(),
            from_no: "000102".to_string(),
            to_no: "000103".to_string(),
        }]
    );
}

// -----------------------------------------------------------------------
// (B) SD の一括取込みの Z004（37 §37.10 手順 1 (b)・3、「§37.9 に足すもの」(B)、D-172。Test Plan Z1〜Z3・B1〜B8・G1〜G6）
// 固定の文は設計正本（37 §37.10 手順 3、32 の表）から写す
// -----------------------------------------------------------------------

use crate::biz::csv_import_service::test_support::{
    commit_bytes, create_test_product_with_jan, make_z004_bytes, stock_copy,
};

const Z004_JAN: &str = "4912345678901";
const SALE: [(&str, &str, i32, i32); 1] = [(Z004_JAN, "商品A", 1, 100)];
const UNREADABLE_Z004_TEXT: &str = "読めないファイルでした。SD を差し直してもう一度読むか、「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください";

/// 在庫連動の商品（在庫 10）を `created` の各日に 1 つずつ登録した DB（最初の日が O1 の境の日）
fn z004_db(created: &[&str]) -> (tempfile::TempDir, crate::db::DbConnection) {
    let (dir, conn) = setup_test_db();
    for (index, date) in created.iter().enumerate() {
        let code = format!("TEST-{:03}", index + 1);
        create_test_product_with_jan(
            &conn,
            &code,
            &format!("49123456789{:02}", index + 1),
            10,
            true,
        );
        conn.execute(
            "UPDATE products SET created_at = ?1 WHERE product_code = ?2",
            [format!("{date}T10:00:00"), code],
        )
        .unwrap();
    }
    (dir, conn)
}

/// SD の上の形（最終改行あり）の layout A の Z004
fn z004_on_sd(settlement_no: i64, date: &str, rows: &[(&str, &str, i32, i32)]) -> Vec<u8> {
    let mut bytes = make_z004_bytes(settlement_no, date, rows);
    bytes.extend_from_slice(b"\r\n");
    bytes
}

fn sd_z004(relative: &str, settlement_no: i64, date: &str) -> SdSourceFile {
    SdSourceFile {
        sd_relative_path: relative.to_string(),
        bytes: z004_on_sd(settlement_no, date, &SALE),
    }
}

fn z004_snapshot(files: Vec<SdSourceFile>, unreadable: &[&str]) -> DailyReportSdScanSnapshot {
    let mut snapshot = snapshot_of(Vec::new(), Vec::new());
    snapshot.z004_files = files;
    snapshot.z004_unreadable_files = unreadable.iter().map(|path| path.to_string()).collect();
    snapshot
}

fn z004_paths(files: &[SdSourceFile]) -> Vec<(&str, &[u8])> {
    files
        .iter()
        .map(|file| (file.sd_relative_path.as_str(), file.bytes.as_slice()))
        .collect()
}

fn skipped_message(outcome: &RegisterSdBulkOutcome) -> &str {
    match outcome {
        RegisterSdBulkOutcome::Skipped { message } => message,
        other => panic!("Skipped でない: {other:?}"),
    }
}

fn csv_import_settlements(conn: &crate::db::DbConnection) -> Vec<i64> {
    conn.prepare("SELECT settlement_no FROM csv_imports ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn test_scan_req401_z004_files_keep_relative_path() {
    // REQ-401 / 37 §37.10 の「§37.9 に足すもの」(B)（Test Plan Z1）: 窓の中の XZ と XZ_BKUP の Z004 を相対 path つきで持ち、数える
    let (dir, conn) = z004_db(&["2026-03-10"]);
    let root = sd_root_at(&dir.path().join("sd"));
    let first = z004_on_sd(10, "2026-03-20", &SALE);
    let second = z004_on_sd(11, "2026-03-21", &SALE);
    put_sd(&root, "XZ\\2026\\03\\Z004_20 .CSV", &first);
    put_sd(&root, "XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV", &second);
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        z004_paths(&result.snapshot.z004_files),
        [
            ("XZ\\2026\\03\\Z004_20 .CSV", first.as_slice()),
            ("XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV", second.as_slice()),
        ]
    );
    assert_eq!(
        (
            result.scan.z004_new_count,
            result.scan.z004_unreadable_count
        ),
        (2, 0)
    );
}

#[test]
fn test_scan_req401_z004_same_bytes_prefer_xz() {
    // REQ-401 / 37 §37.10 の「§37.9 に足すもの」(B)・§37.9 手順 6 の読替え（Test Plan Z2）: XZ と XZ_BKUP の同じ bytes は
    // 1 本にし、XZ の相対 path を残す。売上の folder を小文字の `xz` にして、相対 path の辞書順では XZ_BKUP が先に来る形で確かめる
    let (dir, conn) = z004_db(&["2026-03-10"]);
    let base = dir.path().join("sd");
    let path = REGISTER_SD_FOLDER
        .iter()
        .fold(base.clone(), |path, part| path.join(part));
    std::fs::create_dir_all(path.join("xz")).unwrap();
    let root = RegisterSdRoot {
        path,
        volume_label: "T:".to_string(),
    };
    let bytes = z004_on_sd(10, "2026-03-20", &SALE);
    put_sd(&root, "XZ_BKUP\\2026\\03\\Z004_20 _0001.CSV", &bytes);
    put_sd(&root, "xz\\2026\\03\\Z004_20 .CSV", &bytes);
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        z004_paths(&result.snapshot.z004_files),
        [("xz\\2026\\03\\Z004_20 .CSV", bytes.as_slice())]
    );
    assert_eq!(result.scan.z004_new_count, 1);
}

#[test]
fn test_scan_req401_z004_unreadable_and_new_count() {
    // REQ-401 / 37 §37.10 の「§37.9 に足すもの」(B)（Test Plan Z3）: TooLarge と形の外れは相対 path を z004_unreadable_files に、
    // z004_new_count は取込み済みの hash の file を数えない
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let root = sd_root_at(&dir.path().join("sd"));
    let imported = z004_on_sd(10, "2026-03-20", &SALE);
    commit_bytes(&mut conn, imported.clone(), "Z004_20 .CSV").unwrap();
    put_sd(&root, "XZ\\2026\\03\\Z004_20 .CSV", &imported);
    put_sd(
        &root,
        "XZ\\2026\\03\\Z004_21 .CSV",
        &z004_on_sd(11, "2026-03-21", &SALE),
    );
    put_sd(
        &root,
        "XZ\\2026\\03\\Z004_22 .CSV",
        &vec![b' '; constants::CSV_IMPORT_FILE_SIZE_LIMIT + 1],
    );
    put_sd(
        &root,
        "XZ_BKUP\\2026\\03\\Z004_23 _0001.CSV",
        b"\"LF\",\"x\"\n",
    );
    let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(
        result.snapshot.z004_unreadable_files,
        [
            "XZ\\2026\\03\\Z004_22 .CSV",
            "XZ_BKUP\\2026\\03\\Z004_23 _0001.CSV"
        ]
    );
    assert_eq!(
        (
            result.scan.z004_new_count,
            result.scan.z004_unreadable_count
        ),
        (1, 2)
    );
}

#[test]
fn test_bulk_req401_z004_order_by_settlement_no() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 (b)（Test Plan B1）: 読めなかった file が先頭で Skipped、続けて精算回数の古い順に入る
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let snapshot = z004_snapshot(
        vec![
            sd_z004("XZ\\2026\\03\\Z004_22 .CSV", 12, "2026-03-22"),
            sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 11, "2026-03-21"),
        ],
        &["XZ\\2026\\03\\Z004_23 .CSV"],
    );
    let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("Z004_23 .CSV".to_string(), "skipped"),
            ("2026-03-20".to_string(), "imported_z004"),
            ("2026-03-21".to_string(), "imported_z004"),
            ("2026-03-22".to_string(), "imported_z004"),
        ]
    );
    assert_eq!(
        skipped_message(&result.items[0].outcome),
        UNREADABLE_Z004_TEXT
    );
    assert_eq!(csv_import_settlements(&conn), [10, 11, 12]);
    assert_eq!(result.z004_new_count, 0);
}

#[test]
fn test_bulk_req401_z004_same_key_xz_first() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 の「同じ鍵の順」（Test Plan B2）: 同じ精算の別 bytes が売上の folder と XZ_BKUP に
    // あれば、実行ごとに変わらず売上の folder が入り、他方は 32 の表の 4 で Skipped。小文字の `xz` は相対 path の辞書順で
    // XZ_BKUP より後なので、辞書順だけでは決まらない形で確かめる
    for _ in 0..100 {
        let (dir, mut conn) = z004_db(&["2026-03-10"]);
        let mut backup = sd_z004("XZ_BKUP\\2026\\03\\Z004_20 _0001.CSV", 10, "2026-03-20");
        backup.bytes = z004_on_sd(10, "2026-03-20", &[(Z004_JAN, "商品A", 2, 200)]);
        let snapshot = z004_snapshot(
            vec![
                backup,
                sd_z004("xz\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            ],
            &[],
        );
        let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
        let paths: Vec<&str> = result
            .items
            .iter()
            .map(|item| match &item.source {
                RegisterSdBulkSource::Z004 {
                    sd_relative_path, ..
                } => sd_relative_path.as_str(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            paths,
            [
                "xz\\2026\\03\\Z004_20 .CSV",
                "XZ_BKUP\\2026\\03\\Z004_20 _0001.CSV"
            ]
        );
        assert!(matches!(
            result.items[0].outcome,
            RegisterSdBulkOutcome::ImportedZ004(ref imported) if imported.total_items == 1
        ));
        assert_eq!(
            skipped_message(&result.items[1].outcome),
            "同じ精算と思われる別の資料が既に取り込まれています（精算 10、取込みID: 1）"
        );
    }
}

#[test]
fn test_bulk_req401_z004_rejection_skips_and_continues() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 3（Test Plan B3）: 32 の表の 4（SettlementConflict）は Skipped で、後の Z004 と EJ が入る
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    commit_bytes(
        &mut conn,
        z004_on_sd(10, "2026-03-20", &[(Z004_JAN, "商品A", 2, 200)]),
        "Z004_20 .CSV",
    )
    .unwrap();
    let mut snapshot = z004_snapshot(
        vec![
            sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 11, "2026-03-21"),
        ],
        &[],
    );
    snapshot.ej_files = vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])];
    let result = bulk(&mut conn, &snapshot, &dir.path().join("app"), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-20".to_string(), "skipped"),
            ("2026-03-21".to_string(), "imported_z004"),
            ("EJ".to_string(), "imported_ej"),
        ]
    );
    assert_eq!(csv_import_settlements(&conn), [10, 11]);
    assert_eq!(ej_numbers(&conn), ["000101"]);
    // 拒まれた Z004 は取り込まれていないので、残りの数に入る
    assert_eq!(result.z004_new_count, 1);
}

#[test]
fn test_bulk_req401_z004_copy_failure_stops() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 3・5（Test Plan B4）: 写しを書けなければその Z004 は DB を変えずに Failed で止まり、
    // 後の Z004 と EJ は NotAttempted
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let app = dir.path().join("app-as-file");
    std::fs::write(&app, b"x").unwrap();
    let mut snapshot = z004_snapshot(
        vec![
            sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 11, "2026-03-21"),
        ],
        &[],
    );
    snapshot.ej_files = vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])];
    let result = bulk(&mut conn, &snapshot, &app, bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-20".to_string(), "failed"),
            ("2026-03-21".to_string(), "not_attempted"),
            ("EJ".to_string(), "not_attempted"),
        ]
    );
    assert!(matches!(
        result.items[0].outcome,
        RegisterSdBulkOutcome::Failed(BizError::SourceCopyFailed(_))
    ));
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
    assert!(ej_saved(&conn).is_empty());
}

/// 2 本の Z004（精算回数 10・11）と EJ 1 本の窓
fn z004_two_and_ej() -> DailyReportSdScanSnapshot {
    let mut snapshot = z004_snapshot(
        vec![
            sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 11, "2026-03-21"),
        ],
        &[],
    );
    snapshot.ej_files = vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])];
    snapshot
}

#[test]
fn test_bulk_req401_z004_commit_db_failure_stops() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 3・5: 確定の段の DB の失敗は、その Z004 の売上・履歴・在庫を変えずに Failed で止まり、
    // 後の Z004 と EJ は NotAttempted
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    conn.execute_batch(
        "CREATE TRIGGER block_first BEFORE INSERT ON csv_imports WHEN NEW.settlement_no = 10
         BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;",
    )
    .unwrap();
    let snapshot = z004_two_and_ej();
    let result = bulk(&mut conn, &snapshot, &dir.path().join("app"), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-20".to_string(), "failed"),
            ("2026-03-21".to_string(), "not_attempted"),
            ("EJ".to_string(), "not_attempted"),
        ]
    );
    assert!(matches!(
        result.items[0].outcome,
        RegisterSdBulkOutcome::Failed(BizError::DatabaseError(_))
    ));
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
    assert_eq!(count_rows(&conn, "sale_records"), 0);
    // 商品の登録の helper が入れた初期在庫の movement の 1 行だけ（一括は足していない）
    assert_eq!(count_rows(&conn, "inventory_movements"), 1);
    assert_eq!(stock_copy(&conn, "TEST-001").0, 10);
    assert!(ej_saved(&conn).is_empty());
    assert_eq!(result.z004_new_count, 2);
}

#[test]
fn test_bulk_req401_z004_preview_db_failure_stops() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 3・5: preview の段の DB の失敗（JAN の引き当ての読取り）は Failed で止まり、
    // 後の Z004 と EJ は NotAttempted
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    // SD を読んだ後（読取りの時の対象と行がそろった後）に、番号の引き当ての読取りが壊れる
    let snapshot = as_scanned(&conn, z004_two_and_ej());
    conn.execute_batch("ALTER TABLE products RENAME COLUMN jan_code TO jan_code_renamed;")
        .unwrap();
    let result = commit_register_sd_bulk_import(
        &mut conn,
        &snapshot,
        &[],
        &dir.path().join("app"),
        bulk_today(),
    )
    .unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-20".to_string(), "failed"),
            ("2026-03-21".to_string(), "not_attempted"),
            ("EJ".to_string(), "not_attempted"),
        ]
    );
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
    assert!(ej_saved(&conn).is_empty());
}

#[test]
fn test_bulk_req401_z004_target_read_failure_commits_nothing() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 1 (b): 一括の対象の判定は何も確定する前に行い、その読取りが失敗すれば
    // 日報も確定せずに関数の Err
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    conn.execute_batch("ALTER TABLE products RENAME COLUMN created_at TO created_at_renamed;")
        .unwrap();
    let mut snapshot = snapshot_of(
        vec![(
            "k",
            as_sd_files(
                bundle("2026-03-21", "0005", "12000"),
                "XZ\\2026\\03",
                "21 .CSV",
            ),
        )],
        Vec::new(),
    );
    snapshot.z004_files = vec![sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 10, "2026-03-21")];
    let error = bulk(&mut conn, &snapshot, &dir.path().join("app"), bulk_today()).unwrap_err();
    assert!(matches!(error, BizError::DatabaseError(_)), "{error:?}");
    assert_eq!(count_rows(&conn, "daily_report_imports"), 0);
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
}

#[test]
fn test_bulk_req401_z004_partial_carries_skipped_count() {
    // REQ-401 / 37 §37.10 手順 3・UI-07-D17（Test Plan B5）: 取り込まなかった行のある Z004 は 32 の ImportResult の
    // completed_partial と skipped_count をそのまま持つ
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let mut file = sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20");
    file.bytes = z004_on_sd(
        10,
        "2026-03-20",
        &[
            (Z004_JAN, "商品A", 1, 100),
            ("4999999999993", "未登録", 1, 100),
        ],
    );
    let result = bulk(
        &mut conn,
        &z004_snapshot(vec![file], &[]),
        dir.path(),
        bulk_today(),
    )
    .unwrap();
    let RegisterSdBulkOutcome::ImportedZ004(imported) = &result.items[0].outcome else {
        panic!("{:?}", result.items[0].outcome);
    };
    assert_eq!(
        imported.status,
        crate::db::sales_repo::CsvImportStatus::CompletedPartial
    );
    assert_eq!((imported.total_items, imported.skipped_count), (1, 1));
}

#[test]
fn test_bulk_req401_daily_failure_marks_z004_not_attempted() {
    // REQ-401 / BIZ-08-D7 §37.10 手順 5（Test Plan B6）: 日報の確定の段の失敗で止まったら、Z004 は呼ばずに NotAttempted
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let app = dir.path().join("app");
    // 日報の写しの folder の位置に file を置いて、日報の写しだけを失敗させる（Z004 の写しの先は XZ_BKUP で書ける）
    let blocked = app.join("pos-sources/casio-sr-s4000/sd/XZ/2026/03");
    std::fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    std::fs::write(&blocked, b"x").unwrap();
    let mut snapshot = snapshot_of(
        vec![(
            "k",
            as_sd_files(
                bundle("2026-03-21", "0005", "12000"),
                "XZ\\2026\\03",
                "21 .CSV",
            ),
        )],
        Vec::new(),
    );
    snapshot.z004_files = vec![sd_z004(
        "XZ_BKUP\\2026\\03\\Z004_21 _0001.CSV",
        10,
        "2026-03-21",
    )];
    let result = bulk(&mut conn, &snapshot, &app, bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("2026-03-21".to_string(), "failed"),
            ("2026-03-21".to_string(), "not_attempted"),
        ]
    );
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
    assert_eq!(result.z004_new_count, 1);
}

#[test]
fn test_bulk_req401_z004_already_imported_no_item() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (a)（Test Plan B7）: scan の後に Z004 タブで入った同じ hash の Z004 は、一括の時に
    // 項目にも z004_new_count にも出ない
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let root = sd_root_at(&dir.path().join("sd"));
    let bytes = z004_on_sd(10, "2026-03-20", &SALE);
    put_sd(&root, "XZ\\2026\\03\\Z004_20 .CSV", &bytes);
    let scanned = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(scanned.scan.z004_new_count, 1);
    commit_bytes(&mut conn, bytes, "Z004_20 .CSV").unwrap();
    let result = bulk(&mut conn, &scanned.snapshot, dir.path(), bulk_today()).unwrap();
    assert!(result.items.is_empty(), "{:?}", bulk_outline(&result));
    assert_eq!(result.z004_new_count, 0);
    assert_eq!(count_rows(&conn, "csv_imports"), 1);
}

#[test]
fn test_bulk_req401_z004_rolled_back_not_reimported() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (a)・TD-925（Test Plan B7、M-B7）: 一括で入れて取り消した Z004 は、読み直しても
    // 項目にも z004_new_count にも出ず、csv_imports の行は増えない（入れ直しは Z004 タブ）
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    let root = sd_root_at(&dir.path().join("sd"));
    put_sd(
        &root,
        "XZ\\2026\\03\\Z004_20 .CSV",
        &z004_on_sd(10, "2026-03-20", &SALE),
    );
    let first = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    let imported = bulk(&mut conn, &first.snapshot, dir.path(), bulk_today()).unwrap();
    let RegisterSdBulkOutcome::ImportedZ004(result) = &imported.items[0].outcome else {
        panic!("{:?}", imported.items[0].outcome);
    };
    crate::biz::csv_import_service::rollback_csv_import(&mut conn, result.csv_import_id).unwrap();

    let again = scan_selected(&conn, &root, day("2026-03-25")).unwrap();
    assert_eq!(again.scan.z004_new_count, 0);
    let bulk = bulk(&mut conn, &again.snapshot, dir.path(), bulk_today()).unwrap();
    assert!(bulk.items.is_empty(), "{:?}", bulk_outline(&bulk));
    assert_eq!(bulk.z004_new_count, 0);
    assert_eq!(count_rows(&conn, "csv_imports"), 1);
}

#[test]
fn test_bulk_req401_z004_moves_stock_and_recheck() {
    // REQ-401 / 32 の確定・37 §37.10 手順 3（Test Plan B8）: 一括で入った Z004 で在庫連動の商品の在庫が動き、
    // 計数のある商品は要再確認として結果に出る
    let (dir, mut conn) = z004_db(&["2026-03-10"]);
    crate::biz::stocktake_service::save_stock_count(
        &mut conn,
        &crate::biz::stocktake_service::SaveStockCountRequest {
            product_code: "TEST-001".to_string(),
            count_value: 10,
            fresh: false,
            business_date: "2026-03-20".to_string(),
            stocktake_item_id: None,
        },
        "2026-03-20",
    )
    .unwrap();
    let mut file = sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20");
    file.bytes = z004_on_sd(10, "2026-03-20", &[(Z004_JAN, "商品A", 2, 200)]);
    let result = bulk(
        &mut conn,
        &z004_snapshot(vec![file], &[]),
        dir.path(),
        bulk_today(),
    )
    .unwrap();
    let RegisterSdBulkOutcome::ImportedZ004(imported) = &result.items[0].outcome else {
        panic!("{:?}", result.items[0].outcome);
    };
    assert_eq!(stock_copy(&conn, "TEST-001").0, 8);
    let detail =
        crate::biz::csv_import_service::get_csv_import_record(&conn, imported.csv_import_id)
            .unwrap();
    assert_eq!(detail.settled_at.as_deref(), Some("2026-03-20T20:00"));
    let targets: Vec<&str> = imported
        .recheck_targets
        .iter()
        .map(|target| target.product_code.as_str())
        .collect();
    assert_eq!(targets, ["TEST-001"]);
}

/// G1〜G3 の DB（商品を D と D+2 に登録。境の日は D）の一括で、精算日 `date` の Z004 1 本の結果
fn bulk_one_z004_around_first_product(date: &str) -> (RegisterSdBulkResult, i64) {
    let (dir, mut conn) = z004_db(&["2026-03-10", "2026-03-12"]);
    let result = bulk(
        &mut conn,
        &z004_snapshot(vec![sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, date)], &[]),
        dir.path(),
        bulk_today(),
    )
    .unwrap();
    let imports = count_rows(&conn, "csv_imports");
    (result, imports)
}

#[test]
fn test_bulk_req401_z004_before_first_product_date_skipped() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (b)・TD-922（Test Plan G1、M-G1）: 最初の商品の登録日より前の精算の Z004 は
    // 項目にも z004_new_count にも出ず、取り込まれない
    let (result, imports) = bulk_one_z004_around_first_product("2026-03-09");
    assert!(result.items.is_empty(), "{:?}", bulk_outline(&result));
    assert_eq!((result.z004_new_count, imports), (0, 0));
}

#[test]
fn test_bulk_req401_z004_on_first_product_date_skipped() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (b)・TD-924（Test Plan G2、M-G2）: 登録日の当日の精算も飛ばす
    let (result, imports) = bulk_one_z004_around_first_product("2026-03-10");
    assert!(result.items.is_empty(), "{:?}", bulk_outline(&result));
    assert_eq!((result.z004_new_count, imports), (0, 0));
}

#[test]
fn test_bulk_req401_z004_after_first_product_date_imported() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (b)（Test Plan G3、M-G3）: 境は最初の登録日なので、翌日（2 つ目の商品の登録日より前）の
    // 精算は入る
    let (result, imports) = bulk_one_z004_around_first_product("2026-03-11");
    assert_eq!(
        bulk_outline(&result),
        [("2026-03-11".to_string(), "imported_z004")]
    );
    assert_eq!((result.z004_new_count, imports), (0, 1));
}

#[test]
fn test_bulk_req401_z004_no_products_skips_dated_files() {
    // REQ-401 / 37 §37.10 手順 1 (b) の (c)・R1（Test Plan G4、M-G4）: 商品が 0 件なら暦の正しい精算日の Z004 は項目も数も 0。
    // scan で読めなかった file と parse_z004 の Err の file は境と比べず今どおり項目になって名指しされる
    let (dir, mut conn) = setup_test_db();
    let mut garbage = sd_z004("XZ\\2026\\03\\Z004_21 .CSV", 0, "2026-03-21");
    garbage.bytes = b"\"SYNTH\",\"x\"\r\n".to_vec();
    let snapshot = z004_snapshot(
        vec![
            sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20"),
            garbage,
        ],
        &["XZ\\2026\\03\\Z004_22 .CSV"],
    );
    let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
    assert_eq!(
        bulk_outline(&result),
        [
            ("Z004_22 .CSV".to_string(), "skipped"),
            ("Z004_21 .CSV".to_string(), "skipped"),
        ]
    );
    assert_eq!(
        skipped_message(&result.items[0].outcome),
        UNREADABLE_Z004_TEXT
    );
    assert!(
        skipped_message(&result.items[1].outcome).starts_with("Z004ファイルの解析に失敗しました")
    );
    assert_eq!(result.z004_new_count, 1);
    assert_eq!(count_rows(&conn, "csv_imports"), 0);
}

#[test]
fn test_parse_and_validate_req401_z004_tab_ignores_first_product_date() {
    // REQ-401 / TD-922（Test Plan G5、M-G5）: Z004 タブ（32 の parse_and_validate）は境の日の前の精算日の file も今どおり preview を返す
    let (_dir, conn) = z004_db(&["2026-03-10", "2026-03-12"]);
    let result = crate::biz::csv_import_service::parse_and_validate(
        &conn,
        crate::biz::csv_import_service::CsvParseAndValidateRequest {
            file_bytes: z004_on_sd(10, "2026-03-09", &SALE),
            filename: "Z004_09 .CSV".to_string(),
            today: "2026-03-25".to_string(),
        },
    )
    .unwrap();
    assert_eq!(result.preview_data.file_info.settlement_date, "2026-03-09");
}

#[test]
fn test_bulk_req401_z004_invalid_calendar_date_named() {
    // REQ-401 / 37 §37.10 手順 1 (b)・R1（Test Plan G6、M-G6）: 中身の精算日が暦に無い file（文字列では境より前に並ぶ）は、
    // 境の前後や商品の有無に依らず項目になり、32 の拒否の文で名指しされ、z004_new_count に入る
    for (label, created) in [("境 2026-04-01", vec!["2026-04-01"]), ("商品 0 件", vec![])] {
        let (dir, mut conn) = z004_db(&created);
        let snapshot = z004_snapshot(
            vec![sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-02-30")],
            &[],
        );
        let result = bulk(&mut conn, &snapshot, dir.path(), bulk_today()).unwrap();
        assert_eq!(
            bulk_outline(&result),
            [("2026-02-30".to_string(), "skipped")],
            "{label}"
        );
        assert_eq!(
            skipped_message(&result.items[0].outcome),
            "精算日が不正な日付です: 2026-02-30",
            "{label}"
        );
        assert_eq!(result.z004_new_count, 1, "{label}");
    }
}

// -----------------------------------------------------------------------
// ③ SD の一括取込みの選ぶ行と回答とやり直し（37 §37.9 手順 10・§37.10、45 §45.6a・§45.6c、TD-1247。
// Plan Packet instore-code-sales（docs/plans、2026-12-16） の sd_scan_rows・sd_bulk_answers・sd_bulk_retry ほか）
// -----------------------------------------------------------------------

mod instore_sd {
    use super::*;
    use crate::biz::csv_import_service::test_support::{
        choose, create_test_product_with_jan, undecidable, LAYOUT_A_FIRST_DATA_LINE as L,
    };
    use crate::biz::csv_import_service::{
        get_csv_import_record, CsvImportErrorType, RowAnswer, RowCandidates, RowClass,
    };
    use crate::biz::instore_code::{reserve_for_test, AssignmentRefusalReason, NumberCandidate};
    use crate::db::return_repo::{ReturnDirection, ReturnExchangeType};

    const J1: &str = "4900000000028";
    const NORMAL: &str = "4912345678901";

    fn hash(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(bytes))
    }

    /// 最初の商品の登録日が 2026-03-01 の DB に、同じ元JAN の在庫連動の 2 品（赤・青）を足す
    fn shared_db() -> (tempfile::TempDir, crate::db::DbConnection) {
        let (dir, conn) = z004_db(&["2026-03-01"]);
        create_test_product_with_jan(&conn, "S-RED", J1, 10, true);
        create_test_product_with_jan(&conn, "S-BLUE", J1, 10, true);
        (dir, conn)
    }

    fn stock(conn: &crate::db::DbConnection, code: &str) -> i64 {
        conn.query_row(
            "SELECT stock_quantity FROM products WHERE product_code = ?1",
            [code],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn file(
        relative: &str,
        settlement_no: i64,
        date: &str,
        rows: &[(&str, &str, i32, i32)],
    ) -> SdSourceFile {
        SdSourceFile {
            sd_relative_path: relative.to_string(),
            bytes: z004_on_sd(settlement_no, date, rows),
        }
    }

    fn answers(file: &SdSourceFile, answers: Vec<RowAnswer>) -> FileAnswers {
        FileAnswers {
            file_hash: hash(&file.bytes),
            answers,
        }
    }

    fn press(
        conn: &mut crate::db::DbConnection,
        snapshot: &DailyReportSdScanSnapshot,
        answers: &[FileAnswers],
        app: &Path,
    ) -> RegisterSdBulkResult {
        commit_register_sd_bulk_import(conn, snapshot, answers, app, bulk_today()).unwrap()
    }

    fn import_id_of(result: &RegisterSdBulkResult, index: usize) -> i64 {
        match &result.items[index].outcome {
            RegisterSdBulkOutcome::ImportedZ004(import) => import.csv_import_id,
            other => panic!("{other:?}"),
        }
    }

    fn table_counts(conn: &crate::db::DbConnection) -> Vec<(String, i64)> {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        tables
            .into_iter()
            .map(|table| {
                let count = count_rows(conn, &format!("\"{table}\""));
                (table, count)
            })
            .collect()
    }

    #[test]
    fn test_sd_scan_rows_req401_unresolved_and_snapshot_rows_come_from_one_result() {
        // REQ-401 / 37 §37.9 手順 10 / TD-1247 (1) / AC9 の 1・3: 共有の元JAN の行は選ぶ行として file の hash ごとに返り、
        // 画面の候補と z004_rows_by_hash の同じ行の候補は同じ。候補が 0 件の行も rows_by_hash に残り、割当の合わない
        // 番号の行は割当の拒否（元JAN で救わない）。一括の対象でない file の行は無い。読取りは DB のどの表も変えない
        let (dir, conn) = shared_db();
        let gone = reserve_for_test(&conn, "S-GONE", 1, 1, 1);
        create_test_product_with_jan(&conn, "S-RESCUE", &gone, 10, true);
        let root = sd_root_at(&dir.path().join("sd"));
        let ten = z004_on_sd(
            10,
            "2026-03-20",
            &[
                (J1, "共有", 1, 100),
                ("4900000000066", "未登録", 1, 100),
                (&gone, "欠け", 1, 100),
                (NORMAL, "単独", 1, 100),
            ],
        );
        let eleven = z004_on_sd(11, "2026-03-21", &[(NORMAL, "単独", 1, 100)]);
        // 最初の商品の登録日以前の精算は一括の対象でない
        let early = z004_on_sd(5, "2026-03-01", &[(J1, "共有", 1, 100)]);
        put_sd(&root, "XZ\\2026\\03\\Z004_20 .CSV", &ten);
        put_sd(&root, "XZ\\2026\\03\\Z004_21 .CSV", &eleven);
        put_sd(&root, "XZ\\2026\\03\\Z004_01 .CSV", &early);
        let before = table_counts(&conn);

        let result = scan_selected(&conn, &root, day("2026-03-25")).unwrap();

        assert_eq!(table_counts(&conn), before);
        let candidates = vec![
            NumberCandidate {
                product_code: "S-BLUE".into(),
                name: "テスト商品 S-BLUE".into(),
                instore_code: None,
            },
            NumberCandidate {
                product_code: "S-RED".into(),
                name: "テスト商品 S-RED".into(),
                instore_code: None,
            },
        ];
        assert_eq!(
            result.scan.z004_unresolved,
            [SdUnresolvedFile {
                file_hash: hash(&ten),
                sd_relative_path: "XZ\\2026\\03\\Z004_20 .CSV".into(),
                settlement_date: "2026-03-20".into(),
                rows: vec![crate::biz::csv_import_service::UnresolvedRow {
                    line_no: L,
                    normalized_jan: J1.into(),
                    quantity: 1,
                    amount: 100,
                    candidates: candidates.clone(),
                }],
            }]
        );
        assert_eq!(result.scan.z004_new_count, 2);
        let snapshot = &result.snapshot;
        assert_eq!(
            snapshot.z004_target_hashes,
            [hash(&ten), hash(&eleven)].into_iter().collect()
        );
        assert_eq!(snapshot.z004_rows_by_hash.len(), 2);
        let rows = &snapshot.z004_rows_by_hash[&hash(&ten)];
        assert_eq!(rows[0].candidates, RowCandidates::Products(candidates));
        assert_eq!(rows[1].candidates, RowCandidates::Products(Vec::new()));
        assert!(matches!(
            &rows[2].candidates,
            RowCandidates::Refused(refusal) if refusal.reason == AssignmentRefusalReason::ProductMissing
        ));
        assert_eq!(snapshot.z004_unresolved, result.scan.z004_unresolved);
        assert!(snapshot.committed_z004_hashes.is_empty());
    }

    #[test]
    fn test_sd_scan_rows_req401_files_refused_before_commit_ask_no_answers() {
        // REQ-401 / 37 §37.9 手順 10a / 32 §15.3 手順 2a・3: 確定の前の検査で必ず拒まれる file（10,001 行、精算日が暦に無い）は、
        // 共有の元JAN の行があっても選ぶ行を返さない。回答なしで押すと、ほかの file は取り込まれ、拒まれる file は
        // 一括の結果に拒否の文で残る
        let many = vec![(J1, "共有", 1, 100); 10_001];
        for (label, refused, message) in [
            (
                "10,001 行",
                file("XZ\\2026\\03\\Z004_21 .CSV", 11, "2026-03-21", &many),
                "データ行数が上限（10,000行）を超えています",
            ),
            (
                "暦に無い精算日",
                file(
                    "XZ\\2026\\03\\Z004_21 .CSV",
                    11,
                    "2026-02-30",
                    &[(J1, "共有", 1, 100)],
                ),
                "精算日が不正な日付です: 2026-02-30",
            ),
        ] {
            let (dir, mut conn) = shared_db();
            let good = file(
                "XZ\\2026\\03\\Z004_20 .CSV",
                10,
                "2026-03-20",
                &[(NORMAL, "単独", 1, 100)],
            );
            let snapshot = as_scanned(&conn, z004_snapshot(vec![good, refused.clone()], &[]));
            assert!(snapshot.z004_unresolved.is_empty(), "{label}");
            assert!(
                snapshot.z004_target_hashes.contains(&hash(&refused.bytes)),
                "{label}"
            );
            let result = press(&mut conn, &snapshot, &[], &dir.path().join("app"));
            assert_eq!(result.retry, None, "{label}");
            assert_eq!(
                result
                    .items
                    .iter()
                    .map(|item| match &item.outcome {
                        RegisterSdBulkOutcome::Skipped { message } => message.as_str(),
                        RegisterSdBulkOutcome::ImportedZ004(_) => "imported_z004",
                        other => panic!("{label}: {other:?}"),
                    })
                    .collect::<Vec<_>>(),
                ["imported_z004", message],
                "{label}"
            );
            assert_eq!(count_rows(&conn, "csv_imports"), 1, "{label}");
        }
    }

    /// 2 本の Z004（精算 10・11。どちらも行番号 L に共有の行）と EJ 1 本。11 には決められない・相殺の疑い・割当の不一致の行
    fn two_with_shared(
        conn: &mut crate::db::DbConnection,
    ) -> (DailyReportSdScanSnapshot, SdSourceFile, SdSourceFile) {
        create_test_product_with_jan(conn, "S-OFF-A", "4900000000059", 10, true);
        create_test_product_with_jan(conn, "S-OFF-B", "4900000000059", 10, true);
        crate::biz::inventory_service::create_return(
            conn,
            crate::biz::inventory_service::ReturnCreateRequest {
                idempotency_key: "s-off".into(),
                return_type: ReturnExchangeType::Return,
                return_date: "2026-03-21".into(),
                receipt_image_path: None,
                note: None,
                items: vec![crate::biz::inventory_service::ReturnItemInput {
                    product_code: "S-OFF-A".into(),
                    direction: ReturnDirection::In,
                    quantity: 1,
                    register_processed: true,
                }],
            },
        )
        .unwrap();
        let gone = reserve_for_test(conn, "S-GONE2", 1, 2, 1);
        let ten = file(
            "XZ\\2026\\03\\Z004_20 .CSV",
            10,
            "2026-03-20",
            &[(J1, "共有", 1, 100), (NORMAL, "単独", 1, 100)],
        );
        let eleven = file(
            "XZ\\2026\\03\\Z004_21 .CSV",
            11,
            "2026-03-21",
            &[
                (J1, "共有", 1, 100),
                ("4900000000059", "相殺", 0, 0),
                (&gone, "欠け", 1, 100),
                (NORMAL, "単独", 1, 100),
            ],
        );
        let mut snapshot = z004_snapshot(vec![ten.clone(), eleven.clone()], &[]);
        snapshot.ej_files = vec![sd_ej("XZ_BKUP\\EJ260322_0001.TXT", &["000101"])];
        (as_scanned(conn, snapshot), ten, eleven)
    }

    #[test]
    fn test_sd_bulk_answers_req401_answers_work_per_file_hash() {
        // REQ-401 / 37 §37.10 / 45 §45.6c / AC5 / AC9 の 2: 回答は file の hash ごとに効く。片方の file への回答だけでは
        // 何も確定しない。読取りに無い hash への回答は受けない。両方に答えると日報 → Z004 → EJ の順で確定し、
        // 決められない行には売上も在庫の動きも無い。新しい 3 種の行エラーは記録の詳細で見分けられる
        let (dir, mut conn) = shared_db();
        let (snapshot, ten, eleven) = two_with_shared(&mut conn);
        let app = dir.path().join("app");

        let only_ten = press(
            &mut conn,
            &snapshot,
            &[answers(&ten, vec![choose(L, "S-RED")])],
            &app,
        );
        assert!(only_ten.items.is_empty());
        assert_eq!(only_ten.retry, Some(RetryKind::Reread));
        let unknown = FileAnswers {
            file_hash: "f".repeat(64),
            answers: vec![choose(L, "S-RED")],
        };
        let with_unknown = press(
            &mut conn,
            &snapshot,
            &[
                answers(&ten, vec![choose(L, "S-RED")]),
                answers(&eleven, vec![undecidable(L)]),
                unknown,
            ],
            &app,
        );
        assert!(with_unknown.items.is_empty());
        assert_eq!(count_rows(&conn, "csv_imports"), 0);

        let result = press(
            &mut conn,
            &snapshot,
            &[
                answers(&ten, vec![choose(L, "S-RED")]),
                answers(&eleven, vec![undecidable(L)]),
            ],
            &app,
        );
        assert_eq!(
            bulk_outline(&result),
            [
                ("2026-03-20".to_string(), "imported_z004"),
                ("2026-03-21".to_string(), "imported_z004"),
                ("EJ".to_string(), "imported_ej"),
            ]
        );
        assert_eq!(result.retry, None);
        assert_eq!(
            result.committed_z004_hashes,
            [hash(&ten.bytes), hash(&eleven.bytes)]
        );
        assert_eq!((stock(&conn, "S-RED"), stock(&conn, "S-BLUE")), (9, 10));
        let id = import_id_of(&result, 1);
        let sold_lines: Vec<i64> = conn
            .prepare("SELECT source_line_no FROM sale_records WHERE csv_import_id = ?1 ORDER BY source_line_no")
            .unwrap()
            .query_map([id], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(sold_lines, [(L + 3) as i64]);
        let types: Vec<(usize, CsvImportErrorType)> = get_csv_import_record(&conn, id)
            .unwrap()
            .error_rows
            .into_iter()
            .map(|row| (row.line_no, row.error_type))
            .collect();
        assert_eq!(
            types,
            [
                (L, CsvImportErrorType::Undecidable),
                (L + 1, CsvImportErrorType::PossibleOffset),
                (L + 2, CsvImportErrorType::AssignmentMismatch),
            ]
        );
    }

    #[test]
    fn test_sd_bulk_answers_req401_files_without_unresolved_rows_import_with_empty_answers() {
        // REQ-401 / 45 §45.6c: 選ぶ行の無い file は、回答が空でも今までどおり取り込む
        let (dir, mut conn) = z004_db(&["2026-03-10"]);
        let snapshot = as_scanned(
            &conn,
            z004_snapshot(
                vec![sd_z004("XZ\\2026\\03\\Z004_20 .CSV", 10, "2026-03-20")],
                &[],
            ),
        );
        let result = press(&mut conn, &snapshot, &[], &dir.path().join("app"));
        assert_eq!(
            bulk_outline(&result),
            [("2026-03-20".to_string(), "imported_z004")]
        );
        assert_eq!(result.retry, None);
    }

    #[test]
    fn test_sd_bulk_retry_req401_press_again_skips_committed_and_reread_on_change() {
        // REQ-401 / 37 §37.10 手順 1 (b)・3 / TD-1247 (2)・(3) / AC5 / AC9 の 4・5: 1 本目が確定し 2 本目が写しの失敗で
        // 止まると「もう一度押す」で、結果に 1 本目の hash がある（失敗・飛ばした項目は数えない）。済んだ hash を引いて
        // 比べるので、同じ読取りの押し直しは 1 本目を飛ばして続きを入れ、1 本目への回答は余りとして拒む。
        // 別の経路（Z004 のタブ）で確定した file は、この読取りの確定済みに数えず「SD を読み直す」で全体を拒む
        let (dir, mut conn) = shared_db();
        let gone = reserve_for_test(&conn, "S-GONE3", 1, 3, 1);
        let ten = file(
            "XZ\\2026\\03\\Z004_20 .CSV",
            10,
            "2026-03-20",
            &[(J1, "共有", 1, 100), (&gone, "欠け", 1, 100)],
        );
        let eleven = file(
            "XZ\\2026\\04\\Z004_01 .CSV",
            11,
            "2026-04-01",
            &[(J1, "共有", 1, 100)],
        );
        let legacy = SdSourceFile {
            sd_relative_path: "XZ\\2026\\03\\Z004_19 .CSV".into(),
            bytes: crate::biz::csv_import_service::test_support::make_conventional_z004_bytes(
                "2026-03-19",
                &[(NORMAL, "従来", 1, 100)],
            ),
        };
        let mut snapshot = as_scanned(
            &conn,
            z004_snapshot(vec![legacy, ten.clone(), eleven.clone()], &[]),
        );
        let app = dir.path().join("app");
        // 2 本目の写しの置き場所の folder の代わりに file を置き、写しを失敗させる
        let blocker = app.join("pos-sources/casio-sr-s4000/sd/XZ/2026/04");
        std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
        std::fs::write(&blocker, b"x").unwrap();
        let both = [
            answers(&ten, vec![choose(L, "S-BLUE")]),
            answers(&eleven, vec![choose(L, "S-RED")]),
        ];

        let first = press(&mut conn, &snapshot, &both, &app);
        assert_eq!(
            bulk_outline(&first),
            [
                ("2026-03-19".to_string(), "skipped"),
                ("2026-03-20".to_string(), "imported_z004"),
                ("2026-04-01".to_string(), "failed"),
            ]
        );
        assert!(matches!(
            first.items[2].outcome,
            RegisterSdBulkOutcome::Failed(BizError::SourceCopyFailed(_))
        ));
        assert_eq!(first.retry, Some(RetryKind::PressAgain));
        assert_eq!(first.committed_z004_hashes, [hash(&ten.bytes)]);
        let RegisterSdBulkOutcome::ImportedZ004(partial) = &first.items[1].outcome else {
            panic!();
        };
        assert_eq!(
            partial.status,
            crate::db::sales_repo::CsvImportStatus::CompletedPartial
        );
        // CMD-12 が同じ読取りの cache に足す
        snapshot
            .committed_z004_hashes
            .extend(first.committed_z004_hashes.iter().cloned());
        std::fs::remove_file(&blocker).unwrap();

        let surplus = press(&mut conn, &snapshot, &both, &app);
        assert!(surplus.items.is_empty() && surplus.retry == Some(RetryKind::Reread));
        let again = press(
            &mut conn,
            &snapshot,
            &[answers(&eleven, vec![choose(L, "S-RED")])],
            &app,
        );
        assert_eq!(
            bulk_outline(&again),
            [
                ("2026-03-19".to_string(), "skipped"),
                ("2026-04-01".to_string(), "imported_z004"),
            ]
        );
        assert_eq!(again.retry, None);
        assert_eq!((stock(&conn, "S-RED"), stock(&conn, "S-BLUE")), (9, 9));
        assert_eq!(count_rows(&conn, "csv_imports"), 2);
    }

    #[test]
    fn test_sd_bulk_retry_req401_changes_after_scan_need_reread() {
        // REQ-401 / TD-1247 (2) / AC5: 読取りの後に品を登録して候補が変わった file と、予約だけを変えた file は書かれず、
        // やり直し方は「SD を読み直す」。読取りの後に対象が増減したら、日報も含めて何も書かずに全体を拒む
        let (dir, mut conn) = shared_db();
        create_test_product_with_jan(&conn, "S-OWN", "4999999999999", 10, true);
        let own = reserve_for_test(&conn, "S-OWN", 1, 4, 1);
        let app = dir.path().join("app");
        let shared = file(
            "XZ\\2026\\03\\Z004_20 .CSV",
            10,
            "2026-03-20",
            &[(J1, "共有", 1, 100)],
        );
        let snapshot = as_scanned(&conn, z004_snapshot(vec![shared.clone()], &[]));
        create_test_product_with_jan(&conn, "S-GREEN", J1, 10, true);
        let result = press(
            &mut conn,
            &snapshot,
            &[answers(&shared, vec![choose(L, "S-RED")])],
            &app,
        );
        assert_eq!(
            bulk_outline(&result),
            [("2026-03-20".to_string(), "failed")]
        );
        assert!(matches!(
            result.items[0].outcome,
            RegisterSdBulkOutcome::Failed(BizError::PreviewChanged { .. })
        ));
        assert_eq!(result.retry, Some(RetryKind::Reread));
        assert_eq!(count_rows(&conn, "csv_imports"), 0);

        let instore = file(
            "XZ\\2026\\03\\Z004_21 .CSV",
            11,
            "2026-03-21",
            &[(&own, "固有", 1, 100)],
        );
        let snapshot = as_scanned(&conn, z004_snapshot(vec![instore], &[]));
        conn.execute(
            "DELETE FROM instore_code_reservations WHERE product_code = 'S-OWN'",
            [],
        )
        .unwrap();
        let result = press(&mut conn, &snapshot, &[], &app);
        assert_eq!(result.retry, Some(RetryKind::Reread));
        assert_eq!(count_rows(&conn, "csv_imports"), 0);

        // 読取りの後に、同じ file を Z004 のタブで確定した（対象が減った）
        let tab = file(
            "XZ\\2026\\03\\Z004_22 .CSV",
            12,
            "2026-03-22",
            &[(NORMAL, "単独", 1, 100)],
        );
        let mut snapshot = z004_snapshot(vec![tab.clone()], &[]);
        snapshot.files_by_candidate.insert(
            "k".into(),
            as_sd_files(
                bundle("2026-03-22", "0005", "12000"),
                "XZ\\2026\\03",
                "22 .CSV",
            ),
        );
        let snapshot = as_scanned(&conn, snapshot);
        crate::biz::csv_import_service::test_support::commit_bytes(
            &mut conn,
            tab.bytes.clone(),
            "tab",
        )
        .unwrap();
        let daily_before = count_rows(&conn, "daily_report_imports");
        let result = press(&mut conn, &snapshot, &[], &app);
        assert!(result.items.is_empty());
        assert_eq!(result.retry, Some(RetryKind::Reread));
        assert_eq!(count_rows(&conn, "daily_report_imports"), daily_before);
    }

    #[test]
    fn test_z004_offset_req401_sd_counts_planned_settlements_then_recomputes() {
        // REQ-401 / 37 §37.9 手順 10a / 32 §15.4 手順 3 / AC3: 精算 10 が有効、11・12 が SD に別の日、対象の返品は 10 の日だけ、
        // 12 に共有の 0/0。読取りの分け方は `scan_z004` が求めたものを見る。
        // planned: 11 を予定に入れて読み、12 に疑いは無い。1 回の押下で 11・12 と後の EJ が確定し、履歴にも疑いは無い。
        // skipped_at_commit: 読取りは planned と同じだが、確定の前の検査で 11 が飛ばされ、12 の履歴に疑いが出て、
        // SD を読み直さずに 12 の正常な行と後の EJ が確定する。
        // refused_at_scan: 11 は確定の前に必ず拒まれる（10,001 行）ので予定に入れず、読取りの時から 12 に疑いが出る。
        // all_errors_at_scan: 11 の全行が解析エラー（売上のある全桁 0 の番号）で、refused_at_scan と同じに扱う
        for case in [
            "planned",
            "skipped_at_commit",
            "refused_at_scan",
            "all_errors_at_scan",
        ] {
            let skip_eleven = case == "skipped_at_commit";
            let (dir, mut conn) = shared_db();
            crate::biz::csv_import_service::test_support::commit_bytes(
                &mut conn,
                make_z004_bytes(10, "2026-03-10", &[(NORMAL, "単独", 1, 100)]),
                "ten",
            )
            .unwrap();
            crate::biz::inventory_service::create_return(
                &mut conn,
                crate::biz::inventory_service::ReturnCreateRequest {
                    idempotency_key: "on-ten".into(),
                    return_type: ReturnExchangeType::Return,
                    return_date: "2026-03-10".into(),
                    receipt_image_path: None,
                    note: None,
                    items: vec![crate::biz::inventory_service::ReturnItemInput {
                        product_code: "S-RED".into(),
                        direction: ReturnDirection::In,
                        quantity: 1,
                        register_processed: true,
                    }],
                },
            )
            .unwrap();
            let eleven_rows = match case {
                "refused_at_scan" => vec![(NORMAL, "単独", 1, 100); 10_001],
                "all_errors_at_scan" => vec![("0000000000000", "無効", 1, 100)],
                _ => vec![(NORMAL, "単独", 1, 100)],
            };
            let eleven = file("XZ\\2026\\03\\Z004_11 .CSV", 11, "2026-03-11", &eleven_rows);
            let twelve = file(
                "XZ\\2026\\03\\Z004_12 .CSV",
                12,
                "2026-03-12",
                &[(J1, "共有0", 0, 0), (NORMAL, "単独", 1, 100)],
            );
            let mut snapshot = z004_snapshot(vec![eleven, twelve.clone()], &[]);
            snapshot.ej_files = vec![sd_ej("XZ_BKUP\\EJ260313_0001.TXT", &["000101"])];
            let scanned =
                crate::biz::daily_report_import_service::scan_z004(&conn, &snapshot.z004_files)
                    .unwrap();
            let at_scan = &scanned.classes_by_hash[&hash(&twelve.bytes)][0];
            if case.ends_with("_at_scan") {
                assert!(
                    matches!(at_scan, RowClass::Error(row) if row.error_type == CsvImportErrorType::PossibleOffset),
                    "{case}: {at_scan:?}"
                );
            } else {
                assert!(matches!(at_scan, RowClass::Excluded), "{case}: {at_scan:?}");
            }
            let snapshot = as_scanned(&conn, snapshot);
            if skip_eleven {
                // 精算回数が小さいのに精算日が 11 より後の有効な取込み（32 の表の順 5 で 11 を拒む。12 は拒まない）
                crate::db::sales_repo::insert_csv_import(
                    &conn,
                    &crate::db::sales_repo::NewCsvImport {
                        settled_at: None,
                        filename: "nine".into(),
                        settlement_date: "2026-03-12".into(),
                        file_hash: "nine".into(),
                        total_items: 0,
                        total_amount: 0,
                        skipped_count: 0,
                        status: "completed".into(),
                        machine_no: "0001".into(),
                        settlement_no: 9,
                    },
                )
                .unwrap();
            }
            let result = press(&mut conn, &snapshot, &[], &dir.path().join("app"));
            assert_eq!(
                bulk_outline(&result),
                [
                    (
                        "2026-03-11".to_string(),
                        if case == "planned" {
                            "imported_z004"
                        } else {
                            "skipped"
                        }
                    ),
                    ("2026-03-12".to_string(), "imported_z004"),
                    ("EJ".to_string(), "imported_ej"),
                ]
            );
            let id = import_id_of(&result, 1);
            let types: Vec<CsvImportErrorType> = get_csv_import_record(&conn, id)
                .unwrap()
                .error_rows
                .into_iter()
                .map(|row| row.error_type)
                .collect();
            assert_eq!(
                types,
                if case == "planned" {
                    Vec::new()
                } else {
                    vec![CsvImportErrorType::PossibleOffset]
                },
                "{case}"
            );
        }
    }
}
