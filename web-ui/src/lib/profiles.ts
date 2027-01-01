import type {
  DistillProfileConfig,
  DistillProfileId,
  PreflightReport,
  SecretPolicy,
  TrainRecipe,
} from "./api";

export type UiViewMode = "simple" | "advanced";

export type ProfileRecommendation = {
  readonly profile: DistillProfileId;
  readonly reason: string;
};

export type ProfileEditableValues = {
  readonly baseModel: string;
  readonly recipe: TrainRecipe;
  readonly secretPolicy: SecretPolicy;
  readonly recoverVerifiedDrafts: boolean;
  readonly minExamples: number;
  readonly exportGguf: boolean;
  readonly maxWallSecs: number | null;
};

export const SUGGESTED_BASE_MODELS: readonly string[] = [
  "Qwen/Qwen3-4B",
  "Qwen/Qwen3-1.7B",
  "Qwen/Qwen3-8B",
  "Qwen/Qwen2.5-3B-Instruct",
  "meta-llama/Llama-3.2-3B-Instruct",
] as const;

export const SUGGESTED_QUANT_TYPES: readonly string[] = [
  "Q4_K_M",
  "Q5_K_M",
  "Q6_K",
  "Q8_0",
  "BF16",
] as const;

/**
 * Built-in hardware profiles mirroring `distill_core::builtin_profiles()`.
 */
export const DEFAULT_PROFILES: readonly DistillProfileConfig[] = [
  {
    id: "edge",
    label: "Edge / 8 GB GPU",
    hardware_hint: "Jetson Orin Nano & 8–12 GB CUDA",
    builtin: true,
    base_model: "Qwen/Qwen3-4B",
    recipe: "sft-dpo-lora",
    secret_policy: "redact",
    recover_verified_drafts: true,
    min_examples: 10,
    max_seq_len: 2048,
    lora_r: 16,
    lora_alpha: 32,
    checkpoint_interval_steps: 25,
    max_wall_secs: 3600,
    quant_type: "Q4_K_M",
    export_gguf: true,
  },
  {
    id: "workstation",
    label: "Workstation / 16+ GB GPU",
    hardware_hint: "Desktop & server CUDA GPUs (16+ GiB VRAM)",
    builtin: true,
    base_model: "Qwen/Qwen3-4B",
    recipe: "sft-dpo-lora",
    secret_policy: "redact",
    recover_verified_drafts: true,
    min_examples: 10,
    max_seq_len: 2048,
    lora_r: 16,
    lora_alpha: 32,
    checkpoint_interval_steps: 50,
    max_wall_secs: 7200,
    quant_type: "Q4_K_M",
    export_gguf: true,
  },
  {
    id: "apple-silicon",
    label: "Apple Silicon (MLX)",
    hardware_hint: "macOS arm64 unified memory",
    builtin: true,
    base_model: "Qwen/Qwen3-4B",
    recipe: "sft-lora",
    secret_policy: "redact",
    recover_verified_drafts: true,
    min_examples: 10,
    max_seq_len: 2048,
    lora_r: 16,
    lora_alpha: 32,
    checkpoint_interval_steps: 25,
    max_wall_secs: 3600,
    quant_type: "Q4_K_M",
    export_gguf: true,
  },
] as const;

export function findProfile(
  profiles: readonly DistillProfileConfig[],
  id: string,
): DistillProfileConfig {
  return (
    profiles.find((item) => item.id === id) ??
    DEFAULT_PROFILES.find((item) => item.id === id) ??
    profiles[0] ??
    DEFAULT_PROFILES[0]!
  );
}

export function isBuiltinOverridden(profile: DistillProfileConfig): boolean {
  if (!profile.builtin) return false;
  const factory = DEFAULT_PROFILES.find((d) => d.id === profile.id);
  if (!factory) return false;
  return (
    profile.label !== factory.label ||
    profile.hardware_hint !== factory.hardware_hint ||
    profile.base_model !== factory.base_model ||
    profile.recipe !== factory.recipe ||
    profile.secret_policy !== factory.secret_policy ||
    profile.recover_verified_drafts !== factory.recover_verified_drafts ||
    profile.min_examples !== factory.min_examples ||
    profile.max_seq_len !== factory.max_seq_len ||
    profile.lora_r !== factory.lora_r ||
    profile.lora_alpha !== factory.lora_alpha ||
    profile.checkpoint_interval_steps !== factory.checkpoint_interval_steps ||
    profile.max_wall_secs !== factory.max_wall_secs ||
    profile.export_gguf !== factory.export_gguf ||
    profile.quant_type !== factory.quant_type
  );
}

export function formatWallDuration(secs: number | null | undefined): string {
  if (secs == null || !Number.isFinite(secs) || secs <= 0) return "—";
  const mins = Math.round(secs / 60);
  const hours = Math.floor(mins / 60);
  const rem = mins % 60;
  if (hours === 0) return `${mins}m`;
  if (rem === 0) return `${hours}h`;
  return `${hours}h ${rem}m`;
}

export function profileSummaryLine(p: DistillProfileConfig): string {
  const shortModel = p.base_model.split("/").pop() ?? p.base_model;
  const shortRecipe = p.recipe === "sft-dpo-lora" ? "SFT+DPO" : "SFT only";
  const wall = formatWallDuration(p.max_wall_secs);
  return `${shortModel} · ${shortRecipe} · ${wall} cap · ${p.quant_type}`;
}

export function isMlxHost(preflight: PreflightReport | null): boolean {
  return preflight?.os === "macos" && preflight?.arch === "aarch64";
}

export function recommendProfile(preflight: PreflightReport | null): ProfileRecommendation {
  if (!preflight) {
    return {
      profile: "edge",
      reason: "Safe default for 8–12 GB GPUs until hardware probe completes.",
    };
  }
  if (isMlxHost(preflight)) {
    return {
      profile: "apple-silicon",
      reason: "Apple Silicon detected — selects MLX SFT-only recipe automatically.",
    };
  }
  if (preflight.jetson_tegra) {
    return {
      profile: "edge",
      reason: "NVIDIA Jetson detected — bounded 1h wall limit and Q4_K_M export.",
    };
  }
  const maxVramMiB = preflight.gpus.reduce(
    (best, gpu) => Math.max(best, gpu.vram_total_mib ?? 0),
    0,
  );
  if (maxVramMiB >= 16_000) {
    return {
      profile: "workstation",
      reason: `Detected ${Math.round(maxVramMiB / 1024)} GiB GPU — 2h wall cap and full SFT+DPO.`,
    };
  }
  return {
    profile: "edge",
    reason: "Conservative 8–12 GB GPU defaults with 1h wall cap and Q4_K_M export.",
  };
}

export function isProfileCustomized(
  profile: DistillProfileConfig,
  current: ProfileEditableValues,
): boolean {
  return (
    current.baseModel.trim() !== profile.base_model ||
    current.recipe !== profile.recipe ||
    current.secretPolicy !== profile.secret_policy ||
    current.recoverVerifiedDrafts !== profile.recover_verified_drafts ||
    current.minExamples !== profile.min_examples ||
    current.exportGguf !== profile.export_gguf ||
    current.maxWallSecs !== profile.max_wall_secs
  );
}

export const UI_MODE_STORAGE_KEY = "mesh-distill.ui-mode";

export function loadUiViewMode(): UiViewMode {
  try {
    const raw = window.localStorage.getItem(UI_MODE_STORAGE_KEY);
    return raw === "advanced" ? "advanced" : "simple";
  } catch {
    return "simple";
  }
}

export function saveUiViewMode(mode: UiViewMode): void {
  try {
    window.localStorage.setItem(UI_MODE_STORAGE_KEY, mode);
  } catch {
    // Ignore storage access errors in sandboxed embeds.
  }
}

export function basenameOf(path: string | null | undefined): string {
  if (!path) return "—";
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}
