use thiserror::Error;

#[derive(Error, Debug)]
pub enum CoreError {
    #[error("Validation error: {field} — {message}")]
    Validation { field: String, message: String },

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Variable resolution failed: unresolved variable '{{{{{name}}}}}' in {context}")]
    UnresolvedVariable { name: String, context: String },

    #[error("Invalid ID format: {0}")]
    InvalidId(String),

    #[error("Assertion failed: {description} — expected {expected}, got {actual}")]
    AssertionFailed {
        description: String,
        expected: String,
        actual: String,
    },

    #[error("Policy violation: {rule} — {message}")]
    PolicyViolation { rule: String, message: String },

    #[error("Encryption error: {0}")]
    Encryption(String),

    #[error("Decryption error: {0}")]
    Decryption(String),

    #[error("{0}")]
    Internal(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
