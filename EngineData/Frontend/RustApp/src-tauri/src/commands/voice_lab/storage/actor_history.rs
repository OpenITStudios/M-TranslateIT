//! Immutable, content-addressed legacy and native personal voice history.
//! A version is a *saved inference package*, NOT an optimizer training checkpoint.
//! Explicit deletion of eligible native versions only; no implicit Meeting selection change.
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::immutable_store::{
    checked_directory, hash_bytes, hash_regular_file, read_regular_bounded, valid_id,
    write_new_synced,
};
use crate::commands::storage_inventory::{linked, owned_directory, ManagedStorageItem, ManagedStoragePage};
use super::{
    validate_actor_package, VoiceLabStoragePaths, ACTOR_MANIFEST_FILE, GPT_WEIGHT_FILE,
    REFERENCE_WAV_FILE, SOVITS_WEIGHT_FILE, VOICE_ACTOR_ENGINE_REVISION,
};
const HISTORY_SCHEMA: u32 = 1;
pub(super) const DISPLAY_NAME_FILE: &str = "display-name.json";
pub(super) const DISPLAY_NAME_LIMIT: u64 = 1024;

pub(crate) fn validate_voice_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 || trimmed.chars().any(|c|
        c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2066}'..='\u{2069}').contains(&c)) {
        return Err("voice_lab:invalid_voice_name".into());
    }
    Ok(trimmed.to_owned())
}

pub(super) fn read_display_name_at(dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join(DISPLAY_NAME_FILE);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("voice_lab:display_name_unavailable".into()),
        Ok(_) => {}
    }
    let bytes = read_regular_bounded(&path, DISPLAY_NAME_LIMIT)?;
    let name: String = serde_json::from_slice(&bytes)
        .map_err(|_| "voice_lab:display_name_invalid")?;
    let normalized = validate_voice_name(&name)?;
    if normalized != name { return Err("voice_lab:display_name_invalid".into()); }
    Ok(Some(name))
}

pub(crate) fn actor_display_name(storage: &VoiceLabStoragePaths, id: &str) -> Result<Option<String>, String> {
    read_display_name_at(&version_directory(storage, id)?)
}

/// Mutable presentation metadata only. Never change version.json, weights,
/// reference audio, the version ID, or the selected actor.
pub(crate) fn rename_actor_version(storage: &VoiceLabStoragePaths, id: &str, name: &str) -> Result<String, String> {
    let name = validate_voice_name(name)?;
    let _lock = VOICE_HISTORY_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "voice_lab:version_lock_unavailable")?;
    let dir = version_directory(storage, id)?;
    // Receipt validation only, not an expensive second package verification.
    version_is_native(storage, id)?;
    let target = dir.join(DISPLAY_NAME_FILE);
    let bytes = serde_json::to_vec(&name).map_err(|_| "voice_lab:display_name_invalid")?;
    let pending = dir.join(".display-name.pending");
    let current = read_display_name_at(&dir)?;
    match fs::symlink_metadata(&pending) {
        Ok(_) => {
            let staged = read_regular_bounded(&pending, DISPLAY_NAME_LIMIT)?;
            if staged != bytes {
                // Only an explicit Rename may supersede a valid uncommitted
                // display name. Invalid/linked/unknown stages stay protected.
                let old: String = serde_json::from_slice(&staged)
                    .map_err(|_| "voice_lab:display_name_pending_needs_recovery")?;
                if validate_voice_name(&old)? != old {
                    return Err("voice_lab:display_name_pending_needs_recovery".into());
                }
                fs::remove_file(&pending).map_err(|_| "voice_lab:display_name_pending_needs_recovery")?;
                if current.as_deref() == Some(name.as_str()) { return Ok(name); }
                write_new_synced(&pending, &bytes)?;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if current.as_deref() == Some(name.as_str()) { return Ok(name); }
            write_new_synced(&pending, &bytes)?;
        }
        Err(_) => return Err("voice_lab:display_name_pending_unavailable".into()),
    }
    // Replace only the presentation file. Never remove the previous file as
    // a fallback; failed replacement leaves the prior committed name intact.
    fs::rename(&pending, &target).map_err(|_| "voice_lab:display_name_commit_failed")?;
    if read_display_name_at(&dir)?.as_deref() != Some(name.as_str()) {
        return Err("voice_lab:display_name_unverified".into());
    }
    Ok(name)
}
pub(super) const NATIVE_REVISION: &str = "zonos3-mini-reference-v1";
const NATIVE_PROFILE: &str = "native-profile.json";
const MAX_NATIVE_PROFILE_BYTES: u64 = 128 * 1024;
const MAX_WEIGHT_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_REFERENCE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
static VOICE_HISTORY_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct FileFingerprint {
    name: String,
    sha256: String,
    bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct VersionReceipt {
    schema_version: u32,
    engine_revision: String,
    files: Vec<FileFingerprint>,
}

fn voice_root(storage: &VoiceLabStoragePaths) -> PathBuf {
    storage.saved_root.join("VoiceVersions")
}

const LEGACY_FILES: [(&str, u64); 4] = [
    (ACTOR_MANIFEST_FILE, MAX_MANIFEST_BYTES), (GPT_WEIGHT_FILE, MAX_WEIGHT_BYTES),
    (SOVITS_WEIGHT_FILE, MAX_WEIGHT_BYTES), (REFERENCE_WAV_FILE, MAX_REFERENCE_BYTES),
];

fn expected_files() -> [(&'static str, u64); 4] { LEGACY_FILES }

pub(super) fn version_files(revision: &str) -> Option<&'static [(&'static str, u64)]> {
    const NATIVE: &[(&str, u64)] = &[
        (NATIVE_PROFILE, MAX_NATIVE_PROFILE_BYTES), (REFERENCE_WAV_FILE, MAX_REFERENCE_BYTES),
    ];
    match revision {
        VOICE_ACTOR_ENGINE_REVISION => Some(&LEGACY_FILES),
        NATIVE_REVISION => Some(NATIVE),
        _ => None,
    }
}

fn receipt_shape(receipt: &VersionReceipt) -> bool {
    receipt.schema_version == HISTORY_SCHEMA
        && version_files(&receipt.engine_revision).is_some_and(|files| {
            receipt.files.len() == files.len()
                && receipt.files.iter().zip(files).all(|(actual, &(name, cap))|
                    actual.name == name && valid_id(&actual.sha256) && (1..=cap).contains(&actual.bytes))
        })
}

fn fingerprint(source: &Path) -> Result<VersionReceipt, String> {
    let source_meta = fs::symlink_metadata(source)
        .map_err(|_| "voice_lab:version_source_unavailable")?;
    if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
        return Err("voice_lab:version_source_invalid".into());
    }
    validate_actor_package(source)?;
    let mut files = Vec::new();
    for (name, limit) in expected_files() {
        let (sha256, bytes) = hash_regular_file(&source.join(name), limit)?;
        files.push(FileFingerprint { name: name.into(), sha256, bytes });
    }
    Ok(VersionReceipt {
        schema_version: HISTORY_SCHEMA,
        engine_revision: VOICE_ACTOR_ENGINE_REVISION.into(),
        files,
    })
}

fn verify_version(dir: &Path, expected: &VersionReceipt, id: &str) -> Result<(), String> {
    let folder_meta = fs::symlink_metadata(dir)
        .map_err(|_| "voice_lab:version_directory_unavailable")?;
    if folder_meta.file_type().is_symlink() || !folder_meta.is_dir() {
        return Err("voice_lab:version_directory_untrusted".into());
    }
    let receipt_bytes = read_regular_bounded(&dir.join("version.json"), MAX_MANIFEST_BYTES)?;
    let stored = serde_json::from_slice::<VersionReceipt>(&receipt_bytes)
        .map_err(|_| "voice_lab:version_receipt_invalid")?;
    let canonical = serde_json::to_vec(&stored).map_err(|_| "voice_lab:version_receipt_invalid")?;
    if hash_bytes(&canonical) != id || stored != *expected
        || !receipt_shape(&stored)
    {
        return Err("voice_lab:version_receipt_mismatch".into());
    }
    let expected_names = version_files(&stored.engine_revision).ok_or("voice_lab:version_engine_unsupported")?;
    if expected.files.len() != expected_names.len() {
        return Err("voice_lab:version_file_list_invalid".into());
    }
    // The native payload is small, and semantic verification must use the
    // exact bytes whose size and digest were checked. Do not stream-hash
    // those same files before reopening them for semantic validation.
    #[cfg(windows)]
    if stored.engine_revision == NATIVE_REVISION {
        let (profile, reference) = read_verified_native_payload(dir, &stored)?;
        return crate::commands::voice_lab_build::native_review::validate_saved_profile(&profile, &reference);
    }
    for (file, &(name, limit)) in expected.files.iter().zip(expected_names) {
        if file.name != name || !valid_id(&file.sha256) {
            return Err("voice_lab:version_file_identity_invalid".into());
        }
        let (hash, bytes) = hash_regular_file(&dir.join(name), limit)?;
        if hash != file.sha256 || bytes != file.bytes {
            return Err("voice_lab:version_file_integrity_failed".into());
        }
    }
    if stored.engine_revision == NATIVE_REVISION {
        return Err("voice_lab:native_profile_windows_only".into());
    }
    validate_actor_package(dir)?;
    Ok(())
}

/// Compare the CURRENT active actor with an immutable version digest.
/// On-demand only: hashing model weights on every status poll is prohibited.
pub(super) fn selected_actor_matches_version(selected: &Path, id: &str) -> Result<bool, String> {
    if !valid_id(id) { return Err("voice_lab:version_id_invalid".into()); }
    let receipt = fingerprint(selected)?;
    let bytes = serde_json::to_vec(&receipt)
        .map_err(|_| "voice_lab:version_receipt_serialize_failed")?;
    Ok(hash_bytes(&bytes) == id)
}

/// This call MUST complete before an actor is replaced or a promotion backup
/// is removed. A failed/corrupt/pending version blocks the replacement.
/// Duplicate packages are verified and reused, never overwritten.
pub(super) fn preserve_actor_version(
    storage: &VoiceLabStoragePaths,
    source: &Path,
) -> Result<String, String> {
    let receipt = fingerprint(source)?;
    persist_version(storage, receipt.clone(), |pending| {
        for file in &receipt.files {
            let from = source.join(&file.name);
            let to = pending.join(&file.name);
            let copied = fs::copy(&from, &to).map_err(|_| "voice_lab:version_copy_failed")?;
            if copied != file.bytes { return Err("voice_lab:version_copy_size_mismatch".into()); }
            OpenOptions::new().write(true).open(&to).and_then(|f| f.sync_all())
                .map_err(|_| "voice_lab:version_sync_failed")?;
        }
        if fingerprint(source)? != receipt { return Err("voice_lab:version_source_changed".into()); }
        Ok(())
    })
}

/// Save the exact reviewed payload; no selected actor mutation. Only the
/// native approval owner calls this after explicit Save Voice confirmation.
#[cfg(windows)]
pub(crate) fn preserve_native_version(storage: &VoiceLabStoragePaths, profile: &[u8], reference: &[u8]) -> Result<String, String> {
    crate::commands::voice_lab_build::native_review::validate_saved_profile(profile, reference)?;
    let receipt = VersionReceipt {
        schema_version: HISTORY_SCHEMA, engine_revision: NATIVE_REVISION.into(),
        files: [(NATIVE_PROFILE, profile), (REFERENCE_WAV_FILE, reference)].into_iter()
            .map(|(name, bytes)| FileFingerprint { name: name.into(), sha256: hash_bytes(bytes), bytes: bytes.len() as u64 }).collect(),
    };
    persist_version(storage, receipt, |pending| {
        write_new_synced(&pending.join(NATIVE_PROFILE), profile)?;
        write_new_synced(&pending.join(REFERENCE_WAV_FILE), reference)
    })
}

fn persist_version(storage: &VoiceLabStoragePaths, receipt: VersionReceipt,
    stage: impl FnOnce(&Path) -> Result<(), String>) -> Result<String, String> {
    let _lock = VOICE_HISTORY_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "voice_lab:version_lock_unavailable")?;
    if !receipt_shape(&receipt) { return Err("voice_lab:version_receipt_invalid".into()); }
    let receipt_bytes = serde_json::to_vec(&receipt)
        .map_err(|_| "voice_lab:version_receipt_serialize_failed")?;
    let id = hash_bytes(&receipt_bytes);
    let root = voice_root(storage);
    checked_directory(&root)?;
    let shard = root.join(&id[..2]);
    checked_directory(&shard)?;
    let saved = shard.join(&id);
    if fs::symlink_metadata(&saved).is_ok() {
        verify_version(&saved, &receipt, &id)?;
        return Ok(id);
    }
    let pending = shard.join(format!(".pending-{id}"));
    if fs::symlink_metadata(&pending).is_ok() {
        verify_version(&pending, &receipt, &id)
            .map_err(|_| "voice_lab:version_pending_needs_recovery".to_string())?;
    } else {
        fs::create_dir(&pending).map_err(|_| "voice_lab:version_stage_create_failed")?;
        stage(&pending)?;
        write_new_synced(&pending.join("version.json"), &receipt_bytes)?;
        verify_version(&pending, &receipt, &id)?;
    }
    fs::rename(&pending, &saved).map_err(|_| "voice_lab:version_commit_failed")?;
    verify_version(&saved, &receipt, &id)?;
    Ok(id)
}

/// Returns only verified packages. Intended for explicit restore/selection
/// integration later; restoring must use the existing Meeting resource guards.
#[allow(dead_code)]
pub(super) fn verify_actor_version(
    storage: &VoiceLabStoragePaths,
    id: &str,
) -> Result<(), String> {
    verify_version_at(&version_directory(storage, id)?, id)
}

fn version_directory(storage: &VoiceLabStoragePaths, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) { return Err("voice_lab:version_id_invalid".into()); }
    let root = voice_root(storage);
    // Neither the library root nor its shard may redirect via symlink.
    let root_meta = fs::symlink_metadata(&root)
        .map_err(|_| "voice_lab:version_library_unavailable")?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err("voice_lab:version_library_untrusted".into());
    }
    let shard = root.join(&id[..2]);
    // Do not let symlinked shard bypass the application's saved storage root.
    let meta = fs::symlink_metadata(&shard).map_err(|_| "voice_lab:version_shard_missing")?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("voice_lab:version_shard_invalid".into());
    }
    let dir = shard.join(id);
    let meta = fs::symlink_metadata(&dir).map_err(|_| "voice_lab:version_directory_unavailable")?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("voice_lab:version_directory_untrusted".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        for ancestor in [&root, &shard, &dir] {
            if fs::symlink_metadata(ancestor).map_err(|_| "voice_lab:version_directory_unavailable")?
                .file_attributes() & 0x400 != 0 {
                return Err("voice_lab:version_directory_untrusted".into());
            }
        }
    }
    Ok(dir)
}

pub(super) fn verify_version_at(dir: &Path, id: &str) -> Result<(), String> {
    let bytes = read_regular_bounded(&dir.join("version.json"), MAX_MANIFEST_BYTES)?;
    let receipt = serde_json::from_slice::<VersionReceipt>(&bytes)
        .map_err(|_| "voice_lab:version_receipt_invalid")?;
    verify_version(dir, &receipt, id)
}


/// Metadata-only dispatch: full file verification remains at the existing
/// activation owner; do not hash legacy weights twice merely to identify kind.
pub(crate) fn version_is_native(storage: &VoiceLabStoragePaths, id: &str) -> Result<bool, String> {
    let bytes = read_regular_bounded(&version_directory(storage, id)?.join("version.json"), MAX_MANIFEST_BYTES)?;
    let receipt: VersionReceipt = serde_json::from_slice(&bytes)
        .map_err(|_| "voice_lab:version_receipt_invalid")?;
    if !receipt_shape(&receipt)
        || hash_bytes(&serde_json::to_vec(&receipt).map_err(|_| "voice_lab:version_receipt_invalid")?) != id {
        return Err("voice_lab:version_receipt_mismatch".into());
    }
    Ok(receipt.engine_revision == NATIVE_REVISION)
}

pub(super) fn verify_native_version(storage: &VoiceLabStoragePaths, id: &str) -> Result<(), String> {
    if !version_is_native(storage, id)? { return Err("native_voice:selection_invalid".into()); }
    verify_actor_version(storage, id)
}

#[cfg(windows)]
pub(super) fn native_version_payload(storage: &VoiceLabStoragePaths, id: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let dir = version_directory(storage, id)?;
    let receipt_bytes = read_regular_bounded(&dir.join("version.json"), MAX_MANIFEST_BYTES)?;
    let receipt: VersionReceipt = serde_json::from_slice(&receipt_bytes)
        .map_err(|_| "voice_lab:version_receipt_invalid")?;
    if !receipt_shape(&receipt) || receipt.engine_revision != NATIVE_REVISION
        || hash_bytes(&receipt_bytes) != id {
        return Err("voice_lab:version_receipt_mismatch".into());
    }
    read_verified_native_payload(&dir, &receipt)
}

// Both callers have already authenticated the receipt and its identity.
// Keep the exact payload verification in one owner; no cached voice bytes.
#[cfg(windows)]
fn read_verified_native_payload(dir: &Path, receipt: &VersionReceipt) -> Result<(Vec<u8>, Vec<u8>), String> {
    if !receipt_shape(receipt) || receipt.engine_revision != NATIVE_REVISION {
        return Err("voice_lab:version_receipt_mismatch".into());
    }
    let profile = read_regular_bounded(&dir.join(NATIVE_PROFILE), MAX_NATIVE_PROFILE_BYTES)?;
    let reference = read_regular_bounded(&dir.join(REFERENCE_WAV_FILE), MAX_REFERENCE_BYTES)?;
    for (bytes, expected) in [profile.as_slice(), reference.as_slice()].into_iter().zip(&receipt.files) {
        if bytes.len() as u64 != expected.bytes || hash_bytes(bytes) != expected.sha256 {
            return Err("voice_lab:version_file_integrity_failed".into());
        }
    }
    Ok((profile, reference))
}

#[cfg(all(test, windows))]
#[test]
fn native_payload_reader_checks_exact_bytes_and_length_for_both_consumers() {
    let root = std::env::temp_dir().join(format!("translateit-native-payload-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let profile = b"profile fixture";
    let reference = b"reference fixture";
    fs::write(root.join(NATIVE_PROFILE), profile).unwrap();
    fs::write(root.join(REFERENCE_WAV_FILE), reference).unwrap();
    let mut receipt = VersionReceipt {
        schema_version: HISTORY_SCHEMA,
        engine_revision: NATIVE_REVISION.into(),
        files: [(NATIVE_PROFILE, profile.as_slice()), (REFERENCE_WAV_FILE, reference.as_slice())]
            .into_iter().map(|(name, bytes)| FileFingerprint {
                name: name.into(), sha256: hash_bytes(bytes), bytes: bytes.len() as u64,
            }).collect(),
    };
    assert_eq!(read_verified_native_payload(&root, &receipt).unwrap(),
        (profile.to_vec(), reference.to_vec()));
    receipt.files[0].bytes += 1;
    assert_eq!(read_verified_native_payload(&root, &receipt).unwrap_err(),
        "voice_lab:version_file_integrity_failed");
    receipt.files[0].bytes -= 1;
    let mut changed = reference.to_vec();
    changed[0] ^= 1;
    fs::write(root.join(REFERENCE_WAV_FILE), changed).unwrap();
    assert_eq!(read_verified_native_payload(&root, &receipt).unwrap_err(),
        "voice_lab:version_file_integrity_failed");
    fs::remove_dir_all(root).unwrap();
}

const PAGE_SIZE: usize = 12;
const MAX_VERSION_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ActorVersionItem {
    pub version_id: String,
    pub engine_revision: String,
    /// Sum of the payload byte counts in the validated immutable receipt.
    /// Not a storage inventory, runtime verification, or shared model size.
    pub model_bytes: u64,
    pub display_name: Option<String>,
    pub display_name_unverified: bool,
    // Listing is receipt-only. Full large-weight verification happens
    // immediately before activation, never pretended by the list UI.
    pub verification_required: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ActorVersionPage {
    pub items: Vec<ActorVersionItem>,
    pub next_cursor: Option<String>,
    pub attention_entries: usize,
}

/// Fast metadata-only listing, sorted by immutable content ID. A pending,
/// invalid or unreadable entry is reported as attention, never as selectable.
pub(crate) fn actor_version_page(
    storage: &VoiceLabStoragePaths,
    after: Option<&str>,
) -> Result<ActorVersionPage, String> {
    let after = after.unwrap_or("");
    if !after.is_empty() && !valid_id(after) {
        return Err("voice_lab:version_cursor_invalid".into());
    }
    let root = voice_root(storage);
    match fs::symlink_metadata(&root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ActorVersionPage {
                items: vec![], next_cursor: None, attention_entries: 0,
            });
        }
        Err(_) => return Err("voice_lab:version_library_unavailable".into()),
        Ok(_) => {
            let info = fs::symlink_metadata(&root)
                .map_err(|_| "voice_lab:version_library_unavailable")?;
            if !info.is_dir() || linked(&info) {
                return Err("voice_lab:version_library_untrusted".into());
            }
        }
    }
    let mut ids = Vec::new();
    let mut attention = 0usize;
    let mut count = 0usize;
    for shard in fs::read_dir(&root).map_err(|_| "voice_lab:version_library_unreadable")? {
        let shard = shard.map_err(|_| "voice_lab:version_shard_entry_unreadable")?;
        let label = shard.file_name().to_string_lossy().to_string();
        let info = fs::symlink_metadata(shard.path())
            .map_err(|_| "voice_lab:version_shard_metadata_unavailable")?;
        if label.len() != 2
            || !label.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !info.is_dir() || linked(&info)
        {
            attention += 1;
            continue;
        }
        for item in fs::read_dir(shard.path()).map_err(|_| "voice_lab:version_shard_unreadable")? {
            let item = item.map_err(|_| "voice_lab:version_entry_unreadable")?;
            count += 1;
            if count > MAX_VERSION_ENTRIES {
                return Err("voice_lab:version_library_scan_limit".into());
            }
            let id = item.file_name().to_string_lossy().to_string();
            if !valid_id(&id) || !id.starts_with(&label) {
                attention += 1;
                continue;
            }
            // A symlinked version directory cannot expose external files.
            let info = fs::symlink_metadata(item.path())
                .map_err(|_| "voice_lab:version_entry_metadata_unavailable")?;
            if !info.is_dir() || linked(&info) {
                attention += 1;
                continue;
            }
            let bytes = match read_regular_bounded(&item.path().join("version.json"), MAX_MANIFEST_BYTES) {
                Ok(bytes) => bytes,
                Err(_) => { attention += 1; continue; }
            };
            let data = match serde_json::from_slice::<VersionReceipt>(&bytes) {
                Ok(data) => data,
                Err(_) => { attention += 1; continue; }
            };
            if !receipt_shape(&data)
                || hash_bytes(&serde_json::to_vec(&data)
                    .map_err(|_| "voice_lab:version_receipt_invalid")?) != id
            {
                attention += 1;
                continue;
            }
            let model_bytes = data.files.iter().map(|file| file.bytes).sum::<u64>();
            ids.push((id, data.engine_revision, model_bytes));
        }
    }
    ids.sort();
    let candidates: Vec<(String, String, u64)> = ids.into_iter()
        .filter(|(id, _, _)| id.as_str() > after)
        .collect();
    let has_more = candidates.len() > PAGE_SIZE;
    let items: Vec<ActorVersionItem> = candidates.iter().take(PAGE_SIZE)
        .map(|(id, revision, model_bytes)| {
            let (display_name, display_name_unverified) = match actor_display_name(storage, id) {
                Ok(name) => (name, false),
                Err(_) => (None, true),
            };
            ActorVersionItem {
                version_id: id.clone(),
                engine_revision: revision.clone(),
                model_bytes: *model_bytes,
                display_name,
                display_name_unverified,
                verification_required: true,
            }
        })
        .collect();
    let next_cursor = if has_more { items.last().map(|v| v.version_id.clone()) } else { None };
    Ok(ActorVersionPage { items, next_cursor, attention_entries: attention })
}


#[cfg(test)]
#[test]
fn managed_voice_protects_active_and_referenced_ids_before_file_access() {
    let root = std::env::temp_dir().join(format!("translateit-protected-voice-{}", std::process::id()));
    let storage = VoiceLabStoragePaths::from_roots(&root.join("cache"), &root.join("saved"));
    let id = "a".repeat(64);
    let dependencies = Ok(std::collections::HashSet::from([id.clone()]));
    assert!(inspect_managed_voice(&root, &storage, &id, &dependencies, false).unwrap_err().contains("Protected"));
    let empty = Ok(std::collections::HashSet::new());
    assert!(inspect_managed_voice(&root, &storage, &id, &empty, true).unwrap_err().contains("Protected"));
    let unknown = Err("Dependency state unavailable".to_string());
    assert!(inspect_managed_voice(&root, &storage, &id, &unknown, false).is_err());
}

#[cfg(test)]
#[test]
fn managed_version_rejects_unknown_files() {
    let root = std::env::temp_dir().join(format!("translateit-managed-voice-{}", std::process::id()));
    let dir = root.join("version");
    fs::create_dir_all(&dir).unwrap();
    for name in [NATIVE_PROFILE, REFERENCE_WAV_FILE, "version.json"] {
        fs::write(dir.join(name), b"fixture").unwrap();
    }
    assert_eq!(managed_version_files(&root, &dir).unwrap().1, 21);
    fs::write(dir.join(".display-name.pending"), b"pending").unwrap();
    assert!(managed_version_files(&root, &dir).is_err());
    assert!(dir.join(".display-name.pending").exists());
    fs::remove_dir_all(root).unwrap();
}

const MANAGED_FILES: [&str; 4] = [NATIVE_PROFILE, REFERENCE_WAV_FILE, DISPLAY_NAME_FILE, "version.json"];

fn managed_version_files(base: &Path, dir: &Path) -> Result<(Vec<PathBuf>, u64), String> {
    if !owned_directory(base, dir)? { return Err("Voice folder is unavailable.".into()); }
    let mut files = Vec::new();
    let mut bytes = 0_u64;
    for entry in fs::read_dir(dir).map_err(|_| "Voice files could not be listed.")? {
        let entry = entry.map_err(|_| "Voice file could not be inspected.")?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("Unknown voice file.")?;
        if !MANAGED_FILES.contains(&name) { return Err("Voice has unfinished or unrecognized files · Protected".into()); }
        let meta = fs::symlink_metadata(entry.path()).map_err(|_| "Voice file is unavailable.")?;
        if !meta.is_file() || linked(&meta) { return Err("Linked voice file · Protected".into()); }
        bytes = bytes.checked_add(meta.len()).ok_or("Voice size is unavailable.")?;
        files.push(entry.path());
    }
    if !MANAGED_FILES.iter().filter(|&&name| name != DISPLAY_NAME_FILE)
        .all(|name| files.iter().any(|path| path.file_name().and_then(|n| n.to_str()) == Some(*name))) {
        return Err("Incomplete voice version · Protected".into());
    }
    // Keep the receipt until last so an interrupted deletion is visible as
    // an incomplete version rather than a silently missing library entry.
    files.sort_by_key(|path| path.file_name().and_then(|name| name.to_str()) == Some("version.json"));
    Ok((files, bytes))
}

fn managed_voice_dependencies(base: &Path, storage: &VoiceLabStoragePaths)
    -> Result<std::collections::HashSet<String>, String>
{
    let mut protected = super::dataset_history::lineage_actor_ids(base, storage)?;
    for name in [".MyVoice.previous", ".MyVoice.next", ".MyVoice.builtin-next",
        ".MyVoice.builtin-previous", ".PersonalVoice.next", ".PersonalVoice.previous"] {
        match fs::symlink_metadata(storage.saved_root.join(name)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
            _ => return Err("Voice selection recovery pending · Protected".into()),
        }
    }
    for path in [&storage.approved_actor_dir, &storage.stored_personal_actor_dir] {
        if !owned_directory(base, path)? { continue; }
        // Native selections have exact IDs. A legacy actor cannot reference a
        // native receipt, but an unreadable actor must never be guessed absent.
        match super::actor_kind(path) {
            super::ActorKind::Native(id) => {
                if !version_is_native(storage, &id)? { return Err("Selected voice identity is unavailable.".into()); }
                protected.insert(id);
            }
            super::ActorKind::Builtin(_) | super::ActorKind::Personal => {},
            _ => return Err("Selected or stored voice identity unverified · Protected".into()),
        }
    }
    Ok(protected)
}

fn inspect_managed_voice(base: &Path, storage: &VoiceLabStoragePaths, id: &str,
    dependencies: &Result<std::collections::HashSet<String>, String>, busy: bool,
) -> Result<(Vec<PathBuf>, u64), String> {
    if !valid_id(id) { return Err("Invalid voice version identity.".into()); }
    if busy { return Err("Voice resources in use · Protected".into()); }
    if dependencies.as_ref().map_err(|message| message.clone())?.contains(id) {
        return Err("Selected or referenced voice · Protected".into());
    }
    let dir = version_directory(storage, id)?;
    if !owned_directory(base, &dir)? { return Err("Voice folder is unavailable.".into()); }
    if !version_is_native(storage, id)? { return Err("Legacy voice version · Protected".into()); }
    let result = managed_version_files(base, &dir)?;
    read_display_name_at(&dir)?;
    // Native reference packages are small and self-contained. Verify actual
    // bytes and review identity before presenting an eligible delete target.
    verify_native_version(storage, id)?;
    Ok(result)
}

pub(crate) fn managed_voice_page(base: &Path, storage: &VoiceLabStoragePaths,
    after: Option<&str>, only_id: Option<&str>, busy: bool,
) -> Result<ManagedStoragePage, String> {
    if !owned_directory(base, &storage.saved_root)? {
        return Ok(ManagedStoragePage { ok: true, items: vec![], next_cursor: None, message: String::new() });
    }
    owned_directory(base, &voice_root(storage))?;
    let (versions, next_cursor, attention) = if let Some(id) = only_id {
        if !valid_id(id) { return Err("Invalid voice version identity.".into()); }
        let dir = voice_root(storage).join(&id[..2]).join(id);
        if !owned_directory(base, &dir)? {
            return Ok(ManagedStoragePage { ok: true, items: vec![], next_cursor: None, message: "Voice is no longer in the library.".into() });
        }
        let name = read_display_name_at(&dir).ok().flatten();
        (vec![(id.to_owned(), name)], None, 0)
    } else {
        let page = actor_version_page(storage, after)?;
        (page.items.into_iter().map(|item| (item.version_id, item.display_name)).collect(),
            page.next_cursor, page.attention_entries)
    };
    let dependencies = managed_voice_dependencies(base, storage);
    let items = versions.into_iter().map(|(id, display_name)| {
        let (bytes, protected_reason) = match inspect_managed_voice(base, storage, &id, &dependencies, busy) {
            Ok((_, bytes)) => (Some(bytes), None),
            Err(message) => (None, Some(message)),
        };
        ManagedStorageItem { name: display_name.unwrap_or_else(|| format!("My Voice · {}", &id[..10])),
            id, bytes, created_unix_ms: None, protected_reason }
    }).collect();
    Ok(ManagedStoragePage { ok: true, items, next_cursor, message: if attention > 0 {
        "Unverified versions are retained and not listed.".into()
    } else { String::new() } })
}

pub(crate) fn delete_managed_voice(base: &Path, storage: &VoiceLabStoragePaths, id: &str) -> Result<(), String> {
    let _history = VOICE_HISTORY_LOCK.get_or_init(|| Mutex::new(())).lock()
        .map_err(|_| "Voice history is unavailable.")?;
    if !owned_directory(base, &storage.saved_root)? { return Err("Voice storage is unavailable.".into()); }
    let dependencies = managed_voice_dependencies(base, storage);
    let (files, _) = inspect_managed_voice(base, storage, id, &dependencies, false)?;
    let dir = version_directory(storage, id)?;
    // Only the exact verified package files are removed. Never remove source
    // recordings, datasets, checkpoints, selected workspaces or backup data.
    for path in files {
        if !owned_directory(base, &dir)? { return Err("Voice folder changed; deletion may be partial.".into()); }
        let meta = fs::symlink_metadata(&path).map_err(|_| "Voice file changed; deletion may be partial.")?;
        if !meta.is_file() || linked(&meta) { return Err("Voice file changed; deletion may be partial.".into()); }
        fs::remove_file(path).map_err(|_| "Voice deletion may be partial. Refresh the library.")?;
    }
    if !owned_directory(base, &dir)? { return Err("Voice folder changed; deletion may be partial.".into()); }
    fs::remove_dir(dir).map_err(|_| "Voice folder could not be removed; check remaining data.".into())
}

/// Copy a specific verified actor into the caller's staging directory. Both
/// original and staging must match the immutable receipt before the caller
/// may promote it to the legacy selected-voice location.
pub(super) fn prepare_version_for_activation(
    storage: &VoiceLabStoragePaths,
    id: &str,
    staging: &Path,
) -> Result<(), String> {
    verify_actor_version(storage, id)?;
    let source = voice_root(storage).join(&id[..2]).join(id);
    let receipt_bytes = read_regular_bounded(&source.join("version.json"), MAX_MANIFEST_BYTES)?;
    let receipt: VersionReceipt = serde_json::from_slice(&receipt_bytes)
        .map_err(|_| "voice_lab:version_receipt_invalid")?;
    if receipt.engine_revision != VOICE_ACTOR_ENGINE_REVISION {
        return Err("voice_lab:native_version_activation_pending".into());
    }
    for (name, _) in expected_files() {
        fs::copy(source.join(name), staging.join(name))
            .map_err(|_| "voice_lab:version_restore_copy_failed")?;
    }
    // Validate the copied output against every source hash, not only its shape.
    validate_actor_package(staging)?;
    for (actual, (name, cap)) in receipt.files.iter().zip(expected_files()) {
        let (sha, bytes) = hash_regular_file(&staging.join(name), cap)?;
        if sha != actual.sha256 || bytes != actual.bytes {
            return Err("voice_lab:version_restore_integrity_failed".into());
        }
    }
    verify_actor_version(storage, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_actor(path: &Path, marker: &[u8]) {
        fs::create_dir_all(path).unwrap();
        fs::write(path.join(GPT_WEIGHT_FILE), marker).unwrap();
        fs::write(path.join(SOVITS_WEIGHT_FILE), b"test-sovits").unwrap();
        let samples = vec![0_u8; 4 * 64_000];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&32_000_u32.to_le_bytes());
        wav.extend_from_slice(&64_000_u32.to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        wav.extend_from_slice(&samples);
        fs::write(path.join(REFERENCE_WAV_FILE), wav).unwrap();
        fs::write(path.join(ACTOR_MANIFEST_FILE), serde_json::json!({
            "schema_version": 1,
            "engine": "gpt-sovits-v2proplus",
            "engine_revision": VOICE_ACTOR_ENGINE_REVISION,
            "gpt_weight_file": GPT_WEIGHT_FILE,
            "sovits_weight_file": SOVITS_WEIGHT_FILE,
            "reference_wav_file": REFERENCE_WAV_FILE,
            "reference_text": "Good morning everyone.",
            "reference_duration_ms": 4000,
            "held_out_evaluation_complete": true
        }).to_string()).unwrap();
    }


    #[test]
    fn pages_are_metadata_only_but_restore_requires_full_weight_hashes() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir()
            .join(format!("translateit-actor-paging-{}-{stamp}", std::process::id()));
        let paths = VoiceLabStoragePaths::from_roots(&dir.join("cache"), &dir.join("saved"));
        let source = dir.join("actor");
        let mut identities = Vec::new();
        for seed in 1_u8..=14 {
            fake_actor(&source, &[seed, 41]);
            identities.push(preserve_actor_version(&paths, &source).unwrap());
        }
        let page1 = actor_version_page(&paths, None).unwrap();
        assert_eq!(page1.items.len(), PAGE_SIZE);
        assert!(page1.items.iter().all(|entry| entry.verification_required));
        assert!(page1.items.iter().all(|entry| entry.model_bytes > 0));
        let named = &page1.items[0].version_id;
        let named_dir = version_directory(&paths, named).unwrap();
        let receipt_before = fs::read(named_dir.join("version.json")).unwrap();
        assert_eq!(rename_actor_version(&paths, named, "My first voice").unwrap(), "My first voice");
        fs::write(named_dir.join(".display-name.pending"), serde_json::to_vec("Interrupted name").unwrap()).unwrap();
        assert_eq!(rename_actor_version(&paths, named, "Renamed voice").unwrap(), "Renamed voice");
        assert!(!named_dir.join(".display-name.pending").exists());
        fs::write(named_dir.join(".display-name.pending"), b"invalid stage").unwrap();
        assert!(rename_actor_version(&paths, named, "Another voice").is_err());
        assert!(named_dir.join(".display-name.pending").exists());
        fs::remove_file(named_dir.join(".display-name.pending")).unwrap();
        assert_eq!(actor_display_name(&paths, named).unwrap().as_deref(), Some("Renamed voice"));
        assert_eq!(fs::read(named_dir.join("version.json")).unwrap(), receipt_before);
        assert!(rename_actor_version(&paths, named, " ").is_err());
        assert!(rename_actor_version(&paths, named, "bad\nname").is_err());
        assert_eq!(actor_display_name(&paths, named).unwrap().as_deref(), Some("Renamed voice"));
        assert!(verify_actor_version(&paths, named).is_ok());
        let page2 = actor_version_page(&paths, page1.next_cursor.as_deref()).unwrap();
        assert_eq!(page2.items.len(), 2);
        assert!(page2.next_cursor.is_none());
        let id = &identities[0];
        let staging = dir.join("stage");
        fs::create_dir_all(&staging).unwrap();
        prepare_version_for_activation(&paths, id, &staging).unwrap();
        assert!(validate_actor_package(&staging).is_ok());
        // A metadata-only listing may still show this version, but activation
        // must reject the exact file if its weight bytes were changed.
        fs::write(voice_root(&paths).join(&id[..2]).join(id).join(GPT_WEIGHT_FILE),
            b"tampered").unwrap();
        assert!(verify_actor_version(&paths, id).is_err());
        let stage2 = dir.join("stage2");
        fs::create_dir_all(&stage2).unwrap();
        assert!(prepare_version_for_activation(&paths, id, &stage2).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn different_approved_actors_remain_individually_recoverable() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir()
            .join(format!("translateit-actor-versions-{}-{stamp}", std::process::id()));
        let paths = VoiceLabStoragePaths::from_roots(&dir.join("cache"), &dir.join("saved"));
        let source = dir.join("actor");
        fake_actor(&source, b"first actor");
        let first = preserve_actor_version(&paths, &source).unwrap();
        assert_eq!(first, preserve_actor_version(&paths, &source).unwrap());
        fake_actor(&source, b"second actor");
        let second = preserve_actor_version(&paths, &source).unwrap();
        assert_ne!(first, second);
        verify_actor_version(&paths, &first).unwrap();
        verify_actor_version(&paths, &second).unwrap();
        // A corrupted archived weight is never accepted as a verified version.
        fs::write(voice_root(&paths).join(&first[..2]).join(&first).join(GPT_WEIGHT_FILE),
            b"corrupt weight").unwrap();
        assert!(verify_actor_version(&paths, &first).is_err());
        assert!(verify_actor_version(&paths, &second).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn selected_actor_identity_requires_exact_model_bytes_not_just_personal_kind() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "translateit-actor-selected-{}-{stamp}", std::process::id()
        ));
        let paths = VoiceLabStoragePaths::from_roots(&dir.join("cache"), &dir.join("saved"));
        let active = dir.join("actor");
        fake_actor(&active, b"selected-one");
        let first = preserve_actor_version(&paths, &active).unwrap();
        assert!(selected_actor_matches_version(&active, &first).unwrap());
        fake_actor(&active, b"selected-two");
        let second = preserve_actor_version(&paths, &active).unwrap();
        assert_ne!(first, second);
        assert!(!selected_actor_matches_version(&active, &first).unwrap());
        assert!(selected_actor_matches_version(&active, &second).unwrap());
        fs::write(active.join(GPT_WEIGHT_FILE), b"tampered").unwrap();
        assert!(!selected_actor_matches_version(&active, &second).unwrap());
        assert!(selected_actor_matches_version(&active, "invalid-version-id").is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn package_id_is_stable_and_sensitive_to_weight_digest() {
        let sample = |hash: String| VersionReceipt {
            schema_version: HISTORY_SCHEMA,
            engine_revision: VOICE_ACTOR_ENGINE_REVISION.into(),
            files: vec![FileFingerprint { name: GPT_WEIGHT_FILE.into(), sha256: hash, bytes: 42 }],
        };
        let first = serde_json::to_vec(&sample("a".repeat(64))).unwrap();
        assert_eq!(hash_bytes(&first), hash_bytes(&first));
        assert_ne!(hash_bytes(&first), hash_bytes(&serde_json::to_vec(&sample("b".repeat(64))).unwrap()));
    }
}
