//! Bounded, read-only local path discovery for `MoA` capture logs, evaluation reports, and task suites.
//!
//! Never follows symlinks and caps both directory depth and total entries visited so
//! `discover_paths` stays instantaneous even on large disks.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_SCAN_DEPTH: usize = 3;
const MAX_ENTRIES_VISITED: usize = 500;
const MAX_RESULTS_PER_KIND: usize = 20;

/// Discovered local file paths relevant to distillation and Go/No-Go evaluation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredPaths {
    /// Value of `MESH_MOA_CAPTURE_PATH` when set in the host environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configured_capture_path: Option<String>,
    /// Candidate `#3298` `MoA` capture `.jsonl` files found on disk.
    pub capture_paths: Vec<String>,
    /// Candidate evaluation report `.json` files (`eval-*.json`, `*-report.json`).
    pub eval_report_paths: Vec<String>,
    /// Candidate benchmark task suite `.jsonl` files.
    pub task_suite_paths: Vec<String>,
}

fn is_excluded_json_name(lower: &str) -> bool {
    matches!(
        lower,
        "manifest.json"
            | "bundle-manifest.json"
            | "profiles.json"
            | "active.json"
            | "plugin-manifest.json"
            | "package.json"
            | "package-lock.json"
            | "tsconfig.json"
    )
}

fn classify_and_insert(
    path: &Path,
    captures: &mut BTreeSet<String>,
    reports: &mut BTreeSet<String>,
    tasks: &mut BTreeSet<String>,
) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let lower = name.to_ascii_lowercase();
    let display = path.display().to_string();
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
    {
        if lower.contains("capture") || lower.contains("moa") || lower.contains("turn") {
            captures.insert(display);
        } else if lower.contains("task")
            || path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|p| p.eq_ignore_ascii_case("prompts"))
        {
            tasks.insert(display);
        }
    } else if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        && !is_excluded_json_name(&lower)
        && (lower.contains("eval") || lower.contains("report"))
    {
        reports.insert(display);
    }
}

fn scan_dir_bounded(
    dir: &Path,
    depth: usize,
    visited: &mut usize,
    captures: &mut BTreeSet<String>,
    reports: &mut BTreeSet<String>,
    tasks: &mut BTreeSet<String>,
) {
    if depth > MAX_SCAN_DEPTH || *visited >= MAX_ENTRIES_VISITED || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *visited >= MAX_ENTRIES_VISITED {
            break;
        }
        *visited += 1;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.')
            || name_str == "node_modules"
            || name_str == "target"
            || name_str == "__pycache__"
            || name_str == "venv"
        {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            if depth < MAX_SCAN_DEPTH {
                scan_dir_bounded(&path, depth + 1, visited, captures, reports, tasks);
            }
        } else if ft.is_file() {
            classify_and_insert(&path, captures, reports, tasks);
        }
    }
}

fn state_home_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            roots.push(PathBuf::from(trimmed).join("mesh-llm"));
        }
    } else if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            roots.push(PathBuf::from(trimmed).join(".local/state/mesh-llm"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let prompts = cwd.join("benchmarks/gate0/prompts");
        if prompts.is_dir() {
            roots.push(prompts);
        }
    }
    roots
}

/// Discover capture logs, evaluation reports, and benchmark task suites under safe bounded roots.
#[must_use]
pub fn discover_local_paths(jobs_dir: &Path) -> DiscoveredPaths {
    let configured_capture_path = std::env::var("MESH_MOA_CAPTURE_PATH")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut captures = BTreeSet::new();
    let mut reports = BTreeSet::new();
    let mut tasks = BTreeSet::new();

    if let Some(ref configured) = configured_capture_path {
        let p = Path::new(configured);
        if p.is_file() {
            captures.insert(configured.clone());
        }
    }

    let mut roots = Vec::new();
    if let Some(parent) = jobs_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        roots.push(parent.to_path_buf());
    } else {
        roots.push(jobs_dir.to_path_buf());
    }
    roots.extend(state_home_roots());

    let mut visited = 0;
    for root in roots {
        scan_dir_bounded(
            &root,
            0,
            &mut visited,
            &mut captures,
            &mut reports,
            &mut tasks,
        );
    }

    DiscoveredPaths {
        configured_capture_path,
        capture_paths: captures.into_iter().take(MAX_RESULTS_PER_KIND).collect(),
        eval_report_paths: reports.into_iter().take(MAX_RESULTS_PER_KIND).collect(),
        task_suite_paths: tasks.into_iter().take(MAX_RESULTS_PER_KIND).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_local_paths_classifies_captures_reports_and_tasks_and_skips_manifests() {
        let dir = tempfile::tempdir().expect("tempdir");
        let jobs_dir = dir.path().join("jobs");
        let reports_dir = dir.path().join("reports");
        let prompts_dir = dir.path().join("prompts");
        fs::create_dir_all(&jobs_dir).expect("jobs dir");
        fs::create_dir_all(&reports_dir).expect("reports dir");
        fs::create_dir_all(&prompts_dir).expect("prompts dir");

        let cap = dir.path().join("moa-captures.jsonl");
        let base_rep = reports_dir.join("eval-base.json");
        let tuned_rep = reports_dir.join("eval-tuned.json");
        let manifest = reports_dir.join("bundle-manifest.json");
        let suite = prompts_dir.join("exec_tasks.jsonl");
        fs::write(&cap, "{}\n").expect("write cap");
        fs::write(&base_rep, "{}").expect("write base");
        fs::write(&tuned_rep, "{}").expect("write tuned");
        fs::write(&manifest, "{}").expect("write manifest");
        fs::write(&suite, "{}\n").expect("write suite");

        let found = discover_local_paths(&jobs_dir);
        assert!(found.capture_paths.contains(&cap.display().to_string()));
        assert!(
            found
                .eval_report_paths
                .contains(&base_rep.display().to_string())
        );
        assert!(
            found
                .eval_report_paths
                .contains(&tuned_rep.display().to_string())
        );
        assert!(
            !found
                .eval_report_paths
                .contains(&manifest.display().to_string())
        );
        assert!(
            found
                .task_suite_paths
                .contains(&suite.display().to_string())
        );
    }
}
