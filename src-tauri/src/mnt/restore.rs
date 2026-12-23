//! MNT-01-D1/D4/D5: crash-consistent restore transaction and startup reconciliation.

use crate::constants::{PLU_EXPORT_LIMIT, SCANNING_PLU_MEMORY_START};
use crate::db::instore_code_repo::{
    self, AllocationTables, NumberPairRule, NumberUse, ISSUE_BASELINE_KEY, ISSUE_WAIT_KEY,
    PLU_EXPORT_ID_KEY, RESTORE_JAN_CLEARED_PRODUCTS_KEY, RESTORE_MISSING_PRODUCTS_KEY,
    RESTORE_SALES_REIMPORT_SINCE_KEY,
};
use crate::db::plu_slot_repo::{
    self, parse_settlement_no, PluSlot, SNAPSHOT_AT_KEY, SNAPSHOT_SETTLEMENT_NO_KEY,
    SNAPSHOT_UNRECORDED_CODES_KEY, SNAPSHOT_WAIT_NEXT_CLOSE_KEY,
};
use crate::db::product_repo::{ProductStockUnit, ProductTaxRate, ProductWithRelations};
use crate::db::{self, DbConnection, DbError, NewOperationLog};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MANIFEST_SUFFIX: &str = ".restore_manifest";
const MANIFEST_TEMP_SUFFIX: &str = ".restore_manifest.tmp";
const BACKUP_SUFFIX: &str = ".restore_backup";
const RESTORE_OPERATION: &str = "backup_restore";

#[derive(Debug)]
pub enum RestoreError {
    Recovered(String),
    Unrecoverable(String),
    DurabilityUnknown(String),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Recovered(message)
            | Self::Unrecoverable(message)
            | Self::DurabilityUnknown(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for RestoreError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ManifestPhase {
    Active,
    Committed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RestoreManifest {
    attempt_id: String,
    original_files: BTreeSet<String>,
    phase: ManifestPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconcileState {
    Clean,
    Recovered,
    CommittedPendingLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogClassification {
    NoMatch,
    AlreadyPresent,
    Failed,
}

#[derive(Clone)]
struct RestorePaths {
    main: PathBuf,
    wal: PathBuf,
    shm: PathBuf,
    main_backup: PathBuf,
    wal_backup: PathBuf,
    shm_backup: PathBuf,
    manifest: PathBuf,
    manifest_temp: PathBuf,
}

impl RestorePaths {
    fn new(db_path: &Path) -> Self {
        let named = |suffix: &str| PathBuf::from(format!("{}{suffix}", db_path.display()));
        Self {
            main: db_path.to_path_buf(),
            wal: named("-wal"),
            shm: named("-shm"),
            main_backup: named(BACKUP_SUFFIX),
            wal_backup: named(&format!("-wal{BACKUP_SUFFIX}")),
            shm_backup: named(&format!("-shm{BACKUP_SUFFIX}")),
            manifest: named(MANIFEST_SUFFIX),
            manifest_temp: named(MANIFEST_TEMP_SUFFIX),
        }
    }

    fn triples(&self) -> [(&'static str, &Path, &Path); 3] {
        [
            ("main", &self.main, &self.main_backup),
            ("wal", &self.wal, &self.wal_backup),
            ("shm", &self.shm, &self.shm_backup),
        ]
    }
}

/// file 操作の差し替え口（restore と backup の公開で共有する。71 §71.4.1）
pub(super) trait RestoreFileOps {
    fn try_exists(&self, path: &Path) -> std::io::Result<bool>;
    fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()>;
    fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()>;
    /// 既存の file を置き換えずに `source` を `destination` へ移す（71 §71.4.1）。
    /// 既存の注入の型は本物の操作へ委ねる
    fn publish_no_replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
        StdRestoreFileOps.publish_no_replace(source, destination)
    }
    fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64>;
    fn remove_file(&self, path: &Path) -> std::io::Result<()>;
    fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()>;
    fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>>;
    fn sync_file(&self, path: &Path) -> std::io::Result<()>;
    fn sync_parent(&self, path: &Path) -> std::io::Result<()>;
    fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error>;
    /// 既存の entry があれば失敗する copy（`create_new` で開いて `io::copy`。sync は呼ぶ側。
    /// 71 §71.11.4 手順 4d・§71.11.5a 手順 5）。既存の注入の型は本物の操作へ委ねる
    fn copy_new(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
        StdRestoreFileOps.copy_new(source, destination)
    }
}

pub(super) struct StdRestoreFileOps;

impl RestoreFileOps for StdRestoreFileOps {
    fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
        path.try_exists()
    }
    fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
        std::fs::rename(source, destination)
    }
    fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
        #[cfg(not(windows))]
        {
            std::fs::rename(source, destination)
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{
                MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
            };
            let source: Vec<u16> = source
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let destination: Vec<u16> = destination
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let result = unsafe {
                MoveFileExW(
                    source.as_ptr(),
                    destination.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            };
            if result == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    }
    fn publish_no_replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
        // 置き換えない移動は IO の 1 か所が持つ（71 §71.4.1、29 §29.9.1）
        crate::io::move_no_replace(source, destination)
    }
    fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
        std::fs::copy(source, destination)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }
    fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        file.write_all(bytes)
    }
    fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        File::open(path)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    fn sync_file(&self, path: &Path) -> std::io::Result<()> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?
            .sync_all()
    }
    fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| std::io::Error::other("path has no parent"))?;
        #[cfg(not(windows))]
        {
            File::open(parent)?.sync_all()
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Foundation::{
                CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE,
            };
            use windows_sys::Win32::Storage::FileSystem::{
                CreateFileW, FlushFileBuffers, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE,
                FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            let parent: Vec<u16> = parent
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let handle = unsafe {
                CreateFileW(
                    parent.as_ptr(),
                    GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error());
            }
            let flushed = unsafe { FlushFileBuffers(handle) };
            let error = if flushed == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            unsafe { CloseHandle(handle) };
            match error {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
    }
    fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
    }
    fn copy_new(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
        // 既存の entry（reparse point・dangling link を含む）を開かず・上書きしない
        let mut input = File::open(source)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)?;
        std::io::copy(&mut input, &mut output)
    }
}

fn io_message(context: &str, error: impl fmt::Display) -> String {
    format!("{context}: {error}")
}

fn exists(ops: &dyn RestoreFileOps, path: &Path) -> Result<bool, RestoreError> {
    ops.try_exists(path)
        .map_err(|error| RestoreError::Unrecoverable(io_message("ファイル存在確認に失敗", error)))
}

fn remove_if_exists(ops: &dyn RestoreFileOps, path: &Path) -> std::io::Result<bool> {
    if ops.try_exists(path)? {
        ops.remove_file(path)?;
        return Ok(true);
    }
    Ok(false)
}

fn write_manifest(
    ops: &dyn RestoreFileOps,
    paths: &RestorePaths,
    manifest: &RestoreManifest,
    replace_existing: bool,
) -> Result<(), (String, bool)> {
    let bytes = serde_json::to_vec(manifest).map_err(|error| (error.to_string(), false))?;
    ops.write_file(&paths.manifest_temp, &bytes)
        .map_err(|error| (io_message("manifest temp write", error), false))?;
    ops.sync_file(&paths.manifest_temp)
        .map_err(|error| (io_message("manifest temp sync", error), false))?;
    let rename_result = if replace_existing {
        ops.replace(&paths.manifest_temp, &paths.manifest)
    } else {
        ops.rename(&paths.manifest_temp, &paths.manifest)
    };
    rename_result.map_err(|error| (io_message("manifest rename", error), false))?;
    ops.sync_parent(&paths.manifest)
        .map_err(|error| (io_message("manifest directory sync", error), true))
}

fn delete_manifest(ops: &dyn RestoreFileOps, paths: &RestorePaths) -> std::io::Result<()> {
    remove_if_exists(ops, &paths.manifest)?;
    remove_if_exists(ops, &paths.manifest_temp)?;
    ops.sync_parent(&paths.manifest)
}

fn actual_backup_set(
    ops: &dyn RestoreFileOps,
    paths: &RestorePaths,
) -> std::io::Result<BTreeSet<String>> {
    let mut set = BTreeSet::new();
    for (name, _, backup) in paths.triples() {
        if ops.try_exists(backup)? {
            set.insert(name.to_string());
        }
    }
    Ok(set)
}

fn restore_recorded_backups(
    ops: &dyn RestoreFileOps,
    paths: &RestorePaths,
    names: &BTreeSet<String>,
    remove_all_originals: bool,
) -> std::io::Result<()> {
    if remove_all_originals {
        for (_, original, _) in paths.triples() {
            remove_if_exists(ops, original)?;
        }
        // R1/step8 は不可信な元名側を全削除した事実を永続化してから旧世代を戻す。
        ops.sync_parent(&paths.main)?;
    }
    for (name, original, backup) in paths.triples() {
        if names.contains(name) {
            if !remove_all_originals {
                remove_if_exists(ops, original)?;
            }
            ops.rename(backup, original)?;
            ops.sync_parent(original)?;
        }
    }
    if names.is_empty() || (remove_all_originals && !names.contains("main")) {
        ops.sync_parent(&paths.main)?;
    }
    Ok(())
}

fn rollback_after_failure(
    ops: &dyn RestoreFileOps,
    paths: &RestorePaths,
    evacuated: &BTreeSet<String>,
    reason: String,
    remove_new_generation: bool,
) -> RestoreError {
    if remove_new_generation {
        for (_, original, _) in paths.triples() {
            if let Err(error) = remove_if_exists(ops, original) {
                tracing::error!(%error, path = %original.display(), "新世代ファイルの除去に失敗");
                return RestoreError::Unrecoverable(format!(
                    "{reason}; 新世代ファイル除去にも失敗: {error}"
                ));
            }
        }
    }
    match restore_recorded_backups(ops, paths, evacuated, false) {
        Ok(()) => {
            if let Err(error) = delete_manifest(ops, paths) {
                tracing::error!(%error, "同期巻き戻し後の manifest 削除に失敗");
                return RestoreError::Unrecoverable(format!("{reason}; manifest cleanup: {error}"));
            }
            RestoreError::Recovered(reason)
        }
        Err(error) => {
            tracing::error!(%error, "退避巻き戻し自体に失敗（致命的）");
            RestoreError::Unrecoverable(format!("{reason}; 退避巻き戻しにも失敗: {error}"))
        }
    }
}

/// PLU の記録の 1 組（71 §71.7 ステップ 6a、MNT-01-D13）のうち、待つ印の外
struct PluRecord {
    settlement_no: Option<String>,
    snapshot_at: Option<String>,
    /// 観測したが枠の記録に無い番号（枠と同じ照合の結果なので、枠と一緒に引き継ぐ）
    unrecorded_codes: Option<String>,
    slots: Vec<PluSlot>,
}

/// 復元の前の DB の PLU の記録の 1 組を、今の接続で読む（退避した file を後から開いて読まない:
/// checkpoint が終わらないまま退避すると最後の更新は WAL にあり、退避の名前の WAL を SQLite は main に結び付けない）。
/// 戻り値は（待つ印、残りの 1 組）。SQL の error と `plu_slots` の行の欠けは、読めた待つ印の外を引き継がず、
/// 記録を残して復元を続ける（今の DB が壊れているときの直し方が restore なので、PLU の値のために復元を止めない）
fn read_current_plu_record(conn: &DbConnection) -> (Option<String>, Option<PluRecord>) {
    let setting = |key| db::system_repo::get_setting(conn, key);
    let wait = setting(SNAPSHOT_WAIT_NEXT_CLOSE_KEY);
    let record = (|| {
        let record = PluRecord {
            settlement_no: setting(SNAPSHOT_SETTLEMENT_NO_KEY)?,
            snapshot_at: setting(SNAPSHOT_AT_KEY)?,
            unrecorded_codes: setting(SNAPSHOT_UNRECORDED_CODES_KEY)?,
            slots: plu_slot_repo::list_slots(conn)?,
        };
        // 引き継ぎは先に全行を空きにするので、行が欠けたまま引き継ぐと、欠けた番号の backup の枠が空きになる
        let all = SCANNING_PLU_MEMORY_START as i64..=PLU_EXPORT_LIMIT as i64;
        if !record.slots.iter().map(|slot| slot.memory_no).eq(all) {
            return Err(DbError::QueryFailed(
                "plu_slots の番号が全件と一致しません".to_string(),
            ));
        }
        Ok(record)
    })();
    match (wait, record) {
        (Ok(wait), Ok(record)) => (wait, Some(record)),
        (wait, record) => {
            tracing::warn!(
                wait_error = ?wait.as_ref().err(),
                record_error = ?record.err(),
                "復元の前の DB の PLU の記録を読めないので、PLU の記録を引き継ぎません（復元は続けます）"
            );
            (wait.ok().flatten(), None)
        }
    }
}

/// 復元で欠落と分かった品（43 §43.9、68 §68.4）。`app_settings` の `restore_missing_products` にも同じ形で残す
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RestoreMissingProduct {
    /// 商品の不変キー
    pub product_code: String,
    pub instore_code: String,
    /// 採用した採番表に、このキーと番号の予約があるか（無ければ同じ番号で登録し直せない）
    pub has_reservation: bool,
    /// 復元の前の値の 1 組（MNT-01-D14）。商品も前回の一覧の行も読めなかった品と、準備だけの予約には無い
    pub previous: Option<RestorePreviousProduct>,
}

/// 復元の前の値の 1 組（43 §43.9、71 MNT-01-D14）: その品が欠けた復元の直前の products の値。
/// 商品の 1 行から作り、欄ごとに出どころを混ぜない。部門と取引先は名前で持つ（ID は戻した DB で別の物を指しうる）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RestorePreviousProduct {
    pub name: String,
    pub jan_code: Option<String>,
    pub department_name: String,
    pub supplier_name: Option<String>,
    pub selling_price: i64,
    pub cost_price_centi: i64,
    pub tax_rate: ProductTaxRate,
    pub stock_unit: ProductStockUnit,
    /// DB の単位（`m` の品は cm。負もある）。要再確認だった品は代表の値
    pub stock_quantity: i64,
    /// 在庫が要再確認だった品の範囲（TD-1292）。要再確認でなければ None
    pub stock_range: Option<RestorePreviousStockRange>,
    pub maker_code: Option<String>,
    pub pos_stock_sync: bool,
    /// 廃番の印（TD-1288。登録の要求には入れず、一覧が「前は廃番でした」と伝える）
    pub is_discontinued: bool,
}

/// 要再確認だった在庫の範囲（DB の単位。products の `stock_range_low`・`stock_range_high`）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RestorePreviousStockRange {
    pub low: i64,
    pub high: i64,
}

impl RestorePreviousProduct {
    /// 行の形の決まりのうち、範囲の値の並び（43 §43.9: `low <= stock_quantity <= high`）。書く所と読む所が同じ判定を使う
    fn range_in_order(&self) -> bool {
        self.stock_range.as_ref().is_none_or(|range| {
            range.low <= self.stock_quantity && self.stock_quantity <= range.high
        })
    }

    /// 商品の 1 行から 1 組を作る（手順 2a）。写しが範囲の値の並びに合わない品は None
    /// （合わない 1 組を一覧に書くと、読む所が一覧の全体を読めなくなる。組は呼出し側が残す）
    fn from_product(found: ProductWithRelations) -> Option<Self> {
        let stock_range = match (
            found.stock_recheck,
            found.stock_range_low,
            found.stock_range_high,
        ) {
            (false, _, _) => None,
            (true, Some(low), Some(high)) => Some(RestorePreviousStockRange { low, high }),
            (true, _, _) => return None,
        };
        let product = found.product;
        Some(Self {
            name: product.name,
            jan_code: product.jan_code,
            department_name: found.department_name,
            supplier_name: found.supplier_name,
            selling_price: product.selling_price,
            cost_price_centi: product.cost_price_centi,
            tax_rate: product.tax_rate,
            stock_unit: product.stock_unit,
            stock_quantity: product.stock_quantity,
            stock_range,
            maker_code: product.maker_code,
            pos_stock_sync: product.pos_stock_sync,
            is_discontinued: product.is_discontinued,
        })
        .filter(Self::range_in_order)
    }
}

/// 2 つの一覧の行の形の決まり（43 §43.9）のうち、欄の集合: 型の定義が挙げる欄を、入れ子の中まで全部持つ行だけを読む。
/// serde は `Option` の欄の欠けを None と読むので、読んだ行を書き戻した形と元の JSON を比べて欠けを見つける
/// （欄の名をここに並べない。型に欄を足せば、この検査もその欄を見る）。広げる前の形の行も、ここで形が違う行になる
fn parse_restore_rows<T: Serialize + DeserializeOwned>(json: &str) -> Result<Vec<T>, String> {
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let rows: Vec<T> = serde_json::from_value(raw.clone()).map_err(|error| error.to_string())?;
    if serde_json::to_value(&rows).map_err(|error| error.to_string())? != raw {
        return Err("型の定義と欄の集合が違う行があります".to_string());
    }
    Ok(rows)
}

/// `restore_missing_products` の行を読む（欄の集合と、範囲の値の並び。43 §43.9 の行の形の決まり）
fn parse_missing_rows(json: &str) -> Result<Vec<RestoreMissingProduct>, String> {
    let rows: Vec<RestoreMissingProduct> = parse_restore_rows(json)?;
    let in_order = |row: &RestoreMissingProduct| {
        row.previous
            .as_ref()
            .is_none_or(RestorePreviousProduct::range_in_order)
    };
    if !rows.iter().all(in_order) {
        return Err("要再確認の範囲の値の並びが違う行があります".to_string());
    }
    Ok(rows)
}

/// 復元の成功の結果（43 §43.9）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct RestoreBackupResult {
    /// 控えの採番表から発番待ちで再開したか（控えより後に発行したラベルを剥がす案内を出す）
    pub used_backup_allocation: bool,
    /// 選んだ控えの作成日時（file 名から読めなければ file 名）
    pub backup_created_at: String,
    pub missing_products: Vec<RestoreMissingProduct>,
    /// 復元の後に JAN を入れ直す品（この復元が元JAN を空にした品と、控えの一覧に残っていて今も元JAN が空の品）
    pub jan_cleared_products: Vec<RestoreJanClearedProduct>,
}

/// 復元が元JAN を空にした品（71 §71.7 手順 6a の 6、68 §68.4）。`app_settings` の `restore_jan_cleared_products` にも同じ形で残す。
/// 控えの元JAN と同じ番号を、控えより後に別の品の店内コードとして発行していたので、控えの元JAN を古いものとして外した
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RestoreJanClearedProduct {
    /// 元JAN を空にした品の不変キーと品名
    pub product_code: String,
    pub name: String,
    /// 空にした元JAN（いまは `holder_product_code` の品の店内コード）
    pub number: String,
    /// その番号の発行先の不変キーと品名（発行先が控えに無く、品名も分からなければ None）
    pub holder_product_code: String,
    pub holder_name: Option<String>,
}

/// 手順 6a の 4〜6 の結果（控えの採番表から発番待ちで始めたか、欠落品、元JAN を空にした品）
type InstoreCarry = (
    bool,
    Vec<RestoreMissingProduct>,
    Vec<RestoreJanClearedProduct>,
);

/// 復元の前の DB の採番の 1 組と、欠落品の照合に渡す品（71 §71.7 ステップ 2a）
struct InstoreRecord {
    /// 採番表・発番待ち・基準回数。読めなければ None（PLU の記録の成否と区別する）
    allocation: Option<(AllocationTables, Option<String>, Option<String>)>,
    /// 店内コード付きの商品と、前回の一覧の残り（読めなければ無いものとして続ける）。
    /// 商品が先: 1 組は、商品を読めたら商品のもの、次に有効な前回の一覧の行のもの（手順 6a の 6 の拾い方）
    known: Vec<RestoreMissingProduct>,
}

fn read_current_instore_record(conn: &DbConnection) -> InstoreRecord {
    let setting = |key| db::system_repo::get_setting(conn, key);
    let allocation = (|| {
        Ok::<_, DbError>((
            instore_code_repo::read_allocation(conn)?,
            setting(ISSUE_WAIT_KEY)?,
            setting(ISSUE_BASELINE_KEY)?,
        ))
    })();
    if let Err(error) = &allocation {
        tracing::warn!(%error, "復元の前の DB の採番表を読めないので、控えの採番表から発番待ちで始めます（復元は続けます）");
    }
    // 読めなくても、採用した予約の発行先は手順 6a の 6 が復元の前の値なしで一覧に残す
    let mut known: Vec<RestoreMissingProduct> = db::product_repo::list_with_instore_code(conn)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "復元の前の商品を読めないので、復元の後に直す品の一覧に復元の前の値と予約の無い品を載せられません（復元は続けます）");
            Vec::new()
        })
        .into_iter()
        .filter_map(|found| {
            let product_code = found.product.product_code.clone();
            let instore_code = found.product.instore_code.clone()?;
            // 範囲の値の並びに合わない写しは 1 組だけを使わず、組は残す（1 組は前回の一覧の行か、無し）
            let previous = RestorePreviousProduct::from_product(found);
            if previous.is_none() {
                tracing::warn!(%product_code, "復元の前の商品の要再確認の範囲と在庫数の並びが合わないので、この品の復元の前の値を商品から採りません（復元は続けます）");
            }
            Some(RestoreMissingProduct {
                product_code,
                instore_code,
                has_reservation: false,
                previous,
            })
        })
        .collect();
    let previous = setting(RESTORE_MISSING_PRODUCTS_KEY)
        .map_err(|error| error.to_string())
        .and_then(|json| parse_missing_rows(json.as_deref().unwrap_or("[]")));
    match previous {
        Ok(previous) => known.extend(previous),
        Err(error) => {
            tracing::warn!(%error, "前回の復元の後に直す品の一覧（控えに無い品）を読めないので引き継ぎません（復元は続けます）")
        }
    }
    InstoreRecord {
        allocation: allocation.ok(),
        known,
    }
}

/// 71 §71.7 ステップ 6a の 4〜8: 書出し識別値を消し、採番の 1 組を決め、割当を検査して欠落品の一覧を残し、
/// 戻した控えの作成日時を売上の取込みの印に書く。戻り値は（控えの採番表からの再開の途中か〈発番待ち〉、欠落品の一覧）
fn carry_instore_record(
    tx: &DbConnection,
    current: &InstoreRecord,
    allows_pair: NumberPairRule,
    backup_created_at: &str,
) -> Result<InstoreCarry, DbError> {
    let mut numbers = instore_code_repo::read_product_numbers(tx)?;
    let mut settings = Vec::new();
    let mut set = |key, value| {
        settings.push((key, value));
        match value {
            Some(value) => db::system_repo::upsert_setting(tx, key, value),
            None => db::system_repo::delete_setting(tx, key),
        }
    };
    // 4. 全対象を未反映に戻すので、復元直前・控えのどちらの書出しの確認も使わない
    set(PLU_EXPORT_ID_KEY, None)?;
    // 5. 復元の前の DB の採番の 1 組を引き継ぐ。回収できない・控えの予約を落とす表は採らず、控えの表から発番待ちで始める。
    // 初期のままの表（新しい PC・未発番の店）も採らない。待ちの間の戻し直しは、初期のままでも待ち・基準ごと引き継ぐ。
    // 準備の対応は、採る枝でも採らない枝でも、引き継ぐものだけにしてから書く（採る枝は控えの対応も合わせる）
    let backup_tables = instore_code_repo::read_allocation(tx)?;
    let adopted = current.allocation.as_ref().filter(|(tables, wait, _)| {
        (wait.is_some() || !tables.is_initial()) && tables.covers(&backup_tables)
    });
    let (tables, wait, baseline) = match adopted {
        Some((tables, wait, baseline)) => (
            tables.carry_csv_lines(Some(&backup_tables)),
            wait.as_deref(),
            baseline.as_deref(),
        ),
        // 控えの時点の基準では解かない（戻した後に読む SD で決め直す）
        None => (backup_tables.carry_csv_lines(None), Some("1"), None),
    };
    instore_code_repo::replace_allocation(tx, &tables)?;
    set(ISSUE_WAIT_KEY, wait)?;
    set(ISSUE_BASELINE_KEY, baseline)?;
    // 6. 割当の検査: 同じキーで番号が空なら戻す。一致は保つ。不一致・欠落は予約を残す（入口の割当検査が拒む）
    let reservations = instore_code_repo::list_reservations(tx)?;
    let mut missing: Vec<RestoreMissingProduct> = Vec::new();
    let reserved = reservations
        .iter()
        .map(|reservation| RestoreMissingProduct {
            product_code: reservation.product_code.clone(),
            instore_code: reservation.instore_code.clone(),
            has_reservation: true,
            previous: None,
        });
    // 照合の鍵は〈不変キー、店内コード〉の組（番号が同じでもキーが違えば別の行）
    for candidate in reserved.chain(current.known.iter().cloned()) {
        if numbers.contains_key(&candidate.product_code) {
            continue;
        }
        let same = |entry: &&mut RestoreMissingProduct| {
            entry.product_code == candidate.product_code
                && entry.instore_code == candidate.instore_code
        };
        match missing.iter_mut().find(same) {
            // 1 組は先に見つけた出どころのものをそのまま使う（欄ごとに混ぜない）
            Some(entry) => entry.previous = entry.previous.take().or(candidate.previous),
            // 予約の有無は採用した採番表で判定し直す（無い組も一覧に残し、予約は作らない）
            None => missing.push(RestoreMissingProduct {
                has_reservation: reservations.iter().any(|reservation| {
                    reservation.product_code == candidate.product_code
                        && reservation.instore_code == candidate.instore_code
                }),
                ..candidate
            }),
        }
    }
    // 予約の番号は発行先のもの。発番は使われている番号を飛ばすので、控えの他品の元JAN が同じ番号なら、その元JAN は
    // 発番の時点でもう外れていた古い値（TD-1278）。元JAN を空にして一覧に残し、発行先の番号が空なら戻す。
    // 番号を別の品がキー・店内コードで持つ組は許す組（30 §4.3）に無いので、何も変えず予約を残す（入口の割当検査が拒む）
    let mut jan_cleared = previous_jan_cleared(tx)?;
    for reservation in &reservations {
        let own = NumberUse::Instore(reservation.product_code.clone());
        let before = instore_code_repo::product_uses_of(tx, &reservation.instore_code)?;
        let after: Vec<NumberUse> = before
            .iter()
            .filter(|held| !matches!(held, NumberUse::Jan(_)))
            .cloned()
            .chain([own.clone()])
            .collect();
        if !after
            .iter()
            .all(|held| *held == own || allows_pair(&own, held, &before, &after))
        {
            continue;
        }
        // 戻す値は更新前の状態から決める。既に番号が違う品と、控えに無い品はそのまま残す。
        if let Some((instore, _)) = numbers.get_mut(&reservation.product_code) {
            instore.get_or_insert_with(|| reservation.instore_code.clone());
        }
        for held in &before {
            if let NumberUse::Jan(key) = held {
                if let Some((_, jan)) = numbers.get_mut(key) {
                    *jan = None;
                }
            }
        }
        for (product_code, name) in
            instore_code_repo::clear_jan_code(tx, &reservation.instore_code)?
        {
            jan_cleared.retain(|entry| entry.product_code != product_code);
            jan_cleared.push(RestoreJanClearedProduct {
                product_code,
                name,
                number: reservation.instore_code.clone(),
                holder_product_code: reservation.product_code.clone(),
                holder_name: db::product_repo::find_by_product_code(tx, &reservation.product_code)?
                    .map(|found| found.product.name)
                    .or_else(|| {
                        current
                            .known
                            .iter()
                            .filter(|known| known.product_code == reservation.product_code)
                            .find_map(|known| Some(known.previous.as_ref()?.name.clone()))
                    }),
            });
        }
        instore_code_repo::restore_empty_instore_code(tx, reservation)?;
    }
    let json =
        serde_json::to_string(&missing).map_err(|error| DbError::QueryFailed(error.to_string()))?;
    set(RESTORE_MISSING_PRODUCTS_KEY, Some(&json))?;
    let json = serde_json::to_string(&jan_cleared)
        .map_err(|error| DbError::QueryFailed(error.to_string()))?;
    set(RESTORE_JAN_CLEARED_PRODUCTS_KEY, Some(&json))?;
    // 7. 復元のたびに書く（控えの DB に残っていた値は読まずに置き換える。使う人が空にしていても、戻し直せば同じ値が入る）
    set(RESTORE_SALES_REIMPORT_SINCE_KEY, Some(backup_created_at))?;
    // 8. trigger が一部の書込みをエラーなしで無視しても、途中の結果を公開しない。
    if instore_code_repo::read_allocation(tx)? != tables {
        return Err(DbError::QueryFailed(
            "採番表を書き戻した結果が、採った一式と違います".to_string(),
        ));
    }
    if instore_code_repo::read_product_numbers(tx)? != numbers {
        return Err(DbError::QueryFailed(
            "復元した商品の店内コードか元JANが、戻すはずの値と違います".to_string(),
        ));
    }
    for (key, value) in settings {
        if db::system_repo::get_setting(tx, key)?.as_deref() != value {
            return Err(DbError::QueryFailed(format!(
                "復元時に設定 {key} を正しく更新できませんでした"
            )));
        }
    }
    // 待ちの間（控えの採番表から始めて、まだ再開していない）は、戻し直しでも剥がす案内を返す
    Ok((wait.is_some(), missing, jan_cleared))
}

/// 控えの DB に残っていた「元JAN を空にした品」のうち、復元先で今も元JAN が空の品（控えの時点でまだ直していない品は、
/// 戻した後も直す対象。JAN を入れ直した後に取った控えの一覧に残る品は直し終わりで、ホームと一覧の残数に数えない。71 §71.7 手順 6a の 6）。
/// key が無いときだけ空。ある値を読めない・解釈できない・行の形が返却値と違う（43 §43.9）ときは `Err`
/// （手順 6a: 復元先の読み書きの失敗は巻き戻す。空として保存すると、JAN を直す手掛かりが消える）
fn previous_jan_cleared(tx: &DbConnection) -> Result<Vec<RestoreJanClearedProduct>, DbError> {
    let Some(json) = db::system_repo::get_setting(tx, RESTORE_JAN_CLEARED_PRODUCTS_KEY)? else {
        return Ok(Vec::new());
    };
    // struct の欄に `deserialize_with` を付けて欠けを拒む形は、specta が型を serialize / deserialize で分けて
    // bindings.ts の形が変わるので採らない。欄の欠けは `parse_restore_rows` が型の定義から見つける
    let previous: Vec<RestoreJanClearedProduct> = parse_restore_rows(&json).map_err(|error| {
        DbError::QueryFailed(format!(
            "控えの {RESTORE_JAN_CLEARED_PRODUCTS_KEY} を解釈できません: {error}"
        ))
    })?;
    let mut open = Vec::new();
    for entry in previous {
        let jan_is_empty = db::product_repo::find_by_product_code(tx, &entry.product_code)?
            .is_some_and(|found| found.product.jan_code.is_none());
        if jan_is_empty {
            open.push(entry);
        }
    }
    Ok(open)
}

/// 71 §71.7 ステップ 6a（MNT-01-D13、D-176）: 復元した DB の PLU の記録の 1 組を、復元の前の DB のものにするか
/// backup のまま止めるかを決めて書き、PLU の対象の商品を全部未反映に戻す。`committed` の後には元の DB へ戻す
/// 経路が無いので、その前に行う。どの読み書きの失敗も `Err`（呼出し側が接続を閉じて巻き戻す）
fn carry_plu_record(
    restored: &mut DbConnection,
    current_wait: Option<&str>,
    current: Option<&PluRecord>,
    instore: &InstoreRecord,
    allows_pair: NumberPairRule,
    backup_created_at: &str,
) -> Result<InstoreCarry, DbError> {
    let tx = restored.transaction()?;
    // 1. 行を決める。引き継ぐのは、復元の前の DB に精算回数の key があり、backup の key がそれより大きくないとき
    // （整数で比べる。どちらかが整数として読めなければ引き継ぐ: 読めない key で止まっていた照合を restore で解かない）
    let backup_no = db::system_repo::get_setting(&tx, SNAPSHOT_SETTLEMENT_NO_KEY)?
        .as_deref()
        .and_then(parse_settlement_no);
    let carried = current.filter(|record| {
        record.settlement_no.as_deref().is_some_and(|value| {
            !matches!(
                (parse_settlement_no(value), backup_no),
                (Some(current_no), Some(backup_no)) if backup_no > current_no
            )
        })
    });
    // 2. 商品は backup の時点へ戻り、レジは戻らないので、対象の商品を全部未反映にして次の差分でそろえる
    db::product_repo::mark_all_plu_targets_dirty(&tx)?;
    // 3. PLU の記録を書く
    let set = |key: &str, value: Option<&str>| match value {
        Some(value) => db::system_repo::upsert_setting(&tx, key, value),
        None => db::system_repo::delete_setting(&tx, key),
    };
    match carried {
        // 1 組を復元の前の DB と同じにする（無い key は消す。backup の照合日時・待つ印を残さない）
        Some(record) => {
            plu_slot_repo::replace_all_slots(&tx, &record.slots)?;
            set(SNAPSHOT_SETTLEMENT_NO_KEY, record.settlement_no.as_deref())?;
            set(SNAPSHOT_AT_KEY, record.snapshot_at.as_deref())?;
            set(
                SNAPSHOT_UNRECORDED_CODES_KEY,
                record.unrecorded_codes.as_deref(),
            )?;
            set(SNAPSHOT_WAIT_NEXT_CLOSE_KEY, current_wait)?;
        }
        // backup のまま。backup の時点の照合日時で書出しの gate を通さない
        None => {
            set(SNAPSHOT_AT_KEY, None)?;
            // 一度も照合していない DB（新しい PC）に戻した後は、次の締めを待つ。すでにある待つ印は戻し直しで外さない
            let never_reconciled = current.is_some_and(|record| record.settlement_no.is_none());
            if never_reconciled || current_wait.is_some() {
                set(
                    SNAPSHOT_WAIT_NEXT_CLOSE_KEY,
                    Some(current_wait.unwrap_or("1")),
                )?;
            }
        }
    }
    let instore_result = carry_instore_record(&tx, instore, allows_pair, backup_created_at)?;
    tx.commit()?;
    Ok(instore_result)
}

pub(super) fn restore_backup(
    current_conn: DbConnection,
    backup_path: &Path,
    db_path: &Path,
    allows_pair: NumberPairRule,
) -> Result<(DbConnection, RestoreBackupResult), RestoreError> {
    restore_backup_with_ops(
        current_conn,
        backup_path,
        db_path,
        &StdRestoreFileOps,
        allows_pair,
    )
}

fn restore_backup_with_ops(
    current_conn: DbConnection,
    backup_path: &Path,
    db_path: &Path,
    ops: &dyn RestoreFileOps,
    allows_pair: NumberPairRule,
) -> Result<(DbConnection, RestoreBackupResult), RestoreError> {
    let paths = RestorePaths::new(db_path);
    if !exists(ops, backup_path)? {
        return Err(RestoreError::Recovered(
            "復元対象が見つかりません".to_string(),
        ));
    }

    let temp_exists = exists(ops, &paths.manifest_temp)?;
    if temp_exists {
        return Err(RestoreError::Unrecoverable(
            "前回の復元 manifest 一時ファイルが残っています。アプリを再起動してください"
                .to_string(),
        ));
    }
    if exists(ops, &paths.manifest)? {
        let bytes = ops
            .read_file(&paths.manifest)
            .map_err(|e| RestoreError::Unrecoverable(io_message("residual manifest read", e)))?;
        let residual: RestoreManifest = serde_json::from_slice(&bytes)
            .map_err(|e| RestoreError::Unrecoverable(io_message("residual manifest parse", e)))?;
        if residual.phase != ManifestPhase::Committed {
            return Err(RestoreError::Unrecoverable(
                "前回の active restore が残っています。アプリを再起動してください".to_string(),
            ));
        }
        cleanup_committed(
            &current_conn,
            ops,
            &paths,
            &residual,
            true,
            "バックアップからの復元を起動時に確定しました",
        )
        .map_err(RestoreError::Unrecoverable)?;
    } else if !actual_backup_set(ops, &paths)
        .map_err(|e| RestoreError::Unrecoverable(e.to_string()))?
        .is_empty()
    {
        return Err(RestoreError::Unrecoverable(
            "前回の復元遺物が残っています。アプリを再起動してください".to_string(),
        ));
    }

    match ops.checkpoint(&current_conn) {
        Ok((busy, log_frames, checkpointed_frames)) => {
            if busy == 0 {
                tracing::info!(
                    busy,
                    log_frames,
                    checkpointed_frames,
                    "restore checkpoint completed"
                );
            } else {
                tracing::warn!(
                    busy,
                    log_frames,
                    checkpointed_frames,
                    "restore checkpoint incomplete; WAL/SHM 一式退避を継続"
                );
            }
        }
        Err(error) => {
            tracing::warn!(%error, "restore checkpoint failed; WAL/SHM 一式退避を継続");
        }
    }

    let (current_wait, current_record) = read_current_plu_record(&current_conn);
    let current_instore = read_current_instore_record(&current_conn);

    // 接続 close により空 WAL/SHM が消える場合があるため、記録集合は close 後に確定する。
    drop(current_conn);

    let mut original_files = BTreeSet::new();
    for (name, original, _) in paths.triples() {
        if exists(ops, original)? {
            original_files.insert(name.to_string());
        }
    }
    if !original_files.contains("main") {
        return Err(RestoreError::Unrecoverable(
            "現在のDB本体がありません".to_string(),
        ));
    }

    let mut manifest = RestoreManifest {
        attempt_id: uuid::Uuid::new_v4().to_string(),
        original_files: original_files.clone(),
        phase: ManifestPhase::Active,
    };
    if let Err((message, _renamed)) = write_manifest(ops, &paths, &manifest, false) {
        if let Err(error) = remove_if_exists(ops, &paths.manifest_temp) {
            tracing::warn!(path = %paths.manifest_temp.display(), error = %error, "復元manifest一時ファイルのcleanupに失敗（継続）");
        }
        return Err(RestoreError::Recovered(message));
    }

    let mut evacuated = BTreeSet::new();
    for (name, original, backup) in paths.triples() {
        if original_files.contains(name) {
            if let Err(error) = ops.rename(original, backup) {
                let reason = io_message(&format!("{name} の退避に失敗"), error);
                return Err(rollback_after_failure(
                    ops, &paths, &evacuated, reason, false,
                ));
            }
            evacuated.insert(name.to_string());
            if let Err(error) = ops.sync_parent(original) {
                return Err(rollback_after_failure(
                    ops,
                    &paths,
                    &evacuated,
                    io_message(&format!("{name} 退避 directory sync に失敗"), error),
                    false,
                ));
            }
        }
    }

    let backup_name = backup_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("不明なバックアップ");
    // 選んだ控えの作成日時（file 名から読めなければ file 名）。結果と、売上の取込みの印（手順 6a の 7）が同じ文字列を使う
    let backup_created_at = super::backup::extract_datetime_from_backup(backup_name)
        .unwrap_or_else(|| backup_name.to_string());

    let install_result = (|| -> Result<(DbConnection, InstoreCarry), String> {
        ops.copy(backup_path, &paths.main)
            .map_err(|error| io_message("復元DB copy に失敗", error))?;
        ops.sync_file(&paths.main)
            .map_err(|error| io_message("復元DB sync に失敗", error))?;
        ops.sync_parent(&paths.main)
            .map_err(|error| io_message("復元DB directory sync に失敗", error))?;
        let mut conn = db::open_existing_database(paths.main.to_str().unwrap_or(""))
            .map_err(|error| io_message("復元DB open に失敗", error))?;
        let instore = carry_plu_record(
            &mut conn,
            current_wait.as_deref(),
            current_record.as_ref(),
            &current_instore,
            allows_pair,
            &backup_created_at,
        )
        // 採番表・割当の検査も同じ TX（文は PLU の記録のときと同じにし、原因は後ろの error が示す）
        .map_err(|error| io_message("復元DB の PLU の記録の更新に失敗", error))?;
        Ok((conn, instore))
    })();

    let (new_conn, (used_backup_allocation, missing_products, jan_cleared_products)) =
        match install_result {
            Ok(installed) => installed,
            Err(reason) => {
                return Err(rollback_after_failure(
                    ops, &paths, &evacuated, reason, true,
                ))
            }
        };

    manifest.phase = ManifestPhase::Committed;
    if let Err((message, renamed)) = write_manifest(ops, &paths, &manifest, true) {
        if renamed {
            tracing::error!(%message, "committed manifest の永続性が不明");
            return Err(RestoreError::DurabilityUnknown(message));
        }
        drop(new_conn);
        tracing::error!(%message, "committed manifest 更新前に失敗。active reconcile を要求");
        return Err(RestoreError::Unrecoverable(message));
    }

    // committed 後の cleanup/log 失敗は復元成功を取り消さない。次回起動で補完する。
    let summary = format!("バックアップから復元しました: {backup_name}");
    if let Err(error) = cleanup_committed(&new_conn, ops, &paths, &manifest, false, &summary) {
        tracing::warn!(%error, attempt_id = %manifest.attempt_id, "復元後処理を次回起動へ持ち越し");
    }
    let result = RestoreBackupResult {
        used_backup_allocation,
        backup_created_at,
        missing_products,
        jan_cleared_products,
    };
    Ok((new_conn, result))
}

fn classify_restore_log(
    conn: &DbConnection,
    attempt_id: &str,
) -> Result<LogClassification, crate::db::DbError> {
    let mut statement =
        conn.prepare("SELECT detail_json FROM operation_logs WHERE operation_type = ?1")?;
    let rows = statement.query_map([RESTORE_OPERATION], |row| row.get::<_, Option<String>>(0))?;
    let mut exact_match = false;
    let mut failed = false;
    for row in rows {
        let detail = match row {
            Ok(detail) => detail,
            Err(_) => {
                failed = true;
                continue;
            }
        };
        let Some(detail) = detail else {
            continue;
        };
        match serde_json::from_str::<serde_json::Value>(&detail) {
            Ok(value) if value.get("attempt_id").and_then(|id| id.as_str()) == Some(attempt_id) => {
                exact_match = true;
            }
            Ok(value) => match value.get("attempt_id") {
                None => {}
                Some(id) if id.as_str().is_some() => {}
                Some(_) => failed = true,
            },
            Err(_) => failed = true,
        }
    }
    Ok(if exact_match {
        LogClassification::AlreadyPresent
    } else if failed {
        LogClassification::Failed
    } else {
        LogClassification::NoMatch
    })
}

fn cleanup_committed(
    conn: &DbConnection,
    ops: &dyn RestoreFileOps,
    paths: &RestorePaths,
    manifest: &RestoreManifest,
    delete_on_failed_classification: bool,
    summary: &str,
) -> Result<(), String> {
    for (_, _, backup) in paths.triples() {
        if remove_if_exists(ops, backup).map_err(|e| io_message("退避 cleanup", e))? {
            ops.sync_parent(backup)
                .map_err(|e| io_message("退避 cleanup sync", e))?;
        }
    }

    let classification = match classify_restore_log(conn, &manifest.attempt_id) {
        Ok(classification) => classification,
        Err(error) if delete_on_failed_classification => {
            tracing::warn!(
                %error,
                attempt_id = %manifest.attempt_id,
                "restore log lookup に失敗したため best-effort で committed manifest を解放"
            );
            return delete_manifest(ops, paths)
                .map_err(|e| io_message("committed manifest cleanup", e));
        }
        Err(error) => return Err(error.to_string()),
    };

    match classification {
        LogClassification::AlreadyPresent => {}
        LogClassification::NoMatch => {
            if let Err(error) = db::system_repo::insert_operation_log(
                conn,
                &NewOperationLog {
                    operation_type: RESTORE_OPERATION.to_string(),
                    summary: summary.to_string(),
                    detail_json: Some(
                        serde_json::json!({ "attempt_id": manifest.attempt_id }).to_string(),
                    ),
                },
            ) {
                if delete_on_failed_classification {
                    tracing::warn!(
                        %error,
                        attempt_id = %manifest.attempt_id,
                        "restore log INSERT に失敗したため best-effort で committed manifest を解放"
                    );
                } else {
                    return Err(error.to_string());
                }
            }
        }
        LogClassification::Failed if !delete_on_failed_classification => {
            return Err("既存 restore log の分類に失敗".to_string())
        }
        LogClassification::Failed => {
            tracing::warn!(attempt_id = %manifest.attempt_id, "分類不能 restore log を残して committed manifest を解放");
        }
    }
    delete_manifest(ops, paths).map_err(|e| io_message("committed manifest cleanup", e))
}

pub(super) fn reconcile_restore(db_path: &Path) -> Result<ReconcileState, RestoreError> {
    reconcile_restore_with_ops(db_path, &StdRestoreFileOps)
}

fn reconcile_restore_with_ops(
    db_path: &Path,
    ops: &dyn RestoreFileOps,
) -> Result<ReconcileState, RestoreError> {
    let paths = RestorePaths::new(db_path);
    if remove_if_exists(ops, &paths.manifest_temp)
        .map_err(|e| RestoreError::Unrecoverable(io_message("T0 cleanup", e)))?
    {
        ops.sync_parent(&paths.manifest_temp)
            .map_err(|e| RestoreError::Unrecoverable(io_message("T0 sync", e)))?;
    }
    let backups = actual_backup_set(ops, &paths)
        .map_err(|e| RestoreError::Unrecoverable(io_message("退避集合の確認", e)))?;
    if !exists(ops, &paths.manifest)? {
        return if backups.is_empty() {
            Ok(ReconcileState::Clean)
        } else {
            Err(RestoreError::Unrecoverable(
                "manifest なしで復元退避ファイルが残っています".to_string(),
            ))
        };
    }

    let bytes = match ops.read_file(&paths.manifest) {
        Ok(bytes) => bytes,
        Err(error) if backups.is_empty() => {
            delete_manifest(ops, &paths)
                .map_err(|e| RestoreError::Unrecoverable(io_message("R6 cleanup", e)))?;
            tracing::warn!(%error, "退避を伴わない読取不能 manifest を削除");
            return Ok(ReconcileState::Clean);
        }
        Err(error) => {
            return Err(RestoreError::Unrecoverable(io_message(
                "退避を伴う manifest を読み取れない",
                error,
            )))
        }
    };
    let manifest: RestoreManifest = match serde_json::from_slice(&bytes) {
        Ok(manifest) => manifest,
        Err(error) if backups.is_empty() => {
            delete_manifest(ops, &paths)
                .map_err(|e| RestoreError::Unrecoverable(io_message("R6 cleanup", e)))?;
            tracing::warn!(%error, "退避を伴わない不正 manifest を削除");
            return Ok(ReconcileState::Clean);
        }
        Err(error) => {
            return Err(RestoreError::Unrecoverable(io_message(
                "退避を伴う manifest が不正",
                error,
            )))
        }
    };

    match manifest.phase {
        ManifestPhase::Committed => {
            for (_, _, backup) in paths.triples() {
                if remove_if_exists(ops, backup)
                    .map_err(|e| RestoreError::Unrecoverable(io_message("R4 cleanup", e)))?
                {
                    ops.sync_parent(backup)
                        .map_err(|e| RestoreError::Unrecoverable(io_message("R4 sync", e)))?;
                }
            }
            Ok(ReconcileState::CommittedPendingLog)
        }
        ManifestPhase::Active if backups == manifest.original_files => {
            restore_recorded_backups(ops, &paths, &backups, true)
                .map_err(|e| RestoreError::Unrecoverable(io_message("R1/R2 reconcile", e)))?;
            delete_manifest(ops, &paths).map_err(|e| {
                RestoreError::Unrecoverable(io_message("R1/R2 manifest cleanup", e))
            })?;
            Ok(ReconcileState::Recovered)
        }
        ManifestPhase::Active if backups.is_subset(&manifest.original_files) => {
            restore_recorded_backups(ops, &paths, &backups, false)
                .map_err(|e| RestoreError::Unrecoverable(io_message("R1/R2 reconcile", e)))?;
            delete_manifest(ops, &paths).map_err(|e| {
                RestoreError::Unrecoverable(io_message("R1/R2 manifest cleanup", e))
            })?;
            Ok(ReconcileState::Recovered)
        }
        ManifestPhase::Active => Err(RestoreError::Unrecoverable(
            "manifest 記録外の復元退避ファイルがあります".to_string(),
        )),
    }
}

pub(super) fn complete_reconciled_restore(
    conn: &DbConnection,
    db_path: &Path,
) -> Result<(), RestoreError> {
    let ops = StdRestoreFileOps;
    let paths = RestorePaths::new(db_path);
    if !exists(&ops, &paths.manifest)? {
        return Ok(());
    }
    let bytes = ops
        .read_file(&paths.manifest)
        .map_err(|e| RestoreError::Unrecoverable(io_message("manifest read", e)))?;
    let manifest: RestoreManifest = serde_json::from_slice(&bytes)
        .map_err(|e| RestoreError::Unrecoverable(io_message("committed manifest parse", e)))?;
    if manifest.phase != ManifestPhase::Committed {
        return Err(RestoreError::Unrecoverable(
            "active manifest が初期化後まで残っています".to_string(),
        ));
    }
    cleanup_committed(
        conn,
        &ops,
        &paths,
        &manifest,
        false,
        "バックアップからの復元を起動時に確定しました",
    )
    .map_err(RestoreError::Unrecoverable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::instore_code::allows_pair;
    use crate::db::plu_slot_repo::{self, PluSlot, PluSlotStatus, PluSlotUpdate};
    use crate::db::test_support::dump;
    use std::sync::Mutex;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum InjectedFailure {
        None,
        EvacuateWal,
        EvacuateShm,
        CorruptInstall,
        RollbackOfRollback,
        RollbackWalAfterMain,
        CommittedDirectorySync,
        CheckpointSql,
        ManifestRead,
        ManifestTempWriteAndCleanup,
    }

    struct InjectedOps {
        busy_checkpoint: bool,
        failure: InjectedFailure,
        parent_sync_count: Mutex<usize>,
    }

    impl InjectedOps {
        fn new(failure: InjectedFailure) -> Self {
            Self {
                busy_checkpoint: false,
                failure,
                parent_sync_count: Mutex::new(0),
            }
        }
        fn busy() -> Self {
            Self {
                busy_checkpoint: true,
                ..Self::new(InjectedFailure::None)
            }
        }
    }

    impl RestoreFileOps for InjectedOps {
        fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
            StdRestoreFileOps.try_exists(path)
        }
        fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            let destination_text = destination.to_string_lossy();
            let source_text = source.to_string_lossy();
            if matches!(
                self.failure,
                InjectedFailure::EvacuateWal | InjectedFailure::RollbackOfRollback
            ) && destination_text.ends_with("-wal.restore_backup")
            {
                return Err(std::io::Error::other("injected WAL evacuation failure"));
            }
            if matches!(
                self.failure,
                InjectedFailure::EvacuateShm | InjectedFailure::RollbackWalAfterMain
            ) && destination_text.ends_with("-shm.restore_backup")
            {
                return Err(std::io::Error::other("injected SHM evacuation failure"));
            }
            if self.failure == InjectedFailure::RollbackOfRollback
                && source_text.ends_with(".restore_backup")
                && !source_text.ends_with("-wal.restore_backup")
            {
                return Err(std::io::Error::other(
                    "injected rollback-of-rollback failure",
                ));
            }
            if self.failure == InjectedFailure::RollbackWalAfterMain
                && source_text.ends_with("-wal.restore_backup")
            {
                return Err(std::io::Error::other(
                    "injected WAL rollback-after-main failure",
                ));
            }
            StdRestoreFileOps.rename(source, destination)
        }
        fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.replace(source, destination)
        }
        fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
            if matches!(
                self.failure,
                InjectedFailure::CorruptInstall | InjectedFailure::RollbackOfRollback
            ) {
                std::fs::write(destination, b"not a sqlite database")?;
                std::fs::write(
                    PathBuf::from(format!("{}-wal", destination.display())),
                    b"new-wal",
                )?;
                std::fs::write(
                    PathBuf::from(format!("{}-shm", destination.display())),
                    b"new-shm",
                )?;
                return Ok(21);
            }
            StdRestoreFileOps.copy(source, destination)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            if self.failure == InjectedFailure::ManifestTempWriteAndCleanup
                && path.to_string_lossy().ends_with(MANIFEST_TEMP_SUFFIX)
            {
                return Err(std::io::Error::other(
                    "injected manifest temp cleanup failure",
                ));
            }
            StdRestoreFileOps.remove_file(path)
        }
        fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            if self.failure == InjectedFailure::ManifestTempWriteAndCleanup
                && path.to_string_lossy().ends_with(MANIFEST_TEMP_SUFFIX)
            {
                StdRestoreFileOps.write_file(path, bytes)?;
                return Err(std::io::Error::other(
                    "injected manifest temp write failure",
                ));
            }
            StdRestoreFileOps.write_file(path, bytes)
        }
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            if self.failure == InjectedFailure::ManifestRead {
                return Err(std::io::Error::other("injected manifest read failure"));
            }
            StdRestoreFileOps.read_file(path)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            let mut count = self.parent_sync_count.lock().unwrap();
            *count += 1;
            if self.failure == InjectedFailure::CommittedDirectorySync && *count == 4 {
                return Err(std::io::Error::other(
                    "injected committed directory sync failure",
                ));
            }
            StdRestoreFileOps.sync_parent(path)
        }
        fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
            if self.failure == InjectedFailure::CheckpointSql {
                Err(rusqlite::Error::InvalidQuery)
            } else if self.busy_checkpoint {
                Ok((1, 1, 0))
            } else {
                StdRestoreFileOps.checkpoint(conn)
            }
        }
    }

    struct CommittedInterruptOps {
        fail_at: usize,
        committed: Mutex<bool>,
        operation_count: Mutex<usize>,
    }

    struct RecordingOps {
        events: Mutex<Vec<&'static str>>,
    }

    struct ReconcileInterruptOps {
        fail_after: usize,
        operation_count: Mutex<usize>,
    }

    #[derive(Clone, Copy)]
    enum PhaseUpdateFailure {
        TempWrite,
        TempSync,
        CanonicalReplace,
    }

    struct PhaseUpdateFailureOps {
        stage: PhaseUpdateFailure,
        manifest_write_count: Mutex<usize>,
        manifest_sync_count: Mutex<usize>,
    }

    impl PhaseUpdateFailureOps {
        fn new(stage: PhaseUpdateFailure) -> Self {
            Self {
                stage,
                manifest_write_count: Mutex::new(0),
                manifest_sync_count: Mutex::new(0),
            }
        }
    }

    impl RestoreFileOps for PhaseUpdateFailureOps {
        fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
            StdRestoreFileOps.try_exists(path)
        }
        fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.rename(source, destination)
        }
        fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            if matches!(self.stage, PhaseUpdateFailure::CanonicalReplace) {
                return Err(std::io::Error::other("injected canonical replace failure"));
            }
            StdRestoreFileOps.replace(source, destination)
        }
        fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
            StdRestoreFileOps.copy(source, destination)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.remove_file(path)
        }
        fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            if path.to_string_lossy().ends_with(MANIFEST_TEMP_SUFFIX) {
                let mut count = self.manifest_write_count.lock().unwrap();
                *count += 1;
                if *count == 2 && matches!(self.stage, PhaseUpdateFailure::TempWrite) {
                    return Err(std::io::Error::other(
                        "injected committed temp write failure",
                    ));
                }
            }
            StdRestoreFileOps.write_file(path, bytes)
        }
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            StdRestoreFileOps.read_file(path)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            if path.to_string_lossy().ends_with(MANIFEST_TEMP_SUFFIX) {
                let mut count = self.manifest_sync_count.lock().unwrap();
                *count += 1;
                if *count == 2 && matches!(self.stage, PhaseUpdateFailure::TempSync) {
                    return Err(std::io::Error::other(
                        "injected committed temp sync failure",
                    ));
                }
            }
            StdRestoreFileOps.sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.sync_parent(path)
        }
        fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
            StdRestoreFileOps.checkpoint(conn)
        }
    }

    impl ReconcileInterruptOps {
        fn new(fail_after: usize) -> Self {
            Self {
                fail_after,
                operation_count: Mutex::new(0),
            }
        }

        fn after_mutation(&self) -> std::io::Result<()> {
            let mut count = self.operation_count.lock().unwrap();
            *count += 1;
            if *count == self.fail_after {
                Err(std::io::Error::other(format!(
                    "injected reconcile interruption after operation {}",
                    self.fail_after
                )))
            } else {
                Ok(())
            }
        }
    }

    impl RestoreFileOps for ReconcileInterruptOps {
        fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
            StdRestoreFileOps.try_exists(path)
        }
        fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.rename(source, destination)?;
            self.after_mutation()
        }
        fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.replace(source, destination)?;
            self.after_mutation()
        }
        fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
            StdRestoreFileOps.copy(source, destination)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.remove_file(path)?;
            self.after_mutation()
        }
        fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            StdRestoreFileOps.write_file(path, bytes)
        }
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            StdRestoreFileOps.read_file(path)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.sync_parent(path)?;
            self.after_mutation()
        }
        fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
            StdRestoreFileOps.checkpoint(conn)
        }
    }

    impl RecordingOps {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }
        fn record(&self, event: &'static str) {
            self.events.lock().unwrap().push(event);
        }
    }

    impl RestoreFileOps for RecordingOps {
        fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
            StdRestoreFileOps.try_exists(path)
        }
        fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            self.record("rename");
            StdRestoreFileOps.rename(source, destination)
        }
        fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            self.record("replace");
            StdRestoreFileOps.replace(source, destination)
        }
        fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
            StdRestoreFileOps.copy(source, destination)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.remove_file(path)
        }
        fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            self.record("write");
            StdRestoreFileOps.write_file(path, bytes)
        }
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            StdRestoreFileOps.read_file(path)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            self.record("sync_file");
            StdRestoreFileOps.sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            self.record("sync_parent");
            StdRestoreFileOps.sync_parent(path)
        }
        fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
            StdRestoreFileOps.checkpoint(conn)
        }
    }

    impl CommittedInterruptOps {
        fn new(fail_at: usize) -> Self {
            Self {
                fail_at,
                committed: Mutex::new(false),
                operation_count: Mutex::new(0),
            }
        }
        fn maybe_interrupt(&self) -> std::io::Result<()> {
            if !*self.committed.lock().unwrap() {
                return Ok(());
            }
            let mut count = self.operation_count.lock().unwrap();
            *count += 1;
            if *count == self.fail_at {
                Err(std::io::Error::other(format!(
                    "injected committed interruption {}",
                    self.fail_at
                )))
            } else {
                Ok(())
            }
        }
    }

    impl RestoreFileOps for CommittedInterruptOps {
        fn try_exists(&self, path: &Path) -> std::io::Result<bool> {
            StdRestoreFileOps.try_exists(path)
        }
        fn rename(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.rename(source, destination)
        }
        fn replace(&self, source: &Path, destination: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.replace(source, destination)?;
            *self.committed.lock().unwrap() = true;
            Ok(())
        }
        fn copy(&self, source: &Path, destination: &Path) -> std::io::Result<u64> {
            StdRestoreFileOps.copy(source, destination)
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            self.maybe_interrupt()?;
            StdRestoreFileOps.remove_file(path)
        }
        fn write_file(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
            StdRestoreFileOps.write_file(path, bytes)
        }
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            StdRestoreFileOps.read_file(path)
        }
        fn sync_file(&self, path: &Path) -> std::io::Result<()> {
            StdRestoreFileOps.sync_file(path)
        }
        fn sync_parent(&self, path: &Path) -> std::io::Result<()> {
            self.maybe_interrupt()?;
            StdRestoreFileOps.sync_parent(path)
        }
        fn checkpoint(&self, conn: &DbConnection) -> Result<(i64, i64, i64), rusqlite::Error> {
            StdRestoreFileOps.checkpoint(conn)
        }
    }

    fn database_with_supplier(path: &Path, name: &str) -> DbConnection {
        let conn = db::init_database(path.to_str().unwrap()).unwrap();
        conn.execute(
            "INSERT INTO suppliers (name, created_at) VALUES (?1, '2026-07-18T00:00:00')",
            [name],
        )
        .unwrap();
        conn
    }

    fn supplier_names(conn: &DbConnection) -> Vec<String> {
        let mut statement = conn
            .prepare("SELECT name FROM suppliers ORDER BY name")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn write_test_manifest(
        paths: &RestorePaths,
        phase: ManifestPhase,
        files: &[&str],
        attempt: &str,
    ) {
        let manifest = RestoreManifest {
            attempt_id: attempt.to_string(),
            original_files: files.iter().map(|name| (*name).to_string()).collect(),
            phase,
        };
        write_manifest(&StdRestoreFileOps, paths, &manifest, false).unwrap();
    }

    fn assert_no_restore_artifacts(paths: &RestorePaths) {
        for path in [
            &paths.main_backup,
            &paths.wal_backup,
            &paths.shm_backup,
            &paths.manifest,
            &paths.manifest_temp,
        ] {
            assert!(!path.exists(), "unexpected artifact: {}", path.display());
        }
    }

    #[test]
    fn test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no() {
        // REQ-907 / 71 §71.7 ステップ 6a（MNT-01-D13、D-176）: 復元の前の DB に精算回数の key が無ければ、
        // 復元した DB の接続を公開する前に照合日時を消す（精算回数は backup のまま）。
        // 復元した DB への書込みに失敗すれば元の DB へ戻し、接続を公開しない
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        // backup は今の版の DB（前の版だと、復元の open の migration が先に key を消す）
        let backup_with_keys = |name: &str| {
            let path = dir.path().join(name);
            let backup = database_with_supplier(&path, "new");
            for (key, value) in [
                ("plu_register_snapshot_at", "2026-11-01T10:00:00"),
                ("plu_register_snapshot_settlement_no", "42"),
            ] {
                db::system_repo::upsert_setting(&backup, key, value).unwrap();
            }
            (path, backup)
        };
        let setting =
            |conn: &DbConnection, key: &str| db::system_repo::get_setting(conn, key).unwrap();

        // 成功: 照合日時だけが消え、精算回数は backup の値のまま。書出しは次の照合まで拒まれる
        let (backup_path, backup) = backup_with_keys("backup-ok.db");
        drop(backup);
        let conn = database_with_supplier(&db_path, "old");
        let mut restored = restore_backup(conn, &backup_path, &db_path, allows_pair)
            .unwrap()
            .0;
        assert_eq!(supplier_names(&restored), vec!["new"]);
        assert_eq!(setting(&restored, "plu_register_snapshot_at"), None);
        assert_eq!(
            setting(&restored, "plu_register_snapshot_settlement_no").as_deref(),
            Some("42")
        );
        let refused = crate::biz::plu_export_service::prepare_plu_export(
            &mut restored,
            crate::biz::plu_export_service::PluExportPrepareRequest {
                mode: crate::biz::plu_export_service::ExportMode::Full,
            },
        );
        assert!(
            matches!(refused, Err(crate::biz::BizError::ValidationFailed(ref message)) if message.starts_with("register_snapshot_required")),
            "{refused:?}"
        );

        // 失敗: backup の中の trigger が照合日時の DELETE を拒む（production に hook を足さない）。
        // この restore は復元の前の DB の key が backup と等しいので引き継ぐ分岐に入る。照合日時を消すのは、
        // 復元の前の DB（1 回目に復元した DB）に照合日時が無いからで、どの restore でも消すからではない（TD-979）
        let (blocked_path, blocked) = backup_with_keys("backup-blocked.db");
        blocked
            .execute_batch(
                "CREATE TRIGGER block_snapshot_at_delete BEFORE DELETE ON app_settings
                 WHEN OLD.key = 'plu_register_snapshot_at'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;",
            )
            .unwrap();
        drop(blocked);
        match restore_backup(restored, &blocked_path, &db_path, allows_pair) {
            Err(RestoreError::Recovered(message)) => {
                assert!(message.contains("PLU の記録の更新に失敗"), "{message}")
            }
            other => panic!("Recovered が期待されるが {other:?}"),
        }
        assert_no_restore_artifacts(&RestorePaths::new(&db_path));
        // 元の DB（1 回目に復元した DB）に戻っている: trigger が無く、照合日時は消えたまま
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        let triggers: i64 = reopened
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'block_snapshot_at_delete'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(triggers, 0);
        assert_eq!(setting(&reopened, "plu_register_snapshot_at"), None);
    }

    // ---- MNT-01-D13（D-176）: PLU の記録の 1 組（`plu_slots`・精算回数・照合日時・待つ印）と未反映の印 ----

    const SNO: &str = "plu_register_snapshot_settlement_no";
    const AT: &str = "plu_register_snapshot_at";
    const WAIT: &str = "plu_register_snapshot_wait_next_close";
    const UNRECORDED: &str = "plu_register_snapshot_unrecorded_codes";
    /// 合成の JAN（枠の `scanning_code` に置くだけで、書出しはしない）
    const JAN_X: &str = "4900000000017";
    /// 復元の前の DB の照合日時（整形し直さず、文字列のまま引き継ぐ）
    const T: &str = "2026-11-20T09:08:07+09:00";
    const BACKUP_AT: &str = "2026-11-01T10:00:00";
    /// `app_settings` に置く（key, 値）の並び
    type Keys = &'static [(&'static str, &'static str)];

    /// 合成の PLU の記録（key と枠）を持つ今の版の DB。枠の日時の列は `supplier` ごとに違う値にする
    fn plu_database(
        path: &Path,
        supplier: &str,
        settings: &[(&str, &str)],
        slots: &[(i64, &str, PluSlotStatus)],
    ) -> DbConnection {
        let conn = database_with_supplier(path, supplier);
        for (key, value) in settings {
            db::system_repo::upsert_setting(&conn, key, value).unwrap();
        }
        let stamp = format!("2026-11-12T00:00:00 {supplier}");
        for (memory_no, code, status) in slots {
            plu_slot_repo::update_slot(
                &conn,
                PluSlotUpdate {
                    memory_no: *memory_no,
                    scanning_code: Some(code),
                    status: *status,
                    reserved_at: Some(&stamp),
                    activated_at: (*status == PluSlotStatus::Active).then_some(stamp.as_str()),
                    updated_at: &stamp,
                },
            )
            .unwrap();
        }
        conn
    }

    fn setting(conn: &DbConnection, key: &str) -> Option<String> {
        db::system_repo::get_setting(conn, key).unwrap()
    }

    /// PLU の記録の 1 組: 全行・全列の枠と、精算回数・照合日時・待つ印・観測したが記録に無い番号の値
    fn plu_record(conn: &DbConnection) -> (Vec<PluSlot>, [Option<String>; 4]) {
        (
            plu_slot_repo::list_slots(conn).unwrap(),
            [SNO, AT, WAIT, UNRECORDED].map(|key| setting(conn, key)),
        )
    }

    /// 合成の商品。`plu_exported_at`・`updated_at` は売価ごとに違う固定の値にする（今の時刻にしない）
    fn seed_plu_product(
        conn: &DbConnection,
        product_code: &str,
        plu_target: bool,
        plu_dirty: bool,
        is_discontinued: bool,
        selling_price: i64,
    ) {
        let product = crate::db::product_repo::NewProduct {
            instore_code: None,
            product_code: product_code.to_string(),
            jan_code: None,
            name: product_code.to_string(),
            department_id: 1,
            supplier_id: None,
            selling_price,
            cost_price_centi: 300,
            tax_rate: "10".to_string(),
            maker_code: None,
            stock_quantity: 10,
            stock_unit: "pcs".to_string(),
            is_discontinued,
            plu_dirty,
            plu_exported_at: Some(format!("2026-01-02T00:00:00 {selling_price}")),
            plu_target,
            pos_stock_sync: true,
        };
        crate::db::product_repo::insert_product(conn, &product).unwrap();
        conn.execute(
            "UPDATE products SET updated_at = ?2 WHERE product_code = ?1",
            rusqlite::params![product_code, format!("2026-01-01T00:00:00 {selling_price}")],
        )
        .unwrap();
    }

    /// 商品の `plu_dirty` の外の全列（restore が backup のまま残すもの）
    fn products_except_dirty(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
        dump(
            conn,
            "SELECT product_code, jan_code, name, department_id, supplier_id, selling_price,
                    cost_price_centi, tax_rate, maker_code, stock_quantity, stock_unit,
                    is_discontinued, plu_exported_at, plu_target, pos_stock_sync, created_at, updated_at
             FROM products ORDER BY product_code",
        )
    }

    fn dirty_by_code(conn: &DbConnection) -> Vec<Vec<rusqlite::types::Value>> {
        dump(
            conn,
            "SELECT product_code, plu_dirty FROM products ORDER BY 1",
        )
    }

    fn assert_export_refused(conn: &mut DbConnection, label: &str) {
        let refused = crate::biz::plu_export_service::prepare_plu_export(
            conn,
            crate::biz::plu_export_service::PluExportPrepareRequest {
                mode: crate::biz::plu_export_service::ExportMode::Full,
            },
        );
        assert!(
            matches!(refused, Err(crate::biz::BizError::ValidationFailed(ref message)) if message.starts_with("register_snapshot_required")),
            "{label}: {refused:?}"
        );
    }

    #[test]
    fn test_restore_backup_req907_carries_plu_record_set_from_current_db() {
        // REQ-907 / 71 §71.7 ステップ 6a（MNT-01-D13、D-176 (1)）: 復元の前の DB の精算回数が backup 以上なら、
        // PLU の記録の 1 組を復元の前の DB のものにする。照合日時があれば書出しは止まらず、無ければ無いまま（backup の値を残さない）
        let dir = tempfile::tempdir().unwrap();
        let cases: [(&str, Keys, Keys); 2] = [
            (
                "照合日時がある（backup の待つ印は消える。観測したが記録に無い番号も復元の前の DB のもの）",
                &[(SNO, "45"), (AT, T), (UNRECORDED, r#"{"217":"OBS-CURRENT"}"#)],
                &[
                    (SNO, "40"),
                    (AT, BACKUP_AT),
                    (WAIT, "1"),
                    (UNRECORDED, r#"{"218":"OBS-BACKUP"}"#),
                ],
            ),
            (
                "照合日時が無く待つ印がある（backup の照合日時・観測の番号は残らない）",
                &[(SNO, "45"), (WAIT, "1")],
                &[
                    (SNO, "40"),
                    (AT, BACKUP_AT),
                    (UNRECORDED, r#"{"218":"OBS-BACKUP"}"#),
                ],
            ),
        ];
        for (index, (label, current_keys, backup_keys)) in cases.into_iter().enumerate() {
            let db_path = dir.path().join(format!("inventory-{index}.db"));
            let backup_path = dir.path().join(format!("backup-{index}.db"));
            // 同じ JAN を、復元の前の DB は 217 番の active、backup は 218 番の reserved で持つ
            let backup = plu_database(
                &backup_path,
                "new",
                backup_keys,
                &[
                    (218, JAN_X, PluSlotStatus::Reserved),
                    (400, "BACKUP-EXT", PluSlotStatus::External),
                ],
            );
            seed_plu_product(&backup, "P-1", true, false, false, 700);
            let backup_products = products_except_dirty(&backup);
            drop(backup);
            let conn = plu_database(
                &db_path,
                "old",
                current_keys,
                &[
                    (217, JAN_X, PluSlotStatus::Active),
                    (300, "CURRENT-EXT", PluSlotStatus::External),
                ],
            );
            seed_plu_product(&conn, "P-1", true, false, false, 500);
            let current = plu_record(&conn);

            let mut restored = restore_backup(conn, &backup_path, &db_path, allows_pair)
                .unwrap()
                .0;

            assert_eq!(plu_record(&restored), current, "{label}");
            assert_eq!(setting(&restored, SNO).as_deref(), Some("45"), "{label}");
            let summary = crate::biz::plu_export_service::get_plu_slot_summary(&restored).unwrap();
            assert!(summary.has_settlement_no, "{label}");
            let has_at = current_keys.iter().any(|(key, _)| *key == AT);
            assert_eq!(
                summary.snapshot_at.as_deref(),
                has_at.then_some(T),
                "{label}"
            );
            assert_eq!(setting(&restored, WAIT).is_some(), !has_at, "{label}");
            if !has_at {
                assert_export_refused(&mut restored, label);
            }
            // 枠・3 つの key・対象の商品の `plu_dirty` の外は backup のまま
            assert_eq!(supplier_names(&restored), vec!["new"], "{label}");
            assert_eq!(products_except_dirty(&restored), backup_products, "{label}");
        }
    }

    #[test]
    fn test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried() {
        // REQ-907 / 71 §71.7 ステップ 6a の表（MNT-01-D13、D-176）: 引き継がない行は backup のままで照合日時を消し、
        // 次の照合まで書出しを止める。復元の前の DB に精算回数の key が無ければ待つ印を置く。精算回数は整数で比べる
        let dir = tempfile::tempdir().unwrap();
        // (場合, 復元の前の DB の key, backup の key, 引き継ぐか, 引き継がないときの復元した DB の待つ印)
        let cases: [(&str, Keys, Keys, bool, bool); 9] = [
            (
                "backup の方が大きい（待つ印はどちらにも無い）",
                &[(SNO, "45"), (AT, T)],
                &[(SNO, "50"), (AT, BACKUP_AT)],
                false,
                false,
            ),
            (
                "backup の方が大きい（復元の前の DB に待つ印）",
                &[(SNO, "45"), (WAIT, "1")],
                &[(SNO, "50"), (AT, BACKUP_AT)],
                false,
                true,
            ),
            (
                "backup の方が大きい（backup に待つ印）",
                &[(SNO, "45"), (AT, T)],
                &[(SNO, "50"), (WAIT, "")],
                false,
                true,
            ),
            // 前の版から更新して最初の照合の前の形: key が無いまま reserved の行と照合日時を持つ
            (
                "復元の前の DB に key が無い",
                &[(AT, T)],
                &[(SNO, "42"), (AT, BACKUP_AT)],
                false,
                true,
            ),
            (
                "どちらにも key が無い",
                &[],
                &[(AT, BACKUP_AT)],
                false,
                true,
            ),
            (
                "等しい（042 と 42）",
                &[(SNO, "042"), (AT, T)],
                &[(SNO, "42"), (AT, BACKUP_AT)],
                true,
                false,
            ),
            // 文字列のまま比べると backup の方が大きい
            (
                "backup の方が小さい（100 と 99）",
                &[(SNO, "100"), (AT, T)],
                &[(SNO, "99"), (AT, BACKUP_AT)],
                true,
                false,
            ),
            (
                "backup に key が無い",
                &[(SNO, "45"), (AT, T)],
                &[(AT, BACKUP_AT), (WAIT, "1")],
                true,
                false,
            ),
            (
                "backup の key が整数として読めない",
                &[(SNO, "45"), (AT, T)],
                &[(SNO, "4x"), (AT, BACKUP_AT)],
                true,
                false,
            ),
        ];
        for (index, (label, current_keys, backup_keys, carried, wait_expected)) in
            cases.into_iter().enumerate()
        {
            let db_path = dir.path().join(format!("inventory-{index}.db"));
            let backup_path = dir.path().join(format!("backup-{index}.db"));
            let backup = plu_database(
                &backup_path,
                "new",
                backup_keys,
                &[(218, JAN_X, PluSlotStatus::Active)],
            );
            let (backup_slots, [backup_sno, _, _, _]) = plu_record(&backup);
            drop(backup);
            let conn = plu_database(
                &db_path,
                "old",
                current_keys,
                &[(217, JAN_X, PluSlotStatus::Reserved)],
            );
            let current = plu_record(&conn);

            let mut restored = restore_backup(conn, &backup_path, &db_path, allows_pair)
                .unwrap()
                .0;

            assert_eq!(supplier_names(&restored), vec!["new"], "{label}");
            if carried {
                assert_eq!(plu_record(&restored), current, "{label}");
                continue;
            }
            let (slots, [sno, at, wait, _]) = plu_record(&restored);
            assert_eq!(slots, backup_slots, "{label}");
            assert_eq!(
                sno, backup_sno,
                "{label}: 精算回数の key は backup のまま（無ければ無いまま）"
            );
            assert_eq!(at, None, "{label}");
            assert_eq!(wait.is_some(), wait_expected, "{label}");
            assert_export_refused(&mut restored, label);
            let summary = crate::biz::plu_export_service::get_plu_slot_summary(&restored).unwrap();
            assert_eq!(summary.has_settlement_no, backup_sno.is_some(), "{label}");
        }
    }

    #[test]
    fn test_restore_backup_req907_unreadable_or_incomplete_current_state_follows_dr2() {
        // REQ-907 / 71 §71.7 ステップ 6a の表（MNT-01-D13、DR-2）: 復元の前の DB の key が整数として読めない文字列なら
        // 1 組をそのまま引き継ぐ（止まっていた照合を restore で解かない）。読むときの SQL の error と
        // `plu_slots` の行の欠けは、読めた待つ印の外を引き継がず、記録を残して復元を続ける
        use crate::biz::plu_export_service::{
            refresh_plu_register_snapshot_from_sd, tests::snapshot_bytes,
            PluRegisterSnapshotRefresh,
        };
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("backup.db");
        // backup の 217 番は商品 A の JAN の active
        let backup = plu_database(
            &backup_path,
            "new",
            &[(SNO, "40"), (AT, BACKUP_AT)],
            &[(217, JAN_X, PluSlotStatus::Active)],
        );
        let backup_slots = plu_record(&backup).0;
        drop(backup);

        for (index, unreadable) in ["4x", "", "9223372036854775808"].into_iter().enumerate() {
            let db_path = dir.path().join(format!("unreadable-{index}.db"));
            let conn = plu_database(
                &db_path,
                "old",
                &[(SNO, unreadable), (AT, T)],
                &[(218, JAN_X, PluSlotStatus::Active)],
            );
            let current = plu_record(&conn);
            let mut restored = restore_backup(conn, &backup_path, &db_path, allows_pair)
                .unwrap()
                .0;
            assert_eq!(plu_record(&restored), current, "{unreadable:?}");
            assert_eq!(setting(&restored, SNO).as_deref(), Some(unreadable));
            // 大きい精算回数の SD でも照合しない
            let refresh = refresh_plu_register_snapshot_from_sd(
                &mut restored,
                &[snapshot_bytes("0099", &[])],
            )
            .unwrap();
            assert!(
                matches!(refresh, PluRegisterSnapshotRefresh::Unchanged),
                "{unreadable:?}: {refresh:?}"
            );
            assert_eq!(plu_record(&restored), current, "{unreadable:?}");
        }

        // (復元の前の DB の壊し方, 復元した DB に待つ印があるか)。復元の前の DB だけが待つ印を持つ
        let broken: [(&str, &str, bool); 6] = [
            (
                "plu_slots を読めない",
                "ALTER TABLE plu_slots RENAME TO plu_slots_moved",
                true,
            ),
            (
                "精算回数の key を読めない",
                "UPDATE app_settings SET value = X'3435' WHERE key = 'plu_register_snapshot_settlement_no'",
                true,
            ),
            (
                "照合日時の key を読めない",
                "UPDATE app_settings SET value = X'3435' WHERE key = 'plu_register_snapshot_at'",
                true,
            ),
            (
                "待つ印の key を読めない",
                "UPDATE app_settings SET value = X'31' WHERE key = 'plu_register_snapshot_wait_next_close'",
                false,
            ),
            (
                "217 番の行だけが欠けている",
                "DELETE FROM plu_slots WHERE memory_no = 217",
                true,
            ),
            ("行が 0 件", "DELETE FROM plu_slots", true),
        ];
        for (index, (label, break_sql, wait)) in broken.into_iter().enumerate() {
            let db_path = dir.path().join(format!("broken-{index}.db"));
            let conn = plu_database(
                &db_path,
                "old",
                &[(SNO, "45"), (AT, T), (WAIT, "1")],
                &[(218, JAN_X, PluSlotStatus::Active)],
            );
            conn.execute_batch(break_sql).unwrap();

            let (restored, logs) = crate::test_tracing::capture(|| {
                restore_backup(conn, &backup_path, &db_path, allows_pair)
            });
            let restored = restored
                .unwrap_or_else(|error| panic!("{label}: {error:?}"))
                .0;

            assert!(
                logs.contains("WARN") && logs.contains("PLU の記録を引き継ぎません"),
                "{label}: {logs}"
            );
            let (slots, [sno, at, wait_flag, _]) = plu_record(&restored);
            assert_eq!(
                slots, backup_slots,
                "{label}: 217 番は backup の active のまま"
            );
            assert_eq!(sno.as_deref(), Some("40"), "{label}");
            assert_eq!(at, None, "{label}");
            assert_eq!(wait_flag.is_some(), wait, "{label}");
        }
    }

    #[test]
    fn test_restore_backup_req907_carry_write_failure_recovers() {
        // REQ-907 / 71 §71.7 ステップ 6a・8（MNT-01-D13・D5）: 復元した DB への読み書きのどれが失敗しても
        // 元の DB へ戻し、復元した DB の接続を公開しない。失敗は backup の中の trigger で起こす（production に hook を足さない）
        let dir = tempfile::tempdir().unwrap();
        let base_path = dir.path().join("backup-base.db");
        let base = plu_database(
            &base_path,
            "new",
            &[(SNO, "40"), (AT, BACKUP_AT)],
            &[(218, JAN_X, PluSlotStatus::Reserved)],
        );
        seed_plu_product(&base, "P-1", true, false, false, 700);
        drop(base);

        let block_write = |key: &str| {
            format!(
                "CREATE TRIGGER block_insert BEFORE INSERT ON app_settings WHEN NEW.key = '{key}'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;
                 CREATE TRIGGER block_update BEFORE UPDATE ON app_settings WHEN NEW.key = '{key}'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;"
            )
        };
        let block_delete = |key: &str| {
            format!(
                "CREATE TRIGGER block_delete BEFORE DELETE ON app_settings WHEN OLD.key = '{key}'
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;"
            )
        };
        let block_products = "CREATE TRIGGER block_dirty BEFORE UPDATE OF plu_dirty ON products
                              BEGIN SELECT RAISE(ABORT, 'injected'); END;"
            .to_string();
        let add_wait = "INSERT INTO app_settings (key, value, updated_at)
                        VALUES ('plu_register_snapshot_wait_next_close', '1', '2026-11-01T10:00:00');";

        // 復元の前の DB の形ごとに、その行が行う書込みを 1 つずつ拒む
        let carried_with_at: Keys = &[(SNO, "45"), (AT, T)];
        let carried_without_at: Keys = &[(SNO, "45"), (WAIT, "1")];
        let not_carried: Keys = &[];
        let cases: Vec<(&str, Keys, String)> = vec![
            ("引き継ぐ: 精算回数の key の書込み", carried_with_at, block_write(SNO)),
            ("引き継ぐ: 照合日時の key の書込み", carried_with_at, block_write(AT)),
            (
                "引き継ぐ: 待つ印の key の DELETE",
                carried_with_at,
                format!("{add_wait}{}", block_delete(WAIT)),
            ),
            (
                "引き継ぐ: plu_slots の UPDATE",
                carried_with_at,
                "CREATE TRIGGER block_slots BEFORE UPDATE ON plu_slots
                 BEGIN SELECT RAISE(ABORT, 'injected'); END;"
                    .to_string(),
            ),
            ("引き継ぐ: products の plu_dirty の UPDATE", carried_with_at, block_products.clone()),
            ("引き継ぐ: 照合日時の key の DELETE", carried_without_at, block_delete(AT)),
            ("引き継ぐ: 待つ印の key の書込み", carried_without_at, block_write(WAIT)),
            ("引き継がない: 照合日時の key の DELETE", not_carried, block_delete(AT)),
            ("引き継がない: 待つ印の key の書込み", not_carried, block_write(WAIT)),
            ("引き継がない: products の plu_dirty の UPDATE", not_carried, block_products),
            // 復元した DB の精算回数の key を読むときの SQL の error（値が BLOB。行が無い・読めない文字列のどちらとも違う）
            (
                "復元した DB の key の読みの error",
                carried_with_at,
                "UPDATE app_settings SET value = X'3530' WHERE key = 'plu_register_snapshot_settlement_no';"
                    .to_string(),
            ),
        ];
        for (index, (label, current_keys, inject_sql)) in cases.into_iter().enumerate() {
            let db_path = dir.path().join(format!("inventory-{index}.db"));
            let backup_path = dir.path().join(format!("backup-{index}.db"));
            std::fs::copy(&base_path, &backup_path).unwrap();
            let backup = db::open_existing_database(backup_path.to_str().unwrap()).unwrap();
            backup.execute_batch(&inject_sql).unwrap();
            drop(backup);
            let conn = plu_database(
                &db_path,
                "old",
                current_keys,
                &[(217, JAN_X, PluSlotStatus::Active)],
            );
            seed_plu_product(&conn, "P-1", true, false, false, 500);
            let before = (plu_record(&conn), dirty_by_code(&conn));

            match restore_backup(conn, &backup_path, &db_path, allows_pair) {
                Err(RestoreError::Recovered(message)) => {
                    assert!(
                        message.contains("PLU の記録の更新に失敗"),
                        "{label}: {message}"
                    )
                }
                other => panic!("{label}: Recovered が期待されるが {other:?}"),
            }

            assert_no_restore_artifacts(&RestorePaths::new(&db_path));
            // 元の DB に戻っている（key が 45・照合日時が T のまま、枠と商品の未反映の印が復元の前のまま）
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(supplier_names(&reopened), vec!["old"], "{label}");
            assert_eq!(
                (plu_record(&reopened), dirty_by_code(&reopened)),
                before,
                "{label}"
            );
        }
    }

    #[test]
    fn test_restore_backup_req907_marks_all_plu_target_products_dirty() {
        // REQ-907 / 71 §71.7 ステップ 6a（MNT-01-D13、D-176 (3)、DR-6）: restore の直後、PLU の対象の商品は全部未反映。
        // 対象でない商品と、`plu_dirty` の外の列は backup のまま。引き継ぐ側でも引き継がない側でも同じ
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("backup.db");
        let backup = plu_database(&backup_path, "new", &[(SNO, "40"), (AT, BACKUP_AT)], &[]);
        seed_plu_product(&backup, "TARGET-CLEAN", true, false, false, 100);
        seed_plu_product(&backup, "TARGET-DIRTY", true, true, false, 200);
        seed_plu_product(&backup, "OFF-CLEAN", false, false, false, 300);
        seed_plu_product(&backup, "DISCONTINUED", false, false, true, 400);
        let backup_products = products_except_dirty(&backup);
        drop(backup);
        let empty_path = dir.path().join("backup-empty.db");
        drop(plu_database(&empty_path, "new", &[(SNO, "40")], &[]));

        let sides: [(&str, Keys); 2] = [
            ("引き継ぐ側", &[(SNO, "45"), (AT, T)]),
            ("引き継がない側", &[]),
        ];
        for (index, (label, current_keys)) in sides.into_iter().enumerate() {
            let db_path = dir.path().join(format!("inventory-{index}.db"));
            let conn = plu_database(&db_path, "old", current_keys, &[]);
            // 復元の前の DB の値は使わない
            seed_plu_product(&conn, "TARGET-CLEAN", false, false, false, 900);
            let restored = restore_backup(conn, &backup_path, &db_path, allows_pair)
                .unwrap()
                .0;
            let dirty: Vec<(String, bool)> = restored
                .prepare("SELECT product_code, plu_dirty FROM products ORDER BY 1")
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            assert_eq!(
                dirty,
                [
                    ("DISCONTINUED", false),
                    ("OFF-CLEAN", false),
                    ("TARGET-CLEAN", true),
                    ("TARGET-DIRTY", true),
                ]
                .map(|(code, dirty)| (code.to_string(), dirty)),
                "{label}"
            );
            assert_eq!(products_except_dirty(&restored), backup_products, "{label}");

            // 対象の商品が 0 件の backup でも成功する
            let restored = restore_backup(restored, &empty_path, &db_path, allows_pair)
                .unwrap()
                .0;
            assert!(dirty_by_code(&restored).is_empty(), "{label}");
        }
    }

    #[test]
    fn test_restore_req901_manifest_temp_cleanup_failure_warns_and_preserves_recovered_error() {
        // REQ-901 / MNT-01-D1/D4/D5/D6: initial manifest write の主失敗を
        // cleanup failure で置換せず、path/error/context 付き WARN を残す
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        let paths = RestorePaths::new(&db_path);
        let ops = InjectedOps::new(InjectedFailure::ManifestTempWriteAndCleanup);

        let (error, logs) = crate::test_tracing::capture(|| {
            restore_backup_with_ops(conn, &backup_path, &db_path, &ops, allows_pair).unwrap_err()
        });

        match error {
            RestoreError::Recovered(message) => {
                assert!(message.contains("injected manifest temp write failure"));
                assert!(!message.contains("cleanup failure"));
            }
            other => panic!("Recovered が期待されるが {other:?}"),
        }
        assert!(logs.contains("WARN") && logs.contains("cleanupに失敗"));
        assert!(logs.contains("injected manifest temp cleanup failure"));
        assert!(logs.contains(paths.manifest_temp.to_string_lossy().as_ref()));
        assert!(paths.main.exists(), "manifest 前なので現行 DB は未変更");
        assert!(!paths.main_backup.exists());
        assert!(!paths.manifest.exists());
        assert!(
            paths.manifest_temp.exists(),
            "注入した cleanup failure の残置を観測する"
        );
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old"]);
    }

    #[test]
    fn test_restore_req901_b1_evacuation_failure_preserves_real_wal_snapshot() {
        // REQ-901 / Matrix B1: WAL frame existence assert + deterministic rename failpoint.
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old-main");
        conn.execute_batch("PRAGMA wal_autocheckpoint=0; INSERT INTO suppliers (name, created_at) VALUES ('old-wal', '2026-07-18T00:00:01');").unwrap();
        let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
        assert!(
            std::fs::metadata(&wal_path).unwrap().len() > 32,
            "WAL frame fixture required"
        );
        let reader = rusqlite::Connection::open(&db_path).unwrap();
        reader
            .execute_batch("BEGIN; SELECT COUNT(*) FROM suppliers;")
            .unwrap();
        drop(database_with_supplier(&backup_path, "new"));

        for failure in [InjectedFailure::EvacuateWal, InjectedFailure::EvacuateShm] {
            let ops = InjectedOps {
                busy_checkpoint: true,
                ..InjectedOps::new(failure)
            };
            let current = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            let error = restore_backup_with_ops(current, &backup_path, &db_path, &ops, allows_pair)
                .unwrap_err();
            assert!(matches!(error, RestoreError::Recovered(_)));
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(supplier_names(&reopened), vec!["old-main", "old-wal"]);
            drop(reopened);
            assert_no_restore_artifacts(&RestorePaths::new(&db_path));
        }
        drop(conn);
        drop(reader);
    }

    #[test]
    fn test_restore_req901_b2_checkpoint_complete_and_busy_never_mix_old_wal() {
        // REQ-901 / Matrix B2: 3列標準系・busy=1・SQL Err のいずれも一式退避で混在を防ぐ。
        for ops in [
            InjectedOps::new(InjectedFailure::None),
            InjectedOps::busy(),
            InjectedOps::new(InjectedFailure::CheckpointSql),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let backup_path = dir.path().join("replacement.db");
            let conn = database_with_supplier(&db_path, "old");
            conn.execute_batch("PRAGMA wal_autocheckpoint=0; INSERT INTO suppliers (name, created_at) VALUES ('old-wal', '2026-07-18T00:00:01');").unwrap();
            assert!(
                std::fs::metadata(format!("{}-wal", db_path.display()))
                    .unwrap()
                    .len()
                    > 32
            );
            drop(database_with_supplier(&backup_path, "new-only"));
            let restored = restore_backup_with_ops(conn, &backup_path, &db_path, &ops, allows_pair)
                .unwrap()
                .0;
            assert_eq!(supplier_names(&restored), vec!["new-only"]);
            drop(restored);
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(supplier_names(&reopened), vec!["new-only"]);
        }
    }

    #[test]
    fn test_restore_req901_newer_schema_backup_rolls_back_to_current() {
        // REQ-901 / MNT-03-D11（波及）/ Matrix T10: 新しすぎる版の backup は差し替え後の open で拒否され、現在の DB へ戻る
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old");
        let newer = crate::db::test_support::write_newer_schema_db(&backup_path);
        {
            let backup = rusqlite::Connection::open(&backup_path).unwrap();
            backup
                .execute(
                    "INSERT INTO suppliers (name, created_at) VALUES ('new', '2026-07-18T00:00:00')",
                    [],
                )
                .unwrap();
        }

        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &InjectedOps::new(InjectedFailure::None),
            allows_pair,
        )
        .unwrap_err();

        match error {
            RestoreError::Recovered(message) => {
                assert!(
                    message.contains(&format!("データの版: {newer}")),
                    "版の detail が必要: {message}"
                );
            }
            other => panic!("Recovered が期待されるが {other:?}"),
        }
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old"]);
        drop(reopened);
        assert_no_restore_artifacts(&RestorePaths::new(&db_path));
    }

    #[test]
    fn test_restore_req901_b5_removes_new_generation_sidecars_on_rollback() {
        // REQ-901 / Matrix B5
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &InjectedOps::new(InjectedFailure::CorruptInstall),
            allows_pair,
        )
        .unwrap_err();
        assert!(matches!(error, RestoreError::Recovered(_)));
        assert!(!PathBuf::from(format!("{}-wal", db_path.display())).exists());
        assert!(!PathBuf::from(format!("{}-shm", db_path.display())).exists());
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old"]);
    }

    #[test]
    fn test_restore_req901_b12_rollback_failure_is_fatal_and_reconcilable() {
        // REQ-901 / Matrix B3, B12
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        let (error, logs) = crate::test_tracing::capture(|| {
            restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &InjectedOps::new(InjectedFailure::RollbackOfRollback),
                allows_pair,
            )
            .unwrap_err()
        });
        assert!(matches!(error, RestoreError::Unrecoverable(_)));
        assert!(logs.contains("ERROR"), "captured logs: {logs:?}");
        assert!(logs.contains("退避巻き戻し自体に失敗（致命的）"));
        let paths = RestorePaths::new(&db_path);
        assert!(paths.main_backup.exists() && paths.manifest.exists());
        assert!(db::open_existing_database(db_path.to_str().unwrap()).is_err());
        assert!(
            !db_path.exists(),
            "NO_CREATE recovery must not manufacture an empty DB"
        );
        assert_eq!(
            reconcile_restore(&db_path).unwrap(),
            ReconcileState::Recovered
        );
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old"]);
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b12_partial_rollback_failure_reconciles_remaining_wal() {
        // REQ-901 / Matrix B12: main 復帰後の WAL 巻き戻し失敗も R2 へ収束する。
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old-main");
        conn.execute_batch(
            "PRAGMA wal_autocheckpoint=0;
             INSERT INTO suppliers (name, created_at)
             VALUES ('old-wal', '2026-07-18T00:00:01');",
        )
        .unwrap();
        // close の後も WAL を残す。別の接続を開いたままにすると、Windows では main の退避が共有違反（os error 32）で失敗し B12 に届かない
        conn.set_db_config(
            rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
            true,
        )
        .unwrap();
        drop(database_with_supplier(&backup_path, "new"));
        let ops = InjectedOps {
            busy_checkpoint: true,
            ..InjectedOps::new(InjectedFailure::RollbackWalAfterMain)
        };

        let error =
            restore_backup_with_ops(conn, &backup_path, &db_path, &ops, allows_pair).unwrap_err();
        let paths = RestorePaths::new(&db_path);
        assert!(matches!(error, RestoreError::Unrecoverable(_)), "{error:?}");
        assert!(paths.main.exists());
        assert!(paths.wal_backup.exists() && paths.manifest.exists());
        assert_eq!(
            reconcile_restore(&db_path).unwrap(),
            ReconcileState::Recovered
        );
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old-main", "old-wal"]);
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b4_reconcile_r1_r2_r4_and_reinterruption() {
        // REQ-901 / Matrix B4, B9
        for subset in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let paths = RestorePaths::new(&db_path);
            drop(database_with_supplier(&db_path, "old"));
            std::fs::rename(&paths.main, &paths.main_backup).unwrap();
            if subset {
                drop(database_with_supplier(&paths.main, "interrupted-new"));
                write_test_manifest(&paths, ManifestPhase::Active, &["main", "wal"], "r2");
            } else {
                write_test_manifest(&paths, ManifestPhase::Active, &["main"], "r1");
            }
            assert_eq!(
                reconcile_restore(&db_path).unwrap(),
                ReconcileState::Recovered
            );
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(supplier_names(&reopened), vec!["old"]);
            assert_no_restore_artifacts(&paths);
        }

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let paths = RestorePaths::new(&db_path);
        drop(database_with_supplier(&db_path, "new"));
        std::fs::write(&paths.main_backup, b"old artifact").unwrap();
        write_test_manifest(&paths, ManifestPhase::Committed, &["main"], "r4-attempt");
        assert_eq!(
            reconcile_restore(&db_path).unwrap(),
            ReconcileState::CommittedPendingLog
        );
        assert!(!paths.main_backup.exists() && paths.manifest.exists());
        let conn = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        complete_reconciled_restore(&conn, &db_path).unwrap();
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b4_r1_removes_unrecorded_new_generation_sidecars() {
        // REQ-901 / Matrix B4: R1 は記録集合外を含む元名側の新世代を全除去する。
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let paths = RestorePaths::new(&db_path);
        let old = database_with_supplier(&db_path, "old");
        drop(old);
        std::fs::rename(&paths.main, &paths.main_backup).unwrap();
        std::fs::write(&paths.main, b"untrusted-new-main").unwrap();
        std::fs::write(&paths.wal, b"unrecorded-new-wal").unwrap();
        std::fs::write(&paths.shm, b"unrecorded-new-shm").unwrap();
        write_test_manifest(&paths, ManifestPhase::Active, &["main"], "r1-sidecars");

        assert_eq!(
            reconcile_restore(&db_path).unwrap(),
            ReconcileState::Recovered
        );
        assert!(!paths.wal.exists(), "R1 must remove new-generation WAL");
        assert!(!paths.shm.exists(), "R1 must remove new-generation SHM");
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["old"]);
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b9_new_restore_rejects_temp_only_residual() {
        // REQ-901 / Matrix B9: T0 は startup reconcile 専用。新規 restore は temp 遺物を保持して拒否する。
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let paths = RestorePaths::new(&db_path);
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        std::fs::write(&paths.manifest_temp, b"previous-attempt").unwrap();

        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &StdRestoreFileOps,
            allows_pair,
        )
        .unwrap_err();
        assert!(matches!(error, RestoreError::Unrecoverable(_)));
        assert_eq!(
            std::fs::read(&paths.manifest_temp).unwrap(),
            b"previous-attempt",
            "新規 restore は前回 temp を勝手に解消しない"
        );
        assert_eq!(
            supplier_names(&db::open_existing_database(db_path.to_str().unwrap()).unwrap()),
            vec!["old"]
        );

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let paths = RestorePaths::new(&db_path);
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        write_test_manifest(
            &paths,
            ManifestPhase::Committed,
            &["main"],
            "committed-with-temp",
        );
        std::fs::write(&paths.manifest_temp, b"conflicting-attempt").unwrap();
        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &StdRestoreFileOps,
            allows_pair,
        )
        .unwrap_err();
        assert!(matches!(error, RestoreError::Unrecoverable(_)));
        assert!(paths.manifest.exists() && paths.manifest_temp.exists());
    }

    #[test]
    fn test_restore_req901_b4_reconcile_all_original_sidecar_sets() {
        // REQ-901 / Matrix B4: main / main+wal / main+shm / main+wal+shm.
        let source_dir = tempfile::tempdir().unwrap();
        let source_db = source_dir.path().join("source.db");
        let source = database_with_supplier(&source_db, "main-row");
        source
            .execute_batch(
                "PRAGMA wal_autocheckpoint=0;
             PRAGMA wal_checkpoint(TRUNCATE);
             INSERT INTO suppliers (name, created_at) VALUES ('wal-row', '2026-07-18T00:00:02');",
            )
            .unwrap();
        let source_wal = PathBuf::from(format!("{}-wal", source_db.display()));
        let source_shm = PathBuf::from(format!("{}-shm", source_db.display()));
        assert!(std::fs::metadata(&source_wal).unwrap().len() > 32);
        let main_bytes = std::fs::read(&source_db).unwrap();
        let wal_bytes = std::fs::read(&source_wal).unwrap();
        let shm_bytes = std::fs::read(&source_shm).unwrap();
        drop(source);

        for files in [
            vec!["main"],
            vec!["main", "wal"],
            vec!["main", "shm"],
            vec!["main", "wal", "shm"],
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let paths = RestorePaths::new(&db_path);
            std::fs::write(&paths.main_backup, &main_bytes).unwrap();
            if files.contains(&"wal") {
                std::fs::write(&paths.wal_backup, &wal_bytes).unwrap();
            }
            if files.contains(&"shm") {
                std::fs::write(&paths.shm_backup, &shm_bytes).unwrap();
            }
            write_test_manifest(&paths, ManifestPhase::Active, &files, "sidecar-set");

            assert_eq!(
                reconcile_restore(&db_path).unwrap(),
                ReconcileState::Recovered
            );
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert!(supplier_names(&reopened).contains(&"main-row".to_string()));
            if files.contains(&"wal") {
                assert!(supplier_names(&reopened).contains(&"wal-row".to_string()));
            }
            assert_no_restore_artifacts(&paths);
        }
    }

    #[test]
    fn test_restore_req901_b4_every_r1_r2_mutation_reinterruption_converges() {
        // REQ-901 / Matrix B4: 元集合4種 × 全退避prefix × reconcile各mutation/sync直後。
        let source_dir = tempfile::tempdir().unwrap();
        let source_db = source_dir.path().join("source.db");
        let source = database_with_supplier(&source_db, "old-main");
        source
            .execute_batch(
                "PRAGMA wal_autocheckpoint=0;
                 PRAGMA wal_checkpoint(TRUNCATE);
                 INSERT INTO suppliers (name, created_at)
                 VALUES ('old-wal', '2026-07-18T00:00:02');",
            )
            .unwrap();
        let source_paths = RestorePaths::new(&source_db);
        assert!(std::fs::metadata(&source_paths.wal).unwrap().len() > 32);
        let main_bytes = std::fs::read(&source_paths.main).unwrap();
        let wal_bytes = std::fs::read(&source_paths.wal).unwrap();
        let shm_bytes = std::fs::read(&source_paths.shm).unwrap();

        for recorded in [
            vec!["main"],
            vec!["main", "wal"],
            vec!["main", "shm"],
            vec!["main", "wal", "shm"],
        ] {
            for evacuated_count in 0..=recorded.len() {
                let mut observed_interruption = false;
                for fail_after in 1..=20 {
                    let dir = tempfile::tempdir().unwrap();
                    let db_path = dir.path().join("inventory.db");
                    let paths = RestorePaths::new(&db_path);
                    for (name, original, _) in paths.triples() {
                        if recorded.contains(&name) {
                            let bytes = match name {
                                "main" => &main_bytes,
                                "wal" => &wal_bytes,
                                "shm" => &shm_bytes,
                                _ => unreachable!(),
                            };
                            std::fs::write(original, bytes).unwrap();
                        }
                    }
                    for (_name, original, backup) in paths
                        .triples()
                        .into_iter()
                        .filter(|(name, _, _)| recorded.contains(name))
                        .take(evacuated_count)
                    {
                        std::fs::rename(original, backup).unwrap();
                    }
                    write_test_manifest(
                        &paths,
                        ManifestPhase::Active,
                        &recorded,
                        "all-reinterruptions",
                    );

                    if evacuated_count == recorded.len() {
                        // R1: attempt生成世代は記録集合外のsidecarを含め全て不可信。
                        std::fs::write(&paths.main, b"untrusted-main").unwrap();
                        std::fs::write(&paths.wal, b"untrusted-wal").unwrap();
                        std::fs::write(&paths.shm, b"untrusted-shm").unwrap();
                    }

                    let first = reconcile_restore_with_ops(
                        &db_path,
                        &ReconcileInterruptOps::new(fail_after),
                    );
                    if first.is_ok() {
                        break;
                    }
                    observed_interruption = true;
                    reconcile_restore(&db_path).unwrap();
                    let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
                    let names = supplier_names(&reopened);
                    assert!(names.contains(&"old-main".to_string()));
                    assert_eq!(
                        names.contains(&"old-wal".to_string()),
                        recorded.contains(&"wal"),
                        "recorded={recorded:?}, evacuated_count={evacuated_count}, fail_after={fail_after}"
                    );
                    drop(reopened);
                    assert_no_restore_artifacts(&paths);
                }
                assert!(
                    observed_interruption,
                    "fixture must exercise at least one failpoint: {recorded:?}/{evacuated_count}"
                );
            }
        }
        drop(source);
    }

    #[test]
    fn test_restore_req901_b6_b7_fail_closed_branches_preserve_artifacts() {
        // REQ-901 / Matrix B6, B7
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let paths = RestorePaths::new(&db_path);

        write_test_manifest(&paths, ManifestPhase::Active, &["main"], "r3");
        std::fs::write(&paths.main_backup, b"main").unwrap();
        std::fs::write(&paths.wal_backup, b"unexpected").unwrap();
        let before_manifest = std::fs::read(&paths.manifest).unwrap();
        assert!(reconcile_restore(&db_path).is_err());
        assert_eq!(std::fs::read(&paths.manifest).unwrap(), before_manifest);
        assert_eq!(std::fs::read(&paths.wal_backup).unwrap(), b"unexpected");

        let dir = tempfile::tempdir().unwrap();
        let paths = RestorePaths::new(&dir.path().join("inventory.db"));
        std::fs::write(&paths.main_backup, b"must-survive-r5").unwrap();
        assert!(reconcile_restore(&paths.main).is_err());
        assert_eq!(
            std::fs::read(&paths.main_backup).unwrap(),
            b"must-survive-r5"
        );

        std::fs::write(&paths.manifest, b"not-json").unwrap();
        assert!(reconcile_restore(&paths.main).is_err());
        assert_eq!(
            std::fs::read(&paths.main_backup).unwrap(),
            b"must-survive-r5"
        );

        std::fs::remove_file(&paths.main_backup).unwrap();
        assert_eq!(
            reconcile_restore(&paths.main).unwrap(),
            ReconcileState::Clean
        );
        assert!(
            !paths.manifest.exists(),
            "R6 removes malformed manifest without backups"
        );

        let dir = tempfile::tempdir().unwrap();
        let paths = RestorePaths::new(&dir.path().join("inventory.db"));
        write_test_manifest(&paths, ManifestPhase::Active, &["main"], "read-error-r6");
        assert_eq!(
            reconcile_restore_with_ops(
                &paths.main,
                &InjectedOps::new(InjectedFailure::ManifestRead),
            )
            .unwrap(),
            ReconcileState::Clean
        );
        assert!(
            !paths.manifest.exists(),
            "R6 removes unreadable manifest without backups"
        );
    }

    #[test]
    fn test_restore_req901_b8_log_classification_five_fixtures() {
        // REQ-901 / Matrix B8: 各 fixture は独立させ、集約結果と件数を厳密検査する。
        fn assert_fixture(
            rows: &[Option<&str>],
            expected: LogClassification,
            expected_count: i64,
            marker_remains: bool,
        ) {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let paths = RestorePaths::new(&db_path);
            let conn = database_with_supplier(&db_path, "data");
            write_test_manifest(&paths, ManifestPhase::Committed, &["main"], "target");
            for detail in rows {
                db::system_repo::insert_operation_log(
                    &conn,
                    &NewOperationLog {
                        operation_type: RESTORE_OPERATION.to_string(),
                        summary: "fixture".to_string(),
                        detail_json: detail.map(str::to_string),
                    },
                )
                .unwrap();
            }
            assert_eq!(classify_restore_log(&conn, "target").unwrap(), expected);
            let completed = complete_reconciled_restore(&conn, &db_path);
            assert_eq!(completed.is_err(), marker_remains);
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'backup_restore'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, expected_count);
            assert_eq!(paths.manifest.exists(), marker_remains);
            if expected == LogClassification::NoMatch {
                let summary: String = conn
                    .query_row(
                        "SELECT summary FROM operation_logs
                         WHERE operation_type = 'backup_restore'
                           AND json_extract(detail_json, '$.attempt_id') = 'target'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert!(summary.contains("起動時に確定"));
            }
        }

        assert_fixture(&[None], LogClassification::NoMatch, 2, false);
        assert_fixture(
            &[Some(r#"{"other":"missing"}"#)],
            LogClassification::NoMatch,
            2,
            false,
        );
        assert_fixture(
            &[Some(r#"{"attempt_id":"different"}"#)],
            LogClassification::NoMatch,
            2,
            false,
        );
        assert_fixture(&[Some("not-json")], LogClassification::Failed, 1, true);
        assert_fixture(
            &[Some("not-json"), Some(r#"{"attempt_id":"target"}"#)],
            LogClassification::AlreadyPresent,
            2,
            false,
        );

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let conn = database_with_supplier(&db_path, "data");
        conn.execute(
            "INSERT INTO operation_logs
             (operation_type, summary, detail_json, created_at)
             VALUES ('backup_restore', 'invalid typed row', X'00', '2026-07-18T00:00:00')",
            [],
        )
        .unwrap();
        db::system_repo::insert_operation_log(
            &conn,
            &NewOperationLog {
                operation_type: RESTORE_OPERATION.to_string(),
                summary: "exact after decode error".to_string(),
                detail_json: Some(r#"{"attempt_id":"target"}"#.to_string()),
            },
        )
        .unwrap();
        assert_eq!(
            classify_restore_log(&conn, "target").unwrap(),
            LogClassification::AlreadyPresent,
            "REQ-901 / Matrix B8: exact match wins over a prior row decode error"
        );
    }

    #[test]
    fn test_restore_req901_b9_committed_cleanup_converges_to_exactly_one_log() {
        // REQ-901 / Matrix B9: exact log + committed manifest is idempotent.
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let paths = RestorePaths::new(&db_path);
        let conn = database_with_supplier(&db_path, "new");
        write_test_manifest(&paths, ManifestPhase::Committed, &["main"], "attempt-once");
        db::system_repo::insert_operation_log(
            &conn,
            &NewOperationLog {
                operation_type: RESTORE_OPERATION.to_string(),
                summary: "already committed".to_string(),
                detail_json: Some(r#"{"attempt_id":"attempt-once"}"#.to_string()),
            },
        )
        .unwrap();
        complete_reconciled_restore(&conn, &db_path).unwrap();
        complete_reconciled_restore(&conn, &db_path).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'backup_restore'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b9_committed_escape_hatch_releases_all_log_failures() {
        // REQ-901 / Matrix B9: committed の最終補完は lookup/INSERT Failed でも新規 restore を塞がない。
        for lookup_failure in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let backup_path = dir.path().join("replacement.db");
            let paths = RestorePaths::new(&db_path);
            let conn = database_with_supplier(&db_path, "current-committed");
            drop(database_with_supplier(&backup_path, "replacement"));
            write_test_manifest(&paths, ManifestPhase::Committed, &["main"], "escape-hatch");
            std::fs::write(&paths.main_backup, b"obsolete-old-generation").unwrap();
            if lookup_failure {
                conn.execute_batch("DROP TABLE operation_logs;").unwrap();
            } else {
                conn.execute_batch(
                    "CREATE TRIGGER reject_restore_log
                     BEFORE INSERT ON operation_logs
                     WHEN NEW.operation_type = 'backup_restore'
                     BEGIN SELECT RAISE(ABORT, 'injected insert failure'); END;",
                )
                .unwrap();
            }

            let restored = restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &StdRestoreFileOps,
                allows_pair,
            )
            .unwrap()
            .0;
            assert_eq!(supplier_names(&restored), vec!["replacement"]);
            assert_no_restore_artifacts(&paths);
        }
    }

    #[test]
    fn test_restore_req901_b9_each_committed_cleanup_interruption_converges() {
        // REQ-901 / Matrix B9: backup unlink/sync, manifest unlink/sync の各直後を注入。
        for fail_at in 1..=5 {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let backup_path = dir.path().join("replacement.db");
            let conn = database_with_supplier(&db_path, "old");
            drop(database_with_supplier(&backup_path, "new"));
            let restore_result = restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &CommittedInterruptOps::new(fail_at),
                allows_pair,
            );
            match restore_result {
                Ok(restored) => drop(restored),
                Err(RestoreError::DurabilityUnknown(_)) if fail_at == 1 => {}
                Err(other) => panic!("unexpected fail_at={fail_at}: {other:?}"),
            }

            let paths = RestorePaths::new(&db_path);
            let state = reconcile_restore(&db_path).unwrap();
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            if state == ReconcileState::CommittedPendingLog {
                complete_reconciled_restore(&reopened, &db_path).unwrap();
            }
            assert_eq!(supplier_names(&reopened), vec!["new"]);
            let count: i64 = reopened
                .query_row(
                    "SELECT COUNT(*) FROM operation_logs WHERE operation_type = 'backup_restore'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "fail_at={fail_at}");
            assert_no_restore_artifacts(&paths);
        }
    }

    #[test]
    fn test_restore_req901_durability_unknown_only_after_committed_rename() {
        // REQ-901 / Matrix F2 / D5(e)(ii)
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let backup_path = dir.path().join("replacement.db");
        let conn = database_with_supplier(&db_path, "old");
        drop(database_with_supplier(&backup_path, "new"));
        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &InjectedOps::new(InjectedFailure::CommittedDirectorySync),
            allows_pair,
        )
        .unwrap_err();
        assert!(matches!(error, RestoreError::DurabilityUnknown(_)));
        let paths = RestorePaths::new(&db_path);
        let manifest: RestoreManifest =
            serde_json::from_slice(&std::fs::read(&paths.manifest).unwrap()).unwrap();
        assert_eq!(manifest.phase, ManifestPhase::Committed);
        assert_eq!(
            reconcile_restore(&db_path).unwrap(),
            ReconcileState::CommittedPendingLog
        );
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        complete_reconciled_restore(&reopened, &db_path).unwrap();
        assert_eq!(supplier_names(&reopened), vec!["new"]);
        assert_no_restore_artifacts(&paths);
    }

    #[test]
    fn test_restore_req901_b9_phase_update_pre_rename_failures_reconcile_old_snapshot() {
        // REQ-901 / Matrix B9 / D5(e)(i): committed rename 前は active を残し再起動必須。
        for stage in [
            PhaseUpdateFailure::TempWrite,
            PhaseUpdateFailure::TempSync,
            PhaseUpdateFailure::CanonicalReplace,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("inventory.db");
            let backup_path = dir.path().join("replacement.db");
            let conn = database_with_supplier(&db_path, "old");
            drop(database_with_supplier(&backup_path, "new"));

            let error = restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &PhaseUpdateFailureOps::new(stage),
                allows_pair,
            )
            .unwrap_err();
            assert!(matches!(error, RestoreError::Unrecoverable(_)));
            let paths = RestorePaths::new(&db_path);
            assert!(paths.manifest.exists() && paths.main_backup.exists());
            assert_eq!(
                reconcile_restore(&db_path).unwrap(),
                ReconcileState::Recovered
            );
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(supplier_names(&reopened), vec!["old"]);
            assert_no_restore_artifacts(&paths);
        }
    }

    #[test]
    fn test_restore_req901_manifest_write_sync_rename_directory_sync_order() {
        // REQ-901 / MNT-01-D5 / Matrix B9, X1(d)
        let dir = tempfile::tempdir().unwrap();
        let paths = RestorePaths::new(&dir.path().join("inventory.db"));
        let manifest = RestoreManifest {
            attempt_id: "ordering".to_string(),
            original_files: ["main".to_string()].into_iter().collect(),
            phase: ManifestPhase::Active,
        };
        let ops = RecordingOps::new();
        write_manifest(&ops, &paths, &manifest, false).unwrap();
        assert_eq!(
            *ops.events.lock().unwrap(),
            vec!["write", "sync_file", "rename", "sync_parent"]
        );
    }

    /// `open` の直後の位置から対応する `close` までの中身を返す（入れ子を数える）
    fn balanced(text: &str, open: char, close: char) -> &str {
        let mut depth = 0usize;
        for (index, ch) in text.char_indices() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    return &text[1..index];
                }
            }
        }
        panic!("対応する {close} が無い");
    }

    /// `crate::io::move_no_replace`（`io/mod.rs`）の Windows の分岐の `MoveFileExW` の flags。
    /// restore・backup の公開（`StdRestoreFileOps::publish_no_replace`）はこの関数へ委ねる
    fn windows_publish_flags(source: &str) -> Result<String, String> {
        let production = source
            .split(concat!("#[cfg(", "test)]\nmod tests {"))
            .next()
            .unwrap();
        let after_fn = production
            .split("fn move_no_replace(")
            .nth(1)
            .ok_or("move_no_replace の実装が無い")?;
        let body = balanced(&after_fn[after_fn.find('{').unwrap()..], '{', '}');
        if body.contains("MOVEFILE_REPLACE_EXISTING") {
            return Err("MOVEFILE_REPLACE_EXISTING がある".into());
        }
        let windows = body
            .split("#[cfg(windows)]")
            .nth(1)
            .ok_or("Windows の分岐が無い")?;
        if windows.matches("MoveFileExW(").count() != 1 {
            return Err("MoveFileExW の呼出しが 1 つでない".into());
        }
        let call = windows.split("MoveFileExW(").nth(1).unwrap();
        let args = balanced(&format!("({call}"), '(', ')').to_string();
        let mut depth = 0i32;
        let mut parts = vec![String::new()];
        for ch in args.chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(String::new());
                    continue;
                }
                _ => {}
            }
            parts.last_mut().unwrap().push(ch);
        }
        let parts: Vec<String> = parts
            .into_iter()
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() != 3 {
            return Err(format!("MoveFileExW の引数が 3 つでない: {parts:?}"));
        }
        Ok(parts[2].clone())
    }

    /// `StdRestoreFileOps::publish_no_replace` の本体（restore.rs の本体から）
    fn std_publish_body(source: &str) -> Result<String, String> {
        let production = source
            .split(concat!("#[cfg(", "test)]\nmod tests {"))
            .next()
            .unwrap();
        let after_fn = production
            .split("impl RestoreFileOps for StdRestoreFileOps")
            .nth(1)
            .ok_or("StdRestoreFileOps の impl が無い")?
            .split("fn publish_no_replace(")
            .nth(1)
            .ok_or("publish_no_replace の実装が無い")?;
        Ok(balanced(&after_fn[after_fn.find('{').unwrap()..], '{', '}').to_string())
    }

    /// restore の公開が IO の置き換えない移動を呼ぶだけか
    fn delegates_to_io(body: &str) -> bool {
        let code: String = body
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        code.trim() == "crate::io::move_no_replace(source, destination)"
    }

    #[test]
    fn test_publish_no_replace_req901_d7_windows_flags_exclude_replace_existing() {
        // REQ-901 / MNT-01-D7 / 71 §71.4.1: Linux の CI は #[cfg(windows)] を compile しないので、
        // Windows の公開が既存の正式名を置き換えないことを source で見る（restore の replace は見ない）。
        // 置き換えない移動の本体は `crate::io::move_no_replace`（29 §29.9.1）で、restore はそれを呼ぶだけ
        let io_source = include_str!("../io/mod.rs");
        // flags は `MOVEFILE_WRITE_THROUGH` だけ（置き換えの `MOVEFILE_REPLACE_EXISTING` も、別の volume へ
        // 写して消す `MOVEFILE_COPY_ALLOWED` も付けない）
        assert_eq!(
            windows_publish_flags(io_source).as_deref(),
            Ok("MOVEFILE_WRITE_THROUGH")
        );
        let restore_source = include_str!("restore.rs");
        assert!(delegates_to_io(&std_publish_body(restore_source).unwrap()));

        // mutant: move_no_replace の Windows の分岐の中だけを書き換える
        let fn_at = io_source.find("fn move_no_replace(").unwrap();
        let fn_at = fn_at + io_source[fn_at..].find("#[cfg(windows)]").unwrap();
        let fn_end = fn_at + io_source[fn_at..].find("\n}\n").unwrap();
        for (from, to) in [
            (
                "MOVEFILE_WRITE_THROUGH,",
                "MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,",
            ),
            (
                "MOVEFILE_WRITE_THROUGH,",
                "MOVEFILE_WRITE_THROUGH | MOVEFILE_COPY_ALLOWED,",
            ),
            ("MOVEFILE_WRITE_THROUGH,", "0,"),
            ("MoveFileExW(", "std_fs_rename("),
        ] {
            let region = &io_source[fn_at..fn_end];
            assert_eq!(
                region.matches(from).count(),
                1,
                "前提の文字列が無い: {from}"
            );
            let mutated = format!(
                "{}{}{}",
                &io_source[..fn_at],
                region.replacen(from, to, 1),
                &io_source[fn_end..]
            );
            assert_ne!(
                windows_publish_flags(&mutated).as_deref(),
                Ok("MOVEFILE_WRITE_THROUGH"),
                "red にならない: {to}"
            );
        }

        // mutant: restore の公開が IO を呼ばずに置き換える操作をする
        for (from, to) in [
            (
                "crate::io::move_no_replace(source, destination)",
                "std::fs::rename(source, destination)",
            ),
            (
                "crate::io::move_no_replace(source, destination)",
                "self.replace(source, destination)",
            ),
        ] {
            let mutated = restore_source.replacen(from, to, 1);
            assert_ne!(mutated, restore_source, "前提の文字列が無い: {from}");
            assert!(
                !delegates_to_io(&std_publish_body(&mutated).unwrap()),
                "red にならない: {to}"
            );
        }
    }

    #[test]
    fn test_restore_req901_d15_live_db_path_keeps_current_db() {
        // REQ-901 / UI-11b-D15 隣接（runtime (b)）: 「控えを選んで確かめる」でアプリの今の DB を選んでも DB を失わない
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let conn = database_with_supplier(&db_path, "今の行");
        let names_of = |dir: &Path| {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| !name.ends_with("-wal") && !name.ends_with("-shm"))
                .collect();
            names.sort();
            names
        };
        let before = names_of(dir.path());

        let result = restore_backup(conn, &db_path, &db_path, allows_pair);

        assert!(
            matches!(result, Err(RestoreError::Recovered(_))),
            "Recovered 以外: {:?}",
            result.as_ref().err()
        );
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(supplier_names(&reopened), ["今の行"]);
        assert_eq!(
            names_of(dir.path()),
            before,
            "退避・manifest の遺物を残さない"
        );
    }

    // ---- 準備の対応の引継ぎ（71 §71.7 手順 6a の 5。REQ-104・REQ-901、TD-1307・TD-1512） ----

    use crate::biz::instore_csv::{prepare_instore_code_csv, read_prepared_instore_csv};
    use crate::biz::product_service::tests::{instore, jan, make_csv, seed_jan_product, stored};
    use crate::biz::product_service::{commit_import, preview_import};
    use crate::biz::BizError;
    use sha2::{Digest, Sha256};

    const CSV_HEADER: &str = "商品コード,商品名,部門ID,売価,原価,税率,JANコード";

    /// 合成の DB（置き場、DB の path、接続）
    fn csv_store() -> (tempfile::TempDir, PathBuf, DbConnection) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("inventory.db");
        let conn = db::init_database(db_path.to_str().unwrap()).unwrap();
        (dir, db_path, conn)
    }

    /// 控えを取る（保存先は控えごとに分け、同じ秒の同じ名前を避ける）
    fn take_backup(conn: &DbConnection, dir: &Path) -> PathBuf {
        crate::mnt::backup::create_backup(conn, dir)
            .unwrap()
            .file_path
            .into()
    }

    fn restore(conn: DbConnection, backup: &Path, db_path: &Path) -> DbConnection {
        restore_backup(conn, backup, db_path, allows_pair)
            .unwrap()
            .0
    }

    /// 番号入りCSV を準備して、写しのバイト列を返す。写しは毎回別の保存先へ出す（番号の違う写しが同じ秒に
    /// 同じ名前になると、番号を比べる前に掲載の失敗で落ちる）
    fn prepare_copy(conn: &mut DbConnection, csv: &[u8]) -> Result<Vec<u8>, BizError> {
        let store = tempfile::tempdir().unwrap();
        let prepared = prepare_instore_code_csv(conn, store.path(), csv, "")?;
        let sha256 = Some(prepared.copy_sha256.as_str());
        Ok(read_prepared_instore_csv(store.path(), &prepared.file_name, sha256).unwrap())
    }

    /// 写しの行ごとの（商品コード、店内コード）
    fn copy_codes(copy: &[u8]) -> Vec<(String, String)> {
        crate::io::product_csv_importer::parse_product_csv(copy)
            .unwrap()
            .rows
            .iter()
            .map(|row| {
                ["商品コード", "店内コード"]
                    .map(|column| row.fields.get(column).cloned().unwrap_or_default())
                    .into()
            })
            .collect()
    }

    /// CSV を preview して、新しい行だけを確定する（上書きは選ばない）。戻り値は preview の（新規、上書きの候補）の数
    fn import_new_rows(conn: &mut DbConnection, csv: &[u8]) -> (usize, usize) {
        let preview = preview_import(conn, csv).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert!(preview.needs_number_lines.is_empty());
        let counts = (preview.valid_rows.len(), preview.duplicate_rows.len());
        commit_import(conn, preview.valid_rows, vec![], "").unwrap();
        counts
    }

    /// 準備して、その写しを確定する。戻り値は 1 行目の商品コード
    fn register(conn: &mut DbConnection, csv: &[u8]) -> String {
        let copy = prepare_copy(conn, csv).unwrap();
        import_new_rows(conn, &copy);
        copy_codes(&copy).remove(0).0
    }

    fn count(conn: &DbConnection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// 番号＝商品キーの予約を指す対応の数
    fn keyless_lines(conn: &DbConnection) -> i64 {
        count(
            conn,
            "SELECT COUNT(*) FROM instore_code_csv_lines JOIN instore_code_reservations USING (instore_code)
             WHERE product_code = instore_code",
        )
    }

    fn content_hash(csv: &[u8]) -> String {
        format!("{:x}", Sha256::digest(csv))
    }

    /// 同じ元JAN の 2 色（N-1・N-2）の CSV。`name` は N-1 の品名（訂正版は品名だけが違う）
    fn two_colors(jan_code: &str, name: &str) -> Vec<u8> {
        make_csv(
            CSV_HEADER,
            &[
                &format!("N-1,{name},1,500,300,10,{jan_code}"),
                &format!("N-2,第二色,1,500,300,10,{jan_code}"),
            ],
        )
    }

    #[test]
    fn test_restore_csv_lines_req104_single_restore_keeps_lines_of_reused_reservations() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の a）: 元JAN だけで登録済みの N-1 と新しい N-2 の A を準備して
        // 控えを取り、B を準備してから控えを戻す（今の採番表を採る）。B を準備し直すと、前の B の写しと同じ番号が入る
        // （復元は準備だけの予約の番号を N-1 へ戻すので、B の対応が無いと N-1 の欄が空になる）
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j), false);
        let (a, b) = (two_colors(&j, "訂正前"), two_colors(&j, "訂正後"));
        prepare_copy(&mut conn, &a).unwrap();
        let backup = take_backup(&conn, &dir.path().join("backup"));
        let before = copy_codes(&prepare_copy(&mut conn, &b).unwrap());
        assert_eq!(
            before,
            [("N-1", instore(1, 1, 1)), ("N-2", instore(1, 1, 2))]
                .map(|(key, code)| (key.to_string(), code))
        );

        let mut restored = restore(conn, &backup, &db_path);

        assert_eq!(
            setting(&restored, ISSUE_WAIT_KEY),
            None,
            "今の採番表を採った"
        );
        assert_eq!(
            stored(&restored, "N-1").instore_code,
            Some(instore(1, 1, 1))
        );
        assert_eq!(
            copy_codes(&prepare_copy(&mut restored, &b).unwrap()),
            before
        );
    }

    #[test]
    fn test_restore_csv_lines_req104_consecutive_restores_merge_lines_of_later_backup() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の b）: 古い控え（A の準備の後）、新しい控え（B の準備・確定の後）の
        // 順に初期の DB へ戻す。2 回目の復元は今の採番表（古い控えの表）を採るので、新しい控えにしか無い B の対応を合わせる
        let (dir, _db_path, mut conn) = csv_store();
        let j = jan(167);
        let header = format!("{CSV_HEADER},店内コード");
        // 番号のある N-3 を先に登録する（確定で予約が増えると、2 回目の復元が今の採番表を採らない道に入る）
        let n3 = format!("N-3,既に番号のある品,1,500,300,10,,{}", instore(1, 7, 1));
        assert_eq!(
            import_new_rows(&mut conn, &make_csv(&header, &[&n3])),
            (1, 0)
        );
        let make = |name: &str| {
            make_csv(
                &header,
                &[
                    &format!("N-1,{name},1,500,300,10,{j},"),
                    &format!("N-2,第二色,1,500,300,10,{j},"),
                    &n3,
                ],
            )
        };
        let (a, b) = (make("訂正前"), make("訂正後"));
        prepare_copy(&mut conn, &a).unwrap();
        let old_backup = take_backup(&conn, &dir.path().join("old"));
        let copy_b = prepare_copy(&mut conn, &b).unwrap();
        let before = copy_codes(&copy_b);
        assert!(
            before.iter().all(|(_, code)| !code.is_empty()),
            "{before:?}"
        );
        assert_eq!(import_new_rows(&mut conn, &copy_b), (2, 1));
        let new_backup = take_backup(&conn, &dir.path().join("new"));

        let (_fresh_dir, fresh_path, fresh) = csv_store();
        let first = restore(fresh, &old_backup, &fresh_path);
        assert_eq!(setting(&first, ISSUE_WAIT_KEY).as_deref(), Some("1"));
        let mut second = restore(first, &new_backup, &fresh_path);

        assert_eq!(copy_codes(&prepare_copy(&mut second, &b).unwrap()), before);
    }

    /// AC4 の c の、最後の復元の後の確かめ: 番号＝商品キーの予約を指す対応は 0 行。赤を準備し直すと新しい番号を取り
    /// （`waits` なら、復元が置いた発番待ちで止まり、写しができないので、待ちを解いてから）、上書きの候補は 0 件で、確定しても
    /// 青の品名は変わらない
    fn assert_red_takes_new_number(conn: &mut DbConnection, red: &[u8], waits: bool, label: &str) {
        assert_eq!(keyless_lines(conn), 0, "{label}");
        let blue: String = conn
            .query_row(
                "SELECT product_code FROM products WHERE name = '青'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        if waits {
            // 保存先を試験の側に残し、発番待ちで止まったことと、写しを 1 件も保存していないことを一緒に見る
            let store = tempfile::tempdir().unwrap();
            let stopped = prepare_instore_code_csv(conn, store.path(), red, "");
            assert!(
                matches!(stopped, Err(BizError::InstoreIssueWait(_))),
                "{label}: {stopped:?}"
            );
            assert_eq!(
                std::fs::read_dir(store.path()).unwrap().count(),
                0,
                "{label}: 発番待ちで止まった準備は、写しを保存しない"
            );
            crate::biz::instore_code::resume_issue_after_restore(conn, &[]).unwrap();
        } else {
            assert_eq!(setting(conn, ISSUE_WAIT_KEY), None, "{label}");
        }
        let copy = prepare_copy(conn, red).unwrap();
        let (key, code) = copy_codes(&copy).remove(0);
        assert_eq!(key, code, "{label}");
        assert_ne!(key, blue, "{label}: 青の番号を入れない");
        assert!(
            db::product_repo::find_by_product_code(conn, &key)
                .unwrap()
                .is_none(),
            "{label}: 登録済みの品の番号を入れない"
        );
        assert_eq!(import_new_rows(conn, &copy), (1, 0), "{label}");
        assert_eq!(stored(conn, &blue).name, "青", "{label}");
        assert_eq!(stored(conn, &key).name, "赤", "{label}");
    }

    // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5、TD-1512（AC4 の c）: 番号＝商品キーの予約は、別々の DB が同じ番号を
    // 別の品に発番すると、どちらの品の予約かを見分けられない。その予約を指す対応を引き継ぐと、赤の CSV の準備が
    // 青の商品コードと店内コードを行に入れ、青が上書きの候補になる。どの復元でも引き継がない。
    // 操作列ごとに 1 本にする（1 本にまとめると、最初に落ちた操作列で止まり、後ろの操作列の結果が見えない）

    /// 赤と青（同じ部門の、商品コードも元JAN も空の 1 品だけの CSV）と、どの DB でも最初に出る番号
    fn red_blue() -> (Vec<u8>, Vec<u8>, String) {
        (
            make_csv(CSV_HEADER, &[",赤,1,500,300,10,"]),
            make_csv(CSV_HEADER, &[",青,1,500,300,10,"]),
            instore(1, 1, 1),
        )
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_1_same_number_issued_in_opposite_order() {
        // 1. 今の DB で青、赤の順に、控えの DB で赤、青の順に準備・確定し、今の DB へ控えを戻す
        let (red, blue, first_number) = red_blue();
        let (_dir, db_path, mut conn) = csv_store();
        assert_eq!(register(&mut conn, &blue), first_number);
        register(&mut conn, &red);
        let (other_dir, _, mut other) = csv_store();
        assert_eq!(register(&mut other, &red), first_number);
        register(&mut other, &blue);
        let backup = take_backup(&other, &other_dir.path().join("backup"));
        let mut restored = restore(conn, &backup, &db_path);
        assert_red_takes_new_number(&mut restored, &red, false, "1");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_2_backups_of_split_dbs_restored_in_turn() {
        // 2. 共通の DB から分けた 2 つの DB で青と赤を別々に準備・確定して控えを取り、初期の DB に青、赤、青の順に戻す
        let (red, blue, first_number) = red_blue();
        let (base_dir, base_path, base) = csv_store();
        seed_jan_product(&base, "共通", Some(&jan(1)), false);
        drop(base);
        let split = |name: &str, csv: &[u8]| {
            let path = base_dir.path().join(format!("{name}.db"));
            std::fs::copy(&base_path, &path).unwrap();
            let mut conn = db::init_database(path.to_str().unwrap()).unwrap();
            assert_eq!(register(&mut conn, csv), first_number, "{name}");
            take_backup(&conn, &base_dir.path().join(name))
        };
        let (blue_backup, red_backup) = (split("blue", &blue), split("red", &red));
        let (_dir, db_path, mut conn) = csv_store();
        for backup in [&blue_backup, &red_backup, &blue_backup] {
            conn = restore(conn, backup, &db_path);
        }
        assert_red_takes_new_number(&mut conn, &red, true, "2");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_3_backup_taken_after_restore() {
        // 3. 赤を準備・確定して赤の控えを取り、その DB に、別の DB で青を準備・確定して取った控えを戻して、
        //    新しい控えを取る。続けて、赤の控え、新しい控えの順に戻す
        let (red, blue, first_number) = red_blue();
        let (dir, db_path, mut conn) = csv_store();
        assert_eq!(register(&mut conn, &red), first_number);
        let red_backup = take_backup(&conn, &dir.path().join("red"));
        let (other_dir, _, mut other) = csv_store();
        assert_eq!(register(&mut other, &blue), first_number);
        let blue_backup = take_backup(&other, &other_dir.path().join("blue"));
        let conn = restore(conn, &blue_backup, &db_path);
        let new_backup = take_backup(&conn, &dir.path().join("new"));
        let conn = restore(conn, &red_backup, &db_path);
        let mut conn = restore(conn, &new_backup, &db_path);
        assert_red_takes_new_number(&mut conn, &red, false, "3");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_4_backup_item_registered_without_preparing() {
        // 4. 今の DB で赤を準備・確定する。別の DB では、その番号を商品コードと JANコードに持つ青を、店内コードは
        //    空のまま、準備を通さない CSV の取込みで登録して、控えを取る。その控えを今の DB へ戻す
        let (red, _, _) = red_blue();
        let (_dir, db_path, mut conn) = csv_store();
        let number = register(&mut conn, &red);
        let (other_dir, _, mut other) = csv_store();
        let plain = make_csv(CSV_HEADER, &[&format!("{number},青,1,500,300,10,{number}")]);
        assert_eq!(import_new_rows(&mut other, &plain), (1, 0));
        assert_eq!(stored(&other, &number).instore_code, None);
        let backup = take_backup(&other, &other_dir.path().join("backup"));
        let mut restored = restore(conn, &backup, &db_path);
        assert_red_takes_new_number(&mut restored, &red, false, "4");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_5_copy_of_other_db_imported_over_prepared_line() {
        // 5. 今の DB で赤を準備だけして、確定しない。別の DB で青を準備すると、赤と同じ番号が出る。その番号入りの写しを
        //    今の DB で取り込み、控えを取って、初期の DB へ戻す
        let (red, blue, _) = red_blue();
        let (dir, _, mut conn) = csv_store();
        let red_copy = prepare_copy(&mut conn, &red).unwrap();
        let (_other_dir, _, mut other) = csv_store();
        let blue_copy = prepare_copy(&mut other, &blue).unwrap();
        assert_eq!(copy_codes(&blue_copy), copy_codes(&red_copy));
        assert_eq!(import_new_rows(&mut conn, &blue_copy), (1, 0));
        assert_eq!(keyless_lines(&conn), 1, "商品は青、対応は赤");
        let backup = take_backup(&conn, &dir.path().join("backup"));
        let (_fresh_dir, fresh_path, fresh) = csv_store();
        let mut restored = restore(fresh, &backup, &fresh_path);
        assert_red_takes_new_number(&mut restored, &red, true, "5");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_6_v23_backup_with_line_of_other_item() {
        // 6. 合成の v23 の控えを、初期の DB へ戻す。商品は青で、青の番号の予約の CSV の 2 列が、赤の内容と元行を指す
        //    （v23 で、赤の DB に青の控えを戻すと、この形になる）
        let (red, _, first_number) = red_blue();
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("v23.db");
        let v23 = rusqlite::Connection::open(&backup).unwrap();
        crate::db::migration::migrate_up_to(&v23, 23).unwrap();
        v23.execute_batch(&format!(
            "INSERT INTO products (product_code, name, department_id, selling_price, cost_price_centi,
                 stock_quantity, pos_stock_sync, plu_target, plu_dirty, is_discontinued, created_at, updated_at,
                 instore_code)
             VALUES ('{first_number}', '青', 1, 500, 30000, 0, 1, 0, 1, 0, '2026-12-01T09:00:00',
                 '2026-12-01T09:00:00', '{first_number}');
             UPDATE instore_code_sequence SET next_group_no = 2;
             INSERT INTO instore_code_groups (group_no, next_branch_no) VALUES (1, 2);
             INSERT INTO instore_code_reservations
                 (group_no, branch_no, product_code, instore_code, csv_content_hash, csv_line_no, created_at)
             VALUES (1, 1, '{first_number}', '{first_number}', '{}', 2, '2026-12-01T09:00:00');",
            content_hash(&red)
        ))
        .unwrap();
        drop(v23);
        let (_fresh_dir, fresh_path, fresh) = csv_store();
        let mut restored = restore(fresh, &backup, &fresh_path);
        assert_red_takes_new_number(&mut restored, &red, true, "6");
    }

    #[test]
    fn test_restore_csv_lines_req104_line_pointing_at_different_reservations_is_dropped() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の d）: 同じ（内容hash、元行）が両側で別々の予約を指す組は、
        // 今の採番表を採る復元の後に 0 行になる。両側で同じ予約を指す組と、予約は変わらない
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        let (a, b) = (two_colors(&j, "訂正前"), two_colors(&j, "訂正後"));
        prepare_copy(&mut conn, &a).unwrap();
        prepare_copy(&mut conn, &b).unwrap();
        let backup = take_backup(&conn, &dir.path().join("backup"));
        // 控えの側だけ、A の内容の 2 行の予約先を入れ替える（合成）
        let hash_a = content_hash(&a);
        let swapped = rusqlite::Connection::open(&backup)
            .unwrap()
            .execute(
                "UPDATE instore_code_csv_lines SET instore_code = CASE instore_code WHEN ?2 THEN ?3 ELSE ?2 END
                 WHERE csv_content_hash = ?1",
                [&hash_a, &instore(1, 1, 1), &instore(1, 1, 2)],
            )
            .unwrap();
        assert_eq!(swapped, 2);
        // 期待: 今の採番表から、A の内容の対応 2 行だけを除いたもの
        let expected = {
            let tx = conn.unchecked_transaction().unwrap();
            let removed = tx
                .execute(
                    "DELETE FROM instore_code_csv_lines WHERE csv_content_hash = ?1",
                    [&hash_a],
                )
                .unwrap();
            assert_eq!(removed, 2);
            instore_code_repo::read_allocation(&tx).unwrap()
        };
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            4
        );

        let restored = restore(conn, &backup, &db_path);

        assert_eq!(
            setting(&restored, ISSUE_WAIT_KEY),
            None,
            "今の採番表を採った"
        );
        assert_eq!(
            instore_code_repo::read_allocation(&restored).unwrap(),
            expected
        );
        assert_eq!(
            count(&restored, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );
    }

    #[test]
    fn test_restore_csv_lines_req104_backup_allocation_keeps_only_lines_of_keyed_reservations() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の e）: 今の採番表を採らない復元では、控えの対応のうち、
        // キーのある予約を指す 2 行だけが残る。予約の全行は控えと同じ。今の DB だけにある予約と対応は引き継がない
        let (backup_dir, _, mut source) = csv_store();
        let j = jan(167);
        let csv = make_csv(
            CSV_HEADER,
            &[
                &format!("N-1,色 1,1,500,300,10,{j}"),
                &format!("N-2,色 2,1,500,300,10,{j}"),
                ",番号なし,1,500,300,10,",
            ],
        );
        let (keyless, code) = copy_codes(&prepare_copy(&mut source, &csv).unwrap()).remove(2);
        assert_eq!(keyless, code);
        let backup = take_backup(&source, &backup_dir.path().join("backup"));
        // 期待: 控えの採番表から、番号＝商品キーの予約を指す対応 1 行だけを除いたもの
        let expected = {
            let tx = source.unchecked_transaction().unwrap();
            let removed = tx
                .execute(
                    "DELETE FROM instore_code_csv_lines WHERE instore_code = ?1",
                    [&keyless],
                )
                .unwrap();
            assert_eq!(removed, 1);
            instore_code_repo::read_allocation(&tx).unwrap()
        };
        // 今の DB は、控えの予約を持たない別の DB（今の表では、控えの予約を保てない）
        let (_dir, db_path, mut conn) = csv_store();
        let only_here = make_csv(CSV_HEADER, &[",今のDBだけの品,2,500,300,10,"]);
        prepare_copy(&mut conn, &only_here).unwrap();
        assert_eq!(keyless_lines(&conn), 1);

        let restored = restore(conn, &backup, &db_path);

        assert_eq!(
            setting(&restored, ISSUE_WAIT_KEY).as_deref(),
            Some("1"),
            "控えの採番表から発番待ちで始めた"
        );
        assert_eq!(
            instore_code_repo::read_allocation(&restored).unwrap(),
            expected
        );
        assert_eq!(
            count(&restored, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );
    }

    #[test]
    fn test_restore_csv_lines_req901_line_write_failure_recovers_current_db() {
        // REQ-901 / REQ-104 / 71 §71.7 手順 6a の 5・8（MNT-01-D5、AC4 の f）: 対応の表への書込みが失敗したら、
        // 元の DB へ戻し、復元した DB の接続を返さない。失敗は控えの中の trigger で起こす（production に hook を足さない）
        const REFUSED: &str = "合成: 準備の対応の書込みを拒む";
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j), false);
        // 準備の前に取った控え（予約が無いので、今の採番表を採れる）
        let backup = take_backup(&conn, &dir.path().join("backup"));
        rusqlite::Connection::open(&backup)
            .unwrap()
            .execute_batch(&format!(
                "CREATE TRIGGER block_csv_lines BEFORE INSERT ON instore_code_csv_lines
                 BEGIN SELECT RAISE(ABORT, '{REFUSED}'); END;"
            ))
            .unwrap();
        prepare_copy(&mut conn, &two_colors(&j, "訂正前")).unwrap();
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );

        match restore_backup(conn, &backup, &db_path, allows_pair) {
            Err(RestoreError::Recovered(message)) => {
                assert!(message.contains(REFUSED), "{message}")
            }
            other => panic!("Recovered が期待されるが {other:?}"),
        }

        assert_no_restore_artifacts(&RestorePaths::new(&db_path));
        // 元の DB に戻っている: trigger が無く、予約と対応の全行は復元の前と同じ
        let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
        assert_eq!(
            count(
                &reopened,
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'block_csv_lines'"
            ),
            0
        );
        assert_eq!(
            instore_code_repo::read_allocation(&reopened).unwrap(),
            before
        );
    }

    /// 控えに故障を入れ、指定した理由で復元が止まることを確かめて、開き直した元の DB を返す
    fn restore_with_trigger(
        conn: DbConnection,
        backup: &Path,
        db_path: &Path,
        trigger: &str,
        reason: &str,
    ) -> DbConnection {
        rusqlite::Connection::open(backup)
            .unwrap()
            .execute_batch(&format!("CREATE TRIGGER inject_failure {trigger} END;"))
            .unwrap();
        match restore_backup(conn, backup, db_path, allows_pair) {
            Err(RestoreError::Recovered(message)) => {
                assert!(message.contains(reason), "{message}")
            }
            other => panic!("Recovered が期待されるが {other:?}"),
        }
        assert_no_restore_artifacts(&RestorePaths::new(db_path));
        db::open_existing_database(db_path.to_str().unwrap()).unwrap()
    }

    #[test]
    fn test_restore_csv_lines_req901_ignored_line_write_recovers_current_db() {
        // REQ-901 / REQ-104 / 71 §71.7 手順 6a の 5・8（MNT-01-D5）: 対応の書込みが error なしに 0 行で終わっても
        // 復元を成功にせず、元の DB へ戻す（AC4 の f と同じ控え。予約と対応の全行は復元の前と同じ）
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j), false);
        let backup = take_backup(&conn, &dir.path().join("backup"));
        prepare_copy(&mut conn, &two_colors(&j, "訂正前")).unwrap();
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );

        let reopened = restore_with_trigger(
            conn,
            &backup,
            &db_path,
            "BEFORE INSERT ON instore_code_csv_lines BEGIN SELECT RAISE(IGNORE);",
            "準備の対応を書けませんでした",
        );

        assert_eq!(
            instore_code_repo::read_allocation(&reopened).unwrap(),
            before
        );
    }

    #[test]
    fn test_restore_csv_lines_req901_ignored_reservation_write_recovers_current_db() {
        // REQ-901 / REQ-104 / 71 §71.7 手順 6a の 5・8（MNT-01-D5）: 控えの採番表を採る復元で、予約の書込みが error なしに
        // 0 行で終わっても復元を成功にせず、元の DB（初期のまま）へ戻す。控えは、商品 1 品と番号＝商品キーの予約 1 件
        let (backup_dir, _, mut source) = csv_store();
        let (red, _, _) = red_blue();
        register(&mut source, &red);
        let backup = take_backup(&source, &backup_dir.path().join("backup"));
        let (_dir, db_path, conn) = csv_store();
        let before = instore_code_repo::read_allocation(&conn).unwrap();
        assert!(before.is_initial());

        let reopened = restore_with_trigger(
            conn,
            &backup,
            &db_path,
            "BEFORE INSERT ON instore_code_reservations BEGIN SELECT RAISE(IGNORE);",
            "採番表を書き戻した結果が、採った一式と違います",
        );

        assert_eq!(
            instore_code_repo::read_allocation(&reopened).unwrap(),
            before
        );
        assert_eq!(count(&reopened, "SELECT COUNT(*) FROM products"), 0);
    }

    // REQ-901 / REQ-907、71 §71.7 手順 6a・8。控えでは発行先の番号が空で、他の 2 品の元JAN が古い。
    fn check_assignment_recovery(trigger: &str) {
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j), false);
        let backup = take_backup(&conn, &dir.path().join("backup"));
        {
            let source = rusqlite::Connection::open(&backup).unwrap();
            for key in ["旧1", "旧2"] {
                seed_jan_product(&source, key, Some(&instore(1, 1, 1)), false);
            }
        }
        prepare_copy(&mut conn, &two_colors(&j, "訂正前")).unwrap();
        let numbers = |db: &DbConnection| {
            dump(
                db,
                "SELECT product_code, instore_code, jan_code FROM products ORDER BY product_code",
            )
        };
        let before = (
            numbers(&conn),
            instore_code_repo::read_allocation(&conn).unwrap(),
        );
        let reopened = restore_with_trigger(conn, &backup, &db_path, trigger, "店内コードか元JAN");
        assert_eq!(
            (
                numbers(&reopened),
                instore_code_repo::read_allocation(&reopened).unwrap()
            ),
            before
        );
    }

    #[test]
    fn test_restore_assignment_req901_ignored_number_recovers_current_db() {
        check_assignment_recovery(
            "BEFORE UPDATE OF instore_code ON products WHEN OLD.product_code = 'N-1'
             BEGIN SELECT RAISE(IGNORE);",
        );
    }

    #[test]
    fn test_restore_assignment_req901_ignored_jan_clear_recovers_current_db() {
        check_assignment_recovery(
            "BEFORE UPDATE OF jan_code ON products WHEN OLD.product_code = '旧2'
             BEGIN SELECT RAISE(IGNORE);",
        );
    }

    #[test]
    fn test_restore_assignment_req901_wrong_number_at_end_recovers_current_db() {
        // 最後の設定を書くときに別の番号へ変えた場合も、書込みの行数や空欄の検査だけでは分からない。
        check_assignment_recovery(&format!(
            "AFTER INSERT ON app_settings WHEN NEW.key = '{RESTORE_SALES_REIMPORT_SINCE_KEY}'
             BEGIN UPDATE products SET instore_code = '{}' WHERE product_code = 'N-1';",
            instore(1, 9, 1)
        ));
    }

    #[test]
    fn test_restore_wait_req901_ignored_setting_write_recovers_current_db() {
        // REQ-901 / 71 §71.7 手順 6a の 4・5・8（MNT-01-D5）。控えの採番表を採るとき、
        // 発番待ちの追加か書出し識別値の削除が無視されたら、元の DB に戻す。
        let (dir, _, mut source) = csv_store();
        prepare_copy(&mut source, &two_colors(&jan(167), "赤")).unwrap();
        db::system_repo::upsert_setting(&source, PLU_EXPORT_ID_KEY, "backup").unwrap();
        let state = |conn: &DbConnection| {
            (
                dump(conn, "SELECT * FROM app_settings ORDER BY key"),
                instore_code_repo::read_allocation(conn).unwrap(),
            )
        };
        for (key, event) in [
            (ISSUE_WAIT_KEY, "INSERT ON app_settings WHEN NEW.key"),
            (PLU_EXPORT_ID_KEY, "DELETE ON app_settings WHEN OLD.key"),
        ] {
            let backup = take_backup(&source, &dir.path().join(key));
            let (_current, db_path, mut conn) = csv_store();
            prepare_copy(&mut conn, &red_blue().0).unwrap();
            db::system_repo::upsert_setting(&conn, PLU_EXPORT_ID_KEY, "current").unwrap();
            let before = state(&conn);
            let trigger = format!("BEFORE {event} = '{key}' BEGIN SELECT RAISE(IGNORE);");
            let reopened = restore_with_trigger(conn, &backup, &db_path, &trigger, key);
            assert_eq!(state(&reopened), before, "{key}");
        }
    }

    #[test]
    fn test_restore_wait_req907_ignored_write_rolls_back_reconcile_and_retries_once() {
        // REQ-907 / 33 §16.3。枝番の一部、次の仲間番号、待ち、基準のどれが残っても照合ごと戻す。
        use crate::biz::plu_export_service::{
            refresh_plu_register_snapshot_from_sd, tests::snapshot_bytes,
            PluRegisterSnapshotRefresh,
        };
        let (_dir, _, mut conn) = csv_store();
        prepare_copy(&mut conn, &two_colors(&jan(167), "赤")).unwrap();
        instore_code_repo::accept_assignment(&conn, 2, 950).unwrap();
        db::system_repo::upsert_setting(&conn, ISSUE_WAIT_KEY, "1").unwrap();
        db::system_repo::upsert_setting(&conn, ISSUE_BASELINE_KEY, "50").unwrap();
        let sd = [snapshot_bytes("0051", &[(217, JAN_X.to_string())])];
        let state = |conn: &DbConnection| {
            (
                instore_code_repo::read_allocation(conn).unwrap(),
                plu_record(conn),
                [ISSUE_WAIT_KEY, ISSUE_BASELINE_KEY].map(|key| setting(conn, key)),
                count(conn, "SELECT COUNT(*) FROM operation_logs"),
            )
        };
        let before = state(&conn);
        for (event, reason) in [
            (
                "UPDATE ON instore_code_groups WHEN OLD.group_no = 1",
                "発番の再開",
            ),
            (
                "UPDATE ON instore_code_sequence",
                "次の仲間番号を書けませんでした",
            ),
            (
                "DELETE ON app_settings WHEN OLD.key = 'instore_issue_wait'",
                "発番の再開",
            ),
            (
                "DELETE ON app_settings WHEN OLD.key = 'instore_issue_baseline'",
                "発番の再開",
            ),
        ] {
            conn.execute_batch(&format!(
                "CREATE TEMP TRIGGER ignore_resume BEFORE {event} BEGIN SELECT RAISE(IGNORE); END;"
            ))
            .unwrap();
            let result = refresh_plu_register_snapshot_from_sd(&mut conn, &sd);
            assert!(
                matches!(&result, Err(BizError::DatabaseError(err)) if err.to_string().contains(reason)),
                "{event}: {result:?}"
            );
            assert_eq!(state(&conn), before, "{event}");
            conn.execute_batch("DROP TRIGGER ignore_resume").unwrap();
        }
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd).unwrap(),
            PluRegisterSnapshotRefresh::Refreshed(_)
        ));
        assert_eq!(instore_code_repo::next_group_no(&conn).unwrap(), 1_003);
        assert_eq!(
            count(
                &conn,
                "SELECT next_branch_no FROM instore_code_groups WHERE group_no = 1"
            ),
            103
        );
        assert_eq!(
            count(
                &conn,
                "SELECT next_branch_no FROM instore_code_groups WHERE group_no = 2"
            ),
            1_000
        );
        let resumed = state(&conn);
        assert_eq!(resumed.2, [None, None]);
        assert!(matches!(
            refresh_plu_register_snapshot_from_sd(&mut conn, &sd).unwrap(),
            PluRegisterSnapshotRefresh::AlreadyCurrent(_)
        ));
        assert_eq!(state(&conn), resumed);
    }

    /// 赤（商品コードも元JAN も空の 1 品）を準備・確定した DB の控えを、同じ DB に戻す。戻り値は赤の商品コード
    fn restore_registered_red(
        conn: DbConnection,
        dir: &Path,
        db_path: &Path,
    ) -> (DbConnection, String) {
        let mut conn = conn;
        let key = register(&mut conn, &make_csv(CSV_HEADER, &[",赤,1,500,300,10,"]));
        let backup = take_backup(&conn, &dir.join("backup"));
        let conn = restore(conn, &backup, db_path);
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            0
        );
        (conn, key)
    }

    #[test]
    fn test_restore_csv_lines_req104_fixed_csv_with_product_code_overwrites_registered_item() {
        // REQ-104 / 71 §71.10（AC7 の直し方）: 控えを戻した後、赤の行の「商品コード」の欄に登録済みの赤の商品コードを
        // 書いた CSV は、要採番が 0 行で、上書きの候補が赤の 1 件になる。上書きで取り込んでも赤は 1 品のままで、
        // 店内コードと採番表は変わらない。発番待ちを置いても同じ
        for wait in [false, true] {
            let (dir, db_path, conn) = csv_store();
            let (mut conn, key) = restore_registered_red(conn, dir.path(), &db_path);
            if wait {
                db::system_repo::upsert_setting(&conn, ISSUE_WAIT_KEY, "1").unwrap();
            }
            let allocation = instore_code_repo::read_allocation(&conn).unwrap();

            let fixed = make_csv(CSV_HEADER, &[&format!("{key},赤,1,500,300,10,")]);
            let preview = preview_import(&conn, &fixed).unwrap();
            assert!(preview.needs_number_lines.is_empty(), "wait={wait}");
            assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
            assert!(preview.valid_rows.is_empty(), "wait={wait}");
            let rows: Vec<_> = preview
                .duplicate_rows
                .into_iter()
                .map(|row| row.import_row)
                .collect();
            assert_eq!(rows.len(), 1, "wait={wait}");
            assert_eq!(rows[0].product_code, key, "wait={wait}");
            let result = commit_import(&mut conn, rows, vec![key.clone()], "").unwrap();

            assert_eq!(
                (result.created_count, result.updated_count),
                (0, 1),
                "wait={wait}"
            );
            assert_eq!(count(&conn, "SELECT COUNT(*) FROM products"), 1);
            assert_eq!(
                stored(&conn, &key).instore_code.as_deref(),
                Some(key.as_str())
            );
            assert_eq!(
                instore_code_repo::read_allocation(&conn).unwrap(),
                allocation,
                "wait={wait}"
            );
        }
    }

    #[test]
    fn test_restore_csv_lines_req104_fixed_csv_with_new_items_keeps_number_of_fixed_item() {
        // REQ-104 / 71 §71.10（AC7 の直し方。計画の review の closure round 7 の P3）: まだ登録していない品が同じ CSV に
        // あるときに比べるのは、商品コードを書いた品（赤）の番号と予約だけ。同じ元JAN の既存品 K と新しい色 L には、
        // 準備が正常に発番する（30 §4.8 の②）。K の番号が付き、予約が増えるのは正常
        let (dir, db_path, conn) = csv_store();
        let k_jan = jan(201);
        seed_jan_product(&conn, "K", Some(&k_jan), false);
        let (mut conn, key) = restore_registered_red(conn, dir.path(), &db_path);
        let red_before = (
            stored(&conn, &key).instore_code,
            instore_code_repo::find_reservation_by_product_code(&conn, &key).unwrap(),
        );
        assert!(red_before.1.is_some());
        let reservations = "SELECT COUNT(*) FROM instore_code_reservations";
        let reserved_before = count(&conn, reservations);
        let csv = |red_key: &str| {
            make_csv(
                CSV_HEADER,
                &[
                    &format!("{red_key},赤,1,500,300,10,"),
                    &format!("K,商品K,1,500,300,10,{k_jan}"),
                    &format!(",新しい色,1,500,300,10,{k_jan}"),
                ],
            )
        };
        let needs = |csv: &[u8]| preview_import(&conn, csv).unwrap().needs_number_lines;
        assert_eq!(needs(&csv("")), [2, 3, 4]);
        let fixed = csv(&key);
        assert_eq!(needs(&fixed), [3, 4]);

        let copy = prepare_copy(&mut conn, &fixed).unwrap();
        let preview = preview_import(&conn, &copy).unwrap();
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert!(preview.needs_number_lines.is_empty());
        assert_eq!(
            (preview.valid_rows.len(), preview.duplicate_rows.len()),
            (1, 2)
        );
        let rows = preview
            .valid_rows
            .into_iter()
            .chain(preview.duplicate_rows.into_iter().map(|row| row.import_row))
            .collect();
        commit_import(&mut conn, rows, vec![key.clone(), "K".to_string()], "").unwrap();

        assert_eq!(
            (
                stored(&conn, &key).instore_code,
                instore_code_repo::find_reservation_by_product_code(&conn, &key).unwrap(),
            ),
            red_before
        );
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM products WHERE name = '赤'"),
            1
        );
        assert!(stored(&conn, "K").instore_code.is_some());
        assert_eq!(count(&conn, reservations), reserved_before + 2);
    }
}
