import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { runCommand } from "../shared/tauriBridge";

export type QuickVoicePreviewResult = {
  ok: boolean;
  state: string;
  message: string;
};

export type MyVoiceEvaluationSample = {
  line_id: number;
  exact_text: string;
  wav_file: string;
  sha256: string;
  speaker_similarity: number;
  intelligibility_text: string;
  intelligibility_wer: number;
  artifact_flags: string[];
};

export type MyVoiceBuildStatus = {
  active: boolean;
  preview_active: boolean;
  native_pins_ready: boolean;
  generation: number | null;
  phase: string;
  message: string;
  accepted_take_count: number;
  accepted_duration_ms: number;
  minimum_duration_ms: number;
  can_build: boolean;
  evaluation_ready: boolean;
  evaluation_review_id: string | null;
  evaluation_samples: MyVoiceEvaluationSample[];
  approved_voice_ready: boolean;
  selected_voice_kind: "built_in" | "personal" | "none" | "unknown";
  selected_builtin_voice_id: "MaleVoice" | "FemaleVoice" | null;
  selected_personal_version_id?: string | null;
  selected_personal_display_name?: string | null;
  saved_personal_voice_available: boolean;
};

// Presentation validation mirrors the bounded native name contract. Names
// are data, never file paths or immutable version identities.
export function validVoiceDisplayName(name: string): boolean {
  const value = name.trim();
  return value.length > 0 && Array.from(value).length <= 80
    && !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(value);
}

export type ActorVersionItem = {
  version_id: string;
  engine_revision: string;
  model_bytes: number;
  display_name?: string | null;
  display_name_unverified?: boolean;
  verification_required: boolean;
};

export type ActorVersionPage = {
  items: ActorVersionItem[];
  next_cursor: string | null;
  attention_entries: number;
};

export type MyVoiceBuildActionResult = {
  ok: boolean;
  state: string;
  message: string;
  build: MyVoiceBuildStatus;
};

export type MyVoiceBuildRuntimeEvent = {
  revision: number;
  reason: string;
  generation: number;
};

function unavailableStatus(): MyVoiceBuildStatus {
  return {
    active: false,
    preview_active: false,
    generation: null,
    phase: "unavailable",
    message: "My Voice build status is unavailable.",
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
    selected_personal_version_id: null,
    selected_personal_display_name: null,
    saved_personal_voice_available: false,
  };
}

function productMessage(message: string): string {
  return message.replace(/\bVoiceLab\b/g, "My Voice");
}

function normalizeStatus(status: MyVoiceBuildStatus): MyVoiceBuildStatus {
  return {
    ...status,
    message: productMessage(status.message),
  };
}

function unavailableAction(message: string): MyVoiceBuildActionResult {
  return { ok: false, state: "frontend_bridge_error", message, build: unavailableStatus() };
}

function normalizeAction(action: MyVoiceBuildActionResult): MyVoiceBuildActionResult {
  return {
    ...action,
    message: productMessage(action.message),
    build: normalizeStatus(action.build),
  };
}

export const myVoiceBuildApi = {
  async listActorVersions(after: string | null = null): Promise<ActorVersionPage | null> {
    return runCommand<ActorVersionPage>("get_voice_lab_actor_versions", { after });
  },

  async verifySelectedVoiceVersion(versionId: string): Promise<boolean | null> {
    // Explicit-only streaming SHA-256 of the current selected model, not
    // part of the routine status poll or selected voice kind check.
    if (!/^[0-9a-f]{64}$/.test(versionId)) return null;
    return runCommand<boolean>("get_voice_lab_selected_version_match", { versionId });
  },
  async selectActorVersion(versionId: string, replaceConfirmed: boolean): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("select_product_voice_version", {
      versionId, replaceConfirmed,
    });
    return action ? normalizeAction(action) : unavailableAction("Could not verify the saved version selection.");
  },
  async getStatus(): Promise<MyVoiceBuildStatus> {
    const status = await runCommand<MyVoiceBuildStatus>("get_voice_lab_build_status");
    return status ? normalizeStatus(status) : unavailableStatus();
  },

  async start(authorizedVoiceConfirmed: boolean): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("start_product_voice_build", { authorizedVoiceConfirmed });
    return action
      ? normalizeAction(action)
      : unavailableAction("My Voice could not start creating your voice.");
  },

  async improve(archiveIds: string[], authorizedVoiceConfirmed: boolean): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("start_product_voice_improvement", {
      archiveIds, authorizedVoiceConfirmed,
    });
    return action ? normalizeAction(action) : unavailableAction(
      "Couldn't verify whether My Voice improvement started. Check status before trying again.",
    );
  },

  async cancel(): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("cancel_product_voice_build");
    return action
      ? normalizeAction(action)
      : unavailableAction("My Voice could not confirm that creation stopped.");
  },

  async renameActorVersion(versionId: string, displayName: string): Promise<string | null> {
    if (!/^[0-9a-f]{64}$/.test(versionId) || !validVoiceDisplayName(displayName)) return null;
    return runCommand<string>("rename_product_voice_version", { versionId, displayName: displayName.trim() });
  },
  async approve(saveConfirmed: boolean, reviewId: string, displayName: string): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("approve_product_voice_candidate", {
      saveConfirmed,
      reviewId,
      displayName,
    });
    return action
      ? normalizeAction(action)
      : unavailableAction("My Voice could not approve the new voice.");
  },

  // These actions are for My Voice creation only. No selection or Meeting mutation.
  async generateQuickPreview(): Promise<QuickVoicePreviewResult> {
    return (await runCommand<QuickVoicePreviewResult>("generate_voice_lab_quick_preview"))
      ?? { ok: false, state: "unavailable", message: "Quick Preview is unavailable." };
  },

  async cancelQuickPreview(): Promise<QuickVoicePreviewResult> {
    return (await runCommand<QuickVoicePreviewResult>("cancel_voice_lab_quick_preview"))
      ?? { ok: false, state: "unavailable", message: "Quick Preview cancellation is unavailable." };
  },

  async getQuickPreviewAudio(): Promise<ArrayBuffer | null> {
    return runCommand<ArrayBuffer>("get_voice_lab_quick_preview_audio");
  },

  async getSavedPersonalPreviewAudio(versionId: string): Promise<ArrayBuffer | null> {
    if (!/^[0-9a-f]{64}$/.test(versionId)) return null;
    return runCommand<ArrayBuffer>("get_saved_personal_preview_audio", { versionId });
  },

  async getBuiltinPreviewAudio(voiceId: string): Promise<ArrayBuffer | null> {
    return runCommand<ArrayBuffer>("get_builtin_voice_preview_audio", { voiceId });
  },

  async selectBuiltin(voiceId: string, authorizedVoiceConfirmed: boolean): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("select_product_builtin_voice", {
      voiceId,
      authorizedVoiceConfirmed,
    });
    return action ? normalizeAction(action) : unavailableAction("My Voice could not switch to that built-in voice.");
  },

  async selectSavedPersonalVoice(): Promise<MyVoiceBuildActionResult> {
    const action = await runCommand<MyVoiceBuildActionResult>("select_product_saved_personal_voice");
    return action ? normalizeAction(action) : unavailableAction("Could not select your saved My Voice.");
  },

  async getEvaluationAudio(lineId: number, reviewId: string, expectedSha256: string): Promise<ArrayBuffer | null> {
    if (!/^[0-9a-f]{64}$/.test(expectedSha256)) return null;
    const bytes = await runCommand<ArrayBuffer>("get_voice_lab_evaluation_audio", { lineId, reviewId });
    const subtle = globalThis.crypto?.subtle;
    if (!bytes || bytes.byteLength < 44 || !subtle) return null;
    try {
      const digest = await subtle.digest("SHA-256", bytes);
      const actual = Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
      return actual === expectedSha256 ? bytes : null;
    } catch {
      return null;
    }
  },

  subscribeRuntime(
    listener: (event: MyVoiceBuildRuntimeEvent) => void,
  ): Promise<UnlistenFn> {
    return listen<MyVoiceBuildRuntimeEvent>("translateit://voice-build-runtime", (event) => {
      listener(event.payload);
    });
  },
};
