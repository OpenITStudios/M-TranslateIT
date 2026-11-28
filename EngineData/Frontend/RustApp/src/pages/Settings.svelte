<script lang="ts">
  import { tick, untrack } from "svelte";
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
  import KeybindStatus from "../components/settings/KeybindStatus.svelte";
  import StatusBadge from "../components/ui/StatusBadge.svelte";
  import StatusRow from "../components/ui/StatusRow.svelte";

  type SettingsTab = "meeting" | "translation" | "keybinds" | "saved-data" | "appearance" | "advanced";

  let {
    tab,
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
  }: {
    tab: SettingsTab;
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
    if (deviceSaving) return;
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
      if (!result.ok) return;
      savedByNative = true;
      await onSettingsChange(result.settings);
      await onRefresh(result.message);
      await loadDevices();
      await loadRouteStatus();
    } catch {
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

  function selectValue(event: Event): string {
    return (event.currentTarget as HTMLSelectElement).value;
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
    if (tab !== "meeting") return;
    untrack(() => {
      void loadDevices();
      void loadRouteStatus();
    });
  });
</script>

<section class="min-h-0">
  <div class={"ti-page " + (tab === "meeting" ? "max-w-[900px]" : "")}>
    <header class="ti-page-header">
      <div>
        <h2 class="ti-page-title">{tab === "meeting" ? "Voice & Audio" : tab === "translation" ? "Meeting & Transcript" : tab === "keybinds" ? "Keybinds" : tab === "saved-data" ? "Saved Data" : tab === "appearance" ? "Appearance" : "Help & Diagnostics"}</h2>
        <p class="ti-page-copy">{tab === "meeting" ? "Choose your audio devices and set up TranslateIT for calls." : tab === "translation" ? "Transcript presentation and floating caption preferences." : tab === "keybinds" ? "Review saved keyboard shortcuts. Editing is not available yet." : tab === "saved-data" ? "Review local storage usage without changing or deleting files." : tab === "appearance" ? "Review the current interface defaults." : "Review setup health and recovery options."}</p>
      </div>
    </header>
      <div id="settings-category-panel" class="min-w-0" role="region"
        aria-label={tab === "meeting" ? "Voice & Audio settings" : tab === "translation" ? "Meeting & Transcript settings" : tab === "keybinds" ? "Keybind settings" : tab === "saved-data" ? "Saved Data settings" : tab === "appearance" ? "Appearance settings" : "Help and diagnostics"}>
    {#if tab === "meeting"}
      <article class="grid min-w-0 gap-8" aria-label="Voice and audio configuration">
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

        <section aria-labelledby="audio-devices-heading">
          <header class="mb-3 flex flex-wrap items-start justify-between gap-3">
            <div>
              <h3 id="audio-devices-heading" class="m-0 text-[18px] font-semibold">Devices</h3>
              <p class="mb-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">Choose what TranslateIT listens to.</p>
            </div>
            <button type="button" class="ti-sidebar-icon-button w-auto min-h-9 px-2 text-[12px] font-medium"
              disabled={devicesLoading || deviceSaving} onclick={() => void loadDevices()}>
              {devicesLoading ? "Checking devices..." : "Refresh devices"}
            </button>
          </header>
          <div class="divide-y divide-[var(--ti-border)] rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] bg-[var(--ti-sidebar)]" aria-busy={devicesLoading || deviceSaving}
            role="group" aria-label="Microphone input and incoming meeting sound device selection">
            <div class="grid min-w-0 items-start gap-3 px-5 py-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)] xl:gap-5">
              <div class="min-w-0">
                <label for="settings-microphone" class="block text-[14px] font-semibold">Your Microphone</label>
                <p class="mb-0 mt-1 text-[12px] leading-5 text-[var(--ti-text-muted)]">The physical microphone you speak into.</p>
              </div>
              <div class="grid min-w-0 gap-2">
                <select id="settings-microphone" class="ti-field min-h-10 px-3" disabled={meetingResourcesLocked || devicesLoading || deviceSaving || !devices?.ok} value={currentDevice("microphone")} onchange={(event) => void changeDevice("microphone", selectValue(event))}>
              <option value="">Windows Default</option>
              {#each devices?.input_devices ?? [] as device (deviceId(device))}
                <option value={deviceId(device)} disabled={devices?.ambiguous_input_names.includes(device.name) || routeStatus?.selected_input_device === device.name}>{device.name}{devices?.ambiguous_input_names.includes(device.name) ? " · ambiguous" : routeStatus?.selected_input_device === device.name ? " · virtual output (not a spoken mic)" : device.is_default ? " · Windows default" : ""}</option>
              {/each}
              {#if deviceMissing("microphone")}
                <option value={currentDevice("microphone")}>{currentDevice("microphone")} · unavailable</option>
              {/if}
            </select>
                <button type="button" class="ti-button ti-button-secondary min-h-9 justify-self-end px-3 text-[12px]"
                  disabled={micTestBlockedByMeeting || micTestBusy || setupBusy || deviceSaving} onclick={() => void onMicTest()}>
                  {micTestBusy ? "Working..." : snapshot.readiness.recording || micTestOwnsResources ? "Stop microphone test" : "Test microphone"}
                </button>
              </div>
            </div>
            <div class="grid min-w-0 items-center gap-3 px-5 py-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)] xl:gap-5">
              <div class="min-w-0">
                <label for="settings-incoming-audio" class="block text-[14px] font-semibold">Incoming Meeting Audio</label>
                <p class="mb-0 mt-1 text-[12px] leading-5 text-[var(--ti-text-muted)]">Optional captions from the headphones or speakers used by your call.</p>
              </div>
              <select id="settings-incoming-audio" class="ti-field min-h-10 px-3" disabled={meetingResourcesLocked || devicesLoading || deviceSaving || !devices?.ok} value={currentDevice("meeting-sound")} onchange={(event) => void changeDevice("meeting-sound", selectValue(event))}>
              <option value="">Windows Default</option>
              {#each devices?.output_devices ?? [] as device (deviceId(device))}
                <option value={deviceId(device)} disabled={devices?.ambiguous_output_names.includes(device.name) || routeStatus?.selected_output_device === device.name}>{device.name}{devices?.ambiguous_output_names.includes(device.name) ? " · ambiguous" : routeStatus?.selected_output_device === device.name ? " · virtual TTS output (not meeting sound)" : device.is_default ? " · Windows default" : ""}</option>
              {/each}
              {#if deviceMissing("meeting-sound")}
                <option value={currentDevice("meeting-sound")}>{currentDevice("meeting-sound")} · unavailable</option>
              {/if}
            </select>
            </div>
          </div>
          {#if !meetingResourcesLocked && deviceMessage}
            <p class="mb-0 mt-2 text-[12px] leading-5 text-[var(--ti-text-muted)]" aria-live="polite" aria-atomic="true">{deviceMessage}</p>
          {/if}
          {#if (devices?.ambiguous_input_names.length ?? 0) > 0 || (devices?.ambiguous_output_names.length ?? 0) > 0}
            <p class="mb-0 mt-2 text-[12px] leading-5 text-[var(--ti-warning)]" role="status">
              Devices with identical Windows names are disabled to prevent incorrect audio routing.
            </p>
          {/if}
        </section>

        <section aria-labelledby="call-setup-heading">
          <header class="mb-3">
            <h3 id="call-setup-heading" class="m-0 text-[18px] font-semibold">Call Setup</h3>
            <p class="mb-0 mt-1 text-[13px] text-[var(--ti-text-muted)]">Set up the virtual microphone for your calling app.</p>
          </header>
          <div class="grid min-w-0 gap-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] bg-[var(--ti-sidebar)] p-5" aria-busy={routeLoading}
            role="group" aria-label="Virtual microphone and calling app routing">
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div class="min-w-0 flex-1">
                <span class="ti-field-label">Virtual Microphone</span>
                {#if virtualMicrophoneReady}
                  <strong class="mt-1 block break-words text-[16px] font-semibold">{meetingMicrophoneDevice}</strong>
                {/if}
              </div>
              <StatusBadge
                label={virtualMicrophoneReady ? "Ready in Windows" : routeCheck === "unavailable" ? "Unable to check" : routeCheck === "checking" ? "Checking" : "Setup needed"}
                tone={virtualMicrophoneReady ? "good" : routeCheck === "unavailable" ? "danger" : routeCheck === "setup_needed" ? "warning" : "neutral"}
              />
            </div>
            <p class="m-0 max-w-[64ch] text-[13px] leading-5 text-[var(--ti-text-muted)]" role={routeCheck === "unavailable" ? "alert" : "status"}>
              {routeCheck === "unavailable" ? "Couldn't check the virtual microphone. Select Check virtual microphone to retry."
                : routeCheck === "checking" ? "Checking the virtual microphone in Windows..."
                : virtualMicrophoneReady
                  ? (routeStatus?.selected_input_device?.trim() ? "Select this device as your microphone in Discord, Zoom, or another calling app. TranslateIT cannot verify that selection." : "The route is ready, but its device name is unavailable. Check the virtual microphone again.")
                  : "The virtual microphone is not ready. Check it again or select Repair Setup."}
            </p>
            <div class="ti-action-row">
              <button type="button" class={routeCheck === "setup_needed" ? "ti-button ti-button-secondary min-h-9 px-3 text-[12px]" : "ti-button min-h-9 px-3 text-[12px]"}
                bind:this={routeCheckButton} aria-busy={routeLoading}
                disabled={routeLoading || deviceSaving || setupBusy} onclick={() => void recheckRouteFromButton()}>
                {routeLoading ? "Checking..." : "Check virtual microphone"}
              </button>
              <button type="button"
                class={routeCheck === "setup_needed" ? "ti-button min-h-9 px-3 text-[12px]" : "ti-button ti-button-secondary min-h-9 px-3 text-[12px]"}
                disabled={meetingResourcesLocked || setupBusy || deviceSaving} onclick={() => void runSetupRepair()}>
                {setupBusy ? "Repairing..." : "Repair Setup"}
              </button>
            </div>
          </div>
        </section>

        <details class="group min-w-0">
          <summary class="flex min-h-12 cursor-pointer flex-wrap items-center gap-2 py-2 text-[16px] font-semibold hover:text-[var(--ti-text)]">
            <span aria-hidden="true" class="inline-block text-[12px] text-[var(--ti-text-muted)] transition-transform group-open:rotate-90">▸</span> Advanced Audio
            <span class="ml-auto text-[12px] font-normal text-[var(--ti-text-muted)]">Noise suppression</span>
          </summary>
          <div class="rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] bg-[var(--ti-sidebar)]">
            <MeetingNoiseSuppression
              {settings}
              locked={meetingResourcesLocked}
              onSettingsChange={onSettingsChange}
              onNotice={onNotice}
            />
          </div>
        </details>
      </article>
    {:else if tab === "translation"}
      <div class="grid min-w-0 gap-7">
        <section aria-labelledby="transcript-appearance-heading">
          <h3 id="transcript-appearance-heading" class="m-0 text-[16px] font-semibold">Transcript Appearance</h3>
          <p class="mb-4 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
            Configure bilingual chat bubbles across Live Meeting, Last Meeting and Saved Meeting.
          </p>
          <TranscriptAppearanceSettings {onNotice} />
        </section>
        <section aria-label="Floating captions settings" class="border-t border-[var(--ti-border)] pt-5">
          <FloatingCaptionPreferences {onNotice} />
        </section>
      </div>
    {:else if tab === "keybinds"}
      <KeybindStatus />
    {:else if tab === "saved-data"}
      <SavedDataInventory />
    {:else if tab === "appearance"}
      <section class="grid gap-5" aria-label="Current appearance">
        <h3 class="m-0 text-[16px] font-semibold">Interface Appearance</h3>
        <dl class="grid grid-cols-1 gap-x-6 gap-y-4 border-y border-[var(--ti-border)] py-4 sm:grid-cols-2">
          <div>
            <dt class="text-[12px] text-[var(--ti-text-muted)]">Color theme</dt>
            <dd class="m-0 mt-1 text-[13px] font-medium">Dark</dd>
          </div>
          <div>
            <dt class="text-[12px] text-[var(--ti-text-muted)]">Interface density</dt>
            <dd class="m-0 mt-1 text-[13px] font-medium">Comfortable</dd>
          </div>
          <div>
            <dt class="text-[12px] text-[var(--ti-text-muted)]">Motion</dt>
            <dd class="m-0 mt-1 text-[13px] font-medium">Follows reduced-motion preference</dd>
          </div>
          <div>
            <dt class="text-[12px] text-[var(--ti-text-muted)]">Selected accent</dt>
            <dd class="m-0 mt-1 text-[13px] font-medium">TranslateIT blue</dd>
          </div>
        </dl>
        <p class="m-0 text-[13px] leading-6 text-[var(--ti-text-muted)]">
          These settings are read-only. Customize message bubbles in Meeting & Transcript.
        </p>
      </section>
    {:else if !diagnosticsOpen}
      <article class="ti-panel overflow-hidden">
        <header class="border-b border-[var(--ti-border)] bg-[var(--ti-surface-soft)] px-5 py-4">
          <h3 class="m-0 text-[16px] font-semibold">Meeting readiness</h3>
          <p class="mb-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">Check the current setup. Open Diagnostics only if you need to investigate a problem.</p>
        </header>

        <div class="divide-y divide-[var(--ti-border)]">
          <StatusRow
            label="Meeting translation"
            value="Indonesian voice → English voice"
            detail="Checks the microphone, voice, and connection needed for calls."
            status={snapshot.readiness.meetingReady ? "Ready" : snapshot.readiness.meetingStatus}
            tone={snapshot.readiness.meetingReady ? "good" : snapshot.readiness.level === "unavailable" ? "danger" : snapshot.readiness.level === "checking" ? "neutral" : "warning"}
          />
        </div>

        <footer class="flex justify-end border-t border-[var(--ti-border)] bg-[var(--ti-surface-soft)] px-5 py-4">
          <button type="button" class="ti-button ti-button-secondary" disabled={diagnosticsLoading} onclick={() => void refreshDiagnostics()}>{diagnosticsLoading ? "Opening..." : "Open Diagnostics"}</button>
        </footer>
      </article>
      <TranslationFeedbackReview {onNotice} />
    {:else}
      <SettingsDiagnostics
        {snapshot}
        {setupBusy}
        {diagnosticsLoading}
        refreshRevision={diagnosticsRefreshRevision}
        onRefreshDiagnostics={refreshDiagnostics}
        {onSetupAction}
        onBack={() => { diagnosticsOpen = false; }}
      />
    {/if}
      </div>
  </div>
</section>
