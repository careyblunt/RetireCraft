//! "Stop saving from…" in "Try a change" (issue #558, docs/07 §11.2): the plan as it would run if every contribution
//! stopped from a month. Plain Rust: no egui.
//!
//! **The change.** One event of the current plan with a [`EffectData::ScaleContribution`] of factor 0 for each account
//! that has a recurring contribution, starting at the month chosen and with no end. It is an `add_event` edit in the
//! plan's own scope, held by the shell's what-if mode like a slider's edit (C4): nothing is saved unless the held edits
//! are kept as a new plan. Choosing another month is an `update_event` of the same event and clearing it a
//! `remove_event`, so Undo and Redo of the what-if step through them like any other edit.
//!
//! **No new operation.** The edit is the registry's own `add_event` (and `update_event`, `remove_event`), which
//! `what_if` takes in its `edits`: the CLI and the MCP server send exactly [`event_edit`]'s `{op, args}` with no
//! interface in between (rule 14).
//!
//! **What the effect does** (`ScaleContribution`, #50). It scales the member's own contributions: a factor of 0 stops
//! them and the employer's match, which follows them. It does not scale what the employer pays whatever the member
//! pays (a fixed share of earnings), nor a one-time contribution. [`Facts`] holds which of these the plan has, so the
//! lines say only what is true of this plan.
//!
//! **The surplus rule** (docs/07 §7.7). Money no longer saved is leftover income. The plan's rule either counts it as
//! spent, or from a point on reinvests it into an account, which saves it again from that point. [`Surplus`] says
//! which, and [`Facts::lines`] says so.
//!
//! Wording (R17): the lines describe what is shown and never advise.

use super::common::{Names, Reading, boundary_words, commit, people_names, read_household};
use super::data::{
    AccountItem, Boundary, EffectData, EventCategory, EventData, EventScope, EventsResult, HouseholdData, ListEvents,
    PutEvent, RemoveEvent, ScenarioItem, args,
};
use crate::format::month_text;
use crate::i18n::{tr, trf};
use crate::shell::model::HeldEdit;
use crate::shell::results::{Month, read};
use crate::shell::{Intent, ShellModel};
use retirecraft_ops::events::{ADD_EVENT, LIST_EVENTS, REMOVE_EVENT, UPDATE_EVENT};

/// The id of the event that holds the change. It has an underscore, which an id made from a name never has
/// ([`super::common::new_id`] writes lower case letters, digits and dashes), so no event the user names can have it.
pub const EVENT_ID: &str = "stop_saving";

/// What the plan's surplus rule does with money that is no longer saved.
#[derive(Clone, Debug, PartialEq)]
pub enum Surplus {
    /// Leftover income counts as spent.
    Spent,
    /// From a point on, leftover income is reinvested, which saves it again from there.
    Reinvested {
        /// The point, in words.
        from: String,
        /// The account it goes to, by name; `None` when the plan names none and the first taxable account takes it.
        into: Option<String>,
    },
}

/// What is true of the current plan that the change and its lines depend on.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// The accounts with a recurring contribution: the ones the change stops, as `(id, name)`.
    pub accounts: Vec<(String, String)>,
    /// Whether any of them has an employer match.
    pub match_stops: bool,
    /// Whether any account at all has an employer share paid whatever the member pays, which goes on.
    pub fixed_employer_goes_on: bool,
    /// Whether any account has a one-time contribution, which goes on.
    pub one_time_goes_on: bool,
    /// What the plan's surplus rule does.
    pub surplus: Surplus,
}

impl Facts {
    /// The facts of `scenario` in `household`.
    pub fn of(household: &HouseholdData, scenario: &ScenarioItem) -> Facts {
        let name_of = |id: &str| household.accounts.iter().find(|a| a.id == id).map(|a: &AccountItem| a.name.clone());
        let mut facts = Facts {
            accounts: Vec::new(),
            match_stops: false,
            fixed_employer_goes_on: false,
            one_time_goes_on: scenario.accounts.values().any(|p| !p.one_time.is_empty()),
            surplus: Surplus::Spent,
        };
        // The household's own order of accounts, so the effects come out the same each time.
        for account in &household.accounts {
            let Some(policy) = scenario.accounts.get(&account.id) else { continue };
            let employer = policy.employer.as_ref();
            // An employer's fixed share goes on whether or not the member pays: every account counts.
            facts.fixed_employer_goes_on |= employer.is_some_and(|e| e.fixed_percent > 0.0);
            if policy.contributions.is_empty() {
                continue;
            }
            facts.accounts.push((account.id.clone(), account.name.clone()));
            facts.match_stops |= employer.is_some_and(|e| e.tiers.iter().any(|t| t.match_percent > 0.0));
        }
        if let Some(from) = &scenario.assumptions.sweep_surplus_from {
            let names = Names::with_people(people_names(household));
            facts.surplus = Surplus::Reinvested {
                from: boundary_words(from, &names),
                into: scenario.assumptions.reinvest_into.as_deref().and_then(name_of),
            };
        }
        facts
    }

    /// Whether the plan has a contribution to stop. Without one the change would do nothing, so none is offered.
    pub fn offered(&self) -> bool {
        !self.accounts.is_empty()
    }

    /// The sentence that says there is nothing to stop (rule 15).
    pub fn none_to_stop() -> String {
        tr("This plan has no contributions to stop, so there is no change to show here.").to_owned()
    }

    /// The sentence for a plan with nothing to stop: with an employer's fixed share it says that the plan has none of
    /// its own to stop and that the share goes on, since saying there are no contributions would not be true.
    pub fn none_line(&self) -> String {
        if self.fixed_employer_goes_on {
            tr("This plan has no contributions of its own to stop, so there is no change to show here. What an employer pays whatever the member pays goes on.").to_owned()
        } else {
            Facts::none_to_stop()
        }
    }

    /// Whether the stop `event` holds covers exactly the accounts that have a contribution now.
    pub fn covers(&self, event: &EventData) -> bool {
        let held: std::collections::BTreeSet<&str> = event
            .effects
            .iter()
            .filter_map(|e| match e {
                EffectData::ScaleContribution { account, .. } => Some(account.as_str()),
                _ => None,
            })
            .collect();
        let now: std::collections::BTreeSet<&str> = self.accounts.iter().map(|(id, _)| id.as_str()).collect();
        held == now
    }

    /// What the change shows, in one sentence (R17).
    pub fn describe() -> String {
        tr("Shows the plan if every contribution stops from the month chosen.").to_owned()
    }

    /// The lines to say beside the control: what it shows, what stops with the contributions and what the plan's surplus
    /// rule does with the money no longer saved. Empty when nothing is offered.
    pub fn lines(&self) -> Vec<String> {
        if !self.offered() {
            return Vec::new();
        }
        let mut lines = vec![Facts::describe()];
        let mut employer = Vec::new();
        if self.match_stops {
            employer.push(tr("The employer's match stops with them."));
        }
        if self.fixed_employer_goes_on {
            employer.push(tr("What an employer pays whatever the member pays goes on."));
        }
        if self.one_time_goes_on {
            employer.push(tr("One-time contributions are not changed."));
        }
        if !employer.is_empty() {
            lines.push(employer.join(" "));
        }
        lines.push(self.surplus_line());
        lines
    }

    /// What the plan's surplus rule does with the money no longer saved.
    pub fn surplus_line(&self) -> String {
        match &self.surplus {
            Surplus::Spent => tr(
                "Money no longer saved is leftover income, which this plan's surplus rule counts as spent, so it is not saved elsewhere.",
            )
            .to_owned(),
            Surplus::Reinvested { from, into: Some(into) } => trf(
                "Money no longer saved is leftover income. From {from} this plan's surplus rule reinvests leftover income into {account}, which saves it again from then; before that it counts as spent.",
                &[("from", from), ("account", into)],
            ),
            Surplus::Reinvested { from, into: None } => trf(
                "Money no longer saved is leftover income. From {from} this plan's surplus rule reinvests leftover income into the first taxable account, which saves it again from then; before that it counts as spent.",
                &[("from", from)],
            ),
        }
    }

    /// The event that stops every contribution from `from`; `None` when there is none to stop.
    pub fn event(&self, from: Month) -> Option<EventData> {
        if !self.offered() {
            return None;
        }
        Some(EventData {
            id: EVENT_ID.to_owned(),
            name: tr("Stop saving").to_owned(),
            category: EventCategory::Other,
            about: None,
            start: Boundary::Date(from),
            end: None,
            effects: self
                .accounts
                .iter()
                .map(|(id, _)| EffectData::ScaleContribution { account: id.clone(), factor: 0.0 })
                .collect(),
            note: String::new(),
        })
    }
}

/// The edit that stops saving from `from` in plan `scenario` of household `household`, as `what_if` takes it in its
/// `edits`: `add_event` with the event, or `update_event` when `replacing` the change already held. `None` when `facts`
/// has no contribution to stop.
pub fn event_edit(household: &str, scenario: &str, facts: &Facts, from: Month, replacing: bool) -> Option<HeldEdit> {
    let event = facts.event(from)?;
    let request = PutEvent { household, scope: EventScope::Scenario, scenario: Some(scenario), event: &event };
    Some(HeldEdit { op: (if replacing { UPDATE_EVENT } else { ADD_EVENT }).to_owned(), args: args(&request) })
}

/// The edit that takes the change back.
pub fn clear_edit(household: &str, scenario: &str) -> HeldEdit {
    let request =
        RemoveEvent { household, scope: EventScope::Scenario, scenario: Some(scenario), id: EVENT_ID, confirm: true };
    HeldEdit { op: REMOVE_EVENT.to_owned(), args: args(&request) }
}

/// Whether `event` is this change's own: its id, no end, a dated start, and nothing but factor-0 contribution scalings.
/// An event with the id that is anything else is the user's.
pub fn is_stop(event: &EventData) -> bool {
    event.id == EVENT_ID
        && event.end.is_none()
        && matches!(event.start, Boundary::Date(_))
        && !event.effects.is_empty()
        && event
            .effects
            .iter()
            .all(|e| matches!(e, EffectData::ScaleContribution { factor, .. } if factor.abs() < f64::EPSILON))
}

/// The change's place in the plan as shown: the facts, the stop the plan holds (on the what-if copy, a held one, or one
/// a kept plan has) and an event of another kind that has the stop's id.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// What is true of the plan.
    pub facts: Facts,
    /// The stop the plan holds.
    pub stop: Option<EventData>,
    /// An event with the stop's id that is not a stop.
    pub clash: Option<EventData>,
}

impl State {
    /// The month the plan stops saving from.
    pub fn month(&self) -> Option<Month> {
        match self.stop.as_ref()?.start {
            Boundary::Date(month) => Some(month),
            _ => None,
        }
    }

    /// Whether the stop the plan holds leaves out an account that has a contribution now, or names one that has none.
    pub fn stale(&self) -> bool {
        self.stop.as_ref().is_some_and(|stop| !self.facts.covers(stop))
    }

    /// Why the change can't be held beside the user's event that has its id, naming it and pointing to Events.
    pub fn clash_text(&self) -> Option<String> {
        let event = self.clash.as_ref()?;
        Some(trf(
            "This plan has an event called {name} that this change can't be held beside. Change or remove it on Events first.",
            &[("name", &event.name)],
        ))
    }
}

/// The state of plan `scenario` of household `household` in `reading`, which is the what-if copy in the mode; `None`
/// when the plan is not in it.
pub fn state(reading: &Reading, household: &str, scenario: &str) -> Option<State> {
    let item = reading.household.scenarios.iter().find(|s| s.id == scenario)?;
    let mut state = State { facts: Facts::of(&reading.household, item), stop: None, clash: None };
    let request = ListEvents { household, scenario: Some(scenario) };
    let listed = retirecraft_ops::call(&reading.session, LIST_EVENTS, args(&request)).and_then(read::<EventsResult>);
    for row in listed.map(|l| l.events).unwrap_or_default() {
        if row.event.id != EVENT_ID {
            continue;
        }
        if row.scope == EventScope::Scenario && is_stop(&row.event) {
            state.stop = Some(row.event);
        } else {
            state.clash = Some(row.event);
        }
    }
    Some(state)
}

/// The household and plan the shell works on: the plan the what-if mode works on, else the current one.
fn place(shell: &ShellModel) -> Option<(String, String)> {
    let plan = shell.what_if_base().or_else(|| shell.scenario())?;
    Some((shell.household()?.to_owned(), plan.to_owned()))
}

/// The state of the plan the shell shows now.
pub fn state_of(shell: &ShellModel) -> Option<State> {
    let (household, plan) = place(shell)?;
    state(&read_household(shell).ok()?, &household, &plan)
}

/// The month the plan stops saving from, if it does: held on the what-if copy, or a kept plan's own.
pub fn held(shell: &ShellModel) -> Option<Month> {
    state_of(shell)?.month()
}

/// The facts of the plan the shell shows now, read as the screens read it (on the what-if copy in the mode).
pub fn facts_of(shell: &ShellModel) -> Option<Facts> {
    state_of(shell).map(|s| s.facts)
}

/// What stopping saving did.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The change is held: the sentence to announce.
    Held(String),
    /// Nothing changed, for it was already so.
    Unchanged,
    /// It could not be done: why, in words.
    Refused(String),
}

/// Reads what a change needs: the plan's place and state, on the what-if copy once the mode is on.
fn prepare(shell: &mut ShellModel, turn_on: bool) -> Result<(String, String, Reading, State), String> {
    if turn_on && !shell.what_if() {
        shell.apply(Intent::SetWhatIf(true));
    }
    let unread = || tr("The plan could not be read, so there is no change to show.").to_owned();
    let (household, plan) =
        place(shell).ok_or_else(|| tr("Try a change needs a plan to work on: add one first.").to_owned())?;
    let reading = read_household(shell).map_err(|_| unread())?;
    let found = state(&reading, &household, &plan).ok_or_else(unread)?;
    Ok((household, plan, reading, found))
}

/// Shows the plan with every contribution stopped from `from`, on the what-if copy: turns the what-if mode on if it is
/// off, and holds the change in place of the one held before. The edit is tried on the copy first, so one that is
/// refused is never held. A stop that leaves out an account that has a contribution now is brought up to date.
pub fn stop_from(shell: &mut ShellModel, from: Month) -> Outcome {
    let found = prepare(shell, false);
    let Ok((.., first)) = &found else { return Outcome::Refused(found.err().unwrap_or_default()) };
    if !first.facts.offered() {
        return Outcome::Refused(first.facts.none_line());
    }
    if let Some(why) = first.clash_text() {
        return Outcome::Refused(why);
    }
    if first.month() == Some(from) && !first.stale() {
        return Outcome::Unchanged;
    }
    let (household, plan, reading, now) = match prepare(shell, true) {
        Ok(found) => found,
        Err(why) => return Outcome::Refused(why),
    };
    let Some(edit) = event_edit(&household, &plan, &now.facts, from, now.stop.is_some()) else {
        return Outcome::Refused(now.facts.none_line());
    };
    let done = trf("Every contribution stops from {month}.", &[("month", &month_text(from))]);
    match commit(shell, Some(&reading), &edit.op, edit.args, &done) {
        Ok(_) => {
            Outcome::Held(trf("Every contribution stops from {month}. Not saved.", &[("month", &month_text(from))]))
        }
        Err(why) => Outcome::Refused(why),
    }
}

/// Takes the change back, if the plan holds it.
pub fn clear(shell: &mut ShellModel) -> Outcome {
    let Ok((household, plan, reading, now)) = prepare(shell, false) else { return Outcome::Unchanged };
    if now.stop.is_none() || !shell.what_if() {
        return Outcome::Unchanged;
    }
    let edit = clear_edit(&household, &plan);
    let done = tr("Contributions are not stopped.");
    match commit(shell, Some(&reading), &edit.op, edit.args, done) {
        Ok(_) => Outcome::Held(tr("Contributions are not stopped. Not saved.").to_owned()),
        Err(why) => Outcome::Refused(why),
    }
}
