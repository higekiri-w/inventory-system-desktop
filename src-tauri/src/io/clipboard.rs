//! コピーの中身の後始末（45 SPEC-LINK-D7）
//!
//! Windows の外では memory に持つ。試験と開発のためで、店には配らない。

use crate::io::secret_store::Secret;
use std::io;

/// コピーの中身が貼った鍵と同じなら空にする。違う物には触らない。`Err` なら、鍵が残ったかもしれない
pub(crate) fn clear_if_same(secret: &Secret) -> io::Result<()> {
    // 開いたまま読む・比べる・空にするを続けるので、その間にほかのアプリの物へ替わらない
    let mut open = Clipboard::open()?;
    match open.text()? {
        Some(text) if text.trim() == secret.reveal() => open.empty(),
        _ => Ok(()),
    }
}

/// 初めの NUL までの文字。`limit` 文字の中に NUL が無ければ `None`
///
/// 確保された大きさは文字の長さとは限らず、終わりの後は書かれていないことがある。だから、長さを決めてから slice にする
///
/// # Safety
///
/// `start` から、初めの NUL まで（`limit` 文字の中に無ければ `limit` 文字）を読めること
#[cfg(any(windows, test))]
unsafe fn until_nul(start: *const u16, limit: usize) -> Option<String> {
    let length = (0..limit).find(|&index| unsafe { start.add(index).read() } == 0)?;
    let units = unsafe { std::slice::from_raw_parts(start, length) };
    Some(String::from_utf16_lossy(units))
}

use system::Clipboard;

#[cfg(windows)]
mod system {
    use super::{io, until_nul};
    use std::time::Duration;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    /// 開いている間だけ在る。drop で閉じる
    pub(super) struct Clipboard(());

    impl Clipboard {
        /// ほかのアプリが開いていれば、50 ミリ秒ずつあけて 5 回まで試す
        pub(super) fn open() -> io::Result<Self> {
            let mut tries = 1;
            loop {
                // SAFETY: 持ち主の窓を付けずに開く
                if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                    return Ok(Self(()));
                }
                let error = io::Error::last_os_error();
                if tries == 5 {
                    return Err(error);
                }
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        /// 文字が入っていなければ `None`
        pub(super) fn text(&self) -> io::Result<Option<String>> {
            // SAFETY: この thread が開いている間だけ handle を使う。探すのは確保された大きさの中だけ
            unsafe {
                if IsClipboardFormatAvailable(CF_UNICODETEXT.into()) == 0 {
                    return Ok(None);
                }
                let handle = GetClipboardData(CF_UNICODETEXT.into());
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let start = GlobalLock(handle);
                if start.is_null() {
                    return Err(io::Error::last_os_error());
                }
                // 大きさを読めなければ 0 で、終わりが無いときと同じ失敗になる
                let text = until_nul(start.cast(), GlobalSize(handle) / 2);
                GlobalUnlock(handle);
                text.map(Some).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "コピーの中身の終わりが無い")
                })
            }
        }

        pub(super) fn empty(&mut self) -> io::Result<()> {
            // SAFETY: この thread が開いている
            if unsafe { EmptyClipboard() } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        #[cfg(test)]
        pub(super) fn put(&mut self, text: &str) {
            use windows_sys::Win32::System::DataExchange::SetClipboardData;
            use windows_sys::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};
            let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            self.empty().unwrap();
            // SAFETY: 確保した大きさだけ書く。渡した後の memory は system の物になる
            unsafe {
                let handle = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
                let start = GlobalLock(handle).cast::<u16>();
                assert!(!start.is_null(), "{}", io::Error::last_os_error());
                std::ptr::copy_nonoverlapping(units.as_ptr(), start, units.len());
                GlobalUnlock(handle);
                assert!(
                    !SetClipboardData(CF_UNICODETEXT.into(), handle).is_null(),
                    "{}",
                    io::Error::last_os_error()
                );
            }
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            // SAFETY: この thread が開いた。閉じられなくても、ここでできることは無い
            unsafe { CloseClipboard() };
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::io;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    static TEXT: Mutex<String> = Mutex::new(String::new());
    #[cfg(test)]
    static FAIL_NEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(super) struct Clipboard(MutexGuard<'static, String>);

    impl Clipboard {
        pub(super) fn open() -> io::Result<Self> {
            #[cfg(test)]
            if FAIL_NEXT.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(io::Error::other("試験が立てた失敗"));
            }
            Ok(Self(TEXT.lock().unwrap_or_else(PoisonError::into_inner)))
        }

        pub(super) fn text(&self) -> io::Result<Option<String>> {
            Ok(Some(self.0.clone()))
        }

        pub(super) fn empty(&mut self) -> io::Result<()> {
            self.0.clear();
            Ok(())
        }

        #[cfg(test)]
        pub(super) fn put(&mut self, text: &str) {
            *self.0 = text.to_string();
        }
    }

    /// 次に開く 1 回を失敗させる
    #[cfg(test)]
    pub(crate) fn fail_next() {
        FAIL_NEXT.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(all(test, not(windows)))]
pub(crate) use system::fail_next;

#[cfg(test)]
pub(crate) fn put(text: &str) {
    Clipboard::open().unwrap().put(text);
}

/// 今のコピーの中身。空なら空の文字
#[cfg(test)]
pub(crate) fn text() -> String {
    Clipboard::open()
        .unwrap()
        .text()
        .unwrap()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_req905_clipboard_text_ends_at_nul() {
        // REQ-905 / 45 SPEC-LINK-D7: 確保された大きさは探す上限だけに使う。終わりが無ければ読めない
        let read = |units: &[u16], limit: usize| {
            assert!(limit <= units.len());
            // SAFETY: limit は units の長さまで
            unsafe { until_nul(units.as_ptr(), limit) }
        };
        let text: Vec<u16> = "鍵a".encode_utf16().collect();
        let long: Vec<u16> = [&text[..], &[0, 0x41, 0xD800, 0]].concat();
        assert_eq!(read(&long, long.len()).as_deref(), Some("鍵a"));
        assert_eq!(read(&long, 3).as_deref(), Some("鍵a"));
        assert_eq!(read(&long, 2), None);
        assert_eq!(read(&text, text.len()), None);
        assert_eq!(read(&[0, 0x41], 2).as_deref(), Some(""));
        assert_eq!(read(&[], 0), None);
    }

    #[cfg(windows)]
    #[test]
    #[serial_test::serial(clipboard)]
    fn test_req905_clipboard_round_trip() {
        // REQ-905 / 45 SPEC-LINK-D7: クリップボードに置いた鍵だけが消え、違う文字は残る。2 回続けて開ける
        let secret = crate::io::secret_store::parse("synthetic-key-clipboard").unwrap();
        for other in ["買い物のメモ", "synthetic-key-clipboard-2", "synthetic-key"] {
            put(other);
            clear_if_same(&secret).unwrap();
            assert_eq!(text(), other);
        }
        for same in ["synthetic-key-clipboard", " synthetic-key-clipboard\r\n"] {
            put(same);
            clear_if_same(&secret).unwrap();
            assert_eq!(text(), "");
        }
        clear_if_same(&secret).unwrap();
    }
}
