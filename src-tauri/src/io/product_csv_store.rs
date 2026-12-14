//! 番号入りCSV（店内コードを入れた商品 CSV の写し）の置き場（30 §4.8、60 §60.3、TD-1263）
//!
//! 書く先は `{app_data_dir}/product-csv/` の下だけ。原本には書かない。
//! 外へ運ぶときは、選んだ写しと同じバイト列を保存先へ写す。
//! どちらも仮 file に全部を書いて同期してから名前を替える（途中で失敗した file を一覧・保存先に残さない）。

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const STORE_DIR: &str = "product-csv";

/// 写しの 1 件（file 名と大きさ）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedCsvFile {
    pub file_name: String,
    pub size: u64,
}

/// 置き場の中の file だけを指せる名前か（区切り・上の階層・別の拡張子を通さない）
fn store_path(app_data_dir: &Path, file_name: &str) -> io::Result<PathBuf> {
    let plain = !file_name.is_empty()
        && file_name.ends_with(".csv")
        && !file_name.starts_with('.')
        && !file_name.contains(['/', '\\', ':'])
        && Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            == Some(file_name);
    if !plain {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "番号入りCSVの名前が不正です",
        ));
    }
    Ok(app_data_dir.join(STORE_DIR).join(file_name))
}

/// 仮の名前で保存した写し（一覧には載らない）。`publish` しなければ drop で消える
pub(crate) struct PendingCsv {
    temp: PathBuf,
    target: PathBuf,
}

impl PendingCsv {
    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.temp
    }

    pub(crate) fn read(&self) -> io::Result<Vec<u8>> {
        fs::read(&self.temp)
    }

    /// 一覧に載る名前にする（同じ名前の file は上書きしない）
    pub(crate) fn publish(self) -> io::Result<()> {
        if self.target.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "同じ名前の番号入りCSVがあります",
            ));
        }
        fs::rename(&self.temp, &self.target)
    }
}

impl Drop for PendingCsv {
    fn drop(&mut self) {
        // 公開の後は仮 file が無い（NotFound）。残った仮 file は一覧に載らない
        let _ = fs::remove_file(&self.temp);
    }
}

/// 写しを仮の名前で保存する。全行の照合と予約の確定の後に `PendingCsv::publish` で一覧に載せる（30 §4.8）
pub(crate) fn save_pending_csv(
    app_data_dir: &Path,
    file_name: &str,
    bytes: &[u8],
) -> io::Result<PendingCsv> {
    let target = store_path(app_data_dir, file_name)?;
    fs::create_dir_all(app_data_dir.join(STORE_DIR))?;
    let temp = write_temp(&target, bytes)?;
    Ok(PendingCsv { temp, target })
}

/// `target` と同じ folder の仮 file に全部を書いて同期する（`target` には触れない）。失敗したら仮 file を消す
// ponytail: アプリが途中で落ちると仮 file（`.tmp`）が残る。一覧には載らず中身も使わない。溜まって困るようになったら起動時に消す
fn write_temp(target: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "保存先の名前がありません"))?
        .to_os_string();
    // ほかの file と重ならない名前にし、`create_new` で既にある file を壊さない
    name.push(format!(
        ".{}.tmp",
        chrono::Local::now().format("%Y%m%d%H%M%S%f")
    ));
    let temp = target.with_file_name(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(error) = write_and_sync(&mut file, bytes) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(temp)
}

/// 全部を書いて同期する
fn write_and_sync(file: &mut fs::File, bytes: &[u8]) -> io::Result<()> {
    #[cfg(test)]
    if let Some(limit) = fault::FAIL_WRITE_AFTER.with(std::cell::Cell::get) {
        file.write_all(&bytes[..limit.min(bytes.len())])?;
        return Err(io::Error::other("injected write failure"));
    }
    file.write_all(bytes)?;
    file.sync_all()
}

/// 書込みの途中の失敗の注入（試験だけ）
#[cfg(test)]
pub(crate) mod fault {
    use std::cell::Cell;

    thread_local! {
        /// この byte 数だけ書いてから失敗する
        pub static FAIL_WRITE_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
    }
    pub struct FaultGuard;
    impl Drop for FaultGuard {
        fn drop(&mut self) {
            FAIL_WRITE_AFTER.with(|limit| limit.set(None));
        }
    }
    pub fn fail_write_after(bytes: usize) -> FaultGuard {
        FAIL_WRITE_AFTER.with(|limit| limit.set(Some(bytes)));
        FaultGuard
    }
}

pub(crate) fn read_prepared_csv(app_data_dir: &Path, file_name: &str) -> io::Result<Vec<u8>> {
    fs::read(store_path(app_data_dir, file_name)?)
}

/// 置き場の写しを新しい順に返す（名前の先頭が作った日時なので、名前の降順）。置き場が無ければ空
pub(crate) fn list_prepared_csvs(app_data_dir: &Path) -> io::Result<Vec<PreparedCsvFile>> {
    let entries = match fs::read_dir(app_data_dir.join(STORE_DIR)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let metadata = entry.metadata()?;
        if let (true, Some(file_name)) = (metadata.is_file(), entry.file_name().to_str()) {
            if store_path(app_data_dir, file_name).is_ok() {
                files.push(PreparedCsvFile {
                    file_name: file_name.to_string(),
                    size: metadata.len(),
                });
            }
        }
    }
    files.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    Ok(files)
}

/// 選んだ写しと同じバイト列を、利用者が選んだ保存先へ写す。保存先に元からある file は、全部を書けたときだけ置き換える
pub(crate) fn export_prepared_csv(
    app_data_dir: &Path,
    file_name: &str,
    destination: &Path,
) -> io::Result<()> {
    let bytes = read_prepared_csv(app_data_dir, file_name)?;
    let temp = write_temp(destination, &bytes)?;
    fs::rename(&temp, destination).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 写しを保存して一覧に載せる
    fn save_prepared_csv(app_data_dir: &Path, file_name: &str, bytes: &[u8]) -> io::Result<()> {
        save_pending_csv(app_data_dir, file_name, bytes)?.publish()
    }

    #[test]
    fn test_product_csv_store_req104_saves_lists_newest_first_and_exports_same_bytes() {
        // REQ-104 / 60 §60.3（Test Plan csv_prepare）: 一覧は新しい順、書出しは選んだ写しと同じバイト列。
        // 同じ名前は上書きしない
        let dir = tempfile::tempdir().unwrap();
        assert!(list_prepared_csvs(dir.path()).unwrap().is_empty());
        let old = "product-csv-20261210-090000-aaaaaaaa.csv";
        let new = "product-csv-20261210-100000-bbbbbbbb.csv";
        save_prepared_csv(dir.path(), old, b"old").unwrap();
        save_prepared_csv(dir.path(), new, b"\xEF\xBB\xBFnew,\"a,b\"\r\n").unwrap();
        assert!(save_prepared_csv(dir.path(), new, b"again").is_err());
        let names: Vec<String> = list_prepared_csvs(dir.path())
            .unwrap()
            .into_iter()
            .map(|file| file.file_name)
            .collect();
        assert_eq!(names, [new, old]);
        let destination = dir.path().join("usb.csv");
        export_prepared_csv(dir.path(), new, &destination).unwrap();
        assert_eq!(
            fs::read(&destination).unwrap(),
            read_prepared_csv(dir.path(), new).unwrap()
        );
        // 公開しなかった写しは一覧に載らず、drop で消える
        let pending =
            save_pending_csv(dir.path(), "product-csv-20261210-110000-cccccccc.csv", b"x").unwrap();
        assert_eq!(pending.read().unwrap(), b"x");
        assert_eq!(list_prepared_csvs(dir.path()).unwrap().len(), 2);
        let temp = pending.path().to_path_buf();
        drop(pending);
        assert!(!temp.exists());
    }

    #[test]
    fn test_product_csv_store_req104_failed_write_leaves_no_copy_and_keeps_export_destination() {
        // REQ-104 / 60 §60.3（Final round 1 の Codex P2-9）: 書込みが途中で失敗した写しは一覧に残らない。
        // 外への書出しの失敗は、保存先に元からあった file を変えない（仮 file に書いてから置き換える）
        let dir = tempfile::tempdir().unwrap();
        let name = "product-csv-20261210-123456-abcdef12.csv";
        {
            let _fault = fault::fail_write_after(1_024);
            assert!(save_prepared_csv(dir.path(), name, &[b'x'; 4_096]).is_err());
        }
        assert!(list_prepared_csvs(dir.path()).unwrap().is_empty());
        assert!(read_prepared_csv(dir.path(), name).is_err());
        // 失敗の後に同じ名前で保存し直せる
        save_prepared_csv(dir.path(), name, &[b'x'; 4_096]).unwrap();

        let destination = dir.path().join("usb.csv");
        fs::write(&destination, b"old export").unwrap();
        {
            let _fault = fault::fail_write_after(1_024);
            assert!(export_prepared_csv(dir.path(), name, &destination).is_err());
        }
        assert_eq!(fs::read(&destination).unwrap(), b"old export");
        // 成功は置き換える。仮 file は保存先の folder に残さない
        export_prepared_csv(dir.path(), name, &destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), [b'x'; 4_096]);
        let left: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}"); // 置き場の folder と usb.csv
    }

    #[test]
    fn test_product_csv_store_req104_rejects_names_outside_store() {
        // REQ-104（入力の検証）: 置き場の外を指す名前（上の階層・区切り・別の拡張子）は読まず、書かない
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("secret.csv"), b"x").unwrap();
        for name in [
            "../secret.csv",
            "..\\secret.csv",
            "a/b.csv",
            "C:evil.csv",
            ".hidden.csv",
            "note.txt",
            "",
        ] {
            assert!(read_prepared_csv(dir.path(), name).is_err(), "{name}");
            assert!(save_prepared_csv(dir.path(), name, b"x").is_err(), "{name}");
        }
    }
}
