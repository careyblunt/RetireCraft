//! `project` through the registry, as the GUI, the CLI and MCP call it (docs/07 §9.1, P7). Every check is a relation
//! between runs or between parts of one result: no figure here is one we chose (rule 28, R20).

use retirecraft_ops::project::Output;
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

/// A session holding the sample in memory.
fn session() -> Session {
    let mut session = Session::without_store();
    session.hold(sample::household().unwrap());
    session
}

fn project(session: &mut Session, args: Value) -> Result<Output, OpError> {
    call(session, "project", args).map(|value| serde_json::from_value(value).unwrap())
}

/// The highest net worth of any period.
fn peak(out: &Output) -> f64 {
    out.periods.iter().map(|p| p.net_worth).fold(f64::MIN, f64::max)
}

fn sample_args() -> Value {
    json!({"household": sample::ID, "scenario": sample::SCENARIO})
}

#[test]
fn the_sample_projects_one_period_a_year_from_its_start_to_after_the_last_death() {
    let household = sample::household().unwrap();
    let out = project(&mut session(), sample_args()).unwrap();
    let years: Vec<i32> = out.periods.iter().map(|p| p.tax_year).collect();
    assert_eq!(years.first(), Some(&household.as_of.year));
    assert!(years.windows(2).all(|w| w[1] == w[0] + 1), "one period a tax year: {years:?}");
    // Ages rise by one a year, and the last period is past the life expectancy the scenario gives.
    let ages: Vec<u16> = out.periods.iter().map(|p| p.ages[0]).collect();
    assert!(ages.windows(2).all(|w| w[1] == w[0] + 1), "{ages:?}");
    let expectancy = household.scenarios[0].people.values().next().unwrap().life_expectancy_age;
    assert!(ages.last().is_some_and(|age| *age + 1 >= u16::from(expectancy)), "{ages:?}");
    assert_eq!(out.summary.first.tax_year, years[0]);
    assert_eq!(out.summary.last.tax_year, *years.last().unwrap());
}

#[test]
fn every_result_carries_its_figures_years_with_sources_and_the_disclaimer() {
    let out = project(&mut session(), sample_args()).unwrap();
    assert!(!out.figures.years.is_empty());
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty() && !y.label.is_empty()), "R18: {:?}", out.figures);
    assert!(!out.disclaimer.is_empty());
}

#[test]
fn until_monte_carlo_exists_the_result_says_it_is_one_deterministic_path() {
    let out = project(&mut session(), sample_args()).unwrap();
    assert_eq!(serde_json::to_value(out.method).unwrap(), json!("deterministic"));
}

#[test]
fn a_draft_of_the_scenario_decisions_changes_the_result_and_saves_nothing() {
    let mut session = session();
    let saved = project(&mut session, sample_args()).unwrap();
    let rate = saved.scenario_pack["rate"].as_f64().unwrap();
    let mut args = sample_args();
    args["scenario_pack"] = json!({"rate": (rate + 0.15).min(1.0)});
    let higher = project(&mut session, args).unwrap();
    assert!(higher.summary.total_tax > saved.summary.total_tax, "a higher rate takes more tax");
    let total = |out: &Output| out.periods.iter().map(|p| p.net_worth).sum::<f64>();
    assert!(total(&higher) < total(&saved), "and leaves less over the years");
    assert_eq!(project(&mut session, sample_args()).unwrap(), saved, "the saved scenario is untouched");
}

#[test]
fn the_form_comes_with_the_result_and_names_every_decision_the_scenario_holds() {
    let out = project(&mut session(), sample_args()).unwrap();
    assert!(!out.scenario_fields.is_empty());
    for key in out.scenario_pack.as_object().unwrap().keys() {
        assert!(out.scenario_fields.iter().any(|f| &f.name == key), "no field for `{key}`");
    }
}

#[test]
fn today_s_money_is_less_than_nominal_when_prices_rise() {
    let mut session = session();
    let mut args = sample_args();
    args["real"] = json!(false);
    let nominal = project(&mut session, args.clone()).unwrap();
    args["real"] = json!(true);
    let real = project(&mut session, args).unwrap();
    assert!(!nominal.real && real.real);
    assert!(peak(&real) < peak(&nominal));
    // The first period's flows land at the plan's start, where prices are the plan's own.
    assert_eq!(real.periods[0].income, nominal.periods[0].income);
}

#[test]
fn a_draft_with_a_field_the_pack_does_not_have_is_refused_with_its_path() {
    let mut args = sample_args();
    args["scenario_pack"] = json!({"rate": 0.2, "no_such_field": 1});
    let error = project(&mut session(), args).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert!(error.issues().iter().any(|issue| issue.path.contains("no_such_field")), "R2: {error}");
}

#[test]
fn refusals_have_stable_codes() {
    let mut session = session();
    let cases = [
        (json!({"household": sample::ID, "scenario": "nope"}), "scenario_not_found"),
        (json!({"household": "nope", "scenario": "base"}), "no_data_root"),
        (json!({"household": sample::ID}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "extra": true}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "scenario_pack": 3}), "bad_arguments"),
    ];
    for (args, code) in cases {
        let error = project(&mut session, args.clone()).unwrap_err();
        assert_eq!(error.code(), code, "{args}: {error}");
    }
    assert_eq!(call(&mut session, "no_such_op", json!({})).unwrap_err().code(), "unknown_operation");
}

#[test]
fn a_household_in_the_data_root_projects_as_the_one_held_in_memory() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::new(root.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let mut from_disk = Session::new(store);
    assert_eq!(project(&mut from_disk, sample_args()).unwrap(), project(&mut session(), sample_args()).unwrap());
    let missing = project(&mut from_disk, json!({"household": "nobody", "scenario": "base"})).unwrap_err();
    assert_eq!(missing.code(), "household_not_found");
}

#[test]
fn every_operation_has_an_object_schema_that_names_its_required_arguments() {
    for op in retirecraft_ops::OPERATIONS {
        let schema = (op.schema)();
        assert_eq!(schema["type"], "object", "{}", op.name);
        for required in schema["required"].as_array().into_iter().flatten() {
            let name = required.as_str().unwrap();
            assert!(schema["properties"].get(name).is_some(), "{}: `{name}` is required but not described", op.name);
        }
    }
}
