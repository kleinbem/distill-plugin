<script lang="ts">
  import {
    buildExportPlanPayload,
    formatBytes,
    type ExportPlan,
    type ExportPlanOpPayload,
    type PromotedSlotStatus,
  } from "../lib/api";
  import { SUGGESTED_BASE_MODELS, SUGGESTED_QUANT_TYPES } from "../lib/profiles";

  let {
    slot,
    busyOp,
    exportPlan,
    onRollback,
    onPreviewExportPlan,
  }: {
    slot: PromotedSlotStatus | null;
    busyOp: string | null;
    exportPlan: ExportPlan | null;
    onRollback: () => void;
    onPreviewExportPlan: (payload: ExportPlanOpPayload) => void;
  } = $props();

  let planBaseModel = $state("Qwen/Qwen3-4B");
  let planAdapterDir = $state("staging/job-run/adapter");
  let planWorkDir = $state("staging/job-run/export");
  let planQuantType = $state("Q4_K_M");

  const canPreview = $derived(
    busyOp === null &&
      planBaseModel.trim().length > 0 &&
      planAdapterDir.trim().length > 0 &&
      planWorkDir.trim().length > 0,
  );

  function handlePreview(): void {
    onPreviewExportPlan(
      buildExportPlanPayload({
        baseModel: planBaseModel,
        adapterDir: planAdapterDir,
        workDir: planWorkDir,
        quantType: planQuantType,
      }),
    );
  }
</script>

<div class="stack">
  <section class="panel" aria-label="Promoted model slot">
    <div class="panel-hdr">
      <div>
        <h3>Promoted Model Slot</h3>
        {#if slot?.slot_dir}
          <p class="muted"><code>{slot.slot_dir}</code></p>
        {/if}
      </div>
      {#if slot?.rollback_available}
        <button type="button" class="btn" disabled={busyOp !== null} onclick={onRollback}>
          Rollback to Previous
        </button>
      {/if}
    </div>

    {#if slot?.has_active}
      <dl class="kv">
        <dt>Active GGUF</dt>
        <dd class="inline-meta">
          <code>{slot.active_gguf ?? "—"}</code>
          {#if slot.active_file_exists}
            <span class="pill good">Present</span>
          {:else}
            <span class="pill bad">Missing on Disk</span>
          {/if}
        </dd>

        <dt>Size</dt>
        <dd>{formatBytes(slot.active_file_bytes)}</dd>

        <dt>SHA-256</dt>
        <dd class="inline-meta">
          <code>{slot.active_sha256 ?? "—"}</code>
          {#if slot.active_sha256_verified === true}
            <span class="pill good">Verified</span>
          {:else if slot.active_sha256_verified === false}
            <span class="pill bad">Digest Mismatch</span>
          {:else}
            <span class="pill">Unchecked</span>
          {/if}
        </dd>

        <dt>Rollback Target</dt>
        <dd>
          {#if slot.previous_gguf}
            <code>{slot.previous_gguf}</code>
            {#if !slot.rollback_available}
              <span class="muted"> (file not on disk)</span>
            {/if}
          {:else}
            <span class="muted">None recorded</span>
          {/if}
        </dd>
      </dl>
    {:else}
      <p class="muted">
        No promoted model in <code>{slot?.slot_dir ?? "default slot"}</code> yet. Promote a verified
        job that passes the Go/No-Go gate to activate it here.
      </p>
    {/if}
  </section>

  <section class="panel" aria-label="GGUF export plan preview">
    <h3>GGUF Export Plan Preview</h3>
    <p class="muted">
      Inspect the exact SafeTensors → BF16 GGUF → quantized GGUF paths and commands without
      modifying disk.
    </p>

    <div class="field-row">
      <label>
        Base model
        <input list="md-slot-models" bind:value={planBaseModel} />
      </label>
      <label>
        Adapter directory
        <input bind:value={planAdapterDir} />
      </label>
      <label>
        Work directory
        <input bind:value={planWorkDir} />
      </label>
      <label>
        Quant type
        <input list="md-quant-types" bind:value={planQuantType} placeholder="Q4_K_M" />
      </label>
    </div>
    <datalist id="md-slot-models">
      {#each SUGGESTED_BASE_MODELS as model (model)}
        <option value={model}></option>
      {/each}
    </datalist>
    <datalist id="md-quant-types">
      {#each SUGGESTED_QUANT_TYPES as quant (quant)}
        <option value={quant}></option>
      {/each}
    </datalist>

    <div class="row-actions">
      <button type="button" class="btn primary" disabled={!canPreview} onclick={handlePreview}>
        Preview Export Plan
      </button>
    </div>

    {#if exportPlan}
      <dl class="kv">
        <dt>Fused SafeTensors</dt>
        <dd><code>{exportPlan.fused_safetensors_dir}</code></dd>
        <dt>BF16 GGUF</dt>
        <dd><code>{exportPlan.bf16_gguf}</code></dd>
        <dt>Quantized GGUF</dt>
        <dd><code>{exportPlan.quant_gguf}</code></dd>
      </dl>
      <pre class="cmd">{exportPlan.convert_cmd.join(" ")}
{exportPlan.quantize_cmd.join(" ")}
{exportPlan.serve_verify_cmd.join(" ")}</pre>
    {/if}
  </section>
</div>

<style>
  .stack {
    display: grid;
    gap: 14px;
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
    align-items: flex-start;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    justify-content: space-between;
  }
  .panel h3 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0 0 2px;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .kv {
    display: grid;
    gap: 10px 16px;
    grid-template-columns: minmax(130px, auto) 1fr;
    margin: 0;
  }
  .kv dt {
    color: var(--md-muted);
    font-size: 0.85rem;
    font-weight: 600;
  }
  .kv dd {
    font-size: 0.9rem;
    margin: 0;
    word-break: break-all;
  }
  .inline-meta,
  .row-actions {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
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
  input {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    font: inherit;
    min-width: 0;
    padding: 6px 10px;
  }
  input:focus-visible,
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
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
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
  .cmd {
    background: var(--md-bg);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    font-size: 0.85rem;
    margin: 0;
    overflow-x: auto;
    padding: 10px 12px;
    white-space: pre-wrap;
  }
</style>
