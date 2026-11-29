use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::engine::audio::live_capture::{live_capture_status, LiveCaptureStatusReport};
use crate::engine::audio::meeting_output::original_voice_output_healthy;
use crate::engine::audio::meeting_sound_capture::{meeting_sound_capture_status, MeetingSoundCaptureStatus};
use crate::engine::runtime_settings::load_settings;
use crate::engine::runtime_state::APPLICATION_MEETING_OWNER_ID;

use super::audio::{list_audio_devices, AudioDeviceListReport};
use super::incident_log::record_runtime_incident;
use super::meeting_session::{get_meeting_session_status, MeetingSessionStatus};
use super::virtual_mic_route::{get_virtual_mic_route_selection_with_devices, VirtualMicRouteContractStatus};

#[derive(Debug, Clone, Serialize)]
pub struct DeviceLossGuardStatus {
    pub state: String,
    pub healthy: bool,
    pub action_required: bool,
    pub required_device_lost: bool,
    pub optional_device_lost: bool,
    pub component: String,
    pub blocker: String,
    pub note: String,
    pub updated_unix_ms: u128,
}

const CAPTURE_STALL_THRESHOLD: Duration = Duration::from_secs(24);

#[derive(Debug)]
struct CaptureProgress {
    session_id: String,
    stream_started_unix_ms: u128,
    frames_received: u64,
    last_progress: Instant,
}

static CAPTURE_PROGRESS: OnceLock<Mutex<Option<CaptureProgress>>> = OnceLock::new();

fn capture_progress_store() -> &'static Mutex<Option<CaptureProgress>> {
    CAPTURE_PROGRESS.get_or_init(|| Mutex::new(None))
}

// Native PCM frames progress even while a user is silent. No timestamps are
// acquired on the realtime audio callback; only the slow health reader samples.
fn capture_frames_stalled(
    state: &mut Option<CaptureProgress>,
    session_id: &str,
    started_unix_ms: u128,
    frames_received: u64,
    now: Instant,
) -> bool {
    let reset = match state {
        Some(previous) => previous.session_id != session_id
            || previous.stream_started_unix_ms != started_unix_ms
            || frames_received < previous.frames_received,
        None => true,
    };
    if reset {
        *state = Some(CaptureProgress {
            session_id: session_id.to_string(),
            stream_started_unix_ms: started_unix_ms,
            frames_received,
            last_progress: now,
        });
        return false;
    }
    let previous = state.as_mut().expect("progress state was initialized");
    if frames_received > previous.frames_received {
        previous.frames_received = frames_received;
        previous.last_progress = now;
        return false;
    }
    now.saturating_duration_since(previous.last_progress) >= CAPTURE_STALL_THRESHOLD
}

fn clear_capture_progress() {
    if let Ok(mut state) = capture_progress_store().lock() {
        *state = None;
    }
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn status(
    state: &str,
    healthy: bool,
    action_required: bool,
    required_device_lost: bool,
    optional_device_lost: bool,
    component: &str,
    blocker: &str,
    note: &str,
) -> DeviceLossGuardStatus {
    DeviceLossGuardStatus {
        state: state.to_string(),
        healthy,
        action_required,
        required_device_lost,
        optional_device_lost,
        component: component.to_string(),
        blocker: blocker.to_string(),
        note: note.to_string(),
        updated_unix_ms: unix_ms(),
    }
}

fn selected_device_present<'a>(selected: Option<&str>, mut names: impl Iterator<Item = &'a str>) -> bool {
    let Some(selected) = selected.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    names.any(|name| name == selected)
}

fn record_if_needed(status: DeviceLossGuardStatus) -> DeviceLossGuardStatus {
    if !status.healthy && !status.blocker.is_empty() {
        let _ = record_runtime_incident(
            if matches!(status.state.as_str(), "capture_degraded" | "capture_failed") {
                "audio_capture"
            } else {
                "device_loss"
            },
            &status.component,
            &status.blocker,
            &status.note,
        );
    }
    status
}

fn capture_issue_status(
    incoming: bool,
    native_errors: usize,
    pcm_drops: u64,
    pipeline_blocker: &str,
) -> Option<DeviceLossGuardStatus> {
    let component = if incoming { "meeting_sound" } else { "microphone" };
    if native_errors > 0 {
        return Some(if incoming {
            status("optional_device_lost", false, false, false, true, component,
                "device_loss:meeting_sound_callback_error",
                "Meeting Sound capture reported a native callback error. Incoming translation is optional; required outbound translation remains authoritative.")
        } else {
            status("required_device_lost", false, true, true, false, component,
                "device_loss:microphone_callback_error",
                "The required microphone stream reported a native callback error. TranslateIT will not silently switch devices; stop Translation before recovery.")
        });
    }
    if !pipeline_blocker.is_empty() {
        return Some(status("capture_failed", false, !incoming, false, false, component,
            pipeline_blocker, if incoming {
                "Incoming speech processing failed inside TranslateIT. Incoming captions are unavailable; required outbound remains independent. No device was substituted."
            } else {
                "Microphone speech processing failed inside TranslateIT. Stop Translation before recovery; this is not evidence that the microphone device was lost."
            }));
    }
    if pcm_drops > 0 {
        return Some(status("capture_degraded", false, false, false, false, component,
            if incoming { "capture:meeting_sound_pcm_discontinuity" } else { "capture:microphone_pcm_discontinuity" },
            if incoming {
                "Some incoming audio blocks were dropped inside TranslateIT during this session. Interrupted speech is discarded; this does not establish a native device failure."
            } else {
                "Some microphone audio blocks were dropped inside TranslateIT during this session. Interrupted speech is discarded; this does not establish a native device failure."
            }));
    }
    None
}

#[tauri::command]
pub fn get_device_loss_guard_status() -> DeviceLossGuardStatus {
    let meeting = get_meeting_session_status();
    device_loss_guard_for_meeting(&meeting)
}

// Borrow a single operation's existing observations, never a cross-poll cache.
pub(super) struct DeviceHealthObservation<'a> {
    pub(super) devices: &'a AudioDeviceListReport,
    pub(super) route: &'a VirtualMicRouteContractStatus,
    pub(super) live: &'a LiveCaptureStatusReport,
    pub(super) incoming: &'a MeetingSoundCaptureStatus,
}

pub(super) fn device_loss_guard_for_meeting(meeting: &MeetingSessionStatus) -> DeviceLossGuardStatus {
    device_loss_guard_for_observation(meeting, None)
}

pub(super) fn device_loss_guard_for_observation(
    meeting: &MeetingSessionStatus,
    observed: Option<DeviceHealthObservation<'_>>,
) -> DeviceLossGuardStatus {
    if !meeting.has_session
        || meeting.owner_id.as_deref() != Some(APPLICATION_MEETING_OWNER_ID)
    {
        clear_capture_progress();
        return record_if_needed(status(
            "idle",
            true,
            false,
            false,
            false,
            "",
            "",
            "No application Meeting session is active, so Meeting device-loss checks are idle.",
        ));
    }

    // Capture may legitimately be absent while Start/Stop owns the lifecycle.
    // A revoked generation (including suspend/resume) is also not a Live device observation.
    if meeting.lifecycle != "live" || !meeting.authority_active {
        clear_capture_progress();
        return status("observing", true, false, false, false, "", "",
            "Meeting is transitioning. Device-loss checks do not classify transitional resource state.");
    }

    let settings = load_settings();
    // The ordinary health poll keeps fresh observations. Explicit support
    // export already owns these values and must not enumerate/copy them twice.
    let owned;
    let DeviceHealthObservation { devices, route, live, incoming } = match observed {
        Some(observed) => observed,
        None => {
            let devices = list_audio_devices();
            let live = live_capture_status();
            let incoming = meeting_sound_capture_status();
            let route = get_virtual_mic_route_selection_with_devices(&devices);
            owned = (devices, route, live, incoming);
            DeviceHealthObservation {
                devices: &owned.0, route: &owned.1, live: &owned.2, incoming: &owned.3,
            }
        }
    };

    // Enumeration and capture reads are not transactional with Meeting status.
    // Never attribute another owner's capture receipt to this Meeting.
    if live.blocker == "live_capture:state_lock_failed"
        || (live.session_id.is_some()
            && (live.session_id != meeting.session_id
                || live.owner_id.as_deref() != Some(APPLICATION_MEETING_OWNER_ID)))
    {
        return status("unverified", false, false, false, false, "microphone",
            "device_loss:microphone_observation_unverified",
            "Microphone ownership could not be confirmed for this Meeting. Check again.");
    }
    if !live.stream_active {
        return record_if_needed(status(
            "required_device_lost",
            false,
            true,
            true,
            false,
            "microphone",
            "device_loss:microphone_capture_inactive",
            "The required microphone capture is no longer active. TranslateIT will not silently switch microphones; stop Translation and reconnect or reselect the device.",
        ));
    }
    // Original passthrough does not depend on the speech-processing producer.
    let microphone_issue = capture_issue_status(
        false, live.callback_error_count,
        if meeting.audio_source == "original" { 0 } else { live.pcm_drop_count },
        if meeting.audio_source == "original" { "" } else { &live.blocker },
    );
    if let Some(issue) = microphone_issue.as_ref().filter(|issue| issue.action_required) {
        return record_if_needed(issue.clone());
    }

    // A native stream can stall with no CPAL callback error.
    if let (Some(session_id), Some(started)) =
        (live.session_id.as_deref(), live.started_unix_ms)
    {
        let stalled = match capture_progress_store().lock() {
            Ok(mut state) => capture_frames_stalled(
                &mut state, session_id, started, live.frames_received, Instant::now(),
            ),
            Err(_) => {
                return record_if_needed(status(
                    "unverified", false, true, false, false, "microphone",
                    "device_loss:microphone_progress_unavailable",
                    "Microphone callback progress could not be inspected safely.",
                ));
            }
        };
        if stalled {
            return record_if_needed(status(
                "required_device_lost", false, true, true, false, "microphone",
                "device_loss:microphone_callback_stalled",
                "The microphone stream is open but native frames have stopped for at least 24 seconds. Stop Translation and recover the selected microphone; no fallback was chosen.",
            ));
        }
    } else {
        return record_if_needed(status(
            "unverified", false, true, false, false, "microphone",
            "device_loss:microphone_progress_identity_missing",
            "Active microphone capture is missing its session/start identity.",
        ));
    }

    if !devices.ok {
        return record_if_needed(status(
            "unverified",
            false,
            false,
            false,
            false,
            "audio_host",
            "device_loss:enumeration_unavailable",
            "Native audio-device enumeration is temporarily unavailable. Existing active streams are left untouched; no fallback device was selected.",
        ));
    }

    if settings.audio.input_device_id.is_some()
        && !selected_device_present(
            settings.audio.input_device_id.as_deref(),
            devices.input_devices.iter().map(|device| device.name.as_str()),
        )
    {
        return record_if_needed(status(
            "required_device_lost",
            false,
            true,
            true,
            false,
            "microphone",
            "device_loss:selected_microphone_missing",
            "The explicitly selected microphone is no longer present. TranslateIT did not substitute the Windows default device.",
        ));
    }

    if !route.route_ready {
        return record_if_needed(status(
            "required_device_lost",
            false,
            true,
            true,
            false,
            "virtual_microphone",
            "device_loss:virtual_microphone_route_missing",
            "The bound TranslateIT virtual microphone route is no longer available. Required outbound voice delivery must not silently move to another endpoint.",
        ));
    }
    // Windows may retain a listed virtual endpoint even after CPAL output
    // callbacks fail. Original voice must not be reported healthy in that case.
    if meeting.audio_source == "original" {
        match meeting.generation.and_then(original_voice_output_healthy) {
            Some(true) => {}
            Some(false) => return record_if_needed(status(
                "required_device_lost", false, true, true, false,
                "virtual_microphone", "device_loss:original_output_callback_failed",
                "Original Microphone output reported a native stream failure. Stop Microphone to recover; no alternate audio source was selected.",
            )),
            // None is an unavailable nonblocking observation, not a failed stream.
            None => return status(
                "unverified", false, false, false, false,
                "virtual_microphone", "device_loss:original_output_unverified",
                "Original Microphone output status is not confirmed yet. Check again.",
            ),
        }
    }

    let explicit_meeting_sound_missing = settings.audio.output_device_id.is_some()
        && !selected_device_present(
            settings.audio.output_device_id.as_deref(),
            devices.output_devices.iter().map(|device| device.name.as_str()),
        );
    if explicit_meeting_sound_missing {
        return record_if_needed(status(
            "optional_device_lost",
            false,
            false,
            false,
            true,
            "meeting_sound",
            "device_loss:selected_meeting_sound_missing",
            "The explicitly selected Meeting Sound endpoint is no longer present. Incoming captions may be unavailable, but required outbound translation remains authoritative.",
        ));
    }

    let incoming_issue = (incoming.stream_active
        && incoming.session_id == meeting.session_id
        && meeting.session_id.is_some()).then(|| capture_issue_status(
        true, incoming.callback_error_count, incoming.pcm_drop_count, &incoming.blocker,
    )).flatten();
    if let Some(issue) = incoming_issue.as_ref().filter(|issue| issue.state != "capture_degraded") {
        return record_if_needed(issue.clone());
    }
    // Historical PCM loss cannot mask an actual stream, route or progress failure.
    if let Some(issue) = microphone_issue.or(incoming_issue) {
        return record_if_needed(issue);
    }

    record_if_needed(status(
        "healthy",
        true,
        false,
        false,
        false,
        "",
        "",
        "Required Meeting audio ownership is still present and no native capture error is reported.",
    ))
}

#[cfg(test)]
mod tests {
    use super::{capture_frames_stalled, capture_issue_status, selected_device_present, CaptureProgress, CAPTURE_STALL_THRESHOLD};
    use std::time::{Duration, Instant};

    #[test]
    fn capture_health_preserves_loss_without_claiming_device_failure() {
        for incoming in [false, true] {
            assert!(capture_issue_status(incoming, 0, 0, "").is_none());
            let loss = capture_issue_status(incoming, 0, 7, "").unwrap();
            assert_eq!(loss.state, "capture_degraded");
            assert!(!loss.healthy);
            assert!(!loss.action_required);
            assert!(!loss.required_device_lost && !loss.optional_device_lost);
            assert!(loss.blocker.ends_with("pcm_discontinuity"));
            let fault = capture_issue_status(incoming, 0, 7, "silero:pcm_poisoned").unwrap();
            assert_eq!(fault.state, "capture_failed");
            assert_eq!(fault.blocker, "silero:pcm_poisoned");
            assert_eq!(fault.action_required, !incoming);
            assert!(!fault.required_device_lost && !fault.optional_device_lost);
            let native = capture_issue_status(incoming, 1, 7, "silero:pcm_poisoned").unwrap();
            assert_eq!(native.required_device_lost, !incoming);
            assert_eq!(native.optional_device_lost, incoming);
            assert_eq!(native.action_required, !incoming);
            assert!(native.blocker.ends_with("callback_error"));
        }
    }

    #[test]
    fn silent_pcm_counts_as_callback_progress_but_no_frames_stalls() {
        let now = Instant::now();
        let mut state: Option<CaptureProgress> = None;
        assert!(!capture_frames_stalled(&mut state, "session-a", 100, 0, now));
        assert!(!capture_frames_stalled(
            &mut state, "session-a", 100, 48_000, now + Duration::from_secs(8),
        ));
        assert!(!capture_frames_stalled(
            &mut state, "session-a", 100, 48_000,
            now + Duration::from_secs(8) + CAPTURE_STALL_THRESHOLD - Duration::from_millis(1),
        ));
        assert!(capture_frames_stalled(
            &mut state, "session-a", 100, 48_000,
            now + Duration::from_secs(8) + CAPTURE_STALL_THRESHOLD,
        ));
        assert!(!capture_frames_stalled(
            &mut state, "session-a", 100, 48_001, now + Duration::from_secs(40),
        ));
    }

    #[test]
    fn new_session_and_new_stream_reset_liveness_tracking() {
        let now = Instant::now();
        let mut state: Option<CaptureProgress> = None;
        assert!(!capture_frames_stalled(&mut state, "a", 100, 500, now));
        assert!(!capture_frames_stalled(
            &mut state, "b", 100, 0, now + Duration::from_secs(60),
        ));
        assert!(!capture_frames_stalled(
            &mut state, "b", 200, 0, now + Duration::from_secs(120),
        ));
    }

    #[test]
    fn default_device_selection_does_not_require_name_identity() {
        assert!(selected_device_present(None, std::iter::empty::<&str>()));
    }

    #[test]
    fn explicit_device_requires_exact_presence() {
        assert!(selected_device_present(
            Some("Mic A"),
            ["Mic A", "Mic B"].into_iter(),
        ));
        assert!(!selected_device_present(
            Some("Mic A"),
            ["Mic B"].into_iter(),
        ));
    }
}
