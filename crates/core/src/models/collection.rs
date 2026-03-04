use serde::{Deserialize, Serialize};

/// Collection-level metadata. Stored as `collection.jsonc` at the collection root.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CollectionMetadata {
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

fn default_format_version() -> u32 {
    1
}

/// Folder manifest that controls display ordering and shared folder settings.
/// Stored as `_folder.jsonc` in each folder under `requests/`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FolderManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Ordered list of filenames (without extension) controlling display order.
    #[serde(default)]
    pub order: Vec<String>,

    /// Shared headers applied to all requests in this folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_headers: Option<std::collections::BTreeMap<String, String>>,

    /// Shared pre-request script path for all requests in this folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_request_script: Option<String>,
}

/// An entry in the collection index — lightweight pointer used for the tree view.
/// Full file content is loaded only when the request is opened.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionEntry {
    pub id: String,
    pub name: String,
    pub entry_type: CollectionEntryType,
    /// Relative path from collection root.
    pub path: String,
    /// File modification time (for cache invalidation).
    pub modified_at: i64,
    /// HTTP method for REST, call type for gRPC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CollectionEntryType {
    RestRequest,
    GrpcRequest,
    Environment,
    Folder,
    Policy,
    Chain,
    Script,
}
