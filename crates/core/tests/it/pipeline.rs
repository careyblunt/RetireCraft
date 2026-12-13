//! Tests for the period loop and the projection (`prepare_run`, `simulate`) (#32, docs/07 §7.1).
//!
//! The micro cases are ported from `crates/engine/tests/micro.rs` in eelozano/retirement at
//! 9fa123d47e57d1d917932e8ee9ee00bbceecff3b (Copyright (c) 2026 Enrique Lozano, MIT licence) and
//! the invariants from its `tests/properties.rs`. Changes: they run through the flat pack, whose
//! tax is `rate × (taxable income − zero-rate band)` per person, not eelozano's band-free
//! `FlatTax`, so the retired years' gross-up is worked again below (37,500, not 40,000); the
//! person is born in December so the grid, whose last period is the whole fiscal year of the last
//! death (#27), has the same three years; eelozano's US contribution-limit cases are the US
//! pack's, not the core's.
//!
//! Every expected figure is worked on paper in the comment above it (R21). The flat pack's one
//! built-in year has a zero-rate band of 10,000 per person, scaled by the share of a year a period
//! covers; the scenario gives the rate. Where a figure is just one we chose, the test asserts a
//! relation instead (rule 28).

use std::collections::BTreeMap;

use retirecraft_core::debt::{DebtObservation, Liability, LiabilityKind, RateStep, Repayment};
use retirecraft_core::model::account::{
    Account, AccountPolicy, AllocationRef, Contribution, ContributionRule, EmployerRule, MatchTier, Observation,
    ObservationSource, Role,
};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
use retirecraft_core::model::drawdown::{
    DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackEntry, StackSource,
};
use retirecraft_core::model::event::{
    Effect, Event, EventCategory, EventEnd, Overpayment, PlannedLoan, PlannedProperty,
};
use retirecraft_core::model::household::{DisplayPrefs, JurisRef, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::plan::{Plan, PlanAccount, PlanPerson};
use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, ConversionPolicy, ConversionRule, Escalation};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use retirecraft_core::returns::FixedReturns;
use retirecraft_core::sim::projection::{PeriodSnapshot, Projection};
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, EntitlementSpec, FieldSet, FiguresSource, FiguresTimeline, FiscalYear,
    Growth, IncomeBreakdown, IncomeParts, Issue, Jurisdiction, KindId, KindSpec, Milestone, PackData, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, Property, PropertySale, PropertyUse, RegionSpec, Rules, StateLine,
    Succession, SurvivorChanges, TargetId, TargetSpec, TaxResult, ValueObservation, YearMonth,
};
use retirecraft_flat::FlatPack;
use retirecraft_flat::kinds::{CASH, PRETAX, TAX_FREE, TAXABLE};
use serde_json::json;

// ---------------------------------------------------------------------------------------------
// Builders
// ---------------------------------------------------------------------------------------------

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

/// A person who dies in the month they reach `life_expectancy_age`.
fn person(id: &str, birth: Date, retirement: YearMonth, life_expectancy_age: u8) -> PlanPerson {
    PlanPerson {
        person: Person { id: id.into(), name: id.into(), birth, pack: PackData::default() },
        policy: PersonPolicy { retirement, life_expectancy_age },
    }
}

fn role_of(kind: &str) -> Role {
    match kind {
        PRETAX => Role::PreTaxPension,
        TAX_FREE => Role::TaxFreeWrapper,
        TAXABLE => Role::Taxable,
        CASH => Role::Cash,
        _ => Role::Other,
    }
}

/// An account observed at the plan's start, growing at `allocation`.
fn account(
    id: &str,
    owner: &str,
    kind: &str,
    balance: f64,
    basis: Option<f64>,
    allocation: AllocationRef,
) -> PlanAccount {
    PlanAccount {
        account: Account {
            id: id.into(),
            owner: owner.into(),
            name: id.into(),
            kind: kind.into(),
            role: role_of(kind),
            fee: 0.0,
            allocation,
            observations: vec![Observation {
                as_of: ym(2026, 1),
                balance,
                cost_basis: basis,
                source: ObservationSource::Manual,
            }],
            pack: PackData::default(),
        },
        policy: AccountPolicy::default(),
    }
}

fn flow(
    id: &str,
    owner: Option<&str>,
    direction: StreamDirection,
    annual_amount: f64,
    start: StreamBoundary,
    end: StreamBoundary,
    character: Character,
) -> CashFlowStream {
    CashFlowStream {
        id: id.into(),
        name: id.into(),
        owner: owner.map(Into::into),
        direction,
        annual_amount,
        start,
        end,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character,
        class: SpendingClass::Essential,
    }
}

fn salary(owner: &str, annual: f64, end: StreamBoundary) -> CashFlowStream {
    flow("salary", Some(owner), StreamDirection::Income, annual, StreamBoundary::PlanStart, end, Character::Earnings)
}

/// Household spending: no owner, so it steps down after a death.
fn spending(annual: f64) -> CashFlowStream {
    flow(
        "spending",
        None,
        StreamDirection::Expense,
        annual,
        StreamBoundary::PlanStart,
        StreamBoundary::PlanEnd,
        Character::Earnings,
    )
}

fn flat_contribution(amount: f64, end: StreamBoundary) -> Contribution {
    Contribution {
        id: "contribution".into(),
        name: "contribution".into(),
        rule: ContributionRule::FlatAmount { amount, growth: GrowthRule::None },
        start: StreamBoundary::PlanStart,
        end,
    }
}

fn event(id: &str, start: StreamBoundary, effects: Vec<Effect>) -> Event {
    Event {
        id: id.into(),
        name: id.into(),
        category: EventCategory::Other,
        about: None,
        start,
        end: None,
        effects,
        note: String::new(),
    }
}

/// A flat-pack plan from January 2026 at tax rate `rate`, with no inflation and no step-down.
fn plan(rate: f64, people: Vec<PlanPerson>) -> Plan {
    Plan {
        household: "h".into(),
        scenario: "s".into(),
        name: "s".into(),
        sample: false,
        jurisdiction: JurisRef { pack: "flat".into(), region: None },
        currency: "XXX".into(),
        start: ym(2026, 1),
        people,
        dependants: vec![],
        accounts: vec![],
        liabilities: vec![],
        properties: vec![],
        entitlements: vec![],
        streams: vec![],
        events: vec![],
        assumptions: Assumptions {
            inflation: Some(0.0),
            returns: StrategyRates::default().into(),
            volatility: StrategyRates::default().into(),
            shape: ReturnShape::LogNormal,
            deterministic_rate: DeterministicRate::Median,
            correlation: Some(Correlation::Uniform(1.0)),
            sweep_surplus_from: None,
            reinvest_into: None,
            survivor_expense_factor: Some(1.0),
            sources: AssumptionSources::entered(),
        },
        drawdown: DrawdownPolicy::Proportional,
        moves: vec![],
        annuities: vec![],
        conversions: vec![],
        spending_rule: SpendingRule::None,
        stress: vec![],
        pack: PackData(json!({ "rate": rate })),
        display: DisplayPrefs::default(),
    }
}

/// The pack's own built-in years.
fn figures(pack: &dyn Jurisdiction) -> FiguresTimeline {
    let source = pack.figures();
    let known = source.built_in_years().iter().filter_map(|y| source.built_in(*y).map(|f| (*y, f))).collect();
    FiguresTimeline { known, scheduled: Vec::new(), edited: false, later_years: source.later_years() }
}

/// Prepares and runs `plan` on one path of fixed yearly returns.
fn run_on(pack: &dyn Jurisdiction, plan: &Plan, rates: StrategyRates) -> Result<Projection, Vec<Issue>> {
    let prepared = prepare_run(
        plan,
        pack,
        &figures(pack),
        &PriceLevel::Constant(
            plan.resolve_assumptions(retirecraft_core::model::assumptions::RunKind::Projection)
                .map_err(|r| vec![r.issue()])?
                .inflation,
        ),
    )?;
    Ok(simulate(&prepared, &FixedReturns::new(rates), 0))
}

fn run(pack: &dyn Jurisdiction, plan: &Plan) -> Result<Projection, Vec<Issue>> {
    run_on(pack, plan, StrategyRates::default())
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0)
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(close(actual, expected), "{label}: expected {expected}, got {actual}");
}

fn codes(projection: &Projection) -> Vec<&str> {
    projection.warnings.iter().map(|w| w.code).collect()
}

fn withdrawn(s: &PeriodSnapshot, account: &str) -> f64 {
    s.withdrawals.get(account).copied().unwrap_or(0.0)
}

fn state_line(s: &PeriodSnapshot, label: &str) -> Option<f64> {
    s.pack_state.iter().find(|l| l.label_key == label).map(|l| l.value)
}

// ---------------------------------------------------------------------------------------------
// Micro cases (ported)
// ---------------------------------------------------------------------------------------------

/// One person, born December 1965, retiring in January 2027 and dying at 63, in December 2028:
/// the grid is 2026, 2027 and 2028. A pre-tax pension of 100,000 grows 10% a year and takes a
/// 10,000 contribution until retirement. Salary is 50,000 until retirement and spending 32,000.
/// The flat rate is 20%.
fn micro_plan() -> Plan {
    let mut plan = plan(0.2, vec![person("p1", date(1965, 12, 15), ym(2027, 1), 63)]);
    let mut pension = account("pension", "p1", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.10));
    pension.policy.contributions.push(flat_contribution(10_000.0, StreamBoundary::AtRetirement("p1".into())));
    plan.accounts.push(pension);
    plan.streams.push(salary("p1", 50_000.0, StreamBoundary::AtRetirement("p1".into())));
    plan.streams.push(spending(32_000.0));
    plan
}

#[test]
fn three_periods_match_hand_computation() {
    let projection = run(&FlatPack::new(), &micro_plan()).expect("the micro plan runs");
    assert_eq!(projection.periods.len(), 3);
    assert!(projection.warnings.is_empty(), "unexpected warnings: {:?}", projection.warnings);

    // 2026, working. The contribution has no relief in the flat pack, so tax is
    // 20% × (50,000 − 10,000 band) = 8,000, and cash is 50,000 − 10,000 − 8,000 − 32,000 = 0.
    // The pension is (100,000 + 10,000) × 1.1 = 121,000.
    let p0 = &projection.periods[0];
    assert_close(p0.income, 50_000.0, "p0 income");
    assert_close(p0.contributions, 10_000.0, "p0 contributions");
    assert_close(p0.taxes, 8_000.0, "p0 taxes");
    assert_close(p0.expenses, 32_000.0, "p0 expenses");
    assert_close(p0.surplus, 0.0, "p0 surplus");
    assert!(p0.withdrawals.is_empty(), "p0 should have no withdrawals");
    assert_close(p0.net_worth, 121_000.0, "p0 net worth");
    assert_close(p0.deflator, 1.0, "p0 deflator");
    assert_close(p0.income_by_stream["salary"], 50_000.0, "p0 salary");
    assert_close(p0.expenses_by_stream["spending"], 32_000.0, "p0 spending");
    assert_close(p0.contributions_by_account["pension"], 10_000.0, "p0 pension contribution");
    assert_close(p0.withdrawal_taxes, 0.0, "p0 withdrawal taxes");

    // 2027, retired. The gross G nets 32,000: G − 20% × (G − 10,000) = 32,000, so 0.8 G = 30,000
    // and G = 37,500, with tax 5,500. The pension is (121,000 − 37,500) × 1.1 = 91,850.
    let p1 = &projection.periods[1];
    assert_close(p1.income, 0.0, "p1 income");
    assert_close(p1.taxes, 5_500.0, "p1 taxes");
    assert_close(withdrawn(p1, "pension"), 37_500.0, "p1 gross withdrawal");
    assert_close(p1.net_worth, 91_850.0, "p1 net worth");
    assert!(p1.income_by_stream.is_empty(), "p1 should attribute no income");
    assert!(p1.contributions_by_account.is_empty(), "p1 should contribute nothing");
    assert_close(p1.withdrawal_taxes, 5_500.0, "p1 withdrawal taxes");
    assert_eq!(projection.streams.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["salary", "spending"]);

    // 2028: the same gross, 37,500; (91,850 − 37,500) × 1.1 = 59,785.
    let p2 = &projection.periods[2];
    assert_close(withdrawn(p2, "pension"), 37_500.0, "p2 gross withdrawal");
    assert_close(p2.net_worth, 59_785.0, "p2 net worth");
}

/// The micro plan with an empty taxable account and spending of 20,000, so 2026 leaves
/// 50,000 − 10,000 − 8,000 − 20,000 = 12,000 of cash.
fn micro_plan_with_taxable_account() -> Plan {
    let mut plan = micro_plan();
    plan.accounts.push(account("taxable", "p1", TAXABLE, 0.0, Some(0.0), AllocationRef::FixedRate(0.0)));
    for stream in &mut plan.streams {
        if stream.id == "spending" {
            stream.annual_amount = 20_000.0;
        }
    }
    plan
}

#[test]
fn sweep_disabled_leaves_surplus_uninvested_but_reported() {
    let projection = run(&FlatPack::new(), &micro_plan_with_taxable_account()).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert_close(p0.surplus, 12_000.0, "p0 surplus");
    assert_close(p0.balances["taxable"], 0.0, "the taxable account stays untouched");
}

#[test]
fn sweep_enabled_invests_surplus_into_taxable_account() {
    let mut plan = micro_plan_with_taxable_account();
    plan.assumptions.sweep_surplus_from = Some(StreamBoundary::PlanStart);
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert_close(p0.surplus, 12_000.0, "p0 surplus");
    assert_close(p0.balances["taxable"], 12_000.0, "the taxable account absorbs the surplus");
}

#[test]
fn depletion_emits_warning_and_balances_stay_nonnegative() {
    let mut plan = micro_plan();
    for stream in &mut plan.streams {
        if stream.id == "spending" {
            stream.annual_amount = 200_000.0;
        }
    }
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");
    assert!(codes(&projection).contains(&"depleted"), "{:?}", codes(&projection));
    assert!(projection.periods.iter().any(|s| s.shortfall > 0.0), "some period is short");
    for s in &projection.periods {
        for (id, balance) in &s.balances {
            assert!(*balance >= 0.0, "negative balance in {id}: {balance}");
        }
    }
}

#[test]
fn a_stream_that_ends_before_it_starts_warns_and_pays_nothing() {
    // #208: p1 dies at 63, so a pension from age 70 until death ends before it starts.
    let mut plan = micro_plan();
    plan.streams.push(flow(
        "late_pension",
        Some("p1"),
        StreamDirection::Income,
        20_000.0,
        StreamBoundary::AtAge(Who::Person("p1".into()), 70),
        StreamBoundary::AtDeath("p1".into()),
        Character::DefinedBenefit,
    ));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");
    let named: Vec<&str> = projection
        .warnings
        .iter()
        .filter(|w| w.code == "stream_ends_before_start")
        .filter_map(|w| w.data["stream"].as_str())
        .collect();
    assert_eq!(named, ["late_pension"]);
    let paid: f64 = projection.periods.iter().filter_map(|s| s.income_by_stream.get("late_pension")).sum();
    assert!(paid == 0.0, "the reversed stream paid {paid}");
    // Ending after it starts, it is not reversed, though the plan ends before either date.
    if let Some(late) = plan.streams.iter_mut().find(|s| s.id == "late_pension") {
        late.end = StreamBoundary::Date(ym(2060, 1));
    }
    let later = run(&FlatPack::new(), &plan).expect("the plan runs");
    assert!(!codes(&later).contains(&"stream_ends_before_start"), "{:?}", codes(&later));
}

// ---------------------------------------------------------------------------------------------
// Grid shapes and deaths
// ---------------------------------------------------------------------------------------------

/// A plan from January 2026 under an April fiscal year: the first period is the stub January to
/// March 2026, labelled with the tax year that started in April 2025.
#[test]
fn april_start_taxes_the_stub_on_a_quarter_band() {
    let mut plan = plan(0.2, vec![person("p", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.streams.push(salary("p", 48_000.0, StreamBoundary::PlanEnd));
    plan.streams.push(spending(24_000.0));
    let projection = run(&FlatPack::april(), &plan).expect("the plan runs");

    // The stub: three months, so a quarter of a year. Salary 48,000 × 3/12 = 12,000; the band is
    // 10,000 × 0.25 = 2,500 (the only figures are 2026's, which the pack uses for 2025 too); tax is
    // 20% × (12,000 − 2,500) = 1,900; spending 24,000 × 3/12 = 6,000; surplus
    // 12,000 − 1,900 − 6,000 = 4,100.
    let p0 = &projection.periods[0];
    assert_eq!((p0.start, p0.end, p0.tax_year), (ym(2026, 1), ym(2026, 4), 2025));
    assert_close(p0.income, 12_000.0, "stub income");
    assert_close(p0.taxes, 1_900.0, "stub tax");
    assert_close(p0.expenses, 6_000.0, "stub spending");
    assert_close(p0.surplus, 4_100.0, "stub surplus");

    // The first whole April year: salary 48,000, tax 20% × (48,000 − 10,000) = 7,600, spending
    // 24,000, surplus 48,000 − 7,600 − 24,000 = 16,400.
    let p1 = &projection.periods[1];
    assert_eq!((p1.start, p1.end, p1.tax_year), (ym(2026, 4), ym(2027, 4), 2026));
    assert_close(p1.taxes, 7_600.0, "first April year's tax");
    assert_close(p1.surplus, 16_400.0, "first April year's surplus");
}

/// A plan that starts in July under a January year: the first period is a half-year stub, and
/// returns, the band, income and spending are all for half a year.
#[test]
fn stub_period_scales_flows_band_and_growth() {
    let mut plan = plan(0.2, vec![person("p", date(1960, 6, 15), ym(2026, 7), 70)]);
    plan.start = ym(2026, 7);
    let mut pot = account("pot", "p", TAX_FREE, 100_000.0, None, AllocationRef::FixedRate(0.10));
    if let Some(o) = pot.account.observations.first_mut() {
        o.as_of = ym(2026, 7);
    }
    plan.accounts.push(pot);
    plan.streams.push(salary("p", 40_000.0, StreamBoundary::PlanEnd));
    plan.streams.push(spending(20_000.0));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // July to December: salary 20,000, band 5,000, tax 20% × 15,000 = 3,000, spending 10,000,
    // surplus 20,000 − 3,000 − 10,000 = 7,000. The pot grows by 1.1^0.5 = 1.04880884817…, to
    // 104,880.884817…
    let p0 = &projection.periods[0];
    assert_eq!((p0.start, p0.end), (ym(2026, 7), ym(2027, 1)));
    assert_close(p0.taxes, 3_000.0, "stub tax");
    assert_close(p0.surplus, 7_000.0, "stub surplus");
    assert_close(p0.balances["pot"], 104_880.884_817_015_16, "half a year's growth");

    // The next, whole year grows it by the full 10%.
    let p1 = &projection.periods[1];
    assert_close(p1.balances["pot"], p0.balances["pot"] * 1.1, "a whole year's growth");
}

/// Two people; `a` dies in June 2027 and `b` lives on. `a`'s pension of 24,000 has a 50%
/// survivor's share; household spending of 30,000 steps down to 80% after the first death. One
/// pre-tax pot of 100,000, `a`'s, earns nothing. The flat pack retitles `a`'s pot to `b`.
fn death_plan() -> Plan {
    let mut plan = plan(
        0.2,
        vec![person("a", date(1960, 6, 15), ym(2026, 1), 67), person("b", date(1960, 3, 10), ym(2026, 1), 70)],
    );
    plan.assumptions.survivor_expense_factor = Some(0.8);
    plan.accounts.push(account("pot", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    let mut pension = flow(
        "pension",
        Some("a"),
        StreamDirection::Income,
        24_000.0,
        StreamBoundary::PlanStart,
        StreamBoundary::PlanEnd,
        Character::PensionTaxable,
    );
    pension.survivor_percentage = Some(0.5);
    plan.streams.push(pension);
    plan.streams.push(spending(30_000.0));
    plan
}

#[test]
fn mid_year_death_splits_the_period() {
    let projection = run(&FlatPack::new(), &death_plan()).expect("the plan runs");

    // 2026: a's pension 24,000, tax 20% × (24,000 − 10,000) = 2,800; cash
    // 24,000 − 2,800 − 30,000 = −8,800, drawn from a's pot at a's 20%: 0.8 G = 8,800, G = 11,000,
    // tax 2,800 + 2,200 = 5,000. The pot is 89,000.
    let p0 = &projection.periods[0];
    assert_close(withdrawn(p0, "pot"), 11_000.0, "2026 gross");
    assert_close(p0.taxes, 5_000.0, "2026 tax");

    // 2027: a dies in June, so `AtDeath` is July. a's pension runs January to June,
    // 24,000 × 6/12 = 12,000; b's share runs July to December, 12,000 × 6/12 = 6,000. Spending is
    // 30,000 × (6 + 6 × 0.8)/12 = 27,000. Tax: a 20% × (12,000 − 10,000) = 400, b nothing on
    // 6,000. Cash 18,000 − 400 − 27,000 = −9,400. The pot is still a's this period (C5), so it is
    // drawn at a's 20%: G = 9,400 / 0.8 = 11,750, tax 400 + 2,350 = 2,750. The pot is 77,250.
    let p1 = &projection.periods[1];
    assert_close(p1.income_by_stream["pension"], 12_000.0, "a's six months");
    assert_close(p1.income_by_stream["survivor-pension"], 6_000.0, "b's six months");
    assert_close(p1.expenses, 27_000.0, "stepped-down spending");
    assert_close(withdrawn(p1, "pot"), 11_750.0, "2027 gross, taxed on a");
    assert_close(p1.taxes, 2_750.0, "2027 tax");
    assert_close(p1.balances["pot"], 77_250.0, "2027 pot");

    // 2028: only b. b's share 12,000, tax 20% × 2,000 = 400; spending 24,000; cash
    // 12,000 − 400 − 24,000 = −12,400. The pot is now b's, and b is above the band, so
    // G = 12,400 / 0.8 = 15,500, tax 400 + 3,100 = 3,500. The pot is 61,750. (Still a's, the
    // withdrawal would have used a's unused band and been 13,000.)
    let p2 = &projection.periods[2];
    assert!(!p2.income_by_stream.contains_key("pension"), "a's pension ended at a's death");
    assert_close(p2.income_by_stream["survivor-pension"], 12_000.0, "b's whole year");
    assert_close(p2.expenses, 24_000.0, "the survivor's spending");
    assert_close(withdrawn(p2, "pot"), 15_500.0, "2028 gross, taxed on b");
    assert_close(p2.taxes, 3_500.0, "2028 tax");
    assert_close(p2.balances["pot"], 61_750.0, "2028 pot");
}

/// `death_plan` with `a`'s pension paid from `start` until `end` instead: `a` dies in June 2027.
fn death_plan_paying(start: StreamBoundary, end: StreamBoundary) -> Plan {
    let mut plan = death_plan();
    if let Some(pension) = plan.streams.iter_mut().find(|s| s.id == "pension") {
        pension.start = start;
        pension.end = end;
    }
    plan
}

/// What `b` is paid from the continuation of `a`'s pension over the whole plan.
fn survivor_share_paid(projection: &Projection) -> f64 {
    projection.periods.iter().filter_map(|p| p.income_by_stream.get("survivor-pension")).sum()
}

#[test]
fn a_pension_in_payment_at_the_death_continues() {
    // In payment in the death month: from the death month itself, or to it (the end is the month
    // after the last paid).
    let cases = [
        ("whole plan", StreamBoundary::PlanStart, StreamBoundary::PlanEnd),
        ("starts in the death month", StreamBoundary::Date(ym(2027, 6)), StreamBoundary::PlanEnd),
        ("last paid in the death month", StreamBoundary::PlanStart, StreamBoundary::Date(ym(2027, 7))),
    ];
    for (label, start, end) in cases {
        let projection = run(&FlatPack::new(), &death_plan_paying(start, end)).expect("the plan runs");
        assert!(survivor_share_paid(&projection) > 0.0, "{label}: b is paid a share");
    }
}

#[test]
fn a_pension_not_in_payment_at_the_death_does_not_continue() {
    let at_70 = StreamBoundary::AtAge(Who::Person("a".into()), 70);
    let cases = [
        // Reversed: from 70 until a's death at 67, so a was never paid.
        ("reversed", at_70, StreamBoundary::AtDeath("a".into())),
        ("starts after the death", StreamBoundary::Date(ym(2029, 1)), StreamBoundary::PlanEnd),
        ("starts the month after the death", StreamBoundary::Date(ym(2027, 7)), StreamBoundary::PlanEnd),
        ("ended before the death", StreamBoundary::PlanStart, StreamBoundary::Date(ym(2026, 6))),
        ("last paid the month before the death", StreamBoundary::PlanStart, StreamBoundary::Date(ym(2027, 6))),
    ];
    for (label, start, end) in cases {
        let projection = run(&FlatPack::new(), &death_plan_paying(start, end)).expect("the plan runs");
        assert!(survivor_share_paid(&projection) == 0.0, "{label}: b is paid no share");
    }
}

// ---------------------------------------------------------------------------------------------
// Invariants
// ---------------------------------------------------------------------------------------------

/// Two people, four accounts of different roles and returns, salaries with a matched
/// percentage contribution, a defined benefit with a survivor's share, indexed spending and a
/// death in the middle.
fn invariant_plan(inflation: f64, sweep: bool, spend: f64) -> Plan {
    let mut plan = plan(
        0.25,
        vec![person("a", date(1962, 6, 15), ym(2028, 1), 72), person("b", date(1964, 3, 10), ym(2030, 1), 80)],
    );
    plan.assumptions.inflation = Some(inflation);
    plan.assumptions.survivor_expense_factor = Some(0.7);
    plan.assumptions.sweep_surplus_from = sweep.then_some(StreamBoundary::PlanStart);
    let indexed = GrowthRule::Inflation { floor: None, cap: None };

    let mut pension = account("a_pension", "a", PRETAX, 200_000.0, None, AllocationRef::Moderate);
    pension.policy.contributions.push(Contribution {
        id: "c".into(),
        name: "c".into(),
        rule: ContributionRule::PercentOfEarnings { percent: 0.08, step_up: None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::AtRetirement("a".into()),
    });
    pension.policy.employer = Some(EmployerRule {
        fixed_percent: 0.03,
        tiers: vec![MatchTier { employee_percent: 0.05, match_percent: 0.5 }],
    });
    plan.accounts.push(pension);
    plan.accounts.push(account("b_wrapper", "b", TAX_FREE, 50_000.0, None, AllocationRef::Conservative));
    plan.accounts.push(account("a_invest", "a", TAXABLE, 80_000.0, Some(60_000.0), AllocationRef::Aggressive));
    plan.accounts.push(account("b_cash", "b", CASH, 10_000.0, None, AllocationRef::FixedRate(0.01)));

    let mut sal_a = salary("a", 60_000.0, StreamBoundary::AtRetirement("a".into()));
    sal_a.growth = indexed;
    let mut sal_b = salary("b", 30_000.0, StreamBoundary::AtRetirement("b".into()));
    sal_b.id = "salary_b".into();
    sal_b.growth = indexed;
    let mut db = flow(
        "db",
        Some("a"),
        StreamDirection::Income,
        15_000.0,
        StreamBoundary::AtRetirement("a".into()),
        StreamBoundary::PlanEnd,
        Character::DefinedBenefit,
    );
    db.kind = StreamKind::DefinedBenefit;
    db.growth = indexed;
    db.survivor_percentage = Some(0.5);
    let mut spend = spending(spend);
    spend.growth = indexed;
    plan.streams.extend([sal_a, sal_b, db, spend]);
    plan
}

fn tiers(rate: f64) -> StrategyRates {
    StrategyRates {
        very_aggressive: rate * 1.4,
        aggressive: rate * 1.2,
        moderate: rate,
        conservative: rate * 0.6,
        very_conservative: rate * 0.3,
    }
}

#[test]
fn invariants_hold_over_a_grid_of_plans() {
    let pack = FlatPack::new();
    for inflation in [0.0, 0.03] {
        for sweep in [false, true] {
            for spend in [40_000.0, 120_000.0] {
                for rate in [0.06, -0.25] {
                    let plan = invariant_plan(inflation, sweep, spend);
                    let label = format!("inflation {inflation}, sweep {sweep}, spending {spend}, return {rate}");
                    let projection = run_on(&pack, &plan, tiers(rate)).expect("the plan runs");
                    assert!(!projection.periods.is_empty(), "{label}");
                    for s in &projection.periods {
                        check_period(s, inflation, &label);
                    }
                }
            }
        }
    }
}

fn check_period(s: &PeriodSnapshot, inflation: f64, label: &str) {
    let at = format!("{label}, period {}", s.period);
    let scale = (s.income + s.expenses + s.withdrawals.values().sum::<f64>()).max(1.0);
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * scale;

    // Cash in equals cash out plus what is left: income and gross withdrawals, less what the
    // household paid towards contributions (the employer's share is not its money), taxes,
    // penalties and spending, is the surplus, or minus the shortfall.
    let withdrawals: f64 = s.withdrawals.values().sum();
    let paid_in = s.contributions - s.employer;
    let left = s.income + withdrawals - paid_in - s.taxes - s.access_penalties - s.expenses;
    assert!(near(left, s.surplus - s.shortfall), "{at}: cash identity {left} vs {} − {}", s.surplus, s.shortfall);
    assert!(s.surplus >= 0.0 && s.shortfall >= 0.0, "{at}: surplus and shortfall are amounts");
    assert!(s.surplus == 0.0 || s.shortfall == 0.0, "{at}: a period is either over or short");

    // Per-stream and per-account sums equal the totals.
    assert!(near(s.income, s.income_by_stream.values().sum()), "{at}: income by stream");
    assert!(near(s.expenses, s.expenses_by_stream.values().sum()), "{at}: expenses by stream");
    assert!(near(s.contributions, s.contributions_by_account.values().sum()), "{at}: contributions by account");
    assert!(s.withdrawal_taxes <= s.taxes + 1e-9 * scale, "{at}: withdrawal tax is part of tax");

    for (id, balance) in &s.balances {
        assert!(*balance >= 0.0, "{at}: negative balance in {id}: {balance}");
    }

    // Nominal equals real when prices do not move.
    if inflation == 0.0 {
        assert_eq!((s.deflator, s.deflator_end), (1.0, 1.0), "{at}: deflator");
    } else {
        assert!(s.deflator_end > s.deflator, "{at}: prices rise through the period");
    }
}

// ---------------------------------------------------------------------------------------------
// A stateful test pack (C1, C2, C5, C6)
// ---------------------------------------------------------------------------------------------

/// The flat pack with state: relief on contributions that `tax` reads back (C1), a record of what
/// `end_period` saw (C2), a count of deaths `on_death` handled (C5), and a second conversion pair,
/// pre-tax pension to cash, paid out untaxed like a tax-free lump sum (C6, Appendix E 14). Its
/// `on_death` moves the deceased's accounts into the survivor's first account.
///
/// Its [`Knobs`] switch on more pack behaviour a test needs: annuities from the pre-tax pension,
/// a pre-tax pension closed until a month, a required withdrawal, and an entitlement lump sum.
struct Ledger {
    flat: FlatPack,
    knobs: Knobs,
}

#[derive(Clone, Debug, Default)]
struct Knobs {
    /// Annuities from a pre-tax pension: the premium and the tax-free cash, as shares of the amount.
    annuity: Option<(f64, f64)>,
    /// The month a pre-tax pension opens; closed before it.
    pretax_opens: Option<YearMonth>,
    /// A penalty rate on the pre-tax pension while it is open otherwise: `Access::Penalised`.
    pretax_penalty: Option<f64>,
    /// The share of each pre-tax pension's balance that must come out each period.
    required: f64,
    /// An entitlement lump sum: its month, its owner and its amount.
    lump: Option<(YearMonth, &'static str, f64)>,
    /// A member's maximum (`PackMaximum`) of this much for each month `contribution_maximum` is
    /// asked about, so a pack that prorates by `months` shows whether the core prorates again.
    per_month: Option<f64>,
}

/// The relief rate on what a member pays in: a test figure.
const RELIEF: f64 = 0.2;

#[derive(Clone, Debug, Default)]
struct Book {
    relief: f64,
    closing: f64,
    income: f64,
    deaths: u32,
}

#[derive(Clone, Debug)]
enum Fx {
    Relief(f64),
    End { closing: f64, income: f64 },
    Death,
}

struct LedgerRules {
    inner: Box<dyn Rules>,
    pairs: Vec<ConversionSpec>,
    sources: Vec<KindId>,
    knobs: Knobs,
}

impl Jurisdiction for Ledger {
    fn id(&self) -> &'static str {
        self.flat.id()
    }
    fn regions(&self) -> &[RegionSpec] {
        self.flat.regions()
    }
    fn currency(&self) -> &'static str {
        self.flat.currency()
    }
    fn fiscal_year(&self) -> FiscalYear {
        self.flat.fiscal_year()
    }
    fn tax_year_label(&self, start_year: i32) -> String {
        self.flat.tax_year_label(start_year)
    }
    fn kinds(&self) -> &[KindSpec] {
        self.flat.kinds()
    }
    fn entitlement_kinds(&self) -> &[EntitlementSpec] {
        self.flat.entitlement_kinds()
    }
    fn person_fields(&self) -> &FieldSet {
        self.flat.person_fields()
    }
    fn dependant_fields(&self) -> &FieldSet {
        self.flat.dependant_fields()
    }
    fn milestones(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Milestone> {
        self.flat.milestones(plan, figs)
    }
    fn scenario_fields(&self) -> &FieldSet {
        self.flat.scenario_fields()
    }
    fn figures(&self) -> &dyn FiguresSource {
        self.flat.figures()
    }
    fn validate(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
        self.flat.validate(plan, figs)
    }
    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>> {
        let inner = self.flat.prepare(plan, figs, prices)?;
        let mut pairs = inner.conversions().to_vec();
        pairs.push(ConversionSpec { from: PRETAX.into(), to: CASH.into(), label_key: "Tax-free cash" });
        let sources = if self.knobs.annuity.is_some() { vec![PRETAX.into()] } else { vec![] };
        Ok(Box::new(LedgerRules { inner, pairs, sources, knobs: self.knobs.clone() }))
    }
}

fn book(state: &PackState) -> Book {
    state.get::<Book>().cloned().unwrap_or_default()
}

fn line(label_key: &'static str, value: f64) -> StateLine {
    StateLine { label_key, person: None, account: None, value }
}

impl Rules for LedgerRules {
    fn initial_state(&self) -> PackState {
        PackState::new(Book::default())
    }
    fn apply(&self, state: &mut PackState, effects: &PackEffects) {
        let (Some(b), Some(fx)) = (state.get_mut::<Book>(), effects.get::<Fx>()) else { return };
        match fx {
            Fx::Relief(x) => b.relief += x,
            Fx::End { closing, income } => {
                b.closing = *closing;
                b.income = *income;
                b.relief = 0.0;
            }
            Fx::Death => b.deaths += 1,
        }
    }
    fn state_view(&self, state: &PackState) -> Vec<StateLine> {
        let b = book(state);
        vec![
            line("relief", b.relief),
            line("closing", b.closing),
            line("income", b.income),
            line("deaths", f64::from(b.deaths)),
        ]
    }
    fn entitlement_streams(&self) -> EntitlementOutput {
        let mut out = self.inner.entitlement_streams();
        if let Some((when, person, amount)) = self.knobs.lump {
            let lump = EntitlementLump { entitlement: "ent".into(), person: person.into(), amount, tag: "lump" };
            out.lumps.push((when, lump));
        }
        out
    }
    fn characterise_entitlement_lump(&self, ctx: &PeriodCtx, lump: &EntitlementLump) -> IncomeParts {
        self.inner.characterise_entitlement_lump(ctx, lump)
    }
    fn contribution_maximum(
        &self,
        _ctx: &PeriodCtx,
        _income: &IncomeBreakdown,
        _acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        self.knobs.per_month.map(|each| each * (months.0.months_until(months.1) + 1) as f64)
    }
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        let mut out = self.inner.contribute(ctx, income, accts, req);
        for r in &mut out {
            r.effects = PackEffects::new(Fx::Relief(RELIEF * r.cost_to_member));
        }
        out
    }
    fn required_withdrawals(&self, _ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        accts
            .iter()
            .filter(|a| a.kind == PRETAX && self.knobs.required > 0.0)
            .map(|a| (a.id.clone(), a.balance * self.knobs.required))
            .collect()
    }
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        match self.knobs.pretax_opens {
            Some(opens) if acct.kind == PRETAX && ctx.start < opens => Access::Closed,
            _ if acct.kind == PRETAX && self.knobs.pretax_penalty.is_some() => {
                Access::Penalised { rate: self.knobs.pretax_penalty.unwrap_or(0.0) }
            }
            _ => self.inner.access(ctx, acct),
        }
    }
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        self.inner.characterise(ctx, acct, gross)
    }
    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        self.inner.characterise_growth(ctx, acct, growth)
    }
    /// The flat tax less the relief the period's contributions earned, as the state holds it.
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let mut result = self.inner.tax(ctx, income);
        result.total = (result.total - book(ctx.state).relief).max(0.0);
        result
    }
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let Some(target) = accts.iter().find(|a| a.owner != who && ctx.alive.contains(a.owner)) else {
            return SurvivorChanges::default();
        };
        let accounts = accts
            .iter()
            .filter(|a| a.owner == who)
            .map(|a| (a.id.clone(), Succession::MoveInto(target.id.clone())))
            .collect();
        SurvivorChanges { accounts, effects: PackEffects::new(Fx::Death), warnings: Vec::new() }
    }
    fn conversions(&self) -> &[ConversionSpec] {
        &self.pairs
    }
    fn characterise_conversion(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue> {
        if from.kind == PRETAX && to.kind == CASH {
            return Ok(IncomeParts {
                parts: vec![(from.owner.clone(), Character::PensionTaxFree, amount)],
                ..IncomeParts::default()
            });
        }
        self.inner.characterise_conversion(ctx, from, to, amount)
    }
    fn annuity_sources(&self) -> &[KindId] {
        &self.sources
    }
    fn annuity_purchase(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        annuity: &AnnuityEvent,
        when: YearMonth,
        amount: f64,
        tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        let Some((premium, cash)) = self.knobs.annuity else {
            return self.inner.annuity_purchase(ctx, from, annuity, when, amount, tax_free_first);
        };
        Ok(AnnuityFunding {
            premium: amount * premium,
            tax_free_cash: amount * cash,
            income_character: Character::Annuity,
            effects: PackEffects::none(),
        })
    }
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        self.inner.property_sale(ctx, sale)
    }
    fn targets(&self) -> &[TargetSpec] {
        self.inner.targets()
    }
    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64 {
        self.inner.target_room(ctx, target, person, income)
    }
    /// Records the closing balances and the period's income, and ends the period's relief.
    fn end_period(&self, _ctx: &PeriodCtx, accts: &[AccountView], income: &IncomeBreakdown) -> PeriodEnd {
        let closing = accts.iter().map(|a| a.balance).sum();
        let income = income.by_person.values().flat_map(BTreeMap::values).sum();
        PeriodEnd { effects: PackEffects::new(Fx::End { closing, income }), warnings: Vec::new() }
    }
}

fn ledger() -> Ledger {
    with_knobs(Knobs::default())
}

fn with_knobs(knobs: Knobs) -> Ledger {
    Ledger { flat: FlatPack::new(), knobs }
}

/// C1: the relief `contribute` returns reaches `tax` in the same period.
#[test]
fn relief_from_contribute_reaches_tax_in_the_same_period() {
    let projection = run(&ledger(), &micro_plan()).expect("the plan runs");

    // 2026: the member pays 10,000 and earns 20% relief, 2,000, so tax is the flat 8,000 less
    // 2,000 = 6,000, and cash is 50,000 − 10,000 − 6,000 − 32,000 = 2,000.
    let p0 = &projection.periods[0];
    assert_close(p0.taxes, 6_000.0, "tax after relief");
    assert_close(p0.surplus, 2_000.0, "surplus after relief");
    // `end_period` ended the relief, so 2027 is taxed as the flat pack taxes it: G = 37,500.
    assert_eq!(state_line(p0, "relief"), Some(0.0), "relief is the period's");
    assert_close(withdrawn(&projection.periods[1], "pension"), 37_500.0, "no relief in 2027");
}

/// C2: `end_period` sees the closing balances, after growth, and the period's income.
#[test]
fn end_period_sees_closing_balances_and_the_periods_income() {
    let projection = run(&ledger(), &micro_plan()).expect("the plan runs");
    for s in &projection.periods {
        let closing: f64 = s.balances.values().sum();
        assert_close(state_line(s, "closing").unwrap_or(f64::NAN), closing, "closing balances");
        // Every withdrawal here is from the pre-tax pension, all of it income.
        let income = s.income + s.withdrawals.values().sum::<f64>();
        assert_close(state_line(s, "income").unwrap_or(f64::NAN), income, "the period's income");
    }
    // 2026 closes at 121,000 with 50,000 of salary.
    let p0 = &projection.periods[0];
    assert_close(state_line(p0, "closing").unwrap_or(f64::NAN), 121_000.0, "2026 closing");
    assert_close(state_line(p0, "income").unwrap_or(f64::NAN), 50_000.0, "2026 income");
}

/// C5: what `on_death` decides applies from the period after the death.
#[test]
fn on_death_changes_apply_from_the_next_period() {
    let mut plan = plan(
        0.2,
        vec![person("a", date(1960, 6, 15), ym(2026, 1), 67), person("b", date(1960, 3, 10), ym(2026, 1), 70)],
    );
    plan.accounts.push(account("a_pot", "a", TAX_FREE, 50_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("b_pot", "b", TAX_FREE, 20_000.0, None, AllocationRef::FixedRate(0.0)));
    let projection = run(&ledger(), &plan).expect("the plan runs");

    // a dies in June 2027, period 1. Nothing is spent and nothing grows, so the pots only move
    // by the succession.
    let p1 = &projection.periods[1];
    assert_eq!((p1.balances["a_pot"], p1.balances["b_pot"]), (50_000.0, 20_000.0), "unchanged in the death period");
    assert_eq!(state_line(p1, "deaths"), Some(0.0), "the effect is not seen in the death period");
    let p2 = &projection.periods[2];
    assert_eq!((p2.balances["a_pot"], p2.balances["b_pot"]), (0.0, 70_000.0), "moved from the next period");
    assert_eq!(state_line(p2, "deaths"), Some(1.0), "the effect is seen from the next period");
}

/// C6, the core side of Appendix E 14: a conversion's tax-free cash lands before the one-time
/// outflows of step 7, so it can clear a debt in the same period.
#[test]
fn conversion_cash_pays_a_named_outflow_in_the_same_period() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("cash", "a", CASH, 0.0, None, AllocationRef::FixedRate(0.0)));
    plan.liabilities.push(Liability {
        id: "mortgage".into(),
        name: "mortgage".into(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("a".into(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance: 60_000.0 }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.0 }],
        repayment: Repayment::Payment { monthly: 1_000.0 },
        secured_on: None,
    });
    plan.conversions.push(ConversionPolicy {
        from: "pension".into(),
        to: "cash".into(),
        rule: ConversionRule::Fixed { amount: 60_000.0, growth: GrowthRule::None },
        start: StreamBoundary::Date(ym(2026, 7)),
        end: StreamBoundary::Date(ym(2026, 7)),
        pay_tax_from: None,
    });
    plan.events.push(event(
        "clear",
        StreamBoundary::Date(ym(2026, 7)),
        vec![Effect::Overpay {
            liability: "mortgage".into(),
            amount: Overpayment::ClearInFull,
            from: Some("cash".into()),
        }],
    ));
    // Salary pays the regular payments: 7,000 in 2026, under the band, so untaxed.
    plan.streams.push(salary("a", 7_000.0, StreamBoundary::PlanEnd));
    let projection = run(&ledger(), &plan).expect("the plan runs");

    // 2026: seven payments of 1,000, January to July, leave 53,000, which the overpayment clears
    // in July. 60,000 moves from the pension to cash untaxed; the overpayment takes 53,000 of it,
    // leaving 7,000 in cash and 40,000 in the pension. Cash: salary 7,000 + 53,000 withdrawn from
    // cash − 7,000 payments − 53,000 overpayment = 0, so settle draws nothing.
    let p0 = &projection.periods[0];
    assert!(!codes(&projection).contains(&"conversion_not_allowed"), "{:?}", codes(&projection));
    assert_close(p0.converted, 60_000.0, "converted");
    assert_close(p0.taxes, 0.0, "tax");
    assert_close(p0.expenses_by_stream["clear"], 53_000.0, "the overpayment");
    assert_close(withdrawn(p0, "cash"), 53_000.0, "paid from the converted cash");
    assert_close(withdrawn(p0, "pension"), 0.0, "nothing through the drawdown order");
    assert_close(p0.balances["cash"], 7_000.0, "cash left");
    assert_close(p0.balances["pension"], 40_000.0, "pension left");
    assert_close(p0.liabilities["mortgage"], 0.0, "the mortgage is cleared");
}

/// A 10,000 lump sum out of the pension in July 2026, with a pension and a cash account of 100,000
/// each and `salary` a year coming in, at a tax rate of zero so only access shows.
fn named_outflow_plan(salary_a_year: f64) -> Plan {
    let mut plan = plan(0.0, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("cash", "a", CASH, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    if salary_a_year > 0.0 {
        plan.streams.push(salary("a", salary_a_year, StreamBoundary::PlanEnd));
    }
    plan.events.push(event(
        "out",
        StreamBoundary::Date(ym(2026, 7)),
        vec![Effect::LumpSum {
            direction: StreamDirection::Expense,
            amount: 10_000.0,
            real: false,
            character: Character::Earnings,
            account: Some("pension".into()),
            counterparty: None,
        }],
    ));
    plan
}

/// #115: an outflow that names a closed account takes nothing from it. The pack's `access` decides,
/// as it does for the solver: the amount is met through the drawdown order, from the other account,
/// and the warning names the account.
#[test]
fn a_named_outflow_from_a_closed_account_is_met_elsewhere() {
    let pack = with_knobs(Knobs { pretax_opens: Some(ym(2030, 1)), ..Knobs::default() });
    let projection = run(&pack, &named_outflow_plan(0.0)).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert_close(withdrawn(p0, "pension"), 0.0, "nothing from the closed account");
    assert_close(withdrawn(p0, "cash"), 10_000.0, "the outflow is met from the other account");
    assert_close(p0.balances["pension"], 100_000.0, "the pension is untouched");
    assert_close(p0.balances["cash"], 90_000.0, "cash paid it");
    assert!(
        projection.warnings.iter().any(|w| w.code == "forced_withdrawal_account_closed"
            && w.account.as_deref() == Some("pension")
            && w.period == Some(0)),
        "{:?}",
        codes(&projection)
    );
}

/// #115: an outflow that names a penalised account is paid from it, and the penalty is charged on
/// what was taken, as the solver charges it.
#[test]
fn a_named_outflow_from_a_penalised_account_pays_the_penalty() {
    let pack = with_knobs(Knobs { pretax_penalty: Some(0.1), ..Knobs::default() });
    // The salary of 1,000 covers the 1,000 penalty, so settle draws nothing more.
    let projection = run(&pack, &named_outflow_plan(1_000.0)).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert_close(withdrawn(p0, "pension"), 10_000.0, "the named account pays");
    assert_close(p0.access_penalties, 1_000.0, "the penalty on what was taken");
    assert_close(p0.balances["pension"], 90_000.0, "the pension fell by the withdrawal");
    assert_close(p0.balances["cash"], 100_000.0, "nothing else is touched");
    assert!(codes(&projection).contains(&"access_penalty_paid"), "{:?}", codes(&projection));
    assert!(!codes(&projection).contains(&"forced_withdrawal_account_closed"));
}

/// #115: conversion tax paid from a closed account is not taken from it. The tax is met through
/// the drawdown order, and the warning names the account.
#[test]
fn conversion_tax_named_to_a_closed_account_is_met_elsewhere() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.accounts.push(account("source", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("dest", "a", TAX_FREE, 0.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("payer", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("cash", "a", CASH, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.conversions.push(ConversionPolicy {
        from: "source".into(),
        to: "dest".into(),
        rule: ConversionRule::Fixed { amount: 20_000.0, growth: GrowthRule::None },
        start: StreamBoundary::Date(ym(2026, 7)),
        end: StreamBoundary::Date(ym(2026, 7)),
        pay_tax_from: Some("payer".into()),
    });
    let pack = with_knobs(Knobs { pretax_opens: Some(ym(2030, 1)), ..Knobs::default() });
    let projection = run(&pack, &plan).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert!(!codes(&projection).contains(&"conversion_not_allowed"), "{:?}", codes(&projection));
    assert!(p0.converted > 0.0, "a conversion ran");
    assert_close(withdrawn(p0, "payer"), 0.0, "nothing from the closed account");
    assert!(p0.taxes > 0.0, "the conversion owes tax");
    assert!(withdrawn(p0, "cash") + withdrawn(p0, "source") > 0.0, "the tax is met elsewhere");
    assert!(
        projection
            .warnings
            .iter()
            .any(|w| w.code == "forced_withdrawal_account_closed" && w.account.as_deref() == Some("payer")),
        "{:?}",
        codes(&projection)
    );
}

/// #115: with the account open, the outflow comes out of it, with no penalty and no warning.
#[test]
fn a_named_outflow_from_an_open_account_is_unchanged() {
    let projection = run(&ledger(), &named_outflow_plan(0.0)).expect("the plan runs");
    let p0 = &projection.periods[0];
    assert_close(withdrawn(p0, "pension"), 10_000.0, "the named account pays");
    assert_close(withdrawn(p0, "cash"), 0.0, "nothing from the other account");
    assert_close(p0.access_penalties, 0.0, "no penalty");
    assert!(!codes(&projection).contains(&"forced_withdrawal_account_closed"));
}

// ---------------------------------------------------------------------------------------------
// Appendix E 16, 17 and 18 with the flat pack
// ---------------------------------------------------------------------------------------------

/// E16: part-time work from 60. One event scales the salary and the pension's flat contribution
/// by half. The employer's share is a percentage of the salary, so it follows the halved salary
/// with no factor of its own (§5.9, the Orchestrator's ruling on #48), and the pack's `contribute`
/// sees the scaled amounts with no event code.
#[test]
fn part_time_work_scales_earnings_and_contributions() {
    // Born January 1967: 60 in January 2027.
    let mut plan = plan(0.2, vec![person("a", date(1967, 1, 15), ym(2030, 1), 61)]);
    let mut pension = account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0));
    pension.policy.contributions.push(flat_contribution(4_000.0, StreamBoundary::PlanEnd));
    pension.policy.employer = Some(EmployerRule { fixed_percent: 0.05, tiers: vec![] });
    plan.accounts.push(pension);
    plan.streams.push(salary("a", 40_000.0, StreamBoundary::PlanEnd));
    plan.streams.push(spending(20_000.0));
    plan.events.push(event(
        "part-time",
        StreamBoundary::AtAge(Who::Person("a".into()), 60),
        vec![
            Effect::ScaleStream { stream: "salary".into(), factor: 0.5 },
            Effect::ScaleContribution { account: "pension".into(), factor: 0.5 },
        ],
    ));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // 2026, full time: salary 40,000; the member pays 4,000 and the employer 5% × 40,000 = 2,000,
    // so 6,000 goes in. Tax 20% × 30,000 = 6,000; surplus 40,000 − 4,000 − 6,000 − 20,000 =
    // 10,000. The pension is 106,000.
    let p0 = &projection.periods[0];
    assert_close(p0.contributions, 6_000.0, "full-time contributions");
    assert_close(p0.employer, 2_000.0, "full-time employer");
    assert_close(p0.surplus, 10_000.0, "full-time surplus");

    // 2027, half time: salary 20,000; the member pays 4,000 × 0.5 = 2,000, and the employer
    // 5% × 20,000 = 1,000. Tax 20% × 10,000 = 2,000; cash 20,000 − 2,000 − 2,000 − 20,000 =
    // −4,000, drawn from the pension at 20%: G = 5,000. The pension is
    // 106,000 + 3,000 − 5,000 = 104,000.
    let p1 = &projection.periods[1];
    assert_close(p1.income_by_stream["salary"], 20_000.0, "half-time salary");
    assert_close(p1.contributions, 3_000.0, "half-time contributions");
    assert_close(p1.employer, 1_000.0, "half-time employer");
    assert_close(withdrawn(p1, "pension"), 5_000.0, "half-time gross");
    assert_close(p1.balances["pension"], 104_000.0, "half-time pension");
}

/// 8% of earnings into a pension with a 5% employer share and a match of half the member's
/// percentage up to `match_up_to`, on a salary of 40,000, with `effects` from the plan's start.
fn percent_plan(match_up_to: f64, effects: Vec<Effect>) -> Plan {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2030, 1), 70)]);
    let mut pension = account("pension", "a", PRETAX, 0.0, None, AllocationRef::FixedRate(0.0));
    pension.policy.contributions.push(Contribution {
        id: "c".into(),
        name: "c".into(),
        rule: ContributionRule::PercentOfEarnings { percent: 0.08, step_up: None },
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
    });
    let tiers =
        if match_up_to > 0.0 { vec![MatchTier { employee_percent: match_up_to, match_percent: 0.5 }] } else { vec![] };
    pension.policy.employer = Some(EmployerRule { fixed_percent: 0.05, tiers });
    plan.accounts.push(pension);
    plan.streams.push(salary("a", 40_000.0, StreamBoundary::PlanEnd));
    plan.events.push(event("change", StreamBoundary::PlanStart, effects));
    plan
}

fn halve_salary() -> Effect {
    Effect::ScaleStream { stream: "salary".into(), factor: 0.5 }
}

fn scale_pension(factor: f64) -> Effect {
    Effect::ScaleContribution { account: "pension".into(), factor }
}

/// Part-time work on a percentage of earnings needs only `ScaleStream`: the contribution and the
/// employer's share follow the halved salary, and the relief reaches tax on the scaled amount.
#[test]
fn part_time_on_a_percentage_of_earnings_follows_the_salary() {
    let projection = run(&ledger(), &percent_plan(0.0, vec![halve_salary()])).expect("the plan runs");

    // Salary 40,000 × 0.5 = 20,000. The member pays 8% × 20,000 = 1,600 and the employer
    // 5% × 20,000 = 1,000. Relief 20% × 1,600 = 320, so tax is 20% × (20,000 − 10,000) − 320 =
    // 1,680.
    let p0 = &projection.periods[0];
    assert_close(p0.contributions - p0.employer, 1_600.0, "the member's 8%");
    assert_close(p0.employer, 1_000.0, "the employer's 5%");
    assert_close(p0.taxes, 1_680.0, "tax after 320 of relief");
}

/// `ScaleContribution` scales the member's percentage on top of a scaled salary; the employer's
/// fixed share is not scaled by it.
#[test]
fn scale_contribution_scales_a_percentage_on_top() {
    let projection =
        run(&ledger(), &percent_plan(0.0, vec![halve_salary(), scale_pension(0.5)])).expect("the plan runs");

    // Salary 20,000. The member pays 8% × 0.5 × 20,000 = 800; the employer 5% × 20,000 = 1,000.
    // Relief 20% × 800 = 160, so tax is 2,000 − 160 = 1,840.
    let p0 = &projection.periods[0];
    assert_close(p0.contributions - p0.employer, 800.0, "the member's scaled 8%");
    assert_close(p0.employer, 1_000.0, "the employer's 5%, unscaled");
    assert_close(p0.taxes, 1_840.0, "tax after 160 of relief");
}

/// A pause (factor 0) stops the member's contribution and the match; the employer's fixed share
/// goes on (rule 15: the factor is never silently ignored).
#[test]
fn a_contribution_pause_stops_the_member_and_the_match() {
    let projection = run(&FlatPack::new(), &percent_plan(0.05, vec![scale_pension(0.0)])).expect("the plan runs");

    // The member pays 8% × 40,000 × 0 = 0, so the match (half of up to 5%) is 0. The fixed share
    // is 5% × 40,000 = 2,000.
    let p0 = &projection.periods[0];
    assert_close(p0.contributions - p0.employer, 0.0, "the member pauses");
    assert_close(p0.employer, 2_000.0, "only the fixed share");
}

/// A `PackMaximum` rule into a pension with a match of half the member's percentage up to 5%, on a
/// salary of 40,000, starting at `start`, with `effects` from the plan's start (#69).
fn pack_maximum_plan(start: StreamBoundary, effects: Vec<Effect>) -> Plan {
    let mut plan = percent_plan(0.05, effects);
    if let Some(pension) = plan.accounts.first_mut() {
        pension.policy.employer = Some(EmployerRule {
            fixed_percent: 0.0,
            tiers: vec![MatchTier { employee_percent: 0.05, match_percent: 0.5 }],
        });
        pension.policy.contributions = vec![Contribution {
            id: "most".into(),
            name: "most".into(),
            rule: ContributionRule::PackMaximum,
            start,
            end: StreamBoundary::PlanEnd,
        }];
    }
    plan
}

fn member(s: &PeriodSnapshot) -> f64 {
    s.contributions - s.employer
}

/// `PackMaximum` asks the pack for the member's maximum (the flat pack: the owner's earnings) and
/// treats it as the member's amount: it lands, the match follows it, a pause stops it and a rule
/// that starts mid-year asks for less (#69).
#[test]
fn a_pack_maximum_rule_pays_in_the_pack_s_maximum_like_any_other_amount() {
    let pack = FlatPack::new();
    let whole = run(&pack, &pack_maximum_plan(StreamBoundary::PlanStart, vec![])).expect("the plan runs");
    let p0 = &whole.periods[0];
    assert!(member(p0) > 0.0, "the member pays in");
    assert!(p0.balances["pension"] > 0.0, "and it lands");
    assert!(p0.employer > 0.0, "the match follows the member's amount");
    assert!(!codes(&whole).contains(&"contribution.pack_maximum_unsupported"));

    let paused = run(&pack, &pack_maximum_plan(StreamBoundary::PlanStart, vec![scale_pension(0.0)])).expect("runs");
    assert_eq!(member(&paused.periods[0]), 0.0, "a pause stops it");
    assert_eq!(paused.periods[0].employer, 0.0, "and the match");

    let later = run(&pack, &pack_maximum_plan(StreamBoundary::Date(ym(2026, 7)), vec![])).expect("the plan runs");
    let part = member(&later.periods[0]);
    assert!(part > 0.0 && part < member(p0), "half a year asks for less: {part} of {}", member(p0));
}

/// The pack is asked for the whole period's maximum and the core prorates it once: with a pack
/// whose maximum follows the length of `months`, a rule from July pays half a whole-year rule,
/// whether or not another rule on the account runs all year (#69, the Orchestrator's ruling).
#[test]
fn a_pack_maximum_from_mid_year_pays_half_whatever_else_the_account_has() {
    let pack = with_knobs(Knobs { per_month: Some(1_000.0), ..Knobs::default() });
    let paid = |start: StreamBoundary, other: bool| {
        let mut plan = pack_maximum_plan(start, vec![]);
        if let Some(pension) = plan.accounts.first_mut() {
            pension.policy.employer = None;
            if other {
                pension.policy.contributions.push(flat_contribution(1_200.0, StreamBoundary::PlanEnd));
            }
        }
        let projection = run(&pack, &plan).expect("the plan runs");
        member(&projection.periods[0])
    };
    for other in [false, true] {
        let base =
            if other { paid(StreamBoundary::PlanStart, true) - paid(StreamBoundary::PlanStart, false) } else { 0.0 };
        let whole = paid(StreamBoundary::PlanStart, other) - base;
        let half = paid(StreamBoundary::Date(ym(2026, 7)), other) - base;
        assert!(whole > 0.0);
        assert_close(half, whole / 2.0, if other { "with a flat rule beside it" } else { "alone" });
    }
}

/// A pack with no maximum for the account says so, once, and the rule pays nothing (R5).
#[test]
fn a_pack_maximum_the_pack_cannot_give_is_a_warning_not_a_contribution() {
    let projection = run(&ledger(), &pack_maximum_plan(StreamBoundary::PlanStart, vec![])).expect("the plan runs");
    let unsupported = codes(&projection).iter().filter(|c| **c == "contribution.pack_maximum_unsupported").count();
    assert_eq!(unsupported, 1, "once for the account, not once a period");
    assert!(projection.periods.len() > 1);
    assert_eq!(member(&projection.periods[0]), 0.0);
}

/// An owner past retirement gets no employer share, even with earnings from a bridge job (ported
/// from eelozano's `prorate(owner) <= 0`).
#[test]
fn no_employer_share_after_retirement() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2027, 1), 70)]);
    let mut pension = account("pension", "a", PRETAX, 0.0, None, AllocationRef::FixedRate(0.0));
    pension.policy.employer = Some(EmployerRule { fixed_percent: 0.05, tiers: vec![] });
    plan.accounts.push(pension);
    plan.streams.push(salary("a", 40_000.0, StreamBoundary::AtRetirement("a".into())));
    let mut bridge = salary("a", 20_000.0, StreamBoundary::PlanEnd);
    bridge.id = "bridge".into();
    bridge.start = StreamBoundary::AtRetirement("a".into());
    plan.streams.push(bridge);
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // 2026, working: 5% × 40,000 = 2,000. 2027, retired with 20,000 from the bridge job: nothing.
    assert_close(projection.periods[0].employer, 2_000.0, "while working");
    assert_close(projection.periods[1].income_by_stream["bridge"], 20_000.0, "the bridge job pays");
    assert_close(projection.periods[1].employer, 0.0, "after retirement");
}

fn home(id: &str, usage: PropertyUse, owners: Vec<(PersonId, f64)>, value: f64, basis: f64) -> Property {
    Property {
        id: id.into(),
        name: id.into(),
        usage,
        owners,
        observations: vec![ValueObservation { as_of: ym(2026, 1), value }],
        cost_basis: Some(basis),
        growth: GrowthRule::None,
        pack: PackData::default(),
    }
}

/// E17: downsizing. The sale of the main home clears its mortgage from the proceeds in step 3,
/// and the purchase is paid from the proceeds in step 7 (C6).
#[test]
fn downsizing_pays_the_purchase_from_the_sale() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.accounts.push(account("cash", "a", CASH, 0.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("wrapper", "a", TAX_FREE, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.properties.push(home("home", PropertyUse::MainHome, vec![("a".into(), 1.0)], 400_000.0, 150_000.0));
    plan.liabilities.push(Liability {
        id: "mortgage".into(),
        name: "mortgage".into(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("a".into(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance: 50_000.0 }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.0 }],
        repayment: Repayment::Payment { monthly: 1_000.0 },
        secured_on: Some("home".into()),
    });
    // 12,500 of salary pays 20% × 2,500 = 500 of tax and leaves the 12,000 of payments.
    plan.streams.push(salary("a", 12_500.0, StreamBoundary::PlanEnd));
    plan.events.push(event(
        "downsize",
        StreamBoundary::Date(ym(2027, 1)),
        vec![
            Effect::SellProperty { property: "home".into(), share: 1.0, costs: 10_000.0, proceeds_to: "cash".into() },
            Effect::BuyProperty {
                property: PlannedProperty {
                    id: "flat".into(),
                    name: "flat".into(),
                    usage: PropertyUse::MainHome,
                    owners: vec![("a".into(), 1.0)],
                    growth: GrowthRule::None,
                    pack: PackData::default(),
                },
                price: 250_000.0,
                costs: 5_000.0,
                from: Some("cash".into()),
                loan: None,
            },
        ],
    ));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // 2026: twelve payments leave 38,000; cash 12,500 − 500 − 12,000 = 0.
    // January 2027: the payment leaves 37,000, which the sale clears. Net proceeds
    // 400,000 − 10,000 − 37,000 = 353,000 land in cash in step 3; a main home has no taxable gain.
    // Step 7 pays 250,000 + 5,000 = 255,000 from cash, leaving 98,000. Settle: 12,500 + 255,000
    // withdrawn − 500 tax − 1,000 payment − 255,000 purchase = 11,000 over, so the wrapper is not
    // touched.
    let p1 = &projection.periods[1];
    assert_close(p1.taxes, 500.0, "no tax on the main home");
    assert_close(withdrawn(p1, "cash"), 255_000.0, "the purchase from the proceeds");
    assert_close(withdrawn(p1, "wrapper"), 0.0, "nothing through the drawdown order");
    assert_close(p1.surplus, 11_000.0, "what is left over");
    assert_close(p1.balances["cash"], 98_000.0, "cash after the move");
    assert_close(p1.balances["wrapper"], 100_000.0, "the wrapper is untouched");
    assert_close(p1.liabilities["mortgage"], 0.0, "the mortgage is cleared");
    assert_close(p1.property["flat"], 250_000.0, "the new home");
    assert_close(p1.property.get("home").copied().unwrap_or(0.0), 0.0, "the old home is gone");
}

/// E18: a second property sold at a gain. The gain joins each owner's income by share, and the
/// tax on it is paid in settle.
#[test]
fn a_second_property_sold_at_a_gain_is_taxed_by_owner_share() {
    let mut plan = plan(
        0.2,
        vec![person("a", date(1960, 6, 15), ym(2026, 1), 75), person("b", date(1961, 6, 15), ym(2026, 1), 75)],
    );
    plan.accounts.push(account("cash", "a", CASH, 0.0, None, AllocationRef::FixedRate(0.0)));
    plan.properties.push(home(
        "rental",
        PropertyUse::Other,
        vec![("a".into(), 0.5), ("b".into(), 0.5)],
        300_000.0,
        200_000.0,
    ));
    plan.events.push(event(
        "sell",
        StreamBoundary::Date(ym(2027, 1)),
        vec![Effect::SellProperty {
            property: "rental".into(),
            share: 1.0,
            costs: 10_000.0,
            proceeds_to: "cash".into(),
        }],
    ));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // 2027: gain 300,000 − 10,000 − 200,000 = 90,000, 45,000 each. Tax each
    // 20% × (45,000 − 10,000) = 7,000, 14,000 in all. Proceeds 290,000 land in cash; settle
    // draws the 14,000 of tax from it, untaxed, leaving 276,000.
    let p1 = &projection.periods[1];
    let base = |who: &str| p1.tax_lines.iter().find(|l| l.person.as_deref() == Some(who)).map(|l| l.base);
    assert_eq!((base("a"), base("b")), (Some(45_000.0), Some(45_000.0)), "the gain by owner share");
    assert_close(p1.taxes, 14_000.0, "tax on the gain");
    assert_close(withdrawn(p1, "cash"), 14_000.0, "the tax paid in settle");
    assert_close(p1.balances["cash"], 276_000.0, "cash after tax");
}

// ---------------------------------------------------------------------------------------------
// Annuities, debts, conversions and the other pack hooks (review of #48)
// ---------------------------------------------------------------------------------------------

fn annuity_plan(amount: AnnuityAmount) -> Plan {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.annuities.push(AnnuityEvent {
        from: "pension".into(),
        when: StreamBoundary::Date(ym(2026, 3)),
        amount,
        tax_free_first: false,
        rate: 0.05,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    });
    plan
}

fn annuities_from_pretax(premium: f64, cash: f64) -> Ledger {
    with_knobs(Knobs { annuity: Some((premium, cash)), ..Knobs::default() })
}

/// An annuity bought in March pays from April, so for the nine months left in its period.
#[test]
fn an_annuity_bought_mid_period_pays_for_the_rest_of_it() {
    let projection =
        run(&annuities_from_pretax(1.0, 0.0), &annuity_plan(AnnuityAmount::Share(1.0))).expect("the plan runs");

    // 100,000 at 5% is 5,000 a year. Bought in March 2026, it pays April to December:
    // 5,000 × 9/12 = 3,750. In 2027 it pays the whole 5,000. The pension is spent on it.
    let p0 = &projection.periods[0];
    assert_close(p0.income_by_stream["annuity.pension.0"], 3_750.0, "April to December");
    assert_close(p0.balances["pension"], 0.0, "the premium");
    assert_close(projection.periods[1].income_by_stream["annuity.pension.0"], 5_000.0, "a whole year");
    assert!(projection.streams.iter().any(|s| s.id == "annuity.pension.0"), "the line is listed");
}

/// A pack value or an amount that is not a number refuses the purchase with a warning; nothing
/// panics (R19) and no balance becomes NaN.
#[test]
fn hostile_annuity_values_are_refused_without_a_panic() {
    let cases = [
        ((f64::NAN, 0.0), AnnuityAmount::Share(1.0)),
        ((1.0, f64::NAN), AnnuityAmount::Share(1.0)),
        ((f64::INFINITY, 0.0), AnnuityAmount::Share(1.0)),
        ((0.5, f64::NEG_INFINITY), AnnuityAmount::Share(1.0)),
        ((1.0, 0.0), AnnuityAmount::Share(f64::NAN)),
        ((1.0, 0.0), AnnuityAmount::Share(f64::NEG_INFINITY)),
        ((1.0, 0.0), AnnuityAmount::Fixed(f64::INFINITY)),
    ];
    for ((premium, cash), amount) in cases {
        let label = format!("premium {premium}, cash {cash}, amount {amount:?}");
        let projection = run(&annuities_from_pretax(premium, cash), &annuity_plan(amount)).expect("the plan runs");
        assert!(codes(&projection).contains(&"annuity.non_finite"), "{label}: {:?}", codes(&projection));
        for s in &projection.periods {
            assert!(s.balances.values().all(|b| b.is_finite()), "{label}: {:?}", s.balances);
        }
    }
}

/// Each purchase the run makes is recorded, and its pot after is its pot before less what it used:
/// the premium and the tax-free cash taken with it (#203). A purchase used something buys income.
#[test]
fn a_recorded_purchase_takes_what_it_used_from_its_pot_and_buys_income() {
    for (premium, cash) in [(1.0, 0.0), (0.75, 0.25)] {
        for amount in [AnnuityAmount::Share(1.0), AnnuityAmount::Share(0.4), AnnuityAmount::Fixed(30_000.0)] {
            let label = format!("premium {premium}, cash {cash}, amount {amount:?}");
            let plan = annuity_plan(amount);
            let projection = run(&annuities_from_pretax(premium, cash), &plan).expect("the plan runs");
            assert_eq!(projection.annuity_purchases.len(), plan.annuities.len(), "{label}: one row per purchase");
            for a in &projection.annuity_purchases {
                let used = a.premium + a.tax_free_cash;
                assert!(used > 0.0, "{label}: {a:?}");
                assert!((a.pot_before - used - a.pot_after).abs() < 1e-6, "{label}: {a:?}");
                assert!(a.pot_after < a.pot_before, "{label}: {a:?}");
                assert!(a.annual_income > 0.0, "{label}: {a:?}");
                assert!(a.tax_free_cash <= used, "{label}: {a:?}");
            }
        }
    }
}

/// A purchase that is refused, or whose amount comes to nothing, is not recorded; its warning or
/// its silence says so (#203).
#[test]
fn a_refused_or_empty_purchase_is_not_recorded() {
    // No knobs: the ledger allows no annuity source, so the pension can't buy one.
    let refused = run(&with_knobs(Knobs::default()), &annuity_plan(AnnuityAmount::Share(1.0))).expect("the plan runs");
    assert!(codes(&refused).contains(&"annuity_source_not_allowed"), "{:?}", codes(&refused));
    assert!(refused.annuity_purchases.is_empty(), "{:?}", refused.annuity_purchases);

    let empty = run(&annuities_from_pretax(1.0, 0.0), &annuity_plan(AnnuityAmount::Fixed(0.0))).expect("the plan runs");
    assert!(empty.annuity_purchases.is_empty(), "{:?}", empty.annuity_purchases);

    let hostile =
        run(&annuities_from_pretax(f64::NAN, 0.0), &annuity_plan(AnnuityAmount::Share(1.0))).expect("the plan runs");
    assert!(hostile.annuity_purchases.is_empty(), "{:?}", hostile.annuity_purchases);
}

/// A back-test cohort keeps only the purchases made in the years its history covers, as it keeps
/// only those years' periods (#203): one bought after them is not reported as made.
#[test]
fn a_cohort_keeps_only_the_purchases_in_the_years_it_covers() {
    use retirecraft_core::historical::{HistoricalYear, History, backtest_cohort};
    let mut plan = annuity_plan(AnnuityAmount::Share(1.0));
    plan.annuities[0].when = StreamBoundary::Date(ym(2027, 3));
    let pack = annuities_from_pretax(1.0, 0.0);
    let cohort = |years: i32| {
        let flat = (2000..2000 + years).map(|year| HistoricalYear { year, stocks: 0.0, bonds: 0.0, inflation: 0.0 });
        let history = History::new("a test file", flat.collect()).expect("a valid series");
        backtest_cohort(&plan, &pack, &figures(&pack), &history, StrategyRates::default(), 2000)
            .expect("runs")
            .expect("2000 is in the history")
    };
    let whole = cohort(10);
    assert!(!whole.projection.annuity_purchases.is_empty(), "the purchase is made in a covered year");
    let short = cohort(1);
    assert_eq!(short.projection.periods.len(), 1);
    assert!(short.projection.annuity_purchases.is_empty(), "{:?}", short.projection.annuity_purchases);
}

fn cash_and(plan: &mut Plan) {
    plan.accounts.push(account("cash", "a", CASH, 100_000.0, None, AllocationRef::FixedRate(0.0)));
}

fn windfall_at(id: &str, start: StreamBoundary) -> Event {
    event(
        id,
        start,
        vec![Effect::LumpSum {
            direction: StreamDirection::Income,
            amount: 1_000.0,
            real: false,
            character: Character::Windfall,
            account: None,
            counterparty: None,
        }],
    )
}

fn zero_rate_debt(id: &str, balance: f64, monthly: f64) -> Liability {
    Liability {
        id: id.into(),
        name: id.into(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("a".into(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.0 }],
        repayment: Repayment::Payment { monthly },
        secured_on: None,
    }
}

/// An event anchored on the clearing of a loan that a purchase starts: the loan has no schedule
/// until the purchase is placed, so the dates take more than one round to settle.
#[test]
fn an_event_can_wait_for_a_loan_a_purchase_starts() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    cash_and(&mut plan);
    plan.events.push(event(
        "buy",
        StreamBoundary::Date(ym(2027, 1)),
        vec![Effect::BuyProperty {
            property: PlannedProperty {
                id: "flat".into(),
                name: "flat".into(),
                usage: PropertyUse::MainHome,
                owners: vec![("a".into(), 1.0)],
                growth: GrowthRule::None,
                pack: PackData::default(),
            },
            price: 50_000.0,
            costs: 0.0,
            from: Some("cash".into()),
            loan: Some(PlannedLoan {
                id: "loan".into(),
                name: "loan".into(),
                amount: 24_000.0,
                annual_rate: 0.0,
                repayment: Repayment::Payment { monthly: 1_000.0 },
            }),
        }],
    ));
    plan.events.push(windfall_at("paid-off", StreamBoundary::DebtCleared("loan".into())));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // The loan starts in January 2027 with its first payment that month: 24 payments of 1,000 clear
    // it in December 2028, so the windfall lands in 2028, period 2, and nowhere else.
    let paid: Vec<f64> =
        projection.periods.iter().map(|s| s.income_by_stream.get("paid-off").copied().unwrap_or(0.0)).collect();
    assert_eq!(paid.get(..4), Some(&[0.0, 0.0, 1_000.0, 0.0][..]), "{paid:?}");
}

/// A debt whose payments never clear it in the plan, cleared by a dated overpayment: an event
/// anchored on its clearing lands in the overpayment's month.
#[test]
fn an_event_can_wait_for_a_debt_an_overpayment_clears() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    cash_and(&mut plan);
    // 100 a month on 60,000 takes 600 months, long after the plan.
    plan.liabilities.push(zero_rate_debt("mortgage", 60_000.0, 100.0));
    plan.events.push(event(
        "clear",
        StreamBoundary::Date(ym(2027, 3)),
        vec![Effect::Overpay {
            liability: "mortgage".into(),
            amount: Overpayment::ClearInFull,
            from: Some("cash".into()),
        }],
    ));
    plan.events.push(windfall_at("free", StreamBoundary::DebtCleared("mortgage".into())));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // Cleared in March 2027, so the windfall is in 2027, period 1.
    let p1 = &projection.periods[1];
    assert_close(p1.income_by_stream.get("free").copied().unwrap_or(0.0), 1_000.0, "the windfall");
    assert_close(p1.liabilities["mortgage"], 0.0, "cleared");
    assert!(!projection.periods[0].income_by_stream.contains_key("free"), "not before");
}

/// With no overpayment the same debt never clears, and what is anchored on it is still refused
/// once the dates have settled.
#[test]
fn an_event_anchored_on_a_debt_that_never_clears_is_refused() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 70)]);
    cash_and(&mut plan);
    plan.liabilities.push(zero_rate_debt("mortgage", 60_000.0, 100.0));
    plan.events.push(windfall_at("free", StreamBoundary::DebtCleared("mortgage".into())));
    let issues = run(&FlatPack::new(), &plan).err().unwrap_or_default();
    assert!(issues.iter().any(|i| i.code == "debt_not_cleared"), "{issues:?}");
}

/// Nobody pays a debt after the last death: the final period charges only the months before the
/// plan's end, though the period runs to the end of its fiscal year.
#[test]
fn debt_payments_stop_at_the_end_of_the_plan() {
    // Born February 1960, dies at 67 in February 2027: the plan ends in March 2027.
    let mut plan = plan(0.2, vec![person("a", date(1960, 2, 15), ym(2026, 1), 67)]);
    cash_and(&mut plan);
    plan.liabilities.push(zero_rate_debt("mortgage", 60_000.0, 1_000.0));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // 2026 pays twelve months; 2027 pays January and February only.
    assert_close(projection.periods[0].expenses_by_stream["mortgage"], 12_000.0, "a whole year");
    assert_close(projection.periods[1].expenses_by_stream["mortgage"], 2_000.0, "two months");
    // The balance stops with the payments: 60,000 − 12,000 − 2,000 = 46,000 owed at the end, not
    // the 36,000 a full year of 2027 payments would leave.
    assert_close(projection.periods[1].liabilities["mortgage"], 46_000.0, "the balance at the end");
}

/// A spread converts pro rata on time across exactly its years from its start, so one that starts
/// mid-year ends mid-year and adds up to its total. A conversion that ends before it starts is
/// reported.
#[test]
fn a_spread_conversion_is_pro_rata_over_its_years() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 7), 75)]);
    plan.start = ym(2026, 7);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("wrapper", "a", TAX_FREE, 0.0, None, AllocationRef::FixedRate(0.0)));
    let conversion = |rule, start, end| ConversionPolicy {
        from: "pension".into(),
        to: "wrapper".into(),
        rule,
        start,
        end,
        pay_tax_from: None,
    };
    plan.conversions.push(conversion(
        ConversionRule::Spread { total: 30_000.0, years: 3 },
        StreamBoundary::PlanStart,
        StreamBoundary::PlanEnd,
    ));
    plan.conversions.push(conversion(
        ConversionRule::Fixed { amount: 1.0, growth: GrowthRule::None },
        StreamBoundary::Date(ym(2028, 1)),
        StreamBoundary::Date(ym(2027, 1)),
    ));
    let projection = run(&FlatPack::new(), &plan).expect("the plan runs");

    // The yearly slice is 30,000 / 3 = 10,000 over July 2026 to June 2029. July to December 2026
    // is half a year: 5,000. Then 10,000 in 2027 and 2028, January to June 2029 is 5,000, and
    // nothing after.
    let converted: Vec<f64> = projection.periods.iter().map(|s| s.converted).collect();
    for (got, want) in converted.iter().zip([5_000.0, 10_000.0, 10_000.0, 5_000.0, 0.0]) {
        assert_close(*got, want, &format!("{converted:?}"));
    }
    assert_close(converted.iter().sum(), 30_000.0, "the spread adds up to its total");
    assert!(codes(&projection).contains(&"conversion_ends_before_start"), "{:?}", codes(&projection));
}

/// A phase that starts when the pack opens an account kind starts in the first month `access`
/// says every account of the kind is open.
#[test]
fn a_phase_starts_when_access_opens() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 75)]);
    cash_and(&mut plan);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.streams.push(spending(20_000.0));
    let phase = |id: &str, start, from: &str| DrawdownPhase {
        id: id.into(),
        name: id.into(),
        start,
        rule: PhaseRule::Stack,
        stack: vec![StackEntry { source: StackSource::Account(from.into()), floor: 0.0 }],
    };
    plan.drawdown = DrawdownPolicy::Phased(vec![
        phase("early", PhaseStart::Boundary(StreamBoundary::PlanStart), "cash"),
        phase("late", PhaseStart::AccessOpens(PRETAX.into()), "pension"),
    ]);
    let pack = with_knobs(Knobs { pretax_opens: Some(ym(2028, 1)), ..Knobs::default() });
    let projection = run(&pack, &plan).expect("the plan runs");

    // The pension opens in January 2028, the start of period 2.
    let phases: Vec<Option<&str>> = projection.periods.iter().take(3).map(|s| s.drawdown_phase.as_deref()).collect();
    assert_eq!(phases, [Some("early"), Some("early"), Some("late")]);
    assert!(withdrawn(&projection.periods[1], "pension") == 0.0, "closed in 2027");
    let p2 = &projection.periods[2];
    assert!(withdrawn(p2, "pension") > 0.0 && withdrawn(p2, "cash") == 0.0, "{:?}", p2.withdrawals);
}

/// An entitlement lump sum is characterised by the pack, taxed, and listed under its id.
#[test]
fn an_entitlement_lump_is_income_in_its_month() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 75)]);
    cash_and(&mut plan);
    let pack = with_knobs(Knobs { lump: Some((ym(2027, 5), "a", 12_000.0)), ..Knobs::default() });
    let projection = run(&pack, &plan).expect("the plan runs");

    // 12,000 in May 2027, taxed by the flat pack: 20% × (12,000 − 10,000) = 400.
    let p1 = &projection.periods[1];
    assert_close(p1.income_by_stream["ent"], 12_000.0, "the lump");
    assert_close(p1.taxes, 400.0, "its tax");
    assert!(!projection.periods[0].income_by_stream.contains_key("ent"), "only in its period");
    assert!(projection.streams.iter().any(|s| s.id == "ent"), "the line is listed");
}

/// A required withdrawal nobody needs is reinvested, even with the sweep off.
#[test]
fn a_required_withdrawal_is_reinvested() {
    let mut plan = plan(0.2, vec![person("a", date(1960, 6, 15), ym(2026, 1), 75)]);
    plan.accounts.push(account("pension", "a", PRETAX, 100_000.0, None, AllocationRef::FixedRate(0.0)));
    plan.accounts.push(account("taxable", "a", TAXABLE, 0.0, Some(0.0), AllocationRef::FixedRate(0.0)));
    let pack = with_knobs(Knobs { required: 0.05, ..Knobs::default() });
    let projection = run(&pack, &plan).expect("the plan runs");

    // 5% of 100,000 = 5,000 must come out. It is under the band, so untaxed, and nothing is spent:
    // all 5,000 is surplus and goes to the taxable account.
    let p0 = &projection.periods[0];
    assert_close(p0.required_withdrawals, 5_000.0, "required");
    assert_close(p0.surplus, 5_000.0, "surplus");
    assert_close(p0.balances["taxable"], 5_000.0, "reinvested");
    assert_close(p0.balances["pension"], 95_000.0, "the pension");
}

/// The invariant plan's household with events, debts, a sale netted against an interest-only
/// balloon, a conversion that pays its tax from cash, and an annuity with tax-free cash.
fn busy_plan(inflation: f64) -> Plan {
    let mut plan = invariant_plan(inflation, false, 60_000.0);
    plan.accounts.push(account("a_cash", "a", CASH, 50_000.0, None, AllocationRef::FixedRate(0.01)));
    plan.accounts.push(account("a_wrapper", "a", TAX_FREE, 0.0, None, AllocationRef::Moderate));
    plan.properties.push(home("rental", PropertyUse::Other, vec![("a".into(), 1.0)], 250_000.0, 150_000.0));
    plan.properties.push(home(
        "home",
        PropertyUse::MainHome,
        vec![("a".into(), 0.5), ("b".into(), 0.5)],
        400_000.0,
        200_000.0,
    ));
    plan.liabilities.push(Liability {
        id: "io".into(),
        name: "io".into(),
        kind: LiabilityKind::Loan,
        owners: vec![("a".into(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance: 100_000.0 }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.04 }],
        repayment: Repayment::InterestOnly { ends: ym(2030, 6) },
        secured_on: Some("rental".into()),
    });
    let mut mortgage = zero_rate_debt("mortgage", 80_000.0, 800.0);
    mortgage.rate = vec![RateStep { from: ym(2026, 1), annual_rate: 0.03 }];
    mortgage.secured_on = Some("home".into());
    plan.liabilities.push(mortgage);
    plan.events.push(event(
        "sell",
        StreamBoundary::Date(ym(2030, 6)),
        vec![Effect::SellProperty {
            property: "rental".into(),
            share: 1.0,
            costs: 5_000.0,
            proceeds_to: "a_cash".into(),
        }],
    ));
    let mut uni = event(
        "uni",
        StreamBoundary::Date(ym(2027, 9)),
        vec![Effect::Flow {
            direction: StreamDirection::Expense,
            annual_amount: 10_000.0,
            growth: GrowthRule::None,
            class: SpendingClass::Essential,
            character: Character::Earnings,
            counterparty: None,
        }],
    );
    uni.end = Some(EventEnd::For { months: 36 });
    plan.events.push(uni);
    let lump = |direction, amount, character, account: &str| Effect::LumpSum {
        direction,
        amount,
        real: false,
        character,
        account: Some(account.into()),
        counterparty: None,
    };
    plan.events.push(event(
        "gift",
        StreamBoundary::Date(ym(2029, 1)),
        vec![lump(StreamDirection::Expense, 20_000.0, Character::Earnings, "a_cash")],
    ));
    plan.events.push(event(
        "inherit",
        StreamBoundary::Date(ym(2028, 6)),
        vec![lump(StreamDirection::Income, 50_000.0, Character::Windfall, "a_invest")],
    ));
    plan.conversions.push(ConversionPolicy {
        from: "a_pension".into(),
        to: "a_wrapper".into(),
        rule: ConversionRule::Fixed { amount: 15_000.0, growth: GrowthRule::None },
        start: StreamBoundary::Date(ym(2028, 1)),
        end: StreamBoundary::Date(ym(2031, 1)),
        pay_tax_from: Some("a_cash".into()),
    });
    plan.annuities.push(AnnuityEvent {
        from: "a_pension".into(),
        when: StreamBoundary::Date(ym(2029, 4)),
        amount: AnnuityAmount::Share(0.3),
        tax_free_first: true,
        rate: 0.06,
        escalation: Escalation::Inflation,
        survivor: Some(("b".into(), 0.5)),
        guarantee_years: Some(5),
    });
    plan
}

#[test]
fn invariants_hold_with_events_debts_conversions_and_annuities() {
    let pack = annuities_from_pretax(0.75, 0.25);
    for inflation in [0.0, 0.025] {
        for rate in [0.05, -0.2] {
            let label = format!("busy plan, inflation {inflation}, return {rate}");
            let projection = run_on(&pack, &busy_plan(inflation), tiers(rate)).expect("the plan runs");
            let found = codes(&projection);
            for refused in ["annuity_refused", "conversion_not_allowed", "conversion_refused", "unknown_account"] {
                assert!(!found.contains(&refused), "{label}: {found:?}");
            }
            assert!(projection.periods.iter().any(|s| s.converted > 0.0), "{label}: a conversion ran");
            assert!(
                projection.periods.iter().any(|s| s.income_by_stream.keys().any(|k| k.starts_with("annuity."))),
                "{label}: the annuity pays"
            );
            for s in &projection.periods {
                check_period(s, inflation, &label);
            }
        }
    }
}
