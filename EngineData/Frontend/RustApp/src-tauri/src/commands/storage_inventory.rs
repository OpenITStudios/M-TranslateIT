//! Read-only inventory and explicit open-folder action for owned TranslateIT data. No deletion or mutation.
use std::fs;
use std::path::{Path, PathBuf};
use serde::Serialize;
use crate::engine::paths::ProjectPaths;

#[derive(Debug, Serialize)]
pub struct StorageCategory {
    pub name: &'static str,
    pub bytes: Option<u64>,
    pub files: u64,
    pub directories: u64,
    pub complete: bool,
    pub note: String,
}

#[derive(Debug, Serialize)]
pub struct StorageInventory {
    pub ok: bool,
    pub categories: Vec<StorageCategory>,
    pub message: String,
}

const MAX_VISITS: usize = 250_000;

pub(crate) fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 { return true; }
    }
    metadata.file_type().is_symlink()
}

fn unknown(name: &'static str, note: &str) -> StorageCategory {
    StorageCategory { name, bytes: None, files: 0, directories: 0, complete: false, note: note.into() }
}

fn measure(name: &'static str, root: &Path, excluded: &[&Path]) -> StorageCategory {
    let mut result = StorageCategory {
        name, bytes: Some(0), files: 0, directories: 0, complete: true, note: String::new(),
    };
    // Canonicalize the owned root once. A missing root is empty; an unreadable
    // root is unknown, not zero. Canonical checks also reject Windows junctions.
    // Do not silently trust a replaced root that points outside app-owned data.
    // In particular, canonicalizing a symlink root would otherwise bless its
    // external target as the new ownership boundary.
    match fs::symlink_metadata(root) {
        Ok(metadata) if linked(&metadata) => {
            result.complete = false;
            result.bytes = None;
            result.note = "Storage root is linked; ownership could not be verified.".into();
            return result;
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return result,
        Err(_) => {
            result.complete = false;
            result.bytes = None;
            result.note = "Storage root metadata could not be verified.".into();
            return result;
        }
    }
    let owned_root = match fs::canonicalize(root) {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return result,
        Err(_) => {
            result.complete = false;
            result.bytes = None;
            result.note = "Storage root could not be verified.".into();
            return result;
        }
    };
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    // If a directory changes while scanning, prefer an unknown total over a false zero.
    while let Some(path) = stack.pop() {
        // Exclude an entire owned subtree before opening or counting it.
        if excluded.iter().any(|excluded| path.as_path() == *excluded) { continue; }
        visited += 1;
        if visited > MAX_VISITS {
            result.complete = false;
            result.note = "Inventory limit reached; total is unknown.".into();
            break;
        }
        // symlink_metadata deliberately avoids following junctions/symlinks.
        let metadata = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) if path == root && err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                result.complete = false;
                result.note = "Some entries could not be inspected.".into();
                continue;
            }
        };
        // Reject reparse points/junctions escaping the owned root. Files may
        // disappear during a scan; that is an incomplete inventory.
        let inside_owned_root = fs::canonicalize(&path)
            .map(|canonical| canonical.starts_with(&owned_root))
            .unwrap_or(false);
        if !inside_owned_root {
            result.complete = false;
            result.note = "A path changed or escaped the storage root; total is unknown.".into();
            continue;
        }
        if linked(&metadata) {
            result.complete = false;
            result.note = "Linked entries were skipped; total is unknown.".into();
        } else if metadata.is_file() {
            result.files = result.files.saturating_add(1);
            result.bytes = result.bytes.and_then(|bytes| bytes.checked_add(metadata.len()));
            if result.bytes.is_none() {
                result.complete = false;
                result.note = "Storage size overflowed.".into();
            }
        } else if metadata.is_dir() {
            result.directories = result.directories.saturating_add(1);
            match fs::read_dir(&path) {
                Ok(entries) => for entry in entries {
                    match entry {
                        Ok(entry) => stack.push(entry.path()),
                        Err(_) => {
                            result.complete = false;
                            result.note = "Some directory entries could not be read.".into();
                        }
                    }
                },
                Err(_) => {
                    result.complete = false;
                    result.note = "Some directories could not be read.".into();
                }
            }
        } else {
            result.complete = false;
            result.note = "Unsupported filesystem entries were skipped.".into();
        }
    }
    if !result.complete { result.bytes = None; }
    result
}

// Inspect every component inside the established app data root before
// measuring a nested category. Never bless a linked parent as an owned root.
pub(crate) fn owned_directory(base: &Path, root: &Path) -> Result<bool, &'static str> {
    let relative = root.strip_prefix(base).map_err(|_| "Storage path is outside the app data root.")?;
    let mut path = base.to_path_buf();
    let check = |path: &Path| match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !linked(&meta) => Ok(true),
        Ok(_) => Err("Storage directory is linked or not a directory."),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err("Storage directory could not be verified."),
    };
    if !check(&path)? { return Ok(false); }
    for component in relative.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return Err("Invalid storage directory.");
        }
        path.push(component);
        if !check(&path)? { return Ok(false); }
    }
    Ok(true)
}

fn measure_owned(name: &'static str, base: &Path, root: &Path, excluded: &[&Path]) -> StorageCategory {
    match owned_directory(base, root) {
        Ok(true) => measure(name, root, excluded),
        Ok(false) => StorageCategory { name, bytes: Some(0), files: 0, directories: 0, complete: true, note: String::new() },
        Err(note) => unknown(name, note),
    }
}

fn combine(name: &'static str, a: StorageCategory, b: StorageCategory) -> StorageCategory {
    let bytes = a.bytes.zip(b.bytes).and_then(|(a, b)| a.checked_add(b));
    let complete = a.complete && b.complete && bytes.is_some();
    StorageCategory {
        name, bytes: if complete { bytes } else { None },
        files: a.files.saturating_add(b.files), directories: a.directories.saturating_add(b.directories),
        complete, note: if complete { String::new() } else { "Some storage could not be measured.".into() },
    }
}

fn inventory_at(base: &Path, saved: &Path, cache: &Path) -> StorageInventory {
    let meetings = saved.join("Transcripts");
    let voices = saved.join("VoiceLab");
    let selected = voices.join("MyVoice");
    let voice_workspace = cache.join("VoiceLab");
    let categories = vec![
        measure_owned("Meetings", base, &meetings, &[]),
        combine("Voice Models",
            measure_owned("Voice Models", base, &voices, &[selected.as_path()]),
            measure_owned("Voice Models", base, &voice_workspace, &[])),
        // The selected actor workspace can be a built-in selection.
        // Shipped assets and external copies are outside these measured roots.
        combine("Other Saved Data",
            measure_owned("Other Saved Data", base, saved, &[meetings.as_path(), voices.as_path()]),
            measure_owned("Other Saved Data", base, &selected, &[])),
    ];
    let ok = categories.iter().all(|category| category.complete);
    StorageInventory {
        ok, categories,
        message: if ok { "Measured local data only.".into() }
            else { "Storage inventory is incomplete. Unknown sizes are not reported as zero.".into() },
    }
}

#[tauri::command]
pub async fn get_storage_inventory() -> StorageInventory {
    tauri::async_runtime::spawn_blocking(storage_inventory_snapshot)
        .await.unwrap_or_else(|_| StorageInventory {
            ok: false, categories: vec![], message: "Local storage scan was interrupted.".into(),
        })
}

fn storage_inventory_snapshot() -> StorageInventory {
    let paths = ProjectPaths::discover();
    if !paths.packaged_context_initialized && !paths.development_root_verified {
        return StorageInventory { ok: false, categories: vec![], message: "Local storage root could not be verified.".into() };
    }
    inventory_at(Path::new(&paths.user_data_root), Path::new(&paths.user_saved_dir), Path::new(&paths.user_cache_dir))
}

// Read-only row contract shared by the Storage dialogs. Actual mutation
// remains in the owning archive or voice subsystem, never in the scanner.
#[derive(Debug, Serialize)]
pub struct ManagedStorageItem {
    pub id: String,
    pub name: String,
    pub bytes: Option<u64>,
    pub created_unix_ms: Option<u64>,
    pub protected_reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ManagedStoragePage {
    pub ok: bool,
    pub items: Vec<ManagedStorageItem>,
    pub next_cursor: Option<String>,
    pub message: String,
}

impl ManagedStoragePage {
    pub(crate) fn failure(message: String) -> Self {
        Self { ok: false, items: vec![], next_cursor: None, message }
    }
}

#[derive(Serialize)]
pub struct StorageFolderResult {
    pub ok: bool,
    pub message: String,
}

#[tauri::command]
pub fn open_storage_folder() -> StorageFolderResult {
    let paths = ProjectPaths::discover();
    let root = Path::new(&paths.user_data_root);
    let result = |ok, message: &str| StorageFolderResult { ok, message: message.into() };
    if (!paths.packaged_context_initialized && !paths.development_root_verified)
        || !root.is_absolute() || !matches!(owned_directory(root, root), Ok(true)) {
        return result(false, "Local storage folder is unavailable or could not be verified.");
    }
    #[cfg(windows)]
    {
        match std::process::Command::new("explorer.exe").arg(root).spawn() {
            Ok(_) => result(true, "Windows was asked to open the local storage folder."),
            Err(_) => result(false, "Windows could not open the local storage folder."),
        }
    }
    #[cfg(not(windows))]
    result(false, "Open Folder is available on Windows.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_root_is_empty() {
        let path = std::env::temp_dir().join(format!("translateit-missing-inventory-{}", std::process::id()));
        let result = measure("missing", &path, &[]);
        assert!(result.complete);
        assert_eq!(result.bytes, Some(0));
    }
    #[test]
    fn excluded_root_is_not_counted() {
        let path = std::env::temp_dir().join(format!("translateit-excluded-inventory-{}", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let result = measure("excluded", &path, &[path.as_path()]);
        assert!(result.complete);
        assert_eq!(result.bytes, Some(0));
        let _ = fs::remove_file(path);
    }
    #[test]
    fn excluded_subtree_is_not_counted() {
        let root = std::env::temp_dir().join(format!("translateit-inventory-subtree-{}", std::process::id()));
        let excluded = root.join("Sessions");
        fs::create_dir_all(&excluded).unwrap();
        fs::write(excluded.join("transcript.txt"), b"12345").unwrap();
        fs::write(root.join("other.txt"), b"abc").unwrap();
        let result = measure("other", &root, &[excluded.as_path()]);
        assert!(result.complete);
        assert_eq!(result.files, 1);
        assert_eq!(result.bytes, Some(3));
        let _ = fs::remove_dir_all(root);
    }
    #[cfg(unix)]
    #[test]
    fn linked_root_is_not_trusted() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("translateit-inventory-root-link-{}", std::process::id()));
        symlink(std::env::temp_dir(), &root).unwrap();
        let result = measure("linked-root", &root, &[]);
        assert!(!result.complete);
        assert_eq!(result.bytes, None);
        let _ = fs::remove_file(root);
    }
    #[cfg(unix)]
    #[test]
    fn external_symlink_is_not_followed() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("translateit-inventory-link-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        symlink(std::env::temp_dir(), root.join("outside")).unwrap();
        let result = measure("linked", &root, &[]);
        assert!(!result.complete);
        assert_eq!(result.bytes, None);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn inventory_partitions_owned_data_without_counting_cache_as_disposable() {
        let root = std::env::temp_dir().join(format!("translateit-inventory-partitions-{}", std::process::id()));
        let saved = root.join("SavedProject");
        let cache = root.join("CacheData");
        for (path, bytes) in [
            ("SavedProject/Transcripts/Sessions/meeting_a/turn.json", 3),
            ("SavedProject/Transcripts/Exports/meeting_a/Transcript_1.html", 5),
            ("SavedProject/VoiceLab/VoiceVersions/v/model", 7),
            ("SavedProject/VoiceLab/MyVoice/current", 11),
            ("SavedProject/settings.json", 13),
            ("CacheData/VoiceLab/Takes/take.wav", 17),
            ("CacheData/other-cache", 19),
        ] {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, vec![0_u8; bytes]).unwrap();
        }
        let report = inventory_at(&root, &saved, &cache);
        assert!(report.ok);
        assert_eq!(report.categories.iter().map(|c| (c.name, c.bytes)).collect::<Vec<_>>(),
            vec![("Meetings", Some(8)), ("Voice Models", Some(24)), ("Other Saved Data", Some(24))]);
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn nested_category_does_not_trust_a_linked_parent() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("translateit-inventory-parent-{}", std::process::id()));
        let outside = root.join("outside");
        fs::create_dir_all(outside.join("Transcripts")).unwrap();
        fs::write(outside.join("Transcripts").join("private"), b"outside").unwrap();
        symlink(&outside, root.join("SavedProject")).unwrap();
        let report = inventory_at(&root, &root.join("SavedProject"), &root.join("CacheData"));
        assert!(!report.ok);
        assert_eq!(report.categories[0].bytes, None);
        assert_eq!(report.categories[1].bytes, None);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn regular_file_is_counted() {
        let path = std::env::temp_dir().join(format!("translateit-inventory-file-{}", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let result = measure("file", &path, &[]);
        assert!(result.complete);
        assert_eq!(result.bytes, Some(3));
        let _ = fs::remove_file(path);
    }
}
