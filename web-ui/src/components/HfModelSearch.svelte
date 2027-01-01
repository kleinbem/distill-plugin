<script lang="ts">
  import type { HfSearchItem } from "../lib/api";

  let {
    busyOp,
    results,
    onSearch,
    onPickModel,
  }: {
    busyOp: string | null;
    results: readonly HfSearchItem[];
    onSearch: (query: string) => void;
    onPickModel: (modelId: string) => void;
  } = $props();

  let open = $state(false);
  let query = $state("Qwen3-4B");

  function formatCount(n: number): string {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
    return String(n);
  }

  function handleSearch(): void {
    const trimmed = query.trim();
    if (!trimmed) return;
    onSearch(trimmed);
  }
</script>

<div class="hf-box">
  <button
    type="button"
    class="btn sm"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    {open ? "Hide Hugging Face Search" : "Browse Hugging Face Models…"}
  </button>

  {#if open}
    <div class="hf-panel" aria-label="Hugging Face Hub model search">
      <div class="hf-row">
        <input
          bind:value={query}
          placeholder="Search Hugging Face models (e.g. Qwen3, Llama-3.2)…"
          onkeydown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              handleSearch();
            }
          }}
        />
        <button
          type="button"
          class="btn primary sm"
          disabled={busyOp !== null || query.trim().length === 0}
          onclick={handleSearch}
        >
          {busyOp === "Search Hugging Face" ? "Searching…" : "Search Hub"}
        </button>
      </div>

      {#if results.length > 0}
        <ul class="hf-list">
          {#each results as item (item.id)}
            <li class="hf-item">
              <div class="hf-meta">
                <code>{item.id}</code>
                <span class="muted">
                  {formatCount(item.downloads)} dl · {formatCount(item.likes)} likes
                </span>
                {#if item.gated}
                  <span class="pill warn">Gated</span>
                {/if}
              </div>
              <button
                type="button"
                class="btn sm"
                onclick={() => {
                  onPickModel(item.id);
                  open = false;
                }}
              >
                Use Model
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</div>

<style>
  .hf-box {
    display: grid;
    gap: 8px;
  }
  .hf-panel {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    display: grid;
    gap: 8px;
    padding: 10px;
  }
  .hf-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  input {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    flex: 1 1 200px;
    font: inherit;
    font-size: 0.85rem;
    min-width: 0;
    padding: 5px 9px;
  }
  input:focus-visible,
  .btn:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .hf-list {
    display: grid;
    gap: 6px;
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .hf-item {
    align-items: center;
    border-top: 1px solid var(--md-border-soft);
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: space-between;
    padding-top: 6px;
  }
  .hf-meta {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 0.85rem;
  }
  .muted {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .btn {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
    justify-self: start;
    padding: 4px 10px;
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
  .pill.warn {
    border: 1px solid var(--md-warn);
    border-radius: 999px;
    color: var(--md-warn);
    font-size: 0.78rem;
    padding: 1px 7px;
  }
</style>
