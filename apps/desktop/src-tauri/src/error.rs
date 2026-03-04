//! Error handling for Tauri IPC commands.
//!
//! Tauri requires command errors to be serializable. We map all internal errors
//! to a structured `IpcError` that the frontend can interpret.

use serde::Serialize;

/// Structured error returned to the frontend via IPC.
#[derive(Debug, Serialize, Clone)]
pub struct IpcError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    NoCollection,
    NotFound,
    ValidationError,
    StorageError,
    GitError,
    ExecutionError,
    PolicyViolation,
    SecurityError,
    InternalError,
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl IpcError {
    pub fn no_collection() -> Self {
        Self {
            code: ErrorCode::NoCollection,
            message: "No collection is currently open".into(),
            details: None,
        }
    }

    pub fn not_found(entity: &str, id: &str) -> Self {
        Self {
            code: ErrorCode::NotFound,
            message: format!("{} '{}' not found", entity, id),
            details: None,
        }
    }

    pub fn policy_violation(messages: Vec<String>) -> Self {
        Self {
            code: ErrorCode::PolicyViolation,
            message: "Execution blocked by policy".into(),
            details: Some(messages.join("; ")),
        }
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::InternalError,
            message: msg.into(),
            details: None,
        }
    }
}

// Blanket conversions from internal error types

impl From<apiclient_core::CoreError> for IpcError {
    fn from(e: apiclient_core::CoreError) -> Self {
        Self {
            code: ErrorCode::ValidationError,
            message: e.to_string(),
            details: None,
        }
    }
}

impl From<apiclient_storage::error::StorageError> for IpcError {
    fn from(e: apiclient_storage::error::StorageError) -> Self {
        Self {
            code: ErrorCode::StorageError,
            message: e.to_string(),
            details: None,
        }
    }
}

impl From<apiclient_git::error::GitError> for IpcError {
    fn from(e: apiclient_git::error::GitError) -> Self {
        Self {
            code: ErrorCode::GitError,
            message: e.to_string(),
            details: None,
        }
    }
}

impl From<apiclient_execution::error::ExecutionError> for IpcError {
    fn from(e: apiclient_execution::error::ExecutionError) -> Self {
        Self {
            code: ErrorCode::ExecutionError,
            message: e.to_string(),
            details: None,
        }
    }
}

pub type IpcResult<T> = Result<T, IpcError>;
