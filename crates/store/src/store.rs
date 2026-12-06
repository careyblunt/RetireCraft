//! Households in the data root: load, save, history and trash (docs/07 §8).
//!
//! ```text
//! <root>/households/<id>.yaml   (+ <id>.yaml.bak, and <id>.lock, held by a writer while it writes)
//! <root>/.history/<id>/<sequence>-<milliseconds>.yaml   the last 20 pre-edit snapshots
//! <root>/.trash/<id>-<milliseconds>.yaml
//! ```
//!
//! Every path is built from the root, a fixed folder name and a checked id, so no id reaches outside the root, and a
//! link where the store would write is refused (see `guard`).

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use craft::atomic::{atomic_write, sweep_temp_files};
use retirecraft_core::Issue;
use retirecraft_core::model::household::Household;

use crate::error::StoreError;
use crate::format::{self, CURRENT_SCHEMA_VERSION, FileHash, MAX_FILE_BYTES};
use crate::guard::{self, ensure_dir, plain_file_or_absent};
use crate::lock::{Lock, now_millis};
use crate::root::{self, SyncService};

/// How many pre-edit snapshots `.history/<id>/` keeps.
pub const HISTORY_KEPT: usize = 20;

/// How old a staging file of an interrupted write must be before the next save removes it.
const STAGING_MAX_AGE: Duration = Duration::from_secs(3600);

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
    /// Things that went wrong without stopping the save, such as an old snapshot that could not be removed. Each names
    /// a path and carries no household content.
    pub warnings: Vec<SaveNote>,
}

/// Something that went wrong without stopping a save (#110). Each names a path in the data root and carries no
/// household content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveNote {
    /// An old snapshot beyond the ones kept could not be removed.
    SnapshotNotRemoved {
        /// The snapshot.
        file: PathBuf,
    },
    /// Files an interrupted write left could not be swept from a folder.
    StagingNotSwept {
        /// The folder.
        dir: PathBuf,
    },
}

impl SaveNote {
    /// Its stable code: `snapshot_not_removed` or `staging_not_swept`.
    pub fn code(&self) -> &'static str {
        match self {
            SaveNote::SnapshotNotRemoved { .. } => "snapshot_not_removed",
            SaveNote::StagingNotSwept { .. } => "staging_not_swept",
        }
    }

    /// The file or folder it names.
    pub fn path(&self) -> &Path {
        match self {
            SaveNote::SnapshotNotRemoved { file } => file,
            SaveNote::StagingNotSwept { dir } => dir,
        }
    }
}

/// A user's figures file (docs/07 §8.1): `figures/<pack>-<year>.yaml`, holding only the figures they changed (§8.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiguresFile {
    /// The tax year its name gives.
    pub tax_year: i32,
    /// Where it is.
    pub path: PathBuf,
    /// Its content as JSON text, `schema_version` left out, for the pack to read (`FiguresSource::parse_overrides`):
    /// the store knows no pack's figures.
    pub text: String,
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

    /// Reads a household. An older file is migrated in memory; a newer one is refused, and so is a file whose own `id`
    /// is not its name (a copied file would otherwise be saved over the household it was copied from).
    pub fn load(&self, id: &str) -> Result<Loaded, StoreError> {
        let path = self.household_path(id)?;
        let bytes =
            read_capped(&path)?.ok_or_else(|| StoreError::NotFound { id: id.to_owned(), path: path.clone() })?;
        decode_household(&bytes, &path, id)
    }

    /// The hash of a household's file as its bytes are, without reading them as a household: what [`Store::trash`] and
    /// [`Store::save_checked`] compare against, so a file that does not decode can still be moved to the trash or
    /// written over. Read with the household reader's guards (a link, a device or a file over the cap is refused).
    pub fn file_hash(&self, id: &str) -> Result<FileHash, StoreError> {
        let path = self.household_path(id)?;
        let bytes =
            read_capped(&path)?.ok_or_else(|| StoreError::NotFound { id: id.to_owned(), path: path.clone() })?;
        Ok(FileHash::of(&bytes))
    }

    /// The snapshots of a household, oldest first, each as its sequence number and the time it was taken in
    /// milliseconds since 1970-01-01 UTC, as its file name gives them (`None` when the name has no time). Two can share
    /// a number when the folder is synced from two machines; the time tells them apart for [`Store::load_snapshot`].
    pub fn snapshot_list(&self, id: &str) -> Result<Vec<(u64, Option<u64>)>, StoreError> {
        check_id(id)?;
        Ok(self.snapshots(id)?.into_iter().map(|(sequence, path)| (sequence, snapshot_millis(&path))).collect())
    }

    /// Reads the snapshot `sequence` of household `id` as [`Store::load`] reads its file: migrated in memory when older,
    /// refused when newer or when its `id` is not `id`. With `saved_ms`, only a snapshot of that number taken at that
    /// time; without, the first of that number. `None` when there is no such snapshot. The hash is the snapshot's own.
    pub fn load_snapshot(&self, id: &str, sequence: u64, saved_ms: Option<u64>) -> Result<Option<Loaded>, StoreError> {
        check_id(id)?;
        let found = self
            .snapshots(id)?
            .into_iter()
            .find(|(s, path)| *s == sequence && (saved_ms.is_none() || snapshot_millis(path) == saved_ms));
        let Some((_, path)) = found else { return Ok(None) };
        // A snapshot removed since the folder was listed is no longer one.
        let Some(bytes) = read_capped(&path)? else { return Ok(None) };
        decode_household(&bytes, &path, id).map(Some)
    }

    /// Moves a household's snapshots, `.history/<id>/`, into `.trash/` beside its file, `trashed` (what
    /// [`Store::trash`] gave): `<id>-<milliseconds>.yaml` gets `<id>-<milliseconds>.history/`, so the pair share one
    /// time. A household made later under the same id starts with none. `None` when it has none. A link or a file in the
    /// folder's place is refused and left where it is.
    pub fn trash_history(&self, id: &str, trashed: &Path) -> Result<Option<PathBuf>, StoreError> {
        check_id(id)?;
        let dir = self.history_dir(id);
        if !self.history_exists(id)? {
            return Ok(None);
        }
        let trash = self.root.join(".trash");
        ensure_dir(&trash)?;
        let stem = trashed
            .file_stem()
            .and_then(|s| s.to_str())
            .map_or_else(|| format!("{id}-{}", now_millis()), str::to_owned);
        let target = trash.join(format!("{stem}.history"));
        plain_file_or_absent(&target)?;
        fs::rename(&dir, &target).map_err(|e| StoreError::io(&dir, e))?;
        Ok(Some(target))
    }

    /// Whether `.history/<id>/` is there: snapshots left by a household of that id, which a household made under it
    /// would take as its own. A link or a file in the folder's place is refused.
    pub fn history_exists(&self, id: &str) -> Result<bool, StoreError> {
        check_id(id)?;
        let dir = self.history_dir(id);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if guard::is_link(&meta) || !meta.is_dir() => Err(StoreError::NotRegular { path: dir }),
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(StoreError::io(dir, e)),
        }
    }

    /// Whether the household `id` has a file, from its metadata, without reading it. A link, a folder or a device in
    /// its place is refused.
    pub fn file_exists(&self, id: &str) -> Result<bool, StoreError> {
        let path = self.household_path(id)?;
        match fs::symlink_metadata(&path) {
            Ok(meta) if guard::is_link(&meta) || !meta.is_file() => Err(StoreError::NotRegular { path }),
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(StoreError::io(path, e)),
        }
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
    /// Under a lock, the old file goes to `.history/<id>/` and to `.bak`, then the new text is written atomically,
    /// then old snapshots beyond [`HISTORY_KEPT`] are removed. The text is the same for the same household, so saving
    /// twice leaves the same bytes and the second save writes nothing.
    pub fn save_checked(
        &self,
        household: &Household,
        base: Option<&FileHash>,
        check: &dyn Fn(&Household) -> Vec<Issue>,
    ) -> Result<Saved, StoreError> {
        let id = household.id.as_str();
        let path = self.household_path(id)?;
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
        fs::create_dir_all(&self.root).map_err(|e| StoreError::io(&self.root, e))?;
        ensure_dir(&households)?;
        let _lock = Lock::acquire(&households.join(format!("{id}.lock")))?;
        let mut warnings = Vec::new();
        sweep_staging(&households, &mut warnings);

        let on_disk = read_capped(&path)?;
        match (&on_disk, base) {
            (None, None) => {}
            (Some(bytes), Some(base)) if FileHash::of(bytes) == *base => {}
            _ => return Err(StoreError::ChangedOnDisk { path }),
        }
        let mut stale_snapshots = Vec::new();
        if let Some(bytes) = &on_disk {
            // A newer file is never rewritten, even by a session that loaded it before it was upgraded.
            refuse_newer(bytes, &path)?;
            if bytes.as_slice() == text.as_bytes() {
                return Ok(Saved { hash: new_hash, written: false, warnings });
            }
            let backup = path.with_extension("yaml.bak");
            plain_file_or_absent(&backup)?;
            stale_snapshots = self.snapshot(id, bytes, &mut warnings)?;
            atomic_write(&backup, bytes).map_err(|e| StoreError::io(backup, e))?;
        }
        atomic_write(&path, text.as_bytes()).map_err(|e| StoreError::io(&path, e))?;
        // The save is done: a snapshot that cannot be removed now is a warning, not a failed save.
        for old in stale_snapshots {
            if fs::remove_file(&old).is_err() {
                warnings.push(SaveNote::SnapshotNotRemoved { file: old });
            }
        }
        Ok(Saved { hash: new_hash, written: true, warnings })
    }

    /// Moves a household to `.trash/`, with the same change detection as a save. Its history stays; [`Store::trash_history`]
    /// moves it.
    pub fn trash(&self, id: &str, base: &FileHash) -> Result<PathBuf, StoreError> {
        let path = self.household_path(id)?;
        let households = self.households_dir();
        ensure_dir(&households)?;
        let _lock = Lock::acquire(&households.join(format!("{id}.lock")))?;
        let bytes =
            read_capped(&path)?.ok_or_else(|| StoreError::NotFound { id: id.to_owned(), path: path.clone() })?;
        if FileHash::of(&bytes) != *base {
            return Err(StoreError::ChangedOnDisk { path });
        }
        let trash = self.root.join(".trash");
        ensure_dir(&trash)?;
        let target = trash.join(format!("{id}-{}.yaml", now_millis()));
        let backup = path.with_extension("yaml.bak");
        let backup_target = target.with_extension("yaml.bak");
        plain_file_or_absent(&target)?;
        plain_file_or_absent(&backup)?;
        plain_file_or_absent(&backup_target)?;
        fs::rename(&path, &target).map_err(|e| StoreError::io(&path, e))?;
        if backup.exists() {
            let _ = fs::rename(&backup, backup_target);
        }
        Ok(target)
    }

    /// The snapshots of a household, oldest first.
    pub fn history(&self, id: &str) -> Result<Vec<PathBuf>, StoreError> {
        check_id(id)?;
        Ok(self.snapshots(id)?.into_iter().map(|(_, path)| path).collect())
    }

    /// The snapshots with their sequence numbers, oldest first. Order is by the number in the name, never by the
    /// clock, which can go back, or run ahead on another machine that shares a synced folder.
    fn snapshots(&self, id: &str) -> Result<Vec<(u64, PathBuf)>, StoreError> {
        let dir = self.history_dir(id);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StoreError::io(dir, e)),
        };
        let mut files: Vec<(u64, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_str()?.strip_suffix(".yaml")?.to_owned();
                let sequence = name.split('-').next()?.parse::<u64>().ok()?;
                Some((sequence, path))
            })
            .collect();
        files.sort();
        Ok(files)
    }

    /// Keeps `bytes` as the newest snapshot, and returns the oldest ones beyond [`HISTORY_KEPT`] for the caller to
    /// remove once the save is done.
    fn snapshot(&self, id: &str, bytes: &[u8], warnings: &mut Vec<SaveNote>) -> Result<Vec<PathBuf>, StoreError> {
        ensure_dir(&self.root.join(".history"))?;
        let dir = self.history_dir(id);
        ensure_dir(&dir)?;
        sweep_staging(&dir, warnings);
        let existing = self.snapshots(id)?;
        let sequence = existing.last().map_or(1, |(last, _)| last.saturating_add(1));
        let name = dir.join(format!("{sequence:010}-{}.yaml", now_millis()));
        plain_file_or_absent(&name)?;
        atomic_write(&name, bytes).map_err(|e| StoreError::io(&name, e))?;
        let surplus = (existing.len() + 1).saturating_sub(HISTORY_KEPT);
        Ok(existing.into_iter().take(surplus).map(|(_, path)| path).collect())
    }

    /// The user's figures files for the pack `pack`, in tax-year order. Each is read with the household reader's
    /// guards ([`format::decode_figures`]), at most [`MAX_FILE_BYTES`] and never through a link, and a `figures` folder
    /// that is a link is refused. A folder that does not exist yet holds none, and a file whose name is not
    /// `<pack>-<year>.yaml`, with the year in digits and no leading zero, is not one of them.
    pub fn figures_files(&self, pack: &str) -> Result<Vec<FiguresFile>, StoreError> {
        check_id(pack)?;
        let dir = self.root.join("figures");
        match fs::symlink_metadata(&dir) {
            Ok(meta) if guard::is_link(&meta) || !meta.is_dir() => {
                return Err(StoreError::NotRegular { path: dir });
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StoreError::io(dir, e)),
        }
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StoreError::io(dir, e)),
        };
        let prefix = format!("{pack}-");
        let mut years: Vec<(i32, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let year = path.file_name()?.to_str()?.strip_prefix(&prefix)?.strip_suffix(".yaml")?;
                if year.is_empty() || year.starts_with('0') || !year.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                Some((year.parse::<i32>().ok()?, path))
            })
            .collect();
        years.sort();
        let mut files = Vec::new();
        for (tax_year, path) in years {
            // A file removed since the folder was listed is no longer one of them.
            let Some(bytes) = read_capped(&path)? else { continue };
            let text = String::from_utf8(bytes).map_err(|_| StoreError::Parse {
                path: path.clone(),
                yaml_path: ".".to_owned(),
                line: None,
                column: None,
                message: "the file is not UTF-8 text".to_owned(),
            })?;
            let text = format::decode_figures(&text, &path)?;
            files.push(FiguresFile { tax_year, path, text });
        }
        Ok(files)
    }

    /// Writes the user's figures file for `pack` and `tax_year` (§8.1): `changes` is the JSON the pack reads, or `None`
    /// to remove the file, since a year with nothing changed has none. The write is atomic and never goes through a
    /// link; the folder is made when the first file is written.
    pub fn save_figures(
        &self,
        pack: &str,
        tax_year: i32,
        changes: Option<&serde_json::Value>,
    ) -> Result<(), StoreError> {
        check_id(pack)?;
        if !(1..=9999).contains(&tax_year) {
            return Err(StoreError::NotRepresentable(format!("{tax_year} is not a tax year")));
        }
        let dir = self.root.join("figures");
        let path = dir.join(format!("{pack}-{tax_year}.yaml"));
        let Some(changes) = changes else {
            // The folder is checked as a write checks it (§8.2): a link or junction in its place is refused, so a
            // removal never reaches through it. No folder means no file to remove.
            match fs::symlink_metadata(&dir) {
                Ok(meta) if guard::is_link(&meta) || !meta.is_dir() => {
                    return Err(StoreError::NotRegular { path: dir });
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(StoreError::io(dir, e)),
            }
            plain_file_or_absent(&path)?;
            return match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::io(path, e)),
                _ => Ok(()),
            };
        };
        let text = format::encode_figures(changes)?;
        fs::create_dir_all(&self.root).map_err(|e| StoreError::io(&self.root, e))?;
        ensure_dir(&dir)?;
        plain_file_or_absent(&path)?;
        atomic_write(&path, text.as_bytes()).map_err(|e| StoreError::io(&path, e))
    }

    /// Reads a returns history file (§7.5) with the household reader's guards: at most [`MAX_FILE_BYTES`], a regular file
    /// and never a link, then [`crate::history::decode_history`]. The caller has resolved and checked the path.
    pub fn read_history(path: &Path) -> Result<Vec<retirecraft_core::historical::HistoricalYear>, StoreError> {
        let bytes = read_capped(path)?.ok_or_else(|| StoreError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "there is no such file"),
        })?;
        let text = std::str::from_utf8(&bytes).map_err(|_| StoreError::Parse {
            path: path.to_path_buf(),
            yaml_path: ".".to_owned(),
            line: None,
            column: None,
            message: "the file is not UTF-8 text".to_owned(),
        })?;
        crate::history::decode_history(text, path)
    }

    fn households_dir(&self) -> PathBuf {
        self.root.join("households")
    }

    fn history_dir(&self, id: &str) -> PathBuf {
        self.root.join(".history").join(id)
    }
}

/// Removes staging files that an interrupted write left in `dir` (craft-atomic leaves them when a process dies mid
/// write). A failure is a warning only.
fn sweep_staging(dir: &Path, warnings: &mut Vec<SaveNote>) {
    if let Err(e) = sweep_temp_files(dir, STAGING_MAX_AGE)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        warnings.push(SaveNote::StagingNotSwept { dir: dir.to_path_buf() });
    }
}

/// Whether `id` can be a household's file name: 1 to 64 lowercase ASCII letters, digits or `-`, starting with a letter
/// or digit. That rules out separators, dots, drive letters, upper case (so `Alice` and `alice` can never be two
/// files that become one on a case-insensitive disk) and the reserved device names.
pub fn check_id(id: &str) -> Result<(), StoreError> {
    let mut chars = id.chars();
    let ok_first = chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let ok_rest = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    let device = ["con", "prn", "aux", "nul"].contains(&id)
        || id.len() == 4
            && (id.starts_with("com") || id.starts_with("lpt"))
            && id.ends_with(|c: char| c.is_ascii_digit());
    if ok_first && ok_rest && id.len() <= 64 && !device { Ok(()) } else { Err(StoreError::BadId(id.to_owned())) }
}

/// The time in a snapshot's name, `<sequence>-<milliseconds>.yaml`, if it has one.
fn snapshot_millis(path: &Path) -> Option<u64> {
    path.file_name()?.to_str()?.strip_suffix(".yaml")?.split('-').nth(1)?.parse::<u64>().ok()
}

/// A household file's bytes, read from `path`, as the household `id`: refused when it is not UTF-8, does not decode, is
/// newer than this build, or names another id (a copied file would otherwise be saved over the household it was copied
/// from).
fn decode_household(bytes: &[u8], path: &Path, id: &str) -> Result<Loaded, StoreError> {
    let text = std::str::from_utf8(bytes).map_err(|_| StoreError::Parse {
        path: path.to_path_buf(),
        yaml_path: ".".to_owned(),
        line: None,
        column: None,
        message: "the file is not UTF-8 text".to_owned(),
    })?;
    let decoded = format::decode(text, path)?;
    if decoded.household.id != id {
        return Err(StoreError::Invalid(vec![Issue {
            code: "store.id_mismatch".to_owned(),
            path: "id".to_owned(),
            message: format!(
                "the household's id {:?} is not its file name {id:?}; rename the file or fix the id",
                decoded.household.id
            ),
            citation: None,
        }]));
    }
    Ok(Loaded { household: decoded.household, hash: FileHash::of(bytes), migrated_from: decoded.migrated_from })
}

/// Reads a regular file, at most [`MAX_FILE_BYTES`]; `None` if it does not exist. The file is opened once and the
/// opened handle is checked, so what was checked is what is read. A link, a device or a folder is refused, so a
/// household file cannot be a way to another file.
pub(crate) fn read_capped(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    // A look before opening keeps a device or a named pipe from being opened at all.
    plain_file_or_absent(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Open a link itself, not what it names, so the handle check below sees it.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file: File = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(StoreError::io(path, e)),
    };
    let meta = file.metadata().map_err(|e| StoreError::io(path, e))?;
    if guard::is_link(&meta) || !meta.is_file() {
        return Err(StoreError::NotRegular { path: path.to_path_buf() });
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: path.to_path_buf(), limit: MAX_FILE_BYTES });
    }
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
