//! parse_and_validate — Stage 1+2+3（Parse + Validate + Preview）

use crate::biz::csv_import_service::{
    classify_rows, lookup_rows, missing_ranges, offset_window, unresolved_rows, CachedSettlement,
    CsvImportErrorType, CsvParseAndValidateRequest, ErrorRow, ErrorSummary, FileInfo, MatchedRow,
    MatchedSummary, ParseValidateResult, PreviewData, RowClass, SettlementGap,
};
use crate::biz::BizError;
use crate::constants;
use crate::db::plu_slot_repo::parse_settlement_no;
use crate::db::sales_repo::{self, CsvImportStatus};
use crate::db::system_repo::{self, NewOperationLog};
use crate::db::DbConnection;
use crate::io::z004_parser::{self, ParseErrorType, SettlementMetadata, Z004ParseError};
use uuid::Uuid;

fn invalid_settlement() -> BizError {
    BizError::ImportError(
        "精算回数の無い file は取り込めません。レジの SD の商品別の売上（Z004）を選んでください"
            .to_string(),
    )
}

/// 順 1（32 の表）。preview と確定の TX の両方が呼ぶ
pub(super) fn check_settlement_identity(settlement: &CachedSettlement) -> Result<(), BizError> {
    if settlement.machine_no.is_empty()
        || !(0..=constants::MAX_SAFE_INTEGER).contains(&settlement.settlement_no)
    {
        return Err(invalid_settlement());
    }
    Ok(())
}

fn settlement_identity(
    metadata: Option<&SettlementMetadata>,
    settlement_date: &str,
) -> Result<CachedSettlement, BizError> {
    let metadata = metadata.ok_or_else(invalid_settlement)?;
    let settlement = CachedSettlement {
        machine_no: metadata.machine_no.clone().ok_or_else(invalid_settlement)?,
        settlement_no: metadata
            .settlement_no
            .as_deref()
            .and_then(parse_settlement_no)
            .ok_or_else(invalid_settlement)?,
        settlement_date: settlement_date.to_owned(),
        settled_at: metadata
            .settled_at
            .as_ref()
            .filter(|value| {
                matches!(
                    value.as_bytes(),
                    [.., b'T', h1, h2, b':', m1, m2] if [h1, h2, m1, m2].into_iter().all(u8::is_ascii_digit)
                )
            })
            .cloned(),
    };
    check_settlement_identity(&settlement)?;
    Ok(settlement)
}

/// 順 2〜5（preview と確定の TX の両方で取り直す。32 の表）。順 3 の文は呼び出し元で違う
pub(super) fn check_settlement_rules(
    conn: &DbConnection,
    settlement: &CachedSettlement,
    file_hash: &str,
    in_commit: bool,
) -> Result<(), BizError> {
    // 順 2: machine_no は取り消した取込みとも比べる（照合先は active を優先する）
    if let Some(other) = sales_repo::find_machine_no_mismatch(conn, &settlement.machine_no)? {
        let message = if other.status == CsvImportStatus::RolledBack {
            format!(
                "取り消した取込みとレジの番号が合いません（取込みID: {}、精算 {}、取込み日: {}、レジ: {}。この file のレジ: {}）。どちらが店のレジの資料かを確かめてください",
                other.import_id,
                other.settlement_no,
                other.imported_at,
                other.machine_no,
                settlement.machine_no
            )
        } else {
            "レジの番号が前の精算と合いません。レジの入替・初期化を確かめてください".to_string()
        };
        return Err(BizError::ImportError(message));
    }
    // 順 3: 同じ hash の active な取込み（今の重複の拒否のまま）
    if let Some(existing) = sales_repo::find_blocking_import_by_file_hash(conn, file_hash)? {
        return Err(BizError::ImportError(if in_commit {
            "このファイルは既に取込み済みです".to_string()
        } else {
            format!(
                "このファイルは取込み済みです（取込みID: {}、取込み日: {}）",
                existing.id, existing.imported_at
            )
        }));
    }
    // 順 4: 同じ精算の active な取込みで hash が違う（取り消した取込みは比べない）。
    // 名指す取込みID は文と error の構造の両方に入れる（画面が詳細への link を出す。55 UI-07-D18）
    if let Some((csv_import_id, _)) = sales_repo::find_active_imports_for_settlement(
        conn,
        &settlement.machine_no,
        settlement.settlement_no,
    )?
    .first()
    {
        return Err(BizError::SettlementConflict {
            message: format!(
                "同じ精算と思われる別の資料が既に取り込まれています（精算 {}、取込みID: {}）",
                settlement.settlement_no, csv_import_id
            ),
            csv_import_id: *csv_import_id,
        });
    }
    // 順 5: 精算日と精算回数の順の食い違い（active だけと比べる）
    let mismatched = sales_repo::list_active_settlements(conn)?
        .iter()
        .any(|other| {
            (other.settlement_no < settlement.settlement_no
                && other.settlement_date > settlement.settlement_date)
                || (other.settlement_no > settlement.settlement_no
                    && other.settlement_date < settlement.settlement_date)
        });
    if mismatched {
        return Err(BizError::ImportError(
            "レジの日付か番号が前の精算と合いません。レジの時計か、レジの入替・初期化を確かめてください"
                .to_string(),
        ));
    }
    Ok(())
}

/// 32 §15.3 手順 2: 全行が解析エラー（parsed_rows が 0 件かつ parse_errors が非空）
fn no_valid_rows(parse_result: &z004_parser::ParseResult) -> bool {
    parse_result.parsed_rows.is_empty() && !parse_result.parse_errors.is_empty()
}

/// 32 §15.3 手順 2・2a・2b・3: DB に依らない file の検査（全行の解析エラー・精算日の暦・精算の識別メタ・行数）。
/// 単独の preview と SD の読取り（37 §37.9 手順 10a）が同じ関数を通り、ここで拒まれる file は SD で回答を求めず、
/// 予定の精算にも数えない
pub(crate) fn check_parsed_file(
    parse_result: &z004_parser::ParseResult,
) -> Result<CachedSettlement, BizError> {
    // 2. 全行が解析エラー
    if no_valid_rows(parse_result) {
        return Err(BizError::ImportError(
            "有効なデータがありません".to_string(),
        ));
    }
    // 2a. 精算日の暦（今日より後は拒まず知らせる。32 の知らせ (b)）
    chrono::NaiveDate::parse_from_str(&parse_result.settlement_date, "%Y-%m-%d").map_err(|_| {
        BizError::ImportError(format!(
            "精算日が不正な日付です: {}",
            parse_result.settlement_date
        ))
    })?;
    // 2b. 順 1: 精算の識別メタ
    let settlement = settlement_identity(
        parse_result.settlement_metadata.as_ref(),
        &parse_result.settlement_date,
    )?;
    // 3. 行数
    if parse_result.total_data_lines > constants::CSV_IMPORT_LINE_LIMIT {
        return Err(BizError::ImportError(
            "データ行数が上限（10,000行）を超えています".to_string(),
        ));
    }
    Ok(settlement)
}

/// 知らせ (a): active な取込みとこの精算を合わせた最小から最大の間の欠けの区間（32）
pub(super) fn settlement_gaps(
    conn: &DbConnection,
    settlement_no: i64,
) -> Result<Vec<SettlementGap>, BizError> {
    let mut present: Vec<i64> = sales_repo::list_active_settlements(conn)?
        .iter()
        .map(|s| s.settlement_no)
        .collect();
    present.push(settlement_no);
    present.sort_unstable();
    present.dedup();
    Ok(missing_ranges(&present))
}

/// Z004ファイルを解析し、マスタ照合後のプレビューデータを返す
///
/// 業務テーブルへの書き込みなし（parse失敗時のoperation_log記録は例外）。
/// preview_token を生成して返す（キャッシュ保存はCMD層の責務）。
///
/// docs/function-design/32-biz-csv-import-service.md §15.3
pub fn parse_and_validate(
    conn: &DbConnection,
    req: CsvParseAndValidateRequest,
) -> Result<ParseValidateResult, BizError> {
    // 1. サイズガード
    if req.file_bytes.len() > constants::CSV_IMPORT_FILE_SIZE_LIMIT {
        return Err(BizError::import_file_too_large());
    }

    // 2. Stage 1: Parse（IO-02 委譲）
    let parse_result = match z004_parser::parse_z004(&req.file_bytes) {
        Ok(result) => result,
        Err(e) => {
            let msg = match &e {
                Z004ParseError::DecodeFailed(_) => {
                    "Z004ファイルの解析に失敗しました: CP932デコードエラー"
                }
                Z004ParseError::NoDataLines(_) => {
                    "Z004ファイルの解析に失敗しました: データ行がありません"
                }
                Z004ParseError::NoSettlementDate(_) => {
                    "Z004ファイルの解析に失敗しました: 精算日を抽出できません"
                }
                Z004ParseError::ImportError(_) => {
                    "Z004ファイルの解析に失敗しました: snapshot形式エラー"
                }
            };
            log_parse_failure(conn, msg);
            return Err(BizError::ImportError(msg.to_string()));
        }
    };

    // 全行の解析エラー・精算日・識別メタ・行数（SD の読取りと同じ関数）。全行の解析エラーだけを解析の失敗として記録する
    let settlement = check_parsed_file(&parse_result).inspect_err(|error| {
        if let (true, BizError::ImportError(message)) = (no_valid_rows(&parse_result), error) {
            log_parse_failure(conn, message);
        }
    })?;

    // 4. Stage 2: Validate。読んだ全部の行の番号を引く（0 個 0 円の行も確定の確かめ直しのために cache に残す）
    let matched_rows = lookup_rows(conn, &parse_result.parsed_rows)?;

    // 4d. parse_errors を ErrorRow にする（cache に残し、確定がそのまま書く）
    let error_rows: Vec<ErrorRow> = parse_result
        .parse_errors
        .iter()
        .map(|pe| ErrorRow {
            line_no: pe.line_no,
            normalized_jan: None,
            name: pe.raw_name.clone().unwrap_or_default(),
            raw_quantity: pe.raw_quantity.clone().unwrap_or_default(),
            raw_amount: pe.raw_amount.clone().unwrap_or_default(),
            error_type: match pe.error_type {
                ParseErrorType::InvalidFormat => CsvImportErrorType::InvalidFormat,
                ParseErrorType::InvalidJan => CsvImportErrorType::InvalidJan,
                ParseErrorType::InvalidNumber => CsvImportErrorType::InvalidNumber,
            },
            error_message: pe.error_message.clone(),
        })
        .collect();

    // 正常な行が全て 0 の file も明細のない取込みとして受ける（ADR D4。空の拒否はしない）

    // 5. Stage 3: Preview
    // 5a. 順 2〜5（順 3 は file_hash の重複）。同じ精算日の別の精算は確認なしに進む（ADR D4）
    check_settlement_rules(conn, &settlement, &parse_result.file_hash, false)?;
    // 4a-c. 行を分ける（確定の TX と SD の読取りと同じ関数。32 §15.3 手順 4）
    let window = offset_window(
        conn,
        settlement.settlement_no,
        &settlement.settlement_date,
        &[],
    )?;
    let classes = classify_rows(conn, &matched_rows, &window, None)?;
    // 5b. 知らせ
    let settlement_gaps = settlement_gaps(conn, settlement.settlement_no)?;
    let settlement_date_after_today = parse_result.settlement_date.as_str() > req.today.as_str();

    // 5c. PreviewData 構築
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let (matched_summary, error_summary) = summarize(&matched_rows, &classes, &error_rows);

    let preview_data = PreviewData {
        file_info: FileInfo {
            filename: req.filename,
            settlement_date: parse_result.settlement_date,
            file_hash: parse_result.file_hash,
        },
        matched_summary,
        unresolved_rows: unresolved_rows(&matched_rows, &classes),
        error_summary,
        settlement_gaps,
        settlement_date_after_today,
        preview_created_at: now,
    };

    // 6. preview_token 生成
    let preview_token = Uuid::new_v4().to_string();

    Ok(ParseValidateResult {
        preview_data,
        preview_token,
        matched_rows,
        error_rows,
        settlement,
    })
}

/// 分けた行から、紐付け成功の件数と金額（品に付いた行だけ）とエラーの要約を作る（32 §15.3 手順 5c）。
/// items は最大100件で、invalid_jan の行を line_no の昇順で先に選び、残りの枠を他の行から line_no の昇順で埋め、
/// 選んだ items を line_no の昇順で並べる。相殺の疑いの件数は全件から数え、items から外れた割当の不一致の行は
/// 件数の枠を掛けずに全部渡す（55 §55.5 の入口）
pub(crate) fn summarize(
    rows: &[MatchedRow],
    classes: &[RowClass],
    parse_errors: &[ErrorRow],
) -> (MatchedSummary, ErrorSummary) {
    let mut matched = MatchedSummary {
        count: 0,
        total_amount: 0,
    };
    let mut errors: Vec<ErrorRow> = Vec::new();
    for (row, class) in rows.iter().zip(classes) {
        match class {
            RowClass::Attached { .. } => {
                matched.count += 1;
                matched.total_amount += i64::from(row.amount);
            }
            RowClass::Error(error) => errors.push(error.clone()),
            RowClass::Unresolved(_) | RowClass::Excluded => {}
        }
    }
    errors.extend(parse_errors.iter().cloned());
    let mut items = errors.clone();
    items.sort_by_key(|r| (r.error_type != CsvImportErrorType::InvalidJan, r.line_no));
    items.truncate(100);
    items.sort_by_key(|r| r.line_no);
    let unlisted_assignment_mismatches = errors
        .iter()
        .filter(|r| {
            r.error_type == CsvImportErrorType::AssignmentMismatch
                && !items.iter().any(|item| item.line_no == r.line_no)
        })
        .cloned()
        .collect();
    let summary = ErrorSummary {
        count: errors.len(),
        possible_offset_count: errors
            .iter()
            .filter(|r| r.error_type == CsvImportErrorType::PossibleOffset)
            .count(),
        items,
        unlisted_assignment_mismatches,
    };
    (matched, summary)
}

/// parse失敗時の操作ログ記録（best-effort）
fn log_parse_failure(conn: &DbConnection, message: &str) {
    let log = NewOperationLog {
        operation_type: "csv_import_parse_failed".to_string(),
        summary: message.to_string(),
        detail_json: None,
    };
    if let Err(e) = system_repo::insert_operation_log(conn, &log) {
        tracing::warn!(error = %e, "操作ログ記録に失敗");
    }
}
