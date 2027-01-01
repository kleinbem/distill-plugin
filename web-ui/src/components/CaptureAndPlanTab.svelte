<script lang="ts">
  import {
    buildPlanJobPayload,
    buildPreparePayload,
    formatBytes,
    formatUnixSecs,
    type CaptureInspection,
    type PlanJobOpPayload,
    type PrepareOpPayload,
    type SecretPolicy,
    type TrainRecipe,
  } from "../lib/api";
  import { SUGGESTED_BASE_MODELS } from "../lib/profiles";

  let {
    busyOp,
    captureSummary,
    onInspectCapture,
    onPrepareDataset,
    onPlanJob,
  }: {
    busyOp: string | null;
    captureSummary: CaptureInspection | null;
    onInspectCapture: (path: string) => void;
    onPrepareDataset: (payload: PrepareOpPayload) => Promise<boolean>;
    onPlanJob: (payload: PlanJobOpPayload) => Promise<void>;
  } = $props();

  // Capture & Prepare form state
  let capturePath = $state("");
  let prepOutDir = $state("staging/dataset");
  let prepMode = $state<"open_traffic" | "benchmark_tasks">("open_traffic");
  let tasksPath = $state("");
  let holdoutTasksPath = $state("");
  let secretPolicy = $state<SecretPolicy>("redact");
  let recoverVerifiedDrafts = $state(true);

  // Plan Job form state
  let baseModel = $state("Qwen/Qwen3-4B");
  let recipe = $state<TrainRecipe>("sft-dpo-lora");
  let trainSftPath = $state("staging/dataset/train_sft.jsonl");
  let trainDpoPath = $state("staging/dataset/train_dpo.jsonl");
  let outputDir = $state("staging/job-run");
  let exportGguf = $state(true);

  const canPrepare = $derived(
    busyOp === null &&
      capturePath.trim().length > 0 &&
      prepOutDir.trim().length > 0 &&
      (prepMode === "open_traffic" || tasksPath.trim().length > 0),
  );

  const canPlan = $derived(
    busyOp === null &&
      baseModel.trim().length > 0 &&
      trainSftPath.trim().length > 0 &&
      outputDir.trim().length > 0 &&
      (recipe === "sft-lora" || trainDpoPath.trim().length > 0),
  );

  async function handlePrepare(): Promise<void> {
    const payload = buildPreparePayload({
      capturePath,
      outDir: prepOutDir,
      mode: prepMode,
      tasksPath,
      holdoutTasksPath,
      secretPolicy,
      recoverVerifiedDrafts,
    });
    const ok = await onPrepareDataset(payload);
    if (ok) {
      trainSftPath = `${payload.out_dir}/train_sft.jsonl`;
      trainDpoPath = `${payload.out_dir}/train_dpo.jsonl`;
    }
  }

  async function handlePlan(): Promise<void> {
    const payload = buildPlanJobPayload({
      baseModel,
      recipe,
      trainSftPath,
      trainDpoPath,
      outputDir,
      exportGguf,
    });
    await onPlanJob(payload);
  }
</script>

<div class="two-col">
  <section class="panel" aria-label="Inspect and prepare captures">
    <h3>Inspect &amp; Prepare Captures</h3>
    <div class="form">
      <label>
        Capture JSONL path
        <input bind:value={capturePath} placeholder="/path/to/moa-captures.jsonl" />
      </label>

      <label>
        Verification mode
        <select bind:value={prepMode}>
          <option value="open_traffic">Open-traffic (infer schema + optional holdout)</option>
          <option value="benchmark_tasks">Benchmark suite (grade against tasks.jsonl)</option>
        </select>
      </label>

      {#if prepMode === "benchmark_tasks"}
        <label>
          Benchmark tasks JSONL path
          <input bind:value={tasksPath} placeholder="benchmarks/gate0/prompts/exec_tasks.jsonl" />
        </label>
      {:else}
        <label>
          Holdout tasks JSONL path (optional, blocks eval leakage)
          <input
            bind:value={holdoutTasksPath}
            placeholder="benchmarks/gate0/prompts/exec_tasks.jsonl"
          />
        </label>
      {/if}

      <div class="field-row">
        <label>
          Dataset output directory
          <input bind:value={prepOutDir} />
        </label>
        <label>
          Secret policy
          <select bind:value={secretPolicy}>
            <option value="redact">redact (scrub credentials)</option>
            <option value="drop">drop (discard secret turns)</option>
            <option value="off">off (no scrubbing)</option>
          </select>
        </label>
      </div>

      <label class="chk">
        <input type="checkbox" bind:checked={recoverVerifiedDrafts} />
        <span>Recover verified worker drafts and strip markdown fences</span>
      </label>

      <div class="row-actions">
        <button
          type="button"
          class="btn"
          disabled={!capturePath.trim() || busyOp !== null}
          onclick={() => onInspectCapture(capturePath.trim())}
        >
          Inspect
        </button>
        <button
          type="button"
          class="btn primary"
          disabled={!canPrepare}
          onclick={handlePrepare}
        >
          Prepare Dataset
        </button>
      </div>

      {#if captureSummary}
        <dl class="inspect-grid">
          <div>
            <dt>Lines (valid / total)</dt>
            <dd>{captureSummary.valid_json_lines} / {captureSummary.total_lines}</dd>
          </div>
          <div>
            <dt>Synthesized / Multi-draft</dt>
            <dd>{captureSummary.synthesized_turns} / {captureSummary.multi_draft_turns}</dd>
          </div>
          <div>
            <dt>Turns with secrets</dt>
            <dd class={captureSummary.turns_with_secrets > 0 ? "warn-text" : ""}>
              {captureSummary.turns_with_secrets}
            </dd>
          </div>
          <div>
            <dt>File size</dt>
            <dd>{formatBytes(captureSummary.file_bytes)}</dd>
          </div>
          {#if captureSummary.oldest_ts_unix_secs || captureSummary.newest_ts_unix_secs}
            <div class="span-2">
              <dt>Time range</dt>
              <dd>
                {formatUnixSecs(captureSummary.oldest_ts_unix_secs)} →
                {formatUnixSecs(captureSummary.newest_ts_unix_secs)}
              </dd>
            </div>
          {/if}
        </dl>
      {/if}
    </div>
  </section>

  <section class="panel" aria-label="Plan new distillation job">
    <h3>Plan New Distillation Job</h3>
    <div class="form">
      <label>
        Base model
        <input list="md-plan-models" bind:value={baseModel} />
      </label>
      <datalist id="md-plan-models">
        {#each SUGGESTED_BASE_MODELS as model (model)}
          <option value={model}></option>
        {/each}
      </datalist>

      <label>
        Recipe
        <select bind:value={recipe}>
          <option value="sft-dpo-lora">sft-dpo-lora (QLoRA SFT + Draft DPO)</option>
          <option value="sft-lora">sft-lora (QLoRA SFT only)</option>
        </select>
      </label>

      <label>
        SFT JSONL path
        <input bind:value={trainSftPath} />
      </label>

      {#if recipe === "sft-dpo-lora"}
        <label>
          DPO JSONL path
          <input bind:value={trainDpoPath} />
        </label>
      {/if}

      <label>
        Output directory
        <input bind:value={outputDir} />
      </label>

      <label class="chk">
        <input type="checkbox" bind:checked={exportGguf} />
        <span>Export &amp; quantize GGUF after training</span>
      </label>

      <div class="row-actions">
        <button type="button" class="btn primary" disabled={!canPlan} onclick={handlePlan}>
          Plan Job
        </button>
      </div>
    </div>
  </section>
</div>

<style>
  .two-col {
    display: grid;
    gap: 14px;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
  }
  .panel {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    display: grid;
    gap: 12px;
    padding: 14px 16px;
  }
  .panel h3 {
    font-size: 1rem;
    margin: 0;
  }
  .form {
    display: grid;
    gap: 10px;
  }
  .field-row {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
  }
  .form label {
    color: var(--md-fg);
    display: grid;
    font-size: 0.85rem;
    gap: 4px;
  }
  .form label.chk {
    align-items: center;
    display: flex;
    gap: 8px;
  }
  input,
  select {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    font: inherit;
    min-width: 0;
    padding: 6px 10px;
  }
  input:focus-visible,
  select:focus-visible,
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .row-actions {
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
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .inspect-grid {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 8px 12px;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    margin: 2px 0 0;
    padding: 10px 12px;
  }
  .inspect-grid dt {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .inspect-grid dd {
    font-size: 0.85rem;
    font-weight: 600;
    margin: 2px 0 0;
  }
  .span-2 {
    grid-column: 1 / -1;
  }
  .warn-text {
    color: var(--md-warn);
  }
</style>
