<script lang="ts">
  import { Eye, Captions } from "@lucide/svelte";
  import {
    notifyOverlayPreferencesChanged,
    showTranslationOverlay,
  } from "../../app/runtime/translationOverlayRuntime";
  import {
    readOverlayDiagnostic,
    readOverlayPreferences,
    updateOverlayPreferences,
  } from "../../app/runtime/translationOverlayState";

  let {
    onNotice,
  }: {
    onNotice: (message: string) => void;
  } = $props();

  let preferences = $state(readOverlayPreferences());
  let diagnostic = $state(readOverlayDiagnostic());
  let busy = $state(false);

  function refreshPreferences(): void {
    if (busy) return;
    preferences = readOverlayPreferences();
    diagnostic = readOverlayDiagnostic();
  }

  async function update(
    patch: {
      meetingEnabled?: boolean;
      clickThrough?: boolean;
    },
  ): Promise<void> {
    if (busy) return;
    busy = true;
    let saved = false;
    try {
      const next = updateOverlayPreferences(patch);
      preferences = readOverlayPreferences();
      if (preferences.meetingEnabled !== next.meetingEnabled || preferences.clickThrough !== next.clickThrough) {
        onNotice("Floating caption preference could not be saved.");
        return;
      }
      saved = true;
      await notifyOverlayPreferencesChanged(preferences);
      onNotice("Floating caption preference saved.");
    } catch {
      onNotice(saved
        ? "Caption preference saved, but its window update could not be confirmed."
        : "Floating caption preference could not be saved.");
    } finally {
      busy = false;
      refreshPreferences();
    }
  }

  async function show(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const shown = await showTranslationOverlay();
      onNotice(shown ? "Floating caption shown." : "Floating caption is unavailable right now.");
    } catch {
      onNotice("Floating caption is unavailable right now.");
    } finally {
      busy = false;
      refreshPreferences();
    }
  }
</script>

<svelte:window onfocus={refreshPreferences} onstorage={refreshPreferences} />

<section class="ti-panel ti-settings-panel" aria-labelledby="caption-heading">
  <header class="ti-settings-panel-head">
    <h3 id="caption-heading" class="ti-settings-panel-title"><Captions size={18} strokeWidth={1.8} aria-hidden="true"/> Floating Captions</h3>
  </header>
  <div class="ti-settings-panel-body ti-settings-rows">
    <label class="ti-settings-row">
      <span class="text-sm font-medium">Show during meetings</span>
      <input type="checkbox" class="ti-settings-switch" role="switch" checked={preferences.meetingEnabled} disabled={busy}
        onchange={(event) => void update({ meetingEnabled: event.currentTarget.checked })}/>
    </label>
    <label class="ti-settings-row">
      <span class="min-w-0 flex-1">
        <span class="block text-sm font-medium">Click-through</span>
        <small class="mt-1 block text-[13px] text-[var(--ti-text-muted)]">Allow clicks through captions. Turn off here to use caption controls.</small>
      </span>
      <input type="checkbox" class="ti-settings-switch" role="switch" checked={preferences.clickThrough} disabled={busy}
        onchange={(event) => void update({ clickThrough: event.currentTarget.checked })}/>
    </label>
    <div class="ti-settings-row">
      <span class="flex-1"></span>
      <button type="button" class="ti-button ti-button-secondary" disabled={busy} onclick={() => void show()}><Eye size={16} aria-hidden="true"/> Show captions</button>
    </div>
    {#if diagnostic}
      <p class="m-0 pb-3 break-words text-[13px] text-[var(--ti-warning)]" role="status">{diagnostic.message}</p>
    {/if}
  </div>
</section>
