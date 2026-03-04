use thiserror::Error;

#[derive(Error, Debug)]
pub enum ExecutionError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("gRPC error: {status} — {message}")]
    Grpc { status: String, message: String },

    #[error("Variable resolution error: {0}")]
    VariableResolution(#[from] apiclient_core::CoreError),

    #[error("Policy blocked execution: {0}")]
    PolicyBlocked(String),

    #[error("Script error: {0}")]
    Script(String),

    #[error("Proto file error: {0}")]
    ProtoFile(String),

    #[error("Timeout after {0}ms")]
    Timeout(u64),

    #[error("TLS error: {0}")]
    Tls(String),

    #[error("{0}")]
    Internal(String),
}

pub type ExecutionResult<T> = Result<T, ExecutionError>;
