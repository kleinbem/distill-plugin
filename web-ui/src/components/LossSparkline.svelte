<script lang="ts">
  let {
    points,
  }: {
    points: readonly number[];
  } = $props();

  const width = 260;
  const height = 56;
  const pad = 6;

  const stats = $derived.by(() => {
    if (points.length === 0) return null;
    const min = Math.min(...points);
    const max = Math.max(...points);
    const span = max - min || 1;
    const coords = points.map((v, idx) => {
      const x =
        points.length === 1
          ? width / 2
          : pad + (idx / (points.length - 1)) * (width - pad * 2);
      const y = height - pad - ((v - min) / span) * (height - pad * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return {
      first: points[0]!,
      last: points[points.length - 1]!,
      min,
      max,
      polyline: coords.join(" "),
    };
  });
</script>

{#if stats}
  <div class="spark-wrap">
    <div class="spark-meta">
      <span class="k">Worker Loss ({points.length} pts)</span>
      <span class="nums">
        start {stats.first.toFixed(4)} → latest <strong>{stats.last.toFixed(4)}</strong> (min
        {stats.min.toFixed(4)})
      </span>
    </div>
    <svg
      class="spark"
      viewBox="0 0 {width} {height}"
      preserveAspectRatio="none"
      role="img"
      aria-label="Training loss sparkline from {stats.first.toFixed(4)} to {stats.last.toFixed(4)}"
    >
      <polyline
        points={stats.polyline}
        fill="none"
        stroke="var(--md-accent)"
        stroke-width="2"
        vector-effect="non-scaling-stroke"
      />
    </svg>
  </div>
{/if}

<style>
  .spark-wrap {
    background: var(--md-panel);
    border: 1px solid var(--md-border-soft);
    border-radius: var(--md-radius);
    display: grid;
    gap: 6px;
    padding: 10px 12px;
  }
  .spark-meta {
    align-items: baseline;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: space-between;
  }
  .k {
    color: var(--md-muted);
    font-size: 0.78rem;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .nums {
    color: var(--md-muted);
    font-size: 0.85rem;
  }
  .nums strong {
    color: var(--md-fg);
    font-weight: 600;
  }
  .spark {
    display: block;
    height: 56px;
    width: 100%;
  }
</style>
