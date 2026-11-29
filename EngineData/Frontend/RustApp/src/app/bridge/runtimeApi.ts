import { getRuntimeCommandErrors, runCommand } from "../shared/tauriBridge";
import { meetingSessionStatusFallback } from "../runtime/meetingBridgeFallback";
import type {
  AudioDeviceListReport,
  CommandResult,
  HelperBridgeWorkerResponse,
  InputPreparationStatus,
  ModelInventoryReport,
  RuntimeCommandError,
  RuntimeSettings,
} from "../shared/types";

export type NativeKeybindAssignment = {
  action: string;
  scope: "local" | "global";
  chord: string | null;
};
export type NativeKeybindConfiguration = {
  version: number;
  assignments: NativeKeybindAssignment[];
};
export type NativeKeybindSettingsResult = {
  ok: boolean;
  configuration: NativeKeybindConfiguration | null;
  message: string;
};

export type StorageCategory = {
  name: string;
  bytes: number | null;
  files: number;
  directories: number;
  complete: boolean;
  note: string;
};

export type ManagedStorageItem = {
  id: string;
  name: string;
  bytes: number | null;
  created_unix_ms: number | null;
  protected_reason: string | null;
};
export type ManagedStoragePage = {
  ok: boolean;
  items: ManagedStorageItem[];
  next_cursor: string | null;
  message: string;
};

export type StorageInventory = {
  ok: boolean;
  categories: StorageCategory[];
  message: string;
};

export type AudioQualityReport = {
  available: boolean;
  quality: "good" | "too_quiet" | "clipping" | "noisy" | "no_signal" | "unavailable" | string;
  label: string;
  rms: number;
  peak: number;
  clipping_ratio: number;
  active_frame_ratio: number;
  buffered_duration_ms: number;
  blocker: string;
  note: string;
};

export type AudioDeviceProbeReport = {
  ok: boolean;
  device_kind: string;
  requested_device_id: string | null;
  resolved_device_name: string | null;
  is_default: boolean;
  sample_rate_hz: number | null;
  channels: number | null;
  blocker: string;
  note: string;
};

export type AudioDeviceSelectionCommandResult = {
  ok: boolean;
  kind: string;
  device_id: string | null;
  device_name: string;
  message: string;
  settings: RuntimeSettings;
};

export type VirtualMicRouteContractStatus = {
  ok: boolean;
  route_ready: boolean;
  route_pair_id: string | null;
  selected_output_device: string | null;
  selected_input_device: string | null;
  output_device_found: boolean;
  input_device_found: boolean;
  evidence_path: string | null;
  route_output_contract_json: string;
  available_output_devices: string[];
  available_input_devices: string[];
  blocker: string;
  next_action: string;
  runtime_claim: string;
  updated_unix_ms: number;
};

export type MeetingSessionPreflightStatus = {
  ready_for_start: boolean;
  start_eligible: boolean;
  functional_outbound_ready: boolean;
  functional_outbound_verified_unix_ms: number | null;
  microphone_ready: boolean;
  models_ready: boolean;
  helper_ready: boolean;
  provider_ready: boolean;
  meeting_route_ready: boolean;
  blockers: string[];
  summary: string;
  runtime_claim: string;
};

export type MeetingWorkerAttemptTiming = {
  initial_attempt_ms: number;
  recovery_ms: number | null;
  retry_attempt_ms: number | null;
  initial_scheduler_wait_ms: number | null;
  retry_scheduler_wait_ms: number | null;
  scheduler_wait_total_ms: number | null;
};

export type MeetingOutboundTiming = {
  finalized_unix_ms: number;
  first_playback_unix_ms: number | null;
  speech_boundary_ms: number;
  finalization_ms: number;
  queue_ms: number;
  audio_prepare_ms: number;
  asr_ms: number | null;
  translation_ms: number | null;
  translation_tokenization_ms: number | null;
  translation_inference_ms: number | null;
  translation_decode_ms: number | null;
  translation_tokens_per_second: number | null;
  tts_ms: number | null;
  playback_queue_ms: number | null;
  delivery_ms: number | null;
  outbound_latency_ms: number | null;
  captured_speech_span_ms: number;
  estimated_onset_to_first_audio_ms: number | null;
  estimated_end_to_first_audio_ms: number | null;
  asr_scheduler_wait_ms: number | null;
  translation_scheduler_wait_ms: number | null;
  tts_scheduler_wait_ms: number | null;
  asr_worker_attempt_timing: MeetingWorkerAttemptTiming | null;
  translation_worker_attempt_timing: MeetingWorkerAttemptTiming | null;
  tts_worker_attempt_timing: MeetingWorkerAttemptTiming | null;
  output_stream_build_ms: number | null;
  output_stream_start_to_first_audio_ms: number | null;
};
export type MeetingOutboundRuntimeStatus = {
  generation: number | null;
  session_id: string | null;
  stage: string;
  utterance_sequence: number;
  playback_sequence: number | null;
  output_active: boolean;
  last_stage_ok: boolean;
  timing: MeetingOutboundTiming | null;
  overflow_dropped_utterance_count: number;
  evicted_pending_utterance_count: number;
  blocker: string;
  note: string;
  updated_unix_ms: number;
  runtime_claim: string;
};
export type MeetingIncomingRuntimeStatus = {
  session_id: string | null;
  stage: string;
  capture_active: boolean;
  suppressed: boolean;
  degraded: boolean;
  blocker: string;
  note: string;
  updated_unix_ms: number;
  runtime_claim: string;
};
export type MeetingSessionStatus = {
  lifecycle: string;
  has_session: boolean;
  authority_active: boolean;
  session_id: string | null;
  generation: number | null;
  started_unix_ms: number | null;
  active_age_ms: number | null;
  capture_active: boolean;
  audio_source: "original" | "translateit";
  muted: boolean;
  owner_id: string | null;
  blocker: string;
  note: string;
  preflight: MeetingSessionPreflightStatus;
  outbound: MeetingOutboundRuntimeStatus;
  incoming: MeetingIncomingRuntimeStatus;
  runtime_claim: string;
};
export type MeetingMuteActionResult = {
  ok: boolean;
  muted: boolean;
  message: string;
};
export type MeetingAudioSourceActionResult = {
  ok: boolean;
  source: "original" | "translateit";
  message: string;
};
export type MeetingSessionActionResult = {
  ok: boolean;
  state: string;
  message: string;
  status: MeetingSessionStatus;
};

export type MeetingCommittedTurn = {
  session_id: string;
  sequence: number;
  generation: number | null;
  utterance_id: number;
  lane: "you" | "incoming" | string;
  source_language: string;
  target_language: string;
  source_text: string;
  translated_text: string;
  translation_state: "pending" | "translated" | "failed";
  delivery_state: "preparing_voice" | "queued" | "speaking" | "output_complete" | "output_failed" | "interrupted" | string | null;
  outbound_timing: MeetingOutboundTiming | null;
  created_unix_ms: number;
  updated_unix_ms: number;
};

export type SavedMeetingSession = {
  session_id: string;
  entry_count: number;
  complete: boolean;
  storage_warning: boolean;
};
export type MeetingLibraryProject = { project_id: string; name: string };
export type MeetingLibrarySession = SavedMeetingSession & {
  display_name: string;
  project_id: string | null;
  pinned: boolean;
};
export type MeetingLibrary = {
  ok: boolean;
  revision: number;
  projects: MeetingLibraryProject[];
  sessions: MeetingLibrarySession[];
  message: string;
  active_write_errors: number;
};
export type MeetingLibraryChange = {
  action: "create_project" | "rename_project" | "delete_project"
    | "rename_meeting" | "pin_meeting" | "move_meeting";
  expectedRevision: number;
  sessionId?: string | null;
  projectId?: string | null;
  name?: string | null;
  pinned?: boolean | null;
};
export type SavedMeetingSessions = {
  ok: boolean;
  sessions: SavedMeetingSession[];
  message: string;
  active_write_errors: number;
};
export type SavedMeetingActionResult = { ok: boolean; message: string };
export type SavedMeetingHtmlResult = {
  ok: boolean;
  file_path: string | null;
  turn_count: number;
  incomplete: boolean;
  message: string;
};
export type SavedMeetingHtmlPreview = {
  ok: boolean;
  html: string;
  entry_count: number;
  message: string;
};
export type MeetingCommittedTurnsSnapshot = {
  ok: boolean;
  has_session: boolean;
  session_id: string | null;
  turns: MeetingCommittedTurn[];
  dropped_turn_count: number;
  archive_write_errors: number;
  truncated: boolean;
  blocker: string;
  note: string;
  runtime_claim: string;
};

// Keep saved/export DTOs identical to their Rust counterpart. The live-only
// revision belongs to the conditional read and its retained frontend view.
export type MeetingLiveTurnsSnapshot = MeetingCommittedTurnsSnapshot & {
  live_revision: string | null;
};

export type MeetingLiveTurnsRead = MeetingLiveTurnsSnapshot & {
  unchanged: boolean;
  status?: MeetingSessionStatus;
};

const MAX_COMMAND_ERRORS = 12;

type NativeInputPreparationStatus = InputPreparationStatus & {
  backend_id?: string;
  input_device_name?: string | null;
  prepared?: boolean;
  running?: boolean;
  target_sample_rate_hz?: number;
  target_channels?: number;
};

function commandFallback(message: string, state = "frontend_bridge_error"): CommandResult {
  return { ok: false, state, message };
}

function helperWorkerFallback(task: string, message: string): HelperBridgeWorkerResponse {
  return {
    ok: false,
    state: "frontend_bridge_error",
    task,
    request_id: "",
    scheduler_priority: "diagnostic",
    message,
    generation_token: 0,
    runtime_claim: "frontend_bridge_unavailable",
    worker_response_json: JSON.stringify({
      ok: false,
      stage: task,
      blocker: "frontend_bridge_unavailable",
      note: message,
    }),
  };
}

function inputStatusFallback(message: string): InputPreparationStatus {
  return {
    ready: false,
    selected_device_name: null,
    device_count: 0,
    blocker: "frontend_bridge_unavailable",
    note: message,
  };
}

function normalizeInputStatus(status: NativeInputPreparationStatus): InputPreparationStatus {
  return {
    ...status,
    ready: status.ready ?? status.prepared ?? false,
    selected_device_name: status.selected_device_name ?? status.input_device_name ?? null,
    device_count: status.device_count ?? (status.input_device_name ? 1 : 0),
    blocker: status.blocker ?? (status.prepared === false ? "audio_input:not_prepared" : undefined),
    note: status.note ?? "Audio input status checked.",
  };
}

function audioQualityFallback(): AudioQualityReport {
  return {
    available: false,
    quality: "unavailable",
    label: "Run Mic Test to measure",
    rms: 0,
    peak: 0,
    clipping_ratio: 0,
    active_frame_ratio: 0,
    buffered_duration_ms: 0,
    blocker: "frontend_bridge_unavailable",
    note: "Audio quality is unavailable right now.",
  };
}

function audioDevicesFallback(message: string): AudioDeviceListReport {
  return {
    ok: false,
    input_devices: [],
    output_devices: [],
    ambiguous_input_names: [],
    ambiguous_output_names: [],
    blocker: "frontend_bridge_unavailable",
    note: message,
  };
}

function audioDeviceProbeFallback(message: string): AudioDeviceProbeReport {
  return {
    ok: false,
    device_kind: "meeting_sound",
    requested_device_id: null,
    resolved_device_name: null,
    is_default: false,
    sample_rate_hz: null,
    channels: null,
    blocker: "frontend_bridge_unavailable",
    note: message,
  };
}

function virtualMicRouteFallback(): VirtualMicRouteContractStatus {
  return {
    ok: false,
    route_ready: false,
    route_pair_id: null,
    selected_output_device: null,
    selected_input_device: null,
    output_device_found: false,
    input_device_found: false,
    evidence_path: null,
    route_output_contract_json: "",
    available_output_devices: [],
    available_input_devices: [],
    blocker: "frontend_bridge_unavailable",
    next_action: "retry_route_status",
    runtime_claim: "frontend_bridge_unavailable",
    updated_unix_ms: Date.now(),
  };
}

function meetingCommittedTurnsFallback(message: string): MeetingCommittedTurnsSnapshot {
  return {
    ok: false,
    has_session: false,
    session_id: null,
    turns: [],
    dropped_turn_count: 0,
    archive_write_errors: 0,
    truncated: false,
    blocker: "frontend_bridge_unavailable",
    note: message,
    runtime_claim: "frontend_bridge_unavailable",
  };
}

async function invokeOr<T>(command: string, args: Record<string, unknown> | undefined, fallback: T): Promise<T> {
  const result = await runCommand<T>(command, args);
  return result ?? fallback;
}

async function invokeNullable<T>(command: string, args?: Record<string, unknown>): Promise<T | null> {
  return runCommand<T>(command, args);
}

async function loadRuntimeSettings(): Promise<RuntimeSettings | null> {
  return invokeNullable<RuntimeSettings>("load_runtime_settings");
}

export const runtimeApi = {
  getCommandErrors(): RuntimeCommandError[] {
    return getRuntimeCommandErrors().slice(0, MAX_COMMAND_ERRORS);
  },

  async setMeetingOutputMuted(muted: boolean): Promise<MeetingMuteActionResult | null> {
    return invokeNullable<MeetingMuteActionResult>("set_meeting_output_muted", { muted });
  },

  async selectMeetingPreferredAudioSource(source: "original" | "translateit"): Promise<MeetingAudioSourceActionResult | null> {
    return invokeNullable<MeetingAudioSourceActionResult>("set_meeting_preferred_audio_source", { source });
  },

  async selectMeetingAudioSource(source: "original" | "translateit"): Promise<MeetingAudioSourceActionResult | null> {
    return invokeNullable<MeetingAudioSourceActionResult>("set_meeting_audio_source", { source });
  },

  async listMeetingLibrary(): Promise<MeetingLibrary> {
    return invokeOr<MeetingLibrary>(
      "list_meeting_library", undefined,
      { ok: false, revision: 0, projects: [], sessions: [], active_write_errors: 0,
        message: "Meeting library is unavailable. No names or categories were changed." },
    );
  },

  async updateMeetingLibrary(change: MeetingLibraryChange): Promise<MeetingLibrary> {
    return invokeOr<MeetingLibrary>(
      "update_meeting_library", { change },
      { ok: false, revision: 0, projects: [], sessions: [], active_write_errors: 0,
        message: "Meeting library change could not be verified. Refresh before retrying." },
    );
  },

  async loadKeybindSettings(): Promise<NativeKeybindSettingsResult> {
    return invokeOr<NativeKeybindSettingsResult>(
      "load_keybind_settings", undefined,
      { ok: false, configuration: null, message: "Keybind preferences could not be verified." },
    );
  },

  async recoverKeybindSettings(): Promise<NativeKeybindSettingsResult> {
    return invokeOr<NativeKeybindSettingsResult>(
      "recover_keybind_settings", undefined,
      { ok: false, configuration: null, message: "Keybind recovery could not be verified." },
    );
  },

  async getStorageInventory(): Promise<StorageInventory> {
    return invokeOr<StorageInventory>(
      "get_storage_inventory", undefined,
      { ok: false, categories: [], message: "Storage inventory could not be verified." },
    );
  },

  async listManagedMeetings(after: string | null = null): Promise<ManagedStoragePage> {
    return invokeOr<ManagedStoragePage>("list_managed_meetings", { after },
      { ok: false, items: [], next_cursor: null, message: "Meeting storage could not be listed." });
  },

  async deleteManagedMeeting(sessionId: string, deleteConfirmed: boolean): Promise<SavedMeetingActionResult> {
    return invokeOr<SavedMeetingActionResult>("delete_managed_meeting", { sessionId, deleteConfirmed },
      { ok: false, message: "Deletion could not be confirmed. Check the remaining Meeting data." });
  },

  async listManagedVoiceModels(after: string | null = null, versionId: string | null = null): Promise<ManagedStoragePage> {
    return invokeOr<ManagedStoragePage>("list_managed_voice_models", { after, versionId },
      { ok: false, items: [], next_cursor: null, message: "Voice storage could not be listed." });
  },

  async deleteManagedVoiceModel(versionId: string, deleteConfirmed: boolean): Promise<SavedMeetingActionResult> {
    return invokeOr<SavedMeetingActionResult>("delete_managed_voice_model", { versionId, deleteConfirmed },
      { ok: false, message: "Voice deletion could not be confirmed. Refresh the library." });
  },

  async openStorageFolder(): Promise<SavedMeetingActionResult> {
    return invokeOr<SavedMeetingActionResult>(
      "open_storage_folder", undefined,
      { ok: false, message: "Local storage folder could not be opened." },
    );
  },

  async listSavedMeetingTranscripts(): Promise<SavedMeetingSessions> {
    return invokeOr<SavedMeetingSessions>(
      "list_saved_meeting_transcripts", undefined,
      { ok: false, sessions: [], message: "Saved Meeting transcripts are temporarily unavailable.", active_write_errors: 0 },
    );
  },

  async getSavedMeetingTranscriptPreview(sessionId: string): Promise<MeetingCommittedTurnsSnapshot> {
    return invokeOr<MeetingCommittedTurnsSnapshot>(
      "get_saved_meeting_transcript_preview", { sessionId },
      meetingCommittedTurnsFallback("Saved Meeting preview could not be loaded."),
    );
  },

  async deleteSavedMeetingTranscript(sessionId: string): Promise<SavedMeetingActionResult> {
    return invokeOr<SavedMeetingActionResult>(
      "delete_saved_meeting_transcript", { sessionId },
      { ok: false, message: "Saved transcript could not be deleted." },
    );
  },

  async previewSavedMeetingTranscriptHtml(sessionId: string): Promise<SavedMeetingHtmlPreview> {
    return invokeOr<SavedMeetingHtmlPreview>(
      "preview_saved_meeting_transcript_html", { sessionId },
      { ok: false, html: "", entry_count: 0, message: "HTML preview is unavailable." },
    );
  },

  async exportSavedMeetingTranscriptHtml(sessionId: string): Promise<SavedMeetingHtmlResult> {
    return invokeOr<SavedMeetingHtmlResult>(
      "export_saved_meeting_transcript_html", { sessionId },
      { ok: false, file_path: null, turn_count: 0, incomplete: true, message: "HTML export is unavailable." },
    );
  },

  async openSavedMeetingHtml(sessionId: string, fileName: string, showFolder: boolean): Promise<SavedMeetingActionResult> {
    return invokeOr<SavedMeetingActionResult>(
      "open_saved_meeting_html", { sessionId, fileName, showFolder },
      { ok: false, message: "Saved HTML could not be opened." },
    );
  },

  async getMeetingCommittedTurns(knownRevision?: string | null): Promise<MeetingLiveTurnsRead> {
    const message = "Meeting transcript is temporarily unavailable because the frontend bridge could not call Tauri.";
    return invokeOr<MeetingLiveTurnsRead>(
      "get_meeting_committed_turns",
      { reconcile: knownRevision === undefined ? null : { known_revision: knownRevision } },
      {
        ...meetingCommittedTurnsFallback(message),
        live_revision: null,
        unchanged: false,
        status: meetingSessionStatusFallback(message),
      },
    );
  },

  async getRecentMeetingTranscript(): Promise<MeetingCommittedTurnsSnapshot> {
    return invokeOr<MeetingCommittedTurnsSnapshot>(
      "get_recent_meeting_transcript",
      undefined,
      meetingCommittedTurnsFallback("The most recently ended Meeting transcript is unavailable."),
    );
  },

  async getVirtualMicRouteStatus(): Promise<VirtualMicRouteContractStatus> {
    return invokeOr<VirtualMicRouteContractStatus>(
      "get_virtual_mic_route_contract_status",
      undefined,
      virtualMicRouteFallback(),
    );
  },

  async helperBridgeWorkerStatus(): Promise<HelperBridgeWorkerResponse> {
    return invokeOr<HelperBridgeWorkerResponse>(
      "helper_bridge_worker_status",
      undefined,
      helperWorkerFallback("status", "Worker status failed before reaching the Tauri command bridge."),
    );
  },

  async getAudioQuality(): Promise<AudioQualityReport> {
    return invokeOr<AudioQualityReport>(
      "get_audio_quality",
      undefined,
      audioQualityFallback(),
    );
  },

  async listAudioDevices(): Promise<AudioDeviceListReport> {
    return invokeOr<AudioDeviceListReport>(
      "list_audio_devices",
      undefined,
      audioDevicesFallback("Audio device list is unavailable because the frontend bridge could not call Tauri."),
    );
  },

  async probeInputDeviceCandidate(deviceId: string | null): Promise<InputPreparationStatus> {
    const status = await invokeOr<NativeInputPreparationStatus>(
      "probe_input_device_candidate",
      { deviceId },
      inputStatusFallback("Microphone candidate could not be checked because the frontend bridge could not call Tauri."),
    );
    return normalizeInputStatus(status);
  },

  async probeOutputDeviceCandidate(deviceId: string | null): Promise<AudioDeviceProbeReport> {
    return invokeOr<AudioDeviceProbeReport>(
      "probe_output_device_candidate",
      { deviceId },
      audioDeviceProbeFallback("Meeting sound candidate could not be checked because the frontend bridge could not call Tauri."),
    );
  },

  async loadSettings(): Promise<RuntimeSettings | null> {
    return loadRuntimeSettings();
  },

  async saveSettings(settings: RuntimeSettings, expectedSettings: RuntimeSettings): Promise<CommandResult> {
    return invokeOr<CommandResult>(
      "save_product_settings",
      { settings, expectedSettings },
      commandFallback("Settings could not be saved because the frontend bridge could not call Tauri."),
    );
  },

  async selectTranslationEngine(
    engine: "local",
    expectedCurrentEngine: "local" | "codex",
  ): Promise<CommandResult> {
    return invokeOr<CommandResult>(
      "select_translation_engine",
      { engine, expectedCurrentEngine },
      commandFallback("Translation engine selection could not be verified because the desktop runtime is unavailable."),
    );
  },

  async confirmUnverifiedTranslationEngine(engine: "local"): Promise<CommandResult> {
    return invokeOr<CommandResult>(
      "confirm_unverified_translation_engine",
      { engine },
      commandFallback("Engine confirmation could not be verified because the frontend bridge could not call Tauri."),
    );
  },

  async selectAudioDevice(kind: "microphone" | "meeting-sound", deviceId: string | null): Promise<AudioDeviceSelectionCommandResult | null> {
    return invokeNullable<AudioDeviceSelectionCommandResult>("select_product_audio_device", { kind, deviceId });
  },

  async verifyModels(): Promise<ModelInventoryReport | null> {
    return invokeNullable<ModelInventoryReport>("verify_models");
  },
};
