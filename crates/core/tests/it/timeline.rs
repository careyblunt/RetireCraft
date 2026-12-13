//! Tests for timeline resolution, event lowering and the dependant warning (#29, docs/07 §5.9,
//! §7.1; Appendix E cases 13, 15 and 19).
//!
//! The plan below is worked out on paper. Person `a` is born 1970-06-15, retires in 2035-06 and
//! dies at 90, so in 2060-06. Person `b` is born 1972-03-10 and dies at 85, in 2057-03. The plan
//! starts in 2026-01 and ends (exclusive) in the month after the last death, 2060-07; `AtDeath` is
//! the month after each death. The dependant `kid` is born
//! 2015-09-01, so reaches 18 in 2033-09 and 19 in 2034-09.

use std::collections::BTreeMap;

use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
use retirecraft_core::model::dependant::{Dependant, Relationship, dependant_warnings};
use retirecraft_core::model::drawdown::DrawdownPolicy;
use retirecraft_core::model::event::{
    Effect, Event, EventCategory, EventEnd, OneTimeEffect, Overpayment, lower_events,
};
use retirecraft_core::model::household::{DisplayPrefs, JurisRef, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::plan::{Plan, PlanPerson};
use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation, RegionMove};
use retirecraft_core::model::stream::{EventEdge, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, Who};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::timeline::{EventSpan, Timeline, TimelineItem, resolve_timeline, resolve_timeline_with_warnings};
use retirecraft_core::{Character, Citation, Date, Issue, Milestone, PackData, YearMonth};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn person(id: &str, birth: Date, retirement: YearMonth, life_expectancy_age: u8) -> PlanPerson {
    PlanPerson {
        person: Person { id: id.into(), name: id.into(), birth, pack: PackData::default() },
        policy: PersonPolicy { retirement, life_expectancy_age },
    }
}

fn kid() -> Dependant {
    Dependant {
        id: "kid".into(),
        name: "Kid".into(),
        birth: date(2015, 9, 1),
        relationship: Relationship::Child,
        pack: PackData::default(),
    }
}

fn plan() -> Plan {
    Plan {
        household: "h".into(),
        scenario: "s".into(),
        name: "s".into(),
        sample: false,
        jurisdiction: JurisRef { pack: "flat".into(), region: None },
        currency: "XXX".into(),
        start: ym(2026, 1),
        people: vec![person("a", date(1970, 6, 15), ym(2035, 6), 90), person("b", date(1972, 3, 10), ym(2037, 3), 85)],
        dependants: vec![kid()],
        accounts: vec![],
        liabilities: vec![],
        properties: vec![],
        entitlements: vec![],
        streams: vec![],
        events: vec![],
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

fn spend(annual: f64) -> Effect {
    Effect::Flow {
        direction: StreamDirection::Expense,
        annual_amount: annual,
        growth: GrowthRule::None,
        class: SpendingClass::Essential,
        character: Character::Earnings,
        counterparty: None,
    }
}

fn lump(amount: f64) -> Effect {
    Effect::LumpSum {
        direction: StreamDirection::Income,
        amount,
        real: false,
        character: Character::Windfall,
        account: Some("cash".into()),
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

fn until(b: StreamBoundary) -> Option<EventEnd> {
    Some(EventEnd::Until(b))
}

fn after(id: &str, edge: EventEdge, offset_months: i32) -> StreamBoundary {
    StreamBoundary::Event { id: id.into(), edge, offset_months }
}

fn milestone(who: &str, code: &str, when: YearMonth) -> Milestone {
    Milestone {
        who: who.into(),
        code: code.into(),
        when,
        label: retirecraft_core::Label::plain(code),
        citation: Citation { document: "test".into(), section: "1".into(), url: None, read: date(2026, 12, 2) },
        changes: vec![],
    }
}

fn debts() -> BTreeMap<String, YearMonth> {
    BTreeMap::from([("mortgage".to_string(), ym(2031, 3))])
}

fn resolve(plan: &Plan) -> Result<Timeline, Vec<Issue>> {
    resolve_timeline(plan, &[milestone("a", "flat.pension_age", ym(2037, 6))], &debts())
}

fn codes(issues: &[Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

/// Every boundary variant and the month worked out on paper. Each is also the start of an event
/// in the plan, so the two ways of resolving it must agree.
fn worked_boundaries() -> Vec<(StreamBoundary, YearMonth)> {
    let a = || "a".to_string();
    vec![
        // The plan's first month.
        (StreamBoundary::PlanStart, ym(2026, 1)),
        // The month after the last death: a at 90 dies in 2060-06 (1970 + 90), so 2060-07.
        (StreamBoundary::PlanEnd, ym(2060, 7)),
        (StreamBoundary::Date(ym(2041, 11)), ym(2041, 11)),
        // From the person's policy.
        (StreamBoundary::AtRetirement(a()), ym(2035, 6)),
        (StreamBoundary::AtDeath(a()), ym(2060, 7)),
        // b at 85 is 1972 + 85 = 2057, in March; AtDeath is the month after.
        (StreamBoundary::AtDeath("b".into()), ym(2057, 4)),
        // 65th birthday: 1970 + 65 = 2035, June.
        (StreamBoundary::AtAge(Who::Person(a()), 65), ym(2035, 6)),
        // The dependant's 18th birthday: 2015 + 18 = 2033, September.
        (StreamBoundary::AtAge(Who::Dependant("kid".into()), 18), ym(2033, 9)),
        // 36 months before AtDeath, 2060-07, is three years back: 2057-07.
        (StreamBoundary::BeforeDeath { who: a(), months: 36 }, ym(2057, 7)),
        // The pack's milestone, given above as 2037-06.
        (StreamBoundary::Milestone { who: a(), code: "flat.pension_age".into() }, ym(2037, 6)),
        // The debt's cleared month, given above.
        (StreamBoundary::DebtCleared("mortgage".into()), ym(2031, 3)),
        // "uni" below starts at the kid's 18th birthday, 2033-09, and lasts 36 months, to
        // 2036-09. Six months after its start is 2034-03; one month before its end is 2036-08.
        (after("uni", EventEdge::Start, 6), ym(2034, 3)),
        (after("uni", EventEdge::End, -1), ym(2036, 8)),
    ]
}

fn plan_with_boundary_events() -> Plan {
    let mut plan = plan();
    plan.events.push(event(
        "uni",
        StreamBoundary::AtAge(Who::Dependant("kid".into()), 18),
        Some(EventEnd::For { months: 36 }),
        vec![spend(10_000.0)],
    ));
    for (i, (boundary, _)) in worked_boundaries().into_iter().enumerate() {
        plan.events.push(event(&format!("at{i}"), boundary, None, vec![lump(1.0)]));
    }
    plan
}

#[test]
fn each_boundary_resolves_to_the_month_worked_out_on_paper() {
    let plan = plan_with_boundary_events();
    let timeline = resolve(&plan).unwrap();
    assert_eq!(timeline.start, ym(2026, 1));
    assert_eq!(timeline.end, ym(2060, 7));
    for (i, (boundary, expected)) in worked_boundaries().into_iter().enumerate() {
        assert_eq!(timeline.resolve(&plan, &boundary), Ok(expected), "Timeline::resolve of {boundary:?}");
        // An event that starts in the plan's last month or later is outside it, and left out.
        if expected >= timeline.end {
            assert!(!timeline.events.contains_key(&format!("at{i}")));
            continue;
        }
        let span = timeline.events.get(&format!("at{i}")).unwrap();
        assert_eq!(span.start, expected, "an event starting at {boundary:?}");
    }
}

#[test]
fn entries_list_every_dated_thing_in_date_order() {
    let mut plan = plan_with_boundary_events();
    plan.annuities.push(AnnuityEvent {
        from: "pot".into(),
        when: StreamBoundary::Milestone { who: "a".into(), code: "flat.pension_age".into() },
        amount: AnnuityAmount::Share(0.5),
        tax_free_first: false,
        rate: 0.05,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    });
    plan.moves.push(RegionMove { from: StreamBoundary::DebtCleared("mortgage".into()), region: "north".into() });
    let timeline = resolve(&plan).unwrap();
    let when_of = |item: TimelineItem| timeline.entries.iter().find(|e| e.item == item).map(|e| e.when);
    assert_eq!(when_of(TimelineItem::Retirement("a".into())), Some(ym(2035, 6)));
    assert_eq!(when_of(TimelineItem::Death("b".into())), Some(ym(2057, 3)));
    assert_eq!(when_of(TimelineItem::DebtCleared("mortgage".into())), Some(ym(2031, 3)));
    assert_eq!(when_of(TimelineItem::Annuity(0)), Some(ym(2037, 6)));
    assert_eq!(when_of(TimelineItem::Move(0)), Some(ym(2031, 3)));
    assert_eq!(
        when_of(TimelineItem::Milestone { who: "a".into(), code: "flat.pension_age".into() }),
        Some(ym(2037, 6))
    );
    assert_eq!(when_of(TimelineItem::EventEnd("uni".into())), Some(ym(2036, 9)));
    assert!(timeline.entries.windows(2).all(|w| w[0].when <= w[1].when));
}

#[test]
fn changing_a_life_expectancy_moves_a_before_death_event_by_the_same_amount() {
    // Care for the last 36 months of a's life (Appendix E case 15).
    let care = event(
        "care",
        StreamBoundary::BeforeDeath { who: "a".into(), months: 36 },
        until(StreamBoundary::AtDeath("a".into())),
        vec![spend(30_000.0)],
    );
    let span_at = |age: u8| {
        let mut plan = plan();
        plan.people[0].policy.life_expectancy_age = age;
        plan.events.push(care.clone());
        resolve(&plan).unwrap().events["care"]
    };
    let base = span_at(90);
    let longer = span_at(93);
    assert_eq!(base.end, Some(ym(2060, 7)));
    // Three more years of life moves both ends by the same 36 months.
    assert_eq!(base.start.months_until(longer.start), 36);
    assert_eq!(base.end.unwrap().months_until(longer.end.unwrap()), 36);
    // The span is still three years long.
    assert_eq!(longer.start.months_until(longer.end.unwrap()), 36);
}

#[test]
fn a_cycle_is_reported_with_the_events_in_it() {
    let mut plan = plan();
    plan.events = vec![
        event("x", after("y", EventEdge::End, 0), Some(EventEnd::For { months: 6 }), vec![]),
        event("y", after("z", EventEdge::Start, 1), Some(EventEnd::For { months: 6 }), vec![]),
        event("z", after("x", EventEdge::Start, 1), None, vec![]),
        event("fine", StreamBoundary::PlanStart, None, vec![]),
    ];
    let issues = resolve(&plan).unwrap_err();
    assert_eq!(codes(&issues), ["event_cycle"]);
    let message = &issues[0].message;
    for member in ["\"x\"", "\"y\"", "\"z\""] {
        assert!(message.contains(member), "{message} names {member}");
    }
    assert!(!message.contains("fine"));
}

#[test]
fn an_event_whose_start_is_anchored_on_itself_is_a_cycle() {
    let mut plan = plan();
    plan.events = vec![event("loop", after("loop", EventEdge::Start, 12), None, vec![])];
    let issues = resolve(&plan).unwrap_err();
    assert_eq!(codes(&issues), ["event_cycle"]);
    assert!(issues[0].message.contains("\"loop\""));
}

#[test]
fn an_end_anchored_on_its_own_start_is_not_a_cycle() {
    let mut plan = plan();
    plan.events = vec![event(
        "span",
        StreamBoundary::Date(ym(2030, 1)),
        until(after("span", EventEdge::Start, 24)),
        vec![spend(1.0)],
    )];
    let span = resolve(&plan).unwrap().events["span"];
    assert_eq!(span, EventSpan { start: ym(2030, 1), end: Some(ym(2032, 1)) });
}

#[test]
fn two_events_anchored_on_each_other_in_a_resolvable_order_resolve() {
    // a starts where b starts and lasts 12 months; b starts in 2030-01 and ends where a ends.
    // In order: b.start, a.start, a.end, b.end.
    let mut plan = plan();
    plan.events = vec![
        event("a_ev", after("b_ev", EventEdge::Start, 0), Some(EventEnd::For { months: 12 }), vec![spend(1.0)]),
        event("b_ev", StreamBoundary::Date(ym(2030, 1)), until(after("a_ev", EventEdge::End, 0)), vec![spend(1.0)]),
    ];
    let events = resolve(&plan).unwrap().events;
    assert_eq!(events["a_ev"], EventSpan { start: ym(2030, 1), end: Some(ym(2031, 1)) });
    assert_eq!(events["b_ev"], EventSpan { start: ym(2030, 1), end: Some(ym(2031, 1)) });
}

#[test]
fn care_that_ends_before_it_starts_in_a_short_life_is_left_out_with_a_warning() {
    // docs/07 §5.9: care from age 85 until death. In a scenario where a dies at 84, the end
    // (2054-07) is before the start (2055-06): the event does not happen, and the plan runs.
    let mut plan = plan();
    plan.people[0].policy.life_expectancy_age = 84;
    plan.events = vec![event(
        "care",
        StreamBoundary::AtAge(Who::Person("a".into()), 85),
        until(StreamBoundary::AtDeath("a".into())),
        vec![spend(30_000.0)],
    )];
    let resolved = resolve_timeline_with_warnings(&plan, &[], &BTreeMap::new()).unwrap();
    assert!(!resolved.timeline.events.contains_key("care"));
    let named: Vec<&str> = resolved
        .warnings
        .iter()
        .filter(|w| w.code == "event_ends_before_start")
        .map(|w| w.data["event"].as_str().unwrap())
        .collect();
    assert_eq!(named, ["care"]);
    // And with a at 90 it happens.
    plan.people[0].policy.life_expectancy_age = 90;
    assert!(resolve(&plan).unwrap().events.contains_key("care"));
}

#[test]
fn a_very_long_chain_of_anchors_resolves_without_overflowing_the_stack() {
    // Hostile input (AGENTS.md rule 29): e0 is fixed and each next event starts on the one
    // before, listed in reverse so that the first one resolved depends on all the others. The last
    // one also overpays a debt, so the debt-cycle search walks the whole chain too.
    const N: usize = 10_000;
    let mut events = vec![event("e0", StreamBoundary::Date(ym(2027, 1)), None, vec![])];
    for i in 1..N {
        events.push(event(&format!("e{i}"), after(&format!("e{}", i - 1), EventEdge::Start, 0), None, vec![]));
    }
    if let Some(last) = events.last_mut() {
        last.effects.push(Effect::Overpay {
            liability: "mortgage".into(),
            amount: Overpayment::ClearInFull,
            from: None,
        });
    }
    events.reverse();
    let mut plan = plan();
    plan.events = events;
    let timeline = resolve(&plan).unwrap();
    assert_eq!(timeline.events.len(), N);
    assert!(timeline.events.values().all(|s| s.start == ym(2027, 1)));
    // The same chain anchored on the debt is a cycle, still without overflowing.
    plan.events.iter_mut().find(|e| e.id == "e0").unwrap().start = StreamBoundary::DebtCleared("mortgage".into());
    let issues = resolve(&plan).unwrap_err();
    assert_eq!(codes(&issues), ["event_cycle"]);
}

#[test]
fn anchors_resolve_whatever_order_the_events_are_listed_in() {
    let chain = |order: [usize; 3]| {
        let events = [
            event("first", StreamBoundary::Date(ym(2030, 1)), Some(EventEnd::For { months: 12 }), vec![]),
            event("second", after("first", EventEdge::End, 2), None, vec![]),
            event("third", after("second", EventEdge::Start, 2), None, vec![]),
        ];
        let mut plan = plan();
        plan.events = order.iter().map(|&i| events[i].clone()).collect();
        resolve(&plan).unwrap().events
    };
    let forward = chain([0, 1, 2]);
    assert_eq!(forward, chain([2, 1, 0]));
    // first ends 2031-01; second is two months later, third two months after that.
    assert_eq!(forward["second"].start, ym(2031, 3));
    assert_eq!(forward["third"].start, ym(2031, 5));
}

#[test]
fn resolving_twice_gives_the_same_timeline() {
    let plan = plan_with_boundary_events();
    assert_eq!(resolve(&plan), resolve(&plan));
}

#[test]
fn references_that_do_not_resolve_are_issues() {
    let mut plan = plan();
    plan.events = vec![
        event("e1", StreamBoundary::DebtCleared("car".into()), None, vec![]),
        event("e2", StreamBoundary::Milestone { who: "a".into(), code: "flat.nope".into() }, None, vec![]),
        event("e3", StreamBoundary::AtDeath("ghost".into()), None, vec![]),
        event("e4", after("none", EventEdge::Start, 0), None, vec![]),
        event("never_ends", StreamBoundary::PlanStart, None, vec![]),
        event("e5", after("never_ends", EventEdge::End, 0), None, vec![]),
        event("backwards", StreamBoundary::Date(ym(2040, 1)), until(StreamBoundary::Date(ym(2039, 1))), vec![]),
    ];
    let issues = resolve(&plan).unwrap_err();
    assert_eq!(
        codes(&issues),
        [
            "debt_not_cleared",
            "milestone_not_found",
            "unknown_reference",
            "unknown_reference",
            "event_has_no_end",
            "event_ends_before_start"
        ]
    );
}

#[test]
fn events_before_the_plan_are_left_out_and_straddling_ones_clipped() {
    let mut plan = plan();
    plan.events = vec![
        event("past", StreamBoundary::Date(ym(2020, 1)), until(StreamBoundary::Date(ym(2025, 6))), vec![spend(1.0)]),
        event(
            "straddle",
            StreamBoundary::Date(ym(2024, 1)),
            until(StreamBoundary::Date(ym(2027, 6))),
            vec![spend(1.0)],
        ),
        event("moment", StreamBoundary::Date(ym(2024, 1)), None, vec![lump(1.0)]),
        event("beyond", StreamBoundary::Date(ym(2070, 1)), None, vec![lump(1.0)]),
    ];
    let resolved = resolve_timeline_with_warnings(&plan, &[], &BTreeMap::new()).unwrap();
    let events = &resolved.timeline.events;
    assert!(!events.contains_key("past"));
    assert!(!events.contains_key("moment"));
    assert!(!events.contains_key("beyond"));
    assert_eq!(events["straddle"], EventSpan { start: ym(2026, 1), end: Some(ym(2027, 6)) });
    let warned: Vec<(&str, String)> = resolved
        .warnings
        .iter()
        .filter(|w| w.code != "dependants_not_in_tax")
        .map(|w| (w.code, w.data["event"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        warned,
        [
            ("event_before_plan_start", "past".to_string()),
            ("event_before_plan_start", "moment".to_string()),
            ("event_after_plan_end", "beyond".to_string()),
        ]
    );
}

#[test]
fn an_anchor_does_not_move_when_the_event_it_follows_is_clipped() {
    // "early" starts 2025-01 and lasts 24 months, to 2027-01. "late" starts at its end and
    // "after" 15 months after its start, 2026-04. Clipping "early" to 2026-01 must change neither.
    let mut plan = plan();
    plan.events = vec![
        event("early", StreamBoundary::Date(ym(2025, 1)), Some(EventEnd::For { months: 24 }), vec![spend(1.0)]),
        event("late", after("early", EventEdge::End, 0), None, vec![lump(1.0)]),
        event("after", after("early", EventEdge::Start, 15), None, vec![lump(1.0)]),
    ];
    let timeline = resolve(&plan).unwrap();
    assert_eq!(timeline.events["early"].start, ym(2026, 1));
    assert_eq!(timeline.events["late"].start, ym(2027, 1));
    // Not 2026-01 plus 15 months.
    assert_eq!(timeline.events["after"].start, ym(2026, 4));
    assert_eq!(timeline.resolve(&plan, &after("early", EventEdge::Start, 15)), Ok(ym(2026, 4)));
}

#[test]
fn a_scaling_with_no_end_that_began_before_the_plan_still_applies() {
    let mut plan = plan();
    plan.events = vec![event(
        "part_time",
        StreamBoundary::Date(ym(2024, 1)),
        None,
        vec![Effect::ScaleStream { stream: "pay".into(), factor: 0.5 }, lump(100.0)],
    )];
    let timeline = resolve(&plan).unwrap();
    assert_eq!(timeline.events["part_time"], EventSpan { start: ym(2026, 1), end: None });
    let lowered = lower_events(&plan, &timeline).unwrap();
    assert_eq!(lowered.stream_factors.len(), 1);
    assert_eq!(lowered.stream_factors[0].from, ym(2026, 1));
    assert_eq!(lowered.stream_factors[0].until, None);
    // The lump sum was paid in 2024; the plan's balances already hold it.
    assert!(lowered.items.is_empty());
}

#[test]
fn dependants_under_19_raise_a_warning() {
    let born = |id: &str, y, m, d| Dependant {
        id: id.into(),
        name: id.into(),
        birth: date(y, m, d),
        relationship: Relationship::Child,
        pack: PackData::default(),
    };
    let dependants = [
        // 19 in 2034-09, so under 19 in 2026-01.
        born("child", 2015, 9, 1),
        // 19 in 2026-01, the plan's first month: counted as 19.
        born("nineteen", 2007, 1, 20),
        born("grown", 1990, 5, 5),
        // A planned child, born after the start.
        born("planned", 2028, 2, 1),
    ];
    let warned: Vec<String> = dependant_warnings(&dependants, ym(2026, 1))
        .iter()
        .map(|w| {
            assert_eq!(w.code, "dependants_not_in_tax");
            w.data["dependant"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(warned, ["child", "planned"]);

    // Resolving a plan with a dependant under 19 raises it too.
    let resolved = resolve_timeline_with_warnings(&plan(), &[], &BTreeMap::new()).unwrap();
    assert!(resolved.warnings.iter().any(|w| w.code == "dependants_not_in_tax"));
}

#[test]
fn flows_become_dated_streams_and_scalings_dated_factors() {
    let mut plan = plan();
    let mut uni = event(
        "uni",
        StreamBoundary::AtAge(Who::Dependant("kid".into()), 18),
        Some(EventEnd::For { months: 36 }),
        vec![spend(10_000.0)],
    );
    uni.about = Some(Who::Person("a".into()));
    plan.events = vec![
        uni,
        event(
            "career_break",
            StreamBoundary::Date(ym(2030, 1)),
            Some(EventEnd::For { months: 12 }),
            vec![
                Effect::ScaleStream { stream: "pay".into(), factor: 0.0 },
                Effect::ScaleContribution { account: "pot".into(), factor: 0.0 },
            ],
        ),
    ];
    let timeline = resolve(&plan).unwrap();
    let lowered = lower_events(&plan, &timeline).unwrap();

    assert_eq!(lowered.flows.len(), 1);
    let flow = &lowered.flows[0];
    assert_eq!(flow.stream.start, StreamBoundary::Date(ym(2033, 9)));
    assert_eq!(flow.stream.end, StreamBoundary::Date(ym(2036, 9)));
    assert_eq!(flow.stream.owner.as_deref(), Some("a"));
    assert_eq!(flow.stream.annual_amount, 10_000.0);
    assert_eq!(flow.stream.direction, StreamDirection::Expense);

    assert_eq!(lowered.stream_factors.len(), 1);
    let sf = &lowered.stream_factors[0];
    assert_eq!((sf.stream.as_str(), sf.from, sf.until, sf.factor), ("pay", ym(2030, 1), Some(ym(2031, 1)), 0.0));
    assert_eq!(lowered.contribution_factors.len(), 1);
    let cf = &lowered.contribution_factors[0];
    assert_eq!((cf.account.as_str(), cf.from, cf.until), ("pot", ym(2030, 1), Some(ym(2031, 1))));
    assert!(lowered.items.is_empty());
}

#[test]
fn one_time_effects_become_dated_items_in_date_order() {
    let mut plan = plan();
    plan.events = vec![
        event(
            "payoff",
            StreamBoundary::Date(ym(2031, 3)),
            None,
            vec![Effect::Overpay {
                liability: "mortgage".into(),
                amount: Overpayment::ClearInFull,
                from: Some("cash".into()),
            }],
        ),
        event("gift", StreamBoundary::Date(ym(2028, 5)), None, vec![lump(5_000.0)]),
    ];
    let timeline = resolve(&plan).unwrap();
    let lowered = lower_events(&plan, &timeline).unwrap();
    let got: Vec<(&str, YearMonth)> = lowered.items.iter().map(|i| (i.event.as_str(), i.when)).collect();
    assert_eq!(got, [("gift", ym(2028, 5)), ("payoff", ym(2031, 3))]);
    assert!(matches!(lowered.items[0].effect, OneTimeEffect::LumpSum { amount, .. } if amount == 5_000.0));
    assert!(matches!(lowered.items[1].effect, OneTimeEffect::Overpay { amount: Overpayment::ClearInFull, .. }));
}

#[test]
fn a_plan_without_an_event_lowers_to_nothing_and_has_no_trace_of_it() {
    // `compose` removes a switched-off event, so the plan simply lacks it (Appendix E case 13).
    let mut with = plan();
    with.events = vec![event("gift", StreamBoundary::Date(ym(2028, 5)), None, vec![lump(1.0)])];
    let without = plan();
    let a = resolve(&with).unwrap();
    let b = resolve(&without).unwrap();
    assert_eq!(a.entries.len(), b.entries.len() + 1);
    assert!(b.events.is_empty());
    assert_eq!(lower_events(&without, &b).unwrap(), Default::default());
    assert_eq!(lower_events(&with, &a).unwrap().items.len(), 1);
}

#[test]
fn a_flow_with_no_end_is_an_issue_when_lowered() {
    let mut plan = plan();
    plan.events = vec![event("bad", StreamBoundary::PlanStart, None, vec![spend(1.0)])];
    let timeline = resolve(&plan).unwrap();
    let issues = lower_events(&plan, &timeline).unwrap_err();
    assert_eq!(codes(&issues), ["flow_without_end"]);
}

#[test]
fn overpaying_a_debt_that_the_event_is_anchored_on_is_a_cycle() {
    // "payoff" overpays the mortgage and starts at its cleared month; "after" follows "payoff",
    // so it depends on the mortgage's schedule too. "bystander" is anchored on the debt but
    // overpays nothing, so it is fine.
    let overpay = Effect::Overpay { liability: "mortgage".into(), amount: Overpayment::ClearInFull, from: None };
    let mut plan = plan();
    plan.events = vec![
        event(
            "payoff",
            StreamBoundary::DebtCleared("mortgage".into()),
            Some(EventEnd::For { months: 1 }),
            vec![overpay.clone()],
        ),
        event("after", after("payoff", EventEdge::End, 0), None, vec![]),
        event("bystander", StreamBoundary::DebtCleared("mortgage".into()), None, vec![lump(1.0)]),
    ];
    // An overpayment anchored through another event, `chain`, on the debt.
    plan.events.push(event("chain", after("after", EventEdge::Start, 1), None, vec![overpay]));
    let issues = resolve(&plan).unwrap_err();
    assert!(issues.iter().all(|i| i.code == "event_cycle"));
    let named: Vec<&str> =
        ["payoff", "chain", "bystander"].into_iter().filter(|n| issues.iter().any(|i| i.message.contains(n))).collect();
    assert_eq!(named, ["payoff", "chain"]);
}

#[test]
fn the_death_month_is_inside_the_plan_and_the_month_after_is_not() {
    // The last death is a's, in 2060-06, so the plan ends (exclusive) in 2060-07.
    let mut plan = plan();
    plan.events = vec![
        event("in_death_month", StreamBoundary::Date(ym(2060, 6)), None, vec![lump(1.0)]),
        event("month_after", StreamBoundary::Date(ym(2060, 7)), None, vec![lump(1.0)]),
    ];
    let resolved = resolve_timeline_with_warnings(&plan, &[], &BTreeMap::new()).unwrap();
    assert_eq!(resolved.timeline.end, ym(2060, 7));
    assert!(resolved.timeline.events.contains_key("in_death_month"));
    assert!(!resolved.timeline.events.contains_key("month_after"));
    let late: Vec<&str> = resolved
        .warnings
        .iter()
        .filter(|w| w.code == "event_after_plan_end")
        .map(|w| w.data["event"].as_str().unwrap())
        .collect();
    assert_eq!(late, ["month_after"]);
    let lowered = lower_events(&plan, &resolved.timeline).unwrap();
    assert_eq!(lowered.items.len(), 1);
    assert_eq!(lowered.items[0].when, ym(2060, 6));
}

#[test]
fn selling_a_property_that_secures_a_debt_anchored_on_that_debt_is_a_cycle() {
    use retirecraft_core::debt::{Liability, LiabilityKind, Repayment};
    let mut plan = plan();
    plan.liabilities.push(Liability {
        id: "mortgage".into(),
        name: "Mortgage".into(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("a".into(), 1.0)],
        observations: vec![],
        rate: vec![],
        repayment: Repayment::Payment { monthly: 1_000.0 },
        secured_on: Some("house".into()),
    });
    let sell = Effect::SellProperty { property: "house".into(), share: 1.0, costs: 0.0, proceeds_to: "cash".into() };
    plan.events = vec![event("downsize", StreamBoundary::DebtCleared("mortgage".into()), None, vec![sell.clone()])];
    let issues = resolve(&plan).unwrap_err();
    assert_eq!(codes(&issues), ["event_cycle"]);
    assert!(issues[0].message.contains("\"downsize\""));
    // Selling a property that secures nothing the event is anchored on is fine.
    plan.liabilities[0].secured_on = Some("flat".into());
    assert!(resolve(&plan).is_ok());
}

#[test]
fn a_straddling_events_skipped_one_time_effects_are_reported() {
    let mut plan = plan();
    plan.events = vec![event(
        "straddle",
        StreamBoundary::Date(ym(2025, 6)),
        Some(EventEnd::For { months: 24 }),
        vec![spend(1.0), lump(100.0)],
    )];
    let timeline = resolve(&plan).unwrap();
    let lowered = lower_events(&plan, &timeline).unwrap();
    assert_eq!(lowered.flows.len(), 1);
    assert!(lowered.items.is_empty());
    let named: Vec<&str> = lowered
        .warnings
        .iter()
        .filter(|w| w.code == "event_effects_before_plan_start")
        .map(|w| w.data["event"].as_str().unwrap())
        .collect();
    assert_eq!(named, ["straddle"]);
}

/// A label's placeholders are filled from its arguments (#102); a placeholder with no argument and a stray brace are
/// left as they are, so a translation that names a missing argument still shows.
#[test]
fn a_label_fills_its_placeholders_and_leaves_what_it_cannot_fill() {
    use retirecraft_core::{Date, Label, LabelArg};
    let label = Label::plain("Reached at {age} on {date}; {missing} {")
        .with("age", LabelArg::Number(67.0))
        .with("date", LabelArg::Date(Date { year: 2032, month: 5, day: 5 }));
    assert_eq!(label.english(), "Reached at 67 on 2032-05-05; {missing} {");
    // A translation reorders the placeholders and the same arguments fill it.
    assert_eq!(label.render_with("{date}: {age}", LabelArg::plain), "2032-05-05: 67");
}
