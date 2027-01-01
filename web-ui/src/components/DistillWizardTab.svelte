<script lang="ts">
  import {
    buildDistillPayload,
    splitPathLines,
    type CaptureInspection,
    type CapturePruneOpPayload,
    type CapturePruneSummary,
    type DiscoveredPaths,
    type DistillOpPayload,
    type DistillProfileConfig,
    type DistillReport,
    type IngestManifest,
    type IngestOpPayload,
    type PlanJobOpPayload,
    type PreflightReport,
    type PrepareOpPayload,
    type SaveProfileOpPayload,
    type SecretPolicy,
    type TrainRecipe,
  } from "../lib/api";
  import {
    DEFAULT_PROFILES,
    SUGGESTED_BASE_MODELS,
    basenameOf,
    findProfile,
    formatWallDuration,
    isBuiltinOverridden,
    isProfileCustomized,
    recommendProfile,
  } from "../lib/profiles";
  import CaptureAndPlanTab from "./CaptureAndPlanTab.svelte";
  import CaptureHygienePanel from "./CaptureHygienePanel.svelte";
  import DatasetIngestPanel from "./DatasetIngestPanel.svelte";
  import ProfileEditorCard from "./ProfileEditorCard.svelte";
  import ProfilePicker from "./ProfilePicker.svelte";

  let {
    busyOp,
    simpleMode = false,
    preflight = null,
    profiles = DEFAULT_PROFILES,
    discovered = null,
    captureSummary,
    pruneSummary,
    distillReport,
    ingestManifest,
    onDistill,
    onSaveProfile,
    onDeleteProfile,
    onInspectCapture,
    onPruneCapture,
    onIngestDataset,
    onPrepareDataset,
    onPlanJob,
  }: {
    busyOp: string | null;
    simpleMode?: boolean;
    preflight?: PreflightReport | null;
    profiles?: readonly DistillProfileConfig[];
    discovered?: DiscoveredPaths | null;
    captureSummary: CaptureInspection | null;
    pruneSummary: CapturePruneSummary | null;
    distillReport: DistillReport | null;
    ingestManifest: IngestManifest | null;
    onDistill: (payload: DistillOpPayload) => Promise<void>;
    onSaveProfile?: (payload: SaveProfileOpPayload) => Promise<boolean>;
    onDeleteProfile?: (id: string) => Promise<boolean>;
    onInspectCapture: (path: string) => void;
    onPruneCapture: (payload: CapturePruneOpPayload) => Promise<void>;
    onIngestDataset: (payload: IngestOpPayload) => Promise<void>;
    onPrepareDataset: (payload: PrepareOpPayload) => Promise<boolean>;
    onPlanJob: (payload: PlanJobOpPayload) => Promise<void>;
  } = $props();

  type ModeId = "distill" | "hygiene" | "ingest" | "manual";
  let mode = $state<ModeId>("distill");
  let showCustomize = $state(false);
  let showProfileEditor = $state(false);
  let profileEditorAsNew = $state(false);
  let confirmDeleteProfileId = $state<string | null>(null);

  const recommendedProfileId = $derived<string>(recommendProfile(preflight).profile);
  const recommendationReason = $derived(recommendProfile(preflight).reason);
  let selectedProfile = $derived<string>(recommendedProfileId);
  const activeProfileSpec = $derived(findProfile(profiles, selectedProfile));

  // One-shot distill wizard state (profile-backed fields use writable $derived)
  let distillCaptures = $state("");
  let distillWorkDir = $state("staging/distill");
  let distillSource = $state<"open_traffic" | "benchmark_tasks">("open_traffic");
  let distillTasksPath = $state("");
  let distillHoldoutPath = $state("");
  let distillBaseModel = $derived(activeProfileSpec.base_model);
  let distillRecipe = $derived<TrainRecipe>(activeProfileSpec.recipe);
  let distillSecretPolicy = $derived<SecretPolicy>(activeProfileSpec.secret_policy);
  let distillRecoverDrafts = $derived(activeProfileSpec.recover_verified_drafts);
  let distillMinExamples = $derived(activeProfileSpec.min_examples);
  let distillExportGguf = $derived(activeProfileSpec.export_gguf);
  let distillMaxWallSecs = $derived<number>(activeProfileSpec.max_wall_secs);
  let distillCheckpointSteps = $derived<number>(activeProfileSpec.checkpoint_interval_steps);
  let distillAutoServe = $state(false);
  let distillPromoteBaseReport = $state("");
  let distillPromoteTasks = $state("");
  let distillPromoteSlotDir = $state("");

  const profileCustomized = $derived(
    isProfileCustomized(activeProfileSpec, {
      baseModel: distillBaseModel,
      recipe: distillRecipe,
      secretPolicy: distillSecretPolicy,
      recoverVerifiedDrafts: distillRecoverDrafts,
      minExamples: distillMinExamples,
      exportGguf: distillExportGguf,
      maxWallSecs: distillMaxWallSecs,
    }),
  );

  const canDeleteSelectedProfile = $derived(
    !activeProfileSpec.builtin || isBuiltinOverridden(activeProfileSpec),
  );

  const profileEditorDraft = $derived({
    id: profileEditorAsNew ? `${activeProfileSpec.id}-custom` : activeProfileSpec.id,
    label: profileEditorAsNew ? `${activeProfileSpec.label} (Custom)` : activeProfileSpec.label,
    hardware_hint: activeProfileSpec.hardware_hint,
    base_model: distillBaseModel,
    recipe: distillRecipe,
    secret_policy: distillSecretPolicy,
    recover_verified_drafts: distillRecoverDrafts,
    min_examples: distillMinExamples,
    max_seq_len: activeProfileSpec.max_seq_len,
    lora_r: activeProfileSpec.lora_r,
    lora_alpha: activeProfileSpec.lora_alpha,
    checkpoint_interval_steps: distillCheckpointSteps,
    max_wall_secs: distillMaxWallSecs,
    quant_type: activeProfileSpec.quant_type,
    export_gguf: distillExportGguf,
  });

  function handleSelectProfile(id: string): void {
    const spec = findProfile(profiles, id);
    selectedProfile = spec.id;
    confirmDeleteProfileId = null;
    distillBaseModel = spec.base_model;
    distillRecipe = spec.recipe;
    distillSecretPolicy = spec.secret_policy;
    distillRecoverDrafts = spec.recover_verified_drafts;
    distillMinExamples = spec.min_examples;
    distillExportGguf = spec.export_gguf;
    distillMaxWallSecs = spec.max_wall_secs;
    distillCheckpointSteps = spec.checkpoint_interval_steps;
  }

  function openProfileEditor(asNew: boolean): void {
    confirmDeleteProfileId = null;
    profileEditorAsNew = asNew;
    showProfileEditor = true;
  }

  async function submitSaveProfile(payload: SaveProfileOpPayload): Promise<void> {
    if (!onSaveProfile) return;
    const ok = await onSaveProfile(payload);
    if (ok) {
      selectedProfile = payload.id;
      showProfileEditor = false;
    }
  }

  async function confirmDeleteSelectedProfile(): Promise<void> {
    if (!onDeleteProfile) return;
    const targetId = activeProfileSpec.id;
    const wasBuiltin = activeProfileSpec.builtin;
    const ok = await onDeleteProfile(targetId);
    if (ok) {
      confirmDeleteProfileId = null;
      if (!wasBuiltin) {
        handleSelectProfile(recommendedProfileId);
      }
    }
  }

  const canDistill = $derived(
    busyOp === null &&
      splitPathLines(distillCaptures).length > 0 &&
      distillWorkDir.trim().length > 0 &&
      distillBaseModel.trim().length > 0 &&
      (!distillAutoServe ||
        !distillExportGguf ||
        (distillPromoteBaseReport.trim().length > 0 && distillPromoteTasks.trim().length > 0)),
  );

  async function submitDistill(dryRun: boolean): Promise<void> {
    const payload = buildDistillPayload({
      capturePathsRaw: distillCaptures,
      workDir: distillWorkDir,
      profile: selectedProfile,
      mode: distillSource,
      tasksPath: distillTasksPath,
      holdoutTasksPath: distillHoldoutPath,
      baseModel: distillBaseModel,
      recipe: distillRecipe,
      secretPolicy: distillSecretPolicy,
      recoverVerifiedDrafts: distillRecoverDrafts,
      minExamples: distillMinExamples,
      maxWallSecs: distillMaxWallSecs,
      checkpointIntervalSteps: distillCheckpointSteps,
      exportGguf: distillExportGguf,
      promoteAutoServe: distillAutoServe,
      promoteBaseReportPath: distillPromoteBaseReport,
      promoteTasksPath: distillPromoteTasks,
      promoteSlotDir: distillPromoteSlotDir,
      dryRun,
    });
    await onDistill(payload);
  }

  function appendPathLine(current: string, path: string): string {
    const existing = splitPathLines(current);
    if (existing.includes(path)) return current;
    return existing.length === 0 ? path : `${existing.join("\n")}\n${path}`;
  }

  function distillTone(status: DistillReport["status"]): "good" | "warn" | "bad" {
    if (status === "dry_run_ready" || status === "started" || status === "completed") return "good";
    if (status === "insufficient_yield" || status === "preempted") return "warn";
    return "bad";
  }
</script>

<div class="stack">
  {#if !simpleMode}
    <div class="subtabs" role="tablist" aria-label="Distillation and data tools">
      <button
        type="button"
        role="tab"
        class={["subtab", mode === "distill" && "active"]}
        aria-selected={mode === "distill"}
        onclick={() => (mode = "distill")}
      >
        One-Shot Distill
      </button>
      <button
        type="button"
        role="tab"
        class={["subtab", mode === "hygiene" && "active"]}
        aria-selected={mode === "hygiene"}
        onclick={() => (mode = "hygiene")}
      >
        Capture Hygiene
      </button>
      <button
        type="button"
        role="tab"
        class={["subtab", mode === "ingest" && "active"]}
        aria-selected={mode === "ingest"}
        onclick={() => (mode = "ingest")}
      >
        Dataset Ingest
      </button>
      <button
        type="button"
        role="tab"
        class={["subtab", mode === "manual" && "active"]}
        aria-selected={mode === "manual"}
        onclick={() => (mode = "manual")}
      >
        Manual Prepare &amp; Plan
      </button>
    </div>
  {/if}

  <div hidden={!simpleMode && mode !== "distill"} class="stack">
    <section class="panel" aria-label="One-shot distillation wizard">
      <h3>{simpleMode ? "Quick Distill" : "One-Shot Distillation Wizard"}</h3>
      <p class="muted">
        {#if simpleMode}
          Pick a hardware profile, point at your MoA capture file, and preview or start bounded
          idle-GPU training.
        {:else}
          Prepare MoA captures, verify the minimum yield gate, and launch an isolated preemptible
          training job (with optional dry-run preview before touching disk).
        {/if}
      </p>

      <ProfilePicker
        {profiles}
        selected={activeProfileSpec.id}
        recommended={recommendedProfileId}
        customized={profileCustomized}
        {recommendationReason}
        onSelect={handleSelectProfile}
      />

      {#if onSaveProfile || onDeleteProfile}
        <div class="customize-row">
          {#if onSaveProfile}
            <button
              type="button"
              class="btn"
              disabled={busyOp !== null}
              onclick={() => openProfileEditor(false)}
            >
              Edit "{activeProfileSpec.label}"
            </button>
            <button
              type="button"
              class="btn"
              disabled={busyOp !== null}
              onclick={() => openProfileEditor(true)}
            >
              Save as New Profile…
            </button>
          {/if}
          {#if onDeleteProfile && canDeleteSelectedProfile}
            {#if confirmDeleteProfileId === activeProfileSpec.id}
              <button
                type="button"
                class="btn danger"
                disabled={busyOp !== null}
                onclick={confirmDeleteSelectedProfile}
              >
                {activeProfileSpec.builtin ? "Confirm Reset" : "Confirm Delete"}
              </button>
              <button
                type="button"
                class="btn"
                disabled={busyOp !== null}
                onclick={() => (confirmDeleteProfileId = null)}
              >
                Keep
              </button>
            {:else}
              <button
                type="button"
                class="btn"
                disabled={busyOp !== null}
                onclick={() => (confirmDeleteProfileId = activeProfileSpec.id)}
              >
                {activeProfileSpec.builtin ? "Reset Built-in" : "Delete Profile"}
              </button>
            {/if}
          {/if}
        </div>
      {/if}

      {#if showProfileEditor && onSaveProfile}
        <ProfileEditorCard
          {busyOp}
          initialDraft={profileEditorDraft}
          onSave={submitSaveProfile}
          onCancel={() => (showProfileEditor = false)}
        />
      {/if}

      <div class="form">
        <label>
          Capture JSONL paths (one per line or comma-separated)
          <textarea
            rows="2"
            bind:value={distillCaptures}
            placeholder="/path/to/moa-captures.jsonl"
          ></textarea>
        </label>
        {#if discovered && discovered.capture_paths.length > 0}
          <div class="chip-bar" aria-label="Detected capture files">
            <span class="chip-label">Detected:</span>
            {#each discovered.capture_paths.slice(0, 6) as path (path)}
              <button
                type="button"
                class="chip"
                title={path}
                onclick={() => (distillCaptures = appendPathLine(distillCaptures, path))}
              >
                {basenameOf(path)}
              </button>
            {/each}
          </div>
        {/if}

        {#if simpleMode}
          <div class="customize-row">
            <button
              type="button"
              class="btn"
              aria-expanded={showCustomize}
              onclick={() => (showCustomize = !showCustomize)}
            >
              {showCustomize ? "Hide parameters" : "Customize parameters"}
            </button>
            {#if profileCustomized}
              <button
                type="button"
                class="btn"
                onclick={() => handleSelectProfile(activeProfileSpec.id)}
              >
                Reset to profile defaults
              </button>
            {/if}
          </div>
        {/if}

        {#if !simpleMode || showCustomize}
          <div class="field-row">
            <label>
              Work directory
              <input bind:value={distillWorkDir} />
            </label>
            <label>
              Base model
              <input list="md-distill-models" bind:value={distillBaseModel} />
            </label>
            <label>
              Recipe
              <select bind:value={distillRecipe}>
                <option value="sft-dpo-lora">sft-dpo-lora (QLoRA SFT + Draft DPO)</option>
                <option value="sft-lora">sft-lora (QLoRA SFT only)</option>
              </select>
            </label>
          </div>
          <datalist id="md-distill-models">
            {#each SUGGESTED_BASE_MODELS as model (model)}
              <option value={model}></option>
            {/each}
          </datalist>

          <div class="field-row">
            <label>
              Verification mode
              <select bind:value={distillSource}>
                <option value="open_traffic">Open-traffic (infer schema + optional holdout)</option>
                <option value="benchmark_tasks">Benchmark suite (grade against tasks.jsonl)</option>
              </select>
            </label>
            <label>
              Secret policy
              <select bind:value={distillSecretPolicy}>
                <option value="redact">redact (scrub credentials)</option>
                <option value="drop">drop (discard secret turns)</option>
                <option value="off">off (no scrubbing)</option>
              </select>
            </label>
            <label>
              Min verified examples (yield gate)
              <input type="number" min="1" bind:value={distillMinExamples} />
            </label>
            <label>
              Max wall time (secs · {formatWallDuration(distillMaxWallSecs)})
              <input
                type="number"
                min="60"
                max="604800"
                step="60"
                bind:value={distillMaxWallSecs}
              />
            </label>
          </div>

          {#if distillSource === "benchmark_tasks"}
            <label>
              Benchmark tasks JSONL path (optional, defaults to fleet_sql_tasks.jsonl)
              <input
                bind:value={distillTasksPath}
                placeholder="benchmarks/gate0/prompts/exec_tasks.jsonl"
              />
            </label>
          {:else}
            <label>
              Holdout tasks JSONL path (optional, blocks eval leakage)
              <input
                bind:value={distillHoldoutPath}
                placeholder="benchmarks/gate0/prompts/exec_tasks.jsonl"
              />
            </label>
          {/if}
          {#if discovered && discovered.task_suite_paths.length > 0}
            <div class="chip-bar" aria-label="Detected task suites">
              <span class="chip-label">Detected suites:</span>
              {#each discovered.task_suite_paths.slice(0, 6) as path (path)}
                <button
                  type="button"
                  class="chip"
                  title={path}
                  onclick={() => {
                    if (distillSource === "benchmark_tasks") {
                      distillTasksPath = path;
                    } else {
                      distillHoldoutPath = path;
                    }
                  }}
                >
                  {basenameOf(path)}
                </button>
              {/each}
            </div>
          {/if}

          <label class="chk">
            <input type="checkbox" bind:checked={distillRecoverDrafts} />
            <span>Recover verified worker drafts and strip markdown fences</span>
          </label>

          <label class="chk">
            <input type="checkbox" bind:checked={distillExportGguf} />
            <span>Export &amp; quantize GGUF after training</span>
          </label>

          {#if distillExportGguf}
            <label class="chk">
              <input type="checkbox" bind:checked={distillAutoServe} />
              <span>Auto-serve candidate GGUF for Go/No-Go gate &amp; automatic slot promotion</span>
            </label>

            {#if distillAutoServe}
              <div class="field-row">
                <label>
                  Base evaluation report JSON
                  <input
                    bind:value={distillPromoteBaseReport}
                    placeholder="staging/eval-base.json"
                  />
                </label>
                <label>
                  Evaluation tasks JSONL
                  <input
                    bind:value={distillPromoteTasks}
                    placeholder="benchmarks/gate0/prompts/exec_tasks.jsonl"
                  />
                </label>
                <label>
                  Target slot dir (optional)
                  <input
                    bind:value={distillPromoteSlotDir}
                    placeholder="/var/lib/mesh-distill/slot"
                  />
                </label>
              </div>
            {/if}
          {/if}
        {/if}

        <div class="row-actions">
          <button
            type="button"
            class="btn"
            disabled={!canDistill}
            onclick={() => submitDistill(true)}
          >
            Dry-Run Yield Preview
          </button>
          <button
            type="button"
            class="btn primary"
            disabled={!canDistill}
            onclick={() => submitDistill(false)}
          >
            Start Distillation
          </button>
        </div>
      </div>
    </section>

    {#if distillReport}
      <section class="panel" aria-label="Distillation preview or launch report">
        <div class="panel-hdr">
          <div class="title-row">
            <h3>Distill Result</h3>
            <span class="pill {distillTone(distillReport.status)}">{distillReport.status}</span>
          </div>
          <span class="muted">Recipe: <code>{distillReport.recipe}</code></span>
        </div>
        <p class="muted">{distillReport.detail}</p>
        <dl class="metric-grid">
          <div>
            <dt>Kept SFT Examples</dt>
            <dd>
              {distillReport.prepare_stats.kept_examples} / min {distillReport.min_examples}
            </dd>
          </div>
          <div>
            <dt>Kept DPO Pairs</dt>
            <dd>{distillReport.prepare_stats.kept_dpo_pairs}</dd>
          </div>
          <div>
            <dt>Recovered Drafts</dt>
            <dd>{distillReport.prepare_stats.kept_recovered_drafts}</dd>
          </div>
          <div>
            <dt>Blocked Eval Leaks</dt>
            <dd>{distillReport.prepare_stats.skipped_eval_or_control_leak}</dd>
          </div>
          <div>
            <dt>Redacted / Dropped Secrets</dt>
            <dd>
              {distillReport.prepare_stats.redacted_turns} /
              {distillReport.prepare_stats.skipped_secret_turns}
            </dd>
          </div>
          <div>
            <dt>Capture Lines Read</dt>
            <dd>{distillReport.prepare_stats.capture_lines_read}</dd>
          </div>
        </dl>
      </section>
    {/if}
  </div>

  <div hidden={simpleMode || mode !== "hygiene"} class="stack">
    <CaptureHygienePanel
      {busyOp}
      {discovered}
      {captureSummary}
      {pruneSummary}
      {onInspectCapture}
      {onPruneCapture}
    />
  </div>

  <div hidden={simpleMode || mode !== "ingest"} class="stack">
    <DatasetIngestPanel {busyOp} {ingestManifest} {onIngestDataset} />
  </div>

  <div hidden={simpleMode || mode !== "manual"}>
    <CaptureAndPlanTab
      {busyOp}
      {captureSummary}
      {onInspectCapture}
      {onPrepareDataset}
      {onPlanJob}
    />
  </div>
</div>

<style>
  .stack {
    display: grid;
    gap: 14px;
  }
  .subtabs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .subtab {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    color: var(--md-muted);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
    padding: 6px 12px;
  }
  .subtab.active {
    background: var(--md-panel-strong);
    border-color: var(--md-border);
    color: var(--md-fg);
    font-weight: 600;
  }
  .panel {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    display: grid;
    gap: 12px;
    padding: 14px 16px;
  }
  .panel-hdr {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: space-between;
  }
  .title-row {
    align-items: center;
    display: flex;
    gap: 8px;
  }
  .panel h3 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .form {
    display: grid;
    gap: 10px;
  }
  .field-row {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  }
  label {
    color: var(--md-fg);
    display: grid;
    font-size: 0.85rem;
    gap: 4px;
  }
  label.chk {
    align-items: center;
    display: flex;
    gap: 8px;
  }
  input,
  select,
  textarea {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    font: inherit;
    min-width: 0;
    padding: 6px 10px;
  }
  textarea {
    resize: vertical;
  }
  input:focus-visible,
  select:focus-visible,
  textarea:focus-visible,
  .btn:focus-visible,
  .subtab:focus-visible,
  .chip:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .row-actions,
  .customize-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .btn {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
    padding: 6px 12px;
  }
  .btn.primary {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-ink);
  }
  .btn.danger {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .pill {
    border: 1px solid var(--md-border);
    border-radius: 999px;
    display: inline-block;
    font-size: 0.78rem;
    font-weight: 600;
    padding: 2px 9px;
  }
  .pill.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .pill.warn {
    border-color: var(--md-warn);
    color: var(--md-warn);
  }
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
  .metric-grid {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 8px 12px;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    margin: 0;
    padding: 10px 12px;
  }
  .metric-grid dt {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .metric-grid dd {
    font-size: 0.85rem;
    font-weight: 600;
    margin: 2px 0 0;
    word-break: break-all;
  }
  .chip-bar {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip-label {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .chip {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
    padding: 3px 10px;
  }
</style>
