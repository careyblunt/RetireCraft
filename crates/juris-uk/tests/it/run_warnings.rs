//! What a UK run says it assumes or does not compute (AGENTS.md rule 15, R18), and relief at source
//! through the core's own pipeline (docs/07 §6.1 "State within a period"; uk.md §5.2).

use retirecraft_core::model::account::{Contribution, ContributionRule, Role};
use retirecraft_core::model::assumptions::StrategyRates;
use retirecraft_core::model::event::{Effect, Event, EventCategory};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::policy::RegionMove;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{Character, Issue, Jurisdiction, Warning, YearMonth};
use retirecraft_juris_uk::UkPack;
use serde_json::json;

use crate::fixture::{account, date, figures, person, plan};

/// The warnings the pack raises once for the run.
fn run_warnings(p: &Plan) -> Result<Vec<Warning>, Vec<Issue>> {
    let uk = UkPack::new();
    Ok(uk.prepare(p, &figures(&uk), &PriceLevel::Constant(0.02))?.entitlement_streams().warnings)
}

fn codes(p: &Plan) -> Result<Vec<&'static str>, Vec<Issue>> {
    Ok(run_warnings(p)?.iter().map(|w| w.code).collect())
}

fn stream(id: &str, character: Character, amount: f64) -> CashFlowStream {
    CashFlowStream {
        id: id.to_owned(),
        name: id.to_owned(),
        owner: Some("a".to_owned()),
        direction: StreamDirection::Income,
        annual_amount: amount,
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::AtRetirement("a".to_owned()),
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character,
        class: SpendingClass::Essential,
    }
}

fn one(region: &str) -> Plan {
    plan(Some(region), vec![person("a", date(1960, 5, 15))])
}

#[test]
fn a_plan_that_starts_mid_year_is_told_its_first_year_is_prorated() {
    // docs/07 §7.7.
    let mut p = one("eng");
    assert!(!codes(&p).unwrap().contains(&"uk.stub_year_prorated"));
    p.start = YearMonth { year: 2026, month: 7 };
    assert!(codes(&p).unwrap().contains(&"uk.stub_year_prorated"));
}

#[test]
fn scottish_plans_are_told_the_later_bands_and_rental_rates_are_unsettled() {
    // uk.md §2.7, §9 Q3, Q4.
    let bands = "uk.scottish_bands_not_published";
    let rent = "uk.scottish_property_rates_unsettled";
    let sct = one("sct");
    assert!(codes(&sct).unwrap().contains(&bands));
    assert!(!codes(&sct).unwrap().contains(&rent), "no rent, no rental warning");

    let mut with_rent = sct.clone();
    with_rent.streams.push(stream("rent", Character::Rental, 10_000.0));
    assert!(codes(&with_rent).unwrap().contains(&rent));
    let found = run_warnings(&with_rent).unwrap().into_iter().find(|w| w.code == rent).map(|w| w.data);
    assert_eq!(found, Some(json!({ "from_tax_year": 2027 })), "the year of the scheduled change");

    // Rent from an event's flow counts too.
    let mut event_rent = sct.clone();
    event_rent.events.push(Event {
        id: "let".to_owned(),
        name: "let".to_owned(),
        category: EventCategory::Other,
        about: Some(Who::Person("a".to_owned())),
        start: StreamBoundary::PlanStart,
        end: None,
        effects: vec![Effect::Flow {
            direction: StreamDirection::Income,
            annual_amount: 5_000.0,
            growth: GrowthRule::None,
            class: SpendingClass::Essential,
            character: Character::Rental,
            counterparty: None,
        }],
        note: String::new(),
    });
    assert!(codes(&event_rent).unwrap().contains(&rent));

    // Leaving Scotland before 2027/28 means no Scottish rent once it is its own class.
    let mut left = with_rent.clone();
    left.moves
        .push(RegionMove { from: StreamBoundary::Date(YearMonth { year: 2026, month: 10 }), region: "eng".to_owned() });
    assert!(!codes(&left).unwrap().contains(&rent));
    // Arriving later does.
    let mut arrives = one("eng");
    arrives.streams.push(stream("rent", Character::Rental, 10_000.0));
    assert!(!codes(&arrives).unwrap().contains(&rent));
    assert!(!codes(&arrives).unwrap().contains(&bands));
    arrives
        .moves
        .push(RegionMove { from: StreamBoundary::Date(YearMonth { year: 2030, month: 4 }), region: "sct".to_owned() });
    assert!(codes(&arrives).unwrap().contains(&rent));
}

#[test]
fn relief_at_source_reaches_tax_through_the_core_s_run() {
    // contribute records the gross contribution, the core applies it, and tax extends the band in
    // the same period (docs/07 §6.1; uk.md §5.2). £60,000 of earnings with £10,000 gross into a
    // SIPP: the basic rate limit becomes £47,700, so all £47,430 of taxable income is at 20%,
    // £9,486 (as worked in `income_tax`).
    let uk = UkPack::new();
    let mut p = one("eng");
    p.streams.push(stream("pay", Character::Earnings, 60_000.0));
    let mut sipp =
        account("sipp", "a", "uk.sipp", Role::PreTaxPension, json!({}), json!({ "access_method": "drawdown" }));
    sipp.policy.contributions.push(Contribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        rule: ContributionRule::FlatAmount { amount: 10_000.0, growth: GrowthRule::None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::AtRetirement("a".to_owned()),
    });
    p.accounts.push(sipp);
    let run = prepare_run(&p, &uk, &figures(&uk), &PriceLevel::Constant(0.02)).unwrap();
    let projection = simulate(&run, &FixedReturns::new(StrategyRates::default()), 0);
    let first = projection.periods.first().unwrap();
    assert_eq!(first.tax_year, 2026);
    let extended = first
        .tax_lines
        .iter()
        .find(|l| l.label_key == "Rate limits extended by relief at source contributions")
        .map(|l| l.base);
    assert_eq!(extended, Some(10_000.0));
    assert!((first.taxes - 9_486.0).abs() < 1e-6, "{}", first.taxes);
}

/// uk.md §3.6 (#175): a price-linked annuity whose account doesn't say how far it can fall is
/// taken to trigger the MPAA, and the account is named (AGENTS.md rule 15). Once the fact is
/// entered, or the annuity is level, there is nothing to assume.
#[test]
fn a_price_linked_annuity_with_its_fall_not_entered_is_named() {
    use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
    let with = |escalation, policy| {
        let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
        p.accounts.push(account("dc", "a", "uk.sipp", Role::PreTaxPension, json!({}), policy));
        p.annuities = vec![AnnuityEvent {
            from: "dc".to_owned(),
            when: StreamBoundary::Date(YearMonth { year: 2027, month: 4 }),
            amount: AnnuityAmount::Share(0.5),
            tax_free_first: true,
            rate: 0.06,
            escalation,
            survivor: None,
            guarantee_years: None,
        }];
        p
    };
    let named = |p: &Plan| {
        run_warnings(p)
            .unwrap()
            .iter()
            .filter(|w| w.code == "uk.annuity_fall_not_entered")
            .map(|w| w.account.clone())
            .collect::<Vec<_>>()
    };
    let drawdown = json!({ "access_method": "drawdown" });
    assert_eq!(named(&with(Escalation::Inflation, drawdown.clone())), vec![Some("dc".to_owned())]);
    assert!(named(&with(Escalation::Level, drawdown)).is_empty());
    let entered = json!({ "access_method": "drawdown", "annuity_fall": "within_rpi" });
    assert!(named(&with(Escalation::Inflation, entered)).is_empty());
}

#[test]
fn a_pension_s_access_and_relief_methods_not_entered_are_each_named_on_the_account() {
    // uk.md §23.1, §23.2: each stated default is said on the account it is assumed for. A SIPP
    // always takes relief at source (§5.1), so it has no relief method to assume, and a workplace
    // pension no one pays into gives no relief, so its method isn't assumed either.
    let mut p = one("eng");
    let bare = |id: &str, kind: &str| account(id, "a", kind, Role::PreTaxPension, json!({}), json!({}));
    let mut paid = bare("dc", "uk.dc_workplace");
    paid.policy.contributions.push(Contribution {
        id: "c".to_owned(),
        name: "c".to_owned(),
        rule: ContributionRule::FlatAmount { amount: 1_000.0, growth: GrowthRule::None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::AtRetirement("a".to_owned()),
    });
    p.accounts.push(paid);
    p.accounts.push(bare("unpaid", "uk.dc_workplace"));
    p.accounts.push(bare("sipp", "uk.sipp"));
    let entered = json!({ "relief": "net_pay" });
    let mut set =
        account("set", "a", "uk.dc_workplace", Role::PreTaxPension, entered, json!({ "access_method": "ufpls" }));
    set.policy.contributions = p.accounts[0].policy.contributions.clone();
    p.accounts.push(set);
    let warnings = run_warnings(&p).unwrap();
    let named = |code: &str| {
        warnings.iter().filter(|w| w.code == code).filter_map(|w| w.account.as_deref()).collect::<Vec<_>>()
    };
    assert_eq!(named("uk.access_method_not_entered"), ["dc", "unpaid", "sipp"]);
    assert_eq!(named("uk.relief_not_entered"), ["dc"]);
}

#[test]
fn a_run_with_pay_says_tax_on_pay_is_not_taken_off_and_a_run_without_pay_does_not() {
    // #608: National Insurance is not modelled, so a run with pay says so once; rent is not pay.
    let code = "uk.pay_tax_not_modelled";
    let mut p = one("eng");
    assert!(!codes(&p).unwrap().contains(&code));
    p.streams.push(stream("rent", Character::Rental, 10_000.0));
    assert!(!codes(&p).unwrap().contains(&code));
    p.streams.push(stream("pay", Character::Earnings, 60_000.0));
    p.streams.push(stream("more pay", Character::Earnings, 5_000.0));
    assert_eq!(codes(&p).unwrap().iter().filter(|c| **c == code).count(), 1, "said once for the run");
    // Pay that ended before the plan starts is not pay in the run.
    p.streams.retain(|s| s.character != Character::Earnings);
    let mut ended = stream("pay", Character::Earnings, 60_000.0);
    ended.end = StreamBoundary::Date(YearMonth { year: 2000, month: 1 });
    p.streams.push(ended);
    assert!(!codes(&p).unwrap().contains(&code));
}

#[test]
fn pay_entered_as_an_event_counts_and_an_expense_does_not() {
    // #608: an event's earnings flow or lump sum of income is pay; an expense stored as earnings is not.
    let code = "uk.pay_tax_not_modelled";
    let event = |effect: Effect| Event {
        id: "e".to_owned(),
        name: "e".to_owned(),
        category: EventCategory::Other,
        about: Some(Who::Person("a".to_owned())),
        start: StreamBoundary::PlanStart,
        end: None,
        effects: vec![effect],
        note: String::new(),
    };
    let flow = |direction| Effect::Flow {
        direction,
        annual_amount: 20_000.0,
        growth: GrowthRule::None,
        class: SpendingClass::Essential,
        character: Character::Earnings,
        counterparty: None,
    };
    let mut p = one("eng");
    p.events.push(event(flow(StreamDirection::Expense)));
    assert!(!codes(&p).unwrap().contains(&code), "an expense is not pay");
    p.events.clear();
    p.events.push(event(flow(StreamDirection::Income)));
    assert!(codes(&p).unwrap().contains(&code), "an event's flow of pay is pay");
    p.events.clear();
    p.events.push(event(Effect::LumpSum {
        direction: StreamDirection::Income,
        amount: 5_000.0,
        real: true,
        character: Character::Earnings,
        account: None,
        counterparty: None,
    }));
    assert!(codes(&p).unwrap().contains(&code), "an event's lump sum of pay is pay");
}
