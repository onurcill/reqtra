//! Environment management IPC commands.
//!
//! Architecture invariant: Secret values are MASKED before crossing IPC.
//! The frontend sees "••••••••" for secret variables, never the actual value.

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::State;
use tracing::info;

use apiclient_core::models::environment::{Environment, EnvironmentVariable};
use apiclient_storage::loader::CollectionLoader;
use apiclient_storage::writer::CollectionWriter;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Environment info returned to the frontend (secrets masked).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub inherits: Option<String>,
    pub variables: Vec<VariableInfo>,
    pub is_encrypted: bool,
}

/// Single variable — value is MASKED if secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableInfo {
    pub key: String,
    pub value: String,
    pub is_secret: bool,
    pub description: Option<String>,
}

const SECRET_MASK: &str = "••••••••";

/// Lists all available environments in the collection.
#[tauri::command]
pub async fn list_environments(
    state: State<'_, AppState>,
) -> IpcResult<Vec<EnvironmentInfo>> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;
    let env_dir = root.join("environments");

    if !env_dir.exists() {
        return Ok(vec![]);
    }

    let loader = CollectionLoader::new(&root);
    let mut envs = Vec::new();

    let entries = std::fs::read_dir(&env_dir).map_err(|e| {
        IpcError::internal(format!("Failed to read environments directory: {}", e))
    })?;

    for entry in entries.flatten() {
        let path = entry.path();
		let path_str = path.to_string_lossy();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();

        // Skip non-environment files and folder manifests
        if !name.ends_with(".env.jsonc") && !name.ends_with(".env.enc.jsonc") {
            continue;
        }

        // Encrypted environments — we can read metadata but not variables
        let is_encrypted = name.ends_with(".env.enc.jsonc");

        if is_encrypted {
            // Parse just the metadata (unencrypted portion)
            envs.push(EnvironmentInfo {
                id: format!("env_{}", name.replace(".env.enc.jsonc", "")),
                name: name.replace(".env.enc.jsonc", ""),
                description: Some("Encrypted environment".into()),
                inherits: None,
                variables: vec![],
                is_encrypted: true,
            });
            continue;
        }

        match loader.load_environment(path_str.as_ref()) {
            Ok(env) => {
                let variables = env
                    .variables
                    .iter()
                    .map(|(key, var)| VariableInfo {
                        key: key.clone(),
                        // SECURITY: Mask secret values before IPC
                        value: if var.secret {
                            SECRET_MASK.to_string()
                        } else {
                            var.value.to_string()
                        },
                        is_secret: var.secret,
                        description: var.description.clone(),
                    })
                    .collect();

                envs.push(EnvironmentInfo {
                    id: env.id,
                    name: env.name.clone(),
                    description: env.description.clone(),
                    inherits: env.inherits.clone(),
                    variables,
                    is_encrypted: false,
                });
            }
            Err(e) => {
                tracing::warn!("Failed to load environment {}: {}", name, e);
            }
        }
    }

    // Sort by name for stable UI order
    envs.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(envs)
}

/// Sets the active environment for request execution.
#[tauri::command]
pub async fn set_active_environment(
    name: Option<String>,
    state: State<'_, AppState>,
) -> IpcResult<()> {
    info!("Active environment set to: {:?}", name);
    *state.active_environment.write().await = name;
    Ok(())
}

/// Returns the currently active environment name.
#[tauri::command]
pub async fn get_active_environment(
    state: State<'_, AppState>,
) -> IpcResult<Option<String>> {
    Ok(state.active_environment.read().await.clone())
}

/// DTO for creating/updating an environment from the frontend.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveEnvironmentDto {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub inherits: Option<String>,
    pub variables: Vec<SaveVariableDto>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveVariableDto {
    pub key: String,
    pub value: String,
    pub secret: bool,
    pub description: Option<String>,
}

/// Saves (creates or updates) an environment.
#[tauri::command]
pub async fn save_environment(
    env_dto: SaveEnvironmentDto,
    state: State<'_, AppState>,
) -> IpcResult<String> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;

    let id = env_dto.id.unwrap_or_else(|| apiclient_core::id::generate_environment_id());

    let mut variables = std::collections::BTreeMap::new();
    for var in &env_dto.variables {
        if var.key.trim().is_empty() { continue; }
        variables.insert(
            var.key.trim().to_string(),
            EnvironmentVariable {
                value: serde_json::Value::String(var.value.clone()),
                secret: var.secret,
                description: var.description.clone(),
            },
        );
    }

    let env = Environment {
        format_version: 1,
        id: id.clone(),
        name: env_dto.name,
        description: env_dto.description,
        inherits: env_dto.inherits,
        variables,
        encryption: None,
        variables_encrypted: None,
    };

    let writer = CollectionWriter::new(&root);
    let path = writer.write_environment(&env)?;
    info!("Saved environment '{}' to {}", env.name, path.display());

    Ok(path.display().to_string())
}

/// Deletes an environment file.
#[tauri::command]
pub async fn delete_environment(
    env_name: String,
    state: State<'_, AppState>,
) -> IpcResult<()> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;

    let env_dir = root.join("environments");

    // Find the file matching this environment name
    let entries = std::fs::read_dir(&env_dir)
        .map_err(|e| IpcError::internal(format!("Failed to read environments: {}", e)))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if fname.ends_with(".env.jsonc") || fname.ends_with(".env.enc.jsonc") {
            // Check if this is the right environment
            let loader = CollectionLoader::new(&root);
            if let Ok(env) = loader.load_environment(
                path.strip_prefix(&root).unwrap().to_string_lossy().as_ref()
            ) {
                if env.name == env_name {
                    std::fs::remove_file(&path)
                        .map_err(|e| IpcError::internal(format!("Failed to delete: {}", e)))?;
                    info!("Deleted environment: {}", env_name);
                    return Ok(());
                }
            }
        }
    }

    Err(IpcError::not_found("environment", &env_name))
}
