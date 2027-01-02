//! The Uncertainty screen (docs/07 §11.2): the Monte Carlo success rate, a histogram of the age at which the paths
//! that ran short first did, the early and late failures, and the spread of net worth at key ages.
//!
//! The run goes on a thread of its own through `RunControl`, which shows progress and can be cancelled (§11.7 C3): a
//! `project` of the single path, for the ages of each tax year, then `monte_carlo`, which gives the diagnostics. In the
//! what-if mode it is one `what_if` with Monte Carlo instead (C4). `what_if` gives the share of paths that last and the
//! spread, but not the diagnostics, so the histogram and the early and late failures say they are not shown then
//! (rule 15). A newer run cancels an older one, and a cancelled run leaves the last result shown.
//!
//! Back-test cohorts need the user's own history file, which the app can't open yet, and the stress-test editor is not
//! built: both say so (rule 15). Everything here is outcomes in numbers; nothing ranks or recommends (R17).

use crate::chart::{TableData, TableOptions, table, table_toggle};
use crate::flat;
use crate::format::{basis, integer, money, percent, rate};
use crate::header::Header;
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline;
use crate::overview::{self, Gauge};
use crate::panel::Panel;
use crate::pass;
use crate::projection::{self, Failure, PROGRESS_REPAINT, figures_and_disclaimer, warning_out};
use crate::run_guard::CancelOnDrop;
use crate::sampled_paths::{self, PathsModel, PathsState, SampleOut};
use crate::screens::needs::{self, AddForm, Need};
use crate::shell::View;
use crate::shell::results::{OpWarning, read};
use crate::tile::{KeyFigure, key_figures};
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Progress, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::sections::Section;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{ChartStyle, Histogram};
use retirecraft_money::Style;
use retirecraft_ops::analysis::MONTE_CARLO;
use retirecraft_ops::project::{
    Args, BandOut, DEFAULT_PATHS, FiguresOut, Method, Named, Output, PeriodOut, RunControl, TaxYear, TextOut,
};
use retirecraft_ops::{OpError, Session, households};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;

// ---------------------------------------------------------------------------------------------------------------
// The typed result of `monte_carlo` (C2).
// ---------------------------------------------------------------------------------------------------------------

/// The failed paths that first ran short in one tax year.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DepletionOut {
    /// The year the tax year starts in.
    pub tax_year: i32,
    /// The pack's label for it.
    pub label: String,
    /// How many failed paths first ran short in it.
    pub paths: u32,
}

/// What the failed paths had in common (docs/07 §7.5): a description, not a cause.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DiagnosticsOut {
    /// The years after the first retirement in which a failure counts as early.
    pub early_window_years: u32,
    /// The tax year of the first retirement, if anyone retires within the plan.
    pub retirement: Option<TaxYear>,
    /// The failed paths by the tax year they first ran short in, one entry a period; it sums to the failed paths.
    pub depletion_by_tax_year: Vec<DepletionOut>,
    /// Failures before the end of the early window, a path that ran short before retirement included.
    pub early_failures: u32,
    /// Failures after the early window.
    pub late_failures: u32,
    /// What the paths that ran short had in common; `None` when none did.
    #[serde(default)]
    pub failed: Option<GroupOut>,
    /// What the paths that lasted had in common; `None` when none did.
    #[serde(default)]
    pub succeeded: Option<GroupOut>,
    /// The median withdrawal rate in the first full year of retirement across all paths; `None` when there is none.
    #[serde(default)]
    pub median_withdrawal_rate_at_retirement: Option<f64>,
    /// What the engine says about the way the paths are drawn, as a sentence.
    #[serde(default)]
    pub note: String,
}

/// One group of paths, the failed or the lasting: the two figures that `monte_carlo` compares them by (docs/07 §7.7).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct GroupOut {
    /// The paths in the group.
    pub paths: u32,
    /// The return compounded over the first years of retirement, in all, as a fraction (0.31 is 31% over the whole window);
    /// `None` when no path has a figure.
    #[serde(default)]
    pub early_retirement_return: Option<SpreadOut>,
    /// The withdrawal rate in the first full year of retirement, as a fraction; `None` when no path has one.
    #[serde(default)]
    pub withdrawal_rate_at_retirement: Option<SpreadOut>,
}

/// A count's 10th percentile, median and 90th percentile across paths.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct SpreadOut {
    /// The 10th percentile.
    pub p10: f64,
    /// The median.
    pub p50: f64,
    /// The 90th percentile.
    pub p90: f64,
}

/// The result part of `monte_carlo`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MonteCarloResultOut {
    /// The share of paths that lasted to the end of the plan.
    pub success_rate: f64,
    /// The paths that lasted.
    pub succeeded: u32,
    /// The paths that ran.
    pub paths: u32,
    /// The seed they were drawn from.
    pub seed: u64,
    /// Of the paths that lasted, the share with a spending cut; `None` when none lasted.
    pub cut_share: Option<f64>,
    /// Of the paths that lasted with a cut, how many tax years spending was cut in; `None` when there were none.
    pub periods_cut: Option<SpreadOut>,
    /// Whether the bands are in today's money.
    pub real: bool,
    /// Net-worth percentiles, one entry a period.
    pub bands: Vec<MonteCarloBandOut>,
    /// What the failed paths had in common.
    pub diagnostics: DiagnosticsOut,
    /// A sample of whole paths; `None` unless the run asked for it.
    #[serde(default)]
    pub sample: Option<SampleOut>,
}

/// One tax year of `monte_carlo`'s bands: `project`'s band, and the share of paths cut in it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MonteCarloBandOut {
    /// The tax year and its net-worth percentiles.
    #[serde(flatten)]
    pub band: BandOut,
    /// The share of all the paths that ran in which the spending rule cut spending this tax year; `None` when no
    /// rule acts (docs/07 §7.9).
    #[serde(default)]
    pub cut_share: Option<f64>,
}

/// `monte_carlo`.
#[derive(Clone, Debug, Deserialize)]
pub struct MonteCarloOut {
    /// The scenario.
    pub scenario: Named,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// The result.
    pub result: MonteCarloResultOut,
    /// The figures behind it (R18).
    pub figures: FiguresOut,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
    /// What preparing the run noted, in the shape every ops result shares.
    #[serde(default)]
    pub warnings: Vec<OpWarning>,
}

/// A run that landed: the single path, for each tax year's ages, and the Monte Carlo result; in the what-if mode, the
/// `what_if` result, whose Monte Carlo part has no diagnostics.
#[derive(Clone, Debug)]
pub struct Landed {
    /// `project` on the single path, or `what_if` with Monte Carlo.
    pub output: Output,
    /// `monte_carlo`; `None` in the what-if mode.
    pub monte_carlo: Option<MonteCarloOut>,
    /// Whether it ran in the what-if mode, on a copy with the held edits.
    pub what_if: bool,
    /// Whether the scenario has a spending rule that can cut spending.
    pub spending_rule: bool,
}

/// A scenario's spending rule, as `get_household` gives it: only whether there is one is read.
#[derive(Clone, Debug, Default, Deserialize)]
enum RuleOut {
    /// No rule.
    #[default]
    None,
    /// A guardrail, which can cut spending.
    Guardrail(serde::de::IgnoredAny),
}

/// A scenario of `get_household`, for its spending rule.
#[derive(Clone, Debug, Deserialize)]
struct RuleScenarioOut {
    id: String,
    #[serde(default)]
    spending_rule: RuleOut,
}

/// The household of `get_household`, for its scenarios' spending rules.
#[derive(Clone, Debug, Deserialize)]
struct RuleHouseholdOut {
    scenarios: Vec<RuleScenarioOut>,
}

/// `get_household`, for the spending rules.
#[derive(Clone, Debug, Deserialize)]
struct RuleGotOut {
    household: RuleHouseholdOut,
}

/// Whether `scenario` of `household` has a spending rule: `monte_carlo` reports how often spending was cut but not
/// whether a rule could cut it.
pub(crate) fn spending_rule(session: &Session, household: &str, scenario: &str) -> Result<bool, OpError> {
    let got: RuleGotOut =
        read(retirecraft_ops::call(session, households::GET_HOUSEHOLD, json!({ "household": household }))?)?;
    let rule = got.household.scenarios.into_iter().find(|s| s.id == scenario).map(|s| s.spending_rule);
    Ok(matches!(rule, Some(RuleOut::Guardrail(_))))
}

// ---------------------------------------------------------------------------------------------------------------
// The view model.
// ---------------------------------------------------------------------------------------------------------------

/// The failed paths that first ran short in one tax year.
#[derive(Clone, Debug, PartialEq)]
pub struct DepletionBin {
    /// The tax year's label.
    pub tax_year: String,
    /// Each person's age at its start, as "name age".
    pub ages: String,
    /// The first person's age at its start, which names the bin on the chart.
    pub age: Option<u16>,
    /// How many failed paths first ran short in it.
    pub paths: u32,
}

/// When the paths that ran short did so.
#[derive(Clone, Debug, PartialEq)]
pub struct Depletion {
    /// One bin a tax year, in order; the counts add up to `failed`.
    pub bins: Vec<DepletionBin>,
    /// The paths that ran short.
    pub failed: u32,
    /// Those that ran short within the early window after the first retirement, or before it.
    pub early: u32,
    /// Those that ran short later.
    pub late: u32,
    /// The early window, in years.
    pub window_years: u32,
    /// The tax year of the first retirement.
    pub retirement: Option<String>,
}

/// Net worth across the paths at one key age.
#[derive(Clone, Debug, PartialEq)]
pub struct SpreadRow {
    /// The tax year's label, with why it is a key age.
    pub tax_year: String,
    /// Each person's age at its start.
    pub ages: String,
    /// The 10th, 25th, 50th, 75th and 90th percentiles.
    pub percentiles: [f64; 5],
}

/// What the Uncertainty screen shows, built from a run that landed (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct UncertaintyModel {
    /// Whether the result is a what-if's.
    pub what_if: bool,
    /// The share of paths that last, and how many ran.
    pub gauge: Gauge,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// When the paths that ran short did so; `None` for a what-if, whose result has no diagnostics.
    pub depletion: Option<Depletion>,
    /// Net worth across the paths at the key ages.
    pub spread: Vec<SpreadRow>,
    /// How the paths that ran short differed from the ones that lasted; `None` for a what-if, whose result has no
    /// diagnostics.
    pub contrast: Option<Contrast>,
}

/// How the paths that ran short differed from the ones that lasted: two figures for each group, as the run gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct Contrast {
    /// The years from the first retirement the early return is over.
    pub window_years: u32,
    /// The paths that ran short; `None` when none did.
    pub failed: Option<GroupOut>,
    /// The paths that lasted; `None` when none did.
    pub lasting: Option<GroupOut>,
    /// The median withdrawal rate in the first full year of retirement across all paths.
    pub median_rate: Option<f64>,
    /// What the engine notes about the way the paths are drawn.
    pub note: String,
}

/// The single path's period of tax year `tax_year`.
fn period_of(output: &Output, tax_year: i32) -> Option<&PeriodOut> {
    output.periods.iter().find(|p| p.tax_year == tax_year)
}

/// Each person's age at the start of tax year `tax_year`, as "name age"; empty when the single path has no such year.
pub(crate) fn ages_of(output: &Output, tax_year: i32) -> String {
    let Some(period) = period_of(output, tax_year) else { return String::new() };
    let ages: Vec<String> = output
        .people
        .iter()
        .zip(&period.ages)
        .map(|(p, age)| trf("{person} {age}", &[("person", &p.name), ("age", &age.to_string())]))
        .collect();
    ages.join(", ")
}

impl Depletion {
    /// The bin the most paths first ran short in, the earliest of equals; `None` when none ran short.
    pub fn fullest(&self) -> Option<usize> {
        let (at, bin) = self.bins.iter().enumerate().max_by_key(|(i, bin)| (bin.paths, std::cmp::Reverse(*i)))?;
        (bin.paths > 0).then_some(at)
    }
}

impl UncertaintyModel {
    /// The model of a run that landed; `None` when its result has no Monte Carlo part.
    pub fn of(landed: &Landed) -> Option<UncertaintyModel> {
        let output = &landed.output;
        let (gauge, bands, currency, real, depletion, contrast) = match &landed.monte_carlo {
            Some(mc) => {
                let r = &mc.result;
                let gauge = Gauge {
                    success_rate: r.success_rate.clamp(0.0, 1.0),
                    paths: r.paths,
                    seed: r.seed,
                    cut_share: r.cut_share,
                    spending_rule: landed.spending_rule,
                };
                let d = &r.diagnostics;
                let bins = d
                    .depletion_by_tax_year
                    .iter()
                    .map(|bin| DepletionBin {
                        tax_year: bin.label.clone(),
                        ages: ages_of(output, bin.tax_year),
                        age: period_of(output, bin.tax_year).and_then(|p| p.ages.first().copied()),
                        paths: bin.paths,
                    })
                    .collect();
                let depletion = Depletion {
                    bins,
                    failed: r.paths.saturating_sub(r.succeeded),
                    early: d.early_failures,
                    late: d.late_failures,
                    window_years: d.early_window_years,
                    retirement: d.retirement.as_ref().map(|y| y.label.clone()),
                };
                let bands: Vec<BandOut> = r.bands.iter().map(|b| b.band.clone()).collect();
                let contrast = Contrast {
                    window_years: d.early_window_years,
                    failed: d.failed.clone(),
                    lasting: d.succeeded.clone(),
                    median_rate: d.median_withdrawal_rate_at_retirement,
                    note: d.note.clone(),
                };
                (gauge, bands, mc.currency.clone(), r.real, Some(depletion), Some(contrast))
            }
            None => {
                let mc = output.monte_carlo.as_ref()?;
                let gauge = Gauge {
                    success_rate: mc.success_rate.clamp(0.0, 1.0),
                    paths: mc.paths,
                    seed: mc.seed,
                    cut_share: mc.cut_share,
                    spending_rule: mc.spending_rule,
                };
                (gauge, mc.bands.clone(), output.currency.clone(), output.real, None, None)
            }
        };
        let retirement = depletion.as_ref().and_then(|d| d.retirement.clone());
        let spread = spread_rows(output, &bands, retirement.as_deref());
        Some(UncertaintyModel { what_if: landed.what_if, gauge, currency, real, depletion, spread, contrast })
    }
}

/// The key ages the spread is shown at: the plan's start, the first retirement, each tenth birthday of the first
/// person, and the plan's end. Pack-neutral: no age here is a country's.
fn spread_rows(output: &Output, bands: &[BandOut], retirement: Option<&str>) -> Vec<SpreadRow> {
    let last = bands.len().saturating_sub(1);
    let mut rows = Vec::new();
    for (i, band) in bands.iter().enumerate() {
        let first_age = period_of(output, band.tax_year).and_then(|p| p.ages.first().copied());
        let why = if i == 0 {
            Some(tr("start of the plan"))
        } else if retirement == Some(band.label.as_str()) {
            Some(tr("first retirement"))
        } else if i == last {
            Some(tr("end of the plan"))
        } else if first_age.is_some_and(|age| age % 10 == 0) {
            Some("")
        } else {
            None
        };
        let Some(why) = why else { continue };
        let tax_year = if why.is_empty() {
            band.label.clone()
        } else {
            trf("{year} ({why})", &[("year", &band.label), ("why", why)])
        };
        rows.push(SpreadRow {
            tax_year,
            ages: ages_of(output, band.tax_year),
            percentiles: [band.p10, band.p25, band.p50, band.p75, band.p90],
        });
    }
    rows
}

// ---------------------------------------------------------------------------------------------------------------
// The screen.
// ---------------------------------------------------------------------------------------------------------------

/// A run on its own thread.
struct Job {
    handle: JoinHandle<Result<Landed, OpError>>,
    control: CancelOnDrop<RunControl>,
    paths: u32,
}

/// The arguments of `monte_carlo` the screen sends: the scenario's own seed and money, and the paths asked for.
#[derive(Serialize)]
struct MonteCarloArgs<'a> {
    household: &'a str,
    scenario: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    paths: Option<u32>,
    /// Also the sample of whole paths, which only Uncertainty draws.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    sample: bool,
}

/// `monte_carlo` for `scenario` of `household`, with `paths` paths or the operation's default, and with the sample of
/// whole paths when `sample`. The Overview asks it for when the paths that ran short first did so, which `project` does
/// not say, and leaves the sample out.
pub(crate) fn run_monte_carlo(
    session: &Session,
    household: &str,
    scenario: &str,
    paths: Option<u32>,
    sample: bool,
    control: Option<&RunControl>,
) -> Result<MonteCarloOut, OpError> {
    let request = MonteCarloArgs { household, scenario, paths, sample };
    let request = serde_json::to_value(request).map_err(|e| OpError::Internal(e.to_string()))?;
    read(retirecraft_ops::call_with(session, MONTE_CARLO, request, control)?)
}

/// The run: the single path then `monte_carlo`, or one `what_if` with Monte Carlo.
fn run(session: &Session, args: &Args, edits: Option<&[Value]>, control: &RunControl) -> Result<Landed, OpError> {
    if let Some(edits) = edits {
        let args = Args { method: Some(Method::MonteCarlo), ..args.clone() };
        let output = projection::call(session, &args, Some(edits), Some(control))?;
        let spending_rule = output.monte_carlo.as_ref().is_some_and(|mc| mc.spending_rule);
        return Ok(Landed { output, monte_carlo: None, what_if: true, spending_rule });
    }
    let single = Args { method: Some(Method::Deterministic), paths: None, ..args.clone() };
    let output = projection::call(session, &single, None, None)?;
    let spending_rule = spending_rule(session, &args.household, &args.scenario)?;
    let monte_carlo = run_monte_carlo(session, &args.household, &args.scenario, args.paths, true, Some(control))?;
    Ok(Landed { output, monte_carlo: Some(monte_carlo), what_if: false, spending_rule })
}

/// The Uncertainty screen of one scenario of one household.
pub struct UncertaintyScreen {
    session: Session,
    household: String,
    scenario: String,
    /// The shell's what-if edits, when the screen runs `what_if`.
    edits: Option<Vec<Value>>,
    /// The Monte Carlo paths a run asks for; the operation's default unless set.
    paths: Option<u32>,
    /// The last run that landed.
    landed: Option<Landed>,
    /// Why the last run failed, while it stands.
    failure: Option<Failure>,
    job: Option<Job>,
    /// How many runs, good, failed or cancelled, have landed.
    runs: u64,
    /// Whether the latest run to land was cancelled.
    cancelled: bool,
    /// The histogram's bin the slider is on.
    bin: f64,
    /// Whether the histogram shows as a table.
    table: bool,
    /// The sampled paths of the last run that landed, made once when it landed (#667).
    sampled: Option<PathsModel>,
    /// The path in focus and the tax year read on the sampled paths.
    paths_state: PathsState,
    /// What the last run to land is to be announced as, until the shell or the screen says it.
    said: Option<String>,
    /// What the plan still needs, set by the shell before each frame: said above the results, and with no spending
    /// what is measured against it is not shown (#392).
    needs: Vec<Need>,
    /// The form a button of what the plan still needs asked for, for the shell to open.
    wants_form: Option<AddForm>,
    /// The link back to the Overview was pressed, for the shell to open it.
    wants_overview: bool,
}

impl UncertaintyScreen {
    /// The screen of `scenario` of `household`; with `edits`, of a copy with the what-if edits applied. Its first run
    /// starts at once, off the calling thread.
    pub fn new(
        session: Session,
        household: impl Into<String>,
        scenario: impl Into<String>,
        edits: Option<Vec<Value>>,
    ) -> Self {
        let mut screen = UncertaintyScreen {
            session,
            household: household.into(),
            scenario: scenario.into(),
            edits,
            paths: None,
            landed: None,
            failure: None,
            job: None,
            runs: 0,
            cancelled: false,
            bin: 0.0,
            table: false,
            sampled: None,
            paths_state: PathsState::default(),
            said: None,
            needs: Vec::new(),
            wants_form: None,
            wants_overview: false,
        };
        screen.start();
        screen
    }

    /// Runs again, because what it shows changed: the household, or the what-if edits. The last result stays shown
    /// until the new one lands.
    pub fn rerun(&mut self, edits: Option<Vec<Value>>) {
        self.edits = edits;
        self.start();
    }

    /// Asks for `paths` paths from the next run on, and starts one: for scripts and tests.
    pub fn set_paths(&mut self, paths: u32) {
        self.paths = Some(paths);
        self.start();
    }

    /// The last run that landed.
    pub fn landed(&self) -> Option<&Landed> {
        self.landed.as_ref()
    }

    /// What the screen shows, as plain data; `None` before a run has landed.
    pub fn model(&self) -> Option<UncertaintyModel> {
        self.landed.as_ref().and_then(UncertaintyModel::of)
    }

    /// The sampled paths of the last run that landed; `None` before one has, and for a what-if result.
    pub fn sampled_paths(&self) -> Option<&PathsModel> {
        self.sampled.as_ref()
    }

    /// The path in focus and the tax year read on the sampled paths.
    pub fn paths_state(&self) -> PathsState {
        self.paths_state
    }

    /// Why the last run failed, if it did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Whether a run is going, or has finished and not yet been taken ([`UncertaintyScreen::poll_job`]).
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Whether a run is going and has not finished: one that Cancel would stop.
    pub fn working(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.handle.is_finished())
    }

    /// Whether the result shown was run in the other mode than the screen runs in now: of the household as saved in the
    /// what-if mode, or of a what-if copy outside it.
    pub fn shows_other_mode(&self) -> bool {
        self.landed.as_ref().is_some_and(|landed| landed.what_if != self.edits.is_some())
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
            self.said = Some(match (&self.failure, self.model()) {
                (None, Some(model)) => {
                    trf("Simulated paths finished. {result}", &[("result", &overview::gauge_text(&model.gauge))])
                }
                _ => tr("The simulated paths could not run.").to_owned(),
            });
        }
        true
    }

    /// What the last run to land is to be announced as, taken: whoever takes it says it, once.
    pub fn take_announcement(&mut self) -> Option<String> {
        self.said.take()
    }

    /// How many runs have landed since the screen was made.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// Whether the latest run to land was cancelled.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// The run going now: how many of its paths have finished, and how many it runs.
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed).min(job.paths), job.paths))
    }

    /// Asks the run going now to stop. The last result stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Shows the histogram as a table, or as the chart.
    pub fn set_table(&mut self, on: bool) {
        self.table = on;
    }

    /// The warnings of the last run that landed, each by its tax year, for the shell's store (C8).
    pub fn warnings(&self) -> Vec<OpWarning> {
        let Some(landed) = &self.landed else { return Vec::new() };
        match &landed.monte_carlo {
            Some(mc) => mc.warnings.iter().cloned().map(|w| warning_out(w, &landed.output.periods)).collect(),
            None => landed.output.warnings.clone(),
        }
    }

    /// Waits for the run going now, if any, and takes its result: for scripts and tests.
    pub fn wait(&mut self) {
        if let Some(job) = self.job.take() {
            self.land(job.handle.join());
        }
    }

    /// Starts a run, cancelling one still going: its result would be for what is no longer shown.
    fn start(&mut self) {
        if let Some(old) = self.job.take() {
            old.control.cancel.store(true, Ordering::Relaxed);
        }
        let args = Args {
            household: self.household.clone(),
            scenario: self.scenario.clone(),
            real: None,
            scenario_pack: None,
            method: None,
            paths: self.paths,
            seed: None,
        };
        let paths = self.paths.unwrap_or(DEFAULT_PATHS);
        let control = CancelOnDrop::new(RunControl::default());
        let (session, shared, edits) = (self.session.clone(), control.share(), self.edits.clone());
        let handle = std::thread::spawn(move || run(&session, &args, edits.as_deref(), &shared));
        self.job = Some(Job { handle, control, paths });
    }

    fn land(&mut self, joined: std::thread::Result<Result<Landed, OpError>>) {
        self.runs += 1;
        self.cancelled = false;
        match joined {
            Ok(Ok(landed)) => {
                self.landed = Some(landed);
                self.failure = None;
                // The slider starts on the bin the most paths ran short in, which the chart's name speaks of too.
                let depletion = self.model().and_then(|m| m.depletion);
                let fullest = depletion.as_ref().and_then(Depletion::fullest).unwrap_or_default();
                self.bin = fullest as f64;
                // The sampled paths are read at the same tax year, with no path in focus: the old one is not in the new sample.
                self.sampled = self.landed.as_ref().and_then(PathsModel::of);
                self.paths_state = PathsState { focus: None, year: fullest as f64 };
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

    /// Takes the run's result if it has finished, and says so unless the shell already has (C3). Asks for frames while
    /// it goes. A measuring run takes neither the run nor what it says, so the real run of the same pass takes and says
    /// them, as craft-ui's container contract asks (#205, #212).
    fn poll(&mut self, ctx: &Context) {
        if pass::real(ctx) {
            self.poll_job();
        }
        if self.job.is_some() {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        pass::announce(ctx, || self.take_announcement());
    }

    /// Sets what the plan still needs, so the screen says it above the results (#392).
    pub fn set_needs(&mut self, needs: Vec<Need>) {
        self.needs = needs;
    }

    /// The form a button of what the plan still needs asked for since the last call, for the shell to open.
    pub fn take_form_request(&mut self) -> Option<AddForm> {
        self.wants_form.take()
    }

    /// Whether the link back to the Overview was pressed since the last call, for the shell to open it. The share of
    /// paths that last is said there, once, and not repeated here.
    pub fn take_overview_request(&mut self) -> bool {
        std::mem::take(&mut self.wants_overview)
    }

    /// Shows the screen.
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        let progress = self.progress();
        let model = self.model();
        let spending = !needs::no_spending(&self.needs);
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            if let Some(landed) = &self.landed {
                let output = &landed.output;
                Header {
                    household: &output.household.name,
                    plan: &output.scenario.name,
                    sample: output.household.sample,
                    one_path: false,
                }
                .show(ui);
                if self.shows_other_mode() {
                    // A result of the other mode stays only until its rerun lands; it says whose it is.
                    let text = if landed.what_if {
                        tr("This result is of the what-if copy, not of the household as saved: the household's own run has given no result yet.")
                    } else {
                        tr("This result is of the household as saved, not of the what-if copy: the what-if run has given no result yet.")
                    };
                    Notice::new(Tone::Warn, text).show(ui);
                } else if landed.what_if {
                    Notice::new(
                        Tone::Info,
                        tr("What-if result: the held edits are applied to a copy of the household. Nothing is saved."),
                    )
                    .show(ui);
                }
            }
            if let Some((done, paths)) = progress {
                let share = if paths > 0 { f64::from(done) / f64::from(paths) } else { 0.0 };
                let text = trf(
                    "Running the simulated paths: {done} of {paths}.",
                    &[("done", &integer(u64::from(done))), ("paths", &integer(u64::from(paths)))],
                );
                Text::new(text).show(ui);
                Progress::new(share as f32).label(tr("Simulated paths progress")).show(ui);
                if self.landed.is_some() {
                    Text::new(tr("Updating: the result below is the last one, until the new run finishes."))
                        .shade(Shade::Muted)
                        .show(ui);
                }
            }
            if let Some(failure) = &self.failure {
                let text = trf(
                    "The simulated paths could not run: {message} ({code})",
                    &[("message", &crate::i18n::tr_text(&failure.message)), ("code", &failure.code)],
                );
                Notice::new(Tone::Warn, text).show(ui);
            }
            let form = if self.needs.is_empty() { None } else { needs::show(ui, &self.needs, View::Uncertainty) };
            let (Some(landed), Some(model)) = (&self.landed, &model) else {
                if self.landed.is_some() {
                    Text::new(tr("This result has no simulated paths.")).show(ui);
                }
                return (form, false);
            };
            let mut overview = false;
            // One column: a chart that fills its width is drawn whole only outside a grid's cells.
            Stack::new().gap(Gap::Section).show(ui, |ui, _| {
                if spending {
                    overview = show_overview_link(ui, model);
                    show_depletion(ui, model, &mut self.bin, &mut self.table);
                    sampled_paths::show(ui, self.sampled.as_ref(), landed.what_if, &mut self.paths_state);
                    show_failures(ui, model);
                } else {
                    needs::needs_spending(ui);
                }
                show_spread(ui, model);
                not_built(ui);
            });
            let (figures, disclaimer) = match &landed.monte_carlo {
                Some(mc) => (&mc.figures, &mc.disclaimer),
                None => (&landed.output.figures, &landed.output.disclaimer),
            };
            figures_and_disclaimer(ui, figures, disclaimer);
            (form, overview)
        });
        // The body may run twice, measuring and then for real: the real run's press, once.
        let (form, overview) = shown.settle(|_, pressed| std::mem::take(pressed)).unwrap_or_default();
        self.wants_form = self.wants_form.or(form);
        self.wants_overview |= overview;
    }
}

/// What stands where the share of paths that last was: a link to the Overview, which says it once, as the first of its key
/// figures, and, with a spending rule, how often it cut spending among the paths that lasted. Returns whether the link
/// was pressed.
fn show_overview_link(ui: &mut Ui, model: &UncertaintyModel) -> bool {
    let gauge = &model.gauge;
    if let Some(cut) = gauge.cut_share.filter(|share| gauge.spending_rule || *share > 0.0) {
        Text::new(trf(
            "Of the paths that lasted, {share} had the plan's spending rule cut spending at least once.",
            &[("share", &percent(cut))],
        ))
        .show(ui);
    }
    flat::icon_button(tr("See the share of simulated paths that last"), flat::ROW_CLOSED)
        .description(tr(
            "Opens Overview, where the share of simulated paths that last to the end of the plan is the first figure.",
        ))
        .show(ui)
        .clicks
        > 0
}

/// The histogram's numbers as a sentence, for its accessibility node.
fn histogram_summary(heading: &str, depletion: &Depletion) -> String {
    let summary = match depletion.fullest().and_then(|at| depletion.bins.get(at)) {
        Some(bin) => trf(
            "{failed} paths ran short. The most did so first in tax year {year} ({ages}): {n} paths.",
            &[
                ("failed", &integer(u64::from(depletion.failed))),
                ("year", &bin.tax_year),
                ("ages", &bin.ages),
                ("n", &integer(u64::from(bin.paths))),
            ],
        ),
        None => tr("No path ran short.").to_owned(),
    };
    trf("{heading}: {summary}", &[("heading", heading), ("summary", &summary)])
}

/// The histogram of when the paths that ran short first did, with its slider and its table.
fn show_depletion(ui: &mut Ui, model: &UncertaintyModel, bin: &mut f64, as_table: &mut bool) {
    let heading = tr("When the paths that ran short first did, by age");
    Panel::new(heading).show(ui, |ui| depletion_body(ui, heading, model, bin, as_table));
}

/// What the histogram's panel holds under its title.
fn depletion_body(ui: &mut Ui, heading: &str, model: &UncertaintyModel, bin: &mut f64, as_table: &mut bool) {
    let Some(depletion) = &model.depletion else {
        Text::new(tr(
            "Not shown for a what-if result yet: what-if gives the share of paths that last and the spread, but not when the paths that ran short did so.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        return;
    };
    if depletion.failed == 0 {
        Text::new(tr("No simulated path ran short, so there is no age to show.")).show(ui);
        if let Some(c) = &model.contrast {
            show_contrast(ui, c);
        }
        return;
    }
    let counts: Vec<f64> = depletion.bins.iter().map(|b| f64::from(b.paths)).collect();
    let edges: Vec<f64> = (0..=counts.len()).map(|i| i as f64).collect();
    let ages: Vec<String> = depletion
        .bins
        .iter()
        .map(|b| b.age.map(|a| a.to_string()).unwrap_or_default())
        .chain(depletion.bins.last().and_then(|b| b.age).map(|a| (a + 1).to_string()))
        .collect();
    let index = (bin.round().max(0.0) as usize).min(counts.len().saturating_sub(1));
    if *as_table {
        let rows = depletion
            .bins
            .iter()
            .map(|b| {
                let share = if depletion.failed > 0 { f64::from(b.paths) / f64::from(depletion.failed) } else { 0.0 };
                vec![b.tax_year.clone(), b.ages.clone(), integer(u64::from(b.paths)), percent(share)]
            })
            .collect();
        let data = TableData {
            label: trf("{heading}, as a table", &[("heading", heading)]),
            headers: vec![
                tr("Tax year").to_owned(),
                tr("Ages").to_owned(),
                tr("Paths that first ran short").to_owned(),
                tr("Share of the paths that ran short").to_owned(),
            ],
            rows,
        };
        table(ui, &data, &TableOptions::full_height());
    } else {
        let (summary, labels) = (histogram_summary(heading, depletion), ages.clone());
        let patterns = crate::chart::patterns(ui);
        Picture::painter(summary, ThumbAspect::new(3, 1), move |cx: &ContentPainterCx<'_>, rect| {
            let style = ChartStyle::from_tokens(cx.style_cx().tokens).with_patterns(patterns);
            let count = |v: f64| integer(v.max(0.0) as u64);
            let edge = |v: f64| labels.get(v.round().max(0.0) as usize).cloned().unwrap_or_default();
            Histogram::new(&edges, &counts).paint(&cx.painter, rect, &style, &count, &edge, Some(index));
        })
        .extent(PictureSize::Fill)
        .show(ui);
    }
    table_toggle(ui, as_table);
    let readout = depletion
        .bins
        .get(index)
        .map(|b| {
            trf(
                "Tax year {year} ({ages}): {n} of the {failed} paths that ran short first did so in it.",
                &[
                    ("year", &b.tax_year),
                    ("ages", &b.ages),
                    ("n", &integer(u64::from(b.paths))),
                    ("failed", &integer(u64::from(depletion.failed))),
                ],
            )
        })
        .unwrap_or_default();
    let top = depletion.bins.len().saturating_sub(1) as f64;
    Field::new(tr("Tax year of the first shortfall")).show(ui, |ui, _| {
        Slider::new(Bind::bound(bin), 0.0..=top).step(1.0).value_text(readout.clone()).show(ui);
    });
    Text::new(readout).show(ui);
    about_depletion(ui);
    if let Some(c) = &model.contrast {
        show_contrast(ui, c);
    }
}

/// What the histogram shows and how to read it, in a fold that opens only when the user opens it and starts closed.
fn about_depletion(ui: &mut Ui) {
    Section::new(tr("About this chart")).id_salt("about_depletion").initially_open(false).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Text::new(tr(
                "A simulated path ran short in the first tax year in which its spending and tax were not paid in full. Each bar is a tax year, named by the first person's age at its start; its height is how many of the paths that ran short first did so in it.",
            ))
            .show(ui);
            Text::new(tr(
                "The slider steps along the tax years and says each one's count, and \"Show as table\" gives the same counts with the share of the paths that ran short.",
            ))
            .show(ui);
        });
    });
}

/// A fraction as a percentage with one decimal; a figure that rounds to nothing is 0.0%, never "-0.0%".
fn figure_rate(value: f64) -> String {
    rate(if (value * 1000.0).round() == 0.0 { 0.0 } else { value })
}

/// A group's tile for the figure `spread` gives (a fraction, as a percentage with one decimal), with the 10th to 90th
/// percentile in its line. `label` and `measure` are already in the user's language; the tile is named with the comparison it is in.
fn group_tile(label: &'static str, measure: &'static str, group: &GroupOut, spread: Option<&SpreadOut>) -> KeyFigure {
    let (figure, line) = match spread {
        Some(s) => (
            figure_rate(s.p50),
            trf(
                "10th to 90th percentile: {low} to {high}. The group has {paths}.",
                &[
                    ("low", &figure_rate(s.p10)),
                    ("high", &figure_rate(s.p90)),
                    ("paths", &trn(u64::from(group.paths), "{n} path", "{n} paths")),
                ],
            ),
        ),
        None => (tr("No figure").to_owned(), tr("No path in this group gives this figure.").to_owned()),
    };
    let name = trf(
        "{label}: {figure}. {measure}. {line}",
        &[("label", label), ("figure", &figure), ("measure", measure), ("line", &line)],
    );
    KeyFigure::new(label, figure, line).named(name)
}

/// One comparison: a heading, a line saying what it measures, and the tiles, each named by its words so colour is
/// never what tells them apart.
fn show_comparison(ui: &mut Ui, heading: &'static str, what: String, tiles: &[KeyFigure]) {
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        outline::subheading_at(ui, heading, outline::SUBSECTION_LEVEL + 1);
        Text::new(what.clone()).shade(Shade::Muted).show(ui);
        key_figures(ui, heading, tiles);
    });
}

/// How the paths that ran short differed from the ones that lasted: the return early in retirement, in all, and the
/// withdrawal rate in the first full year of it, for each group (docs/07 §7.7). Figures only (R17).
pub fn show_contrast(ui: &mut Ui, c: &Contrast) {
    outline::inner_heading(ui, tr("How the paths that ran short differed from the ones that lasted"));
    Stack::new().gap(Gap::Section).show(ui, |ui, _| show_contrast_body(ui, c));
}

fn show_contrast_body(ui: &mut Ui, c: &Contrast) {
    let present: Vec<(&'static str, &GroupOut)> =
        [(tr("Paths that ran short"), c.failed.as_ref()), (tr("Paths that lasted"), c.lasting.as_ref())]
            .into_iter()
            .filter_map(|(label, group)| group.map(|g| (label, g)))
            .collect();
    match (&c.failed, &c.lasting) {
        (None, None) => {
            Text::new(tr("No simulated path ran, so there is nothing to compare.")).show(ui);
            return;
        }
        (None, Some(_)) => {
            Text::new(tr(
                "No simulated path ran short, so there is no group of paths that ran short to compare with: the figures are of the paths that lasted.",
            ))
            .show(ui);
        }
        (Some(_), None) => {
            Text::new(tr(
                "Every simulated path ran short, so there is no group of paths that lasted to compare with: the figures are of the paths that ran short.",
            ))
            .show(ui);
        }
        (Some(_), Some(_)) => {}
    }
    let none =
        present.iter().all(|(_, g)| g.early_retirement_return.is_none() && g.withdrawal_rate_at_retirement.is_none())
            && c.median_rate.is_none();
    if none {
        Text::new(tr(
            "No path gives these figures: nobody retires within the plan, or no path has a full year of retirement to measure.",
        ))
        .show(ui);
        about_contrast(ui, c);
        return;
    }
    let years = trn(u64::from(c.window_years), "{n} year", "{n} years");
    let tiles = |measure: &'static str, pick: fn(&GroupOut) -> Option<&SpreadOut>| -> Vec<KeyFigure> {
        present.iter().map(|(label, g)| group_tile(label, measure, g, pick(g))).collect()
    };
    let returns = tr("Returns early in retirement");
    show_comparison(
        ui,
        returns,
        trf(
            "The return of each path over the first {years} of retirement, in all. The figure is the median.",
            &[("years", &years)],
        ),
        &tiles(returns, |g| g.early_retirement_return.as_ref()),
    );
    let rates = tr("Withdrawal rate in the first full year of retirement");
    let mut what = tr(
        "What the path took out that year, as a share of its net worth at the start of it. The figure is the median.",
    )
    .to_owned();
    if let Some(median) = c.median_rate {
        what.push(' ');
        what.push_str(&trf(
            "Across all the paths that have the figure, the median is {median}.",
            &[("median", &figure_rate(median))],
        ));
    }
    show_comparison(ui, rates, what, &tiles(rates, |g| g.withdrawal_rate_at_retirement.as_ref()));
    about_contrast(ui, c);
}

/// What the comparisons mean and how the groups are formed, in a fold that opens only when the user opens it and starts
/// closed.
fn about_contrast(ui: &mut Ui, c: &Contrast) {
    Section::new(tr("About these comparisons")).id_salt("about_contrast").initially_open(false).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Text::new(tr(
                "A path ran short if a year's spending and tax could not be paid in full from its liquid accounts; the others lasted to the end of the plan. The two groups are formed that way, and each figure is the median of its group, with the 10th and 90th percentiles beside it.",
            ))
            .show(ui);
            Text::new(trf(
                "\"Early\" means the first {years} from the first retirement. A path's early return is its return compounded over that whole time, not a yearly rate; a year with nothing left to grow counts as no change.",
                &[("years", &trn(u64::from(c.window_years), "{n} year", "{n} years"))],
            ))
            .show(ui);
            Text::new(tr(
                "The withdrawal rate is the gross amount taken out in the first full year of retirement over net worth at the start of that year. These are figures about what happened on the simulated paths, not a range to aim for.",
            ))
            .show(ui);
            if !c.note.is_empty() {
                Text::new(tr_text(&c.note)).show(ui);
            }
        });
    });
}

/// The early and late failures in words. They are counted from the first retirement, so with nobody retiring within
/// the plan they are not defined, and no count is given (the engine leaves both at 0 then).
pub fn failures_text(d: &Depletion) -> String {
    if d.failed == 0 {
        return tr("No simulated path ran short.").to_owned();
    }
    let failed = integer(u64::from(d.failed));
    let Some(year) = &d.retirement else {
        return trf(
            "{failed} paths ran short. Nobody retires within the plan, so they are not split into early and late failures: that split is counted from the first retirement.",
            &[("failed", &failed)],
        );
    };
    let window = trn(u64::from(d.window_years), "{n} year", "{n} years");
    trf(
        "Of the {failed} paths that ran short, {early} did so before the first retirement or within {window} of it (from tax year {year}), and {late} later.",
        &[
            ("failed", &failed),
            ("early", &integer(u64::from(d.early))),
            ("window", &window),
            ("year", year),
            ("late", &integer(u64::from(d.late))),
        ],
    )
}

/// The early and late failures: how many of the paths that ran short did so soon after the first retirement.
fn show_failures(ui: &mut Ui, model: &UncertaintyModel) {
    outline::heading(ui, tr("Early and late failures"));
    let Some(d) = &model.depletion else {
        Text::new(tr("Not shown for a what-if result yet, for the same reason as the chart beside it."))
            .shade(Shade::Muted)
            .show(ui);
        return;
    };
    Text::new(failures_text(d)).show(ui);
}

/// Net worth across the paths at the key ages, as a table.
fn show_spread(ui: &mut Ui, model: &UncertaintyModel) {
    let heading = trf("Net worth at key ages, {basis}", &[("basis", basis(model.real))]);
    let cur = |v: f64| money(&model.currency, v, Style::NoMinor);
    let mut headers = vec![tr("Tax year").to_owned(), tr("Ages").to_owned()];
    for h in [tr("10th percentile"), tr("25th percentile"), tr("Median"), tr("75th percentile"), tr("90th percentile")]
    {
        headers.push(h.to_owned());
    }
    let rows = model
        .spread
        .iter()
        .map(|row| {
            let mut cells = vec![row.tax_year.clone(), row.ages.clone()];
            cells.extend(row.percentiles.iter().map(|v| cur(*v)));
            cells
        })
        .collect();
    let data = TableData { label: heading.clone(), headers, rows };
    Panel::new(heading).show(ui, |ui| table(ui, &data, &TableOptions::full_height()));
}

/// What the screen is to hold and does not yet (rule 15).
fn not_built(ui: &mut Ui) {
    outline::heading(ui, tr("Back-tests and stress tests"));
    Text::new(tr(
        "Back-test cohorts are not built on this screen yet. They need your own history file, which the app can't open yet; retirecraft-cli runs a back-test from one.",
    ))
    .show(ui);
    Text::new(tr("The stress-test editor is not built yet. Nothing here changes the plan's stress tests.")).show(ui);
}
