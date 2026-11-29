use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::engine::audio::device_selection::resolve_unique_named_device;
use crate::engine::audio::{original_voice_pcm, AUDIO_THREAD_STOP_WAIT_BUDGET};
use crate::engine::audio::pcm::{output_i16, output_u16};
use crate::engine::runtime_state::{runtime_generation_is_authoritative, runtime_generation_matches_epoch};

#[path = "meeting_output_runtime/audio_format.rs"]
mod audio_format;
#[path = "meeting_output_runtime/original.rs"]
mod original;

pub use original::{start_original_voice_output, stop_original_voice_output, original_voice_output_healthy};
pub(crate) use original::{inactive_original_output_may_need_stop, finish_orphaned_original_output_without_session};

use audio_format::{
    decode_wav_bytes, decode_wav_file, delivery_deadline_ms,
    prepare_output_samples, prepare_owned_output_samples, read_bounded_open_wav,
};

const MAX_MEETING_OUTPUT_WAV_BYTES: u64 = 32 * 1024 * 1024;
const MAX_OUTPUT_CHANNELS: u16 = 8;
const MAX_OUTPUT_SAMPLE_RATE_HZ: u32 = 192_000;
const MIN_OUTPUT_SAMPLE_RATE_HZ: u32 = 8_000;
const FUNCTIONAL_OUTPUT_PROBE_TIMEOUT_MS: u64 = 2_000;
const FUNCTIONAL_OUTPUT_PROBE_FRAMES: usize = 128;
pub(crate) const MAX_DELIVERY_DEADLINE_MS: u64 = 120_000;
const MIN_DELIVERY_DEADLINE_MS: u64 = 10_000;
const DELIVERY_CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Decode the already-owned TTS probe WAV with the same bounded RIFF
/// decoder and resampler used by delivery; never use this for live PCM.
// Offline quality fixtures must already be canonical mono PCM16 at 16 kHz.
// Decode the exact verified bytes; never resample or copy decoded PCM.
#[cfg(all(test, windows))]
pub(crate) fn decode_quality_asr_pcm(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let source = audio_format::decode_pcm16_wav_bytes(bytes)?;
    if source.channels != 1 || source.sample_rate_hz != 16_000
        || !(4_800..=960_000).contains(&source.samples.len()) {
        return Err("asr:quality_pcm_format_invalid".into());
    }
    Ok(source.samples)
}

pub(crate) fn decode_functional_probe_asr_pcm(file: File) -> Result<Vec<f32>, String> {
    let source = decode_wav_bytes(&read_bounded_open_wav(file)?)?;
    let frames = source.samples.len() / usize::from(source.channels);
    let target_frames = (frames as u128 * 16_000).div_ceil(u128::from(source.sample_rate_hz));
    if !(4_800..=960_000).contains(&target_frames) {
        return Err("asr:probe_pcm_length_invalid".into());
    }
    prepare_output_samples(&source, 16_000, 1)
}

/// Decode the exact WAV that will be listened to in native My Voice Review.
#[cfg(windows)]
pub(crate) fn decode_native_review_pcm(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let source = audio_format::decode_pcm16_wav_bytes(bytes)?;
    if source.channels != 1 || source.sample_rate_hz != 44_100
        || !(13_230..=1_323_000).contains(&source.samples.len()) {
        return Err("native_voice:review_pcm_format_invalid".into());
    }
    Ok(source.samples)
}

/// The selected built-in reference is already SHA-256 verified by the
/// voice selection owner. Reuse the canonical WAV decoder and existing
/// anti-aliased FFT resampler, not a second decoder or a linear downsample.
#[cfg(windows)]
pub(crate) fn decode_native_voice_source(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let source = audio_format::decode_pcm16_wav_bytes(bytes)?;
    if source.channels != 1 || source.sample_rate_hz != 32_000
        || !(32_000 * 3..=32_000 * 30).contains(&source.samples.len()) {
        return Err("native_voice:reference_format_invalid".into());
    }
    Ok(source.samples)
}

#[cfg(windows)]
pub(crate) fn decode_native_voice_reference(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let source = decode_native_voice_source(bytes)?;
    prepare_native_voice_reference(&source)
}

#[cfg(windows)]
pub(crate) fn prepare_native_voice_reference(source: &[f32]) -> Result<Vec<f32>, String> {
    if !(32_000 * 3..=32_000 * 30).contains(&source.len())
        || source.iter().any(|sample| !sample.is_finite() || sample.abs() > 1.0) {
        return Err("native_voice:reference_format_invalid".into());
    }
    let pcm = crate::engine::audio::guided_take::resample_mono_fft(source, 32_000, 16_000)?;
    if !(16_000 * 3..=16_000 * 30).contains(&pcm.len())
        || pcm.iter().any(|sample| !sample.is_finite() || sample.abs() > 1.0)
        || !pcm.iter().any(|sample| sample.abs() >= 0.0001) {
        return Err("native_voice:reference_pcm_invalid".into());
    }
    Ok(pcm)
}

fn current_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn stream_start_to_first_audio_ms(start: Instant, first: Option<Instant>) -> Option<u64> {
    first.and_then(|instant| instant.checked_duration_since(start))
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
}

fn projected_unix_ms(anchor: Instant, anchor_unix_ms: u128, target: Instant) -> u128 {
    target
        .checked_duration_since(anchor)
        .map(|delta| anchor_unix_ms.saturating_add(delta.as_millis()))
        .unwrap_or(anchor_unix_ms)
}

#[derive(Debug, Clone)]
pub struct MeetingOutputDeliveryReport {
    pub ok: bool,
    pub execution_attempted: bool,
    pub first_playback_at: Option<Instant>,
    pub first_playback_unix_ms: Option<u128>,
    pub stream_build_ms: Option<u64>,
    pub stream_start_to_first_audio_ms: Option<u64>,
    pub blocker: String,
}

#[derive(Clone)]
struct MeetingOutputCancelControl {
    generation: u64,
    cancel_requested: Arc<AtomicBool>,
    // Reuse the delivery's completion channel to wake the owner on cancel.
    completion_tx: mpsc::SyncSender<Duration>,
}

#[derive(Clone)]
struct PreparedMeetingOutputDevice {
    name: String,
    device: cpal::Device,
}

static MEETING_OUTPUT_CANCEL_CONTROL: OnceLock<Mutex<Option<MeetingOutputCancelControl>>> =
    OnceLock::new();
// Notification only: the existing control remains the sole stream owner.
static MEETING_OUTPUT_RELEASED: Condvar = Condvar::new();
static PREPARED_MEETING_OUTPUT_DEVICE: OnceLock<Mutex<Option<PreparedMeetingOutputDevice>>> =
    OnceLock::new();

fn cancel_control() -> &'static Mutex<Option<MeetingOutputCancelControl>> {
    MEETING_OUTPUT_CANCEL_CONTROL.get_or_init(|| Mutex::new(None))
}

fn prepared_output_device_store() -> &'static Mutex<Option<PreparedMeetingOutputDevice>> {
    PREPARED_MEETING_OUTPUT_DEVICE.get_or_init(|| Mutex::new(None))
}

fn find_output_device(requested_name: &str) -> Result<cpal::Device, String> {
    let requested_name = requested_name.trim();
    if requested_name.is_empty() {
        return Err("meeting_output:selected_output_device_missing".to_string());
    }

    let host = cpal::default_host();
    let devices = host
        .output_devices()
        .map_err(|_| "meeting_output:output_device_enumeration_failed".to_string())?;
    resolve_unique_named_device(devices, requested_name, |device| device.description().map(|description| description.name().to_owned()).ok())
        .map_err(|_| "meeting_output:selected_output_device_ambiguous".to_string())?
        .ok_or_else(|| "meeting_output:selected_output_device_unavailable".to_string())
}

pub fn prepare_meeting_output_device(requested_name: &str) -> Result<(), String> {
    let requested_name = requested_name.trim();
    let device = find_output_device(requested_name)?;
    let config = device
        .default_output_config()
        .map_err(|_| "meeting_output:default_output_config_unavailable".to_string())?;
    let channels = config.channels();
    let sample_rate = config.sample_rate();
    if channels == 0 || channels > MAX_OUTPUT_CHANNELS {
        return Err("meeting_output:unsupported_output_channel_count".to_string());
    }
    if !(MIN_OUTPUT_SAMPLE_RATE_HZ..=MAX_OUTPUT_SAMPLE_RATE_HZ).contains(&sample_rate) {
        return Err("meeting_output:unsupported_output_sample_rate".to_string());
    }
    match config.sample_format() {
        cpal::SampleFormat::F32 | cpal::SampleFormat::I16 | cpal::SampleFormat::U16 => {}
        other => {
            return Err(format!(
                "meeting_output:unsupported_output_sample_format:{other:?}"
            ))
        }
    }

    let mut prepared = prepared_output_device_store()
        .lock()
        .map_err(|_| "meeting_output:prepared_device_state_lock_failed".to_string())?;
    *prepared = Some(PreparedMeetingOutputDevice {
        name: requested_name.to_string(),
        device,
    });
    Ok(())
}

fn prepared_output_device(requested_name: &str) -> Result<cpal::Device, String> {
    let requested_name = requested_name.trim();
    let prepared = prepared_output_device_store()
        .lock()
        .map_err(|_| "meeting_output:prepared_device_state_lock_failed".to_string())?;
    let Some(prepared) = prepared.as_ref() else {
        return Err("meeting_output:prepared_output_device_missing".to_string());
    };
    if prepared.name != requested_name {
        return Err("meeting_output:prepared_output_device_mismatch".to_string());
    }
    Ok(prepared.device.clone())
}

pub fn clear_prepared_meeting_output_device() {
    if let Ok(mut prepared) = prepared_output_device_store().lock() {
        *prepared = None;
    }
}

struct PlaybackCursor {
    samples: Vec<f32>,
    index: usize,
    completed: bool,
    first_playback_signalled: bool,
    completion_tx: mpsc::SyncSender<Duration>,
    first_playback_tx: mpsc::SyncSender<Instant>,
    cancel_requested: Arc<AtomicBool>,
    callback_failed: Arc<AtomicBool>,
    generation: u64,
    source_epoch: Option<u64>,
    sample_rate_hz: u32,
    channels: u16,
}

// Copy the bounded available prefix and silence only the unused tail.
// Conversion and index advancement retain the existing interleaved sample order.
fn write_playback_buffer<T: Copy>(
    source: &[f32],
    target: &mut [T],
    convert: &impl Fn(f32) -> T,
) -> usize {
    let count = source.len().min(target.len());
    let (audio, silence) = target.split_at_mut(count);
    for (slot, sample) in audio.iter_mut().zip(&source[..count]) {
        *slot = convert(*sample);
    }
    if !silence.is_empty() {
        silence.fill(convert(0.0));
    }
    count
}

impl PlaybackCursor {
    fn fill<T: Copy>(
        &mut self,
        data: &mut [T],
        callback_info: &cpal::OutputCallbackInfo,
        convert: impl Fn(f32) -> T,
    ) {
        // A device fault can occur while the native stream is still issuing
        // callbacks. The sticky per-stream fault must silence subsequent PCM.
        if self.discard_on_device_error(data, &convert) {
            return;
        }
        let cancelled = self.cancel_requested.load(Ordering::Acquire)
            || original_voice_pcm::is_output_muted(self.generation)
            || !runtime_generation_is_authoritative(self.generation)
            || self.source_epoch.is_some_and(|epoch|
                !original_voice_pcm::translated_epoch_matches(self.generation, epoch));
        if cancelled {
            self.cancel_requested.store(true, Ordering::Release);
            data.fill(convert(0.0));
            self.signal_complete(Duration::ZERO);
            return;
        }

        if !self.first_playback_signalled && !data.is_empty() && self.index < self.samples.len() {
            self.signal_first_playback(callback_info);
        }
        let copied = write_playback_buffer(&self.samples[self.index..], data, &convert);
        self.index += copied;

        // The device may report a failure during this callback buffer. Do
        // not submit that already-prepared buffer after the fault is known.
        if self.discard_on_device_error(data, &convert) {
            return;
        }

        // Stop, Mute or source switching may race the initial callback gate.
        // Recheck the callback-safe atomics before publishing this buffer;
        // never send an entire in-flight buffer belonging to a revoked source.
        if self.cancel_requested.load(Ordering::Acquire)
            || !runtime_generation_matches_epoch(self.generation)
            || original_voice_pcm::is_output_muted(self.generation)
            || self.source_epoch.is_some_and(|epoch|
                !original_voice_pcm::translated_epoch_matches(self.generation, epoch))
        {
            data.fill(convert(0.0));
            self.cancel_requested.store(true, Ordering::Release);
            self.signal_complete(Duration::ZERO);
            return;
        }
        if self.index >= self.samples.len() {
            let frames = data.len() / usize::from(self.channels.max(1));
            let tail = if self.sample_rate_hz == 0 {
                Duration::ZERO
            } else {
                Duration::from_secs_f64(frames as f64 / self.sample_rate_hz as f64)
            };
            self.signal_complete(tail);
        }
    }

    fn discard_on_device_error<T: Copy>(
        &mut self,
        data: &mut [T],
        convert: &impl Fn(f32) -> T,
    ) -> bool {
        if !self.callback_failed.load(Ordering::Acquire) {
            return false;
        }
        data.fill(convert(0.0));
        // If a normal completion was already queued, the sticky error flag
        // still determines failure; this signal must never block CPAL.
        self.signal_complete(Duration::ZERO);
        true
    }

    fn signal_first_playback(&mut self, callback_info: &cpal::OutputCallbackInfo) {
        if self.first_playback_signalled {
            return;
        }
        self.first_playback_signalled = true;
        let timestamp = callback_info.timestamp();
        let playback_delay = timestamp
            .playback
            .saturating_duration_since(timestamp.callback);
        let callback_at = Instant::now();
        let predicted_playback_at = callback_at
            .checked_add(playback_delay)
            .unwrap_or(callback_at);
        let _ = self.first_playback_tx.try_send(predicted_playback_at);
    }

    fn signal_complete(&mut self, tail: Duration) {
        if !self.completed {
            self.completed = true;
            let _ = self.completion_tx.try_send(tail);
        }
    }
}

// CPAL's error callback may run when completion is already queued. The
// persistent error flag is the authority: a full channel must never turn a
// device failure into a successful completion. No callback-side mutex or
// error-string allocation is required.
fn signal_output_callback_failure(
    failed: &AtomicBool,
    completion_tx: &mpsc::SyncSender<Duration>,
) {
    failed.store(true, Ordering::Release);
    let _ = completion_tx.try_send(Duration::ZERO);
}

// Report completion only when CPAL actually called back with audio and no
// cancellation, callback failure, or missing completion was observed.
// Native callback delivery is not proof of remote meeting-app reception.
fn output_completion_blocker(
    cancelled: bool,
    callback_failed: bool,
    completed: bool,
    first_audio_callback: bool,
) -> Option<&'static str> {
    if cancelled {
        Some("meeting_output:cancelled")
    } else if callback_failed {
        Some("meeting_output:stream_callback_failed")
    } else if !completed {
        Some("meeting_output:delivery_deadline_exceeded")
    } else if !first_audio_callback {
        Some("meeting_output:first_audio_callback_missing")
    } else {
        None
    }
}

fn build_output_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    samples: Vec<f32>,
    cancel_requested: Arc<AtomicBool>,
    generation: u64,
    source_epoch: Option<u64>,
    completion_tx: mpsc::SyncSender<Duration>,
    first_playback_tx: mpsc::SyncSender<Instant>,
    callback_failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let make_cursor = |tx: mpsc::SyncSender<Duration>| PlaybackCursor {
        samples,
        index: 0,
        completed: false,
        first_playback_signalled: false,
        completion_tx: tx,
        first_playback_tx: first_playback_tx.clone(),
        cancel_requested: Arc::clone(&cancel_requested),
        callback_failed: Arc::clone(&callback_failed),
        generation,
        source_epoch,
        sample_rate_hz: config.sample_rate,
        channels: config.channels,
    };

    match sample_format {
        cpal::SampleFormat::F32 => {
            let mut cursor = make_cursor(completion_tx.clone());
            let errors = Arc::clone(&callback_failed);
            let error_tx = completion_tx.clone();
            device
                .build_output_stream(
                    *config,
                    move |data: &mut [f32], info| cursor.fill(data, info, |value| value),
                    move |_error| {
                        signal_output_callback_failure(&errors, &error_tx);
                    },
                    None,
                )
                .map_err(|_| "meeting_output:stream_build_failed".to_string())
        }
        cpal::SampleFormat::I16 => {
            let mut cursor = make_cursor(completion_tx.clone());
            let errors = Arc::clone(&callback_failed);
            let error_tx = completion_tx.clone();
            device
                .build_output_stream(
                    *config,
                    move |data: &mut [i16], info| {
                        cursor.fill(data, info, output_i16)
                    },
                    move |_error| {
                        signal_output_callback_failure(&errors, &error_tx);
                    },
                    None,
                )
                .map_err(|_| "meeting_output:stream_build_failed".to_string())
        }
        cpal::SampleFormat::U16 => {
            let mut cursor = make_cursor(completion_tx.clone());
            let errors = Arc::clone(&callback_failed);
            let error_tx = completion_tx.clone();
            device
                .build_output_stream(
                    *config,
                    move |data: &mut [u16], info| {
                        cursor.fill(data, info, output_u16)
                    },
                    move |_error| {
                        signal_output_callback_failure(&errors, &error_tx);
                    },
                    None,
                )
                .map_err(|_| "meeting_output:stream_build_failed".to_string())
        }
        _ => Err("meeting_output:unsupported_output_sample_format".to_string()),
    }
}

pub fn probe_prepared_meeting_output_device_functionally(
    requested_name: &str,
    generation: u64,
) -> Result<(), String> {
    if !runtime_generation_is_authoritative(generation) {
        return Err("meeting_output:functional_probe_generation_not_authoritative".to_string());
    }

    let device = prepared_output_device(requested_name)?;
    let supported = device
        .default_output_config()
        .map_err(|_| "meeting_output:functional_probe_default_config_unavailable".to_string())?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if config.channels == 0 || config.channels > MAX_OUTPUT_CHANNELS {
        return Err("meeting_output:functional_probe_unsupported_channel_count".to_string());
    }
    if !(MIN_OUTPUT_SAMPLE_RATE_HZ..=MAX_OUTPUT_SAMPLE_RATE_HZ).contains(&config.sample_rate) {
        return Err("meeting_output:functional_probe_unsupported_sample_rate".to_string());
    }

    // The probe must prove the native endpoint can actually build, start, and invoke
    // its callback without emitting speech. Zero-valued frames are sufficient: C5
    // verifies endpoint execution, not meeting-app reception or audible content.
    let sample_count = usize::from(config.channels).saturating_mul(FUNCTIONAL_OUTPUT_PROBE_FRAMES);
    let samples = vec![0.0_f32; sample_count];
    let cancel_requested = Arc::new(AtomicBool::new(false));
    let (completion_tx, _completion_rx) = mpsc::sync_channel(1);
    let (first_playback_tx, first_playback_rx) = mpsc::sync_channel(1);
    let callback_failed = Arc::new(AtomicBool::new(false));
    let stream = build_output_stream(
        &device,
        &config,
        sample_format,
        samples,
        cancel_requested,
        generation,
        None,
        completion_tx,
        first_playback_tx,
        Arc::clone(&callback_failed),
    )?;
    stream
        .play()
        .map_err(|_| "meeting_output:functional_probe_stream_start_failed".to_string())?;

    let callback =
        first_playback_rx.recv_timeout(Duration::from_millis(FUNCTIONAL_OUTPUT_PROBE_TIMEOUT_MS));
    let still_authoritative = runtime_generation_is_authoritative(generation);
    drop(stream);

    if !still_authoritative {
        return Err("meeting_output:functional_probe_generation_revoked".to_string());
    }
    if callback_failed.load(Ordering::Acquire) {
        return Err("meeting_output:functional_probe_callback_failed".to_string());
    }
    match callback {
        Ok(_) => Ok(()),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            Err("meeting_output:functional_probe_callback_timeout".to_string())
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err("meeting_output:functional_probe_callback_disconnected".to_string())
        }
    }
}

fn install_cancel_control(
    generation: u64, source_epoch: Option<u64>, completion_tx: mpsc::SyncSender<Duration>,
) -> Result<Arc<AtomicBool>, String> {
    let mut guard = cancel_control()
        .lock()
        .map_err(|_| "meeting_output:cancel_state_lock_failed".to_string())?;
    // Recheck authority at the final admission point. Stop may have revoked
    // this generation while the WAV was decoding or being resampled, before
    // there was an output control for Stop to cancel.
    if !runtime_generation_is_authoritative(generation) {
        return Err("meeting_output:generation_not_authoritative".to_string());
    }
    // Source cutover and late admission are ordered by this same control
    // mutex. A delivery that missed cancellation cannot open on Original.
    if original_voice_pcm::is_original_active(generation)
        || source_epoch.is_some_and(|epoch| !original_voice_pcm::translated_epoch_matches(generation, epoch))
    {
        return Err("meeting_output:source_switched".to_string());
    }
    // A cancelled stream still owns its control until its native stream is
    // dropped. Replacing it would let the old stream clear the new control
    // (both carry the same generation) and hide new output from Stop.
    if guard.is_some() {
        return Err("meeting_output:delivery_already_active".to_string());
    }
    let cancel_requested = Arc::new(AtomicBool::new(false));
    *guard = Some(MeetingOutputCancelControl {
        generation,
        cancel_requested: Arc::clone(&cancel_requested),
        completion_tx,
    });
    Ok(cancel_requested)
}

fn clear_cancel_control(generation: u64) {
    if let Ok(mut guard) = cancel_control().lock() {
        if guard.as_ref().map(|value| value.generation) == Some(generation) {
            *guard = None;
            MEETING_OUTPUT_RELEASED.notify_all();
        }
    }
}

// The control must remain installed until the native stream has been dropped,
// including when stream.play() itself fails. Stop must never lose its owner.
fn release_output_stream<T>(stream: T, generation: u64) {
    drop(stream);
    clear_cancel_control(generation);
}

pub fn cancel_meeting_output_for_generation(generation: u64) -> bool {
    let Ok(guard) = cancel_control().lock() else {
        return false;
    };
    let Some(control) = guard.as_ref() else {
        return true;
    };
    if control.generation != generation {
        return true;
    }
    control.cancel_requested.store(true, Ordering::Release);
    // A full channel already contains a wake. Never block the Stop caller.
    let _ = control.completion_tx.try_send(Duration::ZERO);
    true
}

// Only source cutover waits here. Stop and Mute keep their prompt
// cancellation signal; canonical Stop still verifies full playback join.
fn wait_for_output_release(generation: u64, budget: Duration) -> bool {
    let started = Instant::now();
    let Ok(mut guard) = cancel_control().lock() else { return false; };
    loop {
        match guard.as_ref() {
            None => return true,
            Some(control) if control.generation != generation => return false,
            Some(_) => {}
        }
        let remaining = budget.saturating_sub(started.elapsed());
        if remaining.is_zero() { return false; }
        let Ok((next, _)) = MEETING_OUTPUT_RELEASED.wait_timeout(guard, remaining) else {
            return false;
        };
        guard = next;
    }
}

pub(crate) fn confirm_translated_output_released_for_source_switch(generation: u64) -> bool {
    // Called only after source epoch revocation and explicit cancellation.
    // A cleared control means stream drop (or failed pre-stream admission)
    // finished; never interpret the cancellation signal alone as release.
    wait_for_output_release(generation, AUDIO_THREAD_STOP_WAIT_BUDGET)
}

// Native callbacks and explicit cancellation signal the same channel.
// Retain bounded authority checks as a fallback if no signal arrives.
// Returning Timeout for cancellation is intentional: the caller's cancellation
// flag / revoked generation owns the final blocker classification.
fn wait_for_output_completion(
    receiver: &mpsc::Receiver<Duration>,
    deadline: Duration,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Duration, mpsc::RecvTimeoutError> {
    let started = Instant::now();
    loop {
        if cancelled() {
            return Err(mpsc::RecvTimeoutError::Timeout);
        }
        let remaining = deadline.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(mpsc::RecvTimeoutError::Timeout);
        }
        match receiver.recv_timeout(remaining.min(DELIVERY_CANCEL_POLL_INTERVAL)) {
            Ok(tail) => return Ok(tail),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(mpsc::RecvTimeoutError::Disconnected);
            }
        }
    }
}

// The final device callback may enqueue up to one callback buffer of audio.
// Wait only while this generation still owns playback: Stop must not wait a
// full tail interval when an output stream has already been cancelled.
fn wait_for_output_tail(
    receiver: &mpsc::Receiver<Duration>, tail: Duration,
    mut interrupted: impl FnMut() -> bool,
) -> bool {
    let bounded = tail.min(Duration::from_secs(1));
    let started = Instant::now();
    loop {
        if interrupted() {
            return false;
        }
        let remaining = bounded.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return !interrupted();
        }
        // The same delivery channel carries cancel/device-error wakes.
        // Preserve the short fallback bound for authority changes with no
        // explicit signal (e.g. unavailable runtime state).
        match receiver.recv_timeout(remaining.min(DELIVERY_CANCEL_POLL_INTERVAL)) {
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn blocked(blocker: &str, execution_attempted: bool) -> MeetingOutputDeliveryReport {
    MeetingOutputDeliveryReport {
        ok: false,
        execution_attempted,
        first_playback_at: None,
        first_playback_unix_ms: None,
        stream_build_ms: None,
        stream_start_to_first_audio_ms: None,
        blocker: blocker.to_string(),
    }
}

// Both sources reach one device delivery owner. The legacy WAV input still
// owns the admitted file; native ZONOS3 supplies its owned mono F32 buffer.
const NATIVE_VOICE_SAMPLE_RATE_HZ: u32 = 44_100;
const MAX_NATIVE_VOICE_SAMPLES: usize = 44_100 * 60;

enum MeetingAudioInput<'a> {
    Path(&'a str),
    Opened(File),
    NativePcm(Vec<f32>),
}

fn decode_meeting_audio_input(input: MeetingAudioInput<'_>) -> Result<audio_format::DecodedWav, String> {
    match input {
        MeetingAudioInput::Path(path) => decode_wav_file(Path::new(path)),
        MeetingAudioInput::Opened(file) => {
            let bytes = read_bounded_open_wav(file)?;
            decode_wav_bytes(&bytes)
        }
        MeetingAudioInput::NativePcm(samples) => {
            if samples.is_empty() || samples.len() > MAX_NATIVE_VOICE_SAMPLES {
                return Err("meeting_output:native_pcm_invalid".into());
            }
            let mut has_signal = false;
            let mut has_variation = false;
            let first = samples[0];
            for &sample in &samples {
                let level = sample.abs();
                if !sample.is_finite() || level > 1.0 {
                    return Err("meeting_output:native_pcm_invalid".into());
                }
                has_signal |= level >= 0.0001;
                has_variation |= sample != first;
            }
            // Match native admission without a second scan or heuristic
            // silence/clipping threshold at the playback boundary.
            if !has_signal || (samples.len() > 1 && !has_variation) {
                return Err("meeting_output:native_pcm_invalid".into());
            }
            Ok(audio_format::DecodedWav {
                sample_rate_hz: NATIVE_VOICE_SAMPLE_RATE_HZ,
                channels: 1,
                samples,
            })
        }
    }
}

/// The caller must already own the native voice receipt for this exact turn.
/// The PCM buffer is moved through the same source-epoch/device/Stop fences.
pub(crate) fn deliver_meeting_output_native_pcm_for_source(
    samples: Vec<f32>, selected_output_device: Option<&str>, generation: u64, source_epoch: u64,
) -> MeetingOutputDeliveryReport {
    deliver_meeting_output_inner(
        MeetingAudioInput::NativePcm(samples), selected_output_device, generation, Some(source_epoch),
    )
}

pub(crate) fn deliver_meeting_output_open_wav_for_source(
    source_audio_file: File, selected_output_device: Option<&str>, generation: u64, source_epoch: u64,
) -> MeetingOutputDeliveryReport {
    deliver_meeting_output_inner(
        MeetingAudioInput::Opened(source_audio_file), selected_output_device,
        generation, Some(source_epoch),
    )
}
pub fn deliver_meeting_output_wav_for_source(
    source_audio_path: &str, selected_output_device: Option<&str>, generation: u64, source_epoch: u64,
) -> MeetingOutputDeliveryReport {
    deliver_meeting_output_inner(
        MeetingAudioInput::Path(source_audio_path), selected_output_device, generation, Some(source_epoch),
    )
}
pub fn deliver_meeting_output_wav(
    source_audio_path: &str, selected_output_device: Option<&str>, generation: u64,
) -> MeetingOutputDeliveryReport {
    if !runtime_generation_is_authoritative(generation) {
        return blocked("meeting_output:generation_not_authoritative", false);
    }
    // Capture the translated epoch at entry even for the historical adapter.
    // A missing epoch is never permission to play across a source cutover.
    let Some(epoch) = original_voice_pcm::translated_epoch(generation) else {
        return blocked("meeting_output:source_switched", false);
    };
    deliver_meeting_output_inner(
        MeetingAudioInput::Path(source_audio_path), selected_output_device, generation, Some(epoch),
    )
}
fn deliver_meeting_output_inner(
    input: MeetingAudioInput<'_>, selected_output_device: Option<&str>, generation: u64, source_epoch: Option<u64>,
) -> MeetingOutputDeliveryReport {
    if !runtime_generation_is_authoritative(generation) {
        return blocked("meeting_output:generation_not_authoritative", false);
    }
    if source_epoch.is_some_and(|epoch| !original_voice_pcm::translated_epoch_matches(generation, epoch)) {
        return blocked("meeting_output:source_switched", false);
    }
    let Some(output_name) = selected_output_device
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return blocked("meeting_output:selected_output_device_missing", false);
    };

    let source = match decode_meeting_audio_input(input) {
        Ok(value) => value,
        Err(blocker) => {
            return blocked(&blocker, false)
        }
    };
    let device = match prepared_output_device(output_name) {
        Ok(value) => value,
        Err(blocker) => {
            return blocked(&blocker, false)
        }
    };
    let supported = match device.default_output_config() {
        Ok(value) => value,
        Err(_) => {
            return blocked("meeting_output:default_output_config_unavailable", false)
        }
    };
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    // Reuse the already-owned native PCM allocation when the existing
    // conversion can safely fit; otherwise use the same bounded resampler.
    let samples = match prepare_owned_output_samples(source, config.sample_rate, config.channels) {
        Ok(value) => value,
        Err(blocker) => return blocked(&blocker, false),
    };
    let sample_count = samples.len();
    if sample_count == 0 {
        return blocked("meeting_output:prepared_audio_empty", false);
    }

    if source_epoch.is_some_and(|epoch| !original_voice_pcm::translated_epoch_matches(generation, epoch)) {
        return blocked("meeting_output:source_switched", false);
    }
    let delivery_started_at = Instant::now();
    let delivery_started_unix_ms = current_unix_ms();
    let (completion_tx, completion_rx) = mpsc::sync_channel(1);
    let cancel_requested = match install_cancel_control(generation, source_epoch, completion_tx.clone()) {
        Ok(value) => value,
        Err(blocker) => {
            return blocked(&blocker, false)
        }
    };
    // If Stop raced with admission, do not create a new CPAL stream for a
    // generation whose output authority has already been revoked.
    if cancel_requested.load(Ordering::Acquire)
        || !runtime_generation_is_authoritative(generation)
    {
        clear_cancel_control(generation);
        return blocked("meeting_output:cancelled", false);
    }
    let (first_playback_tx, first_playback_rx) = mpsc::sync_channel(1);
    let callback_failed = Arc::new(AtomicBool::new(false));
    let stream_build_started_at = Instant::now();
    let stream = match build_output_stream(
        &device,
        &config,
        sample_format,
        samples,
        Arc::clone(&cancel_requested),
        generation,
        source_epoch,
        completion_tx,
        first_playback_tx,
        Arc::clone(&callback_failed),
    ) {
        Ok(value) => value,
        Err(blocker) => {
            clear_cancel_control(generation);
            return blocked(&blocker, false);
        }
    };
    let stream_build_ms = stream_build_started_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    // Stop may also arrive while build_output_stream is opening the device.
    if cancel_requested.load(Ordering::Acquire)
        || !runtime_generation_is_authoritative(generation)
    {
        drop(stream);
        clear_cancel_control(generation);
        return blocked("meeting_output:cancelled", false);
    }
    let stream_started_at = Instant::now();
    if stream.play().is_err() {
        release_output_stream(stream, generation);
        return blocked("meeting_output:stream_start_failed", true);
    }

    let deadline = Duration::from_millis(delivery_deadline_ms(
        sample_count,
        config.channels,
        config.sample_rate,
    ));
    let is_cancelled = || {
        if !runtime_generation_is_authoritative(generation)
            || original_voice_pcm::is_output_muted(generation)
            || source_epoch.is_some_and(|epoch|
                !original_voice_pcm::translated_epoch_matches(generation, epoch))
        {
            cancel_requested.store(true, Ordering::Release);
        }
        cancel_requested.load(Ordering::Acquire)
    };
    let completion = wait_for_output_completion(&completion_rx, deadline, is_cancelled);
    let callback_failed_before_tail = callback_failed.load(Ordering::Acquire);
    let first_playback_at = first_playback_rx.try_recv().ok();
    let stream_start_to_first_audio_ms =
        stream_start_to_first_audio_ms(stream_started_at, first_playback_at);
    let first_playback_unix_ms = first_playback_at
        .map(|instant| projected_unix_ms(delivery_started_at, delivery_started_unix_ms, instant));
    let cancelled = is_cancelled();

    match completion {
        Ok(tail) if !cancelled && !callback_failed_before_tail => {
            let _ = wait_for_output_tail(&completion_rx, tail, || {
                is_cancelled() || callback_failed.load(Ordering::Acquire)
            });
        }
        Ok(_) => {}
        Err(_) => {
            cancel_requested.store(true, Ordering::Release);
        }
    }
    release_output_stream(stream, generation);

    // Cancellation and callback errors can arrive while the final buffered
    // audio drains. A pre-tail snapshot must never report their output as OK.
    let cancelled_after_tail = is_cancelled();
    let callback_failed_after_tail = callback_failed.load(Ordering::Acquire);
    if let Some(blocker) = output_completion_blocker(
        cancelled_after_tail,
        callback_failed_before_tail || callback_failed_after_tail,
        completion.is_ok(),
        first_playback_at.is_some(),
    ) {
        let mut report = blocked(blocker, true);
        report.first_playback_at = first_playback_at;
        report.first_playback_unix_ms = first_playback_unix_ms;
        report.stream_build_ms = Some(stream_build_ms);
        report.stream_start_to_first_audio_ms = stream_start_to_first_audio_ms;
        return report;
    }

    MeetingOutputDeliveryReport {
        ok: true,
        execution_attempted: true,
        first_playback_at,
        first_playback_unix_ms,
        stream_build_ms: Some(stream_build_ms),
        stream_start_to_first_audio_ms,
        blocker: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        decode_meeting_audio_input, decode_wav_bytes, decode_wav_file, delivery_deadline_ms,
        prepare_output_samples, projected_unix_ms, MeetingAudioInput,
        stream_start_to_first_audio_ms, wait_for_output_completion, wait_for_output_tail,
        install_cancel_control, clear_cancel_control, cancel_meeting_output_for_generation,
        wait_for_output_release,
        cancel_control, release_output_stream, signal_output_callback_failure,
        output_completion_blocker, write_playback_buffer, PlaybackCursor,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};



    #[test]
    fn playback_buffer_preserves_partial_progress_and_format_silence() {
        let source = [-1.0_f32, 0.25, 1.0];
        let mut first = [9.0_f32; 2];
        let copied = write_playback_buffer(&source, &mut first, &|value| value);
        assert_eq!(copied, 2);
        assert_eq!(first, [-1.0, 0.25]);

        let mut last = [9.0_f32; 3];
        assert_eq!(write_playback_buffer(&source[copied..], &mut last, &|value| value), 1);
        assert_eq!(last, [1.0, 0.0, 0.0]);

        let mut idle = [0_u16; 3];
        let unsigned = |value: f32| (((value.clamp(-1.0, 1.0) + 1.0) * 0.5)
            * u16::MAX as f32).round() as u16;
        assert_eq!(write_playback_buffer(&[], &mut idle, &unsigned), 0);
        assert_eq!(idle, [32_768; 3]);
        assert_eq!(write_playback_buffer(&source, &mut [], &unsigned), 0);
        assert_eq!(write_playback_buffer(&source[..2], &mut idle, &unsigned), 2);
        assert_eq!(idle, [0, 40_959, 32_768]);

        let mut signed = [1_i16; 4];
        let i16_pcm = |value: f32| (value.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        assert_eq!(write_playback_buffer(&source, &mut signed, &i16_pcm), 3);
        assert_eq!(signed, [-32_767, 8_192, 32_767, 0]);
    }

    #[test]
    fn device_error_discards_callback_buffer_without_claiming_stop() {
        let callback_failed = Arc::new(AtomicBool::new(false));
        let cancel_requested = Arc::new(AtomicBool::new(false));
        let (completion_tx, completion_rx) = mpsc::sync_channel(1);
        let (first_playback_tx, _first_playback_rx) = mpsc::sync_channel(1);
        let mut cursor = PlaybackCursor {
            samples: vec![0.7_f32, 0.8],
            index: 0,
            completed: false,
            first_playback_signalled: false,
            completion_tx: completion_tx.clone(),
            first_playback_tx,
            cancel_requested: Arc::clone(&cancel_requested),
            callback_failed: Arc::clone(&callback_failed),
            generation: 1,
            source_epoch: None,
            sample_rate_hz: 48_000,
            channels: 1,
        };
        let mut pcm = [0.7_f32, 0.8];
        assert!(!cursor.discard_on_device_error(&mut pcm, &|v| v));
        assert_eq!(pcm, [0.7, 0.8]);

        signal_output_callback_failure(&callback_failed, &completion_tx);
        assert!(cursor.discard_on_device_error(&mut pcm, &|v| v));
        assert_eq!(pcm, [0.0, 0.0], "no stale output after device failure");
        assert_eq!(completion_rx.try_recv(), Ok(Duration::ZERO));
        assert!(!cancel_requested.load(Ordering::Acquire),
            "a device fault must not be mistaken for explicit Stop");
        assert_eq!(
            output_completion_blocker(false, callback_failed.load(Ordering::Acquire), true, true),
            Some("meeting_output:stream_callback_failed"),
        );
    }
    #[test]
    fn native_error_is_sticky_even_when_completion_queue_is_already_full() {
        let failed = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel(1);
        tx.try_send(Duration::from_millis(12)).unwrap();
        signal_output_callback_failure(&failed, &tx);
        assert!(failed.load(Ordering::Acquire));
        assert_eq!(rx.try_recv(), Ok(Duration::from_millis(12)));
        // A normal cursor completion cannot hide an asynchronous device error.
        assert_eq!(
            output_completion_blocker(false, failed.load(Ordering::Acquire), true, true),
            Some("meeting_output:stream_callback_failed"),
        );
    }

    #[test]
    fn device_error_wakes_waiter_but_is_not_successful_playback() {
        let failed = AtomicBool::new(false);
        let (tx, rx) = mpsc::sync_channel(1);
        signal_output_callback_failure(&failed, &tx);
        let completion = wait_for_output_completion(&rx, Duration::from_secs(1), || false);
        assert_eq!(completion, Ok(Duration::ZERO));
        assert_eq!(
            output_completion_blocker(false, failed.load(Ordering::Acquire), completion.is_ok(), true),
            Some("meeting_output:stream_callback_failed"),
        );
    }

    #[test]
    fn callback_completion_requires_first_audio_and_live_authority() {
        assert_eq!(output_completion_blocker(false, false, true, false),
            Some("meeting_output:first_audio_callback_missing"));
        assert_eq!(output_completion_blocker(true, false, true, true),
            Some("meeting_output:cancelled"));
        assert_eq!(output_completion_blocker(false, false, false, true),
            Some("meeting_output:delivery_deadline_exceeded"));
        assert_eq!(output_completion_blocker(false, false, true, true), None);
    }
    #[test]
    fn revoked_generation_cannot_admit_late_audio_control() {
        use crate::engine::runtime_state::{
            begin_application_meeting_session, clear_runtime_session_state,
            revoke_runtime_session_authority,
        };
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = clear_runtime_session_state();
        let started = begin_application_meeting_session();
        let generation = started.snapshot.expect("Meeting generation").generation;

        // Reproduce Stop winning the race before the TTS WAV is prepared.
        let revoked = revoke_runtime_session_authority(generation, "audio admission test");
        assert!(revoked.snapshot.is_some());
        assert!(cancel_meeting_output_for_generation(generation));
        assert_eq!(
            install_cancel_control(generation, None, mpsc::sync_channel(1).0).unwrap_err(),
            "meeting_output:generation_not_authoritative",
        );
        let _ = clear_runtime_session_state();
    }

    #[test]
    fn cancelled_stream_keeps_its_control_until_explicit_release() {
        use crate::engine::runtime_state::{
            begin_application_meeting_session, clear_runtime_session_state,
        };
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = clear_runtime_session_state();
        let started = begin_application_meeting_session();
        let generation = started.snapshot.expect("Meeting generation").generation;

        let (tx, rx) = mpsc::sync_channel(1);
        let old = install_cancel_control(generation, None, tx).expect("first delivery owns control");
        assert!(cancel_meeting_output_for_generation(generation));
        assert!(old.load(Ordering::Acquire));
        assert_eq!(rx.try_recv(), Ok(Duration::ZERO), "Stop wakes delivery without a CPAL callback");
        assert_eq!(
            install_cancel_control(generation, None, mpsc::sync_channel(1).0).unwrap_err(),
            "meeting_output:delivery_already_active",
            "cancelled output must not allow a newer stream to overwrite its control",
        );
        assert!(!wait_for_output_release(generation, Duration::ZERO),
            "cancellation alone is not stream release");
        clear_cancel_control(generation);
        assert!(wait_for_output_release(generation, Duration::ZERO));
        assert!(
            install_cancel_control(generation, None, mpsc::sync_channel(1).0).is_ok(),
            "released control permits another authorized delivery",
        );
        clear_cancel_control(generation);
        let _ = clear_runtime_session_state();
    }

    #[test]
    fn original_cutover_rejects_late_translated_control() {
        use crate::engine::audio::original_voice_pcm;
        use crate::engine::runtime_state::{
            begin_application_meeting_session, clear_runtime_session_state,
        };
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = clear_runtime_session_state();
        let generation = begin_application_meeting_session().snapshot.unwrap().generation;
        original_voice_pcm::register_translated(generation).unwrap();
        let epoch = original_voice_pcm::translated_epoch(generation).unwrap();
        let original_epoch = original_voice_pcm::next_original_epoch(generation).unwrap();
        original_voice_pcm::begin(generation, original_epoch).unwrap();
        assert!(cancel_meeting_output_for_generation(generation));
        assert!(wait_for_output_release(generation, Duration::ZERO));
        assert_eq!(install_cancel_control(generation, Some(epoch), mpsc::sync_channel(1).0).unwrap_err(),
            "meeting_output:source_switched");
        assert_eq!(install_cancel_control(generation, None, mpsc::sync_channel(1).0).unwrap_err(),
            "meeting_output:source_switched");
        let legacy = super::deliver_meeting_output_wav("not-opened.wav", None, generation);
        assert_eq!(legacy.blocker, "meeting_output:source_switched");
        assert!(!legacy.execution_attempted);
        original_voice_pcm::stop(generation);
        let _ = clear_runtime_session_state();
    }

    #[test]
    fn output_control_stays_owned_until_stream_drop() {
        use crate::engine::runtime_state::{
            begin_application_meeting_session, clear_runtime_session_state,
        };
        use std::sync::Arc;

        struct StreamDropProbe {
            generation: u64,
            control_present_at_drop: Arc<AtomicBool>,
        }
        impl Drop for StreamDropProbe {
            fn drop(&mut self) {
                let present = cancel_control()
                    .lock()
                    .ok()
                    .expect("output control lock")
                    .as_ref()
                    .map(|control| control.generation == self.generation)
                    .unwrap_or(false);
                self.control_present_at_drop.store(present, Ordering::Release);
            }
        }

        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = clear_runtime_session_state();
        let generation = begin_application_meeting_session()
            .snapshot
            .expect("Meeting generation")
            .generation;
        let _token = install_cancel_control(generation, None, mpsc::sync_channel(1).0).expect("control admitted");
        let observed = Arc::new(AtomicBool::new(false));
        release_output_stream(
            StreamDropProbe {
                generation,
                control_present_at_drop: Arc::clone(&observed),
            },
            generation,
        );
        assert!(observed.load(Ordering::Acquire));
        assert!(cancel_control().lock().ok().expect("output control lock").is_none());
        let _ = clear_runtime_session_state();
    }

    #[test]
    fn cancelled_output_wait_does_not_require_native_callback_to_wake() {
        // Keep sender alive: simulates a CPAL stream whose callback stopped
        // without signalling completion or disconnecting its channel.
        let (_tx, rx) = mpsc::sync_channel::<Duration>(1);
        let revoked = AtomicBool::new(false);
        let mut checks = 0;
        let result = wait_for_output_completion(
            &rx,
            Duration::from_secs(1),
            || {
                checks += 1;
                if checks == 2 {
                    revoked.store(true, Ordering::Release);
                }
                revoked.load(Ordering::Acquire)
            },
        );
        assert!(matches!(result, Err(mpsc::RecvTimeoutError::Timeout)));
        assert_eq!(checks, 2);
    }

    #[test]
    fn output_wait_preserves_completion_disconnect_and_deadline_contract() {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.try_send(Duration::from_millis(12)).unwrap();
        assert_eq!(
            wait_for_output_completion(&rx, Duration::from_secs(1), || false),
            Ok(Duration::from_millis(12)),
        );
        drop(tx);
        assert_eq!(
            wait_for_output_completion(&rx, Duration::from_secs(1), || false),
            Err(mpsc::RecvTimeoutError::Disconnected),
        );

        let (_pending_tx, pending_rx) = mpsc::sync_channel::<Duration>(1);
        assert_eq!(
            wait_for_output_completion(&pending_rx, Duration::ZERO, || false),
            Err(mpsc::RecvTimeoutError::Timeout),
        );
    }

    #[test]
    fn final_output_tail_checks_cancellation_during_drain() {
        let mut polls = 0;
        let (_tx, rx) = mpsc::sync_channel(1);
        let completed = wait_for_output_tail(&rx, Duration::from_secs(1), || {
            polls += 1;
            polls >= 2
        });
        assert!(!completed, "Stop must interrupt buffered playback tail");
        assert_eq!(polls, 2);
    }

    #[test]
    fn final_output_tail_checks_authority_even_for_zero_duration() {
        let mut polls = 0;
        let (_tx, rx) = mpsc::sync_channel(1);
        assert!(wait_for_output_tail(&rx, Duration::ZERO, || {
            polls += 1;
            false
        }));
        assert!(polls >= 2);
        assert!(!wait_for_output_tail(&rx, Duration::ZERO, || true));
    }

    #[test]
    fn stream_start_timing_uses_monotonic_time_and_has_no_synthetic_success() {
        let started = Instant::now();
        let first = started + Duration::from_millis(43);
        assert_eq!(stream_start_to_first_audio_ms(started, Some(first)), Some(43));
        assert_eq!(stream_start_to_first_audio_ms(started, None), None);
        assert_eq!(stream_start_to_first_audio_ms(first, Some(started)), None);
    }

    fn pcm16_wav(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let block_align = channels * 2;
        let byte_rate = sample_rate * u32::from(block_align);
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        wav
    }


    #[test]
    fn canonical_decoder_owns_exact_riff_boundary() {
        let audio = pcm16_wav(16_000, 1, &[0, 7_000]);
        assert_eq!(decode_wav_bytes(&audio).unwrap().samples.len(), 2);

        let mut excluded = audio.clone();
        excluded[4..8].copy_from_slice(&36u32.to_le_bytes());
        assert_eq!(
            decode_wav_bytes(&excluded).err().as_deref(),
            Some("meeting_output:wav_riff_size_mismatch"),
        );
        let mut appended = audio.clone();
        appended.extend_from_slice(b"foreign-payload");
        assert_eq!(
            decode_wav_bytes(&appended).err().as_deref(),
            Some("meeting_output:wav_riff_size_mismatch"),
        );
        let mut truncated = audio.clone();
        truncated.truncate(truncated.len() - 1);
        assert_eq!(
            decode_wav_bytes(&truncated).err().as_deref(),
            Some("meeting_output:wav_truncated"),
        );
        let mut invalid_size = audio;
        invalid_size[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            decode_wav_bytes(&invalid_size).err().as_deref(),
            Some("meeting_output:wav_riff_size_invalid"),
        );
    }

    #[test]
    fn functional_probe_decodes_owned_audio_to_bounded_mono_16khz() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "translateit-asr-probe-{}-{nonce}.wav", std::process::id(),
        ));
        let samples = vec![8192i16; 24_000 * 2];
        fs::write(&path, pcm16_wav(24_000, 2, &samples)).unwrap();
        let pcm = super::decode_functional_probe_asr_pcm(fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(pcm.len(), 16_000);
        assert!(pcm.iter().all(|sample| *sample == 0.25));
        fs::write(&path, pcm16_wav(16_000, 1, &[0; 4_799])).unwrap();
        assert_eq!(
            super::decode_functional_probe_asr_pcm(fs::File::open(&path).unwrap()).unwrap_err(),
            "asr:probe_pcm_length_invalid",
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn file_decoder_reads_a_bounded_valid_wav_without_second_path_open() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .expect("clock after epoch").as_nanos();
        let path = std::env::temp_dir().join(format!(
            "translateit-one-handle-{}-{nonce}.wav", std::process::id(),
        ));
        let wav = pcm16_wav(16_000, 1, &[0, 10_000, -10_000]);
        fs::write(&path, &wav).expect("write bounded WAV fixture");
        let decoded = decode_wav_file(&path).expect("decode via single opened handle");
        assert_eq!(decoded.samples.len(), 3);
        let mut appended = wav;
        appended.extend_from_slice(&[1, 2, 3, 4]);
        fs::write(&path, appended).expect("overwrite with extra bytes");
        assert_eq!(
            decode_wav_file(&path).err().as_deref(),
            Some("meeting_output:wav_riff_size_mismatch"),
        );
        fs::remove_file(path).expect("clean file fixture");
    }

    #[cfg(unix)]
    #[test]
    fn opened_decoder_handle_does_not_switch_after_path_replacement() {
        use std::fs;
        use super::audio_format::read_bounded_open_wav;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .expect("clock after epoch").as_nanos();
        let path = std::env::temp_dir().join(format!(
            "translateit-handle-replace-{}-{nonce}.wav", std::process::id(),
        ));
        let old_path = path.with_extension("retained");
        let initial = pcm16_wav(16_000, 1, &[1, 2, 3]);
        let replacement = pcm16_wav(16_000, 1, &[4, 5, 6]);
        fs::write(&path, &initial).expect("create original WAV");
        let opened = fs::File::open(&path).expect("pin original file handle");
        fs::rename(&path, &old_path).expect("rename original while handle lives");
        fs::write(&path, replacement).expect("replace pathname with another WAV");
        assert_eq!(
            read_bounded_open_wav(opened).expect("read pinned handle"),
            initial, "opened decoder handle must not follow a later pathname swap",
        );
        fs::remove_file(path).expect("remove replacement fixture");
        fs::remove_file(old_path).expect("remove retained original fixture");
    }


    #[cfg(unix)]
    #[test]
    fn held_queue_handle_decodes_original_after_same_size_path_replacement() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .expect("clock after epoch").as_nanos();
        let path = std::env::temp_dir().join(format!(
            "translateit-held-decoder-{}-{nonce}.wav", std::process::id(),
        ));
        let original_path = path.with_extension("retained");
        let original = pcm16_wav(16_000, 1, &[10_000, -10_000]);
        let replacement = pcm16_wav(16_000, 1, &[20_000, -20_000]);
        fs::write(&path, original).expect("write admitted WAV");
        let opened = fs::File::open(&path).expect("retain original file handle");
        fs::rename(&path, &original_path).expect("replace path after admission");
        fs::write(&path, replacement).expect("write different WAV with equal length");
        let decoded = decode_meeting_audio_input(MeetingAudioInput::Opened(opened))
            .expect("decode through pinned file handle");
        assert_eq!(decoded.samples.len(), 2);
        assert_eq!(decoded.samples[0], 10_000.0_f32 / 32768.0_f32);
        assert_eq!(decoded.samples[1], -10_000.0_f32 / 32768.0_f32);
        fs::remove_file(path).expect("remove replacement");
        fs::remove_file(original_path).expect("remove original");
    }

    #[cfg(windows)]
    #[test]
    fn native_voice_reference_uses_bounded_16khz_mono_contract() {
        let mut samples = vec![0i16; 32_000 * 3];
        for (i, sample) in samples.iter_mut().enumerate() {
            *sample = if i % 64 < 32 { 4096 } else { -4096 };
        }
        let wav = pcm16_wav(32_000, 1, &samples);
        let pcm = super::decode_native_voice_reference(&wav).expect("canonical reference");
        assert_eq!(pcm.len(), 16_000 * 3);
        assert!(pcm.iter().any(|value| value.abs() > 0.01));
        assert!(super::decode_native_voice_reference(&pcm16_wav(16_000, 1, &samples)).is_err());
        assert!(super::decode_native_voice_reference(&pcm16_wav(32_000, 1, &[0; 64])).is_err());
    }

    #[test]
    fn native_pcm_admission_moves_valid_audio_and_rejects_invalid_samples() {
        let samples = vec![0.0, 0.25, -0.5, 1.0];
        let allocation = samples.as_ptr();
        let decoded = decode_meeting_audio_input(MeetingAudioInput::NativePcm(samples))
            .expect("valid native voice PCM");
        assert_eq!(decoded.sample_rate_hz, 44_100);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.samples.as_ptr(), allocation);
        assert_eq!(decoded.samples, vec![0.0, 0.25, -0.5, 1.0]);
        for valid in [vec![-0.0001], vec![0.0, 0.0001], vec![1.0, -1.0],
                      vec![0.2, 0.200001]] {
            assert!(decode_meeting_audio_input(MeetingAudioInput::NativePcm(valid)).is_ok());
        }
        for invalid in [
            vec![], vec![0.0], vec![0.000099], vec![f32::NAN],
            vec![0.1, 1.1], vec![0.1, f32::INFINITY], vec![0.1, -1.1],
            vec![0.2; 16], vec![-1.0; 16],
        ] {
            assert_eq!(
                decode_meeting_audio_input(MeetingAudioInput::NativePcm(invalid)).err().as_deref(),
                Some("meeting_output:native_pcm_invalid"),
            );
        }
    }

    #[test]
    fn stale_native_pcm_delivery_cannot_reach_device() {
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = crate::engine::runtime_state::clear_runtime_session_state();
        let result = super::deliver_meeting_output_native_pcm_for_source(
            vec![0.25], Some("unused-test-output"), u64::MAX, 1,
        );
        assert!(!result.ok && !result.execution_attempted);
        assert_eq!(result.blocker, "meeting_output:generation_not_authoritative");
    }

    #[test]
    fn decodes_pcm16_and_resamples_to_output_channels() {
        let wav = pcm16_wav(22_050, 1, &[0, 8_000, -8_000, 0]);
        let decoded = decode_wav_bytes(&wav).expect("PCM16 fixture should decode");
        assert_eq!(decoded.sample_rate_hz, 22_050);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.samples.len(), 4);

        let prepared = prepare_output_samples(&decoded, 44_100, 2)
            .expect("bounded PCM16 output should prepare");
        assert_eq!(prepared.len(), 16);
        assert!(prepared.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    }

    #[test]
    fn output_resampling_rejects_expanded_audio_before_allocation() {
        // A valid 25s, 8kHz mono source expands to 38.4 million f32
        // samples at a supported 192kHz / 8-channel device configuration.
        let source = super::audio_format::DecodedWav {
            sample_rate_hz: 8_000,
            channels: 1,
            samples: vec![0.0; 200_000],
        };
        assert_eq!(
            prepare_output_samples(&source, 192_000, 8).unwrap_err(),
            "meeting_output:prepared_audio_too_large",
        );
    }

    #[test]
    fn delivery_deadline_is_bounded_and_duration_derived() {
        assert_eq!(delivery_deadline_ms(48_000 * 2, 2, 48_000), 10_000);
        assert_eq!(delivery_deadline_ms(48_000 * 2 * 80, 2, 48_000), 120_000);
    }

    #[test]
    fn rejects_non_wav_bytes() {
        assert!(decode_wav_bytes(b"not a wav").is_err());
    }

    #[test]
    fn predicted_playback_unix_time_uses_monotonic_delta() {
        let anchor = Instant::now();
        let predicted = anchor + Duration::from_millis(37);
        assert_eq!(projected_unix_ms(anchor, 10_000, predicted), 10_037);
    }
}
