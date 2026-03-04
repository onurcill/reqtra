//! Insomnia v4 export importer.
//!
//! Insomnia exports are a flat array of "resources" with `_type` fields:
//!   - workspace, request_group (folder), request, environment
//! Parent-child relationships are defined by `parentId`.
//!
//! Handles:
//! - Nested folders via parentId chains
//! - All HTTP methods
//! - Headers, query params, body (json/text/form/multipart/graphql)
//! - Auth (bearer, basic) → headers
//! - Environments → Environment models
//! - Template variables {{ _.var }} → {{var}} syntax conversion

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;

use crate::id;
use crate::models::environment::{Environment, EnvironmentVariable};
use crate::models::request::{HttpMethod, MultipartField, MultipartValue, Request, RequestBody};

use super::{ImportFormat, ImportResult, ImportStats, ImportedRequest};

// ─── Insomnia JSON Schema ──────────────────────────────────────

#[derive(Debug, Deserialize)]
struct InsomniaExport {
    #[serde(default)]
    __export_format: Option<u32>,
    #[serde(default)]
    resources: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct InsomniaResource {
    _id: String,
    #[serde(rename = "_type")]
    _type: String,
    #[serde(default)]
    parentId: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    // Request fields
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    headers: Vec<InsomniaHeader>,
    #[serde(default)]
    parameters: Vec<InsomniaParam>,
    #[serde(default)]
    body: Option<InsomniaBody>,
    #[serde(default)]
    authentication: Option<InsomniaAuth>,
    // Environment fields
    #[serde(default)]
    data: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct InsomniaHeader {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    disabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct InsomniaParam {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    disabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct InsomniaBody {
    #[serde(default, rename = "mimeType")]
    mime_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    params: Vec<InsomniaFormParam>,
}

#[derive(Debug, Deserialize)]
struct InsomniaFormParam {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default, rename = "fileName")]
    file_name: Option<String>,
    #[serde(rename = "type", default)]
    param_type: Option<String>,
    #[serde(default)]
    disabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct InsomniaAuth {
    #[serde(rename = "type", default)]
    auth_type: Option<String>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    prefix: Option<String>,
}

// ─── Import ────────────────────────────────────────────────────

pub fn import(content: &str) -> Result<ImportResult, String> {
    let export: InsomniaExport = serde_json::from_str(content)
        .map_err(|e| format!("Failed to parse Insomnia export: {}", e))?;

    // Parse all resources
    let resources: Vec<InsomniaResource> = export.resources.iter()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect();

    // Build parent → children map and id → resource lookup
    let mut by_id: HashMap<String, &InsomniaResource> = HashMap::new();
    let mut workspace_name = String::from("Imported Collection");
    let mut workspace_desc: Option<String> = None;

    for r in &resources {
        by_id.insert(r._id.clone(), r);
        if r._type == "workspace" {
            if let Some(name) = &r.name {
                workspace_name = name.clone();
            }
            workspace_desc = r.description.clone();
        }
    }

    // Build folder paths: walk from each request up to workspace
    let folder_paths = build_folder_paths(&resources, &by_id);

    let mut requests = Vec::new();
    let mut warnings = Vec::new();
    let mut environments = Vec::new();
    let mut folders = BTreeSet::new();

    for resource in &resources {
        match resource._type.as_str() {
            "request" => {
                let folder = folder_paths.get(&resource._id).cloned().unwrap_or_default();
                if !folder.is_empty() {
                    folders.insert(folder.clone());
                }
                match convert_request(resource, &mut warnings) {
                    Some(req) => {
                        requests.push(ImportedRequest { folder, request: req });
                    }
                    None => {
                        let name = resource.name.as_deref().unwrap_or("unnamed");
                        warnings.push(format!("Skipped request '{}'", name));
                    }
                }
            }
            "environment" => {
                if let Some(env) = convert_environment(resource) {
                    environments.push(env);
                }
            }
            _ => {} // workspace, request_group handled via folder_paths
        }
    }

    let stats = ImportStats {
        total_requests: requests.len(),
        total_folders: folders.len(),
        total_environments: environments.len(),
        skipped: warnings.iter().filter(|w| w.starts_with("Skipped")).count(),
    };

    Ok(ImportResult {
        format: ImportFormat::InsomniaV4,
        name: workspace_name,
        description: workspace_desc,
        requests,
        environments,
        warnings,
        stats,
    })
}

fn build_folder_paths(
    resources: &[InsomniaResource],
    by_id: &HashMap<String, &InsomniaResource>,
) -> HashMap<String, String> {
    let mut result = HashMap::new();

    for r in resources {
        if r._type != "request" { continue; }

        let mut path_parts = Vec::new();
        let mut current_id = r.parentId.clone();

        // Walk up the parent chain
        while let Some(pid) = &current_id {
            if let Some(parent) = by_id.get(pid) {
                if parent._type == "request_group" {
                    let name = parent.name.as_deref().unwrap_or("folder");
                    path_parts.push(sanitize_folder_name(name));
                    current_id = parent.parentId.clone();
                } else {
                    break; // Reached workspace or unknown
                }
            } else {
                break;
            }
        }

        path_parts.reverse();
        result.insert(r._id.clone(), path_parts.join("/"));
    }

    result
}

fn convert_request(
    r: &InsomniaResource,
    warnings: &mut Vec<String>,
) -> Option<Request> {
    let name = r.name.clone().unwrap_or_else(|| "Untitled".into());
    let method_str = r.method.as_deref().unwrap_or("GET");

    let method = match method_str.to_uppercase().as_str() {
        "GET" => HttpMethod::Get,
        "POST" => HttpMethod::Post,
        "PUT" => HttpMethod::Put,
        "PATCH" => HttpMethod::Patch,
        "DELETE" => HttpMethod::Delete,
        "HEAD" => HttpMethod::Head,
        "OPTIONS" => HttpMethod::Options,
        other => {
            warnings.push(format!("'{}': Unsupported method '{}', defaulting to GET", name, other));
            HttpMethod::Get
        }
    };

    // URL — convert Insomnia template tags
    let url = convert_template_vars(r.url.as_deref().unwrap_or(""));

    // Append query params not in URL
    let url = if !r.parameters.is_empty() {
        let params: Vec<String> = r.parameters.iter()
            .filter(|p| p.disabled != Some(true) && !p.name.is_empty())
            .map(|p| format!("{}={}", p.name, convert_template_vars(&p.value)))
            .collect();
        if params.is_empty() {
            url
        } else if url.contains('?') {
            format!("{}&{}", url, params.join("&"))
        } else {
            format!("{}?{}", url, params.join("&"))
        }
    } else {
        url
    };

    // Headers
    let mut headers = BTreeMap::new();
    for h in &r.headers {
        if h.disabled == Some(true) || h.name.is_empty() { continue; }
        headers.insert(h.name.clone(), convert_template_vars(&h.value));
    }

    // Auth → headers
    if let Some(auth) = &r.authentication {
        apply_auth(auth, &mut headers);
    }

    // Body
    let body = convert_body(&r.body, warnings, &name);

    Some(Request {
        format_version: 1,
        id: id::generate_request_id(),
        name,
        description: r.description.clone(),
        method,
        url,
        headers,
        body,
        assertions: vec![],
        pre_request_script: None,
        post_response_script: None,
        timeout_ms: 30_000,
        retry: None,
        tags: vec![],
    })
}

fn convert_body(body: &Option<InsomniaBody>, warnings: &mut Vec<String>, name: &str) -> RequestBody {
    let body = match body {
        Some(b) => b,
        None => return RequestBody::None,
    };

    let text = body.text.as_deref().unwrap_or("");

    match body.mime_type.as_deref() {
        Some("application/json") => {
            if text.is_empty() {
                return RequestBody::None;
            }
            let converted = convert_template_vars(text);
            match serde_json::from_str::<serde_json::Value>(&converted) {
                Ok(value) => RequestBody::Json(value),
                Err(_) => {
                    // May contain template vars that break JSON
                    RequestBody::Text(converted)
                }
            }
        }
        Some("application/graphql") => {
            warnings.push(format!("'{}': GraphQL body stored as JSON", name));
            if text.is_empty() {
                RequestBody::None
            } else {
                RequestBody::Text(convert_template_vars(text))
            }
        }
        Some("application/x-www-form-urlencoded") => {
            let mut fields = BTreeMap::new();
            for p in &body.params {
                if p.disabled == Some(true) { continue; }
                fields.insert(p.name.clone(), convert_template_vars(p.value.as_deref().unwrap_or("")));
            }
            RequestBody::FormUrlEncoded(fields)
        }
        Some(mime) if mime.starts_with("multipart/") => {
            let fields: Vec<MultipartField> = body.params.iter()
                .filter(|p| p.disabled != Some(true))
                .map(|p| {
                    let value = if p.param_type.as_deref() == Some("file") {
                        MultipartValue::File { path: p.file_name.clone().unwrap_or_default() }
                    } else {
                        MultipartValue::Text {
                            value: convert_template_vars(p.value.as_deref().unwrap_or("")),
                        }
                    };
                    MultipartField { name: p.name.clone(), value }
                })
                .collect();
            RequestBody::Multipart(fields)
        }
        Some("text/xml") | Some("application/xml") => {
            RequestBody::Text(convert_template_vars(text))
        }
        _ => {
            if text.is_empty() {
                RequestBody::None
            } else {
                RequestBody::Text(convert_template_vars(text))
            }
        }
    }
}

fn convert_environment(r: &InsomniaResource) -> Option<Environment> {
    let name = r.name.clone().unwrap_or_else(|| "imported".into());
    let data = r.data.as_ref()?;

    let obj = data.as_object()?;
    if obj.is_empty() { return None; }

    let mut variables = BTreeMap::new();
    for (key, value) in obj {
        let str_val = match value {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        variables.insert(
            key.clone(),
            EnvironmentVariable {
                value: serde_json::Value::String(convert_template_vars(&str_val)),
                secret: key.to_lowercase().contains("secret")
                    || key.to_lowercase().contains("password")
                    || key.to_lowercase().contains("token")
                    || key.to_lowercase().contains("api_key"),
                description: None,
            },
        );
    }

    Some(Environment {
        format_version: 1,
        id: id::generate_environment_id(),
        name: sanitize_env_name(&name),
        description: Some(format!("Imported from Insomnia environment: {}", name)),
        inherits: Some("_base".into()),
        variables,
        encryption: None,
        variables_encrypted: None,
    })
}

fn apply_auth(auth: &InsomniaAuth, headers: &mut BTreeMap<String, String>) {
    match auth.auth_type.as_deref() {
        Some("bearer") => {
            if let Some(token) = &auth.token {
                let prefix = auth.prefix.as_deref().unwrap_or("Bearer");
                headers.insert("Authorization".into(), format!("{} {}", prefix, convert_template_vars(token)));
            }
        }
        Some("basic") => {
            let username = auth.username.as_deref().unwrap_or("");
            let password = auth.password.as_deref().unwrap_or("");
            if !username.is_empty() {
                headers.insert(
                    "Authorization".into(),
                    format!("Basic {{{{base64({}, {})}}}}", convert_template_vars(username), convert_template_vars(password)),
                );
            }
        }
        _ => {}
    }
}

/// Converts Insomnia template syntax to our {{variable}} syntax.
/// Insomnia uses `{{ _.variable }}` and `{% tag %}` patterns.
fn convert_template_vars(input: &str) -> String {
    let mut result = input.to_string();

    // Convert {{ _.var_name }} → {{var_name}}
    // Also handles {{ variable }} (without underscore prefix)
    let re = regex::Regex::new(r"\{\{\s*_?\.\s*(\w+)\s*\}\}").unwrap();
    result = re.replace_all(&result, "{{$1}}").to_string();

    // Convert {{ var }} (just trim spaces)
    let re2 = regex::Regex::new(r"\{\{\s+(\w+)\s+\}\}").unwrap();
    result = re2.replace_all(&result, "{{$1}}").to_string();

    result
}

fn sanitize_folder_name(name: &str) -> String {
    name.to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "-")
        .trim_matches('-')
        .to_string()
}

fn sanitize_env_name(name: &str) -> String {
    let s = name.to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "-")
        .trim_matches('-')
        .to_string();
    // Remove "base environment" style names → _base
    if s.contains("base") && s.contains("environment") {
        return "_base".into();
    }
    s
}
