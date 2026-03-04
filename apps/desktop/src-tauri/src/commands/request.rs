//! Request execution IPC commands.
//!
//! Critical architecture invariant:
//! - Secrets are resolved in Rust and NEVER sent to the WebView
//! - Execution receipts have secrets REDACTED before IPC transport
//! - All execution is async on Tokio thread pool (UI never blocks)

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tauri::State;
use tracing::info;

use apiclient_core::models::assertion::AssertionResult;
use apiclient_core::models::environment::{
    Environment, ResolvedEnvironment, ResolvedVariable, VariableSource,
};
use apiclient_core::models::grpc::GrpcRequest;
use apiclient_core::models::request::Request;
use apiclient_execution::pipeline::ExecutionPipeline;
use apiclient_execution::rest::HttpClientConfig;
use apiclient_git::adapter::GitRepository;
use apiclient_policy::PolicyEvaluator;
use apiclient_storage::loader::CollectionLoader;
use apiclient_storage::writer::CollectionWriter;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

/// Execution result returned to the frontend.
/// Note: secrets are REDACTED — this is safe to cross IPC.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    pub elapsed_ms: u64,
    pub body_size_bytes: usize,
    pub assertions: Vec<AssertionResultDto>,
    pub all_passed: bool,
    pub receipt_hash: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssertionResultDto {
    pub description: String,
    pub passed: bool,
    pub actual_value: Option<String>,
    pub error: Option<String>,
}

impl From<&AssertionResult> for AssertionResultDto {
    fn from(r: &AssertionResult) -> Self {
        Self {
            description: r.description.clone(),
            passed: r.passed,
            actual_value: r.actual_value.clone(),
            error: r.error.clone(),
        }
    }
}

/// Loads a request definition from disk. Returns the raw request model.
#[tauri::command]
pub async fn load_request(
    path: String,
    state: State<'_, AppState>,
) -> IpcResult<Request> {
    let root = state.require_collection_root().await.map_err(|e| IpcError::internal(e))?;
    let loader = CollectionLoader::new(&root);
    let full_path = root.join(&path);
    // Path -> &str dönüşümü
    let request = loader.load_request(full_path.to_string_lossy().as_ref())?;
    Ok(request)
}

/// Loads a gRPC request definition from disk.
#[tauri::command]
pub async fn load_grpc_request(
    path: String,
    state: State<'_, AppState>,
) -> IpcResult<GrpcRequest> {
    let root = state.require_collection_root().await.map_err(|e| IpcError::internal(e))?;
    let loader = CollectionLoader::new(&root);
    let full_path = root.join(&path);
    // Path -> &str dönüşümü
    let request = loader.load_grpc_request(full_path.to_string_lossy().as_ref())?;
    Ok(request)
}

/// Saves a request definition to disk (canonical serialization).
#[tauri::command]
pub async fn save_request(
    folder: String,
    request: Request,
    state: State<'_, AppState>,
) -> IpcResult<String> {
    let root = state.require_collection_root().await.map_err(|e| IpcError::internal(e))?;
    let writer = CollectionWriter::new(&root);
    let path = writer.write_request(&folder, &request)?;
    Ok(path.display().to_string())
}

/// Deletes a request file from disk.
#[tauri::command]
pub async fn delete_request(
    request_path: String,
    state: State<'_, AppState>,
) -> IpcResult<()> {
    let root = state.require_collection_root().await.map_err(|e| IpcError::internal(e))?;
    let full_path = root.join(&request_path);
    if !full_path.exists() {
        return Err(IpcError::not_found("request", &request_path));
    }
    std::fs::remove_file(&full_path)
        .map_err(|e| IpcError::internal(format!("Failed to delete: {}", e)))?;
    info!("Deleted request: {}", request_path);
    Ok(())
}

/// Executes a REST request through the full pipeline.
///
/// Pipeline (per architecture.md):
/// 1. Resolve environment → substitute {{variables}}
/// 2. Policy check → block/warn/allow
/// 3. Pre-request script (Phase 2)
/// 4. Send HTTP request via reqwest
/// 5. Post-response script (Phase 2)
/// 6. Run assertions
/// 7. Generate execution receipt (SHA-256 hash)
///
/// SECRETS: Resolved in Rust. Receipt has secrets redacted. WebView NEVER sees raw secrets.
#[tauri::command]
pub async fn execute_request(
    request_path: String,
    environment_name: Option<String>,
    state: State<'_, AppState>,
) -> IpcResult<ExecutionResponse> {
    let root = state.require_collection_root().await.map_err(|e| IpcError::internal(e))?;
    let loader = CollectionLoader::new(&root);

    // Load request
    let full_path = root.join(&request_path);
    let request = loader.load_request(full_path.to_string_lossy().as_ref())?;
    info!("Executing request '{}' ({})", request.name, request.method);

    // Resolve environment
    let env_name = match environment_name {
        Some(name) => Some(name),
        None => state.active_environment.read().await.clone(),
    };

    let resolved_env = resolve_environment(&loader, env_name.as_deref())?;

    // Build pipeline
    let http_config = state.http_config.read().await.clone();
    let mut pipeline = ExecutionPipeline::new(http_config);

    // Load policies
    let policies_dir = root.join("policies");
    if policies_dir.exists() {
        let mut evaluator = PolicyEvaluator::new();
        if let Ok(entries) = std::fs::read_dir(&policies_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("jsonc") {
                    // Path -> &str dönüşümü
                    if let Ok(policy) = loader.load_policy(path.to_string_lossy().as_ref()) {
                        evaluator.add_policy(policy);
                    }
                }
            }
        }
        pipeline = pipeline.with_policy_evaluator(evaluator);
    }

    // Git context
    let git = state.git.read().await;
    if let Some(ref git_adapter) = *git {
        use apiclient_git::adapter::GitRepository;
        let branch = git_adapter.current_branch().ok();
        let commit = git_adapter.head_commit_short().ok();
        pipeline = pipeline.with_git_context(branch, commit);
    }

    // Execute
    let result = pipeline
        .execute_rest(&request, &resolved_env)
        .await
        .map_err(IpcError::from)?;

    Ok(ExecutionResponse {
        status: result.response.status,
        status_text: result.response.status_text.clone(),
        headers: result.response.headers.clone(),
        body: result.response.body_text.clone(),
        elapsed_ms: result.response.elapsed_ms,
        body_size_bytes: result.response.body.len(),
        assertions: result.assertions.iter().map(AssertionResultDto::from).collect(),
        all_passed: result.all_passed,
        receipt_hash: result.receipt.hash.clone(),
    })
}

/// Resolves an environment chain: .local → named env → _base.
pub(crate) fn resolve_environment(
    loader: &CollectionLoader,
    env_name: Option<&str>,
) -> IpcResult<ResolvedEnvironment> {
    let mut variables = BTreeMap::new();

    // Layer 1: _base
    let base_path = loader.root().join("environments/_base.env.jsonc");
    if base_path.exists() {
        if let Ok(base) = loader.load_environment(base_path.to_string_lossy().as_ref()) {
            for (key, var) in &base.variables {
                variables.insert(
                    key.clone(),
                    ResolvedVariable {
                        value: var.value.as_str().map(|s| s.to_string()).unwrap_or_else(|| var.value.to_string()),
                        secret: var.secret,
                        source: VariableSource::Base,
                    },
                );
            }
        }
    }

    // Layer 2: Named environment
    let env_display_name: String;
    if let Some(name) = env_name {
		env_display_name = name.to_string();
        let env_path = loader.root().join(format!("environments/{}.env.jsonc", name));
        if env_path.exists() {
            let env = loader.load_environment(env_path.to_string_lossy().as_ref())?;
            for (key, var) in &env.variables {
                variables.insert(
                    key.clone(),
                    ResolvedVariable {
                        value: var.value.as_str().map(|s| s.to_string()).unwrap_or_else(|| var.value.to_string()),
                        secret: var.secret,
                        source: VariableSource::Environment(env_display_name.clone()),
                    },
                );
            }
        }
    } else {
        env_display_name = "_base".to_string();
    }

    // Layer 3: .local
    let local_path = loader.root().join(".local/overrides.env.jsonc");
    if local_path.exists() {
        if let Ok(local) = loader.load_environment(local_path.to_string_lossy().as_ref()) {
            for (key, var) in &local.variables {
                variables.insert(
                    key.clone(),
                    ResolvedVariable {
                        value: var.value.as_str().map(|s| s.to_string()).unwrap_or_else(|| var.value.to_string()),
                        secret: var.secret,
                        source: VariableSource::LocalOverride,
                    },
                );
            }
        }
    }

    Ok(ResolvedEnvironment {
        name: env_display_name,
        variables,
    })
}
