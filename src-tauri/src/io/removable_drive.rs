//! 取外し可能な drive を探す処理と、その間だけ使う thread の error mode の guard
//!
//! レジの SD（IO-09・IO-11、29 §29.7.4 手順 1）と PC の外の控え（71 §71.11.3）が共有する。
//! この module が使う path は許可の列だけで、file system の API を使わない（IO-09-D3）。
//! test `test_req901_removable_drive_uses_only_allowed_api` が source を検査する。

use std::path::PathBuf;

/// 29 §29.7.4 手順 1: file system を見る間だけ、その thread の error mode を
/// `SEM_FAILCRITICALERRORS` にする（空の読取り機の口で Windows の error の dialog を出さない）。
/// drop で元の値へ戻す（途中で返る経路を含む）。Windows 以外は何もしない。
/// IO-11（`io::register_sd_move`）も使う（29 §29.9.1、IO-11-D3）
/// MNT の PC の外の控え（71 §71.11.3）も同じ guard を使う。
pub(crate) struct ErrorModeGuard {
    #[cfg(windows)]
    previous: Option<u32>,
}

impl ErrorModeGuard {
    pub(crate) fn new() -> Self {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Diagnostics::Debug::{
                SetThreadErrorMode, SEM_FAILCRITICALERRORS, THREAD_ERROR_MODE,
            };
            let mut previous: THREAD_ERROR_MODE = 0;
            // SAFETY: previous は有効な書込み先。設定は呼んだ thread だけに効く
            let set = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut previous) };
            Self {
                previous: (set != 0).then_some(previous),
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

#[cfg(windows)]
impl Drop for ErrorModeGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Diagnostics::Debug::SetThreadErrorMode;
        if let Some(previous) = self.previous {
            // SAFETY: 前の値へ戻すだけで、戻す前の値は受け取らない。drop の中で失敗を返す先は無い
            let restored = unsafe { SetThreadErrorMode(previous, std::ptr::null_mut()) };
            if restored == 0 {
                tracing::warn!("thread の error mode を元に戻せませんでした");
            }
        }
    }
}

/// 取外し可能な drive の root（`E:\` の形）を並べる（29 §29.7.4 手順 1、71 §71.11.3 と共有）。
/// 呼ぶ側が `ErrorModeGuard` を持つ。Windows 以外は空
pub(crate) fn removable_drive_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOVABLE;
        // SAFETY: 引数を取らない
        let mask = unsafe { GetLogicalDrives() };
        let mut roots = Vec::new();
        for index in 0..26u8 {
            if mask & (1u32 << index) == 0 {
                continue;
            }
            let letter = char::from(b'A' + index);
            let drive = format!("{letter}:\\");
            let wide: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: wide は NUL で終わる UTF-16 の列で、呼出しの間は生きている
            if unsafe { GetDriveTypeW(wide.as_ptr()) } != DRIVE_REMOVABLE {
                continue;
            }
            roots.push(PathBuf::from(drive));
        }
        roots
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use regex::Regex;

    /// 本体と test の境の属性（architecture_test の行の追跡に掛からないよう分けて書く）
    const TEST_ATTR: &str = concat!("#[cfg(", "test)]");

    /// 本体に出る `a::b` の形の path のうち、許可の列の外のもの（空なら green）。
    /// 空白と末尾の `,` を除いた path の全体で比べるので、改名・glob・別の module・file system の API は
    /// どれも列の外になる
    fn violations(body: &str) -> Vec<String> {
        const PATHS: [&str; 11] = [
            "std::path::PathBuf",
            "std::ptr::null_mut",
            "std::iter::once",
            "PathBuf::from",
            "Vec::new",
            "char::from",
            "tracing::warn",
            "windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode,SEM_FAILCRITICALERRORS,THREAD_ERROR_MODE}",
            "windows_sys::Win32::System::Diagnostics::Debug::SetThreadErrorMode",
            "windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW,GetLogicalDrives}",
            "windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOVABLE",
        ];
        let text = body
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        Regex::new(r"\w+(?:\s*::\s*(?:\w+|\*|\x7B[^\x7D]*\x7D))+")
            .unwrap()
            .find_iter(&text)
            .map(|found| {
                let path: String = found.as_str().split_whitespace().collect();
                path.replace(",}", "}")
            })
            .filter(|path| !PATHS.contains(&path.as_str()))
            .collect()
    }

    #[test]
    fn test_req901_removable_drive_uses_only_allowed_api() {
        // REQ-901 / MNT-01-D8 / IO-09-D3: 共通の module が SD への書込みの抜け道にならない
        let source = include_str!("removable_drive.rs");
        // 本体と test の境は file の末尾の `mod tests` だけ（本体の途中に cfg(test) を置かない）
        assert_eq!(
            source.find(TEST_ATTR),
            source.find(concat!("#[cfg(", "test)]\n", "mod tests {"))
        );
        let body = source.split(TEST_ATTR).next().unwrap();
        assert_eq!(violations(body), Vec::<String>::new());

        for mutant in [
            "fn m() { let _ = std::fs::write(\"a\", b\"b\"); }",
            "use std::fs;",
            "use std::{fs as f};",
            "use std::fs::File;",
            "use std::fs::*;",
            "use std::io::Write;",
            "use windows_sys::Win32::Storage::FileSystem::DeleteFileW;",
            "use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, DeleteFileW};",
            "use windows_sys::Win32::Storage::FileSystem::*;",
            "use windows_sys::Win32::Storage::FileSystem as f;",
            "use super::move_no_replace;",
            "use super::register_sd::inside_root;",
            "use crate::io::pos_source_copy;",
        ] {
            let mutated = format!("{body}\n{mutant}\n");
            assert!(!violations(&mutated).is_empty(), "red にならない: {mutant}");
        }
    }
}
