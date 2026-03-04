use keyring::Entry;
use tracing::debug;

use crate::{SecurityError, SecurityResult};

/// Cross-platform OS keychain access.
///
/// macOS: Keychain Services
/// Windows: Credential Manager
/// Linux: Secret Service (freedesktop) / kernel keyring
pub struct KeychainAccess;

impl KeychainAccess {
    pub fn new() -> SecurityResult<Self> {
        Ok(Self)
    }

    /// Retrieves a secret from the OS keychain.
    pub fn get_secret(&self, service: &str, key: &str) -> SecurityResult<String> {
        let entry = Entry::new(service, key)
            .map_err(|e| SecurityError::Keychain(format!("Cannot access keychain entry: {}", e)))?;

        entry.get_password().map_err(|e| {
            SecurityError::Keychain(format!("Secret '{}' not found in keychain: {}", key, e))
        })
    }

    /// Stores a secret in the OS keychain.
    pub fn set_secret(&self, service: &str, key: &str, value: &str) -> SecurityResult<()> {
        let entry = Entry::new(service, key)
            .map_err(|e| SecurityError::Keychain(format!("Cannot access keychain entry: {}", e)))?;

        entry.set_password(value).map_err(|e| {
            SecurityError::Keychain(format!("Failed to store secret '{}': {}", key, e))
        })?;

        debug!("Stored secret '{}' in OS keychain", key);
        Ok(())
    }

    /// Deletes a secret from the OS keychain.
    pub fn delete_secret(&self, service: &str, key: &str) -> SecurityResult<()> {
        let entry = Entry::new(service, key)
            .map_err(|e| SecurityError::Keychain(format!("Cannot access keychain entry: {}", e)))?;

        entry.delete_credential().map_err(|e| {
            SecurityError::Keychain(format!("Failed to delete secret '{}': {}", key, e))
        })?;

        Ok(())
    }
}
