use thiserror::Error;

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error in {path}: {message}")]
    Parse { path: String, message: String },

    #[error("Core error: {0}")]
    Core(#[from] apiclient_core::CoreError),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Collection not found at {0}")]
    CollectionNotFound(String),

    #[error("File not found: {0}")]
    FileNotFound(String),

    #[error("Watcher error: {0}")]
    Watcher(String),
}

pub type StorageResult<T> = Result<T, StorageError>;
