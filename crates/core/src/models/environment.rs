use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id;

/// A single environment variable with type information.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EnvironmentVariable {
    /// Variable value. May contain {{references}} to other variables.
    pub value: serde_json::Value,

    /// Whether this is a secret (affects redaction in receipts and IPC).
    #[serde(default)]
    pub secret: bool,

    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Encryption metadata for encrypted environment files.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EncryptionConfig {
    /// Encryption algorithm identifier.
    pub algorithm: String,
    /// age public key recipients who can decrypt.
    pub recipients: Vec<String>,
}

/// An environment definition.
///
/// Stored as: `environments/{name}.env.jsonc` (plaintext)
///            `environments/{name}.env.enc.jsonc` (encrypted)
///
/// Supports inheritance: child env inherits parent, overrides only what differs.
/// Resolution order: .local → branch overlay → environment → _base
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Environment {
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    pub id: String,
    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Parent environment to inherit from (e.g., "_base").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherits: Option<String>,

    /// Variables in this environment. BTreeMap for deterministic ordering.
    #[serde(default)]
    pub variables: BTreeMap<String, EnvironmentVariable>,

    /// If present, this is an encrypted environment.
    /// `variables` will be empty; actual variables are in `variables_encrypted`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<EncryptionConfig>,

    /// Base64-encoded age-encrypted blob of the variables JSON.
    /// Only present in .enc.jsonc files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables_encrypted: Option<String>,
}

fn default_format_version() -> u32 {
    1
}

impl Environment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: 1,
            id: id::generate_environment_id(),
            name: name.into(),
            description: None,
            inherits: None,
            variables: BTreeMap::new(),
            encryption: None,
            variables_encrypted: None,
        }
    }

    /// Creates a new environment that inherits from a parent.
    pub fn with_parent(name: impl Into<String>, parent: impl Into<String>) -> Self {
        let mut env = Self::new(name);
        env.inherits = Some(parent.into());
        env
    }

    pub fn set_variable(
        &mut self,
        key: impl Into<String>,
        value: serde_json::Value,
        secret: bool,
    ) {
        self.variables.insert(
            key.into(),
            EnvironmentVariable {
                value,
                secret,
                description: None,
            },
        );
    }

    /// Returns whether this environment has encrypted variables.
    pub fn is_encrypted(&self) -> bool {
        self.encryption.is_some()
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "name".into(),
                message: "Environment name cannot be empty".into(),
            });
        }
        if !id::validate_id(&self.id, "env_") {
            return Err(CoreError::InvalidId(self.id.clone()));
        }
        if self.is_encrypted() && self.variables_encrypted.is_none() {
            return Err(CoreError::Validation {
                field: "variables_encrypted".into(),
                message: "Encrypted environment must have variables_encrypted blob".into(),
            });
        }
        Ok(())
    }

    pub fn filename(&self) -> String {
        let slug = self.name.to_lowercase().replace(' ', "-");
        if self.is_encrypted() {
            format!("{}.env.enc.jsonc", slug)
        } else {
            format!("{}.env.jsonc", slug)
        }
    }
}

/// Resolved environment: the flattened result of merging the environment chain.
/// This is the runtime view — all inheritance resolved, all layers merged.
/// Secrets are present in memory but never serialized across IPC.
#[derive(Debug, Clone)]
pub struct ResolvedEnvironment {
    pub name: String,
    /// Flattened variables from all layers.
    pub variables: BTreeMap<String, ResolvedVariable>,
}

#[derive(Debug, Clone)]
pub struct ResolvedVariable {
    /// The final resolved value (plaintext string).
    pub value: String,
    /// Whether this is a secret (for redaction decisions).
    pub secret: bool,
    /// Which layer provided this value (for debugging).
    pub source: VariableSource,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariableSource {
    Base,
    Environment(String),
    BranchOverlay(String),
    LocalOverride,
    RuntimeOverride,
}

impl std::fmt::Display for VariableSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Base => write!(f, "_base"),
            Self::Environment(name) => write!(f, "env:{}", name),
            Self::BranchOverlay(branch) => write!(f, "branch:{}", branch),
            Self::LocalOverride => write!(f, ".local"),
            Self::RuntimeOverride => write!(f, "runtime"),
        }
    }
}
