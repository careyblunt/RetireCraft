//! The Cash flow screen and the Tax year inspector (docs/07 §11.2): their typed `explain_year` result (§11.7 C2), the
//! run that reads every tax year on a worker thread (C3), and the view models both draw (C1). The view is in
//! [`super::cash_flow_view`].
//!
//! **The run.** `project` gives the single path's tax years, with each person's age; `explain_year` then gives, for each
//! of them, the income by stream, the spending, the withdrawals by account and the tax line by line. Both run on a
//! thread of their own with a `RunControl`, which shows how many tax years are read and stops the run when cancelled. A
//! newer run cancels an older one, and a cancelled run leaves the last result shown.
//!
//! **The what-if mode.** `what_if` gives a projection, not `explain_year`, so in the mode the run reads a copy of the
//! household with the held edits applied, as the Accounts screen does ([`super::common::read_household`]): both
//! operations then run on that copy, and the screen says so (C4). Gap 156 records how that copy differs from
//! `what_if`'s own.
//!
//! **What is not shown.** `explain_year` gives each stream's income but not its character or whose it is, and each tax
//! line's amount charged but not the size of the band it fills. So income by character and person, and the bands
//! remaining, are said to be not shown (rule 15; gaps `157-income-by-character`, `157-tax-bands`).

use super::common::{Reading, Replayed};
use crate::format::{basis, money};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::projection::{self, Failure, warning_out};
use crate::run_guard::CancelOnDrop;
use crate::shell::results::{OpWarning, read};
use crate::tile::KeyFigure;
use retirecraft_money::Style;
use retirecraft_ops::analysis::EXPLAIN_YEAR;
use retirecraft_ops::project::{Args, FiguresOut, Method, Named, Output, RunControl, TaxYear, TextOut};
use retirecraft_ops::{OpError, Session};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;

// ---------------------------------------------------------------------------------------------------------------
// The typed result of `explain_year` (C2).
// ---------------------------------------------------------------------------------------------------------------

/// A stream's amount in one tax year.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct StreamAmountOut {
    /// The stream's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The amount.
    pub amount: f64,
}

/// An account's amount in one tax year.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AccountAmountOut {
    /// The account's id.
    pub account: String,
    /// The amount.
    pub amount: f64,
}

/// The year's income.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct IncomeOut {
    /// All of it.
    pub total: f64,
    /// By stream.
    pub by_stream: Vec<StreamAmountOut>,
}

/// The year's spending.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SpendingOut {
    /// All of it, after any cut.
    pub total: f64,
    /// By stream.
    pub by_stream: Vec<StreamAmountOut>,
    /// The share of discretionary spending the spending rule cut.
    pub cut_share: f64,
    /// Spending that could not be paid.
    pub shortfall: f64,
}

/// One line of the year's tax computation.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TaxLineOut {
    /// The pack's label: the English key.
    pub label: String,
    /// Whose tax it is; `None` for the household's.
    pub person: Option<String>,
    /// What it is charged on, or the allowance it shows.
    pub base: f64,
    /// The tax; negative for a reduction.
    pub amount: f64,
}

/// A person's rate on their next unit of income, and how far it holds.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MarginOut {
    /// The person's id.
    pub person: String,
    /// The rate on the next unit of taxable pension income.
    pub marginal_rate: f64,
    /// How much more income before the rate changes; `None` if it never does.
    pub next_threshold: Option<f64>,
}

/// The year's tax.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TaxOut {
    /// All of it.
    pub total: f64,
    /// The part the year's withdrawals added.
    pub on_withdrawals: f64,
    /// Penalties for taking money out of an account before it opens, besides the tax.
    pub access_penalties: f64,
    /// The computation, line by line.
    pub lines: Vec<TaxLineOut>,
    /// Each person's margin.
    pub margins: Vec<MarginOut>,
}

/// A flow into or out of accounts.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ByAccountOut {
    /// All of it.
    pub total: f64,
    /// By account.
    pub by_account: Vec<AccountAmountOut>,
}

/// The year's conversion.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ConversionOut {
    /// The amount converted.
    pub converted: f64,
    /// The extra tax it caused.
    pub tax: f64,
}

/// One line of the pack's view of its own state.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PackStateOut {
    /// The pack's label: the English key.
    pub label: String,
    /// The person it concerns.
    pub person: Option<String>,
    /// The account it concerns.
    pub account: Option<String>,
    /// The value, with no unit given.
    pub value: f64,
}

/// `explain_year`: where one tax year's income, spending and tax came from, on the single path.
#[derive(Clone, Debug, Deserialize)]
pub struct ExplainOut {
    /// The household's id.
    pub household: String,
    /// The scenario.
    pub scenario: Named,
    /// The tax year.
    pub tax_year: TaxYear,
    /// Its first month, `YYYY-MM`.
    pub start: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// Always the single path.
    pub method: Method,
    /// The income.
    pub income: IncomeOut,
    /// The spending.
    pub spending: SpendingOut,
    /// The tax.
    pub tax: TaxOut,
    /// What was taken out of accounts.
    pub withdrawals: ByAccountOut,
    /// What the pack required to be taken out.
    pub required_withdrawals: f64,
    /// What was paid into accounts.
    pub contributions: ByAccountOut,
    /// The conversion.
    pub conversion: ConversionOut,
    /// Income left after spending and tax.
    pub surplus: f64,
    /// Net worth at the year's end.
    pub net_worth: f64,
    /// The events in force.
    pub events_active: Vec<String>,
    /// The pack's view of its state.
    pub pack_state: Vec<PackStateOut>,
    /// Whether the pack's values are in today's money: they are as the pack holds them.
    pub pack_state_real: bool,
    /// The figures behind it (R18).
    pub figures: FiguresOut,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
    /// What preparing and running noted, in the shape every ops result shares.
    #[serde(default)]
    pub warnings: Vec<OpWarning>,
}

/// The arguments of `explain_year` the screen sends: the scenario's own money.
#[derive(Serialize)]
struct ExplainArgs<'a> {
    household: &'a str,
    scenario: &'a str,
    tax_year: i32,
}

// ---------------------------------------------------------------------------------------------------------------
// The run.
// ---------------------------------------------------------------------------------------------------------------

/// A run that landed: the single path and every tax year of it explained.
#[derive(Clone, Debug)]
pub struct Landed {
    /// `project` on the single path: the tax years, the ages, the figures and the warnings.
    pub output: Output,
    /// `explain_year` of each tax year, in the order of `output.periods`.
    pub years: Vec<ExplainOut>,
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// The accounts' names, by id.
    pub accounts: BTreeMap<String, String>,
}

/// The run: `project` on the single path, then `explain_year` of each of its tax years, on `session`. The Spending
/// screen's run reads each year's cut from it too.
pub(super) fn run(
    session: &Session,
    household: &str,
    scenario: &str,
    control: &RunControl,
    total: &AtomicU32,
) -> Result<(Output, Vec<ExplainOut>), OpError> {
    let args = Args {
        household: household.to_owned(),
        scenario: scenario.to_owned(),
        real: None,
        scenario_pack: None,
        method: Some(Method::Deterministic),
        paths: None,
        seed: None,
    };
    let output = projection::call(session, &args, None, Some(control))?;
    total.store(u32::try_from(output.periods.len()).unwrap_or(u32::MAX), Ordering::Relaxed);
    let mut years = Vec::with_capacity(output.periods.len());
    for (done, period) in output.periods.iter().enumerate() {
        if control.cancel.load(Ordering::Relaxed) {
            return Err(OpError::Cancelled);
        }
        let request = ExplainArgs { household, scenario, tax_year: period.tax_year };
        let request = serde_json::to_value(request).map_err(|e| OpError::Internal(e.to_string()))?;
        years.push(read(retirecraft_ops::call_with(session, EXPLAIN_YEAR, request, Some(control))?)?);
        control.progress.store(u32::try_from(done + 1).unwrap_or(u32::MAX), Ordering::Relaxed);
    }
    Ok((output, years))
}

/// A run on its own thread.
struct Job {
    handle: JoinHandle<Result<Landed, OpError>>,
    control: CancelOnDrop<RunControl>,
    /// How many tax years it reads, once `project` has said.
    total: Arc<AtomicU32>,
}

/// The Cash flow screen's run and what it last gave, which the Tax year inspector reads too.
pub struct CashFlowRun {
    household: String,
    scenario: String,
    landed: Option<Landed>,
    failure: Option<Failure>,
    job: Option<Job>,
    /// Whether the run going now is of a what-if copy.
    job_what_if: bool,
    runs: u64,
    cancelled: bool,
    said: Option<String>,
    /// The tax year the inspector shows, by its index in the run's years.
    selected: usize,
}

impl CashFlowRun {
    /// The run of `scenario` of `household`, over `reading`: the shell's session, or in the what-if mode a copy with the
    /// held edits applied. Its first run starts at once, off the calling thread.
    pub fn new(reading: Result<Reading, OpError>, household: impl Into<String>, scenario: impl Into<String>) -> Self {
        let mut run = CashFlowRun {
            household: household.into(),
            scenario: scenario.into(),
            landed: None,
            failure: None,
            job: None,
            job_what_if: false,
            runs: 0,
            cancelled: false,
            said: None,
            selected: 0,
        };
        run.start(reading);
        run
    }

    /// Runs again over `reading`, because what it shows changed: the household, or the what-if edits. The last result
    /// stays shown until the new one lands.
    pub fn rerun(&mut self, reading: Result<Reading, OpError>) {
        self.start(reading);
    }

    fn start(&mut self, reading: Result<Reading, OpError>) {
        self.cancel();
        self.job = None;
        let reading = match reading {
            Ok(reading) => reading,
            Err(error) => {
                // Nothing runs: the household could not be read, so this is the run's result.
                self.failure = Some(Failure::of(&error));
                self.runs += 1;
                self.said = Some(tr("The cash flow could not be read.").to_owned());
                return;
            }
        };
        let accounts: BTreeMap<String, String> =
            reading.household.accounts.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
        let (household, scenario) = (self.household.clone(), self.scenario.clone());
        let control = CancelOnDrop::new(RunControl::default());
        let total = Arc::new(AtomicU32::new(0));
        let (shared, counted) = (control.share(), total.clone());
        self.job_what_if = reading.what_if.is_some();
        let handle = std::thread::spawn(move || {
            let (output, years) = run(&reading.session, &household, &scenario, &shared, &counted)?;
            Ok(Landed { output, years, what_if: reading.what_if, accounts })
        });
        self.job = Some(Job { handle, control, total });
    }

    /// Takes the run's result if it has finished, with no window needed: the shell calls it every frame, whatever view
    /// is shown, so a run that finishes behind another view is taken and its warnings stored. Returns whether one was.
    pub fn poll_job(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|job| job.handle.is_finished()) {
            return false;
        }
        let Some(job) = self.job.take() else { return false };
        self.land(job.handle.join());
        if !self.cancelled {
            self.said = Some(match (&self.failure, &self.landed) {
                (None, Some(landed)) => trf(
                    "Cash flow updated: {years}, from {first} to {last}.",
                    &[
                        (
                            "years",
                            &trn(
                                u64::try_from(landed.years.len()).unwrap_or(u64::MAX),
                                "{n} tax year",
                                "{n} tax years",
                            ),
                        ),
                        ("first", landed.years.first().map(|y| y.tax_year.label.as_str()).unwrap_or_default()),
                        ("last", landed.years.last().map(|y| y.tax_year.label.as_str()).unwrap_or_default()),
                    ],
                ),
                _ => tr("The cash flow could not be read.").to_owned(),
            });
        }
        true
    }

    /// Drops the run going now, if any, without taking its result or saying anything: the shell calls it when the
    /// household, the scenario or the mode has changed since the run started. Such a run read the household as it was,
    /// and on the shell's own session it may have read part of its years before the change and part after, so its
    /// result is never shown. The last result that landed stays, until the screen runs again.
    pub fn discard(&mut self) {
        self.cancel();
        self.job = None;
    }

    /// Waits for the run going now, if any, and takes its result: for scripts and tests.
    pub fn wait(&mut self) {
        if let Some(job) = self.job.take() {
            self.land(job.handle.join());
        }
    }

    fn land(&mut self, joined: std::thread::Result<Result<Landed, OpError>>) {
        self.runs += 1;
        self.cancelled = false;
        match joined {
            Ok(Ok(landed)) => {
                // A run after an edit can have fewer years than the one before it: the inspector then shows the last.
                self.selected = self.selected.min(landed.years.len().saturating_sub(1));
                self.landed = Some(landed);
                self.failure = None;
            }
            // A cancelled run is no failure: the result before it stays, as it was.
            Ok(Err(OpError::Cancelled)) => self.cancelled = true,
            Ok(Err(error)) => self.failure = Some(Failure::of(&error)),
            // A run whose thread panicked is a bug; it is shown as a failure rather than taking the window down.
            Err(_) => {
                self.failure =
                    Some(Failure::of(&OpError::Internal(tr("The run stopped before it finished.").to_owned())))
            }
        }
    }

    /// What the last run to land is to be announced as, taken: whoever takes it says it, once.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.said.take()
    }

    /// The last run that landed.
    pub fn landed(&self) -> Option<&Landed> {
        self.landed.as_ref()
    }

    /// Why the last run failed, if it did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Whether a run is going, or has finished and not yet been taken.
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Whether a run is going and has not finished: one that Cancel would stop.
    pub fn working(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.handle.is_finished())
    }

    /// Whether the result shown was read in the other mode than the run going now: of the household as saved while a
    /// what-if run goes, or the other way round.
    pub fn shows_other_mode(&self) -> bool {
        let shown = self.landed.as_ref().map(|l| l.what_if.is_some());
        self.job.is_some() && shown.is_some_and(|shown| shown != self.job_what_if)
    }

    /// How many runs have landed, good, failed or cancelled.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// Whether the latest run to land was cancelled.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// The run going now: how many tax years it has read, and how many it reads (0 until the projection has said).
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.job.as_ref().map(|job| {
            let total = job.total.load(Ordering::Relaxed);
            (job.control.progress.load(Ordering::Relaxed).min(total), total)
        })
    }

    /// Asks the run going now to stop. The last result stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The warnings of the last run that landed, each by its tax year, for the shell's store (C8): the projection's, then
    /// those each `explain_year` gave that are not already among them.
    pub fn warnings(&self) -> Vec<OpWarning> {
        let Some(landed) = &self.landed else { return Vec::new() };
        let mut all = landed.output.warnings.clone();
        for warning in landed.years.iter().flat_map(|y| &y.warnings) {
            let warning = warning_out(warning.clone(), &landed.output.periods);
            if !all.contains(&warning) {
                all.push(warning);
            }
        }
        all
    }

    /// The tax year the inspector shows, by its index in the run's years.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Shows tax year `index` in the inspector: what picking a bar or a year does, and what a script calls. Returns
    /// whether the last run that landed has that year; when it has not, the year shown stays as it was.
    pub fn select(&mut self, index: usize) -> bool {
        let known = self.landed.as_ref().is_some_and(|l| index < l.years.len());
        if known {
            self.selected = index;
        }
        known
    }

    /// What the Cash flow screen shows, as plain data; `None` before a run has landed.
    pub fn model(&self) -> Option<CashFlowModel> {
        self.landed.as_ref().map(CashFlowModel::of)
    }

    /// What the inspector shows for the tax year selected, as plain data; `None` before a run has landed.
    pub fn inspector(&self) -> Option<InspectorModel> {
        self.landed.as_ref().and_then(|landed| InspectorModel::of(landed, self.selected))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The key figures (#639, #560).
// ---------------------------------------------------------------------------------------------------------------

/// The key figures at the top of Cash flow: when withdrawals from accounts first overtake income, the largest yearly
/// withdrawal, and the tax over the plan. Each is `project`'s own summary figure (#638), so the CLI and MCP give the
/// same numbers, in the run's money and whole units. A figure with nothing to show says so in words, never a blank or
/// a dash. None says whether it is enough (R17).
pub fn key_figure_tiles(output: &Output) -> Vec<KeyFigure> {
    let summary = &output.summary;
    let (currency, basis) = (output.currency.as_str(), basis(output.real));
    let overtake = match &summary.withdrawals_exceed_income {
        Some(year) => KeyFigure::new(
            tr("Withdrawals overtake income"),
            trf("Tax year {year}", &[("year", &year.label)]),
            tr("The first tax year on this path in which more is taken out of accounts than comes in as income."),
        ),
        None => KeyFigure::new(
            tr("Withdrawals overtake income"),
            tr("Never"),
            tr("On this path, withdrawals from accounts never exceed income in any tax year."),
        ),
    };
    let largest = match &summary.largest_withdrawal {
        Some(largest) => KeyFigure::new(
            tr("Largest yearly withdrawal"),
            money(currency, largest.amount, Style::NoMinor),
            trf(
                "Taken out of accounts in tax year {year}, {basis}.",
                &[("year", &largest.tax_year.label), ("basis", basis)],
            ),
        ),
        None => KeyFigure::new(
            tr("Largest yearly withdrawal"),
            tr("None"),
            tr("On this path, nothing is taken out of accounts in any tax year."),
        ),
    };
    let tax = KeyFigure::new(
        tr("Tax over the plan"),
        money(currency, summary.total_tax, Style::NoMinor),
        trf(
            "All the tax on this path from {first} to {last}, {basis}.",
            &[("first", &summary.first.label), ("last", &summary.last.label), ("basis", basis)],
        ),
    );
    vec![overtake, largest, tax]
}

// ---------------------------------------------------------------------------------------------------------------
// The view models (C1).
// ---------------------------------------------------------------------------------------------------------------

/// One tax year of the cash flow, in totals.
#[derive(Clone, Debug, PartialEq)]
pub struct YearFlow {
    /// The pack's label for the tax year.
    pub label: String,
    /// Each person's age at its start, as "name age".
    pub ages: String,
    /// Income from every stream.
    pub income: f64,
    /// Taken out of accounts.
    pub withdrawals: f64,
    /// Spending, after any cut.
    pub spending: f64,
    /// Tax.
    pub tax: f64,
    /// Spending that could not be paid.
    pub shortfall: f64,
}

/// What a series of the cash flow chart is: money coming in, or going out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// An income stream.
    Income,
    /// Money taken out of accounts.
    Withdrawals,
    /// Spending.
    Spending,
    /// Tax.
    Tax,
}

/// One series of the cash flow chart: money in at or above zero, money out below it.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowSeries {
    /// What it is.
    pub flow: Flow,
    /// Its name: the stream's, or what the money is.
    pub name: String,
    /// Its amount in each tax year, in the order of the years; negative for money going out.
    pub values: Vec<f64>,
}

/// What the Cash flow screen shows (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct CashFlowModel {
    /// The household's name.
    pub household: String,
    /// The scenario's name.
    pub scenario: String,
    /// Whether the household is a sample.
    pub sample: bool,
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// Each tax year, in order.
    pub years: Vec<YearFlow>,
    /// The chart's series: each income stream that pays anything, then withdrawals, spending and tax. With more income
    /// streams than [`MOST_INCOME_LAYERS`], the smallest are piled as one, "Other income" (#560).
    pub series: Vec<FlowSeries>,
    /// The income streams "Other income" holds, by name, in the order they pay; none when every stream has a layer of its own.
    pub other_income: Vec<String>,
}

/// The most income layers the chart draws (#560): the chart's eight colours and fill patterns, less the three layers
/// of withdrawals, spending and tax, so no two layers share both. With more streams, the smallest are piled as one.
pub const MOST_INCOME_LAYERS: usize = 5;

/// Each person's age at the start of period `index`, as "name age".
fn ages_at(output: &Output, index: usize) -> String {
    let Some(period) = output.periods.get(index) else { return String::new() };
    let ages: Vec<String> = output
        .people
        .iter()
        .zip(&period.ages)
        .map(|(p, age)| trf("{person} {age}", &[("person", &p.name), ("age", &age.to_string())]))
        .collect();
    ages.join(", ")
}

impl CashFlowModel {
    /// The model of a run that landed.
    pub fn of(landed: &Landed) -> CashFlowModel {
        let output = &landed.output;
        let years: Vec<YearFlow> = landed
            .years
            .iter()
            .enumerate()
            .map(|(i, y)| YearFlow {
                label: y.tax_year.label.clone(),
                ages: ages_at(output, i),
                income: y.income.total,
                withdrawals: y.withdrawals.total,
                spending: y.spending.total,
                tax: y.tax.total,
                shortfall: y.spending.shortfall,
            })
            .collect();
        // Each income stream, in the order it first pays, with nothing in a year it pays nothing.
        let mut streams: Vec<(String, String)> = Vec::new();
        for stream in landed.years.iter().flat_map(|y| &y.income.by_stream) {
            if stream.amount != 0.0 && !streams.iter().any(|(id, _)| *id == stream.id) {
                streams.push((stream.id.clone(), stream.name.clone()));
            }
        }
        let income: Vec<FlowSeries> = streams
            .into_iter()
            .map(|(id, name)| FlowSeries {
                flow: Flow::Income,
                name,
                values: landed
                    .years
                    .iter()
                    .map(|y| y.income.by_stream.iter().filter(|s| s.id == id).map(|s| s.amount).sum())
                    .collect(),
            })
            .collect();
        let (mut series, other_income) = pile_income(income);
        let out = |flow: Flow, name: &str, sign: f64, of: fn(&YearFlow) -> f64| FlowSeries {
            flow,
            name: name.to_owned(),
            values: years.iter().map(|y| sign * of(y)).collect(),
        };
        series.push(out(Flow::Withdrawals, tr("Withdrawals from accounts"), 1.0, |y| y.withdrawals));
        series.push(out(Flow::Spending, tr("Spending (below zero)"), -1.0, |y| y.spending));
        series.push(out(Flow::Tax, tr("Tax (below zero)"), -1.0, |y| y.tax));
        CashFlowModel {
            household: output.household.name.clone(),
            scenario: output.scenario.name.clone(),
            sample: output.household.sample,
            what_if: landed.what_if.clone(),
            currency: output.currency.clone(),
            real: output.real,
            years,
            series,
            other_income,
        }
    }

    /// The income series' amounts in tax year `index`, added up: the stacked income of that year's bar.
    pub fn stacked_income(&self, index: usize) -> f64 {
        self.series.iter().filter(|s| s.flow == Flow::Income).filter_map(|s| s.values.get(index)).sum()
    }
}

/// `income`'s layers as the chart draws them: each as it is while there are at most [`MOST_INCOME_LAYERS`]; with more,
/// the largest by their total over the plan kept in their order, and the rest piled as one last layer, "Other income".
/// Also the names of the streams piled, in the order they pay.
pub fn pile_income(income: Vec<FlowSeries>) -> (Vec<FlowSeries>, Vec<String>) {
    if income.len() <= MOST_INCOME_LAYERS {
        return (income, Vec::new());
    }
    let mut ranked: Vec<(usize, f64)> = income.iter().enumerate().map(|(at, s)| (at, s.values.iter().sum())).collect();
    // Largest first; of two the same, the one that pays first.
    ranked.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    // One place of the five is "Other income" itself.
    let piled: Vec<usize> = ranked.into_iter().skip(MOST_INCOME_LAYERS - 1).map(|(at, _)| at).collect();
    let years = income.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let mut other = vec![0.0; years];
    let (mut kept, mut names) = (Vec::new(), Vec::new());
    for (at, series) in income.into_iter().enumerate() {
        if piled.contains(&at) {
            for (sum, value) in other.iter_mut().zip(&series.values) {
                *sum += value;
            }
            names.push(series.name);
        } else {
            kept.push(series);
        }
    }
    kept.push(FlowSeries { flow: Flow::Income, name: tr("Other income").to_owned(), values: other });
    (kept, names)
}

/// One line of the tax computation, as the inspector shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct LineRow {
    /// The pack's label, translated.
    pub label: String,
    /// Whose tax it is, by name; empty for the household's.
    pub person: String,
    /// Whether it is the household's own line, whatever the name: the pack gave it no person.
    pub household: bool,
    /// What it is charged on, or the allowance it shows.
    pub base: f64,
    /// The tax; negative for a reduction.
    pub amount: f64,
}

impl LineRow {
    /// Whether the line only shows a figure the tax is worked from, such as the adjusted gross income or an allowance,
    /// with no tax of its own. The pack gives no marker for it, so this is the smallest rule that holds for both packs:
    /// the line charges nothing on a base that is set.
    ///
    /// Limit: a real tax line that comes to nothing reads the same, so it shows "No tax on its own" too: the 0% gains
    /// band, Virginia below its filing threshold, and a 0% state rate the user entered. A kind on each tax line, which
    /// ends the guess, is the contract change of issue #622.
    pub fn is_information(&self) -> bool {
        self.amount == 0.0 && self.base != 0.0
    }
}

/// A person's marginal rate and next threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginRow {
    /// The person's name; empty for the household's one row.
    pub person: String,
    /// Whether this is the household's one row, for a return that two people share.
    pub household: bool,
    /// The rate on the next unit of taxable pension income.
    pub rate: f64,
    /// How much more income before the rate changes; `None` if it never does.
    pub next_threshold: Option<f64>,
}

/// What the Tax year inspector shows for one tax year (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct InspectorModel {
    /// The year's index in the run.
    pub index: usize,
    /// The pack's label for the tax year.
    pub label: String,
    /// Each person's age at its start.
    pub ages: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// Each stream's income, by name.
    pub income: Vec<(String, f64)>,
    /// All the income.
    pub income_total: f64,
    /// Each account's withdrawals, by name.
    pub withdrawals: Vec<(String, f64)>,
    /// All the withdrawals.
    pub withdrawals_total: f64,
    /// The tax computation's lines that charge or show something, in the pack's order. A line left out charges nothing,
    /// so these add up to what every line does.
    pub lines: Vec<LineRow>,
    /// The year's tax.
    pub tax: f64,
    /// The part of it the year's withdrawals added.
    pub on_withdrawals: f64,
    /// Penalties for early access, besides the tax.
    pub penalties: f64,
    /// Each person's marginal rate and next threshold.
    pub margins: Vec<MarginRow>,
}

impl InspectorModel {
    /// The inspector's model of tax year `index` of a run that landed; `None` when the run has no such year.
    pub fn of(landed: &Landed, index: usize) -> Option<InspectorModel> {
        let year = landed.years.get(index)?;
        let output = &landed.output;
        let people: BTreeMap<&str, &str> = output.people.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        let person = |id: &str| people.get(id).map_or_else(|| id.to_owned(), |name| (*name).to_owned());
        let account = |id: &str| landed.accounts.get(id).cloned().unwrap_or_else(|| id.to_owned());
        let lines = year
            .tax
            .lines
            .iter()
            .filter(|l| l.base != 0.0 || l.amount != 0.0)
            .map(|l| LineRow {
                label: tr_text(&l.label),
                person: l.person.as_deref().map(person).unwrap_or_default(),
                household: l.person.is_none(),
                base: l.base,
                amount: l.amount,
            })
            .collect();
        Some(InspectorModel {
            index,
            label: year.tax_year.label.clone(),
            ages: ages_at(output, index),
            currency: year.currency.clone(),
            real: year.real,
            what_if: landed.what_if.clone(),
            income: year.income.by_stream.iter().map(|s| (s.name.clone(), s.amount)).collect(),
            income_total: year.income.total,
            withdrawals: year.withdrawals.by_account.iter().map(|w| (account(&w.account), w.amount)).collect(),
            withdrawals_total: year.withdrawals.total,
            lines,
            tax: year.tax.total,
            on_withdrawals: year.tax.on_withdrawals,
            penalties: year.tax.access_penalties,
            margins: year
                .tax
                .margins
                .iter()
                .map(|m| MarginRow {
                    person: person(&m.person),
                    household: false,
                    rate: m.marginal_rate,
                    next_threshold: m.next_threshold,
                })
                .collect(),
        })
    }

    /// The marginal rows as the inspector says them: one row for a shared return, whose lines are the household's and
    /// whose people share one margin, and each person's own row otherwise. That row is the household's
    /// (`household`). People of a shared return whose margins differ keep a row each.
    pub fn margin_rows(&self) -> Vec<MarginRow> {
        let joint = self.lines.iter().any(|l| l.household);
        match self.margins.split_first() {
            Some((first, rest))
                if joint
                    && !rest.is_empty()
                    && rest.iter().all(|m| m.rate == first.rate && m.next_threshold == first.next_threshold) =>
            {
                vec![MarginRow { person: String::new(), household: true, ..first.clone() }]
            }
            _ => self.margins.clone(),
        }
    }

    /// The lines' tax, added up; a reduction counts against it.
    pub fn lines_total(&self) -> f64 {
        self.lines.iter().map(|l| l.amount).sum()
    }

    /// Whether the lines add up to the year's tax, as the inspector says they do: within half a hundredth of the currency
    /// (a penny or a cent) for each line, for the pack may round each line on its own.
    pub fn lines_add_up(&self) -> bool {
        let rounding = 0.005 * self.lines.len().max(1) as f64;
        (self.lines_total() - self.tax).abs() <= rounding + 1e-9
    }
}
