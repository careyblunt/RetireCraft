//! The projection screen (docs/07 §11.2, §11.4): a scenario's assumptions as a form generated from the pack's fields,
//! and the result as a chart, a year-by-year readout and the figures behind it, with the disclaimer (R18).
//!
//! On its own, the screen holds a draft of the scenario's pack values. A committed edit runs `project` again with the
//! draft as its `scenario_pack`; nothing is saved (docs/07 §9.1). In the shell it is hosted
//! ([`ProjectionScreen::hosted`]): a committed edit is handed to the shell as a `set_scenario_pack` command, which the
//! shell sends to the session, or holds in its what-if edit list (§11.7 C4, C5). With a what-if edit list the screen
//! projects through `what_if` instead of `project`. Either runs Monte Carlo, which takes a moment, so it runs on a
//! thread of its own: the window keeps drawing, shows how many paths have run, and a newer edit cancels a run that is
//! still going (§7.5 `RunControl`).

use crate::i18n::{region, tr, tr_text, trf};
use crate::shell::results::{OpWarningOut, read};
use craft::egui::{Context, Ui};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Progress, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::text::NumberField;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{Band, ChartStyle, Fan, FanColours};
use retirecraft_money::{Currency, Money, Style};
use retirecraft_ops::project::{
    Args, BandOut, DEFAULT_PATHS, DISCLAIMER_CODE, FieldOut, LaterYears, Method, MonteCarloOut, Output, PeriodOut,
    RunControl, TaxYear, TextOut, WarningOut,
};
use retirecraft_ops::scenarios::SET_SCENARIO_PACK;
use retirecraft_ops::{OpError, Session};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::Duration;

/// The failure code of a run whose thread stopped before it gave a result: a bug, not an input the run refused.
const STOPPED: &str = "stopped";

/// How often the window redraws while a run is going, to show its progress.
const PROGRESS_REPAINT: Duration = Duration::from_millis(100);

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
}

impl Failure {
    fn of(error: &OpError) -> Failure {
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
        }
    }
}

/// What a run projects: the household as it is, through `project`, or a copy with the shell's what-if edits applied,
/// through `what_if` (each edit `{op, args}`).
type Edits = Option<Vec<Value>>;

/// A run of `project` on its own thread.
struct Job {
    handle: JoinHandle<Result<Output, OpError>>,
    control: Arc<RunControl>,
    /// The paths it runs, for its progress.
    paths: u32,
    /// Whether its result is announced when it lands: a run an edit started, not the first.
    announce: bool,
    /// Whether it runs `what_if`.
    what_if: bool,
}

/// The one request `project`, or `what_if` with `edits`, takes from this screen, as the registry's JSON, as the CLI and
/// MCP send it (P7).
fn call(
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

/// Reads a `what_if` result as `project`'s: its warnings, in the shape every ops result shares, become the run's
/// warnings, each period by its tax year. An edit's warning, which has no period and no data, carries its message.
///
/// # Errors
/// The result does not have the shape of `what_if`'s: a bug, reported as `internal`.
pub fn read_what_if(result: Value) -> Result<Output, OpError> {
    let mut fields: Map<String, Value> = read(result)?;
    let warnings: Vec<OpWarningOut> = read(fields.remove("warnings").unwrap_or(Value::Array(Vec::new())))?;
    fields.remove("changed");
    fields.insert("warnings".to_owned(), Value::Array(Vec::new()));
    let mut output: Output = read(Value::Object(fields))?;
    output.warnings = warnings
        .into_iter()
        .map(|warning| WarningOut {
            tax_year: warning
                .period
                .and_then(|period| output.periods.get(period))
                .map(|p| TaxYear { tax_year: p.tax_year, label: p.label.clone() }),
            person: warning.person,
            account: warning.account,
            data: warning.data.unwrap_or(Value::String(warning.message)),
            code: warning.code,
        })
        .collect();
    Ok(output)
}

/// The projection screen of one scenario of one household.
pub struct ProjectionScreen {
    session: Session,
    household: String,
    scenario: String,
    /// The pack values edited and not saved, by field name.
    draft: Map<String, Value>,
    /// What each number field holds as shown (a rate as a percentage), kept between frames: a field writes what is
    /// typed as it is typed, and the projection runs again when the edit commits.
    inputs: BTreeMap<String, Option<f64>>,
    /// The fields whose committed edits went into a run that has not landed yet, with what each showed when it was
    /// committed. When a run lands, a field that still shows that is reset to the value the run used; one typed in
    /// since keeps what it holds.
    sent: BTreeMap<String, Option<f64>>,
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
            inputs: BTreeMap::new(),
            sent: BTreeMap::new(),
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

    /// Why the last run failed, if it did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Whether a run is going.
    pub fn running(&self) -> bool {
        self.job.is_some()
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
        self.inputs.remove(name);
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
            self.inputs.remove(&name);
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
        let control = Arc::new(RunControl::default());
        let (session, shared) = (self.session.clone(), control.clone());
        let handle = std::thread::spawn(move || call(&session, &args, edits.as_deref(), Some(&shared)));
        self.job = Some(Job { handle, control, paths, announce, what_if });
    }

    /// The pack values of the result shown, with `changes` over them: the whole pack, as `set_scenario_pack` and
    /// `scenario_pack` replace it.
    fn merged(&self, changes: Map<String, Value>) -> Value {
        let mut pack = self.output.as_ref().map(|o| o.scenario_pack.clone()).unwrap_or_else(|| json!({}));
        if let Value::Object(fields) = &mut pack {
            fields.extend(changes);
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
        // The fields whose edits ran show the values the result ran with; one still being typed in is kept.
        for (name, at_commit) in std::mem::take(&mut self.sent) {
            if self.inputs.get(&name) == Some(&at_commit) {
                self.inputs.remove(&name);
            }
        }
    }

    /// Takes the run's result if it has finished, and announces it if an edit started it. The edit's single path is
    /// not announced on its own: it lands in the same moment as the edit, so one "Projection updated." when the fan
    /// lands says it once, with the chart's name and the slider's readout already changed. Asks for frames while it
    /// goes.
    fn poll(&mut self, ctx: &Context) {
        if std::mem::take(&mut self.announce_failure) {
            announce(ctx, tr("The projection could not run with these values."), Politeness::Polite);
        }
        let finished = self.job.as_ref().is_some_and(|job| job.handle.is_finished());
        if !finished {
            if self.job.is_some() {
                ctx.request_repaint_after(PROGRESS_REPAINT);
            }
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

    /// Shows the screen.
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll(ui.ctx());
        let progress = self.job.as_ref().map(|job| (job.control.progress.load(Ordering::Relaxed), job.paths));
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            // The body may run twice in a pass, measuring and then real: the edits are each run's own.
            let mut edits: Vec<(String, Value)> = Vec::new();
            if let Some(output) = &self.output {
                heading(ui, output, self.shown_what_if);
                form(ui, output, &self.draft, &mut self.inputs, &mut edits);
            }
            if let Some((done, paths)) = progress {
                running(ui, done, paths);
            }
            if let Some(failure) = &self.failure {
                failure_notice(ui, failure);
            }
            if let Some(output) = &self.output {
                result(ui, output, &mut self.selected);
            }
            edits
        });
        // The real run's edits, once, after it (`Inner::settle`).
        let edits = shown.settle(|_, edits| std::mem::take(edits)).unwrap_or_default();
        if edits.is_empty() {
            return;
        }
        let mut changes = Map::new();
        for (name, value) in edits {
            changes.insert(name.clone(), value);
            let shown = self.inputs.get(&name).copied().flatten();
            self.sent.insert(name, shown);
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

/// A share as a whole percentage, rounded down, so a share short of every path never reads as 100%; a share above
/// none that rounds down to 0 reads as "less than 1%", not as none.
fn percent(share: f64) -> String {
    let whole = (share * 100.0).floor().clamp(0.0, 100.0) as u32;
    if whole == 0 && share > 0.0 { tr("less than 1%").to_owned() } else { trf("{n}%", &[("n", &whole.to_string())]) }
}

/// The household and the scenario, with what kind of result this is.
fn heading(ui: &mut Ui, output: &Output, what_if: bool) {
    Text::new(trf(
        "{household}: {scenario}",
        &[("household", &output.household.name), ("scenario", &output.scenario.name)],
    ))
    .role(TypeRole::Title)
    .show(ui);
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
    match (&output.method, &output.monte_carlo) {
        (Method::MonteCarlo, Some(mc)) => monte_carlo_notice(ui, mc),
        _ => {
            Notice::new(
                Tone::Info,
                tr("This is one path at the scenario's own assumptions: it shows no spread and no chance of any outcome."),
            )
            .show(ui);
        }
    }
}

/// What the simulated paths came to, as outcomes: it ranks nothing and recommends nothing (R17).
fn monte_carlo_notice(ui: &mut Ui, mc: &MonteCarloOut) {
    let mut text = trf(
        "{share} of {paths} simulated paths last to the end of the plan.",
        &[("share", &percent(mc.success_rate)), ("paths", &mc.paths.to_string())],
    );
    // With a spending rule, even no cut is a finding; without one, "0% cut" would only puzzle.
    if let Some(cut) = mc.cut_share.filter(|share| mc.spending_rule || *share > 0.0) {
        text.push(' ');
        text.push_str(&trf(
            "In {share} of those, the scenario's spending rule cut spending at least once.",
            &[("share", &percent(cut))],
        ));
    }
    Notice::new(Tone::Info, text).show(ui);
}

/// The value a pack field has: the draft's, else the result's.
fn current<'a>(name: &str, output: &'a Output, draft: &'a Map<String, Value>) -> Option<&'a Value> {
    draft.get(name).or_else(|| output.scenario_pack.get(name))
}

/// Whether a field's condition holds for the values the form has.
fn shown(field: &FieldOut, output: &Output, draft: &Map<String, Value>) -> bool {
    let Some(condition) = &field.shown_when else { return true };
    let value = current(&condition.field, output, draft);
    let number = |v: &Value| v.as_f64();
    match condition.op.as_str() {
        "eq" => value == Some(&condition.value),
        "ne" => value != Some(&condition.value),
        op => match (value.and_then(number), number(&condition.value)) {
            (Some(a), Some(b)) => match op {
                "lt" => a < b,
                "le" => a <= b,
                "gt" => a > b,
                "ge" => a >= b,
                _ => true,
            },
            _ => true,
        },
    }
}

/// The scenario's pack fields, one control each, generated from the pack's field set (docs/07 §11.3).
fn form(
    ui: &mut Ui,
    output: &Output,
    draft: &Map<String, Value>,
    inputs: &mut BTreeMap<String, Option<f64>>,
    edits: &mut Vec<(String, Value)>,
) {
    if output.scenario_fields.is_empty() {
        return;
    }
    Text::new(tr("Assumptions")).role(TypeRole::Heading).show(ui);
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for field in output.scenario_fields.iter().filter(|f| shown(f, output, draft)) {
            field_control(ui, field, current(&field.name, output, draft), inputs, edits);
        }
    });
}

fn field_control(
    ui: &mut Ui,
    field: &FieldOut,
    value: Option<&Value>,
    inputs: &mut BTreeMap<String, Option<f64>>,
    edits: &mut Vec<(String, Value)>,
) {
    let label = tr_text(&field.label);
    let number = value.and_then(Value::as_f64);
    match field.kind.as_str() {
        "rate" => {
            // A rate is kept as a share and shown as a percentage.
            let shown = inputs.entry(field.name.clone()).or_insert_with(|| number.map(|v| v * 100.0));
            let range = field.min.unwrap_or(0.0) * 100.0..=field.max.unwrap_or(1.0) * 100.0;
            let out = Field::new(label.clone()).show(ui, |ui, _| {
                NumberField::new(label.clone(), Bind::bound(&mut *shown)).range(range.clone()).unit("%").show(ui)
            });
            if let Some(Some(Some(v))) = out.inner.map(|o| o.edit.events.committed().copied()) {
                edits.push((field.name.clone(), json!(v / 100.0)));
            }
        }
        "money" | "integer" => {
            let shown = inputs.entry(field.name.clone()).or_insert(number);
            let whole = field.kind == "integer";
            let range = field.min.unwrap_or(f64::MIN)..=field.max.unwrap_or(f64::MAX);
            let out = Field::new(label.clone()).show(ui, |ui, _| {
                NumberField::new(label.clone(), Bind::bound(&mut *shown))
                    .range(range.clone())
                    .whole_only(whole)
                    .show(ui)
            });
            if let Some(Some(Some(v))) = out.inner.map(|o| o.edit.events.committed().copied()) {
                let value = if whole { json!(v.round() as i64) } else { json!(v) };
                edits.push((field.name.clone(), value));
            }
        }
        "bool" => {
            let mut on = value.and_then(Value::as_bool).unwrap_or(false);
            let out = Checkbox::new(Bind::bound(&mut on)).label(label).show(ui);
            if let Some(v) = out.events.committed() {
                edits.push((field.name.clone(), json!(*v)));
            }
        }
        _ => {
            // Choices, dates, text and groups have no control here yet: say so rather than hide them (rule 15).
            Text::new(trf("{field} can't be changed on this screen yet.", &[("field", &label)]))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
}

/// Why the last run failed, in words for the person, with each problem's path.
fn failure_notice(ui: &mut Ui, failure: &Failure) {
    if let Some((index, op)) = &failure.edit {
        Notice::new(Tone::Warn, what_if_refusal(*index, op, failure)).show(ui);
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

/// Writes money in the result's currency for the region in use.
fn money(output: &Output, amount: f64, style: Style) -> String {
    match Currency::from_code(&output.currency).ok().and_then(|c| Money::format(amount, c, &region(), style).ok()) {
        Some(text) => text,
        None => format!("{amount:.0} {}", output.currency),
    }
}

/// What a screen reader hears for one period, and what the year slider says: the deterministic path's figures, then
/// where the simulated paths are that year.
fn point_text(output: &Output, period: &PeriodOut, band: Option<&BandOut>) -> String {
    let ages: Vec<String> = period.ages.iter().map(u16::to_string).collect();
    let mut text = trf(
        "Tax year {year}, age {age}. One path at the scenario's assumptions: net worth {net_worth}, income {income}, spending {spending}, tax {tax}.",
        &[
            ("year", &period.label),
            ("age", &ages.join(", ")),
            ("net_worth", &money(output, period.net_worth, Style::NoMinor)),
            ("income", &money(output, period.income, Style::NoMinor)),
            ("spending", &money(output, period.expenses, Style::NoMinor)),
            ("tax", &money(output, period.taxes, Style::NoMinor)),
        ],
    );
    if period.shortfall > 0.0 {
        text.push(' ');
        text.push_str(&trf("Shortfall {amount}.", &[("amount", &money(output, period.shortfall, Style::NoMinor))]));
    }
    if let Some(band) = band {
        text.push(' ');
        text.push_str(&trf(
            "Simulated paths: net worth {p10} at the 10th percentile, {p50} at the median, {p90} at the 90th.",
            &[
                ("p10", &money(output, band.p10, Style::NoMinor)),
                ("p50", &money(output, band.p50, Style::NoMinor)),
                ("p90", &money(output, band.p90, Style::NoMinor)),
            ],
        ));
    }
    text
}

/// The chart's name: its visible heading, then what it shows in words, so a screen reader gets the picture's content
/// (rule 21).
fn chart_summary(heading: &str, output: &Output, first: &PeriodOut, last: &PeriodOut, bands: &[BandOut]) -> String {
    let summary = match bands.last() {
        Some(end) => trf(
            "Chart from tax year {first} to {last}: bands for the middle 80% and middle 50% of simulated paths, their median, and one path at the scenario's assumptions. In tax year {last}, the 10th percentile is {p10}, the median {p50} and the 90th percentile {p90}.",
            &[
                ("first", &first.label),
                ("last", &last.label),
                ("p10", &money(output, end.p10, Style::NoMinor)),
                ("p50", &money(output, end.p50, Style::NoMinor)),
                ("p90", &money(output, end.p90, Style::NoMinor)),
            ],
        ),
        None => trf(
            "Chart of one path at the scenario's assumptions, from tax year {first} to {last}: {start} at the start and {end} at the end.",
            &[
                ("first", &first.label),
                ("last", &last.label),
                ("start", &money(output, first.net_worth, Style::NoMinor)),
                ("end", &money(output, last.net_worth, Style::NoMinor)),
            ],
        ),
    };
    trf("{heading}: {summary}", &[("heading", heading), ("summary", &summary)])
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

/// The chart, the year slider, the summary, the figures and the disclaimer.
fn result(ui: &mut Ui, output: &Output, selected: &mut f64) {
    let labels: Vec<String> = output.periods.iter().map(|p| p.label.clone()).collect();
    let path: Vec<f64> = output.periods.iter().map(|p| p.net_worth).collect();
    let (Some(first), Some(last)) = (output.periods.first(), output.periods.last()) else {
        Text::new(tr("The projection has no tax years.")).show(ui);
        return;
    };
    let basis = if output.real { tr("in today's money") } else { tr("in the money of each year") };
    let heading = trf("Net worth, {basis}", &[("basis", basis)]);
    Text::new(heading.clone()).role(TypeRole::Heading).show(ui);

    let bands_out: &[BandOut] = output.monte_carlo.as_ref().map_or(&[], |mc| mc.bands.as_slice());
    // The outer band first: the middle 80% of paths, then the middle 50%.
    let bands: Vec<Band> = if bands_out.is_empty() {
        Vec::new()
    } else {
        vec![
            Band { low: bands_out.iter().map(|b| b.p10).collect(), high: bands_out.iter().map(|b| b.p90).collect() },
            Band { low: bands_out.iter().map(|b| b.p25).collect(), high: bands_out.iter().map(|b| b.p75).collect() },
        ]
    };
    let median: Vec<f64> = bands_out.iter().map(|b| b.p50).collect();

    let index = (selected.round().max(0.0) as usize).min(path.len().saturating_sub(1));
    let axis = |v: f64| money(output, v, Style::Compact);
    Picture::painter(
        chart_summary(&heading, output, first, last, bands_out),
        ThumbAspect::new(3, 1),
        |cx: &ContentPainterCx<'_>, rect| {
            // The shell body draws on the window's background, so the lines are picked to hold 3:1 there.
            let style = ChartStyle::from_tokens(cx.style_cx().tokens);
            let colours = FanColours::from_tokens(cx.style_cx().tokens);
            let mut fan = Fan::new(&labels).line(&path);
            if !bands.is_empty() {
                fan = fan.bands(&bands).median(&median);
            }
            fan.paint(&cx.painter, rect, &style, &colours, &axis, Some(index));
        },
    )
    .extent(PictureSize::Fill)
    .show(ui);
    // What each mark is, in words, so colour is not the only signal (rule 21).
    let key = if bands.is_empty() {
        tr("The line is the one path at the scenario's own assumptions.")
    } else {
        tr(
            "Shaded bands: the outer band holds the middle 80% of simulated paths, the inner band the middle 50%. Solid line: their median. Dashed line: one path at the scenario's own assumptions.",
        )
    };
    Text::new(key).shade(Shade::Muted).show(ui);

    let current = output.periods.get(index).map(|p| point_text(output, p, bands_out.get(index))).unwrap_or_default();
    let top = path.len().saturating_sub(1) as f64;
    Field::new(tr("Tax year")).show(ui, |ui, _| {
        Slider::new(Bind::bound(selected), 0.0..=top).step(1.0).value_text(current.clone()).show(ui);
    });
    Text::new(current).show(ui);

    match &output.summary.first_shortfall {
        Some(year) => Text::new(trf(
            "On the path at the scenario's assumptions, spending can't be paid in full from tax year {year}.",
            &[("year", &year.label)],
        )),
        None => Text::new(tr("On the path at the scenario's assumptions, spending is paid in full in every tax year.")),
    }
    .show(ui);
    Text::new(trf(
        "Tax over the whole plan on that path: {amount}.",
        &[("amount", &money(output, output.summary.total_tax, Style::NoMinor))],
    ))
    .show(ui);

    for warning in &output.warnings {
        let year = warning.tax_year.as_ref().map(|y| y.label.as_str()).unwrap_or_default();
        let text = match warning.code.as_str() {
            "depleted" => trf("On that path, the savings run out in tax year {year}.", &[("year", year)]),
            code if year.is_empty() => trf("Warning: {code}", &[("code", code)]),
            code => trf("Warning: {code}, tax year {year}", &[("code", code), ("year", year)]),
        };
        Notice::new(Tone::Warn, text).show(ui);
    }

    // The figures the result rests on, with their tax years and sources (R18).
    Text::new(tr("Figures used")).role(TypeRole::Heading).show(ui);
    for year in &output.figures.years {
        let sources: Vec<String> = year.sources.iter().map(|s| format!("{}, {}", s.document, s.section)).collect();
        Text::new(trf(
            "Tax year {year}, revision {revision}: {sources}",
            &[("year", &year.label), ("revision", &year.revision.to_string()), ("sources", &sources.join("; "))],
        ))
        .show(ui);
    }
    if let Some(later) = &output.figures.later_years {
        Text::new(later_years_text(later.rule, &later.last.label)).show(ui);
    }
    if output.figures.edited {
        Text::new(tr("Some of these figures were changed by you.")).show(ui);
    }
    Text::new(disclaimer_text(&output.disclaimer)).shade(Shade::Muted).show(ui);
}
