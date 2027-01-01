<script lang="ts">
  import {
    formatMiB,
    observationSummary,
    type PreflightReport,
    type StatusResponse,
  } from "../lib/api";

  let {
    status,
    preflight,
  }: {
    status: StatusResponse | null;
    preflight: PreflightReport | null;
  } = $props();

  const obs = $derived(status ? observationSummary(status.supervisor) : null);
  const primaryGpu = $derived(preflight?.gpus?.[0] ?? null);
  const quantizerLabel = $derived.by(() => {
    if (!preflight) return null;
    if (preflight.skippy_quantize_found) return "skippy-quantize";
    if (preflight.llama_quantize_found) return "llama-quantize";
    return "no quantizer";
  });
</script>

<section class="stats" aria-label="System overview">
  <div class="stat">
    <span class="k">Supervisor</span>
    <span class="v">
      {#if obs}
        <span class="pill {obs.tone}">{obs.pillLabel}</span>
      {:else}
        —
      {/if}
    </span>
    <span class="hint">
      {#if status}
        Preemptions: {status.supervisor.preemptions_total}
        · Active inferences: {status.supervisor.active_inference_count}
        {#if status.supervisor.active_job_id}
          · Job: <code>{status.supervisor.active_job_id}</code>
        {/if}
        {#if status.supervisor.auto_distill_enabled}
          · Auto-Distill on
          {#if status.supervisor.auto_distill_last_status}
            ({status.supervisor.auto_distill_last_status})
          {/if}
        {/if}
      {:else}
        Waiting for supervisor status…
      {/if}
    </span>
  </div>

  <div class="stat">
    <span class="k">Compute &amp; Storage</span>
    <span class="v">
      {#if primaryGpu}
        {primaryGpu.name}
        {#if primaryGpu.unified_memory}
          <span class="pill">Unified</span>
        {/if}
      {:else if preflight}
        {preflight.os}/{preflight.arch}
      {:else}
        —
      {/if}
    </span>
    <span class="hint">
      {#if preflight}
        {#if primaryGpu?.unified_memory}
          Unified Mem: {formatMiB(preflight.mem_available_mib)} free
        {:else}
          RAM: {formatMiB(preflight.mem_available_mib)} free
          {#if primaryGpu?.vram_free_mib != null}
            · VRAM: {formatMiB(primaryGpu.vram_free_mib)} free
          {/if}
        {/if}
        {#if preflight.free_disk_mib != null}
          · Disk: {formatMiB(preflight.free_disk_mib)} free
        {/if}
        {#if preflight.max_temp_celsius != null}
          · {preflight.max_temp_celsius}°C
        {/if}
        {#if preflight.board_power_mw != null}
          · {(preflight.board_power_mw / 1000).toFixed(1)} W
        {/if}
      {:else}
        Probing host hardware…
      {/if}
    </span>
  </div>

  <div class="stat">
    <span class="k">Toolchain &amp; Worker</span>
    <span class="v">
      {#if preflight}
        <span class="pill {preflight.worker_deps.ready_to_train ? 'good' : 'warn'}">
          {preflight.worker_deps.ready_to_train ? "Worker Ready" : "Missing Deps"}
        </span>
      {:else}
        —
      {/if}
    </span>
    <span class="hint">
      {#if preflight}
        {#if preflight.worker_deps.missing_deps.length > 0}
          Missing {preflight.worker_deps.missing_deps.length} Python packages
        {:else if preflight.worker_deps.torch_version}
          PyTorch {preflight.worker_deps.torch_version}
        {:else if preflight.mlx_lm_found}
          MLX backend
        {:else}
          Worker configured
        {/if}
        {#if quantizerLabel}
          · {quantizerLabel}
        {/if}
      {:else}
        Checking worker environment…
      {/if}
    </span>
  </div>
</section>

<style>
  .stats {
    display: grid;
    gap: 12px;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  }
  .stat {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    display: grid;
    gap: 8px;
    padding: 14px 16px;
  }
  .k {
    color: var(--md-muted);
    font-size: 0.78rem;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .v {
    font-size: 1rem;
    font-weight: 600;
  }
  .hint {
    color: var(--md-muted);
    font-size: 0.85rem;
    line-height: 1.4;
  }
  code {
    color: var(--md-fg);
    font-size: 0.85rem;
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
  .pill.bad {
    border-color: var(--md-bad);
    color: var(--md-bad);
  }
</style>
