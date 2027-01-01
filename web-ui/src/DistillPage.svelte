<script lang="ts">
  import { onMount } from "svelte";
  import type { MeshPluginUiHost, PluginWebUiPageRaw } from "./host-contract";
  import {
    callTool,
    errorMessage,
    type BundleVerificationReport,
    type CaptureInspection,
    type CapturePruneOpPayload,
    type CapturePruneSummary,
    type ChatProbeResult,
    type CompareOpPayload,
    type CompareResponse,
    type DeleteProfileResponse,
    type DiscoveredPaths,
    type DistillOpPayload,
    type DistillProfileConfig,
    type DistillReport,
    type EvalReportSummaryRow,
    type ExportPlan,
    type ExportPlanOpPayload,
    type GradeOpPayload,
    type GradeResponse,
    type HfSearchItem,
    type IngestManifest,
    type IngestOpPayload,
    type JobLogsSnapshot,
    type JobRecord,
    type ListReportsResponse,
    type PlanJobOpPayload,
    type PreflightReport,
    type PrepareOpPayload,
    type PromoteJobPayload,
    type PromotedSlotStatus,
    type SaveProfileOpPayload,
    type SaveProfileResponse,
    type SearchHfResponse,
    type SetupWorkerPlan,
    type StatusResponse,
    type TestEndpointOpPayload,
  } from "./lib/api";
  import {
    DEFAULT_PROFILES,
    UI_MODE_STORAGE_KEY,
    basenameOf,
    loadUiViewMode,
    saveUiViewMode,
    type UiViewMode,
  } from "./lib/profiles";
  import { themeStyleVars } from "./lib/theme";
  import DistillWizardTab from "./components/DistillWizardTab.svelte";
  import EvaluateGateTab from "./components/EvaluateGateTab.svelte";
  import JobsTab from "./components/JobsTab.svelte";
  import ModelSlotTab from "./components/ModelSlotTab.svelte";
  import SetupChecklist from "./components/SetupChecklist.svelte";
  import StatusCards from "./components/StatusCards.svelte";

  let {
    host,
    page,
  }: {
    host: MeshPluginUiHost;
    page: PluginWebUiPageRaw;
  } = $props();

  type TabId = "jobs" | "evaluate" | "distill" | "slot";
  type FeedbackBanner = {
    readonly tone: "good" | "bad" | "warn";
    readonly title: string;
    readonly detail?: string;
  };

  let viewMode = $state<UiViewMode>(loadUiViewMode());
  let tab = $state<TabId>("jobs");
  let loading = $state(true);

  function setViewMode(next: UiViewMode): void {
    viewMode = next;
    saveUiViewMode(next);
    if (next === "simple" && (tab === "evaluate" || tab === "slot")) {
      tab = "jobs";
    }
  }
  let feedback = $state.raw<FeedbackBanner | null>(null);
  let busyOp = $state<string | null>(null);
  let busyJobId = $state<string | null>(null);

  let status = $state.raw<StatusResponse | null>(null);
  let preflight = $state.raw<PreflightReport | null>(null);
  let profiles = $state.raw<readonly DistillProfileConfig[]>(DEFAULT_PROFILES);
  let discovered = $state.raw<DiscoveredPaths | null>(null);
  let jobs = $state.raw<readonly JobRecord[]>([]);
  let slot = $state.raw<PromotedSlotStatus | null>(null);
  let selectedJobId = $state<string | null>(null);
  let jobLogs = $state.raw<JobLogsSnapshot | null>(null);
  let logLines = $state(80);
  let bundleReport = $state.raw<BundleVerificationReport | null>(null);
  let captureSummary = $state.raw<CaptureInspection | null>(null);
  let pruneSummary = $state.raw<CapturePruneSummary | null>(null);
  let distillReport = $state.raw<DistillReport | null>(null);
  let ingestManifest = $state.raw<IngestManifest | null>(null);
  let compareResult = $state.raw<CompareResponse | null>(null);
  let gradeResult = $state.raw<GradeResponse | null>(null);
  let reports = $state.raw<readonly EvalReportSummaryRow[]>([]);
  let probeResult = $state.raw<ChatProbeResult | null>(null);
  let hfResults = $state.raw<readonly HfSearchItem[]>([]);
  let exportPlan = $state.raw<ExportPlan | null>(null);
  let gatePrefill = $state.raw<{
    readonly id: number;
    readonly basePath?: string;
    readonly tunedPath?: string;
  } | null>(null);
  let gatePrefillSeq = 0;

  let mounted = true;
  let activeRefreshController: AbortController | null = null;
  let consecutivePollFailures = 0;
  let logRequestSeq = 0;

  async function refreshAll(includePreflight = false, periodic = false): Promise<void> {
    if (periodic && (activeRefreshController !== null || document.hidden)) {
      return;
    }
    activeRefreshController?.abort();
    const controller = new AbortController();
    activeRefreshController = controller;

    try {
      const reqs: Promise<unknown>[] = [
        callTool<StatusResponse>(host, "status", {}, controller.signal),
        callTool<{ jobs?: JobRecord[] }>(host, "list_jobs", {}, controller.signal),
        callTool<PromotedSlotStatus>(host, "slot_status", {}, controller.signal),
      ];
      if (includePreflight) {
        reqs.push(callTool<PreflightReport>(host, "check", {}, controller.signal));
        reqs.push(
          callTool<{ profiles?: DistillProfileConfig[] }>(
            host,
            "list_profiles",
            {},
            controller.signal,
          ).catch(() => null),
        );
        reqs.push(
          callTool<DiscoveredPaths>(host, "discover_paths", {}, controller.signal).catch(
            () => null,
          ),
        );
        reqs.push(
          callTool<ListReportsResponse>(host, "list_reports", {}, controller.signal).catch(
            () => null,
          ),
        );
      }
      const [st, jl, sl, ck, profResp, discResp, reportsResp] = await Promise.all(reqs);
      if (!mounted || controller.signal.aborted) return;

      status = st as StatusResponse;
      jobs = ((jl as { jobs?: JobRecord[] }).jobs ?? []).slice();
      slot = sl as PromotedSlotStatus;
      if (ck) preflight = ck as PreflightReport;
      const loadedProfiles = (profResp as { profiles?: DistillProfileConfig[] } | null)?.profiles;
      if (loadedProfiles && loadedProfiles.length > 0) {
        profiles = loadedProfiles.slice();
      }
      if (discResp) {
        discovered = discResp as DiscoveredPaths;
      }
      const loadedReports = (reportsResp as ListReportsResponse | null)?.reports;
      if (loadedReports) {
        reports = loadedReports.slice();
      }

      const pollTargetId = selectedJobId;
      if (pollTargetId) {
        const reqSeq = ++logRequestSeq;
        const logs = await callTool<JobLogsSnapshot>(
          host,
          "job_logs",
          { job_id: pollTargetId, lines: logLines },
          controller.signal,
        );
        if (!mounted || controller.signal.aborted) return;
        if (selectedJobId === pollTargetId && reqSeq === logRequestSeq) {
          jobLogs = logs;
        }
      }
      consecutivePollFailures = 0;
      if (feedback?.title === "Refresh failed" || feedback?.title === "Connection interrupted") {
        feedback = null;
      }
    } catch (err: unknown) {
      if (controller.signal.aborted || !mounted) return;
      if (periodic) {
        consecutivePollFailures += 1;
        if (consecutivePollFailures >= 2) {
          feedback = {
            tone: "warn",
            title: "Connection interrupted",
            detail: `Retrying automatically… (${errorMessage(err)})`,
          };
        }
      } else {
        consecutivePollFailures = 0;
        feedback = { tone: "bad", title: "Refresh failed", detail: errorMessage(err) };
      }
    } finally {
      if (activeRefreshController === controller) {
        activeRefreshController = null;
      }
      if (mounted && !controller.signal.aborted) {
        loading = false;
      }
    }
  }

  function handleVisibilityChange(): void {
    if (!document.hidden && mounted) {
      void refreshAll(false, true);
    }
  }

  function handleStorageSync(event: StorageEvent): void {
    if (event.key !== UI_MODE_STORAGE_KEY) return;
    const next: UiViewMode = event.newValue === "advanced" ? "advanced" : "simple";
    viewMode = next;
    if (next === "simple" && (tab === "evaluate" || tab === "slot")) {
      tab = "jobs";
    }
  }

  function notifyFeedback(tone: "good" | "bad" | "warn", title: string, detail?: string): void {
    feedback = { tone, title, detail };
    host.notifications.show({
      title,
      description: detail,
      tone: tone === "good" ? "success" : tone === "bad" ? "error" : "warning",
    });
  }

  async function runAction(
    label: string,
    fn: () => Promise<void>,
    jobId: string | null = null,
    refreshPreflight = false,
  ): Promise<boolean> {
    busyOp = label;
    busyJobId = jobId;
    feedback = null;
    try {
      await fn();
      await refreshAll(refreshPreflight, false);
      return true;
    } catch (err: unknown) {
      const msg = errorMessage(err);
      notifyFeedback("bad", `${label} failed`, msg);
      return false;
    } finally {
      busyOp = null;
      busyJobId = null;
    }
  }

  function handleSetupWorker(): void {
    void runAction(
      "Setup worker",
      async () => {
        const plan = await callTool<SetupWorkerPlan>(host, "setup_worker", {
          backend: "auto",
          dry_run: false,
        });
        notifyFeedback(
          "good",
          "Worker environment ready",
          `${plan.backend} venv at ${plan.venv_dir}`,
        );
      },
      null,
      true,
    );
  }

  async function fetchSelectedLogs(id: string, lines: number): Promise<void> {
    const reqSeq = ++logRequestSeq;
    try {
      const logs = await callTool<JobLogsSnapshot>(host, "job_logs", { job_id: id, lines });
      if (!mounted || selectedJobId !== id || reqSeq !== logRequestSeq) return;
      jobLogs = logs;
    } catch (err: unknown) {
      if (!mounted || selectedJobId !== id || reqSeq !== logRequestSeq) return;
      jobLogs = null;
      feedback = { tone: "bad", title: "Failed loading logs", detail: errorMessage(err) };
    }
  }

  async function handleSelectJob(id: string): Promise<void> {
    if (selectedJobId === id) {
      logRequestSeq += 1;
      selectedJobId = null;
      jobLogs = null;
      return;
    }
    selectedJobId = id;
    jobLogs = null;
    await fetchSelectedLogs(id, logLines);
  }

  function handleChangeLogLines(lines: number): void {
    logLines = lines;
    if (selectedJobId) {
      void fetchSelectedLogs(selectedJobId, lines);
    }
  }

  function handleRunJob(id: string): void {
    void runAction(
      "Run job",
      async () => {
        await callTool(host, "run_job", { job_id: id });
        notifyFeedback("good", "Training started", id);
      },
      id,
    );
  }

  function handleCancelJob(id: string): void {
    void runAction(
      "Cancel job",
      async () => {
        await callTool(host, "cancel_job", { job_id: id });
        notifyFeedback("warn", "Job cancelled", id);
      },
      id,
    );
  }

  function handlePromoteJob(payload: PromoteJobPayload): void {
    void runAction(
      "Promote job",
      async () => {
        await callTool(host, "promote_job", payload);
        notifyFeedback("good", "Model promoted", payload.job_id);
      },
      payload.job_id,
    );
  }

  function handleDeleteJob(id: string): void {
    void runAction(
      "Delete job",
      async () => {
        await callTool(host, "delete_job", { job_id: id });
        if (selectedJobId === id) {
          selectedJobId = null;
          jobLogs = null;
        }
        notifyFeedback("good", "Job deleted", `${id} removed from job list (artifacts on disk kept)`);
      },
      id,
    );
  }

  function handleVerifyBundle(path: string): void {
    void runAction("Verify bundle", async () => {
      const report = await callTool<BundleVerificationReport>(host, "verify_bundle", { path });
      bundleReport = report;
      host.notifications.show({
        title: `Bundle ${report.status}`,
        description: report.manifest_path,
        tone: report.status === "verified" ? "success" : "warning",
      });
    });
  }

  function handleOpenInGate(job: JobRecord): void {
    const promote = job.spec.post_train?.promote;
    const reports = discovered?.eval_report_paths ?? [];
    const basePath =
      promote?.base_report_path ??
      reports.find((p) => p.toLowerCase().includes("base")) ??
      reports[0];
    const tunedPath =
      promote?.tuned_report_path ??
      reports.find((p) => p.toLowerCase().includes("tuned") || p.startsWith(job.spec.output_dir)) ??
      reports.find((p) => p !== basePath);
    gatePrefillSeq += 1;
    gatePrefill = { id: gatePrefillSeq, basePath, tunedPath };
    setViewMode("advanced");
    tab = "evaluate";
  }

  function handleRollback(): void {
    void runAction("Rollback slot", async () => {
      await callTool(host, "rollback");
      host.notifications.show({ title: "Rolled back active model slot", tone: "info" });
    });
  }

  function handlePreviewExportPlan(payload: ExportPlanOpPayload): void {
    void runAction("Export plan", async () => {
      exportPlan = await callTool<ExportPlan>(host, "export_plan", payload);
    });
  }

  function handleCompare(payload: CompareOpPayload): void {
    void runAction("Compare reports", async () => {
      const res = await callTool<CompareResponse>(host, "compare", payload);
      compareResult = res;
      host.notifications.show({
        title: `Go/No-Go: ${res.verdict.decision}`,
        tone: res.verdict.decision === "GO" ? "success" : "warning",
      });
    });
  }

  async function handleGrade(payload: GradeOpPayload): Promise<boolean> {
    return runAction("Grade endpoint", async () => {
      gradeResult = await callTool<GradeResponse>(host, "grade", payload);
      const rep = await callTool<ListReportsResponse>(host, "list_reports", {
        extra_paths: [payload.out_path],
      }).catch(() => null);
      if (rep?.reports) {
        reports = rep.reports.slice();
      }
      host.notifications.show({
        title: "Endpoint graded",
        description: payload.out_path,
        tone: "success",
      });
    });
  }

  function handleRefreshReports(): void {
    void runAction("Refresh reports", async () => {
      const rep = await callTool<ListReportsResponse>(host, "list_reports", {});
      reports = rep.reports.slice();
    });
  }

  function handleTestEndpoint(payload: TestEndpointOpPayload): void {
    void runAction("Test endpoint", async () => {
      probeResult = await callTool<ChatProbeResult>(host, "test_endpoint", payload);
      notifyFeedback(
        "good",
        "Model responded",
        `${probeResult.model} · ${probeResult.latency_ms.toFixed(1)} ms`,
      );
    });
  }

  function handleSearchHf(query: string): void {
    void runAction("Search Hugging Face", async () => {
      const res = await callTool<SearchHfResponse>(host, "search_hf", {
        query,
        kind: "models",
        limit: 8,
      });
      hfResults = res.items.slice();
      if (hfResults.length === 0) {
        notifyFeedback("warn", "No Hugging Face models found", query);
      }
    });
  }

  async function handleSaveProfile(payload: SaveProfileOpPayload): Promise<boolean> {
    return runAction("Save profile", async () => {
      const res = await callTool<SaveProfileResponse>(host, "save_profile", payload);
      if (res.profiles.length > 0) {
        profiles = res.profiles.slice();
      }
      notifyFeedback("good", "Profile saved", `${res.profile.label} (${res.profile.id})`);
    });
  }

  async function handleDeleteProfile(id: string): Promise<boolean> {
    return runAction("Delete profile", async () => {
      const res = await callTool<DeleteProfileResponse>(host, "delete_profile", { id });
      if (res.profiles.length > 0) {
        profiles = res.profiles.slice();
      }
      notifyFeedback(
        "good",
        res.reset_to_builtin ? "Built-in profile reset" : "Profile deleted",
        res.deleted_id,
      );
    });
  }

  async function handleDistill(payload: DistillOpPayload): Promise<void> {
    const label = payload.dry_run ? "Dry-run distill" : "Start distillation";
    const ok = await runAction(label, async () => {
      const res = await callTool<DistillReport>(host, "distill", payload);
      distillReport = res;
      host.notifications.show({
        title: payload.dry_run ? `Dry-run: ${res.status}` : `Distill: ${res.status}`,
        description: res.detail,
        tone:
          res.status === "dry_run_ready" || res.status === "started" || res.status === "completed"
            ? "success"
            : "warning",
      });
    });
    if (ok && !payload.dry_run && distillReport?.job) {
      tab = "jobs";
    }
  }

  function handleInspectCapture(path: string): void {
    void runAction("Inspect capture", async () => {
      captureSummary = await callTool<CaptureInspection>(host, "capture_inspect", { path });
    });
  }

  async function handlePruneCapture(payload: CapturePruneOpPayload): Promise<void> {
    await runAction(payload.dry_run ? "Preview capture prune" : "Prune capture", async () => {
      const res = await callTool<CapturePruneSummary>(host, "capture_prune", payload);
      pruneSummary = res;
      host.notifications.show({
        title: res.dry_run ? "Prune dry-run complete" : "Capture pruned",
        description: `${res.lines_before} → ${res.lines_kept} lines`,
        tone: res.dry_run ? "info" : "success",
      });
    });
  }

  async function handleIngestDataset(payload: IngestOpPayload): Promise<void> {
    await runAction("Ingest dataset", async () => {
      const res = await callTool<IngestManifest>(host, "ingest_dataset", payload);
      ingestManifest = res;
      host.notifications.show({
        title: "Dataset ingested",
        description: `${res.kept_examples} training examples written`,
        tone: "success",
      });
    });
  }

  async function handlePrepareDataset(payload: PrepareOpPayload): Promise<boolean> {
    return runAction("Prepare dataset", async () => {
      await callTool(host, "prepare", payload);
      host.notifications.show({
        title: "Dataset prepared",
        description: payload.out_dir,
        tone: "success",
      });
    });
  }

  async function handlePlanJob(payload: PlanJobOpPayload): Promise<void> {
    const ok = await runAction("Plan job", async () => {
      const rec = await callTool<JobRecord>(host, "plan_job", payload);
      host.notifications.show({ title: "Job planned", description: rec.id, tone: "success" });
    });
    if (ok) {
      tab = "jobs";
    }
  }

  async function handleCopy(label: string, text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      host.notifications.show({ title: `${label} copied`, tone: "success" });
    } catch {
      host.notifications.show({
        title: "Could not access clipboard",
        description: "Select and copy the snippet manually.",
        tone: "warning",
      });
    }
  }

  onMount(() => {
    mounted = true;
    void refreshAll(true, false);
    const timer = window.setInterval(() => {
      void refreshAll(false, true);
    }, 3000);
    return () => {
      mounted = false;
      activeRefreshController?.abort();
      activeRefreshController = null;
      window.clearInterval(timer);
    };
  });
</script>

<svelte:window onstorage={handleStorageSync} />
<svelte:document onvisibilitychange={handleVisibilityChange} />

<div class="shell" style={themeStyleVars(host.appearance)}>
  <header class="page-hdr">
    <div>
      <div class="title-row">
        <h2>{page.label}</h2>
        {#if status?.version}
          <span class="ver">v{status.version}</span>
        {/if}
      </div>
      <p class="sub">
        Idle-GPU MoA distillation, deterministic verification, and Go/No-Go model promotion.
      </p>
    </div>
    <div class="hdr-actions">
      <div class="mode-switch" role="group" aria-label="View mode">
        <button
          type="button"
          class={["mode-btn", viewMode === "simple" && "active"]}
          aria-pressed={viewMode === "simple"}
          onclick={() => setViewMode("simple")}
        >
          Simple
        </button>
        <button
          type="button"
          class={["mode-btn", viewMode === "advanced" && "active"]}
          aria-pressed={viewMode === "advanced"}
          onclick={() => setViewMode("advanced")}
        >
          Advanced
        </button>
      </div>
      <button
        type="button"
        class="btn"
        disabled={busyOp !== null}
        onclick={() => refreshAll(true, false)}
      >
        Refresh
      </button>
    </div>
  </header>

  <StatusCards {status} {preflight} />

  <SetupChecklist
    {status}
    {preflight}
    {busyOp}
    onCopy={handleCopy}
    onSetupWorker={handleSetupWorker}
  />

  <nav class="tabs" aria-label="Distillation views">
    <button
      type="button"
      class={["tab", tab === "jobs" && "active"]}
      aria-current={tab === "jobs" ? "page" : undefined}
      onclick={() => (tab = "jobs")}
    >
      Jobs ({jobs.length})
    </button>
    {#if viewMode === "advanced"}
      <button
        type="button"
        class={["tab", tab === "evaluate" && "active"]}
        aria-current={tab === "evaluate" ? "page" : undefined}
        onclick={() => (tab = "evaluate")}
      >
        Evaluate &amp; Gate
      </button>
    {/if}
    <button
      type="button"
      class={["tab", tab === "distill" && "active"]}
      aria-current={tab === "distill" ? "page" : undefined}
      onclick={() => (tab = "distill")}
    >
      {viewMode === "simple" ? "Quick Distill" : "Distill & Data"}
    </button>
    {#if viewMode === "advanced"}
      <button
        type="button"
        class={["tab", tab === "slot" && "active"]}
        aria-current={tab === "slot" ? "page" : undefined}
        onclick={() => (tab = "slot")}
      >
        Model Slot
      </button>
    {/if}
  </nav>

  {#if feedback}
    <div class="alert {feedback.tone}" role={feedback.tone === "bad" ? "alert" : "status"}>
      <div class="alert-body">
        <strong>{feedback.title}</strong>
        {#if feedback.detail}
          <span>{feedback.detail}</span>
        {/if}
      </div>
      <button type="button" class="btn" onclick={() => (feedback = null)}>Dismiss</button>
    </div>
  {/if}

  {#if tab === "jobs"}
    {#if viewMode === "simple" && slot}
      <section class="slot-strip" aria-label="Promoted model slot summary">
        <div class="slot-strip-info">
          <span class="slot-strip-label">Promoted Slot</span>
          {#if slot.has_active}
            <code class="slot-strip-name">{basenameOf(slot.active_gguf)}</code>
            <span class={["pill", slot.active_sha256_verified ? "good" : "warn"]}>
              {slot.active_sha256_verified ? "Verified" : "Unverified"}
            </span>
          {:else}
            <span class="slot-strip-empty">No promoted model yet</span>
          {/if}
        </div>
        <div class="slot-strip-actions">
          {#if slot.rollback_available}
            <button
              type="button"
              class="btn"
              disabled={busyOp !== null}
              onclick={handleRollback}
            >
              Rollback
            </button>
          {/if}
          <button
            type="button"
            class="btn"
            onclick={() => {
              setViewMode("advanced");
              tab = "slot";
            }}
          >
            Slot Details
          </button>
        </div>
      </section>
    {/if}

    <JobsTab
      {jobs}
      {loading}
      {busyOp}
      {busyJobId}
      {selectedJobId}
      {jobLogs}
      {logLines}
      {bundleReport}
      onSelectJob={handleSelectJob}
      onChangeLogLines={handleChangeLogLines}
      onRunJob={handleRunJob}
      onCancelJob={handleCancelJob}
      onPromoteJob={handlePromoteJob}
      onDeleteJob={handleDeleteJob}
      onVerifyBundle={handleVerifyBundle}
      onOpenInGate={handleOpenInGate}
    />
  {/if}

  <div hidden={viewMode !== "advanced" || tab !== "evaluate"}>
    <EvaluateGateTab
      {busyOp}
      {discovered}
      {reports}
      prefillRequest={gatePrefill}
      {compareResult}
      {gradeResult}
      onCompare={handleCompare}
      onGrade={handleGrade}
      onRefreshReports={handleRefreshReports}
    />
  </div>

  <div hidden={tab !== "distill"}>
    <DistillWizardTab
      {busyOp}
      simpleMode={viewMode === "simple"}
      {preflight}
      {profiles}
      {discovered}
      {hfResults}
      {captureSummary}
      {pruneSummary}
      {distillReport}
      {ingestManifest}
      onDistill={handleDistill}
      onSaveProfile={handleSaveProfile}
      onDeleteProfile={handleDeleteProfile}
      onSearchHf={handleSearchHf}
      onInspectCapture={handleInspectCapture}
      onPruneCapture={handlePruneCapture}
      onIngestDataset={handleIngestDataset}
      onPrepareDataset={handlePrepareDataset}
      onPlanJob={handlePlanJob}
    />
  </div>

  <div hidden={viewMode !== "advanced" || tab !== "slot"}>
    <ModelSlotTab
      {slot}
      {busyOp}
      {exportPlan}
      {probeResult}
      onRollback={handleRollback}
      onPreviewExportPlan={handlePreviewExportPlan}
      onTestEndpoint={handleTestEndpoint}
    />
  </div>
</div>

<style>
  .shell {
    color: var(--md-fg);
    display: grid;
    gap: 16px;
    width: 100%;
  }
  .page-hdr {
    align-items: flex-start;
    border-bottom: 1px solid var(--md-border-soft);
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    justify-content: space-between;
    padding-bottom: 12px;
  }
  .title-row {
    align-items: center;
    display: flex;
    gap: 8px;
  }
  .page-hdr h2 {
    font-size: 1.25rem;
    font-weight: 600;
    margin: 0;
  }
  .ver {
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-muted);
    font-size: 0.78rem;
    padding: 2px 9px;
  }
  .sub {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 4px 0 0;
  }
  .tabs {
    border-bottom: 1px solid var(--md-border-soft);
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-bottom: 8px;
  }
  .tab {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--md-radius);
    color: var(--md-muted);
    cursor: pointer;
    font: inherit;
    font-size: 0.9rem;
    padding: 6px 12px;
  }
  .tab.active {
    background: var(--md-panel-strong);
    border-color: var(--md-border);
    color: var(--md-fg);
    font-weight: 600;
  }
  .hdr-actions {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .mode-switch {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    display: inline-flex;
    padding: 2px;
  }
  .mode-btn {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--md-radius);
    color: var(--md-muted);
    cursor: pointer;
    font: inherit;
    font-size: 0.85rem;
    padding: 4px 10px;
  }
  .mode-btn.active {
    background: var(--md-panel-strong);
    border-color: var(--md-border);
    color: var(--md-fg);
    font-weight: 600;
  }
  .mode-btn:focus-visible,
  .tab:focus-visible,
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .slot-strip {
    align-items: center;
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: space-between;
    padding: 10px 14px;
  }
  .slot-strip-info {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }
  .slot-strip-label {
    color: var(--md-muted);
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .slot-strip-name {
    font-size: 0.85rem;
    font-weight: 600;
  }
  .slot-strip-empty {
    color: var(--md-muted);
    font-size: 0.85rem;
  }
  .slot-strip-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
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
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .alert {
    align-items: flex-start;
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    display: flex;
    flex-wrap: wrap;
    font-size: 0.85rem;
    gap: 10px;
    justify-content: space-between;
    padding: 10px 12px;
  }
  .alert-body {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .alert.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .alert.warn {
    border-color: var(--md-warn);
    color: var(--md-warn);
  }
  .alert.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
</style>
