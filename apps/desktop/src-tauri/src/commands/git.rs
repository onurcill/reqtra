//! Git-related IPC commands.
//!
//! These expose branch detection, semantic diffing, and history to the UI.
//! Git operations use `spawn_blocking` for CPU-bound work (architecture.md requirement).

use serde::Serialize;
use tauri::State;

use apiclient_git::adapter::GitRepository;
use apiclient_git::diff::{DiffChange, SemanticDiff};

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Git repository status returned to the frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub is_git_repo: bool,
    pub current_branch: Option<String>,
    pub head_commit: Option<String>,
    pub has_uncommitted_changes: bool,
    pub branches: Vec<String>,
}

/// A semantic diff entry for a single entity.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticDiffDto {
    pub entity_id: String,
    pub entity_name: String,
    pub entity_type: String,
    pub changes: Vec<DiffChangeDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffChangeDto {
    pub kind: String,
    pub path: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}

/// Returns the current Git repository status.
#[tauri::command]
pub async fn git_status(state: State<'_, AppState>) -> IpcResult<GitStatus> {
    let git = state.git.read().await;

    match git.as_ref() {
        None => Ok(GitStatus {
            is_git_repo: false,
            current_branch: None,
            head_commit: None,
            has_uncommitted_changes: false,
            branches: vec![],
        }),
        Some(adapter) => {
            // Clone Arc for spawn_blocking
            let adapter = adapter.clone();

            let status = tokio::task::spawn_blocking(move || {
                GitStatus {
                    is_git_repo: true,
                    current_branch: adapter.current_branch().ok(),
                    head_commit: adapter.head_commit_short().ok(),
                    has_uncommitted_changes: adapter.has_uncommitted_changes().unwrap_or(false),
                    branches: adapter.list_branches().unwrap_or_default(),
                }
            })
            .await
            .map_err(|e| IpcError::internal(format!("Git status task failed: {}", e)))?;

            Ok(status)
        }
    }
}

/// Returns the current branch name (lightweight call for the UI branch indicator).
#[tauri::command]
pub async fn current_branch(state: State<'_, AppState>) -> IpcResult<Option<String>> {
    let git = state.git.read().await;
    Ok(git.as_ref().and_then(|g| g.current_branch().ok()))
}

/// Reads a file at a specific Git commit (for history/time-travel).
#[tauri::command]
pub async fn file_at_commit(
    path: String,
    commit: String,
    state: State<'_, AppState>,
) -> IpcResult<String> {
    let git = state.git.read().await;
    let adapter = git
        .as_ref()
        .ok_or_else(|| IpcError::internal("Not a Git repository"))?
        .clone();

    tokio::task::spawn_blocking(move || {
        adapter
            .file_at_commit(&path, &commit)
            .map_err(IpcError::from)
    })
    .await
    .map_err(|e| IpcError::internal(format!("Task failed: {}", e)))?
}

/// Computes a semantic diff between a file's current state and its state at HEAD.
/// Returns structured field-level changes (not raw text diff).
#[tauri::command]
pub async fn semantic_diff(
    file_path: String,
    state: State<'_, AppState>,
) -> IpcResult<Option<SemanticDiffDto>> {
    let root = state.require_collection_root().await
    .map_err(|e| IpcError::internal(e))?;
    let git = state.git.read().await;
    let adapter = git
        .as_ref()
        .ok_or_else(|| IpcError::internal("Not a Git repository"))?
        .clone();

    let rel_path = file_path.clone();

    // Read current file from disk
    let current_path = root.join(&file_path);
    let current_content = tokio::fs::read_to_string(&current_path)
        .await
        .map_err(|e| IpcError::internal(format!("Failed to read file: {}", e)))?;

    // Read file at HEAD
    let head_content = tokio::task::spawn_blocking(move || {
        adapter.file_at_head(&rel_path)
    })
    .await
    .map_err(|e| IpcError::internal(format!("Task failed: {}", e)))?;

    let head_content = match head_content {
        Ok(content) => content,
        Err(_) => return Ok(None), // File is new (not in HEAD)
    };

    // Parse both as JSON and compute semantic diff
    // Parse current JSON (JSONC -> Value)
    let current_json: serde_json::Value = apiclient_core::serializer::parse_jsonc(&current_content)
        .map_err(|e| IpcError::internal(format!("JSONC Parse error: {}", e)))?;

    // Parse head JSON (JSONC -> Value)
    let head_json: serde_json::Value = apiclient_core::serializer::parse_jsonc(&head_content)
        .map_err(|e| IpcError::internal(format!("HEAD JSONC Parse error: {}", e)))?;

    let diff = apiclient_git::diff::diff_json(&head_json, &current_json);

    if diff.is_empty() {
        return Ok(None);
    }

    Ok(Some(SemanticDiffDto {
        entity_id: current_json
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        entity_name: current_json
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        entity_type: if file_path.contains(".request.") {
            "request"
        } else if file_path.contains(".grpc.") {
            "grpc_request"
        } else if file_path.contains(".env.") {
            "environment"
        } else {
            "unknown"
        }
        .to_string(),
        changes: diff
            .iter()
            .map(|c| match c {
                DiffChange::FieldAdded { path, value } => DiffChangeDto {
                    kind: "added".into(),
                    path: path.clone(),
                    old_value: None,
                    new_value: Some(value.to_string()),
                },
                DiffChange::FieldRemoved { path, value } => DiffChangeDto {
                    kind: "removed".into(),
                    path: path.clone(),
                    old_value: Some(value.to_string()),
                    new_value: None,
                },
                DiffChange::FieldChanged { path, old_value, new_value } => DiffChangeDto {
					kind: "changed".into(),
					path: path.clone(),
					old_value: Some(old_value.to_string()),
					new_value: Some(new_value.to_string()),
				},
            })
            .collect(),
    }))
}
