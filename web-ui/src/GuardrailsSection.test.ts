import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  MeshPluginUiHost,
  PluginWebUiConfigMutationRequest,
  PluginWebUiConfigSectionRaw,
} from "./host-contract";
import GuardrailsSection from "./GuardrailsSection.svelte";

const SECTION: PluginWebUiConfigSectionRaw = {
  id: "guardrails",
  title: "Distillation Guardrails",
  parent_tab: "integrations",
};

function makeHost(initialSettings: Record<string, unknown> = {}) {
  const requests: PluginWebUiConfigMutationRequest[] = [];
  const toasts: unknown[] = [];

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
      json: vi.fn(),
    },
    config: {
      visible: {
        plugin: "mesh-distill",
        settings: {
          preempt_on_inference: true,
          auto_resume_idle_secs: 60,
          max_temp_celsius: 80,
          ...initialSettings,
        },
      },
      requestMutation: vi.fn(async (req: PluginWebUiConfigMutationRequest) => {
        requests.push(req);
        return {
          plugin: "mesh-distill",
          settings: {
            ...initialSettings,
            ...(req.settings ?? {}),
          },
        };
      }),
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

  return { host, requests, toasts };
}

afterEach(() => {
  cleanup();
});

describe("GuardrailsSection", () => {
  it("sends PluginWebUiConfigMutationRequest with plugin and settings map", async () => {
    const { host, requests } = makeHost();
    render(GuardrailsSection, { props: { host, section: SECTION } });

    const maxTempInput = screen.getByLabelText(/Max GPU\/SoC temp/);
    expect(maxTempInput).toHaveValue(80);

    await fireEvent.input(maxTempInput, { target: { value: "85" } });
    const saveButtons = screen.getAllByRole("button", { name: "Save" });
    await fireEvent.click(saveButtons[1]!);

    await waitFor(() => {
      expect(requests).toEqual([
        {
          plugin: "mesh-distill",
          settings: { max_temp_celsius: 85 },
        },
      ]);
    });
  });

  it("toggles preempt_on_inference via settings payload", async () => {
    const { host, requests } = makeHost();
    render(GuardrailsSection, { props: { host, section: SECTION } });

    const checkbox = screen.getByLabelText(/Preempt active training immediately/);
    expect(checkbox).toBeChecked();

    await fireEvent.click(checkbox);

    await waitFor(() => {
      expect(requests).toEqual([
        {
          plugin: "mesh-distill",
          settings: { preempt_on_inference: false },
        },
      ]);
    });
  });

  it("preserves edits to another field while a save request is still in flight", async () => {
    let resolveMutation!: (value: { plugin: string; settings: Record<string, unknown> }) => void;
    const { host } = makeHost({ max_temp_celsius: 80, min_free_disk_gib: 10 });
    (host.config as { requestMutation: MeshPluginUiHost["config"]["requestMutation"] }).requestMutation =
      vi.fn(
        () =>
          new Promise<{ plugin: string; settings: Record<string, unknown> }>((resolve) => {
            resolveMutation = resolve;
          }),
      );

    render(GuardrailsSection, { props: { host, section: SECTION } });

    const maxTempInput = screen.getByLabelText(/Max GPU\/SoC temp/);
    const minDiskInput = screen.getByLabelText(/Min free disk headroom/);
    await fireEvent.input(maxTempInput, { target: { value: "85" } });
    const saveButtons = screen.getAllByRole("button", { name: "Save" });
    await fireEvent.click(saveButtons[1]!);

    // Edit disk headroom while max_temp_celsius mutation is still pending.
    await fireEvent.input(minDiskInput, { target: { value: "40" } });
    resolveMutation({
      plugin: "mesh-distill",
      settings: { max_temp_celsius: 85, min_free_disk_gib: 10 },
    });

    await waitFor(() => {
      expect(maxTempInput).toHaveValue(85);
    });
    expect(minDiskInput).toHaveValue(40);
  });

  it("toggles opt-in auto_distill_enabled and saves auto_distill_min_examples", async () => {
    const { host, requests } = makeHost();
    render(GuardrailsSection, { props: { host, section: SECTION } });

    const autoToggle = screen.getByLabelText(/Enable autonomous idle-GPU distillation/);
    expect(autoToggle).not.toBeChecked();
    await fireEvent.click(autoToggle);

    await waitFor(() => {
      expect(requests[0]).toEqual({
        plugin: "mesh-distill",
        settings: { auto_distill_enabled: true },
      });
    });

    const minInput = screen.getByLabelText(/Auto-distill min verified examples/);
    await fireEvent.input(minInput, { target: { value: "50" } });
    const saveButtons = screen.getAllByRole("button", { name: "Save" });
    await fireEvent.click(saveButtons[6]!);

    await waitFor(() => {
      expect(requests[1]).toEqual({
        plugin: "mesh-distill",
        settings: { auto_distill_min_examples: 50 },
      });
    });
  });
});
