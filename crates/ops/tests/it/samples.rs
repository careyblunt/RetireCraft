//! The built-in samples: the two UK ones (#163) and the two US ones (#552). Each one is a household the app can open,
//! project and write out, and each shows what it is meant to show. Checks are relations between runs and parts of a
//! result, not figures we chose (rules 27, 28).

use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, call, sample};
use retirecraft_store::{Store, check_id};
use serde_json::{Value, json};

const UK: [&str; 2] = [sample::UK_ENGLAND_COUPLE, sample::UK_SCOTLAND_SINGLE];
const US: [&str; 2] = [sample::US_ILLINOIS_COUPLE, sample::US_TEXAS_SINGLE];

fn held(id: &str) -> Session {
    let session = Session::without_store();
    session.hold(sample::household_of(id).unwrap()).unwrap();
    session
}

fn project(session: &Session, household: &str, scenario: &str) -> Output {
    let args = json!({ "household": household, "scenario": scenario, "method": "deterministic", "real": false });
    serde_json::from_value(call(session, "project", args).unwrap()).unwrap()
}

fn explain(session: &Session, household: &str, scenario: &str, tax_year: i32) -> Value {
    let args = json!({ "household": household, "scenario": scenario, "tax_year": tax_year, "real": false });
    call(session, "explain_year", args).unwrap()
}

fn labels(explained: &Value) -> Vec<String> {
    explained["tax"]["lines"].as_array().unwrap().iter().map(|l| l["label"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn each_uk_sample_is_a_labelled_uk_household_that_projects_without_a_refusal() {
    for id in UK {
        assert!(check_id(id).is_ok(), "{id} can be a file name");
        let household = sample::household_of(id).unwrap();
        assert_eq!(household.id, id);
        assert!(household.sample, "{id} is marked as a sample");
        assert!(household.name.starts_with("Sample"), "{id} reads as a sample: {}", household.name);
        assert_eq!(household.jurisdiction.pack, "uk");
        let session = held(id);
        for scenario in &household.scenarios {
            let out = project(&session, id, &scenario.id);
            assert!(!out.periods.is_empty(), "{id} {}", scenario.id);
            assert!(out.periods.iter().all(|p| p.shortfall == 0.0), "{id} {} runs short", scenario.id);
            assert!(!out.warnings.iter().any(|w| w.code == "depleted"), "{id} {}", scenario.id);
            // Pay is not so high that a sample's savings allowance is cut: testers see the pack's real gaps only.
            let codes: Vec<&str> = out.warnings.iter().map(|w| w.code.as_str()).collect();
            assert!(!codes.contains(&"uk.savings_allowance_reduced"), "{id} {}: {codes:?}", scenario.id);
        }
    }
}

/// The US samples (#552): each is a labelled US household that runs without a shortfall and pays federal tax.
#[test]
fn each_us_sample_is_a_labelled_us_household_that_projects_without_a_shortfall() {
    for id in US {
        assert!(check_id(id).is_ok(), "{id} can be a file name");
        let household = sample::household_of(id).unwrap();
        assert_eq!(household.id, id);
        assert!(household.sample && household.name.starts_with("Sample"), "{id} reads as a sample: {}", household.name);
        assert_eq!(household.jurisdiction.pack, "us");
        let session = held(id);
        for scenario in &household.scenarios {
            let out = project(&session, id, &scenario.id);
            assert!(out.periods.iter().all(|p| p.shortfall == 0.0), "{id} {} runs short", scenario.id);
            assert!(!out.warnings.iter().any(|w| w.code == "depleted"), "{id} {}", scenario.id);
            assert!(out.periods.iter().any(|p| p.taxes > 0.0), "{id} {} pays tax", scenario.id);
        }
    }
}

#[test]
fn the_england_sample_is_a_couple_with_two_scenarios_that_retire_at_different_times() {
    let id = sample::UK_ENGLAND_COUPLE;
    let session = held(id);
    let listed = call(&session, "list_scenarios", json!({ "household": id })).unwrap();
    let scenarios: Vec<String> =
        listed["scenarios"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_owned()).collect();
    assert_eq!(scenarios.len(), 2);
    let (early, late) = (project(&session, id, &scenarios[0]), project(&session, id, &scenarios[1]));
    assert_eq!(early.people.len(), 2);
    assert_eq!(early.household.name, late.household.name);
    // Retiring earlier means less pay while the other scenario still works: income in the later one is higher then.
    let income = |out: &Output, year: i32| out.periods.iter().find(|p| p.tax_year == year).map(|p| p.income).unwrap();
    assert!(income(&early, 2032) < income(&late, 2032));
    // One State Pension is deferred and one is not, and a defined benefit pension is there as well: the household has
    // three entitlements of two kinds.
    let household = sample::household_of(id).unwrap();
    assert_eq!(household.entitlements.len(), 3);
    assert!(household.entitlements.iter().any(|e| e.kind == "uk.defined_benefit"));
    let claims = household.scenarios[0].entitlements.values().filter(|p| p.pack.0.get("claim").is_some()).count();
    assert_eq!(claims, 1, "exactly one State Pension is deferred");
}

#[test]
fn the_scotland_sample_pays_tax_at_scottish_bands_and_the_same_household_in_england_does_not() {
    let id = sample::UK_SCOTLAND_SINGLE;
    let household = sample::household_of(id).unwrap();
    let scenario = household.scenarios[0].id.clone();
    let first_year = project(&held(id), id, &scenario).periods[0].tax_year;
    let scottish = labels(&explain(&held(id), id, &scenario, first_year));
    assert!(scottish.iter().any(|l| l.contains("Scotland")), "{scottish:?}");

    let mut moved = household;
    moved.jurisdiction.region = Some("eng".to_owned());
    let session = Session::without_store();
    session.hold(moved).unwrap();
    let english = labels(&explain(&session, id, &scenario, first_year));
    assert!(!english.iter().any(|l| l.contains("Scotland")), "{english:?}");
}

#[test]
fn create_sample_writes_each_uk_and_us_sample_as_a_file_that_reads_back_the_same() {
    for id in UK.into_iter().chain(US) {
        let dir = tempfile::tempdir().unwrap();
        let session = Session::new(Store::new(dir.path()));
        let made = call(&session, "create_sample", json!({ "sample": id })).unwrap();
        let new_id = made["id"].as_str().unwrap();
        assert!(check_id(new_id).is_ok(), "{new_id}");
        assert_ne!(new_id, id, "the sample's own id stays reserved");
        let mut stored = Store::new(dir.path()).load(new_id).unwrap().household;
        let original = sample::household_of(id).unwrap();
        stored.id = original.id.clone();
        assert_eq!(stored, original);
        let listed = call(&session, "list_households", json!({})).unwrap();
        assert!(listed["samples"].as_array().unwrap().iter().any(|s| s["id"] == id), "{id} is offered");
    }
}
