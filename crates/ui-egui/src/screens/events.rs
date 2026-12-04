//! The event editor's view model (docs/07 §5.9, §11.2 "Timeline", §11.7 C1): the household's shared events and the
//! current scenario's own, a draft for a new event, and the edits that change, override, detach and remove them. Plain
//! Rust: no egui. The view turns what the user does into an [`EventsIntent`], and [`EventsModel::apply`] carries it out
//! through the shell's one command path (C4, C5).
//!
//! **Shared and own.** A shared event is a fact every scenario holds; a change to it reaches every scenario. A scenario
//! changes a shared event only through its override (switched off, a moved start or end, its amounts scaled), or by
//! detaching it: the scenario then holds its own copy, and the shared event is switched off there, so later changes to
//! the shared event no longer reach it. The model reads the shared events twice: as stored (`list_events` without a
//! scenario), which is what an edit of the shared event starts from, so an override is never written into it; and as
//! the current scenario sees them, overrides applied, with its own events after them.
//!
//! Another screen that edits events (Income's annuity purchases) can hold an [`EventsModel`] of its own and show the
//! editor of `events_view` over it.

use super::common::{
    Names, Outcome, PendingRemoval, Reading, Stamp, commit, new_id, read_household, scenario_names, stamp, warning_text,
};
use serde::Serialize;

use super::data::{
    BoundaryData, Direction, EffectData, EventCategory, EventData, EventEndData, EventOverrideData, EventRow,
    EventScope, EventsResult, Growth, ListEvents, MilestoneData, MilestonesResult, OfEvent, OfScenario, PutEvent,
    RemovalPreview, RemoveEvent, SetOverride, SpendingClass, WhoData, args,
};
use crate::format::label_text;
use crate::i18n::{tr, tr_text, trf};
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::events::{
    ADD_EVENT, CLEAR_EVENT_OVERRIDE, DETACH_EVENT, LIST_EVENTS, REMOVE_EVENT, SET_EVENT_OVERRIDE, UPDATE_EVENT,
};
use retirecraft_ops::queries::LIST_MILESTONES;

/// Which event: where it lives and its id. A detached event has the shared event's id in the scenario's own list, so
/// the id alone does not say which.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventKey {
    /// Where it lives.
    pub scope: EventScope,
    /// Its id.
    pub id: String,
}

impl EventKey {
    /// The key of `row`.
    pub fn of(row: &EventRow) -> EventKey {
        EventKey { scope: row.scope, id: row.event.id.clone() }
    }
}

/// The kinds of income a new event's form offers by name: a few of the core's characters (§6.1), each written as its
/// name, which is how the core reads it. Not a mirror of the core's type: an event read back keeps its character as
/// text ([`super::data::CharacterCode`]).
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum Character {
    /// Pay from work.
    Earnings,
    /// Rent, net of costs.
    Rental,
    /// An inheritance or gift received.
    Windfall,
    /// Income that is free of tax.
    TaxFree,
}

impl Character {
    /// The code the core reads.
    pub fn code(self) -> super::data::CharacterCode {
        serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }
}

/// What a new event does, as its form offers it: nothing yet, or one amount in or out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewEffect {
    /// Nothing: a date for other things to be anchored to.
    Nothing,
    /// Spending each year while it lasts.
    Spending,
    /// Income each year while it lasts.
    Income,
    /// One payment out at its start.
    PaymentOut,
    /// One amount in at its start.
    MoneyIn,
}

impl NewEffect {
    /// Every choice, in the order the form lists them.
    pub const ALL: [NewEffect; 5] =
        [NewEffect::Nothing, NewEffect::Spending, NewEffect::Income, NewEffect::PaymentOut, NewEffect::MoneyIn];

    /// Whether it is an amount each year, which needs an end.
    pub fn yearly(self) -> bool {
        matches!(self, NewEffect::Spending | NewEffect::Income)
    }

    /// The characters a form offers for it, the first the one it starts at; none when what it is plays no part.
    pub fn characters(self) -> &'static [Character] {
        match self {
            NewEffect::Income => &[Character::Earnings, Character::Rental, Character::TaxFree],
            NewEffect::MoneyIn => &[Character::Windfall, Character::Earnings, Character::TaxFree],
            NewEffect::Nothing | NewEffect::Spending | NewEffect::PaymentOut => &[],
        }
    }
}

/// A new event, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct EventDraft {
    /// Shared by every scenario, or the current scenario's own.
    pub scope: EventScope,
    /// Its name.
    pub name: String,
    /// Its group.
    pub category: EventCategory,
    /// The person or dependant it is about.
    pub about: Option<WhoData>,
    /// When it starts.
    pub start: BoundaryData,
    /// When it ends; `None` for a single moment.
    pub end: Option<EventEndData>,
    /// What it does.
    pub effect: NewEffect,
    /// The amount: yearly for spending or income, once for a payment or money in.
    pub amount: Option<f64>,
    /// What money in is, for tax.
    pub character: Character,
    /// Whether a one-off amount is in today's money, raised with prices to its date.
    pub real: bool,
    /// The account money in goes to, or a payment comes from.
    pub account: Option<String>,
    /// A note.
    pub note: String,
}

impl EventDraft {
    /// A draft of an event living in `scope`, starting at the start of the plan, a single moment that does nothing.
    pub fn new(scope: EventScope) -> EventDraft {
        EventDraft {
            scope,
            name: String::new(),
            category: EventCategory::Other,
            about: None,
            start: BoundaryData::PlanStart,
            end: None,
            effect: NewEffect::Nothing,
            amount: None,
            character: Character::Earnings,
            real: true,
            account: None,
            note: String::new(),
        }
    }

    /// The event the draft makes, with the id `id`; or what the draft still needs, in words.
    ///
    /// # Errors
    /// The draft has no name, no amount for its effect, no end for a yearly amount, or no account for money in.
    pub fn event(&self, id: String) -> Result<EventData, String> {
        if self.name.trim().is_empty() {
            return Err(tr("Give the event a name.").to_owned());
        }
        let amount = match (self.effect, self.amount) {
            (NewEffect::Nothing, _) => 0.0,
            (_, Some(amount)) => amount,
            (_, None) => return Err(tr("Type the amount.").to_owned()),
        };
        if self.effect.yearly() && self.end.is_none() {
            return Err(tr("An amount each year needs an end: choose when the event ends.").to_owned());
        }
        let character = if self.effect.characters().contains(&self.character) {
            self.character
        } else {
            self.effect.characters().first().copied().unwrap_or(Character::Earnings)
        };
        let flow = |direction| EffectData::Flow {
            direction,
            annual_amount: amount,
            growth: Growth::Inflation { floor: None, cap: None },
            class: SpendingClass::Essential,
            character: character.code(),
            counterparty: None,
        };
        let lump = |direction, account: Option<String>| EffectData::LumpSum {
            direction,
            amount,
            real: self.real,
            character: character.code(),
            account,
            counterparty: None,
        };
        let effects = match self.effect {
            NewEffect::Nothing => Vec::new(),
            NewEffect::Spending => vec![flow(Direction::Expense)],
            NewEffect::Income => vec![flow(Direction::Income)],
            NewEffect::PaymentOut => vec![lump(Direction::Expense, self.account.clone())],
            NewEffect::MoneyIn => match &self.account {
                Some(account) => vec![lump(Direction::Income, Some(account.clone()))],
                None => return Err(tr("Choose the account the money goes to.").to_owned()),
            },
        };
        Ok(EventData {
            id,
            name: self.name.trim().to_owned(),
            category: self.category,
            about: self.about.clone(),
            start: self.start.clone(),
            end: self.end.clone(),
            effects,
            note: self.note.clone(),
        })
    }
}

/// Something the user asked of the event editor.
#[derive(Clone, Debug, PartialEq)]
pub enum EventsIntent {
    /// Show an event.
    Select(EventKey),
    /// Open the form for a new event living in a scope.
    OpenAdd(EventScope),
    /// Close the form, dropping its draft.
    CloseAdd,
    /// The new event's draft changed.
    EditNew(EventDraft),
    /// Add the new event.
    Add,
    /// A setting of the event shown was committed: the whole event as it is to be. For a shared event this is the
    /// event as stored, which every scenario shares.
    Update(EventData),
    /// The current scenario's override of the shared event shown, whole, as it is to be.
    SetOverride(EventOverrideData),
    /// Drop the current scenario's override of the shared event shown.
    ClearOverride,
    /// Make the shared event shown the current scenario's own.
    Detach,
    /// Ask to remove the event shown: its preview first.
    AskRemove,
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
}

/// The event editor's state.
#[derive(Default)]
pub struct EventsModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    scenario: Option<String>,
    shared: Vec<EventData>,
    rows: Vec<EventRow>,
    milestones: Vec<MilestoneData>,
    error: Option<String>,
    selected: Option<EventKey>,
    new: Option<EventDraft>,
    removal: Option<(PendingRemoval, EventKey)>,
    problem: Option<String>,
    warnings: Vec<String>,
    said: Vec<String>,
    revision: u64,
    asked: u64,
}

impl EventsModel {
    /// Reads the events again when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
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
        let household = reading.household.id.clone();
        let list = |scenario: Option<&str>| {
            retirecraft_ops::call(&reading.session, LIST_EVENTS, args(&ListEvents { household: &household, scenario }))
                .and_then(read::<EventsResult>)
        };
        let listed = list(None).and_then(|shared| Ok((shared, list(self.scenario.as_deref())?)));
        match listed {
            Ok((shared, rows)) => {
                self.shared = shared.events.into_iter().map(|r| r.event).collect();
                self.rows = rows.events;
                self.error = None;
            }
            Err(error) => {
                self.shared.clear();
                self.rows.clear();
                self.error = Some(trf(
                    "The events could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
        // The milestones name the points an event can be anchored to; without them the anchors are still listed by
        // code, so a failure here is not the editor's error.
        self.milestones = self
            .scenario
            .as_deref()
            .and_then(|scenario| {
                retirecraft_ops::call(
                    &reading.session,
                    LIST_MILESTONES,
                    args(&OfScenario { household: &household, scenario }),
                )
                .and_then(read::<MilestonesResult>)
                .ok()
            })
            .map(|m| m.milestones)
            .unwrap_or_default();
        if !self.selected.as_ref().is_some_and(|key| self.row(key).is_some()) {
            self.selected = self.rows.first().map(EventKey::of);
        }
        self.reading = Some(reading);
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the events could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The current scenario's id.
    pub fn scenario(&self) -> Option<&str> {
        self.scenario.as_deref()
    }

    /// The current scenario's name.
    pub fn scenario_name(&self) -> String {
        let id = self.scenario.clone().unwrap_or_default();
        self.reading.as_ref().and_then(|r| scenario_names(&r.household).get(&id).cloned()).unwrap_or(id)
    }

    /// The events as the current scenario sees them: the shared ones, overrides applied, then its own.
    pub fn rows(&self) -> &[EventRow] {
        &self.rows
    }

    /// The shared events as stored, with no scenario's override.
    pub fn shared(&self) -> &[EventData] {
        &self.shared
    }

    /// The pack's milestones in the current scenario.
    pub fn milestones(&self) -> &[MilestoneData] {
        &self.milestones
    }

    /// The row of `key`.
    pub fn row(&self, key: &EventKey) -> Option<&EventRow> {
        self.rows.iter().find(|r| EventKey::of(r) == *key)
    }

    /// The event shown.
    pub fn selected(&self) -> Option<&EventKey> {
        self.selected.as_ref()
    }

    /// The row of the event shown.
    pub fn selected_row(&self) -> Option<&EventRow> {
        self.selected.as_ref().and_then(|key| self.row(key))
    }

    /// The event shown as its editor edits it: a shared event as stored, which every scenario shares; a scenario's own
    /// as it is.
    pub fn editable(&self) -> Option<&EventData> {
        let key = self.selected.as_ref()?;
        match key.scope {
            EventScope::Household => self.shared.iter().find(|e| e.id == key.id),
            EventScope::Scenario => self.row(key).map(|r| &r.event),
        }
    }

    /// The form open for a new event.
    pub fn new_event(&self) -> Option<&EventDraft> {
        self.new.as_ref()
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref().map(|(removal, _)| removal)
    }

    /// A problem with a draft or an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The names a point in the plan is written with: people, dependants, debts, events and milestones.
    pub fn names(&self) -> Names {
        let mut names = Names::default();
        let currency = self.currency().to_owned();
        if let Some(reading) = &self.reading {
            let h = &reading.household;
            names.people.extend(h.people.iter().map(|p| (p.id.clone(), p.name.clone())));
            names.people.extend(h.dependants.iter().map(|d| (d.id.clone(), d.name.clone())));
            names.debts.extend(h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())));
        }
        names.events.extend(self.shared.iter().map(|e| (e.id.clone(), e.name.clone())));
        names.events.extend(self.rows.iter().map(|r| (r.event.id.clone(), r.event.name.clone())));
        names
            .milestones
            .extend(self.milestones.iter().map(|m| ((m.who.clone(), m.code.clone()), label_text(&m.label, &currency))));
        names
    }

    /// Shows the event with id `id` as the current scenario has it: its own copy when it has one, else the shared one.
    /// `false` when the scenario has no event of that id.
    pub fn open(&mut self, shell: &mut ShellModel, id: &str) -> bool {
        self.refresh(shell);
        let found = self
            .rows
            .iter()
            .filter(|r| r.event.id == id)
            .max_by_key(|r| (r.enabled, r.scope == EventScope::Scenario))
            .map(EventKey::of);
        match found {
            Some(key) => {
                self.apply(shell, EventsIntent::Select(key));
                true
            }
            None => false,
        }
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: EventsIntent) {
        self.refresh(shell);
        match intent {
            EventsIntent::Select(key) => {
                if self.selected.as_ref() != Some(&key) {
                    self.selected = Some(key);
                    self.problem = None;
                    // The fields show the new event's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            EventsIntent::OpenAdd(scope) => {
                self.new = Some(EventDraft::new(scope));
                self.problem = None;
            }
            EventsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            EventsIntent::EditNew(draft) => self.new = Some(draft),
            EventsIntent::Add => self.add(shell),
            EventsIntent::Update(event) => self.update(shell, &event),
            EventsIntent::SetOverride(over) => self.set_override(shell, &over),
            EventsIntent::ClearOverride => self.clear_override(shell),
            EventsIntent::Detach => self.detach(shell),
            EventsIntent::AskRemove => self.ask_remove(),
            EventsIntent::ConfirmRemove => self.confirm_remove(shell),
            EventsIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// The scenario a scope's edit names: the current one for a scenario's own event, none for a shared one.
    fn scope_scenario(&self, scope: EventScope) -> Result<Option<String>, String> {
        match (scope, &self.scenario) {
            (EventScope::Household, _) => Ok(None),
            (EventScope::Scenario, Some(id)) => Ok(Some(id.clone())),
            (EventScope::Scenario, None) => {
                Err(tr("The household has no scenario, so an event can't be made a scenario's own.").to_owned())
            }
        }
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                self.warnings = outcome.warnings.iter().map(warning_text).collect();
                self.said.push(outcome.said);
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again, so it shows only
                // what is held.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    fn add(&mut self, shell: &mut ShellModel) {
        let Some(draft) = self.new.clone() else { return };
        let scenario = match self.scope_scenario(draft.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let mut taken: Vec<&str> = self.shared.iter().map(|e| e.id.as_str()).collect();
        taken.extend(self.rows.iter().map(|r| r.event.id.as_str()));
        let id = new_id(&draft.name, &taken);
        let event = match draft.event(id) {
            Ok(event) => event,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let household = self.household();
        let done = match draft.scope {
            EventScope::Household => trf("Added the shared event {name}.", &[("name", &event.name)]),
            EventScope::Scenario => trf(
                "Added the event {name} to {scenario} only.",
                &[("name", &event.name), ("scenario", &self.scenario_name())],
            ),
        };
        let request =
            PutEvent { household: &household, scope: draft.scope, scenario: scenario.as_deref(), event: &event };
        let outcome = commit(shell, self.reading.as_ref(), ADD_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(EventKey { scope: draft.scope, id: event.id });
        }
    }

    fn update(&mut self, shell: &mut ShellModel, event: &EventData) {
        let Some(key) = self.selected.clone() else { return };
        if self.editable() == Some(event) {
            return;
        }
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let household = self.household();
        let done = match key.scope {
            EventScope::Household => {
                trf("Changed the shared event {name} in every scenario.", &[("name", &event.name)])
            }
            EventScope::Scenario => trf(
                "Changed the event {name} in {scenario}.",
                &[("name", &event.name), ("scenario", &self.scenario_name())],
            ),
        };
        let request = PutEvent { household: &household, scope: key.scope, scenario: scenario.as_deref(), event };
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_EVENT, args(&request), &done);
        self.took(outcome);
    }

    /// The shared event shown and the current scenario, for an override or a detach; else why there are none.
    fn shared_in_scenario(&self) -> Result<(String, String, String), String> {
        let scenario = self.scenario.clone().ok_or_else(|| {
            tr("The household has no scenario, so a shared event can't be changed in one.").to_owned()
        })?;
        match &self.selected {
            Some(EventKey { scope: EventScope::Household, id }) => {
                let name = self.shared.iter().find(|e| &e.id == id).map_or_else(|| id.clone(), |e| e.name.clone());
                Ok((scenario, id.clone(), name))
            }
            _ => Err(tr("Only a shared event has a scenario's override.").to_owned()),
        }
    }

    fn set_override(&mut self, shell: &mut ShellModel, over: &EventOverrideData) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        if self.selected_row().and_then(|r| r.over.as_ref()) == Some(over) {
            return;
        }
        let household = self.household();
        let done = trf("Changed {name} in {scenario} only.", &[("name", &name), ("scenario", &self.scenario_name())]);
        let request = SetOverride { household: &household, scenario: &scenario, event: &id, over };
        let outcome = commit(shell, self.reading.as_ref(), SET_EVENT_OVERRIDE, args(&request), &done);
        self.took(outcome);
    }

    fn clear_override(&mut self, shell: &mut ShellModel) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let household = self.household();
        let done = trf(
            "{name} in {scenario} is the shared event again.",
            &[("name", &name), ("scenario", &self.scenario_name())],
        );
        let request = OfEvent { household: &household, scenario: &scenario, event: &id };
        let outcome = commit(shell, self.reading.as_ref(), CLEAR_EVENT_OVERRIDE, args(&request), &done);
        self.took(outcome);
    }

    fn detach(&mut self, shell: &mut ShellModel) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let household = self.household();
        let done = trf(
            "{name} is now {scenario}'s own: later changes to the shared event don't reach it there.",
            &[("name", &name), ("scenario", &self.scenario_name())],
        );
        let request = OfEvent { household: &household, scenario: &scenario, event: &id };
        let outcome = commit(shell, self.reading.as_ref(), DETACH_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.selected = Some(EventKey { scope: EventScope::Scenario, id });
            self.revision += 1;
        }
    }

    /// Previews the removal of the event shown in the session the screen reads (the copy, in the what-if mode), so
    /// nothing changes until it is confirmed (C5).
    fn ask_remove(&mut self) {
        let (Some(reading), Some(key)) = (&self.reading, self.selected.clone()) else { return };
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let name = self.editable().map_or_else(|| key.id.clone(), |e| e.name.clone());
        let request = RemoveEvent {
            household: &reading.household.id,
            scope: key.scope,
            scenario: scenario.as_deref(),
            id: &key.id,
            confirm: false,
        };
        let preview =
            retirecraft_ops::call(&reading.session, REMOVE_EVENT, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal =
                    PendingRemoval::of(REMOVE_EVENT, &key.id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some((removal, key));
                self.problem = None;
            }
            Err(error) => {
                self.problem = Some(trf(
                    "{name} can't be removed: {message} ({code})",
                    &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    fn confirm_remove(&mut self, shell: &mut ShellModel) {
        let Some((removal, key)) = self.removal.take() else { return };
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = RemoveEvent {
            household: &household,
            scope: key.scope,
            scenario: scenario.as_deref(),
            id: &key.id,
            confirm: true,
        };
        let outcome = commit(shell, self.reading.as_ref(), REMOVE_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.selected = None;
        }
    }
}

/// An event's group in words.
pub fn category_name(category: EventCategory) -> &'static str {
    match category {
        EventCategory::Education => tr("Education"),
        EventCategory::Care => tr("Care"),
        EventCategory::Work => tr("Work"),
        EventCategory::Home => tr("Home"),
        EventCategory::Debt => tr("Debt"),
        EventCategory::Gift => tr("Gift"),
        EventCategory::Inheritance => tr("Inheritance"),
        EventCategory::Other => tr("Other"),
    }
}

/// What a new event does, in words.
pub fn new_effect_name(effect: NewEffect) -> &'static str {
    match effect {
        NewEffect::Nothing => tr("Nothing yet: a date to anchor other things to"),
        NewEffect::Spending => tr("Spending each year while it lasts"),
        NewEffect::Income => tr("Income each year while it lasts"),
        NewEffect::PaymentOut => tr("One payment out at its start"),
        NewEffect::MoneyIn => tr("One amount in at its start"),
    }
}

/// What income is, in words.
pub fn character_name(character: Character) -> &'static str {
    match character {
        Character::Earnings => tr("Pay from work"),
        Character::Rental => tr("Rent, net of costs"),
        Character::Windfall => tr("An inheritance or gift"),
        Character::TaxFree => tr("Income free of tax"),
    }
}

/// An event's end in words.
pub fn end_words(end: Option<&EventEndData>, names: &Names) -> String {
    match end {
        None => tr("a single moment").to_owned(),
        Some(EventEndData::For { months }) => {
            let months = crate::i18n::trn(u64::from(*months), "{n} month", "{n} months");
            trf("lasts {months}", &[("months", &months)])
        }
        Some(EventEndData::Until(boundary)) => {
            trf("until {point}", &[("point", &super::common::boundary_words(boundary, names))])
        }
    }
}
