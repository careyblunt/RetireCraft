//! `compose`, `decompose` and the country-free validation of a household (#26, docs/07 §5.3, §5.9).
//!
//! Ported in spirit from eelozano's `model/household.rs` tests: the round trip, a deleted account
//! leaving the household, a missing policy being an error rather than an invented date, and a
//! one-time contribution being a decision. The event tests are new (§5.9, Appendix E case 13).

use std::collections::BTreeMap;

use retirecraft_core::model::account::{
    Account, AccountPolicy, AllocationRef, Observation, ObservationSource, OneTimeContribution, Role,
};
use retirecraft_core::model::assumptions::{Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates};
use retirecraft_core::model::drawdown::DrawdownPolicy;
use retirecraft_core::model::event::{Effect, Event, EventCategory, EventEnd, EventOverride};
use retirecraft_core::model::household::{
    DisplayPrefs, Household, JurisRef, PersonPolicy, Scenario, compose, decompose,
};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, Who,
};
use retirecraft_core::returns::{ReturnBasis, StressReturns, StressSequence, StressStart};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::validation::{validate_fiscal_year, validate_household, validate_scenario};
use retirecraft_core::{Character, Date, FiscalYear, Issue, PackData, Property, PropertyUse, YearMonth};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn reading(year: i32, month: u8, balance: f64) -> Observation {
    Observation { as_of: ym(year, month), balance, cost_basis: None, source: ObservationSource::Manual }
}

fn account(id: &str, role: Role) -> Account {
    Account {
        id: id.into(),
        owner: "a".into(),
        name: id.into(),
        kind: "flat.kind".into(),
        role,
        fee: 0.0,
        allocation: AllocationRef::Moderate,
        observations: vec![reading(2025, 12, 90_000.0), reading(2026, 12, 100_000.0)],
        pack: PackData::default(),
    }
}

fn flow(annual: f64) -> Effect {
    Effect::Flow {
        direction: StreamDirection::Expense,
        annual_amount: annual,
        growth: GrowthRule::None,
        class: SpendingClass::Essential,
        character: Character::Earnings,
        counterparty: None,
    }
}

fn lump(amount: f64, account: Option<&str>) -> Effect {
    Effect::LumpSum {
        direction: StreamDirection::Income,
        amount,
        real: false,
        character: Character::Earnings,
        account: account.map(str::to_string),
        counterparty: None,
    }
}

fn event(id: &str, start: StreamBoundary, end: Option<EventEnd>, effects: Vec<Effect>) -> Event {
    Event {
        id: id.into(),
        name: id.into(),
        category: EventCategory::Other,
        about: None,
        start,
        end,
        effects,
        note: String::new(),
    }
}

fn stress(name: &str, enabled: bool) -> StressSequence {
    StressSequence {
        name: name.into(),
        enabled,
        start: StressStart::Offset(1),
        years: 2,
        returns: StressReturns::AllTiers(-0.1),
        basis: ReturnBasis::Nominal,
        inflation: None,
    }
}

fn scenario(id: &str) -> Scenario {
    Scenario {
        id: id.into(),
        name: id.into(),
        people: BTreeMap::from([("a".into(), PersonPolicy { retirement: ym(2031, 6), life_expectancy_age: 90 })]),
        accounts: BTreeMap::from([("cash".into(), AccountPolicy::default()), ("pot".into(), AccountPolicy::default())]),
        entitlements: BTreeMap::new(),
        streams: vec![CashFlowStream {
            id: "pay".into(),
            name: "Pay".into(),
            owner: Some("a".into()),
            direction: StreamDirection::Income,
            annual_amount: 50_000.0,
            start: StreamBoundary::PlanStart,
            end: StreamBoundary::AtRetirement("a".into()),
            growth: GrowthRule::None,
            survivor_percentage: None,
            kind: Default::default(),
            character: Character::Earnings,
            class: SpendingClass::Essential,
        }],
        events: vec![],
        event_overrides: BTreeMap::new(),
        assumptions: Assumptions {
            inflation: 0.02,
            returns: StrategyRates::default(),
            volatility: StrategyRates::default(),
            shape: ReturnShape::LogNormal,
            deterministic_rate: DeterministicRate::Median,
            correlation: Correlation::Uniform(1.0),
            sweep_surplus_from: None,
            reinvest_into: None,
            survivor_expense_factor: 0.7,
        },
        drawdown: DrawdownPolicy::Proportional,
        moves: vec![],
        annuities: vec![],
        conversions: vec![],
        spending_rule: SpendingRule::None,
        stress: vec![],
        pack: PackData::default(),
        display: DisplayPrefs::default(),
    }
}

/// One person, a cash account and a pot, two shared events, one scenario.
fn household() -> Household {
    let care = event(
        "care",
        StreamBoundary::AtAge(Who::Person("a".into()), 85),
        Some(EventEnd::For { months: 36 }),
        vec![flow(30_000.0), lump(5_000.0, Some("cash"))],
    );
    let gift = event("gift", StreamBoundary::Date(ym(2030, 1)), None, vec![lump(10_000.0, Some("cash"))]);
    Household {
        schema_version: 1,
        id: "h".into(),
        name: "Household".into(),
        sample: false,
        jurisdiction: JurisRef { pack: "flat".into(), region: None },
        currency: "EUR".into(),
        as_of: ym(2026, 12),
        people: vec![Person {
            id: "a".into(),
            name: "A".into(),
            birth: Date { year: 1966, month: 4, day: 6 },
            pack: PackData::default(),
        }],
        dependants: vec![],
        accounts: vec![account("cash", Role::Cash), account("pot", Role::PreTaxPension)],
        liabilities: vec![],
        properties: vec![],
        events: vec![care, gift],
        entitlements: vec![],
        sources: vec![],
        scenarios: vec![scenario("base")],
    }
}

/// The household's first scenario.
fn base(h: &Household) -> Scenario {
    h.scenarios.first().cloned().unwrap_or_else(|| scenario("base"))
}

fn ids(events: &[Event]) -> Vec<&str> {
    events.iter().map(|e| e.id.as_str()).collect()
}

fn amounts(event: &Event) -> Vec<f64> {
    event
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Flow { annual_amount, .. } => Some(*annual_amount),
            Effect::LumpSum { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

fn codes(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

fn with_scenario(h: &Household, edit: impl FnOnce(&mut Scenario)) -> Household {
    let mut h = h.clone();
    if let Some(s) = h.scenarios.first_mut() {
        edit(s);
    }
    h
}

fn off() -> EventOverride {
    EventOverride { enabled: Some(false), ..EventOverride::default() }
}

#[test]
fn compose_then_decompose_returns_the_inputs() {
    // Every kind of thing the split has to keep: an override, an own event, a stress test that is
    // off between two that are on, a decision on an account.
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert(
            "care".into(),
            EventOverride { enabled: None, start: None, end: Some(EventEnd::For { months: 12 }), scale: Some(1.5) },
        );
        s.events.push(event("trip", StreamBoundary::Date(ym(2028, 5)), None, vec![lump(1_000.0, Some("cash"))]));
        s.stress = vec![stress("one", true), stress("two", false), stress("three", true)];
        if let Some(policy) = s.accounts.get_mut("pot") {
            policy.one_time.push(OneTimeContribution {
                id: "bonus".into(),
                name: "Bonus".into(),
                amount: 2_000.0,
                growth: GrowthRule::None,
                date: StreamBoundary::Date(ym(2027, 1)),
            });
        }
    });
    let plan = compose(&h, &base(&h)).expect("a complete scenario composes");
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back, h);
    assert_eq!(scenario, base(&h));
}

#[test]
fn a_switched_off_event_is_absent_and_the_others_stay() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert("care".into(), off());
    });
    let plan = compose(&h, &base(&h)).expect("composes");
    assert_eq!(ids(&plan.events), ["gift"]);
}

#[test]
fn scaling_an_event_scales_its_flow_and_lump_sum_amounts() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert("care".into(), EventOverride { scale: Some(2.0), ..EventOverride::default() });
    });
    let plan = compose(&h, &base(&h)).expect("composes");
    let shared = h.events.first().expect("care");
    let composed = plan.events.iter().find(|e| e.id == "care").expect("care stays");
    let (before, after) = (amounts(shared), amounts(composed));
    assert_eq!(before.len(), 2, "a flow and a lump sum");
    for (before, after) in before.iter().zip(after) {
        assert!(after > *before, "{after} should be more than {before}");
        assert!((after - before * 2.0).abs() < 1e-9);
    }
    let untouched = plan.events.iter().find(|e| e.id == "gift").expect("gift stays");
    assert_eq!(untouched, h.events.get(1).expect("gift"));
}

#[test]
fn an_override_moves_an_event_without_touching_the_shared_one() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert(
            "gift".into(),
            EventOverride { start: Some(StreamBoundary::Date(ym(2035, 1))), ..EventOverride::default() },
        );
    });
    let plan = compose(&h, &base(&h)).expect("composes");
    let moved = plan.events.iter().find(|e| e.id == "gift").expect("gift");
    assert_eq!(moved.start, StreamBoundary::Date(ym(2035, 1)));
    assert_eq!(h.events.get(1).map(|e| &e.start), Some(&StreamBoundary::Date(ym(2030, 1))));
}

/// Appendix E case 13: two scenarios from one household differ in their event lists, and a detached
/// copy composes the same as the shared event it replaces.
#[test]
fn a_detached_copy_composes_the_same_as_the_original() {
    let mut h = household();
    let original = compose(&h, &base(&h)).expect("composes");

    let mut detached = scenario("detached");
    detached.event_overrides.insert("care".into(), off());
    detached.events.extend(h.events.first().cloned());
    h.scenarios.push(detached);
    let other = h.scenarios.last().expect("added");
    assert!(validate_scenario(&h, other).is_empty(), "a detached copy may share its shared event's id");
    let copy = compose(&h, other).expect("composes");

    let mut a = original.events.clone();
    let mut b = copy.events.clone();
    a.sort_by(|x, y| x.id.cmp(&y.id));
    b.sort_by(|x, y| x.id.cmp(&y.id));
    assert_eq!(a, b);

    let mut switched_off = scenario("off");
    switched_off.event_overrides.insert("care".into(), off());
    h.scenarios.push(switched_off);
    let none = compose(&h, h.scenarios.last().expect("added")).expect("composes");
    assert_ne!(ids(&original.events), ids(&none.events), "two scenarios give two different lists");
}

#[test]
fn an_edit_an_override_can_express_becomes_one_and_composes_back() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    let gift = plan.events.iter_mut().find(|e| e.id == "gift").expect("gift");
    gift.start = StreamBoundary::Date(ym(2033, 3));
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back.events, h.events, "the shared event is not rewritten for one scenario");
    assert!(scenario.events.is_empty());
    assert!(scenario.event_overrides.contains_key("gift"));
    let again = compose(&back, &scenario).expect("composes");
    assert_eq!(again.events, plan.events);
}

#[test]
fn an_edit_no_override_can_express_is_detached_and_composes_back() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    let care = plan.events.iter_mut().find(|e| e.id == "care").expect("care");
    care.effects.truncate(1);
    care.name = "Renamed".into();
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back.events, h.events);
    assert_eq!(scenario.event_overrides.get("care").and_then(|o| o.enabled), Some(false));
    assert_eq!(ids(&scenario.events), ["care"]);
    let mut again = compose(&back, &scenario).expect("composes").events;
    let mut wanted = plan.events.clone();
    again.sort_by(|x, y| x.id.cmp(&y.id));
    wanted.sort_by(|x, y| x.id.cmp(&y.id));
    assert_eq!(again, wanted);
}

#[test]
fn an_event_removed_from_the_plan_is_switched_off_not_deleted_from_the_household() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    plan.events.retain(|e| e.id != "gift");
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back.events.len(), 2, "other scenarios still have it");
    assert_eq!(scenario.event_overrides.get("gift").and_then(|o| o.enabled), Some(false));
}

#[test]
fn a_scenario_without_a_policy_is_an_error_not_an_invented_date() {
    let h = with_scenario(&household(), |s| s.people.clear());
    let issues = compose(&h, &base(&h)).expect_err("no retirement month to compose");
    assert_eq!(codes(&issues), ["missing_policy"]);
    assert!(issues.iter().any(|i| i.path == "people.a"), "{issues:?}");
}

#[test]
fn a_deleted_account_leaves_the_household_and_the_scenario() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    plan.accounts.retain(|a| a.account.id != "pot");
    let (after, scenario) = decompose(&plan, &h);
    assert!(after.accounts.iter().all(|a| a.id != "pot"));
    assert!(!scenario.accounts.contains_key("pot"));
}

#[test]
fn editing_a_balance_edits_the_reading_and_keeps_the_history() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    let pot = plan.accounts.iter_mut().find(|a| a.account.id == "pot").expect("pot");
    if let Some(latest) = pot.account.observations.last_mut() {
        latest.balance = 123_000.0;
    }
    let (after, _) = decompose(&plan, &h);
    let pot = after.accounts.iter().find(|a| a.id == "pot").expect("pot");
    assert_eq!(pot.observations.len(), 2);
    assert_eq!(pot.observations.last().map(|o| o.balance), Some(123_000.0));
}

#[test]
fn only_enabled_stress_tests_reach_the_plan_and_the_disabled_ones_survive_a_split() {
    let h = with_scenario(&household(), |s| s.stress = vec![stress("on", true), stress("off", false)]);
    let plan = compose(&h, &base(&h)).expect("composes");
    assert_eq!(plan.stress.len(), 1);
    let (_, scenario) = decompose(&plan, &h);
    assert_eq!(scenario.stress, base(&h).stress);
}

#[test]
fn a_valid_household_has_no_issues() {
    assert_eq!(validate_household(&household()), vec![]);
}

#[test]
fn references_that_name_nothing_are_issues_with_a_path() {
    let mut h = household();
    if let Some(a) = h.accounts.first_mut() {
        a.owner = "nobody".into();
    }
    let issues = validate_household(&h);
    let found = issues.iter().find(|i| i.code == "unknown_reference").expect("flagged");
    assert_eq!(found.path, "accounts[0].owner");
}

#[test]
fn ids_used_twice_are_issues() {
    let mut h = household();
    let again = h.accounts.first().cloned().expect("account");
    h.accounts.push(again);
    let issues = validate_household(&h);
    assert!(issues.iter().any(|i| i.code == "duplicate_id" && i.path == "accounts[2].id"), "{issues:?}");
}

#[test]
fn shares_that_do_not_sum_to_one_are_an_issue() {
    let mut h = household();
    h.properties.push(Property {
        id: "home".into(),
        name: "Home".into(),
        usage: PropertyUse::MainHome,
        owners: vec![("a".into(), 0.6)],
        observations: vec![],
        cost_basis: None,
        growth: GrowthRule::None,
        pack: PackData::default(),
    });
    assert!(validate_household(&h).iter().any(|i| i.code == "shares_not_one" && i.path == "properties[0].owners"));
}

#[test]
fn dates_and_months_that_do_not_exist_are_issues() {
    let mut h = household();
    if let Some(p) = h.people.first_mut() {
        p.birth = Date { year: 1967, month: 2, day: 29 };
    }
    h.as_of = ym(2026, 13);
    if let Some(a) = h.accounts.first_mut() {
        a.observations.push(reading(2024, 0, 1.0));
    }
    let issues = validate_household(&h);
    let at = |code: &str, path: &str| issues.iter().any(|i| i.code == code && i.path == path);
    assert!(at("date_invalid", "people[0].birth"), "{issues:?}");
    assert!(at("month_invalid", "as_of"), "{issues:?}");
    assert!(at("month_invalid", "accounts[0].observations[2].as_of"), "{issues:?}");

    // 29 February exists in a leap year.
    if let Some(p) = h.people.first_mut() {
        p.birth = Date { year: 1968, month: 2, day: 29 };
    }
    assert!(!validate_household(&h).iter().any(|i| i.path == "people[0].birth"));
}

#[test]
fn months_in_a_scenario_are_checked_too() {
    let h = with_scenario(&household(), |s| {
        if let Some(p) = s.people.get_mut("a") {
            p.retirement = ym(2031, 14);
        }
        s.event_overrides.insert(
            "gift".into(),
            EventOverride { start: Some(StreamBoundary::Date(ym(2030, 0))), ..EventOverride::default() },
        );
    });
    let issues = validate_household(&h);
    assert_eq!(issues.iter().filter(|i| i.code == "month_invalid").count(), 2, "{issues:?}");
}

#[test]
fn the_event_rules_of_the_spec_are_checked() {
    let mut h = household();
    // A flow in an event with no end; money in to a pension; money in naming no account.
    h.events.push(event("bad", StreamBoundary::PlanStart, None, vec![flow(1.0), lump(1.0, Some("pot"))]));
    h.events.push(event("unnamed", StreamBoundary::PlanStart, None, vec![lump(1.0, None)]));
    let issues = validate_household(&h);
    let found = codes(&issues);
    for code in ["flow_without_end", "income_account_role", "income_account_missing"] {
        assert!(found.contains(&code), "{code} missing from {found:?}");
    }
}

#[test]
fn an_override_of_nothing_and_a_clashing_own_event_are_issues() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert("ghost".into(), EventOverride::default());
        // Same id as a shared event that this scenario leaves switched on.
        s.events.push(event("gift", StreamBoundary::PlanStart, None, vec![]));
    });
    let issues = validate_household(&h);
    let found = codes(&issues);
    assert!(found.contains(&"unknown_override"), "{found:?}");
    assert!(found.contains(&"duplicate_id"), "{found:?}");
}

#[test]
fn a_policy_for_nothing_and_a_missing_policy_are_issues() {
    let h = with_scenario(&household(), |s| {
        s.people.clear();
        s.accounts.insert("ghost".into(), AccountPolicy::default());
    });
    let issues = validate_household(&h);
    let found = codes(&issues);
    assert!(found.contains(&"missing_policy"), "{found:?}");
    assert!(found.contains(&"unknown_policy"), "{found:?}");
}

#[test]
fn a_fiscal_year_starting_in_no_month_is_an_issue() {
    assert!(validate_fiscal_year(FiscalYear { start_month: 4 }).is_empty());
    for bad in [0, 13] {
        let issues = validate_fiscal_year(FiscalYear { start_month: bad });
        assert!(issues.iter().any(|i| i.code == "month_invalid" && i.path == "fiscal_year.start_month"), "{bad}");
    }
}
