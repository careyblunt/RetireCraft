//! What can go wrong in an operation (docs/07 §9.1): one enum with a stable code for each kind, and English text for
//! the CLI and MCP. The GUI translates by code.

use retirecraft_core::Issue;
use retirecraft_core::model::assumptions::{Assumption, NotEntered, RunKind};
use retirecraft_store::StoreError;
use serde_json::{Value, json};

/// An operation failed.
#[derive(Debug, thiserror::Error)]
pub enum OpError {
    /// No operation has that name.
    #[error("there is no operation `{0}`")]
    UnknownOp(String),
    /// The arguments do not match the operation's schema.
    #[error("the arguments are not valid: {0}")]
    BadArgs(String),
    /// The household could not be read, or no household has that id.
    #[error("{0}")]
    Store(StoreError),
    /// The operation needs the data root, and this session has none.
    #[error("there is no data folder to read households from")]
    NoDataRoot,
    /// The household has no scenario of that id.
    #[error("the household {household:?} has no scenario {scenario:?}; its scenarios are: {known}")]
    NoScenario {
        /// The household's id.
        household: String,
        /// The scenario asked for.
        scenario: String,
        /// The ids it has, comma-separated.
        known: String,
    },
    /// The household plans under a pack this build does not have.
    #[error("the household plans under the pack {0:?}, which this build does not have")]
    UnknownPack(String),
    /// The pack is in this build, but the core refused its field schemas (#428): each problem with its code and path.
    #[error("the pack {pack:?} is in this build but can't be used, for its field schemas have problems: {}", describe(.issues))]
    PackRefused {
        /// The pack's id.
        pack: String,
        /// What the core found.
        issues: Vec<Issue>,
    },
    /// The household's currency is not an ISO 4217 code this build knows.
    #[error("the household's currency {0:?} is not a currency this build knows")]
    UnknownCurrency(String),
    /// The household and scenario cannot be projected: each problem with its path.
    #[error("the plan can't be projected: {}", describe(.0))]
    Invalid(Vec<Issue>),
    /// There is no change to undo.
    #[error("there is nothing to undo")]
    NothingToUndo,
    /// There is no undone change to redo.
    #[error("there is nothing to redo")]
    NothingToRedo,
    /// The operation is in the catalogue (§9.2) and is not built yet. Nothing was done: an empty file or a made-up
    /// result would pass as success (rule 15).
    #[error("`{op}` is not available yet: {until}")]
    NotYet {
        /// The operation.
        op: &'static str,
        /// What it waits for, in English.
        until: &'static str,
    },
    /// A file to import is not what it should be: too large, not text, or not in the format. The problem is named by
    /// line and column, never by what the file holds.
    #[error("the file cannot be imported: {0}")]
    BadImport(StoreError),
    /// The caller cancelled the run.
    #[error("the run was cancelled")]
    Cancelled,
    /// The engine gave an amount that is not a number. This is a bug, reported rather than shown as a result.
    #[error("the projection gave an amount that is not a number in tax year {0}; this is a bug in RetireCraft")]
    NotFinite(i32),
    /// The engine gave a value that is not a number, somewhere other than in a tax year's amounts. This is a bug too.
    #[error("the run gave a value that is not a number in {0}; this is a bug in RetireCraft")]
    NotFiniteAt(String),
    /// Something in RetireCraft itself failed, such as writing a result as JSON. This is a bug, not the caller's.
    #[error("{0}; this is a bug in RetireCraft")]
    Internal(String),
    /// One of a `what_if`'s edits was refused, so the whole call was: the edit's index in `edits`, its operation, and
    /// its own error, whose code and problems this one gives.
    #[error("edits[{index}] (`{op}`) was refused: {error}")]
    InEdit {
        /// The edit's index in `edits`, from 0.
        index: usize,
        /// Its operation.
        op: String,
        /// Why it was refused.
        error: Box<OpError>,
    },
    /// An entry of a `what_if`'s `edits` is not an edit it can apply to its copy, such as `save`, `undo`, a read, or a
    /// removal without `confirm: true`.
    #[error("edits[{index}] (`{op}`) {why}")]
    NotAnEdit {
        /// The entry's index in `edits`, from 0.
        index: usize,
        /// Its operation.
        op: String,
        /// Why, in English.
        why: &'static str,
    },
    /// A household of that id is already in the data folder, or held in the session (`create_household`,
    /// `create_sample`, `duplicate_household` with an `id`).
    #[error("there is already a household with the id {0:?}")]
    Exists(String),
    /// The household has changes in this session that are not saved, and the operation would lose them: deleting it
    /// or restoring a snapshot over it. Nothing was done.
    #[error(
        "the household {0:?} has changes in this session that are not saved; save them first, or pass `discard_unsaved: true` with `confirm: true` to lose them"
    )]
    Unsaved(String),
    /// The household is held in memory only (the window's sample before a data folder is chosen), so it has no file
    /// to delete or restore.
    #[error("the household {0:?} is held in memory only and has no file")]
    Held(String),
    /// The pack has no region of that id, or needs one and none was given.
    #[error("the pack {pack:?} has no region {region:?}; its regions are: {known}")]
    UnknownRegion {
        /// The pack.
        pack: String,
        /// The region asked for; empty when none was given.
        region: String,
        /// The ids it has, comma-separated; `none` for a pack with no regions.
        known: String,
    },
    /// No sample household has that id in this build.
    #[error("there is no sample household {sample:?}; the samples are: {known}")]
    UnknownSample {
        /// The id asked for.
        sample: String,
        /// The ids there are, comma-separated; `none` when the build has none.
        known: String,
    },
    /// The household has no snapshot of that number.
    #[error("the household {household:?} has no snapshot {snapshot}")]
    NoSnapshot {
        /// The household.
        household: String,
        /// The snapshot asked for.
        snapshot: u64,
    },
    /// `set_figures` was given a value for a figure the pack says may not be changed, such as one it works out from
    /// other figures (#117). Nothing was changed.
    #[error(
        "the figure {figure:?} of the pack {pack:?} can't be changed: the pack sets it, for example from other figures"
    )]
    NotEditable {
        /// The pack.
        pack: String,
        /// The figure, by its name in a year's data.
        figure: String,
    },
    /// `check_figures` was given a figures file whose name names one pack (`<pack>-<year>.yaml`) and a `pack` that is
    /// another. Nothing was checked.
    #[error("the figures file {file:?} is named for the pack {named:?}, not {pack:?}")]
    PackMismatch {
        /// The pack given.
        pack: String,
        /// The file's name.
        file: String,
        /// The pack its name gives.
        named: String,
    },
    /// A run needs an assumption the scenario has not entered (§11.8, #401): inflation, a used tier's return or
    /// volatility, or the correlation. Nothing was run. [`OpError::data`] gives `{assumption, run}`.
    #[error("{} can't run until the scenario's {} is entered", run_name(*run), assumption.path())]
    NotEntered {
        /// The first assumption the run needs that is not entered; in `data`, its path within the scenario's
        /// assumptions, such as `inflation` or `returns.moderate`.
        assumption: Assumption,
        /// The run refused; in `data`, `projection`, `monte_carlo` or `backtest`.
        run: RunKind,
    },
    /// `save` wrote nothing, and a household or figures year failed (#250). The code is the first failure's; the text
    /// and [`OpError::data`] name every failure, households first.
    #[error("nothing was saved: {}", list_failures(first, rest))]
    NotSaved {
        /// The first failure.
        first: Box<SaveFailure>,
        /// Every other failure, in the order they happened.
        rest: Vec<SaveFailure>,
    },
}

/// A household or figures year that `save` could not write, with why.
#[derive(Debug)]
pub enum SaveFailure {
    /// A household.
    Household {
        /// Its id.
        household: String,
        /// Why it was not written.
        error: OpError,
    },
    /// A year of a pack's figures.
    Figures {
        /// The pack.
        pack: String,
        /// The tax year.
        tax_year: i32,
        /// Why it was not written.
        error: OpError,
    },
}

impl SaveFailure {
    /// Why it was not written.
    pub fn error(&self) -> &OpError {
        match self {
            SaveFailure::Household { error, .. } | SaveFailure::Figures { error, .. } => error,
        }
    }

    /// `{household, code}` or `{pack, tax_year, code}`: the shape of a `failed` entry in `save`'s warnings.
    fn to_json(&self) -> Value {
        match self {
            SaveFailure::Household { household, error } => json!({ "household": household, "code": error.code() }),
            SaveFailure::Figures { pack, tax_year, error } => {
                json!({ "pack": pack, "tax_year": tax_year, "code": error.code() })
            }
        }
    }
}

impl std::fmt::Display for SaveFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let error = self.error();
        // The code is said once: some texts, such as the store's `changed_on_disk`, already start with it.
        let text = error.to_string();
        let code = error.code();
        let why = if text.starts_with(&format!("{code}:")) { text } else { format!("{text} ({code})") };
        match self {
            SaveFailure::Household { household, .. } => write!(f, "the household {household:?}: {why}"),
            SaveFailure::Figures { pack, tax_year, .. } => write!(f, "the figures of {pack:?} for {tax_year}: {why}"),
        }
    }
}

/// One failure as it is; more than one numbered, `1) … 2) …`, since a failure's own text may hold `;`.
fn list_failures(first: &SaveFailure, rest: &[SaveFailure]) -> String {
    if rest.is_empty() {
        return first.to_string();
    }
    let numbered: Vec<String> =
        std::iter::once(first).chain(rest).enumerate().map(|(i, failure)| format!("{}) {failure}", i + 1)).collect();
    numbered.join(" ")
}

/// The English name of a run kind.
fn run_name(run: RunKind) -> &'static str {
    match run {
        RunKind::Projection => "the projection",
        RunKind::MonteCarlo => "Monte Carlo",
        RunKind::Backtest => "the back-test",
    }
}

impl From<NotEntered> for OpError {
    fn from(refused: NotEntered) -> Self {
        OpError::NotEntered { assumption: refused.assumption, run: refused.run }
    }
}

/// A store refusal of a household's checks is the operation's own `invalid_plan`, with the problems.
impl From<StoreError> for OpError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Invalid(issues) => OpError::Invalid(issues),
            other => OpError::Store(other),
        }
    }
}

impl OpError {
    /// The stable code, for scripts, MCP clients and the GUI's translations.
    pub fn code(&self) -> &'static str {
        match self {
            OpError::UnknownOp(_) => "unknown_operation",
            OpError::BadArgs(_) => "bad_arguments",
            OpError::Store(StoreError::NotFound { .. }) => "household_not_found",
            OpError::Store(StoreError::BadId(_)) => "bad_household_id",
            OpError::Store(StoreError::ChangedOnDisk { .. }) => "changed_on_disk",
            OpError::Store(StoreError::NewerSchema { .. }) => "newer_schema",
            OpError::Store(StoreError::Locked { .. }) => "locked",
            OpError::Store(_) => "store",
            OpError::NoDataRoot => "no_data_root",
            OpError::NoScenario { .. } => "scenario_not_found",
            OpError::UnknownPack(_) => "unknown_pack",
            OpError::PackRefused { .. } => "pack_refused",
            OpError::UnknownCurrency(_) => "unknown_currency",
            OpError::Invalid(_) => "invalid_plan",
            OpError::NothingToUndo => "nothing_to_undo",
            OpError::NothingToRedo => "nothing_to_redo",
            OpError::NotYet { .. } => "not_yet",
            OpError::BadImport(_) => "import_invalid",
            OpError::Cancelled => "cancelled",
            OpError::NotFinite(_) => "not_finite",
            OpError::NotFiniteAt(_) => "not_finite",
            OpError::Internal(_) => "internal",
            OpError::InEdit { error, .. } => error.code(),
            OpError::NotAnEdit { .. } => "not_an_edit",
            OpError::Exists(_) => "household_exists",
            OpError::Unsaved(_) => "unsaved_changes",
            OpError::Held(_) => "household_held",
            OpError::UnknownRegion { .. } => "unknown_region",
            OpError::UnknownSample { .. } => "unknown_sample",
            OpError::NoSnapshot { .. } => "snapshot_not_found",
            OpError::NotEditable { .. } => "figure_not_editable",
            OpError::PackMismatch { .. } => "figures_pack_mismatch",
            OpError::NotEntered { .. } => "assumption_not_entered",
            OpError::NotSaved { first, .. } => first.error().code(),
        }
    }

    /// What the error names beyond its code and text, for the MCP server's structured result: for
    /// [`OpError::NotSaved`], `{failures}`, one entry per failure; for [`OpError::NotEntered`], `{assumption, run}`;
    /// `None` for every other error.
    pub fn data(&self) -> Option<Value> {
        match self {
            OpError::NotEntered { assumption, run } => {
                Some(json!({ "assumption": assumption.path(), "run": run.code() }))
            }
            OpError::NotSaved { first, rest } => {
                let failures: Vec<Value> =
                    std::iter::once(first.as_ref()).chain(rest).map(SaveFailure::to_json).collect();
                Some(json!({ "failures": failures }))
            }
            _ => None,
        }
    }

    /// The problems behind an [`OpError::Invalid`] or an [`OpError::PackRefused`], or behind an edit refused with one; empty
    /// for every other error.
    pub fn issues(&self) -> &[Issue] {
        match self {
            OpError::Invalid(issues) | OpError::PackRefused { issues, .. } => issues,
            OpError::InEdit { error, .. } => error.issues(),
            OpError::NotSaved { first, .. } => first.error().issues(),
            _ => &[],
        }
    }

    /// The index in a `what_if`'s `edits` of the entry that refused the call; `None` for every other error.
    pub fn edit_index(&self) -> Option<usize> {
        match self {
            OpError::InEdit { index, .. } | OpError::NotAnEdit { index, .. } => Some(*index),
            OpError::NotSaved { first, .. } => first.error().edit_index(),
            _ => None,
        }
    }
}

fn describe(issues: &[Issue]) -> String {
    let lines: Vec<String> = issues
        .iter()
        .map(|issue| {
            if issue.path.is_empty() {
                format!("{} ({})", issue.message, issue.code)
            } else {
                format!("{}: {} ({})", issue.path, issue.message, issue.code)
            }
        })
        .collect();
    lines.join("; ")
}
