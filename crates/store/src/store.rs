//! Households in the data root: load, save, history and trash (docs/07 §8).
//!
//! ```text
//! <root>/households/<id>.yaml   (+ <id>.yaml.bak, and <id>.lock while a write runs)
//! <root>/.history/<id>/<milliseconds since the Unix epoch>.yaml   the last 20 pre-edit snapshots
//! <root>/.trash/<id>-<milliseconds>.yaml
//! ```
//!
//! Every path is built from the root, a fixed folder name and a checked id, so no id reaches outside the root.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use craft::atomic::atomic_write;
use retirecraft_core::Issue;
use retirecraft_core::model::household::Household;

use crate::error::StoreError;
use crate::format::{self, CURRENT_SCHEMA_VERSION, FileHash, MAX_FILE_BYTES};
use crate::lock::{Lock, now_millis};
use crate::root::{self, SyncService};

/// How many pre-edit snapshots `.history/<id>/` keeps.
pub const HISTORY_KEPT: usize = 20;

/// A household as read, with what a later save needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The household, at the current schema version.
    pub household: Household,
    /// The hash of the file as read: pass it to the save, which refuses if the file has changed since (R8).
    pub hash: FileHash,
    /// The version the file had, when it was older and was migrated in memory. The file is not rewritten until a save.
    pub migrated_from: Option<u32>,
}

/// What a save did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The hash of the file now on disk: the base for the next save.
    pub hash: FileHash,
    /// Whether anything was written. Saving the bytes that are already there writes nothing and keeps no snapshot.
    pub written: bool,
    /// Whether a stale lock was taken over, for the caller to log (without names or amounts, R16).
    pub took_over_stale_lock: bool,
}

/// The household files under one data root.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// A store over `root`. Nothing is created until the first write.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Store { root: root.into() }
    }

    /// A store over the data root [`root::locate`] finds.
    pub fn locate(cli_override: Option<&Path>) -> Result<Self, StoreError> {
        root::locate(cli_override).map(Store::new)
    }

    /// The data root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The sync service the data root sits in, if any. Reported, never acted on (§8.1).
    pub fn sync_service(&self) -> Option<SyncService> {
        root::sync_service(&self.root)
    }

    /// The path of a household's file, for an id that passes [`check_id`].
    pub fn household_path(&self, id: &str) -> Result<PathBuf, StoreError> {
        check_id(id)?;
        Ok(self.households_dir().join(format!("{id}.yaml")))
    }

    /// The ids of the households in the data root, in order. A folder that does not exist yet holds none.
    pub fn list(&self) -> Result<Vec<String>, StoreError> {
        let dir = self.households_dir();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StoreError::io(dir, e)),
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let id = name.strip_suffix(".yaml")?;
                check_id(id).ok()?;
                Some(id.to_owned())
            })
            .collect();
        ids.sort();
        Ok(ids)
    }

    /// Reads a household. An older file is migrated in memory; a newer one is refused.
    pub fn load(&self, id: &str) -> Result<Loaded, StoreError> {
        let path = self.household_path(id)?;
        let bytes =
            read_capped(&path)?.ok_or_else(|| StoreError::NotFound { id: id.to_owned(), path: path.clone() })?;
        let text = std::str::from_utf8(&bytes).map_err(|e| StoreError::Parse {
            path: path.clone(),
            yaml_path: ".".to_owned(),
            line: None,
            column: None,
            message: format!("the file is not UTF-8 text: {e}"),
        })?;
        let decoded = format::decode(text, &path)?;
        Ok(Loaded { household: decoded.household, hash: FileHash::of(&bytes), migrated_from: decoded.migrated_from })
    }

    /// [`Store::save_checked`] with no checks.
    pub fn save(&self, household: &Household, base: Option<&FileHash>) -> Result<Saved, StoreError> {
        self.save_checked(household, base, &|_| Vec::new())
    }

    /// Writes a household. `base` is the hash of the file as this session loaded it, or `None` for a household that is
    /// new. The write is refused with `changed_on_disk` when the file is not what `base` says (R8), and when the file
    /// on disk is from a newer schema (R7). `check` is the validation the caller injects (the pack's, through `ops`);
    /// any issue it returns refuses the write.
    ///
    /// Under a lock, the old file goes to `.history/<id>/` and to `.bak`, then the new text is written atomically. The
    /// text is the same for the same household, so saving twice leaves the same bytes and the second save writes
    /// nothing.
    pub fn save_checked(
        &self,
        household: &Household,
        base: Option<&FileHash>,
        check: &dyn Fn(&Household) -> Vec<Issue>,
    ) -> Result<Saved, StoreError> {
        let path = self.household_path(&household.id)?;
        if household.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(StoreError::WrongSchemaVersion {
                found: household.schema_version,
                expected: CURRENT_SCHEMA_VERSION,
            });
        }
        let issues = check(household);
        if !issues.is_empty() {
            return Err(StoreError::Invalid(issues));
        }
        let text = format::encode(household)?;
        let new_hash = FileHash::of(text.as_bytes());

        let households = self.households_dir();
        fs::create_dir_all(&households).map_err(|e| StoreError::io(&households, e))?;
        let lock = Lock::acquire(&households.join(format!("{}.lock", household.id)))?;
        let took_over_stale_lock = lock.took_over_stale;

        let on_disk = read_capped(&path)?;
        match (&on_disk, base) {
            (None, None) => {}
            (Some(bytes), Some(base)) if FileHash::of(bytes) == *base => {}
            _ => return Err(StoreError::ChangedOnDisk { path }),
        }
        if let Some(bytes) = &on_disk {
            // A newer file is never rewritten, even by a session that loaded it before it was upgraded.
            refuse_newer(bytes, &path)?;
            if bytes.as_slice() == text.as_bytes() {
                return Ok(Saved { hash: new_hash, written: false, took_over_stale_lock });
            }
            self.snapshot(&household.id, bytes)?;
            let backup = path.with_extension("yaml.bak");
            atomic_write(&backup, bytes).map_err(|e| StoreError::io(backup, e))?;
        }
        atomic_write(&path, text.as_bytes()).map_err(|e| StoreError::io(&path, e))?;
        Ok(Saved { hash: new_hash, written: true, took_over_stale_lock })
    }

    /// Moves a household to `.trash/`, with the same change detection as a save. Its history stays.
    pub fn trash(&self, id: &str, base: &FileHash) -> Result<PathBuf, StoreError> {
        let path = self.household_path(id)?;
        let households = self.households_dir();
        let _lock = Lock::acquire(&households.join(format!("{id}.lock")))?;
        let bytes =
            read_capped(&path)?.ok_or_else(|| StoreError::NotFound { id: id.to_owned(), path: path.clone() })?;
        if FileHash::of(&bytes) != *base {
            return Err(StoreError::ChangedOnDisk { path });
        }
        let trash = self.root.join(".trash");
        fs::create_dir_all(&trash).map_err(|e| StoreError::io(&trash, e))?;
        let target = trash.join(format!("{id}-{}.yaml", now_millis()));
        fs::rename(&path, &target).map_err(|e| StoreError::io(&path, e))?;
        let backup = path.with_extension("yaml.bak");
        if backup.exists() {
            let _ = fs::rename(&backup, target.with_extension("yaml.bak"));
        }
        Ok(target)
    }

    /// The snapshots of a household, oldest first.
    pub fn history(&self, id: &str) -> Result<Vec<PathBuf>, StoreError> {
        check_id(id)?;
        let dir = self.history_dir(id);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StoreError::io(dir, e)),
        };
        let mut files: Vec<PathBuf> =
            entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "yaml")).collect();
        files.sort();
        Ok(files)
    }

    /// Keeps `bytes` as the newest snapshot, and drops the oldest beyond [`HISTORY_KEPT`].
    fn snapshot(&self, id: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let dir = self.history_dir(id);
        fs::create_dir_all(&dir).map_err(|e| StoreError::io(&dir, e))?;
        // A name that sorts by time, and is never one already taken.
        let mut stamp = now_millis();
        let mut name = dir.join(format!("{stamp:020}.yaml"));
        while name.exists() {
            stamp += 1;
            name = dir.join(format!("{stamp:020}.yaml"));
        }
        atomic_write(&name, bytes).map_err(|e| StoreError::io(&name, e))?;
        let files = self.history(id)?;
        let surplus = files.len().saturating_sub(HISTORY_KEPT);
        for old in files.iter().take(surplus) {
            fs::remove_file(old).map_err(|e| StoreError::io(old, e))?;
        }
        Ok(())
    }

    fn households_dir(&self) -> PathBuf {
        self.root.join("households")
    }

    fn history_dir(&self, id: &str) -> PathBuf {
        self.root.join(".history").join(id)
    }
}

/// Whether `id` can be a household's file name: 1 to 64 ASCII letters, digits, `-` or `_`, starting with a letter or
/// digit. That rules out separators, dots, drive letters and the reserved device names (`CON` and the like contain no
/// character that makes them safe, so they are refused by name too).
pub fn check_id(id: &str) -> Result<(), StoreError> {
    let mut chars = id.chars();
    let ok_first = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let ok_rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let device = ["con", "prn", "aux", "nul"].contains(&id.to_ascii_lowercase().as_str())
        || id.len() == 4 && {
            let lower = id.to_ascii_lowercase();
            (lower.starts_with("com") || lower.starts_with("lpt")) && lower.ends_with(|c: char| c.is_ascii_digit())
        };
    if ok_first && ok_rest && id.len() <= 64 && !device { Ok(()) } else { Err(StoreError::BadId(id.to_owned())) }
}

/// Reads a regular file, at most [`MAX_FILE_BYTES`]; `None` if it does not exist. A link, a device or a folder is
/// refused, so a household file cannot be a way to another file.
fn read_capped(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(StoreError::io(path, e)),
    };
    if !meta.is_file() {
        return Err(StoreError::NotRegular { path: path.to_path_buf() });
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: path.to_path_buf(), limit: MAX_FILE_BYTES });
    }
    let file = File::open(path).map_err(|e| StoreError::io(path, e))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| StoreError::io(path, e))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: path.to_path_buf(), limit: MAX_FILE_BYTES });
    }
    Ok(Some(bytes))
}

/// Refuses a file whose schema version is newer than this build's. A file that does not read at all is not refused
/// here: it has no version to be newer than, and the hash check has already shown it is the one the session loaded.
fn refuse_newer(bytes: &[u8], path: &Path) -> Result<(), StoreError> {
    let Ok(text) = std::str::from_utf8(bytes) else { return Ok(()) };
    match format::decode(text, path) {
        Err(e @ StoreError::NewerSchema { .. }) => Err(e),
        _ => Ok(()),
    }
}
