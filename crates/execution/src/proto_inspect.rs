//! Proto introspection engine.
//!
//! Compiles .proto files using protox, then extracts:
//! - Service names and their methods
//! - Input/output message schemas
//! - JSON payload skeletons with default values
//!
//! This powers the gRPC UI's auto-discovery: pick a proto file →
//! services populate → pick a service → methods populate →
//! pick a method → payload skeleton fills in.

use std::path::{Path, PathBuf};

use prost::Message;
use prost_reflect::{DescriptorPool, FieldDescriptor, Kind, MessageDescriptor};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::error::{ExecutionError, ExecutionResult};

/// Describes a single gRPC service found in a proto file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtoService {
    /// Fully qualified service name (e.g., "payment.v1.PaymentService").
    pub full_name: String,
    /// Short name (e.g., "PaymentService").
    pub name: String,
    /// Methods in this service.
    pub methods: Vec<ProtoMethod>,
}

/// Describes a single RPC method.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtoMethod {
    /// Method name (e.g., "CreatePayment").
    pub name: String,
    /// Input message type name.
    pub input_type: String,
    /// Output message type name.
    pub output_type: String,
    /// Client streaming?
    pub client_streaming: bool,
    /// Server streaming?
    pub server_streaming: bool,
    /// JSON skeleton for the input message.
    pub input_skeleton: serde_json::Value,
    /// Human-readable call type.
    pub call_type: String,
}

/// Describes a message field for the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtoField {
    pub name: String,
    pub field_type: String,
    pub repeated: bool,
    pub optional: bool,
    pub description: Option<String>,
}

/// Result of introspecting a .proto file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtoIntrospection {
    /// Proto file path (relative).
    pub proto_file: String,
    /// Package name.
    pub package: String,
    /// Services defined in this proto.
    pub services: Vec<ProtoService>,
    /// All message types (for reference).
    pub message_types: Vec<String>,
}

/// Compiles a .proto file and returns introspection data.
///
/// Uses protox for in-memory compilation — no external `protoc` binary needed.
/// Include paths are searched for imports (google/protobuf/*, etc.).
pub fn introspect_proto(
    proto_path: &Path,
    include_dirs: &[PathBuf],
) -> ExecutionResult<ProtoIntrospection> {
    info!("Introspecting proto: {}", proto_path.display());

    let pool = compile_proto(proto_path, include_dirs)?;

    let mut services = Vec::new();
    let mut message_types = Vec::new();

    // Collect all services
    for service in pool.services() {
        let mut methods = Vec::new();
        for method in service.methods() {
            let input_desc = method.input();
            let output_desc = method.output();

            let client_streaming = method.is_client_streaming();
            let server_streaming = method.is_server_streaming();

            let call_type = match (client_streaming, server_streaming) {
                (false, false) => "unary",
                (false, true) => "server_streaming",
                (true, false) => "client_streaming",
                (true, true) => "bidi_streaming",
            };

            methods.push(ProtoMethod {
                name: method.name().to_string(),
                input_type: input_desc.full_name().to_string(),
                output_type: output_desc.full_name().to_string(),
                client_streaming,
                server_streaming,
                input_skeleton: generate_skeleton(&input_desc, 0),
                call_type: call_type.to_string(),
            });
        }

        services.push(ProtoService {
            full_name: service.full_name().to_string(),
            name: service.name().to_string(),
            methods,
        });
    }

    // Collect all message types
    for msg in pool.all_messages() {
        message_types.push(msg.full_name().to_string());
    }

    // Extract package from the first service or message
    let package = services
        .first()
        .map(|s| {
            s.full_name
                .rsplit_once('.')
                .map(|(pkg, _)| pkg.to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();

    Ok(ProtoIntrospection {
        proto_file: proto_path.display().to_string(),
        package,
        services,
        message_types,
    })
}

/// Compiles a .proto file into a DescriptorPool using protox.
pub fn compile_proto(
    proto_path: &Path,
    include_dirs: &[PathBuf],
) -> ExecutionResult<DescriptorPool> {
    // protox::compile takes files and include dirs
    let fds = protox::compile(
        [proto_path],
        include_dirs.iter().map(|p| p.as_path()),
    )
    .map_err(|e| ExecutionError::ProtoFile(format!("Proto compilation failed: {}", e)))?;

    let bytes = fds.encode_to_vec();

    let pool = DescriptorPool::decode(bytes.as_slice())
        .map_err(|e| ExecutionError::ProtoFile(format!("Failed to build descriptor pool: {}", e)))?;

    debug!(
        "Compiled proto: {} services, {} messages",
        pool.services().count(),
        pool.all_messages().count()
    );

    Ok(pool)
}

/// Generates a JSON skeleton for a protobuf message with sensible default values.
///
/// This fills in the payload editor so the user sees the structure immediately:
/// ```json
/// {
///   "amount": 0,
///   "currency": "",
///   "customer": {
///     "id": "",
///     "name": ""
///   },
///   "items": []
/// }
/// ```
fn generate_skeleton(descriptor: &MessageDescriptor, depth: usize) -> serde_json::Value {
    // Prevent infinite recursion for self-referencing messages
    if depth > 5 {
        return serde_json::Value::Object(serde_json::Map::new());
    }

    let mut map = serde_json::Map::new();

    for field in descriptor.fields() {
        let value = if field.is_list() {
            // Repeated field → empty array
            serde_json::Value::Array(vec![])
        } else if field.is_map() {
            // Map field → empty object
            serde_json::Value::Object(serde_json::Map::new())
        } else {
            field_default_value(&field, depth)
        };

        map.insert(field.name().to_string(), value);
    }

    serde_json::Value::Object(map)
}

/// Returns a sensible default value for a protobuf field.
fn field_default_value(field: &FieldDescriptor, depth: usize) -> serde_json::Value {
    match field.kind() {
        Kind::String => serde_json::Value::String(String::new()),
        Kind::Bytes => serde_json::Value::String(String::new()),
        Kind::Bool => serde_json::Value::Bool(false),
        Kind::Float | Kind::Double => serde_json::json!(0.0),
        Kind::Int32 | Kind::Sint32 | Kind::Sfixed32 => serde_json::json!(0),
        Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 => serde_json::json!(0),
        Kind::Uint32 | Kind::Fixed32 => serde_json::json!(0),
        Kind::Uint64 | Kind::Fixed64 => serde_json::json!(0),
        Kind::Enum(enum_desc) => {
            // Use first enum value name
            enum_desc
                .values()
                .next()
                .map(|v| serde_json::Value::String(v.name().to_string()))
                .unwrap_or(serde_json::json!(0))
        }
        Kind::Message(msg_desc) => {
            // Well-known types get special handling
            let full_name = msg_desc.full_name();
            match full_name {
                "google.protobuf.Timestamp" => {
                    serde_json::Value::String("2025-01-01T00:00:00Z".into())
                }
                "google.protobuf.Duration" => serde_json::Value::String("0s".into()),
                "google.protobuf.StringValue" => serde_json::Value::String(String::new()),
                "google.protobuf.Int32Value"
                | "google.protobuf.Int64Value"
                | "google.protobuf.UInt32Value"
                | "google.protobuf.UInt64Value" => serde_json::json!(0),
                "google.protobuf.BoolValue" => serde_json::Value::Bool(false),
                "google.protobuf.FloatValue" | "google.protobuf.DoubleValue" => {
                    serde_json::json!(0.0)
                }
                "google.protobuf.Struct" => {
                    serde_json::Value::Object(serde_json::Map::new())
                }
                "google.protobuf.Value" => serde_json::Value::Null,
                "google.protobuf.ListValue" => serde_json::Value::Array(vec![]),
                _ => generate_skeleton(&msg_desc, depth + 1),
            }
        }
    }
}

/// Scans a directory tree for .proto files.
pub fn find_proto_files(root: &Path) -> Vec<PathBuf> {
    let mut protos = Vec::new();
    scan_protos_recursive(root, &mut protos);
    protos.sort();
    protos
}

fn scan_protos_recursive(dir: &Path, results: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_protos_recursive(&path, results);
        } else if path.extension().and_then(|e| e.to_str()) == Some("proto") {
            results.push(path);
        }
    }
}

/// Resolves method descriptor from a compiled pool.
/// Returns (input_descriptor, output_descriptor) for building dynamic messages.
pub fn resolve_method_descriptors(
    pool: &DescriptorPool,
    service_full_name: &str,
    method_name: &str,
) -> ExecutionResult<(MessageDescriptor, MessageDescriptor)> {
    let service = pool
        .services()
        .find(|s| s.full_name() == service_full_name)
        .ok_or_else(|| {
            ExecutionError::ProtoFile(format!("Service not found: {}", service_full_name))
        })?;

    let method = service
        .methods()
        .find(|m| m.name() == method_name)
        .ok_or_else(|| {
            ExecutionError::ProtoFile(format!(
                "Method not found: {}.{}",
                service_full_name, method_name
            ))
        })?;

    Ok((method.input(), method.output()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_proto_files() {
        let dir = std::env::temp_dir().join("apiclient_test_proto");
        let proto_dir = dir.join("schemas/proto");
        std::fs::create_dir_all(&proto_dir).unwrap();
        std::fs::write(proto_dir.join("service.proto"), "syntax = \"proto3\";").unwrap();
        std::fs::write(proto_dir.join("common.proto"), "syntax = \"proto3\";").unwrap();

        let files = find_proto_files(&dir);
        assert_eq!(files.len(), 2);

        std::fs::remove_dir_all(&dir).ok();
    }
}
