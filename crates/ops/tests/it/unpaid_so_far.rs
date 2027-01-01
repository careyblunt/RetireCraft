//! `accounts_total` and `unpaid_so_far` of each period of `project` (#661). Each check is a relation between fields of
//! one result (rule 28).

use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call, sample};
use serde_json::json;

fn project(session: &Session, scenario: &str, real: bool) -> Output {
    let args = json!({"household": sample::ID, "scenario": scenario, "method": "deterministic", "real": real});
    serde_json::from_value(call(session, "project", args).unwrap()).unwrap()
}

/// The sample with two more scenarios: "broke", whose every stream is 50 times the base's, so it runs short; and
/// "lasts", whose pay is huge and never stops, so it never does.
fn session() -> Session {
    let mut h = sample::household().unwrap();
    let mut lasts = h.scenarios[0].clone();
    lasts.id = "lasts".to_owned();
    for stream in &mut lasts.streams {
        if stream.id == "pay" {
            stream.annual_amount = 1_000_000.0;
            stream.end = StreamBoundary::PlanEnd;
        }
    }
    h.scenarios.push(lasts);
    let mut broke = h.scenarios[0].clone();
    broke.id = "broke".to_owned();
    for stream in &mut broke.streams {
        stream.annual_amount *= 50.0;
    }
    h.scenarios.push(broke);
    let session = Session::without_store();
    session.hold(h).unwrap();
    session
}

#[test]
fn accounts_total_plus_property_less_debts_is_net_worth_in_every_period() {
    let session = session();
    for scenario in [sample::SCENARIO, "broke", "lasts"] {
        for real in [false, true] {
            let out = project(&session, scenario, real);
            for p in &out.periods {
                let parts: f64 =
                    p.properties.iter().map(|x| x.amount).sum::<f64>() - p.debts.iter().map(|x| x.amount).sum::<f64>();
                // Each amount is rounded on its own: half a cent for each of the parts and for the two totals.
                let slack = 0.005 * (p.properties.len() + p.debts.len() + 2) as f64 + 1e-9;
                assert!(
                    (p.accounts_total + parts - p.net_worth).abs() <= slack,
                    "{scenario} real {real} {}: {} + {parts} against {}",
                    p.label,
                    p.accounts_total,
                    p.net_worth
                );
                let listed: f64 = p.accounts.iter().map(|x| x.amount).sum();
                assert!((listed - p.accounts_total).abs() <= 0.005 * (p.accounts.len() + 1) as f64 + 1e-9);
            }
        }
    }
}

#[test]
fn unpaid_so_far_never_falls_and_starts_rising_in_the_first_short_year() {
    let session = session();
    for real in [false, true] {
        let out = project(&session, "broke", real);
        let first = out.summary.first_shortfall.as_ref().expect("the plan is built to run short").tax_year;
        assert!(out.periods.windows(2).all(|w| w[1].unpaid_so_far >= w[0].unpaid_so_far), "real {real}");
        for p in &out.periods {
            if p.tax_year < first {
                assert_eq!(p.unpaid_so_far, 0.0, "real {real} {}", p.label);
            } else if p.tax_year == first {
                assert!(p.unpaid_so_far > 0.0, "real {real} {}", p.label);
            }
        }
        // Each year adds that year's shortfall, to the cent.
        for w in out.periods.windows(2) {
            assert!((w[1].unpaid_so_far - w[0].unpaid_so_far - w[1].shortfall).abs() <= 0.015, "real {real}");
        }
        assert!(out.periods.last().is_some_and(|p| p.unpaid_so_far >= p.shortfall && p.shortfall >= 0.0));
    }
}

#[test]
fn a_plan_that_never_runs_short_has_nothing_unpaid_in_any_period() {
    let out = project(&session(), "lasts", false);
    assert_eq!(out.summary.first_shortfall, None, "the plan is built to last");
    assert!(out.periods.iter().all(|p| p.unpaid_so_far == 0.0 && p.shortfall == 0.0));
}

#[test]
fn output_from_before_the_fields_still_reads() {
    let session = session();
    let mut value =
        call(&session, "project", json!({"household": sample::ID, "scenario": "broke", "method": "deterministic"}))
            .unwrap();
    for p in value["periods"].as_array_mut().unwrap() {
        let p = p.as_object_mut().unwrap();
        p.remove("accounts_total");
        p.remove("unpaid_so_far");
    }
    let out: Output = serde_json::from_value(value).unwrap();
    assert!(out.periods.iter().all(|p| p.accounts_total == 0.0 && p.unpaid_so_far == 0.0));
}
