//! `project` through the registry, as the GUI, the CLI and MCP call it (docs/07 §9.1, P7). Every check is a relation
//! between runs or between parts of one result: no figure here is one we chose (rule 28, R20).

use retirecraft_ops::project::Output;
use retirecraft_ops::project::{MAX_PATHS, MAX_SEED, RunControl};
use retirecraft_ops::{OpError, Session, call, call_with, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

/// A session holding the sample in memory.
fn session() -> Session {
    let session = Session::without_store();
    session.hold(sample::household().unwrap()).unwrap();
    session
}

fn project(session: &Session, args: Value) -> Result<Output, OpError> {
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
    let out = project(&session(), sample_args()).unwrap();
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
    let out = project(&session(), sample_args()).unwrap();
    assert!(!out.figures.years.is_empty());
    assert!(out.figures.years.iter().all(|y| !y.sources.is_empty() && !y.label.is_empty()), "R18: {:?}", out.figures);
    assert!(!out.disclaimer.code.is_empty() && !out.disclaimer.text.is_empty());
    // Later tax years' figures are accounted for too, from the last year listed (P6).
    let later = out.figures.later_years.expect("the rule for later years");
    assert_eq!(Some(later.last.tax_year), out.figures.years.last().map(|y| y.tax_year));
    assert!(later.text.contains(&later.last.label), "{}", later.text);
}

#[test]
fn the_gui_s_path_through_the_registry_gives_what_call_gives() {
    // The desktop app runs the operation on a worker thread with a run control; the result must not depend on it.
    let session = session();
    let mut args = sample_args();
    args["paths"] = json!(100);
    let plain = call(&session, "project", args.clone()).unwrap();
    let control = RunControl::default();
    let with_control = call_with(&session, "project", args, Some(&control)).unwrap();
    assert_eq!(with_control, plain);
    assert!(control.progress.load(std::sync::atomic::Ordering::Relaxed) > 0, "progress reached the control");
}

#[test]
fn a_cancelled_run_is_refused_as_cancelled() {
    let control = RunControl::default();
    control.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let error = call_with(&session(), "project", sample_args(), Some(&control)).unwrap_err();
    assert_eq!(error.code(), "cancelled");
}

#[test]
fn by_default_monte_carlo_gives_ordered_bands_for_every_tax_year_and_a_share_of_paths() {
    let out = project(&session(), sample_args()).unwrap();
    assert_eq!(serde_json::to_value(out.method).unwrap(), json!("monte_carlo"));
    let mc = out.monte_carlo.expect("a Monte Carlo result");
    assert!((0.0..=1.0).contains(&mc.success_rate));
    let years: Vec<i32> = mc.bands.iter().map(|b| b.tax_year).collect();
    let table: Vec<i32> = out.periods.iter().map(|p| p.tax_year).collect();
    assert_eq!(years, table, "one band a tax year, the table's years");
    for b in &mc.bands {
        assert!(b.p10 <= b.p25 && b.p25 <= b.p50 && b.p50 <= b.p75 && b.p75 <= b.p90, "{b:?}");
    }
    assert!(mc.bands.iter().any(|b| b.p90 > b.p10), "the paths spread");
}

#[test]
fn the_same_input_and_seed_give_the_same_result_and_another_seed_other_paths() {
    let session = session();
    let mut args = sample_args();
    args["paths"] = json!(200);
    let first = project(&session, args.clone()).unwrap();
    assert_eq!(project(&session, args.clone()).unwrap(), first, "R6");
    args["seed"] = json!(7);
    let other = project(&session, args).unwrap();
    assert_eq!(other.monte_carlo.as_ref().map(|m| m.paths), Some(200));
    assert_ne!(other.monte_carlo.map(|m| m.bands), first.monte_carlo.map(|m| m.bands));
}

#[test]
fn the_deterministic_method_runs_the_one_path_and_no_monte_carlo() {
    let mut args = sample_args();
    let both = project(&session(), args.clone()).unwrap();
    args["method"] = json!("deterministic");
    let one = project(&session(), args).unwrap();
    assert!(one.monte_carlo.is_none());
    assert_eq!(one.periods, both.periods, "the table is the same path either way");
}

#[test]
fn a_draft_of_the_scenario_decisions_changes_the_result_and_saves_nothing() {
    let session = session();
    let saved = project(&session, sample_args()).unwrap();
    let rate = saved.scenario_pack["rate"].as_f64().unwrap();
    let mut args = sample_args();
    args["scenario_pack"] = json!({"rate": (rate + 0.15).min(1.0)});
    let higher = project(&session, args).unwrap();
    assert!(higher.summary.total_tax > saved.summary.total_tax, "a higher rate takes more tax");
    let total = |out: &Output| out.periods.iter().map(|p| p.net_worth).sum::<f64>();
    assert!(total(&higher) < total(&saved), "and leaves less over the years");
    assert_eq!(project(&session, sample_args()).unwrap(), saved, "the saved scenario is untouched");
}

#[test]
fn the_form_comes_with_the_result_and_names_every_decision_the_scenario_holds() {
    let out = project(&session(), sample_args()).unwrap();
    assert!(!out.scenario_fields.is_empty());
    for key in out.scenario_pack.as_object().unwrap().keys() {
        assert!(out.scenario_fields.iter().any(|f| &f.name == key), "no field for `{key}`");
    }
}

#[test]
fn today_s_money_is_less_than_nominal_when_prices_rise() {
    let session = session();
    let mut args = sample_args();
    args["real"] = json!(false);
    let nominal = project(&session, args.clone()).unwrap();
    args["real"] = json!(true);
    let real = project(&session, args).unwrap();
    assert!(!nominal.real && real.real);
    assert!(peak(&real) < peak(&nominal));
    // The first period's flows land at the plan's start, where prices are the plan's own.
    assert_eq!(real.periods[0].income, nominal.periods[0].income);
}

#[test]
fn a_draft_with_a_field_the_pack_does_not_have_is_refused_with_its_path() {
    let mut args = sample_args();
    args["scenario_pack"] = json!({"rate": 0.2, "no_such_field": 1});
    let error = project(&session(), args).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert!(error.issues().iter().any(|issue| issue.path.contains("no_such_field")), "R2: {error}");
}

#[test]
fn refusals_have_stable_codes() {
    let session = session();
    let cases = [
        (json!({"household": sample::ID, "scenario": "nope"}), "scenario_not_found"),
        (json!({"household": "nope", "scenario": "base"}), "no_data_root"),
        (json!({"household": sample::ID}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "extra": true}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "scenario_pack": 3}), "bad_arguments"),
        // The schema's ranges hold in the operation too, not only in a client that reads the schema.
        (json!({"household": sample::ID, "scenario": "base", "paths": 0}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "paths": MAX_PATHS + 1}), "bad_arguments"),
        (json!({"household": sample::ID, "scenario": "base", "seed": MAX_SEED + 1}), "bad_arguments"),
    ];
    for (args, code) in cases {
        let error = project(&session, args.clone()).unwrap_err();
        assert_eq!(error.code(), code, "{args}: {error}");
    }
    assert_eq!(call(&session, "no_such_op", json!({})).unwrap_err().code(), "unknown_operation");
}

#[test]
fn a_household_in_the_data_root_projects_as_the_one_held_in_memory() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::new(root.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let from_disk = Session::new(store);
    assert_eq!(project(&from_disk, sample_args()).unwrap(), project(&session(), sample_args()).unwrap());
    let missing = project(&from_disk, json!({"household": "nobody", "scenario": "base"})).unwrap_err();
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

#[test]
fn a_figures_file_in_the_data_root_changes_the_run_and_marks_its_figures_edited() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::new(root.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store);
    let built = project(&session, sample_args()).unwrap();
    assert!(!built.figures.edited, "no figures file, nothing edited");
    let year = built.figures.years[0].clone();
    let dir = root.path().join("figures");
    std::fs::create_dir_all(&dir).unwrap();
    let file_for = |tax_year: i32| dir.join(format!("{}-{tax_year}.yaml", built.pack));
    let file = file_for(year.tax_year);
    // A figures file as a person writes it: YAML, one change of one figure.
    let write = |path: &std::path::Path, tax_year: i32, revision: u32, figure: &str| {
        let text = format!("schema_version: 1\nyears:\n  {tax_year}:\n    revision: {revision}\n    {figure}\n");
        std::fs::write(path, text).unwrap();
    };
    let name = |path: &std::path::Path| path.file_name().unwrap().to_string_lossy().into_owned();

    // No zero-rate band taxes all income.
    write(&file, year.tax_year, year.revision, "zero_rate_band: 0");
    let edited = project(&session, sample_args()).unwrap();
    assert!(edited.figures.edited);
    assert!(edited.summary.total_tax > built.summary.total_tax, "a smaller band takes more tax");

    // A change made against another revision keeps the user's value and says so (§8.2).
    write(&file, year.tax_year, year.revision + 1, "zero_rate_band: 0");
    let stale = project(&session, sample_args()).unwrap();
    assert_eq!(stale.summary.total_tax, edited.summary.total_tax);
    assert!(stale.warnings.len() > edited.warnings.len(), "{:?}", stale.warnings);

    // A figure the pack doesn't have is refused, naming the file.
    write(&file, year.tax_year, year.revision, "no_such_figure: 1");
    let error = project(&session, sample_args()).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert!(
        error.issues().iter().any(|i| i.path.contains(&name(&file)) && i.path.contains("no_such_figure")),
        "{error}"
    );
    std::fs::remove_file(&file).unwrap();

    // So is a year with no built-in figures.
    let later_year = built.figures.years.iter().map(|y| y.tax_year).max().unwrap() + 1;
    let later = file_for(later_year);
    write(&later, later_year, year.revision, "zero_rate_band: 0");
    let error = project(&session, sample_args()).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert!(error.issues().iter().any(|i| i.path.contains(&name(&later))), "{error}");
}

#[test]
fn a_field_s_help_and_unit_reach_the_form() {
    use retirecraft_core::schema::{FieldSpec, FieldType};
    use retirecraft_ops::project::FieldOut;
    let spec = FieldSpec {
        name: "years",
        label_key: "Years",
        ty: FieldType::Integer { min: Some(0), max: None },
        required: false,
        shown_when: None,
        help_key: Some("How many years"),
        unit_key: Some("years"),
        advanced: false,
    };
    let out = FieldOut::from(&spec);
    assert_eq!((out.help.as_deref(), out.unit.as_deref()), (spec.help_key, spec.unit_key));
    let bare = FieldOut::from(&FieldSpec { help_key: None, unit_key: None, ..spec });
    assert_eq!((bare.help, bare.unit), (None, None));
}

#[test]
fn the_disclaimer_names_no_kind_of_adviser_so_it_suits_every_pack() {
    // The wording was UK's ("a regulated adviser") on every pack's results (#596); no pack's results may point to one.
    let out = project(&session(), sample_args()).unwrap();
    assert!(!out.disclaimer.text.to_lowercase().contains("regulated"), "{}", out.disclaimer.text);
}
