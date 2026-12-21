//! The Figures screen's view model (docs/07 §11.2 "Figures", §11.7 C1): the figures in use for each tax year with
//! built-in figures, each with its label and value as its pack writes them, its tax year, its source and whether the user
//! changed it; the law already made for later years; the check of the user's changes against the built-in revisions;
//! and the drafts that change a figure, take it back to its built-in value, or reset a year (§6.4, §9.2).
//!
//! Plain Rust: no egui. The view turns what the user does into a [`FiguresIntent`], and [`FiguresModel::apply`] carries
//! it out through the shell's one command path (C4, C5). Every label and unit comes from the pack (`info`), so the screen
//! knows no country (P2).
//!
//! Figures belong to a pack, not to a household (§9.2): the what-if mode holds edits of the household alone, so in that
//! mode the screen offers no change and says why.

use super::common::{Outcome, PendingRemoval, Stamp, commit, shell_warning, stamp, warning_text};
use super::data::{WarningItem, args};
use crate::format::{DateOut, date_text, decimal, money, month_text, rate_full};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::sentences::{Context, Said};
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::Session;
use retirecraft_ops::figures::{CHECK_FIGURES, GET_FIGURES, RESET_FIGURES, SET_FIGURES};
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ops::warning::WarningTextOut;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

// ---- the typed results (C2) ----

/// `get_figures`: each tax year with built-in figures, what each figure is, and the law already made for later years.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FiguresOut {
    /// The pack.
    pub pack: String,
    /// Each tax year with built-in figures.
    pub years: Vec<FiguresYearOut>,
    /// Each figure's label, unit, indexing and whether it may be changed, by its id; `None` for one the pack does not
    /// describe.
    pub info: BTreeMap<String, Option<FigureInfoOut>>,
    /// Whether the user's changes give any figure a value other than the built-in one.
    pub edited: bool,
    /// How years after the last built-in one are filled: `indexed` or `held`.
    pub later_years: LaterYearsOut,
    /// The law already made for later years.
    pub scheduled: Vec<ScheduledOut>,
    /// The pack's warnings, such as a change made against an older revision.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

/// One tax year of `get_figures`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FiguresYearOut {
    /// The year the tax year starts in.
    pub tax_year: i32,
    /// The pack's name for the tax year.
    pub label: String,
    /// The built-in figures' revision.
    pub revision: Option<u32>,
    /// The built-in figures, in the pack's shape.
    pub built_in: Option<Value>,
    /// The user's changes, without their revisions; `None` for none.
    pub changes: Option<Value>,
    /// What a run uses.
    pub effective: Value,
    /// Whether what a run uses differs from the built-in figures.
    pub edited: bool,
    /// The sources of the year's figures.
    pub sources: Vec<CitationOut>,
}

/// A source: document, section, link and the date it was read.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CitationOut {
    /// The document.
    pub document: String,
    /// The section within it.
    pub section: String,
    /// A link, where there is one.
    #[serde(default)]
    pub url: Option<String>,
    /// The date it was read.
    pub read: DateOut,
}

/// What a figure measures (§6.4, #224).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// An amount of money.
    Money,
    /// A rate, as a fraction.
    Rate,
    /// A number of things.
    Count,
    /// An age in years and months.
    Age,
    /// A number of months.
    Months,
    /// A number of years.
    Years,
    /// A schedule of rates, in the pack's shape.
    RateSchedule,
    /// A tax year, by the year it starts in.
    TaxYear,
}

/// How a figure moves in later years (§6.4, #117).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IndexingOut {
    /// Raised by an index, by its pack's code.
    Indexed {
        /// The index's code.
        by: String,
    },
    /// Carried unchanged.
    Held,
    /// A multiple of another figure.
    Scaled {
        /// The figure it follows.
        of: String,
        /// The multiple.
        factor: f64,
    },
    /// Worked out from other figures.
    Derived {
        /// The figures it is worked out from.
        from: Vec<String>,
    },
    /// Not carried into later years.
    Never,
}

/// What the pack says of one figure (§6.4, #117, #224).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FigureInfoOut {
    /// The pack's English for it, its translation key.
    pub label: String,
    /// What it measures.
    pub unit: Unit,
    /// How it moves in later years.
    pub indexing: IndexingOut,
    /// Whether the user may change it.
    pub editable: bool,
}

/// How years after the last built-in one are filled.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaterYearsOut {
    /// Indexed from the last known year.
    Indexed,
    /// Held at the last known year's figures.
    Held,
}

/// The value a scheduled change gives its figure (the core's `FigureValue`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum ScheduledValue {
    /// An amount of money.
    Amount(f64),
    /// A rate, as a fraction.
    Rate(f64),
    /// An age in years and months.
    Age {
        /// Whole years.
        years: u8,
        /// Further months.
        months: u8,
    },
    /// A month.
    Date(Month),
}

/// One change of law already made for a later year.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ScheduledOut {
    /// The first tax year it applies to, by the year it starts in.
    pub from_tax_year: i32,
    /// The figure it sets, by its id.
    pub figure: String,
    /// The value it gives it.
    pub value: ScheduledValue,
    /// The law that makes it.
    pub source: CitationOut,
}

/// `check_figures`: for each tax year the user changed, the revisions its changes were made against.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CheckOut {
    /// The pack.
    pub pack: String,
    /// Each tax year with changes.
    pub years: Vec<CheckYearOut>,
    /// The pack's warnings, one for each figure changed against an older revision that now differs from it.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

/// One tax year of `check_figures`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CheckYearOut {
    /// The year the tax year starts in.
    pub tax_year: i32,
    /// The built-in figures' revision.
    pub built_in_revision: u32,
    /// The oldest revision among the year's changed figures.
    pub changes_revision: u64,
    /// Whether any changed figure was changed against an older revision.
    pub older: bool,
}

/// `reset_figures` without `confirm`: what it would clear.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ResetPreview {
    /// Always true: nothing was changed.
    pub preview: bool,
    /// The figures it would clear, by id.
    pub clear: Vec<String>,
}

// ---- the arguments ----

/// `get_figures` and `check_figures` of a household's pack.
#[derive(Serialize)]
struct OfHousehold<'a> {
    household: &'a str,
}

/// `set_figures`: figure ids to a value, or `null` to go back to the built-in one.
#[derive(Serialize)]
struct SetFigures<'a> {
    household: &'a str,
    tax_year: i32,
    figures: Map<String, Value>,
}

/// `reset_figures` of a whole year.
#[derive(Serialize)]
struct ResetFigures<'a> {
    household: &'a str,
    tax_year: i32,
    confirm: bool,
}

/// The household's currency, from `get_household`.
#[derive(Deserialize)]
struct GotHousehold {
    household: Currency,
}

#[derive(Deserialize)]
struct Currency {
    currency: String,
}

// ---- what the screen shows ----

/// One row of the table: one figure of the tax year shown.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureRow {
    /// The figure's id in the year's data.
    pub id: String,
    /// Its label, translated.
    pub label: String,
    /// Its value in use, written by its unit.
    pub value: String,
    /// The tax year, as the pack names it.
    pub tax_year: String,
    /// Where the value in use comes from, in words.
    pub source: String,
    /// Whether the user changed it.
    pub edited: bool,
    /// Whether the user may change it, and whether this screen can: its value is one number.
    pub editable: bool,
    /// Why it can't be changed, in words, when it can't.
    pub locked: Option<String>,
    /// Whether the user changed it and may take it back to its built-in value, even where the form can't change it.
    pub clearable: bool,
    /// The value in use, when it is one number.
    pub number: Option<f64>,
    /// What it measures, when the pack says.
    pub unit: Option<Unit>,
}

/// One change of law already made, as the screen lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduledRow {
    /// The figure's label, translated.
    pub label: String,
    /// The first tax year it applies to, by the year it starts in.
    pub from: i32,
    /// That tax year in words: the pack's name for it when it is a built-in year, else the year it starts in.
    pub from_text: String,
    /// The value it gives, written by the figure's unit.
    pub value: String,
    /// The law that makes it, in words.
    pub source: String,
}

/// Something the user asked of the Figures screen.
#[derive(Clone, Debug, PartialEq)]
pub enum FiguresIntent {
    /// Show the figures of a tax year, by the year it starts in.
    ShowYear(i32),
    /// Pick the figure the change form is on, by id.
    Pick(String),
    /// Set the figure's value in the tax year shown.
    SetValue {
        /// The figure, by id.
        figure: String,
        /// The value, in the figure's own units (a rate as a fraction).
        value: f64,
    },
    /// Take the figure of the tax year shown back to its built-in value.
    ClearValue(String),
    /// Ask to reset every change of the tax year shown: its preview first.
    AskReset,
    /// Reset them, as the preview said.
    ConfirmReset,
    /// Keep them.
    CancelReset,
}

/// The Figures screen's state.
#[derive(Default)]
pub struct FiguresModel {
    stamp: Option<Stamp>,
    household: String,
    currency: String,
    /// The texts of the core's and the pack's warnings, from `list_warning_texts`.
    texts: Vec<WarningTextOut>,
    figures: Option<FiguresOut>,
    check: Option<Result<CheckOut, String>>,
    error: Option<String>,
    what_if: bool,
    year: Option<i32>,
    picked: Option<String>,
    reset: Option<PendingRemoval>,
    /// The figure an edit of was refused last, by id, until the next edit.
    refused: Option<String>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    asked: u64,
}

/// Why a figure can't be changed, in words; `None` when it can.
fn locked_text(info: Option<&FigureInfoOut>, numeric: bool, labels: &dyn Fn(&str) -> String) -> Option<String> {
    let Some(info) = info else {
        return Some(tr("The pack does not describe this figure, so it can't be changed here.").to_owned());
    };
    if !info.editable {
        return Some(match &info.indexing {
            IndexingOut::Derived { from } => {
                let from: Vec<String> = from.iter().map(|id| labels(id)).collect();
                trf("Worked out from {figures}, so it can't be changed.", &[("figures", &from.join(", "))])
            }
            _ => tr("The pack sets this figure, so it can't be changed.").to_owned(),
        });
    }
    if !numeric || info.unit == Unit::RateSchedule {
        return Some(
            tr("This figure's value is not one number, so it can't be changed on this screen yet.").to_owned(),
        );
    }
    None
}

/// `value` written by `unit` in `currency`: money through `retirecraft-money`, a rate as a percentage at full precision,
/// an age in years (and months), a bracket table as one band after another; a value the screen can't read as its unit
/// is said to be in the automation output, never shown as its raw data.
pub fn value_text(value: &Value, unit: Option<Unit>, currency: &str) -> String {
    if let Some(n) = value.as_f64() {
        return number_text(n, unit, currency);
    }
    if unit == Some(Unit::Age)
        && let Ok(age) = serde_json::from_value::<AgeOut>(value.clone())
    {
        return age_text(age.years, age.months);
    }
    match value {
        Value::Bool(true) => tr("Yes").to_owned(),
        Value::Bool(false) => tr("No").to_owned(),
        Value::String(text) => text.clone(),
        Value::Array(_) => match serde_json::from_value::<Vec<BandOut>>(value.clone()) {
            Ok(bands) if !bands.is_empty() => bands
                .iter()
                .map(|b| {
                    trf(
                        "{rate} over {amount}",
                        &[("rate", &rate_full(b.rate)), ("amount", &number_text(b.over, Some(Unit::Money), currency))],
                    )
                })
                .collect::<Vec<_>>()
                .join(", "),
            _ => tr("Shown in the automation output").to_owned(),
        },
        _ => tr("Shown in the automation output").to_owned(),
    }
}

/// One band of a bracket table, as a pack writes it: the rate that applies to what is over the amount.
#[derive(Deserialize)]
struct BandOut {
    over: f64,
    rate: f64,
}

/// An age in years and months, as a pack may write one.
#[derive(Deserialize)]
struct AgeOut {
    years: u8,
    months: u8,
}

/// One number written by `unit`.
fn number_text(n: f64, unit: Option<Unit>, currency: &str) -> String {
    let whole = n.fract() == 0.0;
    let count = |n: f64| if whole && n >= 0.0 { Some(n as u64) } else { None };
    match (unit, count(n)) {
        (Some(Unit::Money), _) => money(currency, n, if whole { Style::NoMinor } else { Style::Full }),
        (Some(Unit::Rate), _) => rate_full(n),
        (Some(Unit::Age | Unit::Years), Some(k)) => trn(k, "{n} year", "{n} years"),
        (Some(Unit::Months), Some(k)) => trn(k, "{n} month", "{n} months"),
        // A tax year the model has no name for is written as the year it starts in, without the digits' grouping.
        (Some(Unit::TaxYear), Some(k)) => k.to_string(),
        _ => decimal(n, if whole { 0 } else { 2 }),
    }
}

fn age_text(years: u8, months: u8) -> String {
    let y = trn(u64::from(years), "{n} year", "{n} years");
    if months == 0 {
        return y;
    }
    let m = trn(u64::from(months), "{n} month", "{n} months");
    trf("{years} and {months}", &[("years", &y), ("months", &m)])
}

/// A source in words: document, section and the date read.
pub fn citation_text(citation: &CitationOut) -> String {
    let read = date_text(citation.read.year, citation.read.month, citation.read.day);
    if citation.section.is_empty() {
        trf("{document}, read {date}", &[("document", &citation.document), ("date", &read)])
    } else {
        trf(
            "{document}, {section}, read {date}",
            &[("document", &citation.document), ("section", &citation.section), ("date", &read)],
        )
    }
}

impl FiguresModel {
    /// Reads the figures of the open household's pack, and the check of the user's changes, again when the shell has
    /// changed since they were last read: an edit, an undo or a redo, another household.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        self.stamp = now;
        self.revision += 1;
        self.what_if = shell.what_if();
        let Some(id) = shell.household().map(str::to_owned) else { return };
        let session = shell.session().clone();
        let currency = retirecraft_ops::call(&session, GET_HOUSEHOLD, args(&OfHousehold { household: &id }))
            .and_then(read::<GotHousehold>);
        let figures = retirecraft_ops::call(&session, GET_FIGURES, args(&OfHousehold { household: &id }))
            .and_then(read::<FiguresOut>);
        match (currency, figures) {
            (Ok(got), Ok(figures)) => {
                self.currency = got.household.currency;
                self.texts = crate::sentences::read_texts(&session, &figures.pack);
                if !self.year.is_some_and(|y| figures.years.iter().any(|f| f.tax_year == y)) {
                    self.year = figures.years.last().map(|y| y.tax_year);
                }
                self.figures = Some(figures);
                self.error = None;
            }
            (Err(error), _) | (_, Err(error)) => {
                self.figures = None;
                self.error = Some(trf(
                    "The figures could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
        if self.household != id {
            // Another household, perhaps of another pack: nothing picked or asked stays.
            self.picked = None;
            self.reset = None;
            self.problem = None;
            self.refused = None;
            self.warnings.clear();
        }
        self.household = id;
        self.check = Some(self.read_check(&session, shell));
    }

    /// Checks the user's changes against the built-in revisions, and keeps the pack's warnings in the shell's store
    /// (C8).
    fn read_check(&self, session: &Session, shell: &mut ShellModel) -> Result<CheckOut, String> {
        let checked = retirecraft_ops::call(session, CHECK_FIGURES, args(&OfHousehold { household: &self.household }))
            .and_then(read::<CheckOut>);
        match checked {
            Ok(check) => {
                let found = check.warnings.iter().map(shell_warning).collect();
                shell.put_warnings(&format!("{CHECK_FIGURES}/{}", self.household), found);
                Ok(check)
            }
            Err(error) => Err(trf(
                "Your changes could not be checked: {message} ({code})",
                &[("message", &tr_text(&error.to_string())), ("code", error.code())],
            )),
        }
    }

    /// Why the figures could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// What `get_figures` gave.
    pub fn figures(&self) -> Option<&FiguresOut> {
        self.figures.as_ref()
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        &self.currency
    }

    /// Whether the screen was read in the what-if mode, which holds no change to figures.
    pub fn what_if(&self) -> bool {
        self.what_if
    }

    /// The tax years with built-in figures: each by the year it starts in, with the pack's name for it.
    pub fn years(&self) -> Vec<(i32, String)> {
        self.figures.iter().flat_map(|f| f.years.iter().map(|y| (y.tax_year, y.label.clone()))).collect()
    }

    /// The tax year shown.
    pub fn year(&self) -> Option<&FiguresYearOut> {
        let year = self.year?;
        self.figures.as_ref()?.years.iter().find(|y| y.tax_year == year)
    }

    /// The pack's description of figure `id`.
    fn info(&self, id: &str) -> Option<&FigureInfoOut> {
        self.figures.as_ref()?.info.get(id)?.as_ref()
    }

    /// Figure `id`'s label, translated; its id when the pack gives none.
    pub fn label(&self, id: &str) -> String {
        self.info(id).map_or_else(|| id.to_owned(), |info| tr_text(&info.label))
    }

    /// The figures of the tax year shown, by label.
    pub fn rows(&self) -> Vec<FigureRow> {
        let Some(year) = self.year() else { return Vec::new() };
        let Some(effective) = year.effective.as_object() else { return Vec::new() };
        let changes = year.changes.as_ref().and_then(Value::as_object);
        let built_in = year.built_in.as_ref().and_then(Value::as_object);
        let labels = |id: &str| self.label(id);
        let mut rows: Vec<FigureRow> = effective
            .iter()
            .map(|(id, value)| {
                let info = self.info(id);
                let unit = info.map(|i| i.unit);
                let edited = changes.is_some_and(|c| c.contains_key(id));
                // A figure the pack works out from others, by those others' labels.
                let derived = match info.map(|i| &i.indexing) {
                    Some(IndexingOut::Derived { from }) => {
                        Some(from.iter().map(|f| labels(f)).collect::<Vec<_>>().join(", "))
                    }
                    _ => None,
                };
                let source = match (edited, built_in.and_then(|b| b.get(id)), year.revision, &derived) {
                    // A figure the pack works out from others: the screen says so rather than vouch for the value as
                    // built in. `effective` holds the value worked out from the user's changes, so it is the one shown.
                    (false, _, _, Some(from)) => trf("Worked out from {figures}", &[("figures", from)]),
                    (true, Some(built), _, _) => {
                        trf("Your change; built in: {value}", &[("value", &self.written(built, unit))])
                    }
                    (true, None, _, _) => tr("Your change").to_owned(),
                    (false, _, Some(revision), _) => {
                        trf("Built in, revision {revision}", &[("revision", &revision.to_string())])
                    }
                    (false, _, None, _) => tr("Built in").to_owned(),
                };
                let locked = locked_text(info, value.is_number(), &labels);
                FigureRow {
                    id: id.clone(),
                    label: self.label(id),
                    value: self.written(value, unit),
                    tax_year: year.label.clone(),
                    source,
                    edited,
                    editable: locked.is_none(),
                    locked,
                    clearable: edited && info.is_some_and(|i| i.editable),
                    number: value.as_f64(),
                    unit,
                }
            })
            .collect();
        rows.sort_by(|a, b| a.label.cmp(&b.label));
        rows
    }

    /// A tax year in words: the pack's name for it when it is a built-in year, else the year it starts in.
    pub fn tax_year_text(&self, year: i32) -> String {
        self.years()
            .into_iter()
            .find(|(y, _)| *y == year)
            .map_or_else(|| trf("Tax year starting in {year}", &[("year", &year.to_string())]), |(_, label)| label)
    }

    /// `value` written by `unit` in the household's currency, a tax year by the pack's name for it where it has one.
    fn written(&self, value: &Value, unit: Option<Unit>) -> String {
        match (unit, value.as_f64()) {
            (Some(Unit::TaxYear), Some(n)) if n.fract() == 0.0 && n.abs() < 1e6 => self.tax_year_text(n as i32),
            _ => value_text(value, unit, &self.currency),
        }
    }

    /// The figures the user changed and may take back to their built-in values, the form's or not.
    pub fn clearable(&self) -> Vec<FigureRow> {
        self.rows().into_iter().filter(|r| r.clearable).collect()
    }

    /// The figures the change form offers: those of the tax year shown that may be changed here.
    pub fn editable(&self) -> Vec<FigureRow> {
        self.rows().into_iter().filter(|r| r.editable).collect()
    }

    /// The figure the change form is on: the one picked, else the first that may be changed.
    pub fn picked(&self) -> Option<FigureRow> {
        let editable = self.editable();
        let picked = self.picked.as_ref().and_then(|id| editable.iter().find(|r| &r.id == id)).cloned();
        picked.or_else(|| editable.into_iter().next())
    }

    /// The figure an edit of was refused last, by id.
    pub fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// The law already made for later years, in order of the year it starts.
    pub fn scheduled(&self) -> Vec<ScheduledRow> {
        let Some(figures) = &self.figures else { return Vec::new() };
        let mut rows: Vec<ScheduledRow> = figures
            .scheduled
            .iter()
            .map(|change| {
                let unit = self.info(&change.figure).map(|i| i.unit);
                let value = match &change.value {
                    // Without the pack's unit, the value's own kind says how to write it.
                    ScheduledValue::Amount(n) => number_text(*n, unit.or(Some(Unit::Money)), &self.currency),
                    ScheduledValue::Rate(n) => number_text(*n, unit.or(Some(Unit::Rate)), &self.currency),
                    ScheduledValue::Age { years, months } => age_text(*years, *months),
                    ScheduledValue::Date(month) => month_text(*month),
                };
                ScheduledRow {
                    label: self.label(&change.figure),
                    from: change.from_tax_year,
                    from_text: self.tax_year_text(change.from_tax_year),
                    value,
                    source: citation_text(&change.source),
                }
            })
            .collect();
        rows.sort_by(|a, b| a.from.cmp(&b.from).then_with(|| a.label.cmp(&b.label)));
        rows
    }

    /// The sources of the tax year shown, in words.
    pub fn sources(&self) -> Vec<String> {
        self.year().map(|y| y.sources.iter().map(citation_text).collect()).unwrap_or_default()
    }

    /// How years after the last built-in one are filled, in words.
    pub fn later_years(&self) -> Option<String> {
        let figures = self.figures.as_ref()?;
        let last = figures.years.last().map(|y| y.label.clone()).unwrap_or_default();
        Some(match figures.later_years {
            LaterYearsOut::Indexed => trf(
                "Years after {year} use its figures raised with prices, as each figure's rule says, and the changes of law listed below.",
                &[("year", &last)],
            ),
            LaterYearsOut::Held => trf(
                "Years after {year} use its figures unchanged, and the changes of law listed below.",
                &[("year", &last)],
            ),
        })
    }

    /// The check of the user's changes against the built-in revisions, in words: one line for each year changed; or why
    /// it could not run. What the pack warns of is [`Self::check_warnings`].
    pub fn check_lines(&self) -> Result<Vec<String>, String> {
        let check = match &self.check {
            Some(Ok(check)) => check,
            Some(Err(why)) => return Err(why.clone()),
            None => return Ok(Vec::new()),
        };
        let label_of = |year: i32| {
            self.years().into_iter().find(|(y, _)| *y == year).map_or_else(|| year.to_string(), |(_, label)| label)
        };
        if check.years.is_empty() {
            return Ok(vec![tr("You have changed no figures, so every figure in use is built in.").to_owned()]);
        }
        let lines: Vec<String> = check
            .years
            .iter()
            .map(|y| {
                let (year, yours, built) =
                    (label_of(y.tax_year), y.changes_revision.to_string(), y.built_in_revision.to_string());
                if y.older {
                    trf(
                        "{year}: some of your changes were made against revision {yours}, older than the built-in revision {built}. Check them against the built-in figures.",
                        &[("year", &year), ("yours", &yours), ("built", &built)],
                    )
                } else {
                    trf(
                        "{year}: your changes were made against the built-in revision {built}, the current one.",
                        &[("year", &year), ("built", &built)],
                    )
                }
            })
            .collect();
        Ok(lines)
    }

    /// What the pack warns of in the check, each in words ([`warning_text`]); none when no figure was changed or the
    /// check did not run.
    pub fn check_warnings(&self) -> Vec<Said> {
        let Some(Ok(check)) = &self.check else { return Vec::new() };
        if check.years.is_empty() {
            return Vec::new();
        }
        let context = self.context();
        check.warnings.iter().map(|w| warning_text(w, &context)).collect()
    }

    /// What a warning's sentence is written with: the warnings' texts, the household's currency and the pack's names of
    /// the tax years.
    fn context(&self) -> Context {
        Context {
            texts: self.texts.clone(),
            currency: Some(self.currency.clone()),
            tax_years: self.years().into_iter().collect(),
            ..Context::default()
        }
    }

    /// The reset waiting for its confirmation.
    pub fn reset(&self) -> Option<&PendingRemoval> {
        self.reset.as_ref()
    }

    /// A problem with an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// Carries out what the user asked, through the shell for anything that changes figures.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: FiguresIntent) {
        self.refresh(shell);
        match intent {
            FiguresIntent::ShowYear(year) => {
                if self.year != Some(year) && self.years().iter().any(|(y, _)| *y == year) {
                    self.year = Some(year);
                    self.reset = None;
                    self.problem = None;
                    self.refused = None;
                    self.revision += 1;
                }
            }
            FiguresIntent::Pick(id) => {
                if self.picked.as_ref() != Some(&id) {
                    // Another figure's refusal is not shown above this one's field.
                    self.picked = Some(id);
                    self.problem = None;
                    self.refused = None;
                    self.revision += 1;
                }
            }
            FiguresIntent::SetValue { figure, value } => {
                let unit = self.info(&figure).map(|i| i.unit);
                let whole = matches!(unit, Some(Unit::Age | Unit::Months | Unit::Years | Unit::Count | Unit::TaxYear));
                let json = if whole && value.fract() == 0.0 && value.abs() < 1e15 {
                    Value::from(value as i64)
                } else {
                    Value::from(value)
                };
                let done = trf(
                    "Changed {figure} to {value}.",
                    &[("figure", &self.label(&figure)), ("value", &self.written(&json, unit))],
                );
                self.set(shell, figure, json, &done);
            }
            FiguresIntent::ClearValue(figure) => {
                let done = trf("{figure} is back to its built-in value.", &[("figure", &self.label(&figure))]);
                self.set(shell, figure, Value::Null, &done);
            }
            FiguresIntent::AskReset => self.ask_reset(shell),
            FiguresIntent::ConfirmReset => self.confirm_reset(shell),
            FiguresIntent::CancelReset => {
                if self.reset.take().is_some() {
                    self.said.push(tr("Nothing was reset.").to_owned());
                }
            }
        }
    }

    /// Shows why an edit was not sent, and announces it, since nothing else does: the shell toasts only a refusal of an
    /// operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Refuses a change in the what-if mode, which holds edits of the household alone: figures are the pack's. Whether
    /// it refused.
    fn refuse_in_what_if(&mut self, shell: &ShellModel) -> bool {
        if shell.what_if() {
            self.refuse(
                tr("Figures belong to the pack, not the household, so the what-if mode can't hold a change to them. Leave the what-if mode to change them.")
                    .to_owned(),
            );
        }
        shell.what_if()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, which is shown and
    /// announced beside the figure, after which the fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>, figure: Option<String>) -> bool {
        match outcome {
            Ok(outcome) => {
                let context = self.context();
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &context)).collect();
                self.said.push(outcome.said);
                self.problem = None;
                self.refused = None;
                true
            }
            Err(reason) => {
                // The shell toasted the refusal, and craft-ui announces toasts: shown here beside the form, not said
                // again.
                self.revision += 1;
                self.refused = figure;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Sets figure `figure` of the tax year shown to `value`, or with `null` takes it back to the built-in value.
    fn set(&mut self, shell: &mut ShellModel, figure: String, value: Value, done: &str) {
        if self.refuse_in_what_if(shell) {
            return;
        }
        let Some(tax_year) = self.year else { return };
        let mut figures = Map::new();
        figures.insert(figure.clone(), value);
        let request = SetFigures { household: &self.household, tax_year, figures };
        let outcome = commit(shell, None, SET_FIGURES, args(&request), done);
        // The form stays on the figure, so a refusal shows beside its field.
        self.took(outcome, Some(figure.clone()));
        if self.editable().iter().any(|r| r.id == figure) {
            self.picked = Some(figure);
        }
    }

    /// Previews the reset of the tax year shown, so nothing changes until it is confirmed (C5).
    fn ask_reset(&mut self, shell: &ShellModel) {
        if self.refuse_in_what_if(shell) {
            return;
        }
        let Some(year) = self.year().cloned() else { return };
        let request = ResetFigures { household: &self.household, tax_year: year.tax_year, confirm: false };
        let preview =
            retirecraft_ops::call(shell.session(), RESET_FIGURES, args(&request)).and_then(read::<ResetPreview>);
        match preview {
            Ok(preview) if preview.clear.is_empty() => {
                self.refuse(trf(
                    "No figure of {year} is changed, so there is nothing to reset.",
                    &[("year", &year.label)],
                ));
            }
            Ok(preview) => {
                let built_in = year.built_in.as_ref().and_then(Value::as_object);
                let changes = preview
                    .clear
                    .iter()
                    .map(|id| {
                        let unit = self.info(id).map(|i| i.unit);
                        match built_in.and_then(|b| b.get(id)) {
                            Some(value) => trf(
                                "{figure} goes back to {value}",
                                &[("figure", &self.label(id)), ("value", &self.written(value, unit))],
                            ),
                            None => trf("{figure} goes back to its built-in value", &[("figure", &self.label(id))]),
                        }
                    })
                    .collect();
                self.asked += 1;
                self.reset = Some(PendingRemoval {
                    op: RESET_FIGURES,
                    id: year.tax_year.to_string(),
                    name: year.label.clone(),
                    changes,
                    warnings: Vec::new(),
                    serial: self.asked,
                });
                self.problem = None;
            }
            Err(error) => self.refuse(trf(
                "{year} can't be reset: {message} ({code})",
                &[("year", &year.label), ("message", &tr_text(&error.to_string())), ("code", error.code())],
            )),
        }
    }

    fn confirm_reset(&mut self, shell: &mut ShellModel) {
        let Some(reset) = self.reset.take() else { return };
        if self.refuse_in_what_if(shell) {
            return;
        }
        let Ok(tax_year) = reset.id.parse::<i32>() else { return };
        let done = trf("The figures of {year} are back to the built-in ones.", &[("year", &reset.name)]);
        let request = ResetFigures { household: &self.household, tax_year, confirm: true };
        let outcome = commit(shell, None, RESET_FIGURES, args(&request), &done);
        self.took(outcome, None);
    }
}
