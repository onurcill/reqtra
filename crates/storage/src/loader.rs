use std::path::{Path, PathBuf};

use apiclient_core::models::collection::{CollectionEntry, CollectionEntryType, CollectionMetadata};
use apiclient_core::models::environment::Environment;
use apiclient_core::models::policy::Policy;
use apiclient_core::models::request::Request;
use apiclient_core::models::grpc::GrpcRequest;
use apiclient_core::serializer::parse_jsonc;
use tracing::{debug, warn};

use crate::error::{StorageError, StorageResult};

/// Loads collection files from disk. Stateless — each method reads from the filesystem.
pub struct CollectionLoader {
    root: PathBuf,
}

impl CollectionLoader {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Loads the collection metadata from `collection.jsonc`.
    pub fn load_metadata(&self) -> StorageResult<CollectionMetadata> {
        let path = self.root.join("collection.jsonc");
        self.parse_file(&path)
    }

    /// Loads a REST request from its file path (relative to collection root).
    pub fn load_request(&self, relative_path: &str) -> StorageResult<Request> {
        let path = self.root.join(relative_path);
        let req: Request = self.parse_file(&path)?;
        req.validate().map_err(StorageError::Core)?;
        Ok(req)
    }

    /// Loads a gRPC request from its file path.
    pub fn load_grpc_request(&self, relative_path: &str) -> StorageResult<GrpcRequest> {
        let path = self.root.join(relative_path);
        let req: GrpcRequest = self.parse_file(&path)?;
        req.validate().map_err(StorageError::Core)?;
        Ok(req)
    }

    /// Loads an environment from its file path.
    pub fn load_environment(&self, relative_path: &str) -> StorageResult<Environment> {
        let path = self.root.join(relative_path);
        let env: Environment = self.parse_file(&path)?;
        env.validate().map_err(StorageError::Core)?;
        Ok(env)
    }

    /// Loads a policy from its file path.
    pub fn load_policy(&self, relative_path: &str) -> StorageResult<Policy> {
        let path = self.root.join(relative_path);
        let pol: Policy = self.parse_file(&path)?;
        pol.validate().map_err(StorageError::Core)?;
        Ok(pol)
    }

    /// Scans the collection directory and builds a flat list of entries.
    /// This is the initial full scan — subsequent updates use the file watcher.
    pub fn scan_entries(&self) -> StorageResult<Vec<CollectionEntry>> {
        let mut entries = Vec::new();

        // Scan requests/
        let requests_dir = self.root.join("requests");
        if requests_dir.exists() {
            self.scan_directory(&requests_dir, &mut entries)?;
        }

        // Scan environments/
        let env_dir = self.root.join("environments");
        if env_dir.exists() {
            self.scan_environments(&env_dir, &mut entries)?;
        }

        // Scan policies/
        let policy_dir = self.root.join("policies");
        if policy_dir.exists() {
            self.scan_glob(&policy_dir, "*.policy.jsonc", CollectionEntryType::Policy, &mut entries)?;
        }

        debug!("Scanned {} entries from {}", entries.len(), self.root.display());
        Ok(entries)
    }

    /// Loads all environments in the environments/ directory and resolves inheritance.
    pub fn load_all_environments(&self) -> StorageResult<Vec<Environment>> {
        let env_dir = self.root.join("environments");
        if !env_dir.exists() {
            return Ok(Vec::new());
        }

        let mut envs = Vec::new();
        for entry in std::fs::read_dir(&env_dir)? {
            let entry = entry?;
            let path = entry.path();
            if let Some(ext) = path.extension() {
                if ext == "jsonc" {
                    let name = path.file_name().unwrap().to_string_lossy();
                    if name.ends_with(".env.jsonc") || name.ends_with(".env.enc.jsonc") {
                        let relative = path.strip_prefix(&self.root).unwrap().to_string_lossy().to_string();
                        match self.load_environment(&relative) {
                            Ok(env) => envs.push(env),
                            Err(e) => warn!("Failed to load environment {}: {}", relative, e),
                        }
                    }
                }
            }
        }
        Ok(envs)
    }

    // --- Private helpers ---

    fn parse_file<T: serde::de::DeserializeOwned>(&self, path: &Path) -> StorageResult<T> {
        if !path.exists() {
            return Err(StorageError::FileNotFound(path.display().to_string()));
        }

        let content = std::fs::read_to_string(path)?;
        let value = parse_jsonc(&content).map_err(|e| StorageError::Parse {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;

        serde_json::from_value(value).map_err(|e| StorageError::Parse {
            path: path.display().to_string(),
            message: e.to_string(),
        })
    }

    fn scan_directory(
        &self,
        dir: &Path,
        entries: &mut Vec<CollectionEntry>,
    ) -> StorageResult<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_dir() {
                // Add folder entry
                let relative = path.strip_prefix(&self.root).unwrap();
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                entries.push(CollectionEntry {
                    id: format!("folder_{}", name),
                    name,
                    entry_type: CollectionEntryType::Folder,
                    path: relative.to_string_lossy().to_string(),
                    modified_at: Self::mtime(&path),
                    method: None,
                });
                self.scan_directory(&path, entries)?;
                continue;
            }

            let filename = path.file_name().unwrap().to_string_lossy();

            // Skip folder manifests
            if filename == "_folder.jsonc" {
                continue;
            }

            let relative = path
                .strip_prefix(&self.root)
                .unwrap()
                .to_string_lossy()
                .to_string();

            if filename.ends_with(".request.jsonc") {
                match self.parse_file::<Request>(&path) {
                    Ok(req) => entries.push(CollectionEntry {
                        id: req.id.clone(),
                        name: req.name.clone(),
                        entry_type: CollectionEntryType::RestRequest,
                        path: relative,
                        modified_at: Self::mtime(&path),
                        method: Some(req.method.to_string()),
                    }),
                    Err(e) => warn!("Failed to parse {}: {}", relative, e),
                }
            } else if filename.ends_with(".grpc.jsonc") {
                match self.parse_file::<GrpcRequest>(&path) {
                    Ok(req) => entries.push(CollectionEntry {
                        id: req.id.clone(),
                        name: req.name.clone(),
                        entry_type: CollectionEntryType::GrpcRequest,
                        path: relative,
                        modified_at: Self::mtime(&path),
                        method: Some(req.call_type.clone()),
                    }),
                    Err(e) => warn!("Failed to parse {}: {}", relative, e),
                }
            }
        }
        Ok(())
    }

    fn scan_environments(
        &self,
        dir: &Path,
        entries: &mut Vec<CollectionEntry>,
    ) -> StorageResult<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let filename = path.file_name().unwrap().to_string_lossy();

            if filename.ends_with(".env.jsonc") || filename.ends_with(".env.enc.jsonc") {
                let relative = path
                    .strip_prefix(&self.root)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();

                match self.parse_file::<Environment>(&path) {
                    Ok(env) => entries.push(CollectionEntry {
                        id: env.id.clone(),
                        name: env.name.clone(),
                        entry_type: CollectionEntryType::Environment,
                        path: relative,
                        modified_at: Self::mtime(&path),
                        method: None,
                    }),
                    Err(e) => warn!("Failed to parse env {}: {}", relative, e),
                }
            }
        }
        Ok(())
    }

    fn scan_glob(
        &self,
        dir: &Path,
        pattern_suffix: &str,
        entry_type: CollectionEntryType,
        entries: &mut Vec<CollectionEntry>,
    ) -> StorageResult<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let filename = path.file_name().unwrap().to_string_lossy();

            if filename.ends_with(pattern_suffix) {
                let relative = path
                    .strip_prefix(&self.root)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();

                // For policies, load to get name and id
                if entry_type == CollectionEntryType::Policy {
                    if let Ok(pol) = self.parse_file::<Policy>(&path) {
                        entries.push(CollectionEntry {
                            id: pol.id,
                            name: pol.name,
                            entry_type: entry_type.clone(),
                            path: relative,
                            modified_at: Self::mtime(&path),
                            method: None,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn mtime(path: &Path) -> i64 {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64
            })
            .unwrap_or(0)
    }
}
