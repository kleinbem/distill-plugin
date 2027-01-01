import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import rustContracts from "../tests/fixtures/rust-contracts.json";
import type { MeshPluginUiHost, PluginWebUiPageRaw } from "./host-contract";
import { DEFAULT_PROFILES, UI_MODE_STORAGE_KEY } from "./lib/profiles";
import DistillPage from "./DistillPage.svelte";
import LogsDistillContribution from "./components/LogsDistillContribution.svelte";

type ToolCallRecord = { readonly tool: string; readonly args: Record<string, unknown> };

function makeMockHost(overrides: {
  status?: unknown;
  check?: unknown;
  list_jobs?: unknown;
  job_logs?: unknown;
  slot_status?: unknown;
  capture_inspect?: unknown;
  capture_prune?: unknown;
  compare?: unknown;
  grade?: unknown;
  distill?: unknown;
  ingest_dataset?: unknown;
  verify_bundle?: unknown;
  export_plan?: unknown;
  discover_paths?: unknown;
  setup_worker?: unknown;
} = {}): { host: MeshPluginUiHost; calls: ToolCallRecord[]; toasts: unknown[] } {
  const calls: ToolCallRecord[] = [];
  const toasts: unknown[] = [];

  const responses: Record<string, unknown> = {
    status: overrides.status ?? rustContracts.status,
    check: overrides.check ?? rustContracts.check,
    list_jobs: overrides.list_jobs ?? rustContracts.list_jobs,
    job_logs: overrides.job_logs ?? rustContracts.job_logs,
    slot_status: overrides.slot_status ?? rustContracts.slot_status_active,
    capture_inspect: overrides.capture_inspect ?? rustContracts.capture_inspect,
    capture_prune: overrides.capture_prune ?? rustContracts.capture_prune,
    compare: overrides.compare ?? rustContracts.compare,
    grade: overrides.grade ?? rustContracts.grade,
    distill: overrides.distill ?? rustContracts.distill_dry_run,
    ingest_dataset: overrides.ingest_dataset ?? rustContracts.ingest_dataset,
    verify_bundle: overrides.verify_bundle ?? rustContracts.verify_bundle,
    export_plan: overrides.export_plan ?? rustContracts.export_plan,
    prepare: { train_sft_count: 42 },
    plan_job: rustContracts.list_jobs.jobs[0],
    run_job: rustContracts.list_jobs.jobs[1],
    cancel_job: { ...rustContracts.list_jobs.jobs[1], phase: "cancelled" },
    delete_job: rustContracts.delete_job,
    promote_job: { slot: rustContracts.slot_status_active },
    rollback: rustContracts.slot_status_active,
    list_profiles: { profiles: DEFAULT_PROFILES },
    discover_paths: overrides.discover_paths ?? {
      configured_capture_path: "/tmp/demo/moa-captures.jsonl",
      capture_paths: ["/tmp/demo/moa-captures.jsonl"],
      eval_report_paths: ["/tmp/demo/eval-base.json", "/tmp/demo/eval-tuned.json"],
      task_suite_paths: ["benchmarks/gate0/prompts/exec_tasks.jsonl"],
    },
    setup_worker: overrides.setup_worker ?? {
      backend: "cuda",
      venv_dir: "/tmp/demo/worker-venv",
      venv_python: "/tmp/demo/worker-venv/bin/python",
      installer: "uv",
      packages: ["torch", "peft"],
      commands: [["uv", "venv", "/tmp/demo/worker-venv"]],
    },
  };

  const host: MeshPluginUiHost = {
    plugin: { name: "mesh-distill" },
    page: { id: "jobs", label: "Distillation", route: "jobs" },
    appearance: {
      theme: "dark",
      accent: "blue",
      density: "normal",
      panelStyle: "soft",
      tokens: {
        background: "#0f1115",
        foreground: "#eef2f6",
        panel: "#141820",
        panelStrong: "#1c222d",
        border: "#2c3445",
        borderSoft: "#222936",
        accent: "#3b82f6",
        accentInk: "#ffffff",
        good: "#22c55e",
        warn: "#f59e0b",
        bad: "#ef4444",
        radius: "8px",
        radiusLarge: "12px",
      },
    },
    network: {
      fetchPlugin: vi.fn(),
      json: vi.fn(async (path: string, init?: RequestInit) => {
        const tool = path.replace(/^tools\//, "");
        const args = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {};
        calls.push({ tool, args });
        if (tool === "save_profile") {
          const saved: Record<string, unknown> = { ...args, builtin: false };
          const current = (responses.list_profiles as { profiles: Record<string, unknown>[] })
            .profiles;
          const next = [...current.filter((p) => p.id !== saved["id"]), saved];
          responses.list_profiles = { profiles: next };
          return { profile: saved, profiles: next };
        }
        if (tool === "delete_profile") {
          const current = (responses.list_profiles as { profiles: Record<string, unknown>[] })
            .profiles;
          const next = current.filter((p) => p.id !== args.id);
          responses.list_profiles = { profiles: next };
          return { deleted_id: args.id, reset_to_builtin: false, profiles: next };
        }
        if (!(tool in responses)) {
          throw new Error(`Unexpected tool: ${tool}`);
        }
        return responses[tool];
      }),
    },
    config: {
      visible: { plugin: "mesh-distill", settings: {} },
      requestMutation: vi.fn(),
    },
    navigation: {
      navigateTo: vi.fn(),
      openPluginPage: vi.fn(),
    },
    notifications: {
      show: vi.fn((toast) => {
        toasts.push(toast);
      }),
    },
    state: {
      getSnapshot: () => ({}),
      update: (patch) => patch,
      subscribe: () => () => undefined,
    },
  };

  return { host, calls, toasts };
}

const PAGE: PluginWebUiPageRaw = {
  id: "jobs",
  label: "Distillation",
  route: "jobs",
  host_header: false,
};

afterEach(() => {
  cleanup();
  window.localStorage.clear();
});

describe("DistillPage", () => {
  it("renders jobs, inspector sparkline, log filter, and bundle verification", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByText("NVIDIA GeForce RTX 4090")).toBeInTheDocument();
    });

    expect(screen.getByText("Idle GPU")).toBeInTheDocument();
    expect(screen.getByText("Worker Ready")).toBeInTheDocument();
    expect(screen.queryByText("Setup Checklist")).not.toBeInTheDocument();

    // Open inspector for running job -> sparkline + logs + filter
    await fireEvent.click(screen.getByRole("button", { name: "job-sft-running" }));
    await waitFor(() => {
      expect(screen.getByText(/Worker Loss \(3 pts\)/)).toBeInTheDocument();
    });
    expect(screen.getByText(/step 36\/120 loss=0\.4120/)).toBeInTheDocument();
    expect(screen.getByText(/eval server ready on 127\.0\.0\.1:19401/)).toBeInTheDocument();

    // Filter logs
    await fireEvent.input(screen.getByLabelText("Filter logs"), { target: { value: "step 24" } });
    expect(screen.getByText(/step 24\/120 loss=0\.6140/)).toBeInTheDocument();
    expect(screen.queryByText(/step 12\/120/)).not.toBeInTheDocument();

    // Switch to succeeded job and verify bundle integrity
    await fireEvent.click(screen.getByRole("button", { name: "job-succeeded" }));
    await fireEvent.click(screen.getByRole("button", { name: "Verify Bundle" }));
    await waitFor(() => {
      expect(screen.getByText("VERIFIED")).toBeInTheDocument();
    });
    expect(screen.getByText("Q4_K_M SHA-256 and GGUF header verified")).toBeInTheDocument();
    expect(
      calls.some((c) => c.tool === "verify_bundle" && c.args.path === "staging/job-succeeded"),
    ).toBe(true);
  });

  it("supports two-click delete confirmation, smart Promote drawer, and inline feedback banner", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "job-planned" })).toBeInTheDocument();
    });

    // Clicking Promote on a succeeded job without post_train.promote opens the report form.
    await fireEvent.click(screen.getByRole("button", { name: "Promote" }));
    await waitFor(() => {
      expect(screen.getByText("Promote Job with Go/No-Go Reports")).toBeInTheDocument();
    });
    expect(calls.some((c) => c.tool === "promote_job")).toBe(false);

    // Non-running jobs expose Delete -> Confirm Delete (running_sft has no Delete button).
    const deleteButtons = screen.getAllByRole("button", { name: "Delete" });
    expect(deleteButtons).toHaveLength(2);
    await fireEvent.click(deleteButtons[0]!);
    await fireEvent.click(screen.getByRole("button", { name: "Confirm Delete" }));

    await waitFor(() => {
      expect(calls.some((c) => c.tool === "delete_job" && c.args.job_id === "job-planned")).toBe(
        true,
      );
    });
    expect(screen.getByText("Job deleted")).toBeInTheDocument();
  });

  it("shows SetupChecklist when observation is not_granted or worker deps are missing", async () => {
    const missingCheck = {
      ...rustContracts.check,
      worker_deps: {
        ...rustContracts.check.worker_deps,
        ready_to_train: false,
        missing_deps: ["torch", "peft"],
      },
    };
    const { host } = makeMockHost({
      status: rustContracts.status_not_granted,
      check: missingCheck,
    });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByText("Setup Checklist")).toBeInTheDocument();
    });
    expect(screen.getByText("Observation Off")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy Line" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy Stanza" })).toBeInTheDocument();
    expect(screen.getByText("mesh-distill setup-worker")).toBeInTheDocument();
  });

  it("defaults to Simple mode with slot summary strip and Quick Distill profile picker", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByText("NVIDIA GeForce RTX 4090")).toBeInTheDocument();
    });

    // Simple mode hides Evaluate & Gate and Model Slot tabs and shows compact Promoted Slot strip.
    expect(screen.queryByRole("button", { name: /Evaluate & Gate/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Model Slot" })).not.toBeInTheDocument();
    expect(screen.getByText("qwen3-4b-moa-Q4_K_M.gguf")).toBeInTheDocument();

    // Quick Distill shows hardware-recommended Workstation profile for the 24 GiB RTX 4090 fixture.
    await fireEvent.click(screen.getByRole("button", { name: "Quick Distill" }));
    const workstationRadio = screen.getByRole("radio", { name: /Workstation \/ 16\+ GB GPU/ });
    expect(workstationRadio).toHaveAttribute("aria-checked", "true");
    expect(within(workstationRadio).getByText("Recommended")).toBeInTheDocument();

    // Low-level parameters are tucked behind Customize parameters in Simple mode.
    const quickDistill = screen.getByRole("region", { name: "One-shot distillation wizard" });
    expect(within(quickDistill).queryByLabelText("Base model")).not.toBeInTheDocument();
    await fireEvent.click(within(quickDistill).getByRole("button", { name: "Customize parameters" }));
    expect(within(quickDistill).getByLabelText("Base model")).toBeInTheDocument();

    // Selecting Edge profile updates wall time and sends profile: "edge" on dry-run.
    await fireEvent.click(screen.getByRole("radio", { name: /Edge \/ 8 GB GPU/ }));
    await fireEvent.input(screen.getByLabelText(/Capture JSONL paths/), {
      target: { value: "/tmp/moa-captures.jsonl" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Dry-Run Yield Preview" }));
    await waitFor(() => {
      expect(
        calls.some(
          (c) =>
            c.tool === "distill" &&
            c.args.profile === "edge" &&
            c.args.max_wall_secs === 3600 &&
            c.args.dry_run === true,
        ),
      ).toBe(true);
    });
  });

  it("recommends Apple Silicon (MLX) on macOS arm64 and supports sft-dpo-lora without blocking", async () => {
    const { host } = makeMockHost({
      check: {
        ...rustContracts.check,
        os: "macos",
        arch: "aarch64",
      },
    });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Quick Distill" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Quick Distill" }));

    const appleRadio = screen.getByRole("radio", { name: /Apple Silicon \(MLX\)/ });
    expect(appleRadio).toHaveAttribute("aria-checked", "true");

    await fireEvent.click(screen.getByRole("radio", { name: /Edge \/ 8 GB GPU/ }));
    expect(screen.queryByText(/Apple Silicon MLX currently supports/)).not.toBeInTheDocument();
  });

  it("saves and deletes custom hardware profiles via save_profile and delete_profile", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Quick Distill" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Quick Distill" }));
    // Built-in profiles can be edited directly without modifying form fields first.
    expect(
      screen.getByRole("button", { name: 'Edit "Workstation / 16+ GB GPU"' }),
    ).toBeInTheDocument();
    await fireEvent.click(screen.getByRole("button", { name: /Save as New Profile/ }));

    await fireEvent.input(screen.getByLabelText(/Profile ID/), {
      target: { value: "rtx4090-8b" },
    });
    await fireEvent.input(screen.getByLabelText("Display name"), {
      target: { value: "RTX 4090 8B Nightly" },
    });
    await fireEvent.input(screen.getByLabelText("Max sequence length"), {
      target: { value: "4096" },
    });
    await fireEvent.input(screen.getByLabelText("LoRA rank (r)"), {
      target: { value: "32" },
    });
    await fireEvent.input(screen.getByLabelText("GGUF quant type"), {
      target: { value: "Q5_K_M" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Save Profile" }));

    await waitFor(() => {
      expect(screen.getByRole("radio", { name: /RTX 4090 8B Nightly/ })).toHaveAttribute(
        "aria-checked",
        "true",
      );
    });
    expect(
      calls.some(
        (c) =>
          c.tool === "save_profile" &&
          c.args.id === "rtx4090-8b" &&
          c.args.max_seq_len === 4096 &&
          c.args.lora_r === 32 &&
          c.args.quant_type === "Q5_K_M",
      ),
    ).toBe(true);

    // Two-click delete custom profile
    await fireEvent.click(screen.getByRole("button", { name: "Delete Profile" }));
    await fireEvent.click(screen.getByRole("button", { name: "Confirm Delete" }));
    await waitFor(() => {
      expect(calls.some((c) => c.tool === "delete_profile" && c.args.id === "rtx4090-8b")).toBe(
        true,
      );
    });
    expect(screen.queryByRole("radio", { name: /RTX 4090 8B Nightly/ })).not.toBeInTheDocument();
  });

  it("runs Go/No-Go comparison and live endpoint grading on Evaluate & Gate tab", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Evaluate & Gate/ })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: /Evaluate & Gate/ }));

    await fireEvent.input(screen.getByLabelText("Base report JSON path"), {
      target: { value: "staging/eval-base.json" },
    });
    await fireEvent.input(screen.getByLabelText("Tuned report JSON path"), {
      target: { value: "staging/eval-tuned.json" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Compare Reports" }));

    await waitFor(() => {
      expect(screen.getByText("GO")).toBeInTheDocument();
    });
    expect(screen.getByText("+22.5 pp")).toBeInTheDocument();
    expect(screen.getByText(/11W · 8T · 1L/)).toBeInTheDocument();
    expect(screen.getByText("SKIPPED")).toBeInTheDocument();

    // Live grade
    await fireEvent.input(screen.getByLabelText("Model ID"), {
      target: { value: "Qwen3-4B" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Run Live Grade" }));
    await waitFor(() => {
      expect(screen.getByText("Live Grade Summary")).toBeInTheDocument();
    });
    expect(screen.getByText("17/20 (85.0%)")).toBeInTheDocument();
    expect(calls.some((c) => c.tool === "grade" && c.args.model === "Qwen3-4B")).toBe(true);
  });

  it("runs one-shot distill dry-run, capture prune preview, and dataset ingest on Distill & Data tab", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Distill & Data/ })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: /Distill & Data/ }));

    // One-shot distill dry-run
    await fireEvent.input(screen.getByLabelText(/Capture JSONL paths/), {
      target: { value: "/tmp/moa-captures.jsonl" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Dry-Run Yield Preview" }));
    await waitFor(() => {
      expect(screen.getByText("dry_run_ready")).toBeInTheDocument();
    });
    expect(screen.getByText("62 / min 10")).toBeInTheDocument();
    expect(calls.some((c) => c.tool === "distill" && c.args.dry_run === true)).toBe(true);

    // Capture Hygiene subtab
    await fireEvent.click(screen.getByRole("tab", { name: "Capture Hygiene" }));
    const hygieneSection = screen.getByRole("region", {
      name: "Capture inspection and retention pruning",
    });
    await fireEvent.input(within(hygieneSection).getByLabelText("Capture JSONL path"), {
      target: { value: "/tmp/moa-captures.jsonl" },
    });
    await fireEvent.click(within(hygieneSection).getByRole("button", { name: "Preview Prune (Dry-Run)" }));
    await waitFor(() => {
      expect(screen.getByText("140 → 125")).toBeInTheDocument();
    });
    expect(calls.some((c) => c.tool === "capture_prune" && c.args.dry_run === true)).toBe(true);

    // Dataset Ingest subtab
    await fireEvent.click(screen.getByRole("tab", { name: "Dataset Ingest" }));
    await fireEvent.input(screen.getByLabelText(/Input JSONL paths/), {
      target: { value: "/tmp/consented-chat.jsonl" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Ingest Dataset" }));
    await waitFor(() => {
      expect(screen.getByText("128 / 16")).toBeInTheDocument();
    });
    expect(calls.some((c) => c.tool === "ingest_dataset")).toBe(true);
  });

  it("renders PromotedSlotStatus, rollback, and Export Plan preview on Model Slot tab", async () => {
    const { host, calls } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Model Slot" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Model Slot" }));

    expect(
      screen.getByText("/var/lib/mesh-distill/slot/qwen3-4b-moa-Q4_K_M.gguf"),
    ).toBeInTheDocument();
    expect(screen.getByText("2.50 GiB")).toBeInTheDocument();
    expect(screen.getByText("Verified")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Preview Export Plan" }));
    await waitFor(() => {
      expect(
        screen.getByText("staging/job-succeeded/export/gguf/Qwen3-4B-MoA-Distill-Q4_K_M.gguf"),
      ).toBeInTheDocument();
    });
    expect(calls.some((c) => c.tool === "export_plan")).toBe(true);
  });

  it("does not let 3-second polling abort a slow initial preflight check", async () => {
    vi.useFakeTimers();
    try {
      let resolveCheck!: (value: unknown) => void;
      const checkPromise = new Promise((resolve) => {
        resolveCheck = resolve;
      });
      const { host } = makeMockHost();
      const origJson = host.network.json;
      let checkAborted = false;
      (host.network as { json: MeshPluginUiHost["network"]["json"] }).json = vi.fn(
        async (path: string, init?: RequestInit) => {
          if (path === "tools/check") {
            init?.signal?.addEventListener("abort", () => {
              checkAborted = true;
            });
            return checkPromise;
          }
          return origJson(path, init);
        },
      );

      render(DistillPage, { props: { host, page: PAGE } });
      await vi.advanceTimersByTimeAsync(6500);
      expect(checkAborted).toBe(false);

      resolveCheck(rustContracts.check);
      await waitFor(() => {
        expect(screen.getByText("NVIDIA GeForce RTX 4090")).toBeInTheDocument();
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it("runs one-click setup_worker from SetupChecklist and refreshes preflight", async () => {
    const missingCheck = {
      ...rustContracts.check,
      worker_deps: {
        ...rustContracts.check.worker_deps,
        ready_to_train: false,
        missing_deps: ["torch", "peft"],
      },
    };
    const { host, calls } = makeMockHost({ check: missingCheck });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Run Setup Worker" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Run Setup Worker" }));

    await waitFor(() => {
      expect(
        calls.some(
          (c) =>
            c.tool === "setup_worker" &&
            c.args.backend === "auto" &&
            c.args.dry_run === false,
        ),
      ).toBe(true);
    });
    expect(screen.getByText("Worker environment ready")).toBeInTheDocument();
    expect(calls.filter((c) => c.tool === "check").length).toBeGreaterThanOrEqual(2);
  });

  it("fills capture, task suite, and eval report paths from discover_paths chips", async () => {
    const { host } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Quick Distill" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Quick Distill" }));

    const quickDistill = screen.getByRole("region", { name: "One-shot distillation wizard" });
    await fireEvent.click(within(quickDistill).getByRole("button", { name: "moa-captures.jsonl" }));
    expect(within(quickDistill).getByLabelText(/Capture JSONL paths/)).toHaveValue(
      "/tmp/demo/moa-captures.jsonl",
    );

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await fireEvent.click(screen.getByRole("button", { name: /Evaluate & Gate/ }));
    await fireEvent.click(
      screen.getByRole("button", { name: "Use eval-base.json as base report" }),
    );
    await fireEvent.click(
      screen.getByRole("button", { name: "Use eval-tuned.json as tuned report" }),
    );
    expect(screen.getByLabelText("Base report JSON path")).toHaveValue("/tmp/demo/eval-base.json");
    expect(screen.getByLabelText("Tuned report JSON path")).toHaveValue(
      "/tmp/demo/eval-tuned.json",
    );
  });

  it("tolerates one transient periodic poll error silently and clears after recovery", async () => {
    vi.useFakeTimers();
    try {
      const { host } = makeMockHost();
      const origJson = host.network.json;
      let failPolls = false;
      (host.network as { json: MeshPluginUiHost["network"]["json"] }).json = vi.fn(
        async (path: string, init?: RequestInit) => {
          if (failPolls && path === "tools/status") {
            throw new Error("Failed to fetch");
          }
          return origJson(path, init);
        },
      );

      render(DistillPage, { props: { host, page: PAGE } });
      await waitFor(() => {
        expect(screen.getByText("NVIDIA GeForce RTX 4090")).toBeInTheDocument();
      });

      // 1st periodic failure is silently tolerated.
      failPolls = true;
      await vi.advanceTimersByTimeAsync(3100);
      expect(screen.queryByText("Connection interrupted")).not.toBeInTheDocument();
      expect(screen.queryByText("Refresh failed")).not.toBeInTheDocument();

      // 2nd consecutive periodic failure surfaces a soft warning banner.
      await vi.advanceTimersByTimeAsync(3100);
      await waitFor(() => {
        expect(screen.getByText("Connection interrupted")).toBeInTheDocument();
      });

      // Next successful poll clears the warning banner automatically.
      failPolls = false;
      await vi.advanceTimersByTimeAsync(3100);
      await waitFor(() => {
        expect(screen.queryByText("Connection interrupted")).not.toBeInTheDocument();
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it("syncs Simple/Advanced view mode across browser tabs via storage events", async () => {
    const { host } = makeMockHost();
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Quick Distill" })).toBeInTheDocument();
    });
    expect(screen.queryByRole("button", { name: "Model Slot" })).not.toBeInTheDocument();

    window.dispatchEvent(
      new StorageEvent("storage", {
        key: UI_MODE_STORAGE_KEY,
        newValue: "advanced",
      }),
    );
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Model Slot" })).toBeInTheDocument();
    });

    window.dispatchEvent(
      new StorageEvent("storage", {
        key: UI_MODE_STORAGE_KEY,
        newValue: "simple",
      }),
    );
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Model Slot" })).not.toBeInTheDocument();
    });
  });

  it("renders redacted sample capture previews when inspecting a capture file", async () => {
    const { host } = makeMockHost({
      capture_inspect: {
        ...rustContracts.capture_inspect,
        sample_preview: [
          {
            line_number: 1,
            prompt_preview: "SELECT count(*) FROM hosts WHERE status='active'",
            response_preview: "{\"sql\":\"SELECT count(*) FROM hosts\"}",
            synthesized: true,
            draft_count: 3,
            has_secret: false,
            ts_unix_secs: 1759999000,
          },
          {
            line_number: 2,
            prompt_preview: "Use token [REDACTED_SECRET] to authenticate",
            response_preview: "Refused credential echo",
            synthesized: true,
            draft_count: 2,
            has_secret: true,
            ts_unix_secs: 1759999050,
          },
        ],
      },
    });
    render(DistillPage, { props: { host, page: PAGE } });

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await fireEvent.click(screen.getByRole("button", { name: /Distill & Data/ }));
    await fireEvent.click(screen.getByRole("tab", { name: "Capture Hygiene" }));

    const hygieneSection = screen.getByRole("region", {
      name: "Capture inspection and retention pruning",
    });
    await fireEvent.input(within(hygieneSection).getByLabelText("Capture JSONL path"), {
      target: { value: "/tmp/demo/moa-captures.jsonl" },
    });
    await fireEvent.click(within(hygieneSection).getByRole("button", { name: "Inspect File" }));

    await waitFor(() => {
      expect(screen.getByText("Sample Captured Turns (Redacted)")).toBeInTheDocument();
    });
    expect(screen.getByText(/WHERE status='active'/)).toBeInTheDocument();
    expect(screen.getByText("Secret redacted")).toBeInTheDocument();
  });

  it("renders LogsDistillContribution chip and navigates to Distillation page", async () => {
    const { host } = makeMockHost();
    render(LogsDistillContribution, {
      props: {
        host,
        subject: { slot: "logs_request", requestId: "req-42", exchangeId: "ex-9" },
      },
    });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Training job-sft-running" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Training job-sft-running" }));
    expect(host.navigation.openPluginPage).toHaveBeenCalledWith("jobs");
  });

  it("renders filterable task-by-task Base vs Tuned diff table on Evaluate & Gate tab", async () => {
    const { host } = makeMockHost({
      compare: {
        ...rustContracts.compare,
        task_diffs: [
          {
            task_id: "sql-01",
            split: "eval",
            slice: "sql",
            base_score: 40,
            tuned_score: 100,
            score_delta: 60,
            base_reasoning: 0,
            tuned_reasoning: 60,
            base_strict_pass: false,
            tuned_strict_pass: true,
            outcome: "win",
            base_reasons: ["wrong WHERE clause"],
            tuned_reasons: [],
          },
          {
            task_id: "jq-04",
            split: "eval",
            slice: "jq",
            base_score: 100,
            tuned_score: 60,
            score_delta: -40,
            base_reasoning: 60,
            tuned_reasoning: 20,
            base_strict_pass: true,
            tuned_strict_pass: false,
            outcome: "loss",
            base_reasons: [],
            tuned_reasons: ["missing null guard"],
          },
        ],
      },
    });
    render(DistillPage, { props: { host, page: PAGE } });

    await fireEvent.click(screen.getByRole("button", { name: "Advanced" }));
    await fireEvent.click(screen.getByRole("button", { name: /Evaluate & Gate/ }));
    await fireEvent.input(screen.getByLabelText("Base report JSON path"), {
      target: { value: "staging/eval-base.json" },
    });
    await fireEvent.input(screen.getByLabelText("Tuned report JSON path"), {
      target: { value: "staging/eval-tuned.json" },
    });
    await fireEvent.click(screen.getByRole("button", { name: "Compare Reports" }));

    await waitFor(() => {
      expect(screen.getByText("Task-by-Task Base vs. Tuned Diff")).toBeInTheDocument();
    });
    expect(screen.getByText("sql-01")).toBeInTheDocument();
    expect(screen.getByText("jq-04")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Regressed (1)" }));
    expect(screen.getByText("jq-04")).toBeInTheDocument();
    expect(screen.queryByText("sql-01")).not.toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Improved (1)" }));
    expect(screen.getByText("sql-01")).toBeInTheDocument();
    expect(screen.queryByText("jq-04")).not.toBeInTheDocument();
  });

  it("explains CPU-only capabilities in SetupChecklist when no CUDA/Apple GPU is detected", async () => {
    const cpuCheck = {
      ...rustContracts.check,
      gpus: [],
      worker_deps: {
        ...rustContracts.check.worker_deps,
        ready_to_train: false,
        missing_deps: ["torch", "peft"],
      },
    };
    const { host } = makeMockHost({ check: cpuCheck });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(
        screen.getByText("No local CUDA or Apple Silicon GPU detected (CPU-only workstation)"),
      ).toBeInTheDocument();
    });
    expect(screen.getByText(/all work on CPU/)).toBeInTheDocument();
  });

  it("renders unified memory label without redundant VRAM for Jetson Orin Nano GPUs", async () => {
    const jetsonCheck = {
      ...rustContracts.check,
      arch: "aarch64",
      jetson_tegra: true,
      mem_total_mib: 7414,
      mem_available_mib: 844,
      board_power_mw: 8500,
      max_temp_celsius: 46,
      gpus: [
        {
          name: "Orin (nvgpu)",
          vram_total_mib: 7414,
          vram_free_mib: 844,
          unified_memory: true,
        },
      ],
    };
    const { host } = makeMockHost({ check: jetsonCheck });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByText("Orin (nvgpu)")).toBeInTheDocument();
    });
    expect(screen.getByText("Unified")).toBeInTheDocument();
    expect(screen.getByText(/Unified Mem: 844 MiB free/)).toBeInTheDocument();
    expect(screen.getByText(/8\.5 W/)).toBeInTheDocument();
    expect(screen.queryByText(/VRAM:/)).not.toBeInTheDocument();
  });

  it("exposes all profile parameters directly inside Edit Profile in Simple mode", async () => {
    const { host, calls } = makeMockHost({});
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Quick Distill" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Quick Distill" }));
    await fireEvent.click(
      screen.getByRole("button", { name: /Edit "Workstation \/ 16\+ GB GPU"/ }),
    );

    const editor = screen.getByLabelText("Save hardware profile");
    expect(editor).toBeInTheDocument();
    const baseModelInput = within(editor).getByLabelText("Base model");
    await fireEvent.input(baseModelInput, { target: { value: "Qwen/Qwen3-8B" } });
    await fireEvent.click(screen.getByRole("button", { name: "Save Profile" }));

    await waitFor(() => {
      expect(
        calls.some(
          (c) =>
            c.tool === "save_profile" &&
            c.args.id === "workstation" &&
            c.args.base_model === "Qwen/Qwen3-8B",
        ),
      ).toBe(true);
    });
  });

  it("filters jobs by phase chips and search box and jumps from JobInspector to Evaluate & Gate", async () => {
    const baseJob = rustContracts.list_jobs.jobs[0];
    if (!baseJob) throw new Error("missing fixture job");
    const extraJobs = [
      ...rustContracts.list_jobs.jobs,
      {
        ...baseJob,
        id: "job-done-01",
        phase: "succeeded",
        last_detail: "completed cleanly",
        spec: {
          ...baseJob.spec,
          output_dir: "/tmp/run-done",
        },
      },
    ];
    const { host } = makeMockHost({
      list_jobs: { jobs: extraJobs },
      discover_paths: {
        capture_paths: [],
        eval_report_paths: ["/tmp/reports/eval-base.json", "/tmp/reports/eval-tuned.json"],
        task_suite_paths: [],
      },
    });
    render(DistillPage, { props: { host, page: PAGE } });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Succeeded (2)" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Succeeded (2)" }));
    expect(screen.getByRole("button", { name: "job-done-01" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "job-sft-running" })).not.toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "job-done-01" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Evaluate in Gate" })).toBeInTheDocument();
    });
    await fireEvent.click(screen.getByRole("button", { name: "Evaluate in Gate" }));

    await waitFor(() => {
      expect(screen.getByLabelText("Base report JSON path")).toHaveValue(
        "/tmp/reports/eval-base.json",
      );
      expect(screen.getByLabelText("Tuned report JSON path")).toHaveValue(
        "/tmp/reports/eval-tuned.json",
      );
    });
  });
});
