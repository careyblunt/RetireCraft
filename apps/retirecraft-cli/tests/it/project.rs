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
    let later = value["figures"]["later_years"]["text"].as_str().unwrap();
    assert!(table.contains(later), "P6: how later tax years get their figures is printed");
    assert!(table.contains(value["disclaimer"]["text"].as_str().unwrap()), "R18: the disclaimer is printed");
    assert!(table.contains("sample"), "a sample is labelled as one");
}

#[test]
fn the_table_sums_net_worth_s_parts_by_kind_and_json_gives_each_one() {
    let root = data_root();
    let json = run(&project(root.path(), &["--json", "--deterministic"]), b"");
    let value: Value = serde_json::from_slice(&json.out).unwrap();
    let first = &value["periods"][0];
    assert!(
        first["accounts"].as_array().is_some_and(|parts| parts.len() == value["accounts"].as_array().unwrap().len())
    );
    let table = String::from_utf8(run(&project(root.path(), &["--deterministic"]), b"").out).unwrap();
    let header = table.lines().find(|line| line.starts_with("Tax year")).unwrap();
    // The sample holds accounts and no property or debt, so only accounts have a column.
    assert!(header.contains("Accounts"), "{header}");
    assert!(!header.contains("Property") && !header.contains("Debts"), "{header}");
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
fn a_household_id_that_is_a_path_is_a_usage_error() {
    let root = data_root();
    let mut words = args(&["project", "--household", "../flat-sample", "--scenario", "base", "--data-dir"]);
    words.push(root.path().into());
    let outcome = run(&words, b"");
    assert_eq!(outcome.code, 2, "{}", outcome.err);
    assert!(outcome.out.is_empty());
}

/// A reader that stops after its first write, as `| head -1` does.
struct ClosesEarly {
    written: usize,
}

impl std::io::Write for ClosesEarly {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.written > 0 {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.written += buf.len();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_reader_that_closes_early_ends_the_run_quietly() {
    let root = data_root();
    let (mut out, mut err) = (ClosesEarly { written: 0 }, Vec::new());
    let words = project(root.path(), &["--paths", "10"]);
    let code = retirecraft_cli::run_with_input(words, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
    assert_eq!(code, 0);
    assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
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
