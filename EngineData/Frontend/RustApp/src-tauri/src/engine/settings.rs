use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const CURRENT_SCHEMA_VERSION: u32 = 14;
const MAX_SETTING_TEXT_CHARS: usize = 160;
const MAX_SETTINGS_FILE_BYTES: usize = 64 * 1024;

// One Settings IO authority for save/recovery and translated Meeting admission.
// Share the strict parsed primary across preferences and admission, never file
// authority. Each use requires a fresh bounded read with exact byte equality.
#[derive(Default)]
struct SettingsParseMemo {
    verified: Option<(Vec<u8>, RuntimeSettings)>,
    // Reused only under the existing Settings IO gate, never a grant.
    scratch: Vec<u8>,
}
static SETTINGS_IO_GATE: OnceLock<Mutex<SettingsParseMemo>> = OnceLock::new();

fn settings_io_gate() -> &'static Mutex<SettingsParseMemo> {
    SETTINGS_IO_GATE.get_or_init(|| Mutex::new(SettingsParseMemo::default()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingEngineAdmission {
    Local,
    Codex,
    Unverified,
}

fn persisted_engine(settings: &RuntimeSettings) -> MeetingEngineAdmission {
    match settings.translation_engine.as_str() {
        "local" => MeetingEngineAdmission::Local,
        "codex" => MeetingEngineAdmission::Codex,
        _ => MeetingEngineAdmission::Unverified,
    }
}

fn is_verified_missing(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

fn default_translation_engine() -> String {
    "local".to_string()
}

fn default_meeting_listen_source_language() -> String {
    "en".to_string()
}

fn default_meeting_listen_target_language() -> String {
    "id".to_string()
}

fn default_meeting_setup_state() -> String {
    "new".to_string()
}

fn default_meeting_setup_checkpoint() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AudioSettings {
    pub input_device_id: Option<String>,
    pub output_device_id: Option<String>,
    pub noise_suppression: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            input_device_id: None,
            output_device_id: None,
            noise_suppression: "auto".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RuntimeSettings {
    pub schema_version: u32,
    pub translation_engine: String,
    pub meeting_listen_source_language: String,
    pub meeting_listen_target_language: String,
    pub meeting_setup_state: String,
    pub meeting_setup_checkpoint: u8,
    pub audio: AudioSettings,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            translation_engine: default_translation_engine(),
            meeting_listen_source_language: default_meeting_listen_source_language(),
            meeting_listen_target_language: default_meeting_listen_target_language(),
            meeting_setup_state: default_meeting_setup_state(),
            meeting_setup_checkpoint: default_meeting_setup_checkpoint(),
            audio: AudioSettings::default(),
        }
    }
}

impl RuntimeSettings {
    pub fn load_or_default(path: &Path) -> Self {
        Self::load_with_admission(path).0
    }

    /// One fresh locked observation for consumers needing both preferences and
    /// admission. A tolerant default must never authorize a damaged file.
    pub(crate) fn load_with_admission(path: &Path) -> (Self, MeetingEngineAdmission) {
        let Ok(mut guard) = settings_io_gate().lock() else {
            return (Self::default(), MeetingEngineAdmission::Unverified);
        };
        if let Some(settings) = read_primary_settings(path, &mut guard) {
            // If the replacement already committed but the process stopped before
            // cleanup, the valid primary file is authoritative. Remove stale write
            // artifacts so an older backup cannot become a future recovery source.
            let _ = fs::remove_file(path.with_extension("json.bak"));
            let _ = fs::remove_file(path.with_extension("json.tmp"));
            return (settings.clone(), persisted_engine(settings));
        }

        let backup_path = path.with_extension("json.bak");
        if let Some(settings) = read_settings_file(&backup_path) {
            // `write_atomic` keeps the previous committed file here until the new
            // settings rename succeeds. If startup lands in that crash window, use
            // the last committed settings instead of silently resetting to defaults.
            if restore_settings_backup(path, &backup_path).is_ok() {
                let _ = fs::remove_file(path.with_extension("json.tmp"));
            }
            let admission = persisted_engine(&settings);
            return (settings, admission);
        }

        (Self::default(), missing_settings_admission(path))
    }

    /// The authoritative read-only route admission, unlike tolerant UI defaults.
    /// No new-install Local permission is granted if a saved file, backup, or
    /// unfinished atomic temporary write exists but cannot be verified.
    pub fn meeting_engine_admission(path: &Path) -> MeetingEngineAdmission {
        let Ok(mut guard) = settings_io_gate().lock() else {
            return MeetingEngineAdmission::Unverified;
        };
        meeting_engine_admission_locked(path, &mut guard)
    }

    /// Explicit recovery holds the *same* Settings IO lock across admission,
    /// recoverable-field inspection, atomic write and strict post-write read.
    /// Other in-process Settings readers/writers cannot change the source
    /// between the native confirmation decision and its persistence.
    pub fn recover_unverified_engine(
        path: &Path,
        chosen: MeetingEngineAdmission,
    ) -> io::Result<()> {
        let engine = match chosen {
            MeetingEngineAdmission::Local => "local",
            MeetingEngineAdmission::Codex => "codex",
            MeetingEngineAdmission::Unverified => {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid_engine_choice"));
            }
        };
        let mut guard = settings_io_gate().lock().map_err(|_| {
            io::Error::new(io::ErrorKind::Other, "settings_io_lock_unavailable")
        })?;
        if meeting_engine_admission_locked(path, &mut guard) != MeetingEngineAdmission::Unverified {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists, "engine_preference_changed_before_recovery"
            ));
        }

        // Preserve any well-formed non-engine preferences from the current
        // bounded JSON, or its bounded backup. A completely invalid document
        // has no trustworthy preferences, so only then use safe defaults.
        let backup = path.with_extension("json.bak");
        let mut settings = recoverable_settings_with_engine(path, engine)
            .or_else(|| recoverable_settings_with_engine(&backup, engine))
            .unwrap_or_default();
        settings.translation_engine = engine.to_string();
        save_settings_locked(&settings, path)?;

        if read_settings_file(path).map(|settings| persisted_engine(&settings)) != Some(chosen) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData, "engine_recovery_post_write_unverified"
            ));
        }
        Ok(())
    }

    pub fn save_pretty(&self, path: &Path) -> io::Result<()> {
        let _guard = settings_io_gate().lock().map_err(|_| {
            io::Error::new(io::ErrorKind::Other, "settings_io_lock_unavailable")
        })?;
        save_settings_locked(self, path)
    }

    pub fn sanitized(mut self) -> Self {
        self.schema_version = CURRENT_SCHEMA_VERSION;
        self.translation_engine = sanitize_translation_engine(&self.translation_engine);
        self.meeting_listen_source_language =
            sanitize_language(&self.meeting_listen_source_language, "en");
        self.meeting_listen_target_language =
            sanitize_language(&self.meeting_listen_target_language, "id");
        if self.meeting_listen_source_language == self.meeting_listen_target_language {
            self.meeting_listen_source_language = "en".to_string();
            self.meeting_listen_target_language = "id".to_string();
        }
        self.meeting_setup_state = sanitize_meeting_setup_state(&self.meeting_setup_state);
        self.meeting_setup_checkpoint = self.meeting_setup_checkpoint.clamp(1, 5);
        self.audio.input_device_id =
            sanitize_optional_runtime_text(self.audio.input_device_id.take());
        self.audio.output_device_id =
            sanitize_optional_runtime_text(self.audio.output_device_id.take());
        self.audio.noise_suppression =
            sanitize_noise_suppression(&self.audio.noise_suppression);
        self
    }
}

// Return a borrowed strict parse only after observing the current primary.
// Missing, unreadable, oversized or invalid content clears the old memo;
// backup recovery and clean-install decisions remain caller-owned.
fn read_primary_settings<'a>(
    path: &Path, memo: &'a mut SettingsParseMemo,
) -> Option<&'a RuntimeSettings> {
    if read_settings_bytes_into(path, &mut memo.scratch).is_none() {
        memo.verified = None;
        memo.scratch.clear();
        return None;
    }
    if !memo.verified.as_ref().is_some_and(|(verified, _)| verified == &memo.scratch) {
        let parsed = serde_json::from_slice(&memo.scratch).ok()
            .and_then(strict_settings_from_value);
        // Keep both bounded allocations reusable on a successful change.
        // A malformed primary must never retain a previous verified grant.
        let previous = memo.verified.take();
        if let Some(settings) = parsed {
            let bytes = std::mem::replace(&mut memo.scratch,
                previous.map(|(bytes, _)| bytes).unwrap_or_default());
            memo.verified = Some((bytes, settings));
        }
    }
    memo.scratch.clear();
    memo.verified.as_ref().map(|(_, settings)| settings)
}

fn meeting_engine_admission_locked(path: &Path, memo: &mut SettingsParseMemo) -> MeetingEngineAdmission {
    if let Some(settings) = read_primary_settings(path, memo) {
        return persisted_engine(settings);
    }
    // Fallbacks are freshly observed and never memoized.
    let backup = path.with_extension("json.bak");
    if let Some(settings) = read_settings_file(&backup) {
        return persisted_engine(&settings);
    }
    missing_settings_admission(path)
}

fn missing_settings_admission(path: &Path) -> MeetingEngineAdmission {
    let backup = path.with_extension("json.bak");
    let temporary = path.with_extension("json.tmp");
    if [path, backup.as_path(), temporary.as_path()]
        .iter()
        .all(|path| is_verified_missing(path))
    {
        MeetingEngineAdmission::Local
    } else {
        MeetingEngineAdmission::Unverified
    }
}

fn save_settings_locked(settings: &RuntimeSettings, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(&settings.clone().sanitized())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if body.len() > MAX_SETTINGS_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "settings_file_too_large"));
    }
    write_atomic(path, &body)
}

fn read_settings_bytes_into(path: &Path, bytes: &mut Vec<u8>) -> Option<()> {
    bytes.clear();
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    // Cap the opened handle's bytes for both strict reading and recovery.
    file.take(MAX_SETTINGS_FILE_BYTES as u64 + 1)
        .read_to_end(bytes).ok()?;
    if bytes.len() > MAX_SETTINGS_FILE_BYTES {
        return None;
    }
    Some(())
}

fn read_settings_bytes(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    read_settings_bytes_into(path, &mut bytes)?;
    Some(bytes)
}

fn read_settings_value(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&read_settings_bytes(path)?).ok()
}

fn recoverable_settings_with_engine(path: &Path, engine: &str) -> Option<RuntimeSettings> {
    let value = read_settings_value(path)?;
    let mut object = value.as_object()?.clone();
    // Only the engine field is supplied by the recovery intent; all other
    // fields must pass their existing typed deserialization and sanitizers.
    object.insert(
        "translation_engine".to_string(),
        serde_json::Value::String(engine.to_string()),
    );
    serde_json::from_value::<RuntimeSettings>(serde_json::Value::Object(object))
        .ok()
        .map(RuntimeSettings::sanitized)
}

fn read_settings_file(path: &Path) -> Option<RuntimeSettings> {
    strict_settings_from_value(read_settings_value(path)?)
}

fn strict_settings_from_value(value: serde_json::Value) -> Option<RuntimeSettings> {
    let object = value.as_object()?;
    let version = object.get("schema_version").and_then(serde_json::Value::as_u64);
    let legacy_without_engine = object.get("schema_version").is_none()
        || version.is_some_and(|value| value < CURRENT_SCHEMA_VERSION as u64);
    // Pre-v14 legacy settings may omit the engine. New settings must contain
    // a canonical, explicit choice; invalid values cannot sanitize into Local.
    match object.get("translation_engine") {
        Some(serde_json::Value::String(engine))
            if matches!(engine.as_str(), "local" | "codex") => {}
        None if legacy_without_engine => {}
        _ => return None,
    }
    serde_json::from_value::<RuntimeSettings>(value)
        .ok()
        .map(RuntimeSettings::sanitized)
}

fn restore_settings_backup(path: &Path, backup_path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(backup_path, path)?;
    let _ = fs::remove_file(backup_path);
    Ok(())
}

fn replace_previous_settings_backup(primary: &Path, backup: &Path) -> bool {
    // A parseable primary with an INVALID engine is not a committed Settings
    // authority: keep an older parseable backup rather than replacing its
    // recoverable preferences with a broken engine before Windows rename.
    // A strict-valid primary may replace the backup as usual.
    read_settings_file(primary).is_some() || read_settings_value(backup).is_none()
}

fn write_atomic(path: &Path, body: &str) -> io::Result<()> {
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, body)?;
    // Preserve the previous good file before any destructive step so a crash between
    // removing the destination and completing the retry rename cannot lose settings.
    let backup_path = path.with_extension("json.bak");
    if path.exists() && replace_previous_settings_backup(path, &backup_path) {
        fs::copy(path, &backup_path)?;
    }
    match fs::rename(&temp_path, path) {
        Ok(()) => {
            let _ = fs::remove_file(&backup_path);
            Ok(())
        }
        Err(first_error) => {
            if !path.exists() {
                let _ = fs::remove_file(&temp_path);
                return Err(first_error);
            }
            fs::remove_file(path)?;
            if let Err(retry_error) = fs::rename(&temp_path, path) {
                let _ = fs::copy(&backup_path, path);
                let _ = fs::remove_file(&temp_path);
                return Err(retry_error);
            }
            let _ = fs::remove_file(&backup_path);
            Ok(())
        }
    }
}

fn is_unsafe_setting_text_character(character: char) -> bool {
    character.is_control()
        || ('\u{202a}'..='\u{202e}').contains(&character)
        || ('\u{2066}'..='\u{2069}').contains(&character)
}

fn clean_setting_text(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|character| !is_unsafe_setting_text_character(*character))
        .take(MAX_SETTING_TEXT_CHARS)
        .collect::<String>()
}

fn sanitize_language(value: &str, fallback: &str) -> String {
    let text = clean_setting_text(value).to_lowercase();
    if text.starts_with("ind") || text == "id" {
        "id".to_string()
    } else if text.starts_with("eng") || text == "en" {
        "en".to_string()
    } else {
        fallback.to_string()
    }
}

fn sanitize_translation_engine(value: &str) -> String {
    match clean_setting_text(value).to_lowercase().as_str() {
        "codex" => "codex".to_string(),
        _ => "local".to_string(),
    }
}

fn sanitize_noise_suppression(value: &str) -> String {
    match clean_setting_text(value).to_lowercase().as_str() {
        "off" => "off".to_string(),
        _ => "auto".to_string(),
    }
}

fn sanitize_meeting_setup_state(value: &str) -> String {
    match clean_setting_text(value).to_lowercase().as_str() {
        "deferred" => "deferred".to_string(),
        "completed" => "completed".to_string(),
        _ => "new".to_string(),
    }
}

fn sanitize_optional_runtime_text(value: Option<String>) -> Option<String> {
    let text = clean_setting_text(&value?);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::{MeetingEngineAdmission, RuntimeSettings, CURRENT_SCHEMA_VERSION};
    use std::fs;

    #[test]
    fn missing_settings_file_falls_back_to_current_defaults() {
        let path = std::env::temp_dir().join("translateit_missing_settings_test.json");
        let _ = fs::remove_file(&path);
        let settings = RuntimeSettings::load_or_default(&path);
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(settings.translation_engine, "local");
        assert_eq!(settings.meeting_listen_source_language, "en");
        assert_eq!(settings.meeting_listen_target_language, "id");
        assert_eq!(settings.meeting_setup_state, "new");
        assert_eq!(settings.meeting_setup_checkpoint, 1);
        assert!(settings.audio.input_device_id.is_none());
        assert!(settings.audio.output_device_id.is_none());
    }

    #[test]
    fn meeting_listen_direction_defaults_and_rejects_same_language_pair() {
        let defaults = RuntimeSettings::default();
        assert_eq!(defaults.meeting_listen_source_language, "en");
        assert_eq!(defaults.meeting_listen_target_language, "id");

        let mut invalid = RuntimeSettings::default();
        invalid.meeting_listen_source_language = "id".to_string();
        invalid.meeting_listen_target_language = "id".to_string();
        let sanitized = invalid.sanitized();
        assert_eq!(sanitized.meeting_listen_source_language, "en");
        assert_eq!(sanitized.meeting_listen_target_language, "id");
    }

    #[test]
    fn engine_choice_is_explicit_and_old_settings_default_local() {
        let legacy: RuntimeSettings = serde_json::from_str(
            r#"{"schema_version":13,"meeting_setup_state":"completed"}"#
        ).unwrap();
        assert_eq!(legacy.sanitized().translation_engine, "local");

        let mut requested = RuntimeSettings::default();
        requested.translation_engine = " CoDeX ".to_string();
        assert_eq!(requested.sanitized().translation_engine, "codex");

        let mut unknown = RuntimeSettings::default();
        unknown.translation_engine = "apikey".to_string();
        assert_eq!(unknown.sanitized().translation_engine, "local");
    }

    #[test]
    fn combined_settings_observation_preserves_strict_admission_and_recovery() {
        let path = std::env::temp_dir().join(format!(
            "translateit_combined_settings_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temporary = path.with_extension("json.tmp");
        for file in [&path, &backup, &temporary] {
            let _ = fs::remove_file(file);
        }
        let (fresh, admission) = RuntimeSettings::load_with_admission(&path);
        assert_eq!(fresh, RuntimeSettings::default());
        assert_eq!(admission, MeetingEngineAdmission::Local);
        fs::write(&temporary, b"unfinished").unwrap();
        assert_eq!(RuntimeSettings::load_with_admission(&path).1, MeetingEngineAdmission::Unverified);
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"codex","meeting_setup_state":"completed"}"#).unwrap();
        let (valid, admission) = RuntimeSettings::load_with_admission(&path);
        assert_eq!(valid.translation_engine, "codex");
        assert_eq!(valid.meeting_setup_state, "completed");
        assert_eq!(admission, MeetingEngineAdmission::Codex);
        assert!(!temporary.exists());
        // A changed preference with the same engine must be visible to the
        // combined read, even after a route-only observation populated the memo.
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), admission);
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"codex","meeting_setup_state":"deferred"}"#).unwrap();
        let (changed, admission) = RuntimeSettings::load_with_admission(&path);
        assert_eq!(changed.meeting_setup_state, "deferred");
        assert_eq!(admission, MeetingEngineAdmission::Codex);
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"invalid"}"#).unwrap();
        let (fallback, admission) = RuntimeSettings::load_with_admission(&path);
        assert_eq!(fallback.translation_engine, "local");
        assert_eq!(admission, MeetingEngineAdmission::Unverified);
        fs::write(&backup, r#"{"schema_version":14,"translation_engine":"codex"}"#).unwrap();
        let (recovered, admission) = RuntimeSettings::load_with_admission(&path);
        assert_eq!(recovered.translation_engine, "codex");
        assert_eq!(admission, MeetingEngineAdmission::Codex);
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), admission);
        assert!(!backup.exists());
        for file in [&path, &backup, &temporary] {
            let _ = fs::remove_file(file);
        }
    }

    #[test]
    fn meeting_admission_distinguishes_fresh_install_and_damaged_saved_engine() {
        let path = std::env::temp_dir().join(format!(
            "translateit_meeting_admission_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temporary = path.with_extension("json.tmp");
        for file in [&path, &backup, &temporary] {
            let _ = fs::remove_file(file);
        }
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Local);
        fs::write(&path, r#"{"schema_version":13,"meeting_setup_state":"completed"}"#).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Local);
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"codex"}"#).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Codex);
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"local"}"#).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Local);
        for invalid in [
            "{not json",
            r#"{"schema_version":14}"#,
            r#"{"schema_version":14,"translation_engine":"apikey"}"#,
            r#"{"schema_version":14,"translation_engine":null}"#,
        ] {
            fs::write(&path, invalid).unwrap();
            assert_eq!(
                RuntimeSettings::meeting_engine_admission(&path),
                MeetingEngineAdmission::Unverified, "{invalid}"
            );
        }
        fs::remove_file(&path).unwrap();
        fs::write(&temporary, b"pending_uncommitted_write").unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Unverified);
        fs::remove_file(&temporary).unwrap();
        fs::write(&path, "{corrupt").unwrap();
        fs::write(&backup, r#"{"schema_version":14,"translation_engine":"codex"}"#).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Codex);
        fs::write(&backup, r#"{"schema_version":14,"translation_engine":"local"}"#).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Local);
        fs::remove_file(&backup).unwrap();
        fs::write(&path, "x".repeat(super::MAX_SETTINGS_FILE_BYTES + 1)).unwrap();
        assert_eq!(RuntimeSettings::meeting_engine_admission(&path), MeetingEngineAdmission::Unverified);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn admission_memo_requires_fresh_exact_bytes_and_never_caches_fallback() {
        use super::meeting_engine_admission_locked;
        let path = std::env::temp_dir().join(format!(
            "translateit_admission_memo_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temporary = path.with_extension("json.tmp");
        for file in [&path, &backup, &temporary] {
            let _ = fs::remove_file(file);
        }
        let mut memo = super::SettingsParseMemo::default();
        let local = br#"{"schema_version":14,"translation_engine":"local","audio":{"noise_suppression":"off"}}"#;
        let codex = br#"{"schema_version":14,"translation_engine":"codex","audio":{"noise_suppression":"off"}}"#;
        assert_eq!(local.len(), codex.len());
        fs::write(&path, local).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        assert_eq!(memo.verified.as_ref().unwrap().0.as_slice(), local);
        assert_eq!(memo.verified.as_ref().unwrap().1.audio.noise_suppression, "off");
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        let scratch = memo.scratch.as_ptr();
        let verified = memo.verified.as_ref().unwrap().0.as_ptr();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        assert_eq!(memo.scratch.as_ptr(), scratch);
        assert_eq!(memo.verified.as_ref().unwrap().0.as_ptr(), verified);
        assert!(memo.scratch.is_empty());
        // Preferences use the same strict parsed primary, including non-engine changes.
        let changed = br#"{"schema_version":14,"translation_engine":"local","audio":{"noise_suppression":"auto"}}"#;
        fs::write(&path, changed).unwrap();
        assert_eq!(super::read_primary_settings(&path, &mut memo).unwrap().audio.noise_suppression, "auto");
        assert_eq!(memo.verified.as_ref().unwrap().0.as_slice(), changed);
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        fs::write(&path, local).unwrap();
        assert_eq!(super::read_primary_settings(&path, &mut memo).unwrap().audio.noise_suppression, "off");
        // Same-size external replacement must not reuse a prior Local grant.
        fs::write(&path, codex).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Codex);
        fs::write(&path, local).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        // Invalid non-engine fields must still fail the full typed contract.
        fs::write(&path, br#"{"schema_version":14,"translation_engine":"local","audio":42}"#).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Unverified);
        assert!(memo.verified.is_none());
        fs::write(&backup, codex).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Codex);
        assert!(memo.verified.is_none());
        fs::write(&backup, local).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        assert!(memo.verified.is_none());
        fs::remove_file(&backup).unwrap();
        fs::write(&path, local).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        fs::write(&path, vec![b'x'; super::MAX_SETTINGS_FILE_BYTES + 1]).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Unverified);
        assert!(memo.verified.is_none());
        fs::remove_file(&path).unwrap();
        fs::write(&temporary, b"unfinished").unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Unverified);
        fs::remove_file(&temporary).unwrap();
        assert_eq!(meeting_engine_admission_locked(&path, &mut memo), MeetingEngineAdmission::Local);
        assert!(memo.verified.is_none());
    }

    #[test]
    fn explicit_recovery_keeps_valid_preferences_when_only_engine_is_invalid() {
        let path = std::env::temp_dir().join(format!(
            "translateit_engine_recovery_partial_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temp = path.with_extension("json.tmp");
        for file in [&path, &backup, &temp] {
            let _ = fs::remove_file(file);
        }
        fs::write(&path, r#"{
            "schema_version":14,
            "translation_engine":"apikey",
            "meeting_setup_state":"completed",
            "meeting_setup_checkpoint":4,
            "meeting_listen_source_language":"id",
            "meeting_listen_target_language":"en",
            "audio":{"input_device_id":"USB Microphone","output_device_id":"Meeting Output","noise_suppression":"off"}
        }"#).unwrap();
        assert_eq!(
            RuntimeSettings::meeting_engine_admission(&path),
            MeetingEngineAdmission::Unverified
        );
        RuntimeSettings::recover_unverified_engine(&path, MeetingEngineAdmission::Local)
            .expect("explicit Local recovery should preserve typed non-engine settings");
        let restored = RuntimeSettings::load_or_default(&path);
        assert_eq!(restored.translation_engine, "local");
        assert_eq!(restored.meeting_setup_state, "completed");
        assert_eq!(restored.meeting_setup_checkpoint, 4);
        assert_eq!(restored.meeting_listen_source_language, "id");
        assert_eq!(restored.meeting_listen_target_language, "en");
        assert_eq!(restored.audio.input_device_id.as_deref(), Some("USB Microphone"));
        assert_eq!(restored.audio.output_device_id.as_deref(), Some("Meeting Output"));
        assert_eq!(restored.audio.noise_suppression, "off");
        assert_eq!(
            RuntimeSettings::meeting_engine_admission(&path),
            MeetingEngineAdmission::Local
        );
        let stale = RuntimeSettings::recover_unverified_engine(
            &path, MeetingEngineAdmission::Codex
        ).expect_err("later recovery may not replace an already verified choice");
        assert_eq!(stale.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            RuntimeSettings::meeting_engine_admission(&path),
            MeetingEngineAdmission::Local
        );
        for file in [&path, &backup, &temp] {
            let _ = fs::remove_file(file);
        }
    }

    #[test]
    fn explicit_recovery_uses_recoverable_backup_then_requires_primary_receipt() {
        let path = std::env::temp_dir().join(format!(
            "translateit_engine_recovery_backup_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temp = path.with_extension("json.tmp");
        for file in [&path, &backup, &temp] {
            let _ = fs::remove_file(file);
        }
        fs::write(&path, "invalid json").unwrap();
        fs::write(&backup, r#"{
            "schema_version":14,"translation_engine":"invalid",
            "meeting_setup_state":"deferred",
            "audio":{"input_device_id":"Recovered Mic","output_device_id":"Recovered Speaker","noise_suppression":"off"}
        }"#).unwrap();
        assert_eq!(
            RuntimeSettings::meeting_engine_admission(&path),
            MeetingEngineAdmission::Unverified
        );
        RuntimeSettings::recover_unverified_engine(&path, MeetingEngineAdmission::Codex)
            .expect("bounded, typed backup fields should be retained after explicit confirmation");
        let restored = RuntimeSettings::load_or_default(&path);
        assert_eq!(restored.translation_engine, "codex");
        assert_eq!(restored.meeting_setup_state, "deferred");
        assert_eq!(restored.audio.input_device_id.as_deref(), Some("Recovered Mic"));
        assert_eq!(restored.audio.output_device_id.as_deref(), Some("Recovered Speaker"));
        assert_eq!(restored.audio.noise_suppression, "off");
        assert_eq!(
            RuntimeSettings::meeting_engine_admission(&path),
            MeetingEngineAdmission::Codex
        );
        for file in [&path, &backup, &temp] {
            let _ = fs::remove_file(file);
        }
    }

    #[test]
    fn atomic_settings_backup_keeps_parseable_recovery_on_invalid_primary() {
        let path = std::env::temp_dir().join(format!(
            "translateit_atomic_backup_policy_{}.json", std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        for file in [&path, &backup] {
            let _ = fs::remove_file(file);
        }
        fs::write(&path, "not json").unwrap();
        fs::write(&backup, r#"{"schema_version":14,"translation_engine":"invalid",
            "audio":{"input_device_id":"Recovered Mic","output_device_id":null,"noise_suppression":"auto"}}"#).unwrap();
        assert!(!super::replace_previous_settings_backup(&path, &backup));
        // P17's earlier parseable-JSON check wrongly allowed a corrupt v14
        // engine to evict an older recoverable backup before rename.
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"apikey"}"#).unwrap();
        assert!(!super::replace_previous_settings_backup(&path, &backup));
        fs::write(&path, r#"{"schema_version":14,"translation_engine":"local"}"#).unwrap();
        assert!(super::replace_previous_settings_backup(&path, &backup));
        for file in [&path, &backup] {
            let _ = fs::remove_file(file);
        }
    }

    #[test]
    fn noise_suppression_accepts_only_auto_or_off() {
        let mut settings = RuntimeSettings::default();
        settings.audio.noise_suppression = "OFF".to_string();
        assert_eq!(settings.sanitized().audio.noise_suppression, "off");

        let mut invalid = RuntimeSettings::default();
        invalid.audio.noise_suppression = "maximum".to_string();
        assert_eq!(invalid.sanitized().audio.noise_suppression, "auto");
    }

    #[test]
    fn valid_primary_clears_stale_atomic_write_artifacts() {
        let path = std::env::temp_dir().join(format!(
            "translateit_settings_stale_cleanup_{}.json",
            std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temp = path.with_extension("json.tmp");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
        let _ = fs::remove_file(&temp);

        let mut current = RuntimeSettings::default();
        current.meeting_setup_state = "completed".to_string();
        current
            .save_pretty(&path)
            .expect("current settings should save");
        fs::write(&backup, r#"{"meeting_setup_state":"new"}"#)
            .expect("stale backup should be written");
        fs::write(&temp, r#"{"meeting_setup_state":"deferred"}"#)
            .expect("stale temp should be written");

        let loaded = RuntimeSettings::load_or_default(&path);
        assert_eq!(loaded.meeting_setup_state, "completed");
        assert!(!backup.exists(), "valid primary should retire stale backup");
        assert!(!temp.exists(), "valid primary should retire stale temp");

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
        let _ = fs::remove_file(&temp);
    }

    #[test]
    fn crash_window_recovers_last_committed_settings_from_backup() {
        let path = std::env::temp_dir().join(format!(
            "translateit_settings_recovery_{}.json",
            std::process::id()
        ));
        let backup = path.with_extension("json.bak");
        let temp = path.with_extension("json.tmp");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
        let _ = fs::remove_file(&temp);

        let mut committed = RuntimeSettings::default();
        committed.meeting_setup_state = "completed".to_string();
        committed.meeting_setup_checkpoint = 4;
        committed.audio.input_device_id = Some("Committed Microphone".to_string());
        committed
            .save_pretty(&path)
            .expect("committed settings should save");

        fs::copy(&path, &backup).expect("last committed settings backup should exist");
        fs::write(&temp, r#"{"source_language":"id","target_language":"en"}"#)
            .expect("new uncommitted temp settings should exist");
        fs::remove_file(&path).expect("simulate crash after destination removal");

        let recovered = RuntimeSettings::load_or_default(&path);
        assert_eq!(recovered.meeting_setup_state, "completed");
        assert_eq!(recovered.meeting_setup_checkpoint, 4);
        assert_eq!(
            recovered.audio.input_device_id.as_deref(),
            Some("Committed Microphone")
        );
        assert!(path.is_file(), "backup recovery should restore the main settings file");
        assert!(!backup.exists(), "restored backup should not remain stale");
        assert!(!temp.exists(), "uncommitted temp settings should be discarded");

        let reloaded = RuntimeSettings::load_or_default(&path);
        assert_eq!(reloaded.meeting_setup_state, "completed");
        assert_eq!(reloaded.audio.input_device_id, recovered.audio.input_device_id);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
        let _ = fs::remove_file(&temp);
    }

    #[test]
    fn legacy_settings_shape_is_read_without_persisting_retired_fields() {
        let path = std::env::temp_dir().join(format!(
            "translateit_legacy_settings_{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        let legacy = r#"{
  "schema_version": 5,
  "language_focus_mode": "id-en-focus",
  "runtime_profile": "retired-value",
  "source_language": "en",
  "target_language": "id",
  "history_enabled": true,
  "translation_style": "formal",
  "terminology": [{"indonesian": "arsip", "english": "UNTRUSTED_TERM"}],
  "spoken_terms": [{"term": "UNTRUSTED_HOTWORD", "aliases": []}],
  "context_pairs": [["OLD_SOURCE", "OLD_TARGET"]],
  "meeting_setup_state": "deferred",
  "meeting_setup_checkpoint": 3,
  "audio": {
    "input_device_id": "Legacy Microphone",
    "output_device_id": "Legacy Meeting Sound",
    "sensitivity": 1.8,
    "input_sensitivity": "retired-value",
    "show_advanced_devices": true,
    "allow_low_but_usable_input": true,
    "allow_cpu_degraded_mode": true,
    "auto_play_translation_voice": true,
    "auto_play_out_voice": true,
    "use_custom_voice_actor": true,
    "voice_actor_profiles_root": "EngineData/VoiceActorProfiles"
  },
  "voice_actor_profile_id": "marcel"
}"#;
        fs::write(&path, legacy).expect("legacy settings should be written");

        let settings = RuntimeSettings::load_or_default(&path);
        assert_eq!(settings.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(settings.meeting_setup_state, "deferred");
        assert_eq!(settings.meeting_setup_checkpoint, 3);
        assert_eq!(settings.audio.input_device_id.as_deref(), Some("Legacy Microphone"));
        assert_eq!(
            settings.audio.output_device_id.as_deref(),
            Some("Legacy Meeting Sound")
        );

        settings
            .save_pretty(&path)
            .expect("migrated settings should save in the current small shape");
        let saved = fs::read_to_string(&path).expect("saved settings should be readable");
        let saved_json: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert!(saved_json.get("source_language").is_none());
        assert!(saved_json.get("target_language").is_none());
        let _ = fs::remove_file(&path);

        for retired in [
            "language_focus_mode",
            "runtime_profile",
            "history_enabled",
            "translation_style",
            "terminology",
            "spoken_terms",
            "context_pairs",
            "UNTRUSTED_",
            "OLD_SOURCE",
            "OLD_TARGET",
            "sensitivity",
            "input_sensitivity",
            "show_advanced_devices",
            "allow_low_but_usable_input",
            "allow_cpu_degraded_mode",
            "auto_play_translation_voice",
            "auto_play_out_voice",
            "use_custom_voice_actor",
            "voice_actor_profiles_root",
            "voice_actor_profile_id",
        ] {
            assert!(!saved.contains(retired), "retired setting persisted: {retired}");
        }
    }
}
