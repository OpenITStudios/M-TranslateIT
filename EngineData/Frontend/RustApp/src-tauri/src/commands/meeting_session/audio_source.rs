use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use crate::engine::audio::finalized_utterance::reset_finalized_outbound_speech_boundary;
use crate::engine::audio::meeting_output::{
    cancel_meeting_output_for_generation, start_original_voice_output, stop_original_voice_output,
    original_voice_output_healthy, confirm_translated_output_released_for_source_switch,
};
use crate::engine::audio::original_voice_pcm;
use crate::engine::runtime_state::{
    latest_runtime_session_state, mark_runtime_session_cleanup_incomplete,
    runtime_generation_is_authoritative, APPLICATION_MEETING_OWNER_ID,
};
use super::super::helper_bridge::{
    get_helper_bridge_status, prepare_required_outbound_ai_runtime,
    required_outbound_voice_actor_token, initialize_helper_for_original_meeting,
};
use super::consumer_runtime::ensure_meeting_outbound_consumer;
use super::playback_runtime::ensure_meeting_playback_runtime;
use super::super::virtual_mic_route::get_bound_virtual_mic_output_device;
// Exclusive source preparation only. Mute and final cutover share the
// existing Meeting lifecycle gate; do not hold it across native AI preparation.
static SOURCE_CHANGE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static PREFER_ORIGINAL: AtomicBool = AtomicBool::new(false);

pub(super) fn preferred_source() -> &'static str {
    if PREFER_ORIGINAL.load(Ordering::Acquire) { "original" } else { "translateit" }
}

pub(super) fn remember_preferred_source(source: &str) {
    if matches!(source, "original" | "translateit") {
        PREFER_ORIGINAL.store(source == "original", Ordering::Release);
    }
}

/// Keep the pre-Start choice in the same native owner as the Live source.
/// This is ephemeral intent; it does not change Windows audio devices.
pub(super) fn set_preferred_source(source: &str) -> MeetingAudioSourceActionResult {
    if !matches!(source, "original" | "translateit") {
        return MeetingAudioSourceActionResult {
            ok: false, source: preferred_source().to_string(),
            message: "Unknown microphone source.".to_string(),
        };
    }
    let Ok(_lock) = SOURCE_CHANGE_LOCK.get_or_init(|| Mutex::new(())).try_lock() else {
        return MeetingAudioSourceActionResult {
            ok: false, source: preferred_source().to_string(),
            message: "Meeting source selection is temporarily unavailable.".to_string(),
        };
    };
    let Ok(_lifecycle) = super::lifecycle::try_settings_mutation_guard() else {
        return MeetingAudioSourceActionResult {
            ok: false, source: preferred_source().to_string(),
            message: "Meeting transition is in progress.".to_string(),
        };
    };
    let state = latest_runtime_session_state();
    if state.has_active_session || state.snapshot.is_some()
        || super::lifecycle::transient_stop_cleanup_pending()
    {
        return MeetingAudioSourceActionResult {
            ok: false, source: preferred_source().to_string(),
            message: "You can choose the next source only before Meeting starts.".to_string(),
        };
    }
    remember_preferred_source(source);
    MeetingAudioSourceActionResult {
        ok: true, source: preferred_source().to_string(),
        message: if source == "original" {
            "Original Voice selected for the next Meeting."
        } else {
            "TranslateIT Voice selected for the next Meeting."
        }.to_string(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingAudioSourceActionResult {
    pub ok: bool,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingMuteActionResult {
    pub ok: bool,
    pub muted: bool,
    pub message: String,
}
fn response(ok: bool, generation: Option<u64>, message: &str) -> MeetingAudioSourceActionResult {
    MeetingAudioSourceActionResult {
        ok,
        source: if generation.is_some_and(original_voice_pcm::is_original_active) {
            "original".to_string()
        } else { "translateit".to_string() },
        message: message.to_string(),
    }
}
// AI preparation may overlap Stop. Recheck the session before admitting native
// output or worker consumers; source switching never owns a second Meeting.
fn still_live(generation: u64, session_id: &str) -> bool {
    runtime_generation_is_authoritative(generation)
        && latest_runtime_session_state().snapshot.is_some_and(|session| {
            session.generation == generation
                && session.session_id == session_id
                && session.owner_id == APPLICATION_MEETING_OWNER_ID
                && session.authority_active && session.phase == "live"
        })
}

// Uncertain native output teardown must never silently enable the other source.
// Revoke authority and expose canonical Stop as the only recovery action.
fn require_stop(generation: u64, reason: &str) -> MeetingAudioSourceActionResult {
    let _ = mark_runtime_session_cleanup_incomplete(generation, true, reason);
    original_voice_pcm::stop(generation);
    super::wake_playback_waiters();
    response(false, Some(generation),
        "Microphone switching could not safely finish. Audio is blocked; select Stop Microphone to recover.")
}

/// Mute is an output gate, never a third microphone source. The same atomic
/// source gate covers Original and translated playback, independent of AI.
pub(super) fn set_muted(muted: bool, expected_generation: Option<u64>) -> MeetingMuteActionResult {
    let reply = |ok: bool, generation: Option<u64>, message: &str| MeetingMuteActionResult {
        ok,
        muted: generation.is_some_and(original_voice_pcm::is_output_muted),
        message: message.to_string(),
    };
    // The long AI preparation does not own this gate. A final source cutover,
    // Start or Stop can temporarily reject a competing control without waiting.
    let Ok(_lock) = super::lifecycle::try_settings_mutation_guard() else {
        let generation = latest_runtime_session_state().snapshot.map(|session| session.generation);
        return reply(false, generation, "Meeting transition is in progress. Check the microphone state before retrying.");
    };
    let current = latest_runtime_session_state();
    let Some(session) = current.snapshot.filter(|item|
        item.owner_id == APPLICATION_MEETING_OWNER_ID
            && item.authority_active && item.phase == "live") else {
        return reply(false, None, "Start the Meeting before using Mute.");
    };
    let generation = session.generation;
    if Some(generation) != expected_generation {
        return reply(false, Some(generation), "Meeting changed before microphone control.");
    }
    let original = original_voice_pcm::is_original_active(generation);
    if !original_voice_pcm::live_source_matches(generation, original) {
        return reply(false, Some(generation), "Meeting audio source is unavailable.");
    }
    if muted {
        // Silence both output paths before touching VAD or cancelling TTS.
        if let Err(error) = original_voice_pcm::set_output_muted(generation, true) {
            let _ = mark_runtime_session_cleanup_incomplete(generation, true, error);
            super::wake_playback_waiters();
            return reply(false, Some(generation), "Mute could not be verified. Use Stop to recover.");
        }
        super::wake_playback_waiters();
    } else if !original_voice_pcm::is_output_muted(generation) {
        // Repeated Unmute must not discard an active speech boundary.
        return reply(still_live(generation, &session.session_id), Some(generation),
            "Microphone is already unmuted.");
    }

    // Keep output muted until the existing translated speech boundary is
    // reset. Original does not require a VAD producer to pass raw PCM.
    let boundary_reset = reset_finalized_outbound_speech_boundary(&session.session_id, generation).is_some();
    let cancelled = !muted || cancel_meeting_output_for_generation(generation);
    if (!original && !boundary_reset) || !cancelled {
        let _ = mark_runtime_session_cleanup_incomplete(
            generation, true, "Mute control could not confirm audio cleanup.");
        return reply(false, Some(generation),
            "Audio cleanup is uncertain. Microphone remains muted; use Stop to recover.");
    }
    if !still_live(generation, &session.session_id) {
        return reply(false, Some(generation), "Meeting stopped during microphone control.");
    }
    if !muted {
        // Reopen only after the reset and exact session recheck.
        if let Err(error) = original_voice_pcm::set_output_muted(generation, false) {
            let _ = mark_runtime_session_cleanup_incomplete(generation, true, error);
            super::wake_playback_waiters();
            return reply(false, Some(generation), "Unmute could not be verified. Use Stop to recover.");
        }
    }
    reply(true, Some(generation), if muted {
        "Microphone muted. Both Original and TranslateIT voice outputs are silent."
    } else {
        "Microphone unmuted. Only newly captured audio will be sent."
    })
}

// Both cutovers close the same existing output gate. Restore the user's
// previous mute choice only after the destination owns the verified stream.
fn finish_source_switch(
    generation: u64, session_id: &str, requested: &str, was_muted: bool,
) -> MeetingAudioSourceActionResult {
    if !still_live(generation, session_id) {
        return response(false, Some(generation), "Meeting stopped during source switching.");
    }
    if !original_voice_pcm::live_source_matches(generation, requested == "original")
        || super::preflight::required_resource_failure(generation, session_id, requested == "original", false).is_some()
        || (!was_muted && original_voice_pcm::set_output_muted(generation, false).is_err())
    {
        return require_stop(generation, "Source cutover could not restore verified microphone control.");
    }
    remember_preferred_source(requested);
    response(true, Some(generation), if requested == "original" {
        "Original Microphone selected."
    } else { "TranslateIT Audio selected." })
}

/// Switch exactly one source for the already-live Meeting generation.
pub(super) fn set_source(requested: &str, expected_generation: Option<u64>) -> MeetingAudioSourceActionResult {
    if !matches!(requested, "original" | "translateit") {
        return response(false, None, "Unknown microphone source.");
    }
    let Ok(_transition) = SOURCE_CHANGE_LOCK.get_or_init(|| Mutex::new(())).try_lock() else {
        return response(false, None, "Microphone source control is temporarily unavailable.");
    };
    let current = latest_runtime_session_state();
    let Some(session) = current.snapshot.filter(|item| {
        item.owner_id == APPLICATION_MEETING_OWNER_ID && item.authority_active && item.phase == "live"
    }) else {
        return response(false, None, "Start the Meeting before changing microphone source.");
    };
    let generation = session.generation;
    if Some(generation) != expected_generation {
        return response(false, Some(generation), "Meeting changed before source switching.");
    }
    let session_id = session.session_id;
    let original = original_voice_pcm::is_original_active(generation);
    if !original_voice_pcm::live_source_matches(generation, original) {
        return response(false, Some(generation), "Meeting audio source is unavailable.");
    }
    if (requested == "original") == original {
        let Ok(_cutover) = super::lifecycle::try_settings_mutation_guard() else {
            return response(false, Some(generation), "Meeting transition is in progress. Check the current microphone state.");
        };
        if !still_live(generation, &session_id)
            || !original_voice_pcm::live_source_matches(generation, original)
            || super::preflight::required_resource_failure(generation, &session_id, original, false).is_some()
        {
            return response(false, Some(generation), "The selected microphone source is unavailable. Check Meeting status or Stop to recover.");
        }
        return response(true, Some(generation), "Microphone source is already selected.");
    }
    if requested == "translateit" {
        if !super::local_translated_meeting_route_admitted() {
            // Original Microphone remains authoritative: a selected Codex
            // route must not secretly warm the Local ASR/MiLMMT path.
            return response(false, Some(generation),
                "Your saved Codex Voice preference is retired. Original Microphone stays active. Select Local in Settings after Stop.");
        }
        let mut helper = get_helper_bridge_status();
        if matches!(helper.state.as_str(), "stopped" | "not_started") {
            if initialize_helper_for_original_meeting(generation, &session_id).is_err() {
                return response(false, Some(generation),
                    "Translation runtime could not start. Original Microphone stays active.");
            }
            helper = get_helper_bridge_status();
        }
        if helper.state != "ready" || !helper.provider_ready {
            return response(false, Some(generation),
                "Translation runtime is unavailable. Original Microphone stays active.");
        }
        if required_outbound_voice_actor_token(generation).is_none()
            && prepare_required_outbound_ai_runtime(generation).is_err()
        {
            return response(false, Some(generation),
                "AI translation validation failed. Original Microphone stays active.");
        }
        if required_outbound_voice_actor_token(generation).is_none() {
            return response(false, Some(generation),
                "A usable translation voice is not ready. Original Microphone stays active.");
        }
        if !still_live(generation, &session_id) {
            return response(false, Some(generation),
                "Meeting stopped during translation preparation.");
        }
        // Only final admission and cutover own the lifecycle gate. Mute can
        // complete while native preparation is running on the source owner.
        let Ok(_cutover) = super::lifecycle::try_settings_mutation_guard() else {
            return response(false, Some(generation), "Meeting transition is in progress. Audio source was not switched.");
        };
        if !still_live(generation, &session_id) || !original_voice_pcm::live_source_matches(generation, true) {
            return response(false, Some(generation), "Meeting changed during translation preparation.");
        }
        if ensure_meeting_playback_runtime(generation, &session_id).is_err()
            || ensure_meeting_outbound_consumer(generation, &session_id).is_err()
        {
            return response(false, Some(generation),
                "Translation output could not initialize. Original Microphone stays active.");
        }
        // Reuse canonical current preflight: the generation-bound virtual
        // route, microphone, Local admission and functional capability must
        // still hold after preparation. Do not open a second output probe
        // stream while the verified Original stream owns the endpoint.
        if !super::preflight::build_preflight().ready_for_start
            || required_outbound_voice_actor_token(generation).is_none()
            || super::preflight::required_resource_failure(generation, &session_id, false, true).is_some()
            || original_voice_output_healthy(generation) != Some(true)
            || !still_live(generation, &session_id)
            || !original_voice_pcm::live_source_matches(generation, true)
        {
            return response(false, Some(generation), "Translation prerequisites changed. Audio source was not switched.");
        }
        let was_muted = original_voice_pcm::is_output_muted(generation);
        if original_voice_pcm::set_output_muted(generation, true).is_err() {
            return require_stop(generation, "Could not close microphone output for source switching.");
        }
        if !stop_original_voice_output(generation) {
            return require_stop(generation, "Original output cleanup failed during source switching.");
        }
        if reset_finalized_outbound_speech_boundary(&session_id, generation).is_none() {
            return require_stop(generation, "Could not reset the translated speech boundary.");
        }
        return finish_source_switch(generation, &session_id, "translateit", was_muted);
    }
    let Ok(_cutover) = super::lifecycle::try_settings_mutation_guard() else {
        return response(false, Some(generation), "Meeting transition is in progress. Audio source was not switched.");
    };
    if !still_live(generation, &session_id) || !original_voice_pcm::live_source_matches(generation, false) {
        return response(false, Some(generation), "Meeting changed before source switching.");
    }
    // Original does not depend on AI or playback worker readiness, but
    // it cannot recover a missing physical microphone. Do not close the
    // selected source before this shared prerequisite is verified.
    if crate::engine::audio::live_capture::meeting_capture_owner_healthy(&session_id) != Some(true) {
        return response(false, Some(generation), "Microphone capture is unavailable. Stop the Meeting to recover.");
    }
    let output_device = match get_bound_virtual_mic_output_device(generation) {
        Ok(device) => device,
        Err(_) => return response(false, Some(generation), "Virtual microphone route is unavailable."),
    };
    if !still_live(generation, &session_id) {
        return response(false, Some(generation), "Meeting stopped before source switching.");
    }
    let was_muted = original_voice_pcm::is_output_muted(generation);
    if original_voice_pcm::set_output_muted(generation, true).is_err() {
        return require_stop(generation, "Could not close microphone output for source switching.");
    }
    let Ok(epoch) = original_voice_pcm::next_original_epoch(generation) else {
        return require_stop(generation, "Audio source state is unavailable.");
    };
    // Revoke the old translated epoch before resetting its speech boundary.
    if original_voice_pcm::begin(generation, epoch).is_err()
        || reset_finalized_outbound_speech_boundary(&session_id, generation).is_none()
    {
        return require_stop(generation, "Original microphone or speech boundary could not initialize.");
    }
    // The previous translated source epoch is now invalid.
    super::wake_playback_waiters();
    if !cancel_meeting_output_for_generation(generation)
        || !confirm_translated_output_released_for_source_switch(generation)
    {
        return require_stop(generation, "Translated output cancellation was not confirmed.");
    }
    if !still_live(generation, &session_id) {
        original_voice_pcm::stop(generation);
        return response(false, Some(generation), "Meeting stopped during source switching.");
    }
    match start_original_voice_output(&output_device, generation, epoch) {
        Ok(()) if still_live(generation, &session_id) => {
            finish_source_switch(generation, &session_id, "original", was_muted)
        },
        Ok(()) => {
            original_voice_pcm::stop(generation);
            response(false, Some(generation), "Meeting stopped during source switching.")
        }
        Err(_) => require_stop(generation, "Original output could not start safely after switching."),
    }
}
