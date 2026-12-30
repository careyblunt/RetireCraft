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

use super::common::{Names, boundary_words, people_names, read_household};
use super::data::{
    AccountItem, Boundary, EffectData, EventCategory, EventData, EventScope, EventsResult, HouseholdData, ListEvents,
    PutEvent, RemoveEvent, ScenarioItem, args,
};
use crate::format::month_text;
use crate::i18n::{tr, trf};
use crate::shell::model::HeldEdit;
use crate::shell::results::{Month, read};
use crate::shell::{Committed, Intent, ShellModel};
use retirecraft_ops::events::{ADD_EVENT, LIST_EVENTS, REMOVE_EVENT, UPDATE_EVENT};
use serde::Deserialize;

/// The id of the event that holds the change.
pub const EVENT_ID: &str = "stop-saving";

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
    /// Whether any of them has an employer share paid whatever the member pays, which goes on.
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
            if policy.contributions.is_empty() {
                continue;
            }
            facts.accounts.push((account.id.clone(), account.name.clone()));
            if let Some(employer) = &policy.employer {
                facts.match_stops |= employer.tiers.iter().any(|t| t.match_percent > 0.0);
                facts.fixed_employer_goes_on |= employer.fixed_percent > 0.0;
            }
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

/// The month the held edits stop saving from, if they do: the last held edit of the change decides, so Undo, Redo and
/// a clearing show through.
pub fn held(shell: &ShellModel) -> Option<Month> {
    /// The arguments of the three edits that matter, as far as they say which event and when.
    #[derive(Deserialize)]
    struct Of {
        event: Option<EventData>,
        id: Option<String>,
    }
    let mut found = None;
    for edit in shell.what_if_edits() {
        let Ok(of) = serde_json::from_value::<Of>(edit.args.clone()) else { continue };
        match edit.op.as_str() {
            ADD_EVENT | UPDATE_EVENT => {
                if let Some(event) = of.event.filter(|e| e.id == EVENT_ID) {
                    found = match event.start {
                        Boundary::Date(month) => Some(month),
                        _ => None,
                    };
                }
            }
            REMOVE_EVENT if of.id.as_deref() == Some(EVENT_ID) => found = None,
            _ => {}
        }
    }
    found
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

/// Shows the plan with every contribution stopped from `from`, on the what-if copy: turns the what-if mode on if it is
/// off, and holds the change in place of the one held before.
pub fn stop_from(shell: &mut ShellModel, from: Month) -> Outcome {
    let held_now = held(shell);
    if held_now == Some(from) {
        return Outcome::Unchanged;
    }
    let Some(facts) = facts_of(shell) else {
        return Outcome::Refused(tr("The plan could not be read, so there is no change to show.").to_owned());
    };
    if !facts.offered() {
        return Outcome::Refused(Facts::none_to_stop());
    }
    if !shell.what_if() {
        shell.apply(Intent::SetWhatIf(true));
    }
    let (Some(household), Some(scenario)) =
        (shell.household().map(str::to_owned), shell.what_if_base().map(str::to_owned))
    else {
        return Outcome::Refused(tr("Try a change needs a plan to work on: add one first.").to_owned());
    };
    // An event of the plan's own with this id that the change did not make would be overwritten or refused.
    if held_now.is_none() && taken(shell, &household, &scenario) {
        return Outcome::Refused(
            tr("This plan already has an event that this change would overwrite, so the change can't be held.")
                .to_owned(),
        );
    }
    let Some(edit) = event_edit(&household, &scenario, &facts, from, held_now.is_some()) else {
        return Outcome::Refused(Facts::none_to_stop());
    };
    match shell.command(&edit.op, edit.args) {
        Ok(Committed::Held(_) | Committed::Applied { .. }) => {
            Outcome::Held(trf("Every contribution stops from {month}. Not saved.", &[("month", &month_text(from))]))
        }
        Err(error) => Outcome::Refused(error.to_string()),
    }
}

/// Takes the change back, if it is held.
pub fn clear(shell: &mut ShellModel) -> Outcome {
    if held(shell).is_none() {
        return Outcome::Unchanged;
    }
    let (Some(household), Some(scenario)) =
        (shell.household().map(str::to_owned), shell.what_if_base().map(str::to_owned))
    else {
        return Outcome::Unchanged;
    };
    let edit = clear_edit(&household, &scenario);
    match shell.command(&edit.op, edit.args) {
        Ok(_) => Outcome::Held(tr("Contributions are not stopped. Not saved.").to_owned()),
        Err(error) => Outcome::Refused(error.to_string()),
    }
}

/// The facts of the plan the shell shows now, read as the screens read it (on the what-if copy in the mode).
pub fn facts_of(shell: &ShellModel) -> Option<Facts> {
    let reading = read_household(shell).ok()?;
    let id = shell.what_if_base().or_else(|| shell.scenario())?;
    let scenario = reading.household.scenarios.iter().find(|s| s.id == id)?;
    Some(Facts::of(&reading.household, scenario))
}

/// Whether the plan already has an event with the change's id, as the session holds it without the held edits.
fn taken(shell: &ShellModel, household: &str, scenario: &str) -> bool {
    let request = ListEvents { household, scenario: Some(scenario) };
    retirecraft_ops::call(shell.session(), LIST_EVENTS, args(&request))
        .and_then(read::<EventsResult>)
        .is_ok_and(|listed| listed.events.iter().any(|row| row.event.id == EVENT_ID))
}
