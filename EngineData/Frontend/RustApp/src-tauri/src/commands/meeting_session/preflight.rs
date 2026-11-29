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
use super::lifecycle::transient_stop_cleanup_pending;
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

#[cfg(test)]
fn helper_start_recoverable(state: &str, last_error: Option<&str>) -> bool {
    state == "stopped"
        && last_error == Some("helper_bridge:meeting_session_hard_cancelled")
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
    let functional_outbound_ready = helper.functional_outbound_ready;
    let functional_outbound_verified_unix_ms = helper.functional_outbound_verified_unix_ms;
    // `models_ready` remains the inexpensive required outbound capability view. C4
    // keeps functional truth separate so routine status stays cheap and Start can run
    // the bounded self-test only when needed.
    let models_ready = helper_ready && provider_ready;
    let meeting_route_ready = route.route_ready;

    let cleanup_pending = transient_stop_cleanup_pending();
    let mut start_blockers = Vec::new();
    if cleanup_pending {
        start_blockers.push("meeting_session:cleanup_incomplete".to_string());
    }
    if source_is_virtual_meeting_mic {
        start_blockers.push("meeting_session:physical_input_is_virtual_meeting_microphone".to_string());
    } else if !microphone_ready {
        start_blockers.push("meeting_session:microphone_not_ready".to_string());
    }
    if !models_ready {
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
    let ready_for_start = start_eligible && functional_outbound_ready;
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

pub(super) fn status_from_report(
    report: RuntimeSessionStateReport,
    preflight: MeetingSessionPreflightStatus,
) -> MeetingSessionStatus {
    let snapshot = report.snapshot.as_ref();
    MeetingSessionStatus {
        lifecycle: snapshot
            .map(|value| value.phase.clone())
            .unwrap_or_else(|| {
                if transient_stop_cleanup_pending() {
                    "cleanup_incomplete".to_string()
                } else {
                    "idle".to_string()
                }
            }),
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
            .unwrap_or(false),
        owner_id: snapshot.map(|value| value.owner_id.clone()),
        blocker: report.blocker,
        note: report.note,
        preflight,
        outbound: current_outbound_status(),
        incoming: current_incoming_status(),
        runtime_claim: "application_meeting_session_source_contract_not_windows_runtime_proof"
            .to_string(),
    }
}

fn preflight_for_report(
    report: &RuntimeSessionStateReport,
    build: impl FnOnce() -> MeetingSessionPreflightStatus,
) -> MeetingSessionPreflightStatus {
    if let Some(snapshot) = report.snapshot.as_ref() {
        if snapshot.owner_id == APPLICATION_MEETING_OWNER_ID {
            if let Some(cached) = current_start_preflight(snapshot.generation) {
                return cached;
            }
        }
    }
    build()
}

// Reuse the same generation-bound preflight projection for read-only status
// and duplicate Start; never run a fresh Start transaction for Live reporting.
pub(super) fn status_for_report(report: RuntimeSessionStateReport) -> MeetingSessionStatus {
    let preflight = preflight_for_report(&report, build_preflight);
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
    let preflight = preflight_for_report(&report, ||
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
    fn only_intentional_meeting_hard_cancel_is_start_recoverable() {
        assert!(helper_start_recoverable(
            "stopped",
            Some("helper_bridge:meeting_session_hard_cancelled"),
        ));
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
