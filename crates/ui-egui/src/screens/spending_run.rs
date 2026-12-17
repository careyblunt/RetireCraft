//! The Spending screen's run (docs/07 §11.2 "Spending", §7.9, §7.10): its typed `sustainable_spending` result (§11.7
//! C2), the run on a worker thread (C3), and what the screen shows of it (C1). The view is in
//! [`super::spending_view`].
//!
//! **The run.** Up to three steps, on a thread of their own, each through a `RunControl` that shows how far it has gone
//! and stops it when cancelled:
//! 1. when the scenario has a guardrail, the single path's tax years, each with the share of discretionary spending
//!    the rule cut in it (`project`, then `explain_year` of each year, as the Cash flow screen reads them);
//! 2. when the scenario has a guardrail, `monte_carlo`, for how often the rule cut spending across the simulated
//!    paths: the share of the paths that lasted with a cut, how many tax years were cut in them, and the share of all
//!    the paths cut in each tax year;
//! 3. `sustainable_spending`, at the share, band and scope the screen's settings give.
//!
//! A newer run cancels an older one, and a cancelled run leaves the last result shown.
//!
//! **The what-if mode.** None of these operations takes the what-if edits, so in the mode the run reads a copy of the
//! household with the held edits applied, as the Cash flow screen does ([`super::common::read_household`]), and the
//! screen says so (C4).
//!
//! Nothing here ranks or recommends a level (R17): each is what happens at a share the user chose.

use super::cash_flow::{self, ExplainOut};
use super::common::{Reading, Replayed};
use crate::format::{money, percent};
use crate::i18n::{tr, trf};
use crate::projection::{Failure, warning_out};
use crate::run_guard::{Cancel, CancelOnDrop};
use crate::sentences::Said;
use crate::shell::results::{OpWarning, read};
use crate::uncertainty::{MonteCarloOut, SpreadOut};
use retirecraft_money::Style;
use retirecraft_ops::analysis::{MONTE_CARLO, SUSTAINABLE_SPENDING};
use retirecraft_ops::project::{DEFAULT_PATHS, FiguresOut, Named, Output, RunControl, TextOut};
use retirecraft_ops::{OpError, Session};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::thread::JoinHandle;

// ---------------------------------------------------------------------------------------------------------------
// The typed result of `sustainable_spending` (C2).
// ---------------------------------------------------------------------------------------------------------------

/// Which expense streams the search scales (docs/07 §7.10).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Every expense stream.
    #[default]
    All,
    /// The discretionary streams alone.
    DiscretionaryOnly,
}

/// What the search for one share came to.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// A level was found.
    Found,
    /// Even with the scaled spending at zero the plan does not reach the share.
    TargetUnreachable,
    /// The plan still reaches the share at the largest level the search tries.
    AboveSearchRange,
}

/// The spending level at one share of paths.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LevelOut {
    /// The share of paths asked for.
    pub target: f64,
    /// What the search came to.
    pub outcome: Outcome,
    /// The factor the scaled streams were multiplied by; `None` unless found.
    pub factor: Option<f64>,
    /// The yearly spending, in today's money; `None` unless found.
    pub annual_spending: Option<f64>,
    /// The share of paths that last at that level.
    pub success_rate: f64,
    /// What it means, in English.
    pub statement: String,
}

/// The plan's own spending and the share of paths that last with it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CurrentOut {
    /// The plan's own yearly spending, in today's money.
    pub annual_spending: f64,
    /// The share of paths that last with it.
    pub success_rate: f64,
    /// The month the yearly figures are counted in, `YYYY-MM`.
    pub first_month: Option<String>,
}

/// `sustainable_spending`: the yearly spending at which a chosen share of simulated paths last, with the levels at a
/// band of other shares and the plan's own (§7.10).
#[derive(Clone, Debug, Deserialize)]
pub struct SustainableOut {
    /// The household's id.
    pub household: String,
    /// The scenario.
    pub scenario: Named,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Always true: amounts are in today's money.
    pub real: bool,
    /// The seed the paths were drawn from.
    pub seed: u64,
    /// Paths in each run.
    pub paths: u32,
    /// Monte Carlo runs the search made.
    pub runs: u32,
    /// Which streams were scaled.
    pub scope: Scope,
    /// The level at the chosen share.
    pub chosen: LevelOut,
    /// The levels at the band's shares, in the order asked.
    pub band: Vec<LevelOut>,
    /// The plan's own spending.
    pub current: CurrentOut,
    /// The figures behind it (R18).
    pub figures: FiguresOut,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
    /// What preparing the run noted, in the shape every ops result shares.
    #[serde(default)]
    pub warnings: Vec<OpWarning>,
}

/// The arguments of `sustainable_spending` the screen sends.
#[derive(Serialize)]
struct SustainableArgs<'a> {
    household: &'a str,
    scenario: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<f64>,
    scope: Scope,
    #[serde(skip_serializing_if = "Option::is_none")]
    paths: Option<u32>,
}

/// The arguments of `monte_carlo` the screen sends.
#[derive(Serialize)]
struct MonteCarloArgs<'a> {
    household: &'a str,
    scenario: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    paths: Option<u32>,
}

// ---------------------------------------------------------------------------------------------------------------
// The run.
// ---------------------------------------------------------------------------------------------------------------

/// What the run asks for: settings of the run, not of the household, so changing one changes nothing saved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    /// The share of paths the sustainable level is to reach; the operation's default (80%) when `None`.
    pub rate: Option<f64>,
    /// Which spending the search scales.
    pub scope: Scope,
    /// The paths each Monte Carlo run draws; the operations' default when `None`. For scripts and tests.
    pub paths: Option<u32>,
}

/// The step a run is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The single path's tax years and their cuts.
    Cuts,
    /// The simulated paths, for how often the rule cut.
    Paths,
    /// The search for the sustainable level.
    Search,
}

impl Step {
    const ALL: [Step; 3] = [Step::Cuts, Step::Paths, Step::Search];

    fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or_default()
    }
}

/// How far the run going now has gone: its step, and how much of it is done of how much; `total` is 0 when the step
/// does not know in advance (the search makes as many runs as it needs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// The step.
    pub step: Step,
    /// Done: tax years read, or simulated paths run.
    pub done: u32,
    /// Of: the tax years, or the paths; 0 when not known in advance.
    pub total: u32,
}

/// A run that landed.
#[derive(Clone, Debug)]
pub struct Landed {
    /// The single path and each of its tax years explained; `None` when the scenario has no guardrail.
    pub cuts: Option<(Output, Vec<ExplainOut>)>,
    /// `monte_carlo`; `None` when the scenario has no guardrail.
    pub monte_carlo: Option<MonteCarloOut>,
    /// `sustainable_spending`.
    pub sustainable: SustainableOut,
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// The settings it ran at.
    pub settings: Settings,
}

/// What one run's thread shares with the screen.
#[derive(Default)]
struct Shared {
    /// One control a step, so each counts its own progress; Cancel stops them all.
    cuts: RunControl,
    paths: RunControl,
    search: RunControl,
    /// The step going now, by its index in [`Step::ALL`].
    step: AtomicU8,
    /// The single path's tax years, once `project` has said.
    years: AtomicU32,
}

impl Shared {
    fn control(&self, step: Step) -> &RunControl {
        match step {
            Step::Cuts => &self.cuts,
            Step::Paths => &self.paths,
            Step::Search => &self.search,
        }
    }

    /// Moves on to `step`, unless the run was cancelled.
    fn enter(&self, step: Step) -> Result<(), OpError> {
        if self.search.cancel.load(Ordering::Relaxed) {
            return Err(OpError::Cancelled);
        }
        self.step.store(u8::try_from(step.index()).unwrap_or_default(), Ordering::Relaxed);
        Ok(())
    }
}

/// Cancel stops every step: the one going now, and any it would have moved on to.
impl Cancel for Shared {
    fn cancel(&self) {
        for step in Step::ALL {
            self.control(step).cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Arguments as the registry's JSON.
fn json(args: &impl Serialize) -> Result<serde_json::Value, OpError> {
    serde_json::to_value(args).map_err(|e| OpError::Internal(e.to_string()))
}

/// What a run gives: the cuts and the simulated paths, when the scenario has a guardrail, and the search.
type Found = (Option<(Output, Vec<ExplainOut>)>, Option<MonteCarloOut>, SustainableOut);

/// The run on `session`: the cuts and the simulated paths when `guardrail`, then the search.
fn run(
    session: &Session,
    household: &str,
    scenario: &str,
    guardrail: bool,
    settings: Settings,
    shared: &Shared,
) -> Result<Found, OpError> {
    let (cuts, monte_carlo) = if guardrail {
        shared.enter(Step::Cuts)?;
        let cuts = cash_flow::run(session, household, scenario, &shared.cuts, &shared.years)?;
        shared.enter(Step::Paths)?;
        let request = json(&MonteCarloArgs { household, scenario, paths: settings.paths })?;
        let mc = read(retirecraft_ops::call_with(session, MONTE_CARLO, request, Some(&shared.paths))?)?;
        (Some(cuts), Some(mc))
    } else {
        (None, None)
    };
    shared.enter(Step::Search)?;
    let request = json(&SustainableArgs {
        household,
        scenario,
        rate: settings.rate,
        scope: settings.scope,
        paths: settings.paths,
    })?;
    let sustainable = read(retirecraft_ops::call_with(session, SUSTAINABLE_SPENDING, request, Some(&shared.search))?)?;
    Ok((cuts, monte_carlo, sustainable))
}

/// A run on its own thread.
struct Job {
    handle: JoinHandle<Result<Landed, OpError>>,
    shared: CancelOnDrop<Shared>,
    /// The paths of its Monte Carlo step.
    paths: u32,
}

/// The Spending screen's run, which the shell keeps (C3), and what it last gave.
pub struct SpendingRun {
    household: String,
    scenario: String,
    settings: Settings,
    landed: Option<Landed>,
    failure: Option<Failure>,
    job: Option<Job>,
    /// Whether the run going now is of a what-if copy.
    job_what_if: bool,
    runs: u64,
    cancelled: bool,
    said: Option<String>,
}

impl SpendingRun {
    /// The run of `scenario` of `household` at `settings`, over `reading`: the shell's session, or in the what-if mode a
    /// copy with the held edits applied. Its first run starts at once, off the calling thread.
    pub fn new(
        reading: Result<Reading, OpError>,
        household: impl Into<String>,
        scenario: impl Into<String>,
        settings: Settings,
    ) -> Self {
        let mut run = SpendingRun {
            household: household.into(),
            scenario: scenario.into(),
            settings,
            landed: None,
            failure: None,
            job: None,
            job_what_if: false,
            runs: 0,
            cancelled: false,
            said: None,
        };
        run.start(reading);
        run
    }

    /// Runs again over `reading`, because what it shows changed. The last result stays shown until the new one lands.
    pub fn rerun(&mut self, reading: Result<Reading, OpError>) {
        self.start(reading);
    }

    /// The settings the next run asks for.
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// Asks for `settings` from the next run on. The caller runs again.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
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
                self.cancelled = false;
                self.said = Some(tr("The spending results could not be worked out.").to_owned());
                return;
            }
        };
        let guardrail = reading
            .household
            .scenarios
            .iter()
            .find(|s| s.id == self.scenario)
            .is_some_and(|s| s.spending_rule != super::data::SpendingRuleItem::None);
        let (household, scenario, settings) = (self.household.clone(), self.scenario.clone(), self.settings);
        let shared = CancelOnDrop::new(Shared::default());
        let on_thread = shared.share();
        self.job_what_if = reading.what_if.is_some();
        let handle = std::thread::spawn(move || {
            let (cuts, monte_carlo, sustainable) =
                run(&reading.session, &household, &scenario, guardrail, settings, &on_thread)?;
            Ok(Landed { cuts, monte_carlo, sustainable, what_if: reading.what_if, settings })
        });
        self.job = Some(Job { handle, shared, paths: settings.paths.unwrap_or(DEFAULT_PATHS) });
    }

    /// Takes the run's result if it has finished, with no window needed: the shell calls it every frame, whatever view
    /// is shown. Returns whether one was taken.
    pub fn poll_job(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|job| job.handle.is_finished()) {
            return false;
        }
        let Some(job) = self.job.take() else { return false };
        self.land(job.handle.join());
        if !self.cancelled {
            self.said = Some(match (&self.failure, self.model()) {
                (None, Some(model)) => {
                    let level = level_text(&model.chosen(), &model.currency);
                    // A rule the core set aside is said on the page, so the run's announcement says it too (rule 21).
                    match &model.rule_set_aside {
                        Some(why) => trf(
                            "Spending results updated. {level} {set_aside}",
                            &[("level", &level), ("set_aside", &set_aside_text(why).sentence)],
                        ),
                        None => trf("Spending results updated. {level}", &[("level", &level)]),
                    }
                }
                _ => tr("The spending results could not be worked out.").to_owned(),
            });
        }
        true
    }

    /// Drops the run going now, if any, without taking its result or saying anything: the shell calls it when the
    /// household, the scenario or the mode has changed since the run started. The last result that landed stays.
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

    /// Whether the result shown was read in the other mode than the run going now.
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

    /// How far the run going now has gone.
    pub fn progress(&self) -> Option<Progress> {
        self.job.as_ref().map(|job| {
            let at = usize::from(job.shared.step.load(Ordering::Relaxed));
            let step = Step::ALL.get(at).copied().unwrap_or(Step::Search);
            let done = job.shared.control(step).progress.load(Ordering::Relaxed);
            let total = match step {
                Step::Cuts => job.shared.years.load(Ordering::Relaxed),
                Step::Paths => job.paths,
                Step::Search => 0,
            };
            Progress { step, done: if total > 0 { done.min(total) } else { done }, total }
        })
    }

    /// Asks the run going now to stop. The last result stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.shared.cancel();
        }
    }

    /// The warnings of the last run that landed, each by its tax year where it has one, for the shell's store (C8):
    /// each step's, once.
    pub fn warnings(&self) -> Vec<OpWarning> {
        let Some(landed) = &self.landed else { return Vec::new() };
        let periods = landed.cuts.as_ref().map(|(output, _)| output.periods.as_slice()).unwrap_or_default();
        let mut all: Vec<OpWarning> = Vec::new();
        let mut add = |warning: OpWarning| {
            if !all.contains(&warning) {
                all.push(warning);
            }
        };
        if let Some((output, years)) = &landed.cuts {
            output.warnings.iter().cloned().for_each(&mut add);
            years.iter().flat_map(|y| &y.warnings).for_each(|w| add(warning_out(w.clone(), periods)));
        }
        if let Some(mc) = &landed.monte_carlo {
            mc.warnings.iter().for_each(|w| add(warning_out(w.clone(), periods)));
        }
        landed.sustainable.warnings.iter().for_each(|w| add(warning_out(w.clone(), periods)));
        all
    }

    /// What the screen shows of the last run that landed, as plain data; `None` before one has.
    pub fn model(&self) -> Option<SpendingResults> {
        self.landed.as_ref().map(SpendingResults::of)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The view model (C1).
// ---------------------------------------------------------------------------------------------------------------

/// One tax year of the single path, with the share of discretionary spending the rule cut in it.
#[derive(Clone, Debug, PartialEq)]
pub struct CutYear {
    /// The pack's label for the tax year.
    pub label: String,
    /// The share cut, 0 to 1.
    pub cut: f64,
}

/// How often the rule cut spending across the simulated paths.
#[derive(Clone, Debug, PartialEq)]
pub struct PathsCut {
    /// The paths that ran.
    pub paths: u32,
    /// The paths that lasted to the end of the plan.
    pub succeeded: u32,
    /// Of those, the share with spending cut at least once; `None` when none lasted.
    pub cut_share: Option<f64>,
    /// Of those with a cut, how many tax years spending was cut in.
    pub periods_cut: Option<SpreadOut>,
    /// Each tax year with the share of all the paths that ran in which the rule cut spending in it; `None` when the
    /// result carries no such share (docs/07 §7.9).
    pub by_tax_year: Option<Vec<PathsCutYear>>,
}

/// One tax year of the simulated paths, with the share of them the rule cut spending in.
#[derive(Clone, Debug, PartialEq)]
pub struct PathsCutYear {
    /// The pack's label for the tax year.
    pub label: String,
    /// The share of all the paths that ran, 0 to 1.
    pub share: f64,
}

/// The warning codes with which the core sets aside a rule that cannot act and runs without it (docs/07 §7.9).
const SET_ASIDE: [&str; 3] = ["spending_rule_nothing_to_cut", "spending_rule_invalid", "spending_rule_not_reached"];

/// A rule the core set aside: its warning's code and the reason it gives.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleSetAside {
    /// The warning's code.
    pub code: String,
    /// The `reason` of its data.
    pub reason: String,
}

/// Why the core set the rule aside, by its code and reason: in a few words, for the rule tile's status line, and as the
/// clause of the run's own sentence ([`set_aside_text`]).
pub fn set_aside_why(why: &RuleSetAside) -> (&'static str, &'static str) {
    match (why.code.as_str(), why.reason.as_str()) {
        ("spending_rule_nothing_to_cut", _) => {
            (tr("no discretionary spending to cut"), tr("the scenario has no discretionary expenses for it to cut"))
        }
        (_, "release_on_the_wrong_side") => (
            tr("the release is on the wrong side of the trigger"),
            tr("its release is on the wrong side of its trigger for what it measures"),
        ),
        (_, "restore") => {
            (tr("a share is out of range"), tr("the share given back each tax year is not above 0% and at most 100%"))
        }
        (_, "values") => (
            tr("a share is out of range"),
            tr("the trigger and release are not above 0, or the cut is not between 0% and 100%"),
        ),
        (_, "no_planned_withdrawal_at_reference") => (
            tr("no withdrawal at the first retirement"),
            tr(
                "the single path draws nothing from savings at the first retirement, so there is no withdrawal rate to measure",
            ),
        ),
        (_, "assumption_not_entered") => {
            (tr("an assumption is not entered"), tr("an assumption it is measured against is not entered"))
        }
        ("spending_rule_not_reached", _) => {
            (tr("the first retirement is after the plan ends"), tr("the first retirement comes after the plan ends"))
        }
        _ => (tr("the rule did not act"), tr("of a problem with its settings")),
    }
}

/// Why the rule did not act, in words, with no judgement of it (R17); the warning's code in the details, as every
/// warning's is ([`crate::sentences::said`]).
pub fn set_aside_text(why: &RuleSetAside) -> Said {
    let (_, because) = set_aside_why(why);
    Said {
        sentence: trf(
            "The spending rule did not act in this run, because {because}. The results are without the rule, so nothing was cut.",
            &[("because", because)],
        ),
        details: trf("code {code}", &[("code", &why.code)]),
    }
}

/// The sustainable level at one share of paths.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelRow {
    /// The share asked for.
    pub target: f64,
    /// What the search came to.
    pub outcome: Outcome,
    /// The yearly spending, in today's money, when found.
    pub annual_spending: Option<f64>,
    /// The share of paths that last at it.
    pub success_rate: f64,
    /// Whether it is the share chosen, rather than one of the band beside it.
    pub chosen: bool,
}

/// What the Spending screen shows of its run (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct SpendingResults {
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the cuts' tax years are in today's money; the shares are shares either way.
    pub real: bool,
    /// The single path's tax years with their cuts; `None` when the scenario has no guardrail.
    pub cuts: Option<Vec<CutYear>>,
    /// How often the rule cut across the simulated paths; `None` when the scenario has no guardrail.
    pub paths: Option<PathsCut>,
    /// Why the core set the scenario's rule aside and ran without it, if it did.
    pub rule_set_aside: Option<RuleSetAside>,
    /// The sustainable levels, the chosen one among them, by share from lowest to highest.
    pub levels: Vec<LevelRow>,
    /// The plan's own yearly spending, in today's money.
    pub current_spending: f64,
    /// The share of paths that last with it.
    pub current_success_rate: f64,
    /// The month the yearly figures are counted in, `YYYY-MM`.
    pub counted_in: Option<String>,
    /// Which spending the search scaled.
    pub scope: Scope,
    /// Paths in each of the search's runs.
    pub search_paths: u32,
    /// The runs the search made.
    pub search_runs: u32,
    /// The figures behind it (R18).
    pub figures: FiguresOut,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
}

impl SpendingResults {
    /// The model of a run that landed.
    pub fn of(landed: &Landed) -> SpendingResults {
        let s = &landed.sustainable;
        let row = |level: &LevelOut, chosen: bool| LevelRow {
            target: level.target,
            outcome: level.outcome,
            annual_spending: level.annual_spending,
            success_rate: level.success_rate,
            chosen,
        };
        let mut levels: Vec<LevelRow> = std::iter::once(row(&s.chosen, true))
            .chain(s.band.iter().filter(|b| b.target != s.chosen.target).map(|b| row(b, false)))
            .collect();
        levels.sort_by(|a, b| a.target.total_cmp(&b.target));
        let cuts = landed.cuts.as_ref().map(|(_, years)| {
            years.iter().map(|y| CutYear { label: y.tax_year.label.clone(), cut: y.spending.cut_share }).collect()
        });
        let paths = landed.monte_carlo.as_ref().map(|mc| PathsCut {
            paths: mc.result.paths,
            succeeded: mc.result.succeeded,
            cut_share: mc.result.cut_share,
            periods_cut: mc.result.periods_cut,
            by_tax_year: mc
                .result
                .bands
                .iter()
                .map(|b| b.cut_share.map(|share| PathsCutYear { label: b.band.label.clone(), share }))
                .collect::<Option<Vec<_>>>()
                .filter(|years| !years.is_empty()),
        });
        // The core sets aside a rule that cannot act, warns, and runs without it: either step says so.
        let single = landed
            .cuts
            .iter()
            .flat_map(|(output, _)| output.warnings.iter().map(|w| (w.code.as_str(), w.data.as_ref())));
        let simulated =
            landed.monte_carlo.iter().flat_map(|mc| mc.warnings.iter().map(|w| (w.code.as_str(), w.data.as_ref())));
        let rule_set_aside =
            single.chain(simulated).find(|(code, _)| SET_ASIDE.contains(code)).map(|(code, data)| RuleSetAside {
                code: code.to_owned(),
                reason: data.and_then(|d| d.get("reason")).and_then(|r| r.as_str()).unwrap_or_default().to_owned(),
            });
        SpendingResults {
            what_if: landed.what_if.clone(),
            currency: s.currency.clone(),
            real: s.real,
            cuts,
            paths,
            rule_set_aside,
            levels,
            current_spending: s.current.annual_spending,
            current_success_rate: s.current.success_rate,
            counted_in: s.current.first_month.clone(),
            scope: s.scope,
            search_paths: s.paths,
            search_runs: s.runs,
            figures: s.figures.clone(),
            disclaimer: s.disclaimer.clone(),
        }
    }

    /// The level at the chosen share.
    pub fn chosen(&self) -> LevelRow {
        self.levels.iter().find(|l| l.chosen).cloned().unwrap_or(LevelRow {
            target: 0.0,
            outcome: Outcome::TargetUnreachable,
            annual_spending: None,
            success_rate: 0.0,
            chosen: true,
        })
    }

    /// The tax years of the single path in which the rule cut anything.
    pub fn years_cut(&self) -> usize {
        self.cuts.as_ref().map_or(0, |years| years.iter().filter(|y| y.cut > 0.0).count())
    }
}

/// A level in words, with no judgement of it (R17, §7.10): what share of paths last at it.
pub fn level_text(level: &LevelRow, currency: &str) -> String {
    match (level.outcome, level.annual_spending) {
        (Outcome::Found, Some(amount)) => trf(
            "At {amount} a year in today's money, {share} of simulated paths last to the end of the plan.",
            &[("amount", &money(currency, amount, Style::NoMinor)), ("share", &percent(level.success_rate))],
        ),
        (Outcome::AboveSearchRange, _) => trf(
            "At the largest spending the search tries, still at least {share} of simulated paths last, so no level is named.",
            &[("share", &percent(level.target))],
        ),
        _ => trf(
            "Even with the scaled spending at nothing, fewer than {share} of simulated paths last, so no level is named.",
            &[("share", &percent(level.target))],
        ),
    }
}
