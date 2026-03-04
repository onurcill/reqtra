use serde::Serialize;
use serde_json::Value;

use crate::error::CoreResult;

/// Canonical serializer that produces deterministic JSONC output.
///
/// Guarantees:
/// - Object keys are always sorted alphabetically (recursive)
/// - 2-space indentation
/// - No trailing whitespace
/// - Single trailing newline
/// - No Unicode escapes for ASCII characters
/// - Consistent number formatting (no unnecessary .0 on integers)
///
/// This is the ONLY serializer used for writing collection files.
/// Using serde_json::to_string_pretty directly is forbidden — it doesn't sort keys.
pub struct CanonicalSerializer;

impl CanonicalSerializer {
    /// Serializes any serde-compatible type to a canonical JSON string.
    pub fn to_string<T: Serialize>(value: &T) -> CoreResult<String> {
        let json_value = serde_json::to_value(value)?;
        let sorted = Self::sort_value(&json_value);
        let mut output = Self::format_value(&sorted, 0);
        output.push('\n'); // trailing newline
        Ok(output)
    }

    /// Serializes to bytes (for file writing).
    pub fn to_bytes<T: Serialize>(value: &T) -> CoreResult<Vec<u8>> {
        Ok(Self::to_string(value)?.into_bytes())
    }

    /// Recursively sorts all object keys in a JSON value.
    fn sort_value(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                // BTreeMap iteration is already sorted, but serde_json::Map is insertion-ordered.
                // We convert to BTreeMap to guarantee sorted output.
                let sorted: serde_json::Map<String, Value> = map
                    .iter()
                    .map(|(k, v)| (k.clone(), Self::sort_value(v)))
                    .collect::<std::collections::BTreeMap<_, _>>()
                    .into_iter()
                    .collect();
                Value::Object(sorted)
            }
            Value::Array(arr) => {
                Value::Array(arr.iter().map(|v| Self::sort_value(v)).collect())
            }
            other => other.clone(),
        }
    }

    /// Formats a JSON value with canonical indentation.
    fn format_value(value: &Value, indent: usize) -> String {
        match value {
            Value::Object(map) if map.is_empty() => "{}".to_string(),
            Value::Object(map) => {
                let inner_indent = indent + 2;
                let entries: Vec<String> = map
                    .iter()
                    .map(|(k, v)| {
                        let key = Self::format_string(k);
                        let val = Self::format_value(v, inner_indent);
                        format!("{:indent$}{}: {}", "", key, val, indent = inner_indent)
                    })
                    .collect();
                format!("{{\n{}\n{:indent$}}}", entries.join(",\n"), "", indent = indent)
            }
            Value::Array(arr) if arr.is_empty() => "[]".to_string(),
            Value::Array(arr) => {
                // For simple arrays (all primitives), use compact single-line format
                // if total length is short enough.
                if arr.len() <= 5 && arr.iter().all(|v| Self::is_primitive(v)) {
                    let items: Vec<String> = arr
                        .iter()
                        .map(|v| Self::format_value(v, 0))
                        .collect();
                    let compact = format!("[{}]", items.join(", "));
                    if compact.len() <= 80 {
                        return compact;
                    }
                }

                let inner_indent = indent + 2;
                let entries: Vec<String> = arr
                    .iter()
                    .map(|v| {
                        format!(
                            "{:indent$}{}",
                            "",
                            Self::format_value(v, inner_indent),
                            indent = inner_indent
                        )
                    })
                    .collect();
                format!("[\n{}\n{:indent$}]", entries.join(",\n"), "", indent = indent)
            }
            Value::String(s) => Self::format_string(s),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Null => "null".to_string(),
        }
    }

    /// Formats a string with proper JSON escaping, avoiding unnecessary Unicode escapes.
    fn format_string(s: &str) -> String {
        let mut result = String::with_capacity(s.len() + 2);
        result.push('"');
        for c in s.chars() {
            match c {
                '"' => result.push_str("\\\""),
                '\\' => result.push_str("\\\\"),
                '\n' => result.push_str("\\n"),
                '\r' => result.push_str("\\r"),
                '\t' => result.push_str("\\t"),
                c if c.is_control() => {
                    result.push_str(&format!("\\u{:04x}", c as u32));
                }
                c => result.push(c),
            }
        }
        result.push('"');
        result
    }

    fn is_primitive(value: &Value) -> bool {
        matches!(
            value,
            Value::String(_) | Value::Number(_) | Value::Bool(_) | Value::Null
        )
    }
}

/// Parses JSONC (JSON with comments) by stripping comments before parsing.
pub fn parse_jsonc(input: &str) -> CoreResult<Value> {
    let stripped = strip_jsonc_comments(input);
    Ok(serde_json::from_str(&stripped)?)
}

/// Strips single-line (//) and multi-line (/* */) comments from JSONC.
/// Preserves strings that contain // or /* sequences.
fn strip_jsonc_comments(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_string = false;

    while i < len {
        if in_string {
            result.push(chars[i]);
            if chars[i] == '\\' && i + 1 < len {
                result.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if chars[i] == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if chars[i] == '"' {
            in_string = true;
            result.push(chars[i]);
            i += 1;
            continue;
        }

        // Single-line comment
        if chars[i] == '/' && i + 1 < len && chars[i + 1] == '/' {
            // Skip to end of line
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Multi-line comment
        if chars[i] == '/' && i + 1 < len && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2; // skip */
            }
            continue;
        }

        result.push(chars[i]);
        i += 1;
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_sorted_keys() {
        let val = json!({
            "zebra": 1,
            "apple": 2,
            "mango": { "z": true, "a": false }
        });
        let output = CanonicalSerializer::format_value(
            &CanonicalSerializer::sort_value(&val),
            0,
        );
        let apple_pos = output.find("apple").unwrap();
        let mango_pos = output.find("mango").unwrap();
        let zebra_pos = output.find("zebra").unwrap();
        assert!(apple_pos < mango_pos);
        assert!(mango_pos < zebra_pos);

        // Nested keys also sorted
        let a_pos = output.find("\"a\"").unwrap();
        let z_pos = output.find("\"z\"").unwrap();
        assert!(a_pos < z_pos);
    }

    #[test]
    fn test_determinism() {
        let val = json!({
            "url": "/api/test",
            "method": "GET",
            "headers": { "B": "2", "A": "1" }
        });
        let out1 = CanonicalSerializer::format_value(
            &CanonicalSerializer::sort_value(&val),
            0,
        );
        let out2 = CanonicalSerializer::format_value(
            &CanonicalSerializer::sort_value(&val),
            0,
        );
        assert_eq!(out1, out2);
    }

    #[test]
    fn test_strip_comments() {
        let input = r#"{
  // This is a comment
  "name": "test",
  /* Multi-line
     comment */
  "url": "https://example.com" // inline comment
}"#;
        let result: Value = parse_jsonc(input).unwrap();
        assert_eq!(result["name"], "test");
        assert_eq!(result["url"], "https://example.com");
    }

    #[test]
    fn test_comments_in_strings_preserved() {
        let input = r#"{"url": "https://example.com/path // not a comment"}"#;
        let result: Value = parse_jsonc(input).unwrap();
        assert_eq!(result["url"], "https://example.com/path // not a comment");
    }

    #[test]
    fn test_trailing_newline() {
        let val = json!({"a": 1});
        let output = CanonicalSerializer::to_string(&val).unwrap();
        assert!(output.ends_with('\n'));
        assert!(!output.ends_with("\n\n"));
    }

    #[test]
    fn test_compact_arrays() {
        let val = json!({"codes": [200, 201, 204]});
        let output = CanonicalSerializer::to_string(&val).unwrap();
        assert!(output.contains("[200, 201, 204]"));
    }
}
