use std::collections::{BTreeMap, HashSet};

use regex::Regex;
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::models::environment::ResolvedEnvironment;

/// Built-in dynamic variables.
const BUILTIN_UUID: &str = "$uuid";
const BUILTIN_TIMESTAMP: &str = "$timestamp";
const BUILTIN_ISO_TIMESTAMP: &str = "$isoTimestamp";
const BUILTIN_RANDOM_INT: &str = "$randomInt";

/// Resolves {{variable}} placeholders in a string using the resolved environment.
///
/// Supports:
/// - `{{variable_name}}` — replaced from environment
/// - `{{$uuid}}` — generates a UUID v4
/// - `{{$timestamp}}` — Unix timestamp in seconds
/// - `{{$isoTimestamp}}` — ISO 8601 timestamp
/// - `{{$randomInt}}` — random integer 0–1000
///
/// Performs cycle detection to prevent infinite recursion from self-referencing variables.
pub fn resolve_variables(
    template: &str,
    env: &ResolvedEnvironment,
    context: &str,
) -> CoreResult<String> {
    let re = Regex::new(r"\{\{([^}]+)\}\}").unwrap();
    let mut result = template.to_string();
    let mut seen: HashSet<String> = HashSet::new();
    let max_iterations = 10; // prevent infinite expansion

    for _ in 0..max_iterations {
        let mut changed = false;
        let current = result.clone();

        result = re
            .replace_all(&current, |caps: &regex::Captures| {
                let var_name = caps[1].trim();
                changed = true;

                // Check for built-in dynamic variables
                match var_name {
                    BUILTIN_UUID => Uuid::new_v4().to_string(),
                    BUILTIN_TIMESTAMP => chrono::Utc::now().timestamp().to_string(),
                    BUILTIN_ISO_TIMESTAMP => chrono::Utc::now().to_rfc3339(),
                    BUILTIN_RANDOM_INT => {
                        use std::time::SystemTime;
                        let t = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap_or_default()
                            .subsec_nanos();
                        (t % 1001).to_string()
                    }
                    name => {
                        if seen.contains(name) {
                            // Cycle detected — leave placeholder unresolved
                            return format!("{{{{{}}}}}", name);
                        }

                        if let Some(var) = env.variables.get(name) {
                            seen.insert(name.to_string());
                            var.value.clone()
                        } else {
                            // Return placeholder as-is — will be caught by validation
                            format!("{{{{{}}}}}", name)
                        }
                    }
                }
            })
            .to_string();

        if !changed {
            break;
        }

        // Check if any unresolved placeholders remain that reference env vars
        let remaining: Vec<String> = re
            .captures_iter(&result)
            .map(|c| c[1].trim().to_string())
            .filter(|name| !name.starts_with('$'))
            .filter(|name| !seen.contains(name.as_str()))
            .collect();

        if remaining.is_empty() {
            break;
        }
    }

    Ok(result)
}

/// Checks if a string contains unresolved variable placeholders.
pub fn has_unresolved_variables(s: &str) -> Vec<String> {
    let re = Regex::new(r"\{\{([^}$][^}]*)\}\}").unwrap();
    re.captures_iter(s)
        .map(|c| c[1].trim().to_string())
        .collect()
}

/// Resolves all variables in a BTreeMap of strings (headers, metadata).
pub fn resolve_map(
    map: &BTreeMap<String, String>,
    env: &ResolvedEnvironment,
    context: &str,
) -> CoreResult<BTreeMap<String, String>> {
    let mut resolved = BTreeMap::new();
    for (key, value) in map {
        let resolved_key = resolve_variables(key, env, context)?;
        let resolved_value = resolve_variables(value, env, context)?;
        resolved.insert(resolved_key, resolved_value);
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::environment::{ResolvedVariable, VariableSource};

    fn test_env() -> ResolvedEnvironment {
        let mut vars = BTreeMap::new();
        vars.insert(
            "base_url".into(),
            ResolvedVariable {
                value: "https://api.example.com".into(),
                secret: false,
                source: VariableSource::Environment("staging".into()),
            },
        );
        vars.insert(
            "token".into(),
            ResolvedVariable {
                value: "sk_test_123".into(),
                secret: true,
                source: VariableSource::Environment("staging".into()),
            },
        );
        ResolvedEnvironment {
            name: "staging".into(),
            variables: vars,
        }
    }

    #[test]
    fn test_basic_substitution() {
        let env = test_env();
        let result = resolve_variables("{{base_url}}/v2/payments", &env, "url").unwrap();
        assert_eq!(result, "https://api.example.com/v2/payments");
    }

    #[test]
    fn test_multiple_variables() {
        let env = test_env();
        let result =
            resolve_variables("Bearer {{token}} for {{base_url}}", &env, "header").unwrap();
        assert_eq!(result, "Bearer sk_test_123 for https://api.example.com");
    }

    #[test]
    fn test_builtin_uuid() {
        let env = test_env();
        let result = resolve_variables("{{$uuid}}", &env, "header").unwrap();
        assert_eq!(result.len(), 36); // UUID v4 format
        assert!(Uuid::parse_str(&result).is_ok());
    }

    #[test]
    fn test_unresolved_preserved() {
        let env = test_env();
        let result =
            resolve_variables("{{base_url}}/{{nonexistent}}", &env, "url").unwrap();
        assert_eq!(result, "https://api.example.com/{{nonexistent}}");
    }

    #[test]
    fn test_has_unresolved() {
        let unresolved = has_unresolved_variables("{{base_url}}/{{missing}}");
        assert_eq!(unresolved, vec!["base_url", "missing"]);
    }
}
