use std::fs;
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;

use crate::error::{Result, VeilError};

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const VERSION_PREFIX: &str = "v1:";

/// Local symmetric encryption box backed by AES-256-GCM.
#[derive(Clone)]
pub struct SecretBox {
    key: [u8; KEY_LEN],
}

impl std::fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretBox")
            .field("key", &"<redacted>")
            .finish()
    }
}

impl SecretBox {
    /// Construct a `SecretBox` directly from a 32-byte key.
    pub fn from_key(key: [u8; KEY_LEN]) -> Self {
        Self { key }
    }

    /// Load an existing base64 master key from `path` or generate and persist a new one.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let raw = fs::read_to_string(path)
                .map_err(|e| VeilError::Crypto(format!("failed to read master key: {e}")))?;
            let decoded = BASE64
                .decode(raw.trim())
                .map_err(|e| VeilError::Crypto(format!("invalid master key encoding: {e}")))?;
            if decoded.len() != KEY_LEN {
                return Err(VeilError::Crypto(format!(
                    "expected {KEY_LEN}-byte master key, got {}",
                    decoded.len()
                )));
            }
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&decoded);
            return Ok(Self { key });
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut key = [0u8; KEY_LEN];
        rand::thread_rng().fill_bytes(&mut key);
        let encoded = BASE64.encode(key);
        fs::write(path, encoded)
            .map_err(|e| VeilError::Crypto(format!("failed to persist master key: {e}")))?;
        Ok(Self { key })
    }

    /// Encrypt a UTF-8 plaintext string into `v1:<base64(nonce || ciphertext)>`.
    pub fn encrypt_string(&self, plaintext: &str) -> Result<String> {
        if plaintext.is_empty() {
            return Ok(String::new());
        }

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| VeilError::Crypto(format!("encryption failed: {e}")))?;

        let mut combined = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);

        Ok(format!("{VERSION_PREFIX}{}", BASE64.encode(combined)))
    }

    /// Decrypt a `v1:` payload back into a UTF-8 string.
    pub fn decrypt_string(&self, encoded: &str) -> Result<String> {
        if encoded.is_empty() {
            return Ok(String::new());
        }

        let b64 = encoded
            .strip_prefix(VERSION_PREFIX)
            .ok_or_else(|| VeilError::Crypto("unsupported ciphertext prefix".to_string()))?;

        let data = BASE64
            .decode(b64)
            .map_err(|e| VeilError::Crypto(format!("invalid ciphertext base64: {e}")))?;

        if data.len() <= NONCE_LEN {
            return Err(VeilError::Crypto("ciphertext too short".to_string()));
        }

        let (nonce_bytes, ciphertext) = data.split_at(NONCE_LEN);
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let nonce = Nonce::from_slice(nonce_bytes);

        let plaintext = cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| VeilError::Crypto("decryption failed or ciphertext tampered".to_string()))?;

        String::from_utf8(plaintext)
            .map_err(|e| VeilError::Crypto(format!("decrypted payload is not valid UTF-8: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper_detection() {
        let secret = SecretBox::from_key([7u8; 32]);
        let plaintext = "s3cr3t-proxy-pass!@#";

        let encrypted = secret.encrypt_string(plaintext).expect("encrypt");
        assert!(encrypted.starts_with("v1:"));
        assert_ne!(encrypted, plaintext);

        let decrypted = secret.decrypt_string(&encrypted).expect("decrypt");
        assert_eq!(decrypted, plaintext);

        // Flip last character to verify authentication tag rejection.
        let mut tampered = encrypted.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'A' { 'B' } else { 'A' });
        assert!(secret.decrypt_string(&tampered).is_err());
    }

    #[test]
    fn empty_string_roundtrip() {
        let secret = SecretBox::from_key([1u8; 32]);
        let enc = secret.encrypt_string("").expect("empty encrypt");
        assert!(enc.is_empty());
        assert_eq!(secret.decrypt_string("").expect("empty decrypt"), "");
    }
}
