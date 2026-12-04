//! Households built in code for the tests: invented people, no real data.

use retirecraft_core::model::household::{Household, compose};
use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{
    FigureOverrides, FiguresTimeline, Jurisdiction, PackState, PeriodCtx, YearMonth, figures_timeline,
};
use retirecraft_juris_us::{UsPack, UsRules};
use serde_json::{Value, json};

/// One planner: an id, a date of birth, the age they are assumed to die at and the month they retire.
pub struct Who {
    pub id: &'static str,
    pub birth: (i32, u8, u8),
    pub life_expectancy: u8,
    pub retires: (i32, u8),
}

pub fn person(id: &'static str, birth: (i32, u8, u8)) -> Who {
    Who { id, birth, life_expectancy: 90, retires: (birth.0 + 65, birth.1) }
}

/// An account of `kind` with `role`, owned by `owner`, holding `balance`, with `pack` facts.
pub fn account(id: &str, owner: &str, kind: &str, role: &str, balance: f64, pack: Value) -> Value {
    json!({
        "id": id, "owner": owner, "name": id, "kind": kind, "role": role, "fee": 0.0, "allocation": "Moderate",
        "observations": [{ "as_of": { "year": 2026, "month": 1 }, "balance": balance, "cost_basis": null, "source": "Manual" }],
        "pack": pack,
    })
}

fn assumptions() -> Value {
    json!({
        "inflation": 0.025,
        "returns": { "very_aggressive": 0.08, "aggressive": 0.07, "moderate": 0.055, "conservative": 0.04,
                     "very_conservative": 0.03 },
        "volatility": { "very_aggressive": 0.2, "aggressive": 0.16, "moderate": 0.11, "conservative": 0.07,
                        "very_conservative": 0.04 },
        "shape": "LogNormal",
        "deterministic_rate": "Median",
        "correlation": { "Uniform": 1.0 },
        "sweep_surplus_from": null,
        "reinvest_into": null,
        "survivor_expense_factor": 0.7,
    })
}

/// A US household starting January 2026 in `region`, with `people`, `accounts` and one scenario,
/// `base`, whose pack decisions are `scenario_pack`. It spends a modest amount each year.
pub fn household(people: &[Who], region: Option<&str>, accounts: Vec<Value>, scenario_pack: Value) -> Household {
    let people_json: Vec<Value> = people
        .iter()
        .map(|p| {
            json!({ "id": p.id, "name": p.id, "birth": { "year": p.birth.0, "month": p.birth.1, "day": p.birth.2 },
                    "pack": {} })
        })
        .collect();
    let policies: serde_json::Map<String, Value> = people
        .iter()
        .map(|p| {
            let policy = json!({ "retirement": { "year": p.retires.0, "month": p.retires.1 },
                                 "life_expectancy_age": p.life_expectancy });
            (p.id.to_owned(), policy)
        })
        .collect();
    let account_policies: serde_json::Map<String, Value> = accounts
        .iter()
        .filter_map(|a| a["id"].as_str())
        .map(|id| (id.to_owned(), json!({ "contributions": [], "one_time": [], "employer": null, "pack": {} })))
        .collect();
    let living = json!({
        "id": "living", "name": "Living costs", "owner": null, "direction": "Expense", "annual_amount": 20000.0,
        "start": "PlanStart", "end": "PlanEnd", "growth": { "Inflation": { "floor": null, "cap": null } },
        "survivor_percentage": null, "kind": "General", "character": "Earnings", "class": "Essential",
    });
    let scenario = json!({
        "id": "base", "name": "Base", "people": policies, "accounts": account_policies, "entitlements": {},
        "streams": [living], "events": [], "event_overrides": {}, "assumptions": assumptions(),
        "drawdown": "Proportional", "moves": [], "annuities": [], "conversions": [], "spending_rule": "None",
        "stress": [], "pack": scenario_pack, "display": { "real": false },
    });
    let household = json!({
        "schema_version": 1, "id": "us-test", "name": "Test household", "sample": false,
        "jurisdiction": { "pack": "us", "region": region }, "currency": "USD",
        "as_of": { "year": 2026, "month": 1 }, "people": people_json, "dependants": [], "accounts": accounts,
        "liabilities": [], "properties": [], "events": [], "entitlements": [], "sources": [],
        "scenarios": [scenario],
    });
    serde_json::from_value(household).unwrap()
}

/// The plan of the household's one scenario.
pub fn plan(household: &Household) -> Plan {
    compose(household, &household.scenarios[0]).unwrap()
}

/// The built-in figures, with no changes.
pub fn figures() -> FiguresTimeline {
    figures_timeline(UsPack::new().figures(), &FigureOverrides::default()).unwrap().0
}

/// The pack's rules for `plan` at 2.5% inflation.
pub fn rules(plan: &Plan) -> UsRules {
    UsPack::new().rules(plan, &figures(), &PriceLevel::Constant(0.025)).unwrap()
}

/// A full calendar-year period for `tax_year`, with `alive` and `state`.
pub fn ctx<'a>(tax_year: i32, alive: &'a [String], state: &'a PackState) -> PeriodCtx<'a> {
    PeriodCtx {
        period: usize::try_from(tax_year - 2026).unwrap_or(0),
        tax_year,
        start: YearMonth { year: tax_year, month: 1 },
        end: YearMonth { year: tax_year + 1, month: 1 },
        fraction: 1.0,
        // A state with no tax on wages, so the federal tests see federal tax alone (us.md §17.3).
        region: Some("tx"),
        alive,
        state,
    }
}

pub fn joint() -> Value {
    json!({ "filing_status": "married_filing_jointly" })
}

pub fn single() -> Value {
    json!({ "filing_status": "single" })
}

/// The month of `code`'s milestone for a household of `who` alone.
pub fn milestone_month(who: &Who, code: &str) -> YearMonth {
    let who = Who { ..*who };
    let plan = plan(&household(&[who], Some("ca"), Vec::new(), single()));
    UsPack::new().milestones(&plan, &figures()).into_iter().find(|m| m.code == code).map(|m| m.when).unwrap()
}
