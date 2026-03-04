use uuid::Uuid;

/// ID prefix conventions:
/// - req_  → REST request
/// - grpc_ → gRPC request
/// - env_  → environment
/// - pol_  → policy
/// - chn_  → chain
/// - rcpt_ → execution receipt
/// - asrt_ → assertion

pub fn generate_request_id() -> String {
    format!("req_{}", short_uuid())
}

pub fn generate_grpc_id() -> String {
    format!("grpc_{}", short_uuid())
}

pub fn generate_environment_id() -> String {
    format!("env_{}", short_uuid())
}

pub fn generate_policy_id() -> String {
    format!("pol_{}", short_uuid())
}

pub fn generate_receipt_id() -> String {
    format!("rcpt_{}", short_uuid())
}

pub fn generate_chain_id() -> String {
    format!("chn_{}", short_uuid())
}

/// Generates a short 12-character hex ID from a UUID v4.
/// This balances uniqueness with readability in file names.
/// Collision probability: ~1 in 2^48 — sufficient for per-repo scoping.
fn short_uuid() -> String {
    let uuid = Uuid::new_v4();
    let bytes = uuid.as_bytes();
    hex::encode(&bytes[..6])
}

/// Validates that an ID matches the expected prefix pattern.
/// Accepts prefix + any combination of alphanumeric, underscore, hyphen characters.
/// Examples: "env_base", "req_login_form", "env_a1b2c3d4e5f6"
pub fn validate_id(id: &str, expected_prefix: &str) -> bool {
    id.starts_with(expected_prefix)
        && id.len() > expected_prefix.len()
        && id[expected_prefix.len()..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_id_generation() {
        let id = generate_request_id();
        assert!(id.starts_with("req_"));
        assert_eq!(id.len(), 4 + 12); // prefix + 12 hex chars
        assert!(validate_id(&id, "req_"));
    }

    #[test]
    fn test_human_readable_ids() {
        assert!(validate_id("env_base", "env_"));
        assert!(validate_id("env_staging", "env_"));
        assert!(validate_id("req_login-form", "req_"));
        assert!(validate_id("pol_production-safety", "pol_"));
        assert!(!validate_id("env_", "env_")); // empty after prefix
        assert!(!validate_id("req_hello world", "req_")); // spaces not allowed
        assert!(!validate_id("wrong_prefix", "env_")); // wrong prefix
    }

    #[test]
    fn test_uniqueness() {
        let ids: Vec<String> = (0..1000).map(|_| generate_request_id()).collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(ids.len(), unique.len());
    }
}
