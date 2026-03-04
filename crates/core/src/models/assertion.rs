use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// Source of the value to assert against.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AssertionSource {
    /// HTTP status code (e.g., 200, 404).
    StatusCode,
    /// JSONPath expression against the response body.
    Body,
    /// Response header value by name.
    Header,
    /// Response time in milliseconds.
    ResponseTime,
}

/// Comparison operator for assertions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    Equals,
    NotEquals,
    GreaterThan,
    LessThan,
    Contains,
    NotContains,
    Exists,
    NotExists,
    Matches, // regex
}

/// A single assertion evaluated against a response.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Assertion {
    /// Human-readable description shown in results.
    pub description: String,

    /// What to extract from the response.
    pub source: AssertionSource,

    /// For Body: JSONPath expression. For Header: header name.
    /// For StatusCode/ResponseTime: unused (set to target directly).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,

    /// Comparison operator.
    pub comparison: Comparison,

    /// Expected value. Interpretation depends on comparison and source.
    pub target: serde_json::Value,
}

/// Result of evaluating a single assertion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertionResult {
    pub description: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Assertion {
    pub fn status_equals(description: impl Into<String>, code: u16) -> Self {
        Self {
            description: description.into(),
            source: AssertionSource::StatusCode,
            path: None,
            comparison: Comparison::Equals,
            target: serde_json::Value::Number(code.into()),
        }
    }

    pub fn body_path_exists(description: impl Into<String>, jsonpath: impl Into<String>) -> Self {
        Self {
            description: description.into(),
            source: AssertionSource::Body,
            path: Some(jsonpath.into()),
            comparison: Comparison::Exists,
            target: serde_json::Value::Null,
        }
    }

    pub fn response_time_under(description: impl Into<String>, max_ms: u64) -> Self {
        Self {
            description: description.into(),
            source: AssertionSource::ResponseTime,
            path: None,
            comparison: Comparison::LessThan,
            target: serde_json::Value::Number(max_ms.into()),
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.description.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "assertion.description".into(),
                message: "Assertion description cannot be empty".into(),
            });
        }

        // Body and Header assertions require a path
        match self.source {
            AssertionSource::Body => {
                if self.path.is_none() && !matches!(self.comparison, Comparison::Exists | Comparison::NotExists) {
                    return Err(CoreError::Validation {
                        field: "assertion.path".into(),
                        message: "Body assertion requires a JSONPath expression".into(),
                    });
                }
            }
            AssertionSource::Header => {
                if self.path.is_none() {
                    return Err(CoreError::Validation {
                        field: "assertion.path".into(),
                        message: "Header assertion requires header name in path".into(),
                    });
                }
            }
            _ => {}
        }

        Ok(())
    }
}
