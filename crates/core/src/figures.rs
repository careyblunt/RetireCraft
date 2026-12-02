//! Figures: the rates, thresholds and limits of each tax year, with their sources (docs/07 §6.4).
//! Seam-owned. An `index_to` helper (Appendix A, `presets.rs`) arrives with the first pack that
//! indexes figures, in M2.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::issue::Issue;
use crate::pack_data::PackData;
use crate::time::{Date, YearMonth};

/// Where a rule or figure comes from: document, section and the date it was read (§6.4, R18).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    /// The document's title.
    pub document: String,
    /// The section within it.
    pub section: String,
    /// A link, where there is one.
    pub url: Option<String>,
    /// The date it was read.
    pub read: Date,
}

/// A pack's name for one figure, such as `"<pack>.basic_rate"` (§6.4).
pub type FigureId = String;

/// The value of one figure (§6.4). Defined in the seam PR (#23).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum FigureValue {
    /// An amount of money.
    Amount(f64),
    /// A rate or share, as a fraction.
    Rate(f64),
    /// An age in years and months.
    Age {
        /// Whole years.
        years: u8,
        /// Further months.
        months: u8,
    },
    /// A month.
    Date(YearMonth),
}

/// One tax year's built-in figures (§6.4): a frozen function per year, corrected only by raising
/// `revision` (R4).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Figures {
    /// The pack's id.
    pub pack: &'static str,
    /// The year the tax year starts in.
    pub tax_year: i32,
    /// Raised to correct an error in a published year.
    pub revision: u32,
    /// The sources of every figure.
    pub sources: Vec<Citation>,
    /// The figures, in the pack's own shape.
    pub data: PackData,
}

/// Law already made for a future year with no full figures yet (§6.4). Not an estimate, and not
/// indexed.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ScheduledChange {
    /// The first tax year it applies to.
    pub from_tax_year: i32,
    /// The figure it sets.
    pub figure: FigureId,
    /// The value.
    pub value: FigureValue,
    /// The law that makes it.
    pub source: Citation,
}

/// The figures a user changed, parsed from their figures file (§8.2). Only the pack reads the
/// contents. Defined in the seam PR (#23).
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct FigureOverrides {
    /// For each tax year changed, the changed figures and the built-in revision each was changed
    /// from, in the pack's own shape.
    pub years: BTreeMap<i32, PackData>,
}

/// What a run uses: every known year, the scheduled changes, and the user's overrides already
/// applied (§6.4).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FiguresTimeline {
    /// The known years, by the year each tax year starts in.
    pub known: BTreeMap<i32, Figures>,
    /// Law made for later years.
    pub scheduled: Vec<ScheduledChange>,
    /// True when the user's overrides changed anything.
    pub edited: bool,
}

/// A pack's figures: its built-in years and the parser for a user's file (§6.4).
pub trait FiguresSource: Send + Sync {
    /// The tax years with built-in figures.
    fn built_in_years(&self) -> &[i32];
    /// One year's built-in figures.
    fn built_in(&self, tax_year: i32) -> Option<Figures>;
    /// Law already made for years with no full figures yet.
    fn scheduled(&self) -> &[ScheduledChange];
    /// Reads a user's figures file (§8.2).
    fn parse_overrides(&self, text: &str) -> Result<FigureOverrides, Vec<Issue>>;
}
