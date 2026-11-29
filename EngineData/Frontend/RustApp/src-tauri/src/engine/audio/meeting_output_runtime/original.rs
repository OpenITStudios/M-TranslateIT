//! Original microphone playback through the same prepared VB-CABLE render endpoint.
//! The original stream is only alive while the user selects Original; the
//! translated WAV output and its existing CPAL delivery remain the other source.

use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::engine::audio::{audio_thread_finished_within, original_voice_pcm};
use crate::engine::audio::pcm::{output_i16, output_u16};
use crate::engine::runtime_state::{latest_runtime_session_state, runtime_generation_is_authoritative};

use super::{prepared_output_device, MAX_OUTPUT_CHANNELS, MAX_OUTPUT_SAMPLE_RATE_HZ, MIN_OUTPUT_SAMPLE_RATE_HZ};

const START_TIMEOUT: Duration = Duration::from_secs(3);
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

struct OriginalOutput {
    generation: u64,
    stop_tx: SyncSender<()>,
    thread: Option<JoinHandle<()>>,
    join_failed: bool,
    callback_failed: Arc<AtomicBool>,
}

impl OriginalOutput {
    fn healthy(&self) -> bool {
        !self.join_failed && !self.callback_failed.load(Ordering::Acquire)
            && self.thread.as_ref().is_some_and(|thread| !thread.is_finished())
    }

    // Only join a confirmed finished thread. A panic consumes the handle,
    // not the original ownership or evidence of failed cleanup.
    fn join_within(&mut self, budget: Duration) -> bool {
        if self.join_failed { return false; }
        if self.thread.as_ref().is_some_and(|thread| !audio_thread_finished_within(thread, budget)) {
            return false;
        }
        if !self.thread.take().is_some_and(|thread| thread.join().is_ok()) {
            self.join_failed = true;
            return false;
        }
        true
    }
}

static OUTPUT: OnceLock<Mutex<Option<OriginalOutput>>> = OnceLock::new();

fn output() -> &'static Mutex<Option<OriginalOutput>> {
    OUTPUT.get_or_init(|| Mutex::new(None))
}

fn run(
    device_name: &str,
    generation: u64,
    source_epoch: u64,
    stop_rx: mpsc::Receiver<()>,
    ready_tx: SyncSender<Result<(), String>>,
    callback_failed: Arc<AtomicBool>,
) {
    let result = (|| -> Result<cpal::Stream, String> {
        let device = prepared_output_device(device_name)?;
        let supported = device.default_output_config()
            .map_err(|_| "original_voice:output_config_unavailable".to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        if config.channels == 0 || config.channels > MAX_OUTPUT_CHANNELS
            || !(MIN_OUTPUT_SAMPLE_RATE_HZ..=MAX_OUTPUT_SAMPLE_RATE_HZ).contains(&config.sample_rate)
        {
            return Err("original_voice:unsupported_output_configuration".into());
        }

        let channels = config.channels;
        let rate = config.sample_rate;
        // Callback receipts need no owned error text. The stream owner maps
        // the static blocker into the existing String result off callback.
        let (callback_tx, callback_rx) = mpsc::sync_channel::<Result<(), &'static str>>(1);
        let failure_tx = callback_tx.clone();
        let failure_state = Arc::clone(&callback_failed);
        let error_cb = move |_error: cpal::Error| {
            failure_state.store(true, Ordering::Release);
            let _ = failure_tx.try_send(Err("original_voice:stream_callback_failed"));
        };
        let stream = match format {
            cpal::SampleFormat::F32 => {
                let output_failed = Arc::clone(&callback_failed);
                let confirmation = callback_tx.clone();
                let mut first_callback = true;
                device.build_output_stream(
                config,
                move |samples: &mut [f32], _| {
                    if first_callback && !samples.is_empty() {
                        first_callback = false;
                        let _ = confirmation.try_send(Ok(()));
                    }
                    if output_failed.load(Ordering::Acquire) {
                        samples.fill(0.0_f32);
                        return;
                    }
                    original_voice_pcm::try_render_native(
                        samples, rate, channels, generation, source_epoch,
                        0.0_f32, |sample| sample,
                    );
                },
                error_cb,
                None,
            )
            },
            cpal::SampleFormat::I16 => {
                let output_failed = Arc::clone(&callback_failed);
                let confirmation = callback_tx.clone();
                let mut first_callback = true;
                device.build_output_stream(
                config,
                move |samples: &mut [i16], _| {
                    if first_callback && !samples.is_empty() {
                        first_callback = false;
                        let _ = confirmation.try_send(Ok(()));
                    }
                    if output_failed.load(Ordering::Acquire) {
                        samples.fill(0_i16);
                        return;
                    }
                    original_voice_pcm::try_render_native(
                        samples, rate, channels, generation, source_epoch,
                        0_i16, output_i16,
                    );
                },
                error_cb,
                None,
            )
            },
            cpal::SampleFormat::U16 => {
                let output_failed = Arc::clone(&callback_failed);
                let confirmation = callback_tx.clone();
                let mut first_callback = true;
                device.build_output_stream(
                config,
                move |samples: &mut [u16], _| {
                    if first_callback && !samples.is_empty() {
                        first_callback = false;
                        let _ = confirmation.try_send(Ok(()));
                    }
                    if output_failed.load(Ordering::Acquire) {
                        samples.fill(u16::MAX / 2 + 1);
                        return;
                    }
                    original_voice_pcm::try_render_native(
                        samples, rate, channels, generation, source_epoch,
                        u16::MAX / 2 + 1,
                        output_u16,
                    );
                },
                error_cb,
                None,
            )
            },
            _ => return Err("original_voice:unsupported_output_sample_format".into()),
        }.map_err(|_| "original_voice:stream_build_failed".to_string())?;
        stream.play().map_err(|_| "original_voice:stream_start_failed".to_string())?;
        match callback_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(())) => Ok(stream),
            Ok(Err(blocker)) => Err(blocker.to_string()),
            Err(_) => Err("original_voice:stream_callback_timeout".to_string()),
        }
    })();

    match result {
        Ok(stream) => {
            let _ = ready_tx.send(Ok(()));
            let _ = stop_rx.recv();
            drop(stream);
        }
        Err(error) => { let _ = ready_tx.send(Err(error)); }
    }
}

/// Source owner calls this after switching away from translated WAV delivery.
/// The same previously prepared render endpoint is used; there is no fallback.
pub fn start_original_voice_output(device_name: &str, generation: u64, source_epoch: u64) -> Result<(), String> {
    let mut guard = output().lock().map_err(|_| "original_voice:output_lock_failed".to_string())?;
    if guard.is_some() { return Err("original_voice:output_already_active".into()); }
    if !runtime_generation_is_authoritative(generation) {
        return Err("original_voice:generation_not_authoritative".into());
    }
    // Preparation happens before enabling callback capture; a failed start
    // returns to the prior translated mode without leaking original samples.
    let _ = prepared_output_device(device_name)?;
    original_voice_pcm::begin(generation, source_epoch).map_err(str::to_string)?;

    let (stop_tx, stop_rx) = mpsc::sync_channel(1);
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let name = device_name.to_string();
    let callback_failed = Arc::new(AtomicBool::new(false));
    let thread_failed = Arc::clone(&callback_failed);
    let thread = match thread::Builder::new().name("translateit-original-output".into())
        .spawn(move || run(&name, generation, source_epoch, stop_rx, ready_tx, thread_failed))
    {
        Ok(value) => value,
        Err(_) => {
            original_voice_pcm::stop(generation);
            return Err("original_voice:output_thread_failed".into());
        }
    };
    let result = ready_rx.recv_timeout(START_TIMEOUT);
    let mut owner = OriginalOutput {
        generation, stop_tx, thread: Some(thread), join_failed: false, callback_failed,
    };
    if !matches!(&result, Ok(Ok(()))) || !runtime_generation_is_authoritative(generation)
        || !owner.healthy()
    {
        original_voice_pcm::stop(generation);
        let _ = owner.stop_tx.try_send(());
        // Do not extend the start deadline. Retain a still-running or
        // failed-join owner for the exact generation's canonical Stop.
        if !owner.join_within(Duration::ZERO) {
            *guard = Some(owner);
            return Err("original_voice:output_start_unconfirmed_cleanup_required".into());
        }
        return match result {
            Ok(Err(error)) => Err(error),
            _ => Err("original_voice:output_start_unavailable".into()),
        };
    }
    *guard = Some(owner);
    Ok(())
}

/// True only when the current native Original stream has not reported a
/// callback fault and the owner thread has not unexpectedly terminated.
/// None means an observation is temporarily unavailable due to contention.
pub fn original_voice_output_healthy(generation: u64) -> Option<bool> {
    let guard = match output().try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::WouldBlock) => return None,
        Err(std::sync::TryLockError::Poisoned(_)) => return Some(false),
    };
    Some(guard.as_ref().is_some_and(|owner| owner.generation == generation && owner.healthy()))
}

/// Stop is idempotent and does not affect an output belonging to another session.
pub fn stop_original_voice_output(generation: u64) -> bool {
    let mut guard = match output().lock() { Ok(value) => value, Err(_) => return false };
    stop_owned_original_output(&mut guard, generation)
}

fn stop_owned_original_output(guard: &mut Option<OriginalOutput>, generation: u64) -> bool {
    if guard.as_ref().is_some_and(|runtime| runtime.generation != generation) {
        return false;
    }
    original_voice_pcm::stop(generation);
    let Some(runtime) = guard.as_mut() else { return true };
    let _ = runtime.stop_tx.try_send(());
    if !runtime.join_within(STOP_TIMEOUT) {
        return false;
    }
    guard.take();
    true
}

// Only canonical Meeting Stop calls this when the session snapshot is absent.
// A busy or poisoned owner is unknown, not idle.
pub(crate) fn inactive_original_output_may_need_stop() -> bool {
    output().try_lock().map(|guard| guard.is_some()).unwrap_or(true)
}

pub(crate) fn finish_orphaned_original_output_without_session() -> Result<(), &'static str> {
    let idle = || {
        let report = latest_runtime_session_state();
        !report.has_active_session && report.snapshot.is_none()
            && report.blocker == "runtime_session:no_active_session"
    };
    if !idle() { return Err("original_voice:runtime_session_not_verified_idle"); }
    let mut guard = output().try_lock().map_err(|_| "original_voice:orphan_owner_busy")?;
    if !idle() { return Err("original_voice:runtime_owner_changed"); }
    if let Some(generation) = guard.as_ref().map(|owner| owner.generation) {
        if !stop_owned_original_output(&mut guard, generation) {
            return Err("original_voice:orphan_cleanup_incomplete");
        }
    }
    if !idle() { return Err("original_voice:runtime_owner_changed_after_cleanup"); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(thread: JoinHandle<()>, stop_tx: SyncSender<()>) -> OriginalOutput {
        OriginalOutput {
            generation: 41, stop_tx, thread: Some(thread), join_failed: false,
            callback_failed: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn original_output_orphan_is_scoped_and_never_reports_failed_join_clean() {
        use crate::engine::runtime_state::{begin_mic_test_session, clear_runtime_session_state, runtime_test_guard};
        let _serial = runtime_test_guard();
        clear_runtime_session_state();
        let (tx, rx) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || { let _ = rx.recv(); });
        {
            let mut slot = output().lock().unwrap();
            assert!(slot.is_none());
            *slot = Some(owner(thread, tx));
            assert!(inactive_original_output_may_need_stop());
            assert_eq!(finish_orphaned_original_output_without_session(), Err("original_voice:orphan_owner_busy"));
        }
        assert!(begin_mic_test_session().snapshot.is_some());
        assert_eq!(finish_orphaned_original_output_without_session(), Err("original_voice:runtime_session_not_verified_idle"));
        clear_runtime_session_state();
        assert!(finish_orphaned_original_output_without_session().is_ok());
        assert!(!inactive_original_output_may_need_stop());

        let (tx, _rx) = mpsc::sync_channel(1);
        let thread = thread::spawn(|| panic!("fixture orphan join failure"));
        *output().lock().unwrap() = Some(owner(thread, tx));
        for _ in 0..2 {
            assert_eq!(finish_orphaned_original_output_without_session(), Err("original_voice:orphan_cleanup_incomplete"));
            assert!(inactive_original_output_may_need_stop());
        }
        let _ = output().lock().unwrap().take(); // fixture-only disposal
    }

    #[test]
    fn original_output_timeout_retains_handle_until_confirmed_join() {
        let (tx, rx) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || { let _ = rx.recv(); });
        let mut output = owner(thread, tx);
        assert!(!output.join_within(Duration::ZERO));
        assert!(output.thread.is_some() && !output.join_failed);
        output.stop_tx.send(()).unwrap();
        assert!(output.join_within(Duration::from_secs(2)));
        assert!(output.thread.is_none());
    }

    #[test]
    fn original_output_panicked_join_remains_unverified_across_retry_stop() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let thread = thread::spawn(|| panic!("fixture output thread failure"));
        let mut output = owner(thread, tx);
        assert!(audio_thread_finished_within(output.thread.as_ref().unwrap(), Duration::from_secs(2)));
        assert!(!output.join_within(Duration::ZERO));
        assert!(output.join_failed && output.thread.is_none());
        assert!(!output.healthy());
        assert!(!output.join_within(Duration::ZERO));
    }
}
