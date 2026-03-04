use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id;

/// Action to take when a policy rule matches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    /// Block execution entirely.
    Block,
    /// Show a warning but allow override.
    Warn,
    /// Require explicit confirmation (UI prompt).
    Confirm,
}

/// Condition for a policy rule. All specified fields must match (AND logic).
/// Fields left as None are not checked.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PolicyCondition {
    /// Match if the active environment name equals this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,

    /// Match if the HTTP method is in this list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<Vec<String>>,

    /// Match if a required header is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_header: Option<String>,

    /// Match if TLS verification is skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_skip_verify: Option<bool>,

    /// Match if URL contains this pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_contains: Option<String>,

    /// Match if request has specific tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

/// A single policy rule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PolicyRule {
    pub name: String,
    pub action: PolicyAction,
    pub condition: PolicyCondition,
    pub message: String,
}

/// A policy file containing multiple rules.
///
/// Stored as: `policies/{name}.policy.jsonc`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Policy {
    #[serde(default = "default_format_version")]
    pub format_version: u32,

    pub id: String,
    pub name: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    pub rules: Vec<PolicyRule>,
}

fn default_format_version() -> u32 {
    1
}

/// The result of evaluating all policies against a request context.
#[derive(Debug, Clone)]
pub struct PolicyEvaluation {
    pub violations: Vec<PolicyViolation>,
}

#[derive(Debug, Clone)]
pub struct PolicyViolation {
    pub rule_name: String,
    pub action: PolicyAction,
    pub message: String,
    pub policy_name: String,
}

impl PolicyEvaluation {
    pub fn is_blocked(&self) -> bool {
        self.violations
            .iter()
            .any(|v| v.action == PolicyAction::Block)
    }

    pub fn has_warnings(&self) -> bool {
        self.violations
            .iter()
            .any(|v| v.action == PolicyAction::Warn)
    }

    pub fn requires_confirmation(&self) -> bool {
        self.violations
            .iter()
            .any(|v| v.action == PolicyAction::Confirm)
    }
}

impl Policy {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: 1,
            id: id::generate_policy_id(),
            name: name.into(),
            description: None,
            rules: Vec::new(),
        }
    }

    pub fn add_rule(&mut self, rule: PolicyRule) {
        self.rules.push(rule);
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation {
                field: "name".into(),
                message: "Policy name cannot be empty".into(),
            });
        }
        for rule in &self.rules {
            if rule.name.trim().is_empty() {
                return Err(CoreError::Validation {
                    field: "rule.name".into(),
                    message: "Rule name cannot be empty".into(),
                });
            }
            if rule.message.trim().is_empty() {
                return Err(CoreError::Validation {
                    field: "rule.message".into(),
                    message: "Rule message cannot be empty".into(),
                });
            }
        }
        Ok(())
    }
}

/// Context passed to the policy evaluator. Populated from the resolved request.
#[derive(Debug, Clone)]
pub struct PolicyContext {
    pub environment_name: String,
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub tls_skip_verify: bool,
    pub tags: Vec<String>,
}
