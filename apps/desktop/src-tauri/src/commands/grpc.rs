//! gRPC-specific IPC commands.
//!
//! Proto introspection: load .proto → list services → list methods → skeleton.
//! Execution: compile proto → resolve vars → connect → send → decode response.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;
use tauri::State;
use tracing::info;

use apiclient_core::models::environment::ResolvedEnvironment;
use apiclient_core::models::grpc::GrpcRequest;
use apiclient_execution::grpc::{GrpcClientConfig, ResolvedGrpcRequest};
use apiclient_execution::proto_inspect;
use apiclient_storage::loader::CollectionLoader;

use crate::error::{IpcError, IpcResult};
use crate::state::AppState;

// ─── Proto Introspection ────────────────────────────────────────

/// A proto file entry for the file picker.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtoFileEntry {
    /// Relative path from collection root (e.g., "schemas/proto/payment.proto").
    pub path: String,
    /// File name only (e.g., "payment.proto").
    pub name: String,
}

/// Lists all .proto files in the collection's schemas/ directory.
#[tauri::command]
pub async fn list_proto_files(
    state: State<'_, AppState>,
) -> IpcResult<Vec<ProtoFileEntry>> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;

    let schemas_dir = root.join("schemas");
    if !schemas_dir.exists() {
        return Ok(vec![]);
    }

    let protos = proto_inspect::find_proto_files(&schemas_dir);

    let entries = protos
        .into_iter()
        .filter_map(|p| {
            let relative = p.strip_prefix(&root).ok()?.to_string_lossy().to_string();
            let name = p.file_name()?.to_string_lossy().to_string();
            Some(ProtoFileEntry {
                path: relative.replace('\\', "/"),
                name,
            })
        })
        .collect();

    Ok(entries)
}

/// Introspection result sent to frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntrospectionResult {
    pub proto_file: String,
    pub package: String,
    pub services: Vec<ServiceDto>,
    pub message_types: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceDto {
    pub full_name: String,
    pub name: String,
    pub methods: Vec<MethodDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MethodDto {
    pub name: String,
    pub input_type: String,
    pub output_type: String,
    pub client_streaming: bool,
    pub server_streaming: bool,
    pub input_skeleton: serde_json::Value,
    pub call_type: String,
}

/// Compiles and introspects a .proto file.
/// Returns services, methods, and JSON skeletons for each method's input.
#[tauri::command]
pub async fn introspect_proto_file(
    proto_path: String,
    state: State<'_, AppState>,
) -> IpcResult<IntrospectionResult> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;

    let full_proto_path = root.join(&proto_path);
    if !full_proto_path.exists() {
        return Err(IpcError::not_found("proto file", &proto_path));
    }

    // Include dirs: the proto file's parent dir + schemas/ root
    let include_dirs = build_include_dirs(&root, &full_proto_path);

    let result = tokio::task::spawn_blocking(move || {
        proto_inspect::introspect_proto(&full_proto_path, &include_dirs)
    })
    .await
    .map_err(|e| IpcError::internal(format!("Task failed: {}", e)))?
    .map_err(IpcError::from)?;

    Ok(IntrospectionResult {
        proto_file: result.proto_file,
        package: result.package,
        services: result
            .services
            .into_iter()
            .map(|s| ServiceDto {
                full_name: s.full_name,
                name: s.name,
                methods: s
                    .methods
                    .into_iter()
                    .map(|m| MethodDto {
                        name: m.name,
                        input_type: m.input_type,
                        output_type: m.output_type,
                        client_streaming: m.client_streaming,
                        server_streaming: m.server_streaming,
                        input_skeleton: m.input_skeleton,
                        call_type: m.call_type,
                    })
                    .collect(),
            })
            .collect(),
        message_types: result.message_types,
    })
}

// ─── gRPC Execution ─────────────────────────────────────────────

/// gRPC execution response sent to frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrpcExecutionResponse {
    pub status: String,
    pub status_message: String,
    pub response_json: Option<String>,
    pub response_metadata: BTreeMap<String, String>,
    pub elapsed_ms: u64,
    pub body_size_bytes: usize,
    pub receipt_hash: String,
    pub resolved_target: String,
    pub resolved_service: String,
    pub resolved_method: String,
    pub payload_sent: String,
}

/// Executes a gRPC request through the full pipeline.
///
/// Pipeline:
/// 1. Load request definition
/// 2. Resolve environment variables in target/metadata
/// 3. Compile .proto file
/// 4. Build dynamic message from JSON payload
/// 5. Send via tonic
/// 6. Decode response, compute receipt hash
#[tauri::command]
pub async fn execute_grpc_request(
    request_path: String,
    environment_name: Option<String>,
    state: State<'_, AppState>,
) -> IpcResult<GrpcExecutionResponse> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;
    let loader = CollectionLoader::new(&root);

    // Load request
    let full_path = root.join(&request_path);
    let request = loader.load_grpc_request(full_path.to_string_lossy().as_ref())?;
    info!(
        "Executing gRPC '{}' {}/{}",
        request.name, request.service, request.method
    );

    // Resolve environment
    let env_name = match environment_name {
        Some(name) => Some(name),
        None => state.active_environment.read().await.clone(),
    };
    let resolved_env = super::request::resolve_environment(&loader, env_name.as_deref())?;

    // Variable substitution
    let target = substitute_vars(&request.target, &resolved_env);
    let mut metadata = request.metadata.clone();
    for val in metadata.values_mut() {
        *val = substitute_vars(val, &resolved_env);
    }

    // Substitute variables in payload (string values only)
    let payload = substitute_json_vars(&request.payload, &resolved_env);

    let payload_sent = serde_json::to_string_pretty(&payload).unwrap_or_default();

    // Check proto file exists
    let proto_full_path = root.join(&request.proto_file);
    if !proto_full_path.exists() {
        return Err(IpcError::internal(format!(
            "Proto file not found: {}. Place your .proto files in schemas/proto/",
            request.proto_file
        )));
    }

    let include_dirs = build_include_dirs(&root, &proto_full_path);

    let config = GrpcClientConfig {
        deadline_ms: request.deadline_ms,
        tls_enabled: request.tls.enabled,
        tls_skip_verify: request.tls.skip_verify,
        ca_cert_path: request.tls.ca_cert.clone(),
    };

    let resolved = ResolvedGrpcRequest {
        service: request.service.clone(),
        method: request.method.clone(),
        target: target.clone(),
        payload_json: payload,
        metadata: metadata.clone(),
    };

    let service = request.service.clone();
    let method = request.method.clone();

    // Execute gRPC call (proto compilation + network)
    let result = apiclient_execution::grpc::execute_grpc_unary(
        &resolved,
        &config,
        &proto_full_path,
        &include_dirs,
    )
    .await
    .map_err(IpcError::from)?;

    let response_json_str = serde_json::to_string_pretty(&result.response_json)
        .unwrap_or_else(|_| result.response_json.to_string());

    Ok(GrpcExecutionResponse {
        status: result.status_code,
        status_message: "OK".into(),
        response_json: Some(response_json_str),
        response_metadata: result.response_metadata,
        elapsed_ms: result.elapsed_ms,
        body_size_bytes: result.body_size_bytes,
        receipt_hash: result.body_hash,
        resolved_target: target,
        resolved_service: service,
        resolved_method: method,
        payload_sent,
    })
}

// ─── Helpers ────────────────────────────────────────────────────

fn substitute_vars(input: &str, env: &ResolvedEnvironment) -> String {
    let mut result = input.to_string();
    for (key, var) in &env.variables {
        let placeholder = format!("{{{{{}}}}}", key);
        result = result.replace(&placeholder, &var.value);
    }
    result
}

fn substitute_json_vars(
    value: &serde_json::Value,
    env: &ResolvedEnvironment,
) -> serde_json::Value {
    match value {
        serde_json::Value::String(s) => {
            serde_json::Value::String(substitute_vars(s, env))
        }
        serde_json::Value::Object(map) => {
            let new_map: serde_json::Map<String, serde_json::Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), substitute_json_vars(v, env)))
                .collect();
            serde_json::Value::Object(new_map)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(|v| substitute_json_vars(v, env)).collect())
        }
        other => other.clone(),
    }
}

fn build_include_dirs(root: &std::path::Path, proto_path: &std::path::Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // Proto file's parent directory
    if let Some(parent) = proto_path.parent() {
        dirs.push(parent.to_path_buf());
    }

    // schemas/ root
    let schemas_dir = root.join("schemas");
    if schemas_dir.exists() {
        dirs.push(schemas_dir.clone());
    }

    // schemas/proto/
    let proto_dir = schemas_dir.join("proto");
    if proto_dir.exists() && !dirs.contains(&proto_dir) {
        dirs.push(proto_dir);
    }

    dirs.dedup();
    dirs
}

/// Saves a gRPC request definition to disk.
#[tauri::command]
pub async fn save_grpc_request(
    folder: String,
    request: GrpcRequest,
    state: State<'_, AppState>,
) -> IpcResult<String> {
    let root = state.require_collection_root().await
        .map_err(|e| IpcError::internal(e))?;
    let writer = apiclient_storage::writer::CollectionWriter::new(&root);
    let path = writer.write_grpc_request(&folder, &request)?;
    info!("Saved gRPC request '{}' to {}", request.name, path.display());
    Ok(path.display().to_string())
}
