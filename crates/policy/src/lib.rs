use apiclient_core::models::policy::{
    Policy, PolicyAction, PolicyCondition, PolicyContext, PolicyEvaluation, PolicyRule,
    PolicyViolation,
};
use tracing::debug;

/// Evaluates policies against a request execution context.
///
/// Multiple policies can be loaded (e.g., production-safety + team-rules).
/// Rules are evaluated in order. First block/warn/confirm wins per category.
pub struct PolicyEvaluator {
    policies: Vec<Policy>,
}

impl PolicyEvaluator {
    pub fn new() -> Self {
        Self {
            policies: Vec::new(),
        }
    }

    pub fn add_policy(&mut self, policy: Policy) {
        self.policies.push(policy);
    }

    pub fn with_policies(policies: Vec<Policy>) -> Self {
        Self { policies }
    }

    /// Evaluates all loaded policies against the execution context.
    /// Returns a PolicyEvaluation with any violations found.
    pub fn evaluate(&self, context: &PolicyContext) -> PolicyEvaluation {
        let mut violations = Vec::new();

        for policy in &self.policies {
            for rule in &policy.rules {
                if self.matches_condition(&rule.condition, context) {
                    debug!(
                        "Policy rule matched: {} ({}) — action: {:?}",
                        rule.name, policy.name, rule.action
                    );
                    violations.push(PolicyViolation {
                        rule_name: rule.name.clone(),
                        action: rule.action.clone(),
                        message: rule.message.clone(),
                        policy_name: policy.name.clone(),
                    });
                }
            }
        }

        PolicyEvaluation { violations }
    }

    /// Checks if all specified conditions in a rule match the context.
    /// All specified fields must match (AND logic). Fields left as None are skipped.
    fn matches_condition(&self, condition: &PolicyCondition, context: &PolicyContext) -> bool {
        // Environment match
        if let Some(env) = &condition.environment {
            if context.environment_name.to_lowercase() != env.to_lowercase() {
                return false;
            }
        }

        // Method match (any of the listed methods)
        if let Some(methods) = &condition.method {
            let ctx_method = context.method.to_uppercase();
            if !methods.iter().any(|m| m.to_uppercase() == ctx_method) {
                return false;
            }
        }

        // Missing header check
        if let Some(required_header) = &condition.missing_header {
            let lower = required_header.to_lowercase();
            let has_header = context
                .headers
                .keys()
                .any(|k| k.to_lowercase() == lower);
            if has_header {
                return false; // Header IS present, so "missing_header" condition doesn't match
            }
        }

        // TLS skip verify check
        if let Some(skip) = condition.tls_skip_verify {
            if context.tls_skip_verify != skip {
                return false;
            }
        }

        // URL contains check
        if let Some(pattern) = &condition.url_contains {
            if !context.url.contains(pattern) {
                return false;
            }
        }

        // Tags match (all specified tags must be present)
        if let Some(required_tags) = &condition.tags {
            for tag in required_tags {
                if !context.tags.contains(tag) {
                    return false;
                }
            }
        }

        true
    }
}

impl Default for PolicyEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn production_policy() -> Policy {
        Policy {
            format_version: 1,
            id: "pol_test".into(),
            name: "Production Safety".into(),
            description: None,
            rules: vec![
                PolicyRule {
                    name: "no-write-ops".into(),
                    action: PolicyAction::Block,
                    condition: PolicyCondition {
                        environment: Some("production".into()),
                        method: Some(vec!["DELETE".into(), "PUT".into(), "PATCH".into()]),
                        missing_header: None,
                        tls_skip_verify: None,
                        url_contains: None,
                        tags: None,
                    },
                    message: "Write operations against production require explicit override".into(),
                },
                PolicyRule {
                    name: "enforce-tls".into(),
                    action: PolicyAction::Block,
                    condition: PolicyCondition {
                        environment: Some("production".into()),
                        method: None,
                        missing_header: None,
                        tls_skip_verify: Some(true),
                        url_contains: None,
                        tags: None,
                    },
                    message: "TLS verification cannot be skipped for production".into(),
                },
                PolicyRule {
                    name: "idempotency-required".into(),
                    action: PolicyAction::Warn,
                    condition: PolicyCondition {
                        environment: Some("production".into()),
                        method: Some(vec!["POST".into()]),
                        missing_header: Some("X-Idempotency-Key".into()),
                        tls_skip_verify: None,
                        url_contains: None,
                        tags: None,
                    },
                    message: "POST to production without idempotency key".into(),
                },
            ],
        }
    }

    fn context(env: &str, method: &str, headers: &[(&str, &str)]) -> PolicyContext {
        PolicyContext {
            environment_name: env.into(),
            method: method.into(),
            url: "https://api.example.com/v2/payments".into(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            tls_skip_verify: false,
            tags: vec![],
        }
    }

    #[test]
    fn test_blocks_delete_on_production() {
        let evaluator = PolicyEvaluator::with_policies(vec![production_policy()]);
        let ctx = context("production", "DELETE", &[]);
        let result = evaluator.evaluate(&ctx);
        assert!(result.is_blocked());
    }

    #[test]
    fn test_allows_get_on_production() {
        let evaluator = PolicyEvaluator::with_policies(vec![production_policy()]);
        let ctx = context("production", "GET", &[]);
        let result = evaluator.evaluate(&ctx);
        assert!(!result.is_blocked());
        assert!(!result.has_warnings());
    }

    #[test]
    fn test_allows_delete_on_staging() {
        let evaluator = PolicyEvaluator::with_policies(vec![production_policy()]);
        let ctx = context("staging", "DELETE", &[]);
        let result = evaluator.evaluate(&ctx);
        assert!(!result.is_blocked());
    }

    #[test]
    fn test_warns_on_missing_idempotency() {
        let evaluator = PolicyEvaluator::with_policies(vec![production_policy()]);
        let ctx = context("production", "POST", &[("Content-Type", "application/json")]);
        let result = evaluator.evaluate(&ctx);
        assert!(!result.is_blocked());
        assert!(result.has_warnings());
    }

    #[test]
    fn test_no_warning_with_idempotency_header() {
        let evaluator = PolicyEvaluator::with_policies(vec![production_policy()]);
        let ctx = context(
            "production",
            "POST",
            &[("X-Idempotency-Key", "abc-123")],
        );
        let result = evaluator.evaluate(&ctx);
        assert!(!result.has_warnings());
    }
}
