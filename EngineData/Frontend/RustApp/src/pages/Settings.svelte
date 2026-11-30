<script lang="ts">
  import { tick, untrack } from "svelte";
  import { Mic, RefreshCw, ChevronDown, SlidersHorizontal, Keyboard } from "@lucide/svelte";
  import { classifyVirtualMicRoute } from "../app/bridge/virtualMicRoutePresentation";
  import { runtimeApi, type VirtualMicRouteContractStatus } from "../app/bridge/runtimeApi";
  import {
    runtimeProductFacade,
    type ProductAudioDeviceKind,
    type ProductRuntimeSnapshot,
    type ProductSetupAction,
  } from "../app/bridge/runtimeProductFacade";
  import { deviceId } from "../app/shared/state";
  import type { AudioDeviceListReport, RuntimeSettings } from "../app/shared/types";
  import MeetingNoiseSuppression from "../components/settings/MeetingNoiseSuppression.svelte";
  import MeetingTranslationEngine from "../components/settings/MeetingTranslationEngine.svelte";
  import FloatingCaptionPreferences from "../components/settings/FloatingCaptionPreferences.svelte";
  import TranscriptAppearanceSettings from "../components/meeting/TranscriptAppearanceSettings.svelte";
  import TranslationFeedbackReview from "../components/settings/TranslationFeedbackReview.svelte";
  import SettingsDiagnostics from "../components/settings/SettingsDiagnostics.svelte";
  import SavedDataInventory from "../components/settings/SavedDataInventory.svelte";
  import StatusBadge from "../components/ui/StatusBadge.svelte";
  import MeetingVoiceActor from "../components/settings/MeetingVoiceActor.svelte";
  import type { MeetingVoiceSelection } from "../components/layout/meetingVoiceSelection.svelte.ts";

  type SettingsTab = "meeting" | "translation" | "saved-data";

  let {
    tab,
    voice,
    snapshot,
    settings,
    setupBusy = false,
    micTestBusy = false,
    onSettingsChange,
    onRefresh,
    onSetupAction,
    onFixSetup,
    onMicTest,
    onNotice,
    onMeetingDataChanged,
  }: {
    tab: SettingsTab;
    voice: MeetingVoiceSelection;
    snapshot: ProductRuntimeSnapshot;
    settings: RuntimeSettings;
    setupBusy?: boolean;
    micTestBusy?: boolean;
    onSettingsChange: (settings: RuntimeSettings) => void | Promise<void>;
    onRefresh: (message?: string) => void | Promise<void>;
    onSetupAction: (action: ProductSetupAction) => void | Promise<void>;
    onFixSetup: () => void | Promise<void>;
    onMicTest: () => void | Promise<void>;
    onNotice: (message: string) => void;
    onMeetingDataChanged?: () => void | Promise<void>;
  } = $props();

  let diagnosticsOpen = $state(false);
  let diagnosticsLoading = $state(false);
  let diagnosticsRefreshRevision = $state(0);
  let devices = $state<AudioDeviceListReport | null>(null);
  let routeStatus = $state<VirtualMicRouteContractStatus | null>(null);
  let routeLoading = $state(true);
  let routeReadFailure = $state(false);
  let routeReadRevision = 0;
  let routeCheckButton = $state<HTMLButtonElement | undefined>(undefined);
  let devicesLoading = $state(false);
  let deviceSaving = $state(false);
  let deviceSelectionUnverified = $state(false);
  let deviceMessage = $state("Loading audio devices...");

  const meetingResourcesLocked = $derived(snapshot.resources.audio_locked);
  const engineNeedsReconfirmation = $derived(snapshot.meetingSession?.preflight?.blockers?.includes("meeting_session:settings_unverified") === true);
  const micTestOwnsResources = $derived(snapshot.resources.owner_kind === "mic_test");
  const micTestBlockedByMeeting = $derived(snapshot.resources.audio_locked && !micTestOwnsResources);
  const meetingResourceLockMessage = $derived(
    snapshot.resources.owner_kind === "meeting"
      ? "Stop the Meeting before changing audio devices or repairing setup."
      : snapshot.resources.owner_kind === "mic_test"
        ? "Stop the microphone test before changing audio devices or repairing setup."
        : snapshot.resources.owner_kind === "voice_recording"
          ? "Stop My Voice recording before changing audio devices or repairing setup."
          : "Finish the current audio action before changing audio devices or repairing setup.",
  );
  const routeCheck = $derived(routeLoading ? "checking" : routeReadFailure ? "unavailable" : classifyVirtualMicRoute(routeStatus));
  const virtualMicrophoneReady = $derived(routeCheck === "ready");
  const meetingMicrophoneDevice = $derived(
    routeCheck === "checking" ? "Checking..."
      : routeCheck === "unavailable" ? "Status unavailable"
      : routeCheck === "setup_needed" ? "Not available in Windows"
      : String(routeStatus?.selected_input_device ?? "").trim() || "Device name unavailable",
  );


  function currentDevice(kind: ProductAudioDeviceKind): string {
    return String(kind === "microphone" ? settings.audio.input_device_id ?? "" : settings.audio.output_device_id ?? "");
  }

  function deviceMissing(kind: ProductAudioDeviceKind): boolean {
    const selected = currentDevice(kind).trim();
    if (!selected || !devices?.ok) return false;
    const list = kind === "microphone" ? devices.input_devices : devices.output_devices;
    return !list.some((device) => deviceId(device) === selected);
  }

  async function loadDevices(): Promise<void> {
    if (devicesLoading) return;
    devicesLoading = true;
    deviceMessage = "Loading audio devices...";
    try {
      if (deviceSelectionUnverified) {
        const saved = await runtimeApi.loadSettings();
        if (!saved) {
          deviceMessage = "Saved audio preference is unverified. Select Refresh devices to retry.";
          return;
        }
        await onSettingsChange(saved);
        deviceSelectionUnverified = false;
      }
      devices = await runtimeProductFacade.loadProductAudioDevices();
      deviceMessage = devices.ok ? "" : "Audio devices could not be checked. Select Refresh devices to retry.";
    } catch {
      devices = null;
      deviceMessage = "Audio devices could not be checked. Select Refresh devices to retry.";
    } finally {
      devicesLoading = false;
    }
  }

  async function loadRouteStatus(): Promise<void> {
    const revision = ++routeReadRevision;
    routeLoading = true;
    routeReadFailure = false;
    try {
      const result = await runtimeApi.getVirtualMicRouteStatus();
      if (revision !== routeReadRevision) return;
      routeStatus = result;
    } catch {
      if (revision !== routeReadRevision) return;
      routeStatus = null;
      // A thrown bridge read means Unavailable, not an endless Checking state.
      routeReadFailure = true;
    } finally {
      if (revision === routeReadRevision) routeLoading = false;
    }
  }

  async function recheckRouteFromButton(): Promise<void> {
    const restoreFocus = document.activeElement === routeCheckButton;
    await loadRouteStatus();
    if (!restoreFocus || !document.hasFocus()) return;
    await tick();
    if (document.activeElement === document.body && routeCheckButton && !routeCheckButton.disabled) {
      routeCheckButton.focus();
    }
  }

  async function changeDevice(kind: ProductAudioDeviceKind, value: string): Promise<void> {
    if (deviceSaving || devicesLoading || deviceSelectionUnverified || !devices?.ok) return;
    if (meetingResourcesLocked) {
      deviceMessage = meetingResourceLockMessage;
      onNotice(meetingResourceLockMessage);
      return;
    }

    const candidate = value.trim() || null;
    const previous = kind === "microphone" ? settings.audio.input_device_id : settings.audio.output_device_id;
    if ((previous ?? null) === candidate) return;

    deviceSaving = true;
    deviceMessage = "Checking device...";
    // Only a confirmed native success proves persistence. A later display
    // refresh failure must never be described as a failed device change.
    let savedByNative = false;
    try {
      const result = await runtimeProductFacade.selectProductAudioDevice(kind, candidate, settings);
      deviceMessage = result.message;
      onNotice(result.message);
      if (!result.ok) {
        deviceSelectionUnverified = true;
        return;
      }
      savedByNative = true;
      await onSettingsChange(result.settings);
      await onRefresh(result.message);
      await loadDevices();
      await loadRouteStatus();
    } catch {
      deviceSelectionUnverified = true;
      deviceMessage = savedByNative
        ? "Device preference was saved, but the display could not be refreshed. Check Again to verify it."
        : "Could not verify whether the device preference changed. Check current Settings before trying again.";
      onNotice(deviceMessage);
    } finally {
      deviceSaving = false;
    }
  }

  async function runSetupRepair(): Promise<void> {
    if (meetingResourcesLocked) {
      deviceMessage = meetingResourceLockMessage;
      onNotice(meetingResourceLockMessage);
      return;
    }
    await onFixSetup();
    await loadRouteStatus();
  }

  function selectValue(event: Event, kind: ProductAudioDeviceKind): string {
    const select = event.currentTarget as HTMLSelectElement;
    const requested = select.value;
    // DOM selection changes immediately, even when native persistence fails.
    // Restore the observed preference until a confirmed result updates props.
    select.value = currentDevice(kind);
    return requested;
  }

  async function refreshDiagnostics(): Promise<void> {
    if (diagnosticsLoading) return;
    diagnosticsOpen = true;
    diagnosticsLoading = true;
    // The mounted reliability panel observes this revision on every explicit
    // Check Again, rather than keeping only its initial onMount snapshot.
    diagnosticsRefreshRevision += 1;
    onNotice("Refreshing Diagnostics...");
    try {
      await onRefresh("Diagnostics refreshed.");
      await loadRouteStatus();
    } finally {
      diagnosticsLoading = false;
    }
  }

  // Only Voice & Audio needs device discovery. Avoid probing Windows audio
  // when opening Appearance, transcript preferences, or diagnostics summaries.
  // untrack prevents the async loaders' own busy flags from retriggering this effect.
  $effect(() => {
    if (tab !== "meeting") { diagnosticsOpen = false; return; }
    untrack(() => {
      void loadDevices();
      void loadRouteStatus();
    });
  });
</script>

<section class="min-h-0">
  <div class="ti-page max-w-[900px]">
    <header class="ti-page-header">
      <div>
        <h2 class="ti-page-title">{tab === "meeting" ? "Voice & Audio" : tab === "translation" ? "General" : "Data"}</h2>
        {#if tab === "meeting"}<p class="ti-page-copy">Set up audio for translation.</p>{/if}
      </div>
    </header>
      <div id="settings-category-panel" class="min-w-0" role="region"
        aria-label={tab === "meeting" ? "Voice & Audio settings" : tab === "translation" ? "General settings" : "Data settings"}>
    {#if tab === "meeting" && diagnosticsOpen}
      <SettingsDiagnostics
        {snapshot} {setupBusy} {diagnosticsLoading}
        refreshRevision={diagnosticsRefreshRevision}
        onRefreshDiagnostics={refreshDiagnostics} {onSetupAction}
        onBack={() => { diagnosticsOpen = false; }}
      />
    {:else if tab === "meeting"}
      <article class="grid min-w-0 gap-5 pt-2" aria-label="Voice and audio configuration">
        {#if engineNeedsReconfirmation || settings.translation_engine === "codex"}
          <MeetingTranslationEngine
            {settings}
            needsReconfirmation={engineNeedsReconfirmation}
            locked={meetingResourcesLocked}
            onSettingsChange={onSettingsChange}
            onNotice={onNotice}
          />
        {/if}

        {#if meetingResourcesLocked}
          <p class="m-0 rounded-[var(--ti-radius-sm)] border border-[var(--ti-warning-border)] bg-[var(--ti-warning-surface)] px-4 py-3 text-[13px] leading-5 text-[var(--ti-warning)]" role="status">
            <strong>Audio in use.</strong> {meetingResourceLockMessage}
          </p>
        {:else if !snapshot.readiness.meetingReady && virtualMicrophoneReady && !engineNeedsReconfirmation && settings.translation_engine !== "codex"}
          <p class="m-0 text-[13px] leading-5 text-[var(--ti-text-muted)]" role="status">
            <strong>Meeting readiness:</strong> {snapshot.readiness.meetingStatus}
          </p>
        {/if}

        <MeetingVoiceActor {voice} />

        <section aria-labelledby="audio-devices-heading" class="ti-panel ti-settings-panel">
          <header class="ti-settings-panel-head">
            <h3 id="audio-devices-heading" class="ti-settings-panel-title">
              <Mic size={18} strokeWidth={1.8} aria-hidden="true"/> Devices
            </h3>
            <button type="button" class="ti-button ti-button-secondary"
              disabled={devicesLoading || deviceSaving} onclick={() => void loadDevices()}>
              <RefreshCw size={16} strokeWidth={1.8} aria-hidden="true"/>
              {devicesLoading ? "Checking..." : "Refresh devices"}
            </button>
          </header>
          <div class="ti-settings-panel-body">
            <div class="ti-settings-device-grid" aria-busy={devicesLoading || deviceSaving}
              role="group" aria-label="Microphone input and incoming meeting sound device selection">
              <div class="grid min-w-0 content-start gap-2">
                <label for="settings-microphone" class="text-[14px] font-semibold">Microphone</label>
                <div class="ti-settings-select-wrap">
                  <select id="settings-microphone" class="ti-field ti-settings-select" title="Your physical microphone" disabled={meetingResourcesLocked || devicesLoading || deviceSaving || deviceSelectionUnverified || !devices?.ok} value={currentDevice("microphone")} onchange={(event) => void changeDevice("microphone", selectValue(event, "microphone"))}>
                    <option value="">Windows Default</option>
                    {#each devices?.input_devices ?? [] as device (deviceId(device))}
                    <option value={deviceId(device)} disabled={devices?.ambiguous_input_names.includes(device.name) || routeStatus?.selected_input_device === device.name}>{device.name}{devices?.ambiguous_input_names.includes(device.name) ? " · ambiguous" : routeStatus?.selected_input_device === device.name ? " · virtual output (not a spoken mic)" : device.is_default ? " · Windows default" : ""}</option>
                    {/each}
                    {#if deviceMissing("microphone")}
                    <option value={currentDevice("microphone")}>{currentDevice("microphone")} · unavailable</option>
                    {/if}
                  </select>
                  <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
                </div>
                <button type="button" class="ti-button ti-button-secondary min-h-10 justify-self-start"
                aria-label={snapshot.readiness.recording || micTestOwnsResources ? "Stop microphone test" : "Test microphone"}
                disabled={micTestBlockedByMeeting || micTestBusy || setupBusy || deviceSaving} onclick={() => void onMicTest()}>
                {micTestBusy ? "Working..." : snapshot.readiness.recording || micTestOwnsResources ? "Stop test" : "Test microphone"}
                </button>
              </div>
              <div class="grid min-w-0 content-start gap-2">
                <label for="settings-incoming-audio" class="text-[14px] font-semibold">Meeting Audio</label>
                <div class="ti-settings-select-wrap">
                  <select id="settings-incoming-audio" class="ti-field ti-settings-select" aria-describedby="meeting-audio-hint" title="Headphones or speakers used by your calling app" disabled={meetingResourcesLocked || devicesLoading || deviceSaving || deviceSelectionUnverified || !devices?.ok} value={currentDevice("meeting-sound")} onchange={(event) => void changeDevice("meeting-sound", selectValue(event, "meeting-sound"))}>
                    <option value="">Windows Default</option>
                    {#each devices?.output_devices ?? [] as device (deviceId(device))}
                    <option value={deviceId(device)} disabled={devices?.ambiguous_output_names.includes(device.name) || routeStatus?.selected_output_device === device.name}>{device.name}{devices?.ambiguous_output_names.includes(device.name) ? " · ambiguous" : routeStatus?.selected_output_device === device.name ? " · virtual TTS output (not meeting sound)" : device.is_default ? " · Windows default" : ""}</option>
                    {/each}
                    {#if deviceMissing("meeting-sound")}
                    <option value={currentDevice("meeting-sound")}>{currentDevice("meeting-sound")} · unavailable</option>
                    {/if}
                  </select>
                  <ChevronDown size={16} strokeWidth={1.8} class="ti-settings-select-chevron" aria-hidden="true"/>
                </div>
                <p id="meeting-audio-hint" class="m-0 text-[13px] leading-5 text-[var(--ti-text-muted)]">For incoming captions.</p>
              </div>
            </div>
            {#if !meetingResourcesLocked && deviceMessage}
              <p class="m-0 text-[12px] leading-5 text-[var(--ti-text-muted)]" aria-live="polite" aria-atomic="true">{deviceMessage}{deviceSelectionUnverified ? " Select Refresh devices before another change." : ""}</p>
            {/if}
            {#if (devices?.ambiguous_input_names.length ?? 0) > 0 || (devices?.ambiguous_output_names.length ?? 0) > 0}
              <p class="m-0 text-[12px] leading-5 text-[var(--ti-warning)]" role="status">
                Devices with identical Windows names are disabled to prevent incorrect audio routing.
              </p>
            {/if}
            <div class="ti-settings-group-separator grid min-w-0 gap-3" aria-busy={routeLoading}
              role="group" aria-label="Virtual microphone and calling app routing">
              <div class="flex min-w-0 flex-wrap items-center justify-between gap-3">
                <div class="grid min-w-0 gap-1">
                  <span class="text-[14px] font-semibold">Virtual Microphone</span>
                  <strong class="break-words text-[16px] font-semibold">{meetingMicrophoneDevice}</strong>
                </div>
                <StatusBadge
                  showIcon={true}
                  label={virtualMicrophoneReady ? "Ready in Windows" : routeCheck === "unavailable" ? "Unable to check" : routeCheck === "checking" ? "Checking" : "Setup needed"}
                  tone={virtualMicrophoneReady ? "good" : routeCheck === "unavailable" ? "danger" : routeCheck === "setup_needed" ? "warning" : "neutral"}
                />
              </div>
              <p class="m-0 text-[13px] leading-5 text-[var(--ti-text-muted)]" role={routeCheck === "unavailable" ? "alert" : "status"}>
                {routeCheck === "unavailable" ? "Select Check device to retry."
                : routeCheck === "checking" ? "Checking the virtual microphone..."
                : virtualMicrophoneReady
                ? (routeStatus?.selected_input_device?.trim() ? "Select this as your microphone in your calling app. App selection is not verified." : "Device name unavailable. Select Check device to retry.")
                : "Check the device or repair setup."}
              </p>
              <div class="ti-action-row">
              <button type="button" class={routeCheck === "setup_needed" ? "ti-button ti-button-secondary min-h-10" : "ti-button min-h-10"}
              aria-label="Check virtual microphone" bind:this={routeCheckButton} aria-busy={routeLoading}
              disabled={routeLoading || deviceSaving || setupBusy} onclick={() => void recheckRouteFromButton()}>
              {routeLoading ? "Checking..." : "Check device"}
              </button>
              <button type="button"
              class={routeCheck === "setup_needed" ? "ti-button min-h-10" : "ti-button ti-button-secondary min-h-10"}
              disabled={meetingResourcesLocked || setupBusy || deviceSaving} onclick={() => void runSetupRepair()}>
              {setupBusy ? "Repairing..." : "Repair setup"}
              </button>
              </div>
            </div>
          </div>
        </section>

        <section aria-labelledby="noise-suppression-heading" class="ti-panel ti-settings-panel">
          <header class="ti-settings-panel-head">
            <h3 id="noise-suppression-heading" class="ti-settings-panel-title">
              <SlidersHorizontal size={18} strokeWidth={1.8} aria-hidden="true"/> Noise Suppression
            </h3>
          </header>
          <div class="ti-settings-panel-body">
            <MeetingNoiseSuppression
              {settings}
              showLabel={false}
              locked={meetingResourcesLocked}
              onSettingsChange={onSettingsChange}
              onNotice={onNotice}
            />
          </div>
        </section>
        {#if !snapshot.readiness.meetingReady || routeCheck === "unavailable" || routeCheck === "setup_needed" || engineNeedsReconfirmation}
          <div class="flex flex-wrap items-center justify-between gap-3" role="group" aria-label="Setup recovery">
            <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">Need help with setup?</p>
            <button type="button" class="ti-button ti-button-secondary" disabled={diagnosticsLoading} onclick={() => void refreshDiagnostics()}>{diagnosticsLoading ? "Opening..." : "Open Diagnostics"}</button>
          </div>
        {/if}
      </article>
    {:else if tab === "translation"}
      <div class="grid min-w-0 gap-5">
        <TranscriptAppearanceSettings {onNotice} />
        <FloatingCaptionPreferences {onNotice} />
        <section class="ti-panel ti-settings-panel" aria-labelledby="shortcut-heading">
          <header class="ti-settings-panel-head">
            <h3 id="shortcut-heading" class="ti-settings-panel-title"><Keyboard size={18} strokeWidth={1.8} aria-hidden="true"/> Keyboard Shortcuts</h3>
          </header>
          <div class="ti-settings-panel-body">
            <div class="flex items-center justify-between gap-3">
              <span class="text-sm font-medium">Quick Access</span>
              <span class="flex items-center gap-1.5 text-sm"><kbd class="ti-settings-keycap">Ctrl</kbd> + <kbd class="ti-settings-keycap">K</kbd></span>
            </div>
          </div>
        </section>
      </div>
    {:else}
      <div class="grid min-w-0 gap-5">
        <SavedDataInventory {onMeetingDataChanged} />
        <TranslationFeedbackReview {onNotice} />
      </div>
    {/if}
      </div>
  </div>
</section>
