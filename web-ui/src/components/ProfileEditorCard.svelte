<script lang="ts">
  import type { SaveProfileOpPayload, SecretPolicy, TrainRecipe } from "../lib/api";
  import {
    SUGGESTED_BASE_MODELS,
    SUGGESTED_QUANT_TYPES,
    formatWallDuration,
  } from "../lib/profiles";

  let {
    busyOp,
    initialDraft,
    onSave,
    onCancel,
  }: {
    busyOp: string | null;
    initialDraft: {
      readonly id: string;
      readonly label: string;
      readonly hardware_hint: string;
      readonly base_model: string;
      readonly recipe: TrainRecipe;
      readonly secret_policy: SecretPolicy;
      readonly recover_verified_drafts: boolean;
      readonly min_examples: number;
      readonly max_seq_len: number;
      readonly lora_r: number;
      readonly lora_alpha: number;
      readonly checkpoint_interval_steps: number;
      readonly max_wall_secs: number;
      readonly quant_type: string;
      readonly export_gguf: boolean;
    };
    onSave: (payload: SaveProfileOpPayload) => Promise<void>;
    onCancel: () => void;
  } = $props();

  let id = $derived(initialDraft.id);
  let label = $derived(initialDraft.label);
  let hardwareHint = $derived(initialDraft.hardware_hint);
  let baseModel = $derived(initialDraft.base_model);
  let recipe = $derived<TrainRecipe>(initialDraft.recipe);
  let secretPolicy = $derived<SecretPolicy>(initialDraft.secret_policy);
  let recoverVerifiedDrafts = $derived(initialDraft.recover_verified_drafts);
  let minExamples = $derived(initialDraft.min_examples);
  let maxSeqLen = $derived(initialDraft.max_seq_len);
  let loraR = $derived(initialDraft.lora_r);
  let loraAlpha = $derived(initialDraft.lora_alpha);
  let checkpointSteps = $derived(initialDraft.checkpoint_interval_steps);
  let maxWallSecs = $derived(initialDraft.max_wall_secs);
  let quantType = $derived(initialDraft.quant_type);
  let exportGguf = $derived(initialDraft.export_gguf);

  const canSave = $derived(
    busyOp === null && id.trim().length > 0 && baseModel.trim().length > 0,
  );

  async function handleSubmit(): Promise<void> {
    const normalizedId = id.trim().toLowerCase();
    await onSave({
      id: normalizedId,
      label: label.trim() || normalizedId,
      hardware_hint: hardwareHint.trim(),
      base_model: baseModel.trim(),
      recipe,
      secret_policy: secretPolicy,
      recover_verified_drafts: recoverVerifiedDrafts,
      min_examples: minExamples,
      max_seq_len: maxSeqLen,
      lora_r: loraR,
      lora_alpha: loraAlpha,
      checkpoint_interval_steps: checkpointSteps,
      max_wall_secs: maxWallSecs,
      quant_type: quantType.trim() || initialDraft.quant_type,
      export_gguf: exportGguf,
    });
  }
</script>

<div class="subcard" aria-label="Save hardware profile">
  <div class="panel-hdr">
    <h4>Save Hardware Profile</h4>
    <button type="button" class="btn" onclick={onCancel}>Cancel</button>
  </div>
  <p class="muted">
    Saves all profile parameters to <code>profiles.json</code> (shared by CLI
    <code>--profile</code> and Web UI).
  </p>

  <div class="field-row">
    <label>
      Profile ID (lowercase, digits, - or _)
      <input bind:value={id} placeholder="rtx4090-8b" />
    </label>
    <label>
      Display name
      <input bind:value={label} placeholder="RTX 4090 8B Nightly" />
    </label>
    <label>
      Hardware note (optional)
      <input bind:value={hardwareHint} placeholder="24 GiB CUDA workstation" />
    </label>
  </div>

  <div class="field-row">
    <label>
      Base model
      <input list="md-profile-models" bind:value={baseModel} placeholder="Qwen/Qwen3-4B" />
    </label>
    <label>
      Recipe
      <select bind:value={recipe}>
        <option value="sft-dpo-lora">sft-dpo-lora (SFT + Draft DPO)</option>
        <option value="sft-lora">sft-lora (SFT only)</option>
      </select>
    </label>
    <label>
      Secret policy
      <select bind:value={secretPolicy}>
        <option value="redact">redact</option>
        <option value="drop">drop</option>
        <option value="off">off</option>
      </select>
    </label>
  </div>

  <div class="field-row">
    <label>
      Max wall time (secs · {formatWallDuration(maxWallSecs)})
      <input type="number" min="60" max="604800" step="60" bind:value={maxWallSecs} />
    </label>
    <label>
      Min verified examples
      <input type="number" min="1" max="100000" bind:value={minExamples} />
    </label>
    <label>
      Checkpoint interval (steps)
      <input type="number" min="1" max="10000" bind:value={checkpointSteps} />
    </label>
  </div>

  <div class="field-row">
    <label>
      Max sequence length
      <input type="number" min="128" max="65536" step="128" bind:value={maxSeqLen} />
    </label>
    <label>
      LoRA rank (r)
      <input type="number" min="4" max="256" step="4" bind:value={loraR} />
    </label>
    <label>
      LoRA alpha
      <input type="number" min="4" max="512" step="4" bind:value={loraAlpha} />
    </label>
    <label>
      GGUF quant type
      <input list="md-profile-quants" bind:value={quantType} placeholder="Q4_K_M" />
    </label>
  </div>

  <div class="checks-row">
    <label class="chk">
      <input type="checkbox" bind:checked={exportGguf} />
      <span>Export &amp; quantize GGUF</span>
    </label>
    <label class="chk">
      <input type="checkbox" bind:checked={recoverVerifiedDrafts} />
      <span>Recover verified worker drafts</span>
    </label>
  </div>

  <datalist id="md-profile-models">
    {#each SUGGESTED_BASE_MODELS as model (model)}
      <option value={model}></option>
    {/each}
  </datalist>
  <datalist id="md-profile-quants">
    {#each SUGGESTED_QUANT_TYPES as quant (quant)}
      <option value={quant}></option>
    {/each}
  </datalist>

  <div class="row-actions">
    <button type="button" class="btn primary" disabled={!canSave} onclick={handleSubmit}>
      Save Profile
    </button>
  </div>
</div>

<style>
  .subcard {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 10px;
    padding: 12px;
  }
  .panel-hdr {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: space-between;
  }
  .subcard h4 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .field-row {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
  }
  .checks-row,
  .row-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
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
  select {
    background: var(--md-panel-strong);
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
  .btn {
    background: var(--md-panel-strong);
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
</style>
