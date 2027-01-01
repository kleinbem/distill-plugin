<script lang="ts">
  import type { EvalReportSummaryRow } from "../lib/api";

  let {
    reports,
    busyOp,
    onSelectBase,
    onSelectTuned,
    onComparePair,
    onRefresh,
  }: {
    reports: readonly EvalReportSummaryRow[];
    busyOp: string | null;
    onSelectBase: (path: string) => void;
    onSelectTuned: (path: string) => void;
    onComparePair: (basePath: string, tunedPath: string) => void;
    onRefresh?: () => void;
  } = $props();

  const topReport = $derived(reports[0] ?? null);
</script>

<section class="panel" aria-label="Evaluation report leaderboard">
  <div class="panel-hdr">
    <div>
      <h3>Experiment Leaderboard ({reports.length})</h3>
      <p class="muted">
        Discovered evaluation JSON reports ranked by eval strict-pass % and reasoning score.
      </p>
    </div>
    {#if onRefresh}
      <button type="button" class="btn" disabled={busyOp !== null} onclick={onRefresh}>
        Refresh Reports
      </button>
    {/if}
  </div>

  {#if reports.length === 0}
    <p class="muted">
      No evaluation JSON reports found yet. Run <strong>Live Endpoint Grader</strong> above to save
      base and tuned reports for side-by-side comparison.
    </p>
  {:else}
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>Model &amp; File</th>
            <th>Eval Strict</th>
            <th>Reasoning</th>
            <th>Control</th>
            <th>Digest</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each reports as row, idx (row.path)}
            <tr>
              <td class="rank">{idx + 1}</td>
              <td>
                <div class="model-cell">
                  <strong>{row.model}</strong>
                  <code class="file-tag" title={row.path}>{row.file_name}</code>
                </div>
              </td>
              <td>
                <strong>{row.eval_strict_pass_pct.toFixed(1)}%</strong>
                <span class="muted">({row.eval_count})</span>
              </td>
              <td>{row.eval_mean_reasoning.toFixed(1)}</td>
              <td>
                {#if row.control_strict_pass_pct !== null && row.control_strict_pass_pct !== undefined}
                  {row.control_strict_pass_pct.toFixed(1)}%
                {:else}
                  <span class="muted">—</span>
                {/if}
              </td>
              <td>
                {#if !row.valid_summary}
                  <span class="pill bad">Invalid</span>
                {:else if row.model_sha256}
                  <span class="pill good" title={row.model_sha256}>
                    {row.model_sha256.slice(0, 8)}
                  </span>
                {:else}
                  <span class="pill">Unbound</span>
                {/if}
              </td>
              <td>
                <div class="row-actions">
                  <button
                    type="button"
                    class="btn sm"
                    onclick={() => onSelectBase(row.path)}
                  >
                    Base
                  </button>
                  <button
                    type="button"
                    class="btn sm"
                    onclick={() => onSelectTuned(row.path)}
                  >
                    Tuned
                  </button>
                  {#if topReport && topReport.path !== row.path}
                    <button
                      type="button"
                      class="btn sm primary"
                      disabled={busyOp !== null}
                      onclick={() => onComparePair(row.path, topReport.path)}
                    >
                      vs #1
                    </button>
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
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
    align-items: flex-start;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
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
  .table-wrap {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    font-size: 0.85rem;
    width: 100%;
  }
  th,
  td {
    border-bottom: 1px solid var(--md-border-soft);
    padding: 8px 10px;
    text-align: left;
    vertical-align: middle;
  }
  th {
    color: var(--md-muted);
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .rank {
    color: var(--md-muted);
    font-variant-numeric: tabular-nums;
    width: 28px;
  }
  .model-cell {
    display: grid;
    gap: 2px;
  }
  .file-tag {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .row-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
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
  .btn.sm {
    font-size: 0.78rem;
    padding: 3px 8px;
  }
  .btn.primary {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-fg);
  }
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .pill {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-muted);
    display: inline-block;
    font-size: 0.78rem;
    font-weight: 600;
    padding: 2px 8px;
  }
  .pill.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
</style>
