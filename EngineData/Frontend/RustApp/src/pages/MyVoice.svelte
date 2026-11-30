<script lang="ts">
  import { ArrowLeft, Check, ChevronRight, Circle, Mic, Play, RotateCcw, SkipForward, Square } from "@lucide/svelte";
  import { onMount, tick, untrack } from "svelte";
  import {
    myVoiceApi,
    type GuidedRecordingActionResult,
    type GuidedRecordingState,
    type GuidedReviewInterval,
    type LegacyProtectionStatus,
    type SavedRecordingPage,
    type SavedRecording,
    type AcceptedTakeRecoveryInspection,
  } from "../app/bridge/myVoiceApi";
  import { myVoiceBuildApi, type MyVoiceBuildStatus, type ActorVersionPage } from "../app/bridge/myVoiceBuildApi";
  import { runtimeApi } from "../app/bridge/runtimeApi";
  import { probeProductAudioDevice } from "../app/bridge/productAudioFacade";
  import MyVoiceBuild from "../components/my-voice/MyVoiceBuild.svelte";
  import VoiceVersionBrowser from "../components/my-voice/VoiceVersionBrowser.svelte";
  import type { MeetingVoiceSelection } from "../components/layout/meetingVoiceSelection.svelte.ts";
  import VoiceBackupRestore from "../components/my-voice/VoiceBackupRestore.svelte";

  type VoiceWorkspace = "create" | "library";
  type MyVoicePreviewFixture = {
    workspace: VoiceWorkspace;
    recording: GuidedRecordingState;
    build: MyVoiceBuildStatus;
    savedRecordings: SavedRecordingPage;
    savedVersions?: ActorVersionPage;
  };

  let {
    onNotice,
    onRecordingChange,
    onMeetingVoiceChanged,
    meetingVoice,
    voiceChangesLocked = false,
    previewReadOnly = false,
    previewFixture = null,
  }: {
    onNotice: (message: string) => void;
    onRecordingChange: (recording: boolean) => void;
    onMeetingVoiceChanged: (message?: string) => void | Promise<void>;
    meetingVoice?: MeetingVoiceSelection;
    voiceChangesLocked?: boolean;
    previewReadOnly?: boolean;
    previewFixture?: MyVoicePreviewFixture | null;
  } = $props();

  // Explicit synthetic injection point. Normal app native behavior is unchanged.
  const initialPreview = previewReadOnly ? previewFixture : null;
  let recordingState = $state<GuidedRecordingState>(initialPreview?.recording ?? {
    recording_line_id: null, pending_review: null, pending_review_id: null, orphaned_drafts: [],
    draft_recovery_error: null, lines: [],
  });
  let selectedLineId = $state<number | null>(initialPreview?.recording.lines[0]?.line_id ?? null);
  let authorized = $state(false);
  let busy = $state(false);
  let replaying = $state(false);
  let loadingReplay = $state(false);
  // A pending WAV fetch cannot outlive Stop/Retry/Save/navigation of its owner.
  let replayRevision = 0;
  // A stale read-only getState() must not overwrite a newer recording action.
  let recordingReadVersion = 0;
  let buildRefreshRevision = $state(0);
  // Svelte 5 bind:this exposes only MyVoiceBuild's explicit stopPlayback().
  // No new playback service/controller is introduced.
  let buildPlaybackOwner = $state<{ stopPlayback: () => void } | undefined>(undefined);
  let audio: HTMLAudioElement | null = null;
  let audioUrl: string | null = null;
  let disposed = false;
  let selectedVoiceKind = $state(initialPreview?.build.selected_voice_kind ?? "unknown");
  let selectedVoiceVerified = $state(Boolean(initialPreview && initialPreview.build.selected_voice_kind !== "unknown"));
  let selectedVoiceReadVersion = 0;
  let recordingStatusUnknown = $state(false);
  let recordingRetrying = $state(false);
  let recoveringDraft = $state(false);
  let microphoneCheck = $state<"idle" | "checking" | "ready" | "unavailable">("idle");
  let legacyProtection = $state<LegacyProtectionStatus | null>(null);
  let legacyProtectionUnknown = $state(false);
  let legacyProtectionBusy = $state(false);
  let savedLibraryOpen = $state(Boolean(initialPreview?.workspace === "library" && initialPreview.savedRecordings.items.length));
  let savedLibraryBusy = $state(false);
  let savedLibraryError = $state(false);
  let savedLibraryPage = $state<SavedRecordingPage | null>(initialPreview?.savedRecordings ?? null);
  let savedPlayingId = $state<string | null>(null);
  // Read-only explicit inspection; this is presentation state, not a second
  // filesystem or recovery owner. Stale results are hidden for other lines.
  let acceptedFileInspection = $state<AcceptedTakeRecoveryInspection | null>(null);
  let inspectedAcceptedLineId = $state<number | null>(null);
  let inspectingAcceptedFiles = $state(false);
  let improvementTakes = $state<Record<number, string>>({});
  let improvementAuthorized = $state(false);
  let improvementStarting = $state(false);
  let trainingComputeAllowed = $state(false);
  const improvementIds = $derived(Object.values(improvementTakes));
  const improvementDuration = $derived((savedLibraryPage?.items ?? []).filter(take => improvementTakes[take.line_id] === take.archive_id).reduce((total, take) => total + take.duration_ms, 0));
  let microphoneCheckMessage = $state("");
  // Presentation-only copy of the build owner's VERIFIED snapshot. No second polling loop.
  let buildSnapshot = $state<MyVoiceBuildStatus | null>(initialPreview?.build ?? null);
  let buildStatusUnavailable = $state(false);
  let buildActionBusy = $state(false);
  let selectedPane = $state<"auto" | "record" | "create" | "review">("auto");
  // Presentation-only workspace choice. Native recording/build/voice selection remain the sole owners.
  let selectedWorkspace = $state<VoiceWorkspace>(initialPreview?.workspace ?? "library");
  let consentDialog = $state<HTMLDialogElement>();
  let consentChecked = $state(false);
  let consentIntent = $state<"record" | "improve">("record");
  let versionActionBusy = $state(false);
  let backupActionBusy = $state(false);
  let versionsRefreshRevision = $state(0);
  let browseLinesOpen = $state(false);
  let browseLevel = $state("all");
  let browseQuery = $state("");
  let browsePage = $state(0);
  const browsePageSize = 35;
  const levelOptions = [
    { value: "all", label: "All categories" },
    { value: "short", label: "Short Conversations" },
    { value: "natural", label: "Natural Conversations" },
    { value: "detailed", label: "Detailed Explanations" },
  ];
  const browseSearch = $derived(browseQuery.trim().toLowerCase());
  const browseFiltered = $derived(recordingState.lines.filter((line) =>
    (browseLevel === "all" || line.level === browseLevel) &&
    (!browseSearch || line.text.toLowerCase().includes(browseSearch) ||
      String(line.line_id).includes(browseSearch)),
  ));
  const browseVisible = $derived(browseFiltered.slice(browsePage * browsePageSize, (browsePage + 1) * browsePageSize));
  // Focus targets are used only after explicit recording or line-selection actions.
  // Polling and background status reconciliation never move keyboard focus.
  let lineHeading = $state<HTMLHeadingElement | undefined>(undefined);
  let recordActionButton = $state<HTMLButtonElement | undefined>(undefined);
  let reviewReplayButton = $state<HTMLButtonElement | undefined>(undefined);
  let draftRecoveryButton = $state<HTMLButtonElement | undefined>(undefined);
  let microphoneCheckButton = $state<HTMLButtonElement | undefined>(undefined);
  let personalVoiceHeading = $state<HTMLHeadingElement | undefined>(undefined);
  let voiceLibraryHeading = $state<HTMLHeadingElement | undefined>(undefined);

  // Declare recording ownership before derivations that consume it.
  const isRecording = $derived(recordingState.recording_line_id !== null);
  const pendingLineId = $derived(recordingState.pending_review?.line_id ?? null);
  const selectedOrphanDraft = $derived(
    recordingState.orphaned_drafts.find((draft) => draft.line_id === selectedLineId) ?? null,
  );

  const activeStage = $derived(
    recordingStatusUnknown || isRecording || pendingLineId !== null || recordingState.orphaned_drafts.length > 0
      ? "record"
      : buildStatusUnavailable || buildSnapshot?.active || buildSnapshot?.preview_active
        ? "create"
        : selectedPane === "record"
          ? "record"
          : buildSnapshot?.evaluation_ready
            ? "review"
            : selectedPane === "create" || buildSnapshot?.can_build
              ? "create"
              : "record",
  );
  // Keep recovery and Stop visible even if a second subsystem's status is unknown.
  // Normal operation still shows only the relevant task pane.
  const showRecordPanel = $derived(activeStage === "record" || isRecording || recordingStatusUnknown);
  const showBuildPanel = $derived(
    activeStage !== "record" || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true,
  );
  // A running or uncertain native action cannot disappear behind a different workspace.
  // Improve submission stays on its originating Library surface until the result is known.
  const creationNeedsAttention = $derived(Boolean(
    recordingStatusUnknown || isRecording || pendingLineId !== null ||
    recordingState.orphaned_drafts.length > 0 || buildStatusUnavailable ||
    buildSnapshot?.active || buildSnapshot?.preview_active || buildActionBusy
  ));
  const currentWorkspace = $derived(
    improvementStarting ? "library" : creationNeedsAttention ? "create" : selectedWorkspace
  );
  const libraryOperationBusy = $derived(versionActionBusy || backupActionBusy);
  const improvementBlocked = $derived(previewReadOnly || improvementStarting || busy || libraryOperationBusy ||
    !trainingComputeAllowed || !savedLibraryOpen || savedLibraryBusy || savedLibraryError || !savedLibraryPage ||
    improvementIds.length < 2 || improvementIds.length > 128 ||
    recordingStatusUnknown || isRecording || pendingLineId !== null || buildStatusUnavailable ||
    buildSnapshot?.active === true || buildSnapshot?.preview_active === true || buildSnapshot?.evaluation_ready === true ||
    activeStage === "review" || voiceChangesLocked);
  const acceptedLines = $derived(recordingState.lines.filter((line) => line.accepted));
  const acceptedCount = $derived(acceptedLines.length);
  const minimumProgress = $derived(
    buildSnapshot && buildSnapshot.minimum_duration_ms > 0 && !buildStatusUnavailable
      ? Math.min(100, Math.round(buildSnapshot.accepted_duration_ms / buildSnapshot.minimum_duration_ms * 100))
      : 0,
  );

  function formatRecordingDuration(milliseconds: number): string {
    const seconds = Math.max(0, Math.floor(milliseconds / 1000));
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  }

  function formatReviewTime(milliseconds: number): string {
    const hundredths = Math.floor(Math.max(0, milliseconds) / 10);
    const seconds = Math.floor(hundredths / 100);
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}.${String(hundredths % 100).padStart(2, "0")}`;
  }

  function reviewWarningLabel(code: GuidedReviewInterval["code"]): string {
    switch (code) {
      case "voice_lab:review:possible_clipping":
        return "Peaks close to clipping";
      case "voice_lab:review:long_edge_pause":
        return "Long pause at the edge";
      case "voice_lab:review:possible_room_sound":
        return "Check sound at the quiet edge";
      default:
        return "Listen to this section";
    }
  }


  async function loadSavedLibrary(more = false): Promise<void> {
    if (savedLibraryBusy || (more && !savedLibraryPage?.next_cursor)) return;
    savedLibraryBusy = true;
    try {
      const next = await myVoiceApi.listSavedRecordings(more ? savedLibraryPage?.next_cursor ?? null : null);
      if (disposed) return;
      if (next === null) {
        savedLibraryError = true;
        return;
      }
      savedLibraryPage = more && savedLibraryPage
        ? { ...next, items: [...savedLibraryPage.items, ...next.items] }
        : next;
      if (!more) {
        const valid = new Set(next.items.map(take => take.archive_id));
        improvementTakes = Object.fromEntries(Object.entries(improvementTakes).filter(([, id]) => valid.has(id)));
        improvementAuthorized = false;
      }
      savedLibraryError = false;
    } catch {
      if (!disposed) savedLibraryError = true;
    } finally {
      savedLibraryBusy = false;
    }
  }

  function toggleSavedLibrary(): void {
    // An in-flight Improve submission must remain visible for its native receipt.
    if (improvementStarting) return;
    savedLibraryOpen = !savedLibraryOpen;
    if (savedLibraryOpen) void loadSavedLibrary();
    else { stopReplay(); improvementAuthorized = false; }
  }


  function selectSavedTake(take: SavedRecording): void {
    if (previewReadOnly || improvementStarting || busy || libraryOperationBusy || savedLibraryBusy || savedLibraryError || !savedLibraryPage?.items.some(item => item.archive_id === take.archive_id) || buildSnapshot?.active || buildSnapshot?.preview_active) return;
    if (improvementIds.length >= 128 && improvementTakes[take.line_id] === undefined) return;
    const next = { ...improvementTakes };
    if (next[take.line_id] === take.archive_id) delete next[take.line_id];
    else next[take.line_id] = take.archive_id;
    improvementTakes = next;
    improvementAuthorized = false;
  }

  async function startImprovement(): Promise<void> {
    if (improvementBlocked || !improvementAuthorized) return;
    improvementStarting = true;
    stopAllMyVoiceAudio();
    try {
      const result = await myVoiceBuildApi.improve([...improvementIds], improvementAuthorized);
      if (disposed) return;
      if (result.build.phase === "unavailable" || result.state === "frontend_bridge_error") {
        onNotice("Couldn't confirm whether improvement started. Check My Voice status before trying again.");
        buildStatusUnavailable = true;
        return;
      }
      onNotice(result.message);
      buildSnapshot = result.build;
      if (result.ok) {
        improvementAuthorized = false;
        selectedPane = "create";
        selectedWorkspace = "create";
        buildRefreshRevision += 1;
        void focusWorkspaceAfterSelection("create");
      }
    } catch {
      if (!disposed) {
        buildStatusUnavailable = true;
        onNotice("Couldn't verify the training request. Check status before starting another build.");
      }
    } finally {
      improvementStarting = false;
    }
  }

  function isVoiceReviewActive(): boolean {
    return activeStage === "review";
  }

  async function playSavedRecording(id: string): Promise<void> {
    if (previewReadOnly || busy || libraryOperationBusy || savedLibraryBusy || savedLibraryError || replaying || savedPlayingId || voiceChangesLocked
      || recordingStatusUnknown || isRecording || isVoiceReviewActive()
      || buildSnapshot?.active || buildSnapshot?.preview_active) return;
    stopAllMyVoiceAudio();
    const requestRevision = replayRevision;
    savedPlayingId = id;
    try {
      const bytes = await myVoiceApi.getSavedRecordingAudio(id);
      if (disposed || requestRevision !== replayRevision || savedPlayingId !== id
        || isRecording || recordingStatusUnknown || voiceChangesLocked
        || isVoiceReviewActive()) return;
      if (!bytes) {
        stopReplay();
        onNotice("Couldn't verify this saved recording. The file may need attention.");
        return;
      }
      audioUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      const player = new Audio(audioUrl);
      audio = player;
      replaying = true;
      player.onended = () => {
        if (audio === player && requestRevision === replayRevision) stopReplay();
      };
      player.onerror = () => {
        if (audio === player && requestRevision === replayRevision) {
          stopReplay();
          onNotice("This saved recording couldn't be played.");
        }
      };
      await player.play();
    } catch {
      if (!disposed && requestRevision === replayRevision) {
        stopReplay();
        onNotice("Couldn't play this saved recording. Try again.");
      }
    }
  }

  async function refreshLegacyProtection(): Promise<void> {
    try {
      const status = await myVoiceApi.getLegacyProtection();
      if (disposed) return;
      if (status === null) {
        legacyProtectionUnknown = true;
        return;
      }
      legacyProtection = status;
      legacyProtectionUnknown = false;
    } catch {
      if (!disposed) legacyProtectionUnknown = true;
    }
  }

  async function protectLegacyRecordings(): Promise<void> {
    if (legacyProtectionBusy || busy || voiceChangesLocked || isRecording ||
        pendingLineId !== null || recordingStatusUnknown || buildStatusUnavailable ||
        buildSnapshot?.active || buildSnapshot?.preview_active) return;
    legacyProtectionBusy = true;
    try {
      const result = await myVoiceApi.protectLegacyRecordings();
      if (disposed) return;
      if (!result) {
        legacyProtectionUnknown = true;
        onNotice("Couldn't verify recording protection. Retry status.");
        return;
      }
      legacyProtection = result.report;
      legacyProtectionUnknown = false;
      if (savedLibraryOpen) void loadSavedLibrary();
      onNotice(result.message);
    } catch {
      if (!disposed) {
        legacyProtectionUnknown = true;
        onNotice("Couldn't verify recording protection. Your older files were not intentionally removed.");
      }
    } finally {
      legacyProtectionBusy = false;
    }
  }

  async function refreshVoiceSelection(): Promise<boolean> {
    const requestVersion = ++selectedVoiceReadVersion;
    try {
      const status = await myVoiceBuildApi.getStatus();
      if (disposed || requestVersion !== selectedVoiceReadVersion) return false;
      const verified = status.phase !== "unavailable" && status.selected_voice_kind !== "unknown";
      selectedVoiceVerified = verified;
      if (!verified) return false;
      selectedVoiceKind = status.selected_voice_kind;
      return true;
    } catch {
      if (!disposed && requestVersion === selectedVoiceReadVersion) selectedVoiceVerified = false;
      return false;
    }
  }

  async function verifySelectedVersion(versionId: string): Promise<boolean | null> {
    if (!await refreshVoiceSelection()) return null;
    if (selectedVoiceKind !== "personal") return false;
    // A personal-kind status is not proof of this specific archived version.
    try {
      return await myVoiceBuildApi.verifySelectedVoiceVersion(versionId);
    } catch {
      return null;
    }
  }

  const currentLine = $derived(recordingState.lines.find((line) => line.line_id === selectedLineId) ?? null);
  const selectedAcceptedEvidence = $derived(
    inspectedAcceptedLineId === selectedLineId ? acceptedFileInspection : null,
  );
  // Stage panels stay mounted: Stop, review and uncertain native states remain accessible.

  // Display guidance only. Native My Voice status remains authoritative.
  const nextVoiceStep = $derived(
    recordingStatusUnknown || buildStatusUnavailable
      ? "Recording or training status needs verification. Use Retry status before continuing."
      : isRecording
        ? "Recording in progress. Finish this take before switching steps."
        : pendingLineId !== null || recordingState.orphaned_drafts.length > 0
          ? "Review or recover the unfinished recording before continuing."
          : buildSnapshot?.active
            ? buildSnapshot.phase === "training"
              ? "Training is running. Your current Meeting voice remains unchanged."
              : "Voice creation is in progress. Your current Meeting voice remains unchanged."
            : buildSnapshot?.evaluation_ready
              ? "Preview or save your new voice."
              : buildSnapshot?.can_build
                ? "Recording requirements met. Check training hardware in step 2."
                : acceptedCount > 0
                  ? `${acceptedCount} accepted recording${acceptedCount === 1 ? "" : "s"}. Continue adding clear, varied samples.`
                  : "Record guided English samples, then train and review before using your voice."
  );

  function chooseDefaultLine(next: GuidedRecordingState): void {
    if (next.recording_line_id !== null) {
      selectedLineId = next.recording_line_id;
      return;
    }
    if (next.pending_review) {
      selectedLineId = next.pending_review.line_id;
      return;
    }
    if (selectedLineId !== null && next.lines.some((line) => line.line_id === selectedLineId)) return;
    // Show a preserved orphan first on initial navigation without stealing a
    // line the user deliberately selected during a later status refresh.
    selectedLineId = next.orphaned_drafts[0]?.line_id
      ?? next.lines.find((line) => !line.accepted)?.line_id
      ?? next.lines[0]?.line_id ?? null;
  }

  function applyState(next: GuidedRecordingState): void {
    if (disposed) return;
    // getState creates fresh JSON every time. The Rust PendingDraft ID is
    // stable across harmless reads and changes on Stop/Recovery, even if the
    // new audio has the same line and duration as the previous pending take.
    if (next.recording_line_id !== null
      && recordingState.recording_line_id !== next.recording_line_id) {
      stopAllMyVoiceAudio();
    } else if ((loadingReplay || replaying) &&
      (recordingState.recording_line_id !== next.recording_line_id ||
       recordingState.pending_review_id !== next.pending_review_id)) {
      stopReplay();
    }
    recordingState = next;
    chooseDefaultLine(next);
    onRecordingChange(next.recording_line_id !== null);
  }

  async function checkMicrophone(): Promise<void> {
    if (busy || voiceChangesLocked || buildStatusUnavailable || buildSnapshot?.active || buildSnapshot?.preview_active || recordingStatusUnknown || isRecording || pendingLineId !== null) return;
    busy = true;
    microphoneCheck = "checking";
    microphoneCheckMessage = "Checking the selected microphone...";
    try {
      const settings = await runtimeApi.loadSettings();
      if (disposed) return;
      if (!settings) {
        microphoneCheck = "unavailable";
        microphoneCheckMessage = "Couldn't read the selected microphone. Check Voice & Audio in Settings.";
        return;
      }
      const result = await probeProductAudioDevice("microphone", settings.audio.input_device_id);
      if (disposed) return;
      microphoneCheck = result.ok ? "ready" : "unavailable";
      microphoneCheckMessage = result.ok
        ? `${result.deviceName} responds to audio capture. Record a sample to check its sound quality.`
        : `${result.deviceName} could not be checked. Select a working microphone in Settings → Voice & Audio.`;
    } catch {
      if (!disposed) {
        microphoneCheck = "unavailable";
        microphoneCheckMessage = "Couldn't check the microphone. Check Voice & Audio in Settings.";
      }
    } finally {
      busy = false;
      // The microphone check temporarily disables its button. Restore focus
      // only if the user's original keyboard focus was lost.
      if (!disposed && document.hasFocus()) {
        await tick();
        if (document.activeElement === document.body && microphoneCheckButton && !microphoneCheckButton.disabled) {
          microphoneCheckButton.focus();
        }
      }
    }
  }

  function recordingQualityGuidance(blocker: string): string {
    switch (blocker) {
      case "voice_lab:take_signal_unusable:rejected_silence":
        return "No clear speech was captured. Check your selected microphone, then record this line again.";
      case "voice_lab:take_signal_unusable:severe_clipping":
        return "The recording is distorted or too loud. Lower the microphone level or move farther away, then retry.";
      case "voice_lab:take_signal_unusable:signal_too_low":
        return "The recorded voice is too quiet. Check the microphone level or move closer, then retry.";
      case "voice_lab:take_signal_unusable:dc_offset_too_high":
        return "The microphone signal is unsuitable. Check the microphone connection or select another input, then retry.";
      default:
        return "This recording failed its audio check. Replay it if useful, then record the line again.";
    }
  }

  function recordingReviewAdvice(code: string): string {
    switch (code) {
      case "voice_lab:review:recovered_from_disk":
        return "This Draft was recovered from disk. Replay the entire line and verify the words before choosing Save.";
      case "voice_lab:review:possible_clipping":
        return "Some peaks may sound distorted. Replay the recording; if it sounds harsh, lower the microphone level and retry.";
      case "voice_lab:review:verify_all_words":
        return "This recording is unusually short for this line. Replay it and check that no words were skipped.";
      case "voice_lab:review:long_edge_pause":
        return "There is a long pause at the start or end. Replay it; next time, begin speaking promptly and stop shortly after finishing.";
      case "voice_lab:review:possible_room_sound":
        return "Sound may be noticeable between words. Replay with headphones; if you hear a fan, hum, or room noise, choose a quieter place and retry.";
      default:
        return "Replay this recording carefully before accepting it.";
    }
  }

  function productMessage(result: GuidedRecordingActionResult): string {
    switch (result.state) {
      case "recording":
        return "Recording started. Read the line naturally, then press Stop.";
      case "needs_review":
        return result.message.includes("Recovered")
          ? result.message
          : "Recording stopped. Replay it, then accept it or try the line again.";
      case "accepted":
        return "Recording accepted.";
      case "ready":
        return "Ready for another recording.";
      case "authorization_required":
        return "Confirm that this is your voice, or that you have permission to use it.";
      case "build_active":
        return "Finish or stop My Voice creation before recording more lines.";
      case "review_pending":
        return "Review the current recording before starting another line.";
      case "microphone_in_use":
      case "owner_conflict":
        return "Another TranslateIT action is using the microphone. Finish it, then try again.";
      case "runtime_unavailable":
        return "My Voice can't check the microphone right now. Try again.";
      case "capture_unavailable":
      case "capture_failed":
        return "My Voice couldn't use the microphone. Check the microphone and try again.";
      case "stop_failed":
      case "cleanup_unverified":
        return "My Voice couldn't stop the microphone cleanly. Try again.";
      case "take_unusable":
        return "This recording isn't usable yet. Record the line again.";
      case "recovery_unavailable":
      case "recovery_changed":
      case "draft_recovery_required":
        return result.message;
      case "draft_write_failed":
      case "draft_state_unavailable":
      case "save_failed":
        return "My Voice couldn't save this recording. Try again.";
      case "invalid_line":
      case "line_mismatch":
      case "no_review":
        return "This recording action is no longer current. Choose the line again and try again.";
      case "frontend_bridge_error":
        return "My Voice is unavailable right now. Try again.";
      default:
        return result.ok ? "My Voice action completed." : "My Voice couldn't complete this action. Try again.";
    }
  }

  // A lost mutation response does not prove the backend operation failed.
  // Keep the recording guard closed until a fresh Rust snapshot is verified.
  async function reconcileUncertainRecordingAction(
    message: string,
    acceptedMayHaveChanged = false,
  ): Promise<void> {
    if (disposed) return;
    acceptedFileInspection = null;
    inspectedAcceptedLineId = null;
    recordingStatusUnknown = true;
    stopAllMyVoiceAudio();
    onRecordingChange(true);
    onNotice(message);
    await refresh();
    if (!disposed && acceptedMayHaveChanged && !recordingStatusUnknown) {
      // Accept might have reached Rust. Refresh the read-only consumers;
      // never repeat the mutation to guess whether a take was saved.
      buildRefreshRevision += 1;
      void refreshLegacyProtection();
      if (savedLibraryOpen) void loadSavedLibrary();
    }
  }

  async function applyResult(
    result: GuidedRecordingActionResult,
    acceptedMayHaveChanged = false,
  ): Promise<void> {
    if (disposed) return;
    recordingReadVersion += 1; // Action result is newer than pending reads.
    // Any recording mutation makes a previously inspected filesystem
    // snapshot stale. Never retain its 'verified' label after Save/Retry.
    acceptedFileInspection = null;
    inspectedAcceptedLineId = null;
    if (result.state === "frontend_bridge_error" || !result.recording) {
      await reconcileUncertainRecordingAction(
        "Couldn't verify the recording action. Checking recording status.",
        acceptedMayHaveChanged,
      );
      return;
    }
    recordingStatusUnknown = false;
    applyState(result.recording);
    onNotice(productMessage(result));
  }

  async function refresh(): Promise<void> {
    const requestVersion = ++recordingReadVersion;
    try {
      const next = await myVoiceApi.getState();
      if (disposed || requestVersion !== recordingReadVersion) return;
      if (!next) {
        recordingStatusUnknown = true;
        stopAllMyVoiceAudio();
        onRecordingChange(true);
        onNotice("Couldn't check recording status. Select Retry status.");
        return;
      }
      recordingStatusUnknown = false;
      applyState(next);
    } catch {
      if (!disposed && requestVersion === recordingReadVersion) {
        recordingStatusUnknown = true;
        stopAllMyVoiceAudio();
        onRecordingChange(true);
        onNotice("Couldn't check recording status. Select Retry status.");
      }
    }
  }

  async function retryRecordingStatus(): Promise<void> {
    if (busy || recordingRetrying || !recordingStatusUnknown) return;
    recordingRetrying = true;
    try {
      await refresh();
    } finally {
      recordingRetrying = false;
    }
    // The Retry banner disappears after a verified read. Keep the keyboard
    // reader anchored near the voice workflow, not at document start.
    if (disposed || recordingStatusUnknown || !document.hasFocus()) return;
    await tick();
    if (document.activeElement === document.body) personalVoiceHeading?.focus();
  }

  async function inspectAcceptedFiles(): Promise<void> {
    if (busy || inspectingAcceptedFiles || selectedLineId === null
      || recordingStatusUnknown || isRecording || voiceChangesLocked
      || buildSnapshot?.active || buildSnapshot?.preview_active) return;
    const inspectedLine = selectedLineId;
    inspectingAcceptedFiles = true;
    busy = true;
    acceptedFileInspection = null;
    inspectedAcceptedLineId = null;
    try {
      const report = await myVoiceApi.inspectAcceptedTake(inspectedLine);
      if (disposed) return;
      if (!report || report.line_id !== inspectedLine) {
        onNotice("Couldn't verify the saved WAV files. No recovery action was taken.");
        return;
      }
      inspectedAcceptedLineId = inspectedLine;
      acceptedFileInspection = report;
      if (report.needs_attention) {
        onNotice("Some saved WAV files need attention. The inspection did not move or delete them.");
      }
    } catch {
      if (!disposed) onNotice("Couldn't inspect this recording's archive evidence. Files were unchanged.");
    } finally {
      inspectingAcceptedFiles = false;
      busy = false;
    }
  }

  async function startRecording(): Promise<void> {
    if (busy || voiceChangesLocked || buildStatusUnavailable || buildSnapshot?.active || buildSnapshot?.preview_active || recordingStatusUnknown || selectedLineId === null) return;
    if (selectedOrphanDraft) {
      onNotice("An unfinished Draft already exists for this line. Recover it for review before recording over anything.");
      return;
    }
    microphoneCheck = "idle";
    microphoneCheckMessage = "";
    if (!authorized) {
      onNotice("Confirm that this is your voice, or that you have permission to use it.");
      return;
    }
    // Stop active/in-flight audio in BOTH mounted players synchronously
    // BEFORE the native microphone is allowed to acquire capture ownership.
    stopAllMyVoiceAudio();
    busy = true;
    // Native capture can start before its IPC receipt arrives. Keep the
    // existing shell recording/navigation lock until readback resolves it.
    recordingReadVersion++;
    onRecordingChange(true);
    try {
      selectedPane = "record";
      await applyResult(await myVoiceApi.startTake(selectedLineId, authorized));
    } catch {
      await reconcileUncertainRecordingAction(
        "Couldn't confirm whether recording started. Checking recording status.",
      );
    } finally {
      busy = false;
    }
  }

  async function stopRecording(): Promise<void> {
    if (busy || recordingState.recording_line_id === null) return;
    busy = true;
    try {
      const result = await myVoiceApi.stopTake(recordingState.recording_line_id);
      await applyResult(result);
      if (result.recording?.pending_review && result.state === "needs_review") {
        // Stop is replaced by Replay; give keyboard users a stable next action.
        busy = false;
        await tick();
        if (!disposed) reviewReplayButton?.focus();
      }
    } catch {
      await reconcileUncertainRecordingAction(
        "Couldn't confirm whether recording stopped. Checking recording status.",
      );
    } finally {
      busy = false;
    }
  }

  async function recoverTake(): Promise<void> {
    if (busy || replaying || recordingStatusUnknown || selectedLineId === null
      || isRecording || pendingLineId !== null || !selectedOrphanDraft?.pair_present
      || buildStatusUnavailable || buildSnapshot?.active || buildSnapshot?.preview_active
      || voiceChangesLocked || !authorized) return;
    stopReplay();
    busy = true;
    recoveringDraft = true;
    try {
      const recovered = await myVoiceApi.recoverTake(selectedLineId, authorized);
      await applyResult(recovered);
      if (recovered.ok && recovered.recording?.pending_review) {
        busy = false;
        await tick();
        if (!disposed) reviewReplayButton?.focus();
      }
    } catch {
      await reconcileUncertainRecordingAction(
        "Couldn't verify Draft recovery. Checking current review ownership before another action.",
      );
    } finally {
      busy = false;
      recoveringDraft = false;
      // On failure the recovery button can disappear or become disabled.
      // Do not steal focus if the user moved to another control.
      if (!disposed && document.hasFocus()) {
        await tick();
        if (document.activeElement === document.body) {
          if (recordingState.pending_review && reviewReplayButton && !reviewReplayButton.disabled) {
            reviewReplayButton.focus();
          } else if (!recordingStatusUnknown && selectedOrphanDraft?.pair_present
            && draftRecoveryButton && !draftRecoveryButton.disabled) {
            draftRecoveryButton.focus();
          } else {
            lineHeading?.focus();
          }
        }
      }
    }
  }

  async function retryTake(): Promise<void> {
    if (busy || recordingStatusUnknown || pendingLineId === null) return;
    stopReplay();
    busy = true;
    try {
      const result = await myVoiceApi.retryTake(pendingLineId);
      await applyResult(result);
      if (result.ok && result.recording && !result.recording.pending_review) {
        busy = false;
        await tick();
        if (!disposed) recordActionButton?.focus();
      }
    } catch {
      await reconcileUncertainRecordingAction(
        "Couldn't confirm whether the pending recording was discarded. Checking recording status.",
      );
    } finally {
      busy = false;
    }
  }

  async function acceptTake(): Promise<void> {
    if (busy || buildStatusUnavailable || buildSnapshot?.active || buildSnapshot?.preview_active || recordingStatusUnknown || pendingLineId === null || recordingState.pending_review?.quality_blocker) return;
    stopReplay();
    busy = true;
    try {
      const acceptedLineId = pendingLineId;
      const result = await myVoiceApi.acceptTake(acceptedLineId);
      await applyResult(result, true);
      if (result.ok && result.recording) {
        // Keep the recording workspace stable after an explicit Accept.
        // The backend may already permit Create; the user controls that transition.
        selectedPane = "record";
        buildRefreshRevision += 1;
        void refreshLegacyProtection();
        if (savedLibraryOpen) void loadSavedLibrary();
        selectedLineId = result.recording.lines.find((line) => !line.accepted)?.line_id ?? acceptedLineId;
        busy = false;
        await tick();
        if (!disposed) recordActionButton?.focus();
      }
    } catch {
      await reconcileUncertainRecordingAction(
        "Couldn't confirm whether the recording was saved. Checking recording status.",
        true,
      );
    } finally {
      busy = false;
    }
  }

  async function skipLine(): Promise<void> {
    if (busy || recordingStatusUnknown || replaying || isRecording || recordingState.pending_review !== null || selectedLineId === null) return;

    const currentIndex = recordingState.lines.findIndex((line) => line.line_id === selectedLineId);
    if (currentIndex < 0) return;

    const laterLines = recordingState.lines.slice(currentIndex + 1);
    const nextLine = laterLines.find((line) => !line.accepted) ?? laterLines[0] ?? null;
    if (!nextLine) {
      onNotice("This is the last recording line. Choose another line from the list if you want to continue.");
      return;
    }

    selectedLineId = nextLine.line_id;
    onNotice("Skipped this line. You can come back to it anytime.");
    await tick();
    if (!disposed) lineHeading?.focus();
  }

  async function chooseBrowseLine(lineId: number): Promise<void> {
    if (busy || recordingStatusUnknown || replaying || isRecording || recordingState.pending_review !== null) return;
    selectedLineId = lineId;
    browseLinesOpen = false;
    // The selected row disappears when the disclosure closes.
    await tick();
    if (!disposed) lineHeading?.focus();
  }

  function stopReplay(): void {
    replayRevision += 1;
    if (audio) {
      audio.onended = null;
      audio.onerror = null;
      audio.pause();
    }
    audio = null;
    replaying = false;
    loadingReplay = false;
    savedPlayingId = null;
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = null;
  }

  // The child remains mounted while its panel is hidden. Component exports
  // let the page stop it directly; the child only owns its own Audio element.
  function stopAllMyVoiceAudio(): void {
    stopReplay();
    buildPlaybackOwner?.stopPlayback();
    meetingVoice?.stopPreview();
  }

  $effect(() => {
    if (voiceChangesLocked || recordingStatusUnknown || buildStatusUnavailable) {
      untrack(stopAllMyVoiceAudio);
    }
  });

  async function focusWorkspaceAfterSelection(destination: VoiceWorkspace): Promise<void> {
    // Only an explicit user task switch (or successful explicit Improve) moves focus.
    // Native polling must never scroll the user's current position.
    await tick();
    if (disposed || currentWorkspace !== destination || !document.hasFocus()) return;
    const heading = destination === "create" ? personalVoiceHeading : voiceLibraryHeading;
    heading?.focus({ preventScroll: true });
    heading?.scrollIntoView({ block: "start", behavior: "auto" });
  }

  function selectWorkspace(destination: VoiceWorkspace): void {
    if (busy || libraryOperationBusy || (creationNeedsAttention && destination !== "create") ||
        (improvementStarting && destination !== "library")) return;
    // Presentation switch only: no native start/approval/voice selection.
    if (destination !== currentWorkspace) stopAllMyVoiceAudio();
    selectedWorkspace = destination;
    if (destination === "library") {
      authorized = false;
      if (savedLibraryOpen) void loadSavedLibrary();
    }
    void focusWorkspaceAfterSelection(destination);
  }

  function requestVoicePermission(): void {
    if (previewReadOnly || busy || libraryOperationBusy || improvementStarting || voiceChangesLocked || isRecording || pendingLineId !== null || consentDialog?.open) return;
    if (currentWorkspace === "library" && buildSnapshot?.evaluation_ready) {
      selectedPane = "review";
      selectWorkspace("create");
      return;
    }
    consentIntent = "record";
    consentChecked = false;
    consentDialog?.showModal();
  }

  function requestImprovementPermission(): void {
    if (improvementBlocked || consentDialog?.open) return;
    consentIntent = "improve";
    consentChecked = false;
    consentDialog?.showModal();
  }

  function confirmVoicePermission(): void {
    if (!consentChecked || previewReadOnly || voiceChangesLocked || busy || libraryOperationBusy || improvementStarting || isRecording || pendingLineId !== null) return;
    if (consentIntent === "improve") {
      if (improvementBlocked) return;
      improvementAuthorized = true;
      consentDialog?.close();
      void startImprovement();
      return;
    }
    authorized = true;
    consentDialog?.close();
    if (currentWorkspace === "library") {
      selectedPane = "record";
      selectWorkspace("create");
    } else {
      void tick().then(() => recordActionButton?.focus());
    }
  }

  async function listenAcceptedLine(lineId: number): Promise<void> {
    if (previewReadOnly || busy || recordingStatusUnknown || replaying || loadingReplay || isRecording || pendingLineId !== null || voiceChangesLocked) return;
    if (!acceptedLines.some(line => line.line_id === lineId)) return;
    selectedLineId = lineId;
    await replayTake();
  }

  function openCreationStage(pane: "record" | "create" | "review"): void {
    // The native owner decides whether a stage can be used. Stage switching
    // never starts recording, training, or approves a candidate.
    if (buildActionBusy) return;
    stopAllMyVoiceAudio();
    selectedPane = pane;
  }

  async function replayTake(startMs: number | null = null): Promise<void> {
    if (previewReadOnly || busy || voiceChangesLocked || buildStatusUnavailable || recordingStatusUnknown || loadingReplay || isRecording
      || selectedLineId === null || (replaying && startMs === null)) return;
    const lineId = selectedLineId;
    const review = recordingState.pending_review;
    const pendingForThisLine = review?.line_id === lineId;
    const expectedReviewId = pendingForThisLine ? recordingState.pending_review_id : null;
    // A pending draft requires its Rust owner ID; null is for accepted takes.
    // Never seek to an interval from an unverified or changed pending review.
    if (pendingForThisLine && !expectedReviewId) return;
    if (startMs !== null && (!review || !pendingForThisLine || !expectedReviewId
      || !Number.isInteger(startMs) || startMs < 0 || startMs >= review.duration_ms)) return;
    stopAllMyVoiceAudio();
    const requestRevision = replayRevision;
    loadingReplay = true;
    try {
      const bytes = await myVoiceApi.getTakeAudio(lineId, expectedReviewId);
      if (disposed || requestRevision !== replayRevision || selectedLineId !== lineId
        || voiceChangesLocked || buildStatusUnavailable || recordingStatusUnknown || recordingState.recording_line_id !== null
        || recordingState.pending_review_id !== expectedReviewId) return;
      if (!bytes) {
        onNotice("This recording isn't available for replay yet.");
        return;
      }
      audioUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      const track = new Audio(audioUrl);
      audio = track;
      if (startMs !== null) track.currentTime = startMs / 1000;
      track.onended = () => { if (audio === track) stopReplay(); };
      track.onerror = () => {
        if (audio === track) {
          stopReplay();
          onNotice("The recorded take couldn't be played.");
        }
      };
      loadingReplay = false;
      replaying = true;
      await track.play();
      if (audio === track && requestRevision === replayRevision) {
        onNotice(startMs === null ? "Playing the recorded take."
          : `Playing from ${formatReviewTime(startMs)}.`);
      }
    } catch {
      if (!disposed && requestRevision === replayRevision) {
        stopReplay();
        onNotice("The recorded take couldn't be played.");
      }
    } finally {
      if (requestRevision === replayRevision) loadingReplay = false;
    }
  }

  onMount(() => {
    disposed = false;
    // Preview never queries native recording, voice, storage or hardware status.
    if (previewReadOnly) return;
    void refresh();
    void refreshVoiceSelection();
    void refreshLegacyProtection();
    return () => {
      disposed = true;
      selectedVoiceReadVersion += 1;
      recordingReadVersion += 1;
      stopAllMyVoiceAudio();
      onRecordingChange(false);
    };
  });
</script>

<section class="ti-page ti-voice-page">
  {#if currentWorkspace === "library"}
    <header class="ti-page-header flex-wrap items-center">
      <div>
        <h2 class="ti-page-title">My Voice</h2>
        <p class="ti-page-copy">Create and manage your personal voice.</p>
      </div>
      <button type="button" class="ti-button" disabled={previewReadOnly || creationNeedsAttention || improvementStarting || busy || libraryOperationBusy || voiceChangesLocked}
        onclick={requestVoicePermission}><Mic size={16} aria-hidden="true"/> {buildSnapshot?.evaluation_ready ? "Return to Review" : "Create Voice"}</button>
    </header>
  {/if}
  <dialog bind:this={consentDialog} class="ti-panel fixed inset-0 m-auto w-[calc(100%_-_32px)] max-w-[520px] p-0 text-[var(--ti-text)] backdrop:bg-[var(--ti-overlay)]"
    aria-labelledby="voice-consent-title" onclose={() => { consentChecked = false; }}>
    <header class="ti-settings-panel-head">
      <h3 id="voice-consent-title" class="ti-settings-panel-title"><Mic size={18} aria-hidden="true"/> Use Your Voice</h3>
    </header>
    <div class="ti-settings-panel-body">
      <p class="m-0 text-sm">{consentIntent === "improve" ? "Create an improved voice from the selected recordings." : "Create a personal voice for spoken translations."}</p>
      <label class="flex items-start gap-3 text-sm">
        <input type="checkbox" class="mt-0.5 size-5 shrink-0 accent-[var(--ti-accent)]" bind:checked={consentChecked}/>
        <span>{consentIntent === "improve" ? "I confirm these recordings are mine or I have permission to use them." : "I confirm this is my voice or I have permission to use it."}</span>
      </label>
    </div>
    <footer class="flex flex-wrap justify-end gap-2 border-t border-[var(--ti-border)] p-4">
      <button type="button" class="ti-button ti-button-secondary" onclick={() => consentDialog?.close()}>Cancel</button>
      <button type="button" class="ti-button" disabled={!consentChecked || voiceChangesLocked || busy || libraryOperationBusy || (consentIntent === "improve" && improvementBlocked)} onclick={confirmVoicePermission}>Continue</button>
    </footer>
  </dialog>
  {#if creationNeedsAttention}
    <p class="m-0 text-[13px] leading-5 text-[var(--ti-warning)]" role="status">
      Recording, training or recovery needs attention. Finish or verify that work before switching areas.
    </p>
  {:else if improvementStarting}
    <p class="m-0 text-[13px] leading-5 text-[var(--ti-warning)]" role="status">
      Checking the Improve request. Voice Library remains available until its outcome is confirmed.
    </p>
  {/if}

  <section id="my-voice-create-view" hidden={currentWorkspace !== "create"} aria-label="Create My Voice workspace">
  <button type="button" class="ti-button ti-button-secondary mb-4" disabled={creationNeedsAttention || improvementStarting || busy || libraryOperationBusy} onclick={() => selectWorkspace("library")}><ArrowLeft size={16} aria-hidden="true"/> My Voice</button>
  {#if recordingStatusUnknown}
    <div class="flex flex-wrap items-center justify-between gap-3 rounded-[var(--ti-radius-md)] border border-[var(--ti-warning-border)] p-4">
      <p class="m-0 text-sm text-[var(--ti-warning)]" role="alert">Couldn't verify recording status. The last confirmed state was kept.</p>
      <button type="button" class="ti-button ti-button-secondary" aria-busy={recordingRetrying}
        disabled={busy || recordingRetrying} onclick={() => void retryRecordingStatus()}>{recordingRetrying ? "Checking..." : "Retry status"}</button>
    </div>
  {/if}

  <section class="pt-2" aria-labelledby="my-voice-create-title">
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div class="min-w-0 flex-1">
        <h3 id="my-voice-create-title" class="ti-page-title"
          tabindex="-1" bind:this={personalVoiceHeading}>Create Voice</h3>
        <p class="mb-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
          Record, create and save your personal voice.
        </p>
      </div>

    </div>
    {#if acceptedCount > 0 || isRecording || pendingLineId !== null ||
        recordingState.orphaned_drafts.length > 0 || recordingStatusUnknown || buildStatusUnavailable ||
        buildSnapshot?.active || buildSnapshot?.evaluation_ready}
      <p class="mb-0 mt-3 text-[13px] leading-5 text-[var(--ti-text-muted)]" role="status">{nextVoiceStep}</p>
    {/if}
    <nav class="mt-4 flex min-w-0 flex-nowrap items-center gap-2 overflow-x-auto pb-1" aria-label="My Voice creation stages">
      <button type="button" aria-current={activeStage === "record" ? "step" : undefined}
        class={activeStage === "record" ? "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-[var(--ti-brand)] bg-[var(--ti-surface-raised)] px-4 text-[13px] font-semibold text-[var(--ti-text)]" : "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-transparent px-4 text-[13px] font-medium text-[var(--ti-text-muted)] hover:bg-[var(--ti-surface-soft)] hover:text-[var(--ti-text)]"}
        disabled={busy || buildActionBusy || recordingStatusUnknown || isRecording || pendingLineId !== null}
        onclick={() => openCreationStage("record")}>1. Record</button>
      <ChevronRight size={14} class="shrink-0 text-[var(--ti-text-soft)]" aria-hidden="true" />
      <button type="button" aria-current={activeStage === "create" ? "step" : undefined}
        class={activeStage === "create" ? "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-[var(--ti-brand)] bg-[var(--ti-surface-raised)] px-4 text-[13px] font-semibold text-[var(--ti-text)]" : "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-transparent px-4 text-[13px] font-medium text-[var(--ti-text-muted)] hover:bg-[var(--ti-surface-soft)] hover:text-[var(--ti-text)]"}
        disabled={busy || buildActionBusy || recordingStatusUnknown || buildStatusUnavailable || isRecording || pendingLineId !== null || buildSnapshot?.active === true || buildSnapshot?.preview_active === true || buildSnapshot?.evaluation_ready === true}
        onclick={() => openCreationStage("create")}>2. Create</button>
      <ChevronRight size={14} class="shrink-0 text-[var(--ti-text-soft)]" aria-hidden="true" />
      <button type="button" aria-current={activeStage === "review" ? "step" : undefined}
        class={activeStage === "review" ? "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-[var(--ti-brand)] bg-[var(--ti-surface-raised)] px-4 text-[13px] font-semibold text-[var(--ti-text)]" : "inline-flex min-h-10 shrink-0 items-center rounded-[var(--ti-radius-md)] border border-transparent px-4 text-[13px] font-medium text-[var(--ti-text-muted)] hover:bg-[var(--ti-surface-soft)] hover:text-[var(--ti-text)]"}
        disabled={busy || buildActionBusy || recordingStatusUnknown || buildStatusUnavailable || isRecording || pendingLineId !== null || buildSnapshot?.active === true || !buildSnapshot?.evaluation_ready}
        onclick={() => openCreationStage("review")}>3. Review &amp; Save</button>
    </nav>


  <section id="my-voice-create-workspace"
    class="pt-4" aria-labelledby="my-voice-create-title">
    {#if showRecordPanel && showBuildPanel}
      <p role="status" class="mb-0 mt-4 text-sm leading-6 text-[var(--ti-warning)]">A status check needs attention. Use Stop or Retry status where available before continuing.</p>
    {/if}
    <div class="mt-4" hidden={!showRecordPanel}>
      <div class="grid grid-cols-1 gap-4">
        <div class="grid min-w-0 items-start gap-4 lg:grid-cols-[minmax(0,3fr)_minmax(220px,1fr)]">
        <article class="ti-panel min-w-0 p-4 sm:p-6" aria-labelledby="my-voice-record-title">
          <div class="flex min-w-0 flex-wrap items-start justify-between gap-3">
            <div class="min-w-0">
              <h4 id="my-voice-record-title" class="m-0 text-[17px] font-semibold">Record your voice</h4>
              <p class="m-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
                Read aloud at your natural pace.
              </p>
            </div>
          </div>

          {#if !authorized && !isRecording && pendingLineId === null}
            <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
              <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">Confirm voice permission before recording.</p>
              <button type="button" class="ti-button ti-button-secondary" disabled={busy || voiceChangesLocked} onclick={requestVoicePermission}>Confirm permission</button>
            </div>
          {/if}

          {#if buildSnapshot?.evaluation_ready}
            <p class="mb-0 mt-4 text-[13px] leading-5 text-[var(--ti-warning)]">Replacing an accepted recording will invalidate the current voice review. You can create and review another candidate afterward.</p>
          {/if}

          {#if currentLine}
            <div class="mt-6 min-w-0 py-3">
              <div class="flex items-center justify-between gap-3">
                <h5 class="ti-field-label m-0" tabindex="-1" bind:this={lineHeading} aria-live="polite">Line {currentLine.line_id}</h5>
                {#if currentLine.accepted}
                  <span class="flex items-center gap-1.5 text-[13px] font-semibold text-[var(--ti-success)]"><Check size={14} />Saved</span>
                {/if}
              </div>
              <p class="mb-0 mt-4 whitespace-pre-wrap break-words text-[22px] font-normal leading-8 sm:text-[24px] sm:leading-9">{currentLine.text}</p>

            </div>
            {#if selectedAcceptedEvidence}
              <section class="mt-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] p-4"
                aria-label="Accepted recording archive inspection">
                <strong class="text-sm font-semibold">
                  {selectedAcceptedEvidence.needs_attention ? "Saved WAVs need attention" : "Archive evidence checked"}
                </strong>
                <p class="mt-2 text-sm text-[var(--ti-text-muted)]">{selectedAcceptedEvidence.note}</p>
                {#each selectedAcceptedEvidence.verified_pairs as match}
                  <p class="mt-2 text-sm text-[var(--ti-text-muted)]">
                    Verified archive pair: {match.canonical_location} canonical + {match.native_location} native-rate
                  </p>
                {/each}
                {#each selectedAcceptedEvidence.unverified_files as name}
                  <p class="mt-2 text-sm text-[var(--ti-warning)]">Unverified WAV: {name}</p>
                {/each}
                {#if selectedAcceptedEvidence.previous_backup_present}
                  <p class="mt-2 text-sm text-[var(--ti-warning)]">
                    An earlier .wav.previous backup remains. Do not overwrite or remove it without verified recovery.
                  </p>
                {/if}
                {#if selectedAcceptedEvidence.verification_incomplete}
                  <p class="mt-2 text-sm text-[var(--ti-warning)]">
                    Some archive checks could not complete; no unmatched file should be treated as recovered.
                  </p>
                {/if}
              </section>
            {/if}
            {#if recordingState.draft_recovery_error}
              <p role="alert" class="mt-4 break-words text-[13px] leading-5 text-[var(--ti-warning)]">
                Couldn't verify unfinished Draft files: {recordingState.draft_recovery_error}
              </p>
            {/if}
            {#if selectedOrphanDraft && !recordingState.pending_review}
              <div class="mt-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-warning-border)] bg-[var(--ti-warning-surface)] p-4"
                role="group" aria-label="Unfinished Draft recovery" aria-busy={recoveringDraft}>
                <strong class="text-sm font-semibold">
                  {selectedOrphanDraft.pair_present ? "Unfinished recording found" : "Unfinished Draft needs attention"}
                </strong>
                <p class="mt-1 break-words text-[13px] leading-5 text-[var(--ti-text-muted)]">{selectedOrphanDraft.note}</p>
                {#if selectedOrphanDraft.pair_present}
                  {#if !authorized}
                    <p class="mt-2 text-[13px] leading-5 text-[var(--ti-warning)]">
                      Confirm voice permission to enable recovery.
                    </p>
                  {/if}
                  <button type="button" class="ti-button ti-button-secondary mt-3"
                    bind:this={draftRecoveryButton} aria-busy={recoveringDraft}
                    aria-describedby="myvoice-draft-recovery-hint"
                    disabled={busy || recordingStatusUnknown || isRecording || voiceChangesLocked || !authorized
                      || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true}
                    onclick={() => void recoverTake()}>
                    <RotateCcw size={15} /><span>{recoveringDraft ? "Checking Draft..." : "Recover for review"}</span>
                  </button>
                  <p id="myvoice-draft-recovery-hint" class="mt-2 text-[13px] leading-5 text-[var(--ti-text-muted)]">
                    Recovery verifies both WAVs. It does not save or train a voice automatically.
                  </p>
                {/if}
              </div>
            {/if}
            {#if recordingState.pending_review && pendingLineId === currentLine.line_id}
              <div class={recordingState.pending_review.quality_blocker
                ? "mt-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-danger-border)] p-4"
                : "mt-4 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] p-4"}>
                <strong class="text-sm font-semibold">{recordingState.pending_review.quality_blocker ? "Recording needs another take" : (recordingState.pending_review.review_advice?.length ? "Check this recording" : "Listen before saving")}</strong>
                <p class={recordingState.pending_review.quality_blocker ? "mb-0 mt-1 text-sm leading-5 text-[var(--ti-danger)]" : "mb-0 mt-1 text-sm leading-5 text-[var(--ti-text-muted)]"}>
                  {recordingState.pending_review.quality_blocker
                    ? recordingQualityGuidance(recordingState.pending_review.quality_blocker)
                    : "Listen once. Keep it only if the voice sounds clear and natural."}
                </p>
                {#if !recordingState.pending_review.quality_blocker}
                  {#each recordingState.pending_review.review_advice ?? [] as advice}
                    <p class="mb-0 mt-2 text-sm leading-5 text-[var(--ti-warning)]">{recordingReviewAdvice(advice)}</p>
                  {/each}
                {/if}
                {#if recordingState.pending_review.warning_intervals?.length}
                  <div class="mt-4 border-t border-[var(--ti-border)] pt-3">
                    <p class="mb-0 text-sm font-semibold">Listen at these moments</p>
                    <p class="mb-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
                      Signal-based hints only; they do not prove noise or missing words. Replay the full line before saving.
                    </p>
                    <div class="mt-2 flex flex-wrap gap-2">
                      {#each recordingState.pending_review.warning_intervals as warning (warning.code + ":" + warning.start_ms + ":" + warning.end_ms)}
                        <button type="button" class="ti-button ti-button-secondary text-[13px]"
                          disabled={busy || voiceChangesLocked || buildStatusUnavailable || recordingStatusUnknown || loadingReplay}
                          aria-label={`Replay from ${formatReviewTime(warning.start_ms)}: ${reviewWarningLabel(warning.code)}`}
                          onclick={() => void replayTake(warning.start_ms)}>
                          <Play size={13} />
                          <span>{formatReviewTime(warning.start_ms)}–{formatReviewTime(warning.end_ms)} · {reviewWarningLabel(warning.code)}</span>
                        </button>
                      {/each}
                    </div>
                    {#if recordingState.pending_review.warning_intervals_truncated}
                      <p class="mb-0 mt-2 text-[13px] text-[var(--ti-warning)]">Only the first 12 detected moments are shown. Listen to the entire recording as well.</p>
                    {/if}
                  </div>
                {/if}
              </div>
            {/if}
            <div class="mt-5 flex min-w-0 flex-wrap items-center gap-3" role="group" aria-label="Recording actions">
              {#if isRecording && recordingState.recording_line_id === currentLine.line_id}
                <button type="button" class="ti-button ti-button-danger w-full sm:w-auto" disabled={busy} onclick={() => void stopRecording()}>
                  <Square size={15} fill="currentColor" /><span>{busy ? "Stopping..." : "Stop recording"}</span>
                </button>
                <span role="status" class="flex items-center gap-2 text-sm text-[var(--ti-danger)]"><span class="size-2 animate-pulse rounded-full bg-current"></span>Recording</span>
              {:else if recordingState.pending_review && pendingLineId === currentLine.line_id}
                <button type="button" class="ti-button ti-button-secondary" bind:this={reviewReplayButton} disabled={busy || voiceChangesLocked || buildStatusUnavailable || recordingStatusUnknown || replaying || loadingReplay} onclick={() => void replayTake()}>
                  <Play size={15} /><span>{loadingReplay ? "Loading audio..." : replaying ? "Playing..." : "Replay"}</span>
                </button>
                <button type="button" class={recordingState.pending_review.quality_blocker ? "ti-button w-full sm:w-auto" : "ti-button ti-button-secondary"} disabled={busy || recordingStatusUnknown} onclick={() => void retryTake()}>
                  <RotateCcw size={15} /><span>Record again</span>
                </button>
                {#if !recordingState.pending_review.quality_blocker}
                  <button type="button" class="ti-button w-full sm:w-auto" disabled={busy || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true || recordingStatusUnknown} onclick={() => void acceptTake()}>
                    <Check size={15} /><span>{busy ? "Saving..." : "Save this recording"}</span>
                  </button>
                {/if}
              {:else}
                <button type="button" class="ti-button w-full sm:w-auto" bind:this={recordActionButton} disabled={busy || voiceChangesLocked || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true || recordingStatusUnknown || !authorized || selectedOrphanDraft !== null} onclick={() => void startRecording()}>
                  <Mic size={15} /><span>{currentLine.accepted ? "Record again" : "Record"}</span>
                </button>
                <button type="button" class="ti-button ti-button-secondary" disabled={busy || recordingStatusUnknown || replaying} onclick={() => void skipLine()}>
                  <SkipForward size={15} /><span>Skip</span>
                </button>
                {#if currentLine.accepted}
                  <button type="button" class="ti-button ti-button-secondary" disabled={busy || recordingStatusUnknown || replaying} onclick={() => void replayTake()}>
                    <Play size={15} /><span>{replaying ? "Playing..." : "Replay saved"}</span>
                  </button>
                {/if}
              {/if}
            </div>
          {:else}
            <div class="mt-5 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] p-5 text-sm text-[var(--ti-text-muted)]">Recording lines are unavailable. Retry status.</div>
          {/if}
              <details class="mt-5 border-t border-[var(--ti-border)] pt-3">
                <summary class="min-h-10 cursor-pointer py-2 text-[13px] font-medium text-[var(--ti-text-muted)] hover:text-[var(--ti-text)]">Recording diagnostics</summary>
                <div class="pt-1">
                  <button type="button" class="ti-button ti-button-secondary text-[13px]"
                disabled={busy || inspectingAcceptedFiles || recordingStatusUnknown || isRecording
                  || voiceChangesLocked || buildSnapshot?.active === true || buildSnapshot?.preview_active === true}
                onclick={() => void inspectAcceptedFiles()}>
                {inspectingAcceptedFiles ? "Checking saved WAVs..." : "Inspect Save files"}
              </button>
              <p class="mt-2 text-[13px] text-[var(--ti-text-muted)]">
                Read-only check of accepted WAVs, previous backups, Draft files and immutable archives.
              </p>

                </div>
              </details>
        </article>
          <aside class="ti-panel grid min-w-0 content-start gap-3 p-4" aria-label="Microphone check">
            <div class="min-w-0 flex-1">
              <strong class="flex items-center gap-2 text-[15px] font-semibold"><Mic size={18} aria-hidden="true"/> Microphone</strong>
              <p class="m-0 mt-1 text-[12px] text-[var(--ti-text-muted)]">Check your input before recording.</p>
            </div>
            <button type="button" class="ti-button ti-button-secondary justify-self-start" bind:this={microphoneCheckButton} aria-busy={microphoneCheck === "checking"} disabled={busy || voiceChangesLocked || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true || recordingStatusUnknown || isRecording || pendingLineId !== null} onclick={() => void checkMicrophone()}>
              <Mic size={15} /><span>{microphoneCheck === "checking" ? "Checking..." : "Check microphone"}</span>
            </button>
            {#if microphoneCheck !== "idle"}
              <p role={microphoneCheck === "unavailable" ? "alert" : "status"}
                class={microphoneCheck === "unavailable" ? "m-0 w-full text-[12px] leading-5 text-[var(--ti-danger)]" : "m-0 w-full text-[12px] leading-5 text-[var(--ti-text-muted)]"}>
                {microphoneCheckMessage}
              </p>
            {/if}
          </aside>
        </div>
          <div class="ti-panel min-w-0 p-4 sm:p-5" aria-label="Recording progress">
            <h4 class="m-0 mb-3 text-[16px] font-semibold">Recording Progress</h4>
            {#if buildSnapshot && !buildStatusUnavailable}
              <div class="flex min-w-0 flex-wrap items-center justify-between gap-2">
                <span class="text-[13px] font-medium tabular-nums">
                  {formatRecordingDuration(buildSnapshot.accepted_duration_ms)}
                  <span class="font-normal text-[var(--ti-text-muted)]">
                    / {formatRecordingDuration(buildSnapshot.minimum_duration_ms)} minimum
                  </span>
                </span>
                {#if buildSnapshot.can_build}
                  <span class="text-[12px] font-semibold text-[var(--ti-success)]">Recording requirements met</span>
                {:else}
                  <span class="text-[12px] text-[var(--ti-text-muted)]">Collecting samples</span>
                {/if}
              </div>
              <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-[var(--ti-border)]"
                role="progressbar" aria-label="Minimum recording duration"
                aria-valuemin="0" aria-valuemax="100" aria-valuenow={minimumProgress}
                aria-valuetext={formatRecordingDuration(buildSnapshot.accepted_duration_ms) + " of " + formatRecordingDuration(buildSnapshot.minimum_duration_ms) + " minimum"}>
                <div class="h-full rounded-full bg-[var(--ti-accent)]" style:width={minimumProgress + "%"}></div>
              </div>
              <p class="m-0 mt-2 text-[13px] text-[var(--ti-text-muted)]">{buildSnapshot.accepted_take_count} recordings saved</p>
              {#if buildSnapshot.evaluation_ready && !isRecording && pendingLineId === null}
                <button type="button" class="ti-button ti-button-secondary mt-3"
                  disabled={busy || recordingStatusUnknown}
                  onclick={() => openCreationStage("review")}>Continue to Review</button>
              {:else if buildSnapshot.can_build && !buildSnapshot.active && !isRecording && pendingLineId === null}
                <button type="button" class="ti-button ti-button-secondary mt-3"
                  disabled={busy || voiceChangesLocked || recordingStatusUnknown}
                  onclick={() => openCreationStage("create")}>Continue to Create</button>
              {/if}
            {:else}
              <p class="m-0 text-[13px] text-[var(--ti-text-muted)]" role="status">Checking saved recording progress…</p>
            {/if}
          </div>
        <details class="ti-panel min-w-0 p-4 sm:p-5">
          <summary class="cursor-pointer text-[16px] font-semibold">Saved Recordings <span class="ml-2 text-[13px] font-normal text-[var(--ti-text-muted)]">{acceptedCount} saved</span></summary>
          {#if acceptedCount === 0}
            <p class="mb-0 mt-3 text-sm text-[var(--ti-text-muted)]">No saved recordings.</p>
          {:else}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need access to scroll this list.) -->
            <div class="mt-3 max-h-[260px] divide-y divide-[var(--ti-border)] overflow-y-auto" role="region" aria-label="Accepted recording lines" tabindex="0">
              {#each acceptedLines as line (line.line_id)}
                <div class="flex min-w-0 items-center gap-3 py-3">
                  <div class="min-w-0 flex-1"><strong class="block text-sm">Line {line.line_id}</strong><p class="m-0 mt-1 break-words text-[13px] text-[var(--ti-text-muted)]">{line.text}</p></div>
                  <button type="button" class="ti-button ti-button-secondary shrink-0" aria-label={`Listen to saved Line ${line.line_id}`}
                    disabled={busy || voiceChangesLocked || recordingStatusUnknown || isRecording || pendingLineId !== null || replaying || loadingReplay}
                    onclick={() => void listenAcceptedLine(line.line_id)}><Play size={16} aria-hidden="true"/> Listen</button>
                </div>
              {/each}
            </div>
          {/if}
        </details>
        <section class="ti-panel min-w-0" aria-label="Additional recording lines">
          <div class="px-4 py-3">
            <details bind:open={browseLinesOpen}>
              <summary class="min-h-10 cursor-pointer py-2 text-[13px] font-semibold">Browse lines <span class="ml-1 text-[13px] font-normal text-[var(--ti-text-muted)]">({acceptedCount} saved)</span></summary>
              <p class="mb-2 mt-2 text-[13px] leading-5 text-[var(--ti-text-muted)]">Choose what feels natural. You don't have to record all {recordingState.lines.length} sentences.</p>
              <div class="space-y-2">
                <label class="block text-[13px] text-[var(--ti-text-muted)]">
                  Category
                  <select class="ti-field mt-1 min-h-10 px-3 text-sm" bind:value={browseLevel}
                    onchange={() => { browsePage = 0; }}>
                    {#each levelOptions as option}
                      <option value={option.value}>{option.label}</option>
                    {/each}
                  </select>
                </label>
                <label class="block text-[13px] text-[var(--ti-text-muted)]">
                  Search line number or words
                  <input class="ti-field mt-1 min-h-10 px-3 text-sm" type="search" bind:value={browseQuery}
                    oninput={() => { browsePage = 0; }} placeholder="Search sentences" />
                </label>
              </div>
              <p class="mt-3 text-[13px] text-[var(--ti-text-muted)]">{browseFiltered.length} matching lines · up to {browsePageSize} per page</p>
              <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need focus to scroll this named region.) -->
              <div class="max-h-[320px] overflow-y-auto" role="region" aria-label="Recording lines" tabindex="0">
                {#each browseVisible as line (line.line_id)}
                  <button type="button"
                    class={selectedLineId === line.line_id ? "mt-1 flex w-full items-center gap-2 rounded-[var(--ti-radius-sm)] bg-[var(--ti-surface-raised)] px-2 py-2 text-left text-sm" : "mt-1 flex w-full items-center gap-2 rounded-[var(--ti-radius-sm)] px-2 py-2 text-left text-sm text-[var(--ti-text-muted)] hover:bg-[var(--ti-surface-soft)]"}
                    disabled={isRecording || recordingStatusUnknown || recordingState.pending_review !== null}
                    aria-pressed={selectedLineId === line.line_id}
                    aria-label={`Line ${line.line_id}, ${line.accepted ? "saved" : "not recorded"}`}
                    onclick={() => void chooseBrowseLine(line.line_id)}
                  >
                    {#if line.accepted}
                      <Check size={14} class="shrink-0 text-[var(--ti-success)]" />
                    {:else}
                      <Circle size={12} class="shrink-0 text-[var(--ti-text-soft)]" />
                    {/if}
                    <span class="min-w-0 truncate">Line {line.line_id} · {line.text}</span>
                  </button>
                {/each}
              </div>
              <div class="mt-3 flex justify-between gap-3">
                <button type="button" class="ti-button ti-button-secondary" disabled={browsePage === 0}
                  onclick={() => { browsePage = Math.max(0, browsePage - 1); }}>Previous</button>
                <button type="button" class="ti-button ti-button-secondary" disabled={(browsePage + 1) * browsePageSize >= browseFiltered.length}
                  onclick={() => { browsePage += 1; }}>Next</button>
              </div>
            </details>
          </div>

        </section>
      </div>
    </div>

    <div class="mt-4" hidden={!showBuildPanel}>
      <MyVoiceBuild bind:this={buildPlaybackOwner} {onNotice}
        {previewReadOnly} previewStatus={initialPreview?.build ?? null}
        playbackEnabled={currentWorkspace === "create" && !showRecordPanel && !voiceChangesLocked && !recordingStatusUnknown}
        onBeforePlayback={() => { stopReplay(); meetingVoice?.stopPreview(); }}
        onOperationChange={(active) => { buildActionBusy = active; }}
        onBackToRecord={() => openCreationStage("record")}
        onSaved={async (message) => {
          stopAllMyVoiceAudio();
          authorized = false;
          selectedPane = "auto";
          selectedWorkspace = "library";
          versionsRefreshRevision += 1;
          await refreshVoiceSelection();
          await onMeetingVoiceChanged(message);
        }}
        voiceChangesLocked={voiceChangesLocked || recordingStatusUnknown || isRecording || pendingLineId !== null}
        onMeetingVoiceChanged={async (message) => {
          await refreshVoiceSelection();
          versionsRefreshRevision += 1;
          await onMeetingVoiceChanged(message);
        }}
        onBuildStatus={(status) => { buildSnapshot = status; buildStatusUnavailable = false; }}
        onBuildStatusUnavailable={() => { buildStatusUnavailable = true; }}
        onTrainingComputeEligibility={(allowed) => { trainingComputeAllowed = allowed; }}
        refreshRevision={buildRefreshRevision} />
    </div>
  </section>
  </section>

  </section>

  <section id="my-voice-library-workspace" hidden={currentWorkspace !== "library"} aria-label="Voice Library workspace">
  <section class="pt-2" aria-labelledby="my-voice-library-heading">
    <div class="flex min-w-0 flex-wrap items-start justify-between gap-3">
      <div class="min-w-0 flex-1">
        <h3 id="my-voice-library-heading" class="mb-0 text-[19px] font-semibold tracking-[-0.02em]" tabindex="-1" bind:this={voiceLibraryHeading}>Voice Library</h3>
      </div>
    </div>
    {#if legacyProtectionUnknown || (legacyProtection?.attention_sources ?? 0) > 0}
      <p class="m-0 mt-2 text-[13px] text-[var(--ti-warning)]" role="status">Some earlier recordings need verification. Originals remain protected.</p>
    {/if}
    {#if !selectedVoiceVerified && !previewReadOnly}
      <div class="mt-3 flex flex-wrap items-center gap-3" role="status">
        <span class="text-[13px] text-[var(--ti-warning)]">Meeting voice status is unavailable.</span>
        <button type="button" class="ti-button ti-button-secondary" disabled={busy} onclick={() => void refreshVoiceSelection()}>Retry status</button>
      </div>
    {/if}
  <VoiceVersionBrowser
    inline={true} visible={currentWorkspace === "library"} {previewReadOnly}
    previewVersions={initialPreview?.savedVersions ?? null} openRevision={versionsRefreshRevision}
    selectedVersionId={previewReadOnly ? initialPreview?.build.selected_personal_version_id ?? null : meetingVoice?.status?.selected_personal_version_id ?? null}
    selectionIdentityKnown={previewReadOnly ? Boolean(initialPreview && initialPreview.build.selected_voice_kind !== "unknown" && (initialPreview.build.selected_voice_kind !== "personal" || initialPreview.build.selected_personal_version_id)) : Boolean(meetingVoice?.verified && !meetingVoice.loading && (meetingVoice.status?.selected_voice_kind !== "personal" || meetingVoice.status?.selected_personal_version_id))}
    onOperationChange={(blocked) => { versionActionBusy = blocked; }}
    onMetadataChanged={async (message) => { await onMeetingVoiceChanged(message); }}
    voiceChangesLocked={voiceChangesLocked || busy || backupActionBusy || !selectedVoiceVerified || buildStatusUnavailable ||
      buildSnapshot?.active === true || buildSnapshot?.preview_active === true ||
      recordingStatusUnknown || isRecording || pendingLineId !== null}
    {onNotice}
    onVoiceActivated={async (versionId, message) => {
      if (await verifySelectedVersion(versionId) !== true) {
        throw new Error("selected_meeting_voice_unverified");
      }
      buildRefreshRevision += 1;
      await onMeetingVoiceChanged(message);
    }}
    onRecheck={verifySelectedVersion}
  />
  <section class="ti-panel mt-5 min-w-0 p-4 sm:p-5" aria-label="Recording library">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="min-w-0 flex-1">
        <h4 class="m-0 text-[16px] font-semibold">Saved recordings</h4>
        <p class="m-0 mt-1 text-[13px] leading-5 text-[var(--ti-text-muted)]">
          Review samples and improve your voice.
        </p>
      </div>
      <button type="button" class="ti-button ti-button-secondary" aria-expanded={savedLibraryOpen}
        aria-controls={savedLibraryOpen ? "my-voice-saved-recording-list" : undefined} disabled={improvementStarting}
        onclick={toggleSavedLibrary}>{savedLibraryOpen ? "Close" : "Browse recordings"}</button>
    </div>
    {#if savedLibraryOpen}
      <div id="my-voice-saved-recording-list" class="mt-4 min-w-0 border-t border-[var(--ti-border)] pt-4">
        {#if savedLibraryError}
          <p role="alert" class="text-sm text-[var(--ti-warning)]">
            Couldn't verify saved recordings. Some files may need attention.
          </p>
          <button type="button" class="ti-button ti-button-secondary" disabled={savedLibraryBusy}
            onclick={() => void loadSavedLibrary()}>Retry library</button>
        {:else if savedLibraryBusy && !savedLibraryPage}
          <p role="status" class="text-sm text-[var(--ti-text-muted)]">Checking saved recordings...</p>
        {:else if savedLibraryPage}
          {#if savedLibraryPage.attention_entries > 0}
            <p role="alert" class="mb-3 text-sm text-[var(--ti-warning)]">
              {savedLibraryPage.attention_entries} archive entries need attention and are not shown as verified.
            </p>
          {/if}
          {#if savedLibraryPage.items.length === 0}
            <p class="text-sm text-[var(--ti-text-muted)]">No verified saved recordings in this page yet.</p>
          {:else}
            <div class="min-w-0 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)]">
              <div class="grid grid-cols-[20px_minmax(0,1fr)_64px_96px] items-center gap-2 rounded-t-[var(--ti-radius-md)] bg-[var(--ti-surface-soft)] px-3 py-3 text-[12px] font-medium text-[var(--ti-text-muted)] sm:gap-3">
                <span></span><span>Recording</span><span class="text-right">Duration</span><span class="text-right">Playback</span>
              </div>
              {#each savedLibraryPage.items as take (take.archive_id)}
                <div class={"grid min-w-0 grid-cols-[20px_minmax(0,1fr)_64px_96px] items-center gap-2 border-t border-[var(--ti-border)] px-3 py-3 sm:gap-3 " + (improvementTakes[take.line_id] === take.archive_id ? "bg-[var(--ti-surface-raised)]" : "")}>
                  <input type="checkbox" class="size-4 accent-[var(--ti-accent)]" aria-label={`Include Line ${take.line_id}`}
                    checked={improvementTakes[take.line_id] === take.archive_id}
                    disabled={previewReadOnly || improvementStarting || busy || libraryOperationBusy || savedLibraryBusy || isRecording || buildSnapshot?.active === true || buildSnapshot?.preview_active === true || (improvementIds.length >= 128 && improvementTakes[take.line_id] === undefined)}
                    onchange={() => selectSavedTake(take)} />
                  <div class="min-w-0"><p class="m-0 text-sm font-semibold">Line {take.line_id}</p><p class="mb-0 mt-1 break-words text-[13px] leading-5 text-[var(--ti-text-muted)]">{take.text}</p></div>
                  <span class="text-right text-[13px] tabular-nums">{formatRecordingDuration(take.duration_ms)}</span>
                  <button type="button" class="ti-button ti-button-secondary max-w-full justify-self-end px-2" aria-label={`Listen to Line ${take.line_id}`}
                    disabled={previewReadOnly || busy || libraryOperationBusy || savedLibraryBusy || replaying || savedPlayingId !== null || voiceChangesLocked || isRecording || activeStage === "review" || buildSnapshot?.active === true || buildSnapshot?.preview_active === true}
                    onclick={() => void playSavedRecording(take.archive_id)}>
                    <Play size={14} aria-hidden="true"/><span>{savedPlayingId === take.archive_id ? "Playing..." : "Listen"}</span>
                  </button>
                </div>
              {/each}
            </div>
          {/if}

          <div class="mt-4 border-t border-[var(--ti-border)] pt-4">
            <strong class="text-sm font-semibold">Improve My Voice</strong>
            <p class="mb-0 mt-1 text-sm leading-5 text-[var(--ti-text-muted)]">
              Choose one recording per line. Your current voice and recordings are kept.
            </p>
            <p class="mt-2 text-sm font-medium">{improvementIds.length} selected · {formatRecordingDuration(improvementDuration)}</p>
            {#if !trainingComputeAllowed}
              <p class="mb-0 mt-2 text-xs leading-5 text-[var(--ti-text-muted)]" role="status">Reviewed native runtime and verifier pins are required.</p>
            {/if}
            <p class="mb-0 mt-1 text-xs text-[var(--ti-text-muted)]">
              Choose at least two distinct clear recordings between 3 and 10 seconds. GPU admission is checked when creation starts.
            </p>
            <button type="button" class="ti-button mt-3"
              disabled={improvementBlocked}
              onclick={requestImprovementPermission}>
              {improvementStarting ? "Starting..." : "Improve Voice"}
            </button>
          </div>
          {#if savedLibraryPage.next_cursor}
            <button type="button" class="ti-button ti-button-secondary mt-3" disabled={savedLibraryBusy}
              onclick={() => void loadSavedLibrary(true)}>
              {savedLibraryBusy ? "Loading..." : "Show more recordings"}
            </button>
          {/if}
        {/if}
      </div>
    {/if}
  </section>

  <div class="mt-5 ti-panel p-4 sm:p-5">
  <VoiceBackupRestore
    {previewReadOnly} onOperationChange={(blocked) => { backupActionBusy = blocked; }}
    voiceChangesLocked={voiceChangesLocked || busy || versionActionBusy || improvementStarting || recordingStatusUnknown ||
      isRecording || pendingLineId !== null || buildStatusUnavailable ||
      buildSnapshot?.active === true || buildSnapshot?.preview_active === true}
    {onNotice}
    onRestored={async () => {
      savedLibraryPage = null;
      improvementTakes = {};
      improvementAuthorized = false;
      versionsRefreshRevision += 1;
      if (savedLibraryOpen) await loadSavedLibrary();
      await refreshLegacyProtection();
      await refreshVoiceSelection();
      await onMeetingVoiceChanged("Voice library restored.");
    }}
  />

  </div>

  {#if legacyProtectionUnknown || (legacyProtection && (legacyProtection.total_sources > 0 || legacyProtection.attention_sources > 0))}
    <section class="ti-panel mt-4 p-4 sm:p-5" aria-label="Saved recording protection">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0 flex-1">
          <strong class="text-sm font-semibold">Protect earlier recordings</strong>
          {#if legacyProtectionUnknown}
            <p role="status" class="mb-0 mt-1 text-sm text-[var(--ti-warning)]">
              Couldn't verify older recordings. Their original files were not intentionally removed.
            </p>
          {:else if legacyProtection}
            <p class="mb-0 mt-1 text-sm text-[var(--ti-text-muted)]">
              {legacyProtection.protected_sources} of {legacyProtection.total_sources} older recordings verified in saved storage. Original files stay on this computer.
            </p>
            {#if legacyProtection.attention_sources > 0}
              <p role="alert" class="mb-0 mt-2 text-sm text-[var(--ti-warning)]">
                {legacyProtection.attention_sources} recording file issues need attention. Files have not been deleted.
              </p>
            {/if}
          {/if}
        </div>
        {#if legacyProtectionUnknown}
          <button type="button" class="ti-button ti-button-secondary" disabled={legacyProtectionBusy} onclick={() => void refreshLegacyProtection()}>Retry status</button>
        {:else if legacyProtection && (legacyProtection.unprotected_sources > 0 || legacyProtection.attention_sources > 0)}
          <button type="button" class="ti-button ti-button-secondary"
            disabled={legacyProtectionBusy || busy || voiceChangesLocked || isRecording || pendingLineId !== null || recordingStatusUnknown || buildStatusUnavailable || buildSnapshot?.active === true || buildSnapshot?.preview_active === true}
            onclick={() => void protectLegacyRecordings()}>
            {legacyProtectionBusy ? "Protecting..." : "Save protected copies"}
          </button>
        {/if}
      </div>
    </section>
  {/if}

  </section>
  </section>

</section>
