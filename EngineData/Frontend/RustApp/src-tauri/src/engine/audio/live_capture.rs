use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{audio_thread_finished_within, AUDIO_THREAD_STOP_WAIT_BUDGET};
use super::device_selection::resolve_unique_named_device;
use super::original_voice_pcm;
use super::pcm::{convert_and_downmix, downmix_f32_into, pcm_i16, pcm_u16};
use super::finalized_utterance::{
    bind_finalized_outbound_capture_errors, clear_finalized_outbound_utterance_producer,
    observe_finalized_outbound_mono_f32_samples,
};
use super::guided_take::append_guided_f32;
use super::live_audio_buffer::{
    append_live_mono_f32_samples, clear_live_audio_buffer,
    reset_live_audio_buffer,
};
use crate::engine::runtime_settings::load_settings;
use crate::engine::runtime_state::{latest_runtime_session_state, RuntimeSessionStateReport, APPLICATION_MEETING_OWNER_ID};


#[derive(Debug, Clone, Serialize)]
pub struct LiveCaptureStatusReport {
    pub stream_active: bool,
    pub owner_id: Option<String>,
    pub session_id: Option<String>,
    pub device_name: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
    pub sample_format: Option<String>,
    pub started_unix_ms: Option<u128>,
    pub active_age_ms: Option<u128>,
    pub frames_received: u64,
    pub callback_error_count: usize,
    pub latest_callback_error: Option<String>,
    pub pcm_drop_count: u64,
    pub blocker: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveCaptureStartReport {
    pub ok: bool,
    pub status: LiveCaptureStatusReport,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveCaptureStopReport {
    pub ok: bool,
    pub status: LiveCaptureStatusReport,
    pub message: String,
}

struct LiveCaptureRuntime {
    stop_tx: mpsc::Sender<()>,
    capture_thread: Option<thread::JoinHandle<()>>,
    cleanup_pending: bool,
    // A failed join must remain visible to all subsequent Stop attempts.
    join_failed: bool,
    owner_id: String,
    session_id: String,
    device_name: Option<String>,
    sample_rate_hz: u32,
    channels: u16,
    sample_format: String,
    started_unix_ms: u128,
    frames_received: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
}

static LIVE_CAPTURE_RUNTIME: OnceLock<Mutex<Option<LiveCaptureRuntime>>> = OnceLock::new();



struct LiveCaptureReady {
    device_name: Option<String>,
    sample_rate_hz: u32,
    channels: u16,
    sample_format: String,
    started_unix_ms: u128,
}

pub fn start_live_capture_runtime(
    session_state: RuntimeSessionStateReport,
) -> LiveCaptureStartReport {
    let Some(session) = session_state.snapshot.as_ref() else {
        return blocked_start(
            "live_capture:no_active_session",
            "Live capture cannot start because no runtime session is active.",
        );
    };

    if !session.safe_to_stop {
        return blocked_start(
            "live_capture:session_not_safe",
            "Live capture cannot start because the active runtime session is not safe to stop.",
        );
    }

    let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = store.lock() else {
        return blocked_start(
            "live_capture:state_lock_failed",
            "Live capture state lock failed before stream creation.",
        );
    };

    if guard.is_some() {
        let status = build_status_from_guard(guard.as_ref());
        return LiveCaptureStartReport {
            ok: false,
            status,
            message: "Live microphone stream is already active. Stop it before starting a new capture stream.".to_string(),
        };
    }

    let frames_received = Arc::new(AtomicU64::new(0));
    let callback_errors = Arc::new(Mutex::new(Vec::new()));
    let callback_error_epoch = Arc::new(AtomicU64::new(0));
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (stop_tx, stop_rx) = mpsc::channel();
    let thread_frames = Arc::clone(&frames_received);
    let thread_errors = Arc::clone(&callback_errors);
    let thread_error_epoch = Arc::clone(&callback_error_epoch);
    let capture_session_id = session.session_id.clone();
    let capture_generation = session.generation;
    let finalized_outbound_enabled = session.owner_id == APPLICATION_MEETING_OWNER_ID;
    let capture_thread = match thread::Builder::new()
        .name("translateit-live-microphone-capture".into())
        .spawn(move || {
        if let Err(error) = run_capture_thread(
            thread_frames,
            thread_errors,
            thread_error_epoch,
            stop_rx,
            &ready_tx,
            capture_session_id,
            capture_generation,
            finalized_outbound_enabled,
        ) {
            let _ = ready_tx.send(Err(error));
        }
    }) {
        Ok(thread) => thread,
        Err(error) => return blocked_start("live_capture:thread_spawn_failed",
            &format!("Microphone capture thread could not start: {error}")),
    };

    // Own the thread before awaiting device readiness. On a failed/late device
    // open, a still-running child remains in the canonical capture store.
    let mut runtime = LiveCaptureRuntime {
        stop_tx,
        capture_thread: Some(capture_thread),
        cleanup_pending: false,
        join_failed: false,
        owner_id: session.owner_id.clone(),
        session_id: session.session_id.clone(),
        device_name: None,
        sample_rate_hz: 0,
        channels: 0,
        sample_format: String::new(),
        started_unix_ms: current_unix_ms(),
        frames_received,
        callback_errors,
        callback_error_epoch,
    };
    let ready = match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(ready)) => ready,
        Ok(Err(error)) => {
            return finish_failed_live_capture_start(
                &mut guard,
                runtime,
                "live_capture:stream_build_failed",
                &error,
            );
        }
        Err(error) => {
            return finish_failed_live_capture_start(
                &mut guard,
                runtime,
                "live_capture:stream_start_timeout",
                &format!("Timed out while starting live microphone stream: {error}"),
            );
        }
    };

    runtime.device_name = ready.device_name;
    runtime.sample_rate_hz = ready.sample_rate_hz;
    runtime.channels = ready.channels;
    runtime.sample_format = ready.sample_format;
    runtime.started_unix_ms = ready.started_unix_ms;
    if !capture_owner_running(&runtime) {
        return finish_failed_live_capture_start(&mut guard, runtime,
            "live_capture:thread_not_running", "Microphone capture exited during startup.");
    }
    *guard = Some(runtime);
    let status = build_status_from_guard(guard.as_ref());

    LiveCaptureStartReport {
        ok: true,
        status,
        message: if finalized_outbound_enabled {
            "Live microphone stream started for the authoritative Meeting session. Audio feeds both the rolling preview buffer and the audio-owned finalized-utterance producer; only finalized utterances may enter outbound AI stages."
                .to_string()
        } else {
            "Live microphone stream started for a capture-only runtime owner. Audio feeds the rolling diagnostic buffer; Meeting finalized-output production is not active for this owner."
                .to_string()
        },
    }
}

fn capture_owner_running(owner: &LiveCaptureRuntime) -> bool {
    !owner.cleanup_pending && !owner.join_failed
        && owner.capture_thread.as_ref().is_some_and(|thread| !thread.is_finished())
}

// Observe the exact required capture owner without waiting on teardown.
pub(crate) fn meeting_capture_owner_healthy(session_id: &str) -> Option<bool> {
    let guard = match LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None)).try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return None,
        Err(std::sync::TryLockError::Poisoned(_)) => return Some(false),
    };
    Some(guard.as_ref().is_some_and(|owner| {
        owner.owner_id == APPLICATION_MEETING_OWNER_ID && owner.session_id == session_id
            && capture_owner_running(owner)
    }))
}

pub fn live_capture_status() -> LiveCaptureStatusReport {
    let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    match store.lock() {
        Ok(guard) => build_status_from_guard(guard.as_ref()),
        Err(_) => inactive_status(
            "live_capture:state_lock_failed",
            "Live microphone capture status is temporarily unavailable.",
        ),
    }
}

pub fn stop_live_capture_runtime() -> LiveCaptureStopReport {
    let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = store.lock() else {
        return LiveCaptureStopReport {
            ok: false,
            status: inactive_status(
                "live_capture:state_lock_failed",
                "Live capture state lock failed while stopping.",
            ),
            message: "Live capture stop failed because state lock could not be acquired."
                .to_string(),
        };
    };

    stop_live_capture_owned(&mut guard)
}

fn stop_live_capture_owned(guard: &mut Option<LiveCaptureRuntime>) -> LiveCaptureStopReport {
    if guard.is_none() {
        clear_live_audio_buffer();
        let cleared = clear_finalized_outbound_utterance_producer();
        return LiveCaptureStopReport {
            ok: cleared,
            status: inactive_status(
                if cleared { "live_capture:not_active" } else { "silero:cleanup_pending" },
                "No live microphone stream was active.",
            ),
            message: "No live microphone stream was active. Rolling/finalized audio state was cleared and Stop remains safe.".to_string(),
        };
    }

    // Keep the owner lock during the bounded exit check so Start cannot race
    // an old capture thread's late producer teardown.
    let active = guard.as_mut().expect("capture owner checked above");
    let _ = active.stop_tx.send(());
    if active.join_failed {
        active.cleanup_pending = true;
        return LiveCaptureStopReport {
            ok: false,
            status: build_status_from_guard(guard.as_ref()),
            message: "Microphone capture previously failed to join; its original owner remains reserved.".to_string(),
        };
    }
    if active.capture_thread.as_ref().is_some_and(|thread| {
        !audio_thread_finished_within(thread, AUDIO_THREAD_STOP_WAIT_BUDGET)
    }) {
        active.cleanup_pending = true;
        return LiveCaptureStopReport {
            ok: false,
            status: build_status_from_guard(guard.as_ref()),
            message: "Microphone capture thread has not exited after the bounded Stop wait. Retry Stop; this capture owner remains reserved.".to_string(),
        };
    }

    // A successfully joined thread can be absent on Retry Stop while
    // its producer still needs cleanup. A failed join never becomes success.
    if active.capture_thread.take().is_some_and(|handle| handle.join().is_err()) {
        active.join_failed = true;
        active.cleanup_pending = true;
        return LiveCaptureStopReport {
            ok: false,
            status: build_status_from_guard(guard.as_ref()),
            message: "Microphone capture thread failed to join; its original owner remains reserved.".to_string(),
        };
    }
    if !clear_finalized_outbound_utterance_producer() {
        active.cleanup_pending = true;
        return LiveCaptureStopReport { ok: false, status: build_status_from_guard(guard.as_ref()),
            message: "Speech detector CPU cleanup is unconfirmed; Retry Stop before Start.".to_string() };
    }
    clear_live_audio_buffer();
    let _ = guard.take().expect("matching verified capture owner");
    LiveCaptureStopReport {
        ok: true,
        status: inactive_status(
            "live_capture:stopped",
            "Live microphone stream ownership was released.",
        ),
        message: "Live microphone stream stopped; rolling and pending finalized audio were cleared and ownership was released.".to_string(),
    }
}

// Meeting-only orphan recovery. Do not acquire or stop a Mic Test or
// My Voice owner from this path. Hold the exact existing capture slot until
// its native thread and producer have been verified released.
pub(crate) fn inactive_meeting_microphone_may_need_stop() -> bool {
    let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    store.try_lock().map(|guard| guard.as_ref().is_some_and(|owner|
        owner.owner_id == APPLICATION_MEETING_OWNER_ID)).unwrap_or(true)
}

pub(crate) fn finish_orphaned_meeting_microphone_without_session() -> Result<(), &'static str> {
    let idle = || {
        let report = latest_runtime_session_state();
        !report.has_active_session && report.snapshot.is_none()
            && report.blocker == "runtime_session:no_active_session"
    };
    if !idle() { return Err("live_capture:runtime_session_not_verified_idle"); }
    let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let mut guard = store.try_lock().map_err(|_| "live_capture:orphan_owner_busy")?;
    if !idle() { return Err("live_capture:runtime_owner_changed"); }
    if guard.as_ref().is_some_and(|owner| owner.owner_id == APPLICATION_MEETING_OWNER_ID) {
        if !stop_live_capture_owned(&mut guard).ok {
            return Err("live_capture:orphan_cleanup_incomplete");
        }
    } else if guard.is_some() {
        // A different feature owns this capture; Meeting cannot verify its release.
        return Err("live_capture:orphan_non_meeting_owner");
    }
    if !idle() { return Err("live_capture:runtime_owner_changed_after_cleanup"); }
    Ok(())
}

fn publish_runtime_mono(
    samples_mono: &[f32],
    sample_rate_hz: u32,
    source_channels: u16,
    generation: u64,
    source: Option<original_voice_pcm::CaptureSource>,
) {
    // Keep diagnostic publication independent of the selected Meeting source.
    if let Some(original_voice_pcm::CaptureSource::Original(revision)) = source {
        original_voice_pcm::try_push_mono(samples_mono, sample_rate_hz, generation, revision);
    }
    append_live_mono_f32_samples(samples_mono, sample_rate_hz, source_channels);
    if let Some(original_voice_pcm::CaptureSource::Translated(epoch)) = source {
        observe_finalized_outbound_mono_f32_samples(samples_mono, sample_rate_hz, generation, epoch);
    }
}

fn build_stream_for_format(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    frames_received: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
    finalized_outbound_enabled: bool,
    generation: u64,
) -> Result<cpal::Stream, String> {
    let channels = config.channels;
    let sample_rate_hz = config.sample_rate;

    match sample_format {
        cpal::SampleFormat::F32 => {
            let frames = Arc::clone(&frames_received);
            let errors = Arc::clone(&callback_errors);
            let error_epoch = Arc::clone(&callback_error_epoch);
            let mut mono_scratch = Vec::<f32>::new();
            device
                .build_input_stream(
                    *config,
                    move |data: &[f32], _| {
                        // Capture source authority before conversion or other callback work.
                        let source = if finalized_outbound_enabled {
                            original_voice_pcm::capture_source(generation)
                        } else { None };
                        record_frames(data.len(), channels, &frames);
                        if channels <= 1 {
                            // The common mono-F32 path needs no conversion buffer.
                            publish_runtime_mono(
                                data,
                                sample_rate_hz,
                                1,
                                generation, source,
                            );
                        } else {
                            downmix_f32_into(data, channels, &mut mono_scratch);
                            publish_runtime_mono(
                                &mono_scratch,
                                sample_rate_hz,
                                channels,
                                generation, source,
                            );
                        }
                        // The guided recorder is normally inactive during Meeting;
                        // its atomic gate returns before sample work when no guided
                        // take owns capture state.
                        append_guided_f32(data, sample_rate_hz, channels);
                    },
                    move |error| {
                        error_epoch.fetch_add(1, Ordering::AcqRel);
                        push_callback_error(&errors, error);
                    },
                    None,
                )
                .map_err(|error| error.to_string())
        }
        cpal::SampleFormat::I16 => {
            let frames = Arc::clone(&frames_received);
            let errors = Arc::clone(&callback_errors);
            let error_epoch = Arc::clone(&callback_error_epoch);
            let mut mono_scratch = Vec::<f32>::new();
            device
                .build_input_stream(
                    *config,
                    move |data: &[i16], _| {
                        // Capture source authority before conversion or other callback work.
                        let source = if finalized_outbound_enabled {
                            original_voice_pcm::capture_source(generation)
                        } else { None };
                        record_frames(data.len(), channels, &frames);
                        // Reuse one callback-owned scratch Vec. Conversion and downmix
                        // happen in one pass instead of allocating a converted Vec and
                        // then allocating another mono Vec for every callback.
                        convert_and_downmix(data, channels, &mut mono_scratch, pcm_i16);
                        publish_runtime_mono(
                            &mono_scratch,
                            sample_rate_hz,
                            channels,
                            generation, source,
                        );
                        append_guided_f32(&mono_scratch, sample_rate_hz, 1);
                    },
                    move |error| {
                        error_epoch.fetch_add(1, Ordering::AcqRel);
                        push_callback_error(&errors, error);
                    },
                    None,
                )
                .map_err(|error| error.to_string())
        }
        cpal::SampleFormat::U16 => {
            let frames = Arc::clone(&frames_received);
            let errors = Arc::clone(&callback_errors);
            let error_epoch = Arc::clone(&callback_error_epoch);
            let mut mono_scratch = Vec::<f32>::new();
            device
                .build_input_stream(
                    *config,
                    move |data: &[u16], _| {
                        // Capture source authority before conversion or other callback work.
                        let source = if finalized_outbound_enabled {
                            original_voice_pcm::capture_source(generation)
                        } else { None };
                        record_frames(data.len(), channels, &frames);
                        convert_and_downmix(data, channels, &mut mono_scratch, pcm_u16);
                        publish_runtime_mono(
                            &mono_scratch,
                            sample_rate_hz,
                            channels,
                            generation, source,
                        );
                        append_guided_f32(&mono_scratch, sample_rate_hz, 1);
                    },
                    move |error| {
                        error_epoch.fetch_add(1, Ordering::AcqRel);
                        push_callback_error(&errors, error);
                    },
                    None,
                )
                .map_err(|error| error.to_string())
        }
        other => Err(format!(
            "Unsupported default microphone sample format: {other:?}"
        )),
    }
}

fn configured_input_device_name() -> Option<String> {
    load_settings()
        .audio
        .input_device_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn select_input_device(host: &cpal::Host) -> Result<cpal::Device, String> {
    if let Some(requested_name) = configured_input_device_name() {
        let devices = host
            .input_devices()
            .map_err(|error| format!("Configured microphone could not be enumerated: {error}"))?;
        let resolved = resolve_unique_named_device(devices, &requested_name, |device| device.description().map(|description| description.name().to_owned()).ok())
            .map_err(|_| format!(
                "Configured microphone '{requested_name}' is ambiguous across multiple Windows endpoints. No arbitrary microphone was selected."
            ))?;
        return resolved.ok_or_else(|| format!(
            "Configured microphone '{requested_name}' is unavailable. TranslateIT will not silently switch to another microphone."
        ));
    }

    host.default_input_device()
        .ok_or_else(|| "No default microphone input device was found.".to_string())
}

fn run_capture_thread(
    frames_received: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
    stop_rx: mpsc::Receiver<()>,
    ready_tx: &mpsc::SyncSender<Result<LiveCaptureReady, String>>,
    session_id: String,
    generation: u64,
    finalized_outbound_enabled: bool,
) -> Result<(), String> {
    let host = cpal::default_host();
    let device = select_input_device(&host)?;
    let device_name = device.description().map(|description| description.name().to_owned()).ok();
    let default_config = device
        .default_input_config()
        .map_err(|error| format!("Selected microphone has no usable input config: {error}"))?;
    let sample_format = default_config.sample_format();
    let stream_config: cpal::StreamConfig = default_config.into();
    let sample_rate_hz = stream_config.sample_rate;
    let channels = stream_config.channels;

    reset_live_audio_buffer(sample_rate_hz, channels);
    if finalized_outbound_enabled {
        super::finalized_utterance::start_finalized_outbound_silero(&session_id, generation, sample_rate_hz)?;
        if !bind_finalized_outbound_capture_errors(
            &session_id, generation, Arc::clone(&callback_error_epoch),
        ) {
            return Err("live_capture:discontinuity_binding_failed".to_string());
        }
    } else {
        if !clear_finalized_outbound_utterance_producer() {
            return Err("silero:cleanup_pending".to_string());
        }
    }
    let stream = match build_stream_for_format(
        &device,
        &stream_config,
        sample_format,
        frames_received,
        callback_errors,
        callback_error_epoch,
        finalized_outbound_enabled,
        generation,
    ) {
        Ok(stream) => stream,
        Err(error) => {
            clear_finalized_outbound_utterance_producer();
            return Err(format!("Failed to build live microphone stream: {error}"));
        }
    };
    if let Err(error) = stream.play() {
        clear_finalized_outbound_utterance_producer();
        return Err(format!("Failed to start live microphone stream: {error}"));
    }

    if let Err(error) = ready_tx.send(Ok(LiveCaptureReady {
        device_name,
        sample_rate_hz,
        channels,
        sample_format: format!("{sample_format:?}"),
        started_unix_ms: current_unix_ms(),
    })) {
        drop(stream);
        clear_finalized_outbound_utterance_producer();
        return Err(format!("Failed to report live microphone readiness: {error}"));
    }

    // The stream must stay on its owner thread because cpal streams are not Send on all platforms.
    let _ = stop_rx.recv();
    drop(stream);
    if !clear_finalized_outbound_utterance_producer() {
        return Err("silero:cleanup_pending".to_string());
    }
    Ok(())
}

fn record_frames(sample_count: usize, channels: u16, frames_received: &Arc<AtomicU64>) {
    let channel_count = usize::from(channels.max(1));
    frames_received.fetch_add((sample_count / channel_count) as u64, Ordering::Relaxed);
}

fn push_callback_error(callback_errors: &Arc<Mutex<Vec<String>>>, error: cpal::Error) {
    if let Ok(mut errors) = callback_errors.try_lock() {
        errors.push(error.to_string());
        if errors.len() > 20 {
            errors.remove(0);
        }
    }
}

fn build_status_from_guard(runtime: Option<&LiveCaptureRuntime>) -> LiveCaptureStatusReport {
    build_status_with_capture_health(
        runtime,
        runtime.map_or(0, |_| super::finalized_utterance::finalized_pcm_drop_count(false)),
        runtime.and_then(|_| super::finalized_utterance::finalized_speech_fault(false)),
    )
}

fn build_status_with_capture_health(
    runtime: Option<&LiveCaptureRuntime>,
    pcm_drop_count: u64,
    speech_fault: Option<String>,
) -> LiveCaptureStatusReport {
    match runtime {
        Some(runtime) => {
            let active_age_ms = current_unix_ms().saturating_sub(runtime.started_unix_ms);
            let errors = runtime
                .callback_errors
                .lock()
                .ok()
                .map(|guard| guard.clone())
                .unwrap_or_default();
            let running = capture_owner_running(runtime);
            LiveCaptureStatusReport {
                stream_active: running,
                owner_id: Some(runtime.owner_id.clone()),
                session_id: Some(runtime.session_id.clone()),
                device_name: runtime.device_name.clone(),
                sample_rate_hz: (runtime.sample_rate_hz != 0).then_some(runtime.sample_rate_hz),
                channels: (runtime.channels != 0).then_some(runtime.channels),
                sample_format: (!runtime.sample_format.is_empty()).then_some(runtime.sample_format.clone()),
                started_unix_ms: Some(runtime.started_unix_ms),
                active_age_ms: Some(active_age_ms),
                frames_received: runtime.frames_received.load(Ordering::Relaxed),
                callback_error_count: runtime.callback_error_epoch.load(Ordering::Acquire)
                    .min(usize::MAX as u64) as usize,
                latest_callback_error: errors.last().cloned(),
                pcm_drop_count,
                blocker: if runtime.cleanup_pending {
                    "live_capture:cleanup_pending".to_string()
                } else if !running {
                    "live_capture:thread_not_running".to_string()
                } else {
                    speech_fault.unwrap_or_default()
                },
                note: if runtime.cleanup_pending {
                    "Microphone capture or speech detector cleanup is unconfirmed. The previous owner is reserved; Retry Stop before Start.".to_string()
                } else if !running {
                    "Microphone capture thread is not running. Stop the current owner before restarting.".to_string()
                } else {
                    format!(
                    "Live microphone stream is active. age_ms={}, sample_rate_hz={}, channels={}. Rolling audio remains preview-capable; finalized output production is scoped to the application Meeting owner.",
                    active_age_ms, runtime.sample_rate_hz, runtime.channels
                )
                },
            }
        }
        None => inactive_status(
            "live_capture:not_active",
            "Live microphone stream is not active.",
        ),
    }
}

fn finish_failed_live_capture_start(
    store: &mut Option<LiveCaptureRuntime>,
    mut runtime: LiveCaptureRuntime,
    blocker: &str,
    message: &str,
) -> LiveCaptureStartReport {
    let _ = runtime.stop_tx.send(());
    if !runtime.capture_thread.as_ref().is_some_and(|thread| {
        audio_thread_finished_within(thread, AUDIO_THREAD_STOP_WAIT_BUDGET)
    }) {
        runtime.cleanup_pending = true;
        *store = Some(runtime);
        return LiveCaptureStartReport {
            ok: false,
            status: build_status_from_guard(store.as_ref()),
            message: format!("{message} Capture thread exit is not confirmed; Retry Stop before another Start."),
        };
    }
    let joined = runtime.capture_thread.take().is_some_and(|thread| thread.join().is_ok());
    runtime.join_failed |= !joined;
    if !joined || !clear_finalized_outbound_utterance_producer() {
        runtime.cleanup_pending = true;
        *store = Some(runtime);
        return LiveCaptureStartReport {
            ok: false,
            status: build_status_from_guard(store.as_ref()),
            message: format!("{message} Capture or speech detector cleanup remains unverified; Retry Stop."),
        };
    }
    clear_live_audio_buffer();
    blocked_start(blocker, message)
}

fn blocked_start(blocker: &str, message: &str) -> LiveCaptureStartReport {
    LiveCaptureStartReport {
        ok: false,
        status: inactive_status(blocker, message),
        message: message.to_string(),
    }
}

fn inactive_status(blocker: &str, note: &str) -> LiveCaptureStatusReport {
    LiveCaptureStatusReport {
        stream_active: false,
        owner_id: None,
        session_id: None,
        device_name: None,
        sample_rate_hz: None,
        channels: None,
        sample_format: None,
        started_unix_ms: None,
        active_age_ms: None,
        frames_received: 0,
        callback_error_count: 0,
        latest_callback_error: None,
        pcm_drop_count: 0,
        blocker: blocker.to_string(),
        note: note.to_string(),
    }
}

fn current_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture_fixture(capture_thread: Option<thread::JoinHandle<()>>) -> LiveCaptureRuntime {
        let (stop_tx, _) = mpsc::channel();
        LiveCaptureRuntime {
            stop_tx, capture_thread, cleanup_pending: false, join_failed: false,
            owner_id: APPLICATION_MEETING_OWNER_ID.to_string(), session_id: "capture-test".into(),
            device_name: None, sample_rate_hz: 48_000, channels: 1, sample_format: "f32".into(),
            started_unix_ms: current_unix_ms(), frames_received: Arc::new(AtomicU64::new(48_000)),
            callback_errors: Arc::new(Mutex::new(Vec::new())),
            callback_error_epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    #[test]
    fn capture_status_separates_native_errors_from_pcm_loss() {
        let (release, wait) = mpsc::channel::<()>();
        let mut runtime = capture_fixture(Some(thread::spawn(move || { let _ = wait.recv(); })));
        let status = build_status_with_capture_health(Some(&runtime), 3, None);
        assert_eq!(status.callback_error_count, 0, "PCM loss is not a native stream error");
        assert_eq!(status.latest_callback_error, None);
        assert_eq!(status.pcm_drop_count, 3);
        assert!(status.stream_active);
        runtime.callback_error_epoch.store(2, Ordering::Release);
        runtime.callback_errors.lock().unwrap().push("native stream error".into());
        let status = build_status_with_capture_health(Some(&runtime), 3, Some("silero:pcm_poisoned".into()));
        assert_eq!(status.callback_error_count, 2);
        assert_eq!(status.latest_callback_error.as_deref(), Some("native stream error"));
        assert_eq!(status.pcm_drop_count, 3);
        assert_eq!(status.blocker, "silero:pcm_poisoned");
        release.send(()).unwrap();
        runtime.capture_thread.take().unwrap().join().unwrap();
        let stopped = build_status_with_capture_health(Some(&runtime), 3, None);
        assert!(!stopped.stream_active);
        assert_eq!(stopped.blocker, "live_capture:thread_not_running");
        assert_eq!(build_status_with_capture_health(None, 3, None).pcm_drop_count, 0);
    }

    #[test]
    fn capture_exit_wait_is_bounded_and_rechecks_exact_thread() {
        let (release, blocked) = mpsc::channel::<()>();
        let thread = thread::spawn(move || { let _ = blocked.recv(); });
        assert!(!audio_thread_finished_within(&thread, Duration::ZERO));
        release.send(()).expect("release fixture capture");
        assert!(audio_thread_finished_within(&thread, Duration::from_secs(2)));
        thread.join().expect("capture fixture joined");
    }

    #[test]
    fn failed_capture_join_retains_owner_across_start_rollback_and_retry_stop() {
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
        for failed_start in [false, true] {
            let thread = thread::spawn(|| panic!("simulated capture panic"));
            assert!(audio_thread_finished_within(&thread, Duration::from_secs(2)));
            let runtime = capture_fixture(Some(thread));
            {
                let mut guard = store.lock().expect("capture fixture owner");
                assert!(guard.is_none());
                if failed_start {
                    let report = finish_failed_live_capture_start(
                        &mut guard, runtime, "live_capture:stream_build_failed", "fixture",
                    );
                    assert!(!report.ok);
                    assert_eq!(report.status.blocker, "live_capture:cleanup_pending");
                } else {
                    *guard = Some(runtime);
                }
            }
            for _ in 0..2 {
                let report = stop_live_capture_runtime();
                assert!(!report.ok);
                assert_eq!(report.status.blocker, "live_capture:cleanup_pending");
                assert_eq!(report.status.session_id.as_deref(), Some("capture-test"));
                let guard = store.lock().expect("failed owner retained");
                let owner = guard.as_ref().expect("same owner remains");
                assert!(owner.join_failed && owner.capture_thread.is_none());
            }
            let _ = store.lock().expect("fixture release").take();
        }
    }

    #[test]
    fn meeting_microphone_orphan_cleanup_keeps_non_meeting_and_failed_owners() {
        use crate::engine::runtime_state::{clear_runtime_session_state, runtime_test_guard, MIC_TEST_OWNER_ID};
        let _serial = runtime_test_guard();
        clear_runtime_session_state();
        let store = LIVE_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
        let mut fixture = capture_fixture(None);
        fixture.owner_id = MIC_TEST_OWNER_ID.to_string();
        {
            let mut guard = store.lock().unwrap();
            assert!(guard.is_none());
            *guard = Some(fixture);
            assert!(inactive_meeting_microphone_may_need_stop());
            assert_eq!(finish_orphaned_meeting_microphone_without_session(), Err("live_capture:orphan_owner_busy"));
        }
        assert_eq!(finish_orphaned_meeting_microphone_without_session(), Err("live_capture:orphan_non_meeting_owner"));
        {
            let mut guard = store.lock().unwrap();
            assert_eq!(guard.as_ref().unwrap().owner_id, MIC_TEST_OWNER_ID);
            let mut fixture = capture_fixture(None);
            fixture.join_failed = true;
            *guard = Some(fixture);
        }
        assert!(inactive_meeting_microphone_may_need_stop());
        for _ in 0..2 {
            assert_eq!(finish_orphaned_meeting_microphone_without_session(), Err("live_capture:orphan_cleanup_incomplete"));
        }
        assert!(store.lock().unwrap().as_ref().unwrap().join_failed);
        let _ = store.lock().unwrap().take(); // fixture-only disposal
    }

    #[test]
    fn callback_conversion_reuses_scratch_and_downmixes_in_one_pass() {
        let mut scratch = Vec::new();
        let stereo_i16 = [i16::MAX, 0, i16::MIN, 0];
        convert_and_downmix(&stereo_i16, 2, &mut scratch, pcm_i16);
        assert_eq!(scratch.len(), 2);
        assert!(scratch[0] > 0.49 && scratch[0] <= 0.5);
        assert!(scratch[1] >= -0.51 && scratch[1] < -0.49);
        let first_capacity = scratch.capacity();

        convert_and_downmix(&[0, 0], 2, &mut scratch, pcm_i16);
        assert_eq!(scratch, vec![0.0]);
        assert!(scratch.capacity() >= first_capacity);

        convert_and_downmix(&[0, u16::MAX], 2, &mut scratch, pcm_u16);
        assert_eq!(scratch.len(), 1);
        assert!(scratch[0].abs() <= 1e-6);

        downmix_f32_into(&[f32::NAN, 1.0, 1.0, -1.0], 2, &mut scratch);
        assert_eq!(scratch, vec![0.5, 0.0]);
    }
}
