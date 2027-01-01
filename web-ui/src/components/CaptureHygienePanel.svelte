<script lang="ts">
  import {
    buildCapturePrunePayload,
    formatBytes,
    formatUnixSecs,
    type CaptureInspection,
    type CapturePruneOpPayload,
    type CapturePruneSummary,
    type DiscoveredPaths,
  } from "../lib/api";
  import { basenameOf } from "../lib/profiles";

  let {
    busyOp,
    discovered = null,
    captureSummary,
    pruneSummary,
    onInspectCapture,
    onPruneCapture,
  }: {
    busyOp: string | null;
    discovered?: DiscoveredPaths | null;
    captureSummary: CaptureInspection | null;
    pruneSummary: CapturePruneSummary | null;
    onInspectCapture: (path: string) => void;
    onPruneCapture: (payload: CapturePruneOpPayload) => Promise<void>;
  } = $props();

  let hygienePath = $state("");
  let pruneMaxAgeDays = $state("30");
  let pruneDropSecrets = $state(true);
  let pruneCheckEmails = $state(false);

  const canPrune = $derived(
    busyOp === null &&
      hygienePath.trim().length > 0 &&
      (pruneMaxAgeDays.trim().length > 0 || pruneDropSecrets),
  );

  async function submitPrune(dryRun: boolean): Promise<void> {
    const payload = buildCapturePrunePayload({
      path: hygienePath,
      maxAgeDays: pruneMaxAgeDays,
      dropSecrets: pruneDropSecrets,
      checkEmails: pruneCheckEmails,
      dryRun,
    });
    await onPruneCapture(payload);
  }
</script>

<section class="panel" aria-label="Capture inspection and retention pruning">
  <h3>Capture Inspection &amp; Pruning</h3>
  <p class="muted">
    Inspect MoA capture logs for secret hits and draft density, then atomically prune old or
    secret-bearing turns (always preview with Dry-Run first).
  </p>
  <div class="form">
    <label>
      Capture JSONL path
      <input bind:value={hygienePath} placeholder="/path/to/moa-captures.jsonl" />
    </label>
    {#if discovered && discovered.capture_paths.length > 0}
      <div class="chip-bar" aria-label="Detected capture files for hygiene">
        <span class="chip-label">Detected:</span>
        {#each discovered.capture_paths.slice(0, 6) as path (path)}
          <button type="button" class="chip" title={path} onclick={() => (hygienePath = path)}>
            {basenameOf(path)}
          </button>
        {/each}
      </div>
    {/if}
    <div class="field-row">
      <label>
        Max age in days (optional)
        <input type="number" min="1" bind:value={pruneMaxAgeDays} placeholder="30" />
      </label>
    </div>
    <label class="chk">
      <input type="checkbox" bind:checked={pruneDropSecrets} />
      <span>Drop turns matching credential/secret patterns</span>
    </label>
    <label class="chk">
      <input type="checkbox" bind:checked={pruneCheckEmails} />
      <span>Also treat email addresses as sensitive</span>
    </label>
    <div class="row-actions">
      <button
        type="button"
        class="btn"
        disabled={!hygienePath.trim() || busyOp !== null}
        onclick={() => onInspectCapture(hygienePath.trim())}
      >
        Inspect File
      </button>
      <button type="button" class="btn" disabled={!canPrune} onclick={() => submitPrune(true)}>
        Preview Prune (Dry-Run)
      </button>
      <button
        type="button"
        class="btn primary"
        disabled={!canPrune}
        onclick={() => submitPrune(false)}
      >
        Apply Prune
      </button>
    </div>
  </div>

  {#if captureSummary}
    <dl class="metric-grid">
      <div>
        <dt>Valid / Total Lines</dt>
        <dd>{captureSummary.valid_json_lines} / {captureSummary.total_lines}</dd>
      </div>
      <div>
        <dt>Synthesized / Multi-Draft</dt>
        <dd>{captureSummary.synthesized_turns} / {captureSummary.multi_draft_turns}</dd>
      </div>
      <div>
        <dt>Turns With Secrets</dt>
        <dd class={captureSummary.turns_with_secrets > 0 ? "warn-text" : ""}>
          {captureSummary.turns_with_secrets}
        </dd>
      </div>
      <div>
        <dt>File Size</dt>
        <dd>{formatBytes(captureSummary.file_bytes)}</dd>
      </div>
      {#if captureSummary.oldest_ts_unix_secs || captureSummary.newest_ts_unix_secs}
        <div class="span-2">
          <dt>Timestamp Range</dt>
          <dd>
            {formatUnixSecs(captureSummary.oldest_ts_unix_secs)} →
            {formatUnixSecs(captureSummary.newest_ts_unix_secs)}
          </dd>
        </div>
      {/if}
    </dl>

    {#if captureSummary.sample_preview && captureSummary.sample_preview.length > 0}
      <div class="subcard" aria-label="Sample captured turns">
        <div class="panel-hdr">
          <h4>Sample Captured Turns (Redacted)</h4>
          <span class="muted">
            Showing first {captureSummary.sample_preview.length} of
            {captureSummary.valid_json_lines} valid turns
          </span>
        </div>
        <div class="sample-list">
          {#each captureSummary.sample_preview as sample (sample.line_number)}
            <article class="sample-item">
              <div class="sample-meta">
                <code>Line #{sample.line_number}</code>
                {#if sample.synthesized}
                  <span class="pill good">Synthesized</span>
                {/if}
                {#if sample.draft_count > 0}
                  <span class="pill">{sample.draft_count} drafts</span>
                {/if}
                {#if sample.has_secret}
                  <span class="pill warn">Secret redacted</span>
                {/if}
              </div>
              {#if sample.prompt_preview}
                <p class="sample-line">
                  <strong>Prompt:</strong> {sample.prompt_preview}
                </p>
              {/if}
              {#if sample.response_preview}
                <p class="sample-line">
                  <strong>Response:</strong> {sample.response_preview}
                </p>
              {/if}
            </article>
          {/each}
        </div>
      </div>
    {/if}
  {/if}

  {#if pruneSummary}
    <div class="subcard" aria-label="Capture prune result">
      <div class="panel-hdr">
        <h4>Prune Summary</h4>
        <span class={["pill", pruneSummary.dry_run ? "warn" : "good"]}>
          {pruneSummary.dry_run ? "DRY RUN" : "APPLIED"}
        </span>
      </div>
      <dl class="metric-grid">
        <div>
          <dt>Before → Kept</dt>
          <dd>{pruneSummary.lines_before} → {pruneSummary.lines_kept}</dd>
        </div>
        <div>
          <dt>Removed (Age)</dt>
          <dd>{pruneSummary.lines_removed_age}</dd>
        </div>
        <div>
          <dt>Removed (Secrets)</dt>
          <dd>{pruneSummary.lines_removed_secrets}</dd>
        </div>
      </dl>
    </div>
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
  .panel-hdr {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: space-between;
  }
  .panel h3,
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
  .btn:focus-visible,
  .chip:focus-visible {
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
  .subcard {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 10px;
    padding: 12px;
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
  .warn-text {
    color: var(--md-warn);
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
  .sample-list {
    display: grid;
    gap: 8px;
  }
  .sample-item {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 4px;
    padding: 8px 10px;
  }
  .sample-meta {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 0.78rem;
  }
  .sample-line {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
    word-break: break-word;
  }
  .sample-line strong {
    color: var(--md-fg);
    font-weight: 600;
  }
</style>
