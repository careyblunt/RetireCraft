//! `retirecraft-cli project` (docs/07 §9.3, RFC-0018): a table on stdout, JSON only with `--json`, errors on stderr.

use std::ffi::OsString;
use std::path::Path;

use serde_json::Value;

use crate::support::{args, run};

/// A data folder holding the flat pack's sample household.
fn data_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let households = root.path().join("households");
    std::fs::create_dir_all(&households).unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/households/flat-sample.yaml");
    std::fs::copy(sample, households.join("flat-sample.yaml")).unwrap();
    root
}

fn project(root: &Path, extra: &[&str]) -> Vec<OsString> {
    let mut words = args(&["project", "--household", "flat-sample", "--scenario", "base", "--data-dir"]);
    words.push(root.into());
    words.extend(extra.iter().map(OsString::from));
    words
}

#[test]
fn json_prints_one_json_document_and_nothing_else() {
    let root = data_root();
    let outcome = run(&project(root.path(), &["--json"]), b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(outcome.err.is_empty(), "{}", outcome.err);
    let value: Value = serde_json::from_slice(&outcome.out).expect("stdout is JSON only");
    assert!(value["periods"].as_array().is_some_and(|periods| !periods.is_empty()));
    assert_eq!(value["method"], "monte_carlo", "Monte Carlo is the default");
    assert_eq!(value["monte_carlo"]["paths"], 1000, "the default path count");
}

#[test]
fn paths_and_deterministic_change_what_runs_and_the_table_says_which() {
    let root = data_root();
    let few = run(&project(root.path(), &["--json", "--paths", "50"]), b"");
    let few: Value = serde_json::from_slice(&few.out).unwrap();
    assert_eq!(few["monte_carlo"]["paths"], 50);
    let one = run(&project(root.path(), &["--json", "--deterministic"]), b"");
    let one: Value = serde_json::from_slice(&one.out).unwrap();
    assert_eq!(one["method"], "deterministic");
    assert!(one["monte_carlo"].is_null());
    let table = String::from_utf8(run(&project(root.path(), &["--paths", "50"]), b"").out).unwrap();
    assert!(table.contains("of simulated paths last to the end of the plan"), "{table}");
    let table = String::from_utf8(run(&project(root.path(), &["--deterministic"]), b"").out).unwrap();
    assert!(!table.contains("simulated paths"), "{table}");
    let refused = run(&project(root.path(), &["--paths", "0"]), b"");
    assert_eq!(refused.code, 2, "a path count outside 1 to 10,000 is refused");
}

#[test]
fn the_table_has_a_row_for_every_tax_year_with_the_figures_and_the_disclaimer() {
    let root = data_root();
    let json = run(&project(root.path(), &["--json"]), b"");
    let value: Value = serde_json::from_slice(&json.out).unwrap();
    let outcome = run(&project(root.path(), &[]), b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(outcome.err.is_empty());
    let table = String::from_utf8(outcome.out).unwrap();
    for period in value["periods"].as_array().unwrap() {
        let label = period["label"].as_str().unwrap();
        assert!(table.lines().any(|line| line.starts_with(label)), "no row for {label}");
    }
    for year in value["figures"]["years"].as_array().unwrap() {
        assert!(table.contains(year["label"].as_str().unwrap()));
    }
    assert!(table.contains(value["disclaimer"].as_str().unwrap()), "R18: the disclaimer is printed");
    assert!(table.contains("sample"), "a sample is labelled as one");
}

#[test]
fn real_and_nominal_differ_and_cannot_be_asked_for_together() {
    let root = data_root();
    let real = run(&project(root.path(), &["--json", "--real"]), b"");
    let nominal = run(&project(root.path(), &["--json", "--nominal"]), b"");
    let (real, nominal): (Value, Value) =
        (serde_json::from_slice(&real.out).unwrap(), serde_json::from_slice(&nominal.out).unwrap());
    assert_eq!((real["real"].as_bool(), nominal["real"].as_bool()), (Some(true), Some(false)));
    assert_ne!(real["periods"], nominal["periods"]);
    let both = run(&project(root.path(), &["--real", "--nominal"]), b"");
    assert_eq!(both.code, 2);
    assert!(both.out.is_empty());
}

#[test]
fn a_household_that_is_not_there_fails_with_the_error_on_stderr_only() {
    let root = data_root();
    let mut words = args(&["project", "--household", "nobody", "--scenario", "base", "--json", "--data-dir"]);
    words.push(root.path().into());
    let outcome = run(&words, b"");
    assert_eq!(outcome.code, 1);
    assert!(outcome.out.is_empty());
    assert!(outcome.err.starts_with("error: ") && outcome.err.contains("nobody"), "{}", outcome.err);
}

#[test]
fn a_scenario_that_is_not_there_names_the_ones_that_are() {
    let root = data_root();
    let mut words = args(&["project", "--household", "flat-sample", "--scenario", "nope", "--data-dir"]);
    words.push(root.path().into());
    let outcome = run(&words, b"");
    assert_eq!(outcome.code, 1);
    assert!(outcome.err.contains("nope") && outcome.err.contains("base"), "{}", outcome.err);
}
