use thiserror::Error;

#[derive(Error, Debug)]
pub enum GitError {
    #[error("Not a Git repository: {0}")]
    NotARepo(String),

    #[error("Git error: {0}")]
    Internal(String),

    #[error("Object not found: {0}")]
    ObjectNotFound(String),

    #[error("Branch not found: {0}")]
    BranchNotFound(String),

    #[error("Detached HEAD — no branch checked out")]
    DetachedHead,
}

pub type GitResult<T> = Result<T, GitError>;
