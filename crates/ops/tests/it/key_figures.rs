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

/// The accounts as the household opens them: each account's latest balance observed at or before the plan's start.
fn opening_accounts(h: &Household) -> f64 {
    let start = h.as_of.year * 12 + i32::from(h.as_of.month) - 1;
    let at =
        |o: &&retirecraft_core::model::account::Observation| o.as_of.year * 12 + i32::from(o.as_of.month) - 1 <= start;
    h.accounts
        .iter()
        .filter_map(|a| a.observations.iter().filter(at).max_by_key(|o| (o.as_of.year, o.as_of.month)))
        .map(|o| o.balance)
        .sum()
}

/// The cover worked out plainly: the first period that starts on or after `latest` and is followed by one that starts
/// twelve months on is a full year (the last period is never taken, since nothing says where it ends); the accounts at
/// its start are the one before's closing, or `opening` for the first; spending is the year's.
fn expected_cover(cash: &[Year], starts: &[i32], latest: i32, opening: f64) -> Option<f64> {
    let i =
        (0..starts.len()).find(|&i| starts[i] >= latest && starts.get(i + 1).is_some_and(|n| n - starts[i] == 12))?;
    let accounts = if i == 0 { opening } else { cash[i - 1].accounts_at_end };
    (cash[i].spending > 0.0).then(|| accounts / cash[i].spending)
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
                let want = expected_cover(&cash, &starts, latest, opening_accounts(&household));
                match (s.retirement_cover_years, want) {
                    (Some(cover), Some(want)) => {
                        assert!((cover - want).abs() <= 0.001 * want.abs().max(1.0), "{what}: {cover} vs {want}");
                    }
                    (None, None) => {}
                    (got, want) => panic!("{what}: cover {got:?}, expected {want:?}"),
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

fn cover_of(h: Household, skip: Option<&str>) -> (Output, Vec<Year>, Vec<i32>, Option<f64>) {
    let latest = h.scenarios[0]
        .people
        .iter()
        .filter(|(id, _)| Some(id.as_str()) != skip)
        .map(|(_, p)| p.retirement.year * 12 + i32::from(p.retirement.month) - 1);
    let latest = latest.max().unwrap();
    let opening = opening_accounts(&h);
    let (id, scenario) = (h.id.clone(), h.scenarios[0].id.clone());
    let session = held(h);
    let out = project(&session, &id, &scenario, false);
    let cash = years(&session, &out, &scenario, false);
    let starts: Vec<i32> = out.periods.iter().map(|p| months(&p.start)).collect();
    let want = expected_cover(&cash, &starts, latest, opening);
    (out, cash, starts, want)
}

/// The flat sample with its pay gone and its one person retired well before the plan starts.
fn retired_flat() -> Household {
    let mut h = flat();
    h.scenarios[0].streams.retain(|s| s.id != "pay");
    for policy in h.scenarios[0].people.values_mut() {
        policy.retirement.year = 2020;
    }
    h
}

#[test]
fn a_household_already_retired_at_the_start_takes_its_first_full_year_from_the_opening_accounts() {
    let (out, cash, starts, want) = cover_of(retired_flat(), None);
    assert_eq!(starts[1] - starts[0], 12, "the first period is a full year");
    let want = want.expect("an already retired household has a cover");
    let opening = opening_accounts(&retired_flat());
    assert!((want - opening / cash[0].spending).abs() < 1e-9, "the first year is the one taken");
    let got = out.summary.retirement_cover_years.expect("the summary has it");
    assert!((got - want).abs() <= 0.001 * want, "{got} vs {want}");
    // Nobody retires inside the plan, so there is no retirement milestone.
    assert!(out.summary.at_milestones.iter().all(|m| m.kind != MilestoneKind::Retirement));
}

#[test]
fn a_short_first_year_is_skipped() {
    let mut h = retired_flat();
    h.as_of.month = 6;
    let (out, cash, starts, want) = cover_of(h, None);
    assert_ne!(starts[1] - starts[0], 12, "the plan starts part way through a tax year");
    assert_eq!(starts[2] - starts[1], 12);
    let want = want.expect("the first full year gives a cover");
    assert!((want - cash[0].accounts_at_end / cash[1].spending).abs() < 1e-9, "the year after the short one is taken");
    let got = out.summary.retirement_cover_years.expect("the summary has it");
    assert!((got - want).abs() <= 0.001 * want, "{got} vs {want}");
}

#[test]
fn a_year_of_no_spending_gives_no_cover() {
    let mut h = flat();
    h.scenarios[0].streams.retain(|s| s.direction != retirecraft_core::model::stream::StreamDirection::Expense);
    let out = project(&held(h), sample::ID, sample::SCENARIO, false);
    assert!(out.periods.iter().all(|p| p.expenses == 0.0));
    assert_eq!(out.summary.retirement_cover_years, None);
}

/// A retirement that falls after its person's death but still inside the plan gives no milestone: the Net worth screen
/// leaves it out too. (The test above puts the retirement after the plan's end, where no period holds it at all.)
#[test]
fn a_retirement_after_its_person_s_death_inside_the_plan_has_no_milestone() {
    let mut h = sample::household_of(sample::US_ILLINOIS_COUPLE).unwrap();
    let dying = h.people[0].id.clone();
    let death = h.people[0].birth.year + i32::from(h.scenarios[0].people[&dying].life_expectancy_age);
    h.scenarios[0].people.get_mut(&dying).unwrap().retirement.year = death + 2;
    let (id, scenario) = (h.id.clone(), h.scenarios[0].id.clone());
    let out = project(&held(h), &id, &scenario, false);
    let after = out.periods.iter().any(|p| p.tax_year == death + 2);
    assert!(after, "the retirement still falls inside the plan, so a period holds it");
    let milestones = &out.summary.at_milestones;
    assert!(milestones.iter().any(|m| m.kind == MilestoneKind::FirstDeath), "the death is a milestone");
    assert!(
        !milestones
            .iter()
            .any(|m| m.kind == MilestoneKind::Retirement && m.person.as_ref().is_some_and(|p| p.id == dying)),
        "no retirement milestone for the person who died first: {milestones:?}"
    );
}

#[test]
fn a_person_who_dies_before_retiring_has_no_retirement_milestone_and_is_not_waited_for() {
    let mut h = sample::household_of(sample::US_ILLINOIS_COUPLE).unwrap();
    let dying = h.people[0].id.clone();
    let death = h.people[0].birth.year + i32::from(h.scenarios[0].people[&dying].life_expectancy_age);
    h.scenarios[0].people.get_mut(&dying).unwrap().retirement.year = death + 10;
    let other = h.people[1].id.clone();
    let (out, _, _, want) = cover_of(h, Some(dying.as_str()));
    let retirements: Vec<_> =
        out.summary.at_milestones.iter().filter(|m| m.kind == MilestoneKind::Retirement).collect();
    assert_eq!(retirements.len(), 1);
    assert_eq!(retirements[0].person.as_ref().map(|p| p.id.as_str()), Some(other.as_str()));
    // The cover waits for the one who retires only: it is the figure for that person's retirement, not `None`.
    assert!(out.summary.retirement_cover_years.is_some());
    assert!(want.is_some());
}
