<script lang="ts">
  import { Hash, Mic, PhoneOff } from "@lucide/svelte";
  import { runtimeApi, type MeetingCommittedTurnsSnapshot, type MeetingSessionStatus } from "../app/bridge/runtimeApi";
  import type { AppRoute } from "../app/shared/types";
  import type { ProductRuntimeSnapshot } from "../app/bridge/runtimeProductFacade";
  import { meetingControlState } from "../app/bridge/productMeetingState";
  import MeetingActivity from "../components/meeting/MeetingActivity.svelte";
  import MeetingSessionReview from "../components/meeting/MeetingSessionReview.svelte";
  import MeetingChannel from "../components/meeting/MeetingChannel.svelte";
  import type { MeetingLibrarySession } from "../app/bridge/runtimeApi";

  let {
    section = "live", snapshot, meetingStatus, meetingTurns, actionBusy = false, previewReadOnly = false,
    selectedSession = null, onMeetingAction, onRefresh, onNavigate,
  }: {
    section?: "live" | "last" | "session";
    selectedSession?: MeetingLibrarySession | null;
    snapshot: ProductRuntimeSnapshot;
    meetingStatus: MeetingSessionStatus | null;
    meetingTurns: MeetingCommittedTurnsSnapshot | null;
    actionBusy?: boolean;
    previewReadOnly?: boolean;
    onMeetingAction: (source?: "original" | "translateit") => void | Promise<void>;
    onRefresh: (preferredNotice?: string) => void | Promise<void>;
    onNavigate: (route: AppRoute) => void;
  } = $props();

  let resumeBusy = $state(false);
  // The header and Meeting dock must read the same runtime-owned source.
  // Do not keep a separate local copy that can lag behind a preference change.
  const currentSource = $derived<"original" | "translateit">(
    snapshot.meetingSession?.audio_source === "original" ? "original" : "translateit",
  );
  const meeting = $derived(snapshot.meeting);
  const needsSetup = $derived(!meeting.hasSession && !meeting.canStop
    && ["new", "deferred"].includes(snapshot.settings.meeting_setup_state));
  const needsVoice = $derived(!needsSetup && !meeting.hasSession && !meeting.canStop
    && snapshot.readiness.approvedVoiceReady === false);

  async function continueSetup(): Promise<void> {
    if (resumeBusy || actionBusy || meeting.hasSession || meeting.canStop) return;
    resumeBusy = true;
    try {
      const expected = {
        ...snapshot.settings,
        audio: { ...snapshot.settings.audio },
      };
      const settings = { ...expected, meeting_setup_state: "new" };
      const save = await runtimeApi.saveSettings(settings, expected);
      if (!save.ok) throw new Error("Setup could not be resumed");
      await onRefresh("Continue the initial Meeting setup.");
    } catch {
      await onRefresh("Couldn't resume setup. Check Settings and try again.");
    } finally {
      resumeBusy = false;
    }
  }

  function handlePrimary(): void {
    if (!actionEnabled) return;
    // Initial setup must take precedence over source-specific audio settings.
    if (needsSetup) { void continueSetup(); return; }
    if (currentSource === "original" && !meeting.hasSession && !meeting.canStop) {
      if (originalAvailable) void onMeetingAction("original");
      else onNavigate("settings");
      return;
    }
    if (needsVoice) { onNavigate("my-voice"); return; }
    if (needsSettings) { onNavigate("settings"); return; }
    void onMeetingAction(currentSource);
  }
  const primaryControl = $derived(meetingControlState(
    meeting, snapshot.readiness.approvedVoiceReady, snapshot.settings.meeting_setup_state, actionBusy,
  ));
  const needsSettings = $derived(!needsSetup && !needsVoice && !meeting.hasSession && !meeting.canStop
    && !primaryControl.enabled && !meeting.busy && !actionBusy);
  const originalAvailable = $derived(
    currentSource === "original" && !meeting.hasSession && meeting.lifecycle === "idle"
    && !snapshot.resources.audio_locked && !snapshot.voiceBuildActive
    && snapshot.readiness.microphoneReady === true
    && snapshot.readiness.meetingRouteReady === true
  );
  // Native action admission still owns Start/Stop. Header source selection is
  // asynchronous; Stop remains visible when the source control is updating.
  const actionEnabled = $derived(!resumeBusy && !meeting.busy && !actionBusy
    && (primaryControl.enabled || originalAvailable || needsSetup || needsVoice || needsSettings));
  const activityVisible = $derived(Boolean(meetingStatus && meeting.applicationOwned && meeting.live && meetingStatus.audio_source !== "original"));
  const primaryLabel = $derived(
    // Transition states take precedence over source-specific setup labels.
    meeting.busy || actionBusy ? primaryControl.label
      : resumeBusy ? "Opening setup..."
      : primaryControl.action === "stop"
        ? meeting.lifecycle === "cleanup_incomplete" ? primaryControl.label : "Stop Meeting"
      : meeting.hasSession ? primaryControl.label
      : needsSetup ? "Finish Setup"
      : currentSource === "original" && originalAvailable ? "Start Meeting"
      : currentSource === "original" && !meeting.hasSession ? "Check Audio Setup"
      : needsVoice ? "Choose Voice"
      : needsSettings ? "Open Settings"
      : meeting.lifecycle === "unavailable" ? primaryControl.label
      : "Start Meeting"
  );
  const readyToStart = $derived(primaryLabel === "Start Meeting" && actionEnabled);
  const readyForSelectedSource = $derived(readyToStart
    && (currentSource === "original" || snapshot.readiness.meetingReady));
  const statusTitle = $derived(
    meeting.lifecycle === "cleanup_incomplete" ? "Stop Needed"
      : meeting.busy || actionBusy || resumeBusy ? primaryLabel
      : meeting.live ? (meetingStatus?.audio_source === "original" ? "Original Microphone is Live" : "Translation is Live")
      : meeting.hasSession ? "Meeting Needs Attention"
      : meeting.lifecycle === "unavailable" ? "Meeting Status Unavailable"
      : readyForSelectedSource ? (currentSource === "original" ? "Original Microphone Ready" : "Ready to Translate")
      : readyToStart ? "Check on Start"
      : primaryLabel === "Finish Setup" ? "Setup Needed"
      : primaryLabel === "Choose Voice" ? "Voice Needed"
      : primaryLabel === "Check Audio Setup" ? "Audio Setup Needed"
      : "Meeting Needs Attention",
  );
  const statusMessage = $derived(
    resumeBusy ? "Opening initial setup."
      : meeting.busy || actionBusy ? (meeting.canStop || meeting.lifecycle === "stopping" ? "Stopping Meeting audio safely." : "Starting Meeting audio.")
      : meeting.canStop || meeting.hasSession || meeting.lifecycle === "unavailable"
        ? meeting.live && meetingStatus?.muted
          ? "Microphone muted. No voice is being sent to the meeting."
          : meeting.message
      : needsSetup ? "Finish initial setup before starting."
      : currentSource === "original"
        ? originalAvailable
          ? "Original Microphone sends your voice without translation. Select TranslateIT as your microphone in your calling app, then select Start Meeting."
          : "Original Microphone needs a working microphone and virtual route. Check Voice & Audio in Settings."
      : snapshot.readiness.level === "unavailable"
        ? "Translation is unavailable. Check Help in Settings."
      : snapshot.readiness.approvedVoiceReady === false
        ? "Choose a voice in My Voice before starting."
      : !snapshot.readiness.microphoneReady
        ? "No microphone available. Check Voice & Audio in Settings."
      : !snapshot.readiness.meetingRouteReady
        ? "Meeting audio needs setup. Check Voice & Audio in Settings."
      : readyForSelectedSource
        ? "Select TranslateIT as your microphone in Discord or Zoom, then select Start Meeting."
        : readyToStart
          ? "Start Meeting will verify the local runtime and selected voice before going live."
        : "Checking translation readiness. If this persists, open Help in Settings.",
  );
  const primaryTitle = $derived(
    meeting.canStop ? "Stop TranslateIT audio without leaving your Discord or Zoom call"
      : meeting.busy || actionBusy || resumeBusy ? primaryLabel
      : needsSetup ? "Continue Meeting setup"
      : meeting.hasSession ? "Meeting status must be resolved before another session can start"
      : primaryLabel === "Choose Voice" ? "Choose a voice for translation"
      : primaryLabel === "Open Settings" || primaryLabel === "Check Audio Setup" ? "Open audio settings"
      : !actionEnabled ? "Meeting status must be resolved before another session can start"
      : "Start TranslateIT Meeting audio; this does not join a Discord or Zoom call",
  );
</script>
<section class="flex h-full min-h-0 flex-col bg-[var(--ti-bg)]" aria-label="Meeting workspace">
  {#if section === "live"}
    <div class={"min-h-0 flex-1 px-5 py-4 sm:px-7 " + (activityVisible ? "overflow-hidden" : "overflow-y-auto")} role="region" aria-label="Live Meeting transcript and status">
      {#if activityVisible && meetingStatus}
        <MeetingActivity status={meetingStatus} turns={meetingTurns} {previewReadOnly} />
      {:else}
        <div class="flex h-full min-h-[280px] flex-col items-center justify-center gap-4 text-center">
          <Hash size={28} class="text-[var(--ti-text-soft)]" aria-hidden="true"/>
          <h3 class="m-0 text-[19px] font-semibold">{statusTitle}</h3>
          <p class="m-0 max-w-[520px] text-[13px] leading-6 text-[var(--ti-text-muted)]" role="status" aria-live="polite">{statusMessage}</p>
          {#if readyToStart && currentSource === "translateit"}
            <p class="m-0 max-w-[440px] text-[12px] leading-5 text-[var(--ti-text-soft)]">
              Your speech appears on the right and incoming Meeting Sound on the left. TranslateIT does not join your call.
            </p>
          {/if}
          {#if meeting.live && meetingStatus?.audio_source === "original"}
            <p class="m-0 text-[12px] text-[var(--ti-text-soft)]">Original Microphone bypasses translation; no translated transcript is generated for your outbound speech.</p>
          {/if}
        </div>
      {/if}
    </div>
  {:else if section === "session"}
    {#if selectedSession}
      <MeetingChannel session={selectedSession} onNotice={(message) => void onRefresh(message)} {previewReadOnly}/>
    {:else}
      <div class="flex min-h-0 flex-1 items-center justify-center p-6 text-center text-[13px] text-[var(--ti-text-muted)]">
        This Meeting is no longer available. Choose another Meeting from Recent or Projects.
      </div>
    {/if}
  {:else if section === "last"}
    <p class="m-0 shrink-0 border-b border-[var(--ti-border)] px-6 py-3 text-[13px] text-[var(--ti-text-muted)]">
      Read your last recognized conversation after the session ends.
    </p>
    <div class="min-h-0 flex-1 overflow-y-auto px-5 py-4 sm:px-7">
      {#if meeting.hasSession}
        <p class="m-0 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] p-4 text-[13px] text-[var(--ti-text-muted)]">
          The last-session review becomes available after Meeting stops. The current session is still running; choose Live Meeting to view its transcript.
        </p>
      {:else}
        <MeetingSessionReview sessionActive={meeting.hasSession} openByDefault={true} onNotice={(message) => void onRefresh(message)} />
      {/if}
    </div>
  {/if}

  {#if section === "live" || meeting.hasSession || meeting.canStop}
    <footer class="ti-call-dock flex h-[var(--ti-bottom-dock-height)] min-h-[var(--ti-bottom-dock-height)] shrink-0 items-center justify-center px-5 py-3"
      aria-label="Meeting main action">
      <button type="button"
        class={"ti-button min-h-11 min-w-[200px] px-5 " + (primaryControl.action === "stop" ? "ti-call-stop" : "")}
        title={primaryTitle}
        disabled={!actionEnabled} onclick={handlePrimary}>
        {#if primaryControl.action === "stop" || (meeting.canStop && actionBusy) || meeting.lifecycle === "stopping"}<PhoneOff size={18} aria-hidden="true"/>{:else}<Mic size={18} aria-hidden="true"/>{/if}
        {primaryLabel}
      </button>
    </footer>
  {/if}
</section>