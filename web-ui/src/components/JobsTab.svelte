<script lang="ts">
  import {
    canCancelJob,
    canDeleteJob,
    canPromoteJob,
    canRunJob,
    effectiveRecipe,
    phaseLabel,
    phaseTone,
    progressPct,
    type BundleVerificationReport,
    type JobLogsSnapshot,
    type JobPhase,
    type JobRecord,
    type PromoteJobPayload,
  } from "../lib/api";
  import JobInspector from "./JobInspector.svelte";

  type JobFilter = "all" | "active" | "succeeded" | "attention";

  let {
    jobs,
    loading,
    busyOp,
    busyJobId,
    selectedJobId,
    jobLogs,
    logLines,
    bundleReport,
    onSelectJob,
    onChangeLogLines,
    onRunJob,
    onCancelJob,
    onPromoteJob,
    onDeleteJob,
    onVerifyBundle,
    onOpenInGate,
  }: {
    jobs: readonly JobRecord[];
    loading: boolean;
    busyOp: string | null;
    busyJobId: string | null;
    selectedJobId: string | null;
    jobLogs: JobLogsSnapshot | null;
    logLines: number;
    bundleReport: BundleVerificationReport | null;
    onSelectJob: (id: string) => void;
    onChangeLogLines: (lines: number) => void;
    onRunJob: (id: string) => void;
    onCancelJob: (id: string) => void;
    onPromoteJob: (payload: PromoteJobPayload) => void;
    onDeleteJob: (id: string) => void;
    onVerifyBundle: (path: string) => void;
    onOpenInGate?: (job: JobRecord) => void;
  } = $props();

  const selectedJob = $derived(jobs.find((j) => j.id === selectedJobId) ?? null);
  let showPromoteForm = $state(false);
  let confirmDeleteId = $state<string | null>(null);
  let phaseFilter = $state<JobFilter>("all");
  let jobQuery = $state("");

  function isActivePhase(phase: JobPhase): boolean {
    return (
      phase === "planned" ||
      phase === "running_sft" ||
      phase === "running_dpo" ||
      phase === "exporting_gguf" ||
      phase === "evaluating_gate"
    );
  }

  function isAttentionPhase(phase: JobPhase): boolean {
    return (
      phase === "preempted" ||
      phase === "failed" ||
      phase === "rejected_by_gate" ||
      phase === "cancelled"
    );
  }

  const filterCounts = $derived({
    all: jobs.length,
    active: jobs.filter((j) => isActivePhase(j.phase)).length,
    succeeded: jobs.filter((j) => j.phase === "succeeded").length,
    attention: jobs.filter((j) => isAttentionPhase(j.phase)).length,
  });

  const filteredJobs = $derived.by(() => {
    const q = jobQuery.trim().toLowerCase();
    return jobs.filter((job) => {
      if (phaseFilter === "active" && !isActivePhase(job.phase)) return false;
      if (phaseFilter === "succeeded" && job.phase !== "succeeded") return false;
      if (phaseFilter === "attention" && !isAttentionPhase(job.phase)) return false;
      if (!q) return true;
      return (
        job.id.toLowerCase().includes(q) ||
        job.spec.base_model.toLowerCase().includes(q) ||
        effectiveRecipe(job.spec).toLowerCase().includes(q) ||
        (job.last_detail ?? "").toLowerCase().includes(q)
      );
    });
  });

  function handleRowPromote(job: JobRecord): void {
    if (job.spec.post_train?.promote) {
      onPromoteJob({ job_id: job.id });
      return;
    }
    if (selectedJobId !== job.id) {
      onSelectJob(job.id);
    }
    showPromoteForm = true;
  }
</script>

{#snippet progressCell(job: JobRecord, pct: number | null)}
  {#if pct !== null}
    <div class="prog">
      <div
        class="bar"
        role="progressbar"
        aria-label="{job.id} progress"
        aria-valuenow={pct}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div class="fill" style="width: {pct}%"></div>
      </div>
      <span>
        {job.progress?.stage ?? ""} {pct}%
        {#if job.progress?.completed != null && job.progress?.total != null}
          ({job.progress.completed}/{job.progress.total})
        {/if}
      </span>
    </div>
  {:else if job.progress?.stage}
    <span class="muted">{job.progress.stage}</span>
  {:else}
    <span class="muted">—</span>
  {/if}
  {#if job.progress?.loss != null || job.progress?.message}
    <div class="muted">
      {#if job.progress?.loss != null}
        loss {job.progress.loss.toFixed(4)}
      {/if}
      {#if job.progress?.loss != null && job.progress?.message} · {/if}
      {#if job.progress?.message}
        {job.progress.message}
      {/if}
    </div>
  {/if}
{/snippet}

<section class="panel" aria-label="Distillation jobs">
  {#if loading && jobs.length === 0}
    <p class="muted">Loading distillation jobs…</p>
  {:else if jobs.length === 0}
    <p class="muted">
      No distillation jobs yet. Use <strong>Distill &amp; Data</strong> or run
      <code>mesh-distill distill</code>.
    </p>
  {:else}
    {#if jobs.length > 1}
      <div class="toolbar">
        <div class="chip-bar" role="group" aria-label="Filter jobs by status">
          <button
            type="button"
            class={["chip", phaseFilter === "all" && "active"]}
            aria-pressed={phaseFilter === "all"}
            onclick={() => (phaseFilter = "all")}
          >
            All ({filterCounts.all})
          </button>
          <button
            type="button"
            class={["chip", phaseFilter === "active" && "active"]}
            aria-pressed={phaseFilter === "active"}
            onclick={() => (phaseFilter = "active")}
          >
            Active ({filterCounts.active})
          </button>
          <button
            type="button"
            class={["chip", phaseFilter === "succeeded" && "active"]}
            aria-pressed={phaseFilter === "succeeded"}
            onclick={() => (phaseFilter = "succeeded")}
          >
            Succeeded ({filterCounts.succeeded})
          </button>
          <button
            type="button"
            class={["chip", phaseFilter === "attention" && "active"]}
            aria-pressed={phaseFilter === "attention"}
            onclick={() => (phaseFilter = "attention")}
          >
            Needs Attention ({filterCounts.attention})
          </button>
        </div>
        <input
          type="search"
          class="job-search"
          aria-label="Search jobs"
          bind:value={jobQuery}
          placeholder="Filter by ID, model, or detail…"
        />
      </div>
    {/if}

    {#if filteredJobs.length === 0}
      <p class="muted">No jobs match the current filter.</p>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Job</th>
              <th>Model &amp; Recipe</th>
              <th>Phase</th>
              <th>Progress</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {#each filteredJobs as job (job.id)}
              <tr class={selectedJobId === job.id ? "selected" : ""}>
                <td>
                  <button
                    type="button"
                    class="link"
                    aria-expanded={selectedJobId === job.id}
                    onclick={() => {
                      showPromoteForm = false;
                      onSelectJob(job.id);
                    }}
                  >
                    {job.id}
                  </button>
                  {#if job.last_detail}
                    <div class="detail">{job.last_detail}</div>
                  {/if}
                  {#if job.preempt_count > 0}
                    <div class="detail">Preempted {job.preempt_count}×</div>
                  {/if}
                </td>
                <td>
                  <div>{job.spec.base_model}</div>
                  <div class="muted">
                    {effectiveRecipe(job.spec)} · {job.spec.quant_type}
                  </div>
                </td>
                <td>
                  <span class="pill {phaseTone(job.phase)}">{phaseLabel(job.phase)}</span>
                </td>
                <td>
                  {@render progressCell(job, progressPct(job.progress))}
                </td>
                <td class="row-actions">
                  {#if canRunJob(job.phase)}
                    <button
                      type="button"
                      class="btn primary"
                      disabled={busyOp !== null}
                      onclick={() => onRunJob(job.id)}
                    >
                      {busyJobId === job.id && busyOp === "Run job"
                        ? "Starting…"
                        : job.phase === "preempted"
                          ? "Resume"
                          : "Run"}
                    </button>
                  {/if}
                  {#if canCancelJob(job.phase)}
                    <button
                      type="button"
                      class="btn"
                      disabled={busyOp !== null}
                      onclick={() => onCancelJob(job.id)}
                    >
                      {busyJobId === job.id && busyOp === "Cancel job" ? "Cancelling…" : "Cancel"}
                    </button>
                  {/if}
                  {#if canPromoteJob(job.phase)}
                    <button
                      type="button"
                      class="btn primary"
                      disabled={busyOp !== null}
                      onclick={() => handleRowPromote(job)}
                    >
                      {busyJobId === job.id && busyOp === "Promote job" ? "Promoting…" : "Promote"}
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="btn"
                    onclick={() => {
                      showPromoteForm = false;
                      onSelectJob(job.id);
                    }}
                  >
                    {selectedJobId === job.id ? "Hide Inspector" : "Inspect"}
                  </button>
                  {#if canDeleteJob(job.phase)}
                    {#if confirmDeleteId === job.id}
                      <button
                        type="button"
                        class="btn danger"
                        disabled={busyOp !== null}
                        onclick={() => {
                          confirmDeleteId = null;
                          onDeleteJob(job.id);
                        }}
                      >
                        {busyJobId === job.id && busyOp === "Delete job"
                          ? "Deleting…"
                          : "Confirm Delete"}
                      </button>
                      <button
                        type="button"
                        class="btn"
                        disabled={busyOp !== null}
                        onclick={() => (confirmDeleteId = null)}
                      >
                        Keep
                      </button>
                    {:else}
                      <button
                        type="button"
                        class="btn"
                        disabled={busyOp !== null}
                        onclick={() => (confirmDeleteId = job.id)}
                      >
                        Delete
                      </button>
                    {/if}
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</section>

{#if selectedJob}
  <JobInspector
    job={selectedJob}
    {busyOp}
    {jobLogs}
    {logLines}
    {bundleReport}
    bind:showPromoteForm
    {onChangeLogLines}
    {onPromoteJob}
    {onVerifyBundle}
    {onOpenInGate}
    onClose={() => onSelectJob(selectedJob.id)}
  />
{/if}

<style>
  .panel {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    display: grid;
    gap: 12px;
    padding: 14px 16px;
  }
  .toolbar {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: space-between;
  }
  .chip-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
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
  .chip.active {
    background: var(--md-accent);
    border-color: var(--md-accent);
    color: var(--md-accent-ink);
    font-weight: 600;
  }
  .job-search {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    font: inherit;
    font-size: 0.85rem;
    min-width: 210px;
    padding: 5px 10px;
  }
  .muted,
  .detail {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .detail {
    font-size: 0.78rem;
    margin-top: 2px;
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
    vertical-align: top;
  }
  th {
    color: var(--md-muted);
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  tr.selected {
    background: var(--md-panel);
  }
  .link {
    background: none;
    border: none;
    border-radius: var(--md-radius);
    color: var(--md-accent);
    cursor: pointer;
    font: inherit;
    font-weight: 600;
    padding: 0;
  }
  .link:focus-visible,
  .btn:focus-visible,
  .chip:focus-visible,
  .job-search:focus-visible {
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
  .prog {
    display: grid;
    font-size: 0.78rem;
    gap: 4px;
    min-width: 140px;
  }
  .bar {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: 999px;
    height: 6px;
    overflow: hidden;
  }
  .fill {
    background: var(--md-accent);
    height: 100%;
  }
  .row-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
