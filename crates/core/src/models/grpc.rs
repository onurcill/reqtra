use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id;
use crate::models::assertion::Assertion;

/// gRPC call types.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GrpcCallType {
    Unary,
    ServerStreaming,
    ClientStreaming,
    BidiStreaming,
}

/// TLS configuration for gRPC connections.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GrpcTlsConfig {
    pub enabled: bool,
    #[serde(default)]
    pub skip_verify: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_cert: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_cert: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_key: Option<String>,
}

impl Default for GrpcTlsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            skip_verify: false,
            ca_cert: None,
            client_cert: None,
            client_key: None,
        }
    }
}

/// A single gRPC request definition.
///
/// Stored as one file per request: `{name}.grpc.jsonc`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GrpcRequest {
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    pub id: String,
    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Fully qualified service name (e.g., "order.v1.OrderService").
    pub service: String,

    /// RPC method name (e.g., "CreateOrder").
    pub method: String,

    /// Path to .proto file relative to collection root.
    pub proto_file: String,

    /// Target address with port (e.g., "{{grpc_host}}:{{grpc_port}}").
    pub target: String,

    /// gRPC call type.
    #[serde(default = "default_call_type", rename = "type")]
    pub call_type: GrpcCallType,

    /// JSON payload that maps to the Protobuf input message.
    #[serde(default = "default_payload")]
    pub payload: serde_json::Value,

    /// gRPC metadata (equivalent to HTTP headers).
    /// BTreeMap for deterministic ordering.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,

    /// Deadline in milliseconds.
    #[serde(default = "default_deadline")]
    pub deadline_ms: u64,

    /// TLS configuration.
    #[serde(default)]
    pub tls: GrpcTlsConfig,

    /// Assertions to evaluate against the response.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assertions: Vec<Assertion>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

fn default_format_version() -> u32 {
    1
}
fn default_call_type() -> GrpcCallType {
    GrpcCallType::Unary
}
fn default_payload() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}
fn default_deadline() -> u64 {
    10_000
}

impl GrpcRequest {
    pub fn new(
        name: impl Into<String>,
        service: impl Into<String>,
        method: impl Into<String>,
        proto_file: impl Into<String>,
        target: impl Into<String>,
    ) -> Self {
        Self {
            format_version: 1,
            id: id::generate_grpc_id(),
            name: name.into(),
            description: None,
            service: service.into(),
            method: method.into(),
            proto_file: proto_file.into(),
            target: target.into(),
            call_type: GrpcCallType::Unary,
            payload: serde_json::json!({}),
            metadata: BTreeMap::new(),
            deadline_ms: 10_000,
            tls: GrpcTlsConfig::default(),
            assertions: Vec::new(),
            tags: Vec::new(),
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "name".into(),
                message: "gRPC request name cannot be empty".into(),
            });
        }
        if self.service.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "service".into(),
                message: "Service name cannot be empty".into(),
            });
        }
        if self.method.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "method".into(),
                message: "Method name cannot be empty".into(),
            });
        }
        if self.proto_file.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "proto_file".into(),
                message: "Proto file path cannot be empty".into(),
            });
        }
        if self.target.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "target".into(),
                message: "Target address cannot be empty".into(),
            });
        }
        if !id::validate_id(&self.id, "grpc_") {
            return Err(CoreError::InvalidId(self.id.clone()));
        }
        Ok(())
    }

    pub fn filename(&self) -> String {
        let slug = self
            .name
            .to_lowercase()
            .replace(|c: char| !c.is_alphanumeric() && c != '-', "-")
            .trim_matches('-')
            .to_string();
        let re = regex::Regex::new(r"-+").unwrap();
        let slug = re.replace_all(&slug, "-");
        format!("{}.grpc.jsonc", slug)
    }
}
