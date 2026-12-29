use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use base64::Engine as _;

use crate::error::{AppError, AppResult};

pub const NEXUS_API_KEY: &str = "nexus_api_key";
pub const MICROSOFT_API_KEY: &str = "microsoft_api_key";
pub const MICROSOFT_REGION: &str = "microsoft_region";
pub const DEEPL_API_KEY: &str = "deepl_api_key";

fn secrets_path(root: &Path) -> std::path::PathBuf {
    root.join("secrets.json")
}

fn load_raw(root: &Path) -> BTreeMap<String, String> {
    fs::read_to_string(secrets_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_raw(root: &Path, map: &BTreeMap<String, String>) -> AppResult<()> {
    fs::create_dir_all(root)?;
    let text = serde_json::to_string_pretty(map)?;
    fs::write(secrets_path(root), text)?;
    Ok(())
}

/// Reads and decrypts one secret. Empty / missing values return None.
pub fn get_secret(root: &Path, name: &str) -> Option<String> {
    let raw = load_raw(root).remove(name)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(raw).ok()?;
    let plain = unprotect(&bytes).ok()?;
    let value = String::from_utf8(plain).ok()?;
    let trimmed = value.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Sets (Some) or clears (None / empty) one secret. Values are encrypted with
/// Windows DPAPI so the JSON file is useless to another Windows user.
pub fn set_secret(root: &Path, name: &str, value: Option<&str>) -> AppResult<()> {
    let mut map = load_raw(root);
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            let protected = protect(value.as_bytes())?;
            map.insert(
                name.to_string(),
                base64::engine::general_purpose::STANDARD.encode(protected),
            );
        }
        None => {
            map.remove(name);
        }
    }
    save_raw(root, &map)
}

pub fn has_secret(root: &Path, name: &str) -> bool {
    get_secret(root, name).is_some()
}

pub fn mask_secret(root: &Path, name: &str) -> Option<String> {
    let value = get_secret(root, name)?;
    let tail: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    Some(format!("••••{tail}"))
}

#[cfg(windows)]
fn protect(plain: &[u8]) -> AppResult<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(AppError::msg(crate::tr!("无法用 Windows 凭据保护保存密钥")));
    }
    let bytes = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let copy = slice.to_vec();
        LocalFree(output.pbData as *mut std::ffi::c_void);
        copy
    };
    Ok(bytes)
}

#[cfg(windows)]
fn unprotect(protected: &[u8]) -> AppResult<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    let input = CRYPT_INTEGER_BLOB {
        cbData: protected.len() as u32,
        pbData: protected.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(AppError::msg(crate::tr!("无法解密已保存的密钥")));
    }
    let bytes = unsafe {
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let copy = slice.to_vec();
        LocalFree(output.pbData as *mut std::ffi::c_void);
        copy
    };
    Ok(bytes)
}

#[cfg(not(windows))]
fn protect(plain: &[u8]) -> AppResult<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn unprotect(protected: &[u8]) -> AppResult<Vec<u8>> {
    Ok(protected.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_roundtrip_and_clear() {
        let temp = tempfile::tempdir().unwrap();
        assert!(get_secret(temp.path(), NEXUS_API_KEY).is_none());
        set_secret(temp.path(), NEXUS_API_KEY, Some("abc123")).unwrap();
        assert_eq!(get_secret(temp.path(), NEXUS_API_KEY).as_deref(), Some("abc123"));
        let raw = fs::read_to_string(secrets_path(temp.path())).unwrap();
        assert!(!raw.contains("abc123"));
        assert_eq!(mask_secret(temp.path(), NEXUS_API_KEY).as_deref(), Some("••••c123"));
        set_secret(temp.path(), NEXUS_API_KEY, None).unwrap();
        assert!(get_secret(temp.path(), NEXUS_API_KEY).is_none());
    }
}
