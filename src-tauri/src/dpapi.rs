use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedCredentials {
    pub username: String,
    pub password: String,
}

#[cfg(target_os = "windows")]
mod imp {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData,
    };

    pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: plain.len() as u32,
                pbData: plain.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB::default();
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
            .map_err(|e| format!("DPAPI encrypt failed: {}", e))?;

            let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
            let result = slice.to_vec();
            let _ = LocalFree(HLOCAL(output.pbData as _));
            Ok(result)
        }
    }

    pub fn decrypt(cipher: &[u8]) -> Result<Vec<u8>, String> {
        unsafe {
            let input = CRYPT_INTEGER_BLOB {
                cbData: cipher.len() as u32,
                pbData: cipher.as_ptr() as *mut u8,
            };
            let mut output = CRYPT_INTEGER_BLOB::default();
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
            .map_err(|e| format!("DPAPI decrypt failed: {}", e))?;

            let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
            let result = slice.to_vec();
            let _ = LocalFree(HLOCAL(output.pbData as _));
            Ok(result)
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    pub fn decrypt(cipher: &[u8]) -> Result<Vec<u8>, String> {
        Ok(cipher.to_vec())
    }
}

pub fn save_credentials(path: &Path, creds: &SavedCredentials) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec(creds).map_err(|e| e.to_string())?;
    let encrypted = imp::encrypt(&json)?;
    fs::write(path, encrypted).map_err(|e| e.to_string())
}

pub fn load_credentials(path: &Path) -> Option<SavedCredentials> {
    let bytes = fs::read(path).ok()?;
    let plain = imp::decrypt(&bytes).ok()?;
    serde_json::from_slice(&plain).ok()
}

pub fn clear_credentials(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}
