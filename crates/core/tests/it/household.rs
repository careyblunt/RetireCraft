//! `compose`, `decompose` and the country-free validation of a household (#26, docs/07 §5.3, §5.9).
//!
//! Ported in spirit from eelozano's `model/household.rs` tests: the round trip, a deleted account
//! leaving the household, a missing policy being an error rather than an invented date, and a
//! one-time contribution being a decision. The event tests are new (§5.9, Appendix E case 13).

use std::collections::BTreeMap;

use retirecraft_core::model::account::{
    Account, AccountPolicy, AllocationRef, Observation, ObservationSource, OneTimeContribution, Role,
};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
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
use retirecraft_core::schema::{FieldSet, FieldSpec, FieldType};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::validation::{
    validate_field_set, validate_fiscal_year, validate_household, validate_person_fields, validate_scenario,
};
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
            inflation: Some(0.02),
            returns: StrategyRates::default().into(),
            volatility: StrategyRates::default().into(),
            shape: ReturnShape::LogNormal,
            deterministic_rate: DeterministicRate::Median,
            correlation: Some(Correlation::Uniform(1.0)),
            sweep_surplus_from: None,
            reinvest_into: None,
            survivor_expense_factor: Some(0.7),
            sources: AssumptionSources::entered(),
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
    assert!(issues.iter().any(|i| i.path == "scenario.people.a"), "{issues:?}");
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

#[test]
fn a_pack_field_both_required_and_advanced_is_refused_also_inside_a_group() {
    let spec = |name, required, advanced| FieldSpec {
        name,
        label_key: name,
        ty: FieldType::Bool,
        required,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced,
        regions: &[],
    };
    let refused = |set: &FieldSet| -> Vec<String> {
        validate_field_set("person_fields", set)
            .into_iter()
            .filter(|i| i.code == "advanced_required")
            .map(|i| i.path)
            .collect()
    };
    let set = |fields| FieldSet { fields };
    // Required and advanced may each be set alone.
    assert!(refused(&set(vec![spec("a", true, false), spec("b", false, true)])).is_empty());
    assert_eq!(refused(&set(vec![spec("a", true, true)])), ["person_fields.a"]);
    let group = FieldSpec {
        ty: FieldType::Group { fields: set(vec![spec("inner", true, true)]), optional: true },
        ..spec("facts", false, false)
    };
    assert_eq!(refused(&set(vec![group])), ["person_fields.facts.inner"]);
}

#[test]
fn a_pack_field_that_names_a_person_refuses_an_id_of_no_one_in_the_household_also_inside_a_group() {
    // #434: the value is a person's id; one naming no one is refused at the field.
    let spec = |name, ty| FieldSpec {
        name,
        label_key: name,
        ty,
        required: false,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced: false,
        regions: &[],
    };
    let set = FieldSet {
        fields: vec![
            spec("from", FieldType::Person),
            spec(
                "facts",
                FieldType::Group { fields: FieldSet { fields: vec![spec("to", FieldType::Person)] }, optional: true },
            ),
        ],
    };
    let people: std::collections::BTreeSet<String> = ["a".to_owned(), "b".to_owned()].into();
    let refused = |data: serde_json::Value| -> Vec<String> {
        validate_person_fields("pack", &set, &PackData(data), &people)
            .into_iter()
            .filter(|i| i.code == "unknown_person")
            .map(|i| i.path)
            .collect()
    };
    assert!(refused(serde_json::json!({ "from": "b", "facts": { "to": "a" } })).is_empty(), "both are people");
    assert!(refused(serde_json::json!({})).is_empty(), "a field left out is the pack's to require");
    assert_eq!(refused(serde_json::json!({ "from": "c" })), ["pack.from"]);
    assert_eq!(refused(serde_json::json!({ "from": 1 })), ["pack.from"], "an id is text");
    assert_eq!(refused(serde_json::json!({ "facts": { "to": "c" } })), ["pack.facts.to"]);
}

// ---- Review of #39: decompose keeps the scenario, overrides survive edits, validation is total.

fn shared_event_with_scale(first: f64, second: f64, scale: f64) -> (Household, EventOverride) {
    let mut h = household();
    h.events = vec![event(
        "e",
        StreamBoundary::Date(ym(2030, 1)),
        Some(EventEnd::For { months: 12 }),
        vec![flow(first), lump(second, Some("cash"))],
    )];
    let over = EventOverride { scale: Some(scale), ..EventOverride::default() };
    if let Some(s) = h.scenarios.first_mut() {
        s.event_overrides.insert("e".into(), over.clone());
    }
    (h, over)
}

#[test]
fn the_returned_household_holds_the_returned_scenario() {
    let h = household();
    let mut plan = compose(&h, &base(&h)).expect("composes");
    plan.name = "Renamed".into();
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back.scenarios.iter().find(|s| s.id == "base"), Some(&scenario));

    // A scenario the household has not got yet is added, and the others are untouched.
    plan.scenario = "new".into();
    let (back, scenario) = decompose(&plan, &h);
    assert_eq!(back.scenarios.len(), 2);
    assert_eq!(back.scenarios.iter().find(|s| s.id == "new"), Some(&scenario));
    assert_eq!(back.scenarios.first(), h.scenarios.first());
}

/// Editing only an event's start never loses its scale or turns it into a detached copy, whatever
/// the amounts and the factor are (floating-point ratios used to break this).
#[test]
fn an_edit_of_the_start_keeps_the_override_for_any_amounts_and_scale() {
    let amounts = [0.0, 1.0, 0.1, 5_000.0, 12_345.67, 99_999.99, 1.0 / 3.0];
    let factors = [0.0, 0.3, 0.95, 1.0, 1.1, 1.5, 3.0, 7.7];
    for first in amounts {
        for second in amounts {
            for factor in factors {
                let (h, over) = shared_event_with_scale(first, second, factor);
                let mut plan = compose(&h, &base(&h)).expect("composes");
                if let Some(e) = plan.events.iter_mut().find(|e| e.id == "e") {
                    e.start = StreamBoundary::Date(ym(2031, 1));
                }
                let (back, scenario) = decompose(&plan, &h);
                let ctx = format!("{first} {second} {factor}");
                assert!(scenario.events.is_empty(), "detached: {ctx}");
                let kept = scenario.event_overrides.get("e").expect("override kept");
                assert_eq!(kept.scale, over.scale, "{ctx}");
                assert_eq!(kept.start, Some(StreamBoundary::Date(ym(2031, 1))), "{ctx}");
                assert_eq!(compose(&back, &scenario).expect("composes").events, plan.events, "{ctx}");
            }
        }
    }
}

#[test]
fn an_edit_keeps_an_explicit_enabled_and_a_scale_on_zero_amounts() {
    let (mut h, _) = shared_event_with_scale(0.0, 0.0, 3.0);
    if let Some(over) = h.scenarios.first_mut().and_then(|s| s.event_overrides.get_mut("e")) {
        over.enabled = Some(true);
    }
    let mut plan = compose(&h, &base(&h)).expect("composes");
    if let Some(e) = plan.events.iter_mut().find(|e| e.id == "e") {
        e.start = StreamBoundary::Date(ym(2032, 1));
    }
    let (_, scenario) = decompose(&plan, &h);
    let kept = scenario.event_overrides.get("e").expect("override kept");
    assert_eq!((kept.enabled, kept.scale), (Some(true), Some(3.0)));
}

#[test]
fn an_amount_edit_becomes_a_new_scale_and_one_that_matches_the_old_scale_changes_nothing() {
    let (h, _) = shared_event_with_scale(12_345.67, 5_000.0, 0.95);
    let mut plan = compose(&h, &base(&h)).expect("composes");
    let (_, scenario) = decompose(&plan, &h);
    assert_eq!(scenario.event_overrides.get("e").and_then(|o| o.scale), Some(0.95));
    // Every amount doubled: a new scale of 1.9.
    if let Some(e) = plan.events.iter_mut().find(|e| e.id == "e") {
        for effect in &mut e.effects {
            match effect {
                Effect::Flow { annual_amount, .. } => *annual_amount *= 2.0,
                Effect::LumpSum { amount, .. } => *amount *= 2.0,
                _ => {}
            }
        }
    }
    let (back, scenario) = decompose(&plan, &h);
    let scale = scenario.event_overrides.get("e").and_then(|o| o.scale).expect("a scale");
    assert!((scale - 1.9).abs() < 1e-9, "{scale}");
    assert!(scenario.events.is_empty());
    assert_eq!(compose(&back, &scenario).expect("composes").events.len(), plan.events.len());
}

#[test]
fn putting_an_event_back_to_the_shared_one_leaves_no_override() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert(
            "gift".into(),
            EventOverride { start: Some(StreamBoundary::Date(ym(2035, 1))), ..EventOverride::default() },
        );
    });
    let mut plan = compose(&h, &base(&h)).expect("composes");
    if let Some(e) = plan.events.iter_mut().find(|e| e.id == "gift") {
        e.start = StreamBoundary::Date(ym(2030, 1));
    }
    let (_, scenario) = decompose(&plan, &h);
    assert!(!scenario.event_overrides.contains_key("gift"));
}

#[test]
fn an_override_of_nothing_survives_the_split() {
    let h = with_scenario(&household(), |s| {
        s.event_overrides.insert("ghost".into(), off());
    });
    let plan = compose(&h, &base(&h)).expect("composes");
    let (_, scenario) = decompose(&plan, &h);
    assert_eq!(scenario, base(&h));
}

#[test]
fn compose_and_validation_name_a_missing_policy_the_same_way() {
    let h = with_scenario(&household(), |s| s.accounts.clear());
    let from_compose = compose(&h, &base(&h)).expect_err("missing");
    let from_validation: Vec<Issue> =
        validate_scenario(&h, &base(&h)).into_iter().filter(|i| i.code == "missing_policy").collect();
    assert_eq!(from_compose, from_validation);
}

#[test]
fn a_missing_stream_of_a_shared_event_is_reported_at_the_shared_event() {
    let mut h = household();
    h.events.push(event(
        "cut",
        StreamBoundary::PlanStart,
        Some(EventEnd::For { months: 6 }),
        vec![Effect::ScaleStream { stream: "nothing".into(), factor: 0.5 }],
    ));
    let issues = validate_household(&h);
    assert!(issues.iter().any(|i| i.path == "events[2].effects[0].stream"), "{issues:?}");
}

#[test]
fn a_property_an_event_creates_can_be_used_and_cannot_clash() {
    use retirecraft_core::model::event::PlannedProperty;
    let buy = |id: &str| Effect::BuyProperty {
        property: PlannedProperty {
            id: id.into(),
            name: id.into(),
            usage: PropertyUse::Other,
            owners: vec![("a".into(), 1.0)],
            growth: GrowthRule::None,
            pack: PackData::default(),
        },
        price: 1.0,
        costs: 0.0,
        from: None,
        loan: None,
    };
    let sell = Effect::SellProperty { property: "flat".into(), share: 1.0, costs: 0.0, proceeds_to: "cash".into() };
    let mut h = household();
    h.events.push(event("buy", StreamBoundary::Date(ym(2028, 1)), None, vec![buy("flat")]));
    h.events.push(event("sell", StreamBoundary::Date(ym(2035, 1)), None, vec![sell]));
    assert_eq!(validate_household(&h), vec![]);

    h.events.push(event("again", StreamBoundary::Date(ym(2029, 1)), None, vec![buy("flat")]));
    assert!(validate_household(&h).iter().any(|i| i.code == "duplicate_id"));
}

#[test]
fn nothing_may_anchor_to_a_shared_event_the_scenario_switches_off() {
    let mut h = household();
    if let Some(s) = h.scenarios.first_mut() {
        s.event_overrides.insert("gift".into(), off());
        let mut late = s.streams.first().cloned().expect("a stream");
        late.id = "late".into();
        late.end = StreamBoundary::Event {
            id: "gift".into(),
            edge: retirecraft_core::model::stream::EventEdge::Start,
            offset_months: 0,
        };
        s.streams.push(late);
    }
    assert!(validate_household(&h).iter().any(|i| i.code == "unknown_reference"));

    // With a detached copy of the same id the anchor resolves.
    if let Some(s) = h.scenarios.first_mut() {
        s.events.push(event("gift", StreamBoundary::Date(ym(2030, 1)), None, vec![lump(1.0, Some("cash"))]));
    }
    assert_eq!(validate_household(&h), vec![]);
}

#[test]
fn stress_tests_are_checked() {
    let h = with_scenario(&household(), |s| {
        let mut bad = stress("bad", true);
        bad.start = StressStart::Boundary(StreamBoundary::AtRetirement("nobody".into()));
        bad.years = 0;
        bad.inflation = Some(-5.0);
        s.stress = vec![bad];
    });
    let issues = validate_household(&h);
    for path in ["scenarios[0].stress[0].start", "scenarios[0].stress[0].years", "scenarios[0].stress[0].inflation"] {
        assert!(issues.iter().any(|i| i.path == path), "{path} missing from {issues:?}");
    }
}

#[test]
fn a_person_listed_twice_as_an_owner_is_an_issue() {
    let mut h = household();
    h.properties.push(Property {
        id: "home".into(),
        name: "Home".into(),
        usage: PropertyUse::MainHome,
        owners: vec![("a".into(), 0.5), ("a".into(), 0.5)],
        observations: vec![],
        cost_basis: None,
        growth: GrowthRule::None,
        pack: PackData::default(),
    });
    assert!(validate_household(&h).iter().any(|i| i.code == "duplicate_id" && i.path == "properties[0].owners[1]"));
}

#[test]
fn years_and_ages_that_cannot_be_are_issues() {
    let mut h = household();
    h.as_of = ym(i32::MAX, 1);
    if let Some(p) = h.people.first_mut() {
        p.birth = Date { year: -5000, month: 1, day: 1 };
    }
    h.events.push(event(
        "old",
        StreamBoundary::AtAge(Who::Person("a".into()), 200),
        None,
        vec![lump(1.0, Some("cash"))],
    ));
    let issues = validate_household(&h);
    let at = |code: &str, path: &str| issues.iter().any(|i| i.code == code && i.path == path);
    assert!(at("year_out_of_range", "as_of"), "{issues:?}");
    assert!(at("year_out_of_range", "people[0].birth"), "{issues:?}");
    assert!(at("age_out_of_range", "events[2].start"), "{issues:?}");
}

#[test]
fn the_checks_eelozano_made_that_name_no_country_are_kept() {
    use retirecraft_core::model::account::{Contribution, ContributionRule};
    use retirecraft_core::model::drawdown::{DrawdownPhase, PhaseRule, PhaseStart};
    let h = with_scenario(&household(), |s| {
        if let Some(p) = s.people.get_mut("a") {
            p.retirement = ym(1960, 1); // before the birth in 1966
        }
        s.assumptions.inflation = Some(-1.5);
        s.assumptions.reinvest_into = Some("pot".into());
        let mut orphan = s.streams.first().cloned().expect("a stream");
        orphan.id = "x".into();
        orphan.owner = None;
        orphan.survivor_percentage = Some(0.5);
        s.streams.push(orphan);
        if let Some(policy) = s.accounts.get_mut("pot") {
            policy.contributions = vec![Contribution {
                id: "c".into(),
                name: "c".into(),
                rule: ContributionRule::FlatAmount { amount: 1.0, growth: GrowthRule::None },
                start: StreamBoundary::PlanStart,
                end: StreamBoundary::PlanEnd,
            }];
            policy.one_time = vec![OneTimeContribution {
                id: "c".into(),
                name: "c".into(),
                amount: 1.0,
                growth: GrowthRule::None,
                date: StreamBoundary::PlanStart,
            }];
        }
        s.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
            id: "p".into(),
            name: "p".into(),
            start: PhaseStart::Boundary(StreamBoundary::PlanEnd),
            rule: PhaseRule::Stack,
            stack: vec![],
        }]);
    });
    let issues = validate_household(&h);
    let found = codes(&issues);
    for code in [
        "retirement_before_birth",
        "out_of_range",
        "reinvest_account_role",
        "survivor_without_owner",
        "duplicate_id",
        "one_time_date",
        "first_phase_start",
    ] {
        assert!(found.contains(&code), "{code} missing from {found:?}");
    }
    let empty = with_scenario(&household(), |s| s.drawdown = DrawdownPolicy::Phased(vec![]));
    assert!(codes(&validate_household(&empty)).contains(&"no_phases"));
}

/// Every number in the model that can be NaN is reported, so a hostile file can't get one through.
#[test]
fn a_nan_anywhere_is_reported() {
    use retirecraft_core::model::account::{Contribution, ContributionRule, EmployerRule, MatchTier, StepUp};
    use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
    use retirecraft_core::spending::{GuardrailMeasure, Restore};
    let nan = f64::NAN;
    let h = with_scenario(&household(), |s| {
        s.assumptions.inflation = Some(nan);
        s.assumptions.returns.moderate = Some(nan);
        s.assumptions.volatility.aggressive = Some(nan);
        s.assumptions.correlation = Some(Correlation::Matrix(vec![vec![nan; 5]; 5]));
        s.assumptions.survivor_expense_factor = Some(nan);
        if let Some(stream) = s.streams.first_mut() {
            stream.growth = GrowthRule::Inflation { floor: Some(nan), cap: Some(nan) };
        }
        s.stress =
            vec![StressSequence { returns: StressReturns::AllTiers(nan), inflation: Some(nan), ..stress("s", true) }];
        s.spending_rule = SpendingRule::Guardrail {
            measure: GuardrailMeasure::PlannedPath,
            trigger: nan,
            release: nan,
            cut: nan,
            restore: Restore::InSteps(nan),
        };
        s.annuities = vec![AnnuityEvent {
            from: "pot".into(),
            when: StreamBoundary::PlanStart,
            amount: AnnuityAmount::Share(nan),
            tax_free_first: false,
            rate: nan,
            escalation: Escalation::Fixed(nan),
            survivor: None,
            guarantee_years: None,
        }];
        if let Some(policy) = s.accounts.get_mut("pot") {
            policy.employer = Some(EmployerRule {
                fixed_percent: nan,
                tiers: vec![MatchTier { employee_percent: nan, match_percent: nan }],
            });
            policy.contributions = vec![Contribution {
                id: "c".into(),
                name: "c".into(),
                rule: ContributionRule::PercentOfEarnings {
                    percent: nan,
                    step_up: Some(StepUp { points_per_year: nan, cap: nan }),
                },
                start: StreamBoundary::PlanStart,
                end: StreamBoundary::PlanEnd,
            }];
        }
    });
    let issues = validate_household(&h);
    let reported: std::collections::BTreeSet<&str> =
        issues.iter().filter(|i| i.code == "not_finite").map(|i| i.path.as_str()).collect();
    for path in [
        "scenarios[0].assumptions.inflation",
        "scenarios[0].assumptions.returns.moderate",
        "scenarios[0].assumptions.volatility.aggressive",
        "scenarios[0].assumptions.correlation[2][3]",
        "scenarios[0].assumptions.survivor_expense_factor",
        "scenarios[0].streams[0].growth.Inflation.floor",
        "scenarios[0].streams[0].growth.Inflation.cap",
        "scenarios[0].stress[0].returns",
        "scenarios[0].stress[0].inflation",
        "scenarios[0].spending_rule.trigger",
        "scenarios[0].spending_rule.release",
        "scenarios[0].spending_rule.cut",
        "scenarios[0].spending_rule.restore",
        "scenarios[0].annuities[0].amount",
        "scenarios[0].annuities[0].rate",
        "scenarios[0].annuities[0].escalation",
        "scenarios[0].accounts.pot.employer.fixed_percent",
        "scenarios[0].accounts.pot.employer.tiers[0].employee_percent",
        "scenarios[0].accounts.pot.employer.tiers[0].match_percent",
        "scenarios[0].accounts.pot.contributions[0].rule.percent",
        "scenarios[0].accounts.pot.contributions[0].rule.step_up.points_per_year",
        "scenarios[0].accounts.pot.contributions[0].rule.step_up.cap",
    ] {
        assert!(reported.contains(path), "{path} not reported; got {reported:?}");
    }
}

#[test]
fn property_sale_proceeds_may_enter_only_cash_or_taxable_accounts() {
    use retirecraft_core::model::event::PlannedProperty;
    let sell = |id: &str, to: &str| {
        event(
            id,
            StreamBoundary::Date(ym(2035, 1)),
            None,
            vec![Effect::SellProperty { property: "flat".into(), share: 1.0, costs: 0.0, proceeds_to: to.into() }],
        )
    };
    let buy = Effect::BuyProperty {
        property: PlannedProperty {
            id: "flat".into(),
            name: "flat".into(),
            usage: PropertyUse::Other,
            owners: vec![("a".into(), 1.0)],
            growth: GrowthRule::None,
            pack: PackData::default(),
        },
        price: 1.0,
        costs: 0.0,
        from: None,
        loan: None,
    };
    let mut h = household();
    for (id, role) in [("brokerage", Role::Taxable), ("wrapper", Role::TaxFreeWrapper), ("health", Role::HealthWrapper)]
    {
        h.accounts.push(account(id, role));
        if let Some(s) = h.scenarios.first_mut() {
            s.accounts.insert(id.into(), AccountPolicy::default());
        }
    }
    h.events.push(event("buy", StreamBoundary::Date(ym(2028, 1)), None, vec![buy]));
    h.events.push(sell("sell-cash", "cash"));
    h.events.push(sell("sell-brokerage", "brokerage"));
    assert_eq!(validate_household(&h), vec![]);

    // A pension, a tax-free wrapper and a health wrapper are not cash or taxable.
    for (to, named) in [("pot", "pot"), ("wrapper", "wrapper"), ("health", "health")] {
        let mut refused = h.clone();
        refused.events.push(sell(&format!("sell-{to}"), to));
        let issues = validate_household(&refused);
        let found: Vec<_> = issues.iter().filter(|i| i.code == "income_account_role").collect();
        assert_eq!(found.len(), 1, "{issues:?}");
        assert!(found.iter().all(|i| i.path == "events[5].effects[0].proceeds_to" && i.message.contains(named)));
    }
    // The refusal says what was refused: a sale's message differs from a lump sum's.
    let mut both = h.clone();
    both.events.push(sell("sell-pot", "pot"));
    both.events.push(event("gift-pot", StreamBoundary::PlanStart, None, vec![lump(1.0, Some("pot"))]));
    let issues = validate_household(&both);
    let message_at = |path: &str| issues.iter().find(|i| i.code == "income_account_role" && i.path == path);
    let sale = message_at("events[5].effects[0].proceeds_to").map(|i| i.message.clone());
    let gift = message_at("events[6].effects[0].account").map(|i| i.message.clone());
    assert!(sale.is_some() && gift.is_some(), "{issues:?}");
    assert_ne!(sale, gift);
}

#[test]
fn a_source_that_disagrees_with_its_value_is_refused() {
    use retirecraft_core::model::assumptions::AssumptionSource;
    assert!(validate_household(&household()).is_empty());
    let mismatches = |edit: &dyn Fn(&mut Assumptions)| {
        let h = with_scenario(&household(), |s| edit(&mut s.assumptions));
        validate_household(&h).into_iter().filter(|i| i.code == "assumption_source_mismatch").count()
    };
    assert_eq!(mismatches(&|a| a.inflation = None), 1, "no value, yet Entered");
    assert_eq!(mismatches(&|a| a.sources.correlation = AssumptionSource::NotEntered), 1, "a value, yet not entered");
    assert_eq!(
        mismatches(&|a| {
            a.inflation = None;
            a.sources.inflation = AssumptionSource::NotEntered;
        }),
        0,
        "not entered, and said so"
    );
    let cited =
        |source: &str| AssumptionSource::Cited { pack: "pack".into(), source: source.into(), figures_year: 2026 };
    assert_eq!(mismatches(&|a| a.sources.inflation = cited("S1")), 0, "a citation");
    assert_eq!(mismatches(&|a| a.sources.inflation = cited(" ")), 1, "a citation with no source");
}

#[test]
fn a_field_out_of_region_is_left_out_and_its_stored_value_is_ignored_not_deleted() {
    // #626: `regions` names where a field applies; empty is every region, and a household with no region is asked all.
    let spec = |name, regions| FieldSpec {
        name,
        label_key: name,
        ty: FieldType::Bool,
        required: false,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced: false,
        regions,
    };
    let set = FieldSet { fields: vec![spec("everywhere", &[]), spec("north", &["n"]), spec("south", &["s", "t"])] };
    let names =
        |regions: &[&str]| -> Vec<&'static str> { set.in_regions(regions).fields.iter().map(|f| f.name).collect() };
    assert_eq!(names(&["n"]), ["everywhere", "north"]);
    assert_eq!(names(&["t"]), ["everywhere", "south"]);
    // A household that moves is asked what either region asks.
    assert_eq!(names(&["n", "s"]), ["everywhere", "north", "south"]);
    assert_eq!(names(&[]), ["everywhere", "north", "south"]);
    // What a check reads leaves the value out; what is stored is the caller's own, untouched.
    let stored = PackData(serde_json::json!({ "everywhere": true, "north": true }));
    let read = set.data_in_regions(&stored, &["s"]);
    assert_eq!(read.0, serde_json::json!({ "everywhere": true }));
    assert_eq!(stored.0["north"], true);
    assert_eq!(set.data_in_regions(&stored, &["n"]), stored);
}

#[test]
fn a_required_field_limited_to_regions_is_refused() {
    let field = |required, regions| FieldSpec {
        name: "f",
        label_key: "f",
        ty: FieldType::Bool,
        required,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced: false,
        regions,
    };
    let codes = |f| -> Vec<String> {
        validate_field_set("person_fields", &FieldSet { fields: vec![f] }).into_iter().map(|i| i.code).collect()
    };
    assert_eq!(codes(field(true, &["n"])), ["required_in_regions"]);
    assert!(codes(field(true, &[])).is_empty() && codes(field(false, &["n"])).is_empty());
}
