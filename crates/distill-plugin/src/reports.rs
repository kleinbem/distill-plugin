//! Bounded, read-only evaluation report indexer powering both the Gate Leaderboard UI
//! and AI agent experiment ranking (`list_reports`).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use distill_verify::{EvalReport, validate_report_summary};
use serde::{Deserialize, Serialize};

use crate::discover::discover_local_paths;

const MAX_REPORT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_REPORTS_RETURNED: usize = 30;

/// Compact ranked summary row for a discovered evaluation JSON report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalReportSummaryRow {
    /// Filesystem path to the evaluation JSON report.
    pub path: String,
    /// Basename of the report file.
    pub file_name: String,
    /// Model identifier recorded in the report.
    pub model: String,
    /// Optional SHA-256 digest binding the report to a specific GGUF file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_sha256: Option<String>,
    /// Optional benchmark task suite filename recorded in the report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tasks_file: Option<String>,
    /// Number of tasks in the `eval` split.
    pub eval_count: usize,
    /// Strict-pass percentage on the `eval` split (0.0..=100.0).
    pub eval_strict_pass_pct: f64,
    /// Mean reasoning score on the `eval` split.
    pub eval_mean_reasoning: f64,
    /// Mean total score on the `eval` split.
    pub eval_mean_score: f64,
    /// Number of tasks in the `control` split (0 if absent).
    pub control_count: usize,
    /// Strict-pass percentage on the `control` split when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_strict_pass_pct: Option<f64>,
    /// Whether `validate_report_summary` passed cleanly on this report.
    pub valid_summary: bool,
}

fn read_report_bounded(path: &Path) -> Option<EvalReport> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return None;
    }
    if meta.len() > MAX_REPORT_BYTES {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut raw = String::new();
    let mut limited = file.take(MAX_REPORT_BYTES + 1);
    limited.read_to_string(&mut raw).ok()?;
    if raw.len() as u64 > MAX_REPORT_BYTES {
        return None;
    }
    serde_json::from_str::<EvalReport>(&raw).ok()
}

fn summarize_report(path: &Path) -> Option<EvalReportSummaryRow> {
    let report = read_report_bounded(path)?;
    let eval_split = report.summary.get("eval")?;
    let control_split = report.summary.get("control");
    let valid_summary = validate_report_summary(&report).is_ok();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();

    Some(EvalReportSummaryRow {
        path: path.display().to_string(),
        file_name,
        model: report.model,
        model_sha256: report.model_sha256.filter(|s| !s.trim().is_empty()),
        tasks_file: report.tasks_file.filter(|s| !s.trim().is_empty()),
        eval_count: eval_split.count,
        eval_strict_pass_pct: eval_split.strict_pass_pct,
        eval_mean_reasoning: eval_split.mean_reasoning_score,
        eval_mean_score: eval_split.mean_score,
        control_count: control_split.map_or(0, |c| c.count),
        control_strict_pass_pct: control_split.map(|c| c.strict_pass_pct),
        valid_summary,
    })
}

/// Discover and summarize evaluation reports under bounded local roots (plus optional extra paths),
/// ranked by `eval_strict_pass_pct` descending, then `eval_mean_reasoning` descending.
#[must_use]
pub fn list_discovered_reports(
    jobs_dir: &Path,
    extra_paths: &[String],
) -> Vec<EvalReportSummaryRow> {
    let discovered = discover_local_paths(jobs_dir);
    let mut candidates = BTreeSet::new();
    for p in discovered.eval_report_paths {
        candidates.insert(p);
    }
    for p in extra_paths {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            candidates.insert(trimmed.to_string());
        }
    }

    let mut rows: Vec<EvalReportSummaryRow> = candidates
        .into_iter()
        .filter_map(|p| summarize_report(Path::new(&p)))
        .collect();

    rows.sort_by(|a, b| {
        b.eval_strict_pass_pct
            .total_cmp(&a.eval_strict_pass_pct)
            .then_with(|| b.eval_mean_reasoning.total_cmp(&a.eval_mean_reasoning))
            .then_with(|| a.path.cmp(&b.path))
    });
    rows.truncate(MAX_REPORTS_RETURNED);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use distill_verify::{GradedTaskResult, summarize_results};

    fn write_eval_json(path: &Path, model: &str, strict_pass: u8, reasoning: u32) {
        let mut results = Vec::new();
        for idx in 0..10u8 {
            let passed = idx < strict_pass;
            results.push(GradedTaskResult {
                task_id: format!("eval-{idx}"),
                split: "eval".to_string(),
                slice: Some("sql".to_string()),
                score: if passed { 40 + reasoning } else { 40 },
                style_score: 40,
                reasoning_score: if passed { reasoning } else { 0 },
                strict_pass: passed,
                grounding_violation: false,
                should_escalate: !passed,
                elapsed_ms: 100.0,
                checks: std::collections::BTreeMap::new(),
                reasons: Vec::new(),
            });
        }
        let summary = summarize_results(&results);
        let report = EvalReport {
            model: model.to_string(),
            base_url: Some("http://127.0.0.1:9337/v1".to_string()),
            tasks_file: Some("exec_tasks.jsonl".to_string()),
            tasks_sha256: Some("b".repeat(64)),
            model_sha256: Some("a".repeat(64)),
            summary,
            results,
        };
        fs::write(
            path,
            serde_json::to_string_pretty(&report).expect("serialize"),
        )
        .expect("write report");
    }

    #[test]
    fn list_discovered_reports_ranks_by_strict_pass_and_skips_invalid_or_symlinks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let jobs_dir = dir.path().join("jobs");
        let reports_dir = dir.path().join("reports");
        fs::create_dir_all(&jobs_dir).expect("jobs");
        fs::create_dir_all(&reports_dir).expect("reports");

        let base = reports_dir.join("eval-base.json");
        let tuned = reports_dir.join("eval-tuned.json");
        let broken = reports_dir.join("eval-broken.json");
        write_eval_json(&base, "Qwen3-4B-base", 5, 60);
        write_eval_json(&tuned, "Qwen3-4B-tuned", 8, 60);
        fs::write(&broken, "{not json").expect("broken");

        #[cfg(unix)]
        {
            let link = reports_dir.join("eval-symlink.json");
            std::os::unix::fs::symlink(&tuned, &link).expect("symlink");
        }

        let rows = list_discovered_reports(&jobs_dir, &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].model, "Qwen3-4B-tuned");
        assert!((rows[0].eval_strict_pass_pct - 80.0).abs() < f64::EPSILON);
        assert_eq!(rows[1].model, "Qwen3-4B-base");
        assert_eq!(rows[0].control_strict_pass_pct, None);
        assert!(rows[0].valid_summary);
    }
}
