//! Figures: the rates, thresholds and limits of each tax year, with their sources (docs/07 §6.4).
//! Seam-owned. An `index_to` helper (Appendix A, `presets.rs`) arrives with the first pack that
//! indexes figures, in M2. [`figures_timeline`] builds what a run uses from a pack's built-in
//! years and the user's overrides (#55).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::issue::{Issue, Warning};
use crate::model::assumptions::{Assumption, PerTier};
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

/// How a pack fills the tax years after its last built-in one (§6.4, #57). Written as `indexed` or
/// `held`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaterYears {
    /// The last known year's figures, indexed for inflation: the rule of §6.4.
    Indexed,
    /// The last known year's figures, unchanged.
    Held,
}

/// How one figure moves in the years after the last built-in one (§6.4, #117). Written with a
/// `kind` of `indexed`, `held`, `scaled`, `derived` or `never`.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FigureIndexing {
    /// Raised each year by an index. `by` is the pack's code for the index, an opaque string the
    /// pack explains.
    Indexed {
        /// The index's code.
        by: String,
    },
    /// Carried unchanged; only a scheduled change moves it.
    Held,
    /// Set as a multiple of another figure, so it follows that figure once that one has moved.
    Scaled {
        /// The figure it follows, by its name in a year's data.
        of: String,
        /// The multiple.
        factor: f64,
    },
    /// Worked out from other figures in every year, so it is never set on its own.
    Derived {
        /// The figures it is worked out from, by their names in a year's data.
        from: Vec<String>,
    },
    /// Not carried into later years.
    Never,
}

/// What one figure's value measures, so the Figures screen can write it (§6.4, #224). Written as
/// `money`, `rate`, `count`, `age`, `months`, `years`, `rate_schedule` or `tax_year`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FigureUnit {
    /// An amount of money, in the pack's currency.
    Money,
    /// A rate or share, as a fraction.
    Rate,
    /// A number of things.
    Count,
    /// An age in years and months.
    Age,
    /// A number of months.
    Months,
    /// A number of years.
    Years,
    /// A schedule of rates, each row starting at an amount of money; its shape is the pack's.
    RateSchedule,
    /// A tax year, by the year it starts in.
    TaxYear,
}

/// What a pack says about one of its figures (§6.4, #117, #224): its label and unit, how it moves
/// in later years and whether a user's figures file may change it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FigureInfo {
    /// The pack's label for it, in English, which is its translation key (rule 16).
    pub label: String,
    /// What its value measures.
    pub unit: FigureUnit,
    /// How it moves in later years.
    pub indexing: FigureIndexing,
    /// Whether the user may change it; a derived figure is not.
    pub editable: bool,
}

/// The source of a pack's cited default (§11.8, #401): the pack's id for it, as its rules document
/// lists it, the document's title, and the figures year the default belongs to.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultSource {
    /// The pack's id for the source.
    pub id: &'static str,
    /// The source's title, as the pack's rules document names it.
    pub title: &'static str,
    /// The figures year the default belongs to.
    pub figures_year: i32,
}

/// One of a pack's cited default assumptions (§11.8, #401): a value and where it comes from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct CitedDefault {
    /// The value, as the assumption holds it: a yearly rate as a fraction, the one correlation of
    /// every pair of tiers, or a share as a fraction.
    pub value: f64,
    /// Where it comes from.
    pub source: DefaultSource,
}

/// A pack's cited default assumptions for one figures year (§11.8, #401). `None` where the pack has
/// no default, and the assumption starts not entered.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct DefaultAssumptions {
    /// Yearly inflation.
    pub inflation: Option<CitedDefault>,
    /// Each tier's mean yearly return.
    pub returns: PerTier<Option<CitedDefault>>,
    /// Each tier's volatility.
    pub volatility: PerTier<Option<CitedDefault>>,
    /// One correlation for every pair of tiers.
    pub correlation: Option<CitedDefault>,
    /// The share of a couple's spending that continues after the first death (#431).
    pub survivor_expense_factor: Option<CitedDefault>,
}

impl DefaultAssumptions {
    /// The default for `assumption`, if the pack has one.
    pub fn get(&self, assumption: Assumption) -> Option<&CitedDefault> {
        match assumption {
            Assumption::Inflation => self.inflation.as_ref(),
            Assumption::Return(t) => self.returns.get(t).as_ref(),
            Assumption::Volatility(t) => self.volatility.get(t).as_ref(),
            Assumption::Correlation => self.correlation.as_ref(),
            Assumption::SurvivorExpenseFactor => self.survivor_expense_factor.as_ref(),
        }
    }
}

/// A pack's cited default life expectancy age for a person (§11.8, #401): the whole age the plan
/// runs to, and where it comes from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeExpectancyDefault {
    /// The age.
    pub age: u8,
    /// Where it comes from.
    pub source: DefaultSource,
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
    /// How the years after the last known one are filled (#57).
    pub later_years: LaterYears,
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
    /// One year's built-in figures with the user's changes for that year applied (#55). Issues for
    /// a figure the pack doesn't have or a value out of range. A change recorded against a revision
    /// other than `built.revision` keeps the user's value and gives a warning, so the Figures
    /// screen can show both values (§8.2); no warning is needed when the user's value is the
    /// built-in one. Figures not changed come back as the same JSON as in `built.data`, so
    /// [`figures_timeline`] can tell an edit by comparing the two.
    fn apply_overrides(&self, built: &Figures, changes: &PackData) -> Result<(Figures, Vec<Warning>), Vec<Issue>>;
    /// How years after the last built-in year are filled (§6.4, #57).
    fn later_years(&self) -> LaterYears {
        LaterYears::Indexed
    }
    /// The label and unit of the figure named `id` (its name in a year's data), how it moves in
    /// later years and whether the user may change it (#117, #224). `None` for a figure the pack
    /// does not describe.
    fn figure_info(&self, id: &str) -> Option<FigureInfo> {
        let _ = id;
        None
    }
    /// The pack's cited default assumptions for a new plan, for the built-in figures year
    /// `figures_year` (§11.8, #401). They are figures data: they change only with the year's
    /// `revision` (R4). None, the default, for a pack or a year that has none.
    fn default_assumptions(&self, figures_year: i32) -> DefaultAssumptions {
        let _ = figures_year;
        DefaultAssumptions::default()
    }
    /// The pack's cited default life expectancy age for a person born in `birth_year`, for the
    /// built-in figures year `figures_year` (§11.8, #401). `None`, the default, where the pack has
    /// no default for that person.
    fn life_expectancy(&self, figures_year: i32, birth_year: i32) -> Option<LifeExpectancyDefault> {
        let _ = (figures_year, birth_year);
        None
    }
}

/// The figures a run uses (§6.4, #55): every built-in year of `source`, each with that year's
/// changes from `overrides` applied by the pack, the scheduled changes, and how later years are
/// filled. `edited` is true when any change gave a value other than the built-in one. An override
/// for a year with no built-in figures is an issue: later years are indexed or held from the last
/// known one, never invented.
///
/// # Errors
/// Every problem the pack finds in a year's changes, and every year changed that has no built-in
/// figures.
pub fn figures_timeline(
    source: &dyn FiguresSource,
    overrides: &FigureOverrides,
) -> Result<(FiguresTimeline, Vec<Warning>), Vec<Issue>> {
    let mut known = BTreeMap::new();
    let mut issues = Vec::new();
    let mut warnings = Vec::new();
    let mut edited = false;
    for year in source.built_in_years() {
        let Some(built) = source.built_in(*year) else { continue };
        match overrides.years.get(year) {
            None => {
                known.insert(*year, built);
            }
            Some(changes) => match source.apply_overrides(&built, changes) {
                Ok((applied, found)) => {
                    edited |= applied.data != built.data;
                    warnings.extend(found);
                    known.insert(*year, applied);
                }
                Err(found) => issues.extend(found),
            },
        }
    }
    for year in overrides.years.keys().filter(|year| source.built_in(**year).is_none()) {
        issues.push(Issue {
            code: "figures_year_unknown".to_owned(),
            path: format!("years.{year}"),
            message: format!(
                "There are no built-in figures for the tax year starting in {year} to change. Later years are \
                 filled from the last known year."
            ),
            citation: None,
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let timeline =
        FiguresTimeline { known, scheduled: source.scheduled().to_vec(), edited, later_years: source.later_years() };
    Ok((timeline, warnings))
}
