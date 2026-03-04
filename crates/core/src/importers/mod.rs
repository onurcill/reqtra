//! Collection importers for Postman and Insomnia.
//!
//! Converts foreign collection formats into native apiclient models.
//! The import flow:
//!   1. User picks a file (Postman JSON or Insomnia JSON/YAML)
//!   2. `detect_format()` identifies the format
//!   3. `import()` parses and converts to ImportResult
//!   4. The Tauri command writes ImportResult to disk via CollectionWriter

pub mod postman;
pub mod insomnia;

use serde::Serialize;

use crate::models::environment::{Environment, EnvironmentVariable};
use crate::models::request::Request;

/// The detected import format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    PostmanV21,
    InsomniaV4,
    Unknown,
}

/// Result of importing a collection.
#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    /// The source format detected.
    pub format: ImportFormat,
    /// Name of the imported collection.
    pub name: String,
    /// Description of the imported collection.
    pub description: Option<String>,
    /// Converted requests, grouped by folder path.
    /// Key = folder path (e.g., "users", "payments/refunds"), value = requests.
    pub requests: Vec<ImportedRequest>,
    /// Converted environments.
    pub environments: Vec<Environment>,
    /// Import warnings (non-fatal issues during conversion).
    pub warnings: Vec<String>,
    /// Count statistics.
    pub stats: ImportStats,
}

/// A request with its folder path.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedRequest {
    /// Folder path relative to requests/ (e.g., "users", "payments/refunds").
    pub folder: String,
    /// The converted request.
    pub request: Request,
}

/// Import statistics.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportStats {
    pub total_requests: usize,
    pub total_folders: usize,
    pub total_environments: usize,
    pub skipped: usize,
}

/// Detects the import format from file contents.
pub fn detect_format(content: &str) -> ImportFormat {
    // Try to parse as JSON
    let value: serde_json::Value = match serde_json::from_str(content) {
        Ok(v) => v,
        Err(_) => return ImportFormat::Unknown,
    };

    // Postman v2.1: has info.schema containing "v2.1.0"
    if let Some(info) = value.get("info") {
        if let Some(schema) = info.get("schema").and_then(|s| s.as_str()) {
            if schema.contains("v2.1.0") || schema.contains("v2.0.0") {
                return ImportFormat::PostmanV21;
            }
        }
        // Also check for _postman_id
        if info.get("_postman_id").is_some() {
            return ImportFormat::PostmanV21;
        }
    }

    // Insomnia v4: has __export_format = 4 or _type = "export"
    if value.get("__export_format").and_then(|v| v.as_u64()) == Some(4) {
        return ImportFormat::InsomniaV4;
    }
    if value.get("_type").and_then(|v| v.as_str()) == Some("export") {
        return ImportFormat::InsomniaV4;
    }

    // Insomnia also: resources array with _type fields
    if let Some(resources) = value.get("resources").and_then(|r| r.as_array()) {
        if resources.iter().any(|r| r.get("_type").is_some()) {
            return ImportFormat::InsomniaV4;
        }
    }

    ImportFormat::Unknown
}

/// Imports a collection from file contents. Auto-detects format.
pub fn import(content: &str) -> Result<ImportResult, String> {
    let format = detect_format(content);
    match format {
        ImportFormat::PostmanV21 => postman::import(content),
        ImportFormat::InsomniaV4 => insomnia::import(content),
        ImportFormat::Unknown => Err("Unrecognized format. Supported: Postman v2.1, Insomnia v4".into()),
    }
}
