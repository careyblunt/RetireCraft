//! `create_household` with its first plan (docs/07 §9.2, §11.8, #401 part 3): the household and the plan are written
//! together or not at all, and a refusal names the input's path.

use std::collections::BTreeMap;
use std::path::Path;

use retirecraft_core::model::assumptions::{AssumptionSource, DeterministicRate};
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

/// The figures year of the UK pack's cited defaults (uk.md §21.6).
const UK_YEAR: i32 = 2026;

fn folder() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(Store::new(dir.path()));
    (dir, session)
}

/// Every file under `root`, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.insert(path.display().to_string(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn cite(source: &str) -> Value {
    json!({"Cited": {"pack": "uk", "source": source, "figures_year": UK_YEAR}})
}

/// The England couple's people, as the form would give them.
fn couple() -> Vec<Value> {
    let h = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    h.people.iter().map(|p| serde_json::to_value(p).unwrap()).collect()
}

/// A UK couple and a first plan that pass every check, with the pack's cited inflation and moderate return (uk.md
/// §21.3) and nothing else entered.
fn valid() -> Value {
    let people = couple();
    let policies: serde_json::Map<String, Value> = people
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                json!({"retirement": {"year": 2032, "month": 4}, "life_expectancy_age": 90}),
            )
        })
        .collect();
    json!({
        "name": "The Smiths",
        "pack": "uk",
        "region": "eng",
        "currency": "GBP",
        "as_of": {"year": 2026, "month": 4},
        "people": people,
        "scenario": {
            "name": "My plan",
            "people": policies,
            "survivor_expense_factor": 0.7,
            "pack": {"after_freeze": "indexed"},
            "assumptions": {
                "inflation": 0.02,
                "returns": {"moderate": 0.05},
                "sources": {
                    "inflation": cite("S150"),
                    "returns": {"very_aggressive": "NotEntered", "aggressive": "NotEntered", "moderate": cite("S143"), "conservative": "NotEntered", "very_conservative": "NotEntered"},
                    "volatility": {"very_aggressive": "NotEntered", "aggressive": "NotEntered", "moderate": "NotEntered", "conservative": "NotEntered", "very_conservative": "NotEntered"},
                    "correlation": "NotEntered"
                }
            }
        }
    })
}

/// The call refused, the data folder as it was, and the paths of the refusal's issues.
fn refused(args: Value) -> (OpError, Vec<String>) {
    let (dir, session) = folder();
    let before = files(dir.path());
    let error = call(&session, "create_household", args).unwrap_err();
    assert_eq!(files(dir.path()), before, "nothing is written");
    assert!(call(&session, "list_households", json!({})).unwrap()["households"].as_array().unwrap().is_empty());
    let paths = error.issues().iter().map(|i| i.path.clone()).collect();
    (error, paths)
}

#[test]
fn a_household_and_its_first_plan_are_written_together_and_the_plan_projects() {
    let (dir, session) = folder();
    let made = call(&session, "create_household", valid()).unwrap();
    let id = made["id"].as_str().unwrap();
    let on_disk = Store::new(dir.path()).load(id).unwrap().household;
    assert_eq!(on_disk.scenarios.len(), 1, "the plan is written with the household");
    let plan = &on_disk.scenarios[0];
    assert_eq!(plan.name, "My plan");
    assert_eq!(plan.people.len(), on_disk.people.len(), "a policy for each person");
    let a = &plan.assumptions;
    assert!(matches!(a.sources.inflation, AssumptionSource::Cited { .. }), "the citation is kept: {:?}", a.sources);
    // A plan made with a cited return grows at the rate as entered (§11.8).
    assert_eq!(a.deterministic_rate, DeterministicRate::Arithmetic);
    let projected =
        call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"})).unwrap();
    assert!(projected["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
}

#[test]
fn an_entered_return_with_no_volatility_grows_as_entered_and_projects() {
    let mut args = valid();
    args["scenario"]["assumptions"] = json!({"inflation": 0.025, "returns": {"moderate": 0.06}});
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let plan = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].clone();
    // `Median` can't be worked out without a volatility (§11.8).
    assert_eq!(plan.assumptions.deterministic_rate, DeterministicRate::Arithmetic);
    // An account on the tier, so the projection needs that tier's return.
    let sample = sample::household_of(sample::UK_ENGLAND_COUPLE).unwrap();
    let isa = sample.accounts.iter().find(|a| a.id == "ellis-isa").unwrap();
    let mut account = serde_json::to_value(isa).unwrap();
    account["allocation"] = json!("Moderate");
    call(&session, "add_account", json!({"household": id, "account": account})).unwrap();
    let projected =
        call(&session, "project", json!({"household": id, "scenario": plan.id, "method": "deterministic"})).unwrap();
    assert!(projected["periods"].as_array().is_some_and(|p| !p.is_empty()), "the plan projects");
}

#[test]
fn one_person_s_plan_stores_all_spending_continuing_and_refuses_a_survivor_factor() {
    let mut args = valid();
    let first = args["people"][0].clone();
    let first_id = first["id"].as_str().unwrap().to_owned();
    args["people"] = json!([first]);
    let policy = args["scenario"]["people"][&first_id].clone();
    args["scenario"]["people"] = json!({ first_id: policy });
    let (_, paths) = refused(args.clone());
    assert_eq!(paths, ["scenario.survivor_expense_factor"]);

    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let (dir, session) = folder();
    let id = call(&session, "create_household", args).unwrap()["id"].as_str().unwrap().to_owned();
    let stored = Store::new(dir.path()).load(&id).unwrap().household.scenarios[0].assumptions.survivor_expense_factor;
    assert!((stored - 1.0).abs() < f64::EPSILON, "all spending continues: {stored}");
}

#[test]
fn a_couple_s_plan_needs_its_survivor_factor() {
    let mut args = valid();
    args["scenario"].as_object_mut().unwrap().remove("survivor_expense_factor");
    let (_, paths) = refused(args);
    assert_eq!(paths, ["scenario.survivor_expense_factor"]);
}

#[test]
fn a_bad_person_field_writes_nothing_and_names_its_path() {
    let mut args = valid();
    args["people"][1]["pack"]["lump_sum_allowance_used"] = json!("lots");
    let (error, paths) = refused(args);
    assert_eq!(error.code(), "invalid_plan");
    assert_eq!(paths, ["people[1].pack.lump_sum_allowance_used"]);
}

#[test]
fn a_bad_plan_field_writes_nothing_and_names_its_path() {
    let mut args = valid();
    args["scenario"]["pack"]["after_freeze"] = json!("sometimes");
    let (_, paths) = refused(args);
    assert_eq!(paths, ["scenario.pack.after_freeze"]);

    let mut args = valid();
    let second = args["people"][1]["id"].as_str().unwrap().to_owned();
    args["scenario"]["people"][&second]["retirement"] = json!({"year": 1900, "month": 1});
    let (_, paths) = refused(args);
    assert_eq!(paths, [format!("scenario.people.{second}.retirement")]);
}

#[test]
fn a_cited_source_that_is_not_the_pack_s_default_is_refused() {
    let mut args = valid();
    args["scenario"]["assumptions"]["inflation"] = json!(0.03);
    let (error, paths) = refused(args);
    assert!(error.issues().iter().all(|i| i.code == "assumption_source_mismatch"), "{:?}", error.issues());
    assert_eq!(paths, ["scenario.assumptions.sources.inflation"]);
}
