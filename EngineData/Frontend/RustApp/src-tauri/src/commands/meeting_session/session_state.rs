use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::engine::audio::finalized_utterance::{
    evicted_pending_utterance_count, overflow_dropped_utterance_count, FinalizedMeetingUtterance,
};
use crate::engine::audio::meeting_sound_capture::meeting_sound_capture_status;
use crate::engine::runtime_state::{
    observe_runtime_session, RuntimeSessionSnapshot, APPLICATION_MEETING_OWNER_ID,
};

use super::super::helper_bridge_runtime::unix_ms;
use super::super::incident_log::record_runtime_incident;
use super::{
    MeetingIncomingRuntimeStatus, MeetingOutboundRuntimeStatus, MeetingOutboundTiming,
    MeetingSessionPreflightStatus,
};

struct MeetingStartPreflightRuntime {
    generation: u64,
    status: MeetingSessionPreflightStatus,
}

pub(super) struct OutboundTimingContext {
    pub(super) finalized_at: Instant,
    pub(super) metrics: MeetingOutboundTiming,
}

static MEETING_OUTBOUND_STATUS: OnceLock<Mutex<MeetingOutboundRuntimeStatus>> = OnceLock::new();
static MEETING_INCOMING_STATUS: OnceLock<Mutex<MeetingIncomingRuntimeStatus>> = OnceLock::new();
static MEETING_START_PREFLIGHT: OnceLock<Mutex<Option<MeetingStartPreflightRuntime>>> =
    OnceLock::new();

pub(super) fn idle_outbound_status() -> MeetingOutboundRuntimeStatus {
    MeetingOutboundRuntimeStatus {
        generation: None,
        session_id: None,
        stage: "idle".to_string(),
        utterance_sequence: 0,
        playback_sequence: None,
        output_active: false,
        last_stage_ok: true,
        timing: None,
        overflow_dropped_utterance_count: overflow_dropped_utterance_count(),
        evicted_pending_utterance_count: evicted_pending_utterance_count(),
        blocker: String::new(),
        note: "The finalized-utterance producer and serialized Meeting outbound consumer are source-connected. No output is active until an authoritative Live session produces finalized speech."
            .to_string(),
        updated_unix_ms: unix_ms(),
        runtime_claim: "meeting_outbound_finalized_segment_contract_source_side_not_windows_runtime_proof"
            .to_string(),
    }
}

pub(super) fn idle_incoming_status() -> MeetingIncomingRuntimeStatus {
    MeetingIncomingRuntimeStatus {
        session_id: None,
        stage: "unavailable".to_string(),
        capture_active: false,
        suppressed: false,
        degraded: false,
        blocker: String::new(),
        note: "Incoming Meeting Sound is an optional lane and is not active without an application Meeting session."
            .to_string(),
        updated_unix_ms: unix_ms(),
        runtime_claim: "meeting_incoming_optional_lane_source_contract_not_windows_runtime_proof"
            .to_string(),
    }
}

pub(super) fn outbound_status_store() -> &'static Mutex<MeetingOutboundRuntimeStatus> {
    MEETING_OUTBOUND_STATUS.get_or_init(|| Mutex::new(idle_outbound_status()))
}

fn incoming_status_store() -> &'static Mutex<MeetingIncomingRuntimeStatus> {
    MEETING_INCOMING_STATUS.get_or_init(|| Mutex::new(idle_incoming_status()))
}

fn start_preflight_store() -> &'static Mutex<Option<MeetingStartPreflightRuntime>> {
    MEETING_START_PREFLIGHT.get_or_init(|| Mutex::new(None))
}

pub(super) fn remember_start_preflight(generation: u64, status: MeetingSessionPreflightStatus) {
    if let Ok(mut guard) = start_preflight_store().lock() {
        *guard = Some(MeetingStartPreflightRuntime { generation, status });
    }
}

pub(super) fn current_start_preflight(generation: u64) -> Option<MeetingSessionPreflightStatus> {
    start_preflight_store().lock().ok().and_then(|guard| {
        guard
            .as_ref()
            .filter(|snapshot| snapshot.generation == generation)
            .map(|snapshot| snapshot.status.clone())
    })
}

pub(super) fn clear_start_preflight_for_generation(generation: u64) {
    if let Ok(mut guard) = start_preflight_store().lock() {
        if guard.as_ref().map(|snapshot| snapshot.generation) == Some(generation) {
            *guard = None;
        }
    }
}

pub(super) fn clear_all_start_preflight() {
    if let Ok(mut guard) = start_preflight_store().lock() {
        *guard = None;
    }
}

pub(super) fn current_outbound_status() -> MeetingOutboundRuntimeStatus {
    // Producer drops can occur while inference is busy, with no new stage event.
    // Project canonical atomic counters at snapshot read time, not last update.
    let mut status = outbound_status_store()
        .lock()
        .map(|status| status.clone())
        .unwrap_or_else(|_| idle_outbound_status());
    status.overflow_dropped_utterance_count = overflow_dropped_utterance_count();
    status.evicted_pending_utterance_count = evicted_pending_utterance_count();
    status
}

// A failed self-output suppression permanently disables optional incoming
// for this Meeting session. Delayed worker/capture completion may not replace
// that decision; the next session resets the canonical status owner.
// Only the authoritative Live Meeting may publish its optional-lane status.
// Session rebinding is done by the canonical Start reset, never by a late
// worker result from a different Meeting.
fn incoming_status_update_allowed(
    status: &MeetingIncomingRuntimeStatus,
    session_id: &str,
    current: Option<&RuntimeSessionSnapshot>,
) -> bool {
    let authoritative = current.is_some_and(|session| {
        session.owner_id == APPLICATION_MEETING_OWNER_ID
            && session.session_id == session_id
            && session.authority_active
            && session.phase == "live"
    });
    authoritative
        && status.session_id.as_deref().is_none_or(|owner| owner == session_id)
        && !(status.session_id.as_deref() == Some(session_id) && status.stage == "disabled")
}

pub(super) fn incoming_lane_enabled(session_id: &str) -> bool {
    incoming_status_store()
        .lock()
        .map(|status| {
            !(status.session_id.as_deref() == Some(session_id) && status.stage == "disabled")
        })
        .unwrap_or(false)
}

// The suppression guard owns reopening on every playback exit, including
// cancellation and admission expiry. Do not overwrite a newer ASR/MT stage.
fn project_resumed_incoming(status: &mut MeetingIncomingRuntimeStatus, capture_open: bool) {
    if capture_open && status.stage == "suppressed" {
        status.stage = "listening".into();
        status.suppressed = false;
        status.note = "Incoming Meeting Sound resumed from a fresh speech boundary.".into();
        status.updated_unix_ms = unix_ms();
    }
}

pub(super) fn resume_suppressed_incoming(session_id: &str) {
    let Ok(mut status) = incoming_status_store().lock() else { return };
    if status.session_id.as_deref() != Some(session_id)
        || !observe_runtime_session(|snapshot| incoming_status_update_allowed(&status, session_id, snapshot))
            .unwrap_or(false)
    { return; }
    let capture = meeting_sound_capture_status();
    project_resumed_incoming(&mut status, capture.session_id.as_deref() == Some(session_id)
        && capture.stream_active && !capture.suppression_active);
}

pub(super) fn current_incoming_status() -> MeetingIncomingRuntimeStatus {
    let mut status = incoming_status_store()
        .lock()
        .map(|status| status.clone())
        .unwrap_or_else(|_| idle_incoming_status());
    let capture = meeting_sound_capture_status();
    if status.session_id.is_some() {
        // One global capture may already belong to the next Meeting. Never
        // project its activity or callback errors onto a stale transcript lane.
        let capture_matches_session = capture.session_id.as_deref() == status.session_id.as_deref();
        if status.stage == "cleanup_incomplete"
            && capture.blocker == "meeting_sound:state_lock_failed"
        {
            status.capture_active = true;
            status.suppressed = false;
        } else {
            status.capture_active = capture_matches_session && capture.stream_active;
            status.suppressed = capture_matches_session && capture.suppression_active;
        }
        // A transient capture observation at guard release may be unavailable.
        // Project a verified reopened gate without changing a newer stage.
        let capture_open = status.capture_active && !status.suppressed;
        project_resumed_incoming(&mut status, capture_open);
        // Preserve explicit disabled/cleanup states. An ended owner is a
        // confirmed optional failure, not a required outbound failure.
        if capture_matches_session && !capture.stream_active
            && !matches!(status.stage.as_str(), "disabled" | "cleanup_incomplete" | "starting")
            && capture.blocker == "meeting_sound:thread_not_running"
        {
            status.degraded = true;
            status.stage = "degraded".into();
            status.blocker = capture.blocker.clone();
            status.note = "Meeting Sound capture stopped. Incoming captions are unavailable; outbound remains independent.".into();
        } else if capture_matches_session && capture.stream_active
            && matches!(status.stage.as_str(), "listening" | "transcribing" | "translating")
            && status.session_id.as_deref().is_some_and(|id|
                super::consumer_runtime::incoming_consumer_healthy(id) == Some(false))
        {
            status.degraded = true;
            status.stage = "degraded".into();
            status.blocker = "meeting_incoming:consumer_not_running".into();
            status.note = "Incoming consumer stopped. Incoming captions are unavailable; outbound remains independent.".into();
        }
        if capture_matches_session && capture.stream_active
            && (capture.callback_error_count > 0 || !capture.blocker.is_empty())
        {
            status.degraded = true;
            if status.blocker.is_empty() {
                status.blocker = if capture.callback_error_count > 0 {
                    "meeting_incoming:capture_callback_error".to_string()
                } else {
                    capture.blocker.clone()
                };
            }
        }
    }
    status
}

// Status updates are session mutations too. Stop revokes authority before
// clearing this status; a worker completing afterward must not resurrect
// stale outbound progress or overwrite the next Meeting's status.
fn outbound_status_update_allowed(
    current: Option<&RuntimeSessionSnapshot>,
    generation: u64,
    session_id: &str,
) -> bool {
    current.is_some_and(|session| {
        session.owner_id == APPLICATION_MEETING_OWNER_ID
            && session.session_id == session_id
            && session.generation == generation
            && session.authority_active
            && session.phase == "live"
    })
}

// Outbound inference and playback use separate consumers. A late error from
// an earlier playback sequence may still be in the same Live generation, but
// must not rewind the "latest phrase" status after a newer turn is displayed.
// Per-turn delivery state and playback activity keep their independent owners.
fn outbound_status_sequence_is_fresh(
    status: &MeetingOutboundRuntimeStatus,
    generation: u64,
    session_id: &str,
    utterance_sequence: u64,
) -> bool {
    status.generation != Some(generation)
        || status.session_id.as_deref() != Some(session_id)
        || utterance_sequence >= status.utterance_sequence
}

pub(super) fn update_outbound_status(
    generation: u64,
    session_id: &str,
    stage: &str,
    utterance_sequence: u64,
    output_active: bool,
    last_stage_ok: bool,
    blocker: &str,
    note: &str,
) {
    let applied = if let Ok(mut status) = outbound_status_store().lock() {
        // Read the runtime owner under the existing outbound status mutex.
        // If Stop already revoked the generation, its cleared status cannot
        // be repopulated; if this write wins first, Stop clears it afterward.
        if !observe_runtime_session(|snapshot| outbound_status_update_allowed(snapshot, generation, session_id))
            .unwrap_or(false)
            || !outbound_status_sequence_is_fresh(&status, generation, session_id, utterance_sequence)
        {
            // Also suppress an obsolete error incident: the committed turn
            // still owns its outcome, but it cannot overwrite a newer UI stage.
            return;
        }
        let timing = if status.generation == Some(generation)
            && status.session_id.as_deref() == Some(session_id)
            && status.utterance_sequence == utterance_sequence
        {
            status.timing.take()
        } else {
            None
        };
        let same_runtime = status.generation == Some(generation)
            && status.session_id.as_deref() == Some(session_id);
        let playback_sequence = if same_runtime {
            status.playback_sequence
        } else {
            None
        };
        let playback_active = same_runtime && status.output_active;
        *status = MeetingOutboundRuntimeStatus {
            generation: Some(generation),
            session_id: Some(session_id.to_string()),
            stage: stage.to_string(),
            utterance_sequence,
            playback_sequence,
            output_active: playback_active || output_active,
            last_stage_ok,
            timing,
            overflow_dropped_utterance_count: overflow_dropped_utterance_count(),
            evicted_pending_utterance_count: evicted_pending_utterance_count(),
            blocker: blocker.to_string(),
            note: note.to_string(),
            updated_unix_ms: unix_ms(),
            runtime_claim:
                "meeting_outbound_finalized_segment_contract_source_side_not_windows_runtime_proof"
                    .to_string(),
        };
        true
    } else {
        false
    };
    // Stale or rejected worker results must not create an incident for a
    // session that has already stopped or a newer Meeting.
    if applied && !last_stage_ok && !blocker.is_empty() {
        let _ = record_runtime_incident("meeting_outbound", stage, blocker, note);
    }
}

pub(super) fn set_outbound_playback_activity(
    generation: u64,
    session_id: &str,
    utterance_sequence: u64,
    active: bool,
) {
    if let Ok(mut status) = outbound_status_store().lock() {
        if status.generation != Some(generation)
            || status.session_id.as_deref() != Some(session_id)
        {
            return;
        }
        if active {
            status.playback_sequence = Some(utterance_sequence);
            status.output_active = true;
        } else if status.playback_sequence == Some(utterance_sequence) {
            status.playback_sequence = None;
            status.output_active = false;
        }
        status.updated_unix_ms = unix_ms();
    }
}

pub(super) fn set_outbound_timing(
    generation: u64,
    session_id: &str,
    utterance_sequence: u64,
    timing: &MeetingOutboundTiming,
) {
    if let Ok(mut status) = outbound_status_store().lock() {
        if status.generation == Some(generation)
            && status.session_id.as_deref() == Some(session_id)
            && status.utterance_sequence == utterance_sequence
        {
            status.timing = Some(timing.clone());
            status.updated_unix_ms = unix_ms();
        }
    }
}

pub(super) fn duration_to_millis(duration: std::time::Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

pub(super) fn elapsed_millis(start: Instant, end: Instant) -> u64 {
    end.checked_duration_since(start)
        .map(duration_to_millis)
        .unwrap_or(0)
}

pub(super) fn timing_context_from_utterance(
    utterance: &FinalizedMeetingUtterance,
    queue_ms: u64,
    audio_prepare_ms: u64,
) -> OutboundTimingContext {
    OutboundTimingContext {
        finalized_at: utterance.finalized_at,
        metrics: MeetingOutboundTiming {
            finalized_unix_ms: utterance.finalized_unix_ms,
            first_playback_unix_ms: None,
            speech_boundary_ms: utterance.speech_boundary_ms,
            finalization_ms: utterance.finalization_ms,
            queue_ms,
            audio_prepare_ms,
            asr_ms: None,
            translation_ms: None,
            translation_tokenization_ms: None,
            translation_inference_ms: None,
            translation_decode_ms: None,
            translation_tokens_per_second: None,
            tts_ms: None,
            playback_queue_ms: None,
            delivery_ms: None,
            outbound_latency_ms: None,
            captured_speech_span_ms: utterance.speech_duration_ms,
            estimated_onset_to_first_audio_ms: None,
            estimated_end_to_first_audio_ms: None,
            asr_scheduler_wait_ms: None,
            translation_scheduler_wait_ms: None,
            tts_scheduler_wait_ms: None,
            asr_worker_attempt_timing: None,
            translation_worker_attempt_timing: None,
            tts_worker_attempt_timing: None,
            output_stream_build_ms: None,
            output_stream_start_to_first_audio_ms: None,
        },
    }
}

pub(super) fn record_first_playback_timing(
    timing: &mut OutboundTimingContext,
    delivery_started_at: Instant,
    first_playback_at: Option<Instant>,
    first_playback_unix_ms: Option<u128>,
) {
    let Some(first_playback_at) = first_playback_at else {
        return;
    };
    timing.metrics.delivery_ms = Some(elapsed_millis(delivery_started_at, first_playback_at));
    let post_finalization_ms = elapsed_millis(timing.finalized_at, first_playback_at);
    timing.metrics.outbound_latency_ms = Some(post_finalization_ms);
    // Add the already-measured VAD trailing silence and retained speech span;
    // these are estimates, not native capture hardware timestamps.
    let estimated_end_ms = post_finalization_ms.saturating_add(timing.metrics.speech_boundary_ms);
    timing.metrics.estimated_end_to_first_audio_ms = Some(estimated_end_ms);
    timing.metrics.estimated_onset_to_first_audio_ms =
        Some(estimated_end_ms.saturating_add(timing.metrics.captured_speech_span_ms));
    timing.metrics.first_playback_unix_ms = first_playback_unix_ms;
}

pub(super) fn update_incoming_status(
    session_id: &str,
    stage: &str,
    degraded: bool,
    blocker: &str,
    note: &str,
) {
    let applied = if let Ok(mut status) = incoming_status_store().lock() {
        // Check the runtime owner while holding the status lock. Stop first
        // revokes authority, then resets status; therefore an old completion
        // cannot republish after the next Meeting claims this surface.
        if !observe_runtime_session(|snapshot| incoming_status_update_allowed(&status, session_id, snapshot))
            .unwrap_or(false) {
            return;
        }
        let capture = meeting_sound_capture_status();
        *status = MeetingIncomingRuntimeStatus {
            session_id: Some(session_id.to_string()),
            stage: stage.to_string(),
            capture_active: capture.stream_active,
            suppressed: capture.suppression_active,
            degraded,
            blocker: blocker.to_string(),
            note: note.to_string(),
            updated_unix_ms: unix_ms(),
            runtime_claim:
                "meeting_incoming_optional_lane_source_contract_not_windows_runtime_proof"
                    .to_string(),
        };
        true
    } else {
        false
    };
    // Rejected stale statuses must not create misleading new incidents.
    if applied && degraded && !blocker.is_empty() {
        let _ = record_runtime_incident("meeting_incoming", stage, blocker, note);
    }
}

pub(super) fn clear_outbound_status() {
    if let Ok(mut status) = outbound_status_store().lock() {
        *status = idle_outbound_status();
    }
}

pub(super) fn clear_incoming_status() {
    if let Ok(mut status) = incoming_status_store().lock() {
        *status = idle_incoming_status();
    }
}

pub(super) fn mark_incoming_cleanup_incomplete_status(
    session_id: &str,
    capture_potentially_active: bool,
    note: &str,
) {
    if let Ok(mut status) = incoming_status_store().lock() {
        *status = MeetingIncomingRuntimeStatus {
            session_id: Some(session_id.to_string()),
            stage: "cleanup_incomplete".to_string(),
            capture_active: capture_potentially_active,
            suppressed: false,
            degraded: true,
            blocker: "meeting_session:cleanup_incomplete".to_string(),
            note: note.to_string(),
            updated_unix_ms: unix_ms(),
            runtime_claim: "meeting_incoming_cleanup_incomplete_resource_release_not_confirmed"
                .to_string(),
        };
    }
}

#[cfg(test)]
mod incoming_status_terminal_tests {
    use super::{idle_incoming_status, incoming_status_update_allowed, project_resumed_incoming};

    #[test]
    fn resumed_suppression_never_rewinds_newer_incoming_stage() {
        let mut status = idle_incoming_status();
        status.stage = "suppressed".into();
        status.suppressed = true;
        project_resumed_incoming(&mut status, false);
        assert_eq!(status.stage, "suppressed");
        project_resumed_incoming(&mut status, true);
        assert_eq!(status.stage, "listening");
        assert!(!status.suppressed);
        for stage in ["disabled", "degraded", "transcribing", "translating"] {
            status.stage = stage.into();
            project_resumed_incoming(&mut status, true);
            assert_eq!(status.stage, stage);
        }
    }
    use crate::engine::runtime_state::{
        RuntimeSessionSnapshot, APPLICATION_MEETING_OWNER_ID,
    };

    fn live_session(session_id: &str) -> RuntimeSessionSnapshot {
        RuntimeSessionSnapshot {
            started_unix_ms: 0,
            owner_id: APPLICATION_MEETING_OWNER_ID.to_string(),
            session_id: session_id.to_string(),
            generation: 42,
            authority_active: true,
            phase: "live".to_string(),
            live_capture_stream_active: true,
            safe_to_stop: true,
            note: String::new(),
        }
    }

    #[test]
    fn disabled_and_foreign_session_updates_are_rejected() {
        let mut status = idle_incoming_status();
        let session_a = live_session("session-a");
        let session_b = live_session("session-b");
        assert!(incoming_status_update_allowed(
            &status, "session-a", Some(&session_a),
        ));

        status.session_id = Some("session-a".to_string());
        status.stage = "disabled".to_string();
        for late_stage in ["listening", "transcribing", "translating", "suppressed", "degraded"] {
            assert!(
                !incoming_status_update_allowed(&status, "session-a", Some(&session_a)),
                "late {late_stage} must not revive disabled incoming"
            );
        }
        assert!(
            !incoming_status_update_allowed(&status, "session-a", Some(&session_b)),
            "an obsolete session cannot overwrite the new live Meeting"
        );
        assert!(
            !incoming_status_update_allowed(&status, "session-b", Some(&session_b)),
            "a different session cannot bypass the canonical Start reset"
        );

        let mut reset = idle_incoming_status();
        assert!(incoming_status_update_allowed(
            &reset, "session-b", Some(&session_b),
        ));
        reset.session_id = Some("session-b".to_string());
        reset.stage = "listening".to_string();
        assert!(!incoming_status_update_allowed(
            &reset, "session-a", Some(&session_a),
        ));
    }

    #[test]
    fn earlier_playback_failure_cannot_rewind_newer_live_utterance_status() {
        let live = live_session("meeting-a");
        let mut status = super::idle_outbound_status();
        status.generation = Some(42);
        status.session_id = Some("meeting-a".to_string());
        status.utterance_sequence = 13;
        status.stage = "transcribing".to_string();

        // Session/generation authority by itself admits #12. The sequence
        // watermark must separately reject its late playback failure.
        assert!(super::outbound_status_update_allowed(Some(&live), 42, "meeting-a"));
        assert!(!super::outbound_status_sequence_is_fresh(
            &status, 42, "meeting-a", 12,
        ));
        assert_eq!(status.utterance_sequence, 13);
        assert_eq!(status.stage, "transcribing");
        // Updates belonging to the current phrase and later phrases remain
        // possible, even if the older playback is still audible.
        assert!(super::outbound_status_sequence_is_fresh(
            &status, 42, "meeting-a", 13,
        ));
        assert!(super::outbound_status_sequence_is_fresh(
            &status, 42, "meeting-a", 14,
        ));
    }

    #[test]
    fn new_generation_is_not_blocked_by_prior_session_sequence() {
        let mut status = super::idle_outbound_status();
        status.generation = Some(41);
        status.session_id = Some("meeting-old".to_string());
        status.utterance_sequence = 99;

        // A newly authorized Meeting has its own sequence identity. Canonical
        // Start still resets the status store; this check never reuses the old
        // generation's sequence as an authority gate.
        let next = live_session("meeting-new");
        assert!(super::outbound_status_update_allowed(Some(&next), 42, "meeting-new"));
        assert!(super::outbound_status_sequence_is_fresh(
            &status, 42, "meeting-new", 1,
        ));
        assert!(!super::outbound_status_update_allowed(
            Some(&next), 41, "meeting-old",
        ));
    }

    #[test]
    fn old_outbound_result_cannot_restore_status_after_stop_or_new_meeting() {
        let mut live = live_session("meeting-a");
        assert!(super::outbound_status_update_allowed(Some(&live), 42, "meeting-a"));
        assert!(!super::outbound_status_update_allowed(None, 42, "meeting-a"));
        assert!(!super::outbound_status_update_allowed(Some(&live), 41, "meeting-a"));
        assert!(!super::outbound_status_update_allowed(Some(&live), 42, "meeting-old"));
        live.authority_active = false;
        assert!(!super::outbound_status_update_allowed(Some(&live), 42, "meeting-a"));
        live.authority_active = true;
        live.phase = "stopping".to_string();
        assert!(!super::outbound_status_update_allowed(Some(&live), 42, "meeting-a"));
        live.phase = "live".to_string();
        live.owner_id = crate::engine::runtime_state::MIC_TEST_OWNER_ID.to_string();
        assert!(!super::outbound_status_update_allowed(Some(&live), 42, "meeting-a"));
    }

    #[test]
    fn only_authoritative_live_meeting_can_update_incoming_status() {
        let status = idle_incoming_status();
        let mut live = live_session("session-a");
        assert!(!incoming_status_update_allowed(&status, "session-a", None));
        live.phase = "stopping".to_string();
        assert!(!incoming_status_update_allowed(&status, "session-a", Some(&live)));
        live.phase = "live".to_string();
        live.authority_active = false;
        assert!(!incoming_status_update_allowed(&status, "session-a", Some(&live)));
        live.authority_active = true;
        live.owner_id = crate::engine::runtime_state::MIC_TEST_OWNER_ID.to_string();
        assert!(!incoming_status_update_allowed(&status, "session-a", Some(&live)));
        live.owner_id = APPLICATION_MEETING_OWNER_ID.to_string();
        assert!(!incoming_status_update_allowed(&status, "session-other", Some(&live)));
        assert!(incoming_status_update_allowed(&status, "session-a", Some(&live)));
    }
}
