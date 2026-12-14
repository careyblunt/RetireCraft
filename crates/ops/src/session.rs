//! The session an operation runs in (docs/07 §9.1): the data root, the households open in memory, and the journal of
//! changes made to them.
//!
//! A [`Session`] is a handle: cloning it gives another handle on the same state, so the desktop window, a worker
//! thread and an MCP server all see one model (rule 14).
//!
//! Two locks. The *writer* lock serialises every operation that changes state or touches the file (`edit`, `undo`,
//! `redo`, `save` and `hold`): each holds it for its whole run, file access included, so writes queue behind one
//! another and none sees a state another is half way through changing. The *state* lock is held only briefly, to take
//! a snapshot or swap in a new state, never across disk access or a projection. Readers (`household`, a projection)
//! take only the state lock, so a slow save never blocks the window, a read hands out a copy, and a Monte Carlo run
//! does not see an edit half done. Always take the writer lock before the state lock, never the other way round.
//!
//! Every write goes through [`Session::edit`], which checks the result, swaps it in, and records an `Entry` holding
//! the household before and after. `undo` and `redo` replay those entries (§9.1); a new write clears what could be
//! redone. Each state of a household has a version number, so the household is unsaved exactly when its version is not
//! the one last saved: undoing back to the saved state leaves it clean.
//!
//! A household enters the open set only when an edit of it succeeds, and stays there, with the hash of the file it was
//! loaded from, until the session ends (R7, R8). While it has unsaved changes the session's copy is the household;
//! while it has none, the file is, and every read and edit loads it again, so a long-lived session never shows a copy
//! a user's other edit has made stale.
//!
//! Figures files (§8.1) follow the same rule. The session keeps, for each year it has changed, what the year holds now
//! and what the disk held when that was last in step. While the two differ the session's copy is the year's file; while
//! they agree the file on disk is, and is read again each time. An undo or redo of a year whose file changed on disk
//! since is refused and that year's journal dropped, as for a household.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::packs;
use crate::queries::Figs;
use crate::warning::{OpWarning, Words};
use retirecraft_core::Issue;
use retirecraft_core::model::household::{Household, Scenario, compose};
use retirecraft_core::validation::validate_household;
use retirecraft_store::{FiguresFile, FileHash, Loaded, SaveNote, Store};
use serde_json::Value;

use crate::error::OpError;

/// How many changes the journal keeps for undo. The oldest is dropped past this.
pub const JOURNAL_LIMIT: usize = 200;

/// What a journalled change changed.
#[derive(Debug, Clone)]
enum Change {
    /// A household: it before the change and its version, and after.
    Household { before: Box<(Household, u64)>, after: Box<(Household, u64)> },
    /// One figures file (§8.1): the year's changes before and after, `None` for no file.
    Figures { pack: String, tax_year: i32, before: Option<Value>, after: Option<Value> },
}

/// One journalled change: enough to undo it and to redo it.
#[derive(Debug, Clone)]
struct Entry {
    /// The operation that made it.
    op: &'static str,
    /// The household it changed; empty for a change to figures, which belong to a pack.
    household: String,
    change: Change,
}

impl Entry {
    /// What an undo or a redo of it names: its operation and the household or figures year it changed.
    fn label(&self) -> Replayed {
        match &self.change {
            Change::Household { .. } => {
                Replayed { op: self.op, household: Some(self.household.clone()), figures: None }
            }
            Change::Figures { pack, tax_year, .. } => {
                Replayed { op: self.op, household: None, figures: Some((pack.clone(), *tax_year)) }
            }
        }
    }
}

/// One figures file the session has changed (§8.1): what it holds now, and what the disk held when the session first
/// changed it, so that undoing back to that is clean, and a save can tell that the file changed meanwhile (R8).
#[derive(Debug, Clone)]
struct FigEdit {
    now: Option<Value>,
    disk: Option<Value>,
}

impl FigEdit {
    fn dirty(&self) -> bool {
        self.now != self.disk
    }
}

/// What a change to a household came to, before anything is swapped in.
struct Tried<R> {
    before: Household,
    after: Household,
    base: Option<FileHash>,
    version: u64,
    held: bool,
    saved: u64,
    result: R,
    warnings: Vec<OpWarning>,
}

/// What an edit or a preview came to: what the change returned, and warnings about checks that could not run.
pub(crate) struct Edited<R> {
    pub(crate) result: R,
    pub(crate) warnings: Vec<OpWarning>,
}

/// The pack and figures an edit checks against, loaded once and only when something needs them: by the change itself
/// (the removal cascade fixes dates with them) and by the pack's checks of the result. Loaded under the writer lock.
pub(crate) struct Figures<'a> {
    session: &'a Session,
    pack: String,
    loaded: std::cell::OnceCell<Result<Figs, OpError>>,
}

impl Figures<'_> {
    /// The figures of the pack the household is in.
    pub(crate) fn get(&self) -> &Result<Figs, OpError> {
        self.loaded.get_or_init(|| Figs::load(self.session, &self.pack))
    }
}

/// A household open in the session.
#[derive(Debug, Clone)]
struct Open {
    household: Household,
    /// The hash of the file as it was loaded or last saved; `None` for a household with no file (R8).
    base: Option<FileHash>,
    /// Held in memory only: never saved.
    held: bool,
    /// The version of `household`.
    version: u64,
    /// The version last loaded or saved.
    saved: u64,
}

impl Open {
    fn dirty(&self) -> bool {
        self.version != self.saved
    }
}

#[derive(Debug, Default)]
struct State {
    open: BTreeMap<String, Open>,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// The last version number given out.
    versions: u64,
    /// The figures files changed in this session, by pack and tax year. They are read as if saved: a run uses them
    /// before they are written.
    figures: BTreeMap<(String, i32), FigEdit>,
}

impl State {
    fn next_version(&mut self) -> u64 {
        self.versions += 1;
        self.versions
    }

    fn forget(&mut self, id: &str) {
        self.undo.retain(|e| e.household != id);
        self.redo.retain(|e| e.household != id);
    }

    /// Drops the journal entries of one figures year and the session's record of it: its file is read from disk again.
    fn forget_figures(&mut self, pack: &str, tax_year: i32) {
        let other = |e: &Entry| !matches!(&e.change, Change::Figures { pack: p, tax_year: y, .. } if p == pack && *y == tax_year);
        self.undo.retain(other);
        self.redo.retain(other);
        self.figures.remove(&(pack.to_owned(), tax_year));
    }

    /// The years of `pack` with unsaved changes, and what each holds now.
    fn dirty_figures(&self, pack: &str) -> Vec<(i32, Option<Value>)> {
        self.figures
            .iter()
            .filter(|((p, _), e)| p == pack && e.dirty())
            .map(|((_, y), e)| (*y, e.now.clone()))
            .collect()
    }
}

#[derive(Debug, Default)]
struct Inner {
    store: Option<Store>,
    /// Serialises writers; see the module comment. Held before `state`.
    writer: Mutex<()>,
    state: Mutex<State>,
}

/// What an undo or a redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replayed {
    /// The operation that was undone or redone.
    pub op: &'static str,
    /// The household it changed; `None` for a change to figures.
    pub household: Option<String>,
    /// The pack and tax year of the figures file it changed; `None` for a change to a household.
    pub figures: Option<(String, i32)>,
}

/// What the session holds unsaved and what it can undo and redo, read at one moment (`session_status`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The ids of the households with unsaved changes; a household held in memory only is never among them.
    pub households: Vec<String>,
    /// The pack and tax year of each figures file with unsaved changes.
    pub figures: Vec<(String, i32)>,
    /// What an undo would undo; `None` when there is nothing to undo.
    pub undo: Option<Replayed>,
    /// What a redo would redo; `None` when there is nothing to redo.
    pub redo: Option<Replayed>,
}

/// What a save did to one figures file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedFigures {
    /// The pack's id.
    pub pack: String,
    /// The tax year the file is for.
    pub tax_year: i32,
    /// Whether the file now exists: false when the save removed it, as no figure is changed any more.
    pub exists: bool,
}

/// What a save did to one household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHousehold {
    /// The household's id.
    pub household: String,
    /// Whether a file was written: false when the file already held these bytes.
    pub written: bool,
    /// Things that went wrong without stopping the save, each naming a path in the data root.
    pub warnings: Vec<SaveNote>,
}

/// A household a save could not write.
#[derive(Debug)]
pub(crate) struct HouseholdFailure {
    pub(crate) household: String,
    pub(crate) error: OpError,
}

/// A figures year a save could not write.
#[derive(Debug)]
pub(crate) struct FiguresFailure {
    pub(crate) pack: String,
    pub(crate) tax_year: i32,
    pub(crate) error: OpError,
}

/// What operations read and write. The GUI holds one for the window; the CLI makes one per run. Clones share state.
#[derive(Debug, Clone, Default)]
pub struct Session {
    inner: Arc<Inner>,
}

/// The problems `after` has more of than `before`, by code. Counting by code, not by path, because removing an earlier
/// item shifts the paths of the problems after it, and those are not new. Known limit: a write that fixes one problem
/// of a code and adds another of the same code is not caught.
fn new_problems(before: &[Issue], after: Vec<Issue>) -> Vec<Issue> {
    let count = |issues: &[Issue], code: &str| issues.iter().filter(|i| i.code == code).count();
    let worse: Vec<String> =
        after.iter().filter(|i| count(&after, &i.code) > count(before, &i.code)).map(|i| i.code.clone()).collect();
    after.into_iter().filter(|i| worse.contains(&i.code)).collect()
}

/// The first of `<base>-2`, `<base>-3`, … that is a household id and is `free`. `base` is cut so that the
/// suffix fits the 64 characters an id may have.
fn free_id(base: &str, free: impl Fn(&str) -> bool) -> Option<String> {
    let stem = base.get(..base.len().min(56)).unwrap_or(base).trim_end_matches('-');
    (2..10_000u32).map(|n| format!("{stem}-{n}")).find(|id| free(id) && retirecraft_store::check_id(id).is_ok())
}

impl Session {
    /// A session over the households in `store`.
    pub fn new(store: Store) -> Self {
        Session { inner: Arc::new(Inner { store: Some(store), writer: Mutex::default(), state: Mutex::default() }) }
    }

    /// A session over the data root: `data_dir` if given, else the one [`Store::locate`] finds. Nothing is created.
    ///
    /// # Errors
    /// No data root can be found, as when there is no Documents folder and no `RETIRECRAFT_DATA_DIR`.
    pub fn open(data_dir: Option<&Path>) -> Result<Self, OpError> {
        Ok(Session::new(Store::locate(data_dir)?))
    }

    /// A session with no data root: only households given to [`Session::hold`] can be read.
    pub fn without_store() -> Self {
        Session::default()
    }

    /// Keeps `household` in memory under its id, in place of any file of that id. It can be edited, and is never
    /// written. Changes already journalled for that id are forgotten.
    ///
    /// # Errors
    /// A household of that id is open with unsaved changes: they would be lost.
    pub fn hold(&self, household: Household) -> Result<(), OpError> {
        let _writer = self.writer();
        let mut state = self.lock();
        let id = household.id.clone();
        if state.open.get(&id).is_some_and(Open::dirty) {
            return Err(OpError::BadArgs(format!("the household {id:?} has unsaved changes in this session")));
        }
        state.forget(&id);
        let version = state.next_version();
        state.open.insert(id, Open { household, base: None, held: true, version, saved: version });
        Ok(())
    }

    /// A session of its own, for changes that are never kept (`what_if`): the same data root, the figures this
    /// session reads now (its unsaved changes included), and `household` held. Its edits go through
    /// [`Session::edit`], with every check, and nothing it does reaches this session, its journal or a file.
    pub(crate) fn scratch(&self, household: Household) -> Session {
        let mut state = State { figures: self.lock().figures.clone(), ..State::default() };
        let version = state.next_version();
        state.open.insert(household.id.clone(), Open { household, base: None, held: true, version, saved: version });
        Session {
            inner: Arc::new(Inner {
                store: self.inner.store.clone(),
                writer: Mutex::default(),
                state: Mutex::new(state),
            }),
        }
    }

    /// Whether any open household has changes that are not saved.
    pub fn is_dirty(&self) -> bool {
        let state = self.lock();
        state.open.values().any(|open| open.dirty() && !open.held) || state.figures.values().any(FigEdit::dirty)
    }

    /// The ids of the households with unsaved changes.
    pub fn dirty_households(&self) -> Vec<String> {
        self.lock().open.iter().filter(|(_, open)| open.dirty() && !open.held).map(|(id, _)| id.clone()).collect()
    }

    /// Whether there is a change to undo, and whether there is one to redo.
    pub fn can_undo_redo(&self) -> (bool, bool) {
        let state = self.lock();
        (!state.undo.is_empty(), !state.redo.is_empty())
    }

    /// What is unsaved and what can be undone and redone, under one lock so the parts agree.
    pub fn status(&self) -> Status {
        let state = self.lock();
        Status {
            households: state
                .open
                .iter()
                .filter(|(_, open)| open.dirty() && !open.held)
                .map(|(id, _)| id.clone())
                .collect(),
            figures: state.figures.iter().filter(|(_, e)| e.dirty()).map(|(key, _)| key.clone()).collect(),
            undo: state.undo.last().map(Entry::label),
            redo: state.redo.last().map(Entry::label),
        }
    }

    /// The user's figures files for the pack `pack` (§8.1). A session with no data root has none, so a run uses the
    /// built-in figures.
    /// A year with changes not yet saved is the session's copy; every other year is the file as it is now.
    pub(crate) fn figures_files(&self, pack: &str) -> Result<Vec<FiguresFile>, OpError> {
        // The unsaved years first, then the disk. The other order would race a save: the disk read before the save
        // writes, the state read after it marks the year saved, and the run would see neither the change nor the file.
        // In this order a year saved meanwhile is still the session's copy, which is what the save wrote.
        let dirty = self.lock().dirty_figures(pack);
        let on_disk = self.disk_files(pack)?;
        Ok(dirty.into_iter().fold(on_disk, |files, (year, now)| self.with_year(files, pack, year, now)))
    }

    /// The figures files of `pack` on disk; none without a data root.
    fn disk_files(&self, pack: &str) -> Result<Vec<FiguresFile>, OpError> {
        Ok(match &self.inner.store {
            Some(store) => store.figures_files(pack)?,
            None => Vec::new(),
        })
    }

    /// What the file of `tax_year` in `files` holds, `None` for no file.
    fn year_value(files: &[FiguresFile], tax_year: i32) -> Result<Option<Value>, OpError> {
        files
            .iter()
            .find(|f| f.tax_year == tax_year)
            .map(|f| serde_json::from_str(&f.text).map_err(|e| OpError::Internal(format!("figures: {e}"))))
            .transpose()
    }

    /// `files` with the file of `tax_year` replaced by `now`, or left out when `now` is `None`.
    fn with_year(
        &self,
        mut files: Vec<FiguresFile>,
        pack: &str,
        tax_year: i32,
        now: Option<Value>,
    ) -> Vec<FiguresFile> {
        files.retain(|f| f.tax_year != tax_year);
        if let Some(value) = now {
            files.push(FiguresFile { tax_year, path: self.figures_path(pack, tax_year), text: value.to_string() });
        }
        files.sort_by_key(|f| f.tax_year);
        files
    }

    fn figures_path(&self, pack: &str, tax_year: i32) -> PathBuf {
        let root = self.inner.store.as_ref().map_or_else(PathBuf::new, |s| s.root().to_path_buf());
        root.join("figures").join(format!("{pack}-{tax_year}.yaml"))
    }

    /// Changes one year's figures file (§8.1) and journals it, as [`Session::edit`] does a household: `change` is
    /// given what the year's file holds (`None` for none) and returns what it should hold. The pack checks the result
    /// with every other file (a figure it does not have, a value out of range, a figure it derives), and nothing
    /// changes if it refuses. Nothing is written until `save`. The pack's warnings, such as a change made against an
    /// older revision, come back.
    pub(crate) fn edit_figures(
        &self,
        op: &'static str,
        pack: &str,
        tax_year: i32,
        change: impl FnOnce(Option<Value>) -> Result<Option<Value>, OpError>,
    ) -> Result<Vec<OpWarning>, OpError> {
        let jurisdiction = packs::find(pack)?;
        let _writer = self.writer();
        let key = (pack.to_owned(), tax_year);
        // The state once, then the disk once (see `figures_files`); the writer lock keeps other writers out meanwhile.
        let (existing, dirty) = {
            let state = self.lock();
            (state.figures.get(&key).cloned(), state.dirty_figures(pack))
        };
        let on_disk = self.disk_files(pack)?;
        let disk = Self::year_value(&on_disk, tax_year)?;
        let unsaved = existing.as_ref().filter(|e| e.dirty());
        let before: Option<Value> = unsaved.map_or_else(|| disk.clone(), |e| e.now.clone());
        let files = dirty.into_iter().fold(on_disk, |files, (year, now)| self.with_year(files, pack, year, now));
        let after = change(before.clone())?;
        let candidate = self.with_year(files, pack, tax_year, after.clone());
        let (_, found) = packs::figures(jurisdiction, &candidate).map_err(OpError::Invalid)?;
        let warnings: Vec<OpWarning> = Words::new(jurisdiction).all(&found);
        if after == before {
            return Ok(warnings);
        }
        let mut state = self.lock();
        if unsaved.is_none() {
            // No unsaved change: the file is the year. If it is not what the session last saw, the journal is stale.
            if existing.as_ref().is_some_and(|e| e.disk != disk) {
                state.forget_figures(pack, tax_year);
            }
            state.figures.insert(key.clone(), FigEdit { now: before.clone(), disk });
        }
        if let Some(edit) = state.figures.get_mut(&key) {
            edit.now = after.clone();
        }
        state.redo.clear();
        state.undo.push(Entry {
            op,
            household: String::new(),
            change: Change::Figures { pack: pack.to_owned(), tax_year, before, after },
        });
        if state.undo.len() > JOURNAL_LIMIT {
            state.undo.remove(0);
        }
        Ok(warnings)
    }

    /// A snapshot of the household `id`: the session's copy while it has unsaved changes or is held, else the file as
    /// it is now.
    ///
    /// # Errors
    /// No such household, or its file does not read.
    pub fn household(&self, id: &str) -> Result<Household, OpError> {
        if let Some(open) = self.lock().open.get(id)
            && (open.held || open.dirty())
        {
            return Ok(open.household.clone());
        }
        Ok(self.load(id)?.household)
    }

    fn load(&self, id: &str) -> Result<Loaded, OpError> {
        Ok(self.store()?.load(id)?)
    }

    /// The hash of the household `id`'s file as its bytes are, whether or not they read as a household. A preview
    /// token of a household whose file does not read is bound to this (§9.4).
    ///
    /// # Errors
    /// No data root, a bad id, or no such file.
    pub fn file_hash(&self, id: &str) -> Result<FileHash, OpError> {
        Ok(self.store()?.file_hash(id)?)
    }

    /// The data root's store.
    pub(crate) fn store(&self) -> Result<&Store, OpError> {
        self.inner.store.as_ref().ok_or(OpError::NoDataRoot)
    }

    /// Whether the household `id` has changes in this session that are not saved, and whether it is held in memory
    /// only.
    pub(crate) fn standing(&self, id: &str) -> (bool, bool) {
        self.lock().open.get(id).map_or((false, false), |open| (open.dirty() && !open.held, open.held))
    }

    /// Writes `household` as a new file in the data root (§9.2 Households: `create_household`, `create_sample`,
    /// `duplicate_household`), after the checks an edit makes, all of them, since nothing was there before: the
    /// country-free ones and the pack's checks of each scenario's plan (R2). A check that cannot run is a warning, as
    /// for an edit. With `explicit`, an id already taken is refused with `household_exists`; without, the household gets
    /// the first of `<id>`, `<id>-2`, `<id>-3`, … that is free and has no snapshots left under it; a given id that has
    /// some gets a `history_inherited` warning. A household held in the session, or open with unsaved
    /// changes, takes its id as a file does, and so does every sample's id, which is reserved (§9.2). Gives the id it
    /// was written under. Not journalled: the file is written now.
    pub(crate) fn create_file(
        &self,
        mut household: Household,
        explicit: bool,
    ) -> Result<(String, Vec<OpWarning>), OpError> {
        let store = self.store()?;
        retirecraft_store::check_id(&household.id)?;
        // A pack the build has but refused is said as such, even for a household with no scenario to check yet (#428);
        // one the build lacks is left to the checks that follow, as before.
        if let Err(refused @ OpError::PackRefused { .. }) = packs::find(&household.jurisdiction.pack) {
            return Err(refused);
        }
        let _writer = self.writer();
        let mut taken: std::collections::BTreeSet<String> = store.list()?.into_iter().collect();
        taken.extend(self.lock().open.iter().filter(|(_, o)| o.held || o.dirty()).map(|(id, _)| id.clone()));
        // A sample's id is the window's while it holds that sample in memory, which would hide a file of that id.
        taken.extend(crate::sample::SAMPLES.iter().map(|s| s.id.to_owned()));
        // A made id also passes over snapshots left behind under it (a delete whose history move failed), which the
        // new household would take as its own. A folder that can't be checked counts as there.
        let free = |id: &str| !taken.contains(id) && !store.history_exists(id).unwrap_or(true);
        let mut warnings = Vec::new();
        if explicit {
            if taken.contains(&household.id) {
                return Err(OpError::Exists(household.id));
            }
            if store.history_exists(&household.id)? {
                warnings.push(
                    OpWarning::new(
                        "history_inherited",
                        format!(
                            "Snapshots of an earlier household with the id \"{}\" are still in the data folder; `list_snapshots` shows them as this household's.",
                            household.id
                        ),
                    )
                    .with_data(serde_json::json!({ "household": household.id })),
                );
            }
        } else if !free(&household.id) {
            household.id = free_id(&household.id, free).ok_or_else(|| OpError::Exists(household.id.clone()))?;
        }
        let issues = validate_household(&household);
        if !issues.is_empty() {
            return Err(OpError::Invalid(issues));
        }
        // A household with no scenario has no plan for the pack to check, as for an edit (§9.2, "Pack fields").
        if !household.scenarios.is_empty() {
            let figures = Figures {
                session: self,
                pack: household.jurisdiction.pack.clone(),
                loaded: std::cell::OnceCell::new(),
            };
            let mut nothing = household.clone();
            nothing.scenarios.clear();
            let pack = self.pack_problems(&nothing, &household, &figures, &mut warnings)?;
            if !pack.is_empty() {
                return Err(OpError::Invalid(pack));
            }
        }
        store.save_checked(&household, None, &|h| validate_household(h))?;
        // A household of this id that was deleted earlier in the session leaves nothing behind for the new one.
        let mut state = self.lock();
        state.open.remove(&household.id);
        state.forget(&household.id);
        Ok((household.id, warnings))
    }

    /// Runs `change` on the file of the household `id` (§9.2 Households: `delete_household`, `restore_snapshot`), given
    /// the hash of the file as the session last saw it, so the store refuses with `changed_on_disk` if it has changed
    /// since (R8). A household with unsaved changes is refused with `unsaved_changes` unless `discard_unsaved`, and one
    /// held in memory only with `household_held`. Afterwards the session holds nothing of the household and its journal
    /// entries are dropped: it is read from its file again, if there is one, and an `undo` cannot bring back what the
    /// file no longer has.
    pub(crate) fn replace_file<R>(
        &self,
        id: &str,
        discard_unsaved: bool,
        change: impl FnOnce(&Store, &FileHash) -> Result<R, OpError>,
    ) -> Result<R, OpError> {
        let store = self.store()?;
        retirecraft_store::check_id(id)?;
        let _writer = self.writer();
        let open = self.lock().open.get(id).cloned();
        let base = match open {
            Some(open) if open.held => return Err(OpError::Held(id.to_owned())),
            Some(open) if open.dirty() => {
                if !discard_unsaved {
                    return Err(OpError::Unsaved(id.to_owned()));
                }
                open.base.ok_or_else(|| OpError::Held(id.to_owned()))?
            }
            // The file as its bytes are, so a file that does not read as a household can still be trashed or
            // restored over: restoring is how one is recovered.
            _ => store.file_hash(id)?,
        };
        let result = change(store, &base)?;
        let mut state = self.lock();
        state.open.remove(id);
        state.forget(id);
        Ok(result)
    }

    /// Applies one change to the household `id` and journals it. `change` works on a copy and runs with the session's
    /// writer lock held, so it must not call back into the `Session`. If it fails, or leaves the household with more problems
    /// of some kind than it had (country-free checks, §5.2, and the pack's checks of the household's `pack` fields,
    /// R2), nothing is swapped in and nothing is journalled.
    pub(crate) fn edit<R>(
        &self,
        op: &'static str,
        id: &str,
        change: impl FnOnce(&mut Household) -> Result<R, OpError>,
    ) -> Result<Edited<R>, OpError> {
        self.edit_with(op, id, |h, _| change(h))
    }

    /// As [`Session::edit`], for a change that needs the pack's figures: it is given them, loaded under the writer lock
    /// from the pack of the household as it is when the change runs, and the pack's checks use the same load.
    pub(crate) fn edit_with<R>(
        &self,
        op: &'static str,
        id: &str,
        change: impl FnOnce(&mut Household, &Figures<'_>) -> Result<R, OpError>,
    ) -> Result<Edited<R>, OpError> {
        let _writer = self.writer();
        let tried = self.try_change(id, change)?;
        if tried.after == tried.before {
            return Ok(Edited { result: tried.result, warnings: tried.warnings });
        }
        let mut state = self.lock();
        let after_version = state.next_version();
        state.open.insert(
            id.to_owned(),
            Open {
                household: tried.after.clone(),
                base: tried.base,
                held: tried.held,
                version: after_version,
                saved: tried.saved,
            },
        );
        state.redo.clear();
        state.undo.push(Entry {
            op,
            household: id.to_owned(),
            change: Change::Household {
                before: Box::new((tried.before, tried.version)),
                after: Box::new((tried.after, after_version)),
            },
        });
        if state.undo.len() > JOURNAL_LIMIT {
            state.undo.remove(0);
        }
        Ok(Edited { result: tried.result, warnings: tried.warnings })
    }

    /// Runs `change` on a copy of the household `id`, with every check `edit_with` makes, and gives back what it returned
    /// without changing anything: the session, its journal and the files are as they were.
    pub(crate) fn preview<R>(
        &self,
        id: &str,
        change: impl FnOnce(&mut Household, &Figures<'_>) -> Result<R, OpError>,
    ) -> Result<Edited<R>, OpError> {
        let _writer = self.writer();
        let tried = self.try_change(id, change)?;
        Ok(Edited { result: tried.result, warnings: tried.warnings })
    }

    /// The part of an edit that does not write: the household as it is, `change` applied to a copy, and the checks.
    /// Called with the writer lock held.
    fn try_change<R>(
        &self,
        id: &str,
        change: impl FnOnce(&mut Household, &Figures<'_>) -> Result<R, OpError>,
    ) -> Result<Tried<R>, OpError> {
        let current = self.lock().open.get(id).cloned();
        let (before, base, version, held, saved) = match current {
            Some(open) if open.held || open.dirty() => (open.household, open.base, open.version, open.held, open.saved),
            existing => {
                // No unsaved copy: the file is the household. If it is not the one the journal was made against,
                // the journal is stale.
                let loaded = self.load(id)?;
                let mut state = self.lock();
                let version = match existing {
                    Some(open) if open.base.as_ref() == Some(&loaded.hash) => open.version,
                    Some(_) => {
                        state.forget(id);
                        state.next_version()
                    }
                    None => state.next_version(),
                };
                (loaded.household, Some(loaded.hash), version, false, version)
            }
        };
        let mut after = before.clone();
        let figures =
            Figures { session: self, pack: before.jurisdiction.pack.clone(), loaded: std::cell::OnceCell::new() };
        let result = change(&mut after, &figures)?;
        let new = new_problems(&validate_household(&before), validate_household(&after));
        if !new.is_empty() {
            return Err(OpError::Invalid(new));
        }
        let mut warnings = Vec::new();
        if after != before {
            let pack = self.pack_problems(&before, &after, &figures, &mut warnings)?;
            if !pack.is_empty() {
                return Err(OpError::Invalid(pack));
            }
        }
        Ok(Tried { before, after, base, version, held, saved, result, warnings })
    }

    /// The pack's problems with the household's `pack` fields that `after` has and `before` did not (R2): the pack
    /// checks each scenario's plan, as `project` does. A check that cannot run (the pack is not one this build has, its
    /// figures do not load, no scenario composes into a plan) is not a refusal, since `project` reports those; it is
    /// said in `warnings` (R15). A pack this build has but refused (#428) refuses the write with `pack_refused`, for no
    /// form or check of it can be trusted.
    fn pack_problems(
        &self,
        before: &Household,
        after: &Household,
        loader: &Figures<'_>,
        warnings: &mut Vec<OpWarning>,
    ) -> Result<Vec<Issue>, OpError> {
        let other;
        let loaded = if after.jurisdiction.pack == before.jurisdiction.pack {
            loader.get()
        } else {
            other = Figs::load(self, &after.jurisdiction.pack);
            &other
        };
        let figs = match loaded {
            Ok(figs) => figs,
            Err(OpError::PackRefused { pack, issues }) => {
                return Err(OpError::PackRefused { pack: pack.clone(), issues: issues.clone() });
            }
            Err(OpError::UnknownPack(pack)) => {
                warnings.push(
                    OpWarning::new(
                        "pack_check_skipped_unknown_pack",
                        format!("The pack \"{pack}\" is not one this build has, so its checks did not run."),
                    )
                    .at("jurisdiction.pack"),
                );
                return Ok(Vec::new());
            }
            Err(why) => {
                warnings.push(OpWarning::new(
                    "pack_check_skipped_figures",
                    format!("The pack's figures could not be used ({why}), so its checks did not run."),
                ));
                return Ok(Vec::new());
            }
        };
        let composed = std::cell::Cell::new(false);
        let problems = |h: &Household, scenario: &Scenario| -> Vec<Issue> {
            match compose(h, scenario) {
                Ok(plan) => {
                    composed.set(true);
                    retirecraft_core::validation::validate_plan(figs.jurisdiction, &plan, &figs.figures)
                }
                Err(_) => Vec::new(),
            }
        };
        let mut found = Vec::new();
        for scenario in &after.scenarios {
            let now = problems(after, scenario);
            if now.is_empty() {
                continue;
            }
            let earlier =
                before.scenarios.iter().find(|s| s.id == scenario.id).map_or_else(Vec::new, |s| problems(before, s));
            for issue in new_problems(&earlier, now) {
                // Facts are the same in every scenario: report a problem once.
                if !found.iter().any(|f: &Issue| f.code == issue.code && f.path == issue.path) {
                    found.push(issue);
                }
            }
        }
        if !composed.get() && !after.scenarios.is_empty() {
            warnings.push(OpWarning::new(
                "pack_check_skipped_no_plan",
                "No scenario could be composed into a plan, so the pack's checks did not run.",
            ));
        }
        Ok(found)
    }

    /// Undoes the latest change.
    ///
    /// # Errors
    /// [`OpError::NothingToUndo`] when the journal is empty.
    pub fn undo(&self) -> Result<Replayed, OpError> {
        let _writer = self.writer();
        self.check_journal(true)?;
        let mut state = self.lock();
        let entry = state.undo.pop().ok_or(OpError::NothingToUndo)?;
        let replayed = Self::replay(&mut state, &entry, true);
        state.redo.push(entry);
        Ok(replayed)
    }

    /// Redoes the change last undone.
    ///
    /// # Errors
    /// [`OpError::NothingToRedo`] when nothing has been undone since the last write.
    pub fn redo(&self) -> Result<Replayed, OpError> {
        let _writer = self.writer();
        self.check_journal(false)?;
        let mut state = self.lock();
        let entry = state.redo.pop().ok_or(OpError::NothingToRedo)?;
        let replayed = Self::replay(&mut state, &entry, false);
        state.undo.push(entry);
        Ok(replayed)
    }

    /// Puts back what `entry` changed: its earlier state when `undo`, else its later one.
    fn replay(state: &mut State, entry: &Entry, undo: bool) -> Replayed {
        match &entry.change {
            Change::Household { before, after } => {
                let (household, version) = if undo { &**before } else { &**after };
                if let Some(open) = state.open.get_mut(&entry.household) {
                    open.household = household.clone();
                    open.version = *version;
                }
            }
            Change::Figures { pack, tax_year, before, after } => {
                if let Some(edit) = state.figures.get_mut(&(pack.clone(), *tax_year)) {
                    edit.now = if undo { before.clone() } else { after.clone() };
                }
            }
        }
        entry.label()
    }

    /// Before an undo or redo of a household, or a figures year, that has no unsaved changes: if its file is not the one
    /// the journal was made against, the journal is dropped and there is nothing to replay. Called with the writer lock
    /// held.
    fn check_journal(&self, undo: bool) -> Result<(), OpError> {
        let (id, open, figures) = {
            let state = self.lock();
            let entry = if undo { state.undo.last() } else { state.redo.last() };
            let Some(entry) = entry else { return Ok(()) };
            let figures = match &entry.change {
                Change::Figures { pack, tax_year, .. } => {
                    Some((pack.clone(), *tax_year, state.figures.get(&(pack.clone(), *tax_year)).cloned()))
                }
                Change::Household { .. } => None,
            };
            (entry.household.clone(), state.open.get(&entry.household).cloned(), figures)
        };
        if let Some((pack, tax_year, edit)) = figures {
            let Some(edit) = edit else { return Ok(()) };
            if edit.dirty() {
                return Ok(());
            }
            // A read error is the error, not a changed file: the journal stays.
            let disk = self.disk_files(&pack).and_then(|files| Self::year_value(&files, tax_year))?;
            if disk != edit.disk {
                self.lock().forget_figures(&pack, tax_year);
                return Err(if undo { OpError::NothingToUndo } else { OpError::NothingToRedo });
            }
            return Ok(());
        }
        let Some(open) = open else { return Ok(()) };
        if open.held || open.dirty() {
            return Ok(());
        }
        // A file that is gone or is not the one the journal was made against is a changed file; any other read error
        // is the error, and the journal stays.
        let stale = match self.load(&id) {
            Ok(loaded) => open.base.as_ref() != Some(&loaded.hash),
            Err(OpError::Store(retirecraft_store::StoreError::NotFound { .. })) => true,
            Err(e) => return Err(e),
        };
        if stale {
            self.lock().forget(&id);
            return Err(if undo { OpError::NothingToUndo } else { OpError::NothingToRedo });
        }
        Ok(())
    }

    /// Writes the household `only`, or every household with unsaved changes, through the store (atomic, and refused
    /// if the file changed since it was loaded: R7, R8). A household that is saved stays open and clean.
    ///
    /// # Errors
    /// No data root, a household held in memory only, or the first household the store refuses to write. Households
    /// saved are saved and stay so; [`Session::save_partly`] lists them along with every failure.
    pub fn save(&self, only: Option<&str>) -> Result<Vec<SavedHousehold>, OpError> {
        let (saved, mut failed) = self.save_partly(only)?;
        if failed.is_empty() { Ok(saved) } else { Err(failed.remove(0).error) }
    }

    /// As [`Session::save`], but every household is tried: gives the ones saved and each failure; a household that
    /// failed stays unsaved.
    ///
    /// # Errors
    /// No data root, or a household that is unknown or held in memory only, before anything is written.
    pub(crate) fn save_partly(
        &self,
        only: Option<&str>,
    ) -> Result<(Vec<SavedHousehold>, Vec<HouseholdFailure>), OpError> {
        let _writer = self.writer();
        let store = self.inner.store.as_ref().ok_or(OpError::NoDataRoot)?;
        let ids: Vec<String> = {
            let state = self.lock();
            match only {
                Some(id) => {
                    let open = state.open.get(id).ok_or_else(|| {
                        OpError::BadArgs(format!("the household {id:?} has no changes in this session to save"))
                    })?;
                    if open.held {
                        return Err(OpError::BadArgs(format!(
                            "the household {id:?} is held in memory only and is never saved"
                        )));
                    }
                    vec![id.to_owned()]
                }
                None => state.open.iter().filter(|(_, o)| o.dirty() && !o.held).map(|(id, _)| id.clone()).collect(),
            }
        };
        let mut saved = Vec::new();
        let mut failed = Vec::new();
        for id in ids {
            // Copy what is to be written and write with the state lock released; the writer lock keeps others out.
            let (household, base, version) = match self.lock().open.get(&id) {
                Some(open) => (open.household.clone(), open.base.clone(), open.version),
                None => continue,
            };
            let result = match store.save_checked(&household, base.as_ref(), &|h| validate_household(h)) {
                Ok(result) => result,
                Err(e) => {
                    failed.push(HouseholdFailure { household: id, error: e.into() });
                    continue;
                }
            };
            if let Some(open) = self.lock().open.get_mut(&id) {
                open.base = Some(result.hash);
                open.saved = version;
            }
            saved.push(SavedHousehold { household: id, written: result.written, warnings: result.warnings });
        }
        Ok((saved, failed))
    }

    /// Writes the figures files changed since they were last saved (§8.1), each atomically, or removes the file of a
    /// year with no figure changed any more. A file that is not what the session found when it first changed it is
    /// refused with `changed_on_disk` (R8). Every year is tried; those saved stay saved.
    ///
    /// # Errors
    /// No data root, a file that changed on disk, or the store refuses a write: the first failure.
    pub fn save_figures(&self) -> Result<Vec<SavedFigures>, OpError> {
        let (saved, mut failed) = self.save_figures_partly();
        if failed.is_empty() { Ok(saved) } else { Err(failed.remove(0).error) }
    }

    /// As [`Session::save_figures`], giving back the files saved along with every failure. A year that fails stays
    /// unsaved and does not stop the others.
    pub(crate) fn save_figures_partly(&self) -> (Vec<SavedFigures>, Vec<FiguresFailure>) {
        let _writer = self.writer();
        let dirty: Vec<((String, i32), FigEdit)> =
            self.lock().figures.iter().filter(|(_, e)| e.dirty()).map(|(k, e)| (k.clone(), e.clone())).collect();
        let mut saved = Vec::new();
        let mut failed = Vec::new();
        let Some(store) = self.inner.store.as_ref() else {
            let failures = dirty
                .into_iter()
                .map(|((pack, tax_year), _)| FiguresFailure { pack, tax_year, error: OpError::NoDataRoot })
                .collect();
            return (saved, failures);
        };
        for ((pack, tax_year), edit) in dirty {
            let on_disk = match store.figures_files(&pack).map_err(OpError::from) {
                Ok(files) => Self::year_value(&files, tax_year),
                Err(e) => Err(e),
            };
            let written = match on_disk {
                Ok(on_disk) if on_disk != edit.disk => {
                    Err(OpError::Store(retirecraft_store::StoreError::ChangedOnDisk {
                        path: self.figures_path(&pack, tax_year),
                    }))
                }
                Ok(_) => store.save_figures(&pack, tax_year, edit.now.as_ref()).map_err(OpError::from),
                Err(e) => Err(e),
            };
            if let Err(error) = written {
                failed.push(FiguresFailure { pack, tax_year, error });
                continue;
            }
            if let Some(entry) = self.lock().figures.get_mut(&(pack.clone(), tax_year)) {
                entry.disk = edit.now.clone();
            }
            saved.push(SavedFigures { pack, tax_year, exists: edit.now.is_some() });
        }
        (saved, failed)
    }

    /// The writer lock, recovered as [`Session::lock`] is.
    fn writer(&self) -> MutexGuard<'_, ()> {
        self.inner.writer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state lock, recovered if a thread panicked while holding it: the state changes only by whole swaps under the
    /// lock, so what a panic leaves is a state that was valid.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
