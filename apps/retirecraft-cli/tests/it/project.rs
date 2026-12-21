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

/// The flat sample with a home and a mortgage on it, so net worth has all three kinds of part.
fn data_root_with_home() -> tempfile::TempDir {
    let root = data_root();
    let file = root.path().join("households").join("flat-sample.yaml");
    let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
    let parts = "liabilities:
- id: mortgage
  name: Mortgage
  kind: Mortgage
  owners:
  - - alex
    - 1.0
  observations:
  - as_of:
      year: 2026
      month: 1
    balance: 120000.0
  rate:
  - from:
      year: 2026
      month: 1
    annual_rate: 0.04
  repayment:
    Payment:
      monthly: 900.0
  secured_on: home
properties:
- id: home
  name: Home
  usage: MainHome
  owners:
  - - alex
    - 1.0
  observations:
  - as_of:
      year: 2026
      month: 1
    value: 300000.0
  cost_basis: null
  growth: None
  pack: {}
";
    let text = text.replace("liabilities: []\nproperties: []\n", parts);
    assert!(text.contains("secured_on: home"), "the fixture's empty lists moved");
    std::fs::write(&file, text).unwrap();
    root
}

/// The whole units in a cell the table wrote for the system's region: its digits, negative with a minus sign or in
/// brackets. The table writes no minor units.
fn units(cell: &str) -> f64 {
    let digits: String = cell.chars().filter(char::is_ascii_digit).collect();
    let value: f64 = digits.parse().unwrap_or_else(|_| panic!("no amount in {cell:?}"));
    if cell.contains(['-', '\u{2212}', '(']) { -value } else { value }
}

#[test]
fn the_table_sums_net_worth_s_parts_by_kind_and_json_gives_each_one() {
    let root = data_root_with_home();
    let json = run(&project(root.path(), &["--json", "--deterministic"]), b"");
    assert_eq!(json.code, 0, "{}", json.err);
    let value: Value = serde_json::from_slice(&json.out).unwrap();
    let first = &value["periods"][0];
    assert!(
        first["accounts"].as_array().is_some_and(|parts| parts.len() == value["accounts"].as_array().unwrap().len())
    );
    let outcome = run(&project(root.path(), &["--deterministic"]), b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    let table = String::from_utf8(outcome.out).unwrap();
    // Cells are joined by two spaces and padded with spaces; no cell holds a run of two.
    let cells = |line: &str| -> Vec<String> {
        line.split("  ").map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect()
    };
    let header = cells(table.lines().find(|line| line.starts_with("Tax year")).unwrap());
    let column = |name: &str| header.iter().position(|h| h == name).unwrap_or_else(|| panic!("{name}: {header:?}"));
    let (net, accounts, property, debts) =
        (column("Net worth"), column("Accounts"), column("Property"), column("Debts"));
    let mut owed = 0;
    for period in value["periods"].as_array().unwrap() {
        let label = period["label"].as_str().unwrap();
        let row = cells(table.lines().find(|line| line.starts_with(label)).unwrap());
        let amount = |i: usize| units(&row[i]);
        // Debts are balances owed, written as positive amounts and taken away. Each cell is rounded to whole units on
        // its own, so the relation holds within a unit for each cell but one.
        let parts = amount(accounts) + amount(property) - amount(debts);
        assert!((parts - amount(net)).abs() <= 3.0, "{label}: {row:?}");
        // Each kind's column is the sum of that kind in the JSON, within its rounding to whole units.
        for (i, key) in [(accounts, "accounts"), (property, "properties"), (debts, "debts")] {
            let sum: f64 = period[key].as_array().unwrap().iter().map(|p| p["amount"].as_f64().unwrap()).sum();
            assert!((amount(i) - sum).abs() <= 1.0, "{label} {key}: {} against {sum}", row[i]);
        }
        owed += usize::from(amount(debts) > 0.0);
    }
    assert!(owed > 0, "the mortgage is owed in some year");
    // The sample alone holds accounts and no property or debt, so only accounts have a column.
    let root = data_root();
    let table = String::from_utf8(run(&project(root.path(), &["--deterministic"]), b"").out).unwrap();
    let header = table.lines().find(|line| line.starts_with("Tax year")).unwrap();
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

#[test]
fn the_table_says_each_warning_in_its_text_and_never_as_its_code_while_json_keeps_the_code() {
    let root = tempfile::tempdir().unwrap();
    let households = root.path().join("households");
    std::fs::create_dir_all(&households).unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/households/us-illinois-couple.yaml");
    std::fs::copy(sample, households.join("us-illinois-couple.yaml")).unwrap();
    let mut words = args(&["project", "--household", "us-illinois-couple", "--scenario", "retire-at-65"]);
    words.extend(["--deterministic", "--data-dir"].map(OsString::from));
    words.push(root.path().into());
    let table = run(&words, b"");
    assert_eq!(table.code, 0, "{}", table.err);
    words.push("--json".into());
    let json: Value = serde_json::from_slice(&run(&words, b"").out).unwrap();
    let warnings = json["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty(), "the sample raises warnings");
    let table = String::from_utf8(table.out).unwrap();
    let lines: Vec<&str> = table.lines().filter(|l| l.starts_with("Warning: ")).collect();
    assert_eq!(lines.len(), warnings.len(), "one line for each warning: {table}");
    for warning in warnings {
        let (code, message) = (warning["code"].as_str().unwrap(), warning["message"].as_str().unwrap());
        assert!(!message.is_empty() && message != code, "the automation output keeps both: {warning}");
        assert!(lines.iter().any(|l| l.contains(message)), "{code} is said in its text: {table}");
        assert!(lines.iter().all(|l| !l.contains(code)), "{code} is not shown as a code: {table}");
    }
}
