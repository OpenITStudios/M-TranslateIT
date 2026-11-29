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

pub(super) fn pcm_i32(sample: i32) -> f32 {
    (sample as f64 / i32::MAX as f64).clamp(-1.0, 1.0) as f32
}

pub(super) fn pcm_i64(sample: i64) -> f32 {
    (sample as f64 / i64::MAX as f64).clamp(-1.0, 1.0) as f32
}

pub(super) fn pcm_u8(sample: u8) -> f32 {
    ((sample as f32 / u8::MAX as f32) * 2.0 - 1.0).clamp(-1.0, 1.0)
}

// Device output uses symmetric signed PCM and unsigned midpoint rounding.
// WAV decoding has a different scale and does not use these functions.
pub(super) fn output_i16(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

pub(super) fn output_u16(value: f32) -> u16 {
    (((value.clamp(-1.0, 1.0) + 1.0) * 0.5) * u16::MAX as f32).round() as u16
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

#[cfg(test)]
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
    fn loopback_integer_formats_keep_existing_scale() {
        assert_eq!(pcm_i32(i32::MIN), -1.0);
        assert_eq!(pcm_i32(i32::MAX), 1.0);
        assert_eq!(pcm_i64(i64::MIN), -1.0);
        assert_eq!(pcm_i64(i64::MAX), 1.0);
        assert_eq!(pcm_u8(0), -1.0);
        assert_eq!(pcm_u8(u8::MAX), 1.0);
        assert_eq!(pcm_u8(128), ((128_f32 / 255.0) * 2.0 - 1.0));
    }

    #[test]
    fn device_output_preserves_format_endpoints_and_silence() {
        for (sample, signed, unsigned) in [
            (-2.0, -32_767, 0), (-1.0, -32_767, 0),
            (-0.5, -16_384, 16_384), (0.0, 0, 32_768),
            (0.25, 8_192, 40_959), (0.5, 16_384, 49_151),
            (1.0, 32_767, 65_535), (2.0, 32_767, 65_535),
        ] {
            assert_eq!(output_i16(sample), signed);
            assert_eq!(output_u16(sample), unsigned);
        }
    }

    #[test]
    fn complete_frame_recording_can_exclude_partial_tail() {
        let data = [0.5, -0.5, 0.75];
        let complete: Vec<_> = data.chunks_exact(2).map(|frame| mono_frame(frame, |sample| sample)).collect();
        assert_eq!(complete, [0.0]);
        assert_eq!(downmix_f32(&data, 2), [0.0, 0.75]);
    }
}
