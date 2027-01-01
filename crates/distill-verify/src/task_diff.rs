//! Paired task-by-task Base vs. Tuned comparison statistics and diff rows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::gate::EvalReport;
use crate::rubric::GradedTaskResult;

/// Paired task-level total-score comparison on a given split (`wins`, `losses`, `ties`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WinLossTie {
    /// Tasks where Tuned scored strictly higher than Base.
    pub wins: usize,
    /// Tasks where Tuned scored strictly lower than Base.
    pub losses: usize,
    /// Tasks where Tuned and Base achieved identical scores.
    pub ties: usize,
}

/// Outcome of comparing one matched task between Base and Tuned reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairedTaskOutcome {
    /// Tuned scored strictly higher than Base.
    Win,
    /// Tuned scored strictly lower than Base.
    Loss,
    /// Tuned and Base scored identically.
    Tie,
}

/// Per-task Base vs. Tuned score and diagnostic comparison row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedTaskDiff {
    /// Benchmark task ID.
    pub task_id: String,
    /// Split name (`"eval"`, `"control"`, etc.).
    pub split: String,
    /// Optional task slice/domain tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<String>,
    /// Base model total score (`0..=100`).
    pub base_score: u32,
    /// Tuned model total score (`0..=100`).
    pub tuned_score: u32,
    /// Signed score delta (`tuned_score - base_score`).
    pub score_delta: i32,
    /// Base model reasoning score (`0..=60`).
    pub base_reasoning: u32,
    /// Tuned model reasoning score (`0..=60`).
    pub tuned_reasoning: u32,
    /// Whether Base achieved `score == 100`.
    pub base_strict_pass: bool,
    /// Whether Tuned achieved `score == 100`.
    pub tuned_strict_pass: bool,
    /// Paired outcome (`win`, `loss`, or `tie`).
    pub outcome: PairedTaskOutcome,
    /// Diagnostic notes emitted for the Base result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_reasons: Vec<String>,
    /// Diagnostic notes emitted for the Tuned result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tuned_reasons: Vec<String>,
}

/// Compute paired task-by-task `WinLossTie` between `base` and `tuned` on `split`.
#[must_use]
pub fn compute_win_loss_tie(base: &EvalReport, tuned: &EvalReport, split: &str) -> WinLossTie {
    let base_by_id: BTreeMap<&str, u32> = base
        .results
        .iter()
        .filter(|r| r.split == split)
        .map(|r| (r.task_id.as_str(), r.score))
        .collect();
    let mut out = WinLossTie::default();
    for row in tuned.results.iter().filter(|r| r.split == split) {
        if let Some(&b_score) = base_by_id.get(row.task_id.as_str()) {
            match row.score.cmp(&b_score) {
                std::cmp::Ordering::Greater => out.wins += 1,
                std::cmp::Ordering::Less => out.losses += 1,
                std::cmp::Ordering::Equal => out.ties += 1,
            }
        }
    }
    out
}

/// Compute per-task Base vs. Tuned diffs on `split`, ordered with regressions and largest score
/// changes first (deterministic tie-break by `task_id`).
#[must_use]
pub fn compute_paired_task_diffs(
    base: &EvalReport,
    tuned: &EvalReport,
    split: &str,
) -> Vec<PairedTaskDiff> {
    let base_by_id: BTreeMap<&str, &GradedTaskResult> = base
        .results
        .iter()
        .filter(|r| r.split == split)
        .map(|r| (r.task_id.as_str(), r))
        .collect();
    let mut diffs = Vec::new();
    for t_row in tuned.results.iter().filter(|r| r.split == split) {
        let Some(&b_row) = base_by_id.get(t_row.task_id.as_str()) else {
            continue;
        };
        let outcome = match t_row.score.cmp(&b_row.score) {
            std::cmp::Ordering::Greater => PairedTaskOutcome::Win,
            std::cmp::Ordering::Less => PairedTaskOutcome::Loss,
            std::cmp::Ordering::Equal => PairedTaskOutcome::Tie,
        };
        let score_delta =
            i32::try_from(t_row.score).unwrap_or(0) - i32::try_from(b_row.score).unwrap_or(0);
        diffs.push(PairedTaskDiff {
            task_id: t_row.task_id.clone(),
            split: t_row.split.clone(),
            slice: t_row.slice.clone().or_else(|| b_row.slice.clone()),
            base_score: b_row.score,
            tuned_score: t_row.score,
            score_delta,
            base_reasoning: b_row.reasoning_score,
            tuned_reasoning: t_row.reasoning_score,
            base_strict_pass: b_row.strict_pass,
            tuned_strict_pass: t_row.strict_pass,
            outcome,
            base_reasons: b_row.reasons.clone(),
            tuned_reasons: t_row.reasons.clone(),
        });
    }
    diffs.sort_by(|a, b| {
        let rank = |o: PairedTaskOutcome| match o {
            PairedTaskOutcome::Loss => 0_u8,
            PairedTaskOutcome::Win => 1_u8,
            PairedTaskOutcome::Tie => 2_u8,
        };
        rank(a.outcome)
            .cmp(&rank(b.outcome))
            .then_with(|| b.score_delta.abs().cmp(&a.score_delta.abs()))
            .then_with(|| a.task_id.cmp(&b.task_id))
    });
    diffs
}
