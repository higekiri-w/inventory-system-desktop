// IO層: ファイルI/O・フォーマット変換（DB非依存の純関数群）

use std::path::Path;

pub(crate) mod clipboard;
pub mod product_csv_importer;
pub mod register_document;
pub mod register_item;
pub(crate) mod removable_drive;
pub(crate) mod secret_store;
pub(crate) mod square_api;
#[cfg_attr(not(test), expect(dead_code))] // D-194 の L3b の 2 本目が使う
pub(crate) mod square_items;
#[cfg_attr(not(test), expect(dead_code))] // D-194 の L4b の 2 本目が使う
pub(crate) mod square_sales;

/// レジの SD の機種の folder（drive 直下からの 2 つの要素）。控えを SD の上に書かない守り（71 MNT-01-D10、
/// D-114）が使う。要素ごとに `join` し、区切りを含む 1 つの文字列にしない
pub(crate) const REGISTER_SD_FOLDER: [&str; 2] = ["CASIO", "SR500_550_4000"];

/// 既存の file を置き換えずに `source` を `destination` へ移す（71 §71.4.1 の上書きしない公開。
/// MNT-01-D7・D8 の公開が共有する 1 か所）。
/// 移す先が既にあれば失敗し（`AlreadyExists`）、既存の file を変えない
pub(crate) fn move_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    #[cfg(not(windows))]
    {
        // test だけの経路: hard_link は `destination` が既にあれば error を返す
        std::fs::hard_link(source, destination)?;
        std::fs::remove_file(source)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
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
        // 置き換えの flag を付けない: 既存の同じ名前があれば失敗する（71 §71.4.1）
        // SAFETY: どちらも NUL で終わる UTF-16 の列で、呼出しの間は生きている
        let result = unsafe {
            MoveFileExW(
                source.as_ptr(),
                destination.as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            )
        };
        if result == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_req901_move_no_replace_does_not_replace_existing() {
        // REQ-901 / 71 §71.4.1: 移す先が既にあれば置き換えず AlreadyExists。元も先も変えない
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.CSV");
        let destination = dir.path().join("destination.CSV");
        std::fs::write(&source, b"new").unwrap();
        std::fs::write(&destination, b"old").unwrap();
        let error = move_no_replace(&source, &destination).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&destination).unwrap(), b"old");
        assert_eq!(std::fs::read(&source).unwrap(), b"new");

        // 空いていれば移り、元の名前は無くなる
        let free = dir.path().join("free.CSV");
        move_no_replace(&source, &free).unwrap();
        assert_eq!(std::fs::read(&free).unwrap(), b"new");
        assert!(!source.try_exists().unwrap());
    }
}
