<script lang="ts">
  import { Check, Play, Square } from "@lucide/svelte";
  import { onMount, untrack } from "svelte";
  import {
    myVoiceBuildApi,
    validVoiceDisplayName,
    type MyVoiceBuildActionResult,
    type MyVoiceBuildStatus,
    type MyVoiceEvaluationSample,
  } from "../../app/bridge/myVoiceBuildApi";
  import QuickVoicePreview from "./QuickVoicePreview.svelte";

  let {
    onNotice,
    onMeetingVoiceChanged,
    onBuildStatus,
    onBuildStatusUnavailable,
    onTrainingComputeEligibility,
    onSaved,
    onBackToRecord,
    onOperationChange,
    refreshRevision = 0,
    voiceChangesLocked = false,
    playbackEnabled = true,
    onBeforePlayback,
    previewReadOnly = false,
    previewStatus = null,
  }: {
    onNotice: (message: string) => void;
    onMeetingVoiceChanged: (message?: string) => void | Promise<void>;
    onBuildStatus?: (status: MyVoiceBuildStatus) => void;
    onBuildStatusUnavailable?: () => void;
    onTrainingComputeEligibility?: (allowed: boolean) => void;
    onSaved: (message: string) => void | Promise<void>;
    onBackToRecord: () => void;
    onOperationChange?: (busy: boolean) => void;
    refreshRevision?: number;
    voiceChangesLocked?: boolean;
    playbackEnabled?: boolean;
    onBeforePlayback?: () => void;
    previewReadOnly?: boolean;
    previewStatus?: MyVoiceBuildStatus | null;
  } = $props();

  let build = $state<MyVoiceBuildStatus>(previewReadOnly && previewStatus ? previewStatus : {
    active: false,
    preview_active: false,
    generation: null,
    phase: "checking",
    message: "Checking My Voice recordings...",
    accepted_take_count: 0,
    accepted_duration_ms: 0,
    minimum_duration_ms: 6_000,
    native_pins_ready: false,

    can_build: false,
    evaluation_ready: false,
    evaluation_review_id: null,
    evaluation_samples: [],


    approved_voice_ready: false,
    selected_voice_kind: "unknown",
    selected_builtin_voice_id: null,
    saved_personal_voice_available: false,
  });
  let authorized = $state(false);
  let previewAuthorized = $state(false);
  let quickPreviewOptionsOpen = $state(false);
  let quickPreviewBusy = $state(false);
  let quickPreviewCancelling = $state(false);
  let quickPreviewReady = $state(false);
  let quickPreviewPlaying = $state(false);
  let quickPreviewLoading = $state(false);
  let busy = $state(false);
  let playingLineId = $state<number | null>(null);
  let evaluationLoadingLineId = $state<number | null>(null);
  let seenRefreshRevision = untrack(() => refreshRevision);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let disposed = false;
  let statusCheckUnavailable = $state(false);
  const computeCanStart = $derived(build.native_pins_ready === true);

  // One hardware eligibility view, reused by Create and archive-backed Improve.
  $effect(() => {
    onTrainingComputeEligibility?.(computeCanStart);
  });
  // Read-order fence for polling, explicit refresh, and mutation results.
  // It is local to this view; Rust remains the only owner of build truth.
  let statusReadVersion = 0;
  let audio: HTMLAudioElement | null = null;
  let audioUrl: string | null = null;
  // Invalidates delayed audio reads and event callbacks on cancellation,
  // review changes, switching playback or component disposal.
  let audioRequestVersion = 0;
  let otherSamplesOpen = $state(false);
  let voiceName = $state("My Voice");
  const saveBlocked = $derived(previewReadOnly || busy || statusCheckUnavailable || voiceChangesLocked ||
    !playbackEnabled || build.active || build.preview_active || quickPreviewBusy || !build.evaluation_ready ||
    !build.evaluation_review_id || build.evaluation_samples.length === 0 || !validVoiceDisplayName(voiceName));
  $effect(() => {
    const active = busy || quickPreviewBusy || quickPreviewCancelling;
    untrack(() => onOperationChange?.(active));
  });

  function formatDuration(milliseconds: number): string {
    const seconds = Math.max(0, Math.floor(milliseconds / 1000));
    const minutes = Math.floor(seconds / 60);
    return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
  }

  function stopAudio(): void {
    audioRequestVersion += 1;
    const previous = audio;
    audio = null;
    if (previous) {
      previous.onended = null;
      previous.onerror = null;
      previous.pause();
    }
    playingLineId = null;
    evaluationLoadingLineId = null;
    quickPreviewPlaying = false;
    quickPreviewLoading = false;
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = null;
  }

  // Svelte 5 component instance export: MyVoice owns the only cross-pane
  // playback handoff. This invalidates active audio AND delayed WAV replies.
  export function stopPlayback(): void {
    stopAudio();
  }

  $effect(() => {
    // The component remains mounted while its parent hides the Create/Review
    // pane. Neither a hidden pane nor an owned microphone can play old audio.
    if (!playbackEnabled || voiceChangesLocked || statusCheckUnavailable) untrack(stopAudio);
  });

  // Collapsing the optional samples must not leave a hidden player running.
  $effect(() => {
    if (!otherSamplesOpen) {
      const lineId = playingLineId ?? evaluationLoadingLineId;
      if (lineId !== null && lineId !== build.evaluation_samples[0]?.line_id) {
        untrack(stopAudio);
      }
    }
  });

  function schedulePoll(): void {
    if (timer) clearTimeout(timer);
    timer = null;
    if (disposed || !build.active) return;
    timer = setTimeout(() => void refresh(), 1400);
  }

  function invalidatePendingStatusReads(): void {
    statusReadVersion += 1;
    if (timer) clearTimeout(timer);
    timer = null;
  }

  function applyStatus(next: MyVoiceBuildStatus): void {
    if (disposed) return;
    if (build.evaluation_review_id !== next.evaluation_review_id) {
      otherSamplesOpen = false;
      voiceName = "My Voice";
      stopAudio();
    }
    build = next;
    onBuildStatus?.(next);
    if (!next.evaluation_ready) {
      otherSamplesOpen = false;
    }
    // Another training lifecycle supersedes an earlier temporary preview.
    if (next.active && !next.preview_active) {
      quickPreviewReady = false;
      stopAudio();
    }
    schedulePoll();
  }

  function productMessage(result: MyVoiceBuildActionResult): string {
    switch (result.state) {
      case "building":
        return "Creating My Voice. You can leave My Voice open while it works.";
      case "cancelled":
        return "My Voice creation stopped. Your accepted recordings were kept.";
      case "authorization_required":
        return "Confirm that this is your voice, or that you have permission to use it.";
      case "recording_active":
        return "Stop the current recording before creating My Voice.";
      case "build_active":
        return "My Voice is already being created.";
      case "more_recording_needed":
        return result.message || "Record a few more clear and varied lines before creating My Voice.";
      case "build_blocked":
        return "Stop Meeting translation before creating My Voice, then try again.";
      case "gpu_admission_blocked":
        return result.message;
      case "resource_admission_blocked":
        if (result.message.includes("insufficient_system_ram"))
          return "Not enough free system memory to create My Voice. Close unnecessary apps and recheck hardware.";
        if (result.message.includes("insufficient_temporary_disk_space"))
          return "Temporary training storage has insufficient free space. Free space without deleting saved My Voice recordings.";
        if (result.message.includes("insufficient_saved_disk_space"))
          return "Saved My Voice storage has insufficient free space to protect your models and recordings.";
        return "RAM or storage could not be verified. Training has not started.";
      case "build_process_guard_failed":
        return "Windows could not securely contain the training process. Training was blocked without using an unprotected fallback.";
      case "build_identity_failed":
        return "Couldn't safely register this training attempt. The existing voice was not replaced.";
      case "meeting_active":
        return "Stop Meeting translation before saving My Voice.";
      case "cancel_pending":
        return result.message || "Stop requested. Training is waiting for a safe boundary.";
      case "evaluation_required":
        return "Voice evaluation is not ready. Create Voice again.";
      case "save_confirmation_required":
        return "Select Save Voice to confirm saving this model.";
      case "evaluation_candidate_mismatch":
        return "The voice review changed or could not be verified. Create Voice again.";
      case "native_saved_name_attention":
      case "native_saved":
        return result.message;
      case "approved":
        return "My Voice is ready and selected for meetings.";
      case "approved_cleanup_attention":
        return "My Voice is ready. Some temporary build files could not be cleared yet.";
      case "approved_archive_attention":
        return result.message || "My Voice is selected, but its separate saved copy could not be verified. Switching voices remains unavailable until it can be preserved.";
      case "approval_failed":
        return result.message || "My Voice couldn't be saved.";
      case "dataset_prepare_failed":
      case "assets_unavailable":
      case "python_unavailable":
      case "build_state_invalid":
      case "build_storage_failed":
      case "build_log_failed":
      case "build_spawn_failed":
        return "My Voice couldn't be created. Try again.";
      case "cancel_failed":
        return "My Voice couldn't stop yet. Try again in a moment.";
      default:
        return result.ok ? "My Voice action completed." : "My Voice couldn't complete this action. Try again.";
    }
  }

  function activeTitle(): string {
    if (build.phase === "evaluating") return "Preparing voice previews";
    if (build.phase === "finalizing") return "Finalizing My Voice";
    if (build.phase === "cancelling") return "Stopping My Voice creation";
    return "Creating My Voice";
  }

  function activeDetail(): string {
    // Render the actual native phase, not an estimated completion time.
    if (build.active && build.phase !== "cancelling" && build.message.trim()) return build.message.replace(/\bVoiceLab\b/g, "My Voice");
    if (build.phase === "preparing") return "Getting your accepted recordings ready.";
    if (build.phase === "evaluating") return "Preparing voice previews.";
    if (build.phase === "cancelling") return build.message.trim()
      ? build.message.replace(/\bVoiceLab\b/g, "My Voice")
      : "Finishing the current stop safely.";
    return "My Voice is being created.";
  }

  function idleGuidance(): string {
    return build.message || "Accept two clear recordings before creating My Voice.";
  }

  // A mutation may reach Rust even when its reply is lost. Freeze controls
  // until a new authoritative build snapshot replaces stale local state.
  async function reconcileUncertainBuildAction(message: string): Promise<void> {
    if (disposed) return;
    invalidatePendingStatusReads();
    statusCheckUnavailable = true;
    onBuildStatusUnavailable?.();
    onNotice(message);
    await refresh();
  }

  async function applyResult(result: MyVoiceBuildActionResult): Promise<void> {
    if (disposed) return;
    // A confirmed mutation snapshot supersedes every older polling read.
    invalidatePendingStatusReads();
    if (result.build.phase === "unavailable") {
      await reconcileUncertainBuildAction(
        "Couldn't verify this My Voice action. Checking the current build status.",
      );
      return;
    }
    // A verified native response supersedes a previous bridge failure.
    statusCheckUnavailable = false;
    applyStatus(result.build);
    onNotice(productMessage(result));
  }

  async function refreshMeetingAfterUncertainApproval(): Promise<void> {
    if (disposed) return;
    // This refresh is read-only. It must not claim the candidate was approved
    // or silently repeat a voice selection request.
    try {
      await onMeetingVoiceChanged(
        "Voice saving could not be confirmed. Check Voice Library before retrying.",
      );
    } catch {
      if (!disposed) onNotice("Couldn't verify the selected Meeting voice. Check its status before using it.");
    }
  }

  async function refresh(): Promise<void> {
    const requestVersion = ++statusReadVersion;
    try {
      const next = await myVoiceBuildApi.getStatus();
      if (disposed || requestVersion !== statusReadVersion) return;
      if (next.phase === "unavailable") {
        statusCheckUnavailable = true;
        onBuildStatusUnavailable?.();
        schedulePoll();
        return;
      }
      statusCheckUnavailable = false;
      applyStatus(next);
    } catch {
      if (disposed || requestVersion !== statusReadVersion) return;
      if (!statusCheckUnavailable) onNotice("Couldn't check My Voice progress. Select Retry status.");
      statusCheckUnavailable = true;
      onBuildStatusUnavailable?.();
      schedulePoll();
    }
  }

  async function generateQuickPreview(): Promise<void> {
    if (previewReadOnly || voiceChangesLocked || busy || statusCheckUnavailable || quickPreviewBusy || build.active || build.evaluation_ready || !previewAuthorized || build.accepted_take_count === 0) return;
    invalidatePendingStatusReads();
    stopAudio();
    quickPreviewReady = false;
    quickPreviewBusy = true;
    try {
      const result = await myVoiceBuildApi.generateQuickPreview();
      quickPreviewReady = result.ok && result.state === "preview_ready";
      onNotice(result.message);
    } catch {
      onNotice("Quick Preview could not be generated.");
    } finally {
      quickPreviewBusy = false;
      await refresh();
    }
  }

  async function cancelQuickPreview(): Promise<void> {
    if (previewReadOnly || quickPreviewCancelling || (!quickPreviewBusy && !build.preview_active)) return;
    quickPreviewCancelling = true;
    invalidatePendingStatusReads();
    try {
      const result = await myVoiceBuildApi.cancelQuickPreview();
      if (!disposed) onNotice(result.message);
    } catch {
      if (!disposed) onNotice("Couldn't stop Quick Preview. Check its status and try again.");
    } finally {
      try { await refresh(); }
      finally { quickPreviewCancelling = false; }
    }
  }

  async function playQuickPreview(): Promise<void> {
    if (previewReadOnly || !playbackEnabled || voiceChangesLocked || busy || statusCheckUnavailable
      || quickPreviewBusy || quickPreviewLoading || evaluationLoadingLineId !== null
      || !quickPreviewReady || audio !== null) return;
    onBeforePlayback?.(); // Stop the parent player's current or in-flight WAV.
    const requestVersion = ++audioRequestVersion;
    quickPreviewLoading = true;
    let bytes: ArrayBuffer | null;
    try {
      bytes = await myVoiceBuildApi.getQuickPreviewAudio();
    } catch {
      if (!disposed && requestVersion === audioRequestVersion) onNotice("Quick Preview audio couldn't be loaded.");
      return;
    } finally {
      if (!disposed && requestVersion === audioRequestVersion) quickPreviewLoading = false;
    }
    if (disposed || requestVersion !== audioRequestVersion || !quickPreviewReady
      || !playbackEnabled || voiceChangesLocked || statusCheckUnavailable) return;
    if (!bytes) {
      quickPreviewReady = false;
      onNotice("Quick Preview audio is unavailable.");
      return;
    }
    stopAudio();
    const playbackVersion = audioRequestVersion;
    audioUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
    const player = new Audio(audioUrl);
    audio = player;
    quickPreviewPlaying = true;
    player.onended = () => {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion) return;
      stopAudio();
    };
    player.onerror = () => {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion) return;
      stopAudio();
      onNotice("Quick Preview could not be played.");
    };
    try {
      await player.play();
    } catch {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion) return;
      stopAudio();
      onNotice("Quick Preview could not be played.");
    }
  }

  async function startBuild(): Promise<void> {
    if (previewReadOnly || busy || statusCheckUnavailable || voiceChangesLocked || quickPreviewBusy || build.active || build.preview_active || build.evaluation_ready || !build.can_build || !authorized || !computeCanStart) return;
    invalidatePendingStatusReads();
    quickPreviewReady = false;
    stopAudio();
    otherSamplesOpen = false;
    busy = true;
    try {
      await applyResult(await myVoiceBuildApi.start(authorized));
    } catch {
      await reconcileUncertainBuildAction(
        "Couldn't confirm whether My Voice creation started. Checking status.",
      );
    } finally {
      busy = false;
    }
  }

  async function cancelBuild(): Promise<void> {
    if (previewReadOnly || busy || statusCheckUnavailable || quickPreviewBusy || !build.active || build.phase === "cancelling" || build.phase === "finalizing") return;
    invalidatePendingStatusReads();
    busy = true;
    try {
      await applyResult(await myVoiceBuildApi.cancel());
    } catch {
      await reconcileUncertainBuildAction(
        "Couldn't confirm whether My Voice creation stopped. Checking status.",
      );
    } finally {
      busy = false;
    }
  }

  async function approve(): Promise<void> {
    if (saveBlocked || !build.evaluation_review_id) return;
    const reviewId = build.evaluation_review_id;
    invalidatePendingStatusReads();
    stopAudio();
    busy = true;
    try {
      // This explicit Save Voice action confirms storage, not a listening or quality claim.
      const result = await myVoiceBuildApi.approve(true, reviewId, voiceName.trim());
      await applyResult(result);
      if (!disposed && result.ok && (result.state === "native_saved" || result.state === "native_saved_name_attention")) {
        authorized = false;
        try {
          await onSaved(productMessage(result));
        } catch {
          if (!disposed) onNotice("Voice saved. Refresh Voice Library to check the saved version.");
        }
      } else if (result.build.phase === "unavailable") {
        await refreshMeetingAfterUncertainApproval();
      }
    } catch {
      await reconcileUncertainBuildAction(
        "Couldn't confirm whether My Voice was saved. Checking status.",
      );
      await refreshMeetingAfterUncertainApproval();
    } finally {
      busy = false;
    }
  }

  async function playEvaluation(lineId: number): Promise<void> {
    if (previewReadOnly || !playbackEnabled || voiceChangesLocked || busy || statusCheckUnavailable
      || quickPreviewLoading || evaluationLoadingLineId !== null || audio !== null) return;
    onBeforePlayback?.(); // A verified evaluation preview owns audio focus.
    const reviewId = build.evaluation_review_id;
    const expectedSha256 = build.evaluation_samples.find((sample) => sample.line_id === lineId)?.sha256;
    if (!reviewId || !expectedSha256) return;
    const requestVersion = ++audioRequestVersion;
    evaluationLoadingLineId = lineId;
    let bytes: ArrayBuffer | null;
    try {
      bytes = await myVoiceBuildApi.getEvaluationAudio(lineId, reviewId, expectedSha256);
    } catch {
      if (!disposed && requestVersion === audioRequestVersion && reviewId === build.evaluation_review_id)
        onNotice("This My Voice sample couldn't be loaded. Try again.");
      return;
    } finally {
      if (!disposed && requestVersion === audioRequestVersion) evaluationLoadingLineId = null;
    }
    if (disposed || reviewId !== build.evaluation_review_id || requestVersion !== audioRequestVersion) return;
    if (!playbackEnabled || voiceChangesLocked || statusCheckUnavailable) return;
    if (!bytes) {
      onNotice("This My Voice preview is unavailable or failed its integrity check.");
      return;
    }
    stopAudio();
    const playbackVersion = audioRequestVersion;
    audioUrl = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
    const player = new Audio(audioUrl);
    audio = player;
    playingLineId = lineId;
    player.onended = () => {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion || reviewId !== build.evaluation_review_id) return;
      stopAudio();
    };
    player.onerror = () => {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion) return;
      stopAudio();
      onNotice("This My Voice preview couldn't be played.");
    };
    try {
      await player.play();
    } catch {
      if (disposed || audio !== player || playbackVersion !== audioRequestVersion) return;
      stopAudio();
      onNotice("This My Voice preview couldn't be played.");
    }
  }

  $effect(() => {
    if (previewReadOnly) return; // Guard native status polling in synthetic preview.
    const revision = refreshRevision;
    // Parent advances this revision after accepting a new guided recording.
    // Never present the old reference's WAV as a preview of the new takes.
    if (revision !== seenRefreshRevision) {
      seenRefreshRevision = revision;
      quickPreviewReady = false;
      otherSamplesOpen = false;
      authorized = false;
      stopAudio();
    }
    void refresh();
  });

  onMount(() => {
    disposed = false;
    return () => {
      disposed = true;
      if (timer) clearTimeout(timer);
      timer = null;
      statusReadVersion += 1;
      stopAudio();
      onOperationChange?.(false);
    };
  });
</script>

{#snippet samplePreview(sample: MyVoiceEvaluationSample)}
  <div class="min-w-0 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)] bg-[var(--ti-surface-soft)] p-4">
    <div class="flex items-center justify-between gap-3">
      <strong class="text-[13px]">Line {sample.line_id}</strong>
      <span class="text-[12px] text-[var(--ti-text-muted)]">English</span>
    </div>
    <p class="m-0 mt-3 break-words text-[17px] leading-7">{sample.exact_text}</p>
    <div class="mt-4 flex items-center gap-3">
      <button type="button" class="ti-button ti-button-secondary"
        aria-busy={evaluationLoadingLineId === sample.line_id}
        aria-label={`${playingLineId === sample.line_id || evaluationLoadingLineId === sample.line_id ? "Stop" : "Listen to"} Line ${sample.line_id}`}
        disabled={previewReadOnly || !playbackEnabled || voiceChangesLocked || busy || statusCheckUnavailable ||
          (playingLineId !== null && playingLineId !== sample.line_id) ||
          (evaluationLoadingLineId !== null && evaluationLoadingLineId !== sample.line_id)}
        onclick={() => playingLineId === sample.line_id || evaluationLoadingLineId === sample.line_id ? stopAudio() : void playEvaluation(sample.line_id)}>
        {#if playingLineId === sample.line_id || evaluationLoadingLineId === sample.line_id}
          <Square size={16} aria-hidden="true"/> Stop
        {:else}
          <Play size={16} aria-hidden="true"/> Listen
        {/if}
      </button>
      {#if evaluationLoadingLineId === sample.line_id}<span role="status" class="text-xs text-[var(--ti-text-muted)]">Loading audio...</span>
      {:else if playingLineId === sample.line_id}<span role="status" class="text-xs text-[var(--ti-text-muted)]">Playing...</span>{/if}
    </div>
  </div>
{/snippet}

<section class="ti-panel ti-settings-panel" aria-busy={build.active || busy || quickPreviewBusy}>
  <header class="ti-settings-panel-head">
    <h4 class="ti-settings-panel-title">{build.evaluation_ready && !build.active ? "Your voice is ready for review" : build.active ? activeTitle() : "Create your voice"}</h4>
  </header>
  <div class="ti-settings-panel-body">
    {#if statusCheckUnavailable}
      <div role="alert" class="flex flex-wrap items-center justify-between gap-3 rounded-[var(--ti-radius-md)] border border-[var(--ti-warning-border)] p-3">
        <span class="text-sm">Voice status is unavailable. Check status before continuing.</span>
        <button type="button" class="ti-button ti-button-secondary" disabled={previewReadOnly || busy || quickPreviewBusy} onclick={() => void refresh()}>Retry status</button>
      </div>
    {/if}
    {#if quickPreviewBusy || build.preview_active}
      <div role="status">
        <strong class="text-sm font-semibold">Creating Quick Preview</strong>
        <p class="m-0 mt-1 text-sm text-[var(--ti-text-muted)]">Generating a temporary local listening sample.</p>
        <button type="button" class="ti-button ti-button-secondary mt-3" disabled={previewReadOnly || quickPreviewCancelling} onclick={() => void cancelQuickPreview()}>
          <Square size={14} aria-hidden="true"/> {quickPreviewCancelling ? "Stopping..." : "Stop Preview"}
        </button>
      </div>
    {:else if build.active}
      <div role="status" aria-live="polite" aria-atomic="true">
        <p class="m-0 text-sm leading-5 text-[var(--ti-text-muted)]">{activeDetail()}</p>
      </div>
      <div class="flex justify-end">
        <button type="button" class="ti-button ti-button-secondary" disabled={previewReadOnly || busy || statusCheckUnavailable || build.phase === "cancelling" || build.phase === "finalizing"} onclick={() => void cancelBuild()}>
          <Square size={14} aria-hidden="true"/>{build.phase === "finalizing" ? "Finalizing..." : build.phase === "cancelling" ? "Stopping safely..." : busy ? "Stopping..." : "Stop Creating"}
        </button>
      </div>
    {:else if build.evaluation_ready}
      <label class="grid gap-2 text-sm font-medium">
        Voice name
        <input class="ti-field" type="text" bind:value={voiceName} maxlength={160} disabled={previewReadOnly || busy}/>
      </label>
      {#if !validVoiceDisplayName(voiceName)}<p class="m-0 text-[13px] text-[var(--ti-warning)]">Enter a name of 1–80 characters without control characters.</p>{/if}
      <div class="border-t border-[var(--ti-border)]"></div>
      <h5 class="m-0 text-sm font-semibold">Voice Preview</h5>
      {#each build.evaluation_samples.slice(0, 1) as sample (sample.line_id)}
        {@render samplePreview(sample)}
      {/each}
      {#if build.evaluation_samples.length > 1}
        <details bind:open={otherSamplesOpen} class="border-t border-[var(--ti-border)] pt-3">
          <summary class="cursor-pointer text-sm font-medium">Other voice samples <span class="ml-2 text-xs font-normal text-[var(--ti-text-muted)]">{build.evaluation_samples.length - 1} samples</span></summary>
          {#if otherSamplesOpen}
            <div class="mt-3 grid gap-2">
              {#each build.evaluation_samples.slice(1) as sample (sample.line_id)}
                {@render samplePreview(sample)}
              {/each}
            </div>
          {/if}
        </details>
      {/if}
      <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">Listening is optional. Save adds this voice to Voice Library. Your current Meeting voice stays unchanged.</p>
      {#if voiceChangesLocked}<p class="m-0 text-sm text-[var(--ti-warning)]" role="status">Finish the current audio operation before saving.</p>{/if}
      <div class="ti-settings-group-separator flex flex-wrap items-center justify-between gap-3">
        <button type="button" class="ti-button ti-button-secondary" disabled={previewReadOnly || busy || statusCheckUnavailable || voiceChangesLocked} onclick={onBackToRecord}>Record More</button>
        <button type="button" class="ti-button" disabled={saveBlocked} onclick={() => void approve()}><Check size={16} aria-hidden="true"/>{busy ? "Saving..." : "Save Voice"}</button>
      </div>
    {:else}
      <p class="m-0 text-sm text-[var(--ti-text-muted)]">Create a personal English voice from your saved recordings.</p>
      <div class="divide-y divide-[var(--ti-border)] border-y border-[var(--ti-border)]" aria-label="Voice creation readiness">
        <section class="ti-settings-row" aria-label="Recording readiness">
          <div class="min-w-0">
            <strong class="block text-sm">Saved recordings</strong>
            <span class="text-[13px] text-[var(--ti-text-muted)]">{build.accepted_take_count} recordings · {formatDuration(build.accepted_duration_ms)} / {formatDuration(build.minimum_duration_ms)} minimum</span>
          </div>
          <span class={build.can_build ? "text-[13px] text-[var(--ti-success)]" : "text-[13px] text-[var(--ti-text-muted)]"}>{build.can_build ? "Recording requirements met" : "More recordings needed"}</span>
        </section>
        <section class="ti-settings-row" aria-label="Native voice readiness">
          <strong class="text-sm">System readiness</strong>
          <span class="max-w-[360px] text-right text-[13px] text-[var(--ti-text-muted)]">{!build.native_pins_ready ? "Runtime verification required" : "Runtime configured. Hardware checked on start."}</span>
        </section>
      </div>
      {#if !build.can_build || !build.native_pins_ready}<p class="m-0 text-[13px] text-[var(--ti-text-muted)]" role="status">{idleGuidance()}</p>{/if}
      {#if build.can_build}
        <label class="flex items-start gap-3 text-sm">
          <input class="mt-0.5 size-5 shrink-0 accent-[var(--ti-accent)]" type="checkbox" bind:checked={authorized} disabled={busy || previewReadOnly}/>
          <span>I confirm these recordings are mine or I have permission to use them.</span>
        </label>
      {/if}
      <p class="m-0 text-[13px] text-[var(--ti-text-muted)]">Your current Meeting voice stays unchanged.</p>
      <div class="ti-settings-group-separator flex flex-wrap items-center justify-between gap-3">
        <button type="button" class="ti-button ti-button-secondary" disabled={previewReadOnly || busy || statusCheckUnavailable} onclick={onBackToRecord}>Back to Record</button>
        <button type="button" class="ti-button" disabled={previewReadOnly || busy || statusCheckUnavailable || voiceChangesLocked || !build.can_build || !authorized || !computeCanStart} onclick={() => void startBuild()}>{busy ? "Starting..." : "Create Voice"}</button>
      </div>
    {/if}
    {#if !build.evaluation_ready && !build.active && !quickPreviewBusy && !build.preview_active}
  <details class="mt-5 rounded-[var(--ti-radius-md)] border border-[var(--ti-border)]">
    <summary class="min-h-11 cursor-pointer px-4 py-3 text-sm font-medium hover:bg-[var(--ti-surface-soft)]">Advanced: temporary voice sample</summary>
    <div class="border-t border-[var(--ti-border)] p-4">
      <p class="mb-0 text-[13px] leading-5 text-[var(--ti-text-muted)]">Optional experiment. This sample cannot be selected as a Meeting voice; it does not replace training or final voice review.</p>
      <QuickVoicePreview
        {build}
        busy={busy || statusCheckUnavailable}
        {quickPreviewBusy}
        {quickPreviewReady}
        {quickPreviewPlaying}
        {quickPreviewLoading}
        bind:previewAuthorized
        bind:quickPreviewOptionsOpen
        onGenerate={generateQuickPreview}
        onPlay={playQuickPreview}
      />
    </div>
  </details>
    {/if}
  </div>
</section>
