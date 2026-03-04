use std::path::{Path, PathBuf};

use apiclient_core::models::environment::Environment;
use apiclient_core::models::policy::Policy;
use apiclient_core::models::request::Request;
use apiclient_core::models::grpc::GrpcRequest;
use apiclient_core::serializer::CanonicalSerializer;

use crate::error::{StorageError, StorageResult};

/// Writes collection files to disk using canonical serialization.
///
/// ALL file writes go through this writer to ensure:
/// 1. Deterministic output (sorted keys, canonical format)
/// 2. Atomic writes (write to temp file, then rename)
/// 3. Correct directory structure
pub struct CollectionWriter {
    root: PathBuf,
}

impl CollectionWriter {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Writes a REST request to its canonical path under requests/.
    pub fn write_request(&self, folder: &str, request: &Request) -> StorageResult<PathBuf> {
        request.validate().map_err(StorageError::Core)?;
        let dir = self.root.join("requests").join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(request.filename());
        self.atomic_write(&path, request)?;
        Ok(path)
    }

    /// Writes a gRPC request to its canonical path.
    pub fn write_grpc_request(
        &self,
        folder: &str,
        request: &GrpcRequest,
    ) -> StorageResult<PathBuf> {
        request.validate().map_err(StorageError::Core)?;
        let dir = self.root.join("requests").join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(request.filename());
        self.atomic_write(&path, request)?;
        Ok(path)
    }

    /// Writes an environment file.
    pub fn write_environment(&self, env: &Environment) -> StorageResult<PathBuf> {
        env.validate().map_err(StorageError::Core)?;
        let dir = self.root.join("environments");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(env.filename());
        self.atomic_write(&path, env)?;
        Ok(path)
    }

    /// Writes a policy file.
    pub fn write_policy(&self, policy: &Policy) -> StorageResult<PathBuf> {
        policy.validate().map_err(StorageError::Core)?;
        let dir = self.root.join("policies");
        std::fs::create_dir_all(&dir)?;
        let slug = policy.name.to_lowercase().replace(' ', "-");
        let path = dir.join(format!("{}.policy.jsonc", slug));
        self.atomic_write(&path, policy)?;
        Ok(path)
    }

    /// Initializes a new collection directory with default structure.
    pub fn init_collection(&self, name: &str) -> StorageResult<()> {
        let meta = apiclient_core::models::collection::CollectionMetadata {
            format_version: 1,
            name: name.to_string(),
            description: None,
            version: Some("0.1.0".to_string()),
        };

        // Create directory structure
        std::fs::create_dir_all(self.root.join("requests"))?;
        std::fs::create_dir_all(self.root.join("environments"))?;
        std::fs::create_dir_all(self.root.join("policies"))?;
        std::fs::create_dir_all(self.root.join("schemas/openapi"))?;
        std::fs::create_dir_all(self.root.join("schemas/proto"))?;
        std::fs::create_dir_all(self.root.join("scripts/pre-request"))?;
        std::fs::create_dir_all(self.root.join("scripts/post-response"))?;
        std::fs::create_dir_all(self.root.join(".apiclient/cache"))?;
        std::fs::create_dir_all(self.root.join(".local/drafts"))?;

        // Write collection.jsonc
        self.atomic_write(&self.root.join("collection.jsonc"), &meta)?;

        // Write .gitignore
        std::fs::write(
            self.root.join(".gitignore"),
            ".apiclient/config.jsonc\n\
             .apiclient/cache/\n\
             .local/\n\
             *.key\n\
             *.pem\n\
             !schemas/certs/*.pem\n",
        )?;

        // Write .gitattributes with merge driver registration
        std::fs::write(
            self.root.join(".gitattributes"),
            "*.request.jsonc merge=apiclient-semantic\n\
             *.grpc.jsonc merge=apiclient-semantic\n\
             *.env.jsonc merge=apiclient-semantic\n\
             *.chain.jsonc merge=apiclient-semantic\n",
        )?;

        // Write base environment
        let mut base_env = Environment::new("Base");
        base_env.id = "env_base".to_string();
        base_env.description = Some("Shared base variables inherited by all environments".into());
        self.write_environment(&base_env)?;

        Ok(())
    }

    /// Atomic write: write to a temp file, then rename.
    /// This prevents partial writes from corrupting files.
    fn atomic_write<T: serde::Serialize>(&self, path: &Path, value: &T) -> StorageResult<()> {
        let content = CanonicalSerializer::to_bytes(value).map_err(StorageError::Core)?;
        let temp_path = path.with_extension("tmp");
        std::fs::write(&temp_path, &content)?;
        std::fs::rename(&temp_path, path)?;
        Ok(())
    }
}
