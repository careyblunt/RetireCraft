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

#[test]
fn a_value_out_of_range_is_refused_by_the_operation_as_call_refuses_it() {
    let root = sample_root();
    let group = run(
        &in_root(root.path(), &["monte-carlo", "--household", "flat-sample", "--scenario", "base", "--paths", "0"]),
        b"",
    );
    let call = run(
        &in_root(
            root.path(),
            &["call", "monte_carlo", "--args", r#"{"household":"flat-sample","scenario":"base","paths":0}"#],
        ),
        b"",
    );
    assert_eq!(group.code, 2);
    assert!(group.err.starts_with("error: bad_arguments: "), "{}", group.err);
    assert_eq!((group.code, &group.err, &group.out), (call.code, &call.err, &call.out));
}

#[test]
fn a_preview_says_how_to_apply_it_from_the_command_line() {
    let root = sample_root();
    clone_scenario(root.path(), "alt");
    let preview = json(&run(&in_root(root.path(), &["scenario", "delete", "--household", "flat-sample", "alt"]), b""));
    let next = preview["next"].as_str().unwrap();
    assert!(next.contains("--token") && next.contains(preview["preview_token"].as_str().unwrap()), "{next}");
    assert!(!next.contains("undo") || next.contains("cannot be undone"), "{next}");
    assert!(!next.contains("confirm: true"), "{next}");
    assert!(!next.contains("  "), "{next}");
}

#[test]
fn a_change_saved_by_a_run_is_reported_beside_the_result() {
    let root = sample_root();
    let cloned = json(&run(
        &in_root(root.path(), &["scenario", "clone", "--household", "flat-sample", "base", "alt", "alt"]),
        b"",
    ));
    assert_eq!(cloned["saved"][0]["household"], "flat-sample");
    assert_eq!(cloned["saved"][0]["written"], true);
}

#[test]
fn a_token_for_a_figures_reset_is_refused_after_the_figures_file_changes() {
    let root = sample_root();
    let figures = json(&run(&in_root(root.path(), &["figures", "get", "--pack", "flat"]), b""));
    let year = figures["years"][0]["tax_year"].as_i64().unwrap().to_string();
    let set = |value: &str| {
        let outcome =
            run(&in_root(root.path(), &["figures", "set", "--pack", "flat", "--tax-year", &year, value]), b"");
        assert_eq!(outcome.code, 0, "{}", outcome.err);
    };
    set(r#"{"zero_rate_band": 1.0}"#);
    let reset = ["figures", "reset", "--pack", "flat", "--tax-year", &year];
    let preview = json(&run(&in_root(root.path(), &reset), b""));
    let token = preview["preview_token"].as_str().unwrap().to_owned();

    // The same figure, another value: the preview lists the same ids, the file is not the one it was made against.
    set(r#"{"zero_rate_band": 2.0}"#);
    let mut with_token = reset.to_vec();
    with_token.extend(["--token", &token]);
    let refused = run(&in_root(root.path(), &with_token), b"");
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.starts_with("error: preview_token_stale: "), "{}", refused.err);
}

/// Every file under `root` with its bytes.
fn tree(root: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn a_read_only_operation_leaves_the_data_folder_as_it_was() {
    let root = sample_root();
    let before = tree(root.path());
    for words in [
        &["scenario", "list", "--household", "flat-sample"][..],
        &["event", "timeline", "--household", "flat-sample", "--scenario", "base"],
        &["figures", "get", "--pack", "flat"],
        &["project", "--household", "flat-sample", "--scenario", "base", "--deterministic", "--json"],
    ] {
        let outcome = run(&in_root(root.path(), words), b"");
        assert_eq!(outcome.code, 0, "{words:?}: {}", outcome.err);
    }
    assert_eq!(tree(root.path()), before);
}

#[test]
fn a_previews_text_has_no_runs_of_spaces_on_either_surface() {
    use retirecraft_cli::token::{Surface, announce};
    for surface in [Surface::Cli, Surface::Mcp] {
        let mut preview = serde_json::json!({"preview": true, "next": "registry text"});
        announce(&mut preview, "abc", surface);
        let next = preview["next"].as_str().unwrap();
        assert!(next.contains("abc") && !next.contains("  "), "{next}");
        assert_eq!(preview["preview_token"], "abc");
    }
}

#[test]
fn the_household_operations_are_reachable_and_a_deletion_previews_with_a_token() {
    let root = sample_root();
    let call = |op: &str, args: &str| run(&in_root(root.path(), &["call", op, "--args", args]), b"");
    let listed = json(&call("list_households", "{}"));
    assert!(listed["households"].as_array().unwrap().iter().any(|h| h["id"] == "flat-sample"));

    // A rename is an edit, saved when the command ends.
    json(&call("rename_household", r#"{"household":"flat-sample","name":"Renamed"}"#));
    assert!(String::from_utf8(household_file(root.path())).unwrap().contains("name: Renamed"));

    let before = household_file(root.path());
    let preview = json(&call("delete_household", r#"{"household":"flat-sample"}"#));
    assert_eq!(preview["preview"], true);
    assert_eq!(household_file(root.path()), before, "a preview changes nothing");
    let token = preview["preview_token"].as_str().unwrap().to_owned();
    let applied = run(
        &in_root(
            root.path(),
            &["call", "delete_household", "--args", r#"{"household":"flat-sample"}"#, "--token", &token],
        ),
        b"",
    );
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(!root.path().join("households").join("flat-sample.yaml").exists());
    assert!(json(&call("list_households", "{}"))["households"].as_array().unwrap().is_empty());
}

#[test]
fn a_household_file_that_does_not_read_can_be_restored_with_a_token_from_another_run() {
    let root = sample_root();
    let call = |op: &str, args: &str| run(&in_root(root.path(), &["call", op, "--args", args]), b"");
    json(&call("rename_household", r#"{"household":"flat-sample","name":"Renamed"}"#));
    let saved = household_file(root.path());
    let snapshots = json(&call("list_snapshots", r#"{"household":"flat-sample"}"#));
    let number = snapshots["snapshots"][0]["snapshot"].as_u64().unwrap().to_string();
    let file = root.path().join("households").join("flat-sample.yaml");
    std::fs::write(&file, [0xffu8, 0xfe, 0x00]).unwrap();

    let args = format!(r#"{{"household":"flat-sample","snapshot":{number}}}"#);
    let preview = json(&call("restore_snapshot", &args));
    assert!(preview["current_unreadable"].is_object(), "{preview}");
    let token = preview["preview_token"].as_str().unwrap().to_owned();
    let applied = run(&in_root(root.path(), &["call", "restore_snapshot", "--args", &args, "--token", &token]), b"");
    assert_eq!(applied.code, 0, "{}", applied.err);
    let restored = household_file(root.path());
    assert_ne!(restored, saved, "the snapshot from before the rename");
    assert!(String::from_utf8(restored).unwrap().contains("id: flat-sample"), "the file reads again");
}

/// A figures file under `fixtures/figures`.
fn figures_fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/figures").join(name).to_str().unwrap().to_owned()
}

#[test]
fn figures_check_reads_a_file_and_names_it_in_what_it_finds() {
    let root = sample_root();
    let before = tree(root.path());
    // Named `<pack>-<year>.yaml`, so its name gives the pack.
    let good = figures_fixture("flat-2026.yaml");
    let checked = json(&run(&in_root(root.path(), &["figures", "check", &good]), b""));
    assert_eq!(checked["pack"], "flat");
    assert_eq!(checked["years"].as_array().unwrap().len(), 1, "{checked}");

    // A value the pack refuses: the issue names the file, on stderr only.
    let bad = figures_fixture("flat-out-of-range.yaml");
    let refused = run(&in_root(root.path(), &["figures", "check", "--pack", "flat", &bad]), b"");
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.out.is_empty());
    assert!(refused.err.starts_with("error: invalid_plan: "), "{}", refused.err);
    assert!(refused.err.contains("flat-out-of-range.yaml"), "{}", refused.err);

    // The pack the name gives is the file's: another is refused.
    let other = run(&in_root(root.path(), &["figures", "check", "--pack", "uk", &good]), b"");
    assert_eq!(other.code, 1, "{}", other.err);
    assert!(other.out.is_empty());
    assert!(other.err.starts_with("error: figures_pack_mismatch: "), "{}", other.err);
    assert_eq!(tree(root.path()), before, "checking a file changes nothing");
}
