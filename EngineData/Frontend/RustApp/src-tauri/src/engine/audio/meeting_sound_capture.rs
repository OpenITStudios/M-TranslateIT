use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{audio_thread_finished_within, AUDIO_THREAD_STOP_WAIT_BUDGET};
use super::device_selection::resolve_unique_named_device;
use super::pcm::{convert_and_downmix, downmix_f32_into, pcm_i16, pcm_i32, pcm_i64, pcm_u8};
use super::finalized_utterance::{
    bind_finalized_incoming_capture_errors, clear_finalized_incoming_utterance_producer,
    clear_finalized_incoming_utterance_producer_for_session,
    observe_scoped_incoming_mono_f32_samples,
};
use crate::engine::runtime_settings::load_settings;
use crate::engine::runtime_state::{
    latest_runtime_session_state, RuntimeSessionSnapshot, APPLICATION_MEETING_OWNER_ID,
};

#[derive(Debug, Clone, Serialize)]
pub struct MeetingSoundCaptureStatus {
    pub stream_active: bool,
    pub session_id: Option<String>,
    pub device_name: Option<String>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
    pub sample_format: Option<String>,
    pub started_unix_ms: Option<u128>,
    pub active_age_ms: Option<u128>,
    pub frames_received: u64,
    pub suppressed_frames: u64,
    pub suppression_active: bool,
    pub callback_error_count: usize,
    pub latest_callback_error: Option<String>,
    pub pcm_drop_count: u64,
    pub blocker: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingSoundCaptureStartReport {
    pub ok: bool,
    pub status: MeetingSoundCaptureStatus,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MeetingSoundCaptureStopReport {
    pub ok: bool,
    pub status: MeetingSoundCaptureStatus,
    pub message: String,
}

struct MeetingSoundCaptureRuntime {
    stop_tx: mpsc::Sender<()>,
    capture_thread: Option<thread::JoinHandle<()>>,
    cleanup_pending: bool,
    // A failed join consumes its handle. Retain the original session even on
    // subsequent Retry Stop rather than treating thread=None as clean proof.
    join_failed: bool,
    session_id: String,
    device_name: Option<String>,
    sample_rate_hz: u32,
    channels: u16,
    sample_format: String,
    started_unix_ms: u128,
    frames_received: Arc<AtomicU64>,
    suppressed_frames: Arc<AtomicU64>,
    suppression: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
}

struct MeetingSoundReady {
    device_name: Option<String>,
    sample_rate_hz: u32,
    channels: u16,
    sample_format: String,
    started_unix_ms: u128,
}

static MEETING_SOUND_CAPTURE_RUNTIME: OnceLock<Mutex<Option<MeetingSoundCaptureRuntime>>> =
    OnceLock::new();

// Optional loopback capture must belong to the currently Live Meeting.
// Unlike the earlier activation-thread eligibility check, this is evaluated
// after acquiring the canonical capture store lock: a prior Stop cannot finish
// capture cleanup and then have a delayed activation create a fresh old stream.
fn capture_start_owner_matches(
    session: Option<&RuntimeSessionSnapshot>,
    session_id: &str,
) -> bool {
    session.is_some_and(|current| {
        current.owner_id == APPLICATION_MEETING_OWNER_ID
            && current.session_id == session_id
            && current.authority_active
            && current.phase == "live"
    })
}



pub fn start_meeting_sound_capture_runtime(
    session_id: &str,
    suppression: Arc<AtomicU64>,
    virtual_playback_device: &str,
) -> MeetingSoundCaptureStartReport {
    if !cfg!(target_os = "windows") {
        return blocked_start(
            "meeting_sound:windows_loopback_required",
            "Incoming Meeting Sound capture is available only on the supported Windows runtime.",
        );
    }

    let session_id = session_id.trim().to_string();
    if session_id.is_empty() {
        return blocked_start(
            "meeting_sound:missing_session_id",
            "Meeting Sound capture requires the current application Meeting session identity.",
        );
    }

    let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = store.lock() else {
        return blocked_start(
            "meeting_sound:state_lock_failed",
            "Meeting Sound capture state is unavailable.",
        );
    };

    // This check belongs inside the same capture ownership lock as Stop.
    // A stale detached activation cannot open a stream after Stop already
    // completed, even if it saw Live before reading audio-route settings.
    let meeting = latest_runtime_session_state();
    if !capture_start_owner_matches(meeting.snapshot.as_ref(), &session_id) {
        return blocked_start(
            "meeting_sound:session_not_live",
            "Incoming capture was not opened because this Meeting is no longer the authoritative Live session.",
        );
    }

    if let Some(runtime) = guard.as_ref() {
        let status = build_status_from_guard(Some(runtime));
        return MeetingSoundCaptureStartReport {
            ok: runtime.session_id == session_id && capture_owner_running(runtime),
            status,
            message: if runtime.cleanup_pending {
                "Meeting Sound capture cleanup is pending; Retry Stop before starting another session.".to_string()
            } else if runtime.session_id == session_id && !capture_owner_running(runtime) {
                "Meeting Sound capture thread is not running. Stop the current owner before restarting.".to_string()
            } else if runtime.session_id == session_id {
                "Meeting Sound loopback capture is already active for this Meeting session."
                    .to_string()
            } else {
                "Another Meeting Sound capture session is already active.".to_string()
            },
        };
    }

    let frames_received = Arc::new(AtomicU64::new(0));
    let suppressed_frames = Arc::new(AtomicU64::new(0));
    let callback_errors = Arc::new(Mutex::new(Vec::new()));
    let callback_error_epoch = Arc::new(AtomicU64::new(0));
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (stop_tx, stop_rx) = mpsc::channel();

    let thread_session_id = session_id.clone();
    let thread_frames = Arc::clone(&frames_received);
    let thread_suppressed = Arc::clone(&suppressed_frames);
    let thread_suppression = Arc::clone(&suppression);
    let thread_virtual_playback_device = virtual_playback_device.to_string();
    let thread_errors = Arc::clone(&callback_errors);
    let thread_error_epoch = Arc::clone(&callback_error_epoch);
    // Thread admission can fail under native resource pressure. Panicking
    // here would poison the canonical Meeting Sound mutex and prevent Stop
    // from ever verifying whether the old session was released.
    let capture_thread = match thread::Builder::new()
        .name("translateit-meeting-sound-capture".to_string())
        .spawn(move || {
            if let Err(error) = run_capture_thread(
                &thread_session_id,
                &thread_virtual_playback_device,
                thread_frames,
                thread_suppressed,
                thread_suppression,
                thread_errors,
                thread_error_epoch,
                stop_rx,
                &ready_tx,
            ) {
                let _ = ready_tx.send(Err(error));
            }
        })
    {
        Ok(thread) => thread,
        Err(error) => return blocked_start(
            "meeting_sound:thread_spawn_failed",
            &format!("Meeting Sound capture thread could not start: {error}"),
        ),
    };

    let mut runtime = MeetingSoundCaptureRuntime {
        stop_tx,
        capture_thread: Some(capture_thread),
        cleanup_pending: false,
        join_failed: false,
        session_id,
        device_name: None,
        sample_rate_hz: 0,
        channels: 0,
        sample_format: String::new(),
        started_unix_ms: current_unix_ms(),
        frames_received,
        suppressed_frames,
        suppression,
        callback_errors,
        callback_error_epoch,
    };
    let ready = match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(ready)) => ready,
        Ok(Err(error)) => {
            let blocker = if error == "meeting_sound:incoming_equals_virtual_tts_output" {
                "meeting_sound:incoming_equals_virtual_tts_output"
            } else {
                "meeting_sound:loopback_start_failed"
            };
            return finish_failed_meeting_sound_start(&mut guard, runtime, blocker, &error);
        }
        Err(error) => {
            return finish_failed_meeting_sound_start(
                &mut guard,
                runtime,
                "meeting_sound:loopback_start_timeout",
                &format!("Timed out while opening Meeting Sound loopback capture: {error}"),
            );
        }
    };
    runtime.device_name = ready.device_name;
    runtime.sample_rate_hz = ready.sample_rate_hz;
    runtime.channels = ready.channels;
    runtime.sample_format = ready.sample_format;
    runtime.started_unix_ms = ready.started_unix_ms;
    if !capture_owner_running(&runtime) {
        return finish_failed_meeting_sound_start(&mut guard, runtime,
            "meeting_sound:thread_not_running", "Meeting Sound capture exited during startup.");
    }
    *guard = Some(runtime);

    MeetingSoundCaptureStartReport {
        ok: true,
        status: build_status_from_guard(guard.as_ref()),
        message: "Meeting Sound output-loopback capture started for the current Meeting session. Incoming audio remains an optional lane and only finalized speech may enter incoming ASR."
            .to_string(),
    }
}

// Detached optional incoming activation can finish after another Meeting starts.
// Never let its cleanup stop the newer session's capture.
pub fn stop_meeting_sound_capture_runtime_for_session(
    session_id: &str,
) -> MeetingSoundCaptureStopReport {
    if session_id.is_empty() {
        return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status(
                "meeting_sound:missing_session_id",
                "Scoped Meeting Sound Stop requires a session identity.",
            ),
            message: "Scoped Meeting Sound Stop requires a session identity.".to_string(),
        };
    }
    stop_meeting_sound_capture_runtime_owned(Some(session_id))
}

pub fn stop_meeting_sound_capture_runtime() -> MeetingSoundCaptureStopReport {
    // Only the canonical Stop/no-session cleanup owns unscoped shutdown.
    stop_meeting_sound_capture_runtime_owned(None)
}

// Called while the Meeting Sound mutex is held. Owner check and removal share
// the same lock, preventing a stale activation from taking a newer capture.
fn take_capture_if_owned<T>(
    active: &mut Option<T>,
    expected_session: Option<&str>,
    owner: impl FnOnce(&T) -> &str,
) -> Option<T> {
    if active
        .as_ref()
        .is_some_and(|item| expected_session.is_none_or(|session| owner(item) == session))
    {
        active.take()
    } else {
        None
    }
}

fn stop_meeting_sound_capture_runtime_owned(
    expected_session: Option<&str>,
) -> MeetingSoundCaptureStopReport {
    let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = store.try_lock() else {
        // A busy startup or poisoned owner is not a clean native Stop.
        return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status(
                "meeting_sound:state_lock_failed",
                "Meeting Sound capture cleanup ownership could not be verified.",
            ),
            message: "Meeting Sound capture owner is busy or unavailable during Stop. Retry Stop.".to_string(),
        };
    };

    // The original session remains under this canonical lock until its
    // capture thread AND session-scoped Silero producer both confirm release.
    if let Some(runtime) = guard.as_mut().filter(|runtime| {
        expected_session.is_none_or(|session| runtime.session_id == session)
    }) {
        let _ = runtime.stop_tx.send(());
        if runtime.join_failed {
            runtime.cleanup_pending = true;
            return MeetingSoundCaptureStopReport {
                ok: false,
                status: build_status_from_guard(guard.as_ref()),
                message: "Meeting Sound capture previously failed to join; its original session remains owned.".to_string(),
            };
        }
        if runtime.capture_thread.as_ref().is_some_and(|thread| {
            !audio_thread_finished_within(thread, AUDIO_THREAD_STOP_WAIT_BUDGET)
        }) {
            runtime.cleanup_pending = true;
            return MeetingSoundCaptureStopReport {
                ok: false,
                status: build_status_from_guard(guard.as_ref()),
                message: "Meeting Sound capture thread exit is unconfirmed; Retry Stop keeps the original owner.".to_string(),
            };
        }
        if runtime.capture_thread.take().is_some_and(|thread| thread.join().is_err()) {
            runtime.join_failed = true;
            runtime.cleanup_pending = true;
            return MeetingSoundCaptureStopReport {
                ok: false,
                status: build_status_from_guard(guard.as_ref()),
                message: "Meeting Sound capture thread join failed; the session remains owned and cannot be declared clean.".to_string(),
            };
        }
        // A previously joined capture thread may still have an unverified
        // Silero producer. Retry Stop repeats only producer cleanup, not join.
        let producer_cleared = if let Some(session_id) = expected_session {
            clear_finalized_incoming_utterance_producer_for_session(session_id)
        } else {
            clear_finalized_incoming_utterance_producer()
        };
        if !producer_cleared {
            runtime.cleanup_pending = true;
            return MeetingSoundCaptureStopReport {
                ok: false,
                status: build_status_from_guard(guard.as_ref()),
                message: "Meeting Sound capture thread stopped, but its Silero producer cleanup is unverified. Retry Stop retains the owner.".to_string(),
            };
        }
    }

    // Only an already-verified owner may leave this store. Exact-session
    // admission prevents a stale incoming activation from taking a newer one.
    let released = take_capture_if_owned(
        &mut guard,
        expected_session,
        |runtime| runtime.session_id.as_str(),
    );
    if let Some(released) = released {
        return MeetingSoundCaptureStopReport {
            ok: true,
            status: inactive_status(
                "meeting_sound:stopped",
                "Matching Meeting Sound capture and producer ownership were verified released.",
            ),
            message: format!("Meeting Sound capture stopped for session {}.", released.session_id),
        };
    }

    let cleared = if let Some(session_id) = expected_session {
        clear_finalized_incoming_utterance_producer_for_session(session_id)
    } else {
        clear_finalized_incoming_utterance_producer()
    };
    let foreign_active = guard.is_some();
    MeetingSoundCaptureStopReport {
        ok: cleared,
        status: build_status_from_guard(guard.as_ref()),
        message: if !cleared {
            "Meeting Sound producer cleanup could not be verified.".to_string()
        } else if foreign_active {
            "Requested session owns no capture; the newer Meeting Sound stream was preserved.".to_string()
        } else {
            "No matching Meeting Sound capture stream required cleanup.".to_string()
        },
    }
}

// Native Meeting Stop/ExitRequested must not infer a clean idle session
// while an orphan Meeting Sound capture (including a timed-out Stop thread)
// still owns this store. This read is nonblocking and conservative on
// contention/poison; it never opens a device or mutates the capture owner.
pub fn inactive_meeting_sound_capture_may_need_stop() -> bool {
    let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    store.try_lock().map(|guard| guard.is_some()).unwrap_or(true)
}

// Called only by the canonical no-snapshot Meeting Stop. Read the exact old
// capture ID from the existing store; do not issue an unscoped Stop against a
// capture that might belong to another session or startup transaction.
pub fn finish_orphaned_meeting_sound_capture_without_session() -> MeetingSoundCaptureStopReport {
    let idle = || {
        let report = latest_runtime_session_state();
        !report.has_active_session && report.snapshot.is_none()
            && report.blocker == "runtime_session:no_active_session"
    };
    if !idle() {
        return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status(
                "meeting_sound:runtime_owner_unverified",
                "No-snapshot Meeting Sound cleanup requires a verified idle runtime.",
            ),
            message: "Meeting Sound orphan cleanup cannot claim a non-idle or unknown native session.".to_string(),
        };
    }
    let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    let old_session = match store.try_lock() {
        Ok(guard) => guard.as_ref().map(|capture| capture.session_id.clone()),
        Err(_) => return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status("meeting_sound:owner_busy", "Meeting Sound capture owner is not verifiable."),
            message: "Meeting Sound orphan owner is busy or unavailable; Retry Stop.".to_string(),
        },
    };
    if !idle() {
        return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status("meeting_sound:runtime_owner_changed", "Runtime owner changed before capture cleanup."),
            message: "Meeting Sound orphan cleanup was cancelled because native ownership changed.".to_string(),
        };
    }
    let result = if let Some(session_id) = old_session.as_deref() {
        stop_meeting_sound_capture_runtime_for_session(session_id)
    } else {
        MeetingSoundCaptureStopReport {
            ok: true,
            status: inactive_status("meeting_sound:not_active", "No orphan Meeting Sound capture owns native resources."),
            message: "No orphan Meeting Sound capture required cleanup.".to_string(),
        }
    };
    if !idle() {
        return MeetingSoundCaptureStopReport {
            ok: false,
            status: inactive_status("meeting_sound:runtime_owner_changed", "Runtime owner changed during capture cleanup."),
            message: "Meeting Sound orphan release cannot be verified after native ownership changed.".to_string(),
        };
    }
    result
}

pub fn meeting_sound_capture_status() -> MeetingSoundCaptureStatus {
    let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
    match store.lock() {
        Ok(guard) => build_status_from_guard(guard.as_ref()),
        Err(_) => inactive_status(
            "meeting_sound:state_lock_failed",
            "Meeting Sound capture status is temporarily unavailable.",
        ),
    }
}

fn incoming_output_conflicts_with_virtual_tts(
    selected_output: Option<&str>,
    virtual_playback_device: &str,
) -> bool {
    selected_output == Some(virtual_playback_device)
}

fn run_capture_thread(
    session_id: &str,
    virtual_playback_device: &str,
    frames_received: Arc<AtomicU64>,
    suppressed_frames: Arc<AtomicU64>,
    suppression: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
    stop_rx: mpsc::Receiver<()>,
    ready_tx: &mpsc::SyncSender<Result<MeetingSoundReady, String>>,
) -> Result<(), String> {
    let host = cpal::default_host();
    let device = select_output_device(&host)?;
    let device_name = device.description().map(|description| description.name().to_owned()).ok();
    if incoming_output_conflicts_with_virtual_tts(device_name.as_deref(), virtual_playback_device) {
        return Err("meeting_sound:incoming_equals_virtual_tts_output".to_string());
    }
    let supported = device
        .default_output_config()
        .map_err(|error| format!("Selected Meeting Sound endpoint has no usable output mix config: {error}"))?;
    let sample_format = supported.sample_format();
    let stream_config = supported.config();
    let sample_rate_hz = stream_config.sample_rate;
    let channels = stream_config.channels;

    super::finalized_utterance::start_finalized_incoming_silero(session_id, sample_rate_hz)?;
    if !bind_finalized_incoming_capture_errors(session_id, Arc::clone(&callback_error_epoch)) {
        return Err("meeting_sound:discontinuity_binding_failed".to_string());
    }
    let stream = build_loopback_stream(
        session_id,
        &device,
        &stream_config,
        sample_format,
        frames_received,
        suppressed_frames,
        suppression,
        callback_errors,
        callback_error_epoch,
    )?;
    stream
        .play()
        .map_err(|error| format!("Failed to start Meeting Sound WASAPI loopback stream: {error}"))?;

    ready_tx
        .send(Ok(MeetingSoundReady {
            device_name,
            sample_rate_hz,
            channels,
            sample_format: format!("{sample_format:?}"),
            started_unix_ms: current_unix_ms(),
        }))
        .map_err(|error| format!("Failed to report Meeting Sound loopback readiness: {error}"))?;

    let _ = stop_rx.recv();
    drop(stream);
    // Old callback teardown must never discard another session's VAD producer.
    if !clear_finalized_incoming_utterance_producer_for_session(session_id) {
        return Err("silero:cleanup_pending".to_string());
    }
    Ok(())
}

fn build_loopback_stream(
    session_id: &str,
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    frames_received: Arc<AtomicU64>,
    suppressed_frames: Arc<AtomicU64>,
    suppression: Arc<AtomicU64>,
    callback_errors: Arc<Mutex<Vec<String>>>,
    callback_error_epoch: Arc<AtomicU64>,
) -> Result<cpal::Stream, String> {
    let channels = config.channels;
    let sample_rate_hz = config.sample_rate;

    macro_rules! build_stream {
        ($sample:ty, $convert:path) => {{
            let frames = Arc::clone(&frames_received);
            let suppressed = Arc::clone(&suppressed_frames);
            let suppression_flag = Arc::clone(&suppression);
            let capture_session = session_id.to_string();
            let errors = Arc::clone(&callback_errors);
            let error_epoch = Arc::clone(&callback_error_epoch);
            let mut mono_scratch = Vec::<f32>::new();
            device
                .build_input_stream(
                    *config,
                    move |data: &[$sample], _| {
                        let frame_count = frame_count(data.len(), channels);
                        frames.fetch_add(frame_count, Ordering::Relaxed);
                        let suppression_epoch = suppression_flag.load(Ordering::Acquire);
                        if suppression_epoch & 1 != 0 {
                            suppressed.fetch_add(frame_count, Ordering::Relaxed);
                            // The suppression owner resets the speech boundary
                            // once on activation and again on deactivation.
                            // Never acquire the VAD mutex for each suppressed frame.
                            return;
                        }
                        convert_and_downmix(data, channels, &mut mono_scratch, $convert);
                        observe_scoped_incoming_mono_f32_samples(
                            &mono_scratch, sample_rate_hz, &capture_session, &suppression_flag, suppression_epoch,
                        );
                    },
                    move |error| {
                        error_epoch.fetch_add(1, Ordering::AcqRel);
                        push_callback_error(&errors, error);
                    },
                    None,
                )
                .map_err(|error| error.to_string())
        }};
    }

    match sample_format {
        cpal::SampleFormat::F32 => {
            let frames = Arc::clone(&frames_received);
            let suppressed = Arc::clone(&suppressed_frames);
            let suppression_flag = Arc::clone(&suppression);
            let capture_session = session_id.to_string();
            let errors = Arc::clone(&callback_errors);
            let error_epoch = Arc::clone(&callback_error_epoch);
            let mut mono_scratch = Vec::<f32>::new();
            device
                .build_input_stream(
                    *config,
                    move |data: &[f32], _| {
                        let count = frame_count(data.len(), channels);
                        frames.fetch_add(count, Ordering::Relaxed);
                        let suppression_epoch = suppression_flag.load(Ordering::Acquire);
                        if suppression_epoch & 1 != 0 {
                            suppressed.fetch_add(count, Ordering::Relaxed);
                            return;
                        }
                        if channels <= 1 {
                            observe_scoped_incoming_mono_f32_samples(
                                data, sample_rate_hz, &capture_session, &suppression_flag, suppression_epoch,
                            );
                        } else {
                            downmix_f32_into(data, channels, &mut mono_scratch);
                            observe_scoped_incoming_mono_f32_samples(
                            &mono_scratch, sample_rate_hz, &capture_session, &suppression_flag, suppression_epoch,
                        );
                        }
                    },
                    move |error| {
                        error_epoch.fetch_add(1, Ordering::AcqRel);
                        push_callback_error(&errors, error);
                    },
                    None,
                )
                .map_err(|error| error.to_string())
        }
        cpal::SampleFormat::I16 => build_stream!(i16, pcm_i16),
        cpal::SampleFormat::I32 => build_stream!(i32, pcm_i32),
        cpal::SampleFormat::I64 => build_stream!(i64, pcm_i64),
        cpal::SampleFormat::U8 => build_stream!(u8, pcm_u8),
        other => Err(format!(
            "Selected Meeting Sound output mix format is not supported by the current loopback conversion boundary: {other:?}"
        )),
    }
}

fn select_output_device(host: &cpal::Host) -> Result<cpal::Device, String> {
    let configured = load_settings()
        .audio
        .output_device_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    if let Some(requested_name) = configured {
        let devices = host
            .output_devices()
            .map_err(|error| format!("Meeting Sound endpoints could not be enumerated: {error}"))?;
        let resolved = resolve_unique_named_device(devices, &requested_name, |device| device.description().map(|description| description.name().to_owned()).ok())
            .map_err(|_| format!(
                "Configured Meeting Sound endpoint '{requested_name}' is ambiguous. Incoming will not bind to an arbitrary output."
            ))?;
        return resolved.ok_or_else(|| format!(
            "Configured Meeting Sound endpoint '{requested_name}' is unavailable. TranslateIT will not silently switch to another output endpoint."
        ));
    }

    host.default_output_device()
        .ok_or_else(|| "No Windows default Meeting Sound output endpoint was found.".to_string())
}

fn capture_owner_running(owner: &MeetingSoundCaptureRuntime) -> bool {
    !owner.cleanup_pending && !owner.join_failed
        && owner.capture_thread.as_ref().is_some_and(|thread| !thread.is_finished())
}

fn build_status_from_guard(runtime: Option<&MeetingSoundCaptureRuntime>) -> MeetingSoundCaptureStatus {
    build_status_with_capture_health(
        runtime,
        runtime.map_or(0, |_| super::finalized_utterance::finalized_pcm_drop_count(true)),
        runtime.and_then(|_| super::finalized_utterance::finalized_speech_fault(true)),
    )
}

fn build_status_with_capture_health(
    runtime: Option<&MeetingSoundCaptureRuntime>,
    pcm_drop_count: u64,
    speech_fault: Option<String>,
) -> MeetingSoundCaptureStatus {
    match runtime {
        Some(runtime) => {
            let errors = runtime
                .callback_errors
                .lock()
                .ok()
                .map(|guard| guard.clone())
                .unwrap_or_default();
            let running = capture_owner_running(runtime);
            MeetingSoundCaptureStatus {
                stream_active: running,
                session_id: Some(runtime.session_id.clone()),
                device_name: runtime.device_name.clone(),
                sample_rate_hz: (runtime.sample_rate_hz != 0).then_some(runtime.sample_rate_hz),
                channels: (runtime.channels != 0).then_some(runtime.channels),
                sample_format: (!runtime.sample_format.is_empty()).then_some(runtime.sample_format.clone()),
                started_unix_ms: Some(runtime.started_unix_ms),
                active_age_ms: Some(current_unix_ms().saturating_sub(runtime.started_unix_ms)),
                frames_received: runtime.frames_received.load(Ordering::Relaxed),
                suppressed_frames: runtime.suppressed_frames.load(Ordering::Relaxed),
                suppression_active: runtime.suppression.load(Ordering::Acquire) & 1 != 0,
                callback_error_count: runtime.callback_error_epoch.load(Ordering::Acquire)
                    .min(usize::MAX as u64) as usize,
                latest_callback_error: errors.last().cloned(),
                pcm_drop_count,
                blocker: if runtime.cleanup_pending {
                    "meeting_sound:cleanup_pending".to_string()
                } else if !running {
                    "meeting_sound:thread_not_running".to_string()
                } else {
                    speech_fault.unwrap_or_default()
                },
                note: if runtime.cleanup_pending {
                    "Meeting Sound thread exit is unconfirmed; old session ownership remains reserved until Retry Stop succeeds.".to_string()
                } else if !running {
                    "Meeting Sound capture thread is not running. Optional incoming audio is unavailable.".to_string()
                } else {
                    "Meeting Sound capture owns one Windows output-loopback stream for the current Meeting session. Actual device audio and suppression behavior require Windows runtime proof.".to_string()
                },
            }
        }
        None => inactive_status("meeting_sound:not_active", "Meeting Sound capture is not active."),
    }
}

fn finish_failed_meeting_sound_start(
    store: &mut Option<MeetingSoundCaptureRuntime>,
    mut runtime: MeetingSoundCaptureRuntime,
    blocker: &str,
    message: &str,
) -> MeetingSoundCaptureStartReport {
    let _ = runtime.stop_tx.send(());
    if !runtime.capture_thread.as_ref().is_some_and(|thread| {
        audio_thread_finished_within(thread, AUDIO_THREAD_STOP_WAIT_BUDGET)
    }) {
        runtime.cleanup_pending = true;
        *store = Some(runtime);
        return MeetingSoundCaptureStartReport {
            ok: false,
            status: build_status_from_guard(store.as_ref()),
            message: format!("{message} Capture exit is not confirmed; Retry Stop before another Start."),
        };
    }
    let joined = runtime.capture_thread.take().is_some_and(|thread| thread.join().is_ok());
    runtime.join_failed |= !joined;
    let producer_cleared =
        clear_finalized_incoming_utterance_producer_for_session(&runtime.session_id);
    if !joined || !producer_cleared {
        runtime.cleanup_pending = true;
        *store = Some(runtime);
        return MeetingSoundCaptureStartReport {
            ok: false,
            status: build_status_from_guard(store.as_ref()),
            message: format!("{message} Capture or Silero producer cleanup remains unverified; Retry Stop."),
        };
    }
    blocked_start(blocker, message)
}

fn blocked_start(blocker: &str, message: &str) -> MeetingSoundCaptureStartReport {
    MeetingSoundCaptureStartReport {
        ok: false,
        status: inactive_status(blocker, message),
        message: message.to_string(),
    }
}

fn inactive_status(blocker: &str, note: &str) -> MeetingSoundCaptureStatus {
    MeetingSoundCaptureStatus {
        stream_active: false,
        session_id: None,
        device_name: None,
        sample_rate_hz: None,
        channels: None,
        sample_format: None,
        started_unix_ms: None,
        active_age_ms: None,
        frames_received: 0,
        suppressed_frames: 0,
        suppression_active: false,
        callback_error_count: 0,
        latest_callback_error: None,
        pcm_drop_count: 0,
        blocker: blocker.to_string(),
        note: note.to_string(),
    }
}

fn frame_count(sample_count: usize, channels: u16) -> u64 {
    (sample_count / usize::from(channels.max(1))) as u64
}

fn push_callback_error(callback_errors: &Arc<Mutex<Vec<String>>>, error: cpal::Error) {
    if let Ok(mut errors) = callback_errors.try_lock() {
        errors.push(error.to_string());
        if errors.len() > 20 {
            errors.remove(0);
        }
    }
}

fn current_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod isolation_tests {
    use super::{audio_thread_finished_within, incoming_output_conflicts_with_virtual_tts};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn capture_status_separates_native_errors_from_pcm_loss() {
        use super::*;
        let (stop_tx, _) = mpsc::channel();
        let (release, wait) = mpsc::channel::<()>();
        let mut runtime = MeetingSoundCaptureRuntime {
            stop_tx, capture_thread: Some(thread::spawn(move || { let _ = wait.recv(); })), cleanup_pending: false, join_failed: false,
            session_id: "incoming-test".into(),
            device_name: None, sample_rate_hz: 48_000, channels: 1, sample_format: "f32".into(),
            started_unix_ms: current_unix_ms(), frames_received: Arc::new(AtomicU64::new(48_000)),
            suppressed_frames: Arc::new(AtomicU64::new(0)), suppression: Arc::new(AtomicU64::new(0)),
            callback_errors: Arc::new(Mutex::new(Vec::new())),
            callback_error_epoch: Arc::new(AtomicU64::new(0)),
        };
        let status = build_status_with_capture_health(Some(&runtime), 4, None);
        assert_eq!(status.callback_error_count, 0, "PCM loss is not a native stream error");
        assert_eq!(status.latest_callback_error, None);
        assert_eq!(status.pcm_drop_count, 4);
        assert!(status.stream_active);
        runtime.callback_error_epoch.store(1, Ordering::Release);
        runtime.callback_errors.lock().unwrap().push("native loopback error".into());
        let status = build_status_with_capture_health(Some(&runtime), 4, Some("silero:pcm_poisoned".into()));
        assert_eq!(status.callback_error_count, 1);
        assert_eq!(status.latest_callback_error.as_deref(), Some("native loopback error"));
        assert_eq!(status.pcm_drop_count, 4);
        assert_eq!(status.blocker, "silero:pcm_poisoned");
        release.send(()).unwrap();
        runtime.capture_thread.take().unwrap().join().unwrap();
        let stopped = build_status_with_capture_health(Some(&runtime), 4, None);
        assert!(!stopped.stream_active);
        assert_eq!(stopped.blocker, "meeting_sound:thread_not_running");
        assert_eq!(build_status_with_capture_health(None, 4, None).pcm_drop_count, 0);
    }

    #[test]
    fn contended_meeting_sound_owner_is_not_reported_as_clean_for_close() {
        use super::*;
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
        let held = store.lock().expect("Meeting Sound capture test lock");
        assert!(inactive_meeting_sound_capture_may_need_stop(),
            "native ExitRequested cannot certify a contended capture store");
        drop(held);
    }

    #[test]
    fn failed_capture_join_retains_old_session_and_rejects_unverified_orphan_stop() {
        use super::*;
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = crate::engine::runtime_state::clear_runtime_session_state();
        let store = MEETING_SOUND_CAPTURE_RUNTIME.get_or_init(|| Mutex::new(None));
        let (stop_tx, _) = mpsc::channel();
        {
            let mut guard = store.lock().expect("canonical Sound owner");
            assert!(guard.is_none(), "previous test must release Sound owner");
            *guard = Some(MeetingSoundCaptureRuntime {
                stop_tx,
                capture_thread: Some(thread::spawn(|| panic!("simulated Sound capture panic"))),
                cleanup_pending: false,
                join_failed: false,
                session_id: "old-meeting-sound".to_string(),
                device_name: None,
                sample_rate_hz: 0,
                channels: 0,
                sample_format: String::new(),
                started_unix_ms: current_unix_ms(),
                frames_received: Arc::new(AtomicU64::new(0)),
                suppressed_frames: Arc::new(AtomicU64::new(0)),
                suppression: Arc::new(AtomicU64::new(0)),
                callback_errors: Arc::new(Mutex::new(Vec::new())),
                callback_error_epoch: Arc::new(AtomicU64::new(0)),
            });
        }
        let result = stop_meeting_sound_capture_runtime_for_session("old-meeting-sound");
        assert!(!result.ok);
        assert_eq!(result.status.session_id.as_deref(), Some("old-meeting-sound"));
        assert_eq!(result.status.blocker, "meeting_sound:cleanup_pending");
        let repeated = finish_orphaned_meeting_sound_capture_without_session();
        assert!(!repeated.ok, "Retry Stop cannot forget a failed native capture join");
        {
            let guard = store.lock().expect("Sound attribution retained");
            let owner = guard.as_ref().expect("failed owner must not disappear");
            assert!(owner.join_failed);
            assert!(owner.capture_thread.is_none());
            assert!(owner.cleanup_pending);
        }

        let mic = crate::engine::runtime_state::begin_mic_test_session();
        assert!(mic.blocker.is_empty());
        let generation = mic.snapshot.expect("Mic Test owns audio").generation;
        assert!(!finish_orphaned_meeting_sound_capture_without_session().ok,
            "no-snapshot cleanup must not claim an active Mic Test's resources");
        assert_eq!(
            crate::engine::runtime_state::clear_runtime_session_if_generation(generation).blocker,
            "runtime_session:cleared",
        );
        // Fixture only: real failed-join ownership remains fail-closed.
        let _ = store.lock().expect("release controlled fixture").take();
    }

    #[test]
    fn loopback_thread_exit_stays_unconfirmed_at_timeout() {
        let (release, blocked) = mpsc::channel::<()>();
        let thread = thread::spawn(move || { let _ = blocked.recv(); });
        assert!(!audio_thread_finished_within(&thread, Duration::ZERO));
        release.send(()).expect("release loopback fixture");
        assert!(audio_thread_finished_within(&thread, Duration::from_secs(2)));
        thread.join().expect("loopback fixture joined");
    }

    #[test]
    fn stopped_activation_does_not_take_new_session_capture() {
        use super::take_capture_if_owned;
        use std::sync::Mutex;

        // Local store: exercises the production decision without global CPAL.
        let mut live = crate::engine::runtime_state::RuntimeSessionSnapshot {
            started_unix_ms: 0,
            owner_id: crate::engine::runtime_state::APPLICATION_MEETING_OWNER_ID.to_string(),
            session_id: "new-meeting".to_string(),
            generation: 42,
            authority_active: true,
            phase: "live".to_string(),
            live_capture_stream_active: true,
            safe_to_stop: true,
            note: String::new(),
        };
        assert!(super::capture_start_owner_matches(Some(&live), "new-meeting"));
        assert!(!super::capture_start_owner_matches(Some(&live), "old-meeting"));
        assert!(!super::capture_start_owner_matches(None, "new-meeting"));
        live.authority_active = false;
        assert!(!super::capture_start_owner_matches(Some(&live), "new-meeting"));
        live.authority_active = true;
        live.phase = "stopping".to_string();
        assert!(!super::capture_start_owner_matches(Some(&live), "new-meeting"));
        live.phase = "live".to_string();
        live.owner_id = crate::engine::runtime_state::MIC_TEST_OWNER_ID.to_string();
        assert!(!super::capture_start_owner_matches(Some(&live), "new-meeting"));

        let state = Mutex::new(Some("new-meeting".to_string()));
        let mut guard = state.lock().unwrap();
        assert!(take_capture_if_owned(
            &mut guard, Some("old-meeting"), String::as_str,
        ).is_none());
        assert_eq!(guard.as_deref(), Some("new-meeting"));
        assert!(state.try_lock().is_err(), "owner lock still held");
        assert_eq!(
            take_capture_if_owned(&mut guard, Some("new-meeting"), String::as_str),
            Some("new-meeting".to_string())
        );
        *guard = Some("another-meeting".to_string());
        assert_eq!(
            take_capture_if_owned(&mut guard, None, String::as_str),
            Some("another-meeting".to_string())
        );
    }

    #[test]
    fn stereo_f32_downmix_reuses_capacity_and_sanitizes_samples() {
        let mut scratch = Vec::with_capacity(64);
        let original_capacity = scratch.capacity();
        for _ in 0..64 {
            super::downmix_f32_into(
                &[1.0, -1.0, f32::NAN, 0.5, f32::INFINITY, -1.0],
                2, &mut scratch,
            );
            assert_eq!(scratch, vec![0.0, 0.25, -0.5]);
            assert_eq!(scratch.capacity(), original_capacity);
        }
        super::downmix_f32_into(&[0.3, -0.3, 0.5], 1, &mut scratch);
        assert_eq!(scratch, vec![0.3, -0.3, 0.5]);
    }

    #[test]
    fn optional_incoming_never_binds_to_virtual_tts_render_endpoint() {
        assert!(incoming_output_conflicts_with_virtual_tts(
            Some("CABLE Input (VB-Audio Virtual Cable)"),
            "CABLE Input (VB-Audio Virtual Cable)",
        ));
        assert!(!incoming_output_conflicts_with_virtual_tts(
            Some("Headset Output"),
            "CABLE Input (VB-Audio Virtual Cable)",
        ));
        assert!(!incoming_output_conflicts_with_virtual_tts(
            None,
            "CABLE Input (VB-Audio Virtual Cable)",
        ));
    }
}
