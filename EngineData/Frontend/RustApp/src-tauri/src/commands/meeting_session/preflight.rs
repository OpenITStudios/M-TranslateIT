use crate::engine::runtime_state::{
    latest_runtime_session_state, RuntimeSessionStateReport,
};

use super::super::audio::observe_preflight_audio;
use crate::engine::audio::original_voice_pcm;
use crate::engine::audio::input::InputPreparationStatus;
use crate::engine::runtime_settings::load_settings_with_admission;
use crate::engine::settings::MeetingEngineAdmission;
use super::super::helper_bridge_runtime::HelperBridgeStatus;
use super::super::helper_bridge::get_helper_bridge_status;
use super::super::virtual_mic_route::{
    get_virtual_mic_route_selection, get_virtual_mic_route_selection_with_devices, VirtualMicRouteContractStatus,
};
use super::session_state::{
    current_incoming_status, current_outbound_status, current_start_preflight,
};
use super::lifecycle::{transient_stop_cleanup_pending, verified_idle_for_orphan_cleanup};
use super::{
    MeetingSessionActionResult, MeetingSessionPreflightStatus, MeetingSessionStatus,
    APPLICATION_MEETING_OWNER_ID,
};

// Transcribing the same virtual recording endpoint that carries TTS out
// would create an audio feedback loop.
fn microphone_conflicts_with_virtual_recording(
    source_name: Option<&str>,
    virtual_recording_name: Option<&str>,
) -> bool {
    matches!((source_name, virtual_recording_name),
        (Some(source), Some(virtual_mic)) if source == virtual_mic)
}

// Only canonical Meeting Stop receipts certify this recoverable cold state.
// The caller still requires verified idle ownership and no retained cleanup.
pub(super) fn helper_start_recoverable(state: &str, last_error: Option<&str>) -> bool {
    state == "stopped" && matches!(last_error,
        Some("helper_bridge:meeting_session_hard_cancelled"
            | "helper_bridge:cleanup_completed"
            | "helper_bridge:orphan_meeting_cleanup_verified"))
}

pub(super) fn build_preflight() -> MeetingSessionPreflightStatus {
    build_preflight_with_route().0
}

// The Start owner needs the exact route that was checked for preflight,
// rather than enumerating the same endpoints again before claiming resources.
pub(super) fn build_preflight_with_route() -> (MeetingSessionPreflightStatus, VirtualMicRouteContractStatus) {
    let (settings, admission) = load_settings_with_admission();
    let (input, devices) = observe_preflight_audio(&settings);
    let route = get_virtual_mic_route_selection_with_devices(&devices);
    build_preflight_from_observations(&input, admission, None, route)
}

fn build_preflight_from_observations(
    input: &InputPreparationStatus,
    admission: MeetingEngineAdmission,
    observed_helper: Option<&HelperBridgeStatus>,
    route: VirtualMicRouteContractStatus,
) -> (MeetingSessionPreflightStatus, VirtualMicRouteContractStatus) {

    let source_is_virtual_meeting_mic = microphone_conflicts_with_virtual_recording(
        input.input_device_name.as_deref(),
        route.selected_input_device.as_deref(),
    );
    let microphone_ready = input.prepared && !source_is_virtual_meeting_mic;
    // A selected, unverified Codex Voice route MUST NOT inherit Local worker
    // readiness. Avoid even probing the local helper for this route. No
    // microphone, model load, or network session is started by preflight.
    if !super::local_translated_route_for_admission(admission) {
        let settings_unverified = admission == MeetingEngineAdmission::Unverified;
        let mut blockers = vec![if settings_unverified {
            "meeting_session:settings_unverified".to_string()
        } else {
            "meeting_session:codex_voice_not_admitted".to_string()
        }];
        if transient_stop_cleanup_pending() {
            blockers.push("meeting_session:cleanup_incomplete".to_string());
        }
        if source_is_virtual_meeting_mic {
            blockers.push("meeting_session:physical_input_is_virtual_meeting_microphone".to_string());
        } else if !microphone_ready {
            blockers.push("meeting_session:microphone_not_ready".to_string());
        }
        if !route.route_ready {
            blockers.push(if route.blocker.is_empty() {
                "meeting_session:meeting_microphone_route_not_ready".to_string()
            } else {
                route.blocker.clone()
            });
        }
        blockers.sort();
        blockers.dedup();
        return (MeetingSessionPreflightStatus {
            ready_for_start: false,
            start_eligible: false,
            functional_outbound_ready: false,
            functional_outbound_verified_unix_ms: None,
            microphone_ready,
            models_ready: false,
            helper_ready: false,
            provider_ready: false,
            meeting_route_ready: route.route_ready,
            blockers,
            summary: if settings_unverified {
                "Saved translation engine settings are unreadable or inconsistent. Start Translation is disabled until Settings are explicitly saved again.".to_string()
            } else {
                "Your saved Codex Voice preference is retired. Start Translation is disabled until you explicitly select Local in Settings.".to_string()
            },
            runtime_claim: if settings_unverified {
                "translation_engine_settings_unverified_not_windows_runtime_proof".to_string()
            } else {
                "codex_voice_unadmitted_source_contract_not_windows_runtime_proof".to_string()
            },
        }, route);
    }

    let fresh_helper;
    let helper = match observed_helper {
        Some(helper) => helper,
        None => {
            fresh_helper = get_helper_bridge_status();
            &fresh_helper
        }
    };
    let helper_ready = helper.state == "ready";
    let provider_ready = helper.provider_ready;
    let functional_outbound_ready = helper_ready && provider_ready && helper.functional_outbound_ready;
    let functional_outbound_verified_unix_ms = helper.functional_outbound_verified_unix_ms;
    // `models_ready` remains the inexpensive required outbound capability view. C4
    // keeps functional truth separate so routine status stays cheap and Start can run
    // the bounded self-test only when needed.
    let models_ready = helper_ready && provider_ready;
    let meeting_route_ready = route.route_ready;

    let cleanup_pending = transient_stop_cleanup_pending();
    // This is permission to attempt the existing explicit Start recovery,
    // never a claim that stopped models are resident or functionally ready.
    let recoverable = !cleanup_pending
        && helper_start_recoverable(&helper.state, helper.last_error.as_deref())
        && verified_idle_for_orphan_cleanup();
    let mut start_blockers = Vec::new();
    if cleanup_pending {
        start_blockers.push("meeting_session:cleanup_incomplete".to_string());
    }
    if source_is_virtual_meeting_mic {
        start_blockers.push("meeting_session:physical_input_is_virtual_meeting_microphone".to_string());
    } else if !microphone_ready {
        start_blockers.push("meeting_session:microphone_not_ready".to_string());
    }
    if !models_ready && !recoverable {
        start_blockers.push("meeting_session:local_runtime_not_ready".to_string());
    }
    if !meeting_route_ready {
        start_blockers.push(if route.blocker.is_empty() {
            "meeting_session:meeting_microphone_route_not_ready".to_string()
        } else {
            route.blocker.clone()
        });
    }
    start_blockers.sort();
    start_blockers.dedup();

    let start_eligible = start_blockers.is_empty();
    let ready_for_start = start_eligible && models_ready && functional_outbound_ready;
    let mut blockers = start_blockers;
    if start_eligible && !functional_outbound_ready {
        blockers.push("meeting_session:functional_outbound_not_verified".to_string());
    }

    (MeetingSessionPreflightStatus {
        ready_for_start,
        start_eligible,
        functional_outbound_ready,
        functional_outbound_verified_unix_ms,
        microphone_ready,
        models_ready,
        helper_ready,
        provider_ready,
        meeting_route_ready,
        blockers,
        summary: if cleanup_pending {
            "The previous Meeting Stop still needs cleanup. Retry Stop Translation before starting again.".to_string()
        } else if ready_for_start {
            "Required outbound Meeting capabilities are functionally verified for the current local worker and current preflight prerequisites are ready. Incoming Meeting Sound remains optional/degradable."
                .to_string()
        } else if start_eligible && recoverable {
            "The previous Meeting cleanup was verified. Start Translation will restore the local runtime and verify the selected voice before going Live.".to_string()
        } else if start_eligible {
            "Required Meeting setup is available. A bounded local translation check must complete before Translation can become Live."
                .to_string()
        } else {
            "Start Translation remains blocked until all required current outbound Meeting prerequisites are available."
                .to_string()
        },
        runtime_claim: "meeting_start_preflight_source_contract_not_windows_runtime_proof"
            .to_string(),
    }, route)
}

// A cached Start receipt proves historical prerequisites, not permission
// to start again during incomplete cleanup or unverified ownership.
fn constrain_recovery_preflight(
    preflight: &mut MeetingSessionPreflightStatus,
    lifecycle: &str,
) {
    let (blocker, summary) = match lifecycle {
        "cleanup_incomplete" => (
            "meeting_session:cleanup_incomplete",
            "Meeting cleanup is incomplete. Retry Stop before starting again.",
        ),
        "ownership_unknown" => (
            "runtime_session:state_lock_failed",
            "Meeting ownership could not be verified. Check status before taking another action.",
        ),
        _ => return,
    };
    preflight.ready_for_start = false;
    preflight.start_eligible = false;
    if !preflight.blockers.iter().any(|existing| existing == blocker) {
        preflight.blockers.insert(0, blocker.to_string());
    }
    preflight.summary = summary.to_string();
}

// Only observe stable Live ownership. A busy transition is not evidence of
// failure. This read-only projection never revokes authority or starts repair.
fn required_live_resource_failure(snapshot: &crate::engine::runtime_state::RuntimeSessionSnapshot) -> Option<&'static str> {
    if snapshot.owner_id != APPLICATION_MEETING_OWNER_ID || snapshot.phase != "live" || !snapshot.authority_active {
        return None;
    }
    let _stable = super::lifecycle::try_settings_mutation_guard().ok()?;
    if !super::generation_is_live(snapshot.generation) { return None; }
    required_resource_failure(snapshot.generation, &snapshot.session_id,
        original_voice_pcm::is_original_active(snapshot.generation), false)
}

// Caller owns the existing lifecycle gate. Start requires verified owners;
// routine Live observations do not turn temporary lock contention into faults.
pub(super) fn required_resource_failure(
    generation: u64, session_id: &str, original: bool, require_verified: bool,
) -> Option<&'static str> {
    let failed = |health: Option<bool>| health == Some(false) || (require_verified && health.is_none());
    if failed(crate::engine::audio::live_capture::meeting_capture_owner_healthy(session_id)) {
        return Some("live_capture:required_owner_failed");
    }
    if original {
        return failed(crate::engine::audio::meeting_output::original_voice_output_healthy(generation))
            .then_some("original_voice:required_owner_failed");
    }
    if failed(crate::engine::audio::finalized_utterance::finalized_outbound_owner_healthy(session_id, generation)) {
        return Some("silero:required_owner_failed");
    }
    if failed(super::consumer_runtime::outbound_consumer_healthy(generation, session_id)) {
        return Some("meeting_outbound:required_owner_failed");
    }
    if failed(super::playback_runtime::playback_owner_healthy(generation, session_id)) {
        return Some("meeting_playback:required_owner_failed");
    }
    if failed(super::super::helper_bridge::meeting_helper_healthy(generation, session_id)) {
        return Some("helper_bridge:required_meeting_binding_unavailable");
    }
    None
}

pub(super) fn status_from_report(
    report: RuntimeSessionStateReport,
    mut preflight: MeetingSessionPreflightStatus,
) -> MeetingSessionStatus {
    let snapshot = report.snapshot.as_ref();
    let lifecycle = snapshot.map(|value| value.phase.clone()).unwrap_or_else(|| {
        if report.has_active_session || report.blocker == "runtime_session:state_lock_failed" {
            "ownership_unknown".to_string()
        } else if transient_stop_cleanup_pending() {
            "cleanup_incomplete".to_string()
        } else {
            "idle".to_string()
        }
    });
    constrain_recovery_preflight(&mut preflight, &lifecycle);
    let failure = snapshot.and_then(required_live_resource_failure);
    let mut outbound = current_outbound_status();
    if let Some(reason) = failure {
        preflight.ready_for_start = false;
        preflight.start_eligible = false;
        if reason == "helper_bridge:required_meeting_binding_unavailable" {
            preflight.functional_outbound_ready = false;
            preflight.functional_outbound_verified_unix_ms = None;
        }
        outbound.stage = "attention_needed".into();
        outbound.last_stage_ok = false;
        outbound.blocker = reason.into();
        outbound.note = "A required Meeting resource is unavailable. Stop the Meeting before restarting.".into();
    }
    MeetingSessionStatus {
        lifecycle,
        has_session: report.has_active_session,
        authority_active: snapshot
            .map(|value| value.authority_active)
            .unwrap_or(false),
        session_id: snapshot.map(|value| value.session_id.clone()),
        generation: snapshot.map(|value| value.generation),
        started_unix_ms: snapshot.map(|value| value.started_unix_ms),
        active_age_ms: report.active_age_ms,
        audio_source: snapshot
            .map(|current| if original_voice_pcm::is_original_active(current.generation) {
                "original".to_string()
            } else {
                "translateit".to_string()
            })
            .unwrap_or_else(|| super::audio_source::preferred_source().to_string()),
        muted: snapshot
            .map(|current| original_voice_pcm::is_output_muted(current.generation))
            .unwrap_or(false),
        capture_active: snapshot
            .map(|value| value.live_capture_stream_active)
            .unwrap_or(false) && failure != Some("live_capture:required_owner_failed"),
        owner_id: snapshot.map(|value| value.owner_id.clone()),
        blocker: if failure.is_some() { "meeting_session:required_resource_failed".into() } else { report.blocker },
        note: if let Some(reason) = failure {
            format!("Required Meeting resource unavailable: {reason}. Stop the Meeting before restarting.")
        } else { report.note },
        preflight,
        outbound,
        incoming: current_incoming_status(),
        runtime_claim: "application_meeting_session_source_contract_not_windows_runtime_proof"
            .to_string(),
    }
}

// Keep the generation-bound setup observation, but never reuse its
// historical helper readiness as a current native capability receipt.
fn refresh_cached_helper(preflight: &mut MeetingSessionPreflightStatus, helper: &HelperBridgeStatus) {
    preflight.helper_ready = helper.state == "ready";
    preflight.provider_ready = helper.provider_ready;
    preflight.models_ready = preflight.helper_ready && preflight.provider_ready;
    preflight.functional_outbound_ready = preflight.models_ready && helper.functional_outbound_ready;
    preflight.functional_outbound_verified_unix_ms = helper.functional_outbound_verified_unix_ms;
    preflight.ready_for_start = preflight.start_eligible && preflight.functional_outbound_ready;
}

fn preflight_for_report(
    report: &RuntimeSessionStateReport,
    observed_helper: Option<&HelperBridgeStatus>,
    build: impl FnOnce() -> MeetingSessionPreflightStatus,
) -> MeetingSessionPreflightStatus {
    if let Some(snapshot) = report.snapshot.as_ref() {
        if snapshot.owner_id == APPLICATION_MEETING_OWNER_ID {
            if let Some(mut cached) = current_start_preflight(snapshot.generation) {
                if let Some(helper) = observed_helper {
                    refresh_cached_helper(&mut cached, helper);
                } else {
                    refresh_cached_helper(&mut cached, &get_helper_bridge_status());
                }
                return cached;
            }
        }
    }
    build()
}

// Reuse the same generation-bound preflight projection for read-only status
// and duplicate Start; never run a fresh Start transaction for Live reporting.
pub(super) fn status_for_report(report: RuntimeSessionStateReport) -> MeetingSessionStatus {
    let preflight = preflight_for_report(&report, None, build_preflight);
    status_from_report(report, preflight)
}

pub(super) fn current_status() -> MeetingSessionStatus {
    status_for_report(latest_runtime_session_state())
}

pub(super) fn current_status_from_observations(
    input: &InputPreparationStatus,
    admission: MeetingEngineAdmission,
    helper: &HelperBridgeStatus,
) -> MeetingSessionStatus {
    let report = latest_runtime_session_state();
    let preflight = preflight_for_report(&report, Some(helper), ||
        build_preflight_from_observations(input, admission, Some(helper), get_virtual_mic_route_selection()).0);
    status_from_report(report, preflight)
}

pub(super) fn blocked_result(state: &str, message: String) -> MeetingSessionActionResult {
    MeetingSessionActionResult {
        ok: false,
        state: state.to_string(),
        message,
        status: current_status(),
    }
}


#[cfg(test)]
mod recovery_eligibility_tests {
    use super::{helper_start_recoverable, microphone_conflicts_with_virtual_recording};

    #[test]
    fn recovery_overrides_cached_ready_without_erasing_historical_capabilities() {
        use super::{constrain_recovery_preflight, MeetingSessionPreflightStatus};
        let ready = MeetingSessionPreflightStatus {
            ready_for_start: true,
            start_eligible: true,
            functional_outbound_ready: true,
            functional_outbound_verified_unix_ms: Some(123),
            microphone_ready: true,
            models_ready: true,
            helper_ready: true,
            provider_ready: true,
            meeting_route_ready: true,
            blockers: vec![],
            summary: "Ready".into(),
            runtime_claim: "fixture".into(),
        };
        for (phase, blocker) in [
            ("cleanup_incomplete", "meeting_session:cleanup_incomplete"),
            ("ownership_unknown", "runtime_session:state_lock_failed"),
        ] {
            let mut status = ready.clone();
            constrain_recovery_preflight(&mut status, phase);
            constrain_recovery_preflight(&mut status, phase);
            assert!(!status.ready_for_start);
            assert!(!status.start_eligible);
            assert_eq!(status.blockers, vec![blocker.to_string()]);
            assert_ne!(status.summary, "Ready");
            assert!(status.functional_outbound_ready);
            assert_eq!(status.functional_outbound_verified_unix_ms, Some(123));
        }
        let mut unchanged = ready;
        constrain_recovery_preflight(&mut unchanged, "live");
        assert!(unchanged.ready_for_start && unchanged.start_eligible);
    }

    #[test]
    fn outbound_source_cannot_equal_virtual_recording_endpoint() {
        assert!(microphone_conflicts_with_virtual_recording(
            Some("CABLE Output (VB-Audio Virtual Cable)"),
            Some("CABLE Output (VB-Audio Virtual Cable)"),
        ));
        assert!(!microphone_conflicts_with_virtual_recording(
            Some("USB Microphone"),
            Some("CABLE Output (VB-Audio Virtual Cable)"),
        ));
    }

    #[test]
    fn only_verified_meeting_stop_receipts_are_start_recoverable() {
        for receipt in ["helper_bridge:meeting_session_hard_cancelled",
            "helper_bridge:cleanup_completed", "helper_bridge:orphan_meeting_cleanup_verified"] {
            assert!(helper_start_recoverable("stopped", Some(receipt)));
            assert!(!helper_start_recoverable("blocked", Some(receipt)));
        }
        assert!(!helper_start_recoverable("stopped", Some("helper_bridge:cleanup_incomplete")));
        assert!(!helper_start_recoverable(
            "stopped",
            Some("helper_bridge:worker_exited"),
        ));
        assert!(!helper_start_recoverable(
            "stopped",
            Some("helper_bridge:translate_read_failed:deadline"),
        ));
        assert!(!helper_start_recoverable("error", None));
        assert!(!helper_start_recoverable("ready", None));
    }
}
