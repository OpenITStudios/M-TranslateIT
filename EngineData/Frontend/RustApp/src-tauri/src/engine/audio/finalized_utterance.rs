use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::evidence::finalized_speech_rejected;
#[cfg(test)]
use super::evidence::AudioEvidenceReport;
use super::resample::MonoFft;
use super::pcm::safe_sample;
#[cfg(test)]
use super::pcm::{convert_and_downmix, downmix_f32};
use super::vad::{runtime_vad_profile, RuntimeVadProfile};
#[cfg(test)]
use super::vad::{evaluate_vad_gate, VadGateResult};
use super::{duration_ms, AudioFrame, TARGET_CHANNELS, TARGET_SAMPLE_RATE_HZ};
use crate::engine::runtime_state::runtime_generation_is_authoritative;

// Internal safety bounds only. They are not product speech-boundary policy.
// Never force a speech boundary or truncate speech to satisfy a byte limit.
// Allow only a short, bounded *quiet* suffix to complete natural VAD finalization
// near the limit; that suffix is trimmed from the finalized PCM if necessary. Truly
// uninterrupted speech beyond the limit still fails closed and is counted.
// Pending finalized work is separately bounded and favors recent speech.
const MAX_IN_PROGRESS_UTTERANCE_MS: u32 = 60_000;
const MAX_FINALIZING_QUIET_OVERHANG_MS: u32 = 1_000;
const MAX_PENDING_FINALIZED_UTTERANCES: usize = 2;
const LANE_YOU: &str = "you";
const LANE_INCOMING: &str = "incoming";

#[path = "speech_ingress.rs"]
mod speech_ingress;
use speech_ingress::SpeechIngress;
use super::silero::SpeechWindows;

static OVERFLOW_DROPPED_UTTERANCES: AtomicU64 = AtomicU64::new(0);
static EVICTED_PENDING_UTTERANCES: AtomicU64 = AtomicU64::new(0);

// Silent-loss observability for bounded producer drops. These counters only make
// already-existing fail-closed discards visible through the outbound status payload;
// they do not change any drop/keep decision.
pub fn overflow_dropped_utterance_count() -> u64 {
    OVERFLOW_DROPPED_UTTERANCES.load(Ordering::Relaxed)
}

pub fn evicted_pending_utterance_count() -> u64 {
    EVICTED_PENDING_UTTERANCES.load(Ordering::Relaxed)
}

pub fn reset_finalized_drop_counters() {
    OVERFLOW_DROPPED_UTTERANCES.store(0, Ordering::Relaxed);
    EVICTED_PENDING_UTTERANCES.store(0, Ordering::Relaxed);
}

/// (You observations, You max wait µs, incoming observations, incoming max wait µs).
/// Measures only callback-side mutex admission, NOT full audio QoS.
pub fn finalized_callback_lock_metrics() -> (u64, u64, u64, u64) {
    let you = outbound_sync();
    let incoming = incoming_sync();
    (
        you.callback_lock_observations.load(Ordering::Relaxed),
        you.callback_lock_wait_max_ns.load(Ordering::Relaxed) / 1_000,
        incoming.callback_lock_observations.load(Ordering::Relaxed),
        incoming.callback_lock_wait_max_ns.load(Ordering::Relaxed) / 1_000,
    )
}

fn current_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn elapsed_millis(start: Instant, end: Instant) -> u64 {
    end.checked_duration_since(start)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

// Clock of accepted mono samples at the canonical VAD producer, NOT
// device/OS timestamps. Frames dropped upstream cannot be recovered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinalizedCaptureProvenance {
    pub audio_epoch: u64,
    pub input_rate_hz: u32,
    pub input_start_sample: u64,
    pub input_end_sample: u64, // exclusive; includes pre-roll and trailing silence
    pub asr_sample_count: u64, // actual 16-kHz frame admitted to native ASR
}

#[derive(Debug, Clone)]
pub struct FinalizedMeetingUtterance {
    pub session_id: String,
    pub sequence: u64,
    pub lane: String,
    pub generation: Option<u64>,
    pub utterance_id: u64,
    pub finalized_at: Instant,
    pub enqueued_at: Instant,
    pub finalized_unix_ms: u128,
    pub speech_boundary_ms: u64,
    pub speech_duration_ms: u64,
    pub finalization_ms: u64,
    pub capture_provenance: Option<FinalizedCaptureProvenance>,
    pub frame: AudioFrame,
}

// Pure native PCM admission. No filename, report allocation or file I/O.
pub(crate) fn finalized_asr_frame_rejection(utterance: &FinalizedMeetingUtterance) -> Option<&'static str> {
    if !matches!((utterance.lane.as_str(), utterance.generation),
        ("you", Some(1..)) | ("incoming", None)) {
        return Some("asr:finalized_lane_mismatch");
    }
    if utterance.session_id.is_empty() || utterance.sequence == 0 || utterance.utterance_id == 0 {
        return Some("asr:finalized_event_identity_invalid");
    }
    let frame = &utterance.frame;
    if frame.sample_rate_hz != TARGET_SAMPLE_RATE_HZ || frame.channels != TARGET_CHANNELS {
        return Some("asr:finalized_frame_not_target_format");
    }
    if frame.samples.is_empty() || frame.samples.len() > TARGET_SAMPLE_RATE_HZ as usize * 60 {
        return Some("asr:finalized_sample_count_out_of_range");
    }
    if frame.samples.len() < TARGET_SAMPLE_RATE_HZ as usize * 300 / 1_000 {
        return Some("asr:finalized_segment_too_short");
    }
    None
}

struct FinalizedProducerState {
    session_id: String,
    generation: Option<u64>,
    lane: &'static str,
    sample_rate_hz: u32,
    resampler: Option<MonoFft>,
    capture_epoch: u64,
    input_sample_cursor: u64,
    current_input_start: Option<u64>,
    capture_error_signal: Option<Arc<AtomicU64>>,
    observed_error_epoch: u64,
    profile: RuntimeVadProfile,
    pre_roll: VecDeque<f32>,
    in_utterance: bool,
    current_samples: Vec<f32>,
    speech_samples: usize,
    trailing_silence_samples: usize,
    overflowed: bool,
    next_utterance_id: u64,
    pending: VecDeque<FinalizedMeetingUtterance>,
}

struct FinalizedProducerSync {
    // Callbacks and status share read access; only lifecycle mutates the CPU lease.
    ingress: RwLock<Option<SpeechIngress>>,
    transport_loss: AtomicU64,
    state: Mutex<Option<FinalizedProducerState>>,
    ready: Condvar,
    // Aggregate observation only, never microphone or meeting text.
    callback_lock_observations: AtomicU64,
    callback_lock_wait_max_ns: AtomicU64,
}

#[derive(Debug)]
struct MeetingSequenceState {
    session_id: String,
    next_sequence: u64,
}

static FINALIZED_OUTBOUND_PRODUCER: OnceLock<FinalizedProducerSync> = OnceLock::new();
static FINALIZED_INCOMING_PRODUCER: OnceLock<FinalizedProducerSync> = OnceLock::new();
static FINALIZED_MEETING_SEQUENCE: OnceLock<Mutex<Option<MeetingSequenceState>>> = OnceLock::new();

fn outbound_sync() -> &'static FinalizedProducerSync {
    FINALIZED_OUTBOUND_PRODUCER.get_or_init(|| FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(None),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    })
}

fn incoming_sync() -> &'static FinalizedProducerSync {
    FINALIZED_INCOMING_PRODUCER.get_or_init(|| FinalizedProducerSync {
        ingress: RwLock::new(None),
        transport_loss: AtomicU64::new(0),
        state: Mutex::new(None),
        ready: Condvar::new(),
        callback_lock_observations: AtomicU64::new(0),
        callback_lock_wait_max_ns: AtomicU64::new(0),
    })
}

fn sequence_store() -> &'static Mutex<Option<MeetingSequenceState>> {
    FINALIZED_MEETING_SEQUENCE.get_or_init(|| Mutex::new(None))
}

pub fn reset_finalized_meeting_sequence(session_id: &str) {
    let session_id = session_id.trim();
    if session_id.is_empty() {
        clear_finalized_meeting_sequence();
        return;
    }
    if let Ok(mut guard) = sequence_store().lock() {
        *guard = Some(MeetingSequenceState {
            session_id: session_id.to_string(),
            next_sequence: 1,
        });
    }
}

pub fn clear_finalized_meeting_sequence() {
    if let Ok(mut guard) = sequence_store().lock() {
        *guard = None;
    }
}

// Stop must clear only the sequence still owned by its original Meeting.
// A busy/poisoned store cannot be treated as a successful release.
pub fn clear_finalized_meeting_sequence_for_session(session_id: &str) -> bool {
    if session_id.is_empty() {
        return false;
    }
    let Ok(mut guard) = sequence_store().try_lock() else { return false };
    if guard.as_ref().is_some_and(|sequence| sequence.session_id != session_id) {
        return false;
    }
    *guard = None;
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedOrphanProducerOwners {
    // Best available original Meeting ID, derived from the existing sequence
    // and producer stores. Never a new persistent identity or cleanup ledger.
    pub session_id: Option<String>,
    pub outbound_generation: Option<u64>,
    pub incoming_owned: bool,
}

// Read the same two native owners used by the CPU lease cleanup. State may
// already be None after a timed-out Stop while a SpeechIngress still owns its
// original session and thread. Obtain ingress before state, matching the
// original stop lock order. Any contention or mismatched identities is UNKNOWN.
fn producer_owner_identity(
    sync: &FinalizedProducerSync,
    lane: &'static str,
) -> Result<Option<(String, Option<u64>)>, String> {
    let ingress = sync.ingress.try_read().map_err(|_| "silero:ingress_owner_busy")?;
    let state = sync.state.try_lock().map_err(|_| "silero:producer_owner_busy")?;
    let from_state = state.as_ref().map(|owner| (
        owner.session_id.as_str(), owner.generation, owner.lane,
    ));
    let from_cpu = ingress.as_ref().map(|owner| (
        owner.session.as_str(), owner.generation, owner.lane,
    ));
    if from_state.is_some() && from_cpu.is_some() && from_state != from_cpu {
        return Err("silero:producer_cpu_owner_mismatch".to_string());
    }
    let Some((session_id, generation, observed_lane)) = from_state.or(from_cpu) else {
        return Ok(None);
    };
    if session_id.is_empty() || observed_lane != lane
        || (lane == LANE_YOU && generation.is_none_or(|value| value == 0))
        || (lane == LANE_INCOMING && generation.is_some())
    {
        return Err("silero:producer_owner_invalid".to_string());
    }
    Ok(Some((session_id.to_string(), generation)))
}

pub fn finalized_orphan_producer_owners() -> Result<FinalizedOrphanProducerOwners, String> {
    let outbound = producer_owner_identity(outbound_sync(), LANE_YOU)?;
    let incoming = producer_owner_identity(incoming_sync(), LANE_INCOMING)?;
    let sequence_id = sequence_store().try_lock()
        .map_err(|_| "silero:sequence_owner_busy")?
        .as_ref().map(|owner| owner.session_id.clone());
    let mut session_id = sequence_id;
    for owner in [
        outbound.as_ref().map(|value| &value.0),
        incoming.as_ref().map(|value| &value.0),
    ] {
        if let Some(candidate) = owner {
            if session_id.as_deref().is_some_and(|current| current != candidate.as_str()) {
                return Err("silero:orphan_session_owner_mismatch".to_string());
            }
            session_id = Some((*candidate).clone());
        }
    }
    Ok(FinalizedOrphanProducerOwners {
        session_id,
        outbound_generation: outbound.as_ref().and_then(|value| value.1),
        incoming_owned: incoming.is_some(),
    })
}

// Status/Close never waits on the CPU ingestion or producer mutex. A present
// sequence itself retains a Meeting session identity until its WAV cleanup is
// confirmed. Any unavailable owner is not a clean idle signal.
pub fn inactive_finalized_meeting_producers_may_need_stop() -> bool {
    finalized_orphan_producer_owners()
        .map(|owners| owners.session_id.is_some())
        .unwrap_or(true)
}


fn allocate_meeting_sequence(session_id: &str) -> Option<u64> {
    let mut guard = sequence_store().lock().ok()?;
    let state = guard.as_mut()?;
    if state.session_id != session_id {
        return None;
    }
    let sequence = state.next_sequence;
    state.next_sequence = state.next_sequence.saturating_add(1);
    Some(sequence)
}

#[cfg(test)]
pub fn reset_finalized_outbound_utterance_producer(
    session_id: &str,
    generation: u64,
    sample_rate_hz: u32,
) {
    reset_producer(
        outbound_sync(),
        session_id,
        Some(generation),
        LANE_YOU,
        sample_rate_hz,
    ).expect("fixture producer");
}

pub fn clear_finalized_outbound_utterance_producer() -> bool {
    clear_producer(outbound_sync())
}

// Only stop the producer still owned by the requested Meeting generation.
// Returning false means cleanup could not be verified (e.g., poisoned mutex).
pub fn clear_finalized_outbound_utterance_producer_for_generation(generation: u64) -> bool {
    if generation == 0 {
        return false;
    }
    clear_producer_if(outbound_sync(), |_, owner_generation, lane| {
        owner_generation == Some(generation) && lane == LANE_YOU
    })
}

#[cfg(test)]
pub fn reset_finalized_incoming_utterance_producer(session_id: &str, sample_rate_hz: u32) {
    reset_producer(
        incoming_sync(),
        session_id,
        None,
        LANE_INCOMING,
        sample_rate_hz,
    ).expect("fixture producer");
}

pub fn clear_finalized_incoming_utterance_producer() -> bool {
    clear_producer(incoming_sync())
}

// A delayed Stop from a previous Meeting cannot clear a newer incoming lane.
pub fn clear_finalized_incoming_utterance_producer_for_session(session_id: &str) -> bool {
    if session_id.is_empty() {
        return false;
    }
    clear_producer_if(incoming_sync(), |owner_session, generation, lane| {
        owner_session == session_id && lane == LANE_INCOMING && generation.is_none()
    })
}

// Reset the same producer on each outbound source change.
pub fn reset_finalized_outbound_speech_boundary(
    session_id: &str,
    generation: u64,
) -> Option<u64> {
    if !runtime_generation_is_authoritative(generation) {
        return None;
    }
    let sync = outbound_sync();
    // Serialize the reset against callback admission, not against native
    // inference. Callbacks use try_read and never wait for this writer.
    let _ingress = sync.ingress.write().ok()?;
    let mut guard = sync.state.lock().ok()?;
    let state = guard.as_mut()?;
    if state.session_id != session_id
        || state.lane != LANE_YOU
        || state.generation != Some(generation)
    {
        return None;
    }
    state.capture_epoch = state.capture_epoch.saturating_add(1);
    state.input_sample_cursor = 0;
    reset_current_utterance(state);
    state.pre_roll.clear();
    state.pending.clear();
    sync.ready.notify_all();
    Some(state.capture_epoch)
}

// The canonical incoming VAD producer may outlive a replay consumer or a
// suppression guard from a previous Meeting. A delayed reset MUST NOT erase
// the speech boundary or accepted-sample clock of a new session.
pub fn reset_finalized_incoming_speech_boundary(session_id: &str) -> Result<Option<u64>, &'static str> {
    let sync = incoming_sync();
    let ingress = sync.ingress.write().map_err(|_| "silero:ingress_poisoned")?;
    let mut guard = sync.state.lock().map_err(|_| "silero:producer_poisoned")?;
    let Some(state) = guard.as_mut() else {
        // Optional capture may not have started yet. A retained CPU owner is not absence.
        return if ingress.is_none() { Ok(None) } else { Err("silero:incoming_boundary_unverified") };
    };
    if state.session_id != session_id || state.lane != LANE_INCOMING
        || ingress.as_ref().is_some_and(|cpu| cpu.session != session_id || cpu.lane != LANE_INCOMING)
    {
        return Err("silero:incoming_boundary_owner_mismatch");
    }
    state.capture_epoch = state.capture_epoch.saturating_add(1);
    state.input_sample_cursor = 0;
    reset_current_utterance(state);
    state.pending.clear();
    sync.ready.notify_all();
    Ok(Some(state.capture_epoch))
}

// Bind a per-stream CPAL error epoch BEFORE stream.play. Stale stream signals
// cannot reset the producer belonging to a newer session or generation.
fn bind_capture_error_signal(
    sync: &FinalizedProducerSync,
    session_id: &str,
    generation: Option<u64>,
    lane: &str,
    signal: Arc<AtomicU64>,
) -> bool {
    let Ok(mut guard) = sync.state.lock() else { return false };
    let Some(state) = guard.as_mut() else { return false };
    if state.session_id != session_id || state.generation != generation || state.lane != lane {
        return false;
    }
    state.observed_error_epoch = signal.load(Ordering::Acquire);
    state.capture_error_signal = Some(signal);
    true
}

pub fn bind_finalized_outbound_capture_errors(
    session_id: &str, generation: u64, signal: Arc<AtomicU64>,
) -> bool {
    runtime_generation_is_authoritative(generation)
        && bind_capture_error_signal(outbound_sync(), session_id, Some(generation), LANE_YOU, signal)
}

pub fn bind_finalized_incoming_capture_errors(
    session_id: &str, signal: Arc<AtomicU64>,
) -> bool {
    bind_capture_error_signal(incoming_sync(), session_id, None, LANE_INCOMING, signal)
}

// Invoked under the ALREADY-existing VAD producer mutex, never from the
// CPAL error callback. A detected error means unknown PCM loss, not a known
// number of missing samples.
fn apply_capture_discontinuity(state: &mut FinalizedProducerState) -> bool {
    let Some(signal) = state.capture_error_signal.as_ref() else { return false };
    let current = signal.load(Ordering::Acquire);
    if current == state.observed_error_epoch { return false; }
    state.observed_error_epoch = current;
    state.capture_epoch = state.capture_epoch.saturating_add(1);
    state.input_sample_cursor = 0;
    reset_current_utterance(state);
    true
}

fn reset_producer(
    sync: &FinalizedProducerSync,
    session_id: &str,
    generation: Option<u64>,
    lane: &'static str,
    sample_rate_hz: u32,
) -> Result<(), String> {
    let session_id = session_id.trim();
    if sample_rate_hz == 0 || session_id.is_empty() {
        clear_producer(sync);
        return Err("asr:invalid_producer_input".to_string());
    }
    let resampler = finalized_resampler(sample_rate_hz)?;

    let profile = runtime_vad_profile();
    let pre_roll_capacity = samples_for_duration(sample_rate_hz, profile.pre_roll_audio_ms);
    let initial_utterance_ms = profile
        .target_chunk_min_ms
        .max(profile.minimum_speech_duration_ms)
        .saturating_add(profile.pre_roll_audio_ms);
    let initial_utterance_capacity = samples_for_duration(sample_rate_hz, initial_utterance_ms);

    sync.callback_lock_observations.store(0, Ordering::Relaxed);
    sync.transport_loss.store(0, Ordering::Release);
    sync.callback_lock_wait_max_ns.store(0, Ordering::Relaxed);
    let mut guard = sync.state.lock().map_err(|_| "silero:producer_poisoned".to_string())?;
    *guard = Some(FinalizedProducerState {
            session_id: session_id.to_string(),
            generation,
            lane,
            sample_rate_hz,
            resampler,
            capture_epoch: 1,
            input_sample_cursor: 0,
            current_input_start: None,
            capture_error_signal: None,
            observed_error_epoch: 0,
            profile,
            // Reserve normal working capacity before the audio callback starts so
            // ordinary speech does not repeatedly grow these buffers in realtime.
            pre_roll: VecDeque::with_capacity(pre_roll_capacity),
            in_utterance: false,
            current_samples: Vec::with_capacity(initial_utterance_capacity),
            speech_samples: 0,
            trailing_silence_samples: 0,
            overflowed: false,
            next_utterance_id: 1,
            pending: VecDeque::new(),
        });
    sync.ready.notify_all();
    Ok(())
}

fn clear_producer(sync: &FinalizedProducerSync) -> bool {
    clear_producer_if(sync, |_, _, _| true)
}

// The owner check and mutation must use the SAME producer lock. An identity
// precheck followed by unconditional clear would race a newer producer reset.
fn clear_producer_if(
    sync: &FinalizedProducerSync,
    belongs_to_request: impl FnOnce(&str, Option<u64>, &str) -> bool,
) -> bool {
    let Ok(mut ingress) = sync.ingress.write() else { return false };
    let Ok(mut guard) = sync.state.lock() else { return false };
    let matches = if let Some(state) = guard.as_ref() {
        belongs_to_request(&state.session_id, state.generation, state.lane)
    } else if let Some(cpu) = ingress.as_ref() {
        belongs_to_request(&cpu.session, cpu.generation, cpu.lane)
    } else { return true };
    if !matches { return true; }
    *guard = None;
    sync.ready.notify_all();
    drop(guard);
    if let Some(cpu) = ingress.as_mut() { if !cpu.stop() { return false; } }
    *ingress = None;
    true
}

// Start validation runs before clearing the previous CPU lease or taking the
// ingress write lock. reset_producer clears invalid inputs; invoking that
// cleanup while holding ingress.write would deadlock. Pass one normalized
// session identity to both producer state and the Silero CPU worker.
fn validated_silero_start_session(
    session: &str, generation: Option<u64>, rate: u32,
) -> Result<&str, &'static str> {
    let session = session.trim();
    if session.is_empty() || generation == Some(0) {
        return Err("silero:invalid_session_generation_or_rate");
    }
    // The canonical window constructor owns the full supported-rate contract.
    // Reject an unsupported nonzero rate before clearing an active producer;
    // otherwise a failed new Start would stop the previous Meeting's CPU lease.
    let _ = SpeechWindows::new(rate)
        .map_err(|_| "silero:invalid_session_generation_or_rate")?;
    Ok(session)
}

fn start_silero(sync: &'static FinalizedProducerSync, session: &str,
    generation: Option<u64>, lane: &'static str, rate: u32) -> Result<(), String> {
    let session = validated_silero_start_session(session, generation, rate)
        .map_err(str::to_string)?;
    if !clear_producer(sync) { return Err("silero:cleanup_pending".to_string()); }
    let mut ingress = sync.ingress.write().map_err(|_| "silero:ingress_poisoned")?;
    reset_producer(sync, session, generation, lane, rate)?;
    match SpeechIngress::start(sync, session, generation, lane, rate) {
        Ok(cpu) => { *ingress = Some(cpu); Ok(()) }
        Err(error) => {
            if let Ok(mut state) = sync.state.lock() { *state = None; sync.ready.notify_all(); }
            Err(error)
        }
    }
}

pub fn start_finalized_outbound_silero(session: &str, generation: u64, rate: u32) -> Result<(), String> {
    start_silero(outbound_sync(), session, Some(generation), LANE_YOU, rate)
}

pub fn start_finalized_incoming_silero(session: &str, rate: u32) -> Result<(), String> {
    start_silero(incoming_sync(), session, None, LANE_INCOMING, rate)
}

pub(crate) fn finalized_outbound_owner_healthy(session_id: &str, generation: u64) -> Option<bool> {
    let guard = match outbound_sync().ingress.try_read() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return None,
        Err(std::sync::TryLockError::Poisoned(_)) => return Some(false),
    };
    Some(guard.as_ref().is_some_and(|owner| owner.session == session_id
        && owner.generation == Some(generation) && owner.running()))
}

pub fn finalized_speech_fault(incoming: bool) -> Option<String> {
    let sync = if incoming { incoming_sync() } else { outbound_sync() };
    match sync.ingress.read() {
        Ok(ingress) => ingress.as_ref().and_then(SpeechIngress::fault),
        Err(_) => Some("silero:ingress_poisoned".to_string()),
    }
}

pub fn finalized_pcm_drop_count(incoming: bool) -> u64 {
    let sync = if incoming { incoming_sync() } else { outbound_sync() };
    sync.transport_loss.load(Ordering::Acquire).saturating_add(
        sync.ingress.read().ok().and_then(|i| i.as_ref().map(SpeechIngress::dropped_callbacks)).unwrap_or(0))
}

#[derive(Debug, serde::Serialize)]
pub struct FinalizedPcmDropBreakdown {
    pub ingress_rejected_callbacks: u64,
    pub handoff: Option<super::pcm_handoff::PcmDropCounts>,
}

// Explicit diagnostic snapshot only; independent atomics are not a transactional total.
pub fn finalized_pcm_drop_breakdown(incoming: bool) -> FinalizedPcmDropBreakdown {
    let sync = if incoming { incoming_sync() } else { outbound_sync() };
    pcm_drop_breakdown(sync)
}

fn pcm_drop_breakdown(sync: &FinalizedProducerSync) -> FinalizedPcmDropBreakdown {
    FinalizedPcmDropBreakdown {
        ingress_rejected_callbacks: sync.transport_loss.load(Ordering::Acquire),
        handoff: sync.ingress.read().ok()
            .and_then(|ingress| ingress.as_ref().map(SpeechIngress::drop_counts)),
    }
}

#[cfg(test)]
pub(super) fn enqueue_silero_fixture(samples: &[f32]) {
    let guard = incoming_sync().ingress.read().unwrap();
    let cpu = guard.as_ref().expect("offline fixture must start canonical Silero");
    cpu.push_offline(samples);
    cpu.wait_processed();
}

#[cfg(test)]
pub(super) fn wait_silero_fixture() -> Vec<serde_json::Value> {
    let guard = incoming_sync().ingress.read().unwrap();
    let cpu = guard.as_ref().expect("fixture must start canonical Silero");
    cpu.wait_processed();
    cpu.observations()
}

#[cfg(test)]
pub(super) fn verify_silero_fixture_lifecycle(pcm: &[f32]) {
    use std::thread;
    let session = "silero-lifecycle";
    reset_finalized_meeting_sequence(session);
    start_finalized_incoming_silero(session, 16_000).unwrap();
    for chunk in pcm[..pcm.len() / 2].chunks(3_200) {
        enqueue_silero_fixture(chunk);
    }
    let reset = reset_finalized_incoming_speech_boundary(session).unwrap().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while incoming_sync().state.lock().unwrap().as_ref().unwrap().capture_epoch <= reset {
        assert!(Instant::now() < deadline, "CPU must acknowledge the source discontinuity");
        thread::sleep(Duration::from_millis(1));
    }
    assert!(clear_finalized_incoming_utterance_producer_for_session("stale-session"));
    for chunk in pcm.chunks(3_200) {
        enqueue_silero_fixture(chunk);
    }
    for _ in 0..5 {
        enqueue_silero_fixture(&vec![0.0; 3_200]);
    }
    let utterance = try_take_finalized_incoming_utterance(session).expect("speech after reset survives stale Stop");
    assert!(utterance.capture_provenance.unwrap().audio_epoch > reset);
    assert!(try_take_finalized_incoming_utterance(session).is_none());
    assert!(clear_finalized_incoming_utterance_producer_for_session(session));
    assert!(incoming_sync().ingress.read().unwrap().is_none(), "CPU worker joined before releasing its lease");
    observe_finalized_incoming_mono_f32_samples(pcm, 16_000);
    assert!(try_take_finalized_incoming_utterance(session).is_none());
    start_finalized_incoming_silero(session, 16_000).unwrap();
    observe_finalized_incoming_mono_f32_samples(&[0.0; 512], 48_000);
    let deadline = Instant::now() + Duration::from_secs(5);
    while incoming_sync().state.lock().unwrap().is_some() {
        assert!(Instant::now() < deadline, "format failure must wake the finalizer consumer");
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(finalized_speech_fault(true).as_deref(), Some("silero:capture_rate_changed"));
    assert!(clear_finalized_incoming_utterance_producer());
    speech_ingress::verify_status_contention_fixture(pcm);
    clear_finalized_meeting_sequence();
}

#[cfg(test)]
pub fn observe_finalized_outbound_f32_samples(
    samples: &[f32],
    sample_rate_hz: u32,
    source_channels: u16,
) {
    observe_f32(outbound_sync(), samples, sample_rate_hz, source_channels);
}

pub fn observe_finalized_outbound_mono_f32_samples(
    samples: &[f32], sample_rate_hz: u32, generation: u64, source_epoch: u64,
) {
    observe_finalized_mono_samples(outbound_sync(), samples, sample_rate_hz, Some((generation, source_epoch)), None);
}

#[cfg(test)]
pub fn observe_finalized_incoming_f32_samples(
    samples: &[f32],
    sample_rate_hz: u32,
    source_channels: u16,
) {
    observe_f32(incoming_sync(), samples, sample_rate_hz, source_channels);
}

#[cfg(test)]
pub fn observe_finalized_incoming_mono_f32_samples(samples: &[f32], sample_rate_hz: u32) {
    observe_finalized_mono_samples(incoming_sync(), samples, sample_rate_hz, None, None);
}

pub fn observe_scoped_incoming_mono_f32_samples(
    samples: &[f32], sample_rate_hz: u32, session_id: &str,
    suppression: &AtomicU64, epoch: u64,
) {
    observe_finalized_mono_samples(incoming_sync(), samples, sample_rate_hz, None,
        Some((session_id, suppression, epoch)));
}

#[cfg(test)]
fn observe_f32(
    sync: &FinalizedProducerSync,
    samples: &[f32],
    sample_rate_hz: u32,
    source_channels: u16,
) {
    if source_channels <= 1 {
        observe_finalized_mono_samples(sync, samples, sample_rate_hz, None, None);
        return;
    }
    let mono = downmix_f32(samples, source_channels);
    observe_finalized_mono_samples(sync, &mono, sample_rate_hz, None, None);
}

fn observe_finalized_mono_samples(
    sync: &FinalizedProducerSync,
    samples: &[f32],
    sample_rate_hz: u32,
    translated_scope: Option<(u64, u64)>,
    incoming_scope: Option<(&str, &AtomicU64, u64)>,
) {
    let started = Instant::now();
    let locked = sync.ingress.try_read();
    sync.callback_lock_observations.fetch_add(1, Ordering::Relaxed);
    sync.callback_lock_wait_max_ns.fetch_max(started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64, Ordering::Relaxed);
    match locked {
        Ok(ingress) => {
            // Validate the captured epoch under the same ingress lock used by
            // boundary reset. A delayed callback cannot adopt a newer source.
            if let Some((generation, source_epoch)) = translated_scope {
                if !crate::engine::runtime_state::runtime_generation_matches_epoch(generation)
                    || !super::original_voice_pcm::translated_epoch_matches(generation, source_epoch)
                    || ingress.as_ref().is_some_and(|cpu| cpu.generation != Some(generation))
                { return; }
            }
            if let Some((session_id, suppression, epoch)) = incoming_scope {
                if epoch & 1 != 0 || suppression.load(Ordering::Acquire) != epoch
                    || !ingress.as_ref().is_some_and(|cpu| cpu.session == session_id && cpu.lane == LANE_INCOMING)
                { return; }
            }
            if let Some(cpu) = ingress.as_ref() { cpu.push(samples, sample_rate_hz); return; }
            // Explicit source-unit fixtures only; production has no fallback.
            #[cfg(test)]
            observe_energy_fixture(sync, samples, sample_rate_hz);
        }
        Err(_) => { sync.transport_loss.fetch_add(1, Ordering::Release); }
    }
}

#[cfg(test)]
fn observe_energy_fixture(sync: &FinalizedProducerSync, samples: &[f32], sample_rate_hz: u32) {
    if samples.is_empty() || sample_rate_hz == 0 {
        return;
    }

    let lock_started = Instant::now();
    let locked = sync.state.lock();
    let wait_ns = lock_started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
    sync.callback_lock_observations.fetch_add(1, Ordering::Relaxed);
    sync.callback_lock_wait_max_ns.fetch_max(wait_ns, Ordering::Relaxed);
    let Ok(mut guard) = locked else {
        return;
    };

    let Some(state) = guard.as_ref() else {
        return;
    };
    if state
        .generation
        .map(|generation| !runtime_generation_is_authoritative(generation))
        .unwrap_or(false)
    {
        *guard = None;
        sync.ready.notify_all();
        return;
    }

    let Some(state) = guard.as_mut() else {
        return;
    };
    let _ = apply_capture_discontinuity(state);
    if state.sample_rate_hz != sample_rate_hz {
        state.resampler = finalized_resampler(sample_rate_hz).expect("fixture resampler");
        state.sample_rate_hz = sample_rate_hz;
        state.capture_epoch = state.capture_epoch.saturating_add(1);
        state.input_sample_cursor = 0;
        state.pre_roll.clear();
        reset_current_utterance(state);
    }
    let Some(next_cursor) = state.input_sample_cursor.checked_add(samples.len() as u64) else {
        state.capture_epoch = state.capture_epoch.saturating_add(1);
        state.input_sample_cursor = 0;
        reset_current_utterance(state);
        return;
    };
    // Advance before finalization; this callback block is fully accepted by
    // the existing mono VAD owner, with no extra callback allocation.
    state.input_sample_cursor = next_cursor;

    // AudioEvidenceReport sanitizes while reading, and ingest_observation sanitizes
    // only samples that must be retained. Avoid constructing a second safe_samples
    // Vec for every callback chunk.
    let evidence = AudioEvidenceReport::from_samples(samples);
    let gate = evaluate_vad_gate(evidence.clone(), &state.profile.gate);
    let queued = ingest_observation(state, samples, &evidence, &gate).expect("fixture finalization");
    // Handle an error callback racing with the same VAD observation. Never
    // publish an uncertain just-finalized phrase as continuous speech.
    if apply_capture_discontinuity(state) {
        if queued { let _ = state.pending.pop_back(); }
        return;
    }
    if queued { sync.ready.notify_one(); }
}

pub fn wait_take_finalized_outbound_utterance(
    generation: u64,
) -> Option<(FinalizedMeetingUtterance, u64)> {
    let sync = outbound_sync();
    let mut guard = sync.state.lock().ok()?;

    loop {
        // A stale consumer must never clear producer state owned by a newer
        // generation. Confirm ownership first; only the matching producer may be
        // discarded after its own runtime authority has been revoked.
        if guard.as_ref().and_then(|state| state.generation) != Some(generation) {
            return None;
        }
        if !runtime_generation_is_authoritative(generation) {
            *guard = None;
            sync.ready.notify_all();
            return None;
        }

        let state = guard.as_mut()?;
        if !state.pending.is_empty() {
            // Bind the translated source while holding the same producer lock
            // used by source/mute boundary reset. Never grant a dequeued turn
            // a fresh epoch later in the inference consumer.
            let source_epoch = super::original_voice_pcm::translated_epoch(generation);
            if let Some(utterance) = state.pending.pop_front() {
                if let Some(source_epoch) = source_epoch {
                    return Some((utterance, source_epoch));
                }
                // Muted, Original or unregistered: discard, not a new turn.
                continue;
            }
        }

        guard = sync.ready.wait(guard).ok()?;
    }
}

// Outbound admission owns the readiness predicate. Notify under the existing
// producer mutex so completion cannot be lost between predicate and wait.
pub(crate) fn wake_incoming_consumer() {
    if let Some(sync) = FINALIZED_INCOMING_PRODUCER.get() {
        if let Ok(_guard) = sync.state.lock() {
            sync.ready.notify_all();
        }
    }
}

#[derive(Debug)]
pub enum IncomingWork {
    Utterance(FinalizedMeetingUtterance),
    DeferredReady,
    Stopped,
}

// The deferred predicate must be atomic-only; never acquire the helper,
// deferred queue, or runtime-state lock under the audio producer mutex.
pub fn wait_for_incoming_work(
    session_id: &str, deferred_budget: Option<Duration>,
    deferred_ready: impl Fn() -> bool,
) -> IncomingWork {
    wait_for_incoming_work_sync(incoming_sync(), session_id, deferred_budget, deferred_ready)
}

fn wait_for_incoming_work_sync(
    sync: &FinalizedProducerSync, session_id: &str,
    deferred_budget: Option<Duration>, deferred_ready: impl Fn() -> bool,
) -> IncomingWork {
    let started = Instant::now();
    let Ok(mut guard) = sync.state.lock() else { return IncomingWork::Stopped; };
    loop {
        let Some(state) = guard.as_mut() else { return IncomingWork::Stopped; };
        if state.session_id != session_id || state.lane != LANE_INCOMING {
            return IncomingWork::Stopped;
        }
        if let Some(budget) = deferred_budget {
            // The existing age limit is an expiration deadline, not
            // a periodic inference retry. Check before consuming new audio.
            if deferred_ready() || started.elapsed() >= budget {
                return IncomingWork::DeferredReady;
            }
        }
        if let Some(utterance) = state.pending.pop_front() {
            return IncomingWork::Utterance(utterance);
        }
        guard = match deferred_budget {
            Some(budget) => match sync.ready.wait_timeout(guard, budget.saturating_sub(started.elapsed())) {
                Ok((guard, _)) => guard,
                Err(_) => return IncomingWork::Stopped,
            },
            None => match sync.ready.wait(guard) {
                Ok(guard) => guard,
                Err(_) => return IncomingWork::Stopped,
            },
        };
    }
}

pub fn try_take_finalized_incoming_utterance(
    session_id: &str,
) -> Option<FinalizedMeetingUtterance> {
    let sync = incoming_sync();
    let mut guard = sync.state.lock().ok()?;
    let state = guard.as_mut()?;
    if state.session_id != session_id || state.lane != LANE_INCOMING {
        return None;
    }
    state.pending.pop_front()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpeechWindow {
    Speech,
    Silence,
    Uncertain,
}

impl SpeechWindow {
    fn from_silero(probability: f32, in_utterance: bool, clipping: bool) -> Self {
        if clipping { Self::Uncertain }
        else if probability >= if in_utterance { 0.35 } else { 0.5 } { Self::Speech }
        else { Self::Silence }
    }
}

// Preserve energy-classified mechanical fixtures; no production fallback.
#[cfg(test)]
fn ingest_observation(
    state: &mut FinalizedProducerState,
    samples: &[f32],
    evidence: &AudioEvidenceReport,
    gate: &VadGateResult,
) -> Result<bool, String> {
    let speech_like = gate.accepted;
    let silence_like = gate.reason == "silero_silence" || (!speech_like
        && gate.reason != "rejected_clipping"
        && matches!(evidence.reason.as_str(),
            "rejected_silence" | "rejected_low_energy" | "rejected_low_snr"));
    let observation = if speech_like { SpeechWindow::Speech }
        else if silence_like { SpeechWindow::Silence }
        else { SpeechWindow::Uncertain };
    ingest_speech_window(state, samples, observation, evidence.rms, evidence.peak)
}

fn ingest_speech_window(
    state: &mut FinalizedProducerState,
    samples: &[f32],
    observation: SpeechWindow,
    rms: f32,
    peak: f32,
) -> Result<bool, String> {
    let speech_like = observation == SpeechWindow::Speech;
    let silence_like = observation == SpeechWindow::Silence;
    if !state.in_utterance {
        if speech_like {
            state.in_utterance = true;
            state.current_input_start = state.input_sample_cursor
                .checked_sub(samples.len() as u64)
                .and_then(|start| start.checked_sub(state.pre_roll.len() as u64));
            state
                .current_samples
                .reserve(state.pre_roll.len() + samples.len());
            state.current_samples.extend(state.pre_roll.drain(..));
            extend_safe_samples(&mut state.current_samples, samples);
            state.speech_samples = samples.len();
            state.trailing_silence_samples = 0;
            state.overflowed = false;
        } else {
            append_pre_roll(state, samples);
        }
        return Ok(false);
    }

    if !state.overflowed {
        let max_samples = samples_for_duration(
            state.sample_rate_hz, MAX_IN_PROGRESS_UTTERANCE_MS,
        );
        let next_len = state.current_samples.len().saturating_add(samples.len());
        // Check the retained bound before copying a callback that would
        // immediately be discarded. Preserve the bounded closing quiet tail.
        let closing_quiet = next_len > max_samples
            && silence_like
            && state.speech_samples < max_samples
            && next_len <= samples_for_duration(
                state.sample_rate_hz,
                MAX_IN_PROGRESS_UTTERANCE_MS + MAX_FINALIZING_QUIET_OVERHANG_MS,
            );
        if next_len <= max_samples || closing_quiet {
            extend_safe_samples(&mut state.current_samples, samples);
        } else {
            // Never invent a cut during continuous speech. The genuinely
            // overlong utterance still fails closed until a natural reset.
            state.current_samples.clear();
            state.overflowed = true;
            // Loss is irreversible at this point. Count it once even if Stop
            // occurs before the next natural silence boundary.
            OVERFLOW_DROPPED_UTTERANCES.fetch_add(1, Ordering::Relaxed);
        }
    }

    if speech_like {
        state.speech_samples = state.speech_samples.saturating_add(samples.len());
        state.trailing_silence_samples = 0;
        return Ok(false);
    }

    // Preserve quiet/uncertain speech and clipping for the final whole-utterance
    // quality gate. Neither can start an utterance or count as accepted speech.
    if !silence_like {
        state.trailing_silence_samples = 0;
        return Ok(false);
    }

    state.trailing_silence_samples = state.trailing_silence_samples.saturating_add(samples.len());
    let speech_duration_ms = duration_ms(state.speech_samples, state.sample_rate_hz);
    let silence_duration_ms = duration_ms(state.trailing_silence_samples, state.sample_rate_hz);
    let required_silence_ms = adaptive_end_silence_ms(&state.profile, rms, peak);

    if silence_duration_ms < required_silence_ms {
        return Ok(false);
    }

    if speech_duration_ms < state.profile.minimum_speech_duration_ms || state.overflowed {
        reset_current_utterance(state);
        return Ok(false);
    }

    finalize_current_utterance(state)
}

fn finalize_current_utterance(state: &mut FinalizedProducerState) -> Result<bool, String> {
    if state
        .generation
        .map(|generation| !runtime_generation_is_authoritative(generation))
        .unwrap_or(false)
    {
        reset_current_utterance(state);
        return Ok(false);
    }

    let speech_end = state.current_samples.len().saturating_sub(
        state
            .trailing_silence_samples
            .min(state.current_samples.len()),
    );
    if speech_end == 0 {
        reset_current_utterance(state);
        return Ok(false);
    }
    let speech_duration_ms = duration_ms(speech_end, state.sample_rate_hz);
    let max_source_samples =
        samples_for_duration(state.sample_rate_hz, MAX_IN_PROGRESS_UTTERANCE_MS);
    if speech_end > max_source_samples {
        // Only silence may be trimmed. Never pass a truncated spoken phrase
        // to ASR or count it as successfully translated.
        OVERFLOW_DROPPED_UTTERANCES.fetch_add(1, Ordering::Relaxed);
        reset_current_utterance(state);
        return Ok(false);
    }

    // PR-052 begins at detected finalized-utterance end. Capture that point before
    // evidence validation/resampling. The preceding VAD/silence boundary is tracked
    // separately so target testing can distinguish segmentation delay from outbound
    // processing latency.
    let finalized_at = Instant::now();
    let finalized_unix_ms = current_unix_ms();
    let speech_boundary_ms = u64::from(duration_ms(
        state.trailing_silence_samples,
        state.sample_rate_hz,
    ));

    if finalized_speech_rejected(&state.current_samples[..speech_end], state.profile.gate.max_clipping_ratio) {
        reset_current_utterance(state);
        return Ok(false);
    }

    let captured_samples = state.current_samples.len();
    // The only permitted truncation is excess *trailing silence* from the
    // bounded finalization overhang, never recognized speech or pre-roll.
    state.current_samples.truncate(max_source_samples);
    // Bind provenance to the actual retained WAV samples, excluding any
    // discarded quiet suffix. Verify continuity against the full captured
    // callback range before shortening the endpoint.
    let native_range = state.current_input_start.and_then(|start| {
        (start.checked_add(captured_samples as u64) == Some(state.input_sample_cursor))
            .then_some((start, start + state.current_samples.len() as u64))
    });
    let target_samples = if state.sample_rate_hz == TARGET_SAMPLE_RATE_HZ {
        // No resampling: transfer the existing allocation to the ASR queue.
        std::mem::take(&mut state.current_samples)
    } else {
        let resampler = state.resampler.as_mut()
            .ok_or_else(|| "asr:finalized_resampler_missing".to_string())?;
        // The FFT produces an independent owned output. Reuse the native
        // input allocation for ordinary clips instead of reallocating it
        // every utterance. The existing profile size is a retention hint
        // only, not a speech limit or a forced segmentation boundary.
        let result = resampler.process(&state.current_samples)
            .map_err(|error| format!("asr:finalized_{error}"));
        let retention_capacity = samples_for_duration(
            state.sample_rate_hz,
            state.profile.maximum_segment_duration_ms.saturating_add(state.profile.pre_roll_audio_ms),
        );
        if state.current_samples.capacity() > retention_capacity {
            state.current_samples = Vec::new();
        } else {
            state.current_samples.clear();
        }
        result?
    };
    if target_samples.is_empty() {
        reset_current_utterance(state);
        return Ok(false);
    }

    let Some(sequence) = allocate_meeting_sequence(&state.session_id) else {
        reset_current_utterance(state);
        return Ok(false);
    };
    let utterance_id = state.next_utterance_id;
    state.next_utterance_id = state.next_utterance_id.saturating_add(1);
    // The consumer serializes retained work FIFO. If it falls behind, evict only
    // the oldest still-waiting finalized utterance so the bounded queue does not
    // preserve an increasingly stale realtime backlog at the expense of current
    // speech. Already-running output is not preempted here.
    while state.pending.len() >= MAX_PENDING_FINALIZED_UTTERANCES {
        let _ = state.pending.pop_front();
        EVICTED_PENDING_UTTERANCES.fetch_add(1, Ordering::Relaxed);
    }

    let enqueued_at = Instant::now();
    let finalization_ms = elapsed_millis(finalized_at, enqueued_at);
    state.pending.push_back(FinalizedMeetingUtterance {
        session_id: state.session_id.clone(),
        sequence,
        lane: state.lane.to_string(),
        generation: state.generation,
        utterance_id,
        finalized_at,
        enqueued_at,
        finalized_unix_ms,
        speech_boundary_ms,
        speech_duration_ms: u64::from(speech_duration_ms),
        finalization_ms,
        capture_provenance: native_range.map(|(start, end)| FinalizedCaptureProvenance {
            audio_epoch: state.capture_epoch,
            input_rate_hz: state.sample_rate_hz,
            input_start_sample: start,
            input_end_sample: end,
            asr_sample_count: target_samples.len() as u64,
        }),
        frame: AudioFrame {
            sample_rate_hz: TARGET_SAMPLE_RATE_HZ,
            channels: TARGET_CHANNELS,
            samples: target_samples,
        },
    });

    reset_current_utterance(state);
    Ok(true)
}

fn adaptive_end_silence_ms(profile: &RuntimeVadProfile, rms: f32, peak: f32) -> u32 {
    let base = profile.minimum_silence_duration_ms.max(1);
    let rms_ratio = if profile.gate.min_rms > 0.0 {
        rms / profile.gate.min_rms
    } else {
        0.0
    };
    let peak_ratio = if profile.gate.min_peak > 0.0 {
        peak / profile.gate.min_peak
    } else {
        0.0
    };
    let boundary_ambiguity = rms_ratio.max(peak_ratio).clamp(0.0, 1.0);
    let adaptive_extra = (base as f32 * boundary_ambiguity).round() as u32;
    base.saturating_add(adaptive_extra)
        .min(profile.target_chunk_min_ms.max(base))
}

fn append_pre_roll(state: &mut FinalizedProducerState, samples: &[f32]) {
    let max_samples = samples_for_duration(state.sample_rate_hz, state.profile.pre_roll_audio_ms);
    if max_samples == 0 {
        state.pre_roll.clear();
        return;
    }
    // Evict BEFORE appending so a fully preallocated circular VecDeque never
    // grows just to discard the oldest samples inside an audio callback.
    // A callback larger than the entire pre-roll keeps only its newest tail.
    let recent = &samples[samples.len().saturating_sub(max_samples)..];
    for &sample in recent {
        if state.pre_roll.len() >= max_samples {
            let _ = state.pre_roll.pop_front();
        }
        state.pre_roll.push_back(safe_sample(sample));
    }
}

fn extend_safe_samples(target: &mut Vec<f32>, samples: &[f32]) {
    target.extend(samples.iter().map(|sample| safe_sample(*sample)));
}

fn reset_current_utterance(state: &mut FinalizedProducerState) {
    state.in_utterance = false;
    state.current_input_start = None;
    state.current_samples.clear();
    state.speech_samples = 0;
    state.trailing_silence_samples = 0;
    state.overflowed = false;
    state.pre_roll.clear();
}

fn finalized_resampler(rate: u32) -> Result<Option<MonoFft>, String> {
    if rate == TARGET_SAMPLE_RATE_HZ {
        return Ok(None);
    }
    MonoFft::new(rate, TARGET_SAMPLE_RATE_HZ)
        .map(Some)
        .map_err(|error| format!("asr:finalized_{error}"))
}

fn samples_for_duration(sample_rate_hz: u32, duration_ms: u32) -> usize {
    ((sample_rate_hz.max(1) as u64 * duration_ms as u64) / 1_000) as usize
}

#[cfg(test)]
#[path = "finalized_utterance_tests.rs"]
mod tests;
