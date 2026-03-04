use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single change detected between two versions of a collection file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DiffChange {
    FieldAdded {
        path: String,
        value: Value,
    },
    FieldRemoved {
        path: String,
        value: Value,
    },
    FieldChanged {
        path: String,
        old_value: Value,
        new_value: Value,
    },
}

impl std::fmt::Display for DiffChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiffChange::FieldAdded { path, value } => {
                write!(f, "+ {}: {}", path, value)
            }
            DiffChange::FieldRemoved { path, value } => {
                write!(f, "- {}: {}", path, value)
            }
            DiffChange::FieldChanged {
                path,
                old_value,
                new_value,
            } => {
                write!(f, "~ {}: {} → {}", path, old_value, new_value)
            }
        }
    }
}

/// Result of diffing two versions of a collection entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticDiff {
    pub entity_id: String,
    pub entity_name: String,
    pub entity_type: String,
    pub changes: Vec<DiffChange>,
}

impl SemanticDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn summary(&self) -> String {
        let added = self
            .changes
            .iter()
            .filter(|c| matches!(c, DiffChange::FieldAdded { .. }))
            .count();
        let removed = self
            .changes
            .iter()
            .filter(|c| matches!(c, DiffChange::FieldRemoved { .. }))
            .count();
        let changed = self
            .changes
            .iter()
            .filter(|c| matches!(c, DiffChange::FieldChanged { .. }))
            .count();

        format!(
            "{} ({}): +{} -{} ~{}",
            self.entity_name, self.entity_type, added, removed, changed
        )
    }
}

/// Computes a structural diff between two JSON values.
///
/// Unlike text-based diffs, this produces field-level changes:
/// - "url changed from /v1/pay to /v2/pay"
/// - "header X-Version was added with value 2"
/// - "assertion[0].target changed from 200 to 201"
///
/// This is the core of the semantic diff engine described in architecture.md.
pub fn diff_json(old: &Value, new: &Value) -> Vec<DiffChange> {
    let mut changes = Vec::new();
    diff_recursive(old, new, String::new(), &mut changes);
    changes
}

fn diff_recursive(old: &Value, new: &Value, path: String, changes: &mut Vec<DiffChange>) {
    if old == new {
        return;
    }

    match (old, new) {
        (Value::Object(old_map), Value::Object(new_map)) => {
            // Check for removed keys
            for key in old_map.keys() {
                if !new_map.contains_key(key) {
                    let field_path = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{}.{}", path, key)
                    };
                    changes.push(DiffChange::FieldRemoved {
                        path: field_path,
                        value: old_map[key].clone(),
                    });
                }
            }

            // Check for added and changed keys
            for (key, new_val) in new_map {
                let field_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{}.{}", path, key)
                };

                match old_map.get(key) {
                    None => {
                        changes.push(DiffChange::FieldAdded {
                            path: field_path,
                            value: new_val.clone(),
                        });
                    }
                    Some(old_val) => {
                        diff_recursive(old_val, new_val, field_path, changes);
                    }
                }
            }
        }
        (Value::Array(old_arr), Value::Array(new_arr)) => {
            let max_len = old_arr.len().max(new_arr.len());
            for i in 0..max_len {
                let elem_path = format!("{}[{}]", path, i);
                match (old_arr.get(i), new_arr.get(i)) {
                    (Some(old_val), Some(new_val)) => {
                        diff_recursive(old_val, new_val, elem_path, changes);
                    }
                    (None, Some(new_val)) => {
                        changes.push(DiffChange::FieldAdded {
                            path: elem_path,
                            value: new_val.clone(),
                        });
                    }
                    (Some(old_val), None) => {
                        changes.push(DiffChange::FieldRemoved {
                            path: elem_path,
                            value: old_val.clone(),
                        });
                    }
                    (None, None) => unreachable!(),
                }
            }
        }
        _ => {
            // Leaf value changed
            changes.push(DiffChange::FieldChanged {
                path,
                old_value: old.clone(),
                new_value: new.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_field_changed() {
        let old = json!({"url": "/v1/payments", "method": "GET"});
        let new = json!({"url": "/v2/payments", "method": "GET"});
        let changes = diff_json(&old, &new);
        assert_eq!(changes.len(), 1);
        assert!(matches!(&changes[0], DiffChange::FieldChanged { path, .. } if path == "url"));
    }

    #[test]
    fn test_field_added_and_removed() {
        let old = json!({"headers": {"A": "1", "B": "2"}});
        let new = json!({"headers": {"A": "1", "C": "3"}});
        let changes = diff_json(&old, &new);
        assert_eq!(changes.len(), 2);

        let removed = changes.iter().any(|c| matches!(c, DiffChange::FieldRemoved { path, .. } if path == "headers.B"));
        let added = changes.iter().any(|c| matches!(c, DiffChange::FieldAdded { path, .. } if path == "headers.C"));
        assert!(removed);
        assert!(added);
    }

    #[test]
    fn test_nested_change() {
        let old = json!({"body": {"content": {"amount": 100}}});
        let new = json!({"body": {"content": {"amount": 200}}});
        let changes = diff_json(&old, &new);
        assert_eq!(changes.len(), 1);
        assert!(matches!(&changes[0], DiffChange::FieldChanged { path, .. } if path == "body.content.amount"));
    }

    #[test]
    fn test_no_changes() {
        let val = json!({"url": "/test", "method": "GET"});
        let changes = diff_json(&val, &val);
        assert!(changes.is_empty());
    }

    #[test]
    fn test_array_changes() {
        let old = json!({"tags": ["payments", "write"]});
        let new = json!({"tags": ["payments", "read"]});
        let changes = diff_json(&old, &new);
        assert_eq!(changes.len(), 1);
        assert!(matches!(&changes[0], DiffChange::FieldChanged { path, .. } if path == "tags[1]"));
    }
}
