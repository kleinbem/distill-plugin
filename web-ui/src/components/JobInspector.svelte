<script lang="ts">
  import {
    canPromoteJob,
    parseLossSeries,
    phaseLabel,
    type BundleVerificationReport,
    type JobLogsSnapshot,
    type JobPhase,
    type JobRecord,
    type PromoteJobPayload,
  } from "../lib/api";
  import LossSparkline from "./LossSparkline.svelte";

  const PIPELINE_STEPS: readonly { readonly id: JobPhase; readonly label: string }[] = [
    { id: "planned", label: "Planned" },
    { id: "running_sft", label: "SFT" },
    { id: "running_dpo", label: "DPO" },
    { id: "exporting_gguf", label: "Export" },
    { id: "evaluating_gate", label: "Gate" },
    { id: "succeeded", label: "Succeeded" },
  ];

  let {
    job,
    busyOp,
    jobLogs,
    logLines,
    bundleReport,
    showPromoteForm = $bindable(false),
    onChangeLogLines,
    onPromoteJob,
    onVerifyBundle,
    onOpenInGate,
    onClose,
  }: {
    job: JobRecord;
    busyOp: string | null;
    jobLogs: JobLogsSnapshot | null;
    logLines: number;
    bundleReport: BundleVerificationReport | null;
    showPromoteForm?: boolean;
    onChangeLogLines: (lines: number) => void;
    onPromoteJob: (payload: PromoteJobPayload) => void;
    onVerifyBundle: (path: string) => void;
    onOpenInGate?: (job: JobRecord) => void;
    onClose: () => void;
  } = $props();

  let logFilter = $state("");
  let promoteBaseReport = $state("");
  let promoteTunedReport = $state("");
  let promoteSlotDir = $state("");

  const activeStepIndex = $derived(PIPELINE_STEPS.findIndex((s) => s.id === job.phase));
  const lossPoints = $derived(jobLogs ? parseLossSeries(jobLogs.worker_log_tail) : []);

  const filteredWorkerLogs = $derived.by(() => {
    const lines = jobLogs?.worker_log_tail ?? [];
    const q = logFilter.trim().toLowerCase();
    if (!q) return lines;
    return lines.filter((line) => line.toLowerCase().includes(q));
  });

  const filteredEvalLogs = $derived.by(() => {
    const lines = jobLogs?.eval_server_log_tail ?? [];
    const q = logFilter.trim().toLowerCase();
    if (!q) return lines;
    return lines.filter((line) => line.toLowerCase().includes(q));
  });

  function submitManualPromote(): void {
    const base = promoteBaseReport.trim();
    const tuned = promoteTunedReport.trim();
    const slot = promoteSlotDir.trim();
    onPromoteJob({
      job_id: job.id,
      ...(base ? { base_report_path: base } : {}),
      ...(tuned ? { tuned_report_path: tuned } : {}),
      ...(slot ? { slot_dir: slot } : {}),
    });
  }
</script>

<section class="panel" aria-label="Job inspector for {job.id}">
  <div class="panel-hdr">
    <div>
      <h3>Inspector · {job.id}</h3>
      <p class="muted">
        Output: <code>{job.spec.output_dir}</code>
        {#if job.promoted_gguf_path}
          · GGUF: <code>{job.promoted_gguf_path}</code>
        {/if}
      </p>
    </div>
    <div class="row-actions">
      <button
        type="button"
        class="btn"
        disabled={busyOp !== null}
        onclick={() => onVerifyBundle(job.spec.output_dir)}
      >
        Verify Bundle
      </button>
      {#if onOpenInGate && canPromoteJob(job.phase)}
        <button type="button" class="btn" onclick={() => onOpenInGate(job)}>
          Evaluate in Gate
        </button>
      {/if}
      {#if canPromoteJob(job.phase)}
        <button type="button" class="btn" onclick={() => (showPromoteForm = !showPromoteForm)}>
          {showPromoteForm ? "Hide Promote Options" : "Promote with Reports…"}
        </button>
      {/if}
      <button type="button" class="btn" onclick={onClose}>Close</button>
    </div>
  </div>

  <ol class="stepper" aria-label="Job lifecycle stages">
    {#each PIPELINE_STEPS as step, idx (step.id)}
      <li
        class={[
          "step",
          activeStepIndex === idx && "current",
          activeStepIndex > idx && "done",
        ]}
        aria-current={activeStepIndex === idx ? "step" : undefined}
      >
        {step.label}
      </li>
    {/each}
    {#if activeStepIndex === -1}
      <li class="step current">{phaseLabel(job.phase)}</li>
    {/if}
  </ol>

  {#if showPromoteForm && canPromoteJob(job.phase)}
    <div class="subcard">
      <h4>Promote Job with Go/No-Go Reports</h4>
      <p class="muted">
        Provide Base and Tuned evaluation report JSON paths to run Go/No-Go verification and
        atomically promote this job's exported GGUF into the active slot.
      </p>
      <div class="inline-form">
        <label>
          Base report JSON (optional)
          <input bind:value={promoteBaseReport} placeholder="staging/eval-base.json" />
        </label>
        <label>
          Tuned report JSON (optional)
          <input bind:value={promoteTunedReport} placeholder="staging/eval-tuned.json" />
        </label>
        <label>
          Target slot dir (optional)
          <input bind:value={promoteSlotDir} placeholder="/var/lib/mesh-distill/slot" />
        </label>
      </div>
      <div class="row-actions">
        <button
          type="button"
          class="btn primary"
          disabled={busyOp !== null}
          onclick={submitManualPromote}
        >
          Verify &amp; Promote Job
        </button>
      </div>
    </div>
  {/if}

  {#if bundleReport && bundleReport.bundle_dir === job.spec.output_dir}
    <div class="subcard" aria-label="Bundle verification result">
      <div class="panel-hdr">
        <h4>Bundle Integrity</h4>
        <span
          class={[
            "pill",
            bundleReport.status === "verified"
              ? "good"
              : bundleReport.status === "incomplete"
                ? "warn"
                : "bad",
          ]}
        >
          {bundleReport.status.toUpperCase()}
        </span>
      </div>
      <p class="muted">
        Manifest: <code>{bundleReport.manifest_path}</code>
        {#if bundleReport.gate_decision} · Gate: <strong>{bundleReport.gate_decision}</strong>{/if}
      </p>
      <ul class="checks">
        {#each bundleReport.checks as check (check.name)}
          <li>
            <span class={["pill", check.passed ? "good" : "bad"]}>
              {check.passed ? "PASS" : "FAIL"}
            </span>
            <strong>{check.name}</strong>
            <span class="muted">{check.detail}</span>
          </li>
        {/each}
      </ul>
      {#if bundleReport.errors.length > 0}
        <div class="err-list">
          {#each bundleReport.errors as err (err)}
            <p class="err-line">{err}</p>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  {#if lossPoints.length >= 2}
    <LossSparkline points={lossPoints} />
  {/if}

  <div class="log-controls">
    <label class="filter-label">
      Filter logs
      <input type="search" bind:value={logFilter} placeholder="Search worker or eval logs…" />
    </label>
    <label class="tail-label">
      Tail lines
      <select
        value={logLines}
        onchange={(e) => onChangeLogLines(Number(e.currentTarget.value))}
      >
        <option value={80}>80 lines</option>
        <option value={200}>200 lines</option>
        <option value={500}>500 lines</option>
      </select>
    </label>
  </div>

  {#if filteredWorkerLogs.length > 0}
    <pre class="logs">{filteredWorkerLogs.join("\n")}</pre>
  {:else if jobLogs && jobLogs.worker_log_tail.length > 0}
    <p class="muted">No worker log lines match "{logFilter}".</p>
  {:else}
    <p class="muted">No worker log lines recorded yet.</p>
  {/if}

  {#if filteredEvalLogs.length > 0}
    <h4>Eval Server Log</h4>
    <pre class="logs">{filteredEvalLogs.join("\n")}</pre>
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
    gap: 12px;
    justify-content: space-between;
  }
  .panel-hdr h3,
  .panel h4 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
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
  .btn.primary {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-ink);
  }
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .btn:focus-visible,
  input:focus-visible,
  select:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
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
  .pill.warn {
    border-color: var(--md-warn);
    color: var(--md-warn);
  }
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
  .stepper {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .step {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: 999px;
    color: var(--md-muted);
    font-size: 0.78rem;
    padding: 2px 9px;
  }
  .step.done {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .step.current {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-ink);
    font-weight: 600;
  }
  .subcard {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 10px;
    padding: 12px;
  }
  .inline-form {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  }
  .log-controls {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .filter-label {
    flex: 1;
    min-width: 220px;
  }
  .tail-label {
    min-width: 130px;
  }
  label {
    color: var(--md-fg);
    display: grid;
    font-size: 0.85rem;
    gap: 4px;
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
  .checks {
    display: grid;
    gap: 6px;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .checks li {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    font-size: 0.85rem;
    gap: 8px;
  }
  .err-list {
    display: grid;
    gap: 4px;
  }
  .err-line {
    color: var(--md-bad);
    font-size: 0.85rem;
    margin: 0;
  }
  .logs {
    background: var(--md-bg);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    font-size: 0.85rem;
    margin: 0;
    max-height: 280px;
    overflow: auto;
    padding: 10px 12px;
    white-space: pre-wrap;
  }
</style>
