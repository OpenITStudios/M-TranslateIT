<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import { runtimeApi } from "../../app/bridge/runtimeApi";
  import { cloneSettings } from "../../app/shared/state";
  import type { RuntimeSettings } from "../../app/shared/types";

  let {
    settings,
    locked = false,
    showLabel = true,
    onSettingsChange,
    onNotice,
  }: {
    settings: RuntimeSettings;
    locked?: boolean;
    showLabel?: boolean;
    onSettingsChange: (settings: RuntimeSettings) => void | Promise<void>;
    onNotice: (message: string) => void;
  } = $props();

  let saving = $state(false);

  async function changeMode(mode: "auto" | "off"): Promise<void> {
    if (saving || locked || settings.audio.noise_suppression === mode) return;
    saving = true;
    try {
      const expected = cloneSettings(settings);
      const candidate: RuntimeSettings = {
        ...expected,
        audio: { ...expected.audio, noise_suppression: mode },
      };
      const result = await runtimeApi.saveSettings(candidate, expected);
      if (!result.ok) {
        onNotice(result.message || "Noise suppression setting couldn't be saved.");
        return;
      }
      const saved = (await runtimeApi.loadSettings()) ?? candidate;
      await onSettingsChange(saved);
      onNotice(mode === "auto" ? "Noise suppression set to Auto." : "Noise suppression turned off.");
    } catch {
      onNotice("Noise suppression setting couldn't be saved.");
    } finally {
      saving = false;
    }
  }
</script>

<div class="flex flex-wrap items-center justify-between gap-4">
  <div class="min-w-0 flex-1">
    {#if showLabel}<span class="block text-[14px] font-semibold">Noise suppression</span>{/if}
    <p class="m-0 text-[13px] leading-5 text-[var(--ti-text-muted)]">
      Reduces faint noise before speech recognition, not call audio.
    </p>
  </div>
  <div class="ti-settings-select-wrap w-full shrink-0 sm:w-[200px]">
    <select
      class="ti-field ti-settings-select"
      disabled={locked || saving}
      value={settings.audio.noise_suppression === "off" ? "off" : "auto"}
      aria-label="Noise suppression"
      onchange={(event) => void changeMode((event.currentTarget as HTMLSelectElement).value as "auto" | "off")}
    >
      <option value="auto">Auto · recommended</option>
      <option value="off">Off</option>
    </select>
    <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
  </div>
</div>
