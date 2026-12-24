//! MNT-01-D1/D4/D5: crash-consistent restore transaction and startup reconciliation.

use crate::db::instore_code_repo::{
    self, AllocationTables, NumberPairRule, NumberUse, RESTORE_JAN_CLEARED_PRODUCTS_KEY,
    RESTORE_MISSING_PRODUCTS_KEY,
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
        // 置き換えない移動は IO の 1 か所が持つ（71 §71.4.1）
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

/// 復元で欠落と分かった品（43 §43.9）。`app_settings` の `restore_missing_products` にも同じ形で残す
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
    /// 選んだ控えの作成日時（file 名から読めなければ file 名）
    pub backup_created_at: String,
    pub missing_products: Vec<RestoreMissingProduct>,
    /// 復元の後に JAN を入れ直す品（この復元が元JAN を空にした品と、控えの一覧に残っていて今も元JAN が空の品）
    pub jan_cleared_products: Vec<RestoreJanClearedProduct>,
}

/// 復元が元JAN を空にした品（71 §71.7 手順 6a の 6）。`app_settings` の `restore_jan_cleared_products` にも同じ形で残す。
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

/// 手順 6a の 6 の結果（欠落品、元JAN を空にした品）
type InstoreCarry = (Vec<RestoreMissingProduct>, Vec<RestoreJanClearedProduct>);

/// 復元の前の DB の採番の 1 組と、欠落品の照合に渡す品（71 §71.7 ステップ 2a）
struct InstoreRecord {
    /// 採番表。読めなければ None
    allocation: Option<AllocationTables>,
    /// 店内コード付きの商品と、前回の一覧の残り（読めなければ無いものとして続ける）。
    /// 商品が先: 1 組は、商品を読めたら商品のもの、次に有効な前回の一覧の行のもの（手順 6a の 6 の拾い方）
    known: Vec<RestoreMissingProduct>,
}

fn read_current_instore_record(conn: &DbConnection) -> InstoreRecord {
    let setting = |key| db::system_repo::get_setting(conn, key);
    let allocation = instore_code_repo::read_allocation(conn);
    if let Err(error) = &allocation {
        tracing::warn!(%error, "復元の前の DB の採番表を読めないので、読めた商品と控えだけから次の番号を決めます（復元は続けます）");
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

/// 71 §71.7 ステップ 6a の 5〜8: 採番の 1 組を決め、割当を検査し、控えに無い品と元JAN を空にした品の一覧を残す。
/// 戻り値は 2 つの一覧
fn carry_instore_record(
    tx: &DbConnection,
    current: &InstoreRecord,
    allows_pair: NumberPairRule,
    is_instore_code: fn(&str) -> bool,
) -> Result<InstoreCarry, DbError> {
    let mut numbers = instore_code_repo::read_product_numbers(tx)?;
    let mut settings = Vec::new();
    let mut set = |key, value| {
        settings.push((key, value));
        db::system_repo::upsert_setting(tx, key, value)
    };
    // 5. 控えの表に読めた今の表を足し、読めた番号の一番大きいほうから、いつも決まった幅だけ進める
    let tables = instore_code_repo::read_allocation(tx)?.merged_for_restore(
        current.allocation.as_ref(),
        current
            .known
            .iter()
            .map(|known| known.instore_code.as_str())
            // 形の合わない番号を読むと、次の仲間番号が使い切りになりうる（欠けた品の一覧からは外さない）
            .filter(|code| is_instore_code(code)),
    );
    instore_code_repo::replace_allocation(tx, &tables)?;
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
    set(RESTORE_MISSING_PRODUCTS_KEY, &json)?;
    let jan_json = serde_json::to_string(&jan_cleared)
        .map_err(|error| DbError::QueryFailed(error.to_string()))?;
    set(RESTORE_JAN_CLEARED_PRODUCTS_KEY, &jan_json)?;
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
        if db::system_repo::get_setting(tx, key)?.as_deref() != Some(value) {
            return Err(DbError::QueryFailed(format!(
                "復元時に設定 {key} を正しく更新できませんでした"
            )));
        }
    }
    Ok((missing, jan_cleared))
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

pub(super) fn restore_backup(
    current_conn: DbConnection,
    backup_path: &Path,
    db_path: &Path,
    allows_pair: NumberPairRule,
    is_instore_code: fn(&str) -> bool,
) -> Result<(DbConnection, RestoreBackupResult), RestoreError> {
    restore_backup_with_ops(
        current_conn,
        backup_path,
        db_path,
        &StdRestoreFileOps,
        allows_pair,
        is_instore_code,
    )
}

fn restore_backup_with_ops(
    current_conn: DbConnection,
    backup_path: &Path,
    db_path: &Path,
    ops: &dyn RestoreFileOps,
    allows_pair: NumberPairRule,
    is_instore_code: fn(&str) -> bool,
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
    // 選んだ控えの作成日時（file 名から読めなければ file 名）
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
        // `committed` の後には元の DB へ戻す経路が無いので、その前に書く
        let instore = (|| {
            let tx = conn.transaction()?;
            let carried =
                carry_instore_record(&tx, &current_instore, allows_pair, is_instore_code)?;
            tx.commit()?;
            Ok::<_, DbError>(carried)
        })()
        .map_err(|error| io_message("復元DB の店内コードの記録の更新に失敗", error))?;
        Ok((conn, instore))
    })();

    let (new_conn, (missing_products, jan_cleared_products)) = match install_result {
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
    use crate::biz::instore_code::{allows_pair, is_instore_code_shape};
    use crate::db::test_support::{all_tables, dump, seed_every_table};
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
            restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &ops,
                allows_pair,
                is_instore_code_shape,
            )
            .unwrap_err()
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
            let error = restore_backup_with_ops(
                current,
                &backup_path,
                &db_path,
                &ops,
                allows_pair,
                is_instore_code_shape,
            )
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
            let restored = restore_backup_with_ops(
                conn,
                &backup_path,
                &db_path,
                &ops,
                allows_pair,
                is_instore_code_shape,
            )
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
            is_instore_code_shape,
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
            is_instore_code_shape,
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
                is_instore_code_shape,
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

        let error = restore_backup_with_ops(
            conn,
            &backup_path,
            &db_path,
            &ops,
            allows_pair,
            is_instore_code_shape,
        )
        .unwrap_err();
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
            is_instore_code_shape,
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
            is_instore_code_shape,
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
                is_instore_code_shape,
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
                is_instore_code_shape,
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
            is_instore_code_shape,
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
                is_instore_code_shape,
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
        // 置き換えない移動の本体は `crate::io::move_no_replace`（71 §71.4.1）で、restore はそれを呼ぶだけ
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

        let result = restore_backup(conn, &db_path, &db_path, allows_pair, is_instore_code_shape);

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
        restore_backup(conn, backup, db_path, allows_pair, is_instore_code_shape)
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

    /// AC4 の c の、最後の復元の後の確かめ: 番号＝商品キーの予約を指す対応は 0 行。赤を準備し直すと新しい番号を
    /// 取り、上書きの候補は 0 件で、確定しても青の品名は変わらない
    fn assert_red_takes_new_number(conn: &mut DbConnection, red: &[u8], label: &str) {
        assert_eq!(keyless_lines(conn), 0, "{label}");
        let blue: String = conn
            .query_row(
                "SELECT product_code FROM products WHERE name = '青'",
                [],
                |row| row.get(0),
            )
            .unwrap();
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
    fn test_restore_csv_lines_req901_line_write_failure_recovers_current_db() {
        // REQ-901 / REQ-104 / 71 §71.7 手順 6a の 5・8（MNT-01-D5、AC4 の f）: 対応の表への書込みが失敗したら、
        // 元の DB へ戻し、復元した DB の接続を返さない。失敗は控えの中の trigger で起こす（production に hook を足さない）
        const REFUSED: &str = "合成: 準備の対応の書込みを拒む";
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j));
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

        match restore_backup(conn, &backup, &db_path, allows_pair, is_instore_code_shape) {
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
        match restore_backup(conn, backup, db_path, allows_pair, is_instore_code_shape) {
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
        seed_jan_product(&conn, "N-1", Some(&j));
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

    // REQ-901、71 §71.7 手順 6a・8。控えでは発行先の番号が空で、他の 2 品の元JAN が古い。
    fn check_assignment_recovery(trigger: &str) {
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j));
        let backup = take_backup(&conn, &dir.path().join("backup"));
        {
            let source = rusqlite::Connection::open(&backup).unwrap();
            for key in ["旧1", "旧2"] {
                seed_jan_product(&source, key, Some(&instore(1, 1, 1)));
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
            "AFTER INSERT ON app_settings WHEN NEW.key = '{RESTORE_JAN_CLEARED_PRODUCTS_KEY}'
             BEGIN UPDATE products SET instore_code = '{}' WHERE product_code = 'N-1';",
            instore(1, 9, 1)
        ));
    }

    #[test]
    fn test_restore_settings_req901_ignored_setting_write_recovers_current_db() {
        // REQ-901 / 71 §71.7 手順 6a の 6・8（MNT-01-D5・D14）: 復元のたびに書く 2 つの一覧の書込みが、エラーなしで
        // 無視されたら、元の DB に戻す（「復元した DB」の印と、直す品の手掛かりを失わない）
        let (dir, _, mut source) = csv_store();
        prepare_copy(&mut source, &two_colors(&jan(167), "赤")).unwrap();
        let state = |conn: &DbConnection| {
            (
                dump(conn, "SELECT * FROM app_settings ORDER BY key"),
                instore_code_repo::read_allocation(conn).unwrap(),
            )
        };
        for key in [
            RESTORE_MISSING_PRODUCTS_KEY,
            RESTORE_JAN_CLEARED_PRODUCTS_KEY,
        ] {
            let backup = take_backup(&source, &dir.path().join(key));
            let (_current, db_path, mut conn) = csv_store();
            prepare_copy(&mut conn, &red_blue().0).unwrap();
            let before = state(&conn);
            let trigger = format!(
                "BEFORE INSERT ON app_settings WHEN NEW.key = '{key}' BEGIN SELECT RAISE(IGNORE);"
            );
            let reopened = restore_with_trigger(conn, &backup, &db_path, &trigger, key);
            assert_eq!(state(&reopened), before, "{key}");
        }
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
    fn test_restore_csv_lines_req104_fixed_csv_with_new_items_keeps_number_of_fixed_item() {
        // REQ-104 / 71 §71.10（AC7 の直し方。計画の review の closure round 7 の P3）: まだ登録していない品が同じ CSV に
        // あるときに比べるのは、商品コードを書いた品（赤）の番号と予約だけ。同じ元JAN の既存品 K と新しい色 L には、
        // 準備が正常に発番する（30 §4.8 の②）。K の番号が付き、予約が増えるのは正常
        let (dir, db_path, conn) = csv_store();
        let k_jan = jan(201);
        seed_jan_product(&conn, "K", Some(&k_jan));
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

    #[test]
    fn test_restore_csv_lines_req104_single_restore_keeps_lines_of_reused_reservations() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の a）: 元JAN だけで登録済みの N-1 と新しい N-2 の A を準備して
        // 控えを取り、B を準備してから控えを戻す。B を準備し直すと、前の B の写しと同じ番号が入る
        // （復元は準備だけの予約の番号を N-1 へ戻すので、B の対応が無いと N-1 の欄が空になる）
        let (dir, db_path, mut conn) = csv_store();
        let j = jan(167);
        seed_jan_product(&conn, "N-1", Some(&j));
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
        // 順に初期の DB へ戻す。2 回目の復元の後に、新しい控えにしか無い B の対応が残る
        let (dir, _db_path, mut conn) = csv_store();
        let j = jan(167);
        let header = format!("{CSV_HEADER},店内コード");
        // 番号のある N-3 を先に登録する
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
        let mut second = restore(first, &new_backup, &fresh_path);

        assert_eq!(copy_codes(&prepare_copy(&mut second, &b).unwrap()), before);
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
        assert_red_takes_new_number(&mut restored, &red, "1");
    }

    #[test]
    fn test_restore_csv_lines_req104_keyless_2_backups_of_split_dbs_restored_in_turn() {
        // 2. 共通の DB から分けた 2 つの DB で青と赤を別々に準備・確定して控えを取り、初期の DB に青、赤、青の順に戻す
        let (red, blue, first_number) = red_blue();
        let (base_dir, base_path, base) = csv_store();
        seed_jan_product(&base, "共通", Some(&jan(1)));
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
        assert_red_takes_new_number(&mut conn, &red, "2");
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
        assert_red_takes_new_number(&mut conn, &red, "3");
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
        assert_red_takes_new_number(&mut restored, &red, "4");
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
        assert_red_takes_new_number(&mut restored, &red, "5");
    }

    #[test]
    fn test_restore_csv_lines_req104_line_pointing_at_different_reservations_is_dropped() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の d）: 同じ（内容hash、元行）が両側で別々の予約を指す組は、
        // 復元の後に 0 行になる。両側で同じ予約を指す組と、予約は変わらない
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
        // 期待: 今の採番表から A の内容の対応 2 行だけを除き、幅を進めたもの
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
            instore_code_repo::read_allocation(&restored).unwrap(),
            expected.merged_for_restore(None, std::iter::empty())
        );
        assert_eq!(
            count(&restored, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );
    }

    #[test]
    fn test_restore_csv_lines_req104_backup_keeps_only_lines_of_keyed_reservations() {
        // REQ-104 / REQ-901 / 71 §71.7 手順 6a の 5（AC4 の e）: 控えの対応のうち、キーのある予約を指す 2 行だけが残る。
        // 予約の全行は控えと同じ。今の DB の予約は控えの予約とぶつかるので、その対応ごと入らない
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
        // 期待: 控えの採番表から、番号＝商品キーの予約を指す対応 1 行だけを除き、幅を進めたもの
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
        // 今の DB は、同じ（仲間、枝番）を別の部門の番号に使っている別の DB
        let (_dir, db_path, mut conn) = csv_store();
        let only_here = make_csv(CSV_HEADER, &[",今のDBだけの品,2,500,300,10,"]);
        prepare_copy(&mut conn, &only_here).unwrap();
        assert_eq!(keyless_lines(&conn), 1);

        let restored = restore(conn, &backup, &db_path);

        assert_eq!(
            instore_code_repo::read_allocation(&restored).unwrap(),
            expected.merged_for_restore(None, std::iter::empty())
        );
        assert_eq!(
            count(&restored, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            2
        );
    }

    #[test]
    fn test_restore_csv_lines_req104_fixed_csv_with_product_code_overwrites_registered_item() {
        // REQ-104 / 71 §71.10（AC7 の直し方）: 控えを戻した後、赤の行の「商品コード」の欄に登録済みの赤の商品コードを
        // 書いた CSV は、要採番が 0 行で、上書きの候補が赤の 1 件になる。上書きで取り込んでも赤は 1 品のままで、
        // 店内コードと採番表は変わらない
        let (dir, db_path, conn) = csv_store();
        let (mut conn, key) = restore_registered_red(conn, dir.path(), &db_path);
        let allocation = instore_code_repo::read_allocation(&conn).unwrap();

        let fixed = make_csv(CSV_HEADER, &[&format!("{key},赤,1,500,300,10,")]);
        let preview = preview_import(&conn, &fixed).unwrap();
        assert!(preview.needs_number_lines.is_empty());
        assert!(preview.error_rows.is_empty(), "{:?}", preview.error_rows);
        assert!(preview.valid_rows.is_empty());
        let rows: Vec<_> = preview
            .duplicate_rows
            .into_iter()
            .map(|row| row.import_row)
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].product_code, key);
        let result = commit_import(&mut conn, rows, vec![key.clone()], "").unwrap();

        assert_eq!((result.created_count, result.updated_count), (0, 1));
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM products"), 1);
        assert_eq!(
            stored(&conn, &key).instore_code.as_deref(),
            Some(key.as_str())
        );
        assert_eq!(
            instore_code_repo::read_allocation(&conn).unwrap(),
            allocation
        );
    }

    // ---- 復元の後の採番（待たずに続ける） ----

    /// 店内コードだけを持つ 1 品の CSV（仲間 1 つ・枝番 1 つを使う）
    fn keyless(name: &str) -> Vec<u8> {
        make_csv(CSV_HEADER, &[&format!(",{name},1,500,300,10,")])
    }

    /// （次の仲間番号、仲間ごとの次の枝番）
    fn numbering(conn: &DbConnection) -> (i64, Vec<(i64, i64)>) {
        let next = count(conn, "SELECT next_group_no FROM instore_code_sequence");
        let groups = conn
            .prepare("SELECT group_no, next_branch_no FROM instore_code_groups ORDER BY group_no")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (next, groups)
    }

    /// 部門 1 の番号入り CSV で 1 品を登録する
    fn import_numbered(conn: &mut DbConnection, key: &str, name: &str, jan: &str, code: &str) {
        let csv = make_csv(
            &format!("{CSV_HEADER},店内コード"),
            &[&format!("{key},{name},1,500,300,10,{jan},{code}")],
        );
        assert_eq!(import_new_rows(conn, &csv), (1, 0));
    }

    #[test]
    fn test_restore_numbering_req901_new_pc_issues_at_once_past_lost_numbers() {
        // REQ-901: 新しい PC へ戻すと、待たずに発番でき、控えの後に別の PC で出した番号を避ける。
        // 新しい PC で先に 1 品登録していても同じ（元JAN の無い品は番号が商品キーなので、控えの品と見分けられない）
        for trial_first in [false, true] {
            let (dir, _db_path, mut old_pc) = csv_store();
            assert_eq!(register(&mut old_pc, &keyless("赤")), instore(1, 1, 1));
            let backup = take_backup(&old_pc, &dir.path().join("backup"));
            let lost = register(&mut old_pc, &keyless("控えの後の品"));

            let (_new_dir, new_path, mut new_pc) = csv_store();
            if trial_first {
                register(&mut new_pc, &keyless("試しの品"));
            }
            let mut restored = restore(new_pc, &backup, &new_path);
            assert_eq!(numbering(&restored), (1_002, vec![(1, 102)]));
            let issued = register(&mut restored, &keyless("新しい品"));
            assert_eq!(issued, instore(1, 1_002, 1));
            assert_ne!(issued, lost, "trial_first={trial_first}");
        }
    }

    #[test]
    fn test_restore_numbering_req901_never_issued_backup_still_skips() {
        // REQ-901: 1 つも発番していない控え。元の PC が控えの後に発番したかは分からないので進める
        let (dir, db_path, conn) = csv_store();
        let backup = take_backup(&conn, &dir.path().join("backup"));
        let restored = restore(conn, &backup, &db_path);
        assert_eq!(numbering(&restored), (1_001, vec![]));
        // 続けてもう 1 回戻すと、今の表の次の番号からさらに進む
        let mut again = restore(restored, &backup, &db_path);
        assert_eq!(numbering(&again), (2_001, vec![]));
        assert_eq!(
            register(&mut again, &keyless("新しい品")),
            instore(1, 2_001, 1)
        );
    }

    #[test]
    fn test_restore_numbering_req901_starts_past_every_readable_number() {
        // REQ-901: 番号入り CSV で大きい番号を持ち込んだ後に戻す。採番の表だけ読めなくても、読めた商品の番号と、
        // 1 回前の復元で欠けた品の番号を避ける。形の合わない番号（部門 00・仲間 99999）は採番に使わず、
        // 欠けた品の一覧には残す
        let malformed = "2400999990012";
        for unreadable in [false, true] {
            let (dir, db_path, mut conn) = csv_store();
            register(&mut conn, &keyless("赤"));
            let backup = take_backup(&conn, &dir.path().join("backup"));
            import_numbered(&mut conn, "A", "持ち込みの品", "", &instore(1, 1_002, 7));
            conn.execute(
                "INSERT INTO products (product_code, name, department_id, selling_price,
                     cost_price_centi, instore_code, created_at, updated_at)
                 VALUES ('B', '形の合わない番号の品', 1, 100, 0, ?1, '', '')",
                [malformed],
            )
            .unwrap();
            if unreadable {
                conn.execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE instore_code_groups;")
                    .unwrap();
            }
            let restored = restore(conn, &backup, &db_path);
            assert_eq!(
                numbering(&restored),
                (2_003, vec![(1, 102), (1_002, 108)]),
                "unreadable={unreadable}"
            );
            restored
                .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE instore_code_groups;")
                .unwrap();
            let mut again = restore(restored, &backup, &db_path);
            assert_eq!(numbering(&again), (2_003, vec![(1, 102), (1_002, 108)]));
            let missing = crate::db::system_repo::get_setting(&again, "restore_missing_products")
                .unwrap()
                .unwrap();
            assert!(missing.contains(malformed), "{missing}");
            assert_eq!(
                register(&mut again, &keyless("新しい品")),
                instore(1, 2_003, 1)
            );
        }
    }

    #[test]
    fn test_restore_numbering_req901_keeps_readable_reservations_for_reregistration() {
        // REQ-901: 今の表の予約は控えに足すので、控えの後の品は、貼ってある番号のまま登録し直せる。
        // 控えの予約とぶつかるものは控えが勝つ
        let (dir, db_path, mut conn) = csv_store();
        import_numbered(&mut conn, "K", "控えの品", "", &instore(1, 5, 1));
        let backup = take_backup(&conn, &dir.path().join("backup"));
        let lost = register(&mut conn, &keyless("控えの後の品"));
        let (restored, result) =
            restore_backup(conn, &backup, &db_path, allows_pair, is_instore_code_shape).unwrap();
        let missing: Vec<_> = result
            .missing_products
            .iter()
            .map(|row| (row.product_code.as_str(), row.has_reservation))
            .collect();
        assert_eq!(missing, vec![(lost.as_str(), true)]);

        // 別の DB が同じ番号を別の品に使っていた
        let (_other_dir, other_path, mut other) = csv_store();
        import_numbered(&mut other, "X", "ぶつかる品", "", &instore(1, 5, 1));
        drop(restored);
        let (merged, result) = restore_backup(
            other,
            &backup,
            &other_path,
            allows_pair,
            is_instore_code_shape,
        )
        .unwrap();
        assert_eq!(stored(&merged, "K").instore_code, Some(instore(1, 5, 1)));
        assert_eq!(
            count(&merged, "SELECT COUNT(*) FROM instore_code_reservations"),
            1
        );
        assert!(!result.missing_products[0].has_reservation);

        // 準備しただけの予約が負けたときは、その準備の対応も捨てる（残すと、準備し直した行に控えの品が入る）
        let (first_dir, _, mut first) = csv_store();
        import_numbered(&mut first, "K", "控えの品", "", &instore(1, 1, 1));
        let backup = take_backup(&first, &first_dir.path().join("backup"));
        let (_prepared_dir, prepared_path, mut prepared) = csv_store();
        prepare_copy(&mut prepared, &two_colors(&jan(167), "第一色")).unwrap();
        let merged = restore(prepared, &backup, &prepared_path);
        // 次の枝番は、控え（2）でなく大きいほうの今の表（3）から進める
        assert_eq!(numbering(&merged), (1_002, vec![(1, 103)]));
        let line: String = merged
            .query_row(
                "SELECT instore_code FROM instore_code_csv_lines",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(line, instore(1, 1, 2));
        assert_eq!(
            count(&merged, "SELECT COUNT(*) FROM instore_code_csv_lines"),
            1
        );
    }

    #[test]
    fn test_restore_numbering_req901_skip_stops_at_limit() {
        // REQ-901: 進める幅が上限を越えるときは「使い切り」の値で止め、CHECK で復元を失敗させない
        let (dir, _db_path, mut old_pc) = csv_store();
        register(&mut old_pc, &keyless("赤"));
        old_pc
            .execute_batch(
                "UPDATE instore_code_sequence SET next_group_no = 99500;
                 UPDATE instore_code_groups SET next_branch_no = 950;",
            )
            .unwrap();
        let backup = take_backup(&old_pc, &dir.path().join("backup"));
        let (_new_dir, new_path, new_pc) = csv_store();
        let restored = restore(new_pc, &backup, &new_path);
        assert_eq!(numbering(&restored), (100_000, vec![(1, 1_000)]));
    }

    #[test]
    fn test_restore_limit_req901_same_backup_on_two_pcs_reissues_same_number() {
        // REQ-901: 残る限界。同じ控えを 2 台の PC に戻すと、どちらも同じ番号から始まる。結果は控えの日時を返す
        let (dir, _db_path, mut old_pc) = csv_store();
        register(&mut old_pc, &keyless("赤"));
        let backup = take_backup(&old_pc, &dir.path().join("backup"));
        let created_at = crate::mnt::backup::list_backups(&dir.path().join("backup")).unwrap()[0]
            .created_at
            .clone();
        let issued = ["2 台目の品", "3 台目の品"].map(|name| {
            let (_new_dir, new_path, new_pc) = csv_store();
            let (mut restored, result) = restore_backup(
                new_pc,
                &backup,
                &new_path,
                allows_pair,
                is_instore_code_shape,
            )
            .unwrap();
            assert_eq!(result.backup_created_at, created_at);
            register(&mut restored, &keyless(name))
        });
        assert_eq!(issued[0], issued[1]);
    }

    #[test]
    fn test_restore_req901_versionless_file_is_refused_and_current_db_survives() {
        // REQ-901 / REQ-903: 確かめを通った控えが、戻す前に版の無い file に替わっても、起点の表を作らずに断る
        type Make = fn(&Path);
        let cases: [(&str, Make); 5] = [
            ("0 バイト", |path| std::fs::write(path, b"").unwrap()),
            ("版の表なし", |path| {
                rusqlite::Connection::open(path)
                    .unwrap()
                    .execute_batch("CREATE TABLE other (id INTEGER);")
                    .unwrap();
            }),
            ("版の行なし", |path| {
                rusqlite::Connection::open(path)
                    .unwrap()
                    .execute_batch(
                        "CREATE TABLE schema_versions (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);",
                    )
                    .unwrap();
            }),
            ("表はあって版の行なし", |path| {
                database_with_supplier(path, "backup")
                    .execute_batch("DELETE FROM schema_versions; PRAGMA journal_mode = DELETE;")
                    .unwrap();
            }),
            ("負の版", |path| {
                rusqlite::Connection::open(path)
                    .unwrap()
                    .execute_batch(
                        "CREATE TABLE schema_versions (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                         INSERT INTO schema_versions VALUES (-1, '2026-12-01T00:00:00');",
                    )
                    .unwrap();
            }),
        ];
        for (label, make) in cases {
            let (dir, db_path, mut conn) = csv_store();
            let current = register(&mut conn, &keyless("今の品"));
            let before = numbering(&conn);
            let chosen = take_backup(&conn, &dir.path().join("backup"));
            assert!(
                crate::mnt::backup::inspect_backup(&chosen)
                    .unwrap()
                    .quick_check_ok
            );
            std::fs::remove_file(&chosen).unwrap();
            make(&chosen);
            let bytes = std::fs::read(&chosen).unwrap();
            assert!(
                crate::mnt::backup::inspect_backup(&chosen).is_err(),
                "{label}"
            );

            match restore_backup(conn, &chosen, &db_path, allows_pair, is_instore_code_shape) {
                Err(RestoreError::Recovered(message)) => {
                    assert!(message.contains("データの版: "), "{label}: {message}")
                }
                other => panic!("{label}: Recovered を期待: {:?}", other.map(|_| ())),
            }
            assert_eq!(std::fs::read(&chosen).unwrap(), bytes, "{label}");
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(stored(&reopened, &current).name, "今の品", "{label}");
            assert_eq!(numbering(&reopened), before, "{label}");
            assert_no_restore_artifacts(&RestorePaths::new(&db_path));
        }
    }

    #[test]
    fn test_restore_req903_backup_before_base_version_is_refused() {
        // REQ-901 / REQ-903: 起点より前の版（前の起点の 26 と 27）の控えは断り、今の DB へ戻る。控えの file も、今の DB の
        // 全部の表も変えない
        for version in [26, 27] {
            let (dir, db_path, conn) = csv_store();
            seed_every_table(&conn);
            let before = all_tables(&conn);
            let old = dir.path().join("old.db");
            rusqlite::Connection::open(&old)
                .unwrap()
                .execute_batch(&format!(
                    "CREATE TABLE schema_versions (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                     INSERT INTO schema_versions VALUES ({version}, '2026-12-01T00:00:00');
                     CREATE TABLE products (product_code TEXT PRIMARY KEY);
                     CREATE TABLE operation_logs (created_at TEXT);
                     CREATE TABLE app_settings (key TEXT);"
                ))
                .unwrap();
            let bytes = std::fs::read(&old).unwrap();
            // 確かめの段で「使える控え」にしない（PC の外へ写すときも同じ判定）
            assert!(crate::mnt::backup::inspect_backup(&old).is_err());
            match restore_backup(conn, &old, &db_path, allows_pair, is_instore_code_shape) {
                Err(RestoreError::Recovered(message)) => {
                    assert!(
                        message.contains(&format!("データの版: {version}")),
                        "{message}"
                    )
                }
                other => panic!("Recovered を期待: {:?}", other.map(|_| ())),
            }
            assert_eq!(std::fs::read(&old).unwrap(), bytes);
            let reopened = db::open_existing_database(db_path.to_str().unwrap()).unwrap();
            assert_eq!(all_tables(&reopened), before);
        }
    }
}
