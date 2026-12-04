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
fn a_general_investment_account_s_income_is_named_as_not_computed() {
    let not_computed =
        |p: &Plan| run_warnings(p).map(|ws| ws.into_iter().find(|w| w.code == "uk.tax_not_computed").map(|w| w.data));
    let mut p = one("eng");
    assert_eq!(not_computed(&p).unwrap(), None);
    p.accounts.push(account("gia", "a", "uk.gia", Role::Taxable, json!({}), json!({})));
    assert_eq!(not_computed(&p).unwrap(), Some(json!({ "not_computed": ["general_investment_account_income"] })));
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

/// uk.md §3.6: one account funding a falling and a level annuity is named, since the hook can't tell
/// the purchases apart; one funding only level annuities is not.
#[test]
fn an_account_funding_both_falling_and_level_annuities_is_named_as_assumed_to_trigger_the_mpaa() {
    use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
    let event = |escalation| AnnuityEvent {
        from: "dc".to_owned(),
        when: StreamBoundary::Date(YearMonth { year: 2027, month: 4 }),
        amount: AnnuityAmount::Share(0.5),
        tax_free_first: true,
        rate: 0.06,
        escalation,
        survivor: None,
        guarantee_years: None,
    };
    let mut p = plan(Some("eng"), vec![person("a", date(1960, 5, 15))]);
    p.accounts.push(account(
        "dc",
        "a",
        "uk.sipp",
        Role::PreTaxPension,
        json!({}),
        json!({ "access_method": "drawdown" }),
    ));
    p.annuities = vec![event(Escalation::Level)];
    assert!(!run_warnings(&p).unwrap().iter().any(|w| w.code == "uk.annuity_mpaa_assumed"));
    p.annuities = vec![event(Escalation::Fixed(-0.02))];
    assert!(!run_warnings(&p).unwrap().iter().any(|w| w.code == "uk.annuity_mpaa_assumed"));
    p.annuities = vec![event(Escalation::Level), event(Escalation::Fixed(-0.02))];
    let warnings = run_warnings(&p).unwrap();
    let w = warnings.iter().find(|w| w.code == "uk.annuity_mpaa_assumed");
    assert_eq!(w.and_then(|w| w.account.as_deref()), Some("dc"));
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
