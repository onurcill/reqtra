//! File watcher → Tauri event bridge.
//!
//! Watches .git/HEAD for branch switches and collection files for external edits.
//! Emits lightweight events to the frontend which then calls existing IPC commands
//! (refresh_entries, git_status) to reload data.
//!
//! The critical path for the "5-second demo":
//!   git checkout feature/payments → .git/HEAD changes
//!   → watcher detects → emits "branch-changed" event
//!   → frontend calls refresh_entries + git_status
//!   → UI animates the context switch

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tracing::{debug, info, warn};

use apiclient_git::adapter::read_branch_from_head_file;
use apiclient_storage::watcher::{FileChangeEvent, FileWatcher};

/// Payload emitted to the frontend when the Git branch changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchChangedPayload {
    /// New branch name (None if detached HEAD).
    pub branch: Option<String>,
    /// Previous branch name (for transition animation).
    pub previous_branch: Option<String>,
}

/// Payload emitted when collection files change on disk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionChangedPayload {
    /// Relative paths of changed files.
    pub changed_files: Vec<String>,
}

/// Handle that keeps the watcher thread alive. Drop to stop watching.
pub struct WatcherHandle {
    _thread: std::thread::JoinHandle<()>,
}

/// Starts the file watcher for the given collection root.
/// Returns a handle — drop it to stop watching.
pub fn start_watcher(
    app_handle: AppHandle,
    collection_root: PathBuf,
) -> Option<WatcherHandle> {
    let watcher = match FileWatcher::start(&collection_root) {
        Ok(w) => {
            info!("File watcher started for {}", collection_root.display());
            w
        }
        Err(e) => {
            warn!("Failed to start file watcher: {}", e);
            return None;
        }
    };

    // Read initial branch
    let git_dir = find_git_dir(&collection_root);
    let initial_branch = git_dir
        .as_ref()
        .and_then(|d| read_branch_from_head_file(d).ok());

    let branch_state = Arc::new(std::sync::Mutex::new(initial_branch));

    let thread = std::thread::Builder::new()
        .name("watcher-bridge".into())
        .spawn(move || {
            poll_loop(watcher, app_handle, collection_root, branch_state, git_dir);
        });

    match thread {
        Ok(t) => Some(WatcherHandle { _thread: t }),
        Err(e) => {
            warn!("Failed to spawn watcher thread: {}", e);
            None
        }
    }
}

fn poll_loop(
    watcher: FileWatcher,
    app_handle: AppHandle,
    collection_root: PathBuf,
    branch_state: Arc<std::sync::Mutex<Option<String>>>,
    git_dir: Option<PathBuf>,
) {
    loop {
        match watcher.recv_timeout(Duration::from_millis(500)) {
            Some(event) => {
                let mut events = vec![event];
                events.extend(watcher.drain());

                let has_branch_change = events
                    .iter()
                    .any(|e| matches!(e, FileChangeEvent::GitHeadChanged));

                let file_changes: Vec<PathBuf> = events
                    .iter()
                    .filter_map(|e| match e {
                        FileChangeEvent::FileChanged { path } => Some(path.clone()),
                        FileChangeEvent::FileDeleted { path } => Some(path.clone()),
                        _ => None,
                    })
                    .collect();

                if has_branch_change {
                    let new_branch = git_dir
                        .as_ref()
                        .and_then(|d| read_branch_from_head_file(d).ok());

                    let previous_branch = {
                        let mut state = branch_state.lock().unwrap();
                        let prev = state.clone();
                        *state = new_branch.clone();
                        prev
                    };

                    if new_branch != previous_branch {
                        info!(
                            "Branch switch: {:?} → {:?}",
                            previous_branch, new_branch
                        );
                        let _ = app_handle.emit(
                            "branch-changed",
                            BranchChangedPayload {
                                branch: new_branch,
                                previous_branch,
                            },
                        );
                    } else {
                        debug!("HEAD changed (same branch, new commit)");
                        let _ = app_handle.emit(
                            "head-changed",
                            serde_json::json!({ "branch": new_branch }),
                        );
                    }
                }

                if !file_changes.is_empty() && !has_branch_change {
                    let relative: Vec<String> = file_changes
                        .iter()
                        .filter_map(|p| {
                            p.strip_prefix(&collection_root)
                                .ok()
                                .map(|r| r.to_string_lossy().to_string())
                        })
                        .collect();

                    debug!("Collection files changed: {:?}", relative);
                    let _ = app_handle.emit(
                        "collection-changed",
                        CollectionChangedPayload {
                            changed_files: relative,
                        },
                    );
                }
            }
            None => {}
        }
    }
}

fn find_git_dir(root: &PathBuf) -> Option<PathBuf> {
    let git_path = root.join(".git");
    if git_path.is_dir() {
        return Some(git_path);
    }
    if git_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&git_path) {
            if let Some(dir) = content.trim().strip_prefix("gitdir: ") {
                let p = PathBuf::from(dir);
                if p.is_absolute() {
                    return Some(p);
                }
                return Some(root.join(dir));
            }
        }
    }
    None
}
