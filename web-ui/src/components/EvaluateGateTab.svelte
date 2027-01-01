<script lang="ts">
  import {
    buildComparePayload,
    buildGradePayload,
    formatSignedDelta,
    type CompareOpPayload,
    type CompareResponse,
    type DiscoveredPaths,
    type GradeOpPayload,
    type GradeResponse,
    type SliceGateStatus,
  } from "../lib/api";
  import { basenameOf } from "../lib/profiles";

  let {
    busyOp,
    discovered = null,
    prefillRequest = null,
    compareResult,
    gradeResult,
    onCompare,
    onGrade,
  }: {
    busyOp: string | null;
    discovered?: DiscoveredPaths | null;
    prefillRequest?: {
      readonly id: number;
      readonly basePath?: string;
      readonly tunedPath?: string;
    } | null;
    compareResult: CompareResponse | null;
    gradeResult: GradeResponse | null;
    onCompare: (payload: CompareOpPayload) => void;
    onGrade: (payload: GradeOpPayload) => Promise<boolean>;
  } = $props();

  type DiffFilter = "all" | "win" | "loss" | "tie";
  let diffFilter = $state<DiffFilter>("all");

  // Compare form (prefillRequest updates via writable $derived when id changes)
  let baseReportPath = $derived(prefillRequest?.basePath ?? "");
  let tunedReportPath = $derived(prefillRequest?.tunedPath ?? "");
  let minSliceCount = $state("");

  // Live Grader form
  let gradeBaseUrl = $state("http://127.0.0.1:9337/v1");
  let gradeModel = $state("");
  let gradeTasksPath = $state("benchmarks/gate0/prompts/exec_tasks.jsonl");
  let gradeOutPath = $state("staging/eval-report.json");
  let gradeModelGguf = $state("");
  let gradeSplits = $state("eval,control");
  let gradeMaxTokens = $state(1024);
  let gradeTimeoutSecs = $state(180);
  let lastGradedOutPath = $state<string | null>(null);

  const canCompare = $derived(
    busyOp === null && baseReportPath.trim().length > 0 && tunedReportPath.trim().length > 0,
  );
  const canGrade = $derived(
    busyOp === null &&
      gradeBaseUrl.trim().length > 0 &&
      gradeModel.trim().length > 0 &&
      gradeTasksPath.trim().length > 0 &&
      gradeOutPath.trim().length > 0,
  );

  const verdict = $derived(compareResult?.verdict ?? null);
  const wlt = $derived(compareResult?.eval_win_loss_tie ?? null);

  const wltTotal = $derived(wlt ? wlt.wins + wlt.losses + wlt.ties : 0);

  const sliceEntries = $derived(verdict?.slices ? Object.entries(verdict.slices) : []);

  const taskDiffs = $derived(compareResult?.task_diffs ?? []);
  const filteredTaskDiffs = $derived(
    diffFilter === "all" ? taskDiffs : taskDiffs.filter((d) => d.outcome === diffFilter),
  );
  const diffCounts = $derived({
    all: taskDiffs.length,
    win: taskDiffs.filter((d) => d.outcome === "win").length,
    loss: taskDiffs.filter((d) => d.outcome === "loss").length,
    tie: taskDiffs.filter((d) => d.outcome === "tie").length,
  });

  const gradeSplitEntries = $derived(gradeResult ? Object.entries(gradeResult) : []);

  function sliceTone(status: SliceGateStatus): "good" | "bad" | "neutral" {
    if (status === "PASS") return "good";
    if (status === "FAIL") return "bad";
    return "neutral";
  }

  function handleCompare(): void {
    const payload = buildComparePayload({
      baseReportPath,
      tunedReportPath,
      minSliceCount,
    });
    onCompare(payload);
  }

  async function handleGrade(): Promise<void> {
    const payload = buildGradePayload({
      baseUrl: gradeBaseUrl,
      model: gradeModel,
      tasksPath: gradeTasksPath,
      outPath: gradeOutPath,
      modelGguf: gradeModelGguf,
      splits: gradeSplits,
      maxTokens: gradeMaxTokens,
      timeoutSecs: gradeTimeoutSecs,
    });
    const ok = await onGrade(payload);
    if (ok) {
      lastGradedOutPath = payload.out_path;
    }
  }
</script>

<div class="stack">
  <div class="two-col">
    <section class="panel" aria-label="Go/No-Go report comparison">
      <h3>Go/No-Go Gate Comparison</h3>
      <p class="muted">
        Compare Base vs. Tuned evaluation JSON reports against pre-registered reasoning, strict
        pass, control non-regression, grounding, and per-slice gates.
      </p>
      <div class="form">
        <label>
          Base report JSON path
          <input bind:value={baseReportPath} placeholder="staging/eval-base.json" />
        </label>
        <label>
          Tuned report JSON path
          <input bind:value={tunedReportPath} placeholder="staging/eval-tuned.json" />
        </label>
        {#if discovered && discovered.eval_report_paths.length > 0}
          <div class="chip-bar" aria-label="Detected evaluation reports">
            <span class="chip-label">Detected reports:</span>
            {#each discovered.eval_report_paths.slice(0, 6) as path (path)}
              <span class="chip-pair" title={path}>
                <code>{basenameOf(path)}</code>
                <button
                  type="button"
                  class="chip"
                  aria-label={`Use ${basenameOf(path)} as base report`}
                  onclick={() => (baseReportPath = path)}
                >
                  Base
                </button>
                <button
                  type="button"
                  class="chip"
                  aria-label={`Use ${basenameOf(path)} as tuned report`}
                  onclick={() => (tunedReportPath = path)}
                >
                  Tuned
                </button>
              </span>
            {/each}
          </div>
        {/if}
        <label>
          Min slice count (optional, default 6)
          <input type="number" min="1" bind:value={minSliceCount} placeholder="6" />
        </label>
        <div class="row-actions">
          <button
            type="button"
            class="btn primary"
            disabled={!canCompare}
            onclick={handleCompare}
          >
            Compare Reports
          </button>
        </div>
      </div>
    </section>

    <section class="panel" aria-label="Live endpoint grader">
      <h3>Live Endpoint Grader</h3>
      <p class="muted">
        Grade any local OpenAI-compatible <code>/v1</code> endpoint on benchmark splits and save a
        reproducible evaluation report.
      </p>
      <div class="form">
        <div class="field-row">
          <label>
            Endpoint base URL
            <input type="url" bind:value={gradeBaseUrl} placeholder="http://127.0.0.1:9337/v1" />
          </label>
          <label>
            Model ID
            <input bind:value={gradeModel} placeholder="Qwen3-4B-Q4_K_M" />
          </label>
        </div>
        <label>
          Benchmark tasks JSONL path
          <input bind:value={gradeTasksPath} />
        </label>
        {#if discovered && discovered.task_suite_paths.length > 0}
          <div class="chip-bar" aria-label="Detected benchmark task suites">
            <span class="chip-label">Detected suites:</span>
            {#each discovered.task_suite_paths.slice(0, 6) as path (path)}
              <button
                type="button"
                class="chip"
                title={path}
                onclick={() => (gradeTasksPath = path)}
              >
                {basenameOf(path)}
              </button>
            {/each}
          </div>
        {/if}
        <div class="field-row">
          <label>
            Output report JSON path
            <input bind:value={gradeOutPath} />
          </label>
          <label>
            Splits
            <input bind:value={gradeSplits} placeholder="eval,control" />
          </label>
        </div>
        <label>
          Local GGUF path (optional, binds model SHA-256)
          <input bind:value={gradeModelGguf} placeholder="staging/export/model-Q4_K_M.gguf" />
        </label>
        <div class="row-actions">
          <button type="button" class="btn primary" disabled={!canGrade} onclick={handleGrade}>
            Run Live Grade
          </button>
          {#if lastGradedOutPath}
            <button
              type="button"
              class="btn"
              onclick={() => (baseReportPath = lastGradedOutPath ?? "")}
            >
              Use as Base
            </button>
            <button
              type="button"
              class="btn"
              onclick={() => (tunedReportPath = lastGradedOutPath ?? "")}
            >
              Use as Tuned
            </button>
          {/if}
        </div>
      </div>
    </section>
  </div>

  {#if verdict && wlt}
    <section class="panel" aria-label="Comparison verdict">
      <div class="panel-hdr">
        <div class="title-row">
          <h3>Gate Verdict</h3>
          <span class="pill {verdict.decision === 'GO' ? 'good' : 'bad'}">{verdict.decision}</span>
        </div>
        {#if verdict.slice_gate}
          <span class="muted">
            Slices evaluated: {verdict.slice_gate.evaluated_slices} · skipped:
            {verdict.slice_gate.skipped_slices} (min n={verdict.slice_gate.min_slice_count})
          </span>
        {/if}
      </div>

      <div class="gate-pills" aria-label="Individual gate checks">
        <span class="pill {verdict.gates.reasoning_gain ? 'good' : 'bad'}">
          Reasoning Gain: {verdict.gates.reasoning_gain ? "PASS" : "FAIL"}
        </span>
        <span class="pill {verdict.gates.strict_pass_gain ? 'good' : 'bad'}">
          Strict Pass: {verdict.gates.strict_pass_gain ? "PASS" : "FAIL"}
        </span>
        <span class="pill {verdict.gates.no_control_regression ? 'good' : 'bad'}">
          Control Holdout: {verdict.gates.no_control_regression ? "PASS" : "FAIL"}
        </span>
        <span class="pill {verdict.gates.no_grounding_regression ? 'good' : 'bad'}">
          Grounding: {verdict.gates.no_grounding_regression ? "PASS" : "FAIL"}
        </span>
        <span class="pill {verdict.gates.no_slice_regression ? 'good' : 'bad'}">
          Slices: {verdict.gates.no_slice_regression ? "PASS" : "FAIL"}
        </span>
      </div>

      <dl class="delta-grid">
        <div>
          <dt>Eval Strict Pass Δ</dt>
          <dd>{formatSignedDelta(verdict.eval_strict_pass_pp_delta, " pp")}</dd>
        </div>
        <div>
          <dt>Eval Reasoning Δ (/60)</dt>
          <dd>{formatSignedDelta(verdict.eval_reasoning_delta)}</dd>
        </div>
        <div>
          <dt>Eval Style Δ (/40)</dt>
          <dd>{formatSignedDelta(verdict.eval_style_delta)}</dd>
        </div>
        <div>
          <dt>Control Strict Pass Δ</dt>
          <dd>{formatSignedDelta(verdict.control_strict_pass_pp_delta, " pp")}</dd>
        </div>
        <div>
          <dt>Grounding Violation Δ</dt>
          <dd>{formatSignedDelta(verdict.eval_grounding_violation_pp_delta, " pp")}</dd>
        </div>
        <div>
          <dt>Router Escalation Δ</dt>
          <dd>{formatSignedDelta(verdict.eval_escalation_pp_delta, " pp")}</dd>
        </div>
      </dl>

      {#if wltTotal > 0}
        <div class="wlt-box">
          <div class="panel-hdr">
            <span class="k">Paired Eval Win / Loss / Tie</span>
            <span class="muted">
              {wlt.wins}W · {wlt.ties}T · {wlt.losses}L ({wltTotal} tasks)
            </span>
          </div>
          <div class="wlt-bar" aria-label="{wlt.wins} wins, {wlt.ties} ties, {wlt.losses} losses">
            {#if wlt.wins > 0}
              <div class="seg win" style="width: {(wlt.wins / wltTotal) * 100}%"></div>
            {/if}
            {#if wlt.ties > 0}
              <div class="seg tie" style="width: {(wlt.ties / wltTotal) * 100}%"></div>
            {/if}
            {#if wlt.losses > 0}
              <div class="seg loss" style="width: {(wlt.losses / wltTotal) * 100}%"></div>
            {/if}
          </div>
        </div>
      {/if}

      {#if sliceEntries.length > 0}
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th>Slice</th>
                <th>Status</th>
                <th>Count</th>
                <th>Strict Pass Δ</th>
                <th>Reasoning Δ</th>
                <th>Grounding Δ</th>
                <th>W / L / T</th>
              </tr>
            </thead>
            <tbody>
              {#each sliceEntries as [sliceName, sv] (sliceName)}
                <tr>
                  <td><code>{sliceName}</code></td>
                  <td><span class="pill {sliceTone(sv.status)}">{sv.status}</span></td>
                  <td>{sv.base_count}/{sv.tuned_count}</td>
                  <td>{formatSignedDelta(sv.strict_pass_pp_delta, " pp")}</td>
                  <td>{formatSignedDelta(sv.reasoning_delta)}</td>
                  <td>{formatSignedDelta(sv.grounding_violation_pp_delta, " pp")}</td>
                  <td>
                    {#if sv.win_loss_tie}
                      {sv.win_loss_tie.wins}/{sv.win_loss_tie.losses}/{sv.win_loss_tie.ties}
                    {:else}
                      —
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      {#if taskDiffs.length > 0}
        <div class="diff-section" aria-label="Task-by-task Base vs Tuned diff">
          <div class="panel-hdr">
            <span class="k">Task-by-Task Base vs. Tuned Diff</span>
            <div class="chip-bar" role="group" aria-label="Filter task diffs">
              <button
                type="button"
                class={["chip", diffFilter === "all" && "active"]}
                aria-pressed={diffFilter === "all"}
                onclick={() => (diffFilter = "all")}
              >
                All ({diffCounts.all})
              </button>
              <button
                type="button"
                class={["chip", diffFilter === "win" && "active"]}
                aria-pressed={diffFilter === "win"}
                onclick={() => (diffFilter = "win")}
              >
                Improved ({diffCounts.win})
              </button>
              <button
                type="button"
                class={["chip", diffFilter === "loss" && "active"]}
                aria-pressed={diffFilter === "loss"}
                onclick={() => (diffFilter = "loss")}
              >
                Regressed ({diffCounts.loss})
              </button>
              <button
                type="button"
                class={["chip", diffFilter === "tie" && "active"]}
                aria-pressed={diffFilter === "tie"}
                onclick={() => (diffFilter = "tie")}
              >
                Tied ({diffCounts.tie})
              </button>
            </div>
          </div>

          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Task</th>
                  <th>Slice</th>
                  <th>Outcome</th>
                  <th>Score (Base → Tuned)</th>
                  <th>Reasoning (/60)</th>
                  <th>Notes</th>
                </tr>
              </thead>
              <tbody>
                {#each filteredTaskDiffs as row (row.task_id)}
                  <tr>
                    <td><code>{row.task_id}</code></td>
                    <td><code>{row.slice ?? "—"}</code></td>
                    <td>
                      <span
                        class={[
                          "pill",
                          row.outcome === "win" && "good",
                          row.outcome === "loss" && "bad",
                        ]}
                      >
                        {row.outcome.toUpperCase()}
                      </span>
                    </td>
                    <td>
                      {row.base_score} → {row.tuned_score}
                      ({row.score_delta >= 0 ? `+${row.score_delta}` : row.score_delta})
                    </td>
                    <td>{row.base_reasoning} → {row.tuned_reasoning}</td>
                    <td class="muted">
                      {#if row.tuned_reasons && row.tuned_reasons.length > 0}
                        {row.tuned_reasons.join("; ")}
                      {:else if row.base_reasons && row.base_reasons.length > 0}
                        Fixed: {row.base_reasons.join("; ")}
                      {:else}
                        —
                      {/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      {/if}
    </section>
  {/if}

  {#if gradeSplitEntries.length > 0}
    <section class="panel" aria-label="Live grading summary">
      <h3>Live Grade Summary</h3>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Split</th>
              <th>Tasks</th>
              <th>Strict Pass</th>
              <th>Mean Score</th>
              <th>Reasoning /60</th>
              <th>Style /40</th>
              <th>Grounding</th>
              <th>Latency p50 / p95</th>
            </tr>
          </thead>
          <tbody>
            {#each gradeSplitEntries as [splitName, summary] (splitName)}
              <tr>
                <td><code>{splitName}</code></td>
                <td>{summary.count}</td>
                <td>{summary.strict_pass}/{summary.count} ({summary.strict_pass_pct.toFixed(1)}%)</td>
                <td>{summary.mean_score.toFixed(1)}</td>
                <td>{summary.mean_reasoning_score.toFixed(1)}</td>
                <td>{summary.mean_style_score.toFixed(1)}</td>
                <td>{summary.grounding_violation_pct.toFixed(1)}%</td>
                <td>{summary.latency_p50_ms.toFixed(0)} / {summary.latency_p95_ms.toFixed(0)} ms</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
</div>

<style>
  .stack {
    display: grid;
    gap: 14px;
  }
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
    gap: 10px;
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
  .k {
    color: var(--md-muted);
    font-size: 0.78rem;
    letter-spacing: 0.03em;
    text-transform: uppercase;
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
  .btn:focus-visible,
  .chip:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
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
  .chip-pair {
    align-items: center;
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: 999px;
    display: inline-flex;
    font-size: 0.78rem;
    gap: 6px;
    padding: 2px 6px 2px 10px;
  }
  .chip {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
    padding: 2px 9px;
  }
  .chip.active {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-ink);
    font-weight: 600;
  }
  .diff-section {
    display: grid;
    gap: 8px;
  }
  .row-actions,
  .gate-pills {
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
    white-space: nowrap;
  }
  .pill.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
  .delta-grid {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 10px 14px;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    margin: 0;
    padding: 12px;
  }
  .delta-grid dt {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .delta-grid dd {
    font-size: 1rem;
    font-weight: 600;
    margin: 2px 0 0;
  }
  .wlt-box {
    display: grid;
    gap: 6px;
  }
  .wlt-bar {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: 999px;
    display: flex;
    height: 10px;
    overflow: hidden;
  }
  .seg.win {
    background: var(--md-good);
  }
  .seg.tie {
    background: var(--md-border);
  }
  .seg.loss {
    background: var(--md-bad);
  }
  .table-wrap {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    font-size: 0.9rem;
    width: 100%;
  }
  th,
  td {
    border-bottom: 1px solid var(--md-border-soft);
    padding: 10px;
    text-align: left;
  }
  th {
    color: var(--md-muted);
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
</style>
