//! The write operations of scenarios, streams, policies, events, debts and property, and the removal cascade (docs/07
//! §5.2, §9.2, §9.4), through the registry as the GUI, the CLI and MCP call them. Each check is a relation between the
//! household before and after (rule 28).

use retirecraft_core::Character;
use retirecraft_core::Date;
use retirecraft_core::PackData;
use retirecraft_core::YearMonth;
use retirecraft_core::debt::{DebtObservation, Liability, LiabilityKind, RateStep, Repayment};
use retirecraft_core::model::account::AccountPolicy;
use retirecraft_core::model::dependant::{Dependant, Relationship};
use retirecraft_core::model::drawdown::{
    DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackEntry, StackSource,
};
use retirecraft_core::model::event::{
    Effect, Event, EventCategory, EventEnd, EventOverride, Overpayment, PlannedLoan, PlannedProperty,
};
use retirecraft_core::model::household::{Household, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::policy::{
    AnnuityAmount, AnnuityEvent, ConversionPolicy, ConversionRule, Escalation, RegionMove,
};
use retirecraft_core::model::stream::{
    CashFlowStream, EventEdge, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use retirecraft_core::property::{Property, PropertyUse, ValueObservation};
use retirecraft_core::returns::{ReturnBasis, StressReturns, StressSequence, StressStart};
use retirecraft_core::spending::{GuardrailMeasure, Restore, SpendingRule};
use retirecraft_core::validation::validate_household;
use retirecraft_ops::{OpError, Session, call, sample};
use serde::Serialize;
use serde_json::{Value, json};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn value<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).unwrap()
}

fn household(session: &Session) -> Household {
    session.household(sample::ID).unwrap()
}

fn run(session: &Session, op: &str, args: Value) -> Result<Value, OpError> {
    let mut args = args;
    args["household"] = json!(sample::ID);
    call(session, op, args)
}

fn expense_flow() -> Effect {
    Effect::Flow {
        direction: StreamDirection::Expense,
        annual_amount: 1000.0,
        growth: GrowthRule::None,
        class: SpendingClass::Essential,
        character: Character::Earnings,
        counterparty: None,
    }
}

fn event(id: &str, start: StreamBoundary, end: Option<EventEnd>, effects: Vec<Effect>) -> Event {
    Event {
        id: id.to_owned(),
        name: id.to_owned(),
        category: EventCategory::Other,
        about: None,
        start,
        end,
        effects,
        note: String::new(),
    }
}

fn stream(id: &str, owner: Option<&str>, start: StreamBoundary, end: StreamBoundary) -> CashFlowStream {
    CashFlowStream {
        id: id.to_owned(),
        name: id.to_owned(),
        owner: owner.map(str::to_owned),
        direction: StreamDirection::Expense,
        annual_amount: 500.0,
        start,
        end,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::Earnings,
        class: SpendingClass::Essential,
    }
}

/// The sample with a second person, a dependant, a debt secured on a property, a second scenario, shared and own
/// events that refer to all of them, streams, and a phased drawdown: something for each removal to take references
/// out of. It projects in every scenario.
fn rich() -> Household {
    let mut h = sample::household().unwrap();
    h.people.push(Person {
        id: "sam".to_owned(),
        name: "Sam".to_owned(),
        birth: Date { year: 1968, month: 2, day: 3 },
        pack: PackData::default(),
    });
    h.dependants.push(Dependant {
        id: "kid".to_owned(),
        name: "Kit".to_owned(),
        birth: Date { year: 2012, month: 3, day: 2 },
        relationship: Relationship::Child,
        pack: PackData::default(),
    });
    let mut side = h.accounts.iter().find(|a| a.id == "savings").unwrap().clone();
    side.id = "side".to_owned();
    side.name = "Side account".to_owned();
    h.accounts.push(side);
    h.properties.push(Property {
        id: "home".to_owned(),
        name: "Home".to_owned(),
        usage: PropertyUse::MainHome,
        owners: vec![("alex".to_owned(), 0.5), ("sam".to_owned(), 0.5)],
        observations: vec![ValueObservation { as_of: ym(2026, 1), value: 300_000.0 }],
        cost_basis: None,
        growth: GrowthRule::None,
        pack: PackData::default(),
    });
    h.liabilities.push(Liability {
        id: "mortgage".to_owned(),
        name: "Mortgage".to_owned(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("alex".to_owned(), 0.5), ("sam".to_owned(), 0.5)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance: 90_000.0 }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.04 }],
        repayment: Repayment::Payment { monthly: 900.0 },
        secured_on: Some("home".to_owned()),
    });
    let at_retirement = StreamBoundary::AtRetirement("alex".to_owned());
    let mut uni = event(
        "uni",
        StreamBoundary::AtAge(Who::Dependant("kid".to_owned()), 18),
        Some(EventEnd::For { months: 36 }),
        vec![expense_flow()],
    );
    uni.about = Some(Who::Dependant("kid".to_owned()));
    let after_uni = event(
        "after-uni",
        StreamBoundary::Event { id: "uni".to_owned(), edge: EventEdge::End, offset_months: 0 },
        Some(EventEnd::For { months: 12 }),
        vec![expense_flow()],
    );
    let payoff = event(
        "payoff",
        StreamBoundary::DebtCleared("mortgage".to_owned()),
        None,
        vec![Effect::ScaleContribution { account: "wrapper".to_owned(), factor: 2.0 }],
    );
    let clear = event(
        "clear",
        StreamBoundary::Date(ym(2030, 1)),
        None,
        vec![
            Effect::Overpay {
                liability: "mortgage".to_owned(),
                amount: Overpayment::ClearInFull,
                from: Some("savings".to_owned()),
            },
            Effect::LumpSum {
                direction: StreamDirection::Expense,
                amount: 500.0,
                real: true,
                character: Character::Earnings,
                account: Some("side".to_owned()),
                counterparty: Some(Who::Person("sam".to_owned())),
            },
        ],
    );
    let parttime = event(
        "parttime",
        StreamBoundary::Date(ym(2029, 1)),
        None,
        vec![Effect::ScaleStream { stream: "pay".to_owned(), factor: 0.5 }],
    );
    let downsize = event(
        "downsize",
        StreamBoundary::Date(ym(2036, 1)),
        None,
        vec![
            Effect::SellProperty {
                property: "home".to_owned(),
                share: 1.0,
                costs: 0.0,
                proceeds_to: "savings".to_owned(),
            },
            Effect::BuyProperty {
                property: PlannedProperty {
                    id: "flat".to_owned(),
                    name: "Flat".to_owned(),
                    usage: PropertyUse::MainHome,
                    owners: vec![("alex".to_owned(), 0.5), ("sam".to_owned(), 0.5)],
                    growth: GrowthRule::None,
                    pack: PackData::default(),
                },
                price: 100_000.0,
                costs: 0.0,
                from: Some("savings".to_owned()),
                loan: None,
            },
        ],
    );
    let detached = event(
        "parttime",
        StreamBoundary::Date(ym(2031, 1)),
        None,
        vec![Effect::ScaleStream { stream: "pay".to_owned(), factor: 0.8 }],
    );
    h.events = vec![uni, after_uni, payoff, clear, parttime, downsize];
    let gift = event(
        "gift",
        at_retirement.clone(),
        None,
        vec![Effect::LumpSum {
            direction: StreamDirection::Expense,
            amount: 100.0,
            real: true,
            character: Character::Earnings,
            account: Some("savings".to_owned()),
            counterparty: Some(Who::Dependant("kid".to_owned())),
        }],
    );
    let Some(base) = h.scenarios.first_mut() else { return h };
    base.people.insert("sam".to_owned(), PersonPolicy { retirement: ym(2034, 2), life_expectancy_age: 90 });
    base.accounts.insert("side".to_owned(), AccountPolicy::default());
    base.streams.push(stream(
        "sam-pay",
        Some("sam"),
        StreamBoundary::PlanStart,
        StreamBoundary::AtRetirement("sam".to_owned()),
    ));
    base.streams.push(stream("rent", None, at_retirement, StreamBoundary::AtDeath("sam".to_owned())));
    base.events.push(gift);
    // A detached copy of the shared `parttime`: the scenario's own, with the shared one off here.
    base.events.push(detached);
    base.event_overrides
        .insert("parttime".to_owned(), EventOverride { enabled: Some(false), ..EventOverride::default() });
    base.assumptions.sweep_surplus_from = Some(StreamBoundary::AtRetirement("sam".to_owned()));
    base.spending_rule = SpendingRule::Guardrail {
        measure: GuardrailMeasure::WithdrawalRate { until: Some(StreamBoundary::AtRetirement("sam".to_owned())) },
        trigger: 1.2,
        release: 0.8,
        cut: 0.1,
        restore: Restore::AtOnce,
    };
    base.drawdown = DrawdownPolicy::Phased(vec![DrawdownPhase {
        id: "p1".to_owned(),
        name: "All".to_owned(),
        start: PhaseStart::Boundary(StreamBoundary::PlanStart),
        rule: PhaseRule::Stack,
        stack: ["savings", "side", "pension"]
            .iter()
            .map(|a| StackEntry { source: StackSource::Account((*a).to_owned()), floor: 0.0 })
            .collect(),
    }]);
    let mut alt = base.clone();
    alt.id = "alt".to_owned();
    alt.name = "Alternative".to_owned();
    h.scenarios.push(alt);
    h
}

fn held(h: Household) -> Session {
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

fn projects(session: &Session) {
    for scenario in household(session).scenarios {
        let args = json!({"household": sample::ID, "scenario": scenario.id, "method": "deterministic"});
        call(session, "project", args).unwrap_or_else(|e| panic!("scenario {}: {e}", scenario.id));
    }
}

/// Whether `id` is still named anywhere in the household.
fn names(h: &Household, id: &str) -> bool {
    serde_json::to_string(h).unwrap().contains(&format!("\"{id}\""))
}

#[test]
fn the_fixture_is_a_valid_household_that_projects() {
    let session = held(rich());
    assert!(validate_household(&household(&session)).is_empty(), "{:?}", validate_household(&household(&session)));
    projects(&session);
}

#[test]
fn a_preview_changes_nothing_and_lists_what_the_removal_would_change() {
    let session = held(rich());
    let before = household(&session);
    for (op, id) in [("remove_account", "savings"), ("remove_dependant", "kid"), ("remove_liability", "mortgage")] {
        let previewed = run(&session, op, json!({"id": id})).unwrap();
        assert_eq!(previewed["preview"], true, "{op}");
        assert!(!previewed["changes"].as_array().unwrap().is_empty(), "{op} has references to list: {previewed}");
        assert_eq!(household(&session), before, "{op}: a preview changes nothing");
        assert_eq!(session.can_undo_redo(), (false, false), "{op}: a preview is not journalled");
        // `confirm: false` is no confirmation.
        let again = run(&session, op, json!({"id": id, "confirm": false})).unwrap();
        assert_eq!(again["preview"], true);
        assert_eq!(household(&session), before);
    }
    let missing = run(&session, "remove_account", json!({"id": "no-such"})).unwrap_err();
    assert!(matches!(missing, OpError::BadArgs(_)), "{missing}");
}

#[test]
fn what_a_preview_lists_is_what_the_removal_then_does() {
    let cases: [(&str, Value); 10] = [
        ("remove_account", json!({"id": "savings"})),
        ("remove_dependant", json!({"id": "kid"})),
        ("remove_person", json!({"id": "sam"})),
        ("remove_liability", json!({"id": "mortgage"})),
        ("remove_property", json!({"id": "home"})),
        ("remove_stream", json!({"id": "pay", "scenario": "base"})),
        ("remove_event", json!({"id": "uni", "scope": "household"})),
        ("remove_event", json!({"id": "gift", "scope": "scenario", "scenario": "base"})),
        ("remove_entitlement", json!({"id": "fixed"})),
        ("delete_scenario", json!({"id": "alt"})),
    ];
    for (op, args) in cases {
        let session = held(rich());
        let before = household(&session);
        let previewed = run(&session, op, args.clone()).unwrap_or_else(|e| panic!("{op}: {e}"));
        assert_eq!(household(&session), before, "{op}: a preview changes nothing");
        let mut args = args;
        args["confirm"] = json!(true);
        let done = run(&session, op, args).unwrap();
        assert_eq!(previewed["changes"], done["changes"], "{op}");
    }
}

#[test]
fn a_confirmed_removal_strips_every_reference_and_the_household_still_projects() {
    // Each removal on a fresh fixture: no id is named afterwards, and every scenario still projects.
    let cases: [(&str, Value, &str); 9] = [
        ("remove_account", json!({"id": "savings"}), "savings"),
        ("remove_account", json!({"id": "side"}), "side"),
        ("remove_dependant", json!({"id": "kid"}), "kid"),
        ("remove_liability", json!({"id": "mortgage"}), "mortgage"),
        ("remove_property", json!({"id": "home"}), "home"),
        ("remove_event", json!({"id": "uni", "scope": "household"}), "uni"),
        ("remove_event", json!({"id": "gift", "scope": "scenario", "scenario": "base"}), "gift"),
        ("remove_stream", json!({"id": "sam-pay", "scenario": "base"}), "sam-pay"),
        ("remove_person", json!({"id": "sam"}), "sam"),
    ];
    for (op, mut args, id) in cases {
        let session = held(rich());
        args["confirm"] = json!(true);
        run(&session, op, args).unwrap_or_else(|e| panic!("{op} {id}: {e}"));
        let after = household(&session);
        // `gift` and `sam-pay` are removed from one scenario; the other still has its own copy.
        match id {
            "gift" | "sam-pay" => {
                let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
                let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
                let (in_base, in_alt) = match id {
                    "gift" => (base.events.iter().any(|e| e.id == id), alt.events.iter().any(|e| e.id == id)),
                    _ => (base.streams.iter().any(|x| x.id == id), alt.streams.iter().any(|x| x.id == id)),
                };
                assert!(!in_base && in_alt, "{id}: gone from the one scenario, kept in the other");
            }
            _ => assert!(!names(&after, id), "{op} {id}: still named"),
        }
        assert!(validate_household(&after).is_empty(), "{op} {id}: {:?}", validate_household(&after));
        projects(&session);
    }
}

#[test]
fn removing_a_person_takes_their_streams_and_shares_their_part_and_refuses_when_they_own_an_account() {
    let session = held(rich());
    run(&session, "remove_person", json!({"id": "sam", "confirm": true})).unwrap();
    let after = household(&session);
    let home = after.properties.iter().find(|p| p.id == "home").unwrap();
    assert_eq!(home.owners, [("alex".to_owned(), 1.0)], "the share passes to the other owner");
    for scenario in &after.scenarios {
        assert!(scenario.streams.iter().all(|s| s.id != "sam-pay"), "owned by Sam");
        let rent = scenario.streams.iter().find(|s| s.id == "rent").unwrap();
        assert!(matches!(rent.end, StreamBoundary::Date(_)), "timed by Sam: it keeps its end, as a month");
    }

    // Someone who owns an account is not removed: nothing is left to own it. The preview says so as well.
    let session = held(rich());
    let before = household(&session);
    for args in [json!({"id": "alex", "confirm": true}), json!({"id": "alex"})] {
        let refused = run(&session, "remove_person", args).unwrap_err();
        assert_eq!(refused.code(), "invalid_plan");
    }
    assert_eq!(household(&session), before);
}

#[test]
fn removing_a_stream_switches_off_the_shared_event_that_scales_it_in_that_scenario_only() {
    let session = held(rich());
    let before = household(&session);
    run(&session, "remove_stream", json!({"id": "pay", "scenario": "base", "confirm": true})).unwrap();
    let after = household(&session);
    let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
    let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
    assert_eq!(base.event_overrides["parttime"].enabled, Some(false));
    let was = before.scenarios.iter().find(|s| s.id == "alt").unwrap();
    assert_eq!(alt.event_overrides, was.event_overrides, "another scenario keeps its stream and the event");
    assert!(alt.streams.iter().any(|s| s.id == "pay"));
    assert!(validate_household(&after).is_empty());
}

#[test]
fn an_event_whose_only_effect_is_taken_goes_with_it_and_so_does_what_is_anchored_to_it() {
    let session = held(rich());
    let removed = run(&session, "remove_liability", json!({"id": "mortgage", "confirm": true})).unwrap();
    let after = household(&session);
    // `payoff` starts when the debt is cleared: it keeps its timing, as a month. `clear` loses its overpayment but
    // keeps its lump sum.
    let payoff = after.events.iter().find(|e| e.id == "payoff").unwrap();
    assert!(matches!(payoff.start, StreamBoundary::Date(_)));
    assert!(
        removed["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["item"] == "event \"payoff\"" && c["change"].as_str().unwrap().starts_with("start fixed at "))
    );
    let clear = after.events.iter().find(|e| e.id == "clear").unwrap();
    assert_eq!(clear.effects.len(), 1);

    // Removing `uni` keeps `after-uni`, which starts when it ends, at the month that is today.
    let session = held(rich());
    run(&session, "remove_event", json!({"id": "uni", "scope": "household", "confirm": true})).unwrap();
    let after = household(&session);
    assert!(matches!(after.events.iter().find(|e| e.id == "after-uni").unwrap().start, StreamBoundary::Date(_)));
    projects(&session);
}

#[test]
fn undoing_a_cascade_restores_every_reference_in_one_step_and_redo_removes_them_again() {
    for (op, args) in [
        ("remove_account", json!({"id": "savings"})),
        ("remove_dependant", json!({"id": "kid"})),
        ("remove_liability", json!({"id": "mortgage"})),
        ("remove_person", json!({"id": "sam"})),
        ("remove_stream", json!({"id": "pay", "scenario": "base"})),
        ("remove_event", json!({"id": "uni", "scope": "household"})),
    ] {
        let session = held(rich());
        let before = household(&session);
        let mut args = args;
        args["confirm"] = json!(true);
        run(&session, op, args).unwrap();
        let after = household(&session);
        assert_ne!(after, before, "{op}");
        let undone = call(&session, "undo", json!({})).unwrap();
        assert_eq!(undone["operation"], op);
        assert_eq!(household(&session), before, "{op}: one undo restores the household and its references");
        call(&session, "redo", json!({})).unwrap();
        assert_eq!(household(&session), after, "{op}");
        assert_eq!(session.can_undo_redo(), (true, false));
    }
}

#[test]
fn an_optional_reference_is_cleared_and_what_it_times_keeps_its_date() {
    let mut h = rich();
    let Some(base) = h.scenarios.first_mut() else { return };
    base.annuities.push(AnnuityEvent {
        from: "pension".to_owned(),
        when: StreamBoundary::AtRetirement("alex".to_owned()),
        amount: AnnuityAmount::Share(0.5),
        tax_free_first: false,
        rate: 0.05,
        escalation: Escalation::Level,
        survivor: Some(("sam".to_owned(), 0.5)),
        guarantee_years: None,
    });
    base.conversions.push(ConversionPolicy {
        from: "pension".to_owned(),
        to: "wrapper".to_owned(),
        rule: ConversionRule::Spread { total: 1000.0, years: 2 },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
        pay_tax_from: Some("side".to_owned()),
    });
    base.moves.push(RegionMove { from: StreamBoundary::AtRetirement("sam".to_owned()), region: "x".to_owned() });
    base.stress.push(StressSequence {
        name: "Early".to_owned(),
        enabled: true,
        start: StressStart::Boundary(StreamBoundary::AtRetirement("sam".to_owned())),
        years: 2,
        returns: StressReturns::AllTiers(-0.1),
        basis: ReturnBasis::Nominal,
        inflation: None,
    });
    let session = held(h);
    let before = household(&session);

    // The tax account is cleared from the conversion, which stays.
    run(&session, "remove_account", json!({"id": "side", "confirm": true})).unwrap();
    let after = household(&session);
    let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
    assert_eq!(base.conversions.len(), 1);
    assert_eq!(base.conversions[0].pay_tax_from, None);
    assert!(!names(&after, "side"));
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(household(&session), before);

    // The move and the stress test are timed by Sam: they stay, at the month they resolve to. The annuity loses its
    // survivor.
    run(&session, "remove_person", json!({"id": "sam", "confirm": true})).unwrap();
    let after = household(&session);
    let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
    assert!(matches!(base.moves[0].from, StreamBoundary::Date(_)));
    assert!(matches!(base.stress[0].start, StressStart::Boundary(StreamBoundary::Date(_))));
    assert_eq!(base.annuities.len(), 1);
    assert_eq!(base.annuities[0].survivor, None);
    assert!(!names(&after, "sam"));
}

#[test]
fn every_write_undoes_and_redoes() {
    let session = held(sample::household().unwrap());
    let base = sample::household().unwrap().scenarios.remove(0);
    let mut assumptions = base.assumptions.clone();
    assumptions.inflation = assumptions.inflation.map(|i| i + 0.01);
    let mut liability = rich().liabilities[0].clone();
    liability.owners = vec![("alex".to_owned(), 1.0)];
    liability.secured_on = None;
    let mut renamed_liability = liability.clone();
    renamed_liability.name = "Home loan".to_owned();
    let mut property = rich().properties[0].clone();
    property.owners = vec![("alex".to_owned(), 1.0)];
    let mut updated_property = property.clone();
    updated_property.name = "House".to_owned();
    let new_stream = stream("extra", None, StreamBoundary::PlanStart, StreamBoundary::PlanEnd);
    let mut changed_stream = new_stream.clone();
    changed_stream.annual_amount = 777.0;
    let scale_pay = |id: &str, factor: f64| {
        event(
            id,
            StreamBoundary::Date(ym(2030, 1)),
            None,
            vec![Effect::ScaleStream { stream: "pay".to_owned(), factor }],
        )
    };
    let shared = scale_pay("shared", 0.5);
    let mut renamed = shared.clone();
    renamed.name = "Shared, renamed".to_owned();
    let own = scale_pay("own", 0.9);
    let scaled = EventOverride { scale: Some(2.0), ..EventOverride::default() };
    let guardrail = json!({"Guardrail": {"measure": "PlannedPath", "trigger": 1.2, "release": 0.8, "cut": 0.1, "restore": "AtOnce"}});
    let stress = json!([{"name": "S", "enabled": true, "start": {"Offset": 1}, "years": 2, "returns": {"AllTiers": -0.1}, "basis": "Nominal", "inflation": null}]);
    let alex_policy = json!({"retirement": {"year": 2032, "month": 1}, "life_expectancy_age": 88});
    let annuity = AnnuityEvent {
        from: "pension".to_owned(),
        when: StreamBoundary::AtRetirement("alex".to_owned()),
        amount: AnnuityAmount::Share(0.5),
        tax_free_first: false,
        rate: 0.05,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    };
    let phased = json!({"Phased": [{"id": "p", "name": "All", "start": {"Boundary": "PlanStart"}, "rule": "Stack", "stack": [{"source": {"Account": "pension"}, "floor": 0.0}]}]});
    let a_move = RegionMove { from: StreamBoundary::PlanStart, region: "x".to_owned() };

    let steps: Vec<(&str, Value)> = vec![
        ("clone_scenario", json!({"from": "base", "id": "second", "name": "Second"})),
        ("rename_scenario", json!({"id": "second", "name": "Second, renamed"})),
        ("set_policy", json!({"scenario": "second", "kind": "person", "id": "alex", "policy": alex_policy})),
        ("add_stream", json!({"scenario": "second", "stream": value(&new_stream)})),
        ("update_stream", json!({"scenario": "second", "stream": value(&changed_stream)})),
        ("set_assumptions", json!({"scenario": "second", "assumptions": value(&assumptions)})),
        ("set_spending_rule", json!({"scenario": "second", "spending_rule": guardrail})),
        ("set_stress", json!({"scenario": "second", "stress": stress})),
        ("set_drawdown", json!({"scenario": "second", "drawdown": phased})),
        ("set_drawdown", json!({"scenario": "second", "drawdown": value(&DrawdownPolicy::Proportional)})),
        ("set_annuity_purchases", json!({"scenario": "second", "annuities": [value(&annuity)]})),
        ("set_moves", json!({"scenario": "second", "moves": [value(&a_move)]})),
        ("add_liability", json!({"liability": value(&liability)})),
        (
            "record_debt_balance",
            json!({"liability": "mortgage", "as_of": {"year": 2026, "month": 6}, "balance": 80000.0}),
        ),
        ("update_liability", json!({"liability": value(&renamed_liability)})),
        ("add_property", json!({"property": value(&property)})),
        ("update_property", json!({"property": value(&updated_property)})),
        ("record_property_value", json!({"property": "home", "as_of": {"year": 2026, "month": 6}, "value": 310000.0})),
        ("add_event", json!({"scope": "household", "event": value(&shared)})),
        ("update_event", json!({"scope": "household", "event": value(&renamed)})),
        ("add_event", json!({"scope": "scenario", "scenario": "second", "event": value(&own)})),
        ("set_event_override", json!({"scenario": "second", "event": "shared", "override": value(&scaled)})),
        ("clear_event_override", json!({"scenario": "second", "event": "shared"})),
        ("detach_event", json!({"scenario": "second", "event": "shared"})),
        ("remove_event", json!({"scope": "scenario", "scenario": "second", "id": "own", "confirm": true})),
        ("remove_event", json!({"scope": "household", "id": "shared", "confirm": true})),
        ("remove_property", json!({"id": "home", "confirm": true})),
        ("remove_liability", json!({"id": "mortgage", "confirm": true})),
        ("remove_stream", json!({"scenario": "second", "id": "extra", "confirm": true})),
        ("delete_scenario", json!({"id": "second", "confirm": true})),
    ];
    let start = household(&session);
    let mut states = vec![start.clone()];
    for (op, args) in &steps {
        let before = household(&session);
        run(&session, op, args.clone()).unwrap_or_else(|e| panic!("{op} {args}: {e}"));
        let after = household(&session);
        assert_ne!(after, before, "{op} changed the household");
        assert!(validate_household(&after).is_empty(), "{op}: {:?}", validate_household(&after));
        states.push(after);
    }
    // Back to the start through the journal, and forward again through it.
    for (i, (op, _)) in steps.iter().enumerate().rev() {
        let undone = call(&session, "undo", json!({})).unwrap();
        assert_eq!(undone["operation"], *op);
        assert_eq!(household(&session), states[i], "undo of {op}");
    }
    assert_eq!(household(&session), start);
    for (i, (op, _)) in steps.iter().enumerate() {
        let redone = call(&session, "redo", json!({})).unwrap();
        assert_eq!(redone["operation"], *op);
        assert_eq!(household(&session), states[i + 1], "redo of {op}");
    }
}

#[test]
fn scenario_and_event_listings_show_overrides_and_scopes() {
    let session = held(rich());
    let listed = run(&session, "list_scenarios", json!({})).unwrap();
    assert_eq!(listed["scenarios"].as_array().unwrap().len(), 2);
    let off = EventOverride { enabled: Some(false), ..EventOverride::default() };
    run(&session, "set_event_override", json!({"scenario": "base", "event": "uni", "override": value(&off)})).unwrap();
    let events = run(&session, "list_events", json!({"scenario": "base"})).unwrap();
    let rows = events["events"].as_array().unwrap();
    let uni = rows.iter().find(|r| r["event"]["id"] == "uni").unwrap();
    assert_eq!(uni["enabled"], false);
    assert!(rows.iter().any(|r| r["scope"] == "scenario" && r["event"]["id"] == "gift"));
    let shared_only = run(&session, "list_events", json!({})).unwrap();
    assert!(shared_only["events"].as_array().unwrap().iter().all(|r| r["scope"] == "household"));
}

#[test]
fn bad_arguments_are_refused_and_change_nothing() {
    let session = held(rich());
    let before = household(&session);
    let own = event("e", StreamBoundary::PlanStart, None, vec![expense_flow()]);
    let x = value(&stream("x", None, StreamBoundary::PlanStart, StreamBoundary::PlanEnd));
    let policy = json!({"retirement": {"year": 2030, "month": 1}, "life_expectancy_age": 90});
    let cases = [
        ("add_event", json!({"scope": "scenario", "event": value(&own)})),
        ("add_event", json!({"scope": "household", "scenario": "base", "event": value(&own)})),
        ("add_event", json!({"scope": "scenario", "scenario": "nope", "event": value(&own)})),
        ("remove_event", json!({"scope": "household", "id": "nope", "confirm": true})),
        ("set_event_override", json!({"scenario": "base", "event": "gift", "override": {}})),
        ("clear_event_override", json!({"scenario": "base", "event": "uni"})),
        ("add_stream", json!({"scenario": "nope", "stream": x})),
        ("update_stream", json!({"scenario": "base", "stream": x})),
        ("set_policy", json!({"scenario": "base", "kind": "person", "id": "nobody", "policy": policy})),
        ("set_policy", json!({"scenario": "base", "kind": "person", "id": "alex", "policy": {"surprise": 1}})),
        ("clone_scenario", json!({"from": "base", "id": "alt", "name": "Dup"})),
        ("record_debt_balance", json!({"liability": "nope", "as_of": {"year": 2026, "month": 1}, "balance": 1.0})),
        ("delete_scenario", json!({"id": "nope", "confirm": true})),
        ("set_moves", json!({"scenario": "base", "moves": [], "surprise": true})),
    ];
    for (op, args) in cases {
        let error = run(&session, op, args.clone()).unwrap_err();
        assert!(matches!(error, OpError::BadArgs(_) | OpError::NoScenario { .. }), "{op} {args}: {error}");
        assert_eq!(household(&session), before, "{op} {args}");
    }
    // A property whose owners' shares do not sum to 1 is refused by the household's own checks.
    let mut property = rich().properties[0].clone();
    property.id = "other".to_owned();
    property.owners = vec![("alex".to_owned(), 0.3)];
    let error = run(&session, "add_property", json!({"property": value(&property)})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert_eq!(household(&session), before);
    assert_eq!(session.can_undo_redo(), (false, false), "refused writes are not journalled");
}

#[test]
fn a_bad_pack_field_is_refused_when_it_is_written_and_changes_nothing() {
    let session = held(sample::household().unwrap());
    let before = household(&session);
    // The flat pack's fixed-amount entitlement needs an amount, a person has no pack fields, and a scenario's `rate`
    // is a number.
    let no_amount = json!({"id": "e", "owner": "alex", "name": "E", "kind": "flat.fixed_amount", "pack": {}});
    let mut stranger = serde_json::to_value(&before.people[0]).unwrap();
    stranger["pack"] = json!({"nickname": "x"});
    let mut scenario = serde_json::to_value(&before.scenarios[0]).unwrap();
    scenario["id"] = json!("pack-bad");
    scenario["pack"] = json!({"rate": "high"});
    let late =
        json!({"scenario": "base", "kind": "entitlement", "id": "fixed", "policy": {"pack": {"claim_age": "late"}}});
    let attempts = [
        ("add_entitlement", json!({"entitlement": no_amount})),
        ("update_person", json!({"person": stranger})),
        ("create_scenario", json!({"scenario": scenario})),
        ("set_policy", late),
    ];
    for (op, args) in attempts {
        let error = run(&session, op, args.clone()).unwrap_err();
        assert_eq!(error.code(), "invalid_plan", "{op}: {error}");
        assert!(
            error.issues().iter().any(|i| i.code.starts_with("flat.")),
            "{op}: the pack's issues are carried: {:?}",
            error.issues()
        );
        assert_eq!(household(&session), before, "{op}");
    }
    assert_eq!(session.can_undo_redo(), (false, false));
    // The same entitlement with its amount is accepted.
    let ok = json!({"id": "e", "owner": "alex", "name": "E", "kind": "flat.fixed_amount", "pack": {"annual_amount": 1000.0}});
    run(&session, "add_entitlement", json!({"entitlement": ok})).unwrap();
}

#[test]
fn the_timeline_dates_a_debt_clearing_the_schedule_falls_and_neither_changes_anything() {
    let session = held(rich());
    let before = household(&session);
    let args = json!({"scenario": "base"});
    let timeline = run(&session, "list_timeline", args.clone()).unwrap();
    let cleared = timeline["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["item"] == json!({"DebtCleared": "mortgage"}))
        .map(|e| e["when"].clone());
    assert!(cleared.is_some(), "the debt is cleared inside the plan: {timeline}");
    assert!(timeline["events"].as_object().unwrap().contains_key("uni"));
    let schedule = run(&session, "debt_schedule", json!({"scenario": "base", "liability": "mortgage"})).unwrap();
    assert_eq!(schedule["overpayments_included"], false);
    let months = schedule["months"].as_array().unwrap();
    assert!(months.windows(2).all(|w| w[1]["balance"].as_f64() <= w[0]["balance"].as_f64()), "the balance falls");
    assert!(run(&session, "list_milestones", args).unwrap()["milestones"].is_array());
    let missing = run(&session, "debt_schedule", json!({"scenario": "base", "liability": "nope"})).unwrap_err();
    assert!(matches!(missing, OpError::BadArgs(_)));
    assert_eq!(household(&session), before);
    assert_eq!(session.can_undo_redo(), (false, false));
}

#[test]
fn a_shared_event_timed_by_a_removed_person_keeps_each_scenario_s_own_month() {
    let mut h = rich();
    h.events.push(event(
        "sam-leaves",
        StreamBoundary::AtRetirement("sam".to_owned()),
        Some(EventEnd::For { months: 12 }),
        vec![expense_flow()],
    ));
    // Sam retires later in the other scenario.
    h.scenarios[1].people.insert("sam".to_owned(), PersonPolicy { retirement: ym(2040, 6), life_expectancy_age: 90 });
    let session = held(h);
    let previewed = run(&session, "remove_person", json!({"id": "sam"})).unwrap();
    assert!(previewed["changes"].as_array().unwrap().iter().any(|c| c["change"] == "start fixed at 2034-02"));
    run(&session, "remove_person", json!({"id": "sam", "confirm": true})).unwrap();
    let after = household(&session);
    let shared = after.events.iter().find(|e| e.id == "sam-leaves").unwrap();
    assert_eq!(shared.start, StreamBoundary::Date(ym(2034, 2)), "fixed in the first scenario");
    let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
    assert_eq!(alt.event_overrides["sam-leaves"].start, Some(StreamBoundary::Date(ym(2040, 6))));
    assert!(!after.scenarios[0].event_overrides.contains_key("sam-leaves"));
    projects(&session);
}

#[test]
fn a_scenario_s_pack_decisions_are_set_checked_against_the_pack_and_undone() {
    let session = held(rich());
    let before = household(&session);
    run(&session, "set_scenario_pack", json!({"scenario": "base", "pack": {"rate": 0.1}})).unwrap();
    let after = household(&session);
    assert_eq!(after.scenarios[0].pack.0, json!({"rate": 0.1}));
    assert_ne!(after, before);
    let refused =
        run(&session, "set_scenario_pack", json!({"scenario": "base", "pack": {"rate": "high"}})).unwrap_err();
    assert_eq!(refused.code(), "invalid_plan");
    assert_eq!(household(&session), after);
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(household(&session), before);
}

#[test]
fn a_debt_schedule_warns_when_an_event_overpays_the_debt_and_not_otherwise() {
    let session = held(rich());
    let schedule = run(&session, "debt_schedule", json!({"scenario": "base", "liability": "mortgage"})).unwrap();
    assert_eq!(schedule["overpayments_included"], false);
    assert_eq!(schedule["warnings"][0]["code"], "debt_schedule_without_overpayments");
    assert!(schedule["warnings"][0]["message"].is_string() && schedule["warnings"][0].get("period").is_none());
    run(&session, "remove_event", json!({"scope": "household", "id": "clear", "confirm": true})).unwrap();
    let schedule = run(&session, "debt_schedule", json!({"scenario": "base", "liability": "mortgage"})).unwrap();
    assert_eq!(schedule["warnings"], json!([]));
}

#[test]
fn removing_an_event_one_scenario_owns_leaves_another_scenario_that_buys_the_same_property_alone() {
    let mut h = rich();
    let villa = |id: &str| Effect::BuyProperty {
        property: PlannedProperty {
            id: id.to_owned(),
            name: "Villa".to_owned(),
            usage: PropertyUse::Other,
            owners: vec![("alex".to_owned(), 1.0)],
            growth: GrowthRule::None,
            pack: PackData::default(),
        },
        price: 50_000.0,
        costs: 0.0,
        from: Some("savings".to_owned()),
        loan: None,
    };
    let sell = Effect::SellProperty {
        property: "villa".to_owned(),
        share: 1.0,
        costs: 0.0,
        proceeds_to: "savings".to_owned(),
    };
    for scenario in &mut h.scenarios {
        scenario.events.push(event("buy", StreamBoundary::Date(ym(2031, 1)), None, vec![villa("villa")]));
        scenario.events.push(event("sell", StreamBoundary::Date(ym(2033, 1)), None, vec![sell.clone()]));
    }
    let session = held(h);
    assert!(validate_household(&household(&session)).is_empty());
    let before = household(&session);
    run(&session, "remove_event", json!({"id": "buy", "scope": "scenario", "scenario": "base", "confirm": true}))
        .unwrap();
    let after = household(&session);
    let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
    assert!(!base.events.iter().any(|e| e.id == "buy" || e.id == "sell"), "what sells the villa goes with it");
    let was = before.scenarios.iter().find(|s| s.id == "alt").unwrap();
    let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
    assert_eq!(
        serde_json::to_string(alt).unwrap(),
        serde_json::to_string(was).unwrap(),
        "the other scenario is untouched"
    );
    projects(&session);
}

#[test]
fn a_scenario_that_is_not_there_is_reported_as_such() {
    let session = held(rich());
    let before = household(&session);
    for (op, args) in [
        ("remove_stream", json!({"id": "pay", "scenario": "nope", "confirm": true})),
        ("remove_event", json!({"id": "gift", "scope": "scenario", "scenario": "nope", "confirm": true})),
        ("remove_event", json!({"id": "gift", "scope": "scenario", "scenario": "nope"})),
        ("delete_scenario", json!({"id": "nope", "confirm": true})),
    ] {
        let error = run(&session, op, args).unwrap_err();
        assert_eq!(error.code(), "scenario_not_found", "{op}: {error}");
    }
    assert_eq!(household(&session), before);
}

#[test]
fn a_removal_never_deletes_to_get_round_a_scenario_that_cannot_be_prepared() {
    // Alt's own plan is broken after the fact (a retirement before the plan's start month is fine, a missing person
    // policy is not): Sam's removal would need alt's month for a boundary, so it is refused instead of deleting.
    let mut h = rich();
    h.scenarios[1].people.remove("alex");
    let session = held(h);
    let before = household(&session);
    let refused = run(&session, "remove_person", json!({"id": "sam", "confirm": true})).unwrap_err();
    assert_eq!(refused.code(), "invalid_plan", "{refused}");
    assert_eq!(household(&session), before);
}

#[test]
fn removing_each_object_of_the_sample_households_in_turn_leaves_every_scenario_projecting_or_refuses() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/households");
    let mut households = vec![rich()];
    for name in ["flat-sample.yaml", "bench-60.yaml"] {
        let path = dir.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        households.push(retirecraft_store::format::decode(&text, &path).unwrap().household);
    }
    for h in households {
        let id = h.id.clone();
        let mut targets: Vec<(&str, String, Value)> = Vec::new();
        for p in &h.people {
            targets.push(("remove_person", p.id.clone(), json!({})));
        }
        for d in &h.dependants {
            targets.push(("remove_dependant", d.id.clone(), json!({})));
        }
        for a in &h.accounts {
            targets.push(("remove_account", a.id.clone(), json!({})));
        }
        for e in &h.entitlements {
            targets.push(("remove_entitlement", e.id.clone(), json!({})));
        }
        for l in &h.liabilities {
            targets.push(("remove_liability", l.id.clone(), json!({})));
        }
        for p in &h.properties {
            targets.push(("remove_property", p.id.clone(), json!({})));
        }
        for e in &h.events {
            targets.push(("remove_event", e.id.clone(), json!({"scope": "household"})));
        }
        for s in &h.scenarios {
            targets.push(("delete_scenario", s.id.clone(), json!({})));
            for x in &s.streams {
                targets.push(("remove_stream", x.id.clone(), json!({"scenario": s.id})));
            }
            for e in &s.events {
                targets.push(("remove_event", e.id.clone(), json!({"scope": "scenario", "scenario": s.id})));
            }
        }
        assert!(!targets.is_empty());
        for (op, target, extra) in targets {
            let session = Session::without_store();
            session.hold(h.clone()).unwrap();
            let mut args = extra;
            args["household"] = json!(id);
            args["id"] = json!(target);
            args["confirm"] = json!(true);
            match call(&session, op, args) {
                Ok(_) => {
                    let after = session.household(&id).unwrap();
                    assert!(
                        validate_household(&after).is_empty(),
                        "{id} {op} {target}: {:?}",
                        validate_household(&after)
                    );
                    for scenario in &after.scenarios {
                        let args = json!({"household": id, "scenario": scenario.id, "method": "deterministic"});
                        call(&session, "project", args).unwrap_or_else(|e| {
                            panic!("{id} {op} {target}: scenario {} no longer projects: {e}", scenario.id)
                        });
                    }
                }
                Err(error) => {
                    // Someone who owns an account or an entitlement is refused; nothing else is.
                    assert!(op == "remove_person" && error.code() == "invalid_plan", "{id} {op} {target}: {error}");
                    assert!(
                        !error.issues().is_empty()
                            && error.issues().iter().all(|i| i.message.contains("remove or reassign it first")),
                        "{id} {op} {target}: the refusal says what the person still owns: {:?}",
                        error.issues()
                    );
                    assert_eq!(session.household(&id).unwrap(), h, "{id} {op} {target}: a refusal changes nothing");
                }
            }
        }
    }
}

#[test]
fn a_write_whose_pack_check_could_not_run_says_so() {
    let mut h = rich();
    h.jurisdiction.pack = "no-such-pack".to_owned();
    let session = held(h);
    let renamed = run(&session, "rename_scenario", json!({"id": "alt", "name": "Other"})).unwrap();
    let codes: Vec<&str> = renamed["warnings"].as_array().unwrap().iter().filter_map(|w| w["code"].as_str()).collect();
    assert!(codes.contains(&"pack_check_skipped_unknown_pack"), "{renamed}");
    // With the pack present, nothing is skipped and nothing is said.
    let session = held(rich());
    let renamed = run(&session, "rename_scenario", json!({"id": "alt", "name": "Other"})).unwrap();
    assert!(renamed.get("warnings").is_none(), "{renamed}");
}

#[test]
fn a_shared_sale_stays_while_any_scenario_still_buys_what_it_sells() {
    let mut h = rich();
    let cottage = || Effect::BuyProperty {
        property: PlannedProperty {
            id: "cottage".to_owned(),
            name: "Cottage".to_owned(),
            usage: PropertyUse::Other,
            owners: vec![("alex".to_owned(), 1.0)],
            growth: GrowthRule::None,
            pack: PackData::default(),
        },
        price: 20_000.0,
        costs: 0.0,
        from: Some("savings".to_owned()),
        loan: None,
    };
    h.events.push(event("buy-cottage", StreamBoundary::Date(ym(2031, 1)), None, vec![cottage()]));
    h.events.push(event(
        "sell-cottage",
        StreamBoundary::Date(ym(2033, 1)),
        None,
        vec![Effect::SellProperty {
            property: "cottage".to_owned(),
            share: 1.0,
            costs: 0.0,
            proceeds_to: "savings".to_owned(),
        }],
    ));
    // `base` detaches the purchase: its own copy, with the shared one off there. (`detach_event` itself is refused for
    // a purchase, because the copy would buy the same property twice; a household can still hold such a copy.)
    if let Some(shared) = h.events.iter().find(|e| e.id == "buy-cottage").cloned() {
        h.scenarios[0].events.push(shared);
        h.scenarios[0]
            .event_overrides
            .insert("buy-cottage".to_owned(), EventOverride { enabled: Some(false), ..EventOverride::default() });
    }
    let session = held(h);
    run(&session, "remove_event", json!({"scope": "household", "id": "buy-cottage", "confirm": true})).unwrap();
    let after = household(&session);
    assert!(validate_household(&after).is_empty(), "{:?}", validate_household(&after));
    let base = after.scenarios.iter().find(|s| s.id == "base").unwrap();
    let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
    // The shared sale cannot outlive the shared purchase (a shared event can only sell what the household or a shared
    // event has), so `base`, which still buys the cottage, takes its own copy; `alt` buys none and sells none.
    assert!(!after.events.iter().any(|e| e.id == "sell-cottage"));
    assert!(base.events.iter().any(|e| e.id == "buy-cottage"), "base keeps its own purchase");
    let sells = |s: &retirecraft_core::model::household::Scenario| {
        s.events.iter().any(|e| {
            e.effects.iter().any(|x| matches!(x, Effect::SellProperty { property, .. } if property == "cottage"))
        })
    };
    assert!(sells(base), "base still sells the cottage it buys");
    assert!(!sells(alt));
    assert!(alt.events.iter().all(|e| e.id != "sell-cottage"), "alt buys none, so it does not sell");
    projects(&session);
}

/// A scenario that still buys a planned loan, in a held household that repeats the loan's id, keeps the timing of a
/// shared event anchored to that loan when the shared purchase goes (#333).
#[test]
fn a_scenario_that_still_starts_the_loan_keeps_the_timing_anchored_to_it() {
    let mut h = rich();
    let buy = |id: &str, ends: YearMonth| {
        event(
            id,
            StreamBoundary::Date(ym(2031, 1)),
            None,
            vec![Effect::BuyProperty {
                property: PlannedProperty {
                    id: "cottage".to_owned(),
                    name: "Cottage".to_owned(),
                    usage: PropertyUse::Other,
                    owners: vec![("alex".to_owned(), 1.0)],
                    growth: GrowthRule::None,
                    pack: PackData::default(),
                },
                price: 20_000.0,
                costs: 0.0,
                from: Some("savings".to_owned()),
                loan: Some(PlannedLoan {
                    id: "cottage-loan".to_owned(),
                    name: "Cottage loan".to_owned(),
                    amount: 10_000.0,
                    annual_rate: 0.05,
                    repayment: Repayment::Term { ends },
                }),
            }],
        )
    };
    h.events.push(buy("buy-cottage", ym(2050, 1)));
    h.events.push(event(
        "after-loan",
        StreamBoundary::DebtCleared("cottage-loan".to_owned()),
        Some(EventEnd::For { months: 12 }),
        vec![expense_flow()],
    ));
    // `alt` buys the cottage with its own event and its own loan of the same id, clearing sooner, and switches the
    // shared purchase off: the repeated id makes the household invalid, so only a held household has it.
    let own = buy("buy-cottage-here", ym(2045, 1));
    let alt = h.scenarios.iter_mut().find(|s| s.id == "alt").unwrap();
    alt.events.push(own);
    alt.event_overrides
        .insert("buy-cottage".to_owned(), EventOverride { enabled: Some(false), ..EventOverride::default() });
    let session = held(h);
    run(&session, "remove_event", json!({"scope": "household", "id": "buy-cottage", "confirm": true})).unwrap();
    let after = household(&session);
    let start = |id: &str| {
        let s = after.scenarios.iter().find(|s| s.id == id).unwrap();
        let shared = after.events.iter().find(|e| e.id == "after-loan").unwrap();
        s.event_overrides.get("after-loan").and_then(|o| o.start.clone()).unwrap_or_else(|| shared.start.clone())
    };
    let alt = after.scenarios.iter().find(|s| s.id == "alt").unwrap();
    let cleared = alt.events.iter().find(|e| e.id == "buy-cottage-here").and_then(|e| {
        e.effects.iter().find_map(|x| match x {
            Effect::BuyProperty { loan: Some(PlannedLoan { repayment: Repayment::Term { ends }, .. }), .. } => {
                Some(*ends)
            }
            _ => None,
        })
    });
    assert!(cleared.is_some(), "alt keeps its own loan");
    assert_ne!(start("base"), start("alt"), "alt keeps its own month, not the first scenario's");
    assert_eq!(cleared.map(StreamBoundary::Date), Some(start("alt")), "alt's event still starts when its loan clears");
}

/// A property bought through an event carries pack facts as a household's property does, and the pack checks them
/// against the same schema (#104).
#[test]
fn a_bought_property_s_pack_facts_are_checked_against_the_property_schema() {
    let session = held(rich());
    let buy = |pack: Value| {
        value(&event(
            "buy-cabin",
            StreamBoundary::Date(ym(2040, 1)),
            None,
            vec![Effect::BuyProperty {
                property: PlannedProperty {
                    id: "cabin".to_owned(),
                    name: "Cabin".to_owned(),
                    usage: PropertyUse::Other,
                    owners: vec![("alex".to_owned(), 1.0)],
                    growth: GrowthRule::None,
                    pack: PackData(pack),
                },
                price: 50_000.0,
                costs: 0.0,
                from: Some("savings".to_owned()),
                loan: None,
            }],
        ))
    };
    let before = household(&session);
    let error = run(&session, "add_event", json!({"scope": "household", "event": buy(json!({"undeclared": 1.0}))}))
        .unwrap_err();
    assert_eq!(error.code(), "invalid_plan", "{error}");
    assert!(
        error.issues().iter().any(|i| i.code.starts_with("flat.") && i.path.ends_with("property.pack.undeclared")),
        "{:?}",
        error.issues()
    );
    assert_eq!(household(&session), before);
    run(&session, "add_event", json!({"scope": "household", "event": buy(json!({"gain_exempt_share": 0.5}))})).unwrap();
}

#[test]
fn the_timeline_the_milestones_and_a_debt_schedule_say_what_the_users_figures_changed() {
    let dir = tempfile::tempdir().unwrap();
    let store = retirecraft_store::Store::new(dir.path());
    store.save(&rich(), None).unwrap();
    let session = Session::new(store);
    let reads = [
        ("list_timeline", json!({"scenario": "base"})),
        ("list_milestones", json!({"scenario": "base"})),
        ("debt_schedule", json!({"scenario": "base", "liability": "mortgage"})),
    ];
    let revised = |session: &Session, op: &str, args: &Value| {
        let result = run(session, op, args.clone()).unwrap();
        result["warnings"].as_array().into_iter().flatten().any(|w| w["code"] == "flat.figures_revised")
    };
    for (op, args) in &reads {
        assert!(!revised(&session, op, args), "{op}: no figures file, nothing to say");
    }
    // A change made against another revision of the built-in figures keeps the user's value and says so (§8.2).
    let projected = run(&session, "project", json!({"scenario": "base", "method": "deterministic"})).unwrap();
    let year = &projected["figures"]["years"][0];
    let (tax_year, revision) = (year["tax_year"].as_i64().unwrap(), year["revision"].as_u64().unwrap());
    let figures = dir.path().join("figures");
    std::fs::create_dir_all(&figures).unwrap();
    let text = format!(
        "schema_version: 1
years:
  {tax_year}:
    revision: {}
    zero_rate_band: 0
",
        revision + 1
    );
    std::fs::write(figures.join(format!("flat-{tax_year}.yaml")), text).unwrap();
    for (op, args) in &reads {
        assert!(revised(&session, op, args), "{op}: the figures' warning is reported");
    }
}
