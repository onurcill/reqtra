//! `apiclient diff` — semantic diff for API collection files.
//!
//! Unlike `git diff` (raw text), this produces structured, domain-aware diffs:
//!   url: /v1/payments → /v2/payments
//!   + header: X-Version = "2"
//!
//! Examples:
//!   apiclient diff                                     # All changes vs HEAD
//!   apiclient diff requests/payments/create.request.jsonc  # Single file
//!   apiclient diff --output markdown                   # For PR comments

use std::path::PathBuf;

use clap::Args;
use colored::*;

use apiclient_core::serializer::parse_jsonc;
use apiclient_git::adapter::{GitAdapter, GitRepository};
use apiclient_git::diff::{diff_json, DiffChange};
use apiclient_storage::loader::CollectionLoader;

#[derive(Args)]
pub struct DiffArgs {
    /// File to diff (optional — diffs all changed files if omitted)
    pub path: Option<String>,

    /// Output format: pretty (default), markdown, json
    #[arg(short, long, default_value = "pretty")]
    pub output: String,
}

pub async fn execute(args: DiffArgs) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    // Find collection root
    let root = match find_root(&cwd) {
        Some(r) => r,
        None => {
            eprintln!("{} Not inside a collection (no collection.jsonc found)", "error:".red().bold());
            return 4;
        }
    };

    let git = GitAdapter::new(&root);
    if !git.is_git_repo() {
        eprintln!("{} Not a Git repository", "error:".red().bold());
        return 4;
    }

    // Collect files to diff
    let files = if let Some(ref path) = args.path {
        vec![PathBuf::from(path)]
    } else {
        // Find all .jsonc files under requests/ and environments/
        let mut f = Vec::new();
        collect_jsonc_files(&root.join("requests"), &mut f);
        collect_jsonc_files(&root.join("environments"), &mut f);
        collect_jsonc_files(&root.join("policies"), &mut f);
        f
    };

    let mut diffs: Vec<FileDiff> = Vec::new();

    for file in &files {
        let rel_path = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .display()
            .to_string();

        // Read current file
        let current = match std::fs::read_to_string(file) {
            Ok(c) => c,
            Err(_) => continue,
        };

        // Read from HEAD
        let head = match git.file_at_head(&rel_path) {
            Ok(h) => h,
            Err(_) => {
                // New file — show as "added"
                diffs.push(FileDiff {
                    path: rel_path,
                    kind: DiffKind::Added,
                    changes: vec![],
                });
                continue;
            }
        };

        // Parse both as JSON
        let current_json = match parse_and_deserialize(&current) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let head_json = match parse_and_deserialize(&head) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let changes = diff_json(&head_json, &current_json);
        if !changes.is_empty() {
            diffs.push(FileDiff {
                path: rel_path,
                kind: DiffKind::Modified,
                changes,
            });
        }
    }

    if diffs.is_empty() {
        if args.output == "pretty" {
            println!("  {} No changes detected", "✓".green());
        }
        return 0;
    }

    match args.output.as_str() {
        "markdown" => output_markdown(&diffs),
        "json" => output_json(&diffs),
        _ => output_pretty(&diffs),
    }

    0
}

struct FileDiff {
    path: String,
    kind: DiffKind,
    changes: Vec<DiffChange>,
}

enum DiffKind {
    Added,
    Modified,
}

fn output_pretty(diffs: &[FileDiff]) {
    println!();
    for diff in diffs {
        match diff.kind {
            DiffKind::Added => {
                println!("  {} {}", "+ NEW".green().bold(), diff.path.green());
            }
            DiffKind::Modified => {
                println!("  {} {}", "~ MOD".yellow().bold(), diff.path);
                for change in &diff.changes {
                    match change {
                        DiffChange::FieldAdded { path, value } => {
                            println!("    {} {}: {}", "+".green(), path, value.to_string().green());
                        }
                        DiffChange::FieldRemoved { path, value } => {
                            println!("    {} {}: {}", "-".red(), path, value.to_string().red());
                        }
                        DiffChange::FieldChanged { path, old, new } => {
                            println!(
                                "    {} {}: {} → {}",
                                "~".yellow(),
                                path,
                                old.to_string().red(),
                                new.to_string().green()
                            );
                        }
                    }
                }
            }
        }
    }
    println!();
    println!("  {} file(s) changed", diffs.len());
    println!();
}

fn output_markdown(diffs: &[FileDiff]) {
    println!("## API Collection Changes\n");
    for diff in diffs {
        match diff.kind {
            DiffKind::Added => {
                println!("### Added: `{}`\n", diff.path);
            }
            DiffKind::Modified => {
                println!("### Modified: `{}`\n", diff.path);
                if !diff.changes.is_empty() {
                    println!("| Field | Before | After |");
                    println!("|---|---|---|");
                    for change in &diff.changes {
                        match change {
                            DiffChange::FieldAdded { path, value } => {
                                println!("| `{}` | *(not set)* | `{}` |", path, value);
                            }
                            DiffChange::FieldRemoved { path, value } => {
                                println!("| `{}` | `{}` | *(removed)* |", path, value);
                            }
                            DiffChange::FieldChanged { path, old, new } => {
                                println!("| `{}` | `{}` | `{}` |", path, old, new);
                            }
                        }
                    }
                    println!();
                }
            }
        }
    }
}

fn output_json(diffs: &[FileDiff]) {
    let entries: Vec<serde_json::Value> = diffs
        .iter()
        .map(|d| {
            serde_json::json!({
                "path": d.path,
                "kind": match d.kind {
                    DiffKind::Added => "added",
                    DiffKind::Modified => "modified",
                },
                "changes": d.changes.iter().map(|c| match c {
                    DiffChange::FieldAdded { path, value } => serde_json::json!({
                        "type": "added", "path": path, "value": value
                    }),
                    DiffChange::FieldRemoved { path, value } => serde_json::json!({
                        "type": "removed", "path": path, "value": value
                    }),
                    DiffChange::FieldChanged { path, old, new } => serde_json::json!({
                        "type": "changed", "path": path, "old": old, "new": new
                    }),
                }).collect::<Vec<_>>()
            })
        })
        .collect();

    println!("{}", serde_json::to_string_pretty(&entries).unwrap());
}

// ─── Helpers ───────────────────────────────────────────────────

fn find_root(start: &std::path::Path) -> Option<PathBuf> {
    let mut current = start.to_path_buf();
    loop {
        if current.join("collection.jsonc").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

fn collect_jsonc_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_jsonc_files(&path, out);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e == "jsonc")
                .unwrap_or(false)
            {
                out.push(path);
            }
        }
    }
}

fn parse_and_deserialize(content: &str) -> Result<serde_json::Value, String> {
    parse_jsonc(content).map_err(|e| e.to_string())
}
