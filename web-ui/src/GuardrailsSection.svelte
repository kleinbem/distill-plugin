<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import type { MeshPluginUiHost, PluginWebUiConfigSectionRaw } from "./host-contract";
  import { errorMessage } from "./lib/api";
  import { themeStyleVars } from "./lib/theme";

  let {
    host,
    section,
  }: {
    host: MeshPluginUiHost;
    section: PluginWebUiConfigSectionRaw;
  } = $props();

  type GuardrailKey =
    | "preempt_on_inference"
    | "auto_resume_idle_secs"
    | "max_temp_celsius"
    | "min_free_disk_gib"
    | "max_power_mw"
    | "max_wall_secs"
    | "auto_distill_enabled"
    | "auto_distill_capture_path"
    | "auto_distill_min_examples"
    | "auto_distill_profile"
    | "auto_distill_cooldown_secs";

  type GuardrailValues = {
    preempt_on_inference: boolean;
    auto_resume_idle_secs: number;
    max_temp_celsius: number;
    min_free_disk_gib: number;
    max_power_mw: number;
    max_wall_secs: number;
    auto_distill_enabled: boolean;
    auto_distill_capture_path: string;
    auto_distill_min_examples: number;
    auto_distill_profile: string;
    auto_distill_cooldown_secs: number;
  };

  function readSetting<K extends GuardrailKey>(
    source: Readonly<Record<string, unknown>>,
    key: K,
  ): GuardrailValues[K] {
    if (key === "preempt_on_inference") {
      return Boolean(source.preempt_on_inference ?? true) as GuardrailValues[K];
    }
    if (key === "auto_distill_enabled") {
      return Boolean(source.auto_distill_enabled ?? false) as GuardrailValues[K];
    }
    if (key === "auto_distill_capture_path") {
      return String(source.auto_distill_capture_path ?? "") as GuardrailValues[K];
    }
    if (key === "auto_distill_profile") {
      return String(source.auto_distill_profile ?? "edge") as GuardrailValues[K];
    }
    if (key === "auto_distill_min_examples") {
      return Number(source.auto_distill_min_examples ?? 25) as GuardrailValues[K];
    }
    if (key === "auto_distill_cooldown_secs") {
      return Number(source.auto_distill_cooldown_secs ?? 3600) as GuardrailValues[K];
    }
    return Number(source[key] ?? 0) as GuardrailValues[K];
  }

  let savedOverrides = $state.raw<Partial<GuardrailValues>>({});
  let draftOverrides = $state.raw<Partial<GuardrailValues>>({});
  const savingKeys = new SvelteSet<GuardrailKey>();

  const baseline = $derived.by<GuardrailValues>(() => {
    const visible = host.config.visible.settings ?? {};
    return {
      preempt_on_inference:
        savedOverrides.preempt_on_inference ?? readSetting(visible, "preempt_on_inference"),
      auto_resume_idle_secs:
        savedOverrides.auto_resume_idle_secs ?? readSetting(visible, "auto_resume_idle_secs"),
      max_temp_celsius:
        savedOverrides.max_temp_celsius ?? readSetting(visible, "max_temp_celsius"),
      min_free_disk_gib:
        savedOverrides.min_free_disk_gib ?? readSetting(visible, "min_free_disk_gib"),
      max_power_mw: savedOverrides.max_power_mw ?? readSetting(visible, "max_power_mw"),
      max_wall_secs: savedOverrides.max_wall_secs ?? readSetting(visible, "max_wall_secs"),
      auto_distill_enabled:
        savedOverrides.auto_distill_enabled ?? readSetting(visible, "auto_distill_enabled"),
      auto_distill_capture_path:
        savedOverrides.auto_distill_capture_path ??
        readSetting(visible, "auto_distill_capture_path"),
      auto_distill_min_examples:
        savedOverrides.auto_distill_min_examples ??
        readSetting(visible, "auto_distill_min_examples"),
      auto_distill_profile:
        savedOverrides.auto_distill_profile ?? readSetting(visible, "auto_distill_profile"),
      auto_distill_cooldown_secs:
        savedOverrides.auto_distill_cooldown_secs ??
        readSetting(visible, "auto_distill_cooldown_secs"),
    };
  });

  function fieldValue<K extends GuardrailKey>(key: K): GuardrailValues[K] {
    const draft = draftOverrides[key];
    return (draft !== undefined ? draft : baseline[key]) as GuardrailValues[K];
  }

  function setDraft<K extends GuardrailKey>(key: K, value: GuardrailValues[K]): void {
    draftOverrides = { ...draftOverrides, [key]: value };
  }

  function clearDraft(key: GuardrailKey): void {
    if (!(key in draftOverrides)) return;
    const next = { ...draftOverrides };
    delete next[key];
    draftOverrides = next;
  }

  async function saveSetting<K extends GuardrailKey>(
    key: K,
    submitted: GuardrailValues[K],
  ): Promise<void> {
    savingKeys.add(key);

    try {
      const updated = await host.config.requestMutation({
        plugin: host.plugin.name,
        settings: { [key]: submitted },
      });
      const confirmed =
        updated?.settings && Object.hasOwn(updated.settings, key)
          ? readSetting(updated.settings, key)
          : submitted;

      savedOverrides = { ...savedOverrides, [key]: confirmed };
      if (draftOverrides[key] === submitted) {
        clearDraft(key);
      }
      host.notifications.show({
        title: "Guardrail updated",
        description: `${key} = ${String(confirmed)}`,
        tone: "success",
      });
    } catch (err: unknown) {
      if (draftOverrides[key] === submitted) {
        clearDraft(key);
      }
      host.notifications.show({
        title: "Failed updating guardrail",
        description: errorMessage(err),
        tone: "error",
      });
    } finally {
      savingKeys.delete(key);
    }
  }
</script>

<section class="guardrails" style={themeStyleVars(host.appearance)}>
  <header class="hdr">
    <h3>{section.title}</h3>
    <p class="sub">
      Admission and preemption bounds enforced before any isolated training worker starts.
    </p>
  </header>

  <div class="grid">
    <label class="field toggle">
      <input
        type="checkbox"
        checked={fieldValue("preempt_on_inference")}
        disabled={savingKeys.has("preempt_on_inference")}
        onchange={(e) => {
          const next = e.currentTarget.checked;
          setDraft("preempt_on_inference", next);
          void saveSetting("preempt_on_inference", next);
        }}
      />
      <span>Preempt active training immediately when local inference starts</span>
    </label>

    <div class="field">
      <label for="md-auto-resume">Auto-resume idle cooldown (s, 0 disables)</label>
      <div class="row">
        <input
          id="md-auto-resume"
          type="number"
          min="0"
          value={fieldValue("auto_resume_idle_secs")}
          oninput={(e) => setDraft("auto_resume_idle_secs", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("auto_resume_idle_secs")}
          onclick={() => saveSetting("auto_resume_idle_secs", fieldValue("auto_resume_idle_secs"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-max-temp">Max GPU/SoC temp (°C, 0 or 40–110)</label>
      <div class="row">
        <input
          id="md-max-temp"
          type="number"
          min="0"
          max="110"
          value={fieldValue("max_temp_celsius")}
          oninput={(e) => setDraft("max_temp_celsius", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("max_temp_celsius")}
          onclick={() => saveSetting("max_temp_celsius", fieldValue("max_temp_celsius"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-min-disk">Min free disk headroom (GiB, 0 disables)</label>
      <div class="row">
        <input
          id="md-min-disk"
          type="number"
          min="0"
          max="10000"
          value={fieldValue("min_free_disk_gib")}
          oninput={(e) => setDraft("min_free_disk_gib", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("min_free_disk_gib")}
          onclick={() => saveSetting("min_free_disk_gib", fieldValue("min_free_disk_gib"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-max-power">Max Jetson / desktop NVIDIA GPU power (mW, 0 disables)</label>
      <div class="row">
        <input
          id="md-max-power"
          type="number"
          min="0"
          max="1000000"
          value={fieldValue("max_power_mw")}
          oninput={(e) => setDraft("max_power_mw", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("max_power_mw")}
          onclick={() => saveSetting("max_power_mw", fieldValue("max_power_mw"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-max-wall">Max wall time per job (s, 0 or 60–604800)</label>
      <div class="row">
        <input
          id="md-max-wall"
          type="number"
          min="0"
          max="604800"
          value={fieldValue("max_wall_secs")}
          oninput={(e) => setDraft("max_wall_secs", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("max_wall_secs")}
          onclick={() => saveSetting("max_wall_secs", fieldValue("max_wall_secs"))}
        >
          Save
        </button>
      </div>
    </div>
  </div>

  <div class="divider"></div>

  <header class="hdr">
    <h4>Autonomous Idle-GPU Auto-Distill (Opt-In)</h4>
    <p class="sub">
      When enabled, idle GPUs periodically check for new MoA captures and launch bounded training
      automatically using your chosen hardware profile.
    </p>
  </header>

  <div class="grid">
    <label class="field toggle">
      <input
        type="checkbox"
        checked={fieldValue("auto_distill_enabled")}
        disabled={savingKeys.has("auto_distill_enabled")}
        onchange={(e) => {
          const next = e.currentTarget.checked;
          setDraft("auto_distill_enabled", next);
          void saveSetting("auto_distill_enabled", next);
        }}
      />
      <span>Enable autonomous idle-GPU distillation when new captures accumulate</span>
    </label>

    <div class="field">
      <label for="md-auto-distill-cap">Watched capture JSONL path (optional, defaults to env)</label>
      <div class="row">
        <input
          id="md-auto-distill-cap"
          type="text"
          value={fieldValue("auto_distill_capture_path")}
          placeholder="/path/to/moa-captures.jsonl"
          oninput={(e) => setDraft("auto_distill_capture_path", e.currentTarget.value)}
        />
        <button
          type="button"
          disabled={savingKeys.has("auto_distill_capture_path")}
          onclick={() =>
            saveSetting("auto_distill_capture_path", fieldValue("auto_distill_capture_path"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-auto-distill-min">Auto-distill min verified examples (1–100000)</label>
      <div class="row">
        <input
          id="md-auto-distill-min"
          type="number"
          min="1"
          max="100000"
          value={fieldValue("auto_distill_min_examples")}
          oninput={(e) => setDraft("auto_distill_min_examples", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("auto_distill_min_examples")}
          onclick={() =>
            saveSetting("auto_distill_min_examples", fieldValue("auto_distill_min_examples"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-auto-distill-profile">Auto-distill hardware profile ID</label>
      <div class="row">
        <input
          id="md-auto-distill-profile"
          type="text"
          value={fieldValue("auto_distill_profile")}
          placeholder="edge"
          oninput={(e) => setDraft("auto_distill_profile", e.currentTarget.value)}
        />
        <button
          type="button"
          disabled={savingKeys.has("auto_distill_profile")}
          onclick={() => saveSetting("auto_distill_profile", fieldValue("auto_distill_profile"))}
        >
          Save
        </button>
      </div>
    </div>

    <div class="field">
      <label for="md-auto-distill-cooldown">Auto-distill cooldown (s, 60–604800)</label>
      <div class="row">
        <input
          id="md-auto-distill-cooldown"
          type="number"
          min="60"
          max="604800"
          step="60"
          value={fieldValue("auto_distill_cooldown_secs")}
          oninput={(e) => setDraft("auto_distill_cooldown_secs", Number(e.currentTarget.value))}
        />
        <button
          type="button"
          disabled={savingKeys.has("auto_distill_cooldown_secs")}
          onclick={() =>
            saveSetting("auto_distill_cooldown_secs", fieldValue("auto_distill_cooldown_secs"))}
        >
          Save
        </button>
      </div>
    </div>
  </div>
</section>

<style>
  .guardrails {
    background: var(--md-panel-strong);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius-lg);
    color: var(--md-fg);
    display: grid;
    gap: 12px;
    padding: 14px 16px;
  }
  .hdr h3,
  .hdr h4 {
    font-size: 1rem;
    font-weight: 600;
    margin: 0 0 4px;
  }
  .divider {
    border-top: 1px solid var(--md-border-soft);
  }
  .sub {
    color: var(--md-muted);
    font-size: 0.85rem;
    margin: 0;
  }
  .grid {
    display: grid;
    gap: 12px;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  }
  .field {
    display: grid;
    font-size: 0.85rem;
    gap: 6px;
  }
  .toggle {
    align-items: center;
    display: flex;
    gap: 8px;
    grid-column: 1 / -1;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  input[type="number"],
  input[type="text"] {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    flex: 1;
    font: inherit;
    min-width: 0;
    padding: 6px 10px;
  }
  button {
    background: var(--md-panel);
    border: 1px solid var(--md-border);
    border-radius: var(--md-radius);
    color: var(--md-fg);
    cursor: pointer;
    font: inherit;
    padding: 6px 12px;
  }
  input:focus-visible,
  button:focus-visible {
    outline: 2px solid var(--md-accent);
    outline-offset: 2px;
  }
  button:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
</style>
