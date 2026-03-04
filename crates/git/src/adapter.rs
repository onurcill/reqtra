use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use crate::diff::SemanticDiff;
use crate::error::{GitError, GitResult};

/// Abstraction over Git operations.
///
/// The architecture mandates this trait so the core library is not coupled to
/// a specific Git implementation. If gix has issues, we can swap to git2-rs
/// by implementing this trait without changing any calling code.
pub trait GitRepository: Send + Sync {
    /// Returns the name of the current branch (e.g., "main", "feature/payments").
    /// Returns Err(DetachedHead) if HEAD is not pointing to a branch.
    fn current_branch(&self) -> GitResult<String>;

    /// Returns the current HEAD commit hash (short form, 7 chars).
    fn head_commit_short(&self) -> GitResult<String>;

    /// Returns the full HEAD commit hash.
    fn head_commit(&self) -> GitResult<String>;

    /// Reads a file at a specific commit. Returns the file contents as a string.
    fn file_at_commit(&self, path: &str, commit_hash: &str) -> GitResult<String>;

    /// Reads a file at HEAD.
    fn file_at_head(&self, path: &str) -> GitResult<String>;

    /// Lists all branches (local).
    fn list_branches(&self) -> GitResult<Vec<String>>;

    /// Checks if the working directory has uncommitted changes to collection files.
    fn has_uncommitted_changes(&self) -> GitResult<bool>;

    /// Returns true if a .git directory exists (i.e., this is actually a git repo).
    fn is_git_repo(&self) -> bool;
}

/// Git adapter implementation using gitoxide (gix).
pub struct GitAdapter {
    root: PathBuf,
}

impl GitAdapter {
    /// Creates a new GitAdapter for the given collection root.
    /// The root should contain or be inside a Git repository.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Opens the gix repository, discovering it from the root path.
    fn open_repo(&self) -> GitResult<gix::Repository> {
        gix::discover(&self.root).map_err(|e| {
            GitError::NotARepo(format!("{}: {}", self.root.display(), e))
        })
    }
}

impl GitRepository for GitAdapter {
    fn current_branch(&self) -> GitResult<String> {
        let repo = self.open_repo()?;
        let head = repo.head().map_err(|e| GitError::Internal(e.to_string()))?;

        match head.referent_name() {
            Some(name) => {
                let full_name = name.as_bstr().to_string();
                // Strip "refs/heads/" prefix
                let branch = full_name
                    .strip_prefix("refs/heads/")
                    .unwrap_or(&full_name)
                    .to_string();
                debug!("Current branch: {}", branch);
                Ok(branch)
            }
            None => Err(GitError::DetachedHead),
        }
    }

    fn head_commit_short(&self) -> GitResult<String> {
        let full = self.head_commit()?;
        Ok(full[..7].to_string())
    }

    fn head_commit(&self) -> GitResult<String> {
        let repo = self.open_repo()?;
        let head = repo.head_id().map_err(|e| GitError::Internal(e.to_string()))?;
        Ok(head.to_string())
    }

    fn file_at_commit(&self, path: &str, commit_hash: &str) -> GitResult<String> {
        let repo = self.open_repo()?;
        let oid = gix::ObjectId::from_hex(commit_hash.as_bytes())
            .map_err(|e| GitError::ObjectNotFound(format!("Invalid commit hash: {}", e)))?;

        let commit = repo
            .find_object(oid)
            .map_err(|e| GitError::ObjectNotFound(e.to_string()))?
            .try_into_commit()
            .map_err(|e| GitError::ObjectNotFound(e.to_string()))?;

        let tree = commit
            .tree()
            .map_err(|e| GitError::Internal(e.to_string()))?;

        let entry = tree
            .lookup_entry_by_path(path)
            .map_err(|e| GitError::Internal(e.to_string()))?
            .ok_or_else(|| GitError::ObjectNotFound(format!("File not found: {}", path)))?;

        let object = entry
            .object()
            .map_err(|e| GitError::Internal(e.to_string()))?;

        let data = object.data.clone();
        String::from_utf8(data.to_vec())
            .map_err(|e| GitError::Internal(format!("File is not UTF-8: {}", e)))
    }

    fn file_at_head(&self, path: &str) -> GitResult<String> {
        let commit = self.head_commit()?;
        self.file_at_commit(path, &commit)
    }

    fn list_branches(&self) -> GitResult<Vec<String>> {
        let repo = self.open_repo()?;
        let refs = repo.references().map_err(|e| GitError::Internal(e.to_string()))?;
        let local = refs
            .local_branches()
            .map_err(|e| GitError::Internal(e.to_string()))?;

        let mut branches = Vec::new();
        for branch_ref in local {
            match branch_ref {
                Ok(r) => {
                    let name = r.name().as_bstr().to_string();
                    let name = name.strip_prefix("refs/heads/").unwrap_or(&name).to_string();
                    branches.push(name);
                }
                Err(e) => warn!("Failed to read branch ref: {}", e),
            }
        }
        branches.sort();
        Ok(branches)
    }

    fn has_uncommitted_changes(&self) -> GitResult<bool> {
        // Use git status equivalent via gix
        // For MVP, we check if .git/index has been modified recently
        // compared to HEAD, which is a simpler heuristic
        let repo = self.open_repo()?;
        let head = repo.head_id().map_err(|e| GitError::Internal(e.to_string()))?;
        // Simplified: just check if repo has any changes
        // Full implementation would use gix's status/diff capabilities
        Ok(false) // Placeholder — full implementation in Phase 3
    }

    fn is_git_repo(&self) -> bool {
        self.open_repo().is_ok()
    }
}

/// Reads the current branch by directly reading .git/HEAD.
/// This is a fast path that doesn't require opening a full gix::Repository.
/// Used by the file watcher to detect branch switches.
pub fn read_branch_from_head_file(git_dir: &Path) -> GitResult<String> {
    let head_path = git_dir.join("HEAD");
    let content = std::fs::read_to_string(&head_path)
        .map_err(|e| GitError::Internal(format!("Cannot read .git/HEAD: {}", e)))?;

    let content = content.trim();
    if let Some(ref_path) = content.strip_prefix("ref: refs/heads/") {
        Ok(ref_path.to_string())
    } else if content.len() == 40 && content.chars().all(|c| c.is_ascii_hexdigit()) {
        Err(GitError::DetachedHead)
    } else {
        Err(GitError::Internal(format!("Unexpected HEAD format: {}", content)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_head_branch() {
        // Create a temp .git/HEAD file
        let dir = std::env::temp_dir().join("apiclient_test_git");
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/feature/payments-v2\n").unwrap();

        let branch = read_branch_from_head_file(&git_dir).unwrap();
        assert_eq!(branch, "feature/payments-v2");

        // Cleanup
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_detached_head() {
        let dir = std::env::temp_dir().join("apiclient_test_git_detached");
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(
            git_dir.join("HEAD"),
            "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2\n",
        )
        .unwrap();

        let result = read_branch_from_head_file(&git_dir);
        assert!(matches!(result, Err(GitError::DetachedHead)));

        std::fs::remove_dir_all(&dir).ok();
    }
}
