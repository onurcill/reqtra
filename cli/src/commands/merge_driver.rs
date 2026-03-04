//! `apiclient merge-driver` — Git custom merge driver for semantic merging.
//!
//! Registered in .gitattributes:
//!   *.request.jsonc merge=apiclient-semantic
//!
//! Git config (set up by `apiclient hooks install`):
//!   [merge "apiclient-semantic"]
//!       driver = apiclient merge-driver %O %A %B %P
//!
//! Performs key-level three-way merge:
//! - If only one side changed a key → take that side
//! - If both sides changed the same key to the same value → take either (no conflict)
//! - If both sides changed the same key to different values → TRUE CONFLICT
//!
//! Result is written to the "ours" file (%A). Exit 0 = success, 1 = conflict.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Args;

use apiclient_core::serializer::{parse_jsonc, CanonicalSerializer};

#[derive(Args)]
pub struct MergeDriverArgs {
    /// Base (ancestor) file path (%O)
    pub base: String,

    /// Ours (current branch) file path (%A) — output is written here
    pub ours: String,

    /// Theirs (other branch) file path (%B)
    pub theirs: String,

    /// Path being merged (%P, for logging)
    #[arg(default_value = "")]
    pub path: String,
}

pub fn execute(args: MergeDriverArgs) -> i32 {
    let base = match load_json(&args.base) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("merge-driver: failed to load base: {}", e);
            return 1;
        }
    };

    let ours = match load_json(&args.ours) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("merge-driver: failed to load ours: {}", e);
            return 1;
        }
    };

    let theirs = match load_json(&args.theirs) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("merge-driver: failed to load theirs: {}", e);
            return 1;
        }
    };

    match three_way_merge(&base, &ours, &theirs) {
        MergeResult::Clean(merged) => {
            // Write merged result to "ours" file with canonical serialization
            let serialized = CanonicalSerializer::serialize(&merged);
            if let Err(e) = std::fs::write(&args.ours, serialized) {
                eprintln!("merge-driver: failed to write result: {}", e);
                return 1;
            }
            0 // Clean merge
        }
        MergeResult::Conflict(keys) => {
            eprintln!(
                "merge-driver: conflict in {} on key(s): {}",
                if args.path.is_empty() { "file" } else { &args.path },
                keys.join(", ")
            );
            1 // Conflict — Git will use standard conflict markers
        }
    }
}

enum MergeResult {
    Clean(serde_json::Value),
    Conflict(Vec<String>),
}

/// Performs a structural three-way merge on JSON objects.
fn three_way_merge(
    base: &serde_json::Value,
    ours: &serde_json::Value,
    theirs: &serde_json::Value,
) -> MergeResult {
    let base_obj = base.as_object();
    let ours_obj = ours.as_object();
    let theirs_obj = theirs.as_object();

    // If any isn't an object, fall back to whole-file comparison
    let (base_obj, ours_obj, theirs_obj) = match (base_obj, ours_obj, theirs_obj) {
        (Some(b), Some(o), Some(t)) => (b, o, t),
        _ => {
            // Non-object files: if ours == theirs, clean; otherwise conflict
            if ours == theirs {
                return MergeResult::Clean(ours.clone());
            }
            return MergeResult::Conflict(vec!["(whole file)".into()]);
        }
    };

    let mut result = BTreeMap::new();
    let mut conflicts = Vec::new();

    // Collect all keys from all three versions
    let mut all_keys: Vec<&String> = base_obj
        .keys()
        .chain(ours_obj.keys())
        .chain(theirs_obj.keys())
        .collect();
    all_keys.sort();
    all_keys.dedup();

    for key in all_keys {
        let b = base_obj.get(key);
        let o = ours_obj.get(key);
        let t = theirs_obj.get(key);

        match (b, o, t) {
            // Key unchanged by both sides → take base value (or either, they're equal)
            (Some(bv), Some(ov), Some(tv)) if ov == bv && tv == bv => {
                result.insert(key.clone(), bv.clone());
            }
            // Only ours changed → take ours
            (Some(bv), Some(ov), Some(tv)) if tv == bv && ov != bv => {
                result.insert(key.clone(), ov.clone());
            }
            // Only theirs changed → take theirs
            (Some(bv), Some(ov), Some(tv)) if ov == bv && tv != bv => {
                result.insert(key.clone(), tv.clone());
            }
            // Both changed to the same value → clean, take either
            (Some(_), Some(ov), Some(tv)) if ov == tv => {
                result.insert(key.clone(), ov.clone());
            }
            // Both changed to different values → CONFLICT
            (Some(_), Some(ov), Some(_tv)) => {
                conflicts.push(key.clone());
                result.insert(key.clone(), ov.clone()); // Keep ours for now
            }
            // Key added by ours only
            (None, Some(ov), None) => {
                result.insert(key.clone(), ov.clone());
            }
            // Key added by theirs only
            (None, None, Some(tv)) => {
                result.insert(key.clone(), tv.clone());
            }
            // Key added by both — check if same
            (None, Some(ov), Some(tv)) if ov == tv => {
                result.insert(key.clone(), ov.clone());
            }
            (None, Some(ov), Some(_tv)) => {
                conflicts.push(key.clone());
                result.insert(key.clone(), ov.clone());
            }
            // Key deleted by ours only
            (Some(_), None, Some(tv)) if tv == b.unwrap() => {
                // Ours deleted it, theirs didn't change it → delete
            }
            // Key deleted by theirs only
            (Some(_), Some(ov), None) if ov == b.unwrap() => {
                // Theirs deleted it, ours didn't change it → delete
            }
            // Key deleted by one, changed by other → conflict
            (Some(_), None, Some(_)) | (Some(_), Some(_), None) => {
                conflicts.push(key.clone());
                // Keep whatever exists
                if let Some(ov) = o {
                    result.insert(key.clone(), ov.clone());
                }
            }
            // Both deleted → stay deleted
            (Some(_), None, None) => {}
            // Shouldn't happen
            (None, None, None) => {}
        }
    }

    if conflicts.is_empty() {
        MergeResult::Clean(serde_json::Value::Object(
            result.into_iter().collect(),
        ))
    } else {
        MergeResult::Conflict(conflicts)
    }
}

fn load_json(path: &str) -> Result<serde_json::Value, String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_jsonc(&content).map_err(|e| e.to_string())
}
