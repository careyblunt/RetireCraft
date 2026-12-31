//! The Plans hub's view model (docs/07 §11.2 "Plans", §11.7 C1, #558): the household's plans; the comparison of key
//! results and assumptions that is the hub's output; and the six tasks its tiles open, each a draft held in the model
//! ([`PlanTask`]) and carried out only by its confirm: add (copy), rename or delete a plan, the dates and life
//! expectancies, the inflation and returns, the country's rules for the plan, the moves between regions, and the
//! what-if sliders. Plain Rust: no egui. The view turns what the user does into a [`ScenariosIntent`], and
//! [`ScenariosModel::apply`] carries it out through the shell's one command path (C4, C5).
//!
//! **The sliders.** Retirement age, spending and return are edits like any other, sent through
//! [`super::common::commit`]. Moving one turns the shell's what-if mode on first (C4), so the edit is held on a copy,
//! shown on every results screen, and never saved unless kept as a new scenario. Each slider sets its value against the
//! scenario as saved: spending as a share of each expense as saved, the return as a shift of every allocation's mean
//! return from the saved one. The rest of the item edited is taken from the copy, so another held edit of it stays.
//!
//! **The comparison (R17).** The scenarios keep the household's own order, the current one first, and every difference
//! is said as more, less or the same as the first, never as better or worse. Rows whose values differ say so in words.
//!
//! **Moves.** A move's region is chosen from the regions `describe_pack` gives, by their translated names, and stored as
//! the pack's code (#434); the list names them too.
//!
//! **The plan's assumptions (#431, #433).** The current scenario's assumptions, each with its value, where the value
//! came from and the pack's cited default beside it: a couple's survivor share ([`ScenariosModel::plan_assumptions`])
//! and the twelve figures Create asks ([`ScenariosModel::figures`]). A change goes through `set_assumptions`, which
//! records it as the user's own figure, or as the pack's `Cited` default again when the default is typed back. The
//! pack's decisions for the plan, such as UK Marriage Allowance ([`ScenariosModel::decisions`]), go through
//! `set_scenario_pack`. Each person's retirement month and life expectancy in the plan ([`ScenariosModel::dates`],
//! #457) go through `set_policy`; a person's own details are changed on Households ([`super::household`]).

use super::assumptions::{figure_name, shown};
use super::common::{
    Outcome, PendingRemoval, Reading, Stamp, commit, new_id, people_names, read_household, scenario_names, stamp,
    warning_text,
};
use super::compare::{CompareAsk, Landed, RESULTS, is_share, result_name};
mod plan_tasks;
use super::data::{
    Assumptions, Boundary, FieldSet, HouseholdData, HouseholdResult, MilestoneData, MilestonesResult, OfHousehold,
    OfScenario, PersonPolicyItem, PolicyKind, PutStream, RegionMoveData, RemovalPreview, Remove, RenameScenario,
    ScenarioItem, SetAssumptions, SetMoves, SetPolicy, StreamDirection, TimelineItem, TimelineResult, args,
};
use crate::format::{decimal, money, month_text, percent, rate, rate_trimmed};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::sentences::{Context, Raised, Said, said};
use crate::shell::model::create::{Cited, Defaults, Described, Figure, Figures, RegionItem, asked, describe};
use crate::shell::results::{Month, read};
use crate::shell::{Intent, ShellModel};
pub use plan_tasks::{DatesDraft, ManageDraft, MovesDraft, PlanDraft, PlanTask, PlanTaskKind, TryDraft};
use retirecraft_money::Style;
use retirecraft_ops::Assumption;
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ops::queries::{LIST_MILESTONES, LIST_TIMELINE};
use retirecraft_ops::scenarios::{
    CLONE_SCENARIO, DELETE_SCENARIO, RENAME_SCENARIO, SET_ASSUMPTIONS, SET_MOVES, SET_POLICY, SET_SCENARIO_PACK,
    UPDATE_STREAM,
};
use std::collections::BTreeMap;

/// The youngest retirement age the slider offers.
pub const RETIRE_FROM: u8 = 50;
/// The oldest retirement age the slider offers.
pub const RETIRE_TO: u8 = 75;
/// The smallest share of the saved spending the slider offers.
pub const SPENDING_FROM: f64 = 0.5;
/// The largest share of the saved spending the slider offers.
pub const SPENDING_TO: f64 = 1.5;
/// The largest shift of the mean returns the slider offers, either way.
pub const RETURN_SHIFT: f64 = 0.03;

/// A new move, as its form holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveDraft {
    /// When it happens; `None` until chosen.
    pub from: Option<Boundary>,
    /// The pack's code of the region moved to.
    pub region: String,
}

/// Something the user asked of the Plans screen.
#[derive(Clone, Debug, PartialEq)]
pub enum ScenariosIntent {
    /// Open a task of the hub on the current plan as it is (docs/ui-style-guide.md §4).
    OpenTask(PlanTaskKind),
    /// What the open task's fields hold changed.
    EditTask(PlanDraft),
    /// Confirm the open task: it runs its commands, each the one the CLI and MCP use.
    ConfirmTask,
    /// Close the open task, dropping what was typed.
    CloseTask,
    /// Rename a plan.
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Rename {
        /// The plan's id.
        id: String,
        /// Its new name.
        name: String,
    },
    /// Ask to delete a plan: its preview first.
    AskDelete(String),
    /// Delete it, as the preview said.
    ConfirmDelete,
    /// Keep it.
    CancelDelete,
    /// Compare with simulated paths as well as the single path, or not.
    SetPaths(bool),
    /// Set a person's retirement age, in what-if mode.
    /// Sent by tests only: the view's tasks reach it through their confirm.
    RetirementAge {
        /// The person's id.
        person: String,
        /// The age.
        age: u8,
    },
    /// Set the spending to a share of the plan's as saved, in what-if mode.
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Spending(f64),
    /// Shift every allocation's mean return from the saved one, in what-if mode.
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Return(f64),
    /// Set the current plan's survivor share; `None` leaves it not entered.
    /// Sent by tests only: the view's tasks reach it through their confirm.
    SurvivorShare(Option<f64>),
    /// Set one of the current plan's assumptions; `None` leaves it not entered (#433).
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Figure(Assumption, Option<f64>),
    /// Change the current plan's pack decisions: each field's name and new value, `null` to clear it (#433).
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Decisions(Vec<(String, serde_json::Value)>),
    /// Set a person's retirement month and life expectancy in the current plan (#457).
    /// Sent by tests only: the view's tasks reach it through their confirm.
    Dates {
        /// The person's id.
        person: String,
        /// Their retirement month and life expectancy.
        dates: PersonPolicyItem,
    },
}

/// A person's retirement month and life expectancy in the current scenario, as its fields show them (#457).
#[derive(Clone, Debug, PartialEq)]
pub struct PersonDates {
    /// The person's id.
    pub person: String,
    /// Their name.
    pub name: String,
    /// Their retirement month and life expectancy in the scenario; `None` when it sets none.
    pub dates: Option<PersonPolicyItem>,
}

/// One of the current scenario's assumptions, as the screen shows it beside its control (#431).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanAssumption {
    /// Which assumption.
    pub assumption: Assumption,
    /// Its value; `None` when not entered.
    pub value: Option<f64>,
    /// Where the value came from.
    pub source: super::data::Source,
    /// The pack's cited default, when it has one.
    pub default: Option<Cited>,
}

/// One move of the current scenario, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveRow {
    /// Its index in the scenario's moves.
    pub index: usize,
    /// The month it happens, when the timeline could place it.
    pub month: Option<Month>,
    /// The point it follows, in words.
    pub point: String,
    /// The region's name, translated; its code where the pack has no such region.
    pub region: String,
}

/// A person's retirement age, as its slider shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct AgeSlider {
    /// The person's id.
    pub person: String,
    /// Their name.
    pub name: String,
    /// The age they retire at in the scenario shown, in whole years.
    pub age: u8,
}

/// What the what-if sliders show.
#[derive(Clone, Debug, PartialEq)]
pub struct Sliders {
    /// Each person's retirement age.
    pub ages: Vec<AgeSlider>,
    /// The spending shown, as a share of the spending as saved.
    pub spending: f64,
    /// The spending as saved, each year in plan-start money.
    pub saved_spending: f64,
    /// The shift of the mean returns from those saved.
    pub return_shift: f64,
}

/// One line of the comparison: what it is, its value in each scenario, and whether they differ.
#[derive(Clone, Debug, PartialEq)]
pub struct CompareLine {
    /// What it is.
    pub label: String,
    /// Its value in each scenario, in words, in the order of the columns; for each scenario after the first, with how
    /// it differs from the first.
    pub cells: Vec<String>,
    /// Its value in each scenario as a number, where it is one.
    pub values: Vec<Option<f64>>,
    /// Whether any scenario's value differs from the first's.
    pub differs: bool,
}

/// What the comparison shows (C1): the scenarios side by side, the first the one the others are compared with.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The scenarios' names, in order.
    pub columns: Vec<String>,
    /// The key results.
    pub results: Vec<CompareLine>,
    /// The assumptions and decisions.
    pub assumptions: Vec<CompareLine>,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// Whether simulated paths ran.
    pub paths: bool,
    /// What running the scenarios noted, in words.
    pub warnings: Vec<Said>,
}

/// The Scenarios screen's state.
#[derive(Default)]
pub struct ScenariosModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    /// The household as the shell's session holds it: the sliders' base in the what-if mode.
    saved: Option<HouseholdData>,
    scenario: Option<String>,
    milestones: Vec<MilestoneData>,
    /// The month each move of the current scenario is placed at, by its index.
    moves_placed: BTreeMap<usize, Month>,
    /// What placing the moves warned of, in words.
    moves_warnings: Vec<Said>,
    error: Option<String>,
    /// The hub's task that is open, if one is (#558).
    task: Option<PlanTask>,
    /// How many tasks have opened, so each opening's fields start afresh.
    task_serial: u64,
    removal: Option<PendingRemoval>,
    paths: bool,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    asked: u64,
    /// In the what-if mode: the scenario the mode works on, the only one it lets be renamed or copied.
    what_if_base: Option<String>,
    /// The household's pack as `describe_pack` gives it: its cited defaults, its regions (which a move goes to) and its
    /// scenario fields, or why it could not be read.
    described: Option<Result<Described, String>>,
    /// The current plan's place for "Stop saving from…": its facts, the stop it holds and any event that clashes (#558).
    stop_state: Option<super::stop_saving::State>,
    /// Why the stop was refused, said beside its field until the field is changed.
    stop_problem: Option<String>,
}

impl ScenariosModel {
    /// What the current plan's contributions are, for "Stop saving from…": `None` until a plan is read.
    pub fn stop_facts(&self) -> Option<&super::stop_saving::Facts> {
        self.stop_state.as_ref().map(|s| &s.facts)
    }

    /// The month the current plan stops saving from, if it does.
    pub fn stopped(&self) -> Option<Month> {
        self.stop_state.as_ref().and_then(super::stop_saving::State::month)
    }

    /// Whether the stop the plan holds no longer covers every account that has a contribution.
    pub fn stop_stale(&self) -> bool {
        self.stop_state.as_ref().is_some_and(super::stop_saving::State::stale)
    }

    /// Why the stop was refused, for the field it is said beside.
    pub fn stop_problem(&self) -> Option<&str> {
        self.stop_problem.as_deref()
    }

    /// Whether a form open here holds something typed that is not confirmed, for the household open now (#417).
    pub fn typed_at(&self, shell: &ShellModel) -> bool {
        let here = self.stamp.as_ref().map(|s| s.0.as_str()) == shell.household();
        here && self.task.as_ref().is_some_and(PlanTask::typed)
    }

    /// Reads the household again when the shell has changed since it was last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        self.what_if_base = shell.what_if_base().map(str::to_owned);
        self.close_task_if_moved(shell);
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        self.stamp = now;
        self.revision += 1;
        self.scenario = shell.scenario().map(str::to_owned);
        let reading = match read_household(shell) {
            Ok(reading) => reading,
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
                return;
            }
        };
        self.error = None;
        let (household_id, plan) = (reading.household.id.clone(), self.scenario.clone().unwrap_or_default());
        let plan = shell.what_if_base().map_or(plan, str::to_owned);
        self.stop_state = super::stop_saving::state(&reading, &household_id, &plan);
        let household = reading.household.id.clone();
        self.described = Some(describe(&reading.session, &reading.household.jurisdiction.pack, &[]).map_err(|error| {
            trf("{message} ({code})", &[("message", &tr_text(&error.to_string())), ("code", error.code())])
        }));
        self.saved = if reading.what_if.is_some() {
            retirecraft_ops::call(shell.session(), GET_HOUSEHOLD, args(&OfHousehold { household: &household }))
                .and_then(read::<HouseholdResult>)
                .ok()
                .map(|r| r.household)
        } else {
            Some(reading.household.clone())
        };
        self.moves_placed.clear();
        self.moves_warnings.clear();
        self.milestones.clear();
        if let Some(scenario) = self.scenario.clone() {
            let of = args(&OfScenario { household: &household, scenario: &scenario });
            match retirecraft_ops::call(&reading.session, LIST_TIMELINE, of.clone()).and_then(read::<TimelineResult>) {
                Ok(timeline) => {
                    for entry in &timeline.entries {
                        if let TimelineItem::Move(index) = entry.item {
                            self.moves_placed.entry(index).or_insert(entry.when);
                        }
                    }
                    // As the panel's, with this screen's household: the screen reads the shell without changing it.
                    let mut context = shell.warning_context().clone();
                    context.currency = Some(reading.household.currency.clone());
                    context.add_names(&reading.household);
                    let moves = timeline.warnings.iter().filter(|w| w.code.starts_with("move"));
                    self.moves_warnings = moves.map(|w| warning_text(w, &context)).collect();
                }
                // Said as a warning is, with no code shown.
                Err(error) => self.moves_warnings.push(Said {
                    sentence: trf(
                        "The moves could not be placed on the timeline: {message}",
                        &[("message", &tr_text(&error.to_string()))],
                    ),
                    details: String::new(),
                }),
            }
            // The milestones name the points a move can follow; without them the points are still offered by kind.
            self.milestones = retirecraft_ops::call(&reading.session, LIST_MILESTONES, of)
                .and_then(read::<MilestonesResult>)
                .map(|m| m.milestones)
                .unwrap_or_default();
        }
        self.reading = Some(reading);
        self.close_task_if_gone();
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the household could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's scenarios, in its order.
    pub fn scenarios(&self) -> &[ScenarioItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.scenarios.as_slice())
    }

    /// The current scenario's id.
    pub fn scenario(&self) -> Option<&str> {
        self.scenario.as_deref()
    }

    /// The current scenario as the screen shows it.
    pub fn current(&self) -> Option<&ScenarioItem> {
        let id = self.scenario.as_deref()?;
        self.scenarios().iter().find(|s| s.id == id)
    }

    /// The name of scenario `id`, or its id.
    pub fn name_of(&self, id: &str) -> String {
        self.scenarios().iter().find(|s| s.id == id).map_or_else(|| id.to_owned(), |s| s.name.clone())
    }

    /// The pack's milestones in the current scenario.
    pub fn milestones(&self) -> &[MilestoneData] {
        &self.milestones
    }

    /// The task of the hub that is open, if one is.
    pub fn task(&self) -> Option<&PlanTask> {
        self.task.as_ref()
    }

    /// The deletion waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// Whether the comparison runs simulated paths as well as the single path.
    pub fn paths(&self) -> bool {
        self.paths
    }

    /// A problem with a draft or an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// What placing the moves on the timeline warned of, in words.
    pub fn moves_warnings(&self) -> &[Said] {
        &self.moves_warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The household's currency.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The household's own region's code, for a pack with regions.
    pub fn region(&self) -> Option<&str> {
        self.reading.as_ref().and_then(|r| r.household.jurisdiction.region.as_deref())
    }

    /// The regions a move can go to: each of the pack's, as its code and its translated name, in the pack's order.
    /// Empty when the pack has none or they could not be read.
    pub fn regions(&self) -> Vec<(String, String)> {
        self.pack_regions().iter().map(|r| (r.id.clone(), tr_text(&r.label_key))).collect()
    }

    /// A region's translated name, from its code; the code itself where the pack has no such region.
    pub fn region_name(&self, code: &str) -> String {
        self.pack_regions().iter().find(|r| r.id == code).map_or_else(|| code.to_owned(), |r| tr_text(&r.label_key))
    }

    /// Whether scenario `id` can be renamed or copied now: in the what-if mode only the scenario the mode works on can,
    /// since the mode holds edits of that scenario and the household alone.
    pub fn can_rename_or_copy(&self, id: &str) -> bool {
        self.what_if_base.as_deref().is_none_or(|base| base == id)
    }

    /// Whether a scenario can be deleted now: not in the what-if mode, which never holds a deletion.
    pub fn can_delete(&self) -> bool {
        self.what_if_base.is_none()
    }

    /// In the what-if mode, what the scenario actions it does not allow are, in words; `None` outside it.
    pub fn what_if_limits(&self) -> Option<String> {
        let base = self.what_if_base.as_deref()?;
        Some(trf(
            "What-if mode is on, so only {plan} can be renamed or copied, and no plan can be deleted. Keep or discard the what-if edits to do the rest.",
            &[("plan", &self.name_of(base))],
        ))
    }

    /// What the comparison is to ask for: every scenario, the current one first and the rest in the household's order;
    /// `None` with fewer than two.
    pub fn ask(&self) -> Option<CompareAsk> {
        let current = self.scenario.clone()?;
        let mut scenarios = vec![current.clone()];
        scenarios.extend(self.scenarios().iter().map(|s| s.id.clone()).filter(|id| *id != current));
        (scenarios.len() >= 2).then_some(CompareAsk { scenarios, paths: self.paths })
    }

    /// Why the pack's cited defaults could not be read, when they could not.
    pub fn defaults_error(&self) -> Option<&str> {
        match &self.described {
            Some(Err(why)) => Some(why),
            _ => None,
        }
    }

    /// The current scenario's assumptions this screen changes, in the order it shows them (#431): for a couple, the
    /// share of spending that continues after the first death. A one-person plan never uses the share, so it is not
    /// shown. Empty with no scenario.
    pub fn plan_assumptions(&self) -> Vec<PlanAssumption> {
        let (Some(scenario), Some(reading)) = (self.current(), self.reading.as_ref()) else { return Vec::new() };
        if reading.household.people.len() < 2 {
            return Vec::new();
        }
        let default = self.defaults().and_then(|d| d.of(Assumption::SurvivorExpenseFactor)).cloned();
        let a = &scenario.assumptions;
        vec![PlanAssumption {
            assumption: Assumption::SurvivorExpenseFactor,
            value: a.survivor_expense_factor,
            source: a.sources.survivor_expense_factor.clone(),
            default,
        }]
    }

    /// The pack's regions; empty when it has none or they could not be read.
    fn pack_regions(&self) -> &[RegionItem] {
        match &self.described {
            Some(Ok(d)) => &d.regions,
            _ => &[],
        }
    }

    /// The pack's cited defaults, when they could be read.
    fn defaults(&self) -> Option<&Defaults> {
        match &self.described {
            Some(Ok(d)) => Some(&d.defaults),
            _ => None,
        }
    }

    /// The current scenario's twelve figures as the shared assumption fields read them (#433): each with where its
    /// value came from and the pack's cited default. `None` with no scenario.
    pub fn figures(&self) -> Option<PlanFigures<'_>> {
        let scenario = self.current()?;
        Some(PlanFigures { assumptions: &scenario.assumptions, defaults: self.defaults() })
    }

    /// `assumptions` as the shared assumption fields read them, over the pack's cited defaults: the task's draft (#558).
    pub fn figures_of<'a>(&'a self, assumptions: &'a Assumptions) -> PlanFigures<'a> {
        PlanFigures { assumptions, defaults: self.defaults() }
    }

    /// The pack's decisions for the current scenario (docs/07 §11.3): its scenario fields and the values the scenario
    /// holds. `None` with no scenario, when the pack could not be read, or when it has no such field.
    pub fn decisions(&self) -> Option<(FieldSet, &serde_json::Value)> {
        let scenario = self.current()?;
        let Some(Ok(described)) = &self.described else { return None };
        // A decision this scenario is out of region for is not asked, by where the household lives and where this
        // scenario moves it; its stored value stays (#626).
        let regions: Vec<&str> = self
            .reading
            .as_ref()
            .and_then(|r| r.household.jurisdiction.region.as_deref())
            .into_iter()
            .chain(scenario.moves.iter().map(|m| m.region.as_str()))
            .collect();
        let fields = FieldSet {
            fields: described.scenario_fields.fields.iter().filter(|f| f.applies_in(&regions)).cloned().collect(),
        };
        (!fields.fields.is_empty()).then_some((fields, &scenario.pack))
    }

    /// The household's people, each by id with their name: what a decision that names a person takes (#433).
    pub fn people(&self) -> Vec<(String, String)> {
        self.reading
            .as_ref()
            .map_or_else(Vec::new, |r| r.household.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect())
    }

    /// Each person's retirement month and life expectancy in the current scenario, in household order (#457); none
    /// with no scenario.
    pub fn dates(&self) -> Vec<PersonDates> {
        let (Some(scenario), Some(reading)) = (self.current(), self.reading.as_ref()) else { return Vec::new() };
        reading
            .household
            .people
            .iter()
            .map(|p| PersonDates {
                person: p.id.clone(),
                name: p.name.clone(),
                dates: scenario.people.get(&p.id).copied(),
            })
            .collect()
    }

    /// The current scenario's spending each year, in plan-start money: what the survivor share's example is worked on.
    pub fn spending(&self) -> f64 {
        self.current().map_or(0.0, spending_of)
    }

    /// The current scenario's moves, in its order, each with the month the timeline places it at.
    pub fn moves(&self) -> Vec<MoveRow> {
        let Some(scenario) = self.current() else { return Vec::new() };
        let people = self.reading.as_ref().map(|r| people_names(&r.household)).unwrap_or_default();
        scenario
            .moves
            .iter()
            .enumerate()
            .map(|(index, m)| MoveRow {
                index,
                month: self.moves_placed.get(&index).copied(),
                point: super::common::boundary_words(&m.from, &super::common::Names::with_people(people.clone())),
                region: self.region_name(&m.region),
            })
            .collect()
    }

    /// What the what-if sliders show: the scenario shown (in the what-if mode, the copy with the held edits) against the
    /// scenario as saved. `None` with no scenario.
    pub fn sliders(&self) -> Option<Sliders> {
        let shown = self.current()?;
        let household = &self.reading.as_ref()?.household;
        let saved = self.saved_scenario().unwrap_or(shown);
        let ages = household
            .people
            .iter()
            .filter_map(|p| {
                let policy = shown.people.get(&p.id)?;
                Some(AgeSlider { person: p.id.clone(), name: p.name.clone(), age: age_at(p.birth, policy.retirement) })
            })
            .collect();
        let saved_spending = spending_of(saved);
        let spending = if saved_spending > 0.0 { spending_of(shown) / saved_spending } else { 1.0 };
        // The slider moves every mean entered by the same amount, so the shift is read from the first allocation, in
        // order, whose mean is entered both as shown and as saved; with none, there is no shift to show.
        let return_shift = shown
            .assumptions
            .returns
            .in_order()
            .into_iter()
            .zip(saved.assumptions.returns.in_order())
            .find_map(|pair| match pair {
                (Some(shown), Some(saved)) => Some(shown - saved),
                _ => None,
            })
            .unwrap_or(0.0);
        Some(Sliders { ages, spending, saved_spending, return_shift })
    }

    /// The current scenario as saved: the what-if sliders' base.
    fn saved_scenario(&self) -> Option<&ScenarioItem> {
        let id = self.scenario.as_deref()?;
        self.saved.as_ref()?.scenarios.iter().find(|s| s.id == id)
    }

    /// The comparison a run that landed shows, with each scenario's assumptions read from the household shown.
    pub fn comparison(&self, landed: &Landed) -> Comparison {
        let result = &landed.result;
        let columns: Vec<String> = result.scenarios.iter().map(|r| r.scenario.name.clone()).collect();
        let first = columns.first().cloned().unwrap_or_default();
        let currency = result.currency.clone();
        let paths = result.scenarios.iter().any(|r| r.results.contains_key("success_rate"));
        let results = RESULTS
            .iter()
            .filter(|key| result.scenarios.iter().any(|r| r.results.contains_key(**key)))
            .map(|key| {
                let values: Vec<Option<f64>> = result.scenarios.iter().map(|r| r.results.get(*key).copied()).collect();
                let cells = result
                    .scenarios
                    .iter()
                    .zip(&values)
                    .map(|(row, value)| {
                        let Some(value) = value else { return tr("not given").to_owned() };
                        let shown = result_text(key, *value, &currency);
                        match row.difference_from_first.as_ref().and_then(|d| d.get(*key)) {
                            Some(difference) => trf(
                                "{value} ({difference})",
                                &[
                                    ("value", &shown),
                                    ("difference", &difference_text(key, *difference, &currency, &first)),
                                ],
                            ),
                            None => shown,
                        }
                    })
                    .collect();
                let differs = result
                    .scenarios
                    .iter()
                    .skip(1)
                    .any(|r| r.difference_from_first.as_ref().and_then(|d| d.get(*key)).is_some_and(|d| *d != 0.0));
                CompareLine { label: result_name(key), cells, values, differs }
            })
            .collect();
        // The assumptions are read from the household as the run read it, so both tables are of the same moment (R15).
        let household = &landed.household;
        let items: Vec<Option<&ScenarioItem>> =
            result.scenarios.iter().map(|r| household.scenarios.iter().find(|s| s.id == r.scenario.id)).collect();
        let assumptions = assumption_lines(household, &items, &first);
        let mut context = Context { currency: Some(currency.clone()), ..Context::of_household(household) };
        context.add_texts(landed.texts.clone());
        let warnings = result
            .warnings
            .iter()
            .map(|w| {
                let scenario = w
                    .data
                    .as_ref()
                    .and_then(|d| d.get("scenario"))
                    .and_then(serde_json::Value::as_str)
                    .map(|id| household.scenarios.iter().find(|s| s.id == id).map_or(id, |s| s.name.as_str()));
                let data = w.data.clone().unwrap_or(serde_json::Value::Null);
                let raised = Raised { code: &w.code, data: &data, account: w.account.as_deref(), context: &context };
                let mut said = said(&raised, Some(&w.message), Vec::new());
                if let Some(scenario) = scenario {
                    said.sentence = trf("{plan}: {text}", &[("plan", scenario), ("text", &said.sentence)]);
                }
                said
            })
            .collect();
        Comparison { columns, results, assumptions, currency, real: result.real, paths, warnings }
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: ScenariosIntent) {
        self.refresh(shell);
        self.act(shell, intent);
        // What the change made is shown at once, not only at the next pass.
        self.refresh(shell);
    }

    fn act(&mut self, shell: &mut ShellModel, intent: ScenariosIntent) {
        match intent {
            ScenariosIntent::OpenTask(kind) => self.open_task(shell, kind),
            ScenariosIntent::EditTask(draft) => self.edit_task(draft),
            ScenariosIntent::ConfirmTask => self.confirm_task(shell),
            ScenariosIntent::CloseTask => self.close_task(),
            ScenariosIntent::Rename { id, .. } if !self.can_rename_or_copy(&id) => {
                self.refuse(self.what_if_limits().unwrap_or_default());
            }
            ScenariosIntent::Rename { id, name } => {
                self.rename(shell, &id, &name);
            }
            ScenariosIntent::AskDelete(id) => self.ask_delete(&id),
            ScenariosIntent::ConfirmDelete => self.confirm_delete(shell),
            ScenariosIntent::CancelDelete => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was deleted.").to_owned());
                }
            }
            ScenariosIntent::SetPaths(on) => self.paths = on,
            ScenariosIntent::RetirementAge { person, age } => {
                self.set_age(shell, &person, age);
            }
            ScenariosIntent::Spending(share) => {
                self.set_spending(shell, share);
            }
            ScenariosIntent::Return(shift) => {
                self.set_return(shell, shift);
            }
            ScenariosIntent::SurvivorShare(share) => {
                self.set_figure(shell, Assumption::SurvivorExpenseFactor, share);
            }
            ScenariosIntent::Figure(assumption, value) => {
                self.set_figure(shell, assumption, value);
            }
            ScenariosIntent::Decisions(edits) => {
                self.set_decisions(shell, edits);
            }
            ScenariosIntent::Dates { person, dates } => {
                self.set_dates(shell, &person, dates);
            }
        }
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &outcome.context)).collect();
                self.said.extend(outcome.announcements());
                self.problem = None;
                true
            }
            Err(reason) => {
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Shows why a draft or an edit was not sent, and announces it, since nothing else does: the shell toasts only a
    /// refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Makes a copy of plan `from` named `name`, through `clone_scenario`.
    pub(super) fn make_clone(&mut self, shell: &mut ShellModel, from: &str, name: &str) -> bool {
        let name = name.trim().to_owned();
        if name.is_empty() {
            self.refuse(tr("Give the new plan a name.").to_owned());
            return false;
        }
        let taken: Vec<&str> = self.scenarios().iter().map(|s| s.id.as_str()).collect();
        let id = new_id(&name, &taken);
        let household = self.household();
        let done = trf("Made {name}, a copy of {plan}.", &[("name", &name), ("plan", &self.name_of(from))]);
        let request = super::data::CloneScenario { household: &household, from, id: &id, name: &name };
        let outcome = commit(shell, self.reading.as_ref(), CLONE_SCENARIO, args(&request), &done);
        self.took(outcome)
    }

    /// Renames plan `id` through `rename_scenario`. Whether nothing stood in the way: a name it already has changes
    /// nothing and is no refusal.
    pub(super) fn rename(&mut self, shell: &mut ShellModel, id: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.refuse(tr("A plan needs a name. Nothing was changed.").to_owned());
            return false;
        }
        if self.name_of(id) == name {
            return true;
        }
        let household = self.household();
        let done = trf("Renamed {old} to {name}.", &[("old", &self.name_of(id)), ("name", name)]);
        let request = RenameScenario { household: &household, id, name };
        let outcome = commit(shell, self.reading.as_ref(), RENAME_SCENARIO, args(&request), &done);
        self.took(outcome)
    }

    /// Previews the deletion of scenario `id` in the session the screen reads (the copy, in the what-if mode), so nothing
    /// changes until it is confirmed (C5).
    fn ask_delete(&mut self, id: &str) {
        if let Some(limits) = self.what_if_limits() {
            self.refuse(limits);
            return;
        }
        let Some(reading) = &self.reading else { return };
        let name = self.name_of(id);
        let request = Remove { household: &reading.household.id, id, confirm: false };
        let preview =
            retirecraft_ops::call(&reading.session, DELETE_SCENARIO, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal =
                    PendingRemoval::of(DELETE_SCENARIO, id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some(removal);
                self.problem = None;
            }
            Err(error) => self.refuse(trf(
                "{name} can't be deleted: {message} ({code})",
                &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
            )),
        }
    }

    fn confirm_delete(&mut self, shell: &mut ShellModel) {
        let Some(removal) = self.removal.take() else { return };
        let household = self.household();
        let done = trf("Deleted {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), DELETE_SCENARIO, args(&request), &done);
        // The task that was about the plan is over with it: the hub shows the plans left.
        if self.took(outcome) {
            self.drop_task_of(&removal.id);
        }
    }

    /// Turns the shell's what-if mode on, if it is off, and reads the copy it shows: a slider's edit is held there.
    /// Whether the mode is on. The shell announces the mode starting, so the screen does not say it again.
    pub(super) fn turn_on_what_if(&mut self, shell: &mut ShellModel) -> bool {
        if !shell.what_if() {
            shell.apply(Intent::SetWhatIf(true));
            if !shell.what_if() {
                self.refuse(tr("The sliders need a plan to work on: add one first.").to_owned());
                return false;
            }
        }
        self.refresh(shell);
        true
    }

    /// Sets person `person`'s retirement age in the what-if mode. Whether nothing stood in the way.
    pub(super) fn set_age(&mut self, shell: &mut ShellModel, person: &str, age: u8) -> bool {
        if !self.turn_on_what_if(shell) {
            return false;
        }
        let Some(scenario) = self.current() else { return true };
        let household = self.household();
        let found = self.reading.as_ref().and_then(|r| r.household.people.iter().find(|p| p.id == person)).cloned();
        let (Some(policy), Some(who)) = (scenario.people.get(person).copied(), found) else {
            self.refuse(tr("This plan has no retirement for that person, so the slider can't set one.").to_owned());
            return false;
        };
        let year = who.birth.year.saturating_add(i32::from(age));
        let policy = PersonPolicyItem { retirement: Month { year, month: who.birth.month }, ..policy };
        if scenario.people.get(person) == Some(&policy) {
            return true;
        }
        let scenario = scenario.id.clone();
        let done = trf("{person} retires at {age}.", &[("person", &who.name), ("age", &age.to_string())]);
        let request = SetPolicy {
            household: &household,
            scenario: &scenario,
            kind: PolicyKind::Person,
            id: person,
            policy: args(&policy),
        };
        let outcome = commit(shell, self.reading.as_ref(), SET_POLICY, args(&request), &done);
        self.took(outcome)
    }

    /// Sets person `person`'s retirement month and life expectancy in the current plan through `set_policy`, the
    /// command the CLI and MCP use: in this plan only. Whether nothing stood in the way.
    pub(super) fn set_dates(&mut self, shell: &mut ShellModel, person: &str, dates: PersonPolicyItem) -> bool {
        let Some(scenario) = self.current() else { return true };
        if scenario.people.get(person) == Some(&dates) {
            return true;
        }
        let household = self.household();
        let name = self.people().into_iter().find(|(id, _)| id == person).map_or_else(|| person.to_owned(), |(_, n)| n);
        let done = trf(
            "Changed {name}'s retirement and life expectancy in {plan}.",
            &[("name", &name), ("plan", &scenario.name)],
        );
        let scenario = scenario.id.clone();
        let request = SetPolicy {
            household: &household,
            scenario: &scenario,
            kind: PolicyKind::Person,
            id: person,
            policy: args(&dates),
        };
        let outcome = commit(shell, self.reading.as_ref(), SET_POLICY, args(&request), &done);
        self.took(outcome)
    }

    /// Sets the spending in the what-if mode to `share` of the saved. Whether nothing stood in the way.
    pub(super) fn set_spending(&mut self, shell: &mut ShellModel, share: f64) -> bool {
        if !self.turn_on_what_if(shell) {
            return false;
        }
        let (Some(shown), Some(saved)) = (self.current().cloned(), self.saved_scenario().cloned()) else { return true };
        let expenses: Vec<_> =
            saved.streams.iter().filter(|s| s.direction == StreamDirection::Expense && s.annual_amount > 0.0).collect();
        if expenses.is_empty() {
            self.refuse(tr("This plan has no spending as saved, so the slider has nothing to scale.").to_owned());
            return false;
        }
        let household = self.household();
        let (mut warnings, mut fresh) = (Vec::new(), Vec::new());
        let mut said = None;
        for stream in expenses {
            // The rest of the stream is the copy's, so another held edit of it stays; one the copy no longer has is said.
            let Some(mut next) = shown.streams.iter().find(|s| s.id == stream.id).cloned() else {
                self.refuse(trf(
                    "The spending {name} is no longer in this plan, so the slider can't scale it.",
                    &[("name", &stream.name)],
                ));
                return false;
            };
            next.annual_amount = stream.annual_amount * share;
            if shown.streams.contains(&next) {
                continue;
            }
            let request = PutStream { household: &household, scenario: &shown.id, stream: &next };
            let done = trf("Spending set to {share} of the saved amount.", &[("share", &percent(share))]);
            match commit(shell, self.reading.as_ref(), UPDATE_STREAM, args(&request), &done) {
                Ok(outcome) => {
                    warnings.extend(outcome.warnings);
                    // The slider works only in the what-if mode, whose edits are held and return no warnings today.
                    fresh.extend(outcome.fresh);
                    said = Some(outcome.said);
                }
                // A refusal stops the slider at the stream refused: the ones before it stay held, and are shown.
                Err(reason) => {
                    self.took(Err(reason));
                    return false;
                }
            }
        }
        // One announcement for the slider, however many streams it scaled.
        if let Some(said) = said {
            let context = shell.screen_warning_context();
            return self.took(Ok(Outcome { said, warnings, fresh, context }));
        }
        true
    }

    /// Shifts the mean returns in the what-if mode to `shift` from the saved. Whether nothing stood in the way.
    pub(super) fn set_return(&mut self, shell: &mut ShellModel, shift: f64) -> bool {
        if !self.turn_on_what_if(shell) {
            return false;
        }
        let (Some(shown), Some(saved)) = (self.current().cloned(), self.saved_scenario().cloned()) else { return true };
        let assumptions =
            Assumptions { returns: saved.assumptions.returns.shifted(shift), ..shown.assumptions.clone() };
        if assumptions == shown.assumptions {
            return true;
        }
        let household = self.household();
        let request = SetAssumptions { household: &household, scenario: &shown.id, assumptions: &assumptions };
        let done = trf("Mean returns set {shift} against those saved.", &[("shift", &points_text(shift))]);
        let outcome = commit(shell, self.reading.as_ref(), SET_ASSUMPTIONS, args(&request), &done);
        self.took(outcome)
    }

    /// `assumptions` with `assumption` set to `value` as the user's own figure, or as the pack's cited default again when
    /// the default is typed back (§11.8), also over an equal value of the user's own. `None` when that changes nothing.
    pub fn with_figure(
        &self,
        assumptions: &Assumptions,
        assumption: Assumption,
        value: Option<f64>,
    ) -> Option<Assumptions> {
        let default = self.defaults().and_then(|d| d.of(assumption)).cloned();
        let pack = self.reading.as_ref().map(|r| r.household.jurisdiction.pack.clone()).unwrap_or_default();
        let a = assumptions;
        // The published figure typed over an equal figure of the user's own asks for its citation (§9.2).
        let cite = default
            .filter(|d| value.is_some_and(|v| (v - d.value).abs() <= 1e-12))
            .filter(|_| !matches!(a.source(assumption), super::data::Source::Cited { .. }));
        let pairs = assumption == Assumption::Correlation && a.pairs();
        // An empty field over a correlation for each pair, which the field can't show, leaves the pairs as they are.
        if pairs && value.is_none() {
            return None;
        }
        if a.value(assumption) == value && !pairs && cite.is_none() {
            return None;
        }
        let source =
            cite.map(|d| super::data::Source::Cited { pack, source: d.source.id, figures_year: d.source.figures_year });
        Some(a.with(assumption, value, source))
    }

    /// Sets one of the current plan's assumptions through `set_assumptions`, the rest as they are. Whether nothing stood
    /// in the way.
    fn set_figure(&mut self, shell: &mut ShellModel, assumption: Assumption, value: Option<f64>) -> bool {
        let Some(scenario) = self.current().cloned() else { return true };
        let Some(assumptions) = self.with_figure(&scenario.assumptions, assumption, value) else { return true };
        let done = figure_said(assumption, value, &scenario.name);
        self.set_assumptions(shell, &assumptions, &done)
    }

    /// Sets the current plan's assumptions whole through `set_assumptions`, saying `done`.
    pub(super) fn set_assumptions(&mut self, shell: &mut ShellModel, assumptions: &Assumptions, done: &str) -> bool {
        let Some(scenario) = self.current().cloned() else { return true };
        let household = self.household();
        let request = SetAssumptions { household: &household, scenario: &scenario.id, assumptions };
        let outcome = commit(shell, self.reading.as_ref(), SET_ASSUMPTIONS, args(&request), done);
        self.took(outcome)
    }

    /// Sets the current plan's pack decisions through `set_scenario_pack`: the pack as it is, with each of `edits`
    /// over it, a `null` taking its field out. Whether nothing stood in the way.
    pub(super) fn set_decisions(&mut self, shell: &mut ShellModel, edits: Vec<(String, serde_json::Value)>) -> bool {
        let Some(scenario) = self.current().cloned() else { return true };
        let pack = super::fields::merged(&scenario.pack, edits);
        if pack == scenario.pack || (scenario.pack.is_null() && pack.as_object().is_some_and(|p| p.is_empty())) {
            return true;
        }
        let household = self.household();
        let request = serde_json::json!({ "household": household, "scenario": scenario.id, "pack": pack });
        let done = trf("The country's rules for {plan} changed.", &[("plan", &scenario.name)]);
        let outcome = commit(shell, self.reading.as_ref(), SET_SCENARIO_PACK, request, &done);
        self.took(outcome)
    }

    /// Sets the current plan's moves whole through `set_moves`, saying `done`. Whether nothing stood in the way.
    pub(super) fn set_moves(&mut self, shell: &mut ShellModel, moves: &[RegionMoveData], done: &str) -> bool {
        let Some(scenario) = self.current().cloned() else { return true };
        let household = self.household();
        let request = SetMoves { household: &household, scenario: &scenario.id, moves };
        let outcome = commit(shell, self.reading.as_ref(), SET_MOVES, args(&request), done);
        self.took(outcome)
    }
}

/// A scenario's twelve figures as the shared assumption fields read them (#433): where each stands, by its saved source,
/// and the pack's cited default beside it.
pub struct PlanFigures<'a> {
    assumptions: &'a Assumptions,
    defaults: Option<&'a Defaults>,
}

impl Figures for PlanFigures<'_> {
    fn figure(&self, assumption: Assumption) -> Figure {
        let value = self.assumptions.value(assumption);
        match (self.assumptions.source(assumption), value) {
            (super::data::Source::Cited { .. }, Some(_)) => Figure::Cited,
            (_, Some(v)) => Figure::Entered(v),
            (_, None) => Figure::NotEntered,
        }
    }

    fn default_of(&self, assumption: Assumption) -> Option<&Cited> {
        self.defaults.and_then(|d| d.of(assumption))
    }

    fn value(&self, assumption: Assumption) -> Option<f64> {
        self.assumptions.value(assumption)
    }

    fn cited_id(&self, assumption: Assumption) -> Option<String> {
        match self.assumptions.source(assumption) {
            super::data::Source::Cited { source, .. } => Some(source.clone()),
            _ => None,
        }
    }

    fn pairs(&self) -> bool {
        self.assumptions.pairs()
    }
}

impl PlanFigures<'_> {
    /// Whether a figure stands other than where a new plan starts, by Create's rule (§11.3, #432): one of the user's
    /// own, or one the pack publishes left not entered. The fold then opens on its own, so the change is not hidden.
    pub fn valued(&self) -> bool {
        self.assumptions.pairs()
            || asked().any(|a| match self.figure(a) {
                Figure::Entered(_) => true,
                Figure::NotEntered => self.default_of(a).is_some(),
                Figure::Cited => false,
            })
    }

    /// [`Self::valued`] for the figures inside the fold only: inflation and the moderate return, which a plan's task asks
    /// above its fold, do not open it (#558).
    pub fn valued_inside(&self) -> bool {
        self.assumptions.pairs()
            || asked().filter(|a| !super::assumptions_view::is_basic(*a)).any(|a| match self.figure(a) {
                Figure::Entered(_) => true,
                Figure::NotEntered => self.default_of(a).is_some(),
                Figure::Cited => false,
            })
    }

    /// Whether the plan's single path grows at the rate as entered (`Arithmetic`, docs/07 §7.5).
    pub fn arithmetic(&self) -> bool {
        self.assumptions.deterministic_rate == super::data::DeterministicRate::Arithmetic
    }
}

/// What setting `assumption` to `value` in `scenario` says.
fn figure_said(assumption: Assumption, value: Option<f64>, scenario: &str) -> String {
    match (assumption, value) {
        (Assumption::SurvivorExpenseFactor, Some(share)) => trf(
            "Spending after the first death set to {share} in {plan}.",
            &[("share", &share_text(share)), ("plan", scenario)],
        ),
        (Assumption::SurvivorExpenseFactor, None) => {
            trf("Spending after the first death is not entered in {plan} now.", &[("plan", scenario)])
        }
        (_, Some(v)) => trf(
            "In {plan}, {figure} is now {value}.",
            &[("figure", &figure_name(assumption)), ("value", &shown(assumption, v)), ("plan", scenario)],
        ),
        (_, None) => {
            trf("In {plan}, {figure} is not entered now.", &[("figure", &figure_name(assumption)), ("plan", scenario)])
        }
    }
}

/// A share the user types, such as the survivor share, as a percentage rounded to one decimal and trimmed: `0.58` is
/// `58%` and `0.675` is `67.5%`. Not [`percent`], which floors, as a share of paths must not read higher than it is.
pub fn share_text(share: f64) -> String {
    rate_trimmed(share, 1)
}

/// The whole years from `birth` to `month`: the age someone born then is in that month.
pub fn age_at(birth: super::data::Birth, month: Month) -> u8 {
    let years = month.year - birth.year - i32::from(month.month < birth.month);
    u8::try_from(years.max(0)).unwrap_or(u8::MAX)
}

/// A scenario's spending each year, in plan-start money: its expense streams added up.
fn spending_of(scenario: &ScenarioItem) -> f64 {
    scenario.streams.iter().filter(|s| s.direction == StreamDirection::Expense).map(|s| s.annual_amount).sum()
}

/// A scenario's income streams each year, in plan-start money, added up.
fn income_of(scenario: &ScenarioItem) -> f64 {
    scenario.streams.iter().filter(|s| s.direction == StreamDirection::Income).map(|s| s.annual_amount).sum()
}

/// A shift of a rate in percentage points, with its sign.
pub fn points_text(shift: f64) -> String {
    let points = decimal((shift * 100.0).abs(), 1);
    if shift > 0.0 {
        trf("{points} points higher", &[("points", &points)])
    } else if shift < 0.0 {
        trf("{points} points lower", &[("points", &points)])
    } else {
        tr("unchanged").to_owned()
    }
}

/// A key result's value in words: a share as a percentage, an amount in the currency.
pub(super) fn result_text(key: &str, value: f64, currency: &str) -> String {
    if is_share(key) { percent(value) } else { money(currency, value, Style::NoMinor) }
}

/// How a key result differs from the first scenario's, in words: more, less or the same, never better or worse (R17).
fn difference_text(key: &str, difference: f64, currency: &str, first: &str) -> String {
    let size = if is_share(key) {
        trf("{points} points", &[("points", &decimal((difference * 100.0).abs(), 1))])
    } else {
        money(currency, difference.abs(), Style::NoMinor)
    };
    if difference > 0.0 {
        trf("{size} more than {first}", &[("size", &size), ("first", first)])
    } else if difference < 0.0 {
        trf("{size} less than {first}", &[("size", &size), ("first", first)])
    } else {
        trf("the same as {first}", &[("first", first)])
    }
}

/// A line of the assumptions compared: its label and each scenario's value in words; it differs when any value is not
/// the first's.
fn line(label: String, cells: Vec<String>) -> CompareLine {
    let differs = cells.iter().skip(1).any(|c| Some(c) != cells.first());
    let values = vec![None; cells.len()];
    CompareLine { label, cells, values, differs }
}

/// The assumptions and decisions of each scenario of `items`, side by side; a scenario the household no longer has
/// says so.
fn assumption_lines(household: &HouseholdData, items: &[Option<&ScenarioItem>], first: &str) -> Vec<CompareLine> {
    let missing = || tr("not in the household now").to_owned();
    let each = |f: &dyn Fn(&ScenarioItem) -> String| -> Vec<String> {
        items.iter().map(|item| item.map_or_else(missing, f)).collect()
    };
    let currency = household.currency.as_str();
    let amount = |v: f64| money(currency, v, Style::NoMinor);
    let mut lines = Vec::new();
    for person in &household.people {
        lines.push(line(
            trf("{person} retires", &[("person", &person.name)]),
            each(&|s: &ScenarioItem| {
                s.people.get(&person.id).map_or_else(
                    || tr("no retirement set").to_owned(),
                    |p| {
                        trf(
                            "{month}, at {age}",
                            &[
                                ("month", &month_text(p.retirement)),
                                ("age", &age_at(person.birth, p.retirement).to_string()),
                            ],
                        )
                    },
                )
            }),
        ));
        lines.push(line(
            trf("{person}'s life expectancy", &[("person", &person.name)]),
            each(&|s: &ScenarioItem| {
                s.people.get(&person.id).map_or_else(
                    || tr("not set").to_owned(),
                    |p| trf("age {age}", &[("age", &p.life_expectancy_age.to_string())]),
                )
            }),
        ));
    }
    lines.push(line(
        tr("Spending each year, in plan-start money").to_owned(),
        each(&|s: &ScenarioItem| amount(spending_of(s))),
    ));
    lines.push(line(
        tr("Income from streams each year, in plan-start money").to_owned(),
        each(&|s: &ScenarioItem| amount(income_of(s))),
    ));
    lines.push(line(tr("Inflation").to_owned(), each(&|s: &ScenarioItem| entered_rate(s.assumptions.inflation))));
    lines.push(line(
        tr("Mean yearly return, moderate allocation").to_owned(),
        each(&|s: &ScenarioItem| entered_rate(s.assumptions.returns.moderate)),
    ));
    lines.push(line(
        tr("Mean yearly returns of the other allocations").to_owned(),
        each(&|s: &ScenarioItem| {
            let r = s.assumptions.returns;
            [r.very_aggressive, r.aggressive, r.conservative, r.very_conservative]
                .iter()
                .map(|v| entered_rate(*v))
                .collect::<Vec<_>>()
                .join(", ")
        }),
    ));
    // The rest of the assumptions, said as the same as the first scenario's or not, so a difference is never hidden.
    // Inflation and the mean returns have lines of their own above, so they are left out of this one.
    let base = items.first().copied().flatten().map(|s| &s.assumptions);
    let same = trf("the same as {first}", &[("first", first)]);
    let cells: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, item)| match (item, base) {
            (None, _) => missing(),
            (Some(s), Some(base)) if i > 0 => {
                // Values are compared, not where they came from: the same figure, cited or typed, is the same.
                let rest = Assumptions {
                    returns: base.returns,
                    inflation: base.inflation,
                    sources: base.sources.clone(),
                    ..s.assumptions.clone()
                };
                if rest == *base { same.clone() } else { trf("differs from {first}", &[("first", first)]) }
            }
            (Some(_), _) => tr("as set").to_owned(),
        })
        .collect();
    // Each scenario after the first says whether it is the same as the first, so the line differs when one does not.
    let differs = cells.iter().skip(1).any(|c| *c != same);
    let values = vec![None; cells.len()];
    lines.push(CompareLine {
        label: tr("Spread of returns, survivor spending and the other assumptions").to_owned(),
        cells,
        values,
        differs,
    });
    lines.push(line(
        tr("How accounts are drawn").to_owned(),
        each(&|s: &ScenarioItem| match &s.drawdown {
            super::data::DrawdownData::Proportional => tr("in proportion to balances").to_owned(),
            super::data::DrawdownData::Phased(phases) => {
                let names: Vec<&str> = phases.iter().map(|p| p.name.as_str()).collect();
                trf(
                    "{count}: {names}",
                    &[
                        ("count", &trn(u64::try_from(phases.len()).unwrap_or(u64::MAX), "{n} phase", "{n} phases")),
                        ("names", &names.join(", ")),
                    ],
                )
            }
        }),
    ));
    let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    lines.push(line(
        tr("Conversions").to_owned(),
        each(&|s: &ScenarioItem| trn(count(s.conversions.len()), "{n} conversion", "{n} conversions")),
    ));
    lines.push(line(
        tr("Spending rule").to_owned(),
        each(&|s: &ScenarioItem| match s.spending_rule {
            super::data::SpendingRuleItem::None => tr("none").to_owned(),
            super::data::SpendingRuleItem::Guardrail { .. } => tr("a guardrail").to_owned(),
        }),
    ));
    lines.push(line(
        tr("Moves between regions").to_owned(),
        each(&|s: &ScenarioItem| {
            if s.moves.is_empty() {
                tr("none").to_owned()
            } else {
                s.moves.iter().map(|m| m.region.clone()).collect::<Vec<_>>().join(", ")
            }
        }),
    ));
    lines.push(line(
        tr("Annuity purchases").to_owned(),
        each(&|s: &ScenarioItem| trn(count(s.annuities.len()), "{n} purchase", "{n} purchases")),
    ));
    lines.push(line(
        tr("Its own events").to_owned(),
        each(&|s: &ScenarioItem| trn(count(s.events.len()), "{n} event", "{n} events")),
    ));
    lines.push(line(
        tr("Shared events it changes").to_owned(),
        each(&|s: &ScenarioItem| trn(count(s.event_overrides.len()), "{n} event", "{n} events")),
    ));
    lines
}

/// A rate, or "Not entered" for an assumption with none (docs/07 §11.8).
fn entered_rate(value: Option<f64>) -> String {
    value.map_or_else(|| tr("Not entered").to_owned(), rate)
}
