//! Application state shared across all Tauri IPC commands.
//!
//! Architecture invariant: AppState owns the storage, git, execution, and security layers.
//! The UI (WebView) communicates exclusively through `#[tauri::command]` handlers.
//! Secrets NEVER cross the IPC boundary — they are resolved in Rust and injected before execution.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::RwLock;
use tracing::info;

use apiclient_core::models::collection::{CollectionEntry, CollectionMetadata};
use apiclient_core::models::environment::{Environment, ResolvedEnvironment, ResolvedVariable, VariableSource};
use apiclient_execution::pipeline::ExecutionPipeline;
use apiclient_execution::rest::HttpClientConfig;
use apiclient_git::adapter::{GitAdapter, GitRepository};
use apiclient_policy::PolicyEvaluator;
use apiclient_storage::loader::CollectionLoader;
use apiclient_storage::writer::CollectionWriter;

use crate::watcher_bridge::WatcherHandle;

/// The collection root path and whether we're inside a git repo.
#[derive(Debug)]
pub struct CollectionState {
    pub root: PathBuf,
    pub metadata: CollectionMetadata,
    pub entries: Vec<CollectionEntry>,
}

/// Shared application state. Protected by `RwLock` for concurrent command access.
pub struct AppState {
    /// Currently open collection. None if no collection is loaded.
    pub collection: RwLock<Option<CollectionState>>,

    /// Active environment name (e.g., "staging", "production").
    pub active_environment: RwLock<Option<String>>,

    /// Git adapter for the current collection root.
    pub git: RwLock<Option<Arc<GitAdapter>>>,

    /// HTTP client config (proxy, TLS, timeouts).
    pub http_config: RwLock<HttpClientConfig>,

    /// File watcher handle — keeps the watcher alive while a collection is open.
    pub watcher: RwLock<Option<WatcherHandle>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            collection: RwLock::new(None),
            active_environment: RwLock::new(None),
            git: RwLock::new(None),
            http_config: RwLock::new(HttpClientConfig::default()),
            watcher: RwLock::new(None),
        }
    }

    /// Returns the collection root path, or error if no collection is open.
    pub async fn require_collection_root(&self) -> Result<PathBuf, String> {
        self.collection
            .read()
            .await
            .as_ref()
            .map(|c| c.root.clone())
            .ok_or_else(|| "No collection is currently open".to_string())
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
