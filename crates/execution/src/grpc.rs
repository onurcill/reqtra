//! gRPC execution engine.
//!
//! Supports unary calls via dynamic message serialization (prost-reflect).
//! Proto files are compiled by proto_inspect using protox — no external
//! protoc binary needed.
//!
//! Uses a raw bytes codec to bypass tonic's type-level codec system,
//! since we're working with dynamically-typed protobuf messages.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use prost::Message;
use prost::bytes::{Buf, BufMut, Bytes, BytesMut};
use prost_reflect::{DynamicMessage, MessageDescriptor};
use sha2::{Digest, Sha256};
use tonic::codec::{Codec, DecodeBuf, Decoder, EncodeBuf, Encoder};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::metadata::{MetadataKey, MetadataValue};
use tracing::{debug, info};

use crate::error::{ExecutionError, ExecutionResult};
use crate::proto_inspect;

/// Configuration for a gRPC call.
#[derive(Debug, Clone)]
pub struct GrpcClientConfig {
    pub deadline_ms: u64,
    pub tls_enabled: bool,
    pub tls_skip_verify: bool,
    pub ca_cert_path: Option<String>,
}

impl Default for GrpcClientConfig {
    fn default() -> Self {
        Self {
            deadline_ms: 10_000,
            tls_enabled: true,
            tls_skip_verify: false,
            ca_cert_path: None,
        }
    }
}

/// A fully resolved gRPC request ready to be sent.
#[derive(Debug, Clone)]
pub struct ResolvedGrpcRequest {
    pub service: String,
    pub method: String,
    pub target: String,
    pub payload_json: serde_json::Value,
    pub metadata: BTreeMap<String, String>,
}

/// The response from a gRPC call.
#[derive(Debug, Clone)]
pub struct GrpcResponse {
    pub status_code: String,
    pub response_json: serde_json::Value,
    pub response_metadata: BTreeMap<String, String>,
    pub elapsed_ms: u64,
    pub body_size_bytes: usize,
    pub body_hash: String,
}

// ─── Raw Bytes Codec ─────────────────────────────────────────

/// A codec that passes raw bytes through without any encoding/decoding.
/// This lets us handle protobuf serialization ourselves via prost-reflect.
#[derive(Debug, Clone)]
struct RawBytesCodec;

impl Codec for RawBytesCodec {
    type Encode = Vec<u8>;
    type Decode = Vec<u8>;
    type Encoder = RawBytesEncoder;
    type Decoder = RawBytesDecoder;

    fn encoder(&mut self) -> Self::Encoder { RawBytesEncoder }
    fn decoder(&mut self) -> Self::Decoder { RawBytesDecoder }
}

#[derive(Debug, Clone)]
struct RawBytesEncoder;

impl Encoder for RawBytesEncoder {
    type Item = Vec<u8>;
    type Error = tonic::Status;

    fn encode(&mut self, item: Self::Item, dst: &mut EncodeBuf<'_>) -> Result<(), Self::Error> {
        dst.put_slice(&item);
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct RawBytesDecoder;

impl Decoder for RawBytesDecoder {
    type Item = Vec<u8>;
    type Error = tonic::Status;

    fn decode(&mut self, src: &mut DecodeBuf<'_>) -> Result<Option<Self::Item>, Self::Error> {
        let remaining = src.remaining();
        if remaining == 0 {
            return Ok(Some(Vec::new()));
        }
        let mut buf = vec![0u8; remaining];
        src.copy_to_slice(&mut buf);
        Ok(Some(buf))
    }
}

// ─── Execution ───────────────────────────────────────────────

/// Executes a unary gRPC call using dynamic message serialization.
///
/// Pipeline:
/// 1. Compile .proto → DescriptorPool
/// 2. Resolve service/method → input/output descriptors
/// 3. Build DynamicMessage from JSON payload
/// 4. Connect via tonic Channel (with TLS if configured)
/// 5. Send unary request with RawBytesCodec
/// 6. Decode response → JSON
/// 7. Compute receipt hash
pub async fn execute_grpc_unary(
    request: &ResolvedGrpcRequest,
    config: &GrpcClientConfig,
    proto_path: &Path,
    include_dirs: &[std::path::PathBuf],
) -> ExecutionResult<GrpcResponse> {
    // 1. Compile proto
    let pool = proto_inspect::compile_proto(proto_path, include_dirs)?;

    // 2. Resolve descriptors
    let (input_desc, output_desc) =
        proto_inspect::resolve_method_descriptors(&pool, &request.service, &request.method)?;

    // 3. Build dynamic message from JSON
    let input_message = build_dynamic_message(&request.payload_json, &input_desc)?;
    let encoded = input_message.encode_to_vec();

    // 4. Build channel
    let scheme = if config.tls_enabled { "https" } else { "http" };
    let uri = format!("{}://{}", scheme, request.target);

    let mut endpoint = Endpoint::from_shared(uri.clone())
        .map_err(|e| ExecutionError::Internal(format!("Invalid endpoint: {}", e)))?
        .timeout(Duration::from_millis(config.deadline_ms));

    if config.tls_enabled {
        let mut tls = ClientTlsConfig::new();
        if let Some(ca_path) = &config.ca_cert_path {
            let ca_pem = std::fs::read_to_string(ca_path)
                .map_err(|e| ExecutionError::Tls(format!("Cannot read CA cert: {}", e)))?;
            let ca = tonic::transport::Certificate::from_pem(ca_pem);
            tls = tls.ca_certificate(ca);
        }
        endpoint = endpoint
            .tls_config(tls)
            .map_err(|e| ExecutionError::Tls(e.to_string()))?;
    }

    let channel = endpoint
        .connect()
        .await
        .map_err(|e| ExecutionError::Grpc {
            status: "UNAVAILABLE".into(),
            message: format!("Failed to connect to {}: {}", uri, e),
        })?;

    // 5. Build gRPC path and request
    let path = format!("/{}/{}", request.service, request.method);
    let path_obj = http::uri::PathAndQuery::try_from(path.as_str())
        .map_err(|e| ExecutionError::Internal(format!("Invalid gRPC path: {}", e)))?;

    let mut grpc_request = tonic::Request::new(encoded);
    for (key, value) in &request.metadata {
        if let (Ok(k), Ok(v)) = (key.parse::<MetadataKey<_>>(), value.parse::<MetadataValue<_>>())
        {
            grpc_request.metadata_mut().insert(k, v);
        }
    }

    info!("Executing gRPC {}", path);
    let start = Instant::now();

    // Send via raw bytes codec
    let mut client = tonic::client::Grpc::new(channel);
    client
        .ready()
        .await
        .map_err(|e| ExecutionError::Grpc {
            status: "UNAVAILABLE".into(),
            message: e.to_string(),
        })?;

    let response = client
        .unary(grpc_request, path_obj, RawBytesCodec)
        .await
        .map_err(|e| ExecutionError::Grpc {
            status: e.code().to_string(),
            message: e.message().to_string(),
        })?;

    let elapsed = start.elapsed();

    // 6. Decode response
    let response_bytes = response.into_inner();
    let body_size = response_bytes.len();

    let response_message = DynamicMessage::decode(output_desc.clone(), &response_bytes[..])
        .map_err(|e| ExecutionError::Grpc {
            status: "INTERNAL".into(),
            message: format!("Failed to decode response: {}", e),
        })?;

    let response_json = serde_json::to_value(&response_message)
        .map_err(|e| ExecutionError::Internal(e.to_string()))?;

    // 7. Body hash
    let mut hasher = Sha256::new();
    hasher.update(&response_bytes);
    let body_hash = format!("sha256:{}", hex::encode(hasher.finalize()));

    debug!("gRPC response: {} bytes, {}ms", body_size, elapsed.as_millis());

    Ok(GrpcResponse {
        status_code: "OK".into(),
        response_json,
        response_metadata: BTreeMap::new(), // TODO: extract from tonic Response metadata
        elapsed_ms: elapsed.as_millis() as u64,
        body_size_bytes: body_size,
        body_hash,
    })
}

/// Builds a DynamicMessage from a JSON value using prost-reflect's serde support.
fn build_dynamic_message(
    json: &serde_json::Value,
    descriptor: &MessageDescriptor,
) -> ExecutionResult<DynamicMessage> {
    DynamicMessage::deserialize(descriptor.clone(), json)
        .map_err(|e| ExecutionError::Internal(format!(
            "Failed to build protobuf message '{}' from JSON: {}",
            descriptor.full_name(),
            e
        )))
}
