use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::engine::audio::finalized_utterance::reset_finalized_incoming_speech_boundary;
use crate::engine::audio::meeting_sound_capture::stop_meeting_sound_capture_runtime_for_session;

use super::incoming_deferred::clear_deferred_incoming_queue_for_session;
use super::session_state::{resume_suppressed_incoming, update_incoming_status};

struct MeetingSelfOutputSuppression {
    session_id: String,
    active: Arc<AtomicU64>,
}

pub(super) struct SelfOutputSuppressionGuard {
    active: Arc<AtomicU64>,
    closed_epoch: u64,
    session_id: String,
}

impl Drop for SelfOutputSuppressionGuard {
    fn drop(&mut self) {
        // Keep the callback gate closed while resetting the old boundary.
        // The old guard must not reset the producer of another session.
        if reset_finalized_incoming_speech_boundary(&self.session_id).is_err() {
            self.active.store(u64::MAX, Ordering::Release);
            let _ = disable_optional_incoming_for_outbound(&self.session_id);
            return;
        }
        // Stop/disable may retire this gate while the old playback guard unwinds.
        if self.active.compare_exchange(
            self.closed_epoch, self.closed_epoch + 1, Ordering::AcqRel, Ordering::Acquire,
        ).is_ok() {
            resume_suppressed_incoming(&self.session_id);
        }
    }
}

static MEETING_SELF_OUTPUT_SUPPRESSION: OnceLock<Mutex<Option<MeetingSelfOutputSuppression>>> =
    OnceLock::new();

fn suppression_store() -> &'static Mutex<Option<MeetingSelfOutputSuppression>> {
    MEETING_SELF_OUTPUT_SUPPRESSION.get_or_init(|| Mutex::new(None))
}

pub(super) fn reset_self_output_suppression(session_id: &str) -> Arc<AtomicU64> {
    let active = Arc::new(AtomicU64::new(0));
    if let Ok(mut guard) = suppression_store().lock() {
        *guard = Some(MeetingSelfOutputSuppression {
            session_id: session_id.to_string(),
            active: Arc::clone(&active),
        });
    }
    active
}

pub(super) fn suppression_handle_for_session(session_id: &str) -> Option<Arc<AtomicU64>> {
    suppression_store()
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .map(|value| (value.session_id.clone(), Arc::clone(&value.active)))
        })
        .filter(|(stored_session, _)| stored_session == session_id)
        .map(|(_, active)| active)
}

pub(super) fn begin_self_output_suppression(session_id: &str) -> Option<SelfOutputSuppressionGuard> {
    let active = suppression_handle_for_session(session_id)?;
    // Close admission before resetting the boundary, rather than leaving
    // an open callback window between the reset and the suppression gate.
    let open_epoch = active.load(Ordering::Acquire);
    let closed_epoch = open_epoch.checked_add(1)?;
    // Even epochs admit capture; odd epochs suppress it. MAX is retired.
    if open_epoch & 1 != 0 || closed_epoch == u64::MAX { return None; }
    active.compare_exchange(open_epoch, closed_epoch, Ordering::AcqRel, Ordering::Acquire).ok()?;
    if reset_finalized_incoming_speech_boundary(session_id).is_err() {
        active.store(u64::MAX, Ordering::Release);
        return None;
    }
    update_incoming_status(
        session_id,
        "suppressed",
        false,
        "",
        "Incoming Meeting Sound is temporarily suppressed while TranslateIT's own English TTS is routed to the Meeting Microphone.",
    );
    Some(SelfOutputSuppressionGuard { active, closed_epoch, session_id: session_id.to_string() })
}

pub(super) fn disable_optional_incoming_for_outbound(session_id: &str) -> String {
    // Keep any retained or late-opening capture closed, even if cleanup fails.
    if let Some(active) = suppression_handle_for_session(session_id) {
        active.store(u64::MAX, Ordering::Release);
    }
    // Revoke incoming eligibility before clearing its producer or deferred queue.
    // An in-flight ASR/translation must not requeue work after cleanup starts.
    // Required outbound playback remains independent of this optional lane.
    update_incoming_status(
        session_id,
        "disabled",
        true,
        "meeting_incoming:self_output_suppression_unavailable",
        "Incoming Meeting Sound was disabled because TranslateIT could not establish self-output suppression. Required outbound translation continues through the Meeting Microphone.",
    );
    // A delayed suppression failure from the prior Meeting must never
    // discard the current Meeting's producer, queue or sound-capture stream.
    // The canonical capture Stop verifies thread exit BEFORE clearing its
    // scoped Silero producer. Do not clear the same producer independently
    // while the callback owner may still be running.
    let capture_stop = stop_meeting_sound_capture_runtime_for_session(session_id);
    let deferred_cleanup = clear_deferred_incoming_queue_for_session(session_id);
    let mut result = capture_stop.message;
    if !capture_stop.ok {
        result.push_str(" Incoming capture or producer cleanup is unverified; canonical Stop retains ownership.");
    }
    if let Err(error) = deferred_cleanup {
        result.push_str(&format!(" Deferred incoming cleanup: {error}"));
    }
    result
}

pub(super) fn clear_self_output_suppression_for_session(session_id: &str) -> bool {
    let cleared = match suppression_store().lock() {
        Ok(mut guard) => {
            if let Some(value) = guard.as_ref() {
                if value.session_id == session_id {
                    value.active.store(u64::MAX, Ordering::Release);
                    *guard = None;
                }
            }
            true
        }
        Err(_) => false,
    };
    let _ = reset_finalized_incoming_speech_boundary(session_id);
    cleared
}
