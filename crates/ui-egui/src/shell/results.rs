//! The results of the operations the shell calls, as typed structs that mirror the ops result schemas (docs/07 §11.7
//! C2). A result that no longer matches is a test failure in `tests/it/shell.rs`, not a surprise at run time.

use retirecraft_ops::OpError;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Reads an operation's result as `T`.
///
/// # Errors
/// The result does not have `T`'s shape: a bug, reported as `internal`.
pub fn read<T: DeserializeOwned>(result: Value) -> Result<T, OpError> {
    serde_json::from_value(result).map_err(|e| OpError::Internal(e.to_string()))
}

/// One scenario of `list_scenarios`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ScenarioRow {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// `list_scenarios`.
#[derive(Clone, Debug, Deserialize)]
pub struct Scenarios {
    /// The household's scenarios, in its order.
    pub scenarios: Vec<ScenarioRow>,
}

/// The pack and tax year of a figures file a replay changed.
#[derive(Clone, Debug, Deserialize)]
pub struct FiguresRef {
    /// The pack's id.
    pub pack: String,
    /// The tax year.
    pub tax_year: i32,
}

/// `undo` and `redo`: the operation replayed and what it changed.
#[derive(Clone, Debug, Deserialize)]
pub struct Replayed {
    /// The name of the operation undone or redone.
    pub operation: String,
    /// The household it changed, for a change to a household.
    #[serde(default)]
    pub household: Option<String>,
    /// The figures file it changed, for a change to figures.
    #[serde(default)]
    pub figures: Option<FiguresRef>,
}

/// What `session_status` reports unsaved.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Dirty {
    /// The households with unsaved changes, by id.
    pub households: Vec<String>,
    /// The figures files with unsaved changes.
    pub figures: Vec<FiguresRef>,
}

/// `session_status`: what is unsaved, and whether there is a change to undo and one to redo.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SessionStatus {
    /// What is unsaved.
    pub dirty: Dirty,
    /// Whether there is a change to undo.
    pub can_undo: bool,
    /// Whether there is a change to redo.
    pub can_redo: bool,
    /// What an undo would undo, when there is one.
    #[serde(default)]
    pub undo_label: Option<Replayed>,
    /// What a redo would redo, when there is one.
    #[serde(default)]
    pub redo_label: Option<Replayed>,
}

impl SessionStatus {
    /// Whether anything is unsaved: a household or a figures file.
    pub fn dirty(&self) -> bool {
        !self.dirty.households.is_empty() || !self.dirty.figures.is_empty()
    }
}

/// One household `save` wrote, or found already written.
#[derive(Clone, Debug, Deserialize)]
pub struct SavedRow {
    /// The household's id.
    pub household: String,
    /// Whether a file was written.
    pub written: bool,
}

/// A warning in an ops result (the `OpWarning` shape).
#[derive(Clone, Debug, Deserialize)]
pub struct OpWarningOut {
    /// The stable code.
    pub code: String,
    /// What it says, in English.
    pub message: String,
    /// The period it arose in, by its index.
    #[serde(default)]
    pub period: Option<usize>,
    /// The person it concerns.
    #[serde(default)]
    pub person: Option<String>,
    /// The account it concerns.
    #[serde(default)]
    pub account: Option<String>,
    /// Its data.
    #[serde(default)]
    pub data: Option<Value>,
}

/// `save`.
#[derive(Clone, Debug, Deserialize)]
pub struct Saved {
    /// The households saved.
    pub saved: Vec<SavedRow>,
    /// The figures files saved, each written or removed. Only a `save` of everything saves figures.
    #[serde(default)]
    pub figures: Vec<FiguresRef>,
    /// What went wrong without stopping the save: `household_not_saved`, `figures_not_saved`.
    #[serde(default)]
    pub warnings: Vec<OpWarningOut>,
}

/// One tax year of `list_figures`.
#[derive(Clone, Debug, Deserialize)]
pub struct FiguresYear {
    /// The tax year.
    pub tax_year: i32,
    /// Its label.
    pub label: String,
    /// The built-in figures' revision.
    pub revision: u32,
    /// Whether the user changed figures of the year.
    pub edited: bool,
}

/// `list_figures`.
#[derive(Clone, Debug, Deserialize)]
pub struct FiguresList {
    /// The pack's id.
    pub pack: String,
    /// The pack's tax years.
    pub years: Vec<FiguresYear>,
}

/// One balance of `list_balances`.
#[derive(Clone, Debug, Deserialize)]
pub struct BalanceRow {
    /// The account.
    pub account: String,
    /// The month the balance was recorded for.
    pub as_of: Month,
}

/// A month, as ops results write one and edits take one.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
}

impl Month {
    /// The month as `YYYY-MM`, the ISO fallback of docs/07 §11.7 C6 until dates are formatted for the locale.
    pub fn iso(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }

    /// The month before: the last month of a span `[start, end)` whose end is this month. `None` for a month that is
    /// not a calendar month.
    ///
    /// Not through `chrono` (AGENTS.md rule 12): as a direct dependency it fails `cargo deny`'s advisories check
    /// (RUSTSEC-2026-0543, unmaintained), and a month has no days, leap years or zones for it to get right.
    pub fn previous(self) -> Option<Month> {
        match self.month {
            1 => Some(Month { year: self.year.checked_sub(1)?, month: 12 }),
            2..=12 => Some(Month { year: self.year, month: self.month - 1 }),
            _ => None,
        }
    }
}

/// `list_balances`.
#[derive(Clone, Debug, Deserialize)]
pub struct Balances {
    /// Every recorded balance, oldest first within each account.
    pub balances: Vec<BalanceRow>,
}
