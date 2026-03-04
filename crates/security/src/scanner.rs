//! Secret scanner — detects potential secrets in collection files.
//!
//! Runs as part of the pre-commit hook or `apiclient lint` to prevent
//! accidentally committing API keys, tokens, or passwords in plaintext.
//!
//! Architecture: Only scans non-secret environment variables and request fields.
//! Variables marked `secret: true` are expected to be encrypted, not scanned.

use regex::Regex;
use std::path::Path;
use tracing::warn;

use crate::{SecurityError, SecurityResult};

/// A detected secret leak.
#[derive(Debug, Clone)]
pub struct SecretFinding {
    pub file: String,
    pub line: usize,
    pub pattern_name: String,
    pub matched_text: String,
}

/// Scans files for potential secret leaks using pattern matching.
pub struct SecretScanner {
    patterns: Vec<SecretPattern>,
}

struct SecretPattern {
    name: String,
    regex: Regex,
}

impl SecretScanner {
    pub fn new() -> Self {
        let patterns = vec![
		("AWS Access Key", r"AKIA[0-9A-Z]{16}"),
		("AWS Secret Key", r"(?i)aws_secret_access_key\s*[=:]\s*[A-Za-z0-9/+=]{40}"),
		("Generic API Key", r#"(?i)(api[_-]?key|apikey)\s*[=:]\s*['"]?[A-Za-z0-9_\-]{20,}"#),
		("Bearer Token", r"(?i)bearer\s+[A-Za-z0-9\-_.~+/]+=*"),
		("Private Key", r"-----BEGIN (RSA |EC |DSA )?PRIVATE KEY-----"),
		("GitHub Token", r"gh[pousr]_[A-Za-z0-9_]{36,}"),
		("Slack Token", r"xox[baprs]-[0-9]{10,}-[A-Za-z0-9]{10,}"),
		("Password in Value", r#""password"\s*:\s*"[^"]{8,}""#),
		("JWT Token", r"eyJ[A-Za-z0-9_-]*\.eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]+"),
		("Stripe Key", r"(?:sk|pk)_(test|live)_[0-9a-zA-Z]{24,}"),
	];

        Self {
            patterns: patterns
                .into_iter()
                .map(|(name, pattern)| SecretPattern {
                    name: name.to_string(),
                    regex: Regex::new(pattern).expect("valid secret scanner regex"),
                })
                .collect(),
        }
    }

    /// Scans a single file's content for potential secrets.
    pub fn scan_content(&self, file_path: &str, content: &str) -> Vec<SecretFinding> {
        let mut findings = Vec::new();

        for (line_num, line) in content.lines().enumerate() {
            // Skip comment lines
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }

            for pattern in &self.patterns {
                if let Some(m) = pattern.regex.find(line) {
                    // Redact the matched text for reporting (show first/last 4 chars)
                    let matched = m.as_str();
                    let redacted = if matched.len() > 12 {
                        format!(
                            "{}...{}",
                            &matched[..4],
                            &matched[matched.len() - 4..]
                        )
                    } else {
                        "***".to_string()
                    };

                    findings.push(SecretFinding {
                        file: file_path.to_string(),
                        line: line_num + 1,
                        pattern_name: pattern.name.clone(),
                        matched_text: redacted,
                    });
                }
            }
        }

        findings
    }

    /// Scans all .jsonc files in a directory tree. Skips .local/ and .apiclient/cache/.
    pub fn scan_directory(&self, root: &Path) -> SecurityResult<Vec<SecretFinding>> {
        let mut all_findings = Vec::new();

        let walker = walkdir(root)?;
        for entry in walker {
            let content = std::fs::read_to_string(&entry)
                .map_err(|e| SecurityError::SecretFound(format!("Cannot read {}: {}", entry.display(), e)))?;

            let relative = entry
                .strip_prefix(root)
                .unwrap_or(&entry)
                .display()
                .to_string();

            let findings = self.scan_content(&relative, &content);
            if !findings.is_empty() {
                warn!(
                    "Secret scanner found {} potential leak(s) in {}",
                    findings.len(),
                    relative
                );
            }
            all_findings.extend(findings);
        }

        Ok(all_findings)
    }
}

impl Default for SecretScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Walks a directory, returning .jsonc files, skipping .local/, .apiclient/cache/, .git/.
fn walkdir(root: &Path) -> SecurityResult<Vec<std::path::PathBuf>> {
    let mut files = Vec::new();
    walk_recursive(root, root, &mut files)?;
    Ok(files)
}

fn walk_recursive(
    root: &Path,
    dir: &Path,
    files: &mut Vec<std::path::PathBuf>,
) -> SecurityResult<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| SecurityError::SecretFound(format!("Cannot read directory {}: {}", dir.display(), e)))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        // Skip ignored directories
        if path.is_dir() {
            if name == ".git" || name == ".local" || name == "node_modules" || name == "target" {
                continue;
            }
            if path.ends_with(".apiclient/cache") {
                continue;
            }
            walk_recursive(root, &path, files)?;
        } else if name.ends_with(".jsonc") || name.ends_with(".json") {
            files.push(path);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_aws_key() {
        let scanner = SecretScanner::new();
        let content = r#"{"headers": {"X-Api-Key": "AKIAIOSFODNN7EXAMPLE"}}"#;
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(!findings.is_empty());
        assert_eq!(findings[0].pattern_name, "AWS Access Key");
    }

    #[test]
    fn test_detects_github_token() {
        let scanner = SecretScanner::new();
        let content = r#"{"token": "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghij"}"#;
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(findings.iter().any(|f| f.pattern_name == "GitHub Token"));
    }

    #[test]
    fn test_ignores_comments() {
        let scanner = SecretScanner::new();
        let content = "// AKIAIOSFODNN7EXAMPLE\n{\"safe\": true}";
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(findings.is_empty());
    }

    #[test]
    fn test_detects_jwt() {
        let scanner = SecretScanner::new();
        let content = r#"{"auth": "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"}"#;
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(findings.iter().any(|f| f.pattern_name == "JWT Token"));
    }

    #[test]
    fn test_redacts_matched_text() {
        let scanner = SecretScanner::new();
        let content = r#"{"key": "AKIAIOSFODNN7EXAMPLE"}"#;
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(!findings.is_empty());
        // Should be redacted, not full key
        assert!(!findings[0].matched_text.contains("IOSFODNN7"));
    }

    #[test]
    fn test_clean_file_no_findings() {
        let scanner = SecretScanner::new();
        let content = r#"{
  "name": "Get Users",
  "method": "GET",
  "url": "{{base_url}}/api/users",
  "headers": {
    "Accept": "application/json"
  }
}"#;
        let findings = scanner.scan_content("test.jsonc", content);
        assert!(findings.is_empty());
    }
}
