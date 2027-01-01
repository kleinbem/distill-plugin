<script lang="ts">
  import { observationSummary, type PreflightReport, type StatusResponse } from "../lib/api";

  let {
    status,
    preflight,
    busyOp = null,
    onCopy,
    onSetupWorker,
  }: {
    status: StatusResponse | null;
    preflight: PreflightReport | null;
    busyOp?: string | null;
    onCopy: (label: string, text: string) => void;
    onSetupWorker?: () => void;
  } = $props();

  const needsObservation = $derived(
    status ? observationSummary(status.supervisor).needsGrant : false,
  );
  const missingDeps = $derived(preflight?.worker_deps.missing_deps ?? []);
  const needsWorkerDeps = $derived(
    preflight !== null && !preflight.worker_deps.ready_to_train,
  );
  const cpuOnlyHost = $derived(preflight !== null && preflight.gpus.length === 0);
  const pluginName = $derived(status?.plugin_name ?? "mesh-distill");
  const observationLine = "allow_inference_observation = true";
  const observationStanza = $derived(
    `[[plugin]]\nname = "${pluginName}"\n${observationLine}`,
  );
  const setupWorkerCmd = "mesh-distill setup-worker";
</script>

{#if needsObservation || needsWorkerDeps}
  <section class="checklist" aria-label="Setup checklist">
    <div class="checklist-hdr">
      <h3>Setup Checklist</h3>
      <span class="sub">Complete these items before starting local GPU training.</span>
    </div>

    <div class="items">
      {#if needsObservation}
        <div class="item">
          <div class="item-body">
            <strong>Enable idle-GPU inference observation</strong>
            <p>
              In <code>~/.mesh-llm/config.toml</code>, add or update
              <code>{observationLine}</code> under your existing <code>[[plugin]]</code> entry for
              <code>{pluginName}</code> (or add the full stanza below if none exists), then restart:
            </p>
            <pre class="snippet">{observationStanza}</pre>
          </div>
          <div class="btn-group">
            <button
              type="button"
              class="btn"
              onclick={() => onCopy("Observation setting", observationLine)}
            >
              Copy Line
            </button>
            <button
              type="button"
              class="btn"
              onclick={() => onCopy("Full TOML stanza", observationStanza)}
            >
              Copy Stanza
            </button>
          </div>
        </div>
      {/if}

      {#if needsWorkerDeps}
        <div class="item">
          <div class="item-body">
            <strong>
              {cpuOnlyHost
                ? "No local CUDA or Apple Silicon GPU detected (CPU-only workstation)"
                : "Install isolated Python training worker"}
            </strong>
            <p>
              {#if cpuOnlyHost}
                Capture inspection/pruning, dataset verification, live endpoint grading, Go/No-Go
                comparison, and slot promotion all work on CPU. Local LoRA/DPO training requires an
                NVIDIA CUDA or Apple Silicon GPU (missing packages:
                <code>{missingDeps.join(", ") || "training dependencies"}</code>).
              {:else}
                Missing packages: <code>{missingDeps.join(", ") || "training dependencies"}</code>.
                Bootstrap the managed worker venv with:
              {/if}
            </p>
            <pre class="snippet">{setupWorkerCmd}</pre>
          </div>
          <div class="btn-group">
            {#if onSetupWorker}
              <button
                type="button"
                class="btn primary"
                disabled={busyOp !== null}
                onclick={onSetupWorker}
              >
                {busyOp === "Setup worker" ? "Installing worker…" : "Run Setup Worker"}
              </button>
            {/if}
            <button
              type="button"
              class="btn"
              onclick={() => onCopy("Setup command", setupWorkerCmd)}
            >
              Copy Command
            </button>
          </div>
        </div>
      {/if}
    </div>
  </section>
{/if}

<style>
  .checklist {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-warn);
    border-radius: var(--md-radius-lg);
    display: grid;
    gap: 12px;
    padding: 14px 16px;
  }
  .checklist-hdr {
    align-items: baseline;
    display: flex;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .checklist-hdr h3 {
    color: var(--md-warn);
    font-size: 1rem;
    font-weight: 600;
    margin: 0;
  }
  .sub {
    color: var(--md-muted);
    font-size: 0.85rem;
  }
  .items {
    display: grid;
    gap: 12px;
  }
  .item {
    align-items: flex-start;
    border-top: 1px solid var(--md-border-soft);
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    justify-content: space-between;
    padding-top: 12px;
  }
  .item-body {
    display: grid;
    flex: 1;
    gap: 6px;
    min-width: 240px;
  }
  .item-body strong {
    font-size: 0.9rem;
  }
  .item-body p {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .snippet {
    background: var(--md-bg);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    font-size: 0.85rem;
    margin: 0;
    overflow-x: auto;
    padding: 10px 12px;
  }
  .btn-group {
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
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
</style>
