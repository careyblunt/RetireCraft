//! The Scenarios screen's comparison (docs/07 §11.2 "Scenarios", §11.7 C2, C3): the typed result of `compare`, and the
//! run that asks for it on a worker thread with a `RunControl`, which the shell owns so that a run that lands while
//! another view is shown is still taken.
//!
//! **What it never does (R17).** `compare` reports each scenario's key results and its differences from the first one
//! listed. The screen keeps the household's own order of scenarios, with the current one first, and says each
//! difference as a signed amount. It never orders them by a result, never says one is better, and recommends nothing.
//!
//! **The what-if mode.** `compare` reads the household as the session holds it, so in the mode the run reads a copy with
//! the held edits applied, as Cash flow does ([`super::common::read_household`]); the screen says so (C4).

use super::common::{Reading, Replayed};
use super::data::HouseholdData;
use crate::i18n::{tr, trf, trn};
use crate::projection::Failure;
use crate::run_guard::CancelOnDrop;
use crate::shell::results::{OpWarning, read};
use crate::shell::warnings::ShellWarning;
use retirecraft_ops::analysis::COMPARE;
use retirecraft_ops::project::{FiguresOut, Method, Named, RunControl, TextOut};
use retirecraft_ops::{OpError, Session};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;

// ---------------------------------------------------------------------------------------------------------------
// The typed result of `compare` (C2).
// ---------------------------------------------------------------------------------------------------------------

/// One scenario of `compare`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CompareRow {
    /// The scenario.
    pub scenario: Named,
    /// Its key results, by their stable names.
    pub results: BTreeMap<String, f64>,
    /// Each result less the first scenario's; `None` for the first.
    pub difference_from_first: Option<BTreeMap<String, f64>>,
    /// The simulated paths' results, when they ran.
    #[serde(default)]
    pub monte_carlo: Value,
    /// What the scenario does to the shared events, and its own events.
    #[serde(default)]
    pub overrides: Value,
}

/// `compare`: several scenarios side by side.
#[derive(Clone, Debug, Deserialize)]
pub struct CompareResult {
    /// The household's id.
    pub household: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// The single path, or simulated paths as well.
    pub method: Method,
    /// The seed of the simulated paths.
    pub seed: u64,
    /// The id of the scenario the others are compared with.
    pub compared_with: Option<String>,
    /// Each scenario, in the order asked.
    pub scenarios: Vec<CompareRow>,
    /// What the differences are, in English.
    pub note: String,
    /// The figures behind it (R18).
    pub figures: FiguresOut,
    /// The disclaimer (R18).
    pub disclaimer: TextOut,
    /// What running the scenarios noted, each with the scenario it is from in its data.
    #[serde(default)]
    pub warnings: Vec<OpWarning>,
}

/// The arguments of `compare` the screen sends.
#[derive(Serialize)]
struct CompareArgs<'a> {
    household: &'a str,
    scenarios: &'a [String],
    method: Method,
}

/// The key results `compare` gives, by their stable names, in the order the screen lists them; the last two only when
/// simulated paths ran.
pub const RESULTS: [&str; 9] = [
    "end_net_worth",
    "lifetime_income",
    "lifetime_spending",
    "lifetime_tax",
    "converted_total",
    "conversion_tax_total",
    "shortfall_total",
    "success_rate",
    "cut_share",
];

/// A key result's name in words.
pub fn result_name(key: &str) -> String {
    match key {
        "end_net_worth" => tr("Net worth at the end of the plan").to_owned(),
        "lifetime_income" => tr("Income over the plan").to_owned(),
        "lifetime_spending" => tr("Spending over the plan").to_owned(),
        "lifetime_tax" => tr("Tax over the plan").to_owned(),
        "converted_total" => tr("Converted over the plan").to_owned(),
        "conversion_tax_total" => tr("Tax on conversions over the plan").to_owned(),
        "shortfall_total" => tr("Spending not paid over the plan").to_owned(),
        "success_rate" => tr("Share of simulated paths that last the plan").to_owned(),
        "cut_share" => tr("Share of simulated paths with spending cut").to_owned(),
        other => trf("Result {code}", &[("code", other)]),
    }
}

/// Whether a key result is a share of paths, not an amount of money.
pub fn is_share(key: &str) -> bool {
    matches!(key, "success_rate" | "cut_share")
}

// ---------------------------------------------------------------------------------------------------------------
// The run (C3).
// ---------------------------------------------------------------------------------------------------------------

/// What a run asks for: the scenarios, in order, and whether simulated paths run too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareAsk {
    /// The scenarios' ids, the one compared with first.
    pub scenarios: Vec<String>,
    /// Whether simulated paths run as well as the single path.
    pub paths: bool,
}

/// A run that landed.
#[derive(Clone, Debug)]
pub struct Landed {
    /// What it asked for.
    pub ask: CompareAsk,
    /// What `compare` gave.
    pub result: CompareResult,
    /// In the what-if mode: how the copy took the held edits.
    pub what_if: Option<Replayed>,
    /// The household as the run read it: the scenarios' assumptions and decisions are shown from it, so that they are
    /// of the same moment as the results (R15).
    pub household: HouseholdData,
    /// The texts of the core's and the household's pack's warnings, for their sentences.
    pub texts: Vec<retirecraft_ops::warning::WarningTextOut>,
}

/// A run on its own thread.
struct Job {
    handle: JoinHandle<Result<Landed, OpError>>,
    control: CancelOnDrop<RunControl>,
    /// How many paths it runs in all; none for the single path alone.
    total: u32,
}

/// The comparison's run and what it last gave.
#[derive(Default)]
pub struct CompareRun {
    household: String,
    landed: Option<Landed>,
    failure: Option<Failure>,
    job: Option<Job>,
    runs: u64,
    cancelled: bool,
    said: Option<String>,
}

impl CompareRun {
    /// A run of `household` with none started yet.
    pub fn new(household: impl Into<String>) -> Self {
        CompareRun { household: household.into(), ..CompareRun::default() }
    }

    /// Runs `ask` over `reading`: the shell's session, or in the what-if mode a copy with the held edits applied. A run
    /// going now is cancelled; the last result stays shown until the new one lands.
    pub fn start(&mut self, reading: Result<Reading, OpError>, ask: CompareAsk) {
        self.cancel();
        self.job = None;
        let reading = match reading {
            Ok(reading) => reading,
            Err(error) => {
                self.failure = Some(Failure::of(&error));
                self.runs += 1;
                self.said = Some(tr("The scenarios could not be compared.").to_owned());
                return;
            }
        };
        let household = self.household.clone();
        let control = CancelOnDrop::new(RunControl::default());
        let shared = control.share();
        let count = u32::try_from(ask.scenarios.len()).unwrap_or(u32::MAX);
        let total = if ask.paths { count.saturating_mul(retirecraft_ops::project::DEFAULT_PATHS) } else { 0 };
        let handle = std::thread::spawn(move || {
            let result = run(&reading.session, &household, &ask, &shared)?;
            let texts = crate::sentences::read_texts(&reading.session, &reading.household.jurisdiction.pack);
            Ok(Landed { ask, result, what_if: reading.what_if, household: reading.household, texts })
        });
        self.job = Some(Job { handle, control, total });
    }

    /// Takes the run's result if it has finished, with no window needed: the shell calls it every frame, whatever view is
    /// shown. Returns whether one was taken.
    pub fn poll_job(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|job| job.handle.is_finished()) {
            return false;
        }
        let Some(job) = self.job.take() else { return false };
        self.land(job.handle.join());
        if !self.cancelled {
            self.said = Some(match (&self.failure, &self.landed) {
                (None, Some(landed)) => trf(
                    "Comparison updated: {count}.",
                    &[(
                        "count",
                        &trn(
                            u64::try_from(landed.result.scenarios.len()).unwrap_or(u64::MAX),
                            "{n} scenario",
                            "{n} scenarios",
                        ),
                    )],
                ),
                _ => tr("The scenarios could not be compared.").to_owned(),
            });
        }
        true
    }

    /// Drops the run going now without taking its result or saying anything: the shell calls it when the household, the
    /// scenarios or the mode changed since the run started, so its result would be of what is no longer there.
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

    /// How many runs have landed, good, failed or cancelled.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// Whether the latest run to land was cancelled.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// The run going now: the simulated paths done and in all; `(0, 0)` while the single path alone runs.
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed).min(job.total), job.total))
    }

    /// Asks the run going now to stop. The last result stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The warnings of the last run that landed, for the shell's store (C8), each with the scenario it is from in its
    /// data.
    pub fn warnings(&self) -> Vec<ShellWarning> {
        let Some(landed) = &self.landed else { return Vec::new() };
        landed
            .result
            .warnings
            .iter()
            .map(|w| ShellWarning {
                code: w.code.clone(),
                issue: false,
                tax_year: None,
                person: w.person.clone(),
                account: w.account.clone(),
                path: None,
                data: w.data.clone().unwrap_or(Value::Null),
                message: Some(w.message.clone()),
            })
            .collect()
    }
}

/// `compare` of `ask` on `session`.
fn run(session: &Session, household: &str, ask: &CompareAsk, control: &RunControl) -> Result<CompareResult, OpError> {
    let method = if ask.paths { Method::MonteCarlo } else { Method::Deterministic };
    let request = CompareArgs { household, scenarios: &ask.scenarios, method };
    let request = serde_json::to_value(request).map_err(|e| OpError::Internal(e.to_string()))?;
    read(retirecraft_ops::call_with(session, COMPARE, request, Some(control))?)
}
