use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use super::evidence::AudioEvidenceReport;
use super::resample::MonoFft;
use super::pcm::{mono_frame, safe_sample};

pub const GUIDED_TAKE_SAMPLE_RATE_HZ: u32 = 32_000;
pub const GUIDED_TAKE_CHANNELS: u16 = 1;
const MAX_GUIDED_CAPTURE_MS: u64 = 60_000;
const ACTIVE_SAMPLE_THRESHOLD: f32 = 128.0 / 32_768.0;
const MIN_ACTIVE_RMS: f32 = 256.0 / 32_768.0;
const MAX_DC_OFFSET: f32 = 2_048.0 / 32_768.0;
const MAX_CLIPPING_RATIO: f32 = 0.05;
const REVIEW_FRAME_SAMPLES: usize = 640; // Canonical 32-kHz, 20-ms frames.
const REVIEW_FRAME_MS: u64 = 20;
const MAX_REVIEW_WARNING_INTERVALS: usize = 12;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GuidedReviewInterval {
    pub code: &'static str,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Default)]
struct ReviewTimeline {
    intervals: Vec<GuidedReviewInterval>,
    truncated: bool,
}

impl ReviewTimeline {
    // Retain only the earliest N chronological intervals, including when an
    // earlier edge hint is discovered after later clipping spans.
    fn push(&mut self, code: &'static str, first_frame: usize, last_frame: usize, duration_ms: u64) {
        let start_ms = (first_frame as u64).saturating_mul(REVIEW_FRAME_MS).min(duration_ms);
        let end_ms = (last_frame as u64).saturating_mul(REVIEW_FRAME_MS).min(duration_ms);
        if end_ms <= start_ms { return; }
        let interval = GuidedReviewInterval { code, start_ms, end_ms };
        let position = self.intervals.partition_point(|earlier| earlier.start_ms <= start_ms);
        self.intervals.insert(position, interval);
        if self.intervals.len() > MAX_REVIEW_WARNING_INTERVALS {
            self.intervals.pop();
            self.truncated = true;
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GuidedTakeReview {
    pub line_id: u32,
    pub duration_ms: u64,
    pub quality_blocker: String,
    // Review-only advice; not a training/acceptance blocker.
    pub review_advice: Vec<String>,
    // Computed from canonical 32-kHz review PCM, never stored or a gate.
    pub warning_intervals: Vec<GuidedReviewInterval>,
    pub warning_intervals_truncated: bool,
}

pub struct CapturedGuidedTake {
    pub line_id: u32,
    // GPT-SoVITS keeps its existing canonical 32 kHz PCM16 training input.
    pub samples_mono: Vec<f32>,
    // Preserve mono input at the device-native rate before FFT resampling.
    // This is not an untouched multi-channel device stream.
    pub source_sample_rate_hz: u32,
    pub native_rate_samples_mono: Vec<f32>,
}

struct ActiveGuidedTake {
    line_id: u32,
    sample_rate_hz: Option<u32>,
    channels: Option<u16>,
    samples_mono: Vec<f32>,
    source_format_changed: bool,
    safety_limit_reached: bool,
}

static ACTIVE_GUIDED_TAKE: OnceLock<Mutex<Option<ActiveGuidedTake>>> = OnceLock::new();
// The active line is routing metadata, published only after arm commits.
static GUIDED_TAKE_LINE: AtomicU32 = AtomicU32::new(0);
// A skipped recording callback invalidates this take, never a later take.
static GUIDED_CAPTURE_LOST: AtomicBool = AtomicBool::new(false);

fn store() -> &'static Mutex<Option<ActiveGuidedTake>> {
    ACTIVE_GUIDED_TAKE.get_or_init(|| Mutex::new(None))
}

pub fn active_guided_take_line_id() -> Option<u32> {
    let line = GUIDED_TAKE_LINE.load(Ordering::Acquire);
    (line != 0).then_some(line)
}

pub fn arm_guided_take(line_id: u32) -> Result<(), String> {
    if line_id == 0 {
        return Err("voice_lab:invalid_guided_line".to_string());
    }
    let mut guard = store()
        .lock()
        .map_err(|_| "voice_lab:guided_capture_state_unavailable".to_string())?;
    if guard.is_some() {
        return Err("voice_lab:guided_capture_already_active".to_string());
    }
    *guard = Some(ActiveGuidedTake {
        line_id,
        sample_rate_hz: None,
        channels: None,
        samples_mono: Vec::new(),
        source_format_changed: false,
        safety_limit_reached: false,
    });
    GUIDED_CAPTURE_LOST.store(false, Ordering::Release);
    GUIDED_TAKE_LINE.store(line_id, Ordering::Release);
    Ok(())
}

pub fn cancel_guided_take() {
    // Meeting capture calls append_guided_f32 from its audio callback even though
    // My Voice recording is mutually exclusive with Meeting. Publish the cheap
    // inactive truth first so normal Meeting callbacks avoid this mutex entirely.
    GUIDED_TAKE_LINE.store(0, Ordering::Release);
    if let Ok(mut guard) = store().lock() {
        *guard = None;
    }
}

pub fn append_guided_f32(data: &[f32], rate: u32, channels: u16) {
    if active_guided_take_line_id().is_none() || data.is_empty() {
        return;
    }
    append_mono(
        rate,
        channels,
        data.chunks_exact(usize::from(channels.max(1))).map(|frame| mono_frame(frame, |sample| sample)),
    );
}

fn append_mono(rate: u32, channels: u16, samples: impl Iterator<Item = f32>) {
    if rate == 0 || channels == 0 {
        return;
    }
    // A status read never locks this store. Unexpected capture contention
    // still fails closed: never publish a recording with a missing interval.
    let Ok(mut guard) = store().try_lock() else {
        GUIDED_CAPTURE_LOST.store(true, Ordering::Release);
        return;
    };
    let Some(take) = guard.as_mut() else {
        GUIDED_TAKE_LINE.store(0, Ordering::Release);
        return;
    };
    if active_guided_take_line_id() != Some(take.line_id) {
        return;
    }
    match (take.sample_rate_hz, take.channels) {
        (None, None) => {
            take.sample_rate_hz = Some(rate);
            take.channels = Some(channels);
        }
        (Some(old_rate), Some(old_channels)) if old_rate != rate || old_channels != channels => {
            take.source_format_changed = true;
            return;
        }
        _ => {}
    }
    if take.safety_limit_reached {
        return;
    }
    let max_samples = (u64::from(rate) * MAX_GUIDED_CAPTURE_MS / 1_000) as usize;
    for sample in samples {
        if take.samples_mono.len() >= max_samples {
            take.safety_limit_reached = true;
            break;
        }
        take.samples_mono.push(safe_sample(sample));
    }
}

pub fn take_guided_audio() -> Result<(CapturedGuidedTake, GuidedTakeReview), String> {
    // Production calls this only after microphone Stop has joined capture.
    if active_guided_take_line_id().is_none() {
        return Err("voice_lab:no_active_guided_capture".to_string());
    }
    let take = store()
        .lock()
        .map_err(|_| "voice_lab:guided_capture_state_unavailable".to_string())?
        .take()
        .ok_or_else(|| "voice_lab:no_active_guided_capture".to_string())?;
    GUIDED_TAKE_LINE.store(0, Ordering::Release);
    if GUIDED_CAPTURE_LOST.load(Ordering::Acquire) {
        return Err("voice_lab:recording_capture_interrupted".to_string());
    }
    if take.source_format_changed {
        return Err("voice_lab:microphone_format_changed_during_take".to_string());
    }
    if take.safety_limit_reached {
        return Err("voice_lab:recording_safety_limit_reached".to_string());
    }
    let source_rate = take
        .sample_rate_hz
        .ok_or_else(|| "voice_lab:take_has_no_audio".to_string())?;
    if take.samples_mono.is_empty() {
        return Err("voice_lab:take_has_no_audio".to_string());
    }

    let native_rate_samples_mono = take.samples_mono;
    let samples_mono = resample_mono_fft(
        &native_rate_samples_mono,
        source_rate,
        GUIDED_TAKE_SAMPLE_RATE_HZ,
    )?;
    let review = review_guided_samples(take.line_id, &samples_mono);
    Ok((
        CapturedGuidedTake {
            line_id: take.line_id,
            samples_mono,
            source_sample_rate_hz: source_rate,
            native_rate_samples_mono,
        },
        review,
    ))
}

// Re-evaluate verified, recovered 32 kHz PCM16 with the same source-owned
// quality thresholds as a newly stopped recording. A reopened draft is NOT
// auto-accepted and must still be replayed and explicitly saved by its owner.
pub(crate) fn review_guided_samples(line_id: u32, samples: &[f32]) -> GuidedTakeReview {
    let evidence = AudioEvidenceReport::from_samples(samples);
    let quality_blocker = guided_take_quality_blocker(samples, &evidence);
    let duration_ms = samples.len() as u64 * 1_000 / u64::from(GUIDED_TAKE_SAMPLE_RATE_HZ);
    let mut review_advice = Vec::new();
    let mut timeline = ReviewTimeline::default();
    // A take blocked for severe clipping is still reviewable, but time hints
    // never replace the existing quality blocker.
    if evidence.clipping_ratio >= 0.01 {
        if quality_blocker.is_empty() {
            review_advice.push("voice_lab:review:possible_clipping".to_string());
        }
        clipping_review_intervals(samples, duration_ms, &mut timeline);
    }
    if quality_blocker.is_empty() {
        recording_environment_hints(samples, &mut review_advice, duration_ms, &mut timeline);
    }
    GuidedTakeReview {
        line_id,
        duration_ms,
        quality_blocker,
        review_advice,
        warning_intervals: timeline.intervals,
        warning_intervals_truncated: timeline.truncated,
    }
}

// This canonical resampler is also used to compare two recovered WAV files.
// Do not build a second decoder/resampler with unrelated audio assumptions.
pub(crate) fn resample_guided_native_for_review(samples: &[f32], sample_rate: u32) -> Result<Vec<f32>, String> {
    resample_mono_fft(samples, sample_rate, GUIDED_TAKE_SAMPLE_RATE_HZ)
}

fn guided_take_quality_blocker(samples: &[f32], evidence: &AudioEvidenceReport) -> String {
    if evidence.reason == "rejected_silence" {
        return "voice_lab:take_signal_unusable:rejected_silence".to_string();
    }
    if evidence.clipping_ratio >= MAX_CLIPPING_RATIO {
        return "voice_lab:take_signal_unusable:severe_clipping".to_string();
    }
    if samples.is_empty() {
        return "voice_lab:take_signal_unusable:rejected_silence".to_string();
    }

    let mut active_count = 0usize;
    let mut active_sum_square = 0.0_f64;
    let mut sum = 0.0_f64;
    for sample in samples {
        let value = f64::from(safe_sample(*sample));
        sum += value;
        if value.abs() > f64::from(ACTIVE_SAMPLE_THRESHOLD) {
            active_count += 1;
            active_sum_square += value * value;
        }
    }
    let active_rms = if active_count == 0 {
        0.0
    } else {
        (active_sum_square / active_count as f64).sqrt() as f32
    };
    if active_rms < MIN_ACTIVE_RMS {
        return "voice_lab:take_signal_unusable:signal_too_low".to_string();
    }
    let dc_offset = (sum / samples.len() as f64).abs() as f32;
    if dc_offset >= MAX_DC_OFFSET {
        return "voice_lab:take_signal_unusable:dc_offset_too_high".to_string();
    }
    String::new()
}


// Advisory only: near-rail PCM samples do not prove audible distortion.
// Merge contiguous frames and bound all reported intervals.
fn clipping_review_intervals(samples: &[f32], duration_ms: u64, timeline: &mut ReviewTimeline) {
    let mut first: Option<usize> = None;
    for (index, frame) in samples.chunks(REVIEW_FRAME_SAMPLES).enumerate() {
        let near_rail = frame.iter()
            .filter(|sample| safe_sample(**sample).abs() >= 0.98)
            .take(3)
            .count() >= 3;
        if near_rail && first.is_none() {
            first = Some(index);
        } else if !near_rail {
            if let Some(start) = first.take() {
                timeline.push("voice_lab:review:possible_clipping", start, index, duration_ms);
            }
        }
    }
    if let Some(start) = first {
        timeline.push(
            "voice_lab:review:possible_clipping",
            start,
            samples.len().div_ceil(REVIEW_FRAME_SAMPLES),
            duration_ms,
        );
    }
}

// Inspect the completed take, never the real-time audio callback.
fn recording_environment_hints(
    samples: &[f32], advice: &mut Vec<String>, duration_ms: u64, timeline: &mut ReviewTimeline,
) {
    const MIN_QUIET_FRAMES: usize = 8; // 160 ms of observable quiet context
    const LONG_EDGE_PAUSE_FRAMES: usize = 125; // 2.5 seconds
    let frame_levels: Vec<f32> = samples
        .chunks_exact(REVIEW_FRAME_SAMPLES)
        .map(|frame| {
            let energy = frame.iter().map(|sample| {
                let value = f64::from(safe_sample(*sample));
                value * value
            }).sum::<f64>();
            (energy / REVIEW_FRAME_SAMPLES as f64).sqrt() as f32
        })
        .collect();
    if frame_levels.len() < 15 {
        return;
    }
    // Keep chronological levels for boundary hints. Only the selected rank
    // matters, so partition one local scratch buffer without sorting all frames.
    let mut rank_scratch = frame_levels.clone();
    let peak_index = (rank_scratch.len() - 1) * 9 / 10;
    let (_, peak, _) = rank_scratch.select_nth_unstable_by(peak_index, f32::total_cmp);
    let peak = *peak;
    if peak <= MIN_ACTIVE_RMS {
        return;
    }
    // Frame-energy boundaries are evidence of quiet passages, not proof of
    // actual background noise or the absence of background noise.
    let quiet_limit = peak * 0.35;
    let leading = frame_levels.iter().take_while(|level| **level < quiet_limit).count();
    let trailing = frame_levels.iter().rev().take_while(|level| **level < quiet_limit).count();
    if leading >= LONG_EDGE_PAUSE_FRAMES || trailing >= LONG_EDGE_PAUSE_FRAMES {
        advice.push("voice_lab:review:long_edge_pause".to_string());
        if leading >= LONG_EDGE_PAUSE_FRAMES {
            timeline.push("voice_lab:review:long_edge_pause", 0, leading, duration_ms);
        }
        if trailing >= LONG_EDGE_PAUSE_FRAMES {
            timeline.push(
                "voice_lab:review:long_edge_pause",
                frame_levels.len() - trailing, frame_levels.len(), duration_ms,
            );
        }
    }
    // The nonoverlapping selected edges fit in the same allocation. Reuse it
    // for this take only; do not retain review audio across takes or owners.
    rank_scratch.clear();
    if leading >= MIN_QUIET_FRAMES {
        rank_scratch.extend_from_slice(&frame_levels[..leading]);
    }
    if trailing >= MIN_QUIET_FRAMES && leading + trailing <= frame_levels.len() {
        rank_scratch.extend_from_slice(&frame_levels[frame_levels.len() - trailing..]);
    }
    if rank_scratch.is_empty() {
        return; // No comparable quiet context: do not infer a noise floor.
    }
    let median_index = rank_scratch.len() / 2;
    let (_, median_quiet, _) = rank_scratch.select_nth_unstable_by(median_index, f32::total_cmp);
    let median_quiet = *median_quiet;
    let mut active_total = 0.0_f32;
    let mut active_count = 0usize;
    for level in &frame_levels {
        if *level >= peak * 0.5 {
            active_total += *level;
            active_count += 1;
        }
    }
    if active_count > 0 {
        let active_mean = active_total / active_count as f32;
        if active_mean > 0.0 && median_quiet / active_mean >= 0.18 {
            advice.push("voice_lab:review:possible_room_sound".to_string());
            // A raised quiet-edge level is not measured noise or SNR. Avoid
            // duplicated warnings for boundaries already described as pauses.
            if (MIN_QUIET_FRAMES..LONG_EDGE_PAUSE_FRAMES).contains(&leading) {
                timeline.push("voice_lab:review:possible_room_sound", 0, leading, duration_ms);
            }
            if (MIN_QUIET_FRAMES..LONG_EDGE_PAUSE_FRAMES).contains(&trailing) {
                timeline.push(
                    "voice_lab:review:possible_room_sound",
                    frame_levels.len() - trailing, frame_levels.len(), duration_ms,
                );
            }
        }
    }
}

pub(crate) fn resample_mono_fft(samples: &[f32], source_rate: u32, target_rate: u32) -> Result<Vec<f32>, String> {
    if samples.is_empty() || source_rate == 0 || target_rate == 0 {
        return Err("voice_lab:take_has_no_audio".to_string());
    }
    if source_rate == target_rate {
        return Ok(samples.iter().copied().map(safe_sample).collect());
    }

    MonoFft::new(source_rate, target_rate)
        .and_then(|mut resampler| resampler.process(samples))
        .map_err(|error| format!("voice_lab:{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn partial_fft_clips_keep_exact_duration_without_startup_padding() {
        for (source_rate, frames) in [(44_100, 33), (48_000, 1024), (16_000, 33)] {
            let samples = vec![0.25; frames];
            let output = resample_mono_fft(&samples, source_rate, 32_000).unwrap();
            assert_eq!(output.len(), frames * 32_000 / source_rate as usize);
            assert!(output.iter().all(|sample| sample.is_finite()));
            assert!(output.iter().any(|sample| sample.abs() > 0.1));
        }
    }

    #[test]
    fn guided_capture_contention_rejects_take_without_blocking_status_or_next_take() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(1).unwrap();
        append_guided_f32(&[0.2; 32_000], 32_000, 1);
        let guard = store().lock().unwrap();
        assert_eq!(active_guided_take_line_id(), Some(1));
        // Same-thread lock contention must not block a capture callback.
        append_guided_f32(&[0.2; 640], 32_000, 1);
        drop(guard);
        assert_eq!(take_guided_audio().err().as_deref(), Some("voice_lab:recording_capture_interrupted"));
        assert!(active_guided_take_line_id().is_none());
        arm_guided_take(2).unwrap();
        append_guided_f32(&[0.2; 32_000], 32_000, 1);
        assert!(take_guided_audio().is_ok());
        cancel_guided_take();
    }

    #[test]
    fn stereo_48khz_take_is_downmixed_and_fft_resampled_to_32khz() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        assert!(active_guided_take_line_id().is_none());
        arm_guided_take(1).expect("arm guided take");
        assert_eq!(active_guided_take_line_id(), Some(1));
        let mut stereo = Vec::with_capacity(48_000 * 2);
        for index in 0..48_000 {
            let sample = (TAU * 440.0 * index as f32 / 48_000.0).sin() * 0.2;
            stereo.push(sample);
            stereo.push(sample * 0.9);
        }
        append_guided_f32(&stereo, 48_000, 2);
        let (captured, review) = take_guided_audio().expect("finalized guided take");
        assert!(active_guided_take_line_id().is_none());
        assert_eq!(captured.line_id, 1);
        assert_eq!(captured.samples_mono.len(), 32_000);
        assert_eq!(captured.source_sample_rate_hz, 48_000);
        assert_eq!(captured.native_rate_samples_mono.len(), 48_000);
        assert!(review.duration_ms >= 999 && review.duration_ms <= 1_001);
        assert!(review.quality_blocker.is_empty());
    }

    #[test]
    fn modest_clipping_is_advisory_and_keeps_acceptance_unchanged() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(3).expect("arm guided take");
        let mut samples = (0..32_000)
            .map(|index| if index % 2 == 0 { 0.20 } else { -0.20 })
            .collect::<Vec<_>>();
        for (index, sample) in samples[..640].iter_mut().enumerate() {
            *sample = if index % 2 == 0 { 1.0 } else { -1.0 };
        }
        append_guided_f32(&samples, 32_000, 1);
        let (_, review) = take_guided_audio().expect("finalized review take");
        assert!(review.quality_blocker.is_empty());
        assert_eq!(review.review_advice, vec!["voice_lab:review:possible_clipping"]);
    }

    #[test]
    fn continuous_clean_speech_does_not_invent_noise_evidence() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(6).expect("arm guided take");
        let samples = (0..64_000)
            .map(|index| if index % 2 == 0 { 0.10 } else { -0.10 })
            .collect::<Vec<_>>();
        append_guided_f32(&samples, 32_000, 1);
        let (_, review) = take_guided_audio().expect("clean review");
        assert!(review.quality_blocker.is_empty());
        assert!(review.review_advice.is_empty());
        assert!(review.warning_intervals.is_empty());
        assert!(!review.warning_intervals_truncated);
    }

    #[test]
    fn audible_quiet_edge_energy_is_replay_advice_not_a_training_blocker() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(7).expect("arm guided take");
        let mut samples = Vec::new();
        for (count, volume) in [(9_600, 0.03_f32), (140_800, 0.15), (9_600, 0.03)] {
            samples.extend((0..count).map(|index| if index % 2 == 0 { volume } else { -volume }));
        }
        append_guided_f32(&samples, 32_000, 1);
        let (captured, review) = take_guided_audio().expect("room-sound review");
        assert!(review.quality_blocker.is_empty());
        assert_eq!(captured.samples_mono.len(), samples.len());
        assert_eq!(review.review_advice, vec!["voice_lab:review:possible_room_sound"]);
    }

    #[test]
    fn long_edge_pause_is_review_only_and_does_not_trim_the_audio() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(8).expect("arm guided take");
        let mut samples = vec![0.0_f32; 96_000];
        samples.extend((0..64_000).map(|index| if index % 2 == 0 { 0.12 } else { -0.12 }));
        append_guided_f32(&samples, 32_000, 1);
        let (captured, review) = take_guided_audio().expect("long-pause review");
        assert_eq!(captured.samples_mono.len(), samples.len());
        assert!(review.quality_blocker.is_empty());
        assert!(review.review_advice.iter().any(|item| item == "voice_lab:review:long_edge_pause"));
    }

    #[test]
    fn clipped_take_is_reviewable_but_not_quality_acceptable() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(3).expect("arm guided take");
        let mut samples = vec![0.20_f32; 32_000];
        for sample in &mut samples[..2_000] {
            *sample = 1.0;
        }
        append_guided_f32(&samples, 32_000, 1);
        let (_, review) = take_guided_audio().expect("finalized clipped take");
        assert_eq!(
            review.quality_blocker,
            "voice_lab:take_signal_unusable:severe_clipping"
        );
    }

    #[test]
    fn very_low_take_is_reviewable_but_not_quality_acceptable() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(4).expect("arm guided take");
        let samples = (0..32_000)
            .map(|index| if index % 2 == 0 { 0.0065 } else { -0.0065 })
            .collect::<Vec<_>>();
        append_guided_f32(&samples, 32_000, 1);
        let (_, review) = take_guided_audio().expect("finalized low take");
        assert_eq!(
            review.quality_blocker,
            "voice_lab:take_signal_unusable:signal_too_low"
        );
    }

    #[test]
    fn large_dc_offset_take_is_reviewable_but_not_quality_acceptable() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(5).expect("arm guided take");
        let samples = (0..32_000)
            .map(|index| if index % 2 == 0 { 0.20 } else { 0.08 })
            .collect::<Vec<_>>();
        append_guided_f32(&samples, 32_000, 1);
        let (_, review) = take_guided_audio().expect("finalized dc-offset take");
        assert_eq!(
            review.quality_blocker,
            "voice_lab:take_signal_unusable:dc_offset_too_high"
        );
    }

    #[test]
    fn clipping_intervals_are_exact_20ms_replay_hints_not_new_blockers() {
        let mut samples = (0..64_000).map(|i| if i % 2 == 0 { 0.12 } else { -0.12 })
            .collect::<Vec<_>>();
        for frame in [15_usize, 65_usize] {
            for (i, sample) in samples[frame * 640..(frame + 1) * 640].iter_mut().enumerate() {
                *sample = if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        let original = samples.clone();
        let review = review_guided_samples(3, &samples);
        assert!(review.quality_blocker.is_empty());
        assert_eq!(review.review_advice, vec!["voice_lab:review:possible_clipping"]);
        assert_eq!(review.warning_intervals, vec![
            GuidedReviewInterval { code: "voice_lab:review:possible_clipping", start_ms: 300, end_ms: 320 },
            GuidedReviewInterval { code: "voice_lab:review:possible_clipping", start_ms: 1_300, end_ms: 1_320 },
        ]);
        assert!(!review.warning_intervals_truncated);
        assert_eq!(samples, original, "review cannot alter source PCM");
    }

    #[test]
    fn edge_warning_intervals_use_measured_boundaries_not_noise_claims() {
        let mut samples = Vec::new();
        for (frames, level) in [(9_600, 0.03_f32), (140_800, 0.15_f32), (9_600, 0.03_f32)] {
            samples.extend((0..frames).map(|i| if i % 2 == 0 { level } else { -level }));
        }
        let review = review_guided_samples(7, &samples);
        assert!(review.quality_blocker.is_empty());
        assert_eq!(review.warning_intervals, vec![
            GuidedReviewInterval { code: "voice_lab:review:possible_room_sound", start_ms: 0, end_ms: 300 },
            GuidedReviewInterval { code: "voice_lab:review:possible_room_sound", start_ms: 4_700, end_ms: 5_000 },
        ]);

        let mut paused = vec![0.0_f32; 96_000];
        paused.extend((0..64_000).map(|i| if i % 2 == 0 { 0.12 } else { -0.12 }));
        paused.extend(vec![0.0; 96_000]);
        let review = review_guided_samples(8, &paused);
        assert!(review.quality_blocker.is_empty());
        assert_eq!(review.warning_intervals, vec![
            GuidedReviewInterval { code: "voice_lab:review:long_edge_pause", start_ms: 0, end_ms: 3_000 },
            GuidedReviewInterval { code: "voice_lab:review:long_edge_pause", start_ms: 5_000, end_ms: 8_000 },
        ]);
        assert!(!review.warning_intervals_truncated);
    }

    #[test]
    fn edge_rank_selection_preserves_upper_median_and_minimum_context() {
        // Seven leading frames are excluded from the quiet median; eight
        // trailing frames use the upper median, not the average of two ranks.
        // Deliberately vary edge order so a chronological median is incorrect.
        for (upper, expected_hint) in [(0.030_f32, true), (0.025_f32, false)] {
            let mut levels = vec![0.031_f32; 7];
            levels.extend([0.15_f32; 20]);
            levels.extend([upper, 0.01, upper, 0.01, upper, 0.01, upper, 0.01]);
            let samples: Vec<f32> = levels.iter().flat_map(|&level| {
                (0..REVIEW_FRAME_SAMPLES).map(move |i| if i % 2 == 0 { level } else { -level })
            }).collect();
            let mut advice = Vec::new();
            let mut timeline = ReviewTimeline::default();
            recording_environment_hints(&samples, &mut advice, 700, &mut timeline);
            if expected_hint {
                assert_eq!(advice, vec!["voice_lab:review:possible_room_sound"]);
                assert_eq!(timeline.intervals, vec![GuidedReviewInterval {
                    code: "voice_lab:review:possible_room_sound", start_ms: 540, end_ms: 700,
                }]);
            } else {
                assert!(advice.is_empty());
                assert!(timeline.intervals.is_empty());
            }
            assert!(!timeline.truncated);
        }
    }

    #[test]
    fn too_many_warning_intervals_are_capped_and_truncation_is_disclosed() {
        let mut samples = (0..128 * 640).map(|i| if i % 2 == 0 { 0.12 } else { -0.12 })
            .collect::<Vec<_>>();
        for frame in (0..128_usize).step_by(2) {
            for (i, sample) in samples[frame * 640..(frame + 1) * 640].iter_mut().enumerate() {
                *sample = if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        let review = review_guided_samples(3, &samples);
        assert_eq!(review.quality_blocker, "voice_lab:take_signal_unusable:severe_clipping");
        assert_eq!(review.warning_intervals.len(), MAX_REVIEW_WARNING_INTERVALS);
        assert!(review.warning_intervals_truncated);
        assert_eq!(review.warning_intervals[0].start_ms, 0);
        assert_eq!(review.warning_intervals[11].start_ms, 440);
        assert!(review.warning_intervals.windows(2)
            .all(|pair| pair[0].start_ms <= pair[1].start_ms));
    }

    #[test]
    fn silent_take_is_reviewable_but_not_quality_acceptable() {
        let _serial = TEST_SERIAL.lock().expect("guided take test lock");
        cancel_guided_take();
        arm_guided_take(2).expect("arm guided take");
        append_guided_f32(&vec![0.0; 32_000], 32_000, 1);
        let (_, review) = take_guided_audio().expect("finalized silence");
        assert_eq!(
            review.quality_blocker,
            "voice_lab:take_signal_unusable:rejected_silence"
        );
    }
}
