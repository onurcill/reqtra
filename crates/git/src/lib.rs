pub mod adapter;
pub mod diff;
pub mod error;

pub use adapter::{GitAdapter, GitRepository};
pub use diff::{DiffChange, SemanticDiff};
pub use error::GitError;
