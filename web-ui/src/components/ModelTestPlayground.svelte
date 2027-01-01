<script lang="ts">
  import {
    buildTestEndpointPayload,
    type ChatProbeResult,
    type PromotedSlotStatus,
    type TestEndpointOpPayload,
  } from "../lib/api";
  import { basenameOf } from "../lib/profiles";

  const PRESET_PROMPTS: readonly { readonly label: string; readonly prompt: string }[] = [
    {
      label: "JSON Check",
      prompt: 'Return a valid JSON object {"status": "ok", "checks": [1, 2, 3]} and nothing else.',
    },
    {
      label: "SQL Query",
      prompt:
        "Write a read-only SQLite SELECT query to return the top 5 customers by total order_amount from orders(customer_id, order_amount).",
    },
    {
      label: "Reasoning Sanity",
      prompt:
        "A server processes 12 requests/sec and pauses for 5 seconds every minute. How many requests does it complete in 1 minute? Show brief reasoning and final integer.",
    },
  ];

  let {
    slot,
    busyOp,
    probeResult,
    onTestEndpoint,
  }: {
    slot: PromotedSlotStatus | null;
    busyOp: string | null;
    probeResult: ChatProbeResult | null;
    onTestEndpoint: (payload: TestEndpointOpPayload) => void;
  } = $props();

  const defaultModelName = $derived.by(() => {
    const active = slot?.active_gguf;
    if (!active) return "Qwen3-4B-Q4_K_M";
    return basenameOf(active).replace(/\.gguf$/i, "") || "promoted";
  });

  let baseUrl = $state("http://127.0.0.1:9337/v1");
  let model = $derived(defaultModelName);
  let prompt = $state(PRESET_PROMPTS[0]?.prompt ?? "");
  let maxTokens = $state<number | string>(256);

  const normalizedMaxTokens = $derived(String(maxTokens ?? "").trim());
  const maxTokensValid = $derived.by(() => {
    if (normalizedMaxTokens.length === 0) return true;
    const n = Number(normalizedMaxTokens);
    return Number.isInteger(n) && n >= 1 && n <= 1024;
  });

  const canSend = $derived(
    busyOp === null &&
      baseUrl.trim().length > 0 &&
      model.trim().length > 0 &&
      prompt.trim().length > 0 &&
      maxTokensValid,
  );

  function handleSend(): void {
    onTestEndpoint(
      buildTestEndpointPayload({
        baseUrl,
        model,
        prompt,
        maxTokens: normalizedMaxTokens,
      }),
    );
  }
</script>

<section class="panel" aria-label="Test promoted model playground">
  <h3>Quick Smoke-Test Playground</h3>
  <p class="muted">
    Send a single bounded prompt to your local OpenAI-compatible <code>/v1</code> endpoint to
    sanity-check the active promoted model without leaving the console.
  </p>

  <div class="chip-bar" aria-label="Preset smoke-test prompts">
    <span class="chip-label">Presets:</span>
    {#each PRESET_PROMPTS as preset (preset.label)}
      <button type="button" class="chip" onclick={() => (prompt = preset.prompt)}>
        {preset.label}
      </button>
    {/each}
  </div>

  <div class="field-row">
    <label>
      Endpoint base URL
      <input type="url" bind:value={baseUrl} placeholder="http://127.0.0.1:9337/v1" />
    </label>
    <label>
      Model to test
      <input bind:value={model} placeholder="Qwen3-4B-Q4_K_M" />
    </label>
    <label>
      Max tokens (1–1024)
      <input type="number" min="1" max="1024" bind:value={maxTokens} />
    </label>
  </div>

  <label>
    Test prompt
    <textarea rows="3" bind:value={prompt} placeholder="Enter a prompt to test the model…"></textarea>
  </label>

  <div class="row-actions">
    <button type="button" class="btn primary" disabled={!canSend} onclick={handleSend}>
      {busyOp === "Test endpoint" ? "Testing…" : "Send Test Prompt"}
    </button>
  </div>

  {#if probeResult}
    <div class="reply-box" aria-label="Model test response">
      <div class="reply-meta">
        <strong>{probeResult.model}</strong>
        <span class="pill">{probeResult.latency_ms.toFixed(1)} ms</span>
        {#if probeResult.prompt_tokens !== null && probeResult.prompt_tokens !== undefined}
          <span class="pill">
            {probeResult.prompt_tokens}→{probeResult.completion_tokens ?? "?"} tok
          </span>
        {/if}
      </div>
      <pre class="reply-text">{probeResult.reply}</pre>
    </div>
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
  .panel h3 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0 0 2px;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .field-row {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  }
  label {
    color: var(--md-fg);
    display: grid;
    font-size: 0.85rem;
    gap: 4px;
  }
  input,
  textarea {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    font: inherit;
    min-width: 0;
    padding: 6px 10px;
  }
  input:focus-visible,
  textarea:focus-visible,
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
  .row-actions {
    display: flex;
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
    color: var(--md-accent-fg);
  }
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }
  .reply-box {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    display: grid;
    gap: 8px;
    padding: 10px 12px;
  }
  .reply-meta {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 0.85rem;
  }
  .pill {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: 999px;
    color: var(--md-muted);
    font-size: 0.78rem;
    padding: 2px 8px;
  }
  .reply-text {
    font-family: var(--md-mono);
    font-size: 0.85rem;
    margin: 0;
    max-height: 240px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
