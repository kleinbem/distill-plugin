//! Markdown formatting for Base vs. Tuned `#2575` Go/No-Go comparison reports.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::gate::{
    EvalReport, GateThresholds, GoNoGoVerdict, SliceGateVerdict, SplitSummary,
    evaluate_reports_go_no_go, summarize_results, thresholds_valid, validate_matched_cohort,
    validate_report_summary,
};
use crate::task_diff::compute_win_loss_tie;

fn escape_md_code_cell(raw: &str) -> String {
    raw.replace('|', "\\|")
        .replace('`', "'")
        .replace(['\r', '\n'], " ")
}

struct DisplayRow<'a> {
    label: &'a str,
    base: f64,
    tuned: f64,
    delta: f64,
    teacher: Option<f64>,
    unit: &'a str,
}

fn write_split_rows(
    md: &mut String,
    split: &str,
    bs: &SplitSummary,
    ts: &SplitSummary,
    ms: Option<&SplitSummary>,
    has_teacher: bool,
    verdict: Option<&GoNoGoVerdict>,
) {
    let rows = [
        DisplayRow {
            label: "Task success (%)",
            base: bs.strict_pass_pct,
            tuned: ts.strict_pass_pct,
            delta: match (split, verdict) {
                ("eval", Some(v)) => v.eval_strict_pass_pp_delta,
                ("control", Some(v)) => v.control_strict_pass_pp_delta,
                _ => ts.strict_pass_pct - bs.strict_pass_pct,
            },
            teacher: ms.map(|m| m.strict_pass_pct),
            unit: " pp",
        },
        DisplayRow {
            label: "Style / format (0-40)",
            base: bs.mean_style_score,
            tuned: ts.mean_style_score,
            delta: match (split, verdict) {
                ("eval", Some(v)) => v.eval_style_delta,
                _ => ts.mean_style_score - bs.mean_style_score,
            },
            teacher: ms.map(|m| m.mean_style_score),
            unit: "",
        },
        DisplayRow {
            label: "Reasoning / CLI (0-60)",
            base: bs.mean_reasoning_score,
            tuned: ts.mean_reasoning_score,
            delta: match (split, verdict) {
                ("eval", Some(v)) => v.eval_reasoning_delta,
                _ => ts.mean_reasoning_score - bs.mean_reasoning_score,
            },
            teacher: ms.map(|m| m.mean_reasoning_score),
            unit: "",
        },
        DisplayRow {
            label: "Grounding violations (%)",
            base: bs.grounding_violation_pct,
            tuned: ts.grounding_violation_pct,
            delta: match (split, verdict) {
                ("eval", Some(v)) => v.eval_grounding_violation_pp_delta,
                _ => ts.grounding_violation_pct - bs.grounding_violation_pct,
            },
            teacher: ms.map(|m| m.grounding_violation_pct),
            unit: " pp",
        },
        DisplayRow {
            label: "Local escalation rate (%)",
            base: bs.escalation_rate_pct,
            tuned: ts.escalation_rate_pct,
            delta: match (split, verdict) {
                ("eval", Some(v)) => v.eval_escalation_pp_delta,
                _ => ts.escalation_rate_pct - bs.escalation_rate_pct,
            },
            teacher: ms.map(|m| m.escalation_rate_pct),
            unit: " pp",
        },
        DisplayRow {
            label: "Latency p50 (ms)",
            base: bs.latency_p50_ms,
            tuned: ts.latency_p50_ms,
            delta: ts.latency_p50_ms - bs.latency_p50_ms,
            teacher: ms.map(|m| m.latency_p50_ms),
            unit: " ms",
        },
        DisplayRow {
            label: "Latency p95 (ms)",
            base: bs.latency_p95_ms,
            tuned: ts.latency_p95_ms,
            delta: ts.latency_p95_ms - bs.latency_p95_ms,
            teacher: ms.map(|m| m.latency_p95_ms),
            unit: " ms",
        },
    ];

    for r in rows {
        if has_teacher {
            let m_cell = r
                .teacher
                .map_or_else(|| "-".to_string(), |v| format!("{v:.1}"));
            let _ = writeln!(
                md,
                "| `{split}` (n={}) | {} | {:.1} | {:.1} | {:+.1}{} | {m_cell} |",
                ts.count, r.label, r.base, r.tuned, r.delta, r.unit
            );
        } else {
            let _ = writeln!(
                md,
                "| `{split}` (n={}) | {} | {:.1} | {:.1} | {:+.1}{} |",
                ts.count, r.label, r.base, r.tuned, r.delta, r.unit
            );
        }
    }
}

fn recomputed_display_summary(report: &EvalReport) -> Option<BTreeMap<String, SplitSummary>> {
    if report.results.is_empty() || validate_report_summary(report).is_err() {
        return None;
    }
    let mut recomputed = summarize_results(&report.results);
    for (split, rec) in &mut recomputed {
        if let Some(stored) = report.summary.get(split) {
            if rec.latency_p50_ms == 0.0 && stored.latency_p50_ms > 0.0 {
                rec.latency_p50_ms = stored.latency_p50_ms;
            }
            if rec.latency_p95_ms == 0.0 && stored.latency_p95_ms > 0.0 {
                rec.latency_p95_ms = stored.latency_p95_ms;
            }
        }
    }
    Some(recomputed)
}

fn write_slice_table(md: &mut String, slices: &BTreeMap<String, SliceGateVerdict>) {
    if slices.is_empty() {
        return;
    }
    md.push_str("\n### Per-Slice `eval` Breakdown\n\n");
    md.push_str("| Slice | n | Task success Δ | Reasoning Δ | Grounding Δ | W/L/T | Gate |\n");
    md.push_str("| --- | ---: | ---: | ---: | ---: | --- | --- |\n");
    for (name, sv) in slices {
        let safe_name = escape_md_code_cell(name);
        let count_cell = if sv.base_count == sv.tuned_count {
            format!("{}", sv.tuned_count)
        } else {
            format!("{}/{}", sv.base_count, sv.tuned_count)
        };
        let wlt_cell = sv.win_loss_tie.map_or_else(
            || "-".to_string(),
            |w| format!("`{}W/{}L/{}T`", w.wins, w.losses, w.ties),
        );
        let _ = writeln!(
            md,
            "| `{safe_name}` | {count_cell} | {:+.1} pp | {:+.1} | {:+.1} pp | {wlt_cell} | `{}` |",
            sv.strict_pass_pp_delta,
            sv.reasoning_delta,
            sv.grounding_violation_pp_delta,
            sv.status.label(),
        );
    }
}

/// Render a Markdown comparison table for Base vs. Tuned (+ optional Teacher) using default thresholds.
#[must_use]
pub fn format_comparison_markdown(
    base_name: &str,
    base: &EvalReport,
    tuned_name: &str,
    tuned: &EvalReport,
    teacher: Option<(&str, &EvalReport)>,
) -> String {
    format_comparison_markdown_with_thresholds(
        base_name,
        base,
        tuned_name,
        tuned,
        teacher,
        GateThresholds::default(),
    )
}

/// Render a Markdown comparison table for Base vs. Tuned (+ optional Teacher) using explicit [`GateThresholds`].
#[must_use]
pub fn format_comparison_markdown_with_thresholds(
    base_name: &str,
    base: &EvalReport,
    tuned_name: &str,
    tuned: &EvalReport,
    teacher: Option<(&str, &EvalReport)>,
    thresholds: GateThresholds,
) -> String {
    let verdict = evaluate_reports_go_no_go(base, tuned, thresholds);
    let mut md = String::new();
    let _ = writeln!(
        md,
        "## Base vs. Tuned Comparison (`{}`)\n",
        verdict.decision
    );
    let _ = writeln!(md, "- Base: `{}` ({base_name})", base.model);
    let _ = writeln!(md, "- Tuned: `{}` ({tuned_name})", tuned.model);
    if let Some((t_name, t_rep)) = teacher {
        let _ = writeln!(md, "- MoA teacher: `{}` ({t_name})", t_rep.model);
    }
    md.push('\n');

    if teacher.is_some() {
        md.push_str("| Split | Metric | Base | Tuned | Delta | MoA Teacher |\n");
        md.push_str("| --- | --- | ---: | ---: | ---: | ---: |\n");
    } else {
        md.push_str("| Split | Metric | Base | Tuned | Delta |\n");
        md.push_str("| --- | --- | ---: | ---: | ---: |\n");
    }

    let base_recomputed = recomputed_display_summary(base);
    let tuned_recomputed = recomputed_display_summary(tuned);
    let teacher_recomputed = teacher.and_then(|(_, tr)| recomputed_display_summary(tr));
    let base_view = base_recomputed.as_ref().unwrap_or(&base.summary);
    let tuned_view = tuned_recomputed.as_ref().unwrap_or(&tuned.summary);
    let use_verdict_deltas = thresholds_valid(thresholds)
        && validate_report_summary(base).is_ok()
        && validate_report_summary(tuned).is_ok()
        && validate_matched_cohort(base, tuned).is_ok();

    let splits: BTreeSet<&String> = base_view.keys().chain(tuned_view.keys()).collect();
    let default_split = SplitSummary::default();
    for split in splits {
        let bs = base_view.get(split).unwrap_or(&default_split);
        let ts = tuned_view.get(split).unwrap_or(&default_split);
        let ms = teacher.and_then(|(_, tr)| {
            teacher_recomputed
                .as_ref()
                .unwrap_or(&tr.summary)
                .get(split)
        });
        write_split_rows(
            &mut md,
            split,
            bs,
            ts,
            ms,
            teacher.is_some(),
            use_verdict_deltas.then_some(&verdict),
        );
    }

    write_slice_table(&mut md, &verdict.slices);

    if !base.results.is_empty() && !tuned.results.is_empty() {
        let wlt = compute_win_loss_tie(base, tuned, "eval");
        let _ = writeln!(
            md,
            "\n**Paired `eval` W/L/T (Tuned vs. Base):** `{}W / {}L / {}T`",
            wlt.wins, wlt.losses, wlt.ties
        );
    }

    let slice_label = match &verdict.slice_gate {
        Some(sg) if sg.evaluated_slices == 0 && verdict.gates.no_slice_regression.is_pass() => {
            format!("NOT EVALUATED (0 slices >= {})", sg.min_slice_count)
        }
        _ => verdict.gates.no_slice_regression.label().to_string(),
    };

    let _ = writeln!(
        md,
        "\n**Go/No-Go verdict:** `{}` (reasoning_gain={}, strict_pass_gain={}, no_control_regression={}, no_grounding_regression={}, no_slice_regression={slice_label})",
        verdict.decision,
        verdict.gates.reasoning_gain.label(),
        verdict.gates.strict_pass_gain.label(),
        verdict.gates.no_control_regression.label(),
        verdict.gates.no_grounding_regression.label(),
    );
    md
}

#[cfg(test)]
mod tests {
    use super::escape_md_code_cell;

    #[test]
    fn escape_md_code_cell_neutralizes_pipes_backticks_and_newlines() {
        assert_eq!(escape_md_code_cell("a|b`c\nd\re"), "a\\|b'c d e");
    }
}
