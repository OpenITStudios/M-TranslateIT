use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use sysinfo::{Pid, System};

use crate::engine::paths::ProjectPaths;

use super::incident_log::record_runtime_incident;
use super::storage_inventory::{linked, owned_directory};
use super::meeting_session::session_tts_filename_matches;
use crate::engine::audio::live_segment_writer::finalized_wav_belongs_to_session;

const MARKER_DIR: &str = "runtime_sessions";
const MAX_RECOVERY_BLOCKERS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeOpenMarker {
    process_id: u32,
    started_unix_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct StartupRecoveryReport {
    pub previous_unclean_shutdown: bool,
    pub another_instance_detected: bool,
    pub cleanup_attempted: bool,
    pub cleanup_ok: bool,
    pub removed_files: usize,
    pub blocker: String,
    pub note: String,
    pub checked_unix_ms: u128,
}

static STARTUP_RECOVERY_REPORT: OnceLock<Mutex<StartupRecoveryReport>> = OnceLock::new();

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn default_report() -> StartupRecoveryReport {
    StartupRecoveryReport {
        previous_unclean_shutdown: false,
        another_instance_detected: false,
        cleanup_attempted: false,
        cleanup_ok: true,
        removed_files: 0,
        blocker: String::new(),
        note: "Startup recovery has not detected an interrupted previous run.".to_string(),
        checked_unix_ms: unix_ms(),
    }
}

fn report_store() -> &'static Mutex<StartupRecoveryReport> {
    STARTUP_RECOVERY_REPORT.get_or_init(|| Mutex::new(default_report()))
}

fn marker_dir(paths: &ProjectPaths) -> PathBuf {
    PathBuf::from(&paths.user_log_dir).join(MARKER_DIR)
}

fn marker_path(paths: &ProjectPaths, process_id: u32) -> PathBuf {
    marker_dir(paths).join(format!("runtime_{process_id}.json"))
}

fn marker_matches_process_start(marker_started_unix_ms: u128, process_started_unix_s: u64) -> bool {
    let process_started_unix_ms = u128::from(process_started_unix_s).saturating_mul(1_000);
    process_started_unix_ms <= marker_started_unix_ms.saturating_add(1_000)
}

fn marker_process_is_alive(system: &System, marker: &RuntimeOpenMarker) -> bool {
    if marker.process_id == 0 {
        return false;
    }
    system
        .process(Pid::from_u32(marker.process_id))
        .is_some_and(|process| marker_matches_process_start(marker.started_unix_ms, process.start_time()))
}

fn marker_filename_pid(name: &str) -> Option<u32> {
    let stem = name.strip_prefix("runtime_")?;
    let digits = stem.strip_suffix(".json.tmp").or_else(|| stem.strip_suffix(".json"))?;
    let pid = digits.parse::<u32>().ok()?;
    (pid != 0 && digits == pid.to_string()).then_some(pid)
}

fn read_marker(path: &Path) -> Option<RuntimeOpenMarker> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(1025).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 1024 { return None; }
    serde_json::from_slice::<RuntimeOpenMarker>(&bytes).ok()
}

fn write_marker(path: &Path, marker: &RuntimeOpenMarker) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "startup marker has no parent")
    })?;
    fs::create_dir_all(parent)?;
    let temp = path.with_extension("json.tmp");
    let body = serde_json::to_vec(marker)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    // A stale or linked temporary entry must not be opened for overwrite.
    let mut file = fs::File::create_new(&temp)?;
    use std::io::Write;
    file.write_all(&body)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

// Runtime session IDs are generated as meeting_<timestamp>_<generation>.
// Reuse the normal Stop filename validators rather than a WAV wildcard.
fn generated_meeting_prefix(name: &str) -> Option<&str> {
    let (stamp, rest) = name.strip_prefix("meeting_")?.split_once('_')?;
    let (generation, _) = rest.split_once('_')?;
    if stamp.parse::<u128>().ok()? == 0 || generation.parse::<u64>().ok()? == 0
        || !stamp.bytes().all(|b| b.is_ascii_digit())
        || !generation.bytes().all(|b| b.is_ascii_digit())
    { return None; }
    Some(&name[.."meeting_".len() + stamp.len() + 1 + generation.len()])
}

fn owned_finalized_cache_name(name: &str) -> bool {
    name.strip_prefix("final_").and_then(generated_meeting_prefix)
        .is_some_and(|session| finalized_wav_belongs_to_session(name, session))
}

fn owned_tts_cache_name(name: &str) -> bool {
    generated_meeting_prefix(name)
        .is_some_and(|session| session_tts_filename_matches(name, session, None))
}

fn remove_matching_files(
    base: &Path,
    directory: &Path,
    predicate: impl Fn(&str) -> bool,
) -> Result<usize, String> {
    match owned_directory(base, directory) {
        Ok(true) => {}
        Ok(false) => return Ok(0),
        Err(_) => return Err("cache_directory_ownership_unverified".into()),
    }
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(_) => return Err(format!("read_dir:{}", directory.display())),
    };
    let mut removed = 0usize;
    for entry in entries {
        let entry = entry.map_err(|_| format!("read_entry:{}", directory.display()))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if !predicate(&name) { continue; }
        // Do not follow junctions or links, even when the name is valid.
        if !matches!(owned_directory(base, directory), Ok(true)) {
            return Err("cache_directory_ownership_changed".into());
        }
        let metadata = fs::symlink_metadata(entry.path())
            .map_err(|_| "cache_entry_metadata_unverified".to_string())?;
        if !metadata.is_file() || linked(&metadata) {
            return Err("cache_entry_ownership_unverified".into());
        }
        fs::remove_file(entry.path()).map_err(|_| "cache_entry_remove_failed".to_string())?;
        removed = removed.saturating_add(1);
    }
    Ok(removed)
}

fn cleanup_interrupted_meeting_cache(paths: &ProjectPaths) -> (usize, Vec<String>) {
    let cache = PathBuf::from(&paths.user_cache_dir);
    let mut removed = 0usize;
    let mut blockers = Vec::new();

    let jobs = [
        (
            cache.join("audio_segments"),
            Box::new(owned_finalized_cache_name) as Box<dyn Fn(&str) -> bool>,
        ),
        (
            cache.join("meeting_tts"),
            Box::new(owned_tts_cache_name) as Box<dyn Fn(&str) -> bool>,
        ),
        (
            cache.join("helper_functional_readiness"),
            Box::new(|name: &str| {
                matches!(
                    name,
                    "required_outbound_myvoice.wav"
                        | "diagnostic_myvoice.wav"
                        | "required_outbound_myvoice.wav.tmp"
                        | "diagnostic_myvoice.wav.tmp"
                )
            }) as Box<dyn Fn(&str) -> bool>,
        ),
    ];

    for (directory, predicate) in jobs {
        match remove_matching_files(Path::new(&paths.user_data_root), &directory, predicate) {
            Ok(count) => removed = removed.saturating_add(count),
            Err(blocker) if blockers.len() < MAX_RECOVERY_BLOCKERS => blockers.push(blocker),
            Err(_) => {}
        }
    }

    (removed, blockers)
}

fn inspect_previous_markers(
    paths: &ProjectPaths,
    current_pid: u32,
    system: &System,
) -> (Vec<PathBuf>, bool) {
    let dir = marker_dir(paths);
    match owned_directory(Path::new(&paths.user_data_root), &dir) {
        Ok(false) => return (Vec::new(), false),
        // Unverified marker ownership must never authorize shared cleanup.
        Err(_) => return (Vec::new(), true),
        Ok(true) => {}
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return (Vec::new(), true);
    };
    let mut stale_paths = Vec::new();
    let mut live_other_found = false;

    for entry in entries {
        let Ok(entry) = entry else { live_other_found = true; continue };
        let Some(pid) = entry.file_name().to_str().and_then(marker_filename_pid) else { continue };
        let path = entry.path();
        if !matches!(owned_directory(Path::new(&paths.user_data_root), &dir), Ok(true))
            || !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && !linked(&meta))
        {
            live_other_found = true;
            continue;
        }
        let Some(marker) = read_marker(&path).filter(|marker| marker.process_id == pid) else {
            // A damaged marker belonging to a live PID is ambiguous, not
            // permission to erase a shared cache. Current PID is our own.
            if pid != current_pid && system.process(Pid::from_u32(pid)).is_some() {
                live_other_found = true;
                continue;
            }
            stale_paths.push(path);
            continue;
        };
        if marker.process_id == current_pid {
            stale_paths.push(path);
            continue;
        }
        if marker_process_is_alive(system, &marker) {
            live_other_found = true;
        } else {
            stale_paths.push(path);
        }
    }
    (stale_paths, live_other_found)
}

// Keep the original evidence until cleanup succeeds and the current marker
// is published. Removal is confined to the already observed regular files.
fn remove_stale_marker(paths: &ProjectPaths, path: &Path) -> io::Result<()> {
    let dir = marker_dir(paths);
    if path.parent() != Some(dir.as_path())
        || !matches!(owned_directory(Path::new(&paths.user_data_root), &dir), Ok(true))
        || !path.file_name().and_then(|name| name.to_str()).and_then(marker_filename_pid).is_some()
    {
        return Err(io::Error::other("Startup marker ownership unverified"));
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !linked(&meta) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        _ => Err(io::Error::other("Startup marker ownership unverified")),
    }
}

fn recovery_pending(report: &StartupRecoveryReport) -> bool {
    report.previous_unclean_shutdown && (!report.cleanup_attempted || !report.cleanup_ok)
}

pub fn begin_startup_recovery(paths: &ProjectPaths) -> io::Result<StartupRecoveryReport> {
    let current_pid = std::process::id();
    let system = System::new_all();
    let (stale_paths, live_other_found) = inspect_previous_markers(paths, current_pid, &system);
    let stale_found = !stale_paths.is_empty();

    let mut report = default_report();
    report.previous_unclean_shutdown = stale_found;
    report.another_instance_detected = live_other_found;

    if stale_found && !live_other_found {
        report.cleanup_attempted = true;
        let (removed, blockers) = cleanup_interrupted_meeting_cache(paths);
        report.removed_files = removed;
        report.cleanup_ok = blockers.is_empty();
        if blockers.is_empty() {
            report.note = format!(
                "Recovered from an interrupted previous run. Removed {removed} stale Meeting cache file(s); no Meeting session was resumed."
            );
        } else {
            report.blocker = "startup_recovery:cleanup_incomplete".to_string();
            report.note = format!(
                "Previous run ended unexpectedly. Recovery removed {removed} stale Meeting cache file(s), but some cleanup could not be confirmed: {}",
                blockers.join(", ")
            );
        }
    } else if stale_found && live_other_found {
        report.cleanup_ok = false;
        report.blocker = "startup_recovery:cleanup_deferred".into();
        report.note = "An interrupted previous run was detected, but another process may own the shared cache. Shared Meeting cache was left untouched; recovery remains pending.".to_string();
    } else if live_other_found {
        report.note = "Another TranslateIT process appears to be running. This instance owns a separate startup marker and did not modify the other process's Meeting cache.".to_string();
    }

    // A linked marker directory is never a valid write target.
    let dir = marker_dir(paths);
    let base = Path::new(&paths.user_data_root);
    owned_directory(base, &dir).map_err(io::Error::other)?;
    fs::create_dir_all(&dir)?;
    if !owned_directory(base, &dir).map_err(io::Error::other)? {
        return Err(io::Error::other("Startup marker directory ownership unverified"));
    }
    let current_marker = marker_path(paths, current_pid);
    let current_temp = current_marker.with_extension("json.tmp");
    // Only an observed stale current-PID staging file may be removed to
    // permit exclusive creation. Keep any previous final marker until rename.
    if stale_paths.contains(&current_temp) {
        remove_stale_marker(paths, &current_temp)?;
    }
    write_marker(
        &current_marker,
        &RuntimeOpenMarker {
            process_id: current_pid,
            started_unix_ms: unix_ms(),
        },
    )?;

    if stale_found && report.cleanup_ok && report.cleanup_attempted {
        for path in stale_paths {
            if path != current_marker && path != current_temp
                && remove_stale_marker(paths, &path).is_err()
            {
                report.cleanup_ok = false;
                report.blocker = "startup_recovery:marker_cleanup_incomplete".into();
                report.note = "Meeting cache cleanup completed, but previous recovery marker removal could not be verified.".into();
            }
        }
    }
    report.checked_unix_ms = unix_ms();
    if report.previous_unclean_shutdown {
        let blocker = if report.blocker.is_empty() {
            "startup_recovery:previous_unclean_shutdown"
        } else {
            report.blocker.as_str()
        };
        let _ = record_runtime_incident("startup_recovery", "application", blocker, &report.note);
    }
    if let Ok(mut guard) = report_store().lock() {
        *guard = report.clone();
    }
    Ok(report)
}

pub fn mark_clean_shutdown() -> bool {
    let paths = ProjectPaths::discover();
    let dir = marker_dir(&paths);
    match owned_directory(Path::new(&paths.user_data_root), &dir) {
        Ok(false) => return true,
        Err(_) => return false,
        Ok(true) => {}
    }
    let path = marker_path(&paths, std::process::id());
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && !linked(&meta) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
        _ => return false,
    }
    // A clean exit is allowed, but preserve the current marker as recovery
    // evidence if the earlier shared-cache cleanup remains unresolved.
    let Ok(report) = report_store().lock() else { return false };
    if recovery_pending(&report) { return true; }
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

#[tauri::command]
pub fn get_startup_recovery_status() -> StartupRecoveryReport {
    report_store()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| StartupRecoveryReport {
            cleanup_ok: false,
            blocker: "startup_recovery:state_lock_failed".to_string(),
            note: "Startup recovery status is unavailable.".to_string(),
            ..default_report()
        })
}

#[cfg(test)]
mod tests {
    use super::{
        cleanup_interrupted_meeting_cache, inspect_previous_markers, marker_dir,
        marker_matches_process_start, marker_path, recovery_pending, default_report,
        remove_stale_marker, ProjectPaths,
    };
    use sysinfo::System;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_paths() -> ProjectPaths {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("translateit-startup-recovery-{nonce}"));
        let cache = root.join("CacheData");
        let log = root.join("LogData");
        let saved = root.join("SavedProject");
        fs::create_dir_all(&cache).expect("create cache");
        fs::create_dir_all(&log).expect("create log");
        fs::create_dir_all(&saved).expect("create saved");
        ProjectPaths {
            project_root: root.to_string_lossy().into_owned(),
            runtime_root: root.to_string_lossy().into_owned(),
            worker_runtime_dir: root.join("worker").to_string_lossy().into_owned(),
            python_runtime_dir: root.join("python").to_string_lossy().into_owned(),
            user_data_root: root.to_string_lossy().into_owned(),
            user_cache_dir: cache.to_string_lossy().into_owned(),
            user_log_dir: log.to_string_lossy().into_owned(),
            user_saved_dir: saved.to_string_lossy().into_owned(),
            asr_model_dir: root.join("asr").to_string_lossy().into_owned(),
            translation_model_dir: root.join("translation").to_string_lossy().into_owned(),
            voice_runtime_dir: root.join("voice").to_string_lossy().into_owned(),
            backend_contract_dir: root.join("contract").to_string_lossy().into_owned(),
            path_mode: "test".to_string(),
            packaged_context_initialized: false,
            development_root_verified: false,
            discovery_note: "test".to_string(),
        }
    }

    #[test]
    fn cleanup_is_scoped_to_known_meeting_cache_namespaces() {
        let paths = temp_paths();
        let cache = std::path::PathBuf::from(&paths.user_cache_dir);
        let audio = cache.join("audio_segments");
        let tts = cache.join("meeting_tts");
        let readiness = cache.join("helper_functional_readiness");
        fs::create_dir_all(&audio).expect("audio dir");
        fs::create_dir_all(&tts).expect("tts dir");
        fs::create_dir_all(&readiness).expect("readiness dir");

        fs::write(audio.join("final_meeting_100_1_s1_you_g1_u1.wav"), b"x").expect("meeting audio");
        fs::write(audio.join("keep_reference.wav"), b"x").expect("foreign audio");
        fs::write(tts.join("meeting_100_1_g1_s1.wav"), b"x").expect("meeting tts");
        fs::write(readiness.join("required_outbound_myvoice.wav"), b"x").expect("probe");
        fs::write(readiness.join("keep.txt"), b"x").expect("foreign readiness");
        fs::write(tts.join("keep_reference.wav"), b"x").expect("foreign tts");
        fs::write(audio.join("final_notes.wav"), b"x").expect("foreign final prefix");

        let (removed, blockers) = cleanup_interrupted_meeting_cache(&paths);
        assert_eq!(removed, 3);
        assert!(blockers.is_empty());
        assert!(audio.join("keep_reference.wav").exists());
        assert!(readiness.join("keep.txt").exists());
        assert!(tts.join("keep_reference.wav").exists());
        assert!(audio.join("final_notes.wav").exists());

        let _ = fs::remove_dir_all(&paths.user_data_root);
    }



    #[test]
    fn corrupt_marker_is_treated_as_unclean_shutdown_evidence() {
        let paths = temp_paths();
        let markers = marker_dir(&paths);
        fs::create_dir_all(&markers).expect("create marker dir");
        let corrupt = marker_path(&paths, std::process::id());
        fs::write(&corrupt, b"{not-json").expect("write corrupt marker");
        fs::write(markers.join("keep.json"), b"unknown").unwrap();

        let system = System::new_all();
        let (stale_paths, live_other_found) =
            inspect_previous_markers(&paths, std::process::id(), &system);

        assert_eq!(stale_paths, vec![corrupt.clone()]);
        assert!(!live_other_found);
        assert!(corrupt.exists(), "inspection must retain recovery evidence");
        remove_stale_marker(&paths, &corrupt).unwrap();
        assert!(!corrupt.exists());
        assert!(markers.join("keep.json").exists());
        let _ = fs::remove_dir_all(&paths.user_data_root);
    }

    #[test]
    fn clean_exit_retains_marker_when_previous_recovery_is_pending() {
        let mut report = default_report();
        assert!(!recovery_pending(&report));
        report.previous_unclean_shutdown = true;
        assert!(recovery_pending(&report));
        report.cleanup_attempted = true;
        report.cleanup_ok = false;
        assert!(recovery_pending(&report));
        report.cleanup_ok = true;
        assert!(!recovery_pending(&report));
    }

    #[cfg(unix)]
    #[test]
    fn recovery_does_not_follow_linked_cache_directory() {
        let paths = temp_paths();
        let root = std::path::PathBuf::from(&paths.user_data_root);
        let outside = root.join("foreign");
        fs::create_dir_all(&outside).unwrap();
        let file = outside.join("meeting_100_1_g1_s1.wav");
        fs::write(&file, b"keep").unwrap();
        std::os::unix::fs::symlink(&outside, std::path::Path::new(&paths.user_cache_dir).join("meeting_tts")).unwrap();
        let (removed, blockers) = cleanup_interrupted_meeting_cache(&paths);
        assert_eq!(removed, 0);
        assert!(!blockers.is_empty());
        assert!(file.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn marker_rejects_pid_reuse_by_a_newer_process() {
        assert!(marker_matches_process_start(10_500, 10));
        assert!(marker_matches_process_start(10_000, 11));
        assert!(!marker_matches_process_start(10_000, 12));
    }

    #[test]
    fn markers_are_pid_scoped_under_log_data() {
        let paths = temp_paths();
        let marker = marker_path(&paths, 4242);
        assert!(marker.starts_with(&paths.user_log_dir));
        assert!(!marker.starts_with(&paths.user_saved_dir));
        assert!(marker.ends_with("runtime_4242.json"));
        let _ = fs::remove_dir_all(&paths.user_data_root);
    }
}
