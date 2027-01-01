import type { MeshPluginUiAppearance } from "../host-contract";

/**
 * Bind plugin custom properties directly to Mesh-LLM's live root CSS tokens
 * (falling back to the mount-time snapshot) so Dark/Light, Accent, and Density
 * changes in the host console apply immediately without remounting.
 */
export function themeStyleVars(appearance: MeshPluginUiAppearance): string {
  const t = appearance.tokens;
  const vars: Record<string, string> = {
    "--md-bg": `var(--color-background, ${t.background || "#0f1115"})`,
    "--md-fg": `var(--color-foreground, ${t.foreground || "#eef2f6"})`,
    "--md-muted": "var(--color-muted-foreground, var(--color-fg-dim, #94a3b8))",
    "--md-panel": `var(--color-panel, ${t.panel || "rgba(255,255,255,0.04)"})`,
    "--md-panel-strong": `var(--color-panel-strong, ${t.panelStrong || "rgba(255,255,255,0.07)"})`,
    "--md-border": `var(--color-border, ${t.border || "rgba(255,255,255,0.14)"})`,
    "--md-border-soft": `var(--color-border-soft, ${t.borderSoft || "rgba(255,255,255,0.08)"})`,
    "--md-accent": `var(--color-accent, ${t.accent || "#3b82f6"})`,
    "--md-accent-ink": `var(--color-accent-ink, ${t.accentInk || "#ffffff"})`,
    "--md-good": `var(--color-good, ${t.good || "#22c55e"})`,
    "--md-warn": `var(--color-warn, ${t.warn || "#f59e0b"})`,
    "--md-bad": `var(--color-bad, ${t.bad || "#ef4444"})`,
    "--md-radius": `var(--radius, ${t.radius || "8px"})`,
    "--md-radius-lg": `var(--radius-lg, ${t.radiusLarge || "12px"})`,
  };
  return Object.entries(vars)
    .map(([k, v]) => `${k}: ${v}`)
    .join("; ");
}
