//! AI-agent workflow playbook, MCP server instructions, and deterministic live next-step advisor.

use std::collections::BTreeMap;

use distill_core::{JobPhase, JobRecord};
use distill_export::PromotedSlotStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::discover::DiscoveredPaths;
use crate::hw_probe::PreflightReport;
use crate::supervisor::SupervisorStatus;

/// Embedded portable agent skill (`skills/mesh-distill/SKILL.md`) served over `workflow_guide`.
pub(super) const EMBEDDED_SKILL_GUIDE: &str =
    include_str!("../../../../skills/mesh-distill/SKILL.md");

/// MCP server instructions injected into LLM tool-calling contexts by Mesh-LLM and MCP clients.
pub(super) const SERVER_INSTRUCTIONS: &str = "\
Use mesh-distill for idle-GPU Mixture-of-Agents (MoA) distillation, deterministic verification, and Go/No-Go model promotion. \
Safe workflow order: \
1) Call `workflow_guide` or `check` + `discover_paths` + `list_profiles` first — NEVER guess capture, report, or task-suite file paths. \
2) If `worker_deps.ready_to_train` is false, preview `setup_worker` with `dry_run: true` before installing packages. \
3) Before mutating captures or starting training, preview with `dry_run: true` (`capture_prune`, `distill`). \
4) Monitor running jobs with `job_status` / `job_logs` (active workers automatically yield to foreground local inference when `allow_inference_observation = true`). \
5) Before promoting any model, rank existing reports via `list_reports`, grade baseline and tuned endpoints on the identical suite via `grade` (passing `model_gguf` for tuned candidates), verify a GO verdict via `compare`, then promote via `promote_job` or `promote`. \
6) Smoke-test the active promoted model via `test_endpoint` and revert anytime with `rollback`.";

/// Single machine-readable recommended next action for an AI agent or operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RecommendedStep {
    /// Short imperative title of the recommended action.
    pub(super) action: String,
    /// Exact `mesh-distill` operation name to call next.
    pub(super) tool: String,
    /// Human- and AI-readable explanation of why this step is next.
    pub(super) reason: String,
    /// Suggested JSON arguments object to pass to `tool`.
    pub(super) suggested_args: Value,
}

/// Compact counts of discovered local files returned by `workflow_guide`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct DiscoveredCounts {
    /// Number of discovered `MoA` capture JSONL files.
    pub(super) captures: usize,
    /// Number of discovered evaluation JSON reports.
    pub(super) eval_reports: usize,
    /// Number of discovered benchmark task suites.
    pub(super) task_suites: usize,
}

/// Structured live-state + workflow playbook payload returned by `workflow_guide`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct WorkflowGuideResponse {
    /// One-sentence summary of the current host and distillation pipeline state.
    pub(super) summary: String,
    /// Ordered list of concrete next tool calls grounded in live state.
    pub(super) recommended_next_steps: Vec<RecommendedStep>,
    /// Counts of durable jobs grouped by phase name.
    pub(super) job_counts: BTreeMap<String, usize>,
    /// Currently active job ID, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) active_job_id: Option<String>,
    /// Whether the promoted model slot currently has an active GGUF on disk.
    pub(super) promoted_slot_active: bool,
    /// Whether the Python training worker environment is ready to train locally.
    pub(super) ready_to_train: bool,
    /// Counts of locally discovered captures, reports, and task suites.
    pub(super) discovered_counts: DiscoveredCounts,
    /// Complete markdown workflow playbook (`skills/mesh-distill/SKILL.md`), included when requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) guide_markdown: Option<String>,
}

fn collect_recommended_steps(
    supervisor: &SupervisorStatus,
    preflight: &PreflightReport,
    jobs: &[JobRecord],
    preempted_ids: &[String],
    succeeded_ids: &[String],
    slot: &PromotedSlotStatus,
    discovered: &DiscoveredPaths,
) -> Vec<RecommendedStep> {
    let mut steps = Vec::new();

    if !preflight.worker_deps.ready_to_train {
        steps.push(RecommendedStep {
            action: "Preview Python worker environment setup".to_string(),
            tool: "setup_worker".to_string(),
            reason: format!(
                "Worker Python is missing required packages ({}); inspect the install plan first.",
                preflight.worker_deps.missing_deps.join(", ")
            ),
            suggested_args: json!({"backend": "auto", "dry_run": true}),
        });
    }

    if let Some(active_id) = supervisor.active_job_id.as_ref() {
        steps.push(RecommendedStep {
            action: "Monitor active distillation job".to_string(),
            tool: "job_logs".to_string(),
            reason: format!("Job {active_id} is currently active."),
            suggested_args: json!({"job_id": active_id.to_string(), "lines": 80}),
        });
    } else if let Some(preempted_id) = preempted_ids.first() {
        steps.push(RecommendedStep {
            action: "Resume preempted training job when GPU is idle".to_string(),
            tool: "run_job".to_string(),
            reason: format!(
                "Job {preempted_id} was cleanly checkpointed and preempted; resume once idle_gpu is true."
            ),
            suggested_args: json!({"job_id": preempted_id}),
        });
    }

    if let Some(succeeded_id) = succeeded_ids.first()
        && !slot.has_active
    {
        steps.push(RecommendedStep {
            action: "Rank evaluation reports before Go/No-Go promotion".to_string(),
            tool: "list_reports".to_string(),
            reason: format!(
                "Job {succeeded_id} succeeded and no model is promoted yet; inspect or generate base/tuned reports before calling promote_job."
            ),
            suggested_args: json!({}),
        });
    }

    if let Some(first_capture) = discovered.capture_paths.first()
        && supervisor.active_job_id.is_none()
    {
        steps.push(RecommendedStep {
            action: "Inspect discovered MoA capture log".to_string(),
            tool: "capture_inspect".to_string(),
            reason: format!(
                "Found {} capture file(s); inspect turn counts and secret hits before preparing a dataset.",
                discovered.capture_paths.len()
            ),
            suggested_args: json!({"path": first_capture, "check_emails": false}),
        });
    } else if discovered.capture_paths.is_empty() && jobs.is_empty() {
        steps.push(RecommendedStep {
            action: "Discover local captures, reports, and benchmark suites".to_string(),
            tool: "discover_paths".to_string(),
            reason: "No captures or jobs found in default state roots yet; confirm MESH_MOA_CAPTURE_PATH or ingest an explicit JSONL dataset via ingest_dataset.".to_string(),
            suggested_args: json!({}),
        });
    }

    if slot.has_active && slot.active_file_exists {
        steps.push(RecommendedStep {
            action: "Smoke-test the promoted model endpoint".to_string(),
            tool: "test_endpoint".to_string(),
            reason: "An active promoted GGUF is present on disk; send a quick sanity prompt to the local /v1 endpoint.".to_string(),
            suggested_args: json!({
                "base_url": "http://127.0.0.1:9337/v1",
                "model": "promoted",
                "prompt": "Return a JSON object {\"status\": \"ok\"} and nothing else."
            }),
        });
    }

    steps
}

/// Compute deterministic live-state advice and optional embedded playbook for AI agents.
#[must_use]
pub(super) fn build_workflow_guide(
    supervisor: &SupervisorStatus,
    preflight: &PreflightReport,
    jobs: &[JobRecord],
    slot: &PromotedSlotStatus,
    discovered: &DiscoveredPaths,
    include_guide_markdown: bool,
) -> WorkflowGuideResponse {
    let mut job_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut preempted_ids = Vec::new();
    let mut succeeded_ids = Vec::new();
    for job in jobs {
        let key = job.phase.to_string();
        *job_counts.entry(key).or_insert(0) += 1;
        match job.phase {
            JobPhase::Preempted => preempted_ids.push(job.id.to_string()),
            JobPhase::Succeeded => succeeded_ids.push(job.id.to_string()),
            _ => {}
        }
    }

    let steps = collect_recommended_steps(
        supervisor,
        preflight,
        jobs,
        &preempted_ids,
        &succeeded_ids,
        slot,
        discovered,
    );

    let summary = format!(
        "Host {}/{} (idle_gpu={}, ready_to_train={}), {} job(s), promoted_slot_active={}, {} capture(s), {} report(s).",
        preflight.os,
        preflight.arch,
        supervisor.idle_gpu,
        preflight.worker_deps.ready_to_train,
        jobs.len(),
        slot.has_active,
        discovered.capture_paths.len(),
        discovered.eval_report_paths.len()
    );

    WorkflowGuideResponse {
        summary,
        recommended_next_steps: steps,
        job_counts,
        active_job_id: supervisor.active_job_id.as_ref().map(ToString::to_string),
        promoted_slot_active: slot.has_active && slot.active_file_exists,
        ready_to_train: preflight.worker_deps.ready_to_train,
        discovered_counts: DiscoveredCounts {
            captures: discovered.capture_paths.len(),
            eval_reports: discovered.eval_report_paths.len(),
            task_suites: discovered.task_suite_paths.len(),
        },
        guide_markdown: include_guide_markdown.then(|| EMBEDDED_SKILL_GUIDE.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hw_probe::WorkerDepsProbe;
    use crate::supervisor::PreemptPolicy;

    fn base_supervisor() -> SupervisorStatus {
        SupervisorStatus {
            observation_state: "active".to_string(),
            active_inference_count: 0,
            idle_gpu: true,
            active_job_id: None,
            active_job_phase: None,
            active_job_progress: None,
            active_worker_pid: None,
            preemptions_total: 0,
            preempt_policy: PreemptPolicy::PreemptOnInference,
            auto_resume_idle_secs: 0,
            max_temp_celsius: None,
            min_free_disk_gib: None,
            max_power_mw: None,
            max_wall_secs: None,
            auto_distill_enabled: false,
            auto_distill_last_status: None,
        }
    }

    fn base_preflight(ready: bool) -> PreflightReport {
        PreflightReport {
            os: "linux".to_string(),
            arch: "x86_64".to_string(),
            mem_total_mib: Some(32_000),
            mem_available_mib: Some(16_000),
            swap_free_mib: Some(4_000),
            jetson_tegra: false,
            board_power_mw: None,
            max_temp_celsius: Some(55),
            free_disk_mib: Some(64_000),
            gpus: Vec::new(),
            mesh_llm_version: Some("0.81.0".to_string()),
            jq_version: Some("1.7".to_string()),
            skippy_quantize_found: false,
            llama_quantize_found: false,
            worker_python_version: Some("3.12".to_string()),
            mlx_lm_found: false,
            resolved_mesh_llm_bin: "mesh-llm".to_string(),
            worker_deps: WorkerDepsProbe {
                resolved_python: "python3".to_string(),
                torch_version: None,
                cuda_available: false,
                peft_found: false,
                trl_found: false,
                bitsandbytes_found: false,
                transformers_found: false,
                datasets_found: false,
                accelerate_found: false,
                mlx_lm_found: false,
                ready_to_train: ready,
                missing_deps: if ready {
                    Vec::new()
                } else {
                    vec!["torch".to_string(), "peft".to_string()]
                },
            },
        }
    }

    fn empty_slot() -> PromotedSlotStatus {
        PromotedSlotStatus {
            slot_dir: std::path::PathBuf::from("/tmp/slot"),
            has_active: false,
            active_gguf: None,
            active_file_exists: false,
            active_file_bytes: None,
            active_sha256: None,
            active_sha256_verified: None,
            previous_gguf: None,
            rollback_available: false,
        }
    }

    #[test]
    fn workflow_guide_recommends_setup_worker_and_capture_inspect_when_deps_missing() {
        let discovered = DiscoveredPaths {
            configured_capture_path: Some("/tmp/moa.jsonl".to_string()),
            capture_paths: vec!["/tmp/moa.jsonl".to_string()],
            eval_report_paths: Vec::new(),
            task_suite_paths: Vec::new(),
        };
        let guide = build_workflow_guide(
            &base_supervisor(),
            &base_preflight(false),
            &[],
            &empty_slot(),
            &discovered,
            true,
        );
        assert!(!guide.ready_to_train);
        assert_eq!(guide.recommended_next_steps[0].tool, "setup_worker");
        assert_eq!(guide.recommended_next_steps[1].tool, "capture_inspect");
        assert!(
            guide
                .guide_markdown
                .as_deref()
                .is_some_and(|m| m.contains("Standard Distillation Loop"))
        );
    }
}
