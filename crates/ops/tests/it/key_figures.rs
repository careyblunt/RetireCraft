//! The key figures of `project`'s summary (#638): each is checked against the same figure worked out here, plainly,
//! from `explain_year`'s cash flow for every tax year and from the household's own dates. Checks are relations between
//! the summary and those readings (rule 28), not figures we chose.

use retirecraft_core::model::household::Household;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_ops::project::{MilestoneKind, Output};
use retirecraft_ops::{Session, call, sample};
use serde_json::{Value, json};

fn held(household: Household) -> Session {
    let session = Session::without_store();
    session.hold(household).unwrap();
    session
}

fn project(session: &Session, household: &str, scenario: &str, real: bool) -> Output {
    let args = json!({ "household": household, "scenario": scenario, "method": "deterministic", "real": real });
    serde_json::from_value(call(session, "project", args).unwrap()).unwrap()
}

fn explain(session: &Session, household: &str, scenario: &str, tax_year: i32, real: bool) -> Value {
    let args = json!({ "household": household, "scenario": scenario, "tax_year": tax_year, "real": real });
    call(session, "explain_year", args).unwrap()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// A tax year's cash flow as `explain_year` gives it: withdrawals, income, spending and the accounts' total at its end.
struct Year {
    tax_year: i32,
    withdrawals: f64,
    income: f64,
    spending: f64,
    accounts_at_end: f64,
    net_worth: f64,
}

fn years(session: &Session, out: &Output, scenario: &str, real: bool) -> Vec<Year> {
    out.periods
        .iter()
        .map(|p| {
            let e = explain(session, &out.household.id, scenario, p.tax_year, real);
            Year {
                tax_year: p.tax_year,
                withdrawals: num(&e["withdrawals"]["total"]),
                income: num(&e["income"]["total"]),
                spending: num(&e["spending"]["total"]),
                accounts_at_end: e["accounts"].as_array().unwrap().iter().map(|a| num(&a["amount"])).sum(),
                net_worth: num(&e["net_worth"]),
            }
        })
        .collect()
}

/// The month `start` (`YYYY-MM`) as a number of months, to order and measure periods.
fn months(start: &str) -> i32 {
    let (y, m) = start.split_once('-').unwrap();
    y.parse::<i32>().unwrap() * 12 + m.parse::<i32>().unwrap() - 1
}

/// A tolerance of a few minor units: the summary and `explain_year` round once each.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.02
}

const SAMPLES: [&str; 2] = [sample::US_ILLINOIS_COUPLE, sample::UK_ENGLAND_COUPLE];

#[test]
fn each_figure_equals_the_same_figure_worked_out_from_the_cash_flow_of_each_year() {
    for id in SAMPLES {
        let household = sample::household_of(id).unwrap();
        let session = held(household.clone());
        for scenario in &household.scenarios {
            for real in [false, true] {
                let out = project(&session, id, &scenario.id, real);
                let cash = years(&session, &out, &scenario.id, real);
                let s = &out.summary;
                let what = format!("{id} {} real={real}", scenario.id);

                // The first year withdrawals are larger than income.
                let first = cash.iter().find(|y| y.withdrawals > y.income + 0.005).map(|y| y.tax_year);
                assert_eq!(s.withdrawals_exceed_income.as_ref().map(|y| y.tax_year), first, "{what}");

                // The largest yearly withdrawal.
                let mut best: Option<(i32, f64)> = None;
                for y in &cash {
                    if y.withdrawals > 0.0 && best.is_none_or(|(_, w)| y.withdrawals > w + 0.005) {
                        best = Some((y.tax_year, y.withdrawals));
                    }
                }
                match (&s.largest_withdrawal, best) {
                    (Some(got), Some((year, amount))) => {
                        assert_eq!(got.tax_year.tax_year, year, "{what}");
                        assert!(close(got.amount, amount), "{what}: {} vs {amount}", got.amount);
                    }
                    (None, None) => {}
                    (got, want) => panic!("{what}: {got:?} vs {want:?}"),
                }
                assert!(s.largest_withdrawal.is_some() || cash.iter().all(|y| y.withdrawals == 0.0), "{what}");

                // Retirement cover: the first full year, from the latest retirement, after which everyone has retired.
                let latest =
                    scenario.people.values().map(|p| p.retirement.year * 12 + i32::from(p.retirement.month) - 1);
                let latest = latest.max().unwrap();
                let starts: Vec<i32> = out.periods.iter().map(|p| months(&p.start)).collect();
                let at = (0..out.periods.len()).find(|&i| {
                    let full = starts.get(i + 1).is_none_or(|next| next - starts[i] == 12);
                    starts[i] >= latest && full
                });
                match (s.retirement_cover_years, at) {
                    (Some(cover), Some(i)) if i > 0 => {
                        let want = cash[i - 1].accounts_at_end / cash[i].spending;
                        assert!((cover - want).abs() <= 0.001 * want.abs().max(1.0), "{what}: {cover} vs {want}");
                    }
                    (Some(_), Some(_)) => {}
                    (None, None) => {}
                    (got, want) => panic!("{what}: cover {got:?}, year index {want:?}"),
                }
                assert!(s.retirement_cover_years.is_some(), "{what}: the sample retires inside its plan");

                // Milestones: in tax-year order, one retirement a person, the first death and the end.
                let year_of = |month: i32| {
                    let i = (0..starts.len()).rev().find(|&i| starts[i] <= month).unwrap();
                    (out.periods[i].tax_year, cash[i].net_worth)
                };
                let retirements: Vec<_> =
                    s.at_milestones.iter().filter(|m| m.kind == MilestoneKind::Retirement).collect();
                assert_eq!(retirements.len(), household.people.len(), "{what}");
                for person in &household.people {
                    let policy = &scenario.people[&person.id];
                    let (year, worth) = year_of(policy.retirement.year * 12 + i32::from(policy.retirement.month) - 1);
                    let m = retirements.iter().find(|m| m.person.as_ref().is_some_and(|p| p.id == person.id)).unwrap();
                    assert_eq!(m.tax_year.tax_year, year, "{what} {}", person.id);
                    assert!(close(m.net_worth, worth), "{what} {}: {} vs {worth}", person.id, m.net_worth);
                }
                let deaths = household.people.iter().map(|p| {
                    let age = i32::from(scenario.people[&p.id].life_expectancy_age);
                    (p.birth.year + age) * 12 + i32::from(p.birth.month) - 1
                });
                let (year, worth) = year_of(deaths.min().unwrap());
                let first_death: Vec<_> =
                    s.at_milestones.iter().filter(|m| m.kind == MilestoneKind::FirstDeath).collect();
                assert_eq!(first_death.len(), 1, "{what}");
                assert_eq!(first_death[0].tax_year.tax_year, year, "{what}");
                assert!(close(first_death[0].net_worth, worth), "{what}");
                let end: Vec<_> = s.at_milestones.iter().filter(|m| m.kind == MilestoneKind::End).collect();
                assert_eq!(end.len(), 1, "{what}");
                assert_eq!(end[0].tax_year.tax_year, s.last.tax_year, "{what}");
                assert_eq!(end[0].net_worth, s.end_net_worth, "{what}");
                assert!(s.at_milestones.windows(2).all(|w| w[0].tax_year.tax_year <= w[1].tax_year.tax_year), "{what}");
                assert_eq!(s.at_milestones.last().map(|m| m.kind), Some(MilestoneKind::End), "{what}");
            }
        }
    }
}

fn flat() -> Household {
    sample::household().unwrap()
}

#[test]
fn a_plan_whose_income_always_covers_spending_never_withdraws_or_exceeds() {
    let mut h = flat();
    for stream in &mut h.scenarios[0].streams {
        if stream.id == "pay" {
            stream.annual_amount = 1_000_000.0;
            stream.end = StreamBoundary::PlanEnd;
        }
    }
    let session = held(h);
    let out = project(&session, sample::ID, sample::SCENARIO, false);
    let cash = years(&session, &out, sample::SCENARIO, false);
    assert!(cash.iter().all(|y| y.withdrawals <= y.income), "the plan is built so that income covers withdrawals");
    assert_eq!(out.summary.withdrawals_exceed_income, None);
    assert!(cash.iter().all(|y| y.withdrawals == 0.0));
    assert_eq!(out.summary.largest_withdrawal, None);
}

#[test]
fn a_plan_in_which_nobody_retires_has_no_cover_and_no_retirement_milestone() {
    let mut h = flat();
    for policy in h.scenarios[0].people.values_mut() {
        policy.retirement.year = 2200;
    }
    let out = project(&held(h), sample::ID, sample::SCENARIO, false);
    assert_eq!(out.summary.retirement_cover_years, None);
    assert!(out.summary.at_milestones.iter().all(|m| m.kind != MilestoneKind::Retirement));
    assert!(out.summary.at_milestones.iter().any(|m| m.kind == MilestoneKind::End));
}

#[test]
fn older_output_without_the_key_figures_still_reads() {
    let session = held(flat());
    let mut value = call(
        &session,
        "project",
        json!({ "household": sample::ID, "scenario": sample::SCENARIO, "method": "deterministic" }),
    )
    .unwrap();
    let summary = value["summary"].as_object_mut().unwrap();
    for key in ["retirement_cover_years", "withdrawals_exceed_income", "largest_withdrawal", "at_milestones"] {
        assert!(summary.remove(key).is_some(), "{key} is in the output");
    }
    let old: Output = serde_json::from_value(value).unwrap();
    assert_eq!(old.summary.retirement_cover_years, None);
    assert_eq!(old.summary.withdrawals_exceed_income, None);
    assert_eq!(old.summary.largest_withdrawal, None);
    assert!(old.summary.at_milestones.is_empty());
}
