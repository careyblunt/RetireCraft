//! Builders shared by the Monte Carlo, spending-rule and back-test tests (#33): small flat-pack
//! plans, a table of returns written by hand, and the prepared run of a plan.
//!
//! The flat pack is run at a tax rate of zero, so a withdrawal costs exactly its amount and every
//! expected figure in those tests is simple arithmetic worked in the test itself (R21).

use retirecraft_core::FiguresTimeline;
use retirecraft_core::model::account::{Account, AccountPolicy, AllocationRef, Observation, ObservationSource, Role};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, RunKind, StrategyRates,
};
use retirecraft_core::model::drawdown::DrawdownPolicy;
use retirecraft_core::model::household::{DisplayPrefs, JurisRef, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::plan::{Plan, PlanAccount, PlanPerson};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
};
use retirecraft_core::returns::{ReturnModel, StochasticReturns};
use retirecraft_core::sim::{PreparedRun, prepare_run};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{Character, Date, Jurisdiction, PackData, YearMonth};
use retirecraft_flat::FlatPack;
use retirecraft_flat::kinds::TAX_FREE;
use serde_json::json;

pub fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// Every tier returns the same rate in period `n`: `rates[n]`, and zero past the end. The same on
/// every path.
pub struct Table(pub Vec<f64>);

impl ReturnModel for Table {
    fn returns_for(&self, period: usize, _path: u64) -> StrategyRates {
        let r = self.0.get(period).copied().unwrap_or(0.0);
        StrategyRates { very_aggressive: r, aggressive: r, moderate: r, conservative: r, very_conservative: r }
    }
}

pub fn tiers(v: f64) -> StrategyRates {
    StrategyRates { very_aggressive: v, aggressive: v, moderate: v, conservative: v, very_conservative: v }
}

pub fn expense(id: &str, annual: f64, class: SpendingClass) -> CashFlowStream {
    CashFlowStream {
        id: id.into(),
        name: id.into(),
        owner: None,
        direction: StreamDirection::Expense,
        annual_amount: annual,
        start: StreamBoundary::PlanStart,
        end: StreamBoundary::PlanEnd,
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::Earnings,
        class,
    }
}

/// One person born in December 1965 who retires in `retirement` and dies at `life_expectancy_age`,
/// from January 2026 on a January fiscal year with no inflation and a flat tax rate of zero. Year
/// `n` of the plan is 2026 + `n`, and a death at 64 makes four periods.
pub fn plan(retirement: YearMonth, life_expectancy_age: u8, balance: f64, allocation: AllocationRef) -> Plan {
    Plan {
        household: "h".into(),
        scenario: "s".into(),
        name: "s".into(),
        sample: false,
        jurisdiction: JurisRef { pack: "flat".into(), region: None },
        currency: "XXX".into(),
        start: ym(2026, 1),
        people: vec![PlanPerson {
            person: Person {
                id: "p".into(),
                name: "p".into(),
                birth: Date { year: 1965, month: 12, day: 15 },
                pack: PackData::default(),
            },
            policy: PersonPolicy { retirement, life_expectancy_age },
        }],
        dependants: vec![],
        accounts: vec![PlanAccount {
            account: Account {
                id: "savings".into(),
                owner: "p".into(),
                name: "savings".into(),
                kind: TAX_FREE.into(),
                role: Role::TaxFreeWrapper,
                fee: 0.0,
                allocation,
                observations: vec![Observation {
                    as_of: ym(2026, 1),
                    balance,
                    cost_basis: None,
                    source: ObservationSource::Manual,
                }],
                pack: PackData::default(),
            },
            policy: AccountPolicy::default(),
        }],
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
        pack: PackData(json!({ "rate": 0.0 })),
        display: DisplayPrefs::default(),
    }
}

/// Four periods (2026 to 2029), 100,000 in the account at the moderate tier, retired from the
/// start, spending 10,000 a year that cannot be cut and 10,000 that can.
pub fn four_years() -> Plan {
    let mut plan = plan(ym(2026, 1), 64, 100_000.0, AllocationRef::Moderate);
    plan.streams.push(expense("essential", 10_000.0, SpendingClass::Essential));
    plan.streams.push(expense("discretionary", 10_000.0, SpendingClass::Discretionary));
    plan
}

/// Twenty-four periods (2026 to 2049) with returns that vary by path: 600,000 at the aggressive
/// tier, spending 30,000 that cannot be cut and 15,000 that can.
pub fn long_plan() -> Plan {
    let mut plan = plan(ym(2026, 1), 88, 600_000.0, AllocationRef::Aggressive);
    plan.streams.push(expense("essential", 30_000.0, SpendingClass::Essential));
    plan.streams.push(expense("discretionary", 15_000.0, SpendingClass::Discretionary));
    plan.assumptions.returns = tiers(0.06).into();
    plan.assumptions.volatility = tiers(0.15).into();
    plan
}

pub fn stochastic(plan: &Plan, seed: u64) -> StochasticReturns {
    let a = plan.resolve_assumptions(RunKind::MonteCarlo).expect("every assumption entered");
    StochasticReturns::new(&a.returns, &a.volatility, a.shape, &a.correlation, seed).expect("a valid correlation")
}

pub fn figures(pack: &dyn Jurisdiction) -> FiguresTimeline {
    let source = pack.figures();
    let known = source.built_in_years().iter().filter_map(|y| source.built_in(*y).map(|f| (*y, f))).collect();
    FiguresTimeline { known, scheduled: Vec::new(), edited: false, later_years: source.later_years() }
}

pub fn prices(plan: &Plan) -> PriceLevel {
    PriceLevel::Constant(plan.assumptions.inflation.expect("inflation entered"))
}

pub fn prepared(plan: &Plan) -> PreparedRun {
    let pack = FlatPack::new();
    prepare_run(plan, &pack, &figures(&pack), &prices(plan)).expect("the plan prepares")
}

pub fn pool(threads: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("a thread pool")
}

pub fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0)
}
