use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::engine::paths::ProjectPaths;
use crate::engine::runtime_state::{latest_runtime_session_state, APPLICATION_MEETING_OWNER_ID};

mod storage;

pub use storage::VoiceLabStoragePaths;
pub(crate) use storage::selected_actor_can_replace;
pub(crate) use storage::{version_is_native, rename_actor_version, validate_voice_name, managed_voice_page, delete_managed_voice};
#[cfg(windows)]
pub(crate) use storage::preserve_native_version;
#[cfg(windows)]
pub(crate) use storage::{selected_native_identity, selected_native_reference, NativeSelectedReference, install_native_builtin, native_builtin_preview};
pub(crate) use storage::{inspect_accepted_take_recovery, AcceptedTakeRecoveryInspection};
pub(crate) use storage::{preserve_training_checkpoints, training_recovery_status, TrainingRecoveryStatus, create_voice_backup, check_voice_backup, restore_voice_backup, voice_backup_active, BackupReport, actor_version_page, activate_archived_personal_voice, selected_personal_actor_matches_version, ActorVersionPage, archive_guided_take, legacy_protection_status, migrate_legacy_recordings, saved_recordings_page, saved_recording_audio, choose_archived_takes, ArchivedSelection, archived_frozen_review_matches, LegacyMigrationResult, LegacyProtectionStatus, SavedRecordingPage, sha256_digest};
pub(crate) use storage::{
    activate_stored_personal_voice, archive_selected_personal_voice,
    recover_selected_actor_if_missing, selected_voice_info,
};
use storage::{prepare_guided_dataset_at, prepare_guided_dataset_from_archive_at, promote_voice_actor_candidate_at, validate_actor_package};
#[cfg(test)]
use storage::{
    canonical_take_file_name, validate_guided_dataset_manifest, write_json,
};

pub(super) const VOICE_LAB_SCHEMA_VERSION: u32 = 1;
pub(super) const VOICE_ACTOR_ENGINE: &str = "gpt-sovits-v2proplus";
pub(super) const VOICE_ACTOR_ENGINE_REVISION: &str = "d523079fc05d9a8028d6085bffe4a2757c32abb6";
const ACTOR_MANIFEST_FILE: &str = "actor.json";
const GPT_WEIGHT_FILE: &str = "gpt.ckpt";
const SOVITS_WEIGHT_FILE: &str = "sovits.pth";
const REFERENCE_WAV_FILE: &str = "reference.wav";
const DATASET_MANIFEST_FILE: &str = "dataset.json";
const CANONICAL_SAMPLE_RATE: u32 = 32_000;
const CANONICAL_CHANNELS: u16 = 1;
const CANONICAL_BITS_PER_SAMPLE: u16 = 16;
pub(super) const MIN_REFERENCE_MS: u64 = 3_000;
pub(super) const MAX_REFERENCE_MS: u64 = 10_000;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuidedTakeContract {
    pub line_id: u32,
    pub exact_text: String,
    pub wav_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuidedEvaluationLineContract {
    pub line_id: u32,
    pub exact_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuidedDatasetManifest {
    pub schema_version: u32,
    pub authorized_voice_confirmed: bool,
    pub takes: Vec<GuidedTakeContract>,
    pub held_out_lines: Vec<GuidedEvaluationLineContract>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VoiceActorPackageManifest {
    pub schema_version: u32,
    pub engine: String,
    pub engine_revision: String,
    pub gpt_weight_file: String,
    pub sovits_weight_file: String,
    pub reference_wav_file: String,
    pub reference_text: String,
    pub reference_duration_ms: u64,
    pub held_out_evaluation_complete: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VoiceLabBuildSnapshot {
    pub active: bool,
    pub generation: Option<u64>,
    pub phase: String,
    pub cancel_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildPhase {
    Preparing,
    Training,
    Evaluating,
    Cancelling,
}

impl BuildPhase {
    fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Training => "training",
            Self::Evaluating => "evaluating",
            Self::Cancelling => "cancelling",
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveBuild {
    generation: u64,
    phase: BuildPhase,
    cancel_requested: bool,
}

#[derive(Debug, Default)]
struct BuildLifecycle {
    next_generation: u64,
    active: Option<ActiveBuild>,
}

impl BuildLifecycle {
    fn snapshot(&self) -> VoiceLabBuildSnapshot {
        match self.active.as_ref() {
            Some(active) => VoiceLabBuildSnapshot {
                active: true,
                generation: Some(active.generation),
                phase: active.phase.as_str().to_string(),
                cancel_requested: active.cancel_requested,
            },
            None => idle_snapshot(),
        }
    }

    fn begin(&mut self) -> Result<VoiceLabBuildSnapshot, String> {
        if self.active.is_some() {
            return Err("voice_lab:build_already_active".to_string());
        }
        self.next_generation = self.next_generation.saturating_add(1).max(1);
        self.active = Some(ActiveBuild {
            generation: self.next_generation,
            phase: BuildPhase::Preparing,
            cancel_requested: false,
        });
        Ok(self.snapshot())
    }

    fn transition(
        &mut self,
        generation: u64,
        expected: BuildPhase,
        next: BuildPhase,
    ) -> Result<VoiceLabBuildSnapshot, String> {
        let Some(active) = self.active.as_mut() else {
            return Err("voice_lab:no_active_build".to_string());
        };
        if active.generation != generation {
            return Err("voice_lab:stale_build_generation".to_string());
        }
        if active.phase != expected || active.cancel_requested {
            return Err("voice_lab:invalid_build_transition".to_string());
        }
        active.phase = next;
        Ok(self.snapshot())
    }

    fn cancel(&mut self, generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
        let Some(active) = self.active.as_mut() else {
            return Err("voice_lab:no_active_build".to_string());
        };
        if active.generation != generation {
            return Err("voice_lab:stale_build_generation".to_string());
        }
        if active.phase != BuildPhase::Cancelling {
            active.cancel_requested = true;
            active.phase = BuildPhase::Cancelling;
        }
        Ok(self.snapshot())
    }

    fn complete_review<F>(
        &mut self, generation: u64, publish: F,
    ) -> Result<VoiceLabBuildSnapshot, String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        let active = self.active.as_ref().ok_or("voice_lab:no_active_build")?;
        if active.generation != generation {
            return Err("voice_lab:stale_build_generation".into());
        }
        if active.phase != BuildPhase::Evaluating || active.cancel_requested {
            return Err("voice_lab:completion_blocked_by_lifecycle".into());
        }
        // The caller retains the existing lifecycle mutex while this
        // create-only small receipt is published. Stop cannot interleave.
        publish()?;
        self.finish(generation)
    }

    fn finish(&mut self, generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
        let Some(active) = self.active.as_ref() else {
            return Err("voice_lab:no_active_build".to_string());
        };
        if active.generation != generation {
            return Err("voice_lab:stale_build_generation".to_string());
        }
        if !matches!(active.phase, BuildPhase::Evaluating | BuildPhase::Cancelling) {
            return Err("voice_lab:invalid_build_transition".to_string());
        }
        self.active = None;
        Ok(self.snapshot())
    }

    fn fail(&mut self, generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
        let Some(active) = self.active.as_ref() else {
            return Err("voice_lab:no_active_build".to_string());
        };
        if active.generation != generation {
            return Err("voice_lab:stale_build_generation".to_string());
        }
        self.active = None;
        Ok(self.snapshot())
    }

    fn blocks_meeting(&self) -> bool {
        self.active.is_some()
    }
}

static BUILD_STATE: OnceLock<Mutex<BuildLifecycle>> = OnceLock::new();

fn build_store() -> &'static Mutex<BuildLifecycle> {
    BUILD_STATE.get_or_init(|| Mutex::new(BuildLifecycle::default()))
}



fn idle_snapshot() -> VoiceLabBuildSnapshot {
    VoiceLabBuildSnapshot {
        active: false,
        generation: None,
        phase: "idle".to_string(),
        cancel_requested: false,
    }
}

fn meeting_blocks_voice_lab() -> bool {
    let report = latest_runtime_session_state();
    match report.snapshot {
        Some(snapshot) => snapshot.owner_id == APPLICATION_MEETING_OWNER_ID,
        None => report.has_active_session,
    }
}

pub fn current_voice_lab_build_snapshot() -> VoiceLabBuildSnapshot {
    build_store()
        .lock()
        .map(|state| state.snapshot())
        .unwrap_or_else(|_| VoiceLabBuildSnapshot {
            active: true,
            generation: None,
            phase: "state_unavailable".to_string(),
            cancel_requested: true,
        })
}

pub fn voice_lab_build_blocks_meeting() -> bool {
    let active = build_store()
        .lock()
        .map(|state| state.blocks_meeting())
        .unwrap_or(true);
    active || super::voice_lab_build::build_process_cleanup_pending()
}

pub fn begin_voice_lab_build() -> Result<VoiceLabBuildSnapshot, String> {
    // The updater cannot take its exclusive reservation between a successful
    // Meeting check and the canonical VoiceLab build generation claim.
    let _update_admission = crate::engine::runtime_state::admit_app_runtime_operation()
        .map_err(str::to_string)?;
    if meeting_blocks_voice_lab() {
        return Err("voice_lab:meeting_active".to_string());
    }
    // Same lock order as native model admission: helper -> VoiceLab.
    // Release idle inference models before training or quick preview.
    let mut helper = super::helper_bridge_runtime::runtime().try_lock()
        .map_err(|_| "voice_lab:inference_owner_busy".to_string())?;
    if !helper.release_idle_native_inference() || meeting_blocks_voice_lab() {
        return Err("voice_lab:inference_owner_busy".into());
    }
    super::helper_bridge::invalidate_required_outbound_readiness_for_voice_change();
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .begin()
}

pub fn mark_voice_lab_build_training(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .transition(generation, BuildPhase::Preparing, BuildPhase::Training)
}

#[cfg(windows)]
pub(super) fn mark_native_voice_evaluating(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store().lock().map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .transition(generation, BuildPhase::Preparing, BuildPhase::Evaluating)
}

pub fn mark_voice_lab_build_evaluating(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .transition(generation, BuildPhase::Training, BuildPhase::Evaluating)
}

pub fn request_voice_lab_build_cancel(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .cancel(generation)
}

/// Atomically publish a ready-for-review receipt and finish one build.
//// Stop requests share this lifecycle mutex: either a Stop wins first and
//// the receipt is never written, or the completed build wins and Stop sees
//// an idle generation. Disk work here is one small receipt write, never
//// a checkpoint hash or model load.
pub fn commit_voice_lab_review_if_active<F>(
    generation: u64, publish: F,
) -> Result<VoiceLabBuildSnapshot, String>
where
    F: FnOnce() -> Result<(), String>,
{
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .complete_review(generation, publish)
}

pub fn finish_voice_lab_build(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .finish(generation)
}

// Preview is not a completed trained actor or an approval. Serialize
// its final success against the same build cancellation authority.
#[cfg(windows)]
pub(super) fn finish_native_voice_preview(generation: u64) -> Result<(), String> {
    let mut state = build_store().lock().map_err(|_| "voice_lab:build_state_unavailable")?;
    let active = state.active.as_ref().ok_or("voice_lab:no_active_build")?;
    if active.generation != generation || active.phase != BuildPhase::Preparing
        || active.cancel_requested {
        return Err("preview_cancelled_or_stale".into());
    }
    state.fail(generation)?;
    Ok(())
}

pub fn fail_voice_lab_build(generation: u64) -> Result<VoiceLabBuildSnapshot, String> {
    build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?
        .fail(generation)
}

pub fn prepare_guided_dataset(
    paths: &ProjectPaths,
    generation: u64,
    manifest: &GuidedDatasetManifest,
) -> Result<PathBuf, String> {
    ensure_build_generation(generation, BuildPhase::Preparing)?;
    prepare_guided_dataset_at(&VoiceLabStoragePaths::from_project_paths(paths), manifest)
}

pub fn prepare_guided_dataset_from_archives(
    paths: &ProjectPaths,
    generation: u64,
    manifest: &GuidedDatasetManifest,
    archive_ids: &[String],
) -> Result<(), String> {
    ensure_build_generation(generation, BuildPhase::Preparing)?;
    prepare_guided_dataset_from_archive_at(
        &VoiceLabStoragePaths::from_project_paths(paths), manifest, archive_ids,
    )
}

pub fn promote_voice_actor_candidate(paths: &ProjectPaths) -> Result<(), String> {
    if meeting_blocks_voice_lab() {
        return Err("voice_lab:meeting_active".to_string());
    }
    if voice_lab_build_blocks_meeting() {
        return Err("voice_lab:build_active".to_string());
    }
    promote_voice_actor_candidate_at(&VoiceLabStoragePaths::from_project_paths(paths))
}

pub fn approved_voice_actor_ready(storage: &VoiceLabStoragePaths) -> bool {
    storage::selected_actor_ready(storage)
}

fn ensure_build_generation(generation: u64, phase: BuildPhase) -> Result<(), String> {
    let guard = build_store()
        .lock()
        .map_err(|_| "voice_lab:build_state_unavailable".to_string())?;
    let Some(active) = guard.active.as_ref() else {
        return Err("voice_lab:no_active_build".to_string());
    };
    if active.generation != generation {
        return Err("voice_lab:stale_build_generation".to_string());
    }
    if active.phase != phase || active.cancel_requested {
        return Err("voice_lab:invalid_build_transition".to_string());
    }
    Ok(())
}



















#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_root(label: &str) -> PathBuf {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("translateit_voicelab_{label}_{now}"))
    }

    #[test]
    fn native_evaluation_can_skip_training_and_stop_prevents_review_publication() {
        let mut state = BuildLifecycle::default();
        let generation = state.begin().unwrap().generation.unwrap();
        assert!(state.transition(generation, BuildPhase::Preparing, BuildPhase::Evaluating).is_ok());
        assert!(state.cancel(generation).is_ok());
        let mut published = false;
        assert!(state.complete_review(generation, || { published = true; Ok(()) }).is_err());
        assert!(!published);
        assert!(state.fail(generation).is_ok());
    }

    #[test]
    fn review_completion_refuses_a_prior_stop_without_publishing() {
        use std::cell::Cell;
        let mut state = BuildLifecycle::default();
        let gen = state.begin().unwrap().generation.unwrap();
        state.transition(gen, BuildPhase::Preparing, BuildPhase::Training).unwrap();
        state.transition(gen, BuildPhase::Training, BuildPhase::Evaluating).unwrap();
        state.cancel(gen).unwrap();
        let published = Cell::new(false);
        assert!(state.complete_review(gen, || {
            published.set(true);
            Ok(())
        }).is_err());
        assert!(!published.get());
        assert_eq!(state.snapshot().phase, "cancelling");
    }

    #[test]
    fn reviewed_completion_wins_before_later_stop() {
        let mut state = BuildLifecycle::default();
        let gen = state.begin().unwrap().generation.unwrap();
        state.transition(gen, BuildPhase::Preparing, BuildPhase::Training).unwrap();
        state.transition(gen, BuildPhase::Training, BuildPhase::Evaluating).unwrap();
        let mut invoked = 0;
        state.complete_review(gen, || {
            invoked += 1;
            Ok(())
        }).unwrap();
        assert_eq!(invoked, 1);
        assert!(!state.snapshot().active);
        assert!(state.cancel(gen).is_err());
    }

    #[test]
    fn receipt_write_failure_does_not_complete_build() {
        let mut state = BuildLifecycle::default();
        let gen = state.begin().unwrap().generation.unwrap();
        state.transition(gen, BuildPhase::Preparing, BuildPhase::Training).unwrap();
        state.transition(gen, BuildPhase::Training, BuildPhase::Evaluating).unwrap();
        assert!(state.complete_review(gen, || Err("receipt_write_failed".into())).is_err());
        assert_eq!(state.snapshot().phase, "evaluating");
        assert!(state.cancel(gen).is_ok());
    }

    fn write_wav(path: &Path, duration_ms: u64) {
        let samples = u64::from(CANONICAL_SAMPLE_RATE) * duration_ms / 1_000;
        let data_size = samples.saturating_mul(2) as u32;
        let mut bytes = Vec::with_capacity(44 + data_size as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36u32.saturating_add(data_size)).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&CANONICAL_CHANNELS.to_le_bytes());
        bytes.extend_from_slice(&CANONICAL_SAMPLE_RATE.to_le_bytes());
        bytes.extend_from_slice(&(CANONICAL_SAMPLE_RATE * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&CANONICAL_BITS_PER_SAMPLE.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        bytes.resize(44 + data_size as usize, 0);
        fs::create_dir_all(path.parent().expect("wav parent")).expect("create wav parent");
        fs::write(path, bytes).expect("write wav");
    }

    fn dataset() -> GuidedDatasetManifest {
        GuidedDatasetManifest {
            schema_version: VOICE_LAB_SCHEMA_VERSION,
            authorized_voice_confirmed: true,
            takes: vec![GuidedTakeContract {
                line_id: 1,
                exact_text: "Tomorrow we will review the project timeline.".to_string(),
                wav_file: canonical_take_file_name(1),
            }],
            held_out_lines: vec![GuidedEvaluationLineContract {
                line_id: 101,
                exact_text: "The meeting begins after everyone is ready.".to_string(),
            }],
        }
    }

    fn actor_manifest(duration_ms: u64) -> VoiceActorPackageManifest {
        VoiceActorPackageManifest {
            schema_version: VOICE_LAB_SCHEMA_VERSION,
            engine: VOICE_ACTOR_ENGINE.to_string(),
            engine_revision: VOICE_ACTOR_ENGINE_REVISION.to_string(),
            gpt_weight_file: GPT_WEIGHT_FILE.to_string(),
            sovits_weight_file: SOVITS_WEIGHT_FILE.to_string(),
            reference_wav_file: REFERENCE_WAV_FILE.to_string(),
            reference_text: "Tomorrow we will review the project timeline.".to_string(),
            reference_duration_ms: duration_ms,
            held_out_evaluation_complete: true,
        }
    }

    fn write_actor(dir: &Path, marker: &[u8]) {
        fs::create_dir_all(dir).expect("create actor");
        fs::write(dir.join(GPT_WEIGHT_FILE), marker).expect("gpt weight");
        fs::write(dir.join(SOVITS_WEIGHT_FILE), marker).expect("sovits weight");
        write_wav(&dir.join(REFERENCE_WAV_FILE), 4_000);
        write_json(&dir.join(ACTOR_MANIFEST_FILE), &actor_manifest(4_000)).expect("manifest");
    }

    #[test]
    fn interrupted_single_actor_backup_is_restored_without_discarding_data() {
        let root = test_root("actor-single-backup");
        let paths = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        let previous = paths.saved_root.join(".MyVoice.builtin-previous");
        write_actor(&previous, b"safe-personal-backup");
        assert!(!paths.approved_actor_dir.exists());

        assert_eq!(recover_selected_actor_if_missing(&paths), Ok(true));
        assert_eq!(fs::read(paths.approved_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"safe-personal-backup");
        assert!(!previous.exists());
        assert_eq!(recover_selected_actor_if_missing(&paths), Ok(false));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn actor_recovery_rejects_ambiguous_or_invalid_backups_without_removing_them() {
        let root = test_root("actor-backup-guard");
        let paths = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        let previous = paths.saved_root.join(".MyVoice.previous");
        let builtin_previous = paths.saved_root.join(".MyVoice.builtin-previous");
        write_actor(&previous, b"trained-backup");
        write_actor(&builtin_previous, b"built-in-backup");

        assert!(recover_selected_actor_if_missing(&paths).is_err());
        assert!(!paths.approved_actor_dir.exists());
        assert!(previous.exists() && builtin_previous.exists());

        fs::remove_dir_all(&builtin_previous).unwrap();
        fs::write(previous.join(ACTOR_MANIFEST_FILE), b"invalid").unwrap();
        assert!(recover_selected_actor_if_missing(&paths).is_err());
        assert!(!paths.approved_actor_dir.exists());
        assert!(previous.join(ACTOR_MANIFEST_FILE).is_file());

        write_actor(&previous, b"validated-backup");
        write_actor(&paths.approved_actor_dir, b"selected-current-voice");
        assert!(recover_selected_actor_if_missing(&paths).is_err());
        assert_eq!(fs::read(paths.approved_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"selected-current-voice");
        assert!(previous.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn legacy_personal_voice_survives_builtin_selection_and_is_restored() {
        let root = test_root("personal-switch");
        let paths = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        write_actor(&paths.approved_actor_dir, b"my-custom-model");
        assert_eq!(selected_voice_info(&paths).kind, "personal");
        archive_selected_personal_voice(&paths).expect("archive legacy custom");
        assert_eq!(fs::read(paths.stored_personal_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"my-custom-model");

        write_actor(&paths.approved_actor_dir, b"builtin-model");
        let manifest_path = paths.approved_actor_dir.join(ACTOR_MANIFEST_FILE);
        let mut manifest: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["builtin_voice"] = serde_json::json!(true);
        manifest["builtin_voice_id"] = serde_json::json!("FemaleVoice");
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let selected = selected_voice_info(&paths);
        assert_eq!(selected.kind, "built_in");
        assert_eq!(selected.builtin_id.as_deref(), Some("FemaleVoice"));
        assert!(selected.approved_ready);

        // Native Windows deliberately protects legacy weights but cannot use
        // them as an approved native clone. Preserve the old platform's
        // restore fixture without expecting a forbidden Windows activation.
        if cfg!(windows) {
            assert!(!selected.personal_available);
            assert_eq!(activate_stored_personal_voice(&paths),
                Err("voice_lab:choose_native_saved_version".to_string()));
            assert_eq!(selected_voice_info(&paths).kind, "built_in");
            assert_eq!(fs::read(paths.approved_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"builtin-model");
        } else {
            assert!(selected.personal_available);
            activate_stored_personal_voice(&paths).expect("restore personal voice");
            assert_eq!(selected_voice_info(&paths).kind, "personal");
            assert_eq!(fs::read(paths.approved_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"my-custom-model");
        }
        assert_eq!(fs::read(paths.stored_personal_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"my-custom-model");
        assert!(paths.stored_personal_actor_dir.join(ACTOR_MANIFEST_FILE).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn interrupted_archive_restores_verified_personal_copy() {
        let root = test_root("personal-recovery");
        let paths = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        write_actor(&paths.approved_actor_dir, b"latest-custom");
        write_actor(&paths.saved_root.join(".PersonalVoice.previous"), b"old-custom");
        fs::create_dir_all(paths.saved_root.join(".PersonalVoice.next")).unwrap();
        fs::write(paths.saved_root.join(".PersonalVoice.next").join("partial"), b"temp").unwrap();
        // Incomplete .next is not silently discarded: restore the valid prior
        // actor and retain the questionable staging tree for investigation.
        let error = archive_selected_personal_voice(&paths).unwrap_err();
        assert!(error.contains("actor_manifest_missing"), "{error}");
        assert_eq!(fs::read(paths.stored_personal_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"old-custom");
        assert!(paths.saved_root.join(".PersonalVoice.next").exists());
        // Explicit test-fixture cleanup permits the safe archive transaction.
        fs::remove_dir_all(paths.saved_root.join(".PersonalVoice.next")).unwrap();
        archive_selected_personal_voice(&paths).expect("archive after explicit staging cleanup");
        assert_eq!(fs::read(paths.stored_personal_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"latest-custom");
        assert!(!paths.saved_root.join(".PersonalVoice.previous").exists());
        assert!(!paths.saved_root.join(".PersonalVoice.next").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn invalid_archive_never_overwrites_user_voice() {
        let root = test_root("personal-guard");
        let paths = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        write_actor(&paths.approved_actor_dir, b"preserve-custom");
        fs::create_dir_all(&paths.stored_personal_actor_dir).unwrap();
        fs::write(paths.stored_personal_actor_dir.join(ACTOR_MANIFEST_FILE), b"invalid").unwrap();
        assert!(archive_selected_personal_voice(&paths).is_err());
        assert_eq!(fs::read(paths.approved_actor_dir.join(GPT_WEIGHT_FILE)).unwrap(), b"preserve-custom");
        assert_eq!(fs::read(paths.stored_personal_actor_dir.join(ACTOR_MANIFEST_FILE)).unwrap(), b"invalid");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn lifecycle_is_generation_bound_and_cancel_does_not_fake_completion() {
        let mut lifecycle = BuildLifecycle::default();
        let start = lifecycle.begin().expect("start");
        let generation = start.generation.expect("generation");
        assert!(lifecycle.blocks_meeting());
        assert_eq!(lifecycle.finish(generation), Err("voice_lab:invalid_build_transition".to_string()));
        lifecycle
            .transition(generation, BuildPhase::Preparing, BuildPhase::Training)
            .expect("training");
        let cancelling = lifecycle.cancel(generation).expect("cancel");
        assert!(cancelling.cancel_requested);
        assert_eq!(cancelling.phase, "cancelling");
        lifecycle.finish(generation).expect("cancel complete");
        assert!(!lifecycle.blocks_meeting());
    }

    #[test]
    fn dataset_requires_authorization_and_true_held_out_lines() {
        let mut manifest = dataset();
        manifest.authorized_voice_confirmed = false;
        assert_eq!(
            validate_guided_dataset_manifest(&manifest),
            Err("voice_lab:voice_authorization_required".to_string())
        );
        let mut manifest = dataset();
        manifest.held_out_lines[0].exact_text = manifest.takes[0].exact_text.clone();
        assert_eq!(
            validate_guided_dataset_manifest(&manifest),
            Err("voice_lab:held_out_line_used_for_training".to_string())
        );
    }

    #[test]
    fn legacy_guided_dataset_remains_valid_without_native_sidecars() {
        let root = test_root("dataset");
        let storage = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        write_wav(&storage.takes_dir.join(canonical_take_file_name(1)), 1_200);
        let path = prepare_guided_dataset_at(&storage, &dataset()).expect("prepare dataset");
        assert!(path.is_file());
        assert!(storage.build_dataset_dir.join(canonical_take_file_name(1)).is_file());
        assert!(!storage.build_dataset_dir.join("NativeRate").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn native_reference_freeze_retains_sidecar_in_immutable_archive_only() {
        let root = test_root("native-dataset");
        let storage = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        let filename = canonical_take_file_name(1);
        let accepted = storage.takes_dir.join(&filename);
        let sidecar = storage.takes_dir.join("NativeRate").join(&filename);
        write_wav(&accepted, 1_200);
        // The microphone may itself deliver 32 kHz; the snapshot is format-agnostic.
        write_wav(&sidecar, 1_200);
        let canonical_bytes = fs::read(&accepted).expect("read canonical source");
        let native_bytes = fs::read(&sidecar).expect("read native source");
        let manifest = dataset();
        let archive_id = archive_guided_take(&storage, 1, &manifest.takes[0].exact_text, &accepted, Some(&sidecar))
            .expect("archive exact accepted pair");

        prepare_guided_dataset_at(&storage, &manifest).expect("freeze dataset");
        let frozen_canonical = storage.build_dataset_dir.join(&filename);
        let archived_native = storage.saved_root.join("Recordings").join(&archive_id[..2])
            .join(&archive_id).join("native-rate.wav");
        assert_eq!(fs::read(&frozen_canonical).unwrap(), canonical_bytes);
        assert!(!storage.build_dataset_dir.join("NativeRate").exists());
        assert_eq!(fs::read(&archived_native).unwrap(), native_bytes);

        fs::write(&sidecar, b"source modified after freeze").unwrap();
        assert_eq!(fs::read(&archived_native).unwrap(), native_bytes);
        assert_eq!(fs::read(&frozen_canonical).unwrap(), canonical_bytes);
        assert_eq!(archived_frozen_review_matches(&storage).unwrap(), None);
        fs::write(&frozen_canonical, b"changed").unwrap();
        assert_eq!(archived_frozen_review_matches(&storage).unwrap(), Some(false));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn malformed_native_rate_sidecar_blocks_replacement_of_frozen_dataset() {
        let root = test_root("invalid-native");
        let storage = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        let filename = canonical_take_file_name(1);
        write_wav(&storage.takes_dir.join(&filename), 1_200);
        let sidecar = storage.takes_dir.join("NativeRate").join(&filename);
        fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        fs::write(&sidecar, b"invalid").unwrap();

        let frozen = storage.build_dataset_dir.join(&filename);
        write_wav(&frozen, 1_400);
        let frozen_bytes = fs::read(&frozen).unwrap();
        assert_eq!(
            prepare_guided_dataset_at(&storage, &dataset()).unwrap_err(),
            "voice_lab:accepted_native_file_untrusted",
        );
        assert_eq!(fs::read(&frozen).unwrap(), frozen_bytes);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn actor_contract_requires_native_weights_reference_and_evaluation() {
        let root = test_root("actor");
        write_actor(&root, b"weight");
        assert!(validate_actor_package(&root).is_ok());
        let mut manifest = actor_manifest(4_000);
        manifest.held_out_evaluation_complete = false;
        write_json(&root.join(ACTOR_MANIFEST_FILE), &manifest).expect("rewrite manifest");
        assert_eq!(
            validate_actor_package(&root),
            Err("voice_lab:actor_evaluation_incomplete".to_string())
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn invalid_rebuild_candidate_never_replaces_current_actor() {
        let root = test_root("promotion");
        let storage = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
        write_actor(&storage.approved_actor_dir, b"old");
        write_actor(&storage.candidate_actor_dir, b"new");
        promote_voice_actor_candidate_at(&storage).expect("first promotion");
        assert_eq!(
            fs::read(storage.approved_actor_dir.join(GPT_WEIGHT_FILE)).expect("approved"),
            b"new"
        );
        // The approved actor is not merely a well-formed personal package:
        // its exact bytes must match one preserved immutable version.
        let versions = actor_version_page(&storage, None).expect("saved versions");
        let selected_version = versions.items.iter()
            .find(|entry| selected_personal_actor_matches_version(&storage, &entry.version_id)
                .unwrap_or(false))
            .expect("reviewed candidate preserved")
            .version_id.clone();
        fs::remove_file(storage.candidate_actor_dir.join(SOVITS_WEIGHT_FILE)).expect("invalidate");
        assert!(promote_voice_actor_candidate_at(&storage).is_err());
        assert_eq!(
            fs::read(storage.approved_actor_dir.join(GPT_WEIGHT_FILE)).expect("preserved"),
            b"new"
        );
        assert!(selected_personal_actor_matches_version(&storage, &selected_version)
            .expect("failed approval did not alter the selected model"));
        let _ = fs::remove_dir_all(root);
    }
}
