//! 番号入りCSV（店内コードを入れた商品 CSV の写し）の置き場（30 §4.8、60 §60.3、TD-1263）
//!
//! 書く先は `{app_data_dir}/product-csv/` の下だけ。原本には書かない。
//! 外へ運ぶときは、選んだ写しと同じバイト列を保存先へ写す。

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

/// 写しを保存する（同じ名前の file は上書きしない）
pub(crate) fn save_prepared_csv(
    app_data_dir: &Path,
    file_name: &str,
    bytes: &[u8],
) -> io::Result<PathBuf> {
    let path = store_path(app_data_dir, file_name)?;
    fs::create_dir_all(app_data_dir.join(STORE_DIR))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(path)
}

pub(crate) fn read_prepared_csv(app_data_dir: &Path, file_name: &str) -> io::Result<Vec<u8>> {
    fs::read(store_path(app_data_dir, file_name)?)
}

pub(crate) fn remove_prepared_csv(app_data_dir: &Path, file_name: &str) -> io::Result<()> {
    fs::remove_file(store_path(app_data_dir, file_name)?)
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

/// 選んだ写しと同じバイト列を、利用者が選んだ保存先へ写す
pub(crate) fn export_prepared_csv(
    app_data_dir: &Path,
    file_name: &str,
    destination: &Path,
) -> io::Result<()> {
    let bytes = read_prepared_csv(app_data_dir, file_name)?;
    let mut file = fs::File::create(destination)?;
    file.write_all(&bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        remove_prepared_csv(dir.path(), old).unwrap();
        assert_eq!(list_prepared_csvs(dir.path()).unwrap().len(), 1);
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
