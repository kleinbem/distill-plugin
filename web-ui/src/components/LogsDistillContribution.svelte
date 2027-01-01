<script lang="ts">
  import { onMount } from "svelte";
  import type {
    MeshPluginUiContributionSubject,
    MeshPluginUiHost,
  } from "../host-contract";
  import { callTool, type StatusResponse } from "../lib/api";
  import { themeStyleVars } from "../lib/theme";

  let {
    host,
    subject,
  }: {
    host: MeshPluginUiHost;
    subject: MeshPluginUiContributionSubject;
  } = $props();

  let status = $state.raw<StatusResponse | null>(null);

  const badge = $derived.by((): { readonly label: string; readonly tone: "good" | "warn" | "neutral" } => {
    const sup = status?.supervisor;
    if (!sup) return { label: "Distillation", tone: "neutral" };
    if (sup.active_job_id) return { label: `Training ${sup.active_job_id}`, tone: "warn" };
    if (sup.idle_gpu) return { label: "Distill · Idle GPU", tone: "good" };
    return { label: `Distill · ${sup.active_inference_count} active`, tone: "neutral" };
  });

  const tooltip = $derived(
    subject.slot === "logs_request"
      ? `Open Distillation console (request ${subject.requestId})`
      : "Open Distillation console",
  );

  onMount(() => {
    const controller = new AbortController();
    void callTool<StatusResponse>(host, "status", {}, controller.signal)
      .then((res) => {
        if (!controller.signal.aborted) status = res;
      })
      .catch(() => {
        // Non-fatal: keep compact fallback label.
      });
    return () => controller.abort();
  });
</script>

<span class="contrib" style={themeStyleVars(host.appearance)}>
  <button
    type="button"
    class={["pill-btn", badge.tone]}
    title={tooltip}
    onclick={() => host.navigation.openPluginPage("jobs")}
  >
    {badge.label}
  </button>
</span>

<style>
  .contrib {
    display: inline-flex;
    align-items: center;
  }
  .pill-btn {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
    font-weight: 600;
    padding: 2px 10px;
    white-space: nowrap;
  }
  .pill-btn.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .pill-btn.warn {
    border-color: var(--md-warn);
    color: var(--md-warn);
  }
  .pill-btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
</style>
