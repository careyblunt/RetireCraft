//! The shell's view model (docs/07 §11.7 C1, C3, C4, C8): the one open household, the current scenario and view, the
//! what-if mode, the warnings store, and the toasts and announcements the view is to give. Plain Rust: no egui. The view
//! turns what the user does into an [`Intent`], and [`ShellModel::apply`] carries it out, through the operations for
//! anything that changes the household (rule 14).

use super::results::{Balances, FiguresList, Replayed, Saved, ScenarioRow, Scenarios, read};
use super::screens::View;
use super::warnings::{Group, ShellWarning, WarningStore};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::projection::ProjectionScreen;
use retirecraft_ops::project::Method;
use retirecraft_ops::{OpError, Session, edit, figures, history, sample, scenarios};
use serde_json::{Value, json};

/// Where a household to open comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The built-in sample, held in memory and never saved.
    Sample,
    /// One of the built-in samples, by its id in the registry (screenshot mode, §11.6): held in memory like the
    /// sample, and never saved.
    Registry(String),
    /// A household of the data folder, by id.
    Stored(String),
}

/// The answer to "save the changes first?" when another household is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenAnswer {
    /// Save the open household, then open the other.
    Save,
    /// Open the other, and lose the changes.
    DontSave,
    /// Keep the open household open.
    Cancel,
}

/// Something the user asked of the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// Show a view.
    Show(View),
    /// Open a household, closing the one open.
    Open(Source),
    /// Answer the unsaved-changes question of an open.
    AnswerOpen(OpenAnswer),
    /// Make a scenario of the open household the current one.
    SelectScenario(String),
    /// Save the open household.
    Save,
    /// Undo the latest change.
    Undo,
    /// Redo the change last undone.
    Redo,
    /// Turn the what-if mode on or off.
    SetWhatIf(bool),
    /// Show or hide the warnings panel.
    SetPanel(bool),
    /// Stop the run going now.
    CancelRun,
}

/// What kind of toast a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    /// Feedback on an action just taken: it may time out.
    Done,
    /// A refusal or a failure: it stays until dismissed.
    Error,
    /// "N new warnings": its action opens the warnings panel.
    Warnings,
}

/// A toast the view is to post.
#[derive(Clone, Debug, PartialEq)]
pub struct ToastMsg {
    /// What it says.
    pub text: String,
    /// What kind it is.
    pub kind: ToastKind,
}

/// The unsaved-changes question, while it waits for an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingOpen {
    /// What was asked to be opened.
    pub source: Source,
    /// The name of the household with the unsaved changes.
    pub name: String,
}

/// The household open now.
#[derive(Clone, Debug)]
struct Open {
    id: String,
    /// Its name once a result has given it; the id until then.
    name: String,
    sample: bool,
    scenarios: Vec<ScenarioRow>,
    figures: Option<FiguresList>,
    /// The newest month a balance is recorded for.
    balances: Option<String>,
}

/// The run whose results the screens show, and the projection screen that holds them.
struct Cached {
    household: String,
    scenario: String,
    generation: u64,
    screen: ProjectionScreen,
    /// The screen's run count when its warnings were last read.
    seen: u64,
}

/// What the status bar shows (docs/07 §11.1), in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The household and where it is kept; `None` with no household open.
    pub household: Option<String>,
    /// How recent the balances are.
    pub balances: Option<String>,
    /// The figures in force: pack, tax year and revision.
    pub figures: Option<String>,
    /// The last run's mode.
    pub run_mode: Option<String>,
    /// The run going now: paths done and paths in all.
    pub progress: Option<(u32, u32)>,
    /// The update notice, or the hint that the app also works from the command line and over MCP.
    pub hint: String,
}

/// The shell's state.
pub struct ShellModel {
    /// Makes the session a newly opened household lives in.
    new_session: Box<dyn Fn() -> Session>,
    session: Session,
    open: Option<Open>,
    scenario: Option<String>,
    view: View,
    what_if: bool,
    panel: bool,
    /// Moves on with every change that makes cached results stale: a scenario switch, an edit, an undo or redo.
    generation: u64,
    warnings: WarningStore,
    toasts: Vec<ToastMsg>,
    announcements: Vec<String>,
    pending: Option<PendingOpen>,
    cached: Option<Cached>,
}

/// The key the warnings of a household's scenario's projection are kept under.
fn run_key(household: &str, scenario: &str) -> String {
    format!("{}/{household}/{scenario}", retirecraft_ops::project::NAME)
}

/// An operation's refusal or failure in words: the translated text with the stable code (C2).
fn error_text(error: &OpError) -> String {
    trf("{message} ({code})", &[("message", &tr_text(&error.to_string())), ("code", error.code())])
}

impl ShellModel {
    /// A shell with no household open, whose households each open in a session `new_session` makes.
    pub fn new(new_session: impl Fn() -> Session + 'static) -> Self {
        let session = new_session();
        ShellModel {
            new_session: Box::new(new_session),
            session,
            open: None,
            scenario: None,
            view: View::Start,
            what_if: false,
            panel: false,
            generation: 0,
            warnings: WarningStore::default(),
            toasts: Vec::new(),
            announcements: Vec::new(),
            pending: None,
            cached: None,
        }
    }

    /// The session the open household lives in: a screen calls the operations in it.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The open household's id.
    pub fn household(&self) -> Option<&str> {
        self.open.as_ref().map(|open| open.id.as_str())
    }

    /// The open household's name, or its id until a result has given its name.
    pub fn household_name(&self) -> Option<&str> {
        self.open.as_ref().map(|open| open.name.as_str())
    }

    /// Whether the open household is a sample.
    pub fn is_sample(&self) -> bool {
        self.open.as_ref().is_some_and(|open| open.sample)
    }

    /// The open household's scenarios.
    pub fn scenarios(&self) -> &[ScenarioRow] {
        self.open.as_ref().map_or(&[], |open| open.scenarios.as_slice())
    }

    /// The current scenario's id.
    pub fn scenario(&self) -> Option<&str> {
        self.scenario.as_deref()
    }

    /// The view shown.
    pub fn view(&self) -> View {
        self.view
    }

    /// Whether the what-if mode is on.
    pub fn what_if(&self) -> bool {
        self.what_if
    }

    /// Whether the warnings panel is open.
    pub fn panel(&self) -> bool {
        self.panel
    }

    /// The warnings of every run.
    pub fn warnings(&self) -> &WarningStore {
        &self.warnings
    }

    /// The key of the current scenario's runs; `None` with no household or scenario.
    fn current_run(&self) -> Option<String> {
        Some(run_key(self.household()?, self.scenario.as_deref()?))
    }

    /// The warnings and Issues of the current scenario's latest run, under their headings; `None` when it has not run
    /// yet, so nothing can be said about its warnings.
    pub fn current_warnings(&self) -> Option<Vec<(Group, Vec<&ShellWarning>)>> {
        self.warnings.groups_of(&self.current_run()?)
    }

    /// How many warnings and Issues the current scenario's latest run has; `None` when it has not run yet.
    pub fn warning_count(&self) -> Option<usize> {
        self.warnings.count_of(&self.current_run()?)
    }

    /// The unsaved-changes question waiting for an answer.
    pub fn pending(&self) -> Option<&PendingOpen> {
        self.pending.as_ref()
    }

    // The shell's only reads of the session itself, not through an operation: no operation reports these yet (#149;
    // the name, #148). Keep every such read here.

    /// Whether the open household has changes that are not saved, its figures' included. A sample is never saved, so
    /// it never has. The session holds only the open household, so its changes are the household's.
    pub fn unsaved(&self) -> bool {
        self.open.is_some() && self.session.is_dirty()
    }

    /// Whether there is a change to undo, and one to redo.
    pub fn can_undo_redo(&self) -> (bool, bool) {
        self.session.can_undo_redo()
    }

    /// The name of household `id`, as the session holds it.
    fn stored_name(&self, id: &str) -> Option<String> {
        self.session.household(id).ok().map(|household| household.name)
    }

    /// The household, scenario and generation the cached results are for; `None` when nothing is cached.
    pub fn cached_key(&self) -> Option<(&str, &str, u64)> {
        self.cached.as_ref().map(|c| (c.household.as_str(), c.scenario.as_str(), c.generation))
    }

    /// The generation results are cached for now: it moves on whenever cached results become stale.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The toasts to post, taken.
    pub fn take_toasts(&mut self) -> Vec<ToastMsg> {
        std::mem::take(&mut self.toasts)
    }

    /// The announcements to make, taken.
    pub fn take_announcements(&mut self) -> Vec<String> {
        std::mem::take(&mut self.announcements)
    }

    /// The projection screen of the current scenario, made when it is first asked for after a change made the cached
    /// one stale (C4: screens re-request lazily, when next shown). `None` with no household or scenario.
    pub fn projection(&mut self) -> Option<&mut ProjectionScreen> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let fresh = self
            .cached
            .as_ref()
            .is_some_and(|c| c.household == household && c.scenario == scenario && c.generation == self.generation);
        if !fresh {
            // A screen that is still running for an old key is cancelled: its result would be for what is no longer shown.
            if let Some(old) = &mut self.cached {
                old.screen.cancel();
            }
            let screen = ProjectionScreen::new(self.session.clone(), household.clone(), scenario.clone());
            self.cached = Some(Cached { household, scenario, generation: self.generation, screen, seen: 0 });
        }
        self.cached.as_mut().map(|c| &mut c.screen)
    }

    /// Takes what the projection screen has finished since the last call: its warnings into the store, a "N new
    /// warnings" toast when some are new, and the household's name. Call once a frame, and after waiting on a run.
    pub fn poll(&mut self) {
        let Some(cached) = &mut self.cached else { return };
        if cached.screen.running() || cached.screen.runs() == cached.seen {
            return;
        }
        // A cancelled run finished nothing: it is not announced as finished.
        let first = cached.seen == 0 && !cached.screen.cancelled();
        cached.seen = cached.screen.runs();
        let mut found: Vec<ShellWarning> = Vec::new();
        if let Some(failure) = cached.screen.failure() {
            for ((path, message), code) in failure.issues.iter().zip(&failure.issue_codes) {
                found.push(ShellWarning::issue(code, path, message));
            }
            if failure.issues.is_empty() {
                found.push(ShellWarning::issue(&failure.code, "", &tr_text(&failure.message)));
            }
        } else if let Some(output) = cached.screen.output() {
            found.extend(output.warnings.iter().map(ShellWarning::of_run));
        }
        let name = cached.screen.output().map(|output| output.household.name.clone());
        let key = run_key(&cached.household, &cached.scenario);
        let scenario = cached.scenario.clone();
        if let (Some(open), Some(name)) = (&mut self.open, name) {
            open.name = name;
        }
        let new = self.warnings.put(&key, found);
        if first {
            let scenario = self.scenario_name(&scenario);
            self.announcements.push(trf("The projection of {scenario} has finished.", &[("scenario", &scenario)]));
        }
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// The status bar's content.
    pub fn status(&self) -> Status {
        let hint = tr("RetireCraft also works from the command line, as retirecraft-cli, and over MCP.").to_owned();
        let Some(open) = &self.open else { return Status { hint, ..Status::default() } };
        let place = if open.sample {
            tr("a sample, held in memory and never saved")
        } else if self.unsaved() {
            tr("in the data folder, with unsaved changes")
        } else {
            tr("saved in the data folder")
        };
        let household = trf("{household}, {place}", &[("household", &open.name), ("place", place)]);
        let balances = Some(match &open.balances {
            Some(month) => trf("Balances recorded up to {month}", &[("month", month)]),
            None => tr("No balances recorded").to_owned(),
        });
        let output = self.cached.as_ref().and_then(|c| c.screen.output());
        // The figures in force: the first tax year the last run used, else the pack's newest built-in year.
        let figures = open.figures.as_ref().and_then(|list| {
            let (label, revision) = match output.and_then(|o| o.figures.years.first()) {
                Some(year) => (year.label.clone(), year.revision),
                None => list.years.last().map(|year| (year.label.clone(), year.revision))?,
            };
            Some(trf(
                "Figures: {pack}, tax year {year}, revision {revision}",
                &[("pack", &list.pack), ("year", &label), ("revision", &revision.to_string())],
            ))
        });
        let run_mode = output.map(|o| {
            let basis = if o.real { tr("in today's money") } else { tr("in the money of each year") };
            match (&o.method, &o.monte_carlo) {
                (Method::MonteCarlo, Some(mc)) => trf(
                    "Last run: Monte Carlo, {paths} paths, {basis}",
                    &[("paths", &mc.paths.to_string()), ("basis", basis)],
                ),
                _ => trf("Last run: one path, {basis}", &[("basis", basis)]),
            }
        });
        let progress = self.cached.as_ref().and_then(|c| c.screen.progress());
        Status { household: Some(household), balances, figures, run_mode, progress, hint }
    }

    /// The name of scenario `id`, or the id when the list does not have it.
    fn scenario_name(&self, id: &str) -> String {
        self.scenarios().iter().find(|s| s.id == id).map_or_else(|| id.to_owned(), |s| s.name.clone())
    }

    fn toast(&mut self, text: String, kind: ToastKind) {
        self.toasts.push(ToastMsg { text, kind });
    }

    fn error(&mut self, error: &OpError) {
        self.toast(error_text(error), ToastKind::Error);
    }

    /// Runs a command, an operation that changes the open household, in its session, as a screen's edit does (C2,
    /// rule 14). It enters the ops journal, so Undo and Redo reach it. Cached results become stale and the scenario list
    /// is read again; a refusal becomes an error toast and is returned.
    ///
    /// # Errors
    /// The operation's own refusal or failure.
    pub fn command(&mut self, op: &str, args: Value) -> Result<Value, OpError> {
        let result = retirecraft_ops::call(&self.session, op, args);
        match &result {
            Ok(_) => self.changed(),
            Err(error) => self.error(error),
        }
        result
    }

    /// The household changed: cached results are stale and the scenario list is read again.
    fn changed(&mut self) {
        self.generation += 1;
        self.refresh();
    }

    /// Reads the open household's scenarios, figures and balances again, keeping the current scenario when it still
    /// exists.
    fn refresh(&mut self) {
        let Some(id) = self.household().map(str::to_owned) else { return };
        let household = json!({ "household": id });
        let listed = retirecraft_ops::call(&self.session, scenarios::LIST_SCENARIOS, household.clone())
            .and_then(read::<Scenarios>);
        let figures = retirecraft_ops::call(&self.session, figures::LIST_FIGURES, household.clone())
            .and_then(read::<FiguresList>)
            .ok();
        let balances = retirecraft_ops::call(&self.session, edit::LIST_BALANCES, household)
            .and_then(read::<Balances>)
            .ok()
            .and_then(|b| b.balances.iter().map(|row| row.as_of).max())
            .map(|month| month.iso());
        let name = self.stored_name(&id);
        match listed {
            Ok(list) => {
                if let Some(open) = &mut self.open {
                    if let Some(name) = name {
                        open.name = name;
                    }
                    open.scenarios = list.scenarios;
                    open.figures = figures;
                    open.balances = balances;
                }
                let current = self.scenario.clone();
                if !current.is_some_and(|id| self.scenarios().iter().any(|s| s.id == id)) {
                    self.scenario = self.scenarios().first().map(|s| s.id.clone());
                }
            }
            Err(error) => self.error(&error),
        }
    }

    /// Carries out what the user asked.
    pub fn apply(&mut self, intent: Intent) {
        match intent {
            Intent::Show(view) => {
                // With no household open only Start shows: the other views show a household.
                if self.open.is_some() || view == View::Start {
                    self.view = view;
                }
            }
            Intent::Open(source) => self.ask_open(source),
            Intent::AnswerOpen(answer) => self.answer_open(answer),
            Intent::SelectScenario(id) => self.select_scenario(&id),
            Intent::Save => self.save(),
            Intent::Undo => self.replay(history::UNDO),
            Intent::Redo => self.replay(history::REDO),
            Intent::SetWhatIf(on) => {
                if on != self.what_if {
                    self.what_if = on;
                    self.announcements.push(if on {
                        tr("What-if mode is on. It is not available yet: edits still change the scenario.").to_owned()
                    } else {
                        tr("What-if mode is off.").to_owned()
                    });
                }
            }
            Intent::SetPanel(open) => self.panel = open,
            Intent::CancelRun => {
                if let Some(cached) = &mut self.cached
                    && cached.screen.running()
                {
                    cached.screen.cancel();
                    let text = if cached.screen.output().is_some() {
                        tr("The run was cancelled. The last result stays shown.")
                    } else {
                        tr("The run was cancelled, so there is no result to show.")
                    };
                    self.toast(text.to_owned(), ToastKind::Done);
                }
            }
        }
    }

    /// Opens `source`, or first asks about the open household's unsaved changes.
    fn ask_open(&mut self, source: Source) {
        if self.unsaved() {
            let name = self.household_name().unwrap_or_default().to_owned();
            self.pending = Some(PendingOpen { source, name });
        } else {
            self.open_now(source);
        }
    }

    fn answer_open(&mut self, answer: OpenAnswer) {
        let Some(pending) = self.pending.take() else { return };
        match answer {
            OpenAnswer::Cancel => {}
            OpenAnswer::DontSave => self.open_now(pending.source),
            OpenAnswer::Save => {
                self.save();
                // A save that left changes unsaved keeps the household open, with the question's error toast said.
                if self.unsaved() {
                    return;
                }
                self.open_now(pending.source);
            }
        }
    }

    /// Closes the open household and opens `source` in a new session, so nothing of the closed one stays: not its
    /// unsaved changes, nor its undo journal.
    fn open_now(&mut self, source: Source) {
        let session = (self.new_session)();
        let (id, sample) = match &source {
            Source::Sample => {
                let held = sample::household().and_then(|household| session.hold(household));
                if let Err(error) = held {
                    self.error(&error);
                    return;
                }
                (sample::ID.to_owned(), true)
            }
            Source::Registry(sample_id) => {
                let held = sample::household_of(sample_id).and_then(|household| session.hold(household));
                if let Err(error) = held {
                    self.error(&error);
                    return;
                }
                (sample_id.clone(), true)
            }
            Source::Stored(id) => (id.clone(), false),
        };
        // The household must read before the open one is closed.
        let listed = retirecraft_ops::call(&session, scenarios::LIST_SCENARIOS, json!({ "household": id }))
            .and_then(read::<Scenarios>);
        let list = match listed {
            Ok(list) => list,
            Err(error) => {
                self.error(&error);
                return;
            }
        };
        if let Some(old) = &mut self.cached {
            old.screen.cancel();
        }
        self.session = session;
        self.cached = None;
        self.warnings.clear();
        self.panel = false;
        self.what_if = false;
        self.generation += 1;
        self.scenario = list.scenarios.first().map(|s| s.id.clone());
        self.open =
            Some(Open { id: id.clone(), name: id, sample, scenarios: list.scenarios, figures: None, balances: None });
        self.refresh();
        if self.view == View::Start {
            self.view = View::Overview;
        }
        let name = self.household_name().unwrap_or_default().to_owned();
        self.announcements.push(trf("Opened {household}.", &[("household", &name)]));
    }

    fn select_scenario(&mut self, id: &str) {
        if self.scenario.as_deref() == Some(id) || !self.scenarios().iter().any(|s| s.id == id) {
            return;
        }
        self.scenario = Some(id.to_owned());
        // Every screen's cached results are for the other scenario (C4).
        self.generation += 1;
        let name = self.scenario_name(id);
        self.announcements.push(trf("Scenario switched to {scenario}.", &[("scenario", &name)]));
    }

    fn save(&mut self) {
        let Some(id) = self.household().map(str::to_owned) else { return };
        let saved =
            retirecraft_ops::call(&self.session, history::SAVE, json!({ "household": id })).and_then(read::<Saved>);
        match saved {
            Ok(saved) => {
                for warning in &saved.warnings {
                    // A partial save: the failed data goes into the error toast (C4).
                    let data = warning.data.as_ref().map(Value::to_string).unwrap_or_default();
                    let text = trf(
                        "{message} ({code}) {data}",
                        &[("message", &tr_text(&warning.message)), ("code", &warning.code), ("data", &data)],
                    );
                    self.toast(text, ToastKind::Error);
                }
                if saved.warnings.is_empty() {
                    let text = if saved.saved.iter().any(|row| row.household == id && row.written) {
                        tr("Saved.")
                    } else {
                        tr("Nothing to save: the file already holds these changes.")
                    };
                    self.toast(text.to_owned(), ToastKind::Done);
                }
            }
            Err(error) => self.error(&error),
        }
    }

    /// Undoes or redoes through the ops journal (C4).
    fn replay(&mut self, op: &str) {
        let replayed = retirecraft_ops::call(&self.session, op, Value::Null).and_then(read::<Replayed>);
        match replayed {
            Ok(replayed) => {
                let text = if op == history::UNDO {
                    trf("Undone: {operation}", &[("operation", &replayed.operation)])
                } else {
                    trf("Redone: {operation}", &[("operation", &replayed.operation)])
                };
                self.toast(text, ToastKind::Done);
                self.changed();
            }
            Err(error) => self.error(&error),
        }
    }
}
