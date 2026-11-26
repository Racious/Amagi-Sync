//! Windows DPAPI（`CryptProtectData`／`CryptUnprotectData`），**使用者範圍**。
//!
//! - 只有同一個 Windows 使用者帳號能解開；不使用 `CRYPTPROTECT_LOCAL_MACHINE`。
//! - DPAPI 內含完整性檢查：密文被改動時解密失敗。
//! - 附加固定的應用程式 entropy，避免其他程式以通用方式解開同一份資料。
//! - 這是本專案唯一含 `unsafe` 的模組。

#![allow(unsafe_code)]

use zeroize::Zeroizing;

const ENTROPY: &[u8] = b"amagi-sync/keystore/v1";

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB, String> {
        let len = u32::try_from(data.len()).map_err(|_| "資料過大".to_string())?;
        Ok(CRYPT_INTEGER_BLOB {
            cbData: len,
            pbData: data.as_ptr() as *mut u8,
        })
    }

    fn last_error() -> String {
        std::io::Error::last_os_error().to_string()
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(plain)?;
        let entropy = blob(ENTROPY)?;
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: input／entropy 指向在本函式期間有效、長度正確的唯讀緩衝區（API 不寫入）；
        // 其餘指標參數為 null（API 允許）；out 由 API 以 LocalAlloc 配置並填入。
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(format!("CryptProtectData 失敗：{}", last_error()));
        }
        // SAFETY: 成功時 out.pbData 指向 API 配置的 out.cbData 位元組。
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        // SAFETY: out.pbData 由 API 以 LocalAlloc 配置，依文件以 LocalFree 釋放一次。
        unsafe { LocalFree(out.pbData.cast()) };
        Ok(v)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let input = blob(cipher)?;
        let entropy = blob(ENTROPY)?;
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: 同 protect；ppszdatadescr 為 null 表示不取回描述字串。
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(format!("CryptUnprotectData 失敗：{}", last_error()));
        }
        let len = out.cbData as usize;
        // SAFETY: 成功時 out.pbData 指向 API 配置的 len 位元組明文。
        let v = Zeroizing::new(unsafe { std::slice::from_raw_parts(out.pbData, len) }.to_vec());
        // SAFETY: 釋放前把 API 的明文緩衝區清零；指標與長度同上，且之後不再使用。
        unsafe {
            std::ptr::write_bytes(out.pbData, 0, len);
            LocalFree(out.pbData.cast());
        }
        Ok(v)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
        let _ = ENTROPY;
        Err("此平台尚未支援金鑰保存（僅支援 Windows DPAPI）".into())
    }

    pub fn unprotect(_cipher: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        Err("此平台尚未支援金鑰保存（僅支援 Windows DPAPI）".into())
    }
}

pub use imp::{protect, unprotect};
