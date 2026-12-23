//! DB接続管理・リポジトリモジュール群
//!
//! 20-io-product-repo.md §2 に基づく実装。
//! IO-01: SQLiteデータアクセス層

// モジュール宣言（アルファベット順）
pub mod disposal_repo;
pub(crate) mod instore_code_repo;
pub mod inventory_common;
pub mod inventory_repo;
pub mod migration;
mod migration_tx;
pub mod product_repo;
pub mod receiving_repo;
pub mod stocktake_repo;
pub mod system_repo;
pub mod transfer_repo;

// 内部モジュール（非公開）
pub(crate) mod receiving_draft_repo;
mod schema_v_base;

#[cfg(test)]
pub(crate) mod test_support;

// BIZ/CMD層で使用する型の集約点として re-export を維持し、未参照シンボルを許可する
#[allow(unused_imports)]
pub use disposal_repo::{
    DisposalRecordDetail, DisposalRecordSummary, InventoryRecordQuery, InventoryRecordSummary,
    NewDisposalItem, NewDisposalRecord,
};
#[allow(unused_imports)]
pub use inventory_common::ListQuery;
#[allow(unused_imports)]
pub use inventory_repo::{
    MovementQuery, MovementRecord, MovementSourceLink, MovementType, NewMovement, ReferenceType,
};
#[allow(unused_imports)]
pub use product_repo::{
    Department, NewPriceHistory, NewProduct, Product, ProductSearchQuery, ProductUpdates,
    ProductWithRelations, SortKey, SortOrder, StockDetail, Supplier,
};
#[allow(unused_imports)]
pub use receiving_repo::{
    NewReceivingItem, NewReceivingRecord, ReceivingRecordDetail, ReceivingRecordDetailItem,
    ReceivingRecordWithSupplier,
};
#[allow(unused_imports)]
pub use stocktake_repo::{
    LastStocktakeSummary, NewStocktakeItem, ProductForStocktake, Stocktake, StocktakeItem,
    StocktakeItemRow, StocktakeProgress, UncountedItem,
};
#[allow(unused_imports)]
pub use system_repo::{AppSetting, NewOperationLog, OperationLog};

use std::fmt;

/// DB接続の型エイリアス
///
/// 20-io-product-repo.md に基づく。rusqlite::Connection をそのまま使う。
/// トランザクション管理はBIZ層が conn.transaction() で制御する。
pub type DbConnection = rusqlite::Connection;

/// DB層のエラー型
///
/// 20-io-product-repo.md §2.10
#[derive(Debug)]
pub enum DbError {
    /// DB接続の確立に失敗
    ConnectionFailed(String),
    /// PRAGMA設定に失敗
    PragmaFailed(String),
    /// マイグレーション実行に失敗
    MigrationFailed(String),
    /// SQLクエリ実行に失敗
    QueryFailed(String),
    /// 主キーまたはユニーク制約違反
    DuplicateKey(String),
    /// 外部キー制約違反
    ForeignKeyViolation(String),
    /// レコードが見つからない
    NotFound,
    /// DB の schema 版がアプリの扱える最大より新しい（MNT-03-D11）
    SchemaNewerThanApp { db_version: i64, app_max: i64 },
    /// DB の schema 版が起点より前（畳む前の開発用の DB か控え。22 §3）
    SchemaOlderThanBase { db_version: i64 },
}

impl DbError {
    /// 入力やパスを含む詳細を診断ログに残さず、失敗の種類だけを伝える。
    pub(crate) fn category(&self) -> &'static str {
        match self {
            Self::ConnectionFailed(_) => "ConnectionFailed",
            Self::PragmaFailed(_) => "PragmaFailed",
            Self::MigrationFailed(_) => "MigrationFailed",
            Self::QueryFailed(_) => "QueryFailed",
            Self::DuplicateKey(_) => "DuplicateKey",
            Self::ForeignKeyViolation(_) => "ForeignKeyViolation",
            Self::NotFound => "NotFound",
            Self::SchemaNewerThanApp { .. } => "SchemaNewerThanApp",
            Self::SchemaOlderThanBase { .. } => "SchemaOlderThanBase",
        }
    }
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::ConnectionFailed(msg) => write!(f, "DB接続エラー: {}", msg),
            DbError::PragmaFailed(msg) => write!(f, "PRAGMA設定エラー: {}", msg),
            DbError::MigrationFailed(msg) => write!(f, "マイグレーションエラー: {}", msg),
            DbError::QueryFailed(msg) => write!(f, "クエリ実行エラー: {}", msg),
            DbError::DuplicateKey(key) => write!(f, "重複キー: {}", key),
            DbError::ForeignKeyViolation(msg) => write!(f, "外部キー制約違反: {}", msg),
            DbError::NotFound => write!(f, "レコードが見つかりません"),
            DbError::SchemaOlderThanBase { db_version } => write!(
                f,
                "このデータは、使い始める前の版のアプリで作ったものなので開けません（データの版: {db_version}）"
            ),
            DbError::SchemaNewerThanApp {
                db_version,
                app_max,
            } => write!(
                f,
                "データの版がこのアプリより新しいため開けません（データの版: {}、このアプリが扱える版: {}）",
                db_version, app_max
            ),
        }
    }
}

impl std::error::Error for DbError {}

/// rusqlite::Error → DbError の変換
///
/// SQLiteのエラーコードに基づいて適切なDbErrorバリアントに変換する:
/// - SQLITE_CONSTRAINT_PRIMARYKEY (1555) / SQLITE_CONSTRAINT_UNIQUE (2067) → DuplicateKey
/// - SQLITE_CONSTRAINT_FOREIGNKEY (787) → ForeignKeyViolation
/// - その他 → QueryFailed
impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        match &err {
            rusqlite::Error::SqliteFailure(sqlite_err, msg) => {
                let code = sqlite_err.extended_code;
                if code == 1555 || code == 2067 {
                    // SQLITE_CONSTRAINT_PRIMARYKEY / SQLITE_CONSTRAINT_UNIQUE
                    DbError::DuplicateKey(msg.clone().unwrap_or_default())
                } else if code == 787 {
                    // SQLITE_CONSTRAINT_FOREIGNKEY
                    DbError::ForeignKeyViolation(msg.clone().unwrap_or_default())
                } else {
                    DbError::QueryFailed(err.to_string())
                }
            }
            _ => DbError::QueryFailed(err.to_string()),
        }
    }
}

/// ページネーション付き検索結果
///
/// 20-io-product-repo.md §2.10
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct PaginatedResult<T> {
    pub items: Vec<T>,
    pub total_count: u32,
    pub page: u32,
    pub per_page: u32,
}

/// DB接続を初期化する
///
/// 20-io-product-repo.md §2.2:
/// SQLiteファイルを開き、PRAGMA設定とマイグレーションを実行して、
/// 使用可能な接続を返す。
pub fn init_database(db_path: &str) -> Result<DbConnection, DbError> {
    // 1. ファイルを開く（なければ新規作成）
    let conn = rusqlite::Connection::open(db_path)
        .map_err(|e| DbError::ConnectionFailed(e.to_string()))?;

    configure_database(conn, db_path)
}

/// 既存DBのみを開く。障害復旧経路で空DBを新規生成しないための NO_CREATE 接続。
pub(crate) fn open_existing_database(db_path: &str) -> Result<DbConnection, DbError> {
    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|e| DbError::ConnectionFailed(e.to_string()))?;
    // 起点より小さい版（版の無い 0 と負も）の file に起点の表を作ると、壊れた控えの復元が空の DB で成功する
    let db_version = migration::read_current_version_without_ddl(&conn)?;
    if db_version < migration::BASE_VERSION {
        return Err(DbError::SchemaOlderThanBase { db_version });
    }
    configure_database(conn, db_path)
}

/// DB を開いて PRAGMA だけを設定する（migrate はしない）
///
/// 起動の DB の準備が、版の読み → migration の前の控え → `migrate_database` の順に呼ぶ
/// （22-mnt-migration.md §25 MNT-03-D26）。
pub(crate) fn open_configured_database(db_path: &str) -> Result<DbConnection, DbError> {
    let conn = rusqlite::Connection::open(db_path)
        .map_err(|e| DbError::ConnectionFailed(e.to_string()))?;
    apply_pragmas(&conn)?;
    Ok(conn)
}

fn configure_database(conn: DbConnection, db_path: &str) -> Result<DbConnection, DbError> {
    apply_pragmas(&conn)?;
    migrate_database(&conn, db_path)?;
    Ok(conn)
}

fn apply_pragmas(conn: &DbConnection) -> Result<(), DbError> {
    // 2. PRAGMA foreign_keys = ON
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| DbError::PragmaFailed(format!("foreign_keys: {}", e)))?;

    // 3. PRAGMA journal_mode = WAL
    conn.execute_batch("PRAGMA journal_mode = WAL;")
        .map_err(|e| DbError::PragmaFailed(format!("journal_mode: {}", e)))?;

    // 4. PRAGMA busy_timeout = 5000
    conn.execute_batch("PRAGMA busy_timeout = 5000;")
        .map_err(|e| DbError::PragmaFailed(format!("busy_timeout: {}", e)))
}

/// migrate して初期化完了のログを出す（`configure_database` の手順 5・6）
pub(crate) fn migrate_database(conn: &DbConnection, db_path: &str) -> Result<(), DbError> {
    // 5. マイグレーション実行（MNT-03）
    migration::migrate(conn)?;

    // 6. 初期化完了ログ（§70.7.4）
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_versions",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    tracing::info!(schema_version, db_path, "DB初期化完了");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DB初期化が成功し、PRAGMAが正しく設定されること
    #[test]
    fn test_init_database_req903_pragmas() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();

        // PRAGMA foreign_keys = ON
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fk, 1, "foreign_keys should be ON");

        // PRAGMA journal_mode = WAL
        let journal: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal, "wal", "journal_mode should be WAL");

        // PRAGMA busy_timeout = 5000
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(timeout, 5000, "busy_timeout should be 5000");
    }

    /// 同じDBに対して2回初期化しても成功すること（再マイグレーションスキップ）
    #[test]
    fn test_init_database_req903_twice_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let _conn1 = init_database(db_path.to_str().unwrap()).unwrap();
        drop(_conn1);
        let _conn2 = init_database(db_path.to_str().unwrap()).unwrap();
    }

    /// DbError の From<rusqlite::Error> 変換テスト
    #[test]
    fn test_db_error_req903_from_rusqlite_duplicate_key() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let conn = init_database(db_path.to_str().unwrap()).unwrap();

        // 同じPKで2回INSERTして DuplicateKey エラーを発生させる
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('test_key', 'v1', '2026-04-03T00:00:00')",
            [],
        )
        .unwrap();

        let result = conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('test_key', 'v2', '2026-04-03T00:00:00')",
            [],
        );

        let err: DbError = result.unwrap_err().into();
        assert!(
            matches!(err, DbError::DuplicateKey(_)),
            "重複キーエラーが DuplicateKey に変換されるべき: {:?}",
            err
        );
    }

    #[test]
    fn test_open_existing_database_req903_never_creates_missing_file() {
        // REQ-903 / MNT-03-D4 / Matrix M6
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.db");
        assert!(open_existing_database(path.to_str().unwrap()).is_err());
        assert!(!path.exists(), "NO_CREATE open must not create an empty DB");
    }
}
