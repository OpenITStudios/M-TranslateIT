use serde::Serialize;
use serde_json::Value;

use crate::engine::runtime_state::{
    observe_runtime_session, runtime_generation_matches_epoch,
    APPLICATION_MEETING_OWNER_ID,
};

use super::helper_bridge::HelperBridgeWorkerResponse;

mod audio_source;
mod committed_turns;
mod consumer_runtime;
mod incoming_activation;
mod incoming_deferred;
mod incoming_pipeline;
mod lifecycle;
mod meeting_catalog;
mod outbound_pipeline;
pub(crate) use outbound_pipeline::session_tts_filename_matches;
mod playback_runtime;
pub(crate) use playback_runtime::wake_playback_waiters;
mod preflight;
mod session_state;
mod suppression;
mod transcript_export;
mod transcript_archive;

use committed_turns::{current_committed_turn_snapshot, recent_committed_turn_snapshot};

// Reuse the bounded Meeting owner; diagnostics must not introduce telemetry state.
pub(super) fn current_outbound_latency_distribution() -> Option<(usize, u64, u64)> {
    committed_turns::current_outbound_latency_distribution()
}
use outbound_pipeline::process_outbound_pcm;
use preflight::current_status;
use session_state::{incoming_lane_enabled, OutboundTimingContext};

// One source of truth for admitting the Local outbound Meeting route.
// Retired Codex preferences and unverified settings cannot grant ASR/MT/TTS
// or playback authority; do not implicitly migrate them or add a second owner.
pub(super) fn local_translated_route_for_admission(
    admission: crate::engine::settings::MeetingEngineAdmission,
) -> bool {
    admission == crate::engine::settings::MeetingEngineAdmission::Local
}

pub(super) fn local_translated_meeting_route_admitted() -> bool {
    local_translated_route_for_admission(crate::engine::meeting_engine_admission())
}

// Settings mutations reuse the canonical Start/Stop guard; no new owner.
pub(super) fn try_settings_mutation_guard(
) -> Result<std::sync::MutexGuard<'static, ()>, &'static str> {
    lifecycle::try_settings_mutation_guard()
}

#[cfg(test)]
mod local_translation_route_tests {
    use super::local_translated_route_for_admission;
    use crate::engine::settings::MeetingEngineAdmission;

    #[test]
    fn only_the_installed_local_translation_route_can_run_existing_ai_pipeline() {
        assert!(local_translated_route_for_admission(MeetingEngineAdmission::Local));
        assert!(!local_translated_route_for_admission(MeetingEngineAdmission::Codex));
        assert!(!local_translated_route_for_admission(MeetingEngineAdmission::Unverified));
    }
}


#[derive(Debug, Clone, Serialize)]
pub struct MeetingSessionPreflightStatus {
    pub ready_for_start: bool,
    pub start_eligible: bool,
    pub functional_outbound_ready: bool,
    pub functional_outbound_verified_unix_ms: Option<u128>,
    pub microphone_ready: bool,
    pub models_ready: bool,
    pub helper_ready: bool,
    pub provider_ready: bool,
    pub meeting_route_ready: bool,
    pub blockers: Vec<String>,
    pub summary: String,
    pub runtime_claim: String,
}

// Optional per-worker-stage source evidence; not extra elapsed time to add
// to the already-measured Meeting stage duration.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct MeetingWorkerAttemptTiming {
    pub initial_attempt_ms: u64,
    pub recovery_ms: Option<u64>,
    pub retry_attempt_ms: Option<u64>,
    pub initial_scheduler_wait_ms: Option<u64>,
    pub retry_scheduler_wait_ms: Option<u64>,
    pub scheduler_wait_total_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct MeetingOutboundTiming {
    pub finalized_unix_ms: u128,
    pub first_playback_unix_ms: Option<u128>,
    pub speech_boundary_ms: u64,
    pub finalization_ms: u64,
    pub queue_ms: u64,
    pub audio_prepare_ms: u64,
    pub asr_ms: Option<u64>,
    pub translation_ms: Option<u64>,
    pub translation_tokenization_ms: Option<f64>,
    pub translation_inference_ms: Option<f64>,
    pub translation_decode_ms: Option<f64>,
    pub translation_tokens_per_second: Option<f64>,
    pub tts_ms: Option<u64>,
    pub playback_queue_ms: Option<u64>,
    pub delivery_ms: Option<u64>,
    pub outbound_latency_ms: Option<u64>,
    // Bounded source-side estimates; VAD durations include pre-roll and can
    // differ from phoneme-level onset/offset. Never label these exact wall audio latency.
    pub captured_speech_span_ms: u64,
    pub estimated_onset_to_first_audio_ms: Option<u64>,
    pub estimated_end_to_first_audio_ms: Option<u64>,
    pub asr_scheduler_wait_ms: Option<u64>,
    pub translation_scheduler_wait_ms: Option<u64>,
    pub tts_scheduler_wait_ms: Option<u64>,
    // Pre-existing Saved Transcripts have no attempt details.
    #[serde(default)]
    pub asr_worker_attempt_timing: Option<MeetingWorkerAttemptTiming>,
    #[serde(default)]
    pub translation_worker_attempt_timing: Option<MeetingWorkerAttemptTiming>,
    #[serde(default)]
    pub tts_worker_attempt_timing: Option<MeetingWorkerAttemptTiming>,
    pub output_stream_build_ms: Option<u64>,
    pub output_stream_start_to_first_audio_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingOutboundRuntimeStatus {
    pub generation: Option<u64>,
    pub session_id: Option<String>,
    pub stage: String,
    pub utterance_sequence: u64,
    pub playback_sequence: Option<u64>,
    pub output_active: bool,
    pub last_stage_ok: bool,
    pub timing: Option<MeetingOutboundTiming>,
    pub overflow_dropped_utterance_count: u64,
    pub evicted_pending_utterance_count: u64,
    pub blocker: String,
    pub note: String,
    pub updated_unix_ms: u128,
    pub runtime_claim: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingIncomingRuntimeStatus {
    pub session_id: Option<String>,
    pub stage: String,
    pub capture_active: bool,
    pub suppressed: bool,
    pub degraded: bool,
    pub blocker: String,
    pub note: String,
    pub updated_unix_ms: u128,
    pub runtime_claim: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingSessionStatus {
    pub lifecycle: String,
    pub has_session: bool,
    pub authority_active: bool,
    pub session_id: Option<String>,
    pub generation: Option<u64>,
    pub started_unix_ms: Option<u128>,
    pub active_age_ms: Option<u128>,
    pub capture_active: bool,
    pub audio_source: String,
    pub muted: bool,
    pub owner_id: Option<String>,
    pub blocker: String,
    pub note: String,
    pub preflight: MeetingSessionPreflightStatus,
    pub outbound: MeetingOutboundRuntimeStatus,
    pub incoming: MeetingIncomingRuntimeStatus,
    pub runtime_claim: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingSessionActionResult {
    pub ok: bool,
    pub state: String,
    pub message: String,
    pub status: MeetingSessionStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingOutboundProcessResult {
    pub ok: bool,
    pub delivered: bool,
    pub state: String,
    pub blocker: String,
    pub note: String,
    pub generation: u64,
    pub utterance_sequence: u64,
    pub runtime_claim: String,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct MeetingCommittedTurn {
    pub session_id: String,
    pub sequence: u64,
    pub generation: Option<u64>,
    pub utterance_id: u64,
    pub lane: String,
    pub source_language: String,
    pub target_language: String,
    pub source_text: String,
    pub translated_text: String,
    /// Recognition/translation state is separate from virtual microphone delivery.
    pub translation_state: String,
    pub delivery_state: Option<String>,
    pub outbound_timing: Option<MeetingOutboundTiming>,
    pub created_unix_ms: u128,
    pub updated_unix_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingCommittedTurnsSnapshot {
    pub ok: bool,
    pub has_session: bool,
    pub session_id: Option<String>,
    pub turns: Vec<MeetingCommittedTurn>,
    pub dropped_turn_count: u64,
    /// Nonzero means the current session's archive rejected/did not store
    /// accepted records. It is not an ASR missed-speech counter.
    pub archive_write_errors: u64,
    pub truncated: bool,
    pub blocker: String,
    pub note: String,
    pub runtime_claim: String,
}

// Extra metadata is limited to this live read. Saved/export snapshots keep
// their existing contract. No opt-in means the original full snapshot.
#[derive(Debug, Clone, Serialize)]
pub struct MeetingLiveTurnsRead {
    #[serde(flatten)]
    pub snapshot: MeetingCommittedTurnsSnapshot,
    pub live_revision: Option<String>,
    pub unchanged: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<MeetingSessionStatus>,
}

impl MeetingLiveTurnsRead {
    fn full(snapshot: MeetingCommittedTurnsSnapshot) -> Self {
        Self { snapshot, live_revision: None, unchanged: false, status: None }
    }
}

#[derive(serde::Deserialize)]
pub struct MeetingLiveReadRequest {
    known_revision: Option<String>,
}

// One borrowed identity follows a finalized turn through all native stages.
// This is internal Rust metadata, never a frontend/worker JSON payload.
#[derive(Clone, Copy)]
pub(super) struct MeetingTurnIdentity<'a> {
    pub(super) session_id: &'a str,
    pub(super) generation: Option<u64>,
    pub(super) event_sequence: u64,
    pub(super) utterance_id: u64,
}

impl MeetingTurnIdentity<'_> {
    pub(super) fn lane(self) -> &'static str {
        if self.generation.is_some() { "you" } else { "incoming" }
    }

    pub(super) fn is_valid(self) -> bool {
        !self.session_id.is_empty() && self.event_sequence != 0
            && self.utterance_id != 0 && self.generation != Some(0)
    }
}


// The parsed receipt owns its strings. Borrow validated text while the
// receipt is alive; allocate only when a downstream owner needs to retain it.
fn worker_text_ref<'a>(response: &'a HelperBridgeWorkerResponse, key: &str) -> Option<&'a str> {
    response.worker_response_json.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn worker_text(response: &HelperBridgeWorkerResponse, key: &str) -> Option<String> {
    worker_text_ref(response, key).map(str::to_owned)
}

// Meeting uses finalized, direction-bound translations only. Recheck the
// native worker's successful completion and exact direction at this final Rust
// promotion boundary before committing captions or sending text to TTS. A
// response that also claims a generation ceiling or a failure blocker is not
// admitted as successful output.
fn validated_meeting_translation<'a>(
    response: &'a HelperBridgeWorkerResponse,
    source_language: &str,
    target_language: &str,
) -> Option<&'a str> {
    if !response.ok || response.task != "translate" {
        return None;
    }
    let value = &response.worker_response_json;
    let expected_pair = match (source_language, target_language) {
        ("id", "en") => "id->en",
        ("en", "id") => "en->id",
        _ => return None,
    };
    if !super::helper_bridge::meeting_translation_compute_admitted(response)
        || value.get("ok").and_then(Value::as_bool) != Some(true)
        || value.get("stage").and_then(Value::as_str) != Some("translate")
        || value.get("translation_contract").and_then(Value::as_str)
            != Some("canonical_bidirectional_id_en")
        || value.get("complete").and_then(Value::as_bool) != Some(true)
        || value.get("finished_with_eos").and_then(Value::as_bool) != Some(true)
        || value.get("hit_token_ceiling").and_then(Value::as_bool) != Some(false)
        || value.get("blocker").and_then(Value::as_str) != Some("")
        || value.get("source_language").and_then(Value::as_str) != Some(source_language)
        || value.get("target_language").and_then(Value::as_str) != Some(target_language)
        || value.get("direction_pair").and_then(Value::as_str) != Some(expected_pair)
    {
        return None;
    }
    worker_text_ref(response, "translated_text")
}

fn validated_meeting_asr_transcript<'a>(
    response: &'a HelperBridgeWorkerResponse,
    expected_language: &str,
) -> Option<&'a str> {
    if !response.ok || response.task != "transcribe" {
        return None;
    }
    let value = &response.worker_response_json;
    if !super::helper_bridge::meeting_asr_compute_admitted(response)
        || value.get("ok").and_then(Value::as_bool) != Some(true)
        || value.get("stage").and_then(Value::as_str) != Some("transcribe")
        || value.get("language").and_then(Value::as_str) != Some(expected_language)
        || value.get("blocker").and_then(Value::as_str) != Some("")
    {
        return None;
    }
    worker_text_ref(response, "transcript_text")
}

// Both Meeting lanes consume the same terminal ASR classification. Scheduler
// deferral/expiry is handled first by the incoming lane, never as silence.
fn classify_meeting_asr_response<'a>(
    response: &'a HelperBridgeWorkerResponse,
    expected_language: &str,
) -> Result<Option<&'a str>, String> {
    if let Some(transcript) = validated_meeting_asr_transcript(response, expected_language) {
        return Ok(Some(transcript));
    }
    // A malformed successful response is not silence. Only the existing
    // explicit failed empty-transcript receipt is a normal no-speech result.
    if response.ok {
        return Err("asr:invalid_response".to_string());
    }
    let blocker = worker_blocker(response, "asr:invalid_response");
    if blocker == "asr:empty_transcript" {
        Ok(None)
    } else {
        Err(blocker)
    }
}

fn classify_meeting_translation_response<'a>(
    response: &'a HelperBridgeWorkerResponse,
    source_language: &str,
    target_language: &str,
) -> Result<&'a str, String> {
    validated_meeting_translation(response, source_language, target_language)
        .ok_or_else(|| {
            if response.ok {
                "translation:invalid_meeting_response".to_string()
            } else {
                worker_blocker(response, "translation:empty_output")
            }
        })
}

fn worker_blocker(response: &HelperBridgeWorkerResponse, fallback: &str) -> String {
    worker_text(response, "blocker").unwrap_or_else(|| fallback.to_string())
}

fn worker_number(response: &HelperBridgeWorkerResponse, key: &str) -> Option<f64> {
    response.worker_response_json.get(key).and_then(Value::as_f64)
}

// Read the existing timing receipt once. The typed attempt is also the
// source of its total wait; malformed historical detail may still expose
// an independently valid total, but never fall back to the last retry wait.
fn worker_attempt_observation(response: &HelperBridgeWorkerResponse)
    -> (Option<u64>, Option<MeetingWorkerAttemptTiming>)
{
    let value = &response.worker_response_json;
    let Some(timing) = value.get("worker_attempt_timing") else {
        return (value.get("scheduler_wait_ms").and_then(Value::as_u64), None);
    };
    let attempt: Option<MeetingWorkerAttemptTiming> = serde::Deserialize::deserialize(timing).ok();
    let wait = match attempt.as_ref() {
        Some(attempt) => attempt.scheduler_wait_total_ms,
        None => timing.get("scheduler_wait_total_ms").and_then(Value::as_u64),
    };
    (wait, attempt)
}

// The epoch is the cheap cancellation fence; observe generation, authority
// and phase together under the session mutex, without building a report.
fn generation_in_phase(generation: u64, phase: &str) -> bool {
    runtime_generation_matches_epoch(generation)
        && observe_runtime_session(|snapshot| {
            snapshot.is_some_and(|snapshot| snapshot.generation == generation
                && snapshot.authority_active && snapshot.phase == phase)
        }).unwrap_or(false)
}

fn generation_is_live(generation: u64) -> bool {
    generation_in_phase(generation, "live")
}

fn generation_is_starting(generation: u64) -> bool {
    generation_in_phase(generation, "starting")
}

fn incoming_session_is_eligible(session_id: &str) -> bool {
    incoming_session_generation(session_id).is_some()
}

// Shared with helper admission: disabled incoming cannot borrow the still
// Live Meeting's GPU authority. No Settings IO or new state owner.
pub(super) fn incoming_session_generation(session_id: &str) -> Option<u64> {
    if !incoming_lane_enabled(session_id) {
        return None;
    }
    observe_runtime_session(|snapshot| {
        snapshot.filter(|snapshot| {
            snapshot.owner_id == APPLICATION_MEETING_OWNER_ID
                && snapshot.session_id == session_id
                && snapshot.authority_active
                && snapshot.phase == "live"
        }).map(|snapshot| snapshot.generation)
    }).flatten()
}

fn process_authoritative_finalized_outbound_pcm(
    utterance: crate::engine::audio::finalized_utterance::FinalizedMeetingUtterance,
    source_epoch: u64,
    noise_suppression_enabled: bool,
    timing: OutboundTimingContext,
) -> MeetingOutboundProcessResult {
    process_outbound_pcm(utterance, source_epoch, noise_suppression_enabled, timing)
}

// Internal observation shared by the existing runtime and diagnostic owners.
// Frontend Meeting reconciliation uses the conditional committed-turn read.
pub fn get_meeting_session_status() -> MeetingSessionStatus {
    current_status()
}

pub(super) fn get_meeting_session_status_from_observations(
    input: &crate::engine::audio::input::InputPreparationStatus,
    admission: crate::engine::settings::MeetingEngineAdmission,
    helper: &super::helper_bridge_runtime::HelperBridgeStatus,
) -> MeetingSessionStatus {
    preflight::current_status_from_observations(input, admission, helper)
}
// Bind asynchronous live controls before dispatch; a delayed worker must
// not acquire a replacement Meeting's authority.
fn current_live_control_generation() -> Option<u64> {
    observe_runtime_session(|snapshot| snapshot
        .filter(|session| session.owner_id == APPLICATION_MEETING_OWNER_ID
            && session.authority_active && session.phase == "live")
        .map(|session| session.generation)).flatten()
}

// Failed controls can revoke authority and require Retry Stop. Publish
// that exact generation's recovery state to every existing window as well
// as successful controls; ordinary rejected requests need no extra snapshot.
fn live_control_requires_refresh(ok: bool, expected_generation: Option<u64>) -> bool {
    ok || expected_generation.is_some_and(|generation| {
        observe_runtime_session(|snapshot| snapshot.is_some_and(|session| {
            session.generation == generation
                && session.owner_id == APPLICATION_MEETING_OWNER_ID
                && session.phase == "cleanup_incomplete"
                && !session.authority_active
        })).unwrap_or(false)
    })
}

#[tauri::command]
pub async fn set_meeting_audio_source(
    app: tauri::AppHandle, source: String,
) -> Result<audio_source::MeetingAudioSourceActionResult, String> {
    let expected_generation = current_live_control_generation();
    tauri::async_runtime::spawn_blocking(move || {
        let result = audio_source::set_source(&source, expected_generation);
        if live_control_requires_refresh(result.ok, expected_generation) {
            crate::commands::application_runtime::notify_meeting_control_change(
                &app, "meeting_audio_source_changed");
        }
        result
    }).await.map_err(|_| "Microphone source selection was interrupted. Refresh before retrying.".to_string())
}

#[tauri::command]
pub fn set_meeting_preferred_audio_source(
    app: tauri::AppHandle, source: String,
) -> audio_source::MeetingAudioSourceActionResult {
    let result = audio_source::set_preferred_source(&source);
    if result.ok {
        crate::commands::application_runtime::notify_meeting_control_change(
            &app, "meeting_preferred_source_changed");
    }
    result
}

#[tauri::command]
pub async fn set_meeting_output_muted(
    app: tauri::AppHandle, muted: bool,
) -> Result<audio_source::MeetingMuteActionResult, String> {
    let expected_generation = current_live_control_generation();
    tauri::async_runtime::spawn_blocking(move || {
        let result = audio_source::set_muted(muted, expected_generation);
        if live_control_requires_refresh(result.ok, expected_generation) {
            crate::commands::application_runtime::notify_meeting_control_change(
                &app, "meeting_output_mute_changed");
        }
        result
    }).await.map_err(|_| "Microphone control was interrupted. Refresh before retrying.".to_string())
}

pub(crate) fn deferred_incoming_health_counts() -> (usize, u64, u64) {
    incoming_deferred::deferred_incoming_health_counts()
}

pub(crate) fn committed_turn_health_counts() -> (usize, u64, bool) {
    committed_turns::committed_turn_health_counts()
}

#[tauri::command]
pub fn get_meeting_committed_turns(reconcile: Option<MeetingLiveReadRequest>) -> MeetingLiveTurnsRead {
    let status = reconcile.as_ref().map(|_| current_status());
    let mut result = current_committed_turn_snapshot(
        reconcile.as_ref().and_then(|request| request.known_revision.as_deref()),
        status.as_ref(),
    );
    result.status = status;
    result
}

#[tauri::command]
pub fn get_recent_meeting_transcript() -> MeetingCommittedTurnsSnapshot {
    if let Some(snapshot) = recent_committed_turn_snapshot() {
        return snapshot;
    }
    MeetingCommittedTurnsSnapshot {
        ok: true,
        has_session: false,
        session_id: None,
        turns: Vec::new(),
        dropped_turn_count: 0,
        archive_write_errors: 0,
        truncated: false,
        blocker: String::new(),
        note: "No recently ended Meeting transcript is retained.".to_string(),
        runtime_claim: "meeting_recent_transcript_source_contract_not_rendered_runtime_proof".to_string(),
    }
}

// Local, versioned display metadata for stored Meeting channels and categories.
// The existing transcript_archive remains the sole owner of the conversation.
#[tauri::command]
pub async fn list_meeting_library() -> meeting_catalog::MeetingLibrary {
    tauri::async_runtime::spawn_blocking(meeting_catalog::list)
        .await
        .unwrap_or_else(|_| meeting_catalog::MeetingLibrary {
            ok: false, revision: 0, active_write_errors: 0, projects: vec![], sessions: vec![],
            message: "Meeting library listing was interrupted.".to_string(),
        })
}

#[tauri::command]
pub async fn update_meeting_library(change: meeting_catalog::MeetingLibraryChange)
    -> meeting_catalog::MeetingLibrary
{
    tauri::async_runtime::spawn_blocking(move || meeting_catalog::mutate(change))
        .await
        .unwrap_or_else(|_| meeting_catalog::MeetingLibrary {
            ok: false, revision: 0, active_write_errors: 0, projects: vec![], sessions: vec![],
            message: "Meeting library change was interrupted. Refresh before retrying.".to_string(),
        })
}

// Persistent Meeting archives are separate from temporary Live/last-session
// buffers. Users explicitly delete a saved archive; export never deletes it.
// Saved transcript commands may scan many session entries or perform fsync
// writes. Do not block the Tauri command/UI dispatcher while doing file I/O.
#[tauri::command]
pub async fn list_saved_meeting_transcripts() -> transcript_archive::SavedMeetingSessions {
    tauri::async_runtime::spawn_blocking(transcript_archive::list_saved_sessions)
        .await
        .unwrap_or_else(|_| transcript_archive::SavedMeetingSessions {
            ok: false, sessions: Vec::new(),
            message: "Saved transcript listing was interrupted.".to_string(),
            active_write_errors: 0,
        })
}

#[tauri::command]
pub async fn get_saved_meeting_transcript_preview(session_id: String) -> MeetingCommittedTurnsSnapshot {
    tauri::async_runtime::spawn_blocking(move || transcript_archive::saved_session_preview(session_id))
        .await
        .unwrap_or_else(|_| MeetingCommittedTurnsSnapshot {
            ok: false, has_session: false, session_id: None, turns: Vec::new(),
            dropped_turn_count: 0, archive_write_errors: 0, truncated: false,
            blocker: "transcript_archive:read_interrupted".to_string(),
            note: "Saved Meeting preview was interrupted.".to_string(),
            runtime_claim: "saved_transcript_disk_read_not_verified".to_string(),
        })
}

#[tauri::command]
pub async fn list_managed_meetings(after: Option<String>) -> crate::commands::storage_inventory::ManagedStoragePage {
    use crate::commands::storage_inventory::ManagedStoragePage;
    match tauri::async_runtime::spawn_blocking(move || transcript_archive::list_managed_meetings(after)).await {
        Ok(Ok(page)) => page,
        Ok(Err(message)) => ManagedStoragePage::failure(message),
        Err(_) => ManagedStoragePage::failure("Meeting storage listing was interrupted.".into()),
    }
}

#[tauri::command]
pub async fn delete_managed_meeting(session_id: String, delete_confirmed: bool) -> transcript_archive::ArchiveActionResult {
    if !delete_confirmed {
        return transcript_archive::ArchiveActionResult {
            ok: false, message: "Confirm deletion of selected Meeting data first.".into(),
        };
    }
    tauri::async_runtime::spawn_blocking(move || transcript_archive::delete_managed_meeting(session_id))
        .await.unwrap_or_else(|_| transcript_archive::ArchiveActionResult {
            ok: false, message: "Meeting data deletion was interrupted; check the remaining data before retrying.".into(),
        })
}

#[tauri::command]
pub async fn delete_saved_meeting_transcript(session_id: String) -> transcript_archive::ArchiveActionResult {
    tauri::async_runtime::spawn_blocking(move || transcript_archive::delete_saved_session(session_id))
        .await
        .unwrap_or_else(|_| transcript_archive::ArchiveActionResult {
            ok: false, message: "Saved transcript deletion was interrupted; check its status before retrying.".to_string(),
        })
}

#[tauri::command]
pub async fn export_saved_meeting_transcript_html(session_id: String) -> transcript_export::HtmlTranscriptResult {
    tauri::async_runtime::spawn_blocking(move || transcript_export::export_saved_html(session_id))
        .await
        .unwrap_or_else(|_| transcript_export::HtmlTranscriptResult {
            ok: false, file_path: None, turn_count: 0, incomplete: true,
            message: "HTML export was interrupted; verify the export folder before retrying.".to_string(),
        })
}

#[tauri::command]
pub async fn preview_saved_meeting_transcript_html(session_id: String) -> transcript_export::HtmlTranscriptPreview {
    tauri::async_runtime::spawn_blocking(move || transcript_export::preview_saved_html(session_id))
        .await
        .unwrap_or_else(|_| transcript_export::HtmlTranscriptPreview {
            ok: false, html: String::new(), entry_count: 0,
            message: "HTML preview was interrupted.".to_string(),
        })
}

#[tauri::command]
pub async fn open_saved_meeting_html(session_id: String, file_name: String, show_folder: bool)
    -> transcript_archive::ArchiveActionResult
{
    tauri::async_runtime::spawn_blocking(move || transcript_export::open_saved_html(session_id, file_name, show_folder))
        .await
        .unwrap_or_else(|_| transcript_archive::ArchiveActionResult {
            ok: false, message: "Could not open the saved HTML location.".to_string(),
        })
}

pub fn start_meeting_translation() -> MeetingSessionActionResult {
    lifecycle::start_meeting_translation_impl()
}
pub fn start_meeting_original() -> MeetingSessionActionResult {
    lifecycle::start_meeting_original_impl()
}

pub fn stop_meeting_translation() -> MeetingSessionActionResult {
    lifecycle::stop_meeting_translation_impl()
}

// Expose only the existing Meeting cleanup admission fact to Settings.
// Resource arbitration must not create a competing Meeting session owner.
pub(super) fn meeting_stop_cleanup_pending() -> bool {
    lifecycle::transient_stop_cleanup_pending()
}

#[cfg(test)]
mod b3_preflight_snapshot_tests {
    use super::MeetingSessionPreflightStatus;
    use super::session_state::{
        clear_all_start_preflight, current_start_preflight, remember_start_preflight,
    };

    fn ready_preflight() -> MeetingSessionPreflightStatus {
        MeetingSessionPreflightStatus {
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
            summary: "ready".to_string(),
            runtime_claim: "b3_test".to_string(),
        }
    }

    #[test]
    fn start_preflight_snapshot_is_generation_bound() {
        clear_all_start_preflight();
        remember_start_preflight(41, ready_preflight());

        assert!(current_start_preflight(41).is_some());
        assert!(current_start_preflight(42).is_none());

        clear_all_start_preflight();
    }
}

#[cfg(test)]
mod c2_latency_tests {
    use super::{MeetingOutboundTiming, OutboundTimingContext};
    use super::session_state::record_first_playback_timing;
    use std::time::{Duration, Instant};

    #[test]
    fn official_latency_runs_from_finalized_detection_to_first_playback() {
        let finalized_at = Instant::now();
        let delivery_started_at = finalized_at + Duration::from_millis(1_200);
        let first_playback_at = finalized_at + Duration::from_millis(1_275);
        let mut timing = OutboundTimingContext {
            finalized_at,
            metrics: MeetingOutboundTiming {
                finalized_unix_ms: 50_000,
                first_playback_unix_ms: None,
                speech_boundary_ms: 140,
                finalization_ms: 3,
                queue_ms: 12,
                audio_prepare_ms: 5,
                asr_ms: Some(900),
                translation_ms: Some(120),
                translation_tokenization_ms: Some(4.5),
                translation_inference_ms: Some(110.0),
                translation_decode_ms: Some(2.0),
                translation_tokens_per_second: Some(72.0),
                tts_ms: Some(160),
                playback_queue_ms: None,
                delivery_ms: None,
                outbound_latency_ms: None,
                captured_speech_span_ms: 3_000,
                estimated_onset_to_first_audio_ms: None,
                estimated_end_to_first_audio_ms: None,
                asr_scheduler_wait_ms: Some(10),
                translation_scheduler_wait_ms: Some(4),
                tts_scheduler_wait_ms: Some(3),
                asr_worker_attempt_timing: None,
                translation_worker_attempt_timing: None,
                tts_worker_attempt_timing: None,
                output_stream_build_ms: None,
                output_stream_start_to_first_audio_ms: None,
            },
        };

        record_first_playback_timing(
            &mut timing,
            delivery_started_at,
            Some(first_playback_at),
            Some(51_275),
        );

        assert_eq!(timing.metrics.speech_boundary_ms, 140);
        assert_eq!(timing.metrics.delivery_ms, Some(75));
        assert_eq!(timing.metrics.outbound_latency_ms, Some(1_275));
        assert_eq!(timing.metrics.estimated_end_to_first_audio_ms, Some(1_415));
        assert_eq!(timing.metrics.estimated_onset_to_first_audio_ms, Some(4_415));
        assert_eq!(timing.metrics.first_playback_unix_ms, Some(51_275));
    }

    #[test]
    fn missing_first_audio_callback_cannot_create_a_latency_measurement() {
        let finalized_at = Instant::now();
        let mut timing = OutboundTimingContext {
            finalized_at,
            metrics: MeetingOutboundTiming {
                finalized_unix_ms: 1,
                first_playback_unix_ms: None,
                speech_boundary_ms: 125,
                finalization_ms: 0,
                queue_ms: 0,
                audio_prepare_ms: 0,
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
                captured_speech_span_ms: 2_000,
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
        };
        record_first_playback_timing(
            &mut timing,
            finalized_at + Duration::from_millis(2_000),
            None,
            None,
        );
        assert_eq!(timing.metrics.delivery_ms, None);
        assert_eq!(timing.metrics.outbound_latency_ms, None);
        assert_eq!(timing.metrics.estimated_end_to_first_audio_ms, None);
        assert_eq!(timing.metrics.estimated_onset_to_first_audio_ms, None);
        assert_eq!(timing.metrics.first_playback_unix_ms, None);
    }
}

#[cfg(test)]
mod cleanup_truth_tests {
    use super::lifecycle::meeting_cleanup_complete;

    #[test]
    fn cleanup_truth_requires_every_owned_resource_to_release() {
        assert!(meeting_cleanup_complete(true, true, true, true, true, true, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, false, true, true, true, true, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, false, true, true, true, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, false, true, true, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, false, true, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, true, false, true, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, true, true, false, true, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, true, true, true, false, true, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, true, true, true, true, false, true));
        assert!(!meeting_cleanup_complete(true, true, true, true, true, true, true, true, true, false));
        assert!(!meeting_cleanup_complete(false, true, true, true, true, true, true, true, true, true));
    }
}




#[cfg(test)]
mod translation_delivery_contract_tests {
    use super::{classify_meeting_asr_response, classify_meeting_translation_response,
        validated_meeting_asr_transcript, validated_meeting_translation};
    use super::super::helper_bridge::HelperBridgeWorkerResponse;
    use serde_json::{json, Value};

    fn response(payload: Value) -> HelperBridgeWorkerResponse {
        HelperBridgeWorkerResponse {
            ok: true,
            state: "completed".into(),
            task: "translate".into(),
            request_id: "test".into(),
            scheduler_priority: "meeting_outbound".into(),
            message: String::new(),
            generation_token: 1,
            runtime_claim: "native_cuda_inference_receipt".into(),
            worker_response_json: payload,
        }
    }


    #[test]
    fn meeting_accepts_only_bound_asr_language_and_success_metadata() {
        let valid = json!({
            "ok": true, "stage": "transcribe", "language": "id",
            "blocker": "", "transcript_text": "  Selamat pagi.  ",
            "device": "cuda", "compute_type": "q8_0",
            "model_id": "qwen3-asr-1.7b-q8_0",
        });
        let mut outgoing = response(valid.clone());
        outgoing.task = "transcribe".into();
        assert_eq!(
            validated_meeting_asr_transcript(&outgoing, "id"),
            Some("Selamat pagi."),
        );
        let original = outgoing.worker_response_json["transcript_text"].as_str().unwrap();
        let admitted = classify_meeting_asr_response(&outgoing, "id").unwrap().unwrap();
        assert_eq!(admitted.as_ptr(), original.trim().as_ptr(), "borrow the receipt allocation");
        assert!(validated_meeting_asr_transcript(&outgoing, "en").is_none());
        for (key, replacement) in [
            ("ok", json!(false)),
            ("stage", json!("translate")),
            ("language", json!("en")),
            ("language", json!(null)),
            ("blocker", json!("asr:provider_failed")),
            ("transcript_text", json!("  ")),
            ("transcript_text", json!(12)),
            ("device", json!("cpu")),
            ("compute_type", json!(null)),
            ("model_id", json!("faster-whisper-medium")),
        ] {
            let mut invalid = outgoing.clone();
            let mut payload = valid.clone();
            payload[key] = replacement;
            invalid.worker_response_json = payload;
            assert!(validated_meeting_asr_transcript(&invalid, "id").is_none(), "{key}");
        }
        let mut incoming = valid;
        incoming["language"] = json!("en");
        incoming["transcript_text"] = json!("  Good morning.  ");
        outgoing.worker_response_json = incoming;
        assert_eq!(
            validated_meeting_asr_transcript(&outgoing, "en"),
            Some("Good morning."),
        );
        outgoing.task = "translate".into();
        assert!(validated_meeting_asr_transcript(&outgoing, "en").is_none());
    }

    #[test]
    fn meeting_never_commits_partial_or_wrong_direction_translation() {
        let valid = json!({
            "ok": true,
            "stage": "translate",
            "translation_contract": "canonical_bidirectional_id_en",
            "complete": true,
            "finished_with_eos": true,
            "hit_token_ceiling": false,
            "blocker": "",
            "source_language": "id",
            "target_language": "en",
            "direction_pair": "id->en",
            "translated_text": "  The meeting starts now.  ",
            "device": "cuda", "precision": "q6_k",
            "model_id": "hy-mt2-1.8b-q6_k",
            "model_revision": "a0c709d9fac510f2c807aa3af52872340dc37a4a",
            "translation_degraded": false, "translation_fallback_reason": "",
        });
        assert_eq!(
            validated_meeting_translation(&response(valid.clone()), "id", "en"),
            Some("The meeting starts now.")
        );
        let owned_receipt = response(valid.clone());
        let original = owned_receipt.worker_response_json["translated_text"].as_str().unwrap();
        let admitted = classify_meeting_translation_response(&owned_receipt, "id", "en").unwrap();
        assert_eq!(admitted.as_ptr(), original.trim().as_ptr(), "borrow the receipt allocation");
        assert!(validated_meeting_translation(&owned_receipt, "id", "id").is_none());
        for (key, replacement) in [
            ("ok", json!(false)),
            ("stage", json!("asr")),
            ("translation_contract", json!("unknown")),
            ("complete", json!(false)),
            ("finished_with_eos", json!(false)),
            ("hit_token_ceiling", json!(true)),
            ("hit_token_ceiling", json!(null)),
            ("blocker", json!("translation:output_incomplete")),
            ("source_language", json!("en")),
            ("target_language", json!("id")),
            ("direction_pair", json!("en->id")),
            ("direction_pair", json!(null)),
            ("translated_text", json!("  ")),
            ("translated_text", json!(123)),
            ("device", json!("cpu")),
            ("precision", json!("fp32")),
            ("model_id", json!("other-model")),
            ("model_revision", json!(null)),
            ("translation_degraded", json!(true)),
            ("translation_fallback_reason", json!("torch_cuda_unavailable")),
        ] {
            let mut broken = valid.clone();
            broken[key] = replacement;
            assert!(
                validated_meeting_translation(&response(broken), "id", "en").is_none(),
                "invalid translation field must block delivery: {key}"
            );
        }
        // Both directions are supported, but each requires a consistent
        // source/target pair and a complete, non-capped worker result.
        let mut incoming = valid.clone();
        incoming["source_language"] = json!("en");
        incoming["target_language"] = json!("id");
        incoming["direction_pair"] = json!("en->id");
        incoming["translated_text"] = json!("Rapat dimulai sekarang.");
        assert_eq!(
            validated_meeting_translation(&response(incoming.clone()), "en", "id"),
            Some("Rapat dimulai sekarang.")
        );
        incoming["direction_pair"] = json!("id->en");
        assert!(validated_meeting_translation(&response(incoming), "en", "id").is_none());

        // The envelope's task identity is distinct from the JSON stage.
        let mut wrong_task = response(valid.clone());
        wrong_task.task = "voice_actor_synthesize".to_string();
        assert!(validated_meeting_translation(&wrong_task, "id", "en").is_none());

        let mut failed_transport = response(valid);
        failed_transport.ok = false;
        assert!(validated_meeting_translation(&failed_transport, "id", "en").is_none());
        assert_eq!(classify_meeting_translation_response(&failed_transport, "id", "en"),
            Err("translation:empty_output".into()));
        failed_transport.worker_response_json["blocker"] = json!("translation:token_ceiling");
        assert_eq!(classify_meeting_translation_response(&failed_transport, "id", "en"),
            Err("translation:token_ceiling".into()));
        failed_transport.ok = true;
        assert_eq!(classify_meeting_translation_response(&failed_transport, "id", "en"),
            Err("translation:invalid_meeting_response".into()));
        assert!(validated_meeting_translation(&response(json!({
            "ok": true, "stage": "translate", "complete": true,
            "finished_with_eos": true, "translated_text": "unverified"
        })), "id", "en").is_none());
    }
}

#[cfg(test)]
mod worker_attempt_timing_tests {
    use super::{worker_attempt_observation, MeetingOutboundTiming};
    use crate::commands::helper_bridge::HelperBridgeWorkerResponse;
    use serde_json::json;

    fn response(body: serde_json::Value) -> HelperBridgeWorkerResponse {
        HelperBridgeWorkerResponse {
            ok: true, state: "ready".to_string(), task: "translate".to_string(),
            request_id: "helper-1".to_string(),
            scheduler_priority: "meeting_outbound".to_string(),
            message: String::new(), generation_token: 1,
            runtime_claim: "fixture".to_string(), worker_response_json: body,
        }
    }

    #[test]
    fn complete_retry_wait_beats_last_attempt_value() {
        let r = response(json!({
            "scheduler_wait_ms": 7,
            "worker_attempt_timing": {
                "initial_attempt_ms": 170, "recovery_ms": 420,
                "retry_attempt_ms": 160, "initial_scheduler_wait_ms": 18,
                "retry_scheduler_wait_ms": 7, "scheduler_wait_total_ms": 25
            }
        }));
        let (wait, attempt) = worker_attempt_observation(&r);
        assert_eq!(wait, Some(25));
        assert_eq!(attempt.unwrap().recovery_ms, Some(420));
    }

    #[test]
    fn absent_total_must_not_use_retry_wait_and_legacy_still_works() {
        let r = response(json!({
            "scheduler_wait_ms": 7, "worker_attempt_timing": {
                "initial_attempt_ms": 170, "recovery_ms": 420,
                "retry_attempt_ms": 160, "initial_scheduler_wait_ms": null,
                "retry_scheduler_wait_ms": 7, "scheduler_wait_total_ms": null
            }
        }));
        let (wait, attempt) = worker_attempt_observation(&r);
        assert_eq!(wait, None);
        assert!(attempt.is_some());
        let legacy = response(json!({"scheduler_wait_ms": 7}));
        let (wait, attempt) = worker_attempt_observation(&legacy);
        assert_eq!(wait, Some(7));
        assert!(attempt.is_none());
    }

    #[test]
    fn malformed_attempt_keeps_only_independently_valid_total() {
        let malformed = response(json!({
            "scheduler_wait_ms": 7,
            "worker_attempt_timing": {"initial_attempt_ms": "invalid", "scheduler_wait_total_ms": 25}
        }));
        let (wait, attempt) = worker_attempt_observation(&malformed);
        assert_eq!(wait, Some(25));
        assert!(attempt.is_none());
        let invalid_total = response(json!({
            "scheduler_wait_ms": 7,
            "worker_attempt_timing": {"initial_attempt_ms": 10, "scheduler_wait_total_ms": "invalid"}
        }));
        let (wait, attempt) = worker_attempt_observation(&invalid_total);
        assert_eq!(wait, None);
        assert!(attempt.is_none());
        let zero = response(json!({
            "scheduler_wait_ms": 7,
            "worker_attempt_timing": {"initial_attempt_ms": 10, "scheduler_wait_total_ms": 0}
        }));
        let (wait, attempt) = worker_attempt_observation(&zero);
        assert_eq!(wait, Some(0));
        assert!(attempt.is_some());
    }

    #[test]
    fn legacy_archived_timing_deserializes_without_new_optional_fields() {
        let old = json!({
            "finalized_unix_ms": 1, "first_playback_unix_ms": null,
            "speech_boundary_ms": 0, "finalization_ms": 0,
            "queue_ms": 0, "audio_prepare_ms": 0, "asr_ms": null,
            "translation_ms": null, "translation_tokenization_ms": null,
            "translation_inference_ms": null, "translation_decode_ms": null,
            "translation_tokens_per_second": null, "tts_ms": null,
            "playback_queue_ms": null, "delivery_ms": null,
            "outbound_latency_ms": null, "captured_speech_span_ms": 0,
            "estimated_onset_to_first_audio_ms": null,
            "estimated_end_to_first_audio_ms": null,
            "asr_scheduler_wait_ms": null, "translation_scheduler_wait_ms": null,
            "tts_scheduler_wait_ms": null, "output_stream_build_ms": null,
            "output_stream_start_to_first_audio_ms": null
        });
        let restored: MeetingOutboundTiming = serde_json::from_value(old).unwrap();
        assert!(restored.asr_worker_attempt_timing.is_none());
        assert!(restored.translation_worker_attempt_timing.is_none());
        assert!(restored.tts_worker_attempt_timing.is_none());
    }
}
