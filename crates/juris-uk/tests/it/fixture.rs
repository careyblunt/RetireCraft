//! Shared builders: a UK plan, the pack's own figures, and rules prepared from them. Every person
//! and amount here is invented.

use retirecraft_core::model::account::{Account, AccountPolicy, AllocationRef, Observation, ObservationSource, Role};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
use retirecraft_core::model::household::{DisplayPrefs, Entitlement, EntitlementPolicy, JurisRef, PersonPolicy};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::plan::{Plan, PlanAccount, PlanEntitlement, PlanPerson};
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{Date, FigureOverrides, FiguresTimeline, Jurisdiction, PackData, YearMonth, figures_timeline};
use retirecraft_juris_uk::UkPack;
use serde_json::{Value, json};

pub const START: YearMonth = YearMonth { year: 2026, month: 4 };

pub fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

pub fn person(id: &str, birth: Date) -> PlanPerson {
    PlanPerson {
        person: Person { id: id.to_owned(), name: id.to_owned(), birth, pack: PackData::default() },
        policy: PersonPolicy { retirement: YearMonth { year: 2030, month: 4 }, life_expectancy_age: 90 },
    }
}

pub fn account(id: &str, owner: &str, kind: &str, role: Role, pack: Value, policy: Value) -> PlanAccount {
    PlanAccount {
        account: Account {
            id: id.to_owned(),
            owner: owner.to_owned(),
            name: id.to_owned(),
            kind: kind.to_owned(),
            role,
            fee: 0.0,
            allocation: AllocationRef::Moderate,
            observations: vec![Observation {
                as_of: START,
                balance: 100_000.0,
                cost_basis: None,
                source: ObservationSource::Manual,
            }],
            pack: PackData(pack),
        },
        policy: AccountPolicy { pack: PackData(policy), ..AccountPolicy::default() },
    }
}

pub fn workplace_pension(id: &str, owner: &str) -> PlanAccount {
    account(
        id,
        owner,
        "uk.dc_workplace",
        Role::PreTaxPension,
        json!({ "relief": "relief_at_source" }),
        json!({ "access_method": "drawdown" }),
    )
}

pub fn state_pension(owner: &str) -> PlanEntitlement {
    PlanEntitlement {
        entitlement: Entitlement {
            id: format!("sp-{owner}"),
            owner: owner.to_owned(),
            name: "State Pension".to_owned(),
            kind: "uk.state_pension".to_owned(),
            pack: PackData(json!({ "basis": "forecast", "weekly_forecast": 200.0 })),
        },
        policy: EntitlementPolicy { pack: PackData(json!({ "uprating": "prices" })) },
    }
}

/// A plan in `region` for the people given.
pub fn plan(region: Option<&str>, people: Vec<PlanPerson>) -> Plan {
    Plan {
        household: "h".to_owned(),
        scenario: "s".to_owned(),
        name: "test".to_owned(),
        sample: false,
        jurisdiction: JurisRef { pack: "uk".to_owned(), region: region.map(str::to_owned) },
        currency: "GBP".to_owned(),
        start: START,
        people,
        dependants: Vec::new(),
        accounts: Vec::new(),
        liabilities: Vec::new(),
        properties: Vec::new(),
        entitlements: Vec::new(),
        streams: Vec::new(),
        events: Vec::new(),
        assumptions: Assumptions {
            inflation: Some(0.02),
            returns: StrategyRates::default().into(),
            volatility: StrategyRates::default().into(),
            shape: ReturnShape::default(),
            deterministic_rate: DeterministicRate::default(),
            correlation: Some(Correlation::Uniform(1.0)),
            sweep_surplus_from: None,
            reinvest_into: None,
            survivor_expense_factor: Some(1.0),
            sources: AssumptionSources::entered(),
        },
        drawdown: Default::default(),
        moves: Vec::new(),
        annuities: Vec::new(),
        conversions: Vec::new(),
        spending_rule: SpendingRule::None,
        stress: Vec::new(),
        pack: PackData::default(),
        display: DisplayPrefs::default(),
    }
}

/// The pack's built-in figures with no overrides, as `ops` builds them. Helpers cannot use
/// `expect` outside a `#[test]` function, so a refusal fails the assertion and the fallback below
/// it is never used.
pub fn figures(pack: &UkPack) -> FiguresTimeline {
    match figures_timeline(pack.figures(), &FigureOverrides::default()) {
        Ok((timeline, _)) => timeline,
        Err(issues) => {
            assert!(issues.is_empty(), "the built-in figures are refused: {issues:?}");
            FiguresTimeline {
                known: Default::default(),
                scheduled: Vec::new(),
                edited: false,
                later_years: retirecraft_core::LaterYears::Indexed,
            }
        }
    }
}

/// An entitlement of kind `kind` for `owner`, with its facts and the scenario's decisions.
pub fn entitlement(id: &str, owner: &str, kind: &str, facts: Value, policy: Value) -> PlanEntitlement {
    PlanEntitlement {
        entitlement: Entitlement {
            id: id.to_owned(),
            owner: owner.to_owned(),
            name: id.to_owned(),
            kind: kind.to_owned(),
            pack: PackData(facts),
        },
        policy: EntitlementPolicy { pack: PackData(policy) },
    }
}

/// The plan's rules, prepared at 2% inflation.
pub fn prepared(p: &Plan) -> Result<Box<dyn retirecraft_core::Rules>, Vec<retirecraft_core::Issue>> {
    let uk = UkPack::new();
    uk.prepare(p, &figures(&uk), &retirecraft_core::model::price_level::PriceLevel::Constant(0.02))
}

/// The plan run through the core at 2% inflation and no investment return.
pub fn project(p: &Plan) -> Result<retirecraft_core::sim::projection::Projection, Vec<retirecraft_core::Issue>> {
    project_at(p, 0.02)
}

/// The plan run through the core at `inflation` a year and no investment return.
pub fn project_at(
    p: &Plan,
    inflation: f64,
) -> Result<retirecraft_core::sim::projection::Projection, Vec<retirecraft_core::Issue>> {
    use retirecraft_core::model::assumptions::StrategyRates;
    use retirecraft_core::returns::FixedReturns;
    let uk = UkPack::new();
    let price = retirecraft_core::model::price_level::PriceLevel::Constant(inflation);
    let run = retirecraft_core::sim::prepare_run(p, &uk, &figures(&uk), &price)?;
    Ok(retirecraft_core::sim::simulate(&run, &FixedReturns::new(StrategyRates::default()), 0))
}
