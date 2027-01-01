//! JSON-schema operation argument structs and default value helpers for `mesh-distill`.
//!
//! Every field carries a doc comment so `schemars` emits descriptive JSON Schemas for
//! MCP and Mesh-LLM AI agents.

use distill_core::JobSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct NegotiatedCaps {
    pub(super) inference_observation: bool,
    pub(super) plugin_status: bool,
}

/// Empty input object for parameterless read-only operations.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct EmptyArgs {}

/// Arguments for `workflow_guide`: return live pipeline summary, next-step recommendations, and playbook.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct WorkflowGuideOpArgs {
    /// Include the full `skills/mesh-distill/SKILL.md` markdown playbook in `guide_markdown` (default `true`).
    #[serde(default = "default_true_flag")]
    pub(super) include_guide_markdown: bool,
}

/// Arguments for `list_reports`: discover and rank local evaluation JSON reports.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct ListReportsOpArgs {
    /// Optional additional evaluation JSON file paths to include alongside auto-discovered reports.
    #[serde(default)]
    pub(super) extra_paths: Vec<String>,
}

/// Arguments for `test_endpoint`: send a single bounded smoke-test prompt to a local/HTTPS `/v1` endpoint.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct TestEndpointOpArgs {
    /// OpenAI-compatible `/v1` base URL (loopback `http://127.0.0.1:9337/v1` or `https://...`).
    pub(super) base_url: String,
    /// Model identifier served by the endpoint (e.g. `Qwen3-4B-Q4_K_M`).
    pub(super) model: String,
    /// User prompt text to send for the smoke test.
    pub(super) prompt: String,
    /// Optional system instruction prepended before the user prompt.
    #[serde(default)]
    pub(super) system_prompt: Option<String>,
    /// Maximum tokens to generate (`1..=1024`, default `256`).
    #[serde(default = "default_probe_max_tokens")]
    pub(super) max_tokens: u32,
    /// HTTP timeout in seconds (`5..=120`, default `45`).
    #[serde(default = "default_probe_timeout_secs")]
    pub(super) timeout_secs: u64,
}

const fn default_probe_max_tokens() -> u32 {
    256
}

const fn default_probe_timeout_secs() -> u64 {
    45
}

/// Arguments for `search_hf`: read-only public Hugging Face Hub search for models or datasets.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct SearchHfOpArgs {
    /// Free-text search query (e.g. `Qwen3-4B` or `sql`).
    pub(super) query: String,
    /// Catalog to query: `"models"` (default) or `"datasets"`.
    #[serde(default)]
    pub(super) kind: Option<String>,
    /// Maximum number of results to return (`1..=15`, default `8`).
    #[serde(default = "default_hf_limit")]
    pub(super) limit: usize,
}

const fn default_hf_limit() -> usize {
    8
}

/// Arguments for `prepare`: ingest `MoA` capture JSONL logs into verified, leak-free SFT and DPO datasets.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct PrepareOpArgs {
    /// One or more `MoA` capture `.jsonl` file paths (call `discover_paths` first to locate them).
    pub(super) capture_paths: Vec<String>,
    /// Benchmark task suite `.jsonl` path (required when `open_traffic` is `false`; disallowed when `true`).
    #[serde(default)]
    pub(super) tasks_path: Option<String>,
    /// Output directory where `train_sft.jsonl`, optional `train_dpo.jsonl`, and `manifest.json` are written.
    pub(super) out_dir: String,
    /// Minimum distinct worker drafts required per `MoA` turn to mine DPO pairs (default `2`).
    #[serde(default = "default_two")]
    pub(super) min_drafts: usize,
    /// Minimum deterministic verifier score (`0..=100`, default `100`) required to keep a training example.
    #[serde(default = "default_hundred")]
    pub(super) min_score: u32,
    /// When `true`, recover verified worker drafts if the synthesized `MoA` answer failed verification.
    #[serde(default)]
    pub(super) recover_verified_drafts: bool,
    /// Set `true` for open-traffic captures without a fixed task suite (pair with `holdout_tasks_path`).
    #[serde(default)]
    pub(super) open_traffic: bool,
    /// Held-out eval task `.jsonl` path whose prompts are strictly blocked from training data (requires `open_traffic: true`).
    #[serde(default)]
    pub(super) holdout_tasks_path: Option<String>,
    /// Secret handling policy: `"redact"` (default), `"drop"`, or `"off"`.
    #[serde(default)]
    pub(super) secret_policy: Option<String>,
    /// Also redact email addresses when `secret_policy` is `"redact"` or `"drop"`.
    #[serde(default)]
    pub(super) redact_emails: bool,
}

/// Arguments for `capture_inspect`: inspect turn counts, timestamps, and secret hits in a capture JSONL log.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CaptureInspectOpArgs {
    /// Path to a `MoA` capture `.jsonl` file.
    pub(super) path: String,
    /// Also scan turns for email addresses in addition to high-confidence API tokens/keys.
    #[serde(default)]
    pub(super) check_emails: bool,
}

/// Arguments for `capture_prune`: prune old or secret-bearing turns from a capture JSONL log.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CapturePruneOpArgs {
    /// Path to the `MoA` capture `.jsonl` file to prune in place.
    pub(super) path: String,
    /// Optional retention window in days; drops turns older than `max_age_days`.
    #[serde(default)]
    pub(super) max_age_days: Option<u64>,
    /// Drop turns containing detected secrets when `true`.
    #[serde(default)]
    pub(super) drop_secrets: bool,
    /// Treat email addresses as secret hits when `drop_secrets` is `true`.
    #[serde(default)]
    pub(super) check_emails: bool,
    /// Preview prune counts without modifying the file when `true` (recommended first).
    #[serde(default)]
    pub(super) dry_run: bool,
}

/// Arguments for `slot_status`: inspect active promoted GGUF metadata, SHA-256 verification, and rollback availability.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct SlotStatusOpArgs {
    /// Optional promoted slot directory (defaults to `$XDG_STATE_HOME/mesh-distill/promoted`).
    #[serde(default)]
    pub(super) slot_dir: Option<String>,
    /// Skip recomputing SHA-256 over the active GGUF file for faster status checks.
    #[serde(default)]
    pub(super) no_verify_sha256: bool,
}

/// Arguments for `job_logs`: read bounded trailing lines from worker and eval-server logs.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct JobLogsOpArgs {
    /// Durable distillation job ID (from `list_jobs`, `plan_job`, or `distill`).
    pub(super) job_id: String,
    /// Number of trailing log lines to return per log file (default `100`).
    #[serde(default = "default_log_lines")]
    pub(super) lines: usize,
}

const fn default_log_lines() -> usize {
    100
}

const fn default_two() -> usize {
    2
}

const fn default_hundred() -> u32 {
    100
}

/// Arguments for `ingest_dataset`: normalize explicit consented JSONL datasets into redacted `train_sft.jsonl`.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct IngestDatasetOpArgs {
    /// One or more input `.jsonl` dataset file paths.
    pub(super) input_paths: Vec<String>,
    /// Output directory for `train_sft.jsonl` and split SHA-256 manifest.
    pub(super) out_dir: String,
    /// Input record format: `"auto"` (default), `"chat"`, `"tools"`, `"completions"`, or `"text"`.
    #[serde(default)]
    pub(super) format: Option<String>,
    /// Optional explicit validation split `.jsonl` path.
    #[serde(default)]
    pub(super) val_path: Option<String>,
    /// Optional explicit held-out test split `.jsonl` path.
    #[serde(default)]
    pub(super) test_path: Option<String>,
    /// Secret handling policy: `"redact"` (default), `"drop"`, or `"off"`.
    #[serde(default)]
    pub(super) secret_policy: Option<String>,
    /// Also redact email addresses when secret scanning is enabled.
    #[serde(default)]
    pub(super) redact_emails: bool,
}

/// Arguments for `promote_job`: promote a completed job's exported GGUF after Go/No-Go verification.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct PromoteJobOpArgs {
    /// Completed distillation job ID whose exported GGUF should be promoted.
    pub(super) job_id: String,
    /// Path to baseline evaluation JSON report (required unless stored in the job's post-train spec).
    #[serde(default)]
    pub(super) base_report_path: Option<String>,
    /// Path to tuned candidate evaluation JSON report (required unless stored in the job's post-train spec).
    #[serde(default)]
    pub(super) tuned_report_path: Option<String>,
    /// Optional promoted slot directory override.
    #[serde(default)]
    pub(super) slot_dir: Option<String>,
    /// Allow promotion when `tuned_report.model_sha256` is absent (default `false`; keep `false` for verified promotion).
    #[serde(default)]
    pub(super) allow_unverified_digest: bool,
}

/// Arguments for `plan_job`: create a durable restart-safe `QLoRA` SFT (+ optional DPO/export/gate) job record.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct PlanJobOpArgs {
    /// Base Hugging Face model ID or local model directory (e.g. `Qwen/Qwen3-4B`).
    pub(super) base_model: String,
    /// Optional pinned Hugging Face commit revision SHA for reproducibility.
    #[serde(default)]
    pub(super) base_model_revision: Option<String>,
    /// Training recipe: `"sft-lora"` or `"sft-dpo-lora"`.
    #[serde(default)]
    pub(super) recipe: Option<String>,
    /// Path to prepared `train_sft.jsonl`.
    pub(super) train_sft_path: String,
    /// Optional path to `val_sft.jsonl`.
    #[serde(default)]
    pub(super) val_sft_path: Option<String>,
    /// Optional path to `train_dpo.jsonl` (used with `sft-dpo-lora`).
    #[serde(default)]
    pub(super) train_dpo_path: Option<String>,
    /// Output directory where adapters, fused `SafeTensors`, GGUF exports, and logs are written.
    pub(super) output_dir: String,
    /// Maximum sequence length in tokens (default `2048`).
    #[serde(default = "default_seq_len")]
    pub(super) max_seq_len: u32,
    /// `LoRA` rank `r` (default `16`).
    #[serde(default = "default_lora_r")]
    pub(super) lora_r: u32,
    /// `LoRA` scaling `alpha` (default `32`).
    #[serde(default = "default_lora_alpha")]
    pub(super) lora_alpha: u32,
    /// Optional checkpoint save cadence in optimizer steps.
    #[serde(default)]
    pub(super) checkpoint_interval_steps: Option<u32>,
    /// Optional wall-time ceiling in seconds before clean checkpoint preemption.
    #[serde(default)]
    pub(super) max_wall_secs: Option<u64>,
    /// Optional SPDX license string recorded in `bundle-manifest.json`.
    #[serde(default)]
    pub(super) license: Option<String>,
    /// Export fused `SafeTensors` and quantized GGUF automatically after training finishes.
    #[serde(default)]
    pub(super) export_gguf: bool,
    /// Optional baseline eval report JSON path for automated post-train Go/No-Go gating.
    #[serde(default)]
    pub(super) promote_base_report_path: Option<String>,
    /// Optional tuned eval report JSON path for automated post-train Go/No-Go gating.
    #[serde(default)]
    pub(super) promote_tuned_report_path: Option<String>,
    /// Optional local OpenAI-compatible `/v1` URL used for automated post-train grading.
    #[serde(default)]
    pub(super) promote_eval_base_url: Option<String>,
    /// Automatically serve the exported GGUF locally with `mesh-llm` for post-train grading.
    #[serde(default)]
    pub(super) promote_auto_serve: bool,
    /// Optional context window size for `--promote-auto-serve`.
    #[serde(default)]
    pub(super) promote_eval_ctx_size: Option<u32>,
    /// Benchmark task suite `.jsonl` path for automated post-train grading.
    #[serde(default)]
    pub(super) promote_tasks_path: Option<String>,
    /// Optional promoted slot directory for automated post-train promotion.
    #[serde(default)]
    pub(super) promote_slot_dir: Option<String>,
}

const fn default_seq_len() -> u32 {
    JobSpec::DEFAULT_MAX_SEQ_LEN
}

const fn default_lora_r() -> u32 {
    JobSpec::DEFAULT_LORA_R
}

const fn default_lora_alpha() -> u32 {
    JobSpec::DEFAULT_LORA_ALPHA
}

/// Arguments referencing a single durable job by `job_id`.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct JobIdOpArgs {
    /// Durable distillation job ID (from `list_jobs`, `plan_job`, or `distill`).
    pub(super) job_id: String,
}

/// Arguments for `compare`: evaluate Base vs. Tuned reports against Go/No-Go anti-regression gates.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct CompareOpArgs {
    /// Path to baseline evaluation report JSON file.
    pub(super) base_report_path: String,
    /// Path to tuned candidate evaluation report JSON file.
    pub(super) tuned_report_path: String,
    /// Optional minimum task count per slice before enforcing per-slice non-regression (default `6`).
    #[serde(default)]
    pub(super) min_slice_count: Option<std::num::NonZeroUsize>,
}

/// Arguments for `export_plan`: build a deterministic `SafeTensors` -> BF16 GGUF -> quantized GGUF plan.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct ExportPlanOpArgs {
    /// Base Hugging Face model ID or local path.
    pub(super) base_model: String,
    /// Directory containing trained `LoRA` adapter files.
    pub(super) adapter_dir: String,
    /// Work directory where fused `SafeTensors` and GGUF artifacts will be staged.
    pub(super) work_dir: String,
    /// Target GGUF quantization preset (e.g. `Q4_K_M`, `Q5_K_M`, `Q8_0`, `BF16`; default `Q4_K_M`).
    #[serde(default = "default_quant_type")]
    pub(super) quant_type: String,
}

fn default_quant_type() -> String {
    JobSpec::DEFAULT_QUANT_TYPE.to_string()
}

/// Arguments for `promote`: atomically promote a candidate GGUF into `slot_dir/active.json` iff Go/No-Go passes.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct PromoteOpArgs {
    /// Path to candidate quantized `.gguf` file on disk.
    pub(super) candidate_gguf: String,
    /// Path to baseline evaluation JSON report.
    pub(super) base_report_path: String,
    /// Path to tuned candidate evaluation JSON report.
    pub(super) tuned_report_path: String,
    /// Optional promoted slot directory override.
    #[serde(default)]
    pub(super) slot_dir: Option<String>,
    /// Allow promotion when `tuned_report.model_sha256` is absent (default `false`).
    #[serde(default)]
    pub(super) allow_unverified_digest: bool,
}

/// Arguments for `rollback`: atomically restore the previous verified promoted GGUF.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct RollbackOpArgs {
    /// Optional promoted slot directory override.
    #[serde(default)]
    pub(super) slot_dir: Option<String>,
}

/// Arguments for `verify_bundle`: cryptographically verify `bundle-manifest.json` artifacts.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct VerifyBundleOpArgs {
    /// Bundle output directory or explicit `bundle-manifest.json` file path.
    pub(super) path: String,
}

/// Arguments for `distill`: one-shot prepare -> yield gate -> plan -> launch preemptible training job.
#[derive(Debug, Deserialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON-schema op mirrors CLI distill flags"
)]
pub(super) struct DistillOpArgs {
    /// One or more `MoA` capture `.jsonl` paths (call `discover_paths` first instead of guessing).
    pub(super) capture_paths: Vec<String>,
    /// Working directory where prepared datasets, job outputs, and exports are written.
    pub(super) work_dir: String,
    /// Optional saved or built-in hardware profile ID (`edge`, `workstation`, `apple-silicon`, or custom ID from `list_profiles`).
    #[serde(default)]
    pub(super) profile: Option<String>,
    /// Benchmark task suite `.jsonl` path (required when `open_traffic` is `false`).
    #[serde(default)]
    pub(super) tasks_path: Option<String>,
    /// Set `true` to distill open-traffic captures without a fixed task suite.
    #[serde(default)]
    pub(super) open_traffic: bool,
    /// Held-out eval task `.jsonl` path whose prompts are blocked from training data (requires `open_traffic: true`).
    #[serde(default)]
    pub(super) holdout_tasks_path: Option<String>,
    /// Base model ID override (defaults to profile's `base_model`).
    #[serde(default)]
    pub(super) base_model: Option<String>,
    /// Optional pinned Hugging Face revision SHA.
    #[serde(default)]
    pub(super) base_model_revision: Option<String>,
    /// Training recipe override: `"sft-lora"` or `"sft-dpo-lora"`.
    #[serde(default)]
    pub(super) recipe: Option<String>,
    /// Minimum distinct worker drafts per turn for DPO pair mining (default `2`).
    #[serde(default = "default_distill_min_drafts")]
    pub(super) min_drafts: usize,
    /// Minimum deterministic verifier score (`0..=100`, default `100`).
    #[serde(default = "default_distill_min_score")]
    pub(super) min_score: u32,
    /// Disable deterministic score filtering when `true` (not recommended for benchmarks).
    #[serde(default)]
    pub(super) no_grade_filter: bool,
    /// Override draft recovery flag (`true` recovers verified drafts from failed syntheses).
    #[serde(default)]
    pub(super) recover_verified_drafts: Option<bool>,
    /// Secret handling policy: `"redact"` (default), `"drop"`, or `"off"`.
    #[serde(default = "default_distill_secret_policy")]
    pub(super) secret_policy: String,
    /// Also redact email addresses during secret scrubbing.
    #[serde(default)]
    pub(super) redact_emails: bool,
    /// Minimum verified SFT examples required before launching training (yield gate, default `10`).
    #[serde(default = "default_distill_min_examples")]
    pub(super) min_examples: usize,
    /// Override maximum sequence length in tokens.
    #[serde(default)]
    pub(super) max_seq_len: Option<u32>,
    /// Override `LoRA` rank `r`.
    #[serde(default)]
    pub(super) lora_r: Option<u32>,
    /// Override `LoRA` scaling `alpha`.
    #[serde(default)]
    pub(super) lora_alpha: Option<u32>,
    /// Override checkpoint save cadence in optimizer steps.
    #[serde(default)]
    pub(super) checkpoint_interval_steps: Option<u32>,
    /// Override wall-time ceiling in seconds before clean checkpoint preemption.
    #[serde(default)]
    pub(super) max_wall_secs: Option<u64>,
    /// Optional SPDX license string for `bundle-manifest.json`.
    #[serde(default)]
    pub(super) license: Option<String>,
    /// Override automatic GGUF export after training completes.
    #[serde(default)]
    pub(super) export_gguf: Option<bool>,
    /// Optional baseline eval report JSON path for automated post-train Go/No-Go gating.
    #[serde(default)]
    pub(super) promote_base_report_path: Option<String>,
    /// Optional tuned eval report JSON path for automated post-train Go/No-Go gating.
    #[serde(default)]
    pub(super) promote_tuned_report_path: Option<String>,
    /// Optional local OpenAI-compatible `/v1` URL for automated post-train grading.
    #[serde(default)]
    pub(super) promote_eval_base_url: Option<String>,
    /// Automatically serve exported GGUF locally with `mesh-llm` for post-train grading.
    #[serde(default)]
    pub(super) promote_auto_serve: bool,
    /// Optional context size for `--promote-auto-serve`.
    #[serde(default)]
    pub(super) promote_eval_ctx_size: Option<u32>,
    /// Benchmark task suite `.jsonl` path for automated post-train grading.
    #[serde(default)]
    pub(super) promote_tasks_path: Option<String>,
    /// Optional promoted slot directory override.
    #[serde(default)]
    pub(super) promote_slot_dir: Option<String>,
    /// Side-effect-free preview mode: validate captures, yield, and resolved config without planning or training (recommended first).
    #[serde(default)]
    pub(super) dry_run: bool,
}

const fn default_distill_min_examples() -> usize {
    10
}

const fn default_distill_min_drafts() -> usize {
    2
}

const fn default_distill_min_score() -> u32 {
    100
}

fn default_distill_secret_policy() -> String {
    "redact".to_string()
}

pub(super) fn trim_non_blank(opt: Option<String>) -> Option<String> {
    opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Arguments for `save_profile`: create or update a persistent hardware training profile in `profiles.json`.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct SaveProfileOpArgs {
    /// Slug identifier (`[a-z0-9_-]+`, e.g. `edge`, `workstation`, or custom name).
    pub(super) id: String,
    /// Human-readable profile display label.
    pub(super) label: String,
    /// Optional short hardware guidance note (e.g. `Jetson Orin Nano 8 GB`).
    #[serde(default)]
    pub(super) hardware_hint: String,
    /// Base Hugging Face model ID or local path.
    pub(super) base_model: String,
    /// Training recipe: `"sft-lora"` or `"sft-dpo-lora"`.
    pub(super) recipe: String,
    /// Secret handling policy: `"redact"`, `"drop"`, or `"off"`.
    #[serde(default = "default_distill_secret_policy")]
    pub(super) secret_policy: String,
    /// Whether to recover verified worker drafts by default.
    #[serde(default = "default_true_flag")]
    pub(super) recover_verified_drafts: bool,
    /// Minimum verified examples yield gate (`1..=100000`).
    #[serde(default = "default_distill_min_examples")]
    pub(super) min_examples: usize,
    /// Maximum sequence length in tokens (`128..=32768`).
    #[serde(default = "default_seq_len")]
    pub(super) max_seq_len: u32,
    /// `LoRA` rank `r` (`1..=256`).
    #[serde(default = "default_lora_r")]
    pub(super) lora_r: u32,
    /// `LoRA` scaling `alpha` (`1..=512`).
    #[serde(default = "default_lora_alpha")]
    pub(super) lora_alpha: u32,
    /// Checkpoint save interval in optimizer steps (`1..=10000`).
    #[serde(default = "default_checkpoint_steps")]
    pub(super) checkpoint_interval_steps: u32,
    /// Default wall-time ceiling in seconds (`60..=604800`).
    #[serde(default = "default_wall_secs")]
    pub(super) max_wall_secs: u64,
    /// Target GGUF quantization preset (e.g. `Q4_K_M`, `Q5_K_M`, `Q8_0`, `BF16`).
    #[serde(default = "default_quant_type")]
    pub(super) quant_type: String,
    /// Automatically export quantized GGUF after training finishes.
    #[serde(default = "default_true_flag")]
    pub(super) export_gguf: bool,
}

/// Arguments for `delete_profile`: remove a custom profile or reset an overridden built-in profile.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct DeleteProfileOpArgs {
    /// Profile slug ID to delete or reset to built-in defaults.
    pub(super) id: String,
}

/// Arguments for `setup_worker`: bootstrap or preview the managed isolated Python training virtual environment.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct SetupWorkerOpArgs {
    /// Target backend (`auto`, `cuda`, or `mlx`; defaults to `auto`).
    #[serde(default)]
    pub(super) backend: Option<String>,
    /// Optional HTTPS `PyTorch` wheel index URL (e.g., `https://download.pytorch.org/whl/cu124`).
    #[serde(default)]
    pub(super) torch_index_url: Option<String>,
    /// Return the resolved install commands without modifying disk (recommended first).
    #[serde(default)]
    pub(super) dry_run: bool,
}

const fn default_true_flag() -> bool {
    true
}

const fn default_checkpoint_steps() -> u32 {
    25
}

const fn default_wall_secs() -> u64 {
    3_600
}

/// Arguments for `grade`: evaluate a live OpenAI-compatible `/v1` inference endpoint on benchmark splits.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct GradeOpArgs {
    /// OpenAI-compatible `/v1` base URL (e.g. `http://127.0.0.1:9337/v1`).
    pub(super) base_url: String,
    /// Model identifier served by the endpoint.
    pub(super) model: String,
    /// Path to benchmark task suite `.jsonl` file (discoverable via `discover_paths`).
    pub(super) tasks_path: String,
    /// Destination path for the saved evaluation report JSON file.
    pub(super) out_path: String,
    /// Optional local candidate `.gguf` path to bind `model_sha256` into the report for verified promotion.
    #[serde(default)]
    pub(super) model_gguf: Option<String>,
    /// Comma-separated benchmark splits to grade (default `"eval,control"`).
    #[serde(default = "default_grade_splits")]
    pub(super) splits: String,
    /// Maximum tokens generated per benchmark task (default `1024`).
    #[serde(default = "default_max_tokens")]
    pub(super) max_tokens: u32,
    /// Per-request HTTP timeout in seconds (`>= 1`, default `180`).
    #[serde(default = "default_timeout_secs")]
    pub(super) timeout_secs: u64,
}

fn default_grade_splits() -> String {
    "eval,control".to_string()
}

const fn default_max_tokens() -> u32 {
    1024
}

const fn default_timeout_secs() -> u64 {
    180
}
