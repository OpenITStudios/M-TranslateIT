// Persistent, local-only Meeting transcript archive. Transcript authority remains
// in committed_turns.rs. This owner only writes immutable session identity and
// replaceable snapshots of individual authorized turns off the audio/AI threads.
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;
use crate::engine::runtime_events::emit_meeting_runtime_event;

use crate::engine::paths::ProjectPaths;
use crate::engine::runtime_state::{latest_runtime_session_state, APPLICATION_MEETING_OWNER_ID};
use super::{MeetingCommittedTurn, MeetingCommittedTurnsSnapshot};

const WRITE_QUEUE_SIZE: usize = 256;
// A record-count cap alone is insufficient when a single source/translation
// is large. Account for UTF-8 payload plus a small fixed metadata allowance.
// This is a producer-memory budget, NOT a disk quota or HTML size guarantee.
const MAX_QUEUED_ESTIMATED_BYTES: usize = 128 * 1024 * 1024;
const PER_QUEUED_RECORD_OVERHEAD: usize = 4096;
const FINISH_WAIT: Duration = Duration::from_secs(5);
const MAX_SAVED_PREVIEW: usize = 240;
// Limit the desktop bridge payload independently of the unbounded full-file
// HTML export. Encoded JSON bytes are checked BEFORE any preview decoding.
const MAX_SAVED_READ_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct SavedMeetingSession {
    pub session_id: String,
    pub entry_count: usize,
    pub complete: bool,
    pub storage_warning: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SavedMeetingSessions {
    pub ok: bool,
    pub sessions: Vec<SavedMeetingSession>,
    pub message: String,
    pub active_write_errors: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArchiveActionResult {
    pub ok: bool,
    pub message: String,
}

struct QueuedTurn {
    turn: MeetingCommittedTurn,
    reserved_bytes: usize,
}

enum Record {
    Turn(QueuedTurn),
    Finish(mpsc::Sender<bool>),
}

struct ArchiveWriter {
    session_id: String,
    sender: SyncSender<Record>,
    thread: Option<JoinHandle<()>>,
    errors: Arc<AtomicU64>,
    queued_bytes: Arc<AtomicUsize>,
    finish_reply: Option<mpsc::Receiver<bool>>,
    finish_acknowledged: bool,
}

static WRITER: OnceLock<Mutex<Option<ArchiveWriter>>> = OnceLock::new();
// Serialize explicit saved-session deletion and HTML publication. The lock
// never participates in the live audio/translation writer pipeline.
static SAVED_SESSION_OPERATIONS: OnceLock<Mutex<()>> = OnceLock::new();

fn writer_store() -> &'static Mutex<Option<ArchiveWriter>> {
    WRITER.get_or_init(|| Mutex::new(None))
}

pub(super) fn saved_session_operation_guard() -> Result<MutexGuard<'static, ()>, String> {
    SAVED_SESSION_OPERATIONS
        .get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|_| "Saved transcript operations are unavailable; retry after restarting.".to_string())
}

fn valid_id(id: &str) -> bool {
    id.starts_with("meeting_") && id.len() <= 96
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn archive_root() -> PathBuf {
    PathBuf::from(ProjectPaths::discover().user_saved_dir)
        .join("Transcripts").join("Sessions")
}

fn session_dir(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("Invalid Meeting session identity.".to_string());
    }
    let paths = ProjectPaths::discover();
    let dir = PathBuf::from(&paths.user_saved_dir).join("Transcripts").join("Sessions").join(id);
    // A missing directory is valid for a new session; linked or otherwise
    // unverified ancestors are not valid for any read or creation.
    owned_directory(Path::new(&paths.user_data_root), &dir)?;
    Ok(dir)
}

fn turn_name(sequence: u64) -> String {
    format!("turn_{sequence:020}.json")
}

struct StoredTurnScan {
    count: usize,
    paths: Vec<PathBuf>,
    has_unpublished_files: bool,
}

// Finalization and History need only counts, not allocated/sorted paths.
// Preview and Export opt into ordered paths from the same validation pass.
fn scan_stored_turns(dir: &Path, collect_paths: bool) -> io::Result<StoredTurnScan> {
    let mut scan = StoredTurnScan { count: 0, paths: Vec::new(), has_unpublished_files: false };
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            scan.has_unpublished_files = true;
            continue;
        };
        if name.starts_with("turn_") && name.ends_with(".json")
            && name[5..name.len()-5].len() == 20
            && name[5..name.len()-5].bytes().all(|b| b.is_ascii_digit())
        {
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.is_file() && !linked(&meta) {
                scan.count += 1;
                if collect_paths {
                    scan.paths.push(entry.path());
                }
            } else {
                // Refuse symlinks or directories as archive entries, while
                // keeping the session visible so the user can delete it.
                scan.has_unpublished_files = true;
            }
        } else if name.starts_with("turn_") || name.ends_with(".tmp") {
            // A crash can leave a staged write without its final rename.
            // Never silently treat that session as a fully finalized archive.
            scan.has_unpublished_files = true;
        }
    }
    if collect_paths {
        scan.paths.sort();
    }
    Ok(scan)
}

fn stored_turn_paths(dir: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(scan_stored_turns(dir, true)?.paths)
}

// Never truncate an existing staging file or replace a linked destination.
// A failed staged write remains visible as incomplete archive evidence.
fn create_archive_stage(temporary: &Path, destination: &Path) -> io::Result<File> {
    match fs::symlink_metadata(destination) {
        Ok(meta) if meta.is_file() && !linked(&meta) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
        _ => return Err(io::Error::other("Archive destination ownership unverified")),
    }
    File::create_new(temporary)
}

fn atomic_turn_write(dir: &Path, turn: &MeetingCommittedTurn) -> io::Result<()> {
    // The writer is the only updater for this session. An interrupted .tmp is
    // never mistaken for an archived turn by listing/export.
    let destination = dir.join(turn_name(turn.sequence));
    let temporary = dir.join(format!("turn_{:020}.tmp", turn.sequence));
    let mut file = create_archive_stage(&temporary, &destination)?;
    // Stream JSON into the temporary file instead of materializing an
    // additional encoded Vec, which can be many times the original text
    // size for long or heavily escaped utterances.
    {
        let mut buffered = BufWriter::new(&mut file);
        serde_json::to_writer(&mut buffered, turn).map_err(io::Error::other)?;
        buffered.flush()?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, &destination)?;
    Ok(())
}

const FINISHED_RECEIPT_HEADER: &str = "TranslateIT Meeting archive receipt v1";

fn write_atomic_marker(dir: &Path, marker: &str, contents: &[u8]) -> io::Result<()> {
    // A final marker is visible only after writing and syncing its temporary
    // counterpart. A crash before rename leaves an untrusted *.tmp.
    let temporary = dir.join(format!("{marker}.tmp"));
    let final_path = dir.join(marker);
    let mut file = create_archive_stage(&temporary, &final_path)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, final_path)
}

fn write_marker(dir: &Path, marker: &str) -> io::Result<()> {
    write_atomic_marker(dir, marker, b"TranslateIT local Meeting transcript archive\n")
}

fn write_finished_receipt(dir: &Path) -> io::Result<()> {
    // This is a finalization/count receipt, NOT evidence that every spoken
    // utterance was recognized or that all data is forensically durable.
    let scan = scan_stored_turns(dir, false)?;
    if scan.has_unpublished_files {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unpublished archive entries remain"));
    }
    let body = format!("{FINISHED_RECEIPT_HEADER}\nentries={}\n", scan.count);
    write_atomic_marker(dir, "finished", body.as_bytes())
}

fn finished_receipt_count(dir: &Path) -> io::Result<Option<usize>> {
    let receipt = dir.join("finished");
    match fs::symlink_metadata(&receipt) {
        Ok(meta) if meta.is_file() && !linked(&meta) && meta.len() <= 256 => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "Unverified archive receipt")),
    }
    let body = match fs::read_to_string(receipt) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut lines = body.lines();
    if lines.next() != Some(FINISHED_RECEIPT_HEADER) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unknown transcript receipt version"));
    }
    let count = lines.next()
        .and_then(|line| line.strip_prefix("entries="))
        .and_then(|value| value.parse::<usize>().ok());
    if lines.next().is_some() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unexpected receipt data"));
    }
    count.map(Some).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid receipt count"))
}

fn run_writer(
    base: PathBuf,
    dir: PathBuf,
    receiver: mpsc::Receiver<Record>,
    errors: Arc<AtomicU64>,
    queued_bytes: Arc<AtomicUsize>,
) {
    for record in receiver {
        match record {
            Record::Turn(record) => {
                let owned = matches!(owned_directory(&base, &dir), Ok(true));
                let result = if owned {
                    atomic_turn_write(&dir, &record.turn)
                } else { Err(io::Error::other("Archive directory ownership unverified")) };
                queued_bytes.fetch_sub(record.reserved_bytes, Ordering::AcqRel);
                if result.is_err() {
                    let first_error = errors.fetch_add(1, Ordering::AcqRel) == 0;
                    if matches!(owned_directory(&base, &dir), Ok(true)) {
                        let _ = write_marker(&dir, "storage_warning");
                    }
                    if first_error {
                        emit_meeting_runtime_event(
                            "transcript_storage_error",
                            Some(&record.turn.session_id),
                            Some(record.turn.sequence),
                        );
                    }
                }
            }
            Record::Finish(reply) => {
                let clean = errors.load(Ordering::Acquire) == 0;
                let marked = if !matches!(owned_directory(&base, &dir), Ok(true)) {
                    false
                } else if clean {
                    write_finished_receipt(&dir).is_ok()
                } else {
                    write_marker(&dir, "storage_warning").is_ok()
                };
                if !marked {
                    errors.fetch_add(1, Ordering::AcqRel);
                    if matches!(owned_directory(&base, &dir), Ok(true)) {
                        let _ = write_marker(&dir, "storage_warning");
                    }
                }
                let _ = reply.send(marked);
                break;
            }
        }
    }
}

pub(super) fn start_session(session_id: &str) -> Result<(), String> {
    let dir = session_dir(session_id)?;
    let mut guard = writer_store().lock().map_err(|_| "Transcript archive owner unavailable.".to_string())?;
    if guard.is_some() {
        return Err("Previous transcript storage is not finished. Retry Stop before starting another Meeting.".to_string());
    }
    // Never reopen any pre-existing session directory, even if a crash left
    // ONLY a staged .tmp file and no committed JSON entry or finish marker.
    // create_dir itself is atomic against a colliding process/session owner.
    let root = archive_root();
    fs::create_dir_all(&root)
        .map_err(|_| "Could not create the local transcript archive root.".to_string())?;
    let paths = ProjectPaths::discover();
    if !owned_directory(Path::new(&paths.user_data_root), &root)? {
        return Err("Transcript archive root is unavailable.".into());
    }
    fs::create_dir(&dir)
        .map_err(|error| if error.kind() == io::ErrorKind::AlreadyExists {
            "Meeting transcript archive identity already exists.".to_string()
        } else {
            "Could not create the local transcript archive folder.".to_string()
        })?;
    let (sender, receiver) = mpsc::sync_channel(WRITE_QUEUE_SIZE);
    let errors = Arc::new(AtomicU64::new(0));
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let worker_errors = Arc::clone(&errors);
    let worker_bytes = Arc::clone(&queued_bytes);
    let base = PathBuf::from(paths.user_data_root);
    let handle = thread::Builder::new().name("translateit-transcript-storage".to_string())
        .spawn(move || run_writer(base, dir, receiver, worker_errors, worker_bytes))
        .map_err(|_| "Could not start local transcript storage.".to_string())?;
    *guard = Some(ArchiveWriter {
        session_id: session_id.to_string(), sender, thread: Some(handle), errors,
        queued_bytes, finish_reply: None, finish_acknowledged: false,
    });
    Ok(())
}

fn reserve_queued_bytes(counter: &AtomicUsize, reservation: usize) -> bool {
    reservation <= MAX_QUEUED_ESTIMATED_BYTES
        && counter.fetch_update(
            Ordering::AcqRel, Ordering::Relaxed,
            |current| current.checked_add(reservation)
                .filter(|total| *total <= MAX_QUEUED_ESTIMATED_BYTES),
        ).is_ok()
}

pub(super) fn queue_turn(turn: MeetingCommittedTurn) {
    let Ok(guard) = writer_store().lock() else { return };
    let Some(writer) = guard.as_ref() else { return };
    if writer.session_id != turn.session_id { return }

    // Bounded reservation is taken before moving the text into the queue.
    // The writer releases the reservation only after the record's disk
    // write is finished. A full queue or byte budget is an explicit loss
    // counted toward this session's storage_warning at finalization.
    let reservation = turn.source_text.len()
        .saturating_add(turn.translated_text.len())
        .saturating_add(PER_QUEUED_RECORD_OVERHEAD);
    if !reserve_queued_bytes(&writer.queued_bytes, reservation) {
        let first_error = writer.errors.fetch_add(1, Ordering::AcqRel) == 0;
        let session_id = if first_error { Some(writer.session_id.clone()) } else { None };
        drop(guard);
        if let Some(id) = session_id {
            emit_meeting_runtime_event("transcript_storage_error", Some(&id), None);
        }
        return;
    }
    // Reuse the owned source accepted before Live buffer eviction.
    let record = QueuedTurn { turn, reserved_bytes: reservation };
    match writer.sender.try_send(Record::Turn(record)) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
            writer.queued_bytes.fetch_sub(reservation, Ordering::AcqRel);
            let first_error = writer.errors.fetch_add(1, Ordering::AcqRel) == 0;
            let session_id = if first_error { Some(writer.session_id.clone()) } else { None };
            drop(guard);
            if let Some(id) = session_id {
                emit_meeting_runtime_event("transcript_storage_error", Some(&id), None);
            }
        }
    }
}

fn writer_error_count(
    store: &Mutex<Option<ArchiveWriter>>,
    session_id: &str,
    nonblocking: bool,
) -> Result<u64, String> {
    // An unavailable writer lock is unknown storage health, not zero errors.
    let guard = if nonblocking {
        store.try_lock().map_err(|_| ())
    } else {
        store.lock().map_err(|_| ())
    }.map_err(|_| "Cannot verify saved transcript writer errors.".to_string())?;
    Ok(guard.as_ref().filter(|w| w.session_id == session_id)
        .map(|w| w.errors.load(Ordering::Acquire)).unwrap_or(0))
}

// Explicit saved-session operations retain their existing lock semantics.
pub(super) fn active_write_errors(session_id: &str) -> Result<u64, String> {
    writer_error_count(writer_store(), session_id, false)
}

// Live reconciliation must not wait behind the Stop writer's Finish receipt.
pub(super) fn observe_active_write_errors(session_id: &str) -> Result<u64, String> {
    writer_error_count(writer_store(), session_id, true)
}

pub(super) fn ensure_saved_session_writer_finished(session_id: &str) -> Result<(), String> {
    // Runtime authority may already be revoked while Stop is still draining
    // transcript writes. An unverified *stopped* archive may be exported with
    // a warning, but never export a moving archive still owned by its writer.
    let guard = writer_store().lock()
        .map_err(|_| "Cannot verify transcript writer state. Retry Stop before export.".to_string())?;
    if guard.as_ref().is_some_and(|writer| writer.session_id == session_id) {
        return Err("Transcript storage is still finishing. Retry Stop before exporting HTML.".to_string());
    }
    Ok(())
}

// When the Finish channel disconnects, keep the writer until its actual
// thread has exited. This resolves a crashed receiver without pretending it
// successfully wrote a completion receipt.
fn acknowledge_disconnected_writer_exit(writer: &mut ArchiveWriter) -> bool {
    if !writer.thread.as_ref().is_some_and(|handle| handle.is_finished()) {
        return false;
    }
    writer.errors.fetch_add(1, Ordering::AcqRel);
    writer.finish_acknowledged = true;
    writer.finish_reply = None;
    true
}

// Never block status refresh while an orphaned writer is finalizing.
// Contended or poisoned ownership is conservatively treated as unfinished.
pub(super) fn inactive_writer_may_need_stop() -> bool {
    writer_store().try_lock().map(|guard| guard.is_some()).unwrap_or(true)
}

fn runtime_confirmed_idle(report: &crate::engine::runtime_state::RuntimeSessionStateReport) -> bool {
    !report.has_active_session && report.snapshot.is_none()
        && report.blocker == "runtime_session:no_active_session"
}

// Called only by Stop without a runtime snapshot. Do not discard an existing
// transcript writer merely because application session state is now idle.
pub(super) fn finish_writer_without_session() -> bool {
    if !runtime_confirmed_idle(&latest_runtime_session_state()) {
        return false;
    }
    let session_id = match writer_store().lock() {
        Ok(guard) => guard.as_ref().map(|writer| writer.session_id.clone()),
        Err(_) => return false,
    };
    let Some(session_id) = session_id else { return true };
    // No writer mutex is held across this check or Finish. If a different
    // session takes ownership, finish_session's identity fence refuses it.
    if !runtime_confirmed_idle(&latest_runtime_session_state()) {
        return false;
    }
    let Some(errors) = finish_session(&session_id) else { return false };
    super::committed_turns::record_finished_archive_errors(&session_id, errors)
}

// None retains cleanup ownership for Retry Stop. Some reports final storage
// errors after the writer has exited, independently of cleanup success.
pub(super) fn finish_session(session_id: &str) -> Option<u64> {
    let Ok(mut guard) = writer_store().lock() else { return None };
    let Some(writer) = guard.as_mut() else { return Some(0) };
    if writer.session_id != session_id { return None }

    // A Stop timeout does not mean Finish was never accepted. Keep the same
    // receiver and JoinHandle so Retry Stop cannot enqueue a second Finish
    // behind the now-disconnected writer and get stuck indefinitely.
    if writer.finish_reply.is_none() && !writer.finish_acknowledged {
        let (tx, rx) = mpsc::channel();
        match writer.sender.try_send(Record::Finish(tx)) {
            Ok(()) => writer.finish_reply = Some(rx),
            Err(TrySendError::Full(_)) => return None,
            Err(TrySendError::Disconnected(_)) => {
                // The worker receiver may have exited before Stop could send
                // Finish. Retry Stop must be able to reap its completed thread,
                // but a thread still running retains ownership.
                if !acknowledge_disconnected_writer_exit(writer) {
                    return None;
                }
                if let Ok(dir) = session_dir(session_id) {
                    let _ = write_marker(&dir, "storage_warning");
                }
            }
        }
    }
    if !writer.finish_acknowledged {
        let reply = writer.finish_reply.as_ref().expect("finish receiver retained");
        match reply.recv_timeout(FINISH_WAIT) {
            Ok(_marker_written) => {
                // A marker-write failure is reflected by the lack of a valid
                // finished marker, never confused with session cleanup success.
                writer.finish_acknowledged = true;
                writer.finish_reply = None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => return None,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // An unexpectedly exited worker cannot be joined blindly.
                // Keep its owner unless its actual thread exit is confirmed.
                if !acknowledge_disconnected_writer_exit(writer) {
                    return None;
                }
                if let Ok(dir) = session_dir(session_id) {
                    let _ = write_marker(&dir, "storage_warning");
                }
            }
        }
    }

    let started = Instant::now();
    while writer.thread.as_ref().is_some_and(|thread| !thread.is_finished()) {
        let remaining = Duration::from_millis(250).saturating_sub(started.elapsed());
        if remaining.is_zero() { return None }
        thread::sleep(remaining.min(Duration::from_millis(10)));
    }
    let mut owned = guard.take().expect("matching archive owner retained");
    if !owned.thread.take().is_none_or(|handle| handle.join().is_ok()) {
        // The thread has exited and its handle is consumed. Preserve the
        // storage failure, rather than report a successful archive.
        owned.errors.fetch_add(1, Ordering::AcqRel);
        if let Ok(dir) = session_dir(session_id) {
            let _ = write_marker(&dir, "storage_warning");
        }
    }
    Some(owned.errors.load(Ordering::Acquire))
}

pub fn list_saved_sessions() -> SavedMeetingSessions {
    let root = archive_root();
    let mut result = SavedMeetingSessions {
        ok: true, sessions: Vec::new(), message: String::new(), active_write_errors: 0,
    };
    let active = match writer_store().lock() {
        Ok(guard) => guard.as_ref().map(|writer| (
            writer.session_id.clone(), writer.errors.load(Ordering::Acquire),
        )),
        Err(_) => return SavedMeetingSessions {
            ok: false,
            message: "Saved transcript writer state could not be verified. Retry Stop or restart before trusting archive completeness.".to_string(),
            ..result
        },
    };
    if let Some((_, errors)) = active.as_ref() { result.active_write_errors = *errors; }
    // A missing archive root means no sessions have been saved yet. Do not
    // mistake a permission/IO failure for a genuinely empty saved history:
    // Path::exists() can silently fold filesystem errors into false.
    let paths = ProjectPaths::discover();
    match owned_directory(Path::new(&paths.user_data_root), &root) {
        Ok(true) => {}
        Ok(false) => return result,
        Err(message) => return SavedMeetingSessions { ok: false, message: message.into(), ..result },
    }
    let dir_entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return result,
        Err(_) => return SavedMeetingSessions {
            ok: false,
            message: "Saved transcripts could not be listed.".to_string(),
            ..result
        },
    };
    for entry in dir_entries {
        let Ok(entry) = entry else { result.ok = false; continue };
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if !valid_id(&id) { continue }
        let dir = entry.path();
        if !matches!(owned_directory(Path::new(&paths.user_data_root), &dir), Ok(true)) {
            result.ok = false;
            continue;
        }
        match scan_stored_turns(&dir, false) {
            // Retain empty archives in History as well. They can result from
            // sessions with no recognized speech or from interrupted storage.
            // Hiding them would prevent the user's explicit Delete action.
            Ok(scan) => {
                // A finished marker alone is insufficient: after a crash or
                // accidental deletion, compare its expected count with the
                // actual surviving entry filenames. Old unversioned markers
                // fail closed as unverified, never silently upgraded.
                let count_matches = matches!(
                    finished_receipt_count(&dir),
                    Ok(Some(expected)) if expected == scan.count
                );
                let storage_warning = dir.join("storage_warning").exists()
                    || scan.has_unpublished_files
                    || !count_matches
                    || active.as_ref().is_some_and(|(current, issues)| current == &id && *issues > 0);
                let complete = count_matches && !storage_warning;
                result.sessions.push(SavedMeetingSession {
                    session_id: id, entry_count: scan.count, complete, storage_warning,
                });
            }
            Err(_) => result.ok = false,
        }
    }
    result.sessions.sort_by(|a,b| b.session_id.cmp(&a.session_id));
    if !result.ok {
        result.message = "Some saved sessions could not be inspected.".to_string();
    }
    result
}

pub(super) struct SavedExportInventory {
    pub(super) paths: Vec<PathBuf>,
    pub(super) incomplete: bool,
}

pub(super) fn saved_export_inventory(id: &str) -> Result<SavedExportInventory, String> {
    let dir = session_dir(id)?;
    if !dir.is_dir() {
        return Err("Saved Meeting transcript was not found.".to_string());
    }
    // One authoritative directory enumeration supplies count, status and
    // paths for this export. Export and Delete share the saved-session lock;
    // the full writer must already be stopped.
    let scan = scan_stored_turns(&dir, true)
        .map_err(|_| "Cannot inspect saved transcript entries.".to_string())?;
    let finalized = matches!(
        finished_receipt_count(&dir),
        Ok(Some(expected)) if expected == scan.count
    );
    let incomplete = dir.join("storage_warning").exists()
        || scan.has_unpublished_files || !finalized || active_write_errors(id)? > 0;
    Ok(SavedExportInventory { paths: scan.paths, incomplete })
}

fn read_validated_turn(path: &Path, session_id: &str) -> Result<MeetingCommittedTurn, String> {
    // Reuse one strict reader for both Preview and Export. Streaming JSON
    // decoding avoids an additional allocation for the entire encoded file.
    if !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && !linked(&meta)) {
        return Err("Saved transcript entry ownership is unverified.".into());
    }
    let file = File::open(path)
        .map_err(|_| "A saved transcript entry could not be read.".to_string())?;
    let turn: MeetingCommittedTurn = serde_json::from_reader(BufReader::new(file))
        .map_err(|_| "A saved transcript entry is damaged or incomplete.".to_string())?;
    let file_sequence = path.file_name().and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("turn_"))
        .and_then(|name| name.strip_suffix(".json"))
        .and_then(|number| number.parse::<u64>().ok());
    if file_sequence != Some(turn.sequence) || turn.sequence == 0
        || turn.session_id != session_id
        || !matches!(turn.lane.as_str(), "you" | "incoming")
        || !matches!(turn.source_language.as_str(), "id" | "en")
        || !matches!(turn.target_language.as_str(), "id" | "en")
        || turn.source_language == turn.target_language
        // Match the canonical committed-turn constructor. A saved incoming
        // caption cannot carry outbound generation/playback ownership, and
        // a saved outbound turn must retain all three ownership fields.
        || (turn.lane == "you" &&
            (turn.generation.is_none() || turn.delivery_state.is_none() || turn.outbound_timing.is_none()))
        || (turn.lane == "incoming" &&
            (turn.generation.is_some() || turn.delivery_state.is_some() || turn.outbound_timing.is_some()))
        || turn.source_text.trim().is_empty()
        || !matches!(turn.translation_state.as_str(), "pending" | "translated" | "failed")
        || (turn.translation_state == "translated" && turn.translated_text.trim().is_empty())
    {
        return Err("Saved transcript entry content or identity is invalid.".to_string());
    }
    Ok(turn)
}

pub(super) fn stream_saved_turns(
    id: &str,
    paths: &[PathBuf],
    mut accept: impl FnMut(&MeetingCommittedTurn) -> Result<(), String>,
) -> Result<usize, String> {
    let count = paths.len();
    for path in paths {
        let mut turn = read_validated_turn(&path, id)?;
        super::committed_turns::normalize_ended_turn(&mut turn);
        accept(&turn)?;
    }
    Ok(count)
}

pub(super) fn session_warning(id: &str) -> Result<bool, String> {
    let dir = session_dir(id)?;
    if !dir.is_dir() { return Err("Saved Meeting transcript was not found.".to_string()) }
    let scan = scan_stored_turns(&dir, false)
        .map_err(|_| "Could not verify saved Meeting entry count.".to_string())?;
    let finalized = matches!(finished_receipt_count(&dir), Ok(Some(expected)) if expected == scan.count);
    Ok(dir.join("storage_warning").exists()
        || scan.has_unpublished_files
        || !finalized
        || active_write_errors(id)? > 0)
}

fn admitted_preview_bytes(current: u64, next: u64, limit: u64) -> Option<u64> {
    current.checked_add(next).filter(|size| *size <= limit)
}

pub(super) fn read_saved_turns(
    id: &str, preview_limit: usize, max_encoded_bytes: u64,
) -> Result<Vec<MeetingCommittedTurn>, String> {
    let dir = session_dir(id)?;
    let mut paths = stored_turn_paths(&dir).map_err(|_| "Cannot read saved transcript entries.".to_string())?;
    let first = paths.len().saturating_sub(preview_limit.min(MAX_SAVED_PREVIEW));
    paths.drain(..first);
    // The session state does not change during a single bounded preview.
    // Resolve it once rather than taking the runtime state lock per entry.
    let active = latest_runtime_session_state().snapshot.as_ref().is_some_and(
        |session| session.owner_id == APPLICATION_MEETING_OWNER_ID && session.session_id == id
            && session.authority_active && session.phase == "live"
    );
    let mut turns = Vec::with_capacity(paths.len());
    let mut encoded_bytes = 0_u64;
    for path in paths {
        let file_bytes = fs::metadata(&path)
            .map_err(|_| "Cannot measure saved transcript preview entry.".to_string())?.len();
        encoded_bytes = admitted_preview_bytes(encoded_bytes, file_bytes, max_encoded_bytes)
            .ok_or_else(|| "Saved transcript preview is too large to display safely. Use Export HTML after Stop to include the available full transcript.".to_string())?;
        let mut turn = read_validated_turn(&path, id)?;
        if !active {
            super::committed_turns::normalize_ended_turn(&mut turn);
        }
        turns.push(turn);
    }
    Ok(turns)
}

pub fn saved_session_preview(session_id: String) -> MeetingCommittedTurnsSnapshot {
    // A saved read must not race explicit Delete. This disk-only owner is not
    // shared with the live Meeting audio, ASR, translation or writer queue.
    let _operation = match saved_session_operation_guard() {
        Ok(guard) => guard,
        Err(error) => return MeetingCommittedTurnsSnapshot {
            ok: false, has_session: false, session_id: Some(session_id),
            turns: Vec::new(), dropped_turn_count: 0, archive_write_errors: 0, truncated: false,
            blocker: "transcript_archive:read_lock_failed".to_string(), note: error,
            runtime_claim: "saved_transcript_disk_read_not_verified".to_string(),
        },
    };
    match read_saved_turns(&session_id, MAX_SAVED_PREVIEW, MAX_SAVED_READ_BYTES) {
        Ok(turns) => MeetingCommittedTurnsSnapshot {
            ok: true, has_session: false, session_id: Some(session_id),
            turns, dropped_turn_count: 0, archive_write_errors: 0, truncated: false,
            blocker: String::new(),
            note: "Preview shows at most 240 recent saved entries. Export uses all archived entries.".to_string(),
            runtime_claim: "saved_transcript_disk_preview_source_not_windows_verified".to_string(),
        },
        Err(error) => MeetingCommittedTurnsSnapshot {
            ok: false, has_session: false, session_id: Some(session_id),
            turns: Vec::new(), dropped_turn_count: 0, archive_write_errors: 0, truncated: false,
            blocker: "transcript_archive:read_failed".to_string(), note: error,
            runtime_claim: "saved_transcript_disk_read_not_verified".to_string(),
        },
    }
}

// Data management extends the existing saved-session owner. The old channel
// Delete keeps its transcript-only semantics. No generic path deletion.
use crate::commands::storage_inventory::{linked, owned_directory, ManagedStorageItem, ManagedStoragePage};
const MANAGE_PAGE_SIZE: usize = 50;
const MANAGE_MAX_GROUPS: usize = 12_000;
const MANAGE_MAX_ENTRIES: usize = 250_000;

struct ManagedMeetingRoots {
    base: PathBuf,
    sessions: PathBuf,
    exports: PathBuf,
}

impl ManagedMeetingRoots {
    fn discover() -> Result<Self, String> {
        let paths = ProjectPaths::discover();
        if !paths.packaged_context_initialized && !paths.development_root_verified {
            return Err("Local storage root could not be verified.".into());
        }
        let base = PathBuf::from(paths.user_data_root);
        let transcripts = PathBuf::from(paths.user_saved_dir).join("Transcripts");
        let sessions = transcripts.join("Sessions");
        let exports = transcripts.join("Exports");
        owned_directory(&base, &sessions)?;
        owned_directory(&base, &exports)?;
        Ok(Self { base, sessions, exports })
    }
}

struct ManagedPart {
    dir: PathBuf,
    exists: bool,
    bytes: u64,
    files: Vec<PathBuf>,
}

fn managed_turn_name(name: &str) -> bool {
    name.strip_prefix("turn_").and_then(|value| value.strip_suffix(".json"))
        .is_some_and(|sequence| sequence.len() == 20 && sequence.bytes().all(|b| b.is_ascii_digit()))
}

fn inspect_managed_part(base: &Path, dir: PathBuf, transcript: bool, collect: bool, remaining: &mut usize)
    -> Result<ManagedPart, String>
{
    let exists = owned_directory(base, &dir)?;
    let mut part = ManagedPart { dir, exists, bytes: 0, files: vec![] };
    if !exists { return Ok(part); }
    let mut turn_count = 0usize;
    let mut finished = false;
    for entry in fs::read_dir(&part.dir).map_err(|_| "Meeting data could not be inspected.")? {
        *remaining = remaining.checked_sub(1).ok_or("Meeting data inspection limit reached.")?;
        let entry = entry.map_err(|_| "Meeting data entry could not be inspected.")?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("Meeting data contains an unrecognized filename.")?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|_| "Meeting data file could not be verified.")?;
        if linked(&meta) || !meta.is_file() {
            return Err("Meeting data contains a linked or unsupported entry.".into());
        }
        if transcript {
            if name == "finished" && meta.len() <= 1024 { finished = true; }
            else if managed_turn_name(name) { turn_count += 1; }
            else { return Err("Meeting transcript has unfinished or unrecognized files.".into()); }
        } else if !super::transcript_export::is_owned_final_html(name) {
            return Err("Meeting exports contain unfinished or unrecognized files.".into());
        }
        part.bytes = part.bytes.checked_add(meta.len()).ok_or("Meeting size could not be measured.")?;
        if collect { part.files.push(path); }
    }
    if transcript && (!finished || !matches!(finished_receipt_count(&part.dir), Ok(Some(expected)) if expected == turn_count)) {
        return Err("Meeting transcript completion could not be verified.".into());
    }
    // Retain the completion receipt until all recognized transcript entries
    // are removed, so interrupted deletion remains visible as incomplete.
    if transcript && collect {
        part.files.sort_by_key(|path| path.file_name().and_then(|name| name.to_str()) == Some("finished"));
    }
    Ok(part)
}

fn inspect_managed_group(roots: &ManagedMeetingRoots, id: &str, collect: bool, remaining: &mut usize)
    -> Result<(ManagedPart, ManagedPart), String>
{
    if !valid_id(id) { return Err("Invalid Meeting identity.".into()); }
    let runtime = latest_runtime_session_state();
    if runtime.snapshot.as_ref().is_some_and(|session| session.session_id == id) {
        return Err("Active Meeting · Protected".into());
    }
    if runtime.snapshot.is_none() && !runtime_confirmed_idle(&runtime) {
        return Err("Meeting runtime state could not be verified.".into());
    }
    ensure_saved_session_writer_finished(id)?;
    let session = inspect_managed_part(&roots.base, roots.sessions.join(id), true, collect, remaining)?;
    let exports = inspect_managed_part(&roots.base, roots.exports.join(id), false, collect, remaining)?;
    if !session.exists && !exports.exists {
        return Err("Meeting data is no longer available.".into());
    }
    Ok((session, exports))
}

pub fn list_managed_meetings(after: Option<String>) -> Result<ManagedStoragePage, String> {
    if after.as_deref().is_some_and(|id| !valid_id(id)) {
        return Err("Invalid Meeting storage cursor.".into());
    }
    let _operation = saved_session_operation_guard()?;
    let roots = ManagedMeetingRoots::discover()?;
    let labels = super::meeting_catalog::storage_labels(&roots.base)?;
    let mut ids = std::collections::BTreeSet::new();
    let mut visited = 0usize;
    let mut attention = false;
    for root in [&roots.sessions, &roots.exports] {
        if !owned_directory(&roots.base, root)? { continue; }
        for entry in fs::read_dir(root).map_err(|_| "Meeting folders could not be listed.")? {
            visited += 1;
            if visited > MANAGE_MAX_GROUPS * 2 { return Err("Meeting folder limit reached.".into()); }
            let entry = entry.map_err(|_| "Meeting folder could not be listed.")?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) { attention = true; continue; }
            ids.insert(id);
            if ids.len() > MANAGE_MAX_GROUPS { return Err("Meeting storage group limit reached.".into()); }
        }
    }
    let page: Vec<_> = ids.into_iter().rev()
        .filter(|id| after.as_deref().is_none_or(|cursor| id.as_str() < cursor))
        .take(MANAGE_PAGE_SIZE + 1).collect();
    let has_more = page.len() > MANAGE_PAGE_SIZE;
    let mut remaining = MANAGE_MAX_ENTRIES;
    let items: Vec<_> = page.into_iter().take(MANAGE_PAGE_SIZE).map(|id| {
        let (bytes, protected_reason) = match inspect_managed_group(&roots, &id, false, &mut remaining) {
            Ok((session, exports)) => match session.bytes.checked_add(exports.bytes) {
                Some(bytes) => (Some(bytes), None),
                None => (None, Some("Meeting size could not be measured.".into())),
            },
            Err(message) => (None, Some(message)),
        };
        ManagedStorageItem {
            name: labels.get(&id).cloned().unwrap_or_else(|| super::meeting_catalog::default_title(&id)),
            created_unix_ms: id.split('_').nth(1).and_then(|value| value.parse().ok()),
            id, bytes, protected_reason,
        }
    }).collect();
    Ok(ManagedStoragePage { ok: true, next_cursor: if has_more { items.last().map(|item| item.id.clone()) } else { None },
        items, message: if attention { "Unrecognized entries are retained and not listed.".into() } else { String::new() } })
}

fn remove_managed_part(base: &Path, part: ManagedPart) -> Result<(), String> {
    if !part.exists { return Ok(()); }
    // Remove only previously inspected regular files and the empty directory.
    // No recursive delete of unknown files, and never follow linked paths.
    for path in part.files {
        if !owned_directory(base, &part.dir)? {
            return Err("Meeting folder changed during deletion.".into());
        }
        let meta = fs::symlink_metadata(&path).map_err(|_| "Meeting file changed during deletion.")?;
        if !meta.is_file() || linked(&meta) {
            return Err("Meeting file changed during deletion.".into());
        }
        fs::remove_file(path).map_err(|_| "Meeting file could not be removed.")?;
    }
    if !owned_directory(base, &part.dir)? { return Err("Meeting folder changed during deletion.".into()); }
    fs::remove_dir(part.dir).map_err(|_| "Meeting folder is not empty or could not be removed.")?;
    Ok(())
}

pub fn delete_managed_meeting(id: String) -> ArchiveActionResult {
    let outcome = (|| -> Result<(), String> {
        let _admission = crate::engine::runtime_state::admit_app_runtime_operation()
            .map_err(|_| "Finish the application update before deleting Meeting data.")?;
        let _operation = saved_session_operation_guard()?;
        let roots = ManagedMeetingRoots::discover()?;
        super::meeting_catalog::storage_labels(&roots.base)?;
        let mut remaining = MANAGE_MAX_ENTRIES;
        let (session, exports) = inspect_managed_group(&roots, &id, true, &mut remaining)?;
        // If export cleanup fails, retain the transcript. If removal is
        // interrupted, do not promise rollback; refresh the actual disk state.
        remove_managed_part(&roots.base, exports)
            .map_err(|message| format!("{message} Some export files may have been removed; the transcript was retained."))?;
        remove_managed_part(&roots.base, session)
            .map_err(|message| format!("{message} Deletion may be partial; check the remaining data."))?;
        super::committed_turns::forget_ended_saved_session(&id);
        super::meeting_catalog::forget_deleted_session(&id)
            .map_err(|_| "Meeting files were removed, but metadata cleanup could not be verified.".to_string())?;
        Ok(())
    })();
    match outcome {
        Ok(()) => ArchiveActionResult { ok: true, message: "Selected Meeting data was deleted. External copies were not changed.".into() },
        Err(message) => ArchiveActionResult { ok: false, message },
    }
}

pub fn delete_saved_session(session_id: String) -> ArchiveActionResult {
    // Export may be streaming this session's files. Wait until publication
    // finishes before allowing explicit deletion of the source archive.
    let _operation = match saved_session_operation_guard() {
        Ok(guard) => guard,
        Err(message) => return ArchiveActionResult { ok: false, message },
    };
    let dir = match session_dir(&session_id) {
        Ok(dir) => dir, Err(message) => return ArchiveActionResult { ok: false, message },
    };
    if latest_runtime_session_state().snapshot.as_ref().is_some_and(|session|
        session.owner_id == APPLICATION_MEETING_OWNER_ID && session.session_id == session_id
    ) {
        return ArchiveActionResult { ok: false, message: "Stop this Meeting before deleting its transcript.".to_string() };
    }
    // A poisoned writer mutex is unknown, not proof that the writer exited.
    // Reuse the fail-closed writer ownership gate required by HTML export.
    if ensure_saved_session_writer_finished(&session_id).is_err() {
        return ArchiveActionResult { ok: false, message: "Cannot confirm transcript storage is finished. Retry Stop before deleting.".to_string() };
    }
    let paths = ProjectPaths::discover();
    if (!paths.packaged_context_initialized && !paths.development_root_verified)
        || !matches!(owned_directory(Path::new(&paths.user_data_root), &dir), Ok(true)) {
        return ArchiveActionResult { ok: false, message: "Saved transcript folder ownership could not be verified.".to_string() };
    }
    match fs::remove_dir_all(dir) {
        Ok(()) => {
            super::committed_turns::forget_ended_saved_session(&session_id);
            match super::meeting_catalog::forget_deleted_session(&session_id) {
                Ok(()) => ArchiveActionResult { ok: true, message: "Saved Meeting deleted from this device.".to_string() },
                Err(_) => ArchiveActionResult {
                    ok: false, message: "Meeting transcript was deleted, but its library metadata cleanup could not be verified. Refresh the library.".to_string(),
                },
            }
        },
        Err(_) => ArchiveActionResult { ok: false, message: "Saved transcript could not be deleted.".to_string() },
    }
}

#[cfg(test)]
mod tests {
    use super::{turn_name, valid_id, reserve_queued_bytes, admitted_preview_bytes, finished_receipt_count,
        stored_turn_paths, scan_stored_turns, write_finished_receipt, MAX_QUEUED_ESTIMATED_BYTES};
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[test]
    fn live_writer_observation_never_waits_or_invents_zero_during_contention() {
        use super::{writer_error_count, ArchiveWriter, Record};
        use std::sync::{mpsc, Arc, Mutex};
        use std::sync::atomic::AtomicU64;

        let (sender, _receiver) = mpsc::sync_channel::<Record>(1);
        let store = Mutex::new(Some(ArchiveWriter {
            session_id: "meeting_fixture".into(),
            sender,
            thread: None,
            errors: Arc::new(AtomicU64::new(3)),
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            finish_reply: None,
            finish_acknowledged: false,
        }));
        let held = store.lock().unwrap();
        assert!(writer_error_count(&store, "meeting_fixture", true).is_err());
        assert!(writer_error_count(&store, "foreign", true).is_err());
        drop(held);
        assert_eq!(writer_error_count(&store, "meeting_fixture", true).unwrap(), 3);
        assert_eq!(writer_error_count(&store, "meeting_fixture", false).unwrap(), 3);
        assert_eq!(writer_error_count(&store, "foreign", true).unwrap(), 0);
    }

    #[test]
    fn saved_session_paths_accept_only_generated_meeting_identity() {
        assert!(valid_id("meeting_1760600000000_23"));
        assert!(!valid_id("../meeting_1"));
        assert!(!valid_id("meeting_../secret"));
        assert!(!valid_id("other_1760600000000_1"));
        assert_eq!(turn_name(22), "turn_00000000000000000022.json");
    }

    #[test]
    fn managed_meeting_group_checks_exact_files_and_receipt() {
        use super::{inspect_managed_part, remove_managed_part};
        let root = std::env::temp_dir().join(format!("translateit-managed-meeting-{}", std::process::id()));
        let session = root.join("Sessions").join("meeting_1");
        let exports = root.join("Exports").join("meeting_1");
        std::fs::create_dir_all(&session).unwrap();
        std::fs::create_dir_all(&exports).unwrap();
        std::fs::write(session.join(turn_name(1)), b"{}").unwrap();
        write_finished_receipt(&session).unwrap();
        std::fs::write(exports.join("Transcript_1_1.html"), b"html").unwrap();
        let mut budget = 100;
        let part = inspect_managed_part(&root, exports.clone(), false, true, &mut budget).unwrap();
        assert_eq!(part.bytes, 4);
        std::fs::write(exports.join("personal.html"), b"keep").unwrap();
        assert!(inspect_managed_part(&root, exports.clone(), false, false, &mut budget).is_err());
        assert!(remove_managed_part(&root, part).is_err());
        assert!(exports.join("personal.html").exists());
        assert!(inspect_managed_part(&root, session.clone(), true, false, &mut budget).is_ok());
        std::fs::write(session.join("turn_00000000000000000002.tmp"), b"unfinished").unwrap();
        assert!(inspect_managed_part(&root, session, true, false, &mut budget).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finished_receipt_rejects_missing_and_legacy_metadata() {
        let dir = std::env::temp_dir().join(format!(
            "ti-archive-receipt-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap().as_nanos(),
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(finished_receipt_count(&dir).unwrap().is_none());
        write_finished_receipt(&dir).unwrap();
        assert_eq!(finished_receipt_count(&dir).unwrap(), Some(0));
        // The receipt no longer matches after a file appears/disappears.
        std::fs::write(dir.join(turn_name(1)), b"{}").unwrap();
        assert_ne!(finished_receipt_count(&dir).unwrap().unwrap(), stored_turn_paths(&dir).unwrap().len());
        std::fs::write(dir.join("turn_00000000000000000002.tmp"), b"partial").unwrap();
        assert!(scan_stored_turns(&dir, false).unwrap().has_unpublished_files);
        assert!(write_finished_receipt(&dir).is_err(), "staged entry must block successful finalization");
        std::fs::write(dir.join("finished"), b"legacy opaque marker").unwrap();
        assert!(finished_receipt_count(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn count_only_scan_matches_ordered_inventory_without_collecting_paths() {
        let dir = std::env::temp_dir().join(format!(
            "ti-archive-count-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap().as_nanos(),
        ));
        std::fs::create_dir(&dir).unwrap();
        let empty = scan_stored_turns(&dir, false).unwrap();
        assert_eq!(empty.count, 0);
        assert!(empty.paths.is_empty());
        assert!(!empty.has_unpublished_files);

        std::fs::write(dir.join(turn_name(9)), b"{}").unwrap();
        std::fs::write(dir.join(turn_name(2)), b"{}").unwrap();
        std::fs::write(dir.join("unrelated.txt"), b"ignored").unwrap();
        std::fs::create_dir(dir.join(turn_name(3))).unwrap();
        std::fs::write(dir.join("turn_00000000000000000004.tmp"), b"partial").unwrap();

        let counts = scan_stored_turns(&dir, false).unwrap();
        let inventory = scan_stored_turns(&dir, true).unwrap();
        assert_eq!(counts.count, 2);
        assert_eq!(counts.count, inventory.paths.len());
        assert_eq!(counts.count, inventory.count);
        assert_eq!(counts.has_unpublished_files, inventory.has_unpublished_files);
        assert!(counts.has_unpublished_files);
        assert!(counts.paths.is_empty(), "count-only callers never collect paths");
        assert_eq!(inventory.paths, vec![dir.join(turn_name(2)), dir.join(turn_name(9))]);
        assert!(write_finished_receipt(&dir).is_err());

        std::fs::remove_dir(dir.join(turn_name(3))).unwrap();
        std::fs::remove_file(dir.join("turn_00000000000000000004.tmp")).unwrap();
        write_finished_receipt(&dir).unwrap();
        assert_eq!(finished_receipt_count(&dir).unwrap(), Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_saved_entry_never_silently_enters_preview_or_html_export() {
        let session = "meeting_1760600000000_9876";
        let dir = std::env::temp_dir().join(format!(
            "ti-archive-entry-validation-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap().as_nanos(),
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(turn_name(1));
        let mut value = serde_json::json!({
            "session_id": session,
            "sequence": 1,
            "generation": null,
            "utterance_id": 1,
            "lane": "incoming",
            "source_language": "en",
            "target_language": "id",
            "source_text": "Document revision",
            "translated_text": "Revisi dokumen",
            "translation_state": "translated",
            "delivery_state": null,
            "outbound_timing": null,
            "created_unix_ms": 1760600000000_u128,
            "updated_unix_ms": 1760600000001_u128,
        });
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(super::read_validated_turn(&path, session).unwrap().sequence, 1);

        // A valid serialized JSON turn must still obey the owner/lane
        // invariants that were checked before the turn was first committed.
        value["generation"] = serde_json::json!(7);
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "incoming archive cannot claim an outbound generation");
        value["generation"] = serde_json::Value::Null;
        value["delivery_state"] = serde_json::json!("output_complete");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "incoming archive cannot claim an outbound delivery");
        value["delivery_state"] = serde_json::Value::Null;
        value["lane"] = serde_json::json!("you");
        value["generation"] = serde_json::json!(7);
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "outbound archive requires both delivery state and timing");
        value["lane"] = serde_json::json!("incoming");
        value["generation"] = serde_json::Value::Null;

        value["sequence"] = serde_json::json!(2);
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "filename/entry sequence mismatch must not be accepted");
        value["sequence"] = serde_json::json!(1);
        value["target_language"] = serde_json::json!("unknown");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "invalid language contract must be rejected");
        std::fs::write(&path, b"{bad json").unwrap();
        assert!(super::read_validated_turn(&path, session).is_err(),
            "truncated or damaged JSON must fail closed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn orphan_writer_recovery_requires_verified_idle_runtime() {
        use super::runtime_confirmed_idle;
        use crate::engine::runtime_state::RuntimeSessionStateReport;
        let mut report = RuntimeSessionStateReport {
            has_active_session: false,
            snapshot: None,
            active_age_ms: None,
            ready_for_stop: false,
            blocker: "runtime_session:no_active_session".to_string(),
            note: String::new(),
        };
        assert!(runtime_confirmed_idle(&report));
        report.has_active_session = true;
        assert!(!runtime_confirmed_idle(&report));
        report.has_active_session = false;
        report.blocker = "runtime_session:state_lock_failed".to_string();
        assert!(!runtime_confirmed_idle(&report));
    }

    #[test]
    fn disconnected_finish_requires_thread_exit_before_releasing_owner() {
        use super::{acknowledge_disconnected_writer_exit, ArchiveWriter, Record};
        use std::sync::{mpsc, Arc};
        use std::sync::atomic::AtomicU64;
        use std::thread;
        use std::time::{Duration, Instant};

        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let thread = thread::spawn(move || {
            started_tx.send(()).unwrap();
            release_rx.recv().unwrap();
        });
        started_rx.recv().unwrap();
        let (sender, receiver) = mpsc::sync_channel::<Record>(1);
        drop(receiver);
        let mut writer = ArchiveWriter {
            session_id: "meeting_disconnected_test".to_string(),
            sender,
            thread: Some(thread),
            errors: Arc::new(AtomicU64::new(0)),
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            finish_reply: None,
            finish_acknowledged: false,
        };
        let (finish_tx, _) = mpsc::channel();
        assert!(matches!(
            writer.sender.try_send(Record::Finish(finish_tx)),
            Err(mpsc::TrySendError::Disconnected(_))
        ));
        assert!(!acknowledge_disconnected_writer_exit(&mut writer),
            "disconnected receiver does not prove the worker thread stopped");
        assert!(!writer.finish_acknowledged);
        assert!(writer.thread.is_some(), "retain the owned JoinHandle");

        release_tx.send(()).unwrap();
        let started = Instant::now();
        while !writer.thread.as_ref().unwrap().is_finished()
            && started.elapsed() < Duration::from_secs(2) {
            thread::yield_now();
        }
        assert!(acknowledge_disconnected_writer_exit(&mut writer),
            "a disconnected channel with an exited thread is recoverable");
        assert!(writer.finish_acknowledged);
        assert!(writer.finish_reply.is_none());
        assert_eq!(writer.errors.load(Ordering::Acquire), 1);
        assert!(writer.thread.take().unwrap().join().is_ok());
    }

    #[test]
    fn preview_encoded_byte_budget_rejects_oversized_and_overflow_entries() {
        assert_eq!(admitted_preview_bytes(0, 1024, 1024), Some(1024));
        assert_eq!(admitted_preview_bytes(512, 512, 1024), Some(1024));
        assert_eq!(admitted_preview_bytes(513, 512, 1024), None);
        assert_eq!(admitted_preview_bytes(u64::MAX, 1, u64::MAX), None);
        assert_eq!(admitted_preview_bytes(0, u64::MAX, 1024), None);
    }

    #[test]
    fn failed_finish_marker_remains_in_final_writer_error_count() {
        use super::{run_writer, Record};
        use std::sync::{mpsc, Arc};
        use std::sync::atomic::AtomicU64;
        let dir = std::env::temp_dir().join(format!(
            "ti-finish-marker-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        ));
        std::fs::create_dir_all(dir.join("finished")).unwrap();
        let errors = Arc::new(AtomicU64::new(0));
        let (sender, receiver) = mpsc::sync_channel(1);
        let (reply, receipt) = mpsc::channel();
        sender.send(Record::Finish(reply)).unwrap();
        run_writer(dir.clone(), dir.clone(), receiver, Arc::clone(&errors), Arc::new(AtomicUsize::new(0)));
        assert!(!receipt.recv().unwrap());
        assert_eq!(errors.load(Ordering::Acquire), 1);
        assert!(dir.join("storage_warning").is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn archive_stage_refuses_existing_staging_file_without_truncation() {
        let dir = std::env::temp_dir().join(format!(
            "ti-stage-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let stage = dir.join("turn.tmp");
        let destination = dir.join("turn.json");
        std::fs::write(&stage, b"retained staging").unwrap();
        assert!(super::create_archive_stage(&stage, &destination).is_err());
        assert_eq!(std::fs::read(&stage).unwrap(), b"retained staging");
        std::fs::remove_file(&stage).unwrap();
        std::fs::create_dir(&destination).unwrap();
        assert!(super::create_archive_stage(&stage, &destination).is_err());
        assert!(!stage.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn queued_record_byte_budget_is_bounded_and_released() {
        let pending = AtomicUsize::new(MAX_QUEUED_ESTIMATED_BYTES - 32);
        assert!(reserve_queued_bytes(&pending, 32));
        assert_eq!(pending.load(Ordering::Relaxed), MAX_QUEUED_ESTIMATED_BYTES);
        assert!(!reserve_queued_bytes(&pending, 1));
        assert!(!reserve_queued_bytes(&pending, usize::MAX));
        pending.fetch_sub(32, Ordering::AcqRel);
        assert!(reserve_queued_bytes(&pending, 32));
    }
}
