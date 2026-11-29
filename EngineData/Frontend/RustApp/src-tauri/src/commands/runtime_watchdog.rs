use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

use super::helper_bridge::get_helper_bridge_status;
use super::helper_bridge_runtime::{
    HelperBridgeStatus, HelperTaskPriority, WORKER_INFERENCE_RESPONSE_DEADLINE_MS,
    WORKER_SYNTHESIS_RESPONSE_DEADLINE_MS,
};
use super::incident_log::record_runtime_incident;
use super::meeting_session::{get_meeting_session_status, MeetingSessionStatus};
use crate::engine::runtime_state::APPLICATION_MEETING_OWNER_ID;

const WATCHDOG_GRACE_MS: u128 = 15_000;
const DELIVERY_STALL_THRESHOLD_MS: u128 = 120_000;

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeWatchdogStatus {
    pub state: String,
    pub healthy: bool,
    pub action_required: bool,
    pub component: String,
    pub stage: String,
    pub age_ms: u128,
    pub threshold_ms: u128,
    pub blocker: String,
    pub note: String,
    pub updated_unix_ms: u128,
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn stage_threshold(stage: &str, incoming: bool) -> Option<u128> {
    // Stage status starts before scheduler admission. Only the first outbound
    // ASR waits for a permit; subsequent stages retain that transaction.
    match stage {
        "transcribing" | "translating" => {
            let wait_ms = if incoming {
                HelperTaskPriority::MeetingIncoming.scheduler_wait_deadline_ms()
            } else if stage == "transcribing" {
                HelperTaskPriority::MeetingOutbound.scheduler_wait_deadline_ms()
            } else { 0 };
            Some(u128::from(wait_ms) + WORKER_INFERENCE_RESPONSE_DEADLINE_MS + WATCHDOG_GRACE_MS)
        }
        "synthesizing" => Some(WORKER_SYNTHESIS_RESPONSE_DEADLINE_MS + WATCHDOG_GRACE_MS),
        "delivering" => Some(DELIVERY_STALL_THRESHOLD_MS),
        _ => None,
    }
}

fn helper_task_threshold(task: &str) -> Option<u128> {
    match task {
        "transcribe" | "translate" => {
            Some(WORKER_INFERENCE_RESPONSE_DEADLINE_MS + WATCHDOG_GRACE_MS)
        }
        "voice_actor_synthesize" => {
            Some(WORKER_SYNTHESIS_RESPONSE_DEADLINE_MS + WATCHDOG_GRACE_MS)
        }
        _ => None,
    }
}

fn healthy_status(state: &str, note: &str) -> RuntimeWatchdogStatus {
    RuntimeWatchdogStatus {
        state: state.to_string(),
        healthy: true,
        action_required: false,
        component: String::new(),
        stage: String::new(),
        age_ms: 0,
        threshold_ms: 0,
        blocker: String::new(),
        note: note.to_string(),
        updated_unix_ms: unix_ms(),
    }
}

fn stalled_status(
    component: &str,
    stage: &str,
    age_ms: u128,
    threshold_ms: u128,
    blocker: &str,
    note: &str,
) -> RuntimeWatchdogStatus {
    RuntimeWatchdogStatus {
        state: "suspected_stall".to_string(),
        healthy: false,
        action_required: true,
        component: component.to_string(),
        stage: stage.to_string(),
        age_ms,
        threshold_ms,
        blocker: blocker.to_string(),
        note: note.to_string(),
        updated_unix_ms: unix_ms(),
    }
}

fn evaluate_meeting_watchdog(
    meeting: &MeetingSessionStatus,
    helper: &HelperBridgeStatus,
    now: u128,
) -> RuntimeWatchdogStatus {
    if !meeting.has_session
        || meeting.owner_id.as_deref() != Some(APPLICATION_MEETING_OWNER_ID)
    {
        return healthy_status("idle", "No application Meeting session is active.");
    }
    if meeting.lifecycle != "live" || !meeting.authority_active {
        return healthy_status(
            "observing",
            "Meeting is transitioning. Watchdog does not interfere with Starting or Stopping.",
        );
    }
    if !meeting.capture_active {
        return stalled_status(
            "microphone",
            "capture",
            0,
            0,
            "runtime_watchdog:live_capture_missing",
            "Meeting is Live but the required microphone capture is not active. Stop Translation and repair the audio setup before restarting.",
        );
    }

    let translated = meeting.audio_source == "translateit";
    let outbound_matches = meeting.generation.is_some()
        && meeting.session_id.is_some()
        && meeting.outbound.generation == meeting.generation
        && meeting.outbound.session_id == meeting.session_id;
    let required_resource_failed = meeting.blocker == "meeting_session:required_resource_failed";

    // A stalled active native request holds the single shared inference owner.
    // Diagnose it before optional stage symptoms, using only its exact identity.
    // Original microphone does not require that owner.
    if translated && meeting.generation.is_some() && meeting.session_id.is_some()
        && helper.active_request_id.as_deref().is_some_and(|id| !id.is_empty())
        && helper.active_meeting_generation == meeting.generation
        && helper.active_meeting_session_id == meeting.session_id
    {
        if let Some(task) = helper.active_task.as_deref() {
            if let Some(threshold) = helper_task_threshold(task) {
                let age = now.saturating_sub(helper.updated_unix_ms);
                if age > threshold {
                    return stalled_status(
                        "helper_worker",
                        task,
                        age,
                        threshold,
                        "runtime_watchdog:helper_meeting_task_stalled",
                        "The shared local AI owner still reports an active Meeting task beyond its execution deadline plus grace. Stop Translation before attempting helper recovery.",
                    );
                }
            }
        }
    }

    if translated && outbound_matches {
        if let Some(threshold) = stage_threshold(&meeting.outbound.stage, false) {
            let age = now.saturating_sub(meeting.outbound.updated_unix_ms);
            if age > threshold {
                return stalled_status(
                    "meeting_outbound",
                    &meeting.outbound.stage,
                    age,
                    threshold,
                    "runtime_watchdog:outbound_progress_stalled",
                    "The required outbound Meeting pipeline has not reported progress within its bounded stage budget plus watchdog grace. Stop Translation before attempting recovery.",
                );
            }
        }
    }

    // Required failures must not be hidden by an older optional incoming stall.
    // Explicit resource failure also applies to Original microphone.
    if required_resource_failed || (translated && outbound_matches
        && !meeting.outbound.last_stage_ok && !meeting.outbound.blocker.is_empty())
    {
        return RuntimeWatchdogStatus {
            state: "degraded".to_string(),
            healthy: false,
            action_required: true,
            component: "meeting_outbound".to_string(),
            stage: meeting.outbound.stage.clone(),
            age_ms: now.saturating_sub(meeting.outbound.updated_unix_ms),
            threshold_ms: stage_threshold(&meeting.outbound.stage, false).unwrap_or(0),
            blocker: if required_resource_failed && meeting.outbound.blocker.is_empty() {
                meeting.blocker.clone()
            } else { meeting.outbound.blocker.clone() },
            note: "The latest required outbound stage reported a failure. Use the existing Meeting recovery flow instead of an automatic watchdog restart.".to_string(),
            updated_unix_ms: now,
        };
    }

    if meeting.session_id.is_some() && meeting.incoming.session_id == meeting.session_id {
        if let Some(threshold) = stage_threshold(&meeting.incoming.stage, true) {
            let age = now.saturating_sub(meeting.incoming.updated_unix_ms);
            if age > threshold {
                return RuntimeWatchdogStatus {
                    state: "degraded_optional_incoming".to_string(),
                    healthy: false,
                    action_required: false,
                    component: "meeting_incoming".to_string(),
                    stage: meeting.incoming.stage.clone(),
                    age_ms: age,
                    threshold_ms: threshold,
                    blocker: "runtime_watchdog:incoming_progress_stalled".to_string(),
                    note: "Optional incoming Meeting Sound appears stalled. Required outbound translation remains authoritative; use Diagnostics or restart Translation if incoming captions are needed.".to_string(),
                    updated_unix_ms: now,
                };
            }
        }
    }

    healthy_status(
        "healthy",
        "No stalled required Meeting stage is currently detected.",
    )
}

#[tauri::command]
pub fn get_runtime_watchdog_status() -> RuntimeWatchdogStatus {
    let meeting = get_meeting_session_status();
    runtime_watchdog_for_meeting(&meeting)
}

pub(super) fn runtime_watchdog_for_meeting(meeting: &MeetingSessionStatus) -> RuntimeWatchdogStatus {
    let helper = get_helper_bridge_status();
    runtime_watchdog_for_observation(meeting, &helper)
}

pub(super) fn runtime_watchdog_for_observation(
    meeting: &MeetingSessionStatus,
    helper: &HelperBridgeStatus,
) -> RuntimeWatchdogStatus {
    let status = evaluate_meeting_watchdog(meeting, helper, unix_ms());
    if !status.healthy && !status.blocker.is_empty() {
        let _ = record_runtime_incident(
            "runtime_watchdog",
            &status.component,
            &status.blocker,
            &status.note,
        );
    }
    status
}

#[cfg(test)]
mod tests {
    use super::{evaluate_meeting_watchdog, HelperBridgeStatus, stage_threshold, helper_task_threshold};
    use crate::commands::meeting_session::{
        MeetingIncomingRuntimeStatus, MeetingOutboundRuntimeStatus, MeetingSessionPreflightStatus,
        MeetingSessionStatus,
    };
    use crate::engine::runtime_state::{APPLICATION_MEETING_OWNER_ID, MIC_TEST_OWNER_ID};

    fn live_status(stage: &str, updated: u128) -> MeetingSessionStatus {
        MeetingSessionStatus {
            lifecycle: "live".to_string(),
            has_session: true,
            authority_active: true,
            session_id: Some("session-a".to_string()),
            generation: Some(1),
            started_unix_ms: Some(1),
            active_age_ms: Some(1),
            capture_active: true,
            owner_id: Some(APPLICATION_MEETING_OWNER_ID.to_string()),
            audio_source: "translateit".to_string(),
            muted: false,
            blocker: String::new(),
            note: String::new(),
            preflight: MeetingSessionPreflightStatus {
                ready_for_start: true,
                start_eligible: true,
                functional_outbound_ready: true,
                functional_outbound_verified_unix_ms: Some(1),
                microphone_ready: true,
                models_ready: true,
                helper_ready: true,
                provider_ready: true,
                meeting_route_ready: true,
                blockers: Vec::new(),
                summary: String::new(),
                runtime_claim: String::new(),
            },
            outbound: MeetingOutboundRuntimeStatus {
                generation: Some(1),
                session_id: Some("session-a".to_string()),
                stage: stage.to_string(),
                utterance_sequence: 1,
                playback_sequence: None,
                output_active: false,
                last_stage_ok: true,
                timing: None,
                overflow_dropped_utterance_count: 0,
                evicted_pending_utterance_count: 0,
                blocker: String::new(),
                note: String::new(),
                updated_unix_ms: updated,
                runtime_claim: String::new(),
            },
            incoming: MeetingIncomingRuntimeStatus {
                session_id: Some("session-a".to_string()),
                stage: "listening".to_string(),
                capture_active: true,
                suppressed: false,
                degraded: false,
                blocker: String::new(),
                note: String::new(),
                updated_unix_ms: updated,
                runtime_claim: String::new(),
            },
            runtime_claim: String::new(),
        }
    }

    #[test]
    fn non_meeting_runtime_owner_is_not_a_meeting_watchdog_target() {
        let mut meeting = live_status("listening", 1);
        meeting.owner_id = Some(MIC_TEST_OWNER_ID.to_string());
        meeting.lifecycle = "live_capture_only".to_string();
        let result = evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 500_000);
        assert_eq!(result.state, "idle");
        assert!(result.healthy);
    }

    #[test]
    fn silence_while_listening_is_never_a_stall() {
        let meeting = live_status("listening", 1);
        let result = evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 500_000);
        assert_eq!(result.state, "healthy");
        assert!(result.healthy);
    }

    #[test]
    fn active_inference_stage_stalls_only_after_deadline_plus_grace() {
        let meeting = live_status("translating", 1_000);
        let healthy = evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 100_000);
        assert!(healthy.healthy);

        let stalled = evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 120_000);
        assert_eq!(stalled.state, "suspected_stall");
        assert!(stalled.action_required);
    }

    #[test]
    fn live_without_required_capture_is_immediate_recovery_condition() {
        let mut meeting = live_status("listening", 1_000);
        meeting.capture_active = false;
        let result = evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 2_000);
        assert_eq!(result.blocker, "runtime_watchdog:live_capture_missing");
        assert!(result.action_required);
    }

    fn active_helper(session: &str, generation: u64) -> HelperBridgeStatus {
        HelperBridgeStatus {
            active_task: Some("translate".into()),
            active_request_id: Some("helper-1".into()),
            active_meeting_session_id: Some(session.into()),
            active_meeting_generation: Some(generation),
            active_meeting_lane: Some("incoming".into()),
            updated_unix_ms: 1_000,
            ..Default::default()
        }
    }

    #[test]
    fn helper_stall_is_generation_session_scoped() {
        let meeting = live_status("listening", 1_000);
        for helper in [active_helper("other-session", 1), active_helper("session-a", 2)] {
            assert!(evaluate_meeting_watchdog(&meeting, &helper, 200_000).healthy);
        }
        let mut missing_request = active_helper("session-a", 1);
        missing_request.active_request_id = None;
        assert!(evaluate_meeting_watchdog(&meeting, &missing_request, 200_000).healthy);
        let stalled = evaluate_meeting_watchdog(&meeting, &active_helper("session-a", 1), 200_000);
        assert_eq!(stalled.component, "helper_worker");
        assert!(stalled.action_required);
    }

    #[test]
    fn waiting_for_admission_is_not_native_execution_stall() {
        let meeting = live_status("transcribing", 1_000);
        let helper = HelperBridgeStatus::default();
        let stage_budget = stage_threshold("transcribing", false).unwrap();
        let native_budget = helper_task_threshold("transcribe").unwrap();
        assert!(stage_budget > native_budget);
        assert!(evaluate_meeting_watchdog(&meeting, &helper, 1_000 + native_budget + 1).healthy);
        assert!(evaluate_meeting_watchdog(&meeting, &helper, 1_000 + stage_budget + 1).action_required);
        let active = active_helper("session-a", 1);
        assert!(evaluate_meeting_watchdog(&meeting, &active, 1_000 + native_budget + 1).action_required);
        assert!(stage_threshold("translating", true).unwrap() > native_budget);
        assert_eq!(stage_threshold("translating", false), Some(native_budget));
    }

    #[test]
    fn required_failure_and_shared_owner_stall_precede_optional_stage_stall() {
        let mut meeting = live_status("listening", 1_000);
        meeting.incoming.stage = "translating".into();
        let helper = HelperBridgeStatus::default();
        assert_eq!(evaluate_meeting_watchdog(&meeting, &helper, 300_000).state, "degraded_optional_incoming");
        meeting.outbound.last_stage_ok = false;
        meeting.outbound.blocker = "native_inference:owner_or_backend_failed".into();
        assert!(evaluate_meeting_watchdog(&meeting, &helper, 300_000).action_required);
        let result = evaluate_meeting_watchdog(&meeting, &active_helper("session-a", 1), 300_000);
        assert_eq!(result.component, "helper_worker");
    }

    #[test]
    fn original_and_revoked_authority_do_not_report_old_inference_failure() {
        let mut meeting = live_status("translating", 1_000);
        let helper = active_helper("session-a", 1);
        meeting.audio_source = "original".into();
        assert!(evaluate_meeting_watchdog(&meeting, &helper, 300_000).healthy);
        meeting.blocker = "meeting_session:required_resource_failed".into();
        assert!(evaluate_meeting_watchdog(&meeting, &helper, 300_000).action_required);
        meeting.authority_active = false;
        assert_eq!(evaluate_meeting_watchdog(&meeting, &helper, 300_000).state, "observing");
        meeting.authority_active = true;
        meeting.blocker.clear();
        meeting.audio_source = "translateit".into();
        meeting.outbound.generation = Some(2);
        meeting.incoming.session_id = Some("foreign".into());
        meeting.incoming.stage = "translating".into();
        assert!(evaluate_meeting_watchdog(&meeting, &HelperBridgeStatus::default(), 300_000).healthy);
    }
}
