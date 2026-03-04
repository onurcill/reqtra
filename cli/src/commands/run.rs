//! `apiclient run` — headless request execution.
//!
//! Executes one or more requests and reports results. Designed for CI pipelines.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use colored::*;
use tracing::info;

use apiclient_core::models::environment::{ResolvedEnvironment, ResolvedVariable, VariableSource};
use apiclient_core::models::request::Request;
use apiclient_execution::pipeline::{ExecutionPipeline, PipelineResult};
use apiclient_execution::rest::HttpClientConfig;
use apiclient_git::adapter::{GitAdapter, GitRepository};
use apiclient_policy::PolicyEvaluator;
use apiclient_storage::loader::CollectionLoader;

#[derive(Args)]
pub struct RunArgs {
    /// Path to a request file, folder, or chain
    pub target: String,

    /// Environment name (loads from environments/<name>.env.jsonc)
    #[arg(short, long)]
    pub env: Option<String>,

    /// Output format: pretty (default), json, junit, tap, receipt
    #[arg(short, long, default_value = "pretty")]
    pub output: String,

    /// Override variables (key=value, repeatable)
    #[arg(long = "var", value_name = "KEY=VALUE")]
    pub vars: Vec<String>,

    /// Exit with code 1 if any assertion fails
    #[arg(long)]
    pub fail_on_assertion_failure: bool,

    /// Skip TLS verification
    #[arg(long)]
    pub insecure: bool,

    /// Request timeout in milliseconds
    #[arg(long, default_value = "30000")]
    pub timeout: u64,
}

pub async fn execute(args: RunArgs) -> i32 {
    let target = PathBuf::from(&args.target);

    // Find collection root
    let collection_root = match find_collection_root(&target) {
        Some(root) => root,
        None => {
            eprintln!(
                "{} Could not find collection.jsonc in parent directories of {}",
                "error:".red().bold(),
                target.display()
            );
            return 4;
        }
    };

    let loader = CollectionLoader::new(&collection_root);

    // Resolve environment
    let env = match resolve_env(&loader, args.env.as_deref(), &args.vars) {
        Ok(e) => e,
        Err(msg) => {
            eprintln!("{} {}", "error:".red().bold(), msg);
            return 4;
        }
    };

    // Collect request files
    let request_files = match collect_request_files(&target) {
        Ok(files) => files,
        Err(msg) => {
            eprintln!("{} {}", "error:".red().bold(), msg);
            return 4;
        }
    };

    if request_files.is_empty() {
        eprintln!("{} No request files found at {}", "error:".red().bold(), target.display());
        return 4;
    }

    // Build pipeline
    let http_config = HttpClientConfig {
        timeout_ms: args.timeout,
        skip_tls_verify: args.insecure,
        ..Default::default()
    };

    let mut pipeline = ExecutionPipeline::new(http_config);

    // Load policies
    let policies_dir = collection_root.join("policies");
    if policies_dir.exists() {
        let mut evaluator = PolicyEvaluator::new();
        if let Ok(entries) = std::fs::read_dir(&policies_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("jsonc") {
                    // PathBuf -> &str dönüşümü (mismatched types hatasının çözümü)
                    let path_str = path.to_string_lossy();
                    if let Ok(policy) = loader.load_policy(&path_str) {
                        evaluator.add_policy(policy);
                    }
                }
            }
        }
        pipeline = pipeline.with_policy_evaluator(evaluator);
    }

    // Git context
    let git = GitAdapter::new(&collection_root);
    if git.is_git_repo() {
        let branch = git.current_branch().ok();
        let commit = git.head_commit_short().ok();
        pipeline = pipeline.with_git_context(branch, commit);
    }

    // Execute all requests
    let mut results: Vec<(&Path, Result<PipelineResult, String>)> = Vec::new();
    let mut any_failed = false;
    let mut any_assertion_failed = false;

    for file in &request_files {
        // load_request muhtemelen &Path kabul ediyor, etmiyorsa buraya da .to_str() gerekebilir
        let request = match loader.load_request(file) {
            Ok(r) => r,
            Err(e) => {
                results.push((file, Err(format!("Load error: {}", e))));
                any_failed = true;
                continue;
            }
        };

        match pipeline.execute_rest(&request, &env).await {
            Ok(result) => {
                if !result.all_passed {
                    any_assertion_failed = true;
                }
                results.push((file, Ok(result)));
            }
            Err(e) => {
                results.push((file, Err(e.to_string())));
                any_failed = true;
            }
        }
    }

    // Output results
    match args.output.as_str() {
        "json" => output_json(&results),
        "junit" => output_junit(&results),
        "tap" => output_tap(&results),
        _ => output_pretty(&results),
    }

    if any_failed {
        2
    } else if any_assertion_failed && args.fail_on_assertion_failure {
        1
    } else {
        0
    }
}

// ─── Environment Resolution ────────────────────────────────────

fn resolve_env(
    loader: &CollectionLoader,
    env_name: Option<&str>,
    var_overrides: &[String],
) -> Result<ResolvedEnvironment, String> {
    let mut variables = BTreeMap::new();

    // Layer 1: _base
    let base_path = loader.root().join("environments/_base.env.jsonc");
    if base_path.exists() {
        if let Ok(base) = loader.load_environment(&base_path) {
            for (key, var) in &base.variables {
                variables.insert(key.clone(), ResolvedVariable {
                    value: var.value.clone(),
                    secret: var.secret,
                    source: VariableSource::Base,
                });
            }
        }
    }

    // Layer 2: Named environment
    let display_name;
    if let Some(name) = env_name {
        let env_path = loader.root().join(format!("environments/{}.env.jsonc", name));
        if !env_path.exists() {
            return Err(format!("Environment file not found: {}", env_path.display()));
        }
        let env = loader.load_environment(&env_path).map_err(|e| e.to_string())?;
        for (key, var) in &env.variables {
            variables.insert(key.clone(), ResolvedVariable {
                value: var.value.clone(),
                secret: var.secret,
                source: VariableSource::Environment,
            });
        }
        display_name = name.to_string();
    } else {
        display_name = "_base".to_string();
    }

    // Layer 3: CLI --var overrides
    for var_str in var_overrides {
        if let Some((key, value)) = var_str.split_once('=') {
            variables.insert(key.to_string(), ResolvedVariable {
                value: serde_json::Value::String(value.to_string()),
                secret: false,
                source: VariableSource::RuntimeOverride,
            });
        }
    }

    Ok(ResolvedEnvironment {
        name: display_name,
        variables,
    })
}

// ─── File Discovery ────────────────────────────────────────────

fn find_collection_root(start: &Path) -> Option<PathBuf> {
    let mut current = if start.is_file() {
        start.parent()?.to_path_buf()
    } else {
        start.to_path_buf()
    };

    loop {
        if current.join("collection.jsonc").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

fn collect_request_files(target: &Path) -> Result<Vec<PathBuf>, String> {
    if target.is_file() {
        return Ok(vec![target.to_path_buf()]);
    }

    if target.is_dir() {
        let mut files = Vec::new();
        collect_recursive(target, &mut files);
        files.sort();
        return Ok(files);
    }

    Err(format!("Target not found: {}", target.display()))
}

fn collect_recursive(dir: &Path, files: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_recursive(&path, files);
            } else if path
                .file_name()
                .and_then(|n| n.to_str()) // Burada hem closure hem and_then kapanmalı
                .map(|n| n.ends_with(".request.jsonc"))
                .unwrap_or(false)
            {
                files.push(path);
            }
        }
    }
}