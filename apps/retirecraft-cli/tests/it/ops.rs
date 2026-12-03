//! `call`, `tools` and the subcommands that mirror the operations (docs/07 §9.3), and destructive operations with their
//! preview tokens (§9.4), through `run`.

use std::path::Path;

use serde_json::Value;

use crate::support::{Outcome, in_root, run, sample_root};

fn json(outcome: &Outcome) -> Value {
    assert!(outcome.err.is_empty(), "stderr: {}", outcome.err);
    serde_json::from_slice(&outcome.out).expect("stdout is JSON only")
}

fn household_file(root: &Path) -> Vec<u8> {
    std::fs::read(root.join("households").join("flat-sample.yaml")).unwrap()
}

fn scenario_ids(root: &Path) -> Vec<String> {
    let listed = json(&run(&in_root(root, &["scenario", "list", "--household", "flat-sample"]), b""));
    let mut ids: Vec<String> =
        listed["scenarios"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_owned()).collect();
    ids.sort();
    ids
}

fn clone_scenario(root: &Path, id: &str) {
    let outcome = run(&in_root(root, &["scenario", "clone", "--household", "flat-sample", "base", id, id]), b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
}

#[test]
fn a_subcommand_gives_what_call_gives() {
    let root = sample_root();
    let by_group = run(&in_root(root.path(), &["scenario", "list", "--household", "flat-sample"]), b"");
    let by_call =
        run(&in_root(root.path(), &["call", "list_scenarios", "--args", r#"{"household": "flat-sample"}"#]), b"");
    assert_eq!(by_group.code, 0, "{}", by_group.err);
    assert_eq!(by_group.out, by_call.out);
    assert!(!json(&by_call)["scenarios"].as_array().unwrap().is_empty());

    // A failure is the same too: the same code and the same words.
    let group = run(&in_root(root.path(), &["scenario", "clone", "--household", "flat-sample", "nope", "x", "x"]), b"");
    let call = run(
        &in_root(
            root.path(),
            &["call", "clone_scenario", "--args", r#"{"household":"flat-sample","from":"nope","id":"x","name":"x"}"#],
        ),
        b"",
    );
    assert_ne!(group.code, 0);
    assert_eq!((group.code, &group.err, &group.out), (call.code, &call.err, &call.out));
    assert!(group.err.starts_with("error: scenario_not_found: "), "{}", group.err);
}

#[test]
fn an_unknown_operation_and_bad_arguments_are_usage_errors_with_the_code_on_stderr_only() {
    let root = sample_root();
    let unknown = run(&in_root(root.path(), &["call", "no_such_op"]), b"");
    assert_eq!(unknown.code, 2);
    assert!(unknown.out.is_empty());
    assert!(unknown.err.starts_with("error: unknown_operation: "), "{}", unknown.err);
    assert_eq!(unknown.err.lines().count(), 1);

    let wrong = run(&in_root(root.path(), &["call", "list_scenarios", "--args", r#"{"household": 7}"#]), b"");
    assert_eq!(wrong.code, 2);
    assert!(wrong.out.is_empty());
    assert!(wrong.err.starts_with("error: bad_arguments: "), "{}", wrong.err);

    let not_json = run(&in_root(root.path(), &["call", "about", "--args", "{nope"]), b"");
    assert_eq!(not_json.code, 2);
    assert!(not_json.out.is_empty());
    assert!(not_json.err.starts_with("error: bad_arguments: "), "{}", not_json.err);
}

#[test]
fn tools_lists_every_operation_and_json_adds_its_schema() {
    let plain = run(&crate::support::args(&["tools"]), b"");
    assert_eq!(plain.code, 0, "{}", plain.err);
    let text = String::from_utf8(plain.out).unwrap();
    let all = json(&run(&crate::support::args(&["tools", "--json"]), b""));
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), retirecraft_ops::OPERATIONS.len());
    for op in all {
        let name = op["name"].as_str().unwrap();
        assert!(text.lines().any(|line| line.starts_with(name)), "{name} is not listed");
        assert!(op["description"].as_str().is_some_and(|d| !d.is_empty()), "{name}");
        assert!(op["schema"].is_object(), "{name}");
    }
}

#[test]
fn a_change_is_saved_when_the_command_ends() {
    let root = sample_root();
    assert!(!scenario_ids(root.path()).contains(&"alt".to_owned()));
    let before = household_file(root.path());
    clone_scenario(root.path(), "alt");
    assert_ne!(household_file(root.path()), before);
    assert!(scenario_ids(root.path()).contains(&"alt".to_owned()), "a later run sees it");
}

#[test]
fn a_destructive_operation_without_confirm_previews_and_changes_nothing() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    let before = household_file(root.path());
    for words in [
        &["scenario", "delete", "--household", "flat-sample", "alt"][..],
        &["call", "delete_scenario", "--args", r#"{"household":"flat-sample","id":"alt"}"#],
    ] {
        let outcome = run(&in_root(root.path(), words), b"");
        let preview = json(&outcome);
        assert_eq!(outcome.code, 0);
        assert_eq!(preview["preview"], true, "{words:?}");
        assert!(preview["preview_token"].as_str().is_some_and(|t| !t.is_empty()), "{words:?}");
        assert_eq!(household_file(root.path()), before, "{words:?}");
    }
    assert!(scenario_ids(root.path()).contains(&"alt".to_owned()));
}

#[test]
fn confirm_applies_a_destructive_operation() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    let outcome =
        run(&in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt", "--confirm"]), b"");
    assert_eq!(outcome.code, 0, "{}", outcome.err);
    assert!(json(&outcome).get("preview").is_none());
    assert!(!scenario_ids(root.path()).contains(&"alt".to_owned()));
}

#[test]
fn a_token_from_one_run_applies_that_change_in_another() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    let preview = json(&run(&in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt"]), b""));
    let token = preview["preview_token"].as_str().unwrap().to_owned();
    let applied = run(
        &in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt", "--token", &token]),
        b"",
    );
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(!scenario_ids(root.path()).contains(&"alt".to_owned()));
}

#[test]
fn a_token_is_refused_after_the_household_file_changes() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    let preview = json(&run(&in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt"]), b""));
    let token = preview["preview_token"].as_str().unwrap().to_owned();

    // Something else changes the household: the preview of deleting `alt` is the same, the file is not.
    let renamed =
        run(&in_root(root.path(), &["scenario", "rename", "--household", "flat-sample", "base", "Renamed"]), b"");
    assert_eq!(renamed.code, 0, "{}", renamed.err);
    let before = household_file(root.path());

    let refused = run(
        &in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt", "--token", &token]),
        b"",
    );
    assert_eq!(refused.code, 1);
    assert!(refused.out.is_empty());
    assert!(refused.err.starts_with("error: preview_token_stale: "), "{}", refused.err);
    assert_eq!(household_file(root.path()), before);
    assert!(scenario_ids(root.path()).contains(&"alt".to_owned()));
}

#[test]
fn a_token_is_refused_for_a_different_change() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    clone_scenario(root.path(), "other");
    let preview = json(&run(&in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt"]), b""));
    let token = preview["preview_token"].as_str().unwrap().to_owned();
    let before = household_file(root.path());
    let refused = run(
        &in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "other", "--token", &token]),
        b"",
    );
    assert_eq!(refused.code, 1);
    assert!(refused.err.starts_with("error: preview_token_stale: "), "{}", refused.err);
    assert_eq!(household_file(root.path()), before);
}

#[test]
fn call_refuses_confirm_on_an_operation_that_is_not_destructive() {
    let root = sample_root();
    let before = household_file(root.path());
    let outcome = run(
        &in_root(root.path(), &["call", "list_scenarios", "--args", r#"{"household":"flat-sample"}"#, "--confirm"]),
        b"",
    );
    assert_eq!(outcome.code, 2);
    assert!(outcome.out.is_empty());
    assert!(outcome.err.starts_with("error: bad_arguments: "), "{}", outcome.err);
    assert_eq!(household_file(root.path()), before);
}
