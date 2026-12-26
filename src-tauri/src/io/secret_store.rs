//! 鍵の置き場（45 SPEC-LINK-D2）。鍵を Windows の資格情報に書く・読む。何の鍵かは知らない
//!
//! Windows の外では memory に持つ。試験と開発のためで、店には配らない。

use std::io;

/// 鍵 1 つ。`Debug` は中身を出さず、`Display` と `Serialize` を持たない
pub(crate) struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("***")
    }
}

impl Secret {
    /// 鍵の中身。使ってよいのは、認証の header を作る所と、コピーの中身と比べる所だけ
    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }
}

/// 貼られた文字を鍵として読む。前後の空白を除き、空・1024 文字超・ASCII の見える字以外を断る
pub(crate) fn parse(text: &str) -> Option<Secret> {
    let text = text.trim();
    ((1..=1024).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic()))
        .then(|| Secret(text.to_string()))
}

pub(crate) use store::{load, save};

#[cfg(windows)]
mod store {
    use super::{io, parse, Secret};
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    pub(super) fn wide(target: &str) -> Vec<u16> {
        target.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 同じ名前が在れば置き換える
    pub(crate) fn save(target: &str, secret: &Secret) -> io::Result<()> {
        let mut name = wide(target);
        // 鍵は 1024 byte までなので、資格情報の上限 2,560 byte に収まる
        let bytes = secret.0.as_bytes();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: name は NUL で終わる UTF-16 の列。name も bytes も呼出しの間は生きていて、書き換えられない
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// 無いことは `Ok(None)`、読めないことは `Err`
    pub(crate) fn load(target: &str) -> io::Result<Option<Secret>> {
        let name = wide(target);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: name は NUL で終わる UTF-16 の列、found は有効な書込み先
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
                Ok(None)
            } else {
                Err(error)
            };
        }
        // SAFETY: 成功したので found は CredFree まで有効。空の blob の pointer は読まない
        let bytes = unsafe {
            let credential = &*found;
            let bytes = if credential.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
                .to_vec()
            };
            CredFree(found.cast_const().cast());
            bytes
        };
        String::from_utf8(bytes)
            .ok()
            .and_then(|text| parse(&text))
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "鍵の形をしていません"))
    }

    #[cfg(test)]
    pub(crate) fn forget(target: &str) {
        use windows_sys::Win32::Security::Credentials::CredDeleteW;
        // SAFETY: NUL で終わる UTF-16 の列。無くてもよいので結果を見ない
        unsafe { CredDeleteW(wide(target).as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

#[cfg(not(windows))]
mod store {
    use super::{io, parse, Secret};
    use std::collections::BTreeMap;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    static KEYS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    #[cfg(test)]
    static FAILING: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn keys() -> MutexGuard<'static, BTreeMap<String, String>> {
        KEYS.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn check_failure(_target: &str) -> io::Result<()> {
        #[cfg(test)]
        {
            let mut failing = FAILING.lock().unwrap();
            if let Some(index) = failing.iter().position(|failing| failing == _target) {
                failing.remove(index);
                return Err(io::Error::other("試験が立てた失敗"));
            }
        }
        Ok(())
    }

    pub(crate) fn save(target: &str, secret: &Secret) -> io::Result<()> {
        check_failure(target)?;
        keys().insert(target.to_string(), secret.0.clone());
        Ok(())
    }

    pub(crate) fn load(target: &str) -> io::Result<Option<Secret>> {
        check_failure(target)?;
        Ok(keys().get(target).and_then(|text| parse(text)))
    }

    #[cfg(test)]
    pub(crate) fn forget(target: &str) {
        keys().remove(target);
    }

    /// この名前の次の 1 回の `save` か `load` を失敗させる
    #[cfg(test)]
    pub(crate) fn fail_next(target: &str) {
        FAILING.lock().unwrap().push(target.to_string());
    }
}

#[cfg(all(test, not(windows)))]
pub(crate) use store::fail_next;
#[cfg(test)]
pub(crate) use store::forget;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_req905_secret_parse_accepts_only_visible_ascii() {
        // REQ-905 / 45 §45.3: 前後の空白を除き、空・1024 文字超・見える字でない物を断る
        assert_eq!(
            parse(" \r\nEXAMPLE-key_1\n").unwrap().reveal(),
            "EXAMPLE-key_1"
        );
        assert!(parse(&"a".repeat(1024)).is_some());
        for refused in ["", "  ", "a b", "a\nb", "鍵", "a\u{7f}", &"a".repeat(1025)] {
            assert!(parse(refused).is_none(), "{refused:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn test_req905_credential_round_trip() {
        // REQ-905 / 45 SPEC-LINK-D2: 書いた鍵を読み戻せて、上書きでき、再起動の後も残る範囲で置く
        use windows_sys::Win32::Security::Credentials::{
            CredFree, CredReadW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        };
        let target = format!("InventorySystem/Test/{}", uuid::Uuid::new_v4());
        assert!(load(&target).unwrap().is_none());
        for key in ["synthetic-key-first".to_string(), "x".repeat(1024)] {
            save(&target, &parse(&key).unwrap()).unwrap();
            assert_eq!(load(&target).unwrap().unwrap().reveal(), key);
        }

        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: 名前は NUL で終わる UTF-16 の列。成功したときだけ中を読み、読み終えてから放す
        let (kind, persist) = unsafe {
            let name = store::wide(&target);
            assert_ne!(
                CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found),
                0,
                "{}",
                io::Error::last_os_error()
            );
            let kept = ((*found).Type, (*found).Persist);
            CredFree(found.cast_const().cast());
            kept
        };
        forget(&target);
        assert_eq!(
            (kind, persist),
            (CRED_TYPE_GENERIC, CRED_PERSIST_LOCAL_MACHINE)
        );
        assert!(load(&target).unwrap().is_none());
    }
}
