//! Native Quick Preview. Reuse the VoiceLab build gate and the single
//! helper scheduler/native owner. Preview never approves or selects a voice.
use super::*;
use super::super::my_voice_runtime::{authority, with_runtime};
use super::super::voice_lab_recording::AcceptedGuidedRecording;
use super::super::my_voice_reference::{select_references, synthesis_audio_valid, SYNTHESIS_RATE};
use crate::engine::audio::meeting_output::prepare_native_voice_reference;
use crate::engine::audio::live_segment_writer::{encode_pcm16_wav, write_pcm16_wav};
use translateit_native_cuda::{InferenceInput, InferenceOutput};

const PREVIEW_TEXT: &str = "Good morning, everyone. Thank you for joining this meeting.";

fn synthesize(generation: u64, deadline: Instant, reference: Vec<f32>) -> Result<Vec<f32>, String> {
    with_runtime(generation, deadline, "voice_lab_quick_preview", |request| {
        let binding = request(InferenceInput::BindVoice { reference }, "preview_reference_binding_failed")?;
        let InferenceOutput::VoiceBound(binding) = binding else { return Err("preview_invalid_receipt".into()); };
        let output = request(InferenceInput::Voice { text: PREVIEW_TEXT.into(), binding }, "preview_native_synthesis_failed")?;
        let InferenceOutput::Voice(samples) = output else { return Err("preview_invalid_receipt".into()); };
        if !authority(generation, deadline) || !synthesis_audio_valid(&samples) {
            return Err("preview_audio_artifacts_or_cancelled".into());
        }
        Ok(samples)
    })
}

pub(super) fn generate(accepted: Vec<AcceptedGuidedRecording>) -> QuickVoicePreviewResult {
    if super::super::builtin_voice::meeting_blocks_voice_change() {
        return outcome(false, "resource_busy", "Finish the Meeting and any pending cleanup first.");
    }
    if super::super::voice_lab::voice_backup_active() {
        return outcome(false, "backup_active", "Finish the voice backup or restore first.");
    }
    let started = match begin_voice_lab_build() {
        Ok(s) => s,
        Err(_) => return outcome(false, "resource_busy", "Meeting or another voice creation task is active."),
    };
    let Some(generation) = started.generation else {
        return outcome(false, "resource_unavailable", "Voice creation authority is unavailable.");
    };
    ACTIVE_PREVIEW_GENERATION.store(generation, Ordering::Release);
    let deadline = Instant::now() + TIMEOUT;
    let file = preview_dir().join(PREVIEW_WAV);
    let result = (|| -> Result<(), String> {
        let destination = preview_dir();
        fs::create_dir_all(&destination).map_err(|_| "preview_storage_unavailable")?;
        match fs::remove_file(&file) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err("preview_cleanup_failed".into()),
        }
        let selected = select_references(accepted, 1, || authority(generation, deadline))?
            .pop().ok_or("preview_reference_unusable")?;
        let reference = prepare_native_voice_reference(&selected.samples)?;
        drop(selected);
        let samples = synthesize(generation, deadline, reference)?;
        if !authority(generation, deadline) { return Err("preview_cancelled_or_timed_out".into()); }
        // UI replay only. Meeting still uses direct F32 PCM.
        write_pcm16_wav(&file, SYNTHESIS_RATE as u32, 1, &samples)
            .map_err(|_| "preview_audio_write_failed")?;
        if !authority(generation, deadline) { return Err("preview_cancelled_or_timed_out".into()); }
        Ok(())
    })();
    // A cancellation racing with the final file write wins before success
    // is published. The same build lifecycle serializes that decision.
    let result = result.and_then(|()| {
        super::super::voice_lab::finish_native_voice_preview(generation)
    });
    if result.is_err() { let _ = fail_voice_lab_build(generation); }
    let _ = ACTIVE_PREVIEW_GENERATION.compare_exchange(generation, 0, Ordering::AcqRel, Ordering::Acquire);
    if let Err(blocker) = result {
        let _ = fs::remove_file(&file);
        outcome(false, &blocker, "Native Quick Preview did not complete. Meeting voice was unchanged.")
    } else {
        outcome(true, "preview_ready", "Native preview is ready to listen to in My Voice only.")
    }
}

/// Saved preview uses the same generation, scheduler, synthesis and cleanup
/// owner as Quick Preview. The selected marker and immutable reference are
/// checked before GPU work; the selection guard spans the whole request.
pub(super) fn generate_saved(version_id: &str) -> Result<Vec<u8>, String> {
    use super::super::{builtin_voice, voice_lab, voice_lab_build, voice_lab_recording};
    use super::super::storage_inventory::owned_directory;
    if version_id.len() != 64 || !version_id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("Saved voice identity is invalid.".into());
    }
    let _selection = voice_lab_build::voice_selection_guard().map_err(|_| "Voice selection is busy.")?;
    if builtin_voice::meeting_blocks_voice_change() || voice_lab::voice_lab_build_blocks_meeting()
        || voice_lab_recording::voice_lab_recording_blocks_app_exit() || voice_lab::voice_backup_active() {
        return Err("Finish the current Meeting or My Voice operation first.".into());
    }
    let paths = ProjectPaths::discover();
    if !paths.packaged_context_initialized && !paths.development_root_verified {
        return Err("Local voice storage root could not be verified.".into());
    }
    let storage = VoiceLabStoragePaths::from_project_paths(&paths);
    let base = std::path::Path::new(&paths.user_data_root);
    let version = storage.saved_root.join("VoiceVersions").join(&version_id[..2]).join(version_id);
    if !owned_directory(base, &storage.approved_actor_dir)? || !owned_directory(base, &version)? {
        return Err("Saved voice storage could not be verified.".into());
    }
    let expected = format!("personal:{version_id}");
    if voice_lab::selected_native_identity(&paths)? != expected {
        return Err("The selected voice changed. Refresh and try again.".into());
    }
    let (identity, reference) = voice_lab::selected_native_reference(&paths)?.into_parts();
    if identity != expected { return Err("The selected voice changed.".into()); }
    let started = begin_voice_lab_build()?;
    let generation = started.generation.ok_or("Voice preview authority is unavailable.")?;
    ACTIVE_PREVIEW_GENERATION.store(generation, Ordering::Release);
    let deadline = Instant::now() + TIMEOUT;
    let result = (|| -> Result<Vec<u8>, String> {
        let samples = synthesize(generation, deadline, reference)?;
        if !authority(generation, deadline) || samples.len() as u64 > (MAX_PREVIEW_WAV_BYTES - 44) / 2 {
            return Err("Voice preview was cancelled or exceeded its audio limit.".into());
        }
        let bytes = encode_pcm16_wav(SYNTHESIS_RATE as u32, 1, &samples);
        if !(45..=MAX_PREVIEW_WAV_BYTES).contains(&(bytes.len() as u64)) || !authority(generation, deadline) {
            return Err("Voice preview audio could not be verified.".into());
        }
        voice_lab::finish_native_voice_preview(generation)?;
        Ok(bytes)
    })();
    if result.is_err() { let _ = fail_voice_lab_build(generation); }
    let _ = ACTIVE_PREVIEW_GENERATION.compare_exchange(generation, 0, Ordering::AcqRel, Ordering::Acquire);
    result
}
