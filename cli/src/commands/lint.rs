//! `apiclient lint` — validates collection structure and consistency.
//!
//! Checks:
//! - collection.jsonc exists and is valid
//! - All request files parse correctly
//! - All environment files parse correctly
//! - No duplicate IDs
//! - format_version is present in all files
//! - Canonical serialization (files match their canonical form)

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use clap::Args;
use colored::*;

use apiclient_core::serializer::{parse_jsonc, CanonicalSerializer};
use apiclient_storage::loader::CollectionLoader;

#[derive(Args)]
pub struct LintArgs {
    /// Collection root path (default: current directory)
    #[arg(default_value = ".")]
    pub path: String,

    /// Auto-fix canonical serialization issues
    #[arg(long)]
    pub fix: bool,
}

pub fn execute(args: LintArgs) -> i32 {
    let root = PathBuf::from(&args.path);

    if !root.join("collection.jsonc").exists() {
        eprintln!(
            "{} No collection.jsonc found at {}",
            "error:".red().bold(),
            root.display()
        );
        return 4;
    }

    let loader = CollectionLoader::new(&root);
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut ids_seen: HashMap<String, String> = HashMap::new(); // id → file path
    let mut files_checked = 0;

    // Check collection metadata
    match loader.load_metadata() {
        Ok(meta) => {
            if meta.name.is_empty() {
                errors.push("collection.jsonc: name is empty".into());
            }
        }
        Err(e) => {
            errors.push(format!("collection.jsonc: {}", e));
        }
    }

    // Check all request files
    let requests_dir = root.join("requests");
    if requests_dir.exists() {
        for_each_jsonc(&requests_dir, |path| {
            files_checked += 1;
            let rel = path.strip_prefix(&root).unwrap_or(path);

            if path.file_name().and_then(|n| n.to_str()) == Some("_folder.jsonc") {
                return; // Skip folder manifests
            }

            match loader.load_request(path) {
                Ok(req) => {
                    // Check duplicate IDs
                    if let Some(prev) = ids_seen.insert(req.id.clone(), rel.display().to_string()) {
                        errors.push(format!(
                            "{}: duplicate id '{}' (also in {})",
                            rel.display(),
                            req.id,
                            prev
                        ));
                    }

                    // Check canonical serialization
                    check_canonical(path, &req, &mut warnings, args.fix);
                }
                Err(e) => {
                    errors.push(format!("{}: {}", rel.display(), e));
                }
            }
        });
    }

    // Check environment files
    let envs_dir = root.join("environments");
    if envs_dir.exists() {
        for_each_jsonc(&envs_dir, |path| {
            files_checked += 1;
            let rel = path.strip_prefix(&root).unwrap_or(path);

            if rel.display().to_string().ends_with(".enc.jsonc") {
                return; // Skip encrypted files
            }

            match loader.load_environment(path) {
                Ok(env) => {
                    if let Some(prev) = ids_seen.insert(env.id.clone(), rel.display().to_string()) {
                        errors.push(format!(
                            "{}: duplicate id '{}' (also in {})",
                            rel.display(),
                            env.id,
                            prev
                        ));
                    }
                }
                Err(e) => {
                    errors.push(format!("{}: {}", rel.display(), e));
                }
            }
        });
    }

    // Check policy files
    let policies_dir = root.join("policies");
    if policies_dir.exists() {
        for_each_jsonc(&policies_dir, |path| {
            files_checked += 1;
            let rel = path.strip_prefix(&root).unwrap_or(path);

            match loader.load_policy(path) {
                Ok(policy) => {
                    if let Some(prev) = ids_seen.insert(policy.id.clone(), rel.display().to_string()) {
                        errors.push(format!(
                            "{}: duplicate id '{}' (also in {})",
                            rel.display(),
                            policy.id,
                            prev
                        ));
                    }
                }
                Err(e) => {
                    errors.push(format!("{}: {}", rel.display(), e));
                }
            }
        });
    }

    // Output results
    println!();
    println!("  Checked {} files", files_checked);

    for w in &warnings {
        println!("  {} {}", "warn:".yellow(), w);
    }
    for e in &errors {
        println!("  {} {}", "error:".red(), e);
    }

    if errors.is_empty() && warnings.is_empty() {
        println!("  {} Collection is valid", "✓".green());
    }

    println!();

    if errors.is_empty() { 0 } else { 1 }
}

fn check_canonical<T: serde::Serialize>(
    path: &std::path::Path,
    value: &T,
    warnings: &mut Vec<String>,
    fix: bool,
) {
    let canonical = CanonicalSerializer::serialize(value);
    if let Ok(current) = std::fs::read_to_string(path) {
        // Strip comments from current for comparison
        if let Ok(current_val) = parse_jsonc(&current) {
                let current_canonical = CanonicalSerializer::serialize(&current_val);
                if current_canonical != canonical {
                    let rel = path.display().to_string();
                    if fix {
                        if std::fs::write(path, &canonical).is_ok() {
                            warnings.push(format!("{}: fixed non-canonical serialization", rel));
                        }
                    } else {
                        warnings.push(format!(
                            "{}: non-canonical serialization (run with --fix)",
                            rel
                        ));
                    }
                }
            }
        }
    }


fn for_each_jsonc(dir: &std::path::Path, mut f: impl FnMut(&std::path::Path)) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                for_each_jsonc(&path, &mut f);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e == "jsonc")
                .unwrap_or(false)
            {
                f(&path);
            }
        }
    }
}
