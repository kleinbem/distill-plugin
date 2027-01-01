<script lang="ts">
  import {
    buildIngestPayload,
    splitPathLines,
    type DatasetFormat,
    type IngestManifest,
    type IngestOpPayload,
    type SecretPolicy,
  } from "../lib/api";

  let {
    busyOp,
    ingestManifest,
    onIngestDataset,
  }: {
    busyOp: string | null;
    ingestManifest: IngestManifest | null;
    onIngestDataset: (payload: IngestOpPayload) => Promise<void>;
  } = $props();

  let ingestInputs = $state("");
  let ingestOutDir = $state("staging/ingested");
  let ingestFormat = $state<DatasetFormat>("auto");
  let ingestValPath = $state("");
  let ingestTestPath = $state("");
  let ingestSecretPolicy = $state<SecretPolicy>("redact");
  let ingestRedactEmails = $state(false);

  const canIngest = $derived(
    busyOp === null &&
      splitPathLines(ingestInputs).length > 0 &&
      ingestOutDir.trim().length > 0,
  );

  async function submitIngest(): Promise<void> {
    const payload = buildIngestPayload({
      inputPathsRaw: ingestInputs,
      outDir: ingestOutDir,
      format: ingestFormat,
      valPath: ingestValPath,
      testPath: ingestTestPath,
      secretPolicy: ingestSecretPolicy,
      redactEmails: ingestRedactEmails,
    });
    await onIngestDataset(payload);
  }
</script>

<section class="panel" aria-label="Ingest consented dataset">
  <h3>Ingest Consented External Dataset</h3>
  <p class="muted">
    Normalize consented <code>chat</code>, <code>tools</code>, <code>completions</code>, or
    <code>text</code> JSONL files into secret-scrubbed <code>train_sft.jsonl</code> with split
    SHA-256 provenance.
  </p>
  <div class="form">
    <label>
      Input JSONL paths (one per line or comma-separated)
      <textarea
        rows="2"
        bind:value={ingestInputs}
        placeholder="/path/to/consented-chat.jsonl"
      ></textarea>
    </label>
    <div class="field-row">
      <label>
        Output directory
        <input bind:value={ingestOutDir} />
      </label>
      <label>
        Input format
        <select bind:value={ingestFormat}>
          <option value="auto">auto (detect per line)</option>
          <option value="chat">chat (messages[])</option>
          <option value="tools">tools (messages[] + tools[])</option>
          <option value="completions">completions (prompt + completion)</option>
          <option value="text">text (raw document)</option>
        </select>
      </label>
      <label>
        Secret policy
        <select bind:value={ingestSecretPolicy}>
          <option value="redact">redact (scrub credentials)</option>
          <option value="drop">drop (discard secret turns)</option>
          <option value="off">off (no scrubbing)</option>
        </select>
      </label>
    </div>
    <div class="field-row">
      <label>
        Validation JSONL path (optional)
        <input bind:value={ingestValPath} placeholder="/path/to/val.jsonl" />
      </label>
      <label>
        Test JSONL path (optional, hashed only)
        <input bind:value={ingestTestPath} placeholder="/path/to/test.jsonl" />
      </label>
    </div>
    <label class="chk">
      <input type="checkbox" bind:checked={ingestRedactEmails} />
      <span>Also scrub or drop email addresses</span>
    </label>
    <div class="row-actions">
      <button type="button" class="btn primary" disabled={!canIngest} onclick={submitIngest}>
        Ingest Dataset
      </button>
    </div>
  </div>

  {#if ingestManifest}
    <dl class="metric-grid">
      <div>
        <dt>Kept Train / Val</dt>
        <dd>{ingestManifest.kept_examples} / {ingestManifest.kept_val_examples}</dd>
      </div>
      <div>
        <dt>Redacted / Dropped</dt>
        <dd>{ingestManifest.redacted_turns} / {ingestManifest.skipped_secret_turns}</dd>
      </div>
      <div>
        <dt>Skipped Invalid</dt>
        <dd>{ingestManifest.skipped_invalid}</dd>
      </div>
      <div class="span-2">
        <dt>train_sft.jsonl SHA-256</dt>
        <dd><code>{ingestManifest.train_sft_sha256}</code></dd>
      </div>
    </dl>
  {/if}
</section>

<style>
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
  .span-2 {
    grid-column: 1 / -1;
  }
</style>
