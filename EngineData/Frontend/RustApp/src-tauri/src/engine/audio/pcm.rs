//! Shared PCM arithmetic only; callers retain buffer and lane ownership.
//! Capture keeps partial final frames; guided recording supplies complete frames.
pub(super) fn safe_sample(value: f32) -> f32 {
    if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 }
}

pub(super) fn pcm_i16(sample: i16) -> f32 {
    (sample as f32 / i16::MAX as f32).clamp(-1.0, 1.0)
}

pub(super) fn pcm_u16(sample: u16) -> f32 {
    ((sample as f32 / u16::MAX as f32) * 2.0 - 1.0).clamp(-1.0, 1.0)
}

pub(super) fn mono_frame<T: Copy>(frame: &[T], convert: impl Fn(T) -> f32) -> f32 {
    frame.iter().copied().map(convert).map(safe_sample).sum::<f32>()
        / frame.len().max(1) as f32
}

// Reuse the caller's scratch and reserve once, including a partial last
// frame. Preserve the original direct mono conversion for the fast path.
pub(super) fn convert_and_downmix<T: Copy>(
    samples: &[T], channels: u16, output: &mut Vec<f32>, convert: impl Fn(T) -> f32,
) {
    output.clear();
    let count = usize::from(channels.max(1));
    output.reserve(samples.len().div_ceil(count));
    if count == 1 {
        output.extend(samples.iter().copied().map(convert).map(safe_sample));
    } else {
        output.extend(samples.chunks(count).map(|frame| mono_frame(frame, &convert)));
    }
}

pub(super) fn downmix_f32_into(samples: &[f32], channels: u16, output: &mut Vec<f32>) {
    convert_and_downmix(samples, channels, output, |sample| sample);
}

pub(super) fn downmix_f32(samples: &[f32], channels: u16) -> Vec<f32> {
    let mut output = Vec::new();
    downmix_f32_into(samples, channels, &mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_capture_conversion_preserves_partial_frames_and_reuses_scratch() {
        let mut scratch = Vec::with_capacity(16);
        let cap = scratch.capacity();
        downmix_f32_into(&[f32::NAN, 2.0, -2.0, 0.25, 0.75], 2, &mut scratch);
        assert_eq!(scratch, [0.5, -0.375, 0.75]);
        assert_eq!(scratch.capacity(), cap);
        assert_eq!(downmix_f32(&[f32::INFINITY, -2.0], 1), [0.0, -1.0]);
        convert_and_downmix(&[i16::MIN, i16::MAX, 0], 2, &mut scratch, pcm_i16);
        assert_eq!(scratch, [0.0, 0.0]);
        convert_and_downmix(&[0, u16::MAX, u16::MAX], 2, &mut scratch, pcm_u16);
        assert_eq!(scratch, [0.0, 1.0]);
        downmix_f32_into(&[], 2, &mut scratch);
        assert!(scratch.is_empty());
        assert_eq!(scratch.capacity(), cap);
    }

    #[test]
    fn complete_frame_recording_can_exclude_partial_tail() {
        let data = [0.5, -0.5, 0.75];
        let complete: Vec<_> = data.chunks_exact(2).map(|frame| mono_frame(frame, |sample| sample)).collect();
        assert_eq!(complete, [0.0]);
        assert_eq!(downmix_f32(&data, 2), [0.0, 0.75]);
    }
}
