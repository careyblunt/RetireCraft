//! The session an operation runs in (docs/07 §9.1): the data root, the households open in memory, and the journal of
//! changes made to them.
//!
//! A [`Session`] is a handle: cloning it gives another handle on the same state, so the desktop window, a worker
//! thread and an MCP server all see one model (rule 14). The state sits behind a lock that is held only to read or
//! swap a household, never while a projection runs: a read hands out a copy (a snapshot), so a Monte Carlo run is not
//! blocked by an edit and does not see one half done.
//!
//! Every write goes through [`Session::edit`], which checks the result, swaps it in, and records a [`Entry`] holding
//! the household before and after. `undo` and `redo` replay those entries (§9.1); a new write clears what could be
//! redone. A household that has been edited stays open, with the hash of the file it was loaded from, until it is
//! saved (R7, R8).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use retirecraft_core::Issue;
use retirecraft_core::model::household::Household;
use retirecraft_core::validation::validate_household;
use retirecraft_store::{FiguresFile, FileHash, Store};

use crate::error::OpError;

/// How many changes the journal keeps for undo. The oldest is dropped past this.
pub const JOURNAL_LIMIT: usize = 200;

/// One journalled change: enough to undo it and to redo it.
#[derive(Debug, Clone)]
struct Entry {
    /// The operation that made it.
    op: &'static str,
    /// The household it changed.
    household: String,
    /// The household before the change.
    before: Household,
    /// The household after it.
    after: Household,
}

/// A household open in the session.
#[derive(Debug, Clone)]
struct Open {
    household: Household,
    /// The hash of the file as it was loaded or last saved; `None` for a household with no file yet (R8).
    base: Option<FileHash>,
    /// Held in memory only: never saved.
    held: bool,
    /// Changed since it was loaded or saved.
    dirty: bool,
}

#[derive(Debug, Default)]
struct State {
    open: BTreeMap<String, Open>,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

#[derive(Debug, Default)]
struct Inner {
    store: Option<Store>,
    state: Mutex<State>,
}

/// What an undo or a redo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replayed {
    /// The operation that was undone or redone.
    pub op: &'static str,
    /// The household it changed.
    pub household: String,
}

/// What a save did to one household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHousehold {
    /// The household's id.
    pub household: String,
    /// Whether a file was written: false when the file already held these bytes.
    pub written: bool,
    /// Things that went wrong without stopping the save.
    pub warnings: Vec<String>,
}

/// What operations read and write. The GUI holds one for the window; the CLI makes one per run. Clones share state.
#[derive(Debug, Clone, Default)]
pub struct Session {
    inner: Arc<Inner>,
}

impl Session {
    /// A session over the households in `store`.
    pub fn new(store: Store) -> Self {
        Session { inner: Arc::new(Inner { store: Some(store), state: Mutex::default() }) }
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
    /// written.
    ///
    /// # Errors
    /// The session's lock was poisoned by a panic on another thread.
    pub fn hold(&self, household: Household) -> Result<(), OpError> {
        let mut state = self.lock()?;
        let id = household.id.clone();
        state.open.insert(id, Open { household, base: None, held: true, dirty: false });
        Ok(())
    }

    /// Whether any open household has changes that are not saved.
    ///
    /// # Errors
    /// The session's lock was poisoned.
    pub fn is_dirty(&self) -> Result<bool, OpError> {
        Ok(self.lock()?.open.values().any(|open| open.dirty && !open.held))
    }

    /// The ids of the households with unsaved changes.
    ///
    /// # Errors
    /// The session's lock was poisoned.
    pub fn dirty_households(&self) -> Result<Vec<String>, OpError> {
        Ok(self.lock()?.open.iter().filter(|(_, open)| open.dirty && !open.held).map(|(id, _)| id.clone()).collect())
    }

    /// Whether there is a change to undo, and whether there is one to redo.
    ///
    /// # Errors
    /// The session's lock was poisoned.
    pub fn can_undo_redo(&self) -> Result<(bool, bool), OpError> {
        let state = self.lock()?;
        Ok((!state.undo.is_empty(), !state.redo.is_empty()))
    }

    /// The user's figures files for the pack `pack` (§8.1). A session with no data root has none, so a run uses the
    /// built-in figures.
    pub(crate) fn figures_files(&self, pack: &str) -> Result<Vec<FiguresFile>, OpError> {
        match &self.inner.store {
            Some(store) => Ok(store.figures_files(pack)?),
            None => Ok(Vec::new()),
        }
    }

    /// A snapshot of the household `id`: the open one with its unsaved changes, else the data root's file.
    ///
    /// # Errors
    /// No such household, or its file does not read.
    pub fn household(&self, id: &str) -> Result<Household, OpError> {
        let state = self.lock()?;
        if let Some(open) = state.open.get(id) {
            return Ok(open.household.clone());
        }
        let store = self.inner.store.as_ref().ok_or(OpError::NoDataRoot)?;
        Ok(store.load(id)?.household)
    }

    /// Applies one change to the household `id` and journals it. `change` works on a copy; if it fails, or leaves the
    /// household with a problem it did not have before (country-free checks, §5.2), nothing is swapped in and nothing
    /// is journalled.
    pub(crate) fn edit<R>(
        &self,
        op: &'static str,
        id: &str,
        change: impl FnOnce(&mut Household) -> Result<R, OpError>,
    ) -> Result<R, OpError> {
        let mut state = self.lock()?;
        if !state.open.contains_key(id) {
            let store = self.inner.store.as_ref().ok_or(OpError::NoDataRoot)?;
            let loaded = store.load(id)?;
            state.open.insert(
                id.to_owned(),
                Open { household: loaded.household, base: Some(loaded.hash), held: false, dirty: false },
            );
        }
        let open = state.open.get(id).ok_or_else(|| OpError::Internal("an open household is missing".to_owned()))?;
        let before = open.household.clone();
        let mut after = before.clone();
        let result = change(&mut after)?;
        let known = validate_household(&before);
        let new: Vec<Issue> = validate_household(&after)
            .into_iter()
            .filter(|issue| !known.iter().any(|k| k.code == issue.code && k.path == issue.path))
            .collect();
        if !new.is_empty() {
            return Err(OpError::Invalid(new));
        }
        if after == before {
            return Ok(result);
        }
        if let Some(open) = state.open.get_mut(id) {
            open.household = after.clone();
            open.dirty = true;
        }
        state.redo.clear();
        state.undo.push(Entry { op, household: id.to_owned(), before, after });
        if state.undo.len() > JOURNAL_LIMIT {
            state.undo.remove(0);
        }
        Ok(result)
    }

    /// Undoes the latest change.
    ///
    /// # Errors
    /// [`OpError::NothingToUndo`] when the journal is empty.
    pub fn undo(&self) -> Result<Replayed, OpError> {
        let mut state = self.lock()?;
        let entry = state.undo.pop().ok_or(OpError::NothingToUndo)?;
        let replayed = Replayed { op: entry.op, household: entry.household.clone() };
        if let Some(open) = state.open.get_mut(&entry.household) {
            open.household = entry.before.clone();
            open.dirty = true;
        }
        state.redo.push(entry);
        Ok(replayed)
    }

    /// Redoes the change last undone.
    ///
    /// # Errors
    /// [`OpError::NothingToRedo`] when nothing has been undone since the last write.
    pub fn redo(&self) -> Result<Replayed, OpError> {
        let mut state = self.lock()?;
        let entry = state.redo.pop().ok_or(OpError::NothingToRedo)?;
        let replayed = Replayed { op: entry.op, household: entry.household.clone() };
        if let Some(open) = state.open.get_mut(&entry.household) {
            open.household = entry.after.clone();
            open.dirty = true;
        }
        state.undo.push(entry);
        Ok(replayed)
    }

    /// Writes the household `only`, or every household with unsaved changes, through the store (atomic, and refused
    /// if the file changed since it was loaded: R7, R8). A household that is saved stays open and clean.
    ///
    /// # Errors
    /// No data root, a household held in memory only, or the store refuses the write. Households saved before the
    /// failing one stay saved.
    pub fn save(&self, only: Option<&str>) -> Result<Vec<SavedHousehold>, OpError> {
        let store = self.inner.store.as_ref().ok_or(OpError::NoDataRoot)?;
        let mut state = self.lock()?;
        let ids: Vec<String> = match only {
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
            None => state.open.iter().filter(|(_, open)| open.dirty && !open.held).map(|(id, _)| id.clone()).collect(),
        };
        let mut saved = Vec::new();
        for id in ids {
            let Some(open) = state.open.get_mut(&id) else { continue };
            let result = store.save_checked(&open.household, open.base.as_ref(), &|h| validate_household(h))?;
            open.base = Some(result.hash);
            open.dirty = false;
            saved.push(SavedHousehold { household: id, written: result.written, warnings: result.warnings });
        }
        Ok(saved)
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, OpError> {
        self.inner.state.lock().map_err(|_| OpError::Internal("the session's lock was poisoned".to_owned()))
    }
}
