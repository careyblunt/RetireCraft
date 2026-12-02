// Type shape ported from `crates/engine/src/model/household.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the benefit becomes a pack `Entitlement`; the household gains the jurisdiction,
// currency, dependants, debts, property, shared events and source links; the scenario gains
// events, overrides, moves, annuities, conversions, the spending rule and stress tests.
// `compose` and `decompose` are ported from the same file: `compose` now applies event overrides and
// reports a missing policy as an `Issue`; `decompose` also splits events and keeps what a plan
// does not carry from the previous household.
//
//! The household (facts) and its scenarios (decisions) (docs/07 §5.2, §5.3, P3). Issue #26 owns
//! this file. [`compose`] and [`decompose`] join and split the two halves.
//!
//! `compose` applies the scenario's event overrides and hands the engine one flat list (§5.9);
//! both keep the split exhaustive, so a new field doesn't compile until it is assigned to a side.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::debt::Liability;
use crate::issue::Issue;
use crate::model::account::{Account, AccountPolicy};
use crate::model::assumptions::Assumptions;
use crate::model::dependant::Dependant;
use crate::model::drawdown::DrawdownPolicy;
use crate::model::event::{Effect, Event, EventOverride};
use crate::model::ids::{
    AccountId, CurrencyCode, EntitlementId, EntitlementKindId, EventId, HouseholdId, PersonId, RegionId, ScenarioId,
};
use crate::model::person::Person;
use crate::model::plan::{Plan, PlanAccount, PlanEntitlement, PlanPerson};
use crate::model::policy::{AnnuityEvent, ConversionPolicy, RegionMove};
use crate::model::stream::CashFlowStream;
use crate::pack_data::PackData;
use crate::property::Property;
use crate::returns::StressSequence;
use crate::spending::SpendingRule;
use crate::time::YearMonth;

/// The pack and region a household lives in now (§5.2). A scenario can move it (§7.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JurisRef {
    /// The pack's id.
    pub pack: String,
    /// One of the pack's regions, where it has them.
    pub region: Option<RegionId>,
}

/// A link to an outside source of facts (§5.2). Always empty at 1.0; kept so that a later importer
/// needs no schema change (§10).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SourceLink {
    /// What kind of source it is.
    pub kind: String,
    /// The reference within that source.
    pub reference: String,
}

/// A right to future income whose amount the pack works out, such as a state or defined-benefit
/// pension (§5.5): a fact.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Entitlement {
    /// Its id.
    pub id: EntitlementId,
    /// The person entitled.
    pub owner: PersonId,
    /// Its name.
    pub name: String,
    /// The pack's entitlement kind.
    pub kind: EntitlementKindId,
    /// The facts the pack needs, such as a forecast amount (§5.6).
    pub pack: PackData,
}

/// A household: the facts about the people and what they own and owe (§5.2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Household {
    /// The file's schema version (§8.2).
    pub schema_version: u32,
    /// Its id.
    pub id: HouseholdId,
    /// Its name.
    pub name: String,
    /// Demo data, always labelled in the interface.
    pub sample: bool,
    /// Where the household lives now.
    pub jurisdiction: JurisRef,
    /// The household's one currency.
    pub currency: CurrencyCode,
    /// The month the balances describe.
    pub as_of: YearMonth,
    /// One or two planners.
    pub people: Vec<Person>,
    /// Any number of dependants (§5.8).
    pub dependants: Vec<Dependant>,
    /// Accounts.
    pub accounts: Vec<Account>,
    /// Mortgages and loans (§5.7).
    pub liabilities: Vec<Liability>,
    /// Homes and other property (§5.7).
    pub properties: Vec<Property>,
    /// Events every scenario shares (§5.9).
    pub events: Vec<Event>,
    /// Entitlements (§5.5).
    pub entitlements: Vec<Entitlement>,
    /// Links to outside sources; always empty at 1.0.
    pub sources: Vec<SourceLink>,
    /// The scenarios.
    pub scenarios: Vec<Scenario>,
}

/// A scenario's decisions about one person (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PersonPolicy {
    /// The month they retire.
    pub retirement: YearMonth,
    /// The age they are assumed to die at; the plan ends after the last death.
    pub life_expectancy_age: u8,
}

/// A scenario's decisions about one entitlement, such as when to claim it (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EntitlementPolicy {
    /// The pack's decision fields for the entitlement kind (§5.6).
    pub pack: PackData,
}

/// How results are shown (§5.3).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct DisplayPrefs {
    /// Today's money rather than nominal.
    pub real: bool,
}

/// A scenario: the decisions laid over the household's facts (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Its id.
    pub id: ScenarioId,
    /// Its name.
    pub name: String,
    /// Retirement month and life expectancy for each person.
    pub people: BTreeMap<PersonId, PersonPolicy>,
    /// Contributions for each account.
    pub accounts: BTreeMap<AccountId, AccountPolicy>,
    /// Claiming and other choices for each entitlement.
    pub entitlements: BTreeMap<EntitlementId, EntitlementPolicy>,
    /// Earnings, spending and other streams.
    pub streams: Vec<CashFlowStream>,
    /// Events in this scenario only (§5.9).
    pub events: Vec<Event>,
    /// Changes to shared events (§5.9).
    pub event_overrides: BTreeMap<EventId, EventOverride>,
    /// Inflation, returns and the other assumptions.
    pub assumptions: Assumptions,
    /// The drawdown policy (§7.4).
    pub drawdown: DrawdownPolicy,
    /// Dated changes of region; empty means the household stays put (§7.7).
    pub moves: Vec<RegionMove>,
    /// Annuity purchases (§7.11).
    pub annuities: Vec<AnnuityEvent>,
    /// Conversion policies (§7.8).
    pub conversions: Vec<ConversionPolicy>,
    /// The spending rule (§7.9).
    pub spending_rule: SpendingRule,
    /// Stress tests; each can be switched off (§7.5).
    pub stress: Vec<StressSequence>,
    /// Pack-specific decisions and assumptions (§5.6).
    pub pack: PackData,
    /// Real or nominal display.
    pub display: DisplayPrefs,
}

/// What `compose` hands the engine for one shared event under a scenario's override: `None` when
/// the override switches it off (§5.9). `start` and `end` replace the event's; `scale` multiplies
/// the amounts of its `Flow` and `LumpSum` effects.
#[must_use]
pub fn apply_override(event: &Event, over: &EventOverride) -> Option<Event> {
    if over.enabled == Some(false) {
        return None;
    }
    let mut out = event.clone();
    if let Some(start) = &over.start {
        out.start = start.clone();
    }
    if let Some(end) = &over.end {
        out.end = Some(end.clone());
    }
    if let Some(factor) = over.scale {
        for effect in &mut out.effects {
            match effect {
                Effect::Flow { annual_amount, .. } => *annual_amount *= factor,
                Effect::LumpSum { amount, .. } => *amount *= factor,
                Effect::ScaleStream { .. }
                | Effect::ScaleContribution { .. }
                | Effect::Overpay { .. }
                | Effect::SellProperty { .. }
                | Effect::BuyProperty { .. } => {}
            }
        }
    }
    Some(out)
}

/// The amounts `scale` multiplies, in effect order.
fn scaled_amounts(event: &Event) -> Vec<f64> {
    event
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Flow { annual_amount, .. } => Some(*annual_amount),
            Effect::LumpSum { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

/// An override that turns `shared` into `wanted`, if one can: the start, the end and a single scale
/// factor are all an override can change (§5.9).
fn derive_override(shared: &Event, wanted: &Event) -> Option<EventOverride> {
    let scale = scaled_amounts(shared)
        .iter()
        .zip(scaled_amounts(wanted))
        .find(|(from, _)| **from != 0.0)
        .map(|(from, to)| to / from);
    let over = EventOverride {
        enabled: None,
        start: (wanted.start != shared.start).then(|| wanted.start.clone()),
        end: if wanted.end != shared.end { wanted.end.clone() } else { None },
        scale: scale.filter(|factor| *factor != 1.0),
    };
    (apply_override(shared, &over).as_ref() == Some(wanted)).then_some(over)
}

fn issue(code: &str, path: String, message: String) -> Issue {
    Issue { code: code.to_string(), path, message, citation: None }
}

/// Builds the flat [`Plan`] the engine runs from a household's facts and one scenario's decisions
/// (docs/07 §5.3). Every person, account and entitlement of the household appears in the plan and
/// needs a policy in the scenario; one that has none is an [`Issue`] (code `missing_policy`),
/// because the alternative is to invent a retirement date or drop the person.
///
/// The plan's events are the household's shared events with the scenario's overrides applied and
/// switched-off ones removed, then the scenario's own events (§5.9). The engine never sees an
/// override. Each account keeps all its observations; the engine reads the latest at or before the
/// start. `compose` does not check references or dates: that is `validate_household` and
/// `validate_scenario`.
///
/// # Errors
/// One issue for each person, account or entitlement the scenario has no policy for.
pub fn compose(household: &Household, scenario: &Scenario) -> Result<Plan, Vec<Issue>> {
    // Exhaustive on purpose: a new field fails to compile here until it is placed in the plan or
    // consciously left out.
    let Household {
        schema_version: _,
        id,
        name: _,
        sample,
        jurisdiction,
        currency,
        as_of,
        people,
        dependants,
        accounts,
        liabilities,
        properties,
        events,
        entitlements,
        sources: _,
        scenarios: _,
    } = household;
    let Scenario {
        id: scenario_id,
        name,
        people: person_policies,
        accounts: account_policies,
        entitlements: entitlement_policies,
        streams,
        events: own_events,
        event_overrides,
        assumptions,
        drawdown,
        moves,
        annuities,
        conversions,
        spending_rule,
        stress,
        pack,
        display,
    } = scenario;

    let mut issues = Vec::new();
    let mut missing = |what: &str, id: &str, path: String| {
        issues.push(issue("missing_policy", path, format!("The scenario has no policy for {what} \"{id}\".")));
    };

    let mut plan_people = Vec::with_capacity(people.len());
    for person in people {
        match person_policies.get(&person.id) {
            Some(policy) => plan_people.push(PlanPerson { person: person.clone(), policy: policy.clone() }),
            None => missing("person", &person.id, format!("people.{}", person.id)),
        }
    }
    let mut plan_accounts = Vec::with_capacity(accounts.len());
    for account in accounts {
        match account_policies.get(&account.id) {
            Some(policy) => plan_accounts.push(PlanAccount { account: account.clone(), policy: policy.clone() }),
            None => missing("account", &account.id, format!("accounts.{}", account.id)),
        }
    }
    let mut plan_entitlements = Vec::with_capacity(entitlements.len());
    for entitlement in entitlements {
        match entitlement_policies.get(&entitlement.id) {
            Some(policy) => {
                plan_entitlements.push(PlanEntitlement { entitlement: entitlement.clone(), policy: policy.clone() });
            }
            None => missing("entitlement", &entitlement.id, format!("entitlements.{}", entitlement.id)),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut plan_events: Vec<Event> = events
        .iter()
        .filter_map(|event| match event_overrides.get(&event.id) {
            Some(over) => apply_override(event, over),
            None => Some(event.clone()),
        })
        .collect();
    plan_events.extend(own_events.iter().cloned());

    Ok(Plan {
        household: id.clone(),
        scenario: scenario_id.clone(),
        name: name.clone(),
        sample: *sample,
        jurisdiction: jurisdiction.clone(),
        currency: currency.clone(),
        start: *as_of,
        people: plan_people,
        dependants: dependants.clone(),
        accounts: plan_accounts,
        liabilities: liabilities.clone(),
        properties: properties.clone(),
        entitlements: plan_entitlements,
        streams: streams.clone(),
        events: plan_events,
        assumptions: assumptions.clone(),
        drawdown: drawdown.clone(),
        moves: moves.clone(),
        annuities: annuities.clone(),
        conversions: conversions.clone(),
        spending_rule: spending_rule.clone(),
        stress: stress.iter().filter(|s| s.enabled).cloned().collect(),
        pack: pack.clone(),
        display: *display,
    })
}

/// Splits an edited [`Plan`] back into the household it describes and the scenario it is.
///
/// `previous` is the household as stored. It supplies what a plan does not carry: the file's schema
/// version, the household's name, its source links and its scenarios (returned unchanged, the
/// edited one included, for the caller to replace by id), and the scenario's shared-event
/// overrides and switched-off stress tests. Everything else comes from the plan, so a deleted
/// account leaves the household. Unlike eelozano's, a plan carries each account whole, with its
/// observations, so an edited balance is an edit of the observation and nothing is amended here.
///
/// Events are split by comparing the plan with the shared events and the scenario's overrides in
/// `previous`. An event that is a shared event as the existing override would make it stays
/// shared. One whose start, end or scale changed gets an override that makes it. One that no
/// override can express is detached: the shared event is switched off in this scenario and the
/// plan's version becomes the scenario's own (§5.9). A shared event the plan no longer has is
/// switched off. `decompose(&compose(h, s)?, h)` is `(h, s)` for a valid `s`.
#[must_use]
pub fn decompose(plan: &Plan, previous: &Household) -> (Household, Scenario) {
    // Exhaustive on purpose: a new `Plan` field fails to compile here until it is decided whether
    // it is a fact or a decision.
    let Plan {
        household,
        scenario,
        name,
        sample,
        jurisdiction,
        currency,
        start,
        people,
        dependants,
        accounts,
        liabilities,
        properties,
        entitlements,
        streams,
        events,
        assumptions,
        drawdown,
        moves,
        annuities,
        conversions,
        spending_rule,
        stress,
        pack,
        display,
    } = plan;

    let before = previous.scenarios.iter().find(|s| s.id == *scenario);
    let no_overrides = BTreeMap::new();
    let (own_events, event_overrides) =
        split_events(events, &previous.events, before.map_or(&no_overrides, |s| &s.event_overrides));

    let household_out = Household {
        schema_version: previous.schema_version,
        id: household.clone(),
        name: previous.name.clone(),
        sample: *sample,
        jurisdiction: jurisdiction.clone(),
        currency: currency.clone(),
        as_of: *start,
        people: people.iter().map(|p| p.person.clone()).collect(),
        dependants: dependants.clone(),
        accounts: accounts.iter().map(|a| a.account.clone()).collect(),
        liabilities: liabilities.clone(),
        properties: properties.clone(),
        events: previous.events.clone(),
        entitlements: entitlements.iter().map(|e| e.entitlement.clone()).collect(),
        sources: previous.sources.clone(),
        scenarios: previous.scenarios.clone(),
    };

    let scenario_out = Scenario {
        id: scenario.clone(),
        name: name.clone(),
        people: people.iter().map(|p| (p.person.id.clone(), p.policy.clone())).collect(),
        accounts: accounts.iter().map(|a| (a.account.id.clone(), a.policy.clone())).collect(),
        entitlements: entitlements.iter().map(|e| (e.entitlement.id.clone(), e.policy.clone())).collect(),
        streams: streams.clone(),
        events: own_events,
        event_overrides,
        assumptions: assumptions.clone(),
        drawdown: drawdown.clone(),
        moves: moves.clone(),
        annuities: annuities.clone(),
        conversions: conversions.clone(),
        spending_rule: spending_rule.clone(),
        stress: merge_stress(stress, before.map_or(&[][..], |s| &s.stress)),
        pack: pack.clone(),
        display: *display,
    };

    (household_out, scenario_out)
}

/// The index of the first plan event not yet claimed that satisfies `wanted`.
fn first_unclaimed(plan_events: &[Event], claimed: &[bool], wanted: impl Fn(&Event) -> bool) -> Option<usize> {
    plan_events.iter().zip(claimed).position(|(event, taken)| !*taken && wanted(event))
}

/// Splits a plan's flat event list into the scenario's own events and its overrides of the shared
/// ones (see [`decompose`]).
fn split_events(
    plan_events: &[Event],
    shared: &[Event],
    old: &BTreeMap<EventId, EventOverride>,
) -> (Vec<Event>, BTreeMap<EventId, EventOverride>) {
    let mut claimed = vec![false; plan_events.len()];
    let mut overrides = BTreeMap::new();
    for event in shared {
        let old_override = old.get(&event.id);
        let expected = match old_override {
            Some(over) => apply_override(event, over),
            None => Some(event.clone()),
        };
        let keep_old = |overrides: &mut BTreeMap<EventId, EventOverride>| {
            if let Some(over) = old_override {
                overrides.insert(event.id.clone(), over.clone());
            }
        };
        // Switched off in this scenario: whatever shares its id in the plan is a detached copy.
        let Some(expected) = expected else {
            keep_old(&mut overrides);
            continue;
        };
        if let Some(i) = first_unclaimed(plan_events, &claimed, |e| *e == expected) {
            if let Some(slot) = claimed.get_mut(i) {
                *slot = true;
            }
            keep_old(&mut overrides);
            continue;
        }
        let edited = first_unclaimed(plan_events, &claimed, |e| e.id == event.id)
            .and_then(|i| plan_events.get(i).and_then(|e| derive_override(event, e)).map(|over| (i, over)));
        match edited {
            Some((i, over)) => {
                if let Some(slot) = claimed.get_mut(i) {
                    *slot = true;
                }
                overrides.insert(event.id.clone(), over);
            }
            // Gone from the plan, or edited past what an override says: off here.
            None => {
                overrides.insert(
                    event.id.clone(),
                    EventOverride { enabled: Some(false), ..old_override.cloned().unwrap_or_default() },
                );
            }
        }
    }
    let own = plan_events.iter().zip(&claimed).filter(|(_, taken)| !**taken).map(|(event, _)| event.clone()).collect();
    (own, overrides)
}

/// The scenario's stress tests: the plan's enabled ones, in the slots the previous scenario had its
/// enabled ones in, with its switched-off ones kept where they were.
fn merge_stress(enabled: &[StressSequence], before: &[StressSequence]) -> Vec<StressSequence> {
    let mut edited = enabled.iter();
    let mut out = Vec::with_capacity(enabled.len());
    for old in before {
        if old.enabled {
            out.extend(edited.next().cloned());
        } else {
            out.push(old.clone());
        }
    }
    out.extend(edited.cloned());
    out
}
