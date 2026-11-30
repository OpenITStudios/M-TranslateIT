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
  let unverified = $state(false);

  async function recheck(): Promise<void> {
    if (saving) return;
    saving = true;
    try {
      const saved = await runtimeApi.loadSettings();
      if (!saved) { onNotice("Noise suppression setting is still unverified."); return; }
      await onSettingsChange(saved);
      unverified = false;
    } catch {
      onNotice("Noise suppression setting is still unverified.");
    } finally { saving = false; }
  }

  function choose(event: Event): void {
    const select = event.currentTarget as HTMLSelectElement;
    const mode = select.value;
    select.value = settings.audio.noise_suppression === "off" ? "off" : "auto";
    if (mode === "auto" || mode === "off") void changeMode(mode);
  }

  async function changeMode(mode: "auto" | "off"): Promise<void> {
    if (saving || locked || unverified || settings.audio.noise_suppression === mode) return;
    saving = true;
    try {
      const expected = cloneSettings(settings);
      const candidate: RuntimeSettings = {
        ...expected,
        audio: { ...expected.audio, noise_suppression: mode },
      };
      const result = await runtimeApi.saveSettings(candidate, expected);
      if (!result.ok) {
        unverified = true;
        onNotice(result.message || "Noise suppression setting couldn't be saved.");
        return;
      }
      const saved = await runtimeApi.loadSettings();
      if (!saved) {
        unverified = true;
        onNotice("Noise suppression save was acknowledged, but the current setting is unverified.");
        return;
      }
      await onSettingsChange(saved);
      onNotice(saved.audio.noise_suppression !== mode
        ? "The current saved setting differs from your request."
        : mode === "auto" ? "Noise suppression set to Auto." : "Noise suppression turned off.");
    } catch {
      unverified = true;
      onNotice("Noise suppression change could not be verified.");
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
      disabled={locked || saving || unverified}
      value={settings.audio.noise_suppression === "off" ? "off" : "auto"}
      aria-label="Noise suppression"
      onchange={choose}
    >
      <option value="auto">Auto · recommended</option>
      <option value="off">Off</option>
    </select>
    <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
  </div>
  {#if unverified}
    <div class="flex w-full flex-wrap items-center justify-between gap-2" role="status">
      <span class="text-[13px] text-[var(--ti-warning)]">Current setting not verified.</span>
      <button type="button" class="ti-button ti-button-secondary" disabled={saving} onclick={() => void recheck()}>Check setting</button>
    </div>
  {/if}
</div>
