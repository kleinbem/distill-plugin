import { describe, expect, it } from "vitest";
import rustContracts from "../../tests/fixtures/rust-contracts.json";
import {
  DEFAULT_PROFILES,
  findProfile,
  formatWallDuration,
  isMlxHost,
  isProfileCustomized,
  profileSummaryLine,
  recommendProfile,
} from "./profiles";
import {
  buildCapturePrunePayload,
  buildComparePayload,
  buildDistillPayload,
  buildExportPlanPayload,
  buildGradePayload,
  buildIngestPayload,
  buildPlanJobPayload,
  buildPreparePayload,
  canCancelJob,
  canDeleteJob,
  canPromoteJob,
  canRunJob,
  effectiveRecipe,
  formatBytes,
  formatMiB,
  formatSignedDelta,
  formatUnixSecs,
  observationSummary,
  parseLossSeries,
  phaseLabel,
  phaseTone,
  progressPct,
  type JobPhase,
  type JobRecord,
  type StatusResponse,
} from "./api";

const ALL_PHASES: readonly JobPhase[] = [
  "planned",
  "running_sft",
  "running_dpo",
  "exporting_gguf",
  "evaluating_gate",
  "succeeded",
  "preempted",
  "cancelled",
  "rejected_by_gate",
  "failed",
];

describe("Rust contract alignment", () => {
  it("keeps DEFAULT_PROFILES in exact lockstep with Rust distill_core::builtin_profiles()", () => {
    expect(DEFAULT_PROFILES).toEqual(rustContracts.list_profiles.profiles);
  });

  it("handles every JobPhase variant exhaustively", () => {
    for (const phase of ALL_PHASES) {
      expect(phaseLabel(phase).length).toBeGreaterThan(0);
      expect(["good", "warn", "bad", "neutral"]).toContain(phaseTone(phase));
    }
    expect(phaseTone("succeeded")).toBe("good");
    expect(phaseTone("running_sft")).toBe("warn");
    expect(phaseTone("running_dpo")).toBe("warn");
    expect(phaseTone("rejected_by_gate")).toBe("bad");
    expect(phaseTone("planned")).toBe("neutral");
  });

  it("maps run/cancel/promote eligibility to snake_case JobPhase values", () => {
    expect(canRunJob("planned")).toBe(true);
    expect(canRunJob("preempted")).toBe(true);
    expect(canRunJob("running_sft")).toBe(false);
    expect(canRunJob("succeeded")).toBe(false);

    expect(canCancelJob("planned")).toBe(true);
    expect(canCancelJob("running_sft")).toBe(true);
    expect(canCancelJob("running_dpo")).toBe(true);
    expect(canCancelJob("exporting_gguf")).toBe(true);
    expect(canCancelJob("evaluating_gate")).toBe(true);
    expect(canCancelJob("preempted")).toBe(true);
    expect(canCancelJob("succeeded")).toBe(false);
    expect(canCancelJob("failed")).toBe(false);
    expect(canCancelJob("rejected_by_gate")).toBe(false);

    expect(canPromoteJob("succeeded")).toBe(true);
    expect(canPromoteJob("rejected_by_gate")).toBe(false);
    expect(canPromoteJob("planned")).toBe(false);

    expect(canDeleteJob("planned")).toBe(true);
    expect(canDeleteJob("preempted")).toBe(true);
    expect(canDeleteJob("succeeded")).toBe(true);
    expect(canDeleteJob("failed")).toBe(true);
    expect(canDeleteJob("cancelled")).toBe(true);
    expect(canDeleteJob("rejected_by_gate")).toBe(true);
    expect(canDeleteJob("running_sft")).toBe(false);
    expect(canDeleteJob("running_dpo")).toBe(false);
    expect(canDeleteJob("exporting_gguf")).toBe(false);
    expect(canDeleteJob("evaluating_gate")).toBe(false);
  });

  it("computes progressPct from nested JobProgress fixture", () => {
    const jobs = rustContracts.list_jobs.jobs as unknown as readonly JobRecord[];
    const running = jobs.find((j) => j.id === "job-sft-running");
    const planned = jobs.find((j) => j.id === "job-planned");
    expect(progressPct(running?.progress)).toBe(30);
    expect(progressPct(planned?.progress)).toBeNull();
    expect(progressPct({ stage: "sft", completed: 150, total: 100, updated_at_unix_secs: 1 })).toBe(
      100,
    );
  });

  it("derives effectiveRecipe from spec.recipe or train_dpo_path", () => {
    const jobs = rustContracts.list_jobs.jobs as unknown as readonly JobRecord[];
    expect(effectiveRecipe(jobs[0]!.spec)).toBe("sft-lora");
    expect(effectiveRecipe(jobs[1]!.spec)).toBe("sft-dpo-lora");
  });

  it("summarizes observation_state cleanly across active, denied, closed, and busy states", () => {
    const active = rustContracts.status as unknown as StatusResponse;
    const denied = rustContracts.status_not_granted as unknown as StatusResponse;

    expect(observationSummary(active.supervisor)).toMatchObject({
      pillLabel: "Idle GPU",
      tone: "good",
      needsGrant: false,
    });
    expect(observationSummary(denied.supervisor)).toMatchObject({
      pillLabel: "Observation Off",
      tone: "warn",
      needsGrant: true,
    });
    expect(
      observationSummary({
        ...active.supervisor,
        idle_gpu: false,
        active_job_id: null,
        active_inference_count: 0,
        observation_state: "closed",
      }),
    ).toMatchObject({
      pillLabel: "Observation Unavailable",
      tone: "warn",
      needsGrant: false,
    });
    expect(
      observationSummary({
        ...active.supervisor,
        idle_gpu: false,
        active_job_id: null,
        active_inference_count: 2,
      }),
    ).toMatchObject({
      pillLabel: "Inference Active",
      tone: "warn",
      needsGrant: false,
    });
  });

  it("builds PrepareOpPayload and PlanJobOpPayload matching Rust fixtures", () => {
    expect(
      buildPreparePayload({
        capturePath: "/tmp/moa-captures.jsonl",
        outDir: "staging/dataset",
        mode: "open_traffic",
        tasksPath: "",
        holdoutTasksPath: "benchmarks/gate0/prompts/exec_tasks.jsonl",
        secretPolicy: "redact",
        recoverVerifiedDrafts: true,
      }),
    ).toEqual(rustContracts.requests.prepare_open_traffic);

    expect(
      buildPreparePayload({
        capturePath: "/tmp/moa-captures.jsonl",
        outDir: "staging/dataset",
        mode: "benchmark_tasks",
        tasksPath: "benchmarks/gate0/prompts/exec_tasks.jsonl",
        holdoutTasksPath: "",
        secretPolicy: "redact",
        recoverVerifiedDrafts: true,
      }),
    ).toEqual(rustContracts.requests.prepare_benchmark_tasks);

    expect(
      buildPlanJobPayload({
        baseModel: "Qwen/Qwen3-4B",
        recipe: "sft-dpo-lora",
        trainSftPath: "staging/dataset/train_sft.jsonl",
        trainDpoPath: "staging/dataset/train_dpo.jsonl",
        outputDir: "staging/job-run",
        exportGguf: true,
      }),
    ).toEqual(rustContracts.requests.plan_job_sft_dpo);

    expect(
      buildPlanJobPayload({
        baseModel: "Qwen/Qwen3-4B",
        recipe: "sft-lora",
        trainSftPath: "staging/dataset/train_sft.jsonl",
        trainDpoPath: "ignored.jsonl",
        outputDir: "staging/job-run",
        exportGguf: false,
      }),
    ).toEqual(rustContracts.requests.plan_job_sft_lora);
  });

  it("builds P1 op payloads matching Rust IPC arg structs verbatim", () => {
    expect(
      buildComparePayload({
        baseReportPath: "staging/eval-base.json",
        tunedReportPath: "staging/eval-tuned.json",
        minSliceCount: "6",
      }),
    ).toEqual(rustContracts.requests.compare);

    expect(
      buildGradePayload({
        baseUrl: "http://127.0.0.1:9337/v1",
        model: "Qwen3-4B",
        tasksPath: "benchmarks/gate0/prompts/exec_tasks.jsonl",
        outPath: "staging/eval-tuned.json",
        modelGguf: "staging/job-succeeded/export/model-Q4_K_M.gguf",
        splits: "eval,control",
        maxTokens: 1024,
        timeoutSecs: 180,
      }),
    ).toEqual(rustContracts.requests.grade);

    expect(
      buildDistillPayload({
        capturePathsRaw: "/tmp/moa-captures.jsonl",
        workDir: "staging/distill",
        profile: "edge",
        mode: "open_traffic",
        tasksPath: "",
        holdoutTasksPath: "benchmarks/gate0/prompts/exec_tasks.jsonl",
        baseModel: "Qwen/Qwen3-4B",
        recipe: "sft-dpo-lora",
        secretPolicy: "redact",
        recoverVerifiedDrafts: true,
        minExamples: 10,
        maxWallSecs: 3600,
        checkpointIntervalSteps: 25,
        exportGguf: true,
        promoteAutoServe: false,
        promoteBaseReportPath: "",
        promoteTasksPath: "",
        promoteSlotDir: "",
        dryRun: true,
      }),
    ).toEqual(rustContracts.requests.distill_dry_run);

    expect(
      buildCapturePrunePayload({
        path: "/tmp/moa-captures.jsonl",
        maxAgeDays: "30",
        dropSecrets: true,
        checkEmails: false,
        dryRun: true,
      }),
    ).toEqual(rustContracts.requests.capture_prune);

    expect(
      buildIngestPayload({
        inputPathsRaw: "/tmp/consented-chat.jsonl",
        outDir: "staging/ingested",
        format: "auto",
        valPath: "/tmp/consented-val.jsonl",
        testPath: "",
        secretPolicy: "redact",
        redactEmails: false,
      }),
    ).toEqual(rustContracts.requests.ingest_dataset);

    expect(
      buildExportPlanPayload({
        baseModel: "Qwen/Qwen3-4B",
        adapterDir: "staging/job-succeeded/adapter",
        workDir: "staging/job-succeeded/export",
        quantType: "Q4_K_M",
      }),
    ).toEqual(rustContracts.requests.export_plan);
  });

  it("extracts numeric training loss series from worker logs", () => {
    expect(parseLossSeries(rustContracts.job_logs.worker_log_tail)).toEqual([0.891, 0.614, 0.412]);
    expect(parseLossSeries(["{'loss': 1.25, 'epoch': 1}", "no loss here", '"loss": 0.5'])).toEqual([
      1.25, 0.5,
    ]);
  });

  it("formats byte, MiB, signed delta, and timestamp values safely", () => {
    expect(formatBytes(2_684_354_560)).toBe("2.50 GiB");
    expect(formatBytes(524_288)).toBe("512.0 KiB");
    expect(formatBytes(null)).toBe("—");
    expect(formatMiB(36_225)).toBe("35.4 GiB");
    expect(formatMiB(512)).toBe("512 MiB");
    expect(formatSignedDelta(12.4, " pp")).toBe("+12.4 pp");
    expect(formatSignedDelta(-3.5)).toBe("-3.5");
    expect(formatUnixSecs(1_760_000_000)).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}Z$/);
    expect(formatUnixSecs(8_640_000_000_001)).toBe("—");
    expect(formatUnixSecs(0)).toBe("—");
  });

  it("supports Rust-accepted off secret_policy without scrubbing", () => {
    const offPayload = buildPreparePayload({
      capturePath: "/tmp/moa-captures.jsonl",
      outDir: "staging/dataset",
      mode: "open_traffic",
      tasksPath: "",
      holdoutTasksPath: "",
      secretPolicy: "off",
      recoverVerifiedDrafts: false,
    });
    expect(offPayload.secret_policy).toBe("off");
  });

  it("recommends hardware-aware profiles and detects customization", () => {
    expect(recommendProfile(null).profile).toBe("edge");
    expect(recommendProfile(rustContracts.check).profile).toBe("workstation");
    expect(
      recommendProfile({
        ...rustContracts.check,
        jetson_tegra: true,
      }).profile,
    ).toBe("edge");

    const macPreflight = {
      ...rustContracts.check,
      os: "macos",
      arch: "aarch64",
    };
    expect(isMlxHost(macPreflight)).toBe(true);
    expect(recommendProfile(macPreflight).profile).toBe("apple-silicon");
    expect(findProfile(DEFAULT_PROFILES, "apple-silicon").recipe).toBe("sft-lora");
    expect(formatWallDuration(5400)).toBe("1h 30m");
    expect(profileSummaryLine(findProfile(DEFAULT_PROFILES, "edge"))).toContain("Qwen3-4B");

    const edge = findProfile(DEFAULT_PROFILES, "edge");
    expect(
      isProfileCustomized(edge, {
        baseModel: edge.base_model,
        recipe: edge.recipe,
        secretPolicy: edge.secret_policy,
        recoverVerifiedDrafts: edge.recover_verified_drafts,
        minExamples: edge.min_examples,
        exportGguf: edge.export_gguf,
        maxWallSecs: edge.max_wall_secs,
      }),
    ).toBe(false);
    expect(
      isProfileCustomized(edge, {
        baseModel: "Qwen/Qwen3-8B",
        recipe: edge.recipe,
        secretPolicy: edge.secret_policy,
        recoverVerifiedDrafts: edge.recover_verified_drafts,
        minExamples: edge.min_examples,
        exportGguf: edge.export_gguf,
        maxWallSecs: edge.max_wall_secs,
      }),
    ).toBe(true);
  });
});
