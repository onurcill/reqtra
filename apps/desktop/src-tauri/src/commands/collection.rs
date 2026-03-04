//! Collection management IPC commands.
//!
//! These commands handle opening, closing, and initializing collections.
//! The collection tree is populated from the SQLite index cache for performance
//! (architecture.md: <500ms for 1000 requests).

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};
use tracing::info;

use apiclient_core::models::collection::{CollectionEntry, CollectionMetadata};
use apiclient_git::adapter::GitAdapter;
use apiclient_storage::index::IndexCache;
use apiclient_storage::loader::CollectionLoader;
use apiclient_storage::writer::CollectionWriter;

use crate::error::{IpcError, IpcResult};
use crate::state::{AppState, CollectionState};

/// Information about an opened collection, returned to the frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionInfo {
    pub name: String,
    pub description: Option<String>,
    pub root_path: String,
    pub entry_count: usize,
    pub is_git_repo: bool,
    pub current_branch: Option<String>,
}

/// Opens a collection from the given directory path.
///
/// This is the primary entry point when the user opens a folder.
/// Steps:
/// 1. Load collection.jsonc metadata
/// 2. Scan entries (using index cache for speed)
/// 3. Detect Git repo and current branch
/// 4. Store state for subsequent commands
#[tauri::command]
pub async fn open_collection(
    path: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> IpcResult<CollectionInfo> {
    let root = PathBuf::from(&path);

    if !root.join("collection.jsonc").exists() {
        return Err(IpcError::not_found("Collection", &path));
    }

    info!("Opening collection at {}", root.display());

    // Load metadata
    let loader = CollectionLoader::new(&root);
    let metadata = loader.load_metadata()?;

    // Scan entries (lazy — index cache accelerates subsequent opens)
    let entries = loader.scan_entries()?;
    let entry_count = entries.len();

    // Update index cache
    if let Ok(mut cache) = IndexCache::open(&root) {
        let _ = cache.upsert_batch(&entries);
    }

    // Detect Git repo
    let git = GitAdapter::new(&root);
	use apiclient_git::adapter::GitRepository;
    let is_git_repo = git.is_git_repo();
    let current_branch = if is_git_repo {
        git.current_branch().ok()
    } else {
        None
    };

    let info = CollectionInfo {
        name: metadata.name.clone(),
        description: metadata.description.clone(),
        root_path: root.display().to_string(),
        entry_count,
        is_git_repo,
        current_branch: current_branch.clone(),
    };

    // Store in app state
    *state.collection.write().await = Some(CollectionState {
        root: root.clone(),
        metadata,
        entries,
    });

    if is_git_repo {
        *state.git.write().await = Some(Arc::new(GitAdapter::new(&root)));
    }

    // Start file watcher (watches .git/HEAD for branch switches + collection files)
    let watcher_handle = crate::watcher_bridge::start_watcher(
        app_handle,
        root.clone(),
    );
    *state.watcher.write().await = watcher_handle;

    info!("Collection '{}' opened with {} entries", info.name, entry_count);
    Ok(info)
}

/// Initializes a new empty collection in the given directory.
#[tauri::command]
pub async fn init_collection(
    path: String,
    name: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> IpcResult<CollectionInfo> {
    let root = PathBuf::from(&path);

    info!("Initializing new collection '{}' at {}", name, root.display());

    let writer = CollectionWriter::new(&root);
    writer.init_collection(&name)?;

    // Now open it
    open_collection(path, app_handle, state).await
}

/// Returns the collection tree (entries list) for the sidebar.
#[tauri::command]
pub async fn list_entries(
    state: State<'_, AppState>,
) -> IpcResult<Vec<CollectionEntry>> {
    let coll = state.collection.read().await;
    let coll = coll.as_ref().ok_or_else(IpcError::no_collection)?;
    Ok(coll.entries.clone())
}

/// Rescans the collection directory and updates the cached entries.
/// Call this after save/delete to get fresh data from list_entries.
#[tauri::command]
pub async fn refresh_entries(
    state: State<'_, AppState>,
) -> IpcResult<Vec<CollectionEntry>> {
    let mut coll = state.collection.write().await;
    let coll = coll.as_mut().ok_or_else(IpcError::no_collection)?;

    let loader = CollectionLoader::new(&coll.root);
    let entries = loader.scan_entries()?;
    coll.entries = entries.clone();

    Ok(entries)
}

/// Closes the current collection.
#[tauri::command]
pub async fn close_collection(state: State<'_, AppState>) -> IpcResult<()> {
    // Stop file watcher first (drop the handle)
    *state.watcher.write().await = None;
    *state.collection.write().await = None;
    *state.git.write().await = None;
    *state.active_environment.write().await = None;
    info!("Collection closed");
    Ok(())
}
