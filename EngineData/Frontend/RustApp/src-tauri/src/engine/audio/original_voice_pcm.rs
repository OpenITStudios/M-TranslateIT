//! Optional direct-microphone PCM handoff for the existing Meeting output.
//!
//! This is a bounded, nonblocking capture/output primitive. No second microphone
//! stream, no driver and no AI pipeline are introduced. Until a native output
//! owner explicitly calls \`begin\`, the callback tap does nothing.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, TryLockError};

// Keep passthrough latency bounded even when the producer briefly outruns output.
const MAX_QUEUE_MS: usize = 250;
const MAX_MONO_FRAMES: usize = 48_000; // 250 ms at the supported 192 kHz upper bound
static ACTIVE: AtomicBool = AtomicBool::new(false);
static MUTED: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static SOURCE_EPOCH: AtomicU64 = AtomicU64::new(0);
// Original stream identity remains fixed on Mute/Unmute. A separate capture
// revision invalidates callbacks already in flight without reopening CPAL.
static ORIGINAL_CAPTURE_REVISION: AtomicU64 = AtomicU64::new(0);
static BUFFER: OnceLock<Mutex<DirectPcm>> = OnceLock::new();

struct DirectPcm {
    samples: VecDeque<f32>,
    sample_rate_hz: u32,
    phase: f64,
    dropped_frames: u64,
}

impl DirectPcm {
    fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(MAX_MONO_FRAMES),
            sample_rate_hz: 0,
            phase: 0.0,
            dropped_frames: 0,
        }
    }

    fn clear(&mut self) {
        self.samples.clear();
        self.sample_rate_hz = 0;
        self.phase = 0.0;
    }

    fn push(&mut self, values: &[f32], sample_rate_hz: u32) {
        if !(8_000..=192_000).contains(&sample_rate_hz) || values.is_empty() {
            return;
        }
        if self.sample_rate_hz != sample_rate_hz {
            self.clear(); // Never splice samples from incompatible device formats.
            self.sample_rate_hz = sample_rate_hz;
        }
        let limit = ((sample_rate_hz as usize * MAX_QUEUE_MS) / 1000)
            .min(MAX_MONO_FRAMES).max(1);
        let values = if values.len() > limit {
            self.dropped_frames = self.dropped_frames.saturating_add((values.len() - limit) as u64);
            &values[values.len() - limit..]
        } else {
            values
        };
        let overflow = self.samples.len().saturating_add(values.len()).saturating_sub(limit);
        for _ in 0..overflow {
            self.samples.pop_front();
        }
        if overflow > 0 {
            self.dropped_frames = self.dropped_frames.saturating_add(overflow as u64);
            self.phase = 0.0;
        }
        for &sample in values {
            self.samples.push_back(if sample.is_finite() { sample.clamp(-1.0, 1.0) } else { 0.0 });
        }
    }

    fn render_native<T: Copy>(
        &mut self,
        dest: &mut [T],
        target_rate_hz: u32,
        channels: u16,
        silence: T,
        convert: impl Fn(f32) -> T,
    ) {
        if target_rate_hz == 0 || channels == 0 || self.sample_rate_hz == 0 {
            dest.fill(silence);
            return;
        }
        let step = f64::from(self.sample_rate_hz) / f64::from(target_rate_hz);
        let channel_count = usize::from(channels);
        let mut written = 0;
        for frame in dest.chunks_exact_mut(channel_count) {
            let (Some(&left), Some(&right)) = (self.samples.front(), self.samples.get(1)) else {
                self.clear();
                break;
            };
            let mono = left + (right - left) * self.phase as f32;
            frame.fill(convert(mono));
            written += channel_count;
            self.phase += step;
            while self.phase >= 1.0 {
                self.samples.pop_front();
                self.phase -= 1.0;
            }
        }
        // Every element is initialized; silence only the unwritten tail,
        // including incomplete channel frames and underrun.
        dest[written..].fill(silence);
    }

    #[cfg(test)]
    fn render(&mut self, dest: &mut [f32], target_rate_hz: u32, channels: u16) {
        self.render_native(dest, target_rate_hz, channels, 0.0_f32, |sample| sample);
    }
}

fn buffer() -> &'static Mutex<DirectPcm> {
    BUFFER.get_or_init(|| Mutex::new(DirectPcm::new()))
}

/// One source epoch per authoritative Meeting generation.
pub fn register_translated(generation: u64) -> Result<(), &'static str> {
    if generation == 0 { return Err("original_voice:invalid_generation"); }
    let mut pcm = buffer().lock().map_err(|_| "original_voice:buffer_poisoned")?;
    ACTIVE.store(false, Ordering::Release);
    pcm.clear();
    GENERATION.store(generation, Ordering::Release);
    SOURCE_EPOCH.store(1, Ordering::Release);
    ORIGINAL_CAPTURE_REVISION.store(1, Ordering::Release);
    MUTED.store(false, Ordering::Release);
    Ok(())
}
/// The mute gate is independent of the selected source. When muted, the
/// microphone and TTS output callbacks can only submit silence.
pub fn is_output_muted(generation: u64) -> bool {
    generation != 0
        && GENERATION.load(Ordering::Acquire) == generation
        && MUTED.load(Ordering::Acquire)
}

/// Called only by the authoritative, serialized Meeting command.
pub fn set_output_muted(generation: u64, muted: bool) -> Result<(), &'static str> {
    // All control writes use the existing PCM owner lock. Callbacks never
    // wait for it; a stale control cannot modify a newly registered generation.
    let mut state = match buffer().lock() {
        Ok(state) => state,
        Err(poisoned) => {
            let _state = poisoned.into_inner();
            // A poisoned PCM owner cannot confirm Unmute. Still close
            // output for an exact-generation Mute, including translated TTS.
            if muted && GENERATION.load(Ordering::Acquire) == generation {
                MUTED.store(true, Ordering::Release);
            }
            return Err("meeting_mute:pcm_lock_failed");
        }
    };
    if generation == 0 || GENERATION.load(Ordering::Acquire) != generation
        || SOURCE_EPOCH.load(Ordering::Acquire) == 0
    {
        return Err("meeting_mute:source_generation_unavailable");
    }
    let mut translated_revoked = false;
    if muted {
        if !MUTED.swap(true, Ordering::AcqRel) {
            if ACTIVE.load(Ordering::Acquire) {
                if let Err(error) = advance_original_capture_revision() {
                    SOURCE_EPOCH.store(0, Ordering::Release);
                    return Err(error);
                }
            } else {
                translated_revoked = true;
                if SOURCE_EPOCH.fetch_update(Ordering::AcqRel, Ordering::Acquire, |epoch| epoch.checked_add(1)).is_err() {
                    SOURCE_EPOCH.store(0, Ordering::Release);
                    return Err("meeting_mute:source_epoch_exhausted");
                }
            }
        }
        state.clear();
    } else {
        MUTED.store(false, Ordering::Release);
    }
    drop(state);
    // Publish revocation before waking the existing Condvar. The scheduler
    // reads only atomics, and the PCM owner lock is no longer held.
    if translated_revoked {
        crate::commands::helper_bridge_runtime::wake_revoked_scheduler_waiters();
    }
    Ok(())
}

// Called with the existing PCM owner lock held.
fn advance_original_capture_revision() -> Result<(), &'static str> {
    ORIGINAL_CAPTURE_REVISION.fetch_update(Ordering::AcqRel, Ordering::Acquire, |revision| revision.checked_add(1))
        .map(|_| ())
        .map_err(|_| "original_voice:capture_revision_exhausted")
}

pub fn is_original_active(generation: u64) -> bool {
    ACTIVE.load(Ordering::Acquire) && GENERATION.load(Ordering::Acquire) == generation
}

// Unlike is_original_active, this distinguishes an explicitly registered
// TranslateIT source from an absent/stale source. Mute never changes selection.
pub fn live_source_matches(generation: u64, requested_original: bool) -> bool {
    generation != 0
        && GENERATION.load(Ordering::Acquire) == generation
        && SOURCE_EPOCH.load(Ordering::Acquire) != 0
        && ACTIVE.load(Ordering::Acquire) == requested_original
}
pub fn translated_epoch(generation: u64) -> Option<u64> {
    let epoch = SOURCE_EPOCH.load(Ordering::Acquire);
    if epoch == 0 || GENERATION.load(Ordering::Acquire) != generation
        || ACTIVE.load(Ordering::Acquire) || MUTED.load(Ordering::Acquire)
        || SOURCE_EPOCH.load(Ordering::Acquire) != epoch
    { return None; }
    Some(epoch)
}
pub fn translated_epoch_matches(generation: u64, epoch: u64) -> bool {
    translated_epoch(generation) == Some(epoch)
}
pub fn next_original_epoch(generation: u64) -> Result<u64, &'static str> {
    if generation == 0 || GENERATION.load(Ordering::Acquire) != generation
        || ACTIVE.load(Ordering::Acquire) {
        return Err("original_voice:source_not_translated");
    }
    SOURCE_EPOCH.load(Ordering::Acquire)
        .checked_add(1).ok_or("original_voice:source_epoch_exhausted")
}

/// Called only by the native Meeting output owner, never by an audio callback.
/// Rebinding clears previous session PCM before opening the original-voice stream.
pub fn begin(generation: u64, source_epoch: u64) -> Result<(), &'static str> {
    if generation == 0 || source_epoch == 0 {
        return Err("original_voice:invalid_generation_or_epoch");
    }
    let mut state = buffer().lock().map_err(|_| "original_voice:buffer_poisoned")?;
    if GENERATION.load(Ordering::Acquire) != generation
        || source_epoch < SOURCE_EPOCH.load(Ordering::Acquire)
    {
        return Err("original_voice:stale_source_generation_or_epoch");
    }
    advance_original_capture_revision()?;
    state.clear();
    // Close translated admission before publishing the new stream epoch.
    ACTIVE.store(true, Ordering::Release);
    SOURCE_EPOCH.store(source_epoch, Ordering::Release);
    Ok(())
}

/// Called by the native Meeting output owner to invalidate old PCM on switch/Stop.
pub fn stop(generation: u64) {
    let Some(queue) = BUFFER.get() else { return };
    let mut state = match queue.lock() {
        Ok(state) => state,
        Err(poisoned) => poisoned.into_inner(),
    };
    if GENERATION.load(Ordering::Acquire) != generation {
        return;
    }
    if ACTIVE.load(Ordering::Acquire) {
        // Retire the stream identity before enabling translated admission.
        if SOURCE_EPOCH.fetch_update(Ordering::AcqRel, Ordering::Acquire, |epoch| epoch.checked_add(1)).is_err() {
            SOURCE_EPOCH.store(0, Ordering::Release);
        }
        ACTIVE.store(false, Ordering::Release);
    }
    state.clear();
}

/// One callback carries at most one admitted source. If the selected branch
/// changes during observation, discard instead of trying the other source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureSource {
    Original(u64),
    Translated(u64),
}

pub(super) fn capture_source(generation: u64) -> Option<CaptureSource> {
    if !crate::engine::runtime_state::runtime_generation_matches_epoch(generation) {
        return None;
    }
    if ACTIVE.load(Ordering::Acquire) {
        original_capture_revision(generation).map(CaptureSource::Original)
    } else {
        translated_epoch(generation).map(CaptureSource::Translated)
    }
}

/// Snapshot Original admission at callback entry, before conversion. The
/// revision changes on every Original activation and first Mute.
pub(crate) fn original_capture_revision(generation: u64) -> Option<u64> {
    if !ACTIVE.load(Ordering::Acquire) { return None; }
    let revision = ORIGINAL_CAPTURE_REVISION.load(Ordering::Acquire);
    if revision == 0 || MUTED.load(Ordering::Acquire)
        || GENERATION.load(Ordering::Acquire) != generation
        || !crate::engine::runtime_state::runtime_generation_matches_epoch(generation)
        || !ACTIVE.load(Ordering::Acquire)
        || ORIGINAL_CAPTURE_REVISION.load(Ordering::Acquire) != revision
    { return None; }
    Some(revision)
}

/// The existing physical microphone callback calls this after mono conversion.
/// A delayed callback must retain the revision from its own entry.
pub fn try_push_mono(samples: &[f32], sample_rate_hz: u32, generation: u64, revision: u64) {
    let Some(queue) = BUFFER.get() else { return };
    if let Ok(mut state) = queue.try_lock() {
        if original_capture_revision(generation) == Some(revision) {
            state.push(samples, sample_rate_hz);
        }
    }
}

/// Output callback: bounded, nonblocking, and silence-only when not authorized.
/// Supports the native f32/i16/u16 device formats without an intermediate allocation.
pub fn try_render_native<T: Copy>(
    dest: &mut [T],
    sample_rate_hz: u32,
    channels: u16,
    generation: u64,
    source_epoch: u64,
    silence: T,
    convert: impl Fn(f32) -> T,
) {
    let Some(revision) = original_capture_revision(generation) else {
        dest.fill(silence);
        return;
    };
    if SOURCE_EPOCH.load(Ordering::Acquire) != source_epoch {
        dest.fill(silence);
        return;
    }
    let Some(queue) = BUFFER.get() else {
        dest.fill(silence);
        return;
    };
    match queue.try_lock() {
        Ok(mut state) => {
            if original_capture_revision(generation) == Some(revision)
                && SOURCE_EPOCH.load(Ordering::Acquire) == source_epoch
            {
                state.render_native(dest, sample_rate_hz, channels, silence, convert);
            } else {
                dest.fill(silence);
            }
        }
        Err(TryLockError::WouldBlock | TryLockError::Poisoned(_)) => dest.fill(silence),
    }
    if !ACTIVE.load(Ordering::Acquire) || MUTED.load(Ordering::Acquire)
        || GENERATION.load(Ordering::Acquire) != generation
        || SOURCE_EPOCH.load(Ordering::Acquire) != source_epoch
        || original_capture_revision(generation) != Some(revision)
    {
        dest.fill(silence);
    }
}

#[cfg(test)]
mod tests {
    use super::{DirectPcm, MAX_MONO_FRAMES, MAX_QUEUE_MS};
    #[test]
    fn silent_underrun_never_replays_old_samples() {
        let mut pcm = DirectPcm::new();
        pcm.push(&[0.4, 0.4, 0.4], 48_000);
        let mut out = [0.0; 8];
        pcm.render(&mut out, 48_000, 1);
        assert_eq!(out[0], 0.4);
        assert_eq!(&out[2..], &[0.0; 6]);
        pcm.render(&mut out, 48_000, 1);
        assert_eq!(out, [0.0; 8]);
    }
    #[test]
    fn direct_render_initializes_audio_and_unwritten_unsigned_tail() {
        use super::super::pcm::output_u16;
        let mut pcm = DirectPcm::new();
        pcm.push(&[0.5, -0.5, 0.0], 48_000);
        let mut out = [9_u16; 5];
        pcm.render_native(&mut out, 48_000, 2, output_u16(0.0), output_u16);
        assert_eq!(out, [49_151, 49_151, 16_384, 16_384, 32_768]);
        let mut underrun = [9_u16; 5];
        pcm.render_native(&mut underrun, 48_000, 2, output_u16(0.0), output_u16);
        assert_eq!(underrun, [32_768; 5]);
        let mut invalid = [9_u16; 3];
        pcm.render_native(&mut invalid, 0, 2, output_u16(0.0), output_u16);
        assert_eq!(invalid, [32_768; 3]);
    }

    #[test]
    fn mono_is_copied_to_stereo() {
        let mut pcm = DirectPcm::new();
        pcm.push(&[0.5, -0.5, 0.0], 48_000);
        let mut out = [0.0; 4];
        pcm.render(&mut out, 48_000, 2);
        assert_eq!(out, [0.5, 0.5, -0.5, -0.5]);
    }
    #[test]
    fn resampling_is_bounded_and_interpolated() {
        let mut pcm = DirectPcm::new();
        pcm.push(&[0.0, 1.0, 0.0, -1.0], 24_000);
        let mut out = [0.0; 6];
        pcm.render(&mut out, 48_000, 1);
        assert_eq!(&out[..4], &[0.0, 0.5, 1.0, 0.5]);
    }
    #[test]
    fn overflow_and_format_change_do_not_mix_old_pcm() {
        let mut pcm = DirectPcm::new();
        let limit_48k = 48_000 * MAX_QUEUE_MS / 1000;
        pcm.push(&vec![0.25; MAX_MONO_FRAMES], 48_000);
        pcm.push(&[0.8, 0.9], 48_000);
        assert_eq!(pcm.samples.len(), limit_48k);
        assert_eq!(pcm.dropped_frames, (MAX_MONO_FRAMES - limit_48k + 2) as u64);
        pcm.push(&[0.1, 0.2], 44_100);
        assert_eq!(pcm.samples.len(), 2);
        assert_eq!(pcm.sample_rate_hz, 44_100);
    }
    #[test]
    fn backlog_is_bounded_by_input_rate_not_one_fixed_sample_count() {
        let mut pcm = DirectPcm::new();
        pcm.push(&vec![0.5; 48_000], 192_000);
        assert_eq!(pcm.samples.len(), 48_000);
        pcm.push(&vec![0.25; 48_000], 8_000);
        assert_eq!(pcm.samples.len(), 8_000 * MAX_QUEUE_MS / 1000);
        assert!(pcm.dropped_frames > 0);
    }
    #[test]
    fn source_epoch_blocks_stale_tts_across_mode_round_trip() {
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        use crate::engine::runtime_state::{begin_application_meeting_session, clear_runtime_session_state};
        let _ = clear_runtime_session_state();
        let generation = begin_application_meeting_session().snapshot.expect("Meeting generation").generation;
        super::register_translated(generation).expect("translation epoch initialized");
        assert!(super::live_source_matches(generation, false));
        assert!(!super::live_source_matches(generation, true));
        assert!(!super::live_source_matches(generation + 1, false));
        let before = super::translated_epoch(generation).expect("translated");
        assert!(super::translated_epoch_matches(generation, before));
        let original_epoch = super::next_original_epoch(generation).expect("next epoch");
        super::begin(generation, original_epoch).expect("switch to original");
        assert!(super::is_original_active(generation));
        assert!(super::live_source_matches(generation, true));
        assert!(!super::live_source_matches(generation, false));
        assert!(!super::translated_epoch_matches(generation, before));
        let revision = super::original_capture_revision(generation).expect("raw capture admission");
        super::try_push_mono(&[0.25; 8], 48_000, generation, revision);
        let mut audible = [0.0_f32; 2];
        super::try_render_native(&mut audible, 48_000, 1, generation, original_epoch, 0.0, |x| x);
        assert_eq!(audible, [0.25; 2], "fixture must have valid raw output before Mute");
        super::set_output_muted(generation, true).expect("raw mute");
        assert!(super::is_output_muted(generation));
        assert!(super::live_source_matches(generation, true));
        let mut silent = [1.0_f32; 8];
        super::try_render_native(&mut silent, 48_000, 1, generation, original_epoch, 0.0, |x| x);
        assert_eq!(silent, [0.0; 8]);
        super::set_output_muted(generation, false).expect("raw unmute");
        assert!(!super::is_output_muted(generation));
        super::stop(generation);
        assert!(super::live_source_matches(generation, false));
        assert!(!super::live_source_matches(generation, true));
        let resumed = super::translated_epoch(generation).expect("translated again");
        assert!(resumed > original_epoch);
        assert!(!super::translated_epoch_matches(generation, before));
        super::set_output_muted(generation, true).expect("translated mute");
        assert!(super::live_source_matches(generation, false));
        assert!(super::translated_epoch(generation).is_none());
        super::set_output_muted(generation, false).expect("translated unmute");
        assert!(super::translated_epoch(generation).unwrap() > resumed);
        super::stop(generation);
        let _ = clear_runtime_session_state();
    }
    #[test]
    fn original_capture_rejects_old_revision_and_foreign_generation_after_mute() {
        use crate::engine::runtime_state::{begin_application_meeting_session, clear_runtime_session_state};
        let _serial = crate::engine::runtime_state::runtime_test_guard();
        let _ = clear_runtime_session_state();
        let session = begin_application_meeting_session().snapshot.expect("Meeting generation");
        let generation = session.generation;
        super::register_translated(generation).unwrap();
        let stream_epoch = super::next_original_epoch(generation).unwrap();
        super::begin(generation, stream_epoch).unwrap();
        let before = super::original_capture_revision(generation).unwrap();
        assert_eq!(super::capture_source(generation), Some(super::CaptureSource::Original(before)));
        assert_eq!(super::capture_source(generation + 1), None);
        super::try_push_mono(&[0.5; 4], 48_000, generation, before);
        super::set_output_muted(generation, true).unwrap();
        assert!(super::original_capture_revision(generation).is_none());
        assert_eq!(super::capture_source(generation), None);
        super::set_output_muted(generation, false).unwrap();
        let after = super::original_capture_revision(generation).unwrap();
        assert_ne!(before, after);
        super::try_push_mono(&[0.8; 4], 48_000, generation, before);
        super::try_push_mono(&[0.9; 4], 48_000, generation + 1, after);
        let mut output = [1.0; 2];
        super::try_render_native(&mut output, 48_000, 1, generation, stream_epoch, 0.0, |x| x);
        assert_eq!(output, [0.0; 2]);
        super::try_push_mono(&[0.25; 4], 48_000, generation, after);
        super::try_render_native(&mut output, 48_000, 1, generation, stream_epoch, 0.0, |x| x);
        assert_eq!(output, [0.25; 2], "same Original stream resumes with fresh PCM");
        super::stop(generation);
        assert!(super::original_capture_revision(generation).is_none());
        let translated = super::translated_epoch(generation).unwrap();
        assert_eq!(super::capture_source(generation), Some(super::CaptureSource::Translated(translated)));
        let _ = clear_runtime_session_state();
        assert_eq!(super::capture_source(generation), None);
    }

    #[test]
    fn malformed_samples_are_sanitized() {
        let mut pcm = DirectPcm::new();
        pcm.push(&[f32::NAN, 2.0, -2.0], 48_000);
        assert_eq!(pcm.samples.iter().copied().collect::<Vec<_>>(), vec![0.0, 1.0, -1.0]);
    }
}
