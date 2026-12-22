//! The projection screen, which shows the Overview (docs/07 §11.2, §11.4): a scenario's pack decisions as a form
//! generated from the pack's fields, and the result as [`crate::overview`] draws it, with the figures behind it and the
//! disclaimer (R18).
//!
//! On its own, the screen holds a draft of the scenario's pack values. A committed edit runs `project` again with the
//! draft as its `scenario_pack`; nothing is saved (docs/07 §9.1). In the shell it is hosted
//! ([`ProjectionScreen::hosted`]): a committed edit is handed to the shell as a `set_scenario_pack` command, which the
//! shell sends to the session, or holds in its what-if edit list (§11.7 C4, C5). With a what-if edit list the screen
//! projects through `what_if` instead of `project`. Either runs Monte Carlo, which takes a moment, so it runs on a
//! thread of its own: the window keeps drawing, shows how many paths have run, and a newer edit cancels a run that is
//! still going (§7.5 `RunControl`).

use crate::flat;
use crate::i18n::{tr, tr_text, trf};
use crate::outline;
use crate::overview::{self, Facts, OverviewModel};
use crate::pass;
use crate::run_guard::CancelOnDrop;
use crate::screens::data::{CmpOp, Condition, FieldValue};
use crate::screens::fields::{
    Buffers, Holds, Number, NumberInput, Typed, advanced_fold, choice, holds, number_field_at, person_field, settled_by,
};
use crate::screens::needs::{self, AddForm, Need};
use crate::shell::View;
use crate::shell::errors::not_entered_text;
use crate::shell::results::{OpWarning, read};
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::sections::Section;
use retirecraft_ops::project::{
    Args, ConditionOut, DEFAULT_PATHS, DISCLAIMER_CODE, FieldOut, FiguresOut, LaterYears, Method, Output, PeriodOut,
    RunControl, TaxYear, TextOut,
};
use retirecraft_ops::scenarios::SET_SCENARIO_PACK;
use retirecraft_ops::{OpError, Session};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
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

/// A run of `project` on its own thread.
struct Job {
    handle: JoinHandle<Result<Output, OpError>>,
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
    /// The pack values edited and not saved, by field name.
    draft: Map<String, Value>,
    /// What each field holds as typed, kept between frames under the field's name, with why a typed value was refused:
    /// the shared fields' buffers, so the form's fields take and refuse values as every other form's do (#327).
    inputs: Buffers,
    /// The fields whose committed edits went into a run that has not landed yet, with what each showed when it was
    /// committed. When a run lands, a field that still shows that is reset to the value the run used; one typed in
    /// since keeps what it holds.
    sent: BTreeMap<String, Typed>,
    /// The fields filled from the value in force since the last run landed, with what each was filled with. When a run
    /// lands, a field that still holds that is filled again from the run, whose value an undo or a redo may have changed
    /// (#340); one typed in since keeps what it holds.
    filled: BTreeMap<String, Typed>,
    /// The Monte Carlo paths a run asks for; the operation's default unless set.
    paths: Option<u32>,
    /// The last result that ran.
    output: Option<Output>,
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
    /// Whether the shell hosts the screen, so a committed edit goes to it as a command.
    hosted: bool,
    /// The commands committed edits made, for the shell to take.
    commits: Vec<(&'static str, Value)>,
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

    /// The screen as the shell hosts it: a committed edit of the form becomes a `set_scenario_pack` command the shell
    /// takes ([`ProjectionScreen::take_commits`]) instead of a draft, and with `edits` the screen projects through
    /// `what_if` with them. Its first run starts at once, off the calling thread.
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
            draft: Map::new(),
            inputs: Buffers::default(),
            sent: BTreeMap::new(),
            filled: BTreeMap::new(),
            paths: None,
            output: None,
            failure: None,
            selected: 0.0,
            job: None,
            announce_failure: false,
            runs: 0,
            cancelled: false,
            edits,
            shown_what_if: false,
            hosted,
            commits: Vec::new(),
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

    /// The commands the form's committed edits made since the last call, each an operation and its arguments: for the
    /// shell that hosts the screen to send to the session or hold as what-if edits.
    pub fn take_commits(&mut self) -> Vec<(&'static str, Value)> {
        std::mem::take(&mut self.commits)
    }

    /// The result shown, if a run succeeded.
    pub fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }

    /// The Overview of the result shown, if a run succeeded: what the screen draws, as plain data.
    pub fn overview(&self) -> Option<OverviewModel> {
        let edited = self.shown_what_if || !self.draft.is_empty();
        self.output.as_ref().map(|output| OverviewModel::of(output, self.facts.as_ref(), edited))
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

    /// Sets the pack field `name` to `value`: what a committed edit of the form does, and what an automation script
    /// calls in its place. On its own the screen puts it in the draft and starts the projection again; the result lands
    /// in a later frame, or at [`ProjectionScreen::wait`]. A hosted screen makes the `set_scenario_pack` command the
    /// form would, for the shell to take ([`ProjectionScreen::take_commits`]), and runs again when the shell says so.
    pub fn set_field(&mut self, name: &str, value: Value) {
        // The field shows the value set, not what it held before.
        self.inputs.forget(name);
        if self.hosted {
            let mut changes = Map::new();
            changes.insert(name.to_owned(), value);
            self.commit(changes);
            return;
        }
        self.draft.insert(name.to_owned(), value);
        self.start(true);
    }

    /// The shell refused the commands the form's last edits made: each field shows the value in force again, not the
    /// one refused.
    pub fn refused(&mut self) {
        for (name, _) in std::mem::take(&mut self.sent) {
            self.inputs.forget(&name);
        }
    }

    /// One `set_scenario_pack` command for `changes` over the pack of the result shown, for the shell to take.
    fn commit(&mut self, changes: Map<String, Value>) {
        let pack = self.merged(changes);
        let args = json!({ "household": self.household, "scenario": self.scenario, "pack": pack });
        self.commits.push((SET_SCENARIO_PACK, args));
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

    /// Projects the draft: its single path now, on this thread, and then Monte Carlo on a thread of its own. A run
    /// that is still going is cancelled, for its result would be for values the form no longer holds. The result on
    /// screen becomes the new single path, so no fan from the old values stays beside it.
    fn start(&mut self, announce: bool) {
        if let Some(old) = self.job.take() {
            old.control.cancel.store(true, Ordering::Relaxed);
        }
        self.announce_failure = false;
        // The household's facts are read again, for an edit may have changed them; a draft changes only the run.
        if self.draft.is_empty() {
            self.facts = Some(Facts::read(&self.session, &self.household, &self.scenario).map_err(|e| e.to_string()));
        }
        let scenario_pack = (!self.draft.is_empty()).then(|| self.merged(self.draft.clone()));
        // `what_if` takes a draft of the pack as a `set_scenario_pack` edit, after the shell's.
        let edits: Option<Vec<Value>> = self.edits.clone().map(|mut edits| {
            if let Some(pack) = &scenario_pack {
                edits.push(json!({ "op": SET_SCENARIO_PACK, "args": { "scenario": self.scenario, "pack": pack } }));
            }
            edits
        });
        let what_if = edits.is_some();
        let scenario_pack = if what_if { None } else { scenario_pack };
        let args = Args {
            household: self.household.clone(),
            scenario: self.scenario.clone(),
            real: None,
            scenario_pack,
            method: Some(Method::Deterministic),
            paths: None,
            seed: None,
        };
        // The single path first. If it fails, so would Monte Carlo: the failure is shown, and the last result stays.
        match call(&self.session, &args, edits.as_deref(), None) {
            Ok(single) => self.take(single, what_if),
            Err(error) => {
                self.failure = Some(Failure::of(&error));
                self.announce_failure = announce;
                // No run follows to land it, so this failure is the run's result.
                self.runs += 1;
                return;
            }
        }
        let args = Args { method: Some(Method::MonteCarlo), paths: self.paths, ..args };
        let paths = args.paths.unwrap_or(DEFAULT_PATHS);
        let control = CancelOnDrop::new(RunControl::default());
        let (session, shared) = (self.session.clone(), control.share());
        let handle = std::thread::spawn(move || call(&session, &args, edits.as_deref(), Some(&shared)));
        self.job = Some(Job { handle, control, paths, announce, what_if });
    }

    /// The pack values of the result shown, with `changes` over them: the whole pack, as `set_scenario_pack` and
    /// `scenario_pack` replace it. A change to `null` leaves its field out.
    fn merged(&self, changes: Map<String, Value>) -> Value {
        let mut pack = self.output.as_ref().map(|o| o.scenario_pack.clone()).unwrap_or_else(|| json!({}));
        if let Value::Object(fields) = &mut pack {
            for (name, value) in changes {
                if value.is_null() {
                    fields.remove(&name);
                } else {
                    fields.insert(name, value);
                }
            }
        }
        pack
    }

    /// Takes a finished run's result. A failure keeps the last result on screen beside it.
    fn land(&mut self, joined: std::thread::Result<Result<Output, OpError>>, what_if: bool) {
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
            Ok(output) => self.take(output, what_if),
            // A run the user cancelled is no failure: the result before it stays, as it was.
            Err(OpError::Cancelled) => self.cancelled = true,
            Err(error) => self.failure = Some(Failure::of(&error)),
        }
    }

    /// Shows `output`: the single path of an edit, then the run that adds its fan.
    fn take(&mut self, output: Output, what_if: bool) {
        let last = output.periods.len().saturating_sub(1) as f64;
        self.selected = self.selected.clamp(0.0, last);
        self.output = Some(output);
        self.shown_what_if = what_if;
        self.failure = None;
        // The fields whose edits ran, and those not typed in, show the values the result ran with; one still being typed
        // in is kept. Why a typed value was refused stays beside its field until it is typed in again (C9).
        let sent = std::mem::take(&mut self.sent);
        for (name, held) in std::mem::take(&mut self.filled).into_iter().chain(sent) {
            if self.inputs.typed(&name) == held {
                self.inputs.refill(&name);
            }
        }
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

    /// Shows the screen: the Overview of the result, the form of the pack's decisions among its cards.
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        let progress = self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed), job.paths));
        let model = self.overview();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            // The body may run twice in a pass, measuring and then real: the edits are each run's own.
            let mut edits: Vec<(String, Value)> = Vec::new();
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
                    // The choices first, as #171 put them, then what they give.
                    scenario_form(ui, output, &self.draft, &mut self.inputs, &mut self.filled, &mut edits);
                    if spending {
                        overview::show_gauge(ui, model.gauge.as_ref(), progress.is_some());
                    } else {
                        needs::needs_spending(ui);
                    }
                    overview::show_fan(ui, output, spending, &mut self.selected, &mut self.table);
                    // Hosted in the shell, the fan links to Net worth, which shows what it is made of (#537).
                    if self.hosted {
                        let link = flat::icon_button(tr("See what net worth is made of"), flat::ROW_CLOSED)
                            .description(tr(
                                "Opens Net worth: accounts, property and debts on one path, from what is recorded to the plan's end.",
                            ))
                            .show(ui);
                        net_worth = link.clicks > 0;
                    }
                    overview::show_key_dates(ui, model);
                    let total = self.panel_count.unwrap_or(model.warning_total);
                    panel = overview::show_top_warnings(ui, model, total);
                    overview::show_assumptions(ui, model);
                });
                figures_and_disclaimer(ui, &output.figures, &output.disclaimer);
            }
            (edits, panel, form, net_worth)
        });
        // The real run's edits, once, after it (`Inner::settle`).
        let (edits, panel, form, net_worth) = shown.settle(|_, out| std::mem::take(out)).unwrap_or_default();
        self.wants_panel |= panel;
        self.wants_net_worth |= net_worth;
        self.wants_form = self.wants_form.or(form);
        let edits = match &self.output {
            Some(output) => scenario_edits(&output.scenario_fields, &values(output, &self.draft), edits),
            None => edits,
        };
        if edits.is_empty() {
            return;
        }
        let mut changes = Map::new();
        for (name, value) in edits {
            // An emptied field keeps what it holds, empty, until the run lands; then it shows what the run used. Forgot
            // now, it would fill again from the result still shown, and keep the old value after the run (#327).
            changes.insert(name.clone(), value);
            let typed = self.inputs.typed(&name);
            self.sent.insert(name, typed);
        }
        if self.hosted {
            // One command for the pass's edits: the shell sends it on, and the run that follows lands the values.
            self.commit(changes);
            return;
        }
        self.draft.extend(changes);
        self.start(true);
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
    outline::title(
        ui,
        trf("{household}: {scenario}", &[("household", &output.household.name), ("scenario", &output.scenario.name)]),
    );
    if output.household.sample {
        Text::new(tr("This is a sample household, not a real one.")).shade(Shade::Muted).show(ui);
    }
    if what_if {
        Notice::new(
            Tone::Info,
            tr("What-if result: the held edits are applied to a copy of the household. Nothing is saved."),
        )
        .show(ui);
    }
    if output.method == Method::Deterministic {
        Notice::new(
            Tone::Info,
            tr("This is one path at the scenario's own assumptions: it shows no spread and no chance of any outcome."),
        )
        .show(ui);
    }
}

/// The value a pack field has: the draft's, else the result's. A field the draft empties has none.
fn current<'a>(name: &str, output: &'a Output, draft: &'a Map<String, Value>) -> Option<&'a Value> {
    match draft.get(name) {
        Some(Value::Null) => None,
        Some(value) => Some(value),
        None => output.scenario_pack.get(name),
    }
}

/// The values the form has: the result's pack with the draft over it, less the fields the draft empties.
fn values(output: &Output, draft: &Map<String, Value>) -> Value {
    let mut values = output.scenario_pack.as_object().cloned().unwrap_or_default();
    for (name, value) in draft {
        if value.is_null() {
            values.remove(name);
        } else {
            values.insert(name.clone(), value.clone());
        }
    }
    Value::Object(values)
}

/// A field's `shown_when` as the shared forms read it. One `ops` would not write is read as no condition, so the field
/// stays shown rather than hidden for a reason the person can't see.
fn condition(wire: &ConditionOut) -> Option<Condition> {
    let op = match wire.op.as_str() {
        "eq" => CmpOp::Eq,
        "ne" => CmpOp::Ne,
        "lt" => CmpOp::Lt,
        "le" => CmpOp::Le,
        "gt" => CmpOp::Gt,
        "ge" => CmpOp::Ge,
        _ => return None,
    };
    let value = match &wire.value {
        Value::Number(n) => FieldValue::Number(n.as_f64()?),
        Value::Bool(b) => FieldValue::Bool(*b),
        Value::String(code) => FieldValue::Choice(code.clone()),
        _ => return None,
    };
    Some(Condition { field: wire.field.clone(), op, value })
}

/// Whether a field's condition holds for the values the form has, by the rules the other pack forms use.
fn shown(field: &FieldOut, values: &Value) -> bool {
    field.shown_when.as_ref().and_then(condition).is_none_or(|c| holds(&c, values))
}

/// The edits the scenario's form sends once `edits` are made to `values`, as every pack form does (#219, #262): an edit
/// to a field the values no longer show is dropped, and a field they hide that holds a value comes back as `null`, for
/// the pack to have no value for it.
pub fn scenario_edits(fields: &[FieldOut], values: &Value, edits: Vec<(String, Value)>) -> Vec<(String, Value)> {
    let conditions: Vec<(String, Option<Condition>)> =
        fields.iter().map(|f| (f.name.clone(), f.shown_when.as_ref().and_then(condition))).collect();
    let conditions: Vec<(&str, Option<&Condition>)> =
        conditions.iter().map(|(name, c)| (name.as_str(), c.as_ref())).collect();
    settled_by(&conditions, values, edits)
}

/// The scenario's pack fields, one control each, generated from the pack's field set (docs/07 §11.3).
fn scenario_form(
    ui: &mut Ui,
    output: &Output,
    draft: &Map<String, Value>,
    inputs: &mut Buffers,
    filled: &mut BTreeMap<String, Typed>,
    edits: &mut Vec<(String, Value)>,
) {
    if output.scenario_fields.is_empty() {
        return;
    }
    outline::subheading(ui, tr("Choices for this plan"));
    // A choice that names a person offers the household's people by name (#434).
    inputs.offer_people(output.people.iter().map(|p| (p.id.clone(), p.name.clone())));
    let values = values(output, draft);
    let (advanced, basic): (Vec<&FieldOut>, Vec<&FieldOut>) =
        output.scenario_fields.iter().filter(|f| shown(f, &values)).partition(|f| f.advanced);
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for field in &basic {
            field_control(ui, field, current(&field.name, output, draft), &output.currency, inputs, filled, edits);
        }
    });
    // The advanced fields after the basic ones, folded away as on every other pack form (§11.3, #428).
    if !advanced.is_empty() {
        let held = |edits: &[(String, Value)], inputs: &Buffers| {
            let alerted = advanced.iter().any(|f| inputs.alert_of(&f.name).is_some());
            let valued = advanced.iter().any(|f| {
                let edited = edits.iter().rev().find(|(name, _)| *name == f.name).map(|(_, v)| !v.is_null());
                edited.unwrap_or_else(|| current(&f.name, output, draft).is_some_and(|v| !v.is_null()))
            });
            Holds { any: valued || alerted, alerted }
        };
        // Keyed by the scenario, so a fold left closed in one is not carried to another, and apart from every field,
        // whose key is its name.
        let key = format!("#{}", output.scenario.id);
        let more = advanced_fold(ui, &key, tr("Advanced"), &held, inputs, |ui, inputs| {
            let mut more = Vec::new();
            for field in &advanced {
                field_control(
                    ui,
                    field,
                    current(&field.name, output, draft),
                    &output.currency,
                    inputs,
                    filled,
                    &mut more,
                );
            }
            more
        });
        edits.extend(more);
    }
}

/// The control of one pack field. A number is drawn by the shared fields ([`number_field_at`]), so a value outside the
/// field's range, a fraction in a whole-number field and an emptied field that needs a value are refused as every form
/// refuses them: said beside the field and announced, with nothing committed (C9, #327).
fn field_control(
    ui: &mut Ui,
    field: &FieldOut,
    value: Option<&Value>,
    currency: &str,
    inputs: &mut Buffers,
    filled: &mut BTreeMap<String, Typed>,
    edits: &mut Vec<(String, Value)>,
) {
    let label = tr_text(&field.label);
    let number = value.and_then(Value::as_f64);
    let unit = field.unit.as_deref().map(tr_text);
    let kind = match field.kind.as_str() {
        "rate" => Some(Number::Percent),
        "money" => Some(Number::Money(currency)),
        "integer" => Some(Number::Whole(unit.as_deref())),
        _ => None,
    };
    if let Some(kind) = kind {
        // A rate with no range of its own takes a share from none to all of it, as it always has on this screen.
        let (min, max) = match kind {
            Number::Percent => (field.min.or(Some(0.0)), field.max.or(Some(1.0))),
            _ => (field.min, field.max),
        };
        let help = field.help.as_deref().map(tr_text);
        let mut input = NumberInput::new(&label, &field.name, number, kind).range(min, max);
        if let Some(help) = &help {
            input = input.help(help);
        }
        if field.required {
            input = input.required();
        }
        // A field with nothing typed is filled from the value in force as it is drawn.
        let empty = inputs.typed(&field.name) == Typed::default();
        let committed = number_field_at(ui, inputs, input).0;
        if empty {
            filled.insert(field.name.clone(), inputs.typed(&field.name));
        }
        if let Some(v) = committed {
            let v = match (v, kind) {
                (None, _) => Value::Null,
                (Some(v), Number::Whole(_)) => json!(v.round() as i64),
                (Some(v), _) => json!(v),
            };
            edits.push((field.name.clone(), v));
        }
        return;
    }
    match field.kind.as_str() {
        "bool" => {
            let mut on = value.and_then(Value::as_bool).unwrap_or(false);
            let out = Checkbox::new(Bind::bound(&mut on)).label(label).show(ui);
            if let Some(v) = out.events.committed() {
                edits.push((field.name.clone(), json!(*v)));
            }
            if let Some(help) = &field.help {
                Text::new(tr_text(help)).shade(Shade::Muted).show(ui);
            }
        }
        "choice" if !field.choices.is_empty() => {
            let entries: Vec<Entry<String>> =
                field.choices.iter().map(|c| Entry::new(c.code.clone(), tr_text(&c.label))).collect();
            let now = value.and_then(Value::as_str).unwrap_or_default().to_owned();
            if let Some(code) = choice(ui, &label, now, &entries) {
                edits.push((field.name.clone(), json!(code)));
            }
            if let Some(help) = &field.help {
                Text::new(tr_text(help)).shade(Shade::Muted).show(ui);
            }
        }
        "person" => {
            if let Some(v) =
                person_field(ui, &label, &field.name, value.and_then(Value::as_str), field.required, inputs)
            {
                edits.push((field.name.clone(), v));
            }
            if let Some(help) = &field.help {
                Text::new(tr_text(help)).shade(Shade::Muted).show(ui);
            }
        }
        _ => {
            // Dates, text, groups and a choice with no options have no control here yet: say so rather than hide them (rule
            // 15).
            Text::new(trf("{field} can't be changed on this screen yet.", &[("field", &label)]))
                .shade(Shade::Muted)
                .show(ui);
        }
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
        "scenario_not_found" => tr("The household has no such scenario.").to_owned(),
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
    use crate::i18n::set_lang;
    use craft::egui::{Key, Modifiers, vec2};
    use craft::ui::runtime::frame::take_output;
    use craft::ui::testing::Fixture;
    use retirecraft_ops::project::FieldOut;
    use retirecraft_ops::project::MAX_PATHS;
    use retirecraft_ops::{Session, sample};
    use std::cell::RefCell;
    use std::rc::Rc;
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

    /// A money or whole-number choice typed outside its range, or a fraction in a whole-number one, and left with Tab is
    /// refused as every other form refuses it: nothing is committed or run, and the field says why beside it and
    /// announces it, once (C9, #327). No pack has such a scenario choice yet, so the test gives the result one; the
    /// private result is reached here for that.
    #[test]
    fn a_money_or_whole_number_choice_out_of_its_range_is_refused_said_and_announced_once() {
        set_lang(craft::i18n::Lang::EN);
        for (kind, label, max, typed, said_word) in [
            ("money", "Yearly gift", 100.0, "150", "outside what Yearly gift takes"),
            ("integer", "Age it stops", 120.0, "130", "outside what Age it stops takes"),
            ("integer", "Age it stops", 120.0, "70.5", "Age it stops takes whole numbers only"),
        ] {
            let session = Session::without_store();
            session.hold(sample::household().unwrap()).unwrap();
            let mut screen = ProjectionScreen::new(session, sample::ID, sample::SCENARIO);
            screen.set_paths(40);
            screen.wait();
            let field = FieldOut {
                name: "choice".to_owned(),
                label: label.to_owned(),
                kind: kind.to_owned(),
                min: Some(0.0),
                max: Some(max),
                required: false,
                advanced: false,
                regions: Vec::new(),
                choices: Vec::new(),
                fields: Vec::new(),
                shown_when: None,
                help: None,
                unit: None,
            };
            screen.output.as_mut().unwrap().scenario_fields.push(field);
            let screen = Rc::new(RefCell::new(screen));
            let shown = screen.clone();
            let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
            window.window(vec2(1000.0, 1400.0)).idle(4);
            let field = window.by_label(label).unwrap();
            window.click(&field);
            window.key(Key::A, Modifiers::COMMAND).type_text(typed);
            take_output(window.ctx());
            window.key(Key::Tab, Modifiers::NONE);
            let mut said = take_output(window.ctx()).announcements;
            for _ in 0..6 {
                window.frame(vec![]);
                said.extend(take_output(window.ctx()).announcements);
            }
            let screen = screen.borrow();
            assert!(!screen.running() && screen.draft.is_empty(), "{typed} in {kind}: nothing is committed or run");
            let refused: Vec<&String> = said.iter().filter(|s| s.contains(said_word)).collect();
            assert_eq!(refused.len(), 1, "{typed} in {kind}: the refusal is announced, once: {said:?}");
            let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
            assert!(texts.contains(&refused[0].as_str()), "in the words shown beside the field: {texts:?}");
        }
    }
}
