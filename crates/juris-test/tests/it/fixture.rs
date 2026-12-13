//! Shared builders: a minimal plan, the pack's own figures and the rules prepared from them.

use std::collections::BTreeMap;

use retirecraft_core::model::account::{Account, AccountPolicy, AllocationRef, Role};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
use retirecraft_core::model::dependant::Dependant;
use retirecraft_core::model::household::{DisplayPrefs, Entitlement, EntitlementPolicy, JurisRef};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::plan::{Plan, PlanAccount, PlanEntitlement, PlanPerson};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::spending::SpendingRule;
use retirecraft_core::{
    Character, Date, FiguresTimeline, IncomeBreakdown, Jurisdiction, PackData, PackState, PeriodCtx, Rules, YearMonth,
};
use retirecraft_flat::FlatPack;
use retirecraft_flat::rules::FlatRules;
use serde_json::{Value, json};

pub const FIRST_YEAR: i32 = 2026;

pub fn person(id: &str) -> PlanPerson {
    PlanPerson {
        person: Person {
            id: id.to_owned(),
            name: id.to_owned(),
            birth: Date { year: 1960, month: 6, day: 15 },
            pack: PackData::default(),
        },
        policy: retirecraft_core::model::household::PersonPolicy {
            retirement: YearMonth { year: 2027, month: 1 },
            life_expectancy_age: 90,
        },
    }
}

pub fn account(id: &str, owner: &str, kind: &str, role: Role) -> PlanAccount {
    PlanAccount {
        account: Account {
            id: id.to_owned(),
            owner: owner.to_owned(),
            name: id.to_owned(),
            kind: kind.to_owned(),
            role,
            fee: 0.0,
            allocation: AllocationRef::Moderate,
            observations: Vec::new(),
            pack: PackData::default(),
        },
        policy: AccountPolicy::default(),
    }
}

pub fn entitlement(id: &str, owner: &str, amount: Value, claim: Value) -> PlanEntitlement {
    PlanEntitlement {
        entitlement: Entitlement {
            id: id.to_owned(),
            owner: owner.to_owned(),
            name: id.to_owned(),
            kind: "flat.fixed_amount".to_owned(),
            pack: PackData(amount),
        },
        policy: EntitlementPolicy { pack: PackData(claim) },
    }
}

pub fn plan(scenario: Value, people: &[&str]) -> Plan {
    Plan {
        household: "h".to_owned(),
        scenario: "s".to_owned(),
        name: "test".to_owned(),
        sample: false,
        jurisdiction: JurisRef { pack: "flat".to_owned(), region: None },
        currency: "USD".to_owned(),
        start: YearMonth { year: FIRST_YEAR, month: 1 },
        people: people.iter().map(|p| person(p)).collect(),
        dependants: Vec::<Dependant>::new(),
        accounts: Vec::new(),
        liabilities: Vec::new(),
        properties: Vec::new(),
        entitlements: Vec::new(),
        streams: Vec::new(),
        events: Vec::new(),
        assumptions: Assumptions {
            inflation: Some(0.0),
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
        pack: PackData(scenario),
        display: DisplayPrefs::default(),
    }
}

/// The pack's own built-in years, with no overrides.
pub fn figures(pack: &FlatPack) -> FiguresTimeline {
    let source = pack.figures();
    let known = source.built_in_years().iter().filter_map(|y| source.built_in(*y).map(|f| (*y, f))).collect();
    FiguresTimeline { known, scheduled: Vec::new(), edited: false, later_years: source.later_years() }
}

pub fn band(pack: &FlatPack) -> f64 {
    let figs = figures(pack);
    let band =
        figs.known.values().next().and_then(|f| f.data.0.get("zero_rate_band")).and_then(Value::as_f64).unwrap_or(0.0);
    assert!(band > 0.0, "the pack's built-in year has a zero-rate band above nothing");
    band
}

/// Rules prepared from a valid plan. Helpers cannot use `expect` outside a `#[test]` function, so
/// a refusal fails the assertion and the fallback below it is never used.
pub fn rules_at(pack: &FlatPack, rate: f64) -> Box<dyn Rules> {
    let plan = plan(json!({ "rate": rate }), &["a", "b"]);
    match pack.prepare(&plan, &figures(pack), &PriceLevel::Constant(0.0)) {
        Ok(rules) => rules,
        Err(issues) => {
            assert!(issues.is_empty(), "a valid plan is refused: {issues:?}");
            Box::new(FlatRules::new(rate, BTreeMap::new(), Vec::new(), Vec::new(), Vec::new()))
        }
    }
}

pub fn income(entries: &[(&str, Character, f64)]) -> IncomeBreakdown {
    let mut by_person: BTreeMap<String, BTreeMap<Character, f64>> = BTreeMap::new();
    for (who, character, amount) in entries {
        *by_person.entry((*who).to_owned()).or_default().entry(character.clone()).or_default() += amount;
    }
    IncomeBreakdown { by_person }
}

pub fn ctx<'a>(state: &'a PackState, alive: &'a [String], fraction: f64) -> PeriodCtx<'a> {
    PeriodCtx {
        period: 0,
        tax_year: FIRST_YEAR,
        start: YearMonth { year: FIRST_YEAR, month: 1 },
        end: YearMonth { year: FIRST_YEAR + 1, month: 1 },
        fraction,
        region: None,
        alive,
        state,
    }
}

pub fn people(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}
