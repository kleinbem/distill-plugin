<script lang="ts">
  import type { DistillProfileConfig } from "../lib/api";
  import { isBuiltinOverridden, profileSummaryLine } from "../lib/profiles";

  let {
    profiles,
    selected,
    recommended,
    customized,
    recommendationReason,
    onSelect,
  }: {
    profiles: readonly DistillProfileConfig[];
    selected: string;
    recommended: string;
    customized: boolean;
    recommendationReason: string;
    onSelect: (id: string) => void;
  } = $props();

  function handleKeydown(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
    const idx = profiles.findIndex((p) => p.id === selected);
    const len = profiles.length;
    if (len === 0) return;
    let next = -1;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next = (idx + 1) % len;
    else if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = (idx - 1 + len) % len;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = len - 1;
    if (next < 0) return;
    event.preventDefault();
    const target = profiles[next];
    if (!target) return;
    onSelect(target.id);
    const radios = event.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]');
    radios[next]?.focus();
  }
</script>

<div class="picker">
  <div class="picker-hdr">
    <span class="picker-title">Hardware Profile</span>
    <span class="picker-hint">{recommendationReason}</span>
  </div>
  <div
    class="grid"
    role="radiogroup"
    aria-label="Hardware training profile"
    tabindex="-1"
    onkeydown={handleKeydown}
  >
    {#each profiles as item (item.id)}
      <button
        type="button"
        role="radio"
        tabindex={selected === item.id ? 0 : -1}
        class={["card", selected === item.id && "selected"]}
        aria-checked={selected === item.id}
        onclick={() => onSelect(item.id)}
      >
        <div class="card-top">
          <span class="card-label">{item.label}</span>
          <div class="badges">
            {#if recommended === item.id}
              <span class="pill good">Recommended</span>
            {/if}
            {#if !item.builtin}
              <span class="pill">Custom</span>
            {:else if isBuiltinOverridden(item)}
              <span class="pill">Edited</span>
            {/if}
            {#if selected === item.id && customized}
              <span class="pill warn">Unsaved</span>
            {/if}
          </div>
        </div>
        {#if item.hardware_hint}
          <span class="card-hw">{item.hardware_hint}</span>
        {/if}
        <span class="card-summary">{profileSummaryLine(item)}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .picker {
    display: grid;
    gap: 8px;
  }
  .picker-hdr {
    align-items: baseline;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: space-between;
  }
  .picker-title {
    color: var(--md-fg);
    font-size: 0.85rem;
    font-weight: 600;
  }
  .picker-hint {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .grid {
    display: grid;
    gap: 10px;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  }
  .card {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    color: var(--md-fg);
    cursor: pointer;
    display: grid;
    font: inherit;
    gap: 4px;
    padding: 10px 12px;
    text-align: left;
  }
  .card.selected {
    background: var(--md-panel-strong);
    border-color: var(--md-accent);
  }
  .card:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  .card-top {
    align-items: center;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    justify-content: space-between;
  }
  .card-label {
    font-size: 0.9rem;
    font-weight: 600;
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .card-hw {
    color: var(--md-muted);
    font-size: 0.78rem;
  }
  .card-summary {
    color: var(--md-fg);
    font-size: 0.78rem;
    margin-top: 2px;
  }
  .pill {
    border: 1px solid var(--md-border);
    border-radius: 999px;
    display: inline-block;
    font-size: 0.78rem;
    font-weight: 600;
    padding: 1px 8px;
  }
  .pill.good {
    border-color: var(--md-good);
    color: var(--md-good);
  }
  .pill.warn {
    border-color: var(--md-warn);
    color: var(--md-warn);
  }
</style>
