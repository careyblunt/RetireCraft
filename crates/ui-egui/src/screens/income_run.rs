//! The Income screen's run of `explain_purchases` (docs/07 §11.2 "Income", §7.11, §11.7 C2, C3): its typed result, and
//! the run that asks for it on a worker thread with a `RunControl`, which the shell owns so that a run that lands while
//! another view is shown is still taken.
//!
//! The operation runs the deterministic projection, so it is a long op (C3): a newer run cancels an older one, and the
//! last result stays shown until the new one lands. In the what-if mode the run reads a copy of the household with the
//! held edits applied, as Cash flow does ([`super::common::read_household`]).
//!
//! Every amount is nominal, in the money of the month the purchase is made (C6); the screen says so beside them.

use super::common::Reading;
use crate::i18n::tr;
use crate::projection::Failure;
use crate::run_guard::CancelOnDrop;
use crate::shell::results::{OpWarning, read};
use crate::shell::warnings::ShellWarning;
use retirecraft_ops::analysis::EXPLAIN_PURCHASES;
use retirecraft_ops::project::{Named, RunControl};
use retirecraft_ops::{OpError, Session};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;

// ---------------------------------------------------------------------------------------------------------------
// The typed result of `explain_purchases` (C2).
// ---------------------------------------------------------------------------------------------------------------

/// What one annuity purchase did on the deterministic path.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PurchaseRow {
    /// The purchase's place in the scenario's list.
    pub event: usize,
    /// The account it is bought from.
    pub account: String,
    /// The month it is bought in, `YYYY-MM`.
    pub month: String,
    /// The account's balance just before it.
    pub pot_before: f64,
    /// What it used: the premium and the tax-free cash.
    pub used: f64,
    /// What bought the annuity.
    pub premium: f64,
    /// The tax-free cash taken with it.
    pub tax_free_cash: f64,
    /// The account's balance just after it.
    pub pot_after: f64,
    /// The owner's income in the first year.
    pub income_per_year: f64,
    /// Always `"nominal"`.
    pub money: String,
}

/// `explain_purchases`: each annuity purchase the projection made.
#[derive(Clone, Debug, Deserialize)]
pub struct PurchasesOut {
    /// The household's id.
    pub household: String,
    /// The scenario.
    pub scenario: Named,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Always false: amounts are nominal.
    pub real: bool,
    /// One row for each purchase made; a refused one has none.
    pub purchases: Vec<PurchaseRow>,
    /// What preparing and running the projection noted.
    #[serde(default)]
    pub warnings: Vec<OpWarning>,
}

/// The arguments the screen sends.
#[derive(Serialize)]
struct PurchasesArgs<'a> {
    household: &'a str,
    scenario: &'a str,
}

// ---------------------------------------------------------------------------------------------------------------
// The run (C3).
// ---------------------------------------------------------------------------------------------------------------

/// A run on its own thread.
struct Job {
    handle: JoinHandle<Result<PurchasesOut, OpError>>,
    control: CancelOnDrop<RunControl>,
}

/// The purchases' run and what it last gave.
#[derive(Default)]
pub struct PurchasesRun {
    household: String,
    scenario: String,
    landed: Option<PurchasesOut>,
    failure: Option<Failure>,
    job: Option<Job>,
    runs: u64,
    cancelled: bool,
    said: Option<String>,
}

impl PurchasesRun {
    /// A run of `household`'s `scenario`, started over `reading`.
    pub fn new(reading: Result<Reading, OpError>, household: impl Into<String>, scenario: impl Into<String>) -> Self {
        let mut run =
            PurchasesRun { household: household.into(), scenario: scenario.into(), ..PurchasesRun::default() };
        run.rerun(reading);
        run
    }

    /// Runs again over `reading`: the shell's session, or in the what-if mode a copy with the held edits applied. A run
    /// going now is cancelled; the last result stays shown until the new one lands.
    pub fn rerun(&mut self, reading: Result<Reading, OpError>) {
        self.cancel();
        self.job = None;
        let reading = match reading {
            Ok(reading) => reading,
            Err(error) => {
                self.failure = Some(Failure::of(&error));
                self.runs += 1;
                self.said = Some(tr("What each annuity purchase did could not be worked out.").to_owned());
                return;
            }
        };
        let (household, scenario) = (self.household.clone(), self.scenario.clone());
        let control = CancelOnDrop::new(RunControl::default());
        let shared = control.share();
        let handle = std::thread::spawn(move || run(&reading.session, &household, &scenario, &shared));
        self.job = Some(Job { handle, control });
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
                (None, Some(_)) => tr("What each annuity purchase did is updated.").to_owned(),
                _ => tr("What each annuity purchase did could not be worked out.").to_owned(),
            });
        }
        true
    }

    /// Drops the run going now without taking its result or saying anything: the shell calls it when the household or
    /// the mode changed since the run started.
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

    fn land(&mut self, joined: std::thread::Result<Result<PurchasesOut, OpError>>) {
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

    /// The last result that landed.
    pub fn landed(&self) -> Option<&PurchasesOut> {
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

    /// The warnings of the last result that landed, for the shell's store (C8). The result gives no tax years, so each
    /// is kept without one; a refused purchase's warning names the purchase in its data. A warning said in more than one
    /// period with the same data so becomes the same warning each time: it is kept once, where it was first said.
    pub fn warnings(&self) -> Vec<ShellWarning> {
        let Some(landed) = &self.landed else { return Vec::new() };
        let mut kept: Vec<ShellWarning> = Vec::new();
        for w in &landed.warnings {
            let warning = ShellWarning {
                code: w.code.clone(),
                issue: false,
                tax_year: None,
                person: w.person.clone(),
                account: w.account.clone(),
                path: None,
                data: w.data.clone().unwrap_or(Value::Null),
                message: Some(w.message.clone()),
            };
            if !kept.contains(&warning) {
                kept.push(warning);
            }
        }
        kept
    }

    /// The run going now, for the status bar: one path, so `(0, 0)`, with no count of paths.
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.working().then_some((0, 0))
    }

    /// Asks the run going now to stop. The last result stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.control.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// `explain_purchases` of `household`'s `scenario` on `session`.
fn run(session: &Session, household: &str, scenario: &str, control: &RunControl) -> Result<PurchasesOut, OpError> {
    let request =
        serde_json::to_value(PurchasesArgs { household, scenario }).map_err(|e| OpError::Internal(e.to_string()))?;
    read(retirecraft_ops::call_with(session, EXPLAIN_PURCHASES, request, Some(control))?)
}
