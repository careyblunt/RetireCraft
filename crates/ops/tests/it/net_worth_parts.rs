//! Net worth in parts (#534): each account's balance, property's value and debt's balance at a period's end, as
//! `project` and `explain_year` give them. Every check is a relation between parts of one result or between runs
//! (rule 28).

use retirecraft_core::PackData;
use retirecraft_core::YearMonth;
use retirecraft_core::debt::{DebtObservation, Liability, LiabilityKind, RateStep, Repayment};
use retirecraft_core::model::event::{Effect, Event, EventCategory, Overpayment, PlannedLoan, PlannedProperty};
use retirecraft_core::model::household::Household;
use retirecraft_core::model::stream::{GrowthRule, StreamBoundary};
use retirecraft_core::property::{Property, PropertyUse, ValueObservation};
use retirecraft_ops::project::{Output, PartOut, PeriodOut};
use retirecraft_ops::{Session, call, sample};
use serde_json::{Value, json};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn event(id: &str, year: i32, effects: Vec<Effect>) -> Event {
    Event {
        id: id.to_owned(),
        name: id.to_owned(),
        category: EventCategory::Other,
        about: None,
        start: StreamBoundary::Date(ym(year, 1)),
        end: None,
        effects,
        note: String::new(),
    }
}

/// The sample with a home and a mortgage on it. The mortgage is cleared in 2030; in 2036 the home is sold and a flat
/// bought with a loan, so a property goes, a property and a debt arrive later, and a debt is cleared mid-plan.
fn household() -> Household {
    let mut h = sample::household().unwrap();
    h.properties.push(Property {
        id: "home".to_owned(),
        name: "Home".to_owned(),
        usage: PropertyUse::MainHome,
        owners: vec![("alex".to_owned(), 1.0)],
        observations: vec![ValueObservation { as_of: ym(2026, 1), value: 300_000.0 }],
        cost_basis: None,
        growth: GrowthRule::Inflation { floor: None, cap: None },
        pack: PackData::default(),
    });
    h.liabilities.push(Liability {
        id: "mortgage".to_owned(),
        name: "Mortgage".to_owned(),
        kind: LiabilityKind::Mortgage,
        owners: vec![("alex".to_owned(), 1.0)],
        observations: vec![DebtObservation { as_of: ym(2026, 1), balance: 20_000.0 }],
        rate: vec![RateStep { from: ym(2026, 1), annual_rate: 0.04 }],
        repayment: Repayment::Payment { monthly: 300.0 },
        secured_on: Some("home".to_owned()),
    });
    let clear = event(
        "clear",
        2030,
        vec![Effect::Overpay {
            liability: "mortgage".to_owned(),
            amount: Overpayment::ClearInFull,
            from: Some("savings".to_owned()),
        }],
    );
    let downsize = event(
        "downsize",
        2036,
        vec![
            Effect::SellProperty {
                property: "home".to_owned(),
                share: 1.0,
                costs: 0.0,
                proceeds_to: "savings".to_owned(),
            },
            Effect::BuyProperty {
                property: PlannedProperty {
                    id: "flat".to_owned(),
                    name: "Flat".to_owned(),
                    usage: PropertyUse::MainHome,
                    owners: vec![("alex".to_owned(), 1.0)],
                    growth: GrowthRule::Inflation { floor: None, cap: None },
                    pack: PackData::default(),
                },
                price: 150_000.0,
                costs: 0.0,
                from: Some("savings".to_owned()),
                loan: Some(PlannedLoan {
                    id: "flat-loan".to_owned(),
                    name: "Flat loan".to_owned(),
                    amount: 30_000.0,
                    annual_rate: 0.05,
                    repayment: Repayment::Payment { monthly: 400.0 },
                }),
            },
        ],
    );
    // A purchase after the plan's end: the plan names it, and no period holds it.
    let late = event(
        "late",
        2150,
        vec![Effect::BuyProperty {
            property: PlannedProperty {
                id: "castle".to_owned(),
                name: "Castle".to_owned(),
                usage: PropertyUse::Other,
                owners: vec![("alex".to_owned(), 1.0)],
                growth: GrowthRule::None,
                pack: PackData::default(),
            },
            price: 1_000.0,
            costs: 0.0,
            from: Some("savings".to_owned()),
            loan: None,
        }],
    );
    h.events = vec![clear, downsize, late];
    h
}

fn session() -> Session {
    let session = Session::without_store();
    session.hold(household()).unwrap();
    session
}

fn project(session: &Session, real: bool) -> Output {
    let args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "method": "deterministic", "real": real});
    serde_json::from_value(call(session, "project", args).unwrap()).unwrap()
}

fn sum(parts: &[PartOut]) -> f64 {
    parts.iter().map(|p| p.amount).sum()
}

fn amount(parts: &[PartOut], id: &str) -> Option<f64> {
    parts.iter().find(|p| p.id == id).map(|p| p.amount)
}

/// The most rounding can move a sum of `period`'s parts from its net worth: half a cent for each part, and for the
/// net worth itself.
fn slack(period: &PeriodOut) -> f64 {
    let parts = period.accounts.len() + period.properties.len() + period.debts.len();
    0.005 * (parts + 1) as f64 + 1e-9
}

fn period(out: &Output, tax_year: i32) -> &PeriodOut {
    out.periods.iter().find(|p| p.tax_year == tax_year).unwrap()
}

#[test]
fn accounts_plus_property_less_debts_is_net_worth_in_every_period_nominal_and_real() {
    let session = session();
    for real in [false, true] {
        let out = project(&session, real);
        for p in &out.periods {
            let parts = sum(&p.accounts) + sum(&p.properties) - sum(&p.debts);
            assert!(
                (parts - p.net_worth).abs() <= slack(p),
                "real {real}, {}: {parts} against {}",
                p.label,
                p.net_worth
            );
            // Each part is rounded to the currency's cents, as net worth is (P8).
            for part in p.accounts.iter().chain(&p.properties).chain(&p.debts) {
                let cents = part.amount * 100.0;
                assert!((cents - cents.round()).abs() < 1e-6, "real {real}, {} {}: {}", p.label, part.id, part.amount);
            }
        }
        // Each kind is there to be summed: the plan holds every one at some point.
        assert!(out.periods.iter().all(|p| !p.accounts.is_empty()));
        assert!(out.periods.iter().any(|p| !p.properties.is_empty() && !p.debts.is_empty()));
    }
}

#[test]
fn in_today_s_money_each_part_is_deflated_as_net_worth_is_at_the_period_s_end() {
    let session = session();
    let (nominal, real) = (project(&session, false), project(&session, true));
    let mut checked = 0;
    for (n, r) in nominal.periods.iter().zip(&real.periods).skip(1) {
        // Net worth is divided by the price level at the period's end; so is each part.
        let level = n.net_worth / r.net_worth;
        assert!(level > 1.0, "prices rise in the sample: {}", n.label);
        for (n_parts, r_parts) in [(&n.accounts, &r.accounts), (&n.properties, &r.properties), (&n.debts, &r.debts)] {
            assert_eq!(n_parts.len(), r_parts.len());
            for (np, rp) in n_parts.iter().zip(r_parts) {
                assert_eq!(np.id, rp.id);
                // Rounding of the net worths and the part bounds how far the two sides can be apart.
                let tolerance = 0.01 + np.amount.abs() * 0.01 / n.net_worth.abs().min(r.net_worth.abs());
                assert!(
                    (np.amount / level - rp.amount).abs() <= tolerance,
                    "{} {}: nominal {} / {level} against real {}",
                    n.label,
                    np.id,
                    np.amount,
                    rp.amount
                );
                checked += usize::from(np.amount > 1000.0);
            }
        }
    }
    assert!(checked > 0, "some part was large enough to tell the price levels apart");
}

#[test]
fn a_cleared_debt_and_a_sold_home_go_to_nothing_and_a_purchase_and_its_loan_arrive_with_it() {
    let out = project(&session(), false);
    let before = period(&out, 2027);
    assert!(amount(&before.debts, "mortgage").is_some_and(|b| b > 0.0), "{:?}", before.debts);
    assert!(amount(&before.properties, "home").is_some_and(|v| v > 0.0));
    assert_eq!(amount(&before.properties, "flat"), None, "the flat is not bought yet");
    assert_eq!(amount(&before.debts, "flat-loan"), None, "its loan has not started");

    let cleared = period(&out, 2031);
    assert_eq!(amount(&cleared.debts, "mortgage"), Some(0.0), "{:?}", cleared.debts);

    let after = period(&out, 2037);
    assert_eq!(amount(&after.properties, "home"), Some(0.0), "sold: {:?}", after.properties);
    assert!(amount(&after.properties, "flat").is_some_and(|v| v > 0.0), "{:?}", after.properties);
    assert!(amount(&after.debts, "flat-loan").is_some_and(|b| b > 0.0), "{:?}", after.debts);

    // Every part is named once, by the plan's names, bought ones and loans included.
    let names = |list: &[retirecraft_ops::project::Named]| -> Vec<(String, String)> {
        list.iter().map(|n| (n.id.clone(), n.name.clone())).collect()
    };
    assert!(names(&out.properties).contains(&("flat".to_owned(), "Flat".to_owned())));
    assert!(names(&out.debts).contains(&("flat-loan".to_owned(), "Flat loan".to_owned())));
    assert!(names(&out.debts).contains(&("mortgage".to_owned(), "Mortgage".to_owned())));
    // A property the plan names that no period holds is not listed.
    assert!(out.periods.iter().all(|p| amount(&p.properties, "castle").is_none()));
    assert!(!out.properties.iter().any(|n| n.id == "castle"), "{:?}", out.properties);
    for p in &out.periods {
        for (parts, list) in [(&p.accounts, &out.accounts), (&p.properties, &out.properties), (&p.debts, &out.debts)] {
            assert!(parts.iter().all(|part| list.iter().filter(|n| n.id == part.id).count() == 1), "{}", p.label);
        }
    }
}

#[test]
fn explain_year_gives_the_parts_project_gives_for_that_year() {
    let session = session();
    for real in [false, true] {
        let out = project(&session, real);
        for year in [2027, 2031, 2037] {
            let args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "tax_year": year, "real": real});
            let explained = call(&session, "explain_year", args).unwrap();
            let p = period(&out, year);
            for (key, parts, list) in [
                ("accounts", &p.accounts, &out.accounts),
                ("properties", &p.properties, &out.properties),
                ("debts", &p.debts, &out.debts),
            ] {
                let given: Vec<(String, String, f64)> = explained[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v: &Value| {
                        (
                            v["id"].as_str().unwrap().to_owned(),
                            v["name"].as_str().unwrap().to_owned(),
                            v["amount"].as_f64().unwrap(),
                        )
                    })
                    .collect();
                let expected: Vec<(String, String, f64)> = parts
                    .iter()
                    .map(|part| {
                        let name = list.iter().find(|n| n.id == part.id).map(|n| n.name.clone()).unwrap();
                        (part.id.clone(), name, part.amount)
                    })
                    .collect();
                assert_eq!(given, expected, "{key} in {year}, real {real}");
            }
        }
    }
}
