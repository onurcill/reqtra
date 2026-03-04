use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id;
use crate::models::assertion::Assertion;

/// HTTP methods supported by the REST execution engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl std::fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Get => write!(f, "GET"),
            Self::Post => write!(f, "POST"),
            Self::Put => write!(f, "PUT"),
            Self::Patch => write!(f, "PATCH"),
            Self::Delete => write!(f, "DELETE"),
            Self::Head => write!(f, "HEAD"),
            Self::Options => write!(f, "OPTIONS"),
        }
    }
}

/// Request body types.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "content")]
pub enum RequestBody {
    #[serde(rename = "json")]
    Json(serde_json::Value),

    #[serde(rename = "text")]
    Text(String),

    #[serde(rename = "form_urlencoded")]
    FormUrlEncoded(BTreeMap<String, String>),

    #[serde(rename = "multipart")]
    Multipart(Vec<MultipartField>),

    #[serde(rename = "binary")]
    Binary {
        /// Path relative to collection root
        path: String,
    },

    #[serde(rename = "none")]
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MultipartField {
    pub name: String,
    pub value: MultipartValue,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum MultipartValue {
    #[serde(rename = "text")]
    Text { value: String },
    #[serde(rename = "file")]
    File { path: String },
}

/// Retry configuration for a request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetryConfig {
    pub enabled: bool,
    pub max_attempts: u32,
    pub retry_on: Vec<u16>,
    #[serde(default = "default_backoff")]
    pub backoff: BackoffStrategy,
}

fn default_backoff() -> BackoffStrategy {
    BackoffStrategy::Exponential
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BackoffStrategy {
    Exponential,
    Linear,
    Fixed,
}

/// A single REST API request definition.
///
/// Stored as one file per request: `{name}.request.jsonc`
/// BTreeMap is used for headers to guarantee sorted key order in serialization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    /// Format version for migration compatibility.
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    /// Stable unique identifier (e.g., "req_a1b2c3d4e5f6").
    pub id: String,

    /// Human-readable name shown in the collection tree.
    pub name: String,

    /// Optional description / documentation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// HTTP method.
    pub method: HttpMethod,

    /// URL with optional {{variable}} placeholders.
    pub url: String,

    /// HTTP headers. BTreeMap ensures deterministic key ordering.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,

    /// Request body.
    #[serde(default = "default_body")]
    pub body: RequestBody,

    /// Assertions to evaluate against the response.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assertions: Vec<Assertion>,

    /// Path to pre-request script (relative to collection root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_request_script: Option<String>,

    /// Path to post-response script (relative to collection root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_response_script: Option<String>,

    /// Tags for filtering/organization.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,

    /// Timeout in milliseconds.
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,

    /// Retry configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryConfig>,
}

fn default_format_version() -> u32 {
    1
}
fn default_body() -> RequestBody {
    RequestBody::None
}
fn default_timeout() -> u64 {
    30_000
}

impl Request {
    /// Creates a new Request with generated ID and sensible defaults.
    pub fn new(name: impl Into<String>, method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            format_version: 1,
            id: id::generate_request_id(),
            name: name.into(),
            description: None,
            method,
            url: url.into(),
            headers: BTreeMap::new(),
            body: RequestBody::None,
            assertions: Vec::new(),
            pre_request_script: None,
            post_response_script: None,
            tags: Vec::new(),
            timeout_ms: 30_000,
            retry: None,
        }
    }

    /// Validates the request definition for structural correctness.
    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "name".into(),
                message: "Request name cannot be empty".into(),
            });
        }

        if self.url.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "url".into(),
                message: "URL cannot be empty".into(),
            });
        }

        if !id::validate_id(&self.id, "req_") {
            return Err(CoreError::InvalidId(self.id.clone()));
        }

        if self.timeout_ms == 0 {
            return Err(CoreError::Validation {
                field: "timeout_ms".into(),
                message: "Timeout must be greater than 0".into(),
            });
        }

        for assertion in &self.assertions {
            assertion.validate()?;
        }

        Ok(())
    }

    /// Derives the canonical filename for this request.
    /// Uses a slug of the name: "Create Payment" → "create-payment.request.jsonc"
    pub fn filename(&self) -> String {
        let slug = self
            .name
            .to_lowercase()
            .replace(|c: char| !c.is_alphanumeric() && c != '-', "-")
            .trim_matches('-')
            .to_string();
        // Collapse multiple dashes
        let re = regex::Regex::new(r"-+").unwrap();
        let slug = re.replace_all(&slug, "-");
        format!("{}.request.jsonc", slug)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serializer::CanonicalSerializer;

    #[test]
    fn test_request_creation_and_validation() {
        let req = Request::new("Create Payment", HttpMethod::Post, "{{base_url}}/v2/payments");
        assert!(req.validate().is_ok());
        assert!(req.id.starts_with("req_"));
    }

    #[test]
    fn test_request_filename_slug() {
        let req = Request::new("Create Payment Intent", HttpMethod::Post, "/pay");
        assert_eq!(req.filename(), "create-payment-intent.request.jsonc");
    }

    #[test]
    fn test_deterministic_serialization() {
        let mut req = Request::new("Test", HttpMethod::Get, "/api/test");
        req.headers.insert("Authorization".into(), "Bearer {{token}}".into());
        req.headers.insert("Accept".into(), "application/json".into());

        let json1 = CanonicalSerializer::to_string(&req).unwrap();
        let json2 = CanonicalSerializer::to_string(&req).unwrap();
        assert_eq!(json1, json2, "Serialization must be deterministic");

        // Verify key ordering: Accept comes before Authorization
        let accept_pos = json1.find("Accept").unwrap();
        let auth_pos = json1.find("Authorization").unwrap();
        assert!(accept_pos < auth_pos, "Keys must be alphabetically sorted");
    }

    #[test]
    fn test_validation_rejects_empty_name() {
        let req = Request::new("", HttpMethod::Get, "/test");
        assert!(req.validate().is_err());
    }
}
