use super::duration_ms;

// Keep the public Meeting output API stable. RIFF/PCM validation is owned
// by the canonical decoder inside the runtime, so each delivery opens its
// WAV once rather than preflighting a path and reopening it for decoding.
#[path = "meeting_output_runtime.rs"]
mod runtime;

#[cfg(all(test, windows))]
pub(crate) use runtime::decode_quality_asr_pcm;

pub(crate) use runtime::{
    deliver_meeting_output_open_wav_for_source, deliver_meeting_output_native_pcm_for_source,
    MAX_DELIVERY_DEADLINE_MS, confirm_translated_output_released_for_source_switch,
    decode_functional_probe_asr_pcm,
    inactive_original_output_may_need_stop, finish_orphaned_original_output_without_session,
};

#[cfg(windows)]
pub(crate) use runtime::{decode_native_voice_reference, decode_native_voice_source, prepare_native_voice_reference, decode_native_review_pcm};

pub use runtime::{
    cancel_meeting_output_for_generation, clear_prepared_meeting_output_device,
    deliver_meeting_output_wav, deliver_meeting_output_wav_for_source,
    prepare_meeting_output_device, probe_prepared_meeting_output_device_functionally,
    start_original_voice_output, stop_original_voice_output, original_voice_output_healthy,
    MeetingOutputDeliveryReport,
};
