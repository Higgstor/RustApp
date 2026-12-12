//! AES-256-GCM encryption for the local SQLite message archive.
//!
//! On Windows, the 256-bit master key is sealed with the current user's Windows
//! DPAPI credentials (`CryptProtectData` / `CryptUnprotectData`) so another OS
//! account or offline copy cannot read the database. On Linux/macOS it is
//! stored in a `0600` key file inside the app data directory.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Key, Nonce,
};
use base64::Engine;
use rand::Rng;
use std::path::{Path, PathBuf};

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const ENC_PREFIX: &str = "enc1:";

#[derive(Clone)]
pub struct ArchiveCipher {
    key: [u8; KEY_LEN],
}

impl ArchiveCipher {
    #[cfg(test)]
    pub fn from_bytes(key: [u8; KEY_LEN]) -> Self {
        Self { key }
    }

    /// Load or create the per-user 256-bit master key in `dir/archive.key`.
    pub fn load_or_create(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create archive key directory: {e}"))?;
        let path: PathBuf = dir.join("archive.key");
        if path.exists() {
            let sealed =
                std::fs::read(&path).map_err(|e| format!("Failed to read archive key: {e}"))?;
            let raw = unseal_key(&sealed)?;
            if raw.len() != KEY_LEN {
                return Err("Archive master key has invalid length".into());
            }
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&raw);
            return Ok(Self { key });
        }

        let mut key = [0u8; KEY_LEN];
        rand::rng().fill_bytes(&mut key);
        let sealed = seal_key(&key)?;
        write_private_file(&path, &sealed)?;
        Ok(Self { key })
    }

    /// Encrypt a UTF-8 string into `"enc1:<base64(nonce || ciphertext)>"`.
    pub fn encrypt(&self, plaintext: &str) -> Result<String, String> {
        if plaintext.is_empty() {
            return Ok(String::new());
        }
        let key = Key::<Aes256Gcm>::from(self.key);
        let cipher = Aes256Gcm::new(&key);
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from(nonce_bytes);
        let ct = cipher
            .encrypt(&nonce, plaintext.as_bytes())
            .map_err(|e| format!("AES-GCM encrypt failed: {e}"))?;
        let mut combined = Vec::with_capacity(NONCE_LEN + ct.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ct);
        Ok(format!(
            "{ENC_PREFIX}{}",
            base64::engine::general_purpose::STANDARD.encode(combined)
        ))
    }

    /// Decrypt an `"enc1:..."` string. Plaintext strings without the prefix are
    /// returned as-is for graceful migration.
    pub fn decrypt(&self, stored: &str) -> Result<String, String> {
        if stored.is_empty() {
            return Ok(String::new());
        }
        let Some(b64) = stored.strip_prefix(ENC_PREFIX) else {
            return Ok(stored.to_string());
        };
        let combined = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("Invalid encrypted base64: {e}"))?;
        if combined.len() <= NONCE_LEN {
            return Err("Encrypted payload too short".into());
        }
        let mut nonce_bytes = [0u8; NONCE_LEN];
        nonce_bytes.copy_from_slice(&combined[..NONCE_LEN]);
        let key = Key::<Aes256Gcm>::from(self.key);
        let cipher = Aes256Gcm::new(&key);
        let nonce = Nonce::from(nonce_bytes);
        let pt = cipher
            .decrypt(&nonce, &combined[NONCE_LEN..])
            .map_err(|e| format!("AES-GCM decrypt failed: {e}"))?;
        String::from_utf8(pt).map_err(|e| format!("Decrypted payload is not UTF-8: {e}"))
    }
}

#[cfg(windows)]
fn seal_key(raw: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = raw.to_vec();
    let input = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points to valid memory in `in_buf` for the duration of the call.
    // On success `output.pbData` is allocated by DPAPI and freed via `LocalFree`.
    let res = unsafe {
        CryptProtectData(
            &input,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if let Err(e) = res {
        return Err(format!("Windows DPAPI seal failed: {e}"));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            output.pbData as *mut core::ffi::c_void,
        )));
    }
    Ok(out)
}

#[cfg(windows)]
fn unseal_key(sealed: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = sealed.to_vec();
    let input = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let res = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if let Err(e) = res {
        return Err(format!("Windows DPAPI unseal failed: {e}"));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            output.pbData as *mut core::ffi::c_void,
        )));
    }
    Ok(out)
}

#[cfg(not(windows))]
fn seal_key(raw: &[u8]) -> Result<Vec<u8>, String> {
    Ok(raw.to_vec())
}

#[cfg(not(windows))]
fn unseal_key(sealed: &[u8]) -> Result<Vec<u8>, String> {
    Ok(sealed.to_vec())
}

fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("Failed to write archive key: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper_detection() {
        let cipher = ArchiveCipher::from_bytes([7u8; 32]);
        let enc = cipher.encrypt("Merhaba RustApp v2.0! 🚀").unwrap();
        assert!(enc.starts_with(ENC_PREFIX));
        assert_ne!(enc, "Merhaba RustApp v2.0! 🚀");
        let dec = cipher.decrypt(&enc).unwrap();
        assert_eq!(dec, "Merhaba RustApp v2.0! 🚀");

        // Tampering with ciphertext must fail authentication.
        let mut bytes = enc.into_bytes();
        let last = bytes.len() - 2;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(bytes).unwrap();
        assert!(cipher.decrypt(&tampered).is_err());
    }

    #[test]
    fn empty_and_legacy_plaintext() {
        let cipher = ArchiveCipher::from_bytes([3u8; 32]);
        assert_eq!(cipher.encrypt("").unwrap(), "");
        assert_eq!(cipher.decrypt("").unwrap(), "");
        assert_eq!(cipher.decrypt("legacy plain").unwrap(), "legacy plain");
    }
}
