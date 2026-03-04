pub mod keychain;
pub mod scanner;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SecurityError {
    #[error("Keychain error: {0}")]
    Keychain(String),

    #[error("Encryption error: {0}")]
    Encryption(String),

    #[error("Decryption error: {0}")]
    Decryption(String),

    #[error("Secret scan found potential secrets: {0}")]
    SecretFound(String),
}

pub type SecurityResult<T> = Result<T, SecurityError>;

/// The secrets manager coordinates keychain access and age encryption/decryption.
///
/// Architecture invariant: decrypted secrets NEVER cross the IPC boundary.
/// The SecretsManager lives exclusively in the Rust backend.
pub struct SecretsManager {
    keychain: keychain::KeychainAccess,
}

impl SecretsManager {
    pub fn new() -> SecurityResult<Self> {
        let keychain = keychain::KeychainAccess::new()?;
        Ok(Self { keychain })
    }

    /// Retrieves the age private key from the OS keychain.
    pub fn get_age_private_key(&self) -> SecurityResult<String> {
        self.keychain.get_secret("apiclient", "age_private_key")
    }

    /// Stores the age private key in the OS keychain.
    pub fn set_age_private_key(&self, key: &str) -> SecurityResult<()> {
        self.keychain.set_secret("apiclient", "age_private_key", key)
    }

    /// Checks if an age private key is stored in the keychain.
    pub fn has_age_key(&self) -> bool {
        self.get_age_private_key().is_ok()
    }

    /// Decrypts an age-encrypted blob using the stored private key.
    ///
    /// Input: base64-encoded age ciphertext (as stored in .env.enc.jsonc).
    /// Output: plaintext JSON string.
    pub fn decrypt_age_blob(&self, encrypted_base64: &str) -> SecurityResult<String> {
        let private_key = self.get_age_private_key()?;

        let encrypted = BASE64
            .decode(encrypted_base64.trim())
            .map_err(|e| SecurityError::Decryption(format!("Invalid base64: {}", e)))?;

        let identity = private_key
            .parse::<age::x25519::Identity>()
            .map_err(|e| SecurityError::Decryption(format!("Invalid age identity: {}", e)))?;

        let decryptor = age::Decryptor::new(&encrypted[..])
            .map_err(|e| SecurityError::Decryption(e.to_string()))?;

        match decryptor {
            age::Decryptor::Recipients(d) => {
                use std::io::Read;
                let mut reader = d
                    .decrypt(std::iter::once(&identity as &dyn age::Identity))
                    .map_err(|e| SecurityError::Decryption(e.to_string()))?;
                let mut decrypted = String::new();
                reader
                    .read_to_string(&mut decrypted)
                    .map_err(|e| SecurityError::Decryption(e.to_string()))?;
                Ok(decrypted)
            }
            _ => Err(SecurityError::Decryption(
                "Unexpected decryptor type (expected Recipients)".into(),
            )),
        }
    }

    /// Encrypts plaintext for given age recipients. Returns base64-encoded ciphertext.
    pub fn encrypt_for_recipients(
        plaintext: &str,
        recipients: &[String],
    ) -> SecurityResult<String> {
        if recipients.is_empty() {
            return Err(SecurityError::Encryption("No recipients provided".into()));
        }

        let parsed: Vec<Box<dyn age::Recipient + Send>> = recipients
            .iter()
            .map(|r| {
                r.parse::<age::x25519::Recipient>()
                    .map(|r| Box::new(r) as Box<dyn age::Recipient + Send>)
                    .map_err(|e| SecurityError::Encryption(format!("Invalid recipient: {}", e)))
            })
            .collect::<SecurityResult<Vec<_>>>()?;

        let encryptor = age::Encryptor::with_recipients(parsed)
            .ok_or_else(|| SecurityError::Encryption("Failed to create encryptor".into()))?;

        use std::io::Write;
        let mut encrypted = vec![];
        let mut writer = encryptor
            .wrap_output(&mut encrypted)
            .map_err(|e| SecurityError::Encryption(e.to_string()))?;
        writer
            .write_all(plaintext.as_bytes())
            .map_err(|e| SecurityError::Encryption(e.to_string()))?;
        writer
            .finish()
            .map_err(|e| SecurityError::Encryption(e.to_string()))?;

        Ok(BASE64.encode(&encrypted))
    }

    /// Generates a new age keypair. Returns (public_key, private_key).
    pub fn generate_keypair() -> (String, String) {
		let identity = age::x25519::Identity::generate();
		let public_key = identity.to_public().to_string();
		
		// secrecy crate'i üzerinden gelen expose_secret metodunu kullanıyoruz
		use age::secrecy::ExposeSecret;
		let private_key = identity.to_string().expose_secret().clone();
		
		(public_key, private_key)
	}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_keypair() {
        let (pub_key, priv_key) = SecretsManager::generate_keypair();
        assert!(pub_key.starts_with("age1"));
        assert!(priv_key.starts_with("AGE-SECRET-KEY-"));
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let (pub_key, priv_key) = SecretsManager::generate_keypair();
        let plaintext = r#"{"api_key": "sk-test-12345"}"#;

        let encrypted = SecretsManager::encrypt_for_recipients(plaintext, &[pub_key])
            .expect("encryption should succeed");

        // Verify valid base64
        assert!(BASE64.decode(&encrypted).is_ok());

        // Manual decrypt to verify
        let identity = priv_key.parse::<age::x25519::Identity>().unwrap();
        let encrypted_bytes = BASE64.decode(&encrypted).unwrap();
        let decryptor = age::Decryptor::new(&encrypted_bytes[..]).unwrap();

        match decryptor {
            age::Decryptor::Recipients(d) => {
                use std::io::Read;
                let mut reader = d
                    .decrypt(std::iter::once(&identity as &dyn age::Identity))
                    .unwrap();
                let mut decrypted = String::new();
                reader.read_to_string(&mut decrypted).unwrap();
                assert_eq!(decrypted, plaintext);
            }
            _ => panic!("unexpected decryptor type"),
        }
    }

    #[test]
    fn test_encrypt_empty_recipients_fails() {
        assert!(SecretsManager::encrypt_for_recipients("secret", &[]).is_err());
    }
}
