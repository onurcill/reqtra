use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use reqwest::{Client, Method, Proxy, redirect::Policy};
use sha2::{Digest, Sha256};
use tracing::{debug, info};

use crate::error::{ExecutionError, ExecutionResult};

/// Configuration for the HTTP client (per-environment).
#[derive(Debug, Clone)]
pub struct HttpClientConfig {
    pub timeout_ms: u64,
    pub max_redirects: usize,
    pub proxy_url: Option<String>,
    pub skip_tls_verify: bool,
    pub ca_bundle_path: Option<String>,
}

impl Default for HttpClientConfig {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            max_redirects: 10,
            proxy_url: None,
            skip_tls_verify: false,
            ca_bundle_path: None,
        }
    }
}

/// A fully resolved REST request ready to be sent over the wire.
/// All variables have been substituted. Secrets are injected.
#[derive(Debug, Clone)]
pub struct ResolvedRestRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Vec<u8>>,
    pub content_type: Option<String>,
}

/// The raw response from the HTTP execution.
#[derive(Debug, Clone)]
pub struct RestResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub body_text: Option<String>,
    pub elapsed_ms: u64,
    pub body_hash: String,
}

/// Executes a resolved REST request.
///
/// This function is stateless — it receives a fully resolved request and returns
/// a response. No variable resolution happens here.
pub async fn execute_rest(
    request: &ResolvedRestRequest,
    config: &HttpClientConfig,
) -> ExecutionResult<RestResponse> {
    let client = build_client(config)?;

    let method: Method = request
        .method
        .parse()
        .map_err(|e| ExecutionError::Internal(format!("Invalid method: {}", e)))?;

    let mut builder = client.request(method, &request.url);

    // Set headers
    for (key, value) in &request.headers {
        builder = builder.header(key.as_str(), value.as_str());
    }

    // Set body
    if let Some(body) = &request.body {
        builder = builder.body(body.clone());
    }

    info!("Executing {} {}", request.method, request.url);
    let start = Instant::now();

    let response = builder.send().await?;
    let elapsed = start.elapsed();

    let status = response.status().as_u16();
    let status_text = response.status().canonical_reason().unwrap_or("").to_string();

    // Collect response headers
    let mut headers = BTreeMap::new();
    for (key, value) in response.headers() {
        if let Ok(v) = value.to_str() {
            headers.insert(key.to_string(), v.to_string());
        }
    }

    // Read body
    let body_bytes = response.bytes().await?;
    let body = body_bytes.to_vec();

    // Compute body hash
    let mut hasher = Sha256::new();
    hasher.update(&body);
    let body_hash = format!("sha256:{}", hex::encode(hasher.finalize()));

    // Try to interpret as text
    let body_text = String::from_utf8(body.clone()).ok();

    debug!(
        "Response: {} {} ({} bytes, {}ms)",
        status,
        status_text,
        body.len(),
        elapsed.as_millis()
    );

    Ok(RestResponse {
        status,
        status_text,
        headers,
        body,
        body_text,
        elapsed_ms: elapsed.as_millis() as u64,
        body_hash,
    })
}

fn build_client(config: &HttpClientConfig) -> ExecutionResult<Client> {
    let mut builder = Client::builder()
        .timeout(Duration::from_millis(config.timeout_ms))
        .redirect(Policy::limited(config.max_redirects))
        .danger_accept_invalid_certs(config.skip_tls_verify)
        .gzip(true)
        .brotli(true);

    if let Some(proxy_url) = &config.proxy_url {
        let proxy = Proxy::all(proxy_url)
            .map_err(|e| ExecutionError::Internal(format!("Invalid proxy URL: {}", e)))?;
        builder = builder.proxy(proxy);
    }

    if let Some(ca_path) = &config.ca_bundle_path {
        let cert_pem = std::fs::read(ca_path)
            .map_err(|e| ExecutionError::Tls(format!("Cannot read CA bundle: {}", e)))?;
        let cert = reqwest::Certificate::from_pem(&cert_pem)
            .map_err(|e| ExecutionError::Tls(format!("Invalid CA certificate: {}", e)))?;
        builder = builder.add_root_certificate(cert);
    }

    builder
        .build()
        .map_err(|e| ExecutionError::Internal(format!("Failed to build HTTP client: {}", e)))
}

/// Executes a request with retry logic.
pub async fn execute_with_retry(
    request: &ResolvedRestRequest,
    config: &HttpClientConfig,
    max_attempts: u32,
    retry_on: &[u16],
) -> ExecutionResult<(RestResponse, u32)> {
    let mut last_error = None;
    let mut attempts = 0;

    for attempt in 0..max_attempts {
        attempts = attempt + 1;
        match execute_rest(request, config).await {
            Ok(response) => {
                if attempt < max_attempts - 1 && retry_on.contains(&response.status) {
                    debug!(
                        "Retryable status {} on attempt {}/{}",
                        response.status, attempt + 1, max_attempts
                    );
                    // Exponential backoff: 100ms, 200ms, 400ms, ...
                    let delay = Duration::from_millis(100 * 2u64.pow(attempt));
                    tokio::time::sleep(delay).await;
                    last_error = Some(ExecutionError::Internal(format!(
                        "Retrying due to status {}",
                        response.status
                    )));
                    continue;
                }
                return Ok((response, attempts));
            }
            Err(e) => {
                debug!("Request failed on attempt {}/{}: {}", attempt + 1, max_attempts, e);
                last_error = Some(e);
                if attempt < max_attempts - 1 {
                    let delay = Duration::from_millis(100 * 2u64.pow(attempt));
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }

    Err(last_error.unwrap_or_else(|| ExecutionError::Internal("All retry attempts failed".into())))
}
