// 第4段階（POS連携）の定数定義
// docs・BIZ・CMD で同一値を参照するため一元管理

// --- Pagination ---
/// 一覧系IO層で共有する per_page の最大値（D-031）。
pub const PAGINATION_MAX_PER_PAGE: u32 = 200;

// --- CSV取込み ---
/// 商品 CSV の取込み上限。画面の MB 表記は 1024 × 1024 バイト。
pub(crate) const CSV_IMPORT_FILE_SIZE_LIMIT_MB: usize = 20;
pub const CSV_IMPORT_FILE_SIZE_LIMIT: usize = CSV_IMPORT_FILE_SIZE_LIMIT_MB * 1024 * 1024;

// --- 商品マスタ ---
/// 商品コードの長さ上限（BIZ-01-D5）。
///
/// UTF-16 code unit で数える。画面も同じ数え方にし、登録できる商品コードを
/// 探す欄でも打てるようにする（D-151）。
pub const PRODUCT_CODE_MAX_LEN: usize = 100;

// --- 入力の上限と安全な整数の範囲（10-common-rules.md SPEC-UNIT-D11 の続き (a)） ---
/// 1 明細の数量の上限（入庫・廃棄・振替の数量。長さは cm）
pub const MAX_LINE_QUANTITY: i64 = 9_999_999;

/// 在庫の絶対値の上限（計算の後の値を含む。長さは cm）
pub const MAX_STOCK_QUANTITY: i64 = 999_999_999;

/// 売価の上限（円）
pub const MAX_SELLING_PRICE: i64 = 999_999;

/// 原価の上限（1/100 円。999999.99 円。SPEC-UNIT-D5）
pub const MAX_COST_PRICE_CENTI: i64 = 99_999_999;

/// JavaScript の number で正確に運べる整数の絶対値の上限（2^53 - 1）
pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
