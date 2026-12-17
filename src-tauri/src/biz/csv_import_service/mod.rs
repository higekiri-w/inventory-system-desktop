//! BIZ-03: CSV取込みパイプライン
//!
//! ARCHITECTURE.md タスク仕様 BIZ-03 + docs/function-design/32-biz-csv-import-service.md に基づく実装。
//! 4段階パイプライン: Parse → Validate → Preview → Commit。
//! キャッシュ管理はCMD層の責務（BIZ層はキャッシュを保持しない）。

mod commit;
mod list;
mod parse;
mod rollback;
mod rows;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

/// 欠けた精算回数の区間（32 の知らせ、40 の `SettlementPendingHint.missing`。1 つの番号なら from = to）
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SettlementGap {
    pub from: i64,
    pub to: i64,
}

/// 昇順で重複の無い精算回数の並びの間の欠けを、連続した区間にまとめて昇順で返す
/// （区間の数は欠けた番号の数に依らない。32）
pub(crate) fn missing_ranges(present: &[i64]) -> Vec<SettlementGap> {
    present
        .windows(2)
        .filter(|pair| pair[1] - pair[0] > 1)
        .map(|pair| SettlementGap {
            from: pair[0] + 1,
            to: pair[1] - 1,
        })
        .collect()
}

/// Z004 の取込みの確定がこの商品の在庫を動かすか（D-148 (2)・D-188、31 §12.4）。
///
/// 返品・交換（`create_return` の、選んだ品）と Z004 の確定（`rows.rs` の行を書く関数の、付いた品）が同じこの関数を
/// 通る。商品が在庫連動で、その販売番号（店内コード、無ければ元JAN）が Z004 に現れうる形（23 §13.5 の
/// `normalize_jan` の `Ok(Some)` の値の形: 8 桁か 13 桁の数字で、全桁 0 でない。検査数字は見ない。D-166）のときだけ
/// true。同じ元JAN の仲間の数は見ない（D-188 が D-166 の「その JAN の品が 1 品だけ」を置き換えた）。`plu_target` は見ない
pub(crate) fn z004_moves_stock(product: &Product) -> bool {
    let Some(number) = product
        .instore_code
        .as_deref()
        .or(product.jan_code.as_deref())
    else {
        return false;
    };
    matches!(number.len(), 8 | 13)
        && number.bytes().all(|b| b.is_ascii_digit())
        && number.bytes().any(|b| b != b'0')
        && product.pos_stock_sync
}

// CMD層が使用する API を一元化するため、各処理の再エクスポートを維持
#[allow(unused_imports)]
pub use commit::commit_csv_import;
#[allow(unused_imports)]
pub use list::{get_csv_import_record, list_csv_imports};
pub(crate) use parse::check_parsed_file;
#[allow(unused_imports)]
pub use parse::parse_and_validate;
#[allow(unused_imports)]
pub use rollback::{preview_rollback_csv_import, rollback_csv_import};
pub(crate) use rows::{classify_rows, lookup_rows, offset_window, unresolved_rows, RowClass};

use crate::biz::instore_code::{AssignmentRefusal, NumberCandidate};
use crate::db::product_repo::Product;
use serde::Serialize;

// ---------------------------------------------------------------------------
// 型定義（設計書 §15.2 準拠、15型）
// ---------------------------------------------------------------------------

/// parse_and_validate のリクエスト
#[derive(Debug)]
pub struct CsvParseAndValidateRequest {
    /// Z004ファイルの生バイト列
    pub file_bytes: Vec<u8>,
    /// ファイル名（csv_imports.filename に記録する表示用）
    pub filename: String,
    /// CMD が渡す PC の今日（YYYY-MM-DD。精算日が今日より後の知らせ。BIZ は時計を読まない）
    pub today: String,
}

/// parse_and_validate の結果
#[derive(Debug)]
pub struct ParseValidateResult {
    /// フロントエンドに返すプレビューデータ
    pub preview_data: PreviewData,
    /// CMD層がキャッシュキーとして使用するUUID v4
    pub preview_token: String,
    /// CMD層がキャッシュに保存する（フロントエンドには返さない）。読んだ全部の行と、番号を引いた結果
    pub matched_rows: Vec<MatchedRow>,
    /// CMD層がキャッシュに保存する（フロントエンドには返さない）。IO-02 の解析の行エラーだけ
    /// （番号を引いた結果の行エラーは、確定が行を分ける関数で求め直す）
    pub error_rows: Vec<ErrorRow>,
    /// CMD層がキャッシュに保存する（順 1 を通った精算の識別メタ）
    pub settlement: CachedSettlement,
}

/// フロントエンドに返すプレビューデータ
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct PreviewData {
    pub file_info: FileInfo,
    pub matched_summary: MatchedSummary,
    /// 選ぶ行（候補が 2 品以上で、数量か金額が 0 でない行。行番号の昇順）
    pub unresolved_rows: Vec<UnresolvedRow>,
    pub error_summary: ErrorSummary,
    /// 知らせ (a): 取り込まれていない精算回数の区間（昇順。取込みを止めない）
    pub settlement_gaps: Vec<SettlementGap>,
    /// 知らせ (b): 精算日が PC の今日より後
    pub settlement_date_after_today: bool,
    pub preview_created_at: String,
}

/// ファイル情報
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct FileInfo {
    pub filename: String,
    /// YYYY-MM-DD
    pub settlement_date: String,
    /// SHA-256 hex、小文字64文字
    pub file_hash: String,
}

/// マッチ成功サマリ（品に付いた行だけ。選ぶ前の行は数えない。32 §15.3 手順 5c）
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct MatchedSummary {
    /// 紐付け成功件数
    pub count: usize,
    /// 品に付いた行の amount 合計
    pub total_amount: i64,
}

/// エラーサマリ
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct ErrorSummary {
    /// エラー行の総数
    pub count: usize,
    /// 最大100件（UI表示の上限）
    pub items: Vec<ErrorRow>,
    /// 相殺の疑いの行の件数（items に依らず全件から数える。55 §55.5 の確認の入口）
    pub possible_offset_count: usize,
    /// items から外れた割当の不一致の行（件数の枠を掛けない。55 §55.5 の復元の画面の入口と一緒に出す）
    pub unlisted_assignment_mismatches: Vec<ErrorRow>,
}

/// 読んだ 1 行と、番号を引いた結果（サーバ側キャッシュに保持、フロントエンドには送らない。32 §15.2 の `CachedPreview`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedRow {
    /// Z004の行番号（1始まり）
    pub line_no: usize,
    /// IO-02 が正規化した番号（形は 23 §13.5。確定の TX で今の候補を引き直す）
    pub normalized_jan: String,
    /// Z004 上の商品名（行エラーの元行に写す）
    pub name: String,
    /// レジの数量のまま（符号つき。正=販売、負=返品）。品に付いた後にその品の単位で換える
    pub quantity: i32,
    pub amount: i32,
    /// 番号を引いた結果（30 §4.3。単独・選ぶ・該当なし・割当不一致を区別する）
    pub candidates: RowCandidates,
}

/// 番号を引いた結果（30 §4.3 の `find_products_by_sales_number` を候補の形にしたもの）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowCandidates {
    /// 候補の集合（0 件は未登録、1 件は単独、2 件以上は共有の元JAN）
    Products(Vec<NumberCandidate>),
    /// 割当が合わない（元JAN の検索で救済しない）
    Refused(AssignmentRefusal),
}

/// 選ぶ行（55 §55.2。元JAN・行番号・数量・金額と、候補の不変キー・品名・店内コード）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct UnresolvedRow {
    pub line_no: usize,
    pub normalized_jan: String,
    /// レジの数量（符号つき）
    pub quantity: i32,
    pub amount: i32,
    pub candidates: Vec<NumberCandidate>,
}

/// 選ぶ行への回答（41 §17.5。`{line_no, product_code}` か `{line_no, undecidable: true}` のどちらかだけ）
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(untagged)]
pub enum RowAnswer {
    Product(ProductAnswer),
    Undecidable(UndecidableAnswer),
}

/// その行の全量を 1 品に付ける
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct ProductAnswer {
    pub line_no: usize,
    pub product_code: String,
}

/// この行は決められない（`undecidable` は true だけを受ける。false は確定が拒む）
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct UndecidableAnswer {
    pub line_no: usize,
    pub undecidable: bool,
}

impl RowAnswer {
    pub(crate) fn line_no(&self) -> usize {
        match self {
            Self::Product(answer) => answer.line_no,
            Self::Undecidable(answer) => answer.line_no,
        }
    }
}

/// エラー行（フロント送信 + キャッシュ兼用）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct ErrorRow {
    pub line_no: usize,
    /// JAN正規化前にエラーならNone
    pub normalized_jan: Option<String>,
    pub name: String,
    pub raw_quantity: String,
    pub raw_amount: String,
    /// pos-tables §12a の種別
    pub error_type: CsvImportErrorType,
    /// 利用者向け日本語メッセージ
    pub error_message: String,
}

/// commit_csv_import のリクエスト（CMD層が組み立て）
#[derive(Debug)]
pub struct CommitRequest {
    /// CMD層がキャッシュから復元したデータ
    pub cached_data: CachedPreview,
    /// 選ぶ行ごとの回答（選ぶ行が無ければ空）
    pub answers: Vec<RowAnswer>,
    /// CMD が渡す PC の今日（知らせのため）
    pub today: String,
}

/// 精算の識別メタ（parse の時点で順 1 を通った値。確定の TX はこれで順 1〜5 を取り直す）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedSettlement {
    pub settled_at: Option<String>,
    pub machine_no: String,
    pub settlement_no: i64,
    pub settlement_date: String,
}

/// サーバ側メモリキャッシュ（CMD層の AppState で管理）
#[derive(Debug, Clone)]
pub struct CachedPreview {
    /// キャッシュ作成時刻（有効期限判定に使用）
    pub created_at: std::time::Instant,
    pub matched_rows: Vec<MatchedRow>,
    pub error_rows: Vec<ErrorRow>,
    /// フロントエンドに返した内容のコピー
    pub preview_data: PreviewData,
    pub settlement: CachedSettlement,
}

/// commit_csv_import の結果
#[derive(Debug, Serialize, specta::Type)]
pub struct ImportResult {
    pub csv_import_id: i64,
    /// "completed" / "completed_partial"
    pub status: crate::db::sales_repo::CsvImportStatus,
    pub total_items: i64,
    pub total_amount: i64,
    pub skipped_count: i64,
    pub settlement_gaps: Vec<SettlementGap>,
    pub settlement_date_after_today: bool,
    /// 求め直しの後に要再確認になった商品（40）
    pub recheck_targets: Vec<crate::biz::stocktake_service::CountRecoveryTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CsvImportErrorType {
    UnmatchedProduct,
    InvalidFormat,
    InvalidJan,
    InvalidNumber,
    /// 相殺の疑い（共有の元JAN の 0 個 0 円の行。32 §15.3 手順 4b）
    PossibleOffset,
    /// この行は決められない（選ぶ行への回答）
    Undecidable,
    /// 復元後の割当不一致（32 §15.3 手順 4a）
    AssignmentMismatch,
}

impl CsvImportErrorType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnmatchedProduct => "unmatched_product",
            Self::InvalidFormat => "invalid_format",
            Self::InvalidJan => "invalid_jan",
            Self::InvalidNumber => "invalid_number",
            Self::PossibleOffset => "possible_offset",
            Self::Undecidable => "undecidable",
            Self::AssignmentMismatch => "assignment_mismatch",
        }
    }

    fn from_db(value: &str) -> Result<Self, crate::db::DbError> {
        match value {
            "unmatched_product" => Ok(Self::UnmatchedProduct),
            "invalid_format" => Ok(Self::InvalidFormat),
            "invalid_jan" => Ok(Self::InvalidJan),
            "invalid_number" => Ok(Self::InvalidNumber),
            "possible_offset" => Ok(Self::PossibleOffset),
            "undecidable" => Ok(Self::Undecidable),
            "assignment_mismatch" => Ok(Self::AssignmentMismatch),
            other => Err(crate::db::DbError::QueryFailed(format!(
                "unknown csv import error type: {other}"
            ))),
        }
    }
}

/// CSV取込み記録詳細の wire DTO。
///
/// docs/function-design/32-biz-csv-import-service.md §15.6a
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct CsvImportRecordDetail {
    pub settled_at: Option<String>,
    pub id: i64,
    pub filename: String,
    pub settlement_date: String,
    pub total_items: i64,
    pub total_amount: i64,
    pub skipped_count: i64,
    pub status: crate::db::sales_repo::CsvImportStatus,
    pub imported_at: String,
    pub items: Vec<crate::db::sales_repo::CsvImportRecordDetailItem>,
    pub error_rows: Vec<ErrorRow>,
    pub movements: Vec<crate::db::inventory_repo::MovementRecord>,
}

/// rollback_csv_import の結果（補償の movement は作らない。ADR D7）
#[derive(Debug, Serialize, specta::Type)]
pub struct RollbackResult {
    pub success: bool,
    pub voided_sale_count: u64,
    pub voided_movement_count: usize,
    /// 求め直しの後に要再確認になった商品（40）
    pub recheck_targets: Vec<crate::biz::stocktake_service::CountRecoveryTarget>,
}

/// preview_rollback_csv_import の結果（取消の前の読取り。何も書かない。32 §15.6b）
#[derive(Debug, Serialize, specta::Type)]
pub struct RollbackPreview {
    pub csv_import_id: i64,
    /// 取り込み直す精算の番号（この取込みの精算回数）
    pub settlement_no: i64,
    /// 取り消した後に要再確認である商品（取消の結果と同じ作り方。取り消す前から要再確認の商品を含む。40）
    pub recheck_targets: Vec<crate::biz::stocktake_service::CountRecoveryTarget>,
    /// この取込みの精算が完了の後の比較の範囲に入る完了した棚卸し（範囲による候補。完了の日時の昇順。35）
    pub affected_stocktakes: Vec<AffectedStocktake>,
}

/// 取消で記録の詳細の差異・ロス原価・参考の差が変わることがある完了した棚卸し（32 §15.6b）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct AffectedStocktake {
    pub stocktake_id: i64,
    pub completed_at: String,
}
