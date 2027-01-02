//! The projection screen, which shows the Overview (docs/07 §11.2, §11.4): the result as [`crate::overview`] draws it,
//! with the figures behind it and the disclaimer (R18). It has no input of its own: the scenario's pack decisions are
//! made on Plans (and by `set_scenario_pack` for the CLI and MCP), and the screen runs again when the shell says the
//! household changed ([`ProjectionScreen::rerun`]). In the shell it is hosted ([`ProjectionScreen::hosted`]), which
//! adds the link to Net worth. With the shell's what-if edit list (§11.7 C4, C5) the screen projects through `what_if`
//! instead of `project`. Either runs Monte Carlo, which takes a moment, so it runs on a thread of its own: the window
//! keeps drawing, shows how many paths have run, and a newer edit cancels a run that is
//! still going (§7.5 `RunControl`).

use crate::basis_switch::BasisSwitch;
use crate::flat;
use crate::header::Header;
use crate::i18n::{tr, tr_text, trf};
use crate::overview::{self, Facts, OverviewModel};
use crate::pass;
use crate::run_guard::CancelOnDrop;
use crate::screens::needs::{self, AddForm, Need};
use crate::shell::View;
use crate::shell::errors::not_entered_text;
use crate::shell::results::{OpWarning, read};
use crate::spendable::{FanControls, FanView, Spendable};
use crate::still_paying;
use crate::uncertainty::{DiagnosticsOut, run_monte_carlo, spending_rule};
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::sections::Section;
use retirecraft_ops::project::{
    Args, DEFAULT_PATHS, DISCLAIMER_CODE, FiguresOut, LaterYears, Method, MonteCarloOut, Output, PeriodOut, RunControl,
    TaxYear, TextOut,
};
use retirecraft_ops::{OpError, Session};
use serde_json::{Map, Value};
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::Duration;

/// The failure code of a run whose thread stopped before it gave a result: a bug, not an input the run refused.
const STOPPED: &str = "stopped";

/// How often the window redraws while a run is going, to show its progress.
pub(crate) const PROGRESS_REPAINT: Duration = Duration::from_millis(100);

/// Why the last run gave no result: the operation's stable code, and each problem with its path.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// The stable code of the error (`OpError::code`).
    pub code: String,
    /// The path and the English message of each problem, for `invalid_plan`.
    pub issues: Vec<(String, String)>,
    /// The stable code of each problem, in the order of `issues`.
    pub issue_codes: Vec<String>,
    /// The error's own English message.
    pub message: String,
    /// The what-if edit that refused the run: its index in the edit list, from 0, and its operation.
    pub edit: Option<(usize, String)>,
    /// For `assumption_not_entered`, the refusal in words: what to enter and what needs it (docs/07 §11.8).
    pub not_entered: Option<String>,
}

impl Failure {
    /// The failure an operation's error gives.
    pub fn of(error: &OpError) -> Failure {
        let edit = match error {
            OpError::InEdit { index, op, .. } | OpError::NotAnEdit { index, op, .. } => Some((*index, op.clone())),
            _ => None,
        };
        // A refused edit's own reason, without the `edits[i]` prefix: the screen and the shell name the edit in words.
        let message = match error {
            OpError::InEdit { error, .. } => error.to_string(),
            other => other.to_string(),
        };
        Failure {
            code: error.code().to_owned(),
            issues: error.issues().iter().map(|issue| (issue.path.clone(), issue.message.clone())).collect(),
            issue_codes: error.issues().iter().map(|issue| issue.code.clone()).collect(),
            message,
            edit,
            not_entered: match error {
                OpError::NotEntered { assumption, run } => Some(not_entered_text(*assumption, *run)),
                _ => None,
            },
        }
    }
}

/// What a run projects: the household as it is, through `project`, or a copy with the shell's what-if edits applied,
/// through `what_if` (each edit `{op, args}`).
type Edits = Option<Vec<Value>>;

/// What a run on its own thread gives: its result, and `monte_carlo`'s diagnostics of the same run when it has them.
type Ran = (Output, Option<Simulated>);

/// What `monte_carlo` says of the run beyond the bands `project` gives: the diagnostics, and the accounts' balance.
struct Simulated {
    diagnostics: DiagnosticsOut,
    spendable: Option<Spendable>,
}

/// The single path `single` with the fan of `monte_carlo`, as `project` gives it, and `monte_carlo`'s diagnostics: the
/// Monte Carlo runs once, through the operation the CLI and MCP call, and the bands, the share of paths that last and the
/// seed are its own.
fn with_monte_carlo(session: &Session, args: &Args, single: Output, control: &RunControl) -> Result<Ran, OpError> {
    let run = run_monte_carlo(session, &args.household, &args.scenario, args.paths, Some(control))?.result;
    let spending_rule = spending_rule(session, &args.household, &args.scenario)?;
    let mut output = single;
    output.method = Method::MonteCarlo;
    // The bands' basis, real or nominal, is the one the paths ran with: the figures they give are in it.
    output.real = run.real;
    output.monte_carlo = Some(MonteCarloOut {
        paths: run.paths,
        seed: run.seed,
        success_rate: run.success_rate,
        cut_share: run.cut_share,
        spending_rule,
        bands: run.bands.iter().map(|b| b.band.clone()).collect(),
    });
    let spendable = Spendable::of(&run);
    Ok((output, Some(Simulated { diagnostics: run.diagnostics, spendable })))
}

/// A run of `project` on its own thread.
struct Job {
    handle: JoinHandle<Result<Ran, OpError>>,
    control: CancelOnDrop<RunControl>,
    /// The paths it runs, for its progress.
    paths: u32,
    /// Whether its result is announced when it lands: a run an edit started, not the first.
    announce: bool,
    /// Whether it runs `what_if`.
    what_if: bool,
}

/// The one request `project`, or `what_if` with `edits`, takes from a results screen, as the registry's JSON, as the CLI
/// and MCP send it (P7).
pub(crate) fn call(
    session: &Session,
    args: &Args,
    edits: Option<&[Value]>,
    control: Option<&RunControl>,
) -> Result<Output, OpError> {
    let mut request = serde_json::to_value(args).map_err(|e| OpError::Internal(e.to_string()))?;
    let Some(edits) = edits else {
        let result = retirecraft_ops::call_with(session, retirecraft_ops::project::NAME, request, control)?;
        return read(result);
    };
    if let Value::Object(fields) = &mut request {
        fields.remove("scenario_pack");
        fields.insert("edits".to_owned(), Value::Array(edits.to_vec()));
    }
    read_what_if(retirecraft_ops::call_with(session, retirecraft_ops::what_if::NAME, request, control)?)
}

/// Reads a `what_if` result as `project`'s: its warnings, the edits' then the run's, are in `project`'s shape.
///
/// # Errors
/// The result does not have the shape of `what_if`'s: a bug, reported as `internal`.
pub fn read_what_if(result: Value) -> Result<Output, OpError> {
    let mut fields: Map<String, Value> = read(result)?;
    fields.remove("changed");
    read(Value::Object(fields))
}

/// A warning of a result about the run of `periods`, with its period's tax year where the result did not give it.
pub fn warning_out(mut warning: OpWarning, periods: &[PeriodOut]) -> OpWarning {
    if warning.tax_year.is_none() {
        warning.tax_year = warning
            .period
            .and_then(|period| periods.get(period))
            .map(|p| TaxYear { tax_year: p.tax_year, label: p.label.clone() });
    }
    warning
}

/// The projection screen of one scenario of one household.
pub struct ProjectionScreen {
    session: Session,
    household: String,
    scenario: String,
    /// The Monte Carlo paths a run asks for; the operation's default unless set.
    paths: Option<u32>,
    /// The last result that ran.
    output: Option<Output>,
    /// What `monte_carlo` found of the run shown, for when its paths that ran short first did so; `None` for the single
    /// path alone, a what-if, whose runs have none, and a run whose diagnostics could not be had.
    diagnostics: Option<DiagnosticsOut>,
    /// The accounts' balance across the paths of the run shown, which the fan of spendable money draws; `None` under the
    /// same conditions as `diagnostics` (#666).
    spendable: Option<Spendable>,
    /// Which fan the Overview shows and in which basis: the view's own state, not the household's.
    fan: FanControls,
    /// Why the last run failed, while it stands.
    failure: Option<Failure>,
    /// The period the year slider is on.
    selected: f64,
    /// The run going now, if any.
    job: Option<Job>,
    /// Whether the failure of an edit's single path is still to be announced, for no run is going to land it.
    announce_failure: bool,
    /// How many results, good or failed, the screen has taken: the shell reads a new run's warnings when it moves.
    runs: u64,
    /// Whether the latest run to land was cancelled.
    cancelled: bool,
    /// The shell's what-if edits, when the screen projects through `what_if`.
    edits: Edits,
    /// Whether the result shown came from `what_if`.
    shown_what_if: bool,
    /// Whether the shell hosts the screen, which adds the link to Net worth.
    hosted: bool,
    /// What the Overview reads besides the run: the household's people and assumptions, the timeline, the milestones;
    /// or why the household could not be read. `None` until the first read.
    facts: Option<Result<Facts, String>>,
    /// Whether the fan shows as a table.
    table: bool,
    /// The warnings panel was asked for, for the shell to open.
    wants_panel: bool,
    /// How many warnings the shell's panel lists for the scenario, set by the shell before each frame; `None` on the
    /// screen's own, which counts its run's.
    panel_count: Option<usize>,
    /// What the plan still needs, set by the shell before each frame: said above the results, and with no spending the
    /// share of paths that last is not shown (#392).
    needs: Vec<Need>,
    /// The form a button of what the plan still needs asked for, for the shell to open.
    wants_form: Option<AddForm>,
    /// The link to Net worth was pressed, for the shell to open it (#537).
    wants_net_worth: bool,
}

impl ProjectionScreen {
    /// The screen of `scenario` of `household`, which `session` holds or reads from its data folder. Its first run
    /// starts at once, off the calling thread.
    pub fn new(session: Session, household: impl Into<String>, scenario: impl Into<String>) -> Self {
        Self::make(session, household.into(), scenario.into(), None, false)
    }

    /// The screen as the shell hosts it, with the link to Net worth, and with `edits` projecting through `what_if`
    /// with them. Its first run starts at once, off the calling thread.
    pub fn hosted(
        session: Session,
        household: impl Into<String>,
        scenario: impl Into<String>,
        edits: Option<Vec<Value>>,
    ) -> Self {
        Self::make(session, household.into(), scenario.into(), edits, true)
    }

    fn make(session: Session, household: String, scenario: String, edits: Edits, hosted: bool) -> Self {
        let mut screen = ProjectionScreen {
            session,
            household,
            scenario,
            paths: None,
            output: None,
            diagnostics: None,
            spendable: None,
            fan: FanControls::default(),
            failure: None,
            selected: 0.0,
            job: None,
            announce_failure: false,
            runs: 0,
            cancelled: false,
            edits,
            shown_what_if: false,
            hosted,
            facts: None,
            table: false,
            wants_panel: false,
            panel_count: None,
            needs: Vec::new(),
            wants_form: None,
            wants_net_worth: false,
        };
        screen.start(false);
        screen
    }

    /// Runs again, because what it projects changed: the household (an edit, an undo or a redo) or the what-if edits.
    /// The result is announced when it lands, and the last result stays shown meanwhile.
    pub fn rerun(&mut self, edits: Option<Vec<Value>>) {
        self.edits = edits;
        self.start(true);
    }

    /// Whether the result shown came from `what_if`: a copy with the what-if edits applied, not the household.
    pub fn shows_what_if(&self) -> bool {
        self.shown_what_if
    }

    /// The result shown, if a run succeeded.
    pub fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }

    /// The Overview of the result shown, if a run succeeded: what the screen draws, as plain data.
    pub fn overview(&self) -> Option<OverviewModel> {
        let edited = self.shown_what_if;
        self.output.as_ref().map(|output| {
            OverviewModel::with_diagnostics(output, self.facts.as_ref(), edited, self.diagnostics.as_ref())
                .with_spendable(output, self.spendable.clone())
        })
    }

    /// Sets how many warnings the shell's panel lists for the scenario, so "Show all warnings (n)" says the same `n`.
    pub fn set_panel_count(&mut self, count: Option<usize>) {
        self.panel_count = count;
    }

    /// Sets what the plan still needs, so the screen says it above the results (#392).
    pub fn set_needs(&mut self, needs: Vec<Need>) {
        self.needs = needs;
    }

    /// The form a button of what the plan still needs asked for since the last call, for the shell to open.
    pub fn take_form_request(&mut self) -> Option<AddForm> {
        self.wants_form.take()
    }

    /// Whether the screen's "Show all warnings" was pressed since the last call, for the shell to open its panel.
    pub fn take_panel_request(&mut self) -> bool {
        std::mem::take(&mut self.wants_panel)
    }

    /// Whether the link to Net worth was pressed since the last call, for the shell to open it (#537).
    pub fn take_net_worth_request(&mut self) -> bool {
        std::mem::take(&mut self.wants_net_worth)
    }

    /// Shows the Overview's fan of spendable money or of net worth: what the chart's choice of fan does, for scripts and
    /// tests. It is the view's own state; nothing runs.
    pub fn set_fan_view(&mut self, view: FanView) {
        self.fan.view = view;
    }

    /// Has the screen read and change the Results tabs' shared choice of basis, in place of one of its own
    /// ([`ShellModel::basis`](crate::shell::ShellModel::basis)).
    pub fn share_basis(&mut self, basis: BasisSwitch) {
        self.fan.basis = basis;
    }

    /// Shows the fan of spendable money in today's money (`true`) or the money of each year: what the chart's basis switch
    /// does, for scripts and tests. It is the view's own state; nothing runs.
    pub fn set_basis_real(&mut self, real: bool) {
        self.fan.basis.choose(real);
    }

    /// Whether the fan of spendable money is shown in today's money: the switch's pick, else the result's own basis.
    pub fn basis_real(&self) -> Option<bool> {
        self.output.as_ref().map(|output| self.fan.basis.real(output.real))
    }

    /// Shows the fan as a table, or as the chart: what the "Show as table" toggle does, for scripts and tests.
    pub fn set_table(&mut self, on: bool) {
        self.table = on;
    }

    /// Why the last run failed, if it did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Whether a run is going.
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Whether a run is going and has not finished: one that Cancel would stop.
    pub fn working(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.handle.is_finished())
    }

    /// How many results, good or failed, the screen has taken since it was made.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// Whether the latest run to land was cancelled, so it gave no result of its own.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// The run going now: how many of its paths have finished, and how many it runs.
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed).min(job.paths), job.paths))
    }

    /// Asks the run going now to stop. Its paths are dropped when it lands, and the result before it stays shown.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Asks for `paths` Monte Carlo paths from the next run on, and starts one: for scripts and tests that want a
    /// quicker or a longer run than the default.
    pub fn set_paths(&mut self, paths: u32) {
        self.paths = Some(paths);
        self.start(false);
    }

    /// Waits for the run going now, if any, and takes its result: for scripts and tests, which have no frames to
    /// wait through.
    pub fn wait(&mut self) {
        if let Some(job) = self.job.take() {
            self.land(job.handle.join(), job.what_if);
        }
    }

    /// Projects the scenario: its single path now, on this thread, and then Monte Carlo on a thread of its own. A run
    /// that is still going is cancelled, for its result would be for values the form no longer holds. The result on
    /// screen becomes the new single path, so no fan from the old values stays beside it.
    fn start(&mut self, announce: bool) {
        if let Some(old) = self.job.take() {
            old.control.cancel.store(true, Ordering::Relaxed);
        }
        self.announce_failure = false;
        // The household's facts are read again, for an edit may have changed them.
        self.facts = Some(Facts::read(&self.session, &self.household, &self.scenario).map_err(|e| e.to_string()));
        let edits: Option<Vec<Value>> = self.edits.clone();
        let what_if = edits.is_some();
        let args = Args {
            household: self.household.clone(),
            scenario: self.scenario.clone(),
            real: None,
            scenario_pack: None,
            method: Some(Method::Deterministic),
            paths: None,
            seed: None,
        };
        // The single path first. If it fails, so would Monte Carlo: the failure is shown, and the last result stays.
        let single = match call(&self.session, &args, edits.as_deref(), None) {
            Ok(single) => {
                self.take(single.clone(), what_if, None);
                single
            }
            Err(error) => {
                self.failure = Some(Failure::of(&error));
                self.announce_failure = announce;
                // No run follows to land it, so this failure is the run's result.
                self.runs += 1;
                return;
            }
        };
        let args = Args { method: Some(Method::MonteCarlo), paths: self.paths, ..args };
        let paths = args.paths.unwrap_or(DEFAULT_PATHS);
        let control = CancelOnDrop::new(RunControl::default());
        let (session, shared) = (self.session.clone(), control.share());
        // The household as saved runs `monte_carlo` itself, which says when the paths that ran short first did, as the
        // Uncertainty screen's run does. A what-if runs through `what_if`, which gives no
        // such diagnostics: `monte_carlo` takes no edits.
        let diagnose = edits.is_none();
        let handle = std::thread::spawn(move || {
            if diagnose {
                return with_monte_carlo(&session, &args, single, &shared);
            }
            call(&session, &args, edits.as_deref(), Some(&shared)).map(|output| (output, None))
        });
        self.job = Some(Job { handle, control, paths, announce, what_if });
    }

    /// Takes a finished run's result. A failure keeps the last result on screen beside it.
    fn land(&mut self, joined: std::thread::Result<Result<Ran, OpError>>, what_if: bool) {
        // A run whose thread panicked is a bug; it is shown as a failure rather than taking the window down.
        self.runs += 1;
        self.cancelled = false;
        let Ok(result) = joined else {
            self.failure = Some(Failure {
                code: STOPPED.to_owned(),
                issues: Vec::new(),
                issue_codes: Vec::new(),
                message: tr("The run stopped before it finished.").to_owned(),
                edit: None,
                not_entered: None,
            });
            return;
        };
        match result {
            Ok((output, simulated)) => self.take(output, what_if, simulated),
            // A run the user cancelled is no failure: the result before it stays, as it was.
            Err(OpError::Cancelled) => self.cancelled = true,
            Err(error) => self.failure = Some(Failure::of(&error)),
        }
    }

    /// Shows `output`: the single path of an edit, then the run that adds its fan. `diagnostics` are `monte_carlo`'s for
    /// the same run, which say when the paths that ran short first did; the single path has none.
    fn take(&mut self, output: Output, what_if: bool, simulated: Option<Simulated>) {
        let last = output.periods.len().saturating_sub(1) as f64;
        self.selected = self.selected.clamp(0.0, last);
        self.output = Some(output);
        let (diagnostics, spendable) = match simulated {
            Some(Simulated { diagnostics, spendable }) => (Some(diagnostics), spendable),
            None => (None, None),
        };
        self.diagnostics = diagnostics;
        self.spendable = spendable;
        self.shown_what_if = what_if;
        self.failure = None;
    }

    /// Takes the run's result if it has finished, and announces it if an edit started it. The edit's single path is
    /// not announced on its own: it lands in the same moment as the edit, so one "Projection updated." when the fan
    /// lands says it once, with the chart's name and the slider's readout already changed. Asks for frames while it
    /// goes. A measuring run takes nothing, so the real run of the same pass takes the result and says it (#212).
    fn poll(&mut self, ctx: &Context) {
        let finished = self.job.as_ref().is_some_and(|job| job.handle.is_finished());
        // Also for a run that has finished and not been taken: a pass that only measures leaves it for a later one.
        if self.job.is_some() {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        if !pass::real(ctx) {
            return;
        }
        if std::mem::take(&mut self.announce_failure) {
            announce(ctx, tr("The projection could not run with these values."), Politeness::Polite);
        }
        if !finished {
            return;
        }
        if let Some(job) = self.job.take() {
            let (announced, what_if) = (job.announce, job.what_if);
            self.land(job.handle.join(), what_if);
            if announced {
                // The result changed away from the field that has the focus, so a screen reader is told (rule 21).
                let text = if self.failure.is_some() {
                    tr("The projection could not run with these values.")
                } else {
                    tr("Projection updated.")
                };
                announce(ctx, text, Politeness::Polite);
            }
        }
    }

    /// Shows the screen: the Overview of the result, with its key figures first. The scenario's own choices are on Plans,
    /// where they are made.
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        let progress = self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed), job.paths));
        let model = self.overview();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            // The body may run twice in a pass, measuring and then real: the presses are each run's own.
            let mut panel = false;
            let mut form = None;
            let mut net_worth = false;
            if let Some(output) = &self.output {
                heading(ui, output, self.shown_what_if);
            }
            if let Some((done, paths)) = progress {
                running(ui, done, paths);
            }
            if let Some(failure) = &self.failure {
                failure_notice(ui, failure);
            }
            if !self.needs.is_empty() {
                form = needs::show(ui, &self.needs, View::Overview);
            }
            let spending = !needs::no_spending(&self.needs);
            if let (Some(output), Some(model)) = (&self.output, &model) {
                // One column: a chart that fills its width is drawn whole only outside a grid's cells.
                Stack::new().gap(Gap::Section).show(ui, |ui, _| {
                    if !spending {
                        needs::needs_spending(ui);
                    }
                    // The key figures first: the share of paths that last, said here once, and the median at the end.
                    overview::show_key_figures(ui, model, spending, progress.is_some());
                    let still = model.still_paying.as_ref().filter(|s| spending && s.failed() > 0);
                    let also = |index: usize| still.map(|s| format!("{} {}", s.first_short_readout(index), s.readout(index))).unwrap_or_default();
                    let inputs = self.fan.inputs(output, model);
                    let fan = overview::FanState {
                        controls: &mut self.fan,
                        selected: &mut self.selected,
                        as_table: &mut self.table,
                        running: progress.is_some(),
                    };
                    overview::show_fan(ui, output, model, inputs.as_ref(), spending, fan, &also);
                    // Hosted in the shell, the fan links to Net worth, which shows what it is made of (#537).
                    if self.hosted {
                        let link = flat::icon_button(tr("See what net worth is made of"), flat::ROW_CLOSED)
                            .description(tr(
                                "Opens Net worth: accounts, property and debts on one path, from what is recorded to the plan's end.",
                            ))
                            .show(ui);
                        net_worth = link.clicks > 0;
                    }
                    // The paths still paying, on the fan's axis, with "About this chart", which holds the figures and
                    // disclaimer (R18, #660).
                    let inputs = self.fan.inputs(output, model);
                    let under = still_paying::UnderFan {
                        output,
                        model,
                        fan: inputs.as_ref(),
                        view: self.fan.view_in_force(model),
                        spending,
                        running: progress.is_some(),
                        selected: self.selected,
                        as_table: self.table,
                    };
                    still_paying::show(ui, &under);
                    overview::show_key_dates(ui, model);
                    let total = self.panel_count.unwrap_or(model.warning_total);
                    panel = overview::show_top_warnings(ui, model, total);
                    overview::show_assumptions(ui, model);
                });
            }
            (panel, form, net_worth)
        });
        // The real run's presses, once, after it (`Inner::settle`).
        let (panel, form, net_worth) = shown.settle(|_, out| std::mem::take(out)).unwrap_or_default();
        self.wants_panel |= panel;
        self.wants_net_worth |= net_worth;
        self.wants_form = self.wants_form.or(form);
    }
}

/// A run going: how many of its paths have finished.
fn running(ui: &mut Ui, done: u32, paths: u32) {
    let share = if paths > 0 { f64::from(done.min(paths)) / f64::from(paths) } else { 0.0 };
    let text = trf(
        "Running the projection: {done} of {paths} simulated paths.",
        &[("done", &done.min(paths).to_string()), ("paths", &paths.to_string())],
    );
    Text::new(text).show(ui);
    Progress::new(share as f32).label(tr("Projection progress")).show(ui);
}

/// The household and the scenario, with what kind of result this is.
fn heading(ui: &mut Ui, output: &Output, what_if: bool) {
    let one_path = output.method == Method::Deterministic;
    Header {
        household: &output.household.name,
        plan: &output.scenario.name,
        sample: output.household.sample,
        one_path,
    }
    .show(ui);
    if what_if {
        Notice::new(
            Tone::Info,
            tr("What-if result: the held edits are applied to a copy of the household. Nothing is saved."),
        )
        .show(ui);
    }
}

/// Why the last run failed, in words for the person, with each problem's path.
pub(crate) fn failure_notice(ui: &mut Ui, failure: &Failure) {
    if let Some((index, op)) = &failure.edit {
        Notice::new(Tone::Warn, what_if_refusal(*index, op, failure)).show(ui);
        return;
    }
    if let Some(said) = &failure.not_entered {
        Notice::new(Tone::Warn, said.clone()).show(ui);
        return;
    }
    let text = match failure.code.as_str() {
        "invalid_plan" => {
            let lines: Vec<String> = failure
                .issues
                .iter()
                .map(|(path, message)| {
                    if path.is_empty() {
                        tr_text(message)
                    } else {
                        trf("{path}: {message}", &[("path", path), ("message", &tr_text(message))])
                    }
                })
                .collect();
            trf("These values can't be projected. {problems}", &[("problems", &lines.join(" "))])
        }
        "household_not_found" => tr("The household was not found.").to_owned(),
        "scenario_not_found" => tr("The household has no such plan.").to_owned(),
        "unknown_pack" => tr("This build has no rules for the household's country.").to_owned(),
        "pack_refused" => tr("This build's rules for the household's country have a fault in their questions, so they can't be used. This is a bug in RetireCraft.").to_owned(),
        STOPPED => tr("The projection stopped before it finished. This is a bug in RetireCraft.").to_owned(),
        "internal" => tr("Something went wrong inside RetireCraft. This is a bug in RetireCraft.").to_owned(),
        code => trf("The projection could not run ({code}).", &[("code", code)]),
    };
    Notice::new(Tone::Warn, text).show(ui);
}

/// A what-if edit's refusal in words: which edit, counted from 1, its operation, and why, with the stable code (C2).
pub fn what_if_refusal(index: usize, op: &str, failure: &Failure) -> String {
    let mut reason = tr_text(&failure.message);
    let problems: Vec<String> = failure
        .issues
        .iter()
        .map(|(path, message)| trf("{path}: {message}", &[("path", path), ("message", &tr_text(message))]))
        .collect();
    if !problems.is_empty() {
        reason = problems.join(" ");
    }
    trf(
        "What-if edit {n} ({op}) was refused: {reason} ({code})",
        &[("n", &(index + 1).to_string()), ("op", op), ("reason", &reason), ("code", &failure.code)],
    )
}

/// How tax years after the last one with published figures get theirs (R18, P6).
fn later_years_text(rule: LaterYears, last: &str) -> String {
    match rule {
        LaterYears::Indexed => trf("Later tax years use {last}'s figures, indexed for inflation.", &[("last", last)]),
        LaterYears::Held => trf("Later tax years use {last}'s figures, unchanged.", &[("last", last)]),
    }
}

/// The disclaimer in the language in use: the app's own translation of the one it knows by code, else the
/// operation's English.
pub fn disclaimer_text(disclaimer: &TextOut) -> String {
    if disclaimer.code == DISCLAIMER_CODE {
        tr("These results are projections built from your own assumptions and the figures shown. They are not advice. Law and figures change. For advice on your own situation, speak to a regulated adviser.").to_owned()
    } else {
        tr_text(&disclaimer.text)
    }
}

/// Where the open state of "Figures used" is kept across runs: one key for the section, whichever results screen shows
/// it.
pub const FIGURES_OPEN: SaveKey = SaveKey::new("retirecraft.figures_used_open");

/// The header of the folded figures: it names the tax years in use, so they show while the sources are folded away
/// (R18). One year gives its revision; several are listed by label, and the revision of each is inside.
pub fn figures_title(figures: &FiguresOut) -> String {
    match figures.years.as_slice() {
        [] => tr("Figures used").to_owned(),
        [year] => trf(
            "Figures used: tax year {year}, revision {revision}",
            &[("year", &year.label), ("revision", &year.revision.to_string())],
        ),
        years => {
            let labels: Vec<&str> = years.iter().map(|year| year.label.as_str()).collect();
            trf("Figures used: tax years {years}", &[("years", &labels.join(", "))])
        }
    }
}

/// The title of the fold "About this chart" over a chart whose figures and disclaimer are inside it (#660): it names the
/// tax years the figures are for, so they are said without opening anything. Built as [`figures_title`] is.
pub fn about_title(figures: &FiguresOut) -> String {
    match figures.years.as_slice() {
        [] => tr("About this chart").to_owned(),
        [year] => trf("About this chart: figures for tax year {year}", &[("year", &year.label)]),
        years => {
            let labels: Vec<&str> = years.iter().map(|year| year.label.as_str()).collect();
            trf("About this chart: figures for tax years {years}", &[("years", &labels.join(", "))])
        }
    }
}

/// The figures a result rests on, with their tax years and sources, and the disclaimer (R18): every results screen
/// shows them. The figures are a section folded away until it is opened (#344), whose header names the tax years; it
/// starts closed, and stays as the user leaves it, across screens and runs. The disclaimer is outside it, always shown.
pub fn figures_and_disclaimer(ui: &mut Ui, figures: &FiguresOut, disclaimer: &TextOut) {
    Section::new(figures_title(figures)).id_salt("figures_used").initially_open(false).remember(FIGURES_OPEN).show(
        ui,
        |ui, _| {
            for year in &figures.years {
                let sources: Vec<String> =
                    year.sources.iter().map(|s| format!("{}, {}", s.document, s.section)).collect();
                Text::new(trf(
                    "Tax year {year}, revision {revision}: {sources}",
                    &[
                        ("year", &year.label),
                        ("revision", &year.revision.to_string()),
                        ("sources", &sources.join("; ")),
                    ],
                ))
                .show(ui);
            }
            if let Some(later) = &figures.later_years {
                Text::new(later_years_text(later.rule, &later.last.label)).show(ui);
            }
            if figures.edited {
                Text::new(tr("Some of these figures were changed by you.")).show(ui);
            }
        },
    );
    Text::new(disclaimer_text(disclaimer)).shade(Shade::Muted).show(ui);
}

#[cfg(test)]
mod tests {
    use super::ProjectionScreen;
    use retirecraft_ops::project::MAX_PATHS;
    use retirecraft_ops::{Session, sample};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    /// A screen dropped with its run going asks the run to stop, and the run's thread lets go of it, so no thread keeps
    /// working for a screen that is gone (#283). The private job is reached here, for nothing outside shows a run's
    /// control.
    #[test]
    fn a_screen_dropped_with_its_run_going_cancels_the_run_and_its_thread_ends() {
        let session = Session::without_store();
        session.hold(sample::household().unwrap()).unwrap();
        let mut screen = ProjectionScreen::new(session, sample::ID, sample::SCENARIO);
        screen.set_paths(MAX_PATHS);
        let control = screen.job.as_ref().map(|job| job.control.share()).unwrap();
        assert!(!control.cancel.load(Ordering::Relaxed), "the run is not cancelled before the screen goes");

        drop(screen);

        assert!(control.cancel.load(Ordering::Relaxed), "dropping the screen cancels its run");
        // The thread drops its share of the control as it ends; only this test's is left then. The wait is bounded.
        let start = Instant::now();
        while Arc::strong_count(&control) > 1 && start.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(Arc::strong_count(&control), 1, "the run's thread ends once cancelled");
    }
}
