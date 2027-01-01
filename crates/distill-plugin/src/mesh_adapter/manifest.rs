//! Mesh-LLM v3 plugin manifest and host configuration schema builders.

use mesh_llm_plugin::inference_observation::inference_observation;
use mesh_llm_plugin::plugin_status::plugin_status;
use mesh_llm_plugin::{
    capability, config_boolean, config_integer, config_path, config_schema, config_setting,
    config_string, operation, plugin_manifest, proto, web_ui, web_ui_bundle, web_ui_config_section,
    web_ui_contribution, web_ui_page,
};
use serde_json::json;

use crate::cli::{DEFAULT_WORKER_PYTHON, DEFAULT_WORKER_SCRIPT};

use super::args::{
    CaptureInspectOpArgs, CapturePruneOpArgs, CompareOpArgs, DeleteProfileOpArgs, DistillOpArgs,
    EmptyArgs, ExportPlanOpArgs, GradeOpArgs, IngestDatasetOpArgs, JobIdOpArgs, JobLogsOpArgs,
    ListReportsOpArgs, PlanJobOpArgs, PrepareOpArgs, PromoteJobOpArgs, PromoteOpArgs,
    RollbackOpArgs, SaveProfileOpArgs, SearchHfOpArgs, SetupWorkerOpArgs, SlotStatusOpArgs,
    TestEndpointOpArgs, VerifyBundleOpArgs, WorkflowGuideOpArgs,
};

fn build_config_schema(plugin_name: &str) -> mesh_llm_plugin::PluginConfigSchemaBuilder {
    config_schema(plugin_name)
        .setting(
            config_setting("jobs_dir", config_path()).description(
                "Directory storing durable atomic job state JSON records (defaults to $XDG_STATE_HOME/mesh-distill/jobs).",
            ),
        )
        .setting(
            config_setting("worker_python", config_string())
                .description(
                    "Python interpreter with peft/trl/bitsandbytes or mlx_lm (auto-detects managed setup-worker venv when default).",
                )
                .default_value(&json!(DEFAULT_WORKER_PYTHON)),
        )
        .setting(
            config_setting("worker_script", config_path())
                .description(
                    "Path to isolated GPU worker script (workers/cuda-qlora/worker.py or workers/mlx-lora/worker.py).",
                )
                .default_value(&json!(DEFAULT_WORKER_SCRIPT)),
        )
        .setting(
            config_setting("preempt_on_inference", config_boolean())
                .description(
                    "Immediately reap active training workers when local host inference starts.",
                )
                .default_value(&json!(true)),
        )
        .setting(
            config_setting("auto_resume_idle_secs", config_integer())
                .description(
                    "Automatically resume Preempted training jobs once local inference stays idle for this many seconds (0 disables).",
                )
                .default_value(&json!(0)),
        )
        .setting(
            config_setting("max_temp_celsius", config_integer())
                .description(
                    "Optional GPU/SoC thermal ceiling in degrees Celsius (0 disables, or 40..=110) before deferring training admission.",
                )
                .default_value(&json!(0)),
        )
        .setting(
            config_setting("min_free_disk_gib", config_integer())
                .description(
                    "Optional minimum free disk headroom in GiB (0 disables, or 1..=10000) required on output_dir before admitting a job.",
                )
                .default_value(&json!(0)),
        )
        .setting(
            config_setting("max_power_mw", config_integer())
                .description(
                    "Optional maximum Jetson INA3221 board or desktop NVIDIA GPU power in milliwatts (0 disables, or 1000..=1000000) before deferring training admission.",
                )
                .default_value(&json!(0)),
        )
        .setting(
            config_setting("max_wall_secs", config_integer())
                .description(
                    "Optional default per-job wall-time ceiling in seconds (0 disables, or 60..=604800) before clean checkpoint preemption.",
                )
                .default_value(&json!(0)),
        )
        .setting(
            config_setting("auto_distill_enabled", config_boolean())
                .description(
                    "Opt-in autonomous idle-GPU distillation: automatically prepare and launch bounded open-traffic training when captures grow while GPU is idle.",
                )
                .default_value(&json!(false)),
        )
        .setting(
            config_setting("auto_distill_capture_path", config_path())
                .description(
                    "Capture JSONL file watched by autonomous idle-GPU auto-distill (falls back to MESH_MOA_CAPTURE_PATH when unset).",
                ),
        )
        .setting(
            config_setting("auto_distill_min_examples", config_integer())
                .description(
                    "Minimum verified SFT examples required before autonomous auto-distill launches a job (1..=100000, default 25).",
                )
                .default_value(&json!(25)),
        )
        .setting(
            config_setting("auto_distill_profile", config_string())
                .description(
                    "Hardware profile ID used by autonomous auto-distill (default `edge`).",
                )
                .default_value(&json!("edge")),
        )
        .setting(
            config_setting("auto_distill_cooldown_secs", config_integer())
                .description(
                    "Minimum cooldown in seconds between autonomous auto-distill attempts (60..=604800, default 3600).",
                )
                .default_value(&json!(3600)),
        )
}

fn build_web_ui_manifest() -> mesh_llm_plugin::PluginWebUiBuilder {
    web_ui()
        .bundle(web_ui_bundle("main", "bundle"))
        .page(
            web_ui_page("jobs", "Distillation", "jobs", "register-mesh-plugin-ui.js")
                .bundle_id("main")
                .primary_placement()
                .host_header(false),
        )
        .config_section(
            web_ui_config_section(
                "guardrails",
                "Distillation Guardrails",
                "register-mesh-plugin-ui.js",
            )
            .parent_tab("integrations")
            .bundle_id("main"),
        )
        .contribution(
            web_ui_contribution(
                "logs-distill",
                "logs_request",
                "Distillation",
                "register-mesh-plugin-ui.js",
            )
            .bundle_id("main"),
        )
}

/// Build the Mesh-LLM v3 `PluginManifest` for `mesh-distill`.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "declarative plugin manifest listing all 31 MCP/IPC operations"
)]
pub fn build_manifest(plugin_name: &str) -> proto::PluginManifest {
    let schema = build_config_schema(plugin_name);

    plugin_manifest()
        .item(capability("model-trainer.v1"))
        .item(capability("distiller:moa-v1"))
        .item(schema)
        .item(build_web_ui_manifest())
        .item(inference_observation().required(false))
        .item(plugin_status(1).required(false))
        .item(
            operation::<WorkflowGuideOpArgs>(
                "workflow_guide",
                "[Read-only] Start here. Return live host/job/slot summary, deterministic ordered recommended_next_steps with suggested tool arguments, and the complete distillation workflow playbook.",
            )
            .title("Workflow Guide & Next Steps"),
        )
        .item(
            operation::<EmptyArgs>(
                "status",
                "[Read-only] Return supervisor status, active inference count, idle_gpu flag, active job progress, guardrail limits, and preemption counters.",
            )
            .title("Supervisor Status"),
        )
        .item(
            operation::<EmptyArgs>(
                "check",
                "[Read-only] Probe host RAM, swap, GPU/Jetson unified memory, board/GPU power, temperature, disk headroom, Python worker packages, and quantizer toolchains.",
            )
            .title("Host Hardware & Worker Preflight"),
        )
        .item(
            operation::<EmptyArgs>(
                "discover_paths",
                "[Read-only] Discover local MoA capture JSONL files, evaluation report JSON files, and benchmark task suites under safe bounded roots. Call this before guessing file paths.",
            )
            .title("Discover Local Paths"),
        )
        .item(
            operation::<ListReportsOpArgs>(
                "list_reports",
                "[Read-only] Discover and rank evaluation JSON reports by eval strict-pass % and reasoning score (experiment leaderboard) before calling compare or promote.",
            )
            .title("Rank Evaluation Reports"),
        )
        .item(
            operation::<SearchHfOpArgs>(
                "search_hf",
                "[Read-only] Search public Hugging Face Hub models or datasets by keyword (sorted by downloads, up to 15 results, no credentials sent).",
            )
            .title("Search Hugging Face Hub"),
        )
        .item(
            operation::<TestEndpointOpArgs>(
                "test_endpoint",
                "[Read-only] Send one bounded smoke-test chat prompt to a loopback http:// or https:// OpenAI-compatible /v1 endpoint and return reply, latency_ms, and token counts.",
            )
            .title("Smoke-Test Model Endpoint"),
        )
        .item(
            operation::<SetupWorkerOpArgs>(
                "setup_worker",
                "[Mutating; supports dry_run] Bootstrap or preview the managed isolated Python training venv (CUDA or Apple Silicon MLX). Call with dry_run: true first.",
            )
            .title("Setup Python Worker Venv"),
        )
        .item(
            operation::<EmptyArgs>(
                "list_profiles",
                "[Read-only] List built-in and user-saved hardware training profiles (edge, workstation, apple-silicon, and custom IDs) from profiles.json.",
            )
            .title("List Hardware Profiles"),
        )
        .item(
            operation::<SaveProfileOpArgs>(
                "save_profile",
                "[Mutating] Create or update a persistent hardware training profile in profiles.json.",
            )
            .title("Save Hardware Profile"),
        )
        .item(
            operation::<DeleteProfileOpArgs>(
                "delete_profile",
                "[Mutating] Delete a custom profile or reset an overridden built-in profile back to factory defaults.",
            )
            .title("Delete or Reset Profile"),
        )
        .item(
            operation::<CaptureInspectOpArgs>(
                "capture_inspect",
                "[Read-only] Inspect turn counts, timestamp range, and detected secret hits in a MoA capture JSONL log.",
            )
            .title("Inspect Capture Log"),
        )
        .item(
            operation::<CapturePruneOpArgs>(
                "capture_prune",
                "[Mutating; supports dry_run] Atomically prune old or secret-bearing turns from a MoA capture JSONL log. Preview with dry_run: true first.",
            )
            .title("Prune Capture Log"),
        )
        .item(
            operation::<PrepareOpArgs>(
                "prepare",
                "[Mutating] Ingest MoA capture JSONL logs into verified, secret-scrubbed, holdout-leak-free train_sft.jsonl and optional train_dpo.jsonl datasets.",
            )
            .title("Prepare Verified Dataset"),
        )
        .item(
            operation::<IngestDatasetOpArgs>(
                "ingest_dataset",
                "[Mutating] Normalize explicit consented chat, tools, completions, or text JSONL datasets into redacted train_sft.jsonl + split SHA-256 manifest.",
            )
            .title("Ingest Consented Dataset"),
        )
        .item(
            operation::<DistillOpArgs>(
                "distill",
                "[Mutating; supports dry_run] One-shot distillation pipeline: prepare captures -> check min_examples yield gate -> plan job -> launch preemptible training. Always preview with dry_run: true first.",
            )
            .title("One-Shot Distill Pipeline"),
        )
        .item(
            operation::<PlanJobOpArgs>(
                "plan_job",
                "[Mutating] Create a durable restart-safe QLoRA SFT (+ optional DPO and post-train GGUF export/gate) job record without starting it yet.",
            )
            .title("Plan Distillation Job"),
        )
        .item(
            operation::<JobIdOpArgs>(
                "run_job",
                "[Mutating] Admit and launch (or resume a Preempted) isolated GPU training worker subprocess when local host inference is idle.",
            )
            .title("Run or Resume Job"),
        )
        .item(
            operation::<JobIdOpArgs>(
                "job_status",
                "[Read-only] Return a single durable distillation job record, phase, progress, and output paths by job_id.",
            )
            .title("Get Job Status"),
        )
        .item(
            operation::<EmptyArgs>(
                "list_jobs",
                "[Read-only] List all durable distillation jobs sorted by creation time with job_id tie-breaker.",
            )
            .title("List Distillation Jobs"),
        )
        .item(
            operation::<JobLogsOpArgs>(
                "job_logs",
                "[Read-only] Return bounded trailing lines of worker-<job_id>.log and eval-server-<job_id>.log for diagnosing progress or failures.",
            )
            .title("Read Job Logs"),
        )
        .item(
            operation::<JobIdOpArgs>(
                "cancel_job",
                "[Mutating] Immediately reap any running GPU worker process group for job_id and mark it Cancelled.",
            )
            .title("Cancel Active Job"),
        )
        .item(
            operation::<JobIdOpArgs>(
                "delete_job",
                "[Mutating] Delete a non-running job record from jobs_dir without removing trained output_dir artifacts on disk.",
            )
            .title("Delete Job Record"),
        )
        .item(
            operation::<VerifyBundleOpArgs>(
                "verify_bundle",
                "[Read-only] Cryptographically verify bundle-manifest.json SHA-256 hashes against adapter, fused SafeTensors, tokenizer, and GGUF artifacts.",
            )
            .title("Verify Artifact Bundle"),
        )
        .item(
            operation::<ExportPlanOpArgs>(
                "export_plan",
                "[Read-only] Construct a deterministic SafeTensors -> BF16 GGUF -> quantized GGUF export plan and shell commands without modifying disk.",
            )
            .title("Preview GGUF Export Plan"),
        )
        .item(
            operation::<GradeOpArgs>(
                "grade",
                "[Mutating] Grade a live OpenAI-compatible /v1 inference endpoint on benchmark splits (default eval,control) and write an evaluation JSON report. Pass model_gguf for tuned candidates to bind model_sha256.",
            )
            .title("Grade Live Endpoint"),
        )
        .item(
            operation::<CompareOpArgs>(
                "compare",
                "[Read-only] Compare Base vs. Tuned evaluation JSON reports against pre-registered Go/No-Go reasoning, strict-pass, control non-regression, grounding, and per-slice gates, returning task-by-task diffs.",
            )
            .title("Compare Base vs Tuned Reports"),
        )
        .item(
            operation::<PromoteJobOpArgs>(
                "promote_job",
                "[Mutating] Promote a completed job's exported GGUF into the active model slot iff Base vs. Tuned passes Go/No-Go gates, updating bundle-manifest.json.",
            )
            .title("Promote Verified Job"),
        )
        .item(
            operation::<PromoteOpArgs>(
                "promote",
                "[Mutating] Atomically promote a candidate GGUF file into slot_dir/active.json iff Base vs. Tuned passes Go/No-Go gates.",
            )
            .title("Promote Candidate GGUF"),
        )
        .item(
            operation::<RollbackOpArgs>(
                "rollback",
                "[Mutating] Atomically roll back slot_dir/active.json to the previous verified promoted GGUF.",
            )
            .title("Rollback Active Model Slot"),
        )
        .item(
            operation::<SlotStatusOpArgs>(
                "slot_status",
                "[Read-only] Inspect active promoted GGUF metadata, on-disk SHA-256 verification, and rollback availability.",
            )
            .title("Promoted Model Slot Status"),
        )
        .build()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mesh_llm_plugin::package_manifest_json;

    use super::*;

    #[test]
    fn manifest_declares_web_ui_and_ships_entry_bundle() {
        let manifest = build_manifest("mesh-distill");
        let parsed: serde_json::Value =
            serde_json::from_str(&package_manifest_json(&manifest).expect("package manifest"))
                .expect("valid manifest json");
        assert_eq!(parsed["web_ui"]["pages"][0]["route"], "jobs");
        assert_eq!(parsed["web_ui"]["pages"][0]["host_header"], false);
        assert_eq!(
            parsed["web_ui"]["pages"][0]["entry_script"],
            "register-mesh-plugin-ui.js"
        );
        assert_eq!(parsed["web_ui"]["config_sections"][0]["id"], "guardrails");
        assert!(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bundle/register-mesh-plugin-ui.js")
                .is_file(),
            "built Svelte UI bundle must exist at bundle/register-mesh-plugin-ui.js"
        );
    }

    #[test]
    fn manifest_operations_carry_titles_and_non_empty_schema_property_descriptions() {
        let manifest = build_manifest("mesh-distill");
        assert_eq!(manifest.operations.len(), 31);
        for op in &manifest.operations {
            assert!(
                op.title.as_deref().is_some_and(|t| !t.trim().is_empty()),
                "operation `{}` is missing a title",
                op.name
            );
            assert!(
                op.description.starts_with("[Read-only]")
                    || op.description.starts_with("[Mutating"),
                "operation `{}` description must declare [Read-only] or [Mutating]: {}",
                op.name,
                op.description
            );
            let schema: serde_json::Value =
                serde_json::from_str(&op.input_schema_json).expect("valid input schema");
            if let Some(props) = schema.get("properties").and_then(|v| v.as_object()) {
                for (field, def) in props {
                    assert!(
                        def.get("description")
                            .and_then(|v| v.as_str())
                            .is_some_and(|d| !d.trim().is_empty()),
                        "operation `{}` property `{field}` is missing a JSON Schema description",
                        op.name
                    );
                }
            }
        }
    }
}
