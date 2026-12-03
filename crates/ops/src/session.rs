//! The session an operation runs in (docs/07 §9.1): the data root, and households held in memory only.

use std::collections::BTreeMap;
use std::path::Path;

use retirecraft_core::model::household::Household;
use retirecraft_store::{FiguresFile, Store};

use crate::error::OpError;

/// What operations read and write. The GUI holds one for the window; the CLI makes one per run.
#[derive(Debug, Default)]
pub struct Session {
    store: Option<Store>,
    /// Households kept in memory and never saved, such as a sample shown in screenshot mode. They are found before the
    /// data root's.
    held: BTreeMap<String, Household>,
}

impl Session {
    /// A session over the households in `store`.
    pub fn new(store: Store) -> Self {
        Session { store: Some(store), held: BTreeMap::new() }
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

    /// Keeps `household` in memory under its id, in place of any file of that id. Nothing is written.
    pub fn hold(&mut self, household: Household) {
        self.held.insert(household.id.clone(), household);
    }

    /// The user's figures files for the pack `pack` (§8.1). A session with no data root has none, so a run uses the
    /// built-in figures.
    pub(crate) fn figures_files(&self, pack: &str) -> Result<Vec<FiguresFile>, OpError> {
        match &self.store {
            Some(store) => Ok(store.figures_files(pack)?),
            None => Ok(Vec::new()),
        }
    }

    /// The household `id`: one held in memory, else the data root's file.
    pub(crate) fn household(&self, id: &str) -> Result<Household, OpError> {
        if let Some(held) = self.held.get(id) {
            return Ok(held.clone());
        }
        let store = self.store.as_ref().ok_or(OpError::NoDataRoot)?;
        Ok(store.load(id)?.household)
    }
}
