use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::id;
use crate::models::assertion::AssertionResult;

/// The fully resolved request as it was sent over the wire.
/// Secrets are redacted before storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedRequestRecord {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_size_bytes: Option<u64>,
}

/// Response metadata stored in the receipt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseRecord {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    /// SHA-256 hash of the response body (not the body itself).
    pub body_hash: String,
    pub body_size_bytes: u64,
    pub elapsed_ms: u64,
}

/// Execution context — captures the state of the world when the request was executed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionContext {
    pub executed_at: DateTime<Utc>,
    pub environment: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_commit: Option<String>,
    /// SHA-256(hostname + username) — identifies machine without revealing PII.
    pub machine_id: String,
}

/// Protocol type that was used for execution.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionProtocol {
    Rest,
    Grpc,
}

/// Immutable execution receipt — a content-addressed record of a request execution.
///
/// The `hash` field is a SHA-256 digest of the canonical representation of
/// (request + response + context). This makes receipts tamper-evident and
/// enables deterministic replay comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub id: String,
    pub request_id: String,
    pub request_name: String,
    pub protocol: ExecutionProtocol,

    /// SHA-256 content hash of (request + response + context).
    pub hash: String,

    pub request: ResolvedRequestRecord,
    pub response: ResponseRecord,
    pub context: ExecutionContext,
    pub assertions: Vec<AssertionResult>,

    /// Whether all assertions passed.
    pub all_passed: bool,
}

/// Redaction patterns for secret values in receipts.
const REDACTED: &str = "REDACTED";
const SECRET_HEADER_PATTERNS: &[&str] = &[
    "authorization",
    "x-api-key",
    "x-auth-token",
    "cookie",
    "x-csrf-token",
    "proxy-authorization",
];

impl ExecutionReceipt {
    /// Builds a receipt from execution results.
    ///
    /// This is the canonical constructor. It:
    /// 1. Redacts secret headers
    /// 2. Computes the content hash
    /// 3. Generates a receipt ID
    pub fn build(
        request_id: String,
        request_name: String,
        protocol: ExecutionProtocol,
        request: ResolvedRequestRecord,
        response: ResponseRecord,
        context: ExecutionContext,
        assertions: Vec<AssertionResult>,
        secret_headers: &[String],
    ) -> Self {
        let all_passed = assertions.iter().all(|a| a.passed);

        // Redact known secret headers + user-defined secret headers
        let mut redacted_request = request;
        for (key, value) in redacted_request.headers.iter_mut() {
            let lower = key.to_lowercase();
            if SECRET_HEADER_PATTERNS.iter().any(|p| lower.contains(p))
                || secret_headers.iter().any(|s| lower.contains(&s.to_lowercase()))
            {
                *value = REDACTED.to_string();
            }
        }

        // Compute content hash over the canonical representation
        let hash = Self::compute_hash(&redacted_request, &response, &context);

        Self {
            id: id::generate_receipt_id(),
            request_id,
            request_name,
            protocol,
            hash,
            request: redacted_request,
            response,
            context,
            assertions,
            all_passed,
        }
    }

    /// Computes SHA-256 hash of the canonical receipt content.
    fn compute_hash(
        request: &ResolvedRequestRecord,
        response: &ResponseRecord,
        context: &ExecutionContext,
    ) -> String {
        let mut hasher = Sha256::new();

        // Hash request
        hasher.update(request.method.as_bytes());
        hasher.update(request.url.as_bytes());
        for (k, v) in &request.headers {
            hasher.update(k.as_bytes());
            hasher.update(v.as_bytes());
        }
        if let Some(body) = &request.body {
            hasher.update(body.as_bytes());
        }

        // Hash response
        hasher.update(response.status.to_le_bytes());
        hasher.update(response.body_hash.as_bytes());
        hasher.update(response.elapsed_ms.to_le_bytes());

        // Hash context
        hasher.update(context.executed_at.to_rfc3339().as_bytes());
        hasher.update(context.environment.as_bytes());
        if let Some(branch) = &context.branch {
            hasher.update(branch.as_bytes());
        }
        if let Some(commit) = &context.collection_commit {
            hasher.update(commit.as_bytes());
        }

        format!("sha256:{}", hex::encode(hasher.finalize()))
    }

    /// Computes machine ID from hostname + username.
    pub fn compute_machine_id(hostname: &str, username: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(hostname.as_bytes());
        hasher.update(b":");
        hasher.update(username.as_bytes());
        hex::encode(&hasher.finalize()[..8])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_receipt_hash_determinism() {
        let req = ResolvedRequestRecord {
            method: "POST".into(),
            url: "https://api.example.com/pay".into(),
            headers: BTreeMap::from([
                ("Content-Type".into(), "application/json".into()),
                ("Authorization".into(), "REDACTED".into()),
            ]),
            body: Some(r#"{"amount":100}"#.into()),
            body_size_bytes: Some(15),
        };
        let resp = ResponseRecord {
            status: 201,
            headers: BTreeMap::new(),
            body_hash: "sha256:abc123".into(),
            body_size_bytes: 100,
            elapsed_ms: 234,
        };
        let ctx = ExecutionContext {
            executed_at: DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            environment: "staging".into(),
            branch: Some("main".into()),
            collection_commit: Some("a1b2c3d".into()),
            machine_id: "test".into(),
        };

        let hash1 = ExecutionReceipt::compute_hash(&req, &resp, &ctx);
        let hash2 = ExecutionReceipt::compute_hash(&req, &resp, &ctx);
        assert_eq!(hash1, hash2);
        assert!(hash1.starts_with("sha256:"));
    }

    #[test]
    fn test_secret_redaction() {
        let req = ResolvedRequestRecord {
            method: "GET".into(),
            url: "https://api.example.com".into(),
            headers: BTreeMap::from([
                ("Authorization".into(), "Bearer sk_live_secret123".into()),
                ("X-Api-Key".into(), "key_abc".into()),
                ("Accept".into(), "application/json".into()),
            ]),
            body: None,
            body_size_bytes: None,
        };
        let resp = ResponseRecord {
            status: 200,
            headers: BTreeMap::new(),
            body_hash: "sha256:abc".into(),
            body_size_bytes: 0,
            elapsed_ms: 50,
        };
        let ctx = ExecutionContext {
            executed_at: Utc::now(),
            environment: "dev".into(),
            branch: None,
            collection_commit: None,
            machine_id: "test".into(),
        };

        let receipt = ExecutionReceipt::build(
            "req_test".into(),
            "Test".into(),
            ExecutionProtocol::Rest,
            req,
            resp,
            ctx,
            vec![],
            &[],
        );

        assert_eq!(receipt.request.headers["Authorization"], "REDACTED");
        assert_eq!(receipt.request.headers["X-Api-Key"], "REDACTED");
        assert_eq!(receipt.request.headers["Accept"], "application/json");
    }
}
