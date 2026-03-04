//! Postman Collection v2.1 importer.
//!
//! Uses serde_json::Value for ALL parsing — no typed structs that can fail
//! on unexpected/missing fields. Real Postman exports are wildly inconsistent.
//!
//! Handles:
//! - Nested folders → flat folder paths (users/admin)
//! - All HTTP methods + unknown methods
//! - Headers, query params, body (raw/json/form/multipart)
//! - Auth (bearer, basic, apikey) → headers
//! - Variables → {{variable}} syntax (already compatible)
//! - Pre-request/test scripts → warnings (not converted)
//! - Environments (from separate env export file)

use std::collections::{BTreeMap, BTreeSet};

use crate::id;
use crate::models::environment::{Environment, EnvironmentVariable};
use crate::models::request::{HttpMethod, MultipartField, MultipartValue, Request, RequestBody};

use super::{ImportFormat, ImportResult, ImportStats, ImportedRequest};

// ─── Helpers for safe JSON access ──────────────────────────────

fn str_field(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn opt_str(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn arr_field(v: &serde_json::Value, key: &str) -> Vec<serde_json::Value> {
    v.get(key)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

fn bool_field(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

// ─── Import ────────────────────────────────────────────────────

/// Imports a Postman Collection v2.1 JSON.
pub fn import(content: &str) -> Result<ImportResult, String> {
    let root: serde_json::Value = serde_json::from_str(content)
        .map_err(|e| format!("Invalid JSON: {}", e))?;

    // Check if it's an environment export (not a collection)
    if root.get("values").is_some() && root.get("item").is_none() {
        return import_environment(&root);
    }

    let info = root.get("info").unwrap_or(&serde_json::Value::Null);
    let collection_name = {
        let n = str_field(info, "name");
        if n.is_empty() { "Imported Collection".to_string() } else { n }
    };
    let collection_desc = opt_str(info, "description");

    let mut requests = Vec::new();
    let mut warnings = Vec::new();
    let mut folders = BTreeSet::new();

    let items = arr_field(&root, "item");
    let collection_auth = root.get("auth");
    walk_items(
        &items,
        "",
        collection_auth,
        &mut requests,
        &mut warnings,
        &mut folders,
    );

    // Convert collection-level variables to a _base environment
    let mut environments = Vec::new();
    let variables_arr = arr_field(&root, "variable");
    if !variables_arr.is_empty() {
        let mut variables = BTreeMap::new();
        for var in &variables_arr {
            let key = str_field(var, "key");
            if key.is_empty() { continue; }
            if bool_field(var, "disabled") { continue; }
            let value = opt_str(var, "value").unwrap_or_default();
            variables.insert(
                key,
                EnvironmentVariable {
                    value: serde_json::Value::String(value),
                    secret: false,
                    description: None,
                },
            );
        }
        if !variables.is_empty() {
            environments.push(Environment {
                format_version: 1,
                id: id::generate_environment_id(),
                name: "_base".into(),
                description: Some("Imported from Postman collection variables".into()),
                inherits: None,
                variables,
                encryption: None,
                variables_encrypted: None,
            });
        }
    }

    let stats = ImportStats {
        total_requests: requests.len(),
        total_folders: folders.len(),
        total_environments: environments.len(),
        skipped: warnings.iter().filter(|w| w.starts_with("Skipped")).count(),
    };

    Ok(ImportResult {
        format: ImportFormat::PostmanV21,
        name: collection_name,
        description: collection_desc,
        requests,
        environments,
        warnings,
        stats,
    })
}

/// Imports a Postman environment export.
fn import_environment(root: &serde_json::Value) -> Result<ImportResult, String> {
    let name = {
        let n = str_field(root, "name");
        if n.is_empty() { "imported".to_string() } else { n }
    };

    let mut variables = BTreeMap::new();
    for val in arr_field(root, "values") {
        let key = str_field(&val, "key");
        if key.is_empty() { continue; }
        let enabled = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        if !enabled { continue; }
        let value = str_field(&val, "value");
        let is_secret = opt_str(&val, "type").as_deref() == Some("secret");
        variables.insert(
            key,
            EnvironmentVariable {
                value: serde_json::Value::String(value),
                secret: is_secret,
                description: None,
            },
        );
    }

    let environment = Environment {
        format_version: 1,
        id: id::generate_environment_id(),
        name: name.clone(),
        description: Some("Imported from Postman environment".into()),
        inherits: Some("_base".into()),
        variables,
        encryption: None,
        variables_encrypted: None,
    };

    Ok(ImportResult {
        format: ImportFormat::PostmanV21,
        name,
        description: None,
        requests: vec![],
        environments: vec![environment],
        warnings: vec![],
        stats: ImportStats {
            total_environments: 1,
            ..Default::default()
        },
    })
}

// ─── Item Tree Walking ─────────────────────────────────────────

fn walk_items(
    items: &[serde_json::Value],
    parent_path: &str,
    parent_auth: Option<&serde_json::Value>,
    requests: &mut Vec<ImportedRequest>,
    warnings: &mut Vec<String>,
    folders: &mut BTreeSet<String>,
) {
    for item in items {
        let name = str_field(item, "name");
        let has_request = item.get("request").is_some() && !item["request"].is_null();
        let has_children = item.get("item")
            .and_then(|v| v.as_array())
            .map_or(false, |a| !a.is_empty());

        if has_request {
            let request_obj = &item["request"];
            let events = arr_field(item, "event");

            // Auth cascade: request → item → parent
            let item_auth = request_obj.get("auth")
                .filter(|v| !v.is_null())
                .or_else(|| item.get("auth").filter(|v| !v.is_null()))
                .or(parent_auth);

            match convert_request(&name, request_obj, item_auth, &events, warnings) {
                Some(converted) => {
                    requests.push(ImportedRequest {
                        folder: parent_path.to_string(),
                        request: converted,
                    });
                }
                None => {
                    warnings.push(format!("Skipped request '{}': conversion failed", name));
                }
            }
        }

        if has_children {
            let folder_path = if parent_path.is_empty() {
                sanitize_folder_name(&name)
            } else {
                format!("{}/{}", parent_path, sanitize_folder_name(&name))
            };
            if !folder_path.is_empty() {
                folders.insert(folder_path.clone());
            }
            let children = arr_field(item, "item");
            let folder_auth = item.get("auth")
                .filter(|v| !v.is_null())
                .or(parent_auth);
            walk_items(&children, &folder_path, folder_auth, requests, warnings, folders);
        }
    }
}

// ─── Request Conversion ────────────────────────────────────────

fn convert_request(
    name: &str,
    req: &serde_json::Value,
    auth: Option<&serde_json::Value>,
    events: &[serde_json::Value],
    warnings: &mut Vec<String>,
) -> Option<Request> {
    // Handle case where request is just a string URL
    if let Some(url_str) = req.as_str() {
        return Some(Request {
            format_version: 1,
            id: id::generate_request_id(),
            name: if name.is_empty() { "Untitled".into() } else { name.to_string() },
            description: None,
            method: HttpMethod::Get,
            url: url_str.to_string(),
            headers: BTreeMap::new(),
            body: RequestBody::None,
            assertions: vec![],
            pre_request_script: None,
            post_response_script: None,
            timeout_ms: 30_000,
            retry: None,
            tags: vec![],
        });
    }

    // Method
    let method_str = req.get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("GET");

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

    // URL
    let url = extract_url(req.get("url"));

    // Headers — can be array or missing entirely
    let mut headers = BTreeMap::new();
    if let Some(header_arr) = req.get("header").and_then(|v| v.as_array()) {
        for h in header_arr {
            if bool_field(h, "disabled") { continue; }
            let key = str_field(h, "key");
            let value = str_field(h, "value");
            if !key.is_empty() {
                headers.insert(key, value);
            }
        }
    }

    // Auth → headers
    if let Some(auth_val) = auth {
        if !auth_val.is_null() {
            apply_auth(auth_val, &mut headers);
        }
    }

    // Body
    let body = convert_body(req.get("body"), warnings, name);

    // Description — can be string or { content: "..." } object
    let description = match req.get("description") {
        Some(serde_json::Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(serde_json::Value::Object(obj)) => {
            obj.get("content").and_then(|v| v.as_str()).map(|s| s.to_string())
        }
        _ => None,
    };

    // Scripts → warnings
    for event in events {
        let listen = str_field(event, "listen");
        if let Some(script) = event.get("script") {
            let exec = arr_field(script, "exec");
            let total_chars: usize = exec.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.len())
                .sum();
            if total_chars > 0 {
                warnings.push(format!(
                    "'{}': {} script not imported ({} chars)",
                    name, listen, total_chars
                ));
            }
        }
    }

    Some(Request {
        format_version: 1,
        id: id::generate_request_id(),
        name: if name.is_empty() { "Untitled".into() } else { name.to_string() },
        description,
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

// ─── URL Extraction ────────────────────────────────────────────

fn extract_url(url_val: Option<&serde_json::Value>) -> String {
    let url_val = match url_val {
        Some(v) if !v.is_null() => v,
        _ => return String::new(),
    };

    // Simple string URL
    if let Some(s) = url_val.as_str() {
        return s.to_string();
    }

    // Detailed URL object — prefer raw
    if let Some(raw) = opt_str(url_val, "raw") {
        if !raw.is_empty() {
            return raw;
        }
    }

    // Build from parts
    let protocol = opt_str(url_val, "protocol").unwrap_or_else(|| "https".into());

    let host = match url_val.get("host") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(arr)) => arr.iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("."),
        _ => String::new(),
    };

    let path = match url_val.get("path") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(arr)) => arr.iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("/"),
        _ => String::new(),
    };

    let port = opt_str(url_val, "port")
        .map(|p| format!(":{}", p))
        .unwrap_or_default();

    let mut built = format!("{}://{}{}", protocol, host, port);
    if !path.is_empty() {
        built.push('/');
        built.push_str(&path);
    }

    // Query params
    let query = arr_field(url_val, "query");
    let params: Vec<String> = query.iter()
        .filter(|q| !bool_field(q, "disabled"))
        .filter_map(|q| {
            let k = opt_str(q, "key")?;
            if k.is_empty() { return None; }
            let v = opt_str(q, "value").unwrap_or_default();
            Some(format!("{}={}", k, v))
        })
        .collect();

    if !params.is_empty() {
        built.push('?');
        built.push_str(&params.join("&"));
    }

    built
}

// ─── Body Conversion ───────────────────────────────────────────

fn convert_body(
    body_val: Option<&serde_json::Value>,
    warnings: &mut Vec<String>,
    name: &str,
) -> RequestBody {
    let body = match body_val {
        Some(v) if !v.is_null() => v,
        _ => return RequestBody::None,
    };

    let mode = opt_str(body, "mode").unwrap_or_default();

    match mode.as_str() {
        "raw" => {
            let raw = opt_str(body, "raw").unwrap_or_default();
            if raw.is_empty() {
                return RequestBody::None;
            }

            let lang = body.get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(|l| l.as_str())
                .unwrap_or("");

            match lang {
                "json" => {
                    match serde_json::from_str::<serde_json::Value>(&raw) {
                        Ok(value) => RequestBody::Json(value),
                        Err(_) => {
                            warnings.push(format!(
                                "'{}': Body marked as JSON but invalid, stored as text", name
                            ));
                            RequestBody::Text(raw)
                        }
                    }
                }
                _ => {
                    // Try JSON detection even without language hint
                    let trimmed = raw.trim();
                    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
                        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
                    {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            return RequestBody::Json(value);
                        }
                    }
                    RequestBody::Text(raw)
                }
            }
        }
        "urlencoded" => {
            let mut fields = BTreeMap::new();
            for f in arr_field(body, "urlencoded") {
                if bool_field(&f, "disabled") { continue; }
                let key = str_field(&f, "key");
                if key.is_empty() { continue; }
                let value = str_field(&f, "value");
                fields.insert(key, value);
            }
            RequestBody::FormUrlEncoded(fields)
        }
        "formdata" => {
            let fields: Vec<MultipartField> = arr_field(body, "formdata")
                .iter()
                .filter(|f| !bool_field(f, "disabled"))
                .filter_map(|f| {
                    let key = str_field(f, "key");
                    if key.is_empty() { return None; }
                    let ftype = opt_str(f, "type").unwrap_or_default();
                    let value = if ftype == "file" {
                        let src = opt_str(f, "src").unwrap_or_default();
                        MultipartValue::File { path: src }
                    } else {
                        MultipartValue::Text {
                            value: opt_str(f, "value").unwrap_or_default(),
                        }
                    };
                    Some(MultipartField { name: key, value })
                })
                .collect();
            RequestBody::Multipart(fields)
        }
        "file" => {
            warnings.push(format!("'{}': Binary file body not fully imported", name));
            RequestBody::None
        }
        "graphql" => {
            let gql = body.get("graphql").unwrap_or(&serde_json::Value::Null);
            let query = opt_str(gql, "query").unwrap_or_default();
            if query.is_empty() {
                RequestBody::None
            } else {
                warnings.push(format!("'{}': GraphQL body stored as text", name));
                RequestBody::Text(query)
            }
        }
        _ => RequestBody::None,
    }
}

// ─── Auth Conversion ───────────────────────────────────────────

fn apply_auth(auth: &serde_json::Value, headers: &mut BTreeMap<String, String>) {
    let auth_type = opt_str(auth, "type").unwrap_or_default();

    match auth_type.as_str() {
        "bearer" => {
            let token = find_auth_value(auth, "bearer", "token");
            if !token.is_empty() {
                headers.insert("Authorization".into(), format!("Bearer {}", token));
            }
        }
        "basic" => {
            let username = find_auth_value(auth, "basic", "username");
            let password = find_auth_value(auth, "basic", "password");
            if !username.is_empty() {
                headers.insert(
                    "Authorization".into(),
                    format!("Basic {{{{base64({}, {})}}}}", username, password),
                );
            }
        }
        "apikey" => {
            let key = find_auth_value(auth, "apikey", "key");
            let value = find_auth_value(auth, "apikey", "value");
            let in_field = find_auth_value(auth, "apikey", "in");
            if (in_field.is_empty() || in_field == "header") && !key.is_empty() {
                headers.insert(key, value);
            }
        }
        "noauth" | "" => {}
        _ => {} // digest, oauth1, oauth2 etc. — skip silently
    }
}

/// Finds a value in Postman's auth KV array structure:
/// `{ "type": "bearer", "bearer": [{ "key": "token", "value": "xxx" }] }`
fn find_auth_value(auth: &serde_json::Value, auth_type: &str, key_name: &str) -> String {
    let arr = match auth.get(auth_type).and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return String::new(),
    };

    for item in arr {
        let k = opt_str(item, "key").unwrap_or_default();
        if k == key_name {
            return match item.get("value") {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(v) if !v.is_null() => v.to_string(),
                _ => String::new(),
            };
        }
    }

    String::new()
}

// ─── Utilities ─────────────────────────────────────────────────

fn sanitize_folder_name(name: &str) -> String {
    let s = name.to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "-")
        .trim_matches('-')
        .to_string();
    let re = regex::Regex::new(r"-+").unwrap();
    re.replace_all(&s, "-").to_string()
}
