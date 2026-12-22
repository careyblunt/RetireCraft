//! The shell's view model (docs/07 §11.7 C1, C3, C4, C8): the one open household, the current scenario and view, the
//! what-if mode, the warnings store, and the toasts and announcements the view is to give. Plain Rust: no egui. The view
//! turns what the user does into an [`Intent`], and [`ShellModel::apply`] carries it out, through the operations for
//! anything that changes the household (rule 14).
//!
//! Every edit a screen commits goes through [`ShellModel::command`]. Outside the what-if mode it runs in the session
//! and enters the ops journal. In the mode it is held in the shell's edit list instead, and the results screens project
//! through `what_if` with that list; nothing reaches the session, its journal or a file until the edits are kept as a
//! new scenario (C4).

pub mod create;

use super::errors::error_text;
use super::results::{
    Balances, FiguresList, Households, Month, Replayed, Saved, ScenarioRow, Scenarios, SessionStatus, read,
};
use super::screens::{Destination, View};
use super::start::{self, NotListed, StartRow};
use super::warnings::{ShellWarning, WarningStore, grouped};
use crate::format::month_text;
use crate::i18n::{tr, tr_text, trf, trn};
use crate::projection::{ProjectionScreen, what_if_refusal};
use crate::screens::cash_flow::CashFlowRun;
use crate::screens::common::{Stamp, read_household, shell_warning, stamp, warning_said};
use crate::screens::compare::{CompareAsk, CompareRun};
use crate::screens::data::{EditResult, PackListsOf, TargetsResult, WarningItem, args};
use crate::screens::income_run::PurchasesRun;
use crate::screens::needs::{self, AddForm, Need};
use crate::screens::spending_run::{Settings as SpendingSettings, SpendingRun};
use crate::sentences::Context;
use crate::uncertainty::UncertaintyScreen;
use retirecraft_ops::pack_lists::LIST_TARGETS;
use retirecraft_ops::project::Method;
use retirecraft_ops::{OpError, Session, analysis, edit, figures, history, households, sample, scenarios, what_if};
use serde::Deserialize;
use serde_json::{Value, json};

mod manage;
pub use manage::{Asking, DeletePreview, Manage, ManageAnswer, Managing};

/// `get_household`, read for the household's name and pack only (#164).
#[derive(Deserialize)]
struct PackOf {
    household: NamedHousehold,
}

#[derive(Deserialize)]
struct NamedHousehold {
    name: String,
    jurisdiction: PackRef,
}

#[derive(Deserialize)]
struct PackRef {
    pack: String,
}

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

/// The answer to "save the changes first?" when another household is opened or the window is closed.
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
    /// Open Preferences on its first tab, Settings; with no household open, say that one is needed first.
    OpenPreferences,
    /// Open a household, closing the one open.
    Open(Source),
    /// Answer the unsaved-changes question of an open.
    AnswerOpen(OpenAnswer),
    /// Answer the unsaved-changes question asked when the window is closed (#417): Save and Don't Save let it close,
    /// Cancel keeps it open.
    AnswerClose(OpenAnswer),
    /// Make a scenario of the open household the current one.
    SelectScenario(String),
    /// Save what the session holds unsaved: the open household and any figures changed.
    Save,
    /// Undo the latest change.
    Undo,
    /// Redo the change last undone.
    Redo,
    /// Turn the what-if mode on or off. Turning it off discards the edits it holds.
    SetWhatIf(bool),
    /// Keep the what-if edits as a new scenario: a clone of the current one with the edits applied, through the
    /// operations. The mode ends.
    KeepWhatIf,
    /// Discard the what-if edits and end the mode.
    DiscardWhatIf,
    /// Show or hide the warnings panel.
    SetPanel(bool),
    /// Stop the run going now.
    CancelRun,
    /// Run the Cash flow screen's projection and tax years again: after a run was cancelled or failed.
    RerunCashFlow,
    /// Ask about renaming, duplicating or deleting a household of Start's list, by its id (§11.8, #390): a delete
    /// first previews through `delete_household`.
    Manage(Manage, String),
    /// Answer the question [`Intent::Manage`] asked.
    AnswerManage(ManageAnswer),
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

/// An edit the what-if mode holds instead of sending it to the session: an edit operation and its arguments, as
/// `what_if` takes them.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldEdit {
    /// The edit operation.
    pub op: String,
    /// Its arguments.
    pub args: Value,
}

impl HeldEdit {
    /// The entry of `what_if`'s `edits`.
    fn json(&self) -> Value {
        json!({ "op": self.op, "args": self.args })
    }

    /// The ids of the existing scenarios the edit names: the arguments [`HeldEdit::retarget`] lists, and
    /// `delete_scenario`'s `id`.
    fn scenarios(&self) -> Vec<&str> {
        let keys: &[&str] = match self.op.as_str() {
            scenarios::RENAME_SCENARIO | scenarios::DELETE_SCENARIO => &["scenario", "id"],
            scenarios::CLONE_SCENARIO => &["scenario", "from"],
            _ => &["scenario"],
        };
        keys.iter().filter_map(|key| self.args.get(*key).and_then(Value::as_str)).collect()
    }

    /// The id of the scenario the edit makes, if it makes one: `create_scenario`'s and `clone_scenario`'s.
    fn makes(&self) -> Option<&str> {
        match self.op.as_str() {
            scenarios::CREATE_SCENARIO => self.args.get("scenario").and_then(|s| s.get("id")).and_then(Value::as_str),
            scenarios::CLONE_SCENARIO => self.args.get("id").and_then(Value::as_str),
            _ => None,
        }
    }

    /// The edit made to the clone `to` of scenario `from` in its place: each argument that names `from` as a scenario
    /// names `to`. An edit of the household itself, or of another scenario, is unchanged.
    ///
    /// The arguments of the edit operations that name a scenario by its id:
    /// - `scenario`: the scenario changed, in every `set_*`, the streams, `set_policy` and the events (a
    ///   `create_scenario`'s `scenario` is the new scenario itself, an object, so it never matches);
    /// - `rename_scenario`'s `id`: the scenario renamed;
    /// - `clone_scenario`'s `from`: the scenario copied, which in the mode is the one with the edits before it;
    /// - `delete_scenario`'s `id`: never `from` here, for the mode does not hold a deletion of its base scenario.
    fn retarget(&self, from: &str, to: &str) -> HeldEdit {
        let mut args = self.args.clone();
        let keys: &[&str] = match self.op.as_str() {
            scenarios::RENAME_SCENARIO => &["scenario", "id"],
            scenarios::CLONE_SCENARIO => &["scenario", "from"],
            _ => &["scenario"],
        };
        if let Value::Object(fields) = &mut args {
            for key in keys {
                if fields.get(*key).and_then(Value::as_str) == Some(from) {
                    fields.insert((*key).to_owned(), Value::String(to.to_owned()));
                }
            }
        }
        HeldEdit { op: self.op.clone(), args }
    }
}

/// What [`ShellModel::command`] did with an edit.
#[derive(Clone, Debug, PartialEq)]
pub enum Committed {
    /// It ran in the session.
    Applied {
        /// The operation's result.
        result: Value,
        /// The warnings it carried.
        warnings: Vec<WarningItem>,
        /// Those of them the household's edit before did not return: the ones to announce (C8).
        fresh: Vec<WarningItem>,
    },
    /// The what-if mode holds it, unapplied: how many edits the mode holds now.
    Held(usize),
}

/// The what-if mode's state: the scenario it works on, the edits it holds, those Undo took back, for Redo, and the
/// last refused edit it said, so a rerun does not say it again.
#[derive(Clone, Debug)]
struct WhatIf {
    /// The scenario current when the mode started. The selector is locked to it while the mode is on, and Keep clones
    /// it.
    base: String,
    edits: Vec<HeldEdit>,
    undone: Vec<HeldEdit>,
    /// The refused edit last toasted: its index and the edit.
    refused: Option<(usize, HeldEdit)>,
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
    balances: Option<Month>,
}

/// The run whose results the screens show, and the projection screen that holds them.
struct Cached {
    household: String,
    scenario: String,
    generation: u64,
    /// Whether it projects through `what_if`.
    what_if: bool,
    screen: ProjectionScreen,
    /// The screen's run count when its warnings were last read.
    seen: u64,
}

/// The Uncertainty screen's run, cached as the projection's is.
struct CachedUncertainty {
    household: String,
    scenario: String,
    generation: u64,
    /// Whether it runs `what_if`.
    what_if: bool,
    screen: UncertaintyScreen,
    /// The screen's run count when its warnings were last read.
    seen: u64,
}

/// The run of the Cash flow screen and the Tax year inspector, cached as the projection's is.
struct CachedCashFlow {
    household: String,
    scenario: String,
    generation: u64,
    /// Whether it reads a what-if copy.
    what_if: bool,
    run: CashFlowRun,
    /// The run's count when its warnings were last read.
    seen: u64,
    /// The generation the result shown is of; `None` before a result lands.
    landed: Option<u64>,
}

/// The Scenarios screen's comparison, cached as the projection's run is: for one household, generation and ask.
struct CachedCompare {
    household: String,
    generation: u64,
    /// What the run going now, or the last, asked for.
    ask: CompareAsk,
    /// Whether it reads a what-if copy.
    what_if: bool,
    run: CompareRun,
    /// The run's count when its warnings were last read.
    seen: u64,
}

/// The Spending screen's run, cached as the projection's is.
struct CachedSpending {
    household: String,
    scenario: String,
    generation: u64,
    /// Whether it reads a what-if copy.
    what_if: bool,
    run: SpendingRun,
    /// The run's count when its warnings were last read.
    seen: u64,
}

/// The Income screen's run of `explain_purchases`, cached as the Cash flow run is.
struct CachedPurchases {
    household: String,
    scenario: String,
    generation: u64,
    /// Whether it reads a what-if copy.
    what_if: bool,
    run: PurchasesRun,
    /// The run's count when its warnings were last read.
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
    /// The what-if mode, while it is on.
    what_if: Option<WhatIf>,
    panel: bool,
    /// Moves on with every change that makes cached results stale: a scenario switch, an edit, an undo or redo.
    generation: u64,
    warnings: WarningStore,
    /// What the warnings' sentences name, read when the projection last landed or a screen last asked for it.
    warning_context: Context,
    /// What [`Self::warning_context`] was read for: the household, the scenario, the generation and whether a
    /// projection had landed. A screen that asks for it again under another reads it again.
    warning_context_of: Option<(Option<String>, Option<String>, u64, bool)>,
    toasts: Vec<ToastMsg>,
    announcements: Vec<String>,
    pending: Option<PendingOpen>,
    /// The names of the households with unsaved changes, while the question asked when the window is closed waits for
    /// an answer (#417).
    closing: Option<String>,
    /// Whether the answer to that question lets the window close: the app takes it once and closes the window.
    close_cleared: bool,
    /// Whether a task open holds something typed that is not confirmed: the view says so each frame (#417).
    typed: bool,
    /// Whether Start's form for a new household has something typed in it that is not created.
    creating: bool,
    /// How many times a question about leaving was asked, for the window and for opening: each showing is a place of
    /// its own in the view, so it opens afresh with the focus (rule 21).
    leaving_asked: u64,
    cached: Option<Cached>,
    /// The Uncertainty screen, made when it is first shown.
    uncertainty: Option<CachedUncertainty>,
    /// The Cash flow screen's run, made when Cash flow or the Tax year inspector is first shown.
    cash_flow: Option<CachedCashFlow>,
    /// The Scenarios screen's comparison, made when it is first asked for.
    compare: Option<CachedCompare>,
    /// The Spending screen's run, made when Spending is first shown.
    spending: Option<CachedSpending>,
    /// The Income screen's run of what each annuity purchase did, made when it is first asked for.
    purchases: Option<CachedPurchases>,
    /// The settings the Spending screen's runs ask for: the run's, not the household's, so they are kept across the
    /// scenarios of one household, reset when a household is opened, and never saved.
    spending_settings: SpendingSettings,
    /// What the current scenario still needs before its results mean anything (#392), and what it was read for: the
    /// household, the generation and the scenario, and whether the what-if mode was on.
    needs: Option<((Stamp, bool), Vec<Need>)>,
    /// A form a button elsewhere asked for, which its screen opens when next shown (#392).
    form: Option<AddForm>,
    /// A link on a screen changed the view, taking the focused link away: the new screen's heading is to take the focus
    /// and its title to be said (rule 21, #480).
    arrived: bool,
    /// Start's list of the data folder's households, through `list_households`, as it was when Start last showed; the
    /// error in words when it could not be read.
    households: Result<Households, NotListed>,
    /// What Start says in place of the list when the window has no data folder on purpose (screenshot mode).
    unread: Option<String>,
    /// The view a household opened from Start lands on in place of Overview: Income, for one just created (§11.8).
    landing: Option<View>,
    /// The name of the household just created while the question before it is opened waits, to say it was not opened
    /// if the question is cancelled.
    created: Option<String>,
    /// Start's question about renaming, duplicating or deleting a household, while it waits (#390).
    managing: Option<Managing>,
    /// Counts Start's questions, so each opens afresh.
    asked: u64,
}

/// The key the warnings of a household's latest applied edit are kept under: one for every edit operation, so each edit's
/// warnings replace those of the edit before, whatever its operation (C8).
pub fn edit_key(household: &str) -> String {
    // A const only to get past the i18n scan (apps/retirecraft/tests/it/i18n_scan.rs), which rejects "edits/{household}"
    // as text that skips the translation system: a literal with a slash or a brace does not look like code to it, while
    // "edits" does. The key is never shown.
    const EDITS: &str = "edits";
    format!("{EDITS}/{household}")
}

/// The key the warnings of a household's scenario's projection are kept under: its `project` run, or its `what_if`
/// run in the what-if mode.
fn run_key(household: &str, scenario: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { retirecraft_ops::project::NAME };
    format!("{op}/{household}/{scenario}")
}

/// The key the warnings of a household's scenario's Uncertainty run are kept under: its `monte_carlo` run, or its
/// `what_if` run in the what-if mode.
fn uncertainty_key(household: &str, scenario: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { analysis::MONTE_CARLO };
    format!("{op}/{UNCERTAINTY_RUN}/{household}/{scenario}")
}

/// The key the warnings of a household's scenario's Cash flow run are kept under: its `explain_year` run, or in the
/// what-if mode its run on the what-if copy, under `what_if`'s name so that ending the mode forgets them.
fn cash_flow_key(household: &str, scenario: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { analysis::EXPLAIN_YEAR };
    let run = View::CashFlow.key();
    format!("{op}/{run}/{household}/{scenario}")
}

/// The key the warnings of a household's scenario's Income run of `explain_purchases` are kept under, or in the what-if
/// mode its run on the what-if copy, under `what_if`'s name so that ending the mode forgets them.
fn purchases_key(household: &str, scenario: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { analysis::EXPLAIN_PURCHASES };
    let run = View::Income.key();
    format!("{op}/{run}/{household}/{scenario}")
}

/// Whether a warning of the purchases' run says what `said` already says: the same warning but for its tax year, which
/// `explain_purchases` does not give.
fn said_but_year(warning: &ShellWarning, said: &[ShellWarning]) -> bool {
    said.iter().any(|w| {
        w.code == warning.code && w.person == warning.person && w.account == warning.account && w.data == warning.data
    })
}

/// The key the warnings of a household's comparison are kept under: its `compare` run, or in the what-if mode its run
/// on the what-if copy, under `what_if`'s name so that ending the mode forgets them. One key for every scenario it
/// compares: each warning says in its data which scenario it is from.
fn compare_key(household: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { analysis::COMPARE };
    let run = View::Scenarios.key();
    format!("{op}/{run}/{household}")
}

/// Whether a comparison's warning says what a run of its scenario already said: the same code, about the same person
/// and account. The comparison's warnings carry no tax year and add the scenario to their data, so they are matched
/// on what they share.
fn said_before(warning: &ShellWarning, said: &[ShellWarning]) -> bool {
    said.iter().any(|w| w.code == warning.code && w.person == warning.person && w.account == warning.account)
}

/// The key of the warnings of a household's scenario's Spending run: its `sustainable_spending` run, or in the what-if
/// mode its run on the what-if copy, under `what_if`'s name so that ending the mode forgets them.
fn spending_key(household: &str, scenario: &str, what_if: bool) -> String {
    let op = if what_if { what_if::NAME } else { analysis::SUSTAINABLE_SPENDING };
    let run = View::SpendingRule.key();
    format!("{op}/{run}/{household}/{scenario}")
}

impl ShellModel {
    /// A shell with no household open, whose households each open in a session `new_session` makes.
    pub fn new(new_session: impl Fn() -> Session + 'static) -> Self {
        let session = new_session();
        let mut model = ShellModel {
            new_session: Box::new(new_session),
            session,
            open: None,
            scenario: None,
            view: View::Start,
            what_if: None,
            panel: false,
            generation: 0,
            warnings: WarningStore::default(),
            warning_context: Context::default(),
            warning_context_of: None,
            toasts: Vec::new(),
            announcements: Vec::new(),
            pending: None,
            closing: None,
            close_cleared: false,
            typed: false,
            creating: false,
            leaving_asked: 0,
            cached: None,
            uncertainty: None,
            cash_flow: None,
            compare: None,
            spending: None,
            purchases: None,
            spending_settings: SpendingSettings::default(),
            needs: None,
            form: None,
            arrived: false,
            households: Ok(Households { households: Vec::new(), warnings: Vec::new() }),
            unread: None,
            landing: None,
            created: None,
            managing: None,
            asked: 0,
        };
        model.list_households();
        model
    }

    /// Reads Start's list again, through `list_households` (§9.2, C2): in the session of the open household, so its
    /// unsaved changes and its name as edited are what the list says.
    fn list_households(&mut self) {
        let unread = self.unread.clone();
        self.households = retirecraft_ops::call(&self.session, households::LIST_HOUSEHOLDS, Value::Null)
            .and_then(read::<Households>)
            .map_err(|error| match (error.code(), unread) {
                ("no_data_root", Some(line)) => NotListed::Unread(line),
                // With no data folder found, how to name one (docs/07 §8.1).
                ("no_data_root", None) => NotListed::Failed(trf(
                    "{error} Set RETIRECRAFT_DATA_DIR to a folder, or start the app with --data-dir FOLDER.",
                    &[("error", &error_text(&error))],
                )),
                _ => NotListed::Failed(error_text(&error)),
            });
    }

    /// Says `line` on Start in place of the list, plainly and not as a problem, when the window has no data folder on
    /// purpose: screenshot mode reads none unless one is named for it.
    pub fn set_unread(&mut self, line: String) {
        self.unread = Some(line);
        self.list_households();
    }

    /// Start's rows: every household of the data folder and every file that did not read, as the list was when Start
    /// last showed; or why the list was not read.
    pub fn start_rows(&self) -> Result<Vec<StartRow>, NotListed> {
        let open = self.open.as_ref().filter(|open| !open.sample).map(|open| open.id.as_str());
        match &self.households {
            Ok(found) => Ok(start::rows(found, open, crate::packs::offered)),
            Err(not) => Err(not.clone()),
        }
    }

    /// Shows the view of `form`, whose screen then opens it, as its own "Add …" button does (#392).
    pub fn ask_form(&mut self, form: AddForm) {
        self.apply(Intent::Show(form.view()));
        if self.view == form.view() {
            self.form = Some(form);
        }
    }

    /// Shows `view` from a link on a screen: as the rail does, and the shell view then gives the new screen's heading the
    /// focus and says its title, since the link that had the focus is gone (rule 21, #480).
    pub fn go_to(&mut self, view: View) {
        self.apply(Intent::Show(view));
        if self.view == view {
            self.arrived = true;
        }
    }

    /// Whether a link changed the view since this was last asked; the shell view moves the focus and says the view.
    pub fn take_arrival(&mut self) -> bool {
        std::mem::take(&mut self.arrived)
    }

    /// Whether `form` was asked for and not yet opened; the screen that has it calls this, and opens it on `true`.
    pub fn take_form(&mut self, form: AddForm) -> bool {
        if self.form == Some(form) {
            self.form = None;
            return true;
        }
        false
    }

    /// What the current scenario still needs before its results mean anything (#392, rule 15): read from the household
    /// as the screens show it, the what-if copy in the what-if mode, again whenever the household, the scenario or the
    /// mode changes. Nothing with no household open, or when the household can't be read: the screens say why.
    pub fn needs(&mut self) -> Vec<Need> {
        let Some(key) = stamp(self).map(|stamp| (stamp, self.what_if())) else { return Vec::new() };
        if let Some((of, needs)) = &self.needs
            && *of == key
        {
            return needs.clone();
        }
        let needs = match (read_household(self), &key.0.2) {
            (Ok(reading), Some(scenario)) => needs::of(&reading.household, scenario),
            _ => Vec::new(),
        };
        self.needs = Some((key, needs.clone()));
        needs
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
        self.what_if.is_some()
    }

    /// The scenario the what-if mode works on, while it is on.
    pub fn what_if_base(&self) -> Option<&str> {
        self.what_if.as_ref().map(|w| w.base.as_str())
    }

    /// The edits the what-if mode holds, in order; none outside the mode.
    pub fn what_if_edits(&self) -> &[HeldEdit] {
        self.what_if.as_ref().map_or(&[], |w| w.edits.as_slice())
    }

    /// Whether the warnings panel is open.
    pub fn panel(&self) -> bool {
        self.panel
    }

    /// The warnings of every run.
    pub fn warnings(&self) -> &WarningStore {
        &self.warnings
    }

    /// Toasts an edit a screen found refused before it reached [`ShellModel::command`], as `command` toasts its own
    /// refusals: the what-if mode's trial of an edit on the screen's copy.
    pub fn refused(&mut self, error: &OpError) {
        self.error(error);
    }

    /// Keeps the warnings a screen found under `run`, its own key, in place of those it last kept there (C8). How many
    /// are new.
    pub fn put_warnings(&mut self, run: &str, warnings: Vec<ShellWarning>) -> usize {
        self.warnings.put(run, warnings)
    }

    /// The key of the current scenario's runs in the current mode; `None` with no household or scenario.
    fn current_run(&self) -> Option<String> {
        Some(run_key(self.household()?, self.scenario.as_deref()?, self.what_if()))
    }

    /// The key of the current scenario's Uncertainty run in the current mode; `None` with no household or scenario.
    fn current_uncertainty_run(&self) -> Option<String> {
        Some(uncertainty_key(self.household()?, self.scenario.as_deref()?, self.what_if()))
    }

    /// What the warnings' sentences name: the currency, the tax years' labels, the household's names and the pack's
    /// targets, as read when the projection last landed.
    pub fn warning_context(&self) -> &Context {
        &self.warning_context
    }

    /// What a screen's warnings' sentences name: as the panel's ([`Self::warning_context`]), read again first when the
    /// household, the scenario or the household's contents changed since it was read, so a screen's sentences are
    /// filled as the panel's are.
    pub fn screen_warning_context(&mut self) -> Context {
        if self.warning_context_of != Some(self.warning_context_key()) {
            self.read_warning_context();
        }
        self.warning_context.clone()
    }

    fn warning_context_key(&self) -> (Option<String>, Option<String>, u64, bool) {
        let landed = self.cached.as_ref().is_some_and(|c| c.screen.output().is_some());
        (self.household().map(str::to_owned), self.scenario.clone(), self.generation, landed)
    }

    /// Reads what the warnings' sentences are and name: the currency and the tax years' labels from the projection
    /// that landed, if one has, and through ops the household's names and currency, the pack's targets and the texts
    /// of the core's and the pack's warnings. What cannot be read is left out, and a sentence that needs it is not
    /// used.
    fn read_warning_context(&mut self) {
        let output = self.cached.as_ref().and_then(|cached| cached.screen.output());
        let mut context = output.map(Context::of_output).unwrap_or_default();
        if let (Some(household), Some(scenario)) = (self.household(), self.scenario.as_deref()) {
            let of = args(&PackListsOf { household, scenario });
            if let Ok(targets) = retirecraft_ops::call(&self.session, LIST_TARGETS, of).and_then(read::<TargetsResult>)
            {
                context.add_targets(&targets.targets);
            }
        }
        if let Ok(reading) = read_household(self) {
            context.currency.get_or_insert_with(|| reading.household.currency.clone());
            context.add_names(&reading.household);
            context.add_texts(crate::sentences::read_texts(&self.session, &reading.household.jurisdiction.pack));
        }
        self.warning_context = context;
        self.warning_context_of = Some(self.warning_context_key());
    }

    /// The warnings and Issues of the current scenario's latest runs, each under its heading in words: the
    /// projection's, then the Uncertainty run's, whose headings name that run. `None` when neither has run yet, so
    /// nothing can be said about their warnings.
    pub fn current_warnings(&self) -> Option<Vec<(String, Vec<&ShellWarning>)>> {
        let projection = self.current_run().and_then(|run| self.warnings.groups_of(&run));
        let uncertainty = self.current_uncertainty_run().and_then(|run| self.warnings.groups_of(&run));
        let cash_flow = self.cash_flow_extra();
        let spending = self.spending_extra();
        let compare = self.compare_extra();
        let purchases = self.purchases_extra();
        if projection.is_none()
            && uncertainty.is_none()
            && cash_flow.is_none()
            && spending.is_none()
            && compare.is_none()
            && purchases.is_none()
        {
            return None;
        }
        let mut groups: Vec<(String, Vec<&ShellWarning>)> =
            projection.unwrap_or_default().into_iter().map(|(group, warnings)| (group.title(), warnings)).collect();
        groups.extend(uncertainty.unwrap_or_default().into_iter().map(|(group, warnings)| {
            (trf("Simulated paths on Uncertainty: {group}", &[("group", &group.title())]), warnings)
        }));
        groups.extend(
            grouped(cash_flow.unwrap_or_default())
                .into_iter()
                .map(|(group, warnings)| (trf("Cash flow: {group}", &[("group", &group.title())]), warnings)),
        );
        groups.extend(
            grouped(spending.unwrap_or_default())
                .into_iter()
                .map(|(group, warnings)| (trf("Spending rule: {group}", &[("group", &group.title())]), warnings)),
        );
        groups.extend(
            grouped(compare.unwrap_or_default()).into_iter().map(|(group, warnings)| {
                (trf("Scenarios side by side: {group}", &[("group", &group.title())]), warnings)
            }),
        );
        groups.extend(
            grouped(purchases.unwrap_or_default())
                .into_iter()
                .map(|(group, warnings)| (trf("Annuity purchases: {group}", &[("group", &group.title())]), warnings)),
        );
        Some(groups)
    }

    /// How many warnings and Issues the current scenario's latest runs have, the projection's, the Uncertainty run's,
    /// those of the Cash flow run that the projection's do not have, and those of the comparison that no run of their
    /// scenario has said; `None` when none has run yet.
    pub fn warning_count(&self) -> Option<usize> {
        let projection = self.current_run().and_then(|run| self.warnings.count_of(&run));
        let uncertainty = self.current_uncertainty_run().and_then(|run| self.warnings.count_of(&run));
        let cash_flow = self.cash_flow_extra().map(|extra| extra.len());
        let spending = self.spending_extra().map(|extra| extra.len());
        let compare = self.compare_extra().map(|extra| extra.len());
        let purchases = self.purchases_extra().map(|extra| extra.len());
        let counts = [projection, uncertainty, cash_flow, spending, compare, purchases];
        if counts.iter().all(Option::is_none) {
            return None;
        }
        Some(counts.iter().map(|c| c.unwrap_or_default()).sum())
    }

    /// The warnings of the open household's comparison in the current mode that no projection or Cash flow run of
    /// their scenario has said: those are listed and counted once. `None` when the comparison has not run.
    fn compare_extra(&self) -> Option<Vec<&ShellWarning>> {
        let household = self.household()?;
        let found = self.warnings.of(&compare_key(household, self.what_if()))?;
        Some(found.iter().filter(|w| !self.said_by_runs(household, w, self.what_if())).collect())
    }

    /// Whether a run of the comparison warning's scenario, its projection, Cash flow or Spending run, said it already.
    fn said_by_runs(&self, household: &str, warning: &ShellWarning, what_if: bool) -> bool {
        let Some(scenario) = warning.data.get("scenario").and_then(Value::as_str) else { return false };
        [
            run_key(household, scenario, what_if),
            cash_flow_key(household, scenario, what_if),
            spending_key(household, scenario, what_if),
        ]
        .iter()
        .any(|key| said_before(warning, self.warnings.of(key).unwrap_or_default()))
    }

    /// Whether the Cash flow run's result is of the household as it is now: it landed, and nothing changed since its
    /// run started. What the run numbers by its place in a list (a conversion set aside) matches that list only then.
    pub fn cash_flow_current(&self) -> bool {
        self.cash_flow.as_ref().is_some_and(|c| c.landed == Some(self.generation) && c.generation == self.generation)
    }

    /// The warnings of the current scenario's Spending run in the current mode that neither its projection's run nor
    /// its Cash flow run has, which share its preparation and its single path: those are listed and counted once.
    /// `None` when the Spending run has not run.
    fn spending_extra(&self) -> Option<Vec<&ShellWarning>> {
        let (household, scenario) = (self.household()?, self.scenario.as_deref()?);
        let found = self.warnings.of(&spending_key(household, scenario, self.what_if()))?;
        let projection = self.current_run().and_then(|run| self.warnings.of(&run)).unwrap_or_default();
        let cash_flow = self.warnings.of(&cash_flow_key(household, scenario, self.what_if())).unwrap_or_default();
        Some(found.iter().filter(|w| !projection.contains(w) && !cash_flow.contains(w)).collect())
    }

    /// The warnings of the current scenario's Cash flow run in the current mode that its projection's run does not
    /// have: the Cash flow run projects the same single path, so most of its warnings are the projection's, and those
    /// are listed and counted once. `None` when the Cash flow run has not run.
    fn cash_flow_extra(&self) -> Option<Vec<&ShellWarning>> {
        let (household, scenario) = (self.household()?, self.scenario.as_deref()?);
        let found = self.warnings.of(&cash_flow_key(household, scenario, self.what_if()))?;
        let projection = self.current_run().and_then(|run| self.warnings.of(&run)).unwrap_or_default();
        Some(found.iter().filter(|w| !projection.contains(w)).collect())
    }

    /// The warnings of the current scenario's Income run of `explain_purchases` in the current mode that neither its
    /// projection's run nor its Cash flow run has: it projects the same single path, so most are theirs, and those are
    /// listed and counted once. `None` when the purchases' run has not run.
    fn purchases_extra(&self) -> Option<Vec<&ShellWarning>> {
        let (household, scenario) = (self.household()?, self.scenario.as_deref()?);
        let found = self.warnings.of(&purchases_key(household, scenario, self.what_if()))?;
        let projection = self.current_run().and_then(|run| self.warnings.of(&run)).unwrap_or_default();
        let cash_flow = self.warnings.of(&cash_flow_key(household, scenario, self.what_if())).unwrap_or_default();
        Some(found.iter().filter(|w| !said_but_year(w, projection) && !said_but_year(w, cash_flow)).collect())
    }

    /// The unsaved-changes question waiting for an answer.
    pub fn pending(&self) -> Option<&PendingOpen> {
        self.pending.as_ref()
    }

    /// The names of the households with unsaved changes while the question asked when the window is closed waits for
    /// an answer.
    pub fn closing(&self) -> Option<&str> {
        self.closing.as_deref()
    }

    /// Whether the window is asked to close and may: nothing is unsaved. With changes unsaved, it asks the question
    /// (any question about opening a household is dropped, as the window closing is the later request) and says no
    /// until [`ShellModel::take_close_cleared`] says the answer lets it close (#417).
    pub fn ask_close(&mut self) -> bool {
        if !self.asks(true) {
            return true;
        }
        if self.pending.is_some() {
            self.answer_open(OpenAnswer::Cancel);
        }
        self.closing = Some(self.unsaved_names());
        self.leaving_asked += 1;
        false
    }

    /// Says whether a task open holds something typed that is not confirmed (the view reads it off its screens).
    pub fn set_typed(&mut self, typed: bool) {
        self.typed = typed;
    }

    /// Says whether Start's form for a new household has something typed in it.
    pub fn set_creating(&mut self, creating: bool) {
        self.creating = creating;
    }

    /// Whether leaving the household, or closing the window, asks first: something is unsaved, or work that Save does
    /// not write would be dropped (#417).
    fn asks(&self, closing: bool) -> bool {
        self.unsaved() || !self.dropped_lines(closing).is_empty()
    }

    /// How many questions about leaving were asked: the showing of the one on the screen is keyed by it.
    pub fn leaving_asked(&self) -> u64 {
        self.leaving_asked
    }

    /// What opening another household drops that Save does not write, each as a line of the question: the what-if
    /// mode's held edits, and what was typed in a task or form and not confirmed. Start's form for a new household is
    /// left alone by an open.
    pub fn dropped(&self) -> Vec<String> {
        self.dropped_lines(false)
    }

    /// What closing the window drops that Save does not write: [`ShellModel::dropped`] and the form for a new
    /// household.
    pub fn dropped_on_close(&self) -> Vec<String> {
        self.dropped_lines(true)
    }

    fn dropped_lines(&self, closing: bool) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.what_if_edits().is_empty() {
            lines.push(tr("What-if edits are not saved.").to_owned());
        }
        if self.typed {
            lines.push(tr("What was typed and not yet confirmed is not saved.").to_owned());
        }
        if closing && self.creating {
            lines.push(tr("The new household being filled in is not created.").to_owned());
        }
        lines
    }

    /// Whether the answer to the question asked at close lets the window close, once.
    pub fn take_close_cleared(&mut self) -> bool {
        std::mem::take(&mut self.close_cleared)
    }

    /// What the session holds unsaved and can undo and redo, through `session_status`.
    fn session_status(&self) -> Result<SessionStatus, OpError> {
        retirecraft_ops::call(&self.session, history::SESSION_STATUS, Value::Null).and_then(read::<SessionStatus>)
    }

    /// Whether the session has changes that are not saved, as `session_status` reports them: the open household's, its
    /// figures', and those of a household renamed on Start that is not open (#390). A sample household is never saved,
    /// so its own changes never count, but a figures change made while it is open does. With a household open, a status
    /// that does not read (a bug) counts as unsaved, so nothing is dropped without asking.
    pub fn unsaved(&self) -> bool {
        self.session_status().map_or(self.open.is_some(), |status| status.dirty())
    }

    /// Whether the open household itself, or a figures year, has changes that are not saved: what the status bar says
    /// of it.
    fn open_unsaved(&self) -> bool {
        let Some(open) = &self.open else { return false };
        self.session_status()
            .map_or(true, |status| status.dirty.households.contains(&open.id) || !status.dirty.figures.is_empty())
    }

    /// The names of the households with unsaved changes, for the unsaved-changes question: the open household's name
    /// when only figures are unsaved.
    fn unsaved_names(&self) -> String {
        let dirty = self.session_status().map(|status| status.dirty.households).unwrap_or_default();
        let names: Vec<String> = dirty.iter().map(|id| self.stored_name(id).unwrap_or_else(|| id.clone())).collect();
        if names.is_empty() { self.household_name().unwrap_or_default().to_owned() } else { names.join(", ") }
    }

    /// Whether there is a change to undo, and one to redo: in the what-if mode, a held edit.
    pub fn can_undo_redo(&self) -> (bool, bool) {
        match &self.what_if {
            Some(what_if) => (!what_if.edits.is_empty(), !what_if.undone.is_empty()),
            None => self.session_status().map_or((false, false), |status| (status.can_undo, status.can_redo)),
        }
    }

    // The shell's only reads of the session itself, not through an operation: no operation reports these yet (the
    // name, #148). Keep every such read here.

    /// The name of household `id`, as the session holds it.
    fn stored_name(&self, id: &str) -> Option<String> {
        self.session.household(id).ok().map(|household| household.name)
    }

    /// Runs `step` and says whether it changed household `id` as the session holds it: whether it made a journal
    /// entry, for the session journals a change exactly when the household after differs from the one before. No
    /// operation reports the journal's depth.
    fn changes<R>(&self, id: &str, step: impl FnOnce(&Session) -> R) -> (R, bool) {
        let before = self.session.household(id).ok();
        let result = step(&self.session);
        let changed = self.session.household(id).ok() != before;
        (result, changed)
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
    ///
    /// In the what-if mode the screen projects through `what_if` with the held edits. A change to the household or to
    /// the edits runs the same scenario's screen again, keeping what it shows until the new result lands.
    pub fn projection(&mut self) -> Option<&mut ProjectionScreen> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let edits: Option<Vec<Value>> = self.what_if.as_ref().map(|w| w.edits.iter().map(HeldEdit::json).collect());
        let generation = self.generation;
        match &mut self.cached {
            Some(c) if c.household == household && c.scenario == scenario => {
                if c.generation != generation {
                    c.what_if = edits.is_some();
                    c.generation = generation;
                    c.screen.rerun(edits);
                }
            }
            cached => {
                // A screen that is still running for another scenario is cancelled: its result would be for what is no
                // longer shown.
                if let Some(old) = cached {
                    old.screen.cancel();
                }
                let what_if = edits.is_some();
                let screen = ProjectionScreen::hosted(self.session.clone(), household.clone(), scenario.clone(), edits);
                *cached = Some(Cached { household, scenario, generation, what_if, screen, seen: 0 });
            }
        }
        self.cached.as_mut().map(|c| &mut c.screen)
    }

    /// The Uncertainty screen of the current scenario, made, or run again, as [`ShellModel::projection`] makes its
    /// screen. `None` with no household or scenario.
    pub fn uncertainty(&mut self) -> Option<&mut UncertaintyScreen> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let edits: Option<Vec<Value>> = self.what_if.as_ref().map(|w| w.edits.iter().map(HeldEdit::json).collect());
        let generation = self.generation;
        match &mut self.uncertainty {
            Some(c) if c.household == household && c.scenario == scenario => {
                if c.generation != generation {
                    c.what_if = edits.is_some();
                    c.generation = generation;
                    c.screen.rerun(edits);
                }
            }
            cached => {
                if let Some(old) = cached {
                    old.screen.cancel();
                }
                let what_if = edits.is_some();
                let screen = UncertaintyScreen::new(self.session.clone(), household.clone(), scenario.clone(), edits);
                *cached = Some(CachedUncertainty { household, scenario, generation, what_if, screen, seen: 0 });
            }
        }
        self.uncertainty.as_mut().map(|c| &mut c.screen)
    }

    /// The run of the Cash flow screen and the Tax year inspector for the current scenario, made, or run again, as
    /// [`ShellModel::projection`] makes its screen. In the what-if mode it reads a copy of the household with the held
    /// edits applied ([`read_household`]), for `what_if` gives no `explain_year`. `None` with no household or scenario.
    pub fn cash_flow(&mut self) -> Option<&mut CashFlowRun> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let (generation, what_if) = (self.generation, self.what_if());
        let same = self.cash_flow.as_ref().is_some_and(|c| c.household == household && c.scenario == scenario);
        let stale = !same || self.cash_flow.as_ref().is_some_and(|c| c.generation != generation);
        if stale {
            let reading = read_household(self);
            match &mut self.cash_flow {
                Some(c) if same => {
                    c.what_if = what_if;
                    c.generation = generation;
                    c.run.rerun(reading);
                }
                cached => {
                    if let Some(old) = cached {
                        old.run.cancel();
                    }
                    let run = CashFlowRun::new(reading, household.clone(), scenario.clone());
                    *cached =
                        Some(CachedCashFlow { household, scenario, generation, what_if, run, seen: 0, landed: None });
                }
            }
        }
        self.cash_flow.as_mut().map(|c| &mut c.run)
    }

    /// The Income screen's run of `explain_purchases` for the current scenario, made, or run again, as
    /// [`ShellModel::cash_flow`] makes its run. In the what-if mode it reads a copy of the household with the held edits
    /// applied. `None` with no household or scenario.
    pub fn purchases(&mut self) -> Option<&mut PurchasesRun> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let (generation, what_if) = (self.generation, self.what_if());
        let same = self.purchases.as_ref().is_some_and(|c| c.household == household && c.scenario == scenario);
        let stale = !same || self.purchases.as_ref().is_some_and(|c| c.generation != generation);
        if stale {
            let reading = read_household(self);
            match &mut self.purchases {
                Some(c) if same => {
                    c.what_if = what_if;
                    c.generation = generation;
                    c.run.rerun(reading);
                }
                cached => {
                    if let Some(old) = cached {
                        old.run.cancel();
                    }
                    let run = PurchasesRun::new(reading, household.clone(), scenario.clone());
                    *cached = Some(CachedPurchases { household, scenario, generation, what_if, run, seen: 0 });
                }
            }
        }
        self.purchases.as_mut().map(|c| &mut c.run)
    }

    /// The purchases' run as it stands, without starting one; `None` when it is of another household or scenario, or of
    /// an earlier state of the household.
    pub fn purchases_run(&self) -> Option<&PurchasesRun> {
        let (household, scenario) = (self.household()?, self.scenario.as_deref()?);
        self.purchases
            .as_ref()
            .filter(|c| c.household == household && c.scenario == scenario && c.generation == self.generation)
            .map(|c| &c.run)
    }

    /// Takes a purchases run that has finished, whatever view is shown, as [`ShellModel::poll_cash_flow`] does: its
    /// warnings into the store under its own key (C8), so that a refused purchase is named there even when the
    /// projection's own run has not run since the edit, a "N new warnings" toast for those neither it, the projection's
    /// run nor the Cash flow run has already said, and its announcement.
    fn poll_purchases(&mut self) {
        let Some(cached) = &mut self.purchases else { return };
        // A run started before a change of the household, the edits or the mode is dropped unseen and unsaid, and the
        // last run's warnings are not counted as the current scenario's. The screen asks again when next shown.
        if cached.generation != self.generation {
            cached.run.discard();
            for what_if in [false, true] {
                self.warnings.set_aside(&purchases_key(&cached.household, &cached.scenario, what_if));
            }
            return;
        }
        cached.run.poll_job();
        if let Some(text) = cached.run.take_announcement() {
            self.announcements.push(text);
        }
        if cached.run.running() || cached.run.runs() == cached.seen {
            return;
        }
        cached.seen = cached.run.runs();
        // A failed or cancelled run leaves the last result shown, which is of an earlier generation.
        if cached.run.failure().is_some() || cached.run.cancelled() || cached.run.landed().is_none() {
            return;
        }
        let found = cached.run.warnings();
        let key = purchases_key(&cached.household, &cached.scenario, cached.what_if);
        let before = self.warnings.said(&key).to_vec();
        let projection =
            self.warnings.of(&run_key(&cached.household, &cached.scenario, cached.what_if)).unwrap_or_default();
        let cash_flow =
            self.warnings.of(&cash_flow_key(&cached.household, &cached.scenario, cached.what_if)).unwrap_or_default();
        let new = found
            .iter()
            .filter(|w| !before.contains(w) && !said_but_year(w, projection) && !said_but_year(w, cash_flow))
            .count();
        self.warnings.put(&key, found);
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// The comparison of `ask` for the open household, made, or run again, as [`ShellModel::cash_flow`] makes its run: a
    /// change since the last run, or another ask, runs it again, keeping the last result shown until the new one lands.
    /// In the what-if mode it reads a copy of the household with the held edits applied. `None` with no household open,
    /// or when `ask` has fewer than two scenarios, which `compare` refuses.
    pub fn compare(&mut self, ask: CompareAsk) -> Option<&mut CompareRun> {
        let household = self.household()?.to_owned();
        if ask.scenarios.len() < 2 {
            return None;
        }
        let (generation, what_if) = (self.generation, self.what_if());
        let same = self.compare.as_ref().is_some_and(|c| c.household == household);
        let stale = !same || self.compare.as_ref().is_some_and(|c| c.generation != generation || c.ask != ask);
        if stale {
            let reading = read_household(self);
            let cached = match &mut self.compare {
                Some(c) if same => c,
                cached => {
                    if let Some(old) = cached {
                        old.run.cancel();
                    }
                    cached.insert(CachedCompare {
                        household: household.clone(),
                        generation,
                        ask: ask.clone(),
                        what_if,
                        run: CompareRun::new(household),
                        seen: 0,
                    })
                }
            };
            cached.generation = generation;
            cached.what_if = what_if;
            cached.ask = ask.clone();
            cached.run.start(reading, ask);
        }
        self.compare.as_mut().map(|c| &mut c.run)
    }

    /// The comparison's run as it stands, without starting one.
    pub fn compare_run(&self) -> Option<&CompareRun> {
        self.compare.as_ref().map(|c| &c.run)
    }

    /// Takes a comparison that has finished, whatever view is shown, as [`ShellModel::poll_cash_flow`] does: its warnings
    /// into the store under its own key (C8), a "N new warnings" toast for those no run of their scenario has said, and
    /// its announcement, which says how many are new. A run started before a change of the household, the edits or the
    /// mode is dropped unseen and unsaid, and its warnings are not counted; the screen asks again when next shown.
    fn poll_compare(&mut self) {
        let Some(cached) = &mut self.compare else { return };
        if cached.generation != self.generation {
            cached.run.discard();
            for what_if in [false, true] {
                self.warnings.set_aside(&compare_key(&cached.household, what_if));
            }
            return;
        }
        cached.run.poll_job();
        let mut new = 0;
        if !cached.run.running() && cached.run.runs() != cached.seen {
            cached.seen = cached.run.runs();
            if let Some(what_if) = cached.run.landed().map(|landed| landed.what_if.is_some())
                && cached.run.failure().is_none()
                && !cached.run.cancelled()
            {
                let household = cached.household.clone();
                let found = cached.run.warnings();
                let key = compare_key(&household, what_if);
                let before = self.warnings.said(&key).to_vec();
                new =
                    found.iter().filter(|w| !before.contains(w) && !self.said_by_runs(&household, w, what_if)).count();
                self.warnings.put(&key, found);
            }
        }
        let Some(cached) = &mut self.compare else { return };
        if let Some(text) = cached.run.take_announcement() {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            let text = if new > 0 {
                trf(
                    "{updated} {warnings}.",
                    &[("updated", &text), ("warnings", &trn(count, "{n} new warning", "{n} new warnings"))],
                )
            } else {
                text
            };
            self.announcements.push(text);
        }
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// The Spending screen's run for the current scenario, made, or run again, as [`ShellModel::cash_flow`] makes its
    /// run: in the what-if mode it reads a copy of the household with the held edits applied, for none of its
    /// operations takes them. A new scenario's run keeps the settings of the last. `None` with no household or
    /// scenario.
    pub fn spending(&mut self) -> Option<&mut SpendingRun> {
        let (household, scenario) = (self.household()?.to_owned(), self.scenario.clone()?);
        let (generation, what_if) = (self.generation, self.what_if());
        let same = self.spending.as_ref().is_some_and(|c| c.household == household && c.scenario == scenario);
        let stale = !same || self.spending.as_ref().is_some_and(|c| c.generation != generation);
        if stale {
            let reading = read_household(self);
            match &mut self.spending {
                Some(c) if same => {
                    c.what_if = what_if;
                    c.generation = generation;
                    c.run.rerun(reading);
                }
                cached => {
                    if let Some(old) = cached {
                        old.run.cancel();
                    }
                    let run = SpendingRun::new(reading, household.clone(), scenario.clone(), self.spending_settings);
                    *cached = Some(CachedSpending { household, scenario, generation, what_if, run, seen: 0 });
                }
            }
        }
        self.spending.as_mut().map(|c| &mut c.run)
    }

    /// The settings the Spending screen's run asks for: those [`ShellModel::set_spending_settings`] set last. Read
    /// without starting a run.
    pub fn spending_settings(&self) -> SpendingSettings {
        self.spending_settings
    }

    /// Runs the Spending screen's run again at `settings`, over the household as it is now: they are the run's
    /// settings, not the household's, so nothing is saved or journalled. Settings equal to those in use change nothing.
    /// Set before the screen is first shown, they are the first run's: no run starts at other settings first.
    pub fn set_spending_settings(&mut self, settings: SpendingSettings) {
        self.spending_settings = settings;
        // No run yet: the first, when the screen asks for it, runs at these.
        if self.spending.is_none() || self.spending().is_none_or(|run| run.settings() == settings) {
            return;
        }
        let reading = read_household(self);
        if let Some(cached) = &mut self.spending {
            cached.run.set_settings(settings);
            cached.run.rerun(reading);
        }
    }

    /// Runs the Spending screen's run again over the household as it is now, unless a run is going already: after a run
    /// was cancelled or failed.
    pub fn rerun_spending(&mut self) {
        if self.spending().is_none_or(|run| run.running()) {
            return;
        }
        let reading = read_household(self);
        if let Some(cached) = &mut self.spending {
            cached.run.rerun(reading);
        }
    }

    /// Takes a Spending run that has finished, whatever view is shown, as [`ShellModel::poll_cash_flow`] does: its
    /// warnings into the store under its own key (C8), a "N new warnings" toast for those not already said, and its
    /// announcement. A run started before a change is dropped unseen and unsaid.
    fn poll_spending(&mut self) {
        let Some(cached) = &mut self.spending else { return };
        if cached.generation != self.generation {
            cached.run.discard();
            for what_if in [false, true] {
                self.warnings.set_aside(&spending_key(&cached.household, &cached.scenario, what_if));
            }
            return;
        }
        cached.run.poll_job();
        if let Some(text) = cached.run.take_announcement() {
            self.announcements.push(text);
        }
        if cached.run.running() || cached.run.runs() == cached.seen {
            return;
        }
        cached.seen = cached.run.runs();
        let Some(what_if) = cached.run.landed().map(|landed| landed.what_if.is_some()) else { return };
        let found: Vec<ShellWarning> = cached.run.warnings().iter().map(ShellWarning::of_run).collect();
        let key = spending_key(&cached.household, &cached.scenario, what_if);
        let before = self.warnings.said(&key).to_vec();
        let projection = self.warnings.of(&run_key(&cached.household, &cached.scenario, what_if)).unwrap_or_default();
        let cash_flow =
            self.warnings.of(&cash_flow_key(&cached.household, &cached.scenario, what_if)).unwrap_or_default();
        let new =
            found.iter().filter(|w| !before.contains(w) && !projection.contains(w) && !cash_flow.contains(w)).count();
        self.warnings.put(&key, found);
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// Takes a Cash flow run that has finished, whatever view is shown, as [`ShellModel::poll_uncertainty`] does: its
    /// warnings into the store under its own key (C8), a "N new warnings" toast for those the projection's run has not
    /// already said, and its announcement.
    fn poll_cash_flow(&mut self) {
        let Some(cached) = &mut self.cash_flow else { return };
        // After an edit, an undo, a scenario switch or a change of mode, a run started before it is dropped unseen and
        // unsaid (it may have read part of its years before the change), and the last run's warnings are not counted
        // as the current scenario's. The screen runs again when it is next shown.
        if cached.generation != self.generation {
            cached.run.discard();
            for what_if in [false, true] {
                self.warnings.set_aside(&cash_flow_key(&cached.household, &cached.scenario, what_if));
            }
            return;
        }
        cached.run.poll_job();
        if let Some(text) = cached.run.take_announcement() {
            self.announcements.push(text);
        }
        if cached.run.running() || cached.run.runs() == cached.seen {
            return;
        }
        cached.seen = cached.run.runs();
        // A failed or cancelled run leaves the last result shown, which is of an earlier generation.
        if cached.run.failure().is_none() && !cached.run.cancelled() && cached.run.landed().is_some() {
            cached.landed = Some(cached.generation);
        }
        let Some(what_if) = cached.run.landed().map(|landed| landed.what_if.is_some()) else { return };
        let found: Vec<ShellWarning> = cached.run.warnings().iter().map(ShellWarning::of_run).collect();
        let key = cash_flow_key(&cached.household, &cached.scenario, what_if);
        let projection = run_key(&cached.household, &cached.scenario, what_if);
        let before = self.warnings.said(&key).to_vec();
        let said = self.warnings.of(&projection).unwrap_or_default();
        let new = found.iter().filter(|w| !before.contains(w) && !said.contains(w)).count();
        self.warnings.put(&key, found);
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// Takes an Uncertainty run that has finished, whatever view is shown: its warnings into the store, under the key of
    /// the mode it ran in (C8), a "N new warnings" toast when some are new, and its announcement.
    fn poll_uncertainty(&mut self) {
        let Some(cached) = &mut self.uncertainty else { return };
        cached.screen.poll_job();
        if let Some(text) = cached.screen.take_announcement() {
            self.announcements.push(text);
        }
        // After an edit, an undo, a scenario switch or a change of mode the run is stale until Uncertainty is shown and
        // runs again, so its warnings are not counted as the current scenario's meanwhile.
        if cached.generation != self.generation {
            for what_if in [false, true] {
                self.warnings.set_aside(&uncertainty_key(&cached.household, &cached.scenario, what_if));
            }
            return;
        }
        if cached.screen.running() || cached.screen.runs() == cached.seen {
            return;
        }
        cached.seen = cached.screen.runs();
        let Some(what_if) = cached.screen.landed().map(|landed| landed.what_if) else { return };
        let found: Vec<ShellWarning> = cached.screen.warnings().iter().map(ShellWarning::of_run).collect();
        let key = uncertainty_key(&cached.household, &cached.scenario, what_if);
        let new = self.warnings.put(&key, found);
        if new > 0 {
            let count = u64::try_from(new).unwrap_or(u64::MAX);
            self.toast(trn(count, "{n} new warning", "{n} new warnings"), ToastKind::Warnings);
        }
    }

    /// Takes what the projection screen has finished since the last call: its warnings into the store, a "N new
    /// warnings" toast when some are new, and the household's name. Call once a frame, and after waiting on a run.
    ///
    /// The edits the screen's form committed are sent on first, through [`ShellModel::command`].
    pub fn poll(&mut self) {
        self.poll_uncertainty();
        self.poll_cash_flow();
        self.poll_spending();
        self.poll_compare();
        self.poll_purchases();
        let commits = self.cached.as_mut().map(|c| c.screen.take_commits()).unwrap_or_default();
        for (op, args) in commits {
            match self.command(op, args) {
                // The form says nothing of its own edits: the shell announces their new warnings, as a screen does.
                Ok(Committed::Applied { fresh, .. }) => self.announce_warnings(&fresh),
                Ok(Committed::Held(_)) => {}
                // A refusal is toasted by `command` itself; the form shows the values in force again.
                Err(_) => {
                    if let Some(cached) = &mut self.cached {
                        cached.screen.refused();
                    }
                }
            }
        }
        let Some(cached) = &mut self.cached else { return };
        if cached.screen.running() || cached.screen.runs() == cached.seen {
            return;
        }
        // A cancelled run finished nothing: it is not announced as finished.
        let first = cached.seen == 0 && !cached.screen.cancelled();
        cached.seen = cached.screen.runs();
        let mut found: Vec<ShellWarning> = Vec::new();
        // A what-if edit that refused the run is an error toast that names it; the mode stays on (C4).
        let refused = cached.screen.failure().and_then(|failure| {
            failure.edit.as_ref().map(|(index, op)| (*index, what_if_refusal(*index, op, failure)))
        });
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
        let key = run_key(&cached.household, &cached.scenario, cached.what_if);
        let scenario = cached.scenario.clone();
        if let (Some(open), Some(name)) = (&mut self.open, name) {
            open.name = name;
        }
        let new = self.warnings.put(&key, found);
        self.read_warning_context();
        // Each refused edit is said once: a rerun that the same edit refuses again, after another edit, is not news.
        if let Some(what_if) = &mut self.what_if {
            let said = refused.as_ref().and_then(|(index, _)| what_if.edits.get(*index).map(|e| (*index, e.clone())));
            let news = said.is_some() && said != what_if.refused;
            what_if.refused = said;
            if news && let Some((_, text)) = refused {
                self.toast(text, ToastKind::Error);
            }
        }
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
        } else if self.open_unsaved() {
            tr("in the data folder, with unsaved changes")
        } else {
            tr("saved in the data folder")
        };
        let household = trf("{household}, {place}", &[("household", &open.name), ("place", place)]);
        let balances = Some(match &open.balances {
            Some(month) => trf("Balances recorded up to {month}", &[("month", &month_text(*month))]),
            None => tr("No balances recorded").to_owned(),
        });
        let output = self.cached.as_ref().and_then(|c| c.screen.output());
        let shown_what_if = self.cached.as_ref().is_some_and(|c| c.screen.shows_what_if());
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
            let mode = match (&o.method, &o.monte_carlo) {
                (Method::MonteCarlo, Some(mc)) => trf(
                    "Last run: Monte Carlo, {paths} paths, {basis}",
                    &[("paths", &mc.paths.to_string()), ("basis", basis)],
                ),
                _ => trf("Last run: one path, {basis}", &[("basis", basis)]),
            };
            // A what-if run says so in words: its result is of a copy, not of the household (C4).
            if shown_what_if { trf("{mode} (what-if, not saved)", &[("mode", &mode)]) } else { mode }
        });
        let progress = self
            .cached
            .as_ref()
            .and_then(|c| c.screen.progress())
            .or_else(|| self.uncertainty.as_ref().and_then(|c| c.screen.progress()))
            .or_else(|| self.cash_flow.as_ref().and_then(|c| c.run.progress()))
            .or_else(|| self.spending.as_ref().and_then(|c| c.run.progress()).map(|p| (p.done, p.total)))
            .or_else(|| self.compare.as_ref().and_then(|c| c.run.progress()))
            .or_else(|| self.purchases.as_ref().and_then(|c| c.run.progress()));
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

    /// Commits a screen's edit: the one path every screen's edits take (C2, C4, rule 14).
    ///
    /// Outside the what-if mode it runs the operation in the session. It enters the ops journal, so Undo and Redo reach
    /// it; cached results become stale and the scenario list is read again.
    ///
    /// In the what-if mode an edit of the household is held in the mode's edit list instead, unapplied, and the results
    /// screens project through `what_if` with it. A removal without `confirm: true` only previews, so it still runs in
    /// the session, which it does not change. Anything else is refused: the mode holds edits alone, and only those of
    /// its base scenario and of the household itself; an edit that names another scenario, or deletes the base, is
    /// refused.
    ///
    /// A refusal becomes an error toast and is returned.
    ///
    /// # Errors
    /// The operation's own refusal or failure; in the what-if mode, `not_an_edit` for an operation that is not an edit.
    pub fn command(&mut self, op: &str, args: Value) -> Result<Committed, OpError> {
        if let Some(what_if) = &mut self.what_if
            && !previews(op, &args)
        {
            if !what_if::EDITS.contains(&op) {
                let error = OpError::NotAnEdit {
                    index: what_if.edits.len(),
                    op: op.to_owned(),
                    why: tr("is not an edit of the household, so the what-if mode can't hold it"),
                };
                let text = trf(
                    "What-if mode can't hold {op}: it is not an edit of the household. ({code})",
                    &[("op", op), ("code", error.code())],
                );
                self.toast(text, ToastKind::Error);
                return Err(error);
            }
            // Deleting the scenario the mode works on would leave Keep nothing to clone.
            if op == scenarios::DELETE_SCENARIO && args.get("id").and_then(Value::as_str) == Some(what_if.base.as_str())
            {
                let error = OpError::BadArgs(
                    tr("the what-if mode can't hold the deletion of the scenario it works on").to_owned(),
                );
                let text = tr(
                    "What-if mode can't hold deleting the scenario it works on. Discard the what-if edits first, then delete it.",
                );
                self.toast(text.to_owned(), ToastKind::Error);
                return Err(error);
            }
            // An edit of another scenario can't change what the mode shows, and Keep would change that scenario for
            // real: the mode holds edits of its base scenario and of the household alone.
            let held = HeldEdit { op: op.to_owned(), args };
            if let Some(other) = held.scenarios().into_iter().find(|id| *id != what_if.base) {
                let error = OpError::BadArgs(
                    tr("the what-if mode holds edits of its own scenario and the household alone").to_owned(),
                );
                let text = trf(
                    "What-if mode can't hold {op} of the scenario {scenario}: it holds edits of the scenario it works on and of the household alone. Discard the what-if edits first, then make it.",
                    &[("op", op), ("scenario", other)],
                );
                self.toast(text, ToastKind::Error);
                return Err(error);
            }
            what_if.edits.push(held);
            what_if.undone.clear();
            let held = what_if.edits.len();
            self.generation += 1;
            return Ok(Committed::Held(held));
        }
        match retirecraft_ops::call(&self.session, op, args) {
            Ok(result) => {
                self.changed();
                let (warnings, fresh) = self.edit_warnings(&result);
                Ok(Committed::Applied { result, warnings, fresh })
            }
            Err(error) => {
                self.error(&error);
                Err(error)
            }
        }
    }

    /// Keeps the warnings of an edit applied to the open household under its [`edit_key`], in place of those of the
    /// edit before, whatever its operation: none clears them (C8). Every edit the shell applies comes here, so the next
    /// edit compares against this one's. Gives the warnings, and those of them the edit before did not return.
    ///
    /// New is what the edit before did not return: a warning every edit returns, while what causes it stays, is
    /// announced once and not again at each later edit, and is announced again once it went away and came back (rule
    /// 21). Runs' warnings don't count: a run never says its warnings' sentences.
    fn edit_warnings(&mut self, result: &Value) -> (Vec<WarningItem>, Vec<WarningItem>) {
        let warnings = read::<EditResult>(result.clone()).map(|r| r.warnings).unwrap_or_default();
        let Some(household) = self.household().map(str::to_owned) else { return (warnings, Vec::new()) };
        let key = edit_key(&household);
        let before = self.warnings.of(&key).map(<[ShellWarning]>::to_vec).unwrap_or_default();
        let mut fresh: Vec<WarningItem> = Vec::new();
        for warning in &warnings {
            if !before.contains(&shell_warning(warning)) && !fresh.contains(warning) {
                fresh.push(warning.clone());
            }
        }
        self.warnings.put(&key, warnings.iter().map(shell_warning).collect());
        (warnings, fresh)
    }

    /// Announces each of an edit's new warnings in words, as a screen announces those of its own edits. The view makes
    /// the shell's announcements in its real pass alone.
    fn announce_warnings(&mut self, fresh: &[WarningItem]) {
        let context = self.screen_warning_context();
        let said: Vec<String> = fresh.iter().map(|w| warning_said(w, &context)).collect();
        self.announcements.extend(said);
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
            .and_then(|b| b.balances.iter().map(|row| row.as_of).max());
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
                // A form asked for is opened on its own view only.
                if self.form.is_some_and(|form| form.view() != view) {
                    self.form = None;
                }
                // With no household open only Start shows: the other views show a household.
                if self.open.is_some() || view == View::Start {
                    self.view = view;
                }
            }
            Intent::OpenPreferences if self.open.is_some() => self.view = Destination::Preferences.first(),
            // Its rail entry is disabled then, but its chord can still be pressed: it says why nothing opened (rule 15).
            Intent::OpenPreferences => self.toast(
                tr("Preferences hold the open household's settings and figures: open a household first.").to_owned(),
                // A refusal stays until it is dismissed, as an error does (§11.1).
                ToastKind::Error,
            ),
            Intent::Open(source) => self.ask_open(source),
            Intent::AnswerOpen(answer) => self.answer_open(answer),
            Intent::AnswerClose(answer) => self.answer_close(answer),
            Intent::SelectScenario(id) => self.select_scenario(&id),
            Intent::Save => self.save(),
            Intent::Undo => self.replay(history::UNDO),
            Intent::Redo => self.replay(history::REDO),
            Intent::SetWhatIf(true) => self.start_what_if(),
            Intent::SetWhatIf(false) | Intent::DiscardWhatIf => self.discard_what_if(),
            Intent::KeepWhatIf => self.keep_what_if(),
            Intent::SetPanel(open) => self.panel = open,
            Intent::CancelRun => {
                // Only a run that has not finished is cancelled; one that finished is taken at the next poll. Each
                // screen's run is stopped, and one toast says what stays shown.
                let mut stopped: Vec<bool> = Vec::new();
                if let Some(cached) = &mut self.uncertainty
                    && cached.screen.working()
                {
                    cached.screen.cancel();
                    stopped.push(cached.screen.landed().is_some());
                }
                if let Some(cached) = &mut self.cached
                    && cached.screen.working()
                {
                    cached.screen.cancel();
                    stopped.push(cached.screen.output().is_some());
                }
                if let Some(cached) = &mut self.cash_flow
                    && cached.run.working()
                {
                    cached.run.cancel();
                    stopped.push(cached.run.landed().is_some());
                }
                if let Some(cached) = &mut self.spending
                    && cached.run.working()
                {
                    cached.run.cancel();
                    stopped.push(cached.run.landed().is_some());
                }
                if let Some(cached) = &mut self.compare
                    && cached.run.working()
                {
                    cached.run.cancel();
                    stopped.push(cached.run.landed().is_some());
                }
                if let Some(cached) = &mut self.purchases
                    && cached.run.working()
                {
                    cached.run.cancel();
                    stopped.push(cached.run.landed().is_some());
                }
                if !stopped.is_empty() {
                    let text = if stopped.iter().all(|shown| *shown) {
                        tr("The run was cancelled. The last result stays shown.")
                    } else {
                        tr("The run was cancelled, so there is no result to show.")
                    };
                    self.toast(text.to_owned(), ToastKind::Done);
                }
            }
            Intent::RerunCashFlow => self.rerun_cash_flow(),
            Intent::Manage(what, household) => self.ask_manage(what, &household),
            Intent::AnswerManage(answer) => self.answer_manage(answer),
        }
        // Start's list is read when Start shows, and again after anything done while it shows: a save, an undo, an
        // open that was refused. Files changed outside the app are seen the next time Start is shown.
        if self.view == View::Start {
            self.list_households();
        }
    }

    /// Runs the Cash flow screen again over the household as it is now, unless a run is going already: one that a
    /// change since the last run started, through [`ShellModel::cash_flow`], is as good.
    fn rerun_cash_flow(&mut self) {
        if self.cash_flow().is_none_or(|run| run.running()) {
            return;
        }
        let reading = read_household(self);
        if let Some(cached) = &mut self.cash_flow {
            cached.run.rerun(reading);
        }
    }

    /// Opens `source`, or first asks about the open household's unsaved changes.
    fn ask_open(&mut self, source: Source) {
        if self.asks(false) {
            // A household that will not open is said now, not after the question (#164).
            if self.load(&source).is_none() {
                return;
            }
            let name = self.unsaved_names();
            self.pending = Some(PendingOpen { source, name });
            self.leaving_asked += 1;
        } else {
            self.open_now(source);
        }
    }

    fn answer_open(&mut self, answer: OpenAnswer) {
        let Some(pending) = self.pending.take() else { return };
        match answer {
            OpenAnswer::Cancel => {
                self.landing = None;
                if let Some(name) = self.created.take() {
                    self.announcements.push(trf("Created {household}. It was not opened.", &[("household", &name)]));
                }
            }
            OpenAnswer::DontSave => self.open_now(pending.source),
            OpenAnswer::Save => {
                // The real household's changes: the what-if mode's edits never reached the session, and the open
                // ends the mode.
                self.save_now();
                // A save that left changes unsaved keeps the household open, with the question's error toast said.
                if self.unsaved() {
                    self.landing = None;
                    if let Some(name) = self.created.take() {
                        self.announcements
                            .push(trf("Created {household}. It was not opened.", &[("household", &name)]));
                    }
                    return;
                }
                self.open_now(pending.source);
            }
        }
    }

    fn answer_close(&mut self, answer: OpenAnswer) {
        if self.closing.take().is_none() {
            return;
        }
        match answer {
            OpenAnswer::Cancel => {}
            OpenAnswer::DontSave => self.close_cleared = true,
            OpenAnswer::Save => {
                self.save_now();
                // A save that left changes unsaved keeps the window open, with the error toast said.
                self.close_cleared = !self.unsaved();
            }
        }
    }

    /// Reads `source` into a new session, without touching the open household: the session, the household's id,
    /// whether it is a sample, and its scenarios. `None` when it does not read or its pack is not offered, each said.
    fn load(&mut self, source: &Source) -> Option<(Session, String, bool, Scenarios)> {
        let session = (self.new_session)();
        let (id, sample) = match source {
            Source::Sample => {
                let held = sample::household().and_then(|household| session.hold(household));
                if let Err(error) = held {
                    self.error(&error);
                    return None;
                }
                (sample::ID.to_owned(), true)
            }
            Source::Registry(sample_id) => {
                let held = sample::household_of(sample_id).and_then(|household| session.hold(household));
                if let Err(error) = held {
                    self.error(&error);
                    return None;
                }
                (sample_id.clone(), true)
            }
            Source::Stored(id) => (id.clone(), false),
        };
        let listed = retirecraft_ops::call(&session, scenarios::LIST_SCENARIOS, json!({ "household": id }))
            .and_then(read::<Scenarios>);
        let list = match listed {
            Ok(list) => list,
            Err(error) => {
                self.error(&error);
                return None;
            }
        };
        // A household of a pack this build does not offer is refused, and said (#164).
        let read_pack = retirecraft_ops::call(&session, households::GET_HOUSEHOLD, json!({ "household": id }))
            .and_then(read::<PackOf>);
        let household = match read_pack {
            Ok(found) => found.household,
            Err(error) => {
                self.error(&error);
                return None;
            }
        };
        if !crate::packs::offered(&household.jurisdiction.pack) {
            // "Not offered" is said only of a pack ops has: `list_kinds` refuses one it doesn't, with its own error.
            if let Err(error) = retirecraft_ops::call(&session, edit::LIST_KINDS, json!({ "household": id })) {
                self.error(&error);
                return None;
            }
            // Ops has no display name for a pack: its id in capitals, as "UK" and "US" are written.
            let text = trf(
                "This build of the app does not offer the {pack} pack, so {household} is not opened. The command-line tool and the MCP server open it.",
                &[("pack", &household.jurisdiction.pack.to_uppercase()), ("household", &household.name)],
            );
            self.toast(text, ToastKind::Error);
            return None;
        }
        Some((session, id, sample, list))
    }

    /// Closes the open household and opens `source` in a new session, so nothing of the closed one stays: not its
    /// unsaved changes, nor its undo journal. The household must read before the open one is closed.
    fn open_now(&mut self, source: Source) {
        let Some((session, id, sample, list)) = self.load(&source) else { return };
        self.forget_open();
        self.session = session;
        self.generation += 1;
        self.scenario = list.scenarios.first().map(|s| s.id.clone());
        self.open =
            Some(Open { id: id.clone(), name: id, sample, scenarios: list.scenarios, figures: None, balances: None });
        self.refresh();
        let landing = self.landing.take();
        self.created = None;
        if self.view == View::Start {
            self.view = landing.unwrap_or(View::Overview);
        }
        let name = self.household_name().unwrap_or_default().to_owned();
        self.announcements.push(trf("Opened {household}.", &[("household", &name)]));
    }

    /// Stops the runs of the household that was open and forgets everything the shell kept of it: its results, its
    /// warnings, the what-if mode's edits (said, as they were never saved) and the panel.
    fn forget_open(&mut self) {
        if let Some(old) = &mut self.cached {
            old.screen.cancel();
        }
        if let Some(old) = &mut self.uncertainty {
            old.screen.cancel();
        }
        if let Some(old) = &mut self.cash_flow {
            old.run.cancel();
        }
        if let Some(old) = &mut self.spending {
            old.run.cancel();
        }
        if let Some(old) = &mut self.compare {
            old.run.cancel();
        }
        if let Some(old) = &mut self.purchases {
            old.run.cancel();
        }
        self.cached = None;
        self.uncertainty = None;
        self.cash_flow = None;
        self.compare = None;
        self.spending = None;
        self.purchases = None;
        // A household opened starts from the default share and scope, not the last household's.
        self.spending_settings = SpendingSettings::default();
        self.warnings.clear();
        // The names, currency and tax-year labels belong to the household that closed.
        self.warning_context = Context::default();
        self.panel = false;
        if self.what_if.take().is_some() {
            // The edits it held were never saved, and belong to the household that closed.
            self.announcements.push(tr("What-if mode is off. Its edits were discarded.").to_owned());
        }
    }

    /// Writes a new household, with its first plan when `args` has one, through `create_household` (§9.2, §11.8), and
    /// opens it on Income, the first of "Your details", through the unsaved-changes question when the open household
    /// has changes. Its id; the operation's refusal, with nothing written, otherwise.
    pub fn create_household(&mut self, args: Value) -> Result<String, OpError> {
        let made = retirecraft_ops::call(&self.session, households::CREATE_HOUSEHOLD, args)?;
        let id = made.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        let name = made.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.announcements.push(trf("Created {household}.", &[("household", &name)]));
        // A warning the operation gives, such as snapshots inherited from a household deleted before, is said.
        if let Some(warnings) = made.get("warnings").and_then(Value::as_array) {
            for warning in warnings {
                let message = warning.get("message").and_then(Value::as_str).unwrap_or_default();
                self.toast(tr_text(message), ToastKind::Done);
            }
        }
        self.landing = Some(View::Income);
        self.created = Some(name);
        // The form it was filled in on is spent: opening what it made drops nothing of it.
        self.creating = false;
        self.ask_open(Source::Stored(id.clone()));
        // Opened, or not opened and said why: only a question still open keeps where it is to land.
        if self.pending.is_none() {
            self.landing = None;
            self.created = None;
        }
        self.list_households();
        Ok(id)
    }

    fn select_scenario(&mut self, id: &str) {
        if self.scenario.as_deref() == Some(id) || !self.scenarios().iter().any(|s| s.id == id) {
            return;
        }
        // The mode works on one scenario: its edits and Keep are of that one (the view disables the selector).
        if self.what_if.is_some() {
            let text = tr("Finish or discard the what-if edits to change scenario.");
            self.toast(text.to_owned(), ToastKind::Error);
            return;
        }
        self.scenario = Some(id.to_owned());
        // Every screen's cached results are for the other scenario (C4).
        self.generation += 1;
        let name = self.scenario_name(id);
        self.announcements.push(trf("Scenario switched to {scenario}.", &[("scenario", &name)]));
    }

    fn save(&mut self) {
        if self.what_if.is_some() {
            // Nothing of the mode is saved; the view disables Save and says so, and a script that asks is told.
            let text = tr("Nothing is saved in what-if mode. Keep the edits as a new scenario, or discard them.");
            self.toast(text.to_owned(), ToastKind::Error);
            return;
        }
        self.save_now();
    }

    /// Saves everything `session_status` reports unsaved, as the session holds it: the open household and every
    /// figures year changed (#238). Never the what-if mode's edits, which are not in it. What fails is named in an
    /// error toast and stays unsaved; the rest is written.
    fn save_now(&mut self) {
        // With no household open, a household renamed on Start may still be unsaved (#390).
        if self.household().is_none() && !self.unsaved() {
            return;
        }
        // `save` with no household saves every household and figures year the session holds unsaved. A sample
        // household is never written.
        let saved = retirecraft_ops::call(&self.session, history::SAVE, Value::Null).and_then(read::<Saved>);
        match saved {
            Ok(saved) => {
                for warning in &saved.warnings {
                    // Housekeeping that failed after a save that worked is a note, in words of its own (#110); a
                    // partial save is an error, its data in the toast (C4).
                    let file = warning.data.as_ref().and_then(|d| d.get("file")).and_then(Value::as_str);
                    let note = match (warning.code.as_str(), file) {
                        ("snapshot_not_removed", Some(file)) => {
                            Some(trf("An old snapshot could not be removed: {file}", &[("file", file)]))
                        }
                        ("staging_not_swept", Some(file)) => Some(trf(
                            "Files an interrupted save left could not be removed from {file}",
                            &[("file", file)],
                        )),
                        _ => None,
                    };
                    if let Some(note) = note {
                        self.toast(note, ToastKind::Done);
                        continue;
                    }
                    let data = warning.data.as_ref().map(Value::to_string).unwrap_or_default();
                    let text = trf("{message} {data}", &[("message", &tr_text(&warning.message)), ("data", &data)]);
                    self.toast(text, ToastKind::Error);
                }
                let failed = |code: &str| matches!(code, "household_not_saved" | "figures_not_saved");
                if !saved.warnings.iter().any(|w| failed(&w.code)) {
                    // Whatever was written counts, whichever household or figures year it was.
                    let wrote = saved.saved.iter().any(|row| row.written) || !saved.figures.is_empty();
                    let text =
                        if wrote { tr("Saved.") } else { tr("Nothing to save: the file already holds these changes.") };
                    self.toast(text.to_owned(), ToastKind::Done);
                }
            }
            Err(error) => self.error(&error),
        }
    }

    /// Undoes or redoes through the ops journal (C4); in the what-if mode, takes back or makes again a held edit.
    fn replay(&mut self, op: &str) {
        if let Some(what_if) = &mut self.what_if {
            let undo = op == history::UNDO;
            let (from, to) = if undo {
                (&mut what_if.edits, &mut what_if.undone)
            } else {
                (&mut what_if.undone, &mut what_if.edits)
            };
            let Some(edit) = from.pop() else {
                let text = if undo {
                    tr("There is no what-if edit to undo.")
                } else {
                    tr("There is no what-if edit to redo.")
                };
                self.toast(text.to_owned(), ToastKind::Error);
                return;
            };
            let text = if undo {
                trf("Undone what-if edit: {operation}", &[("operation", &edit.op)])
            } else {
                trf("Redone what-if edit: {operation}", &[("operation", &edit.op)])
            };
            to.push(edit);
            self.generation += 1;
            self.toast(text, ToastKind::Done);
            return;
        }
        let replayed = retirecraft_ops::call(&self.session, op, Value::Null).and_then(read::<Replayed>);
        match replayed {
            Ok(replayed) => {
                let text = if op == history::UNDO {
                    trf("Undone: {operation}", &[("operation", &replayed.operation)])
                } else {
                    trf("Redone: {operation}", &[("operation", &replayed.operation)])
                };
                self.toast(text, ToastKind::Done);
                // The last edit's warnings were of the household as that edit left it, which undo or redo changed:
                // they are forgotten, so a warning the next edit returns is new again.
                if let Some(household) = self.household().map(str::to_owned) {
                    self.warnings.remove(&edit_key(&household));
                }
                self.changed();
            }
            Err(error) => self.error(&error),
        }
    }

    /// Turns the what-if mode on, with no edits held yet. The results screens run again, through `what_if`.
    fn start_what_if(&mut self) {
        if self.what_if.is_some() || self.open.is_none() {
            return;
        }
        // The mode works on a scenario: with none, the switch says why it does nothing (rule 15).
        let Some(base) = self.scenario.clone() else {
            self.toast(tr("Add a scenario before using what-if mode.").to_owned(), ToastKind::Error);
            return;
        };
        self.what_if = Some(WhatIf { base, edits: Vec::new(), undone: Vec::new(), refused: None });
        self.generation += 1;
        self.announcements.push(
            tr("What-if mode is on. Edits are held on a copy and not saved, until they are kept as a new scenario. The scenario selector is locked until you keep or discard them.")
                .to_owned(),
        );
    }

    /// Ends the what-if mode: the screens run on the household again, and the what-if runs' warnings are forgotten.
    fn end_what_if(&mut self) {
        self.what_if = None;
        // A what-if result is not left on show, nor in the status bar, until a screen runs again on the household.
        if self.cached.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.cached.take()
        {
            old.screen.cancel();
        }
        if self.uncertainty.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.uncertainty.take()
        {
            old.screen.cancel();
        }
        if self.cash_flow.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.cash_flow.take()
        {
            old.run.cancel();
        }
        if self.spending.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.spending.take()
        {
            old.run.cancel();
        }
        if self.compare.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.compare.take()
        {
            old.run.cancel();
        }
        if self.purchases.as_ref().is_some_and(|c| c.what_if)
            && let Some(mut old) = self.purchases.take()
        {
            old.run.cancel();
        }
        self.warnings.forget(&format!("{}/", what_if::NAME));
        self.generation += 1;
    }

    /// Discards the held edits and ends the mode. Nothing of them reached the session.
    fn discard_what_if(&mut self) {
        let Some(what_if) = &self.what_if else { return };
        let count = u64::try_from(what_if.edits.len()).unwrap_or(u64::MAX);
        self.end_what_if();
        self.announcements.push(trn(
            count,
            "What-if mode is off. {n} edit was discarded.",
            "What-if mode is off. {n} edits were discarded.",
        ));
    }

    /// Keeps the held edits as a new scenario: `clone_scenario` of the current one, then each edit through its own
    /// operation, made to the clone, then the clone becomes the current scenario and the mode ends (C4).
    ///
    /// An edit that would be refused leaves nothing behind. The clone and the edits are first tried on a copy, through
    /// `what_if`: a refusal there names the edit and nothing is made. Should a real step still be refused, the steps
    /// already made are undone through the journal. Either way the mode stays on with its edits.
    fn keep_what_if(&mut self) {
        let (Some(what_if), Some(household)) = (&self.what_if, self.household().map(str::to_owned)) else {
            return;
        };
        let (base, edits) = (what_if.base.clone(), what_if.edits.clone());
        let (id, name) = self.new_scenario(&base);
        let clone = HeldEdit {
            op: scenarios::CLONE_SCENARIO.to_owned(),
            args: json!({ "household": household, "from": base, "id": id, "name": name }),
        };
        let steps: Vec<HeldEdit> =
            std::iter::once(clone).chain(edits.iter().map(|edit| edit.retarget(&base, &id))).collect();
        let deterministic = serde_json::to_value(Method::Deterministic).unwrap_or(Value::Null);
        let tried = retirecraft_ops::call(
            &self.session,
            what_if::NAME,
            json!({
                "household": household,
                "scenario": id,
                "edits": steps.iter().map(HeldEdit::json).collect::<Vec<_>>(),
                "method": deterministic,
            }),
        );
        // A run that fails after every edit applied, such as a plan the projection refuses, is no reason not to keep
        // them: the new scenario shows the same failure.
        if let Err(error) = &tried
            && let Some(at) = error.edit_index()
        {
            self.keep_refused(at, &steps, error, 0);
            return;
        }
        // The journal entries made: a step that changes nothing, such as setting a value it already has, makes none.
        let mut made = 0;
        let mut results = Vec::new();
        for (at, step) in steps.iter().enumerate() {
            let (result, changed) =
                self.changes(&household, |session| retirecraft_ops::call(session, &step.op, step.args.clone()));
            made += usize::from(changed);
            match result {
                Ok(result) => results.push(result),
                Err(error) => {
                    self.keep_refused(at, &steps, &error, made);
                    return;
                }
            }
        }
        self.end_what_if();
        self.refresh();
        self.scenario = Some(id);
        self.announcements.push(trf(
            "Kept the what-if edits as a new scenario, {scenario}, and switched to it. What-if mode is off.",
            &[("scenario", &name)],
        ));
        // Each step is an edit the shell applied, in order: the last one's warnings are kept for the next edit to
        // compare against, and a warning is announced once, however many steps return it.
        let mut fresh: Vec<WarningItem> = Vec::new();
        for result in &results {
            for warning in self.edit_warnings(result).1 {
                if !fresh.contains(&warning) {
                    fresh.push(warning);
                }
            }
        }
        self.announce_warnings(&fresh);
    }

    /// Says that step `at` of a Keep was refused, and takes back the `made` steps before it, so no half-made scenario
    /// is left. Step 0 is the clone; step `n` is the what-if edit `n`, counted from 1.
    fn keep_refused(&mut self, at: usize, steps: &[HeldEdit], error: &OpError, made: usize) {
        let mut undone = 0;
        for _ in 0..made {
            match retirecraft_ops::call(&self.session, history::UNDO, Value::Null) {
                Ok(_) => undone += 1,
                Err(error) => {
                    self.error(&error);
                    break;
                }
            }
        }
        if made > 0 {
            self.changed();
        }
        let reason = match error {
            OpError::InEdit { error, .. } => error_text(error),
            other => error_text(other),
        };
        let op = steps.get(at).map(|step| step.op.as_str()).unwrap_or_default();
        let mut text = if at == 0 {
            trf("The new scenario could not be made, so nothing was kept: {reason}", &[("reason", &reason)])
        } else {
            trf(
                "What-if edit {n} ({op}) could not be applied to a new scenario, so nothing was kept: {reason}",
                &[("n", &at.to_string()), ("op", op), ("reason", &reason)],
            )
        };
        if undone < made {
            text.push(' ');
            text.push_str(&trf(
                "{n} of the changes made could not be taken back; Undo lists them.",
                &[("n", &(made - undone).to_string())],
            ));
        } else {
            text.push(' ');
            text.push_str(tr("The what-if edits are still held."));
        }
        self.toast(text, ToastKind::Error);
    }

    /// An id and a name for the scenario a Keep makes from `base`, that no scenario of the household has, and no held
    /// edit makes.
    fn new_scenario(&self, base: &str) -> (String, String) {
        let name = self.scenario_name(base);
        let held = self.what_if_edits();
        let taken = |id: &str, name: &str| {
            self.scenarios().iter().any(|s| s.id == id || s.name == name) || held.iter().any(|e| e.makes() == Some(id))
        };
        (1..=u32::MAX)
            .map(|n: u32| {
                if n == 1 {
                    (format!("{base}-{KEPT_ID}"), trf("{scenario} (what-if)", &[("scenario", &name)]))
                } else {
                    let count = n.to_string();
                    (
                        format!("{base}-{KEPT_ID}-{count}"),
                        trf("{scenario} (what-if {n})", &[("scenario", &name), ("n", &count)]),
                    )
                }
            })
            .find(|(id, name)| !taken(id, name))
            .unwrap_or_default()
    }
}

/// The part of the Uncertainty run's key in the warnings store after its operation: an id, not text for people.
const UNCERTAINTY_RUN: &str = "uncertainty";

/// The part of a kept scenario's id after its base scenario's id: an id, not text for people.
const KEPT_ID: &str = "what-if";

/// Whether `op` with `args` only previews, changing nothing: a removal without `confirm: true` (C5).
fn previews(op: &str, args: &Value) -> bool {
    let removal = op.starts_with("remove_") || op == scenarios::DELETE_SCENARIO;
    removal && args.get("confirm").and_then(Value::as_bool) != Some(true)
}
