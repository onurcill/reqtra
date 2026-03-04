//! Import IPC commands.
//!
//! Flow:
//! 1. User picks a file via Tauri dialog
//! 2. `detect_import_format` → identifies Postman/Insomnia
//! 3. `import_collection` → parses, converts, writes to disk
//! 4. Frontend reopens collection to show imported data

use serde::Serialize;
use tauri::State;
use tracing::info;

use apiclient_core::importers::{self, ImportFormat, ImportResult, ImportStats};
use apiclient_storage::writer::CollectionWriter;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Detection result returned to frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectResult {
    pub format: ImportFormat,
    pub format_label: String,
}

/// Import result returned to frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResponse {
    pub name: String,
    pub description: Option<String>,
    pub total_requests: usize,
    pub total_folders: usize,
    pub total_environments: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub format: String,
}

/// Detects the format of an import file.
#[tauri::command]
pub async fn detect_import_format(
    file_path: String,
) -> IpcResult<DetectResult> {
    let content = std::fs::read_to_string(&file_path)
        .map_err(|e| IpcError::internal(format!("Cannot read file: {}", e)))?;

    let format = importers::detect_format(&content);
    let format_label = match format {
        ImportFormat::PostmanV21 => "Postman Collection v2.1".to_string(),
        ImportFormat::InsomniaV4 => "Insomnia Export v4".to_string(),
        ImportFormat::Unknown => "Unknown format".to_string(),
    };

    Ok(DetectResult { format, format_label })
}

/// Imports a collection file into the current collection.
///
/// Writes imported requests and environments to the collection's
/// `requests/` and `environments/` directories.
#[tauri::command]
pub async fn import_collection(
    file_path: String,
    state: State<'_, AppState>,
) -> IpcResult<ImportResponse> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;

    info!("Importing from: {}", file_path);

    let content = std::fs::read_to_string(&file_path)
        .map_err(|e| IpcError::internal(format!("Cannot read file: {}", e)))?;

    let result = importers::import(&content)
        .map_err(|e| IpcError::internal(e))?;

    info!(
        "Parsed '{}': {} requests, {} envs, {} warnings",
        result.name, result.stats.total_requests,
        result.stats.total_environments, result.warnings.len()
    );

    // Write to disk
    let writer = CollectionWriter::new(&root);

    // Write requests
    for imported in &result.requests {
        if let Err(e) = writer.write_request(&imported.folder, &imported.request) {
            tracing::warn!("Failed to write request '{}': {}", imported.request.name, e);
        }
    }

    // Write environments
    for env in &result.environments {
        if let Err(e) = writer.write_environment(env) {
            tracing::warn!("Failed to write environment '{}': {}", env.name, e);
        }
    }

    let format_str = match result.format {
        ImportFormat::PostmanV21 => "Postman v2.1",
        ImportFormat::InsomniaV4 => "Insomnia v4",
        ImportFormat::Unknown => "Unknown",
    };

    info!(
        "Import complete: wrote {} requests, {} environments",
        result.stats.total_requests, result.stats.total_environments
    );

    Ok(ImportResponse {
        name: result.name,
        description: result.description,
        total_requests: result.stats.total_requests,
        total_folders: result.stats.total_folders,
        total_environments: result.stats.total_environments,
        skipped: result.stats.skipped,
        warnings: result.warnings,
        format: format_str.to_string(),
    })
}
