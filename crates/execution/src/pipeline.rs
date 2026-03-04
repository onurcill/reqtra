use std::collections::BTreeMap;

use chrono::Utc;
use tracing::info;

use apiclient_core::models::assertion::AssertionResult;
use apiclient_core::models::environment::ResolvedEnvironment;
use apiclient_core::models::receipt::{
    ExecutionContext, ExecutionProtocol, ExecutionReceipt, ResolvedRequestRecord, ResponseRecord,
};
use apiclient_core::models::request::Request;
use apiclient_core::variables;
use apiclient_policy::PolicyEvaluator;

use crate::assertion_runner;
use crate::error::{ExecutionError, ExecutionResult};
use crate::rest::{self, HttpClientConfig, ResolvedRestRequest, RestResponse};

/// The result of a full pipeline execution.
#[derive(Debug)]
pub struct PipelineResult {
    pub response: RestResponse,
    pub assertions: Vec<AssertionResult>,
    pub receipt: ExecutionReceipt,
    pub all_passed: bool,
}

/// Orchestrates the full execution pipeline.
///
/// Pipeline steps (per architecture.md):
/// 1. Resolve environment variables
/// 2. Policy check
/// 3. Pre-request script (Phase 2 — currently a no-op)
/// 4. Serialize and send HTTP request
/// 5. Post-response script (Phase 2 — currently a no-op)
/// 6. Run assertions
/// 7. Generate execution receipt
pub struct ExecutionPipeline {
    http_config: HttpClientConfig,
    policy_evaluator: Option<PolicyEvaluator>,
    branch: Option<String>,
    commit: Option<String>,
    machine_id: String,
}

impl ExecutionPipeline {
    pub fn new(http_config: HttpClientConfig) -> Self {
        let machine_id = ExecutionReceipt::compute_machine_id(
            &hostname::get()
                .map(|h| h.to_string_lossy().to_string())
                .unwrap_or_else(|_| "unknown".into()),
            &whoami::username(),
        );

        Self {
            http_config,
            policy_evaluator: None,
            branch: None,
            commit: None,
            machine_id,
        }
    }

    pub fn with_policy_evaluator(mut self, evaluator: PolicyEvaluator) -> Self {
        self.policy_evaluator = Some(evaluator);
        self
    }

    pub fn with_git_context(mut self, branch: Option<String>, commit: Option<String>) -> Self {
        self.branch = branch;
        self.commit = commit;
        self
    }

    /// Executes a REST request through the full pipeline.
    pub async fn execute_rest(
        &self,
        request: &Request,
        env: &ResolvedEnvironment,
    ) -> ExecutionResult<PipelineResult> {
        info!("Pipeline: executing '{}' against env '{}'", request.name, env.name);

        // Step 1: Resolve variables
        let resolved = self.resolve_request(request, env)?;

        // Step 2: Policy check
        if let Some(evaluator) = &self.policy_evaluator {
            let policy_ctx = apiclient_core::models::policy::PolicyContext {
                environment_name: env.name.clone(),
                method: request.method.to_string(),
                url: resolved.url.clone(),
                headers: resolved.headers.clone(),
                tls_skip_verify: self.http_config.skip_tls_verify,
                tags: request.tags.clone(),
            };

            let evaluation = evaluator.evaluate(&policy_ctx);
            if evaluation.is_blocked() {
                let violations: Vec<String> =
                    evaluation.violations.iter().map(|v| v.message.clone()).collect();
                return Err(ExecutionError::PolicyBlocked(violations.join("; ")));
            }
        }

        // Step 3: Pre-request script (no-op for now)
        // TODO: Phase 2 — execute pre_request_script via boa sandbox

        // Step 4: Execute HTTP request
        let response = if let Some(retry) = &request.retry {
            if retry.enabled {
                let (resp, attempts) = rest::execute_with_retry(
                    &resolved,
                    &self.http_config,
                    retry.max_attempts,
                    &retry.retry_on,
                )
                .await?;
                info!("Completed after {} attempt(s)", attempts);
                resp
            } else {
                rest::execute_rest(&resolved, &self.http_config).await?
            }
        } else {
            rest::execute_rest(&resolved, &self.http_config).await?
        };

        // Step 5: Post-response script (no-op for now)
        // TODO: Phase 2 — execute post_response_script via boa sandbox

        // Step 6: Run assertions
        let assertions = assertion_runner::run_assertions(&request.assertions, &response);

        // Step 7: Generate execution receipt
        let receipt = self.build_receipt(request, &resolved, &response, &assertions, env);

        let all_passed = assertions.iter().all(|a| a.passed);
        info!(
            "Pipeline complete: {} — {} assertions, {} passed",
            if all_passed { "PASS" } else { "FAIL" },
            assertions.len(),
            assertions.iter().filter(|a| a.passed).count()
        );

        Ok(PipelineResult {
            response,
            assertions,
            receipt,
            all_passed,
        })
    }

    /// Resolves all {{variable}} placeholders in a request.
    fn resolve_request(
        &self,
        request: &Request,
        env: &ResolvedEnvironment,
    ) -> ExecutionResult<ResolvedRestRequest> {
        let url = variables::resolve_variables(&request.url, env, "url")?;

        let mut headers = BTreeMap::new();
        for (key, value) in &request.headers {
            let resolved_key = variables::resolve_variables(key, env, "header_key")?;
            let resolved_value = variables::resolve_variables(value, env, "header_value")?;
            headers.insert(resolved_key, resolved_value);
        }

        let body = match &request.body {
            apiclient_core::models::request::RequestBody::Json(val) => {
                let json_str = serde_json::to_string(val)
                    .map_err(|e| ExecutionError::Internal(e.to_string()))?;
                let resolved = variables::resolve_variables(&json_str, env, "body")?;
                Some(resolved.into_bytes())
            }
            apiclient_core::models::request::RequestBody::Text(text) => {
                let resolved = variables::resolve_variables(text, env, "body")?;
                Some(resolved.into_bytes())
            }
            apiclient_core::models::request::RequestBody::None => None,
            _ => None, // TODO: handle form, multipart, binary
        };

        Ok(ResolvedRestRequest {
            method: request.method.to_string(),
            url,
            headers,
            body,
            content_type: request.headers.get("Content-Type").cloned(),
        })
    }

    fn build_receipt(
        &self,
        request: &Request,
        resolved: &ResolvedRestRequest,
        response: &RestResponse,
        assertions: &[AssertionResult],
        env: &ResolvedEnvironment,
    ) -> ExecutionReceipt {
        let request_record = ResolvedRequestRecord {
            method: resolved.method.clone(),
            url: resolved.url.clone(),
            headers: resolved.headers.clone(),
            body: resolved
                .body
                .as_ref()
                .and_then(|b| String::from_utf8(b.clone()).ok()),
            body_size_bytes: resolved.body.as_ref().map(|b| b.len() as u64),
        };

        let response_record = ResponseRecord {
            status: response.status,
            headers: response.headers.clone(),
            body_hash: response.body_hash.clone(),
            body_size_bytes: response.body.len() as u64,
            elapsed_ms: response.elapsed_ms,
        };

        let context = ExecutionContext {
            executed_at: Utc::now(),
            environment: env.name.clone(),
            branch: self.branch.clone(),
            collection_commit: self.commit.clone(),
            machine_id: self.machine_id.clone(),
        };

        // Collect secret header names from the environment for redaction
        let secret_headers: Vec<String> = env
            .variables
            .iter()
            .filter(|(_, v)| v.secret)
            .map(|(k, _)| k.clone())
            .collect();

        ExecutionReceipt::build(
            request.id.clone(),
            request.name.clone(),
            ExecutionProtocol::Rest,
            request_record,
            response_record,
            context,
            assertions.to_vec(),
            &secret_headers,
        )
    }
}
