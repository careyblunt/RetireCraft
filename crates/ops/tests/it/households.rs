//! The Households group (docs/07 §9.2, #148) over a data folder of its own: what each operation does to the folder
//! and to the session, as relations between before and after (rule 28).

use retirecraft_core::model::household::Household;
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

fn folder() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(Store::new(dir.path()));
    (dir, session)
}

fn listed(session: &Session) -> Vec<Value> {
    call(session, "list_households", json!({})).unwrap()["households"].as_array().unwrap().clone()
}

fn ids(session: &Session) -> Vec<String> {
    listed(session).iter().map(|h| h["id"].as_str().unwrap().to_owned()).collect()
}

fn on_disk(dir: &tempfile::TempDir, id: &str) -> Household {
    Store::new(dir.path()).load(id).unwrap().household
}

fn create_sample(session: &Session) -> String {
    let made = call(session, "create_sample", json!({"sample": sample::ID})).unwrap();
    made["id"].as_str().unwrap().to_owned()
}

fn rename(session: &Session, id: &str, name: &str) {
    call(session, "rename_household", json!({"household": id, "name": name})).unwrap();
}

fn code(result: Result<Value, OpError>) -> &'static str {
    result.unwrap_err().code()
}

fn person() -> Value {
    serde_json::to_value(&sample::household().unwrap().people[0]).unwrap()
}

fn new_household(pack: &str, region: Value) -> Value {
    json!({
        "name": "Our plan",
        "pack": pack,
        "region": region,
        "currency": "GBP",
        "as_of": {"year": 2026, "month": 4},
        "people": [person()],
    })
}

#[test]
fn a_created_household_is_listed_and_reads_back() {
    let (dir, session) = folder();
    assert!(ids(&session).is_empty());
    let made = call(&session, "create_household", new_household("uk", json!("eng"))).unwrap();
    let id = made["id"].as_str().unwrap();
    assert!(ids(&session).contains(&id.to_owned()));
    let got = call(&session, "get_household", json!({"household": id})).unwrap();
    assert_eq!(got["household"]["name"], "Our plan");
    assert_eq!(got["household"]["people"][0], person());
    assert_eq!(on_disk(&dir, id).id, id, "written to the data folder at once");

    // The same name again gets an id of its own; an id given and taken is refused.
    let again = call(&session, "create_household", new_household("uk", json!("eng"))).unwrap();
    assert_ne!(again["id"], made["id"]);
    let mut taken = new_household("uk", json!("eng"));
    taken["id"] = json!(id);
    assert_eq!(code(call(&session, "create_household", taken)), "household_exists");
}

#[test]
fn create_refuses_a_pack_or_region_the_build_does_not_have_and_a_household_the_checks_refuse() {
    let (_dir, session) = folder();
    assert_eq!(code(call(&session, "create_household", new_household("atlantis", Value::Null))), "unknown_pack");
    assert_eq!(code(call(&session, "create_household", new_household("uk", json!("atlantis")))), "unknown_region");
    assert_eq!(code(call(&session, "create_household", new_household("uk", Value::Null))), "unknown_region");
    let mut nobody = new_household("uk", json!("eng"));
    nobody["people"] = json!([]);
    assert_eq!(code(call(&session, "create_household", nobody)), "invalid_plan");
    assert!(ids(&session).is_empty(), "nothing refused was written");
}

#[test]
fn create_sample_opens_a_household_that_projects() {
    let (_dir, session) = folder();
    let id = create_sample(&session);
    let entry = listed(&session).into_iter().find(|h| h["id"] == id.as_str()).unwrap();
    assert_eq!(entry["sample"], true, "labelled as a sample");
    let projected = call(&session, "project", json!({"household": id, "scenario": sample::SCENARIO})).unwrap();
    assert!(!projected["periods"].as_array().unwrap().is_empty());
    let second = create_sample(&session);
    assert_ne!(second, id, "a second copy of the sample does not overwrite the first");
    assert_eq!(code(call(&session, "create_sample", json!({"sample": "nope"}))), "unknown_sample");
    let listed_samples = call(&session, "list_households", json!({})).unwrap()["samples"].clone();
    assert!(listed_samples.as_array().unwrap().iter().any(|s| s["id"] == sample::ID));
}

#[test]
fn a_duplicate_has_a_new_id_and_the_same_content() {
    let (dir, session) = folder();
    let id = create_sample(&session);
    let made = call(&session, "duplicate_household", json!({"household": id, "name": "Copy"})).unwrap();
    let copy_id = made["id"].as_str().unwrap();
    assert_ne!(copy_id, id);
    let (original, mut copy) = (on_disk(&dir, &id), on_disk(&dir, copy_id));
    assert_eq!(copy.name, "Copy");
    copy.id = original.id.clone();
    copy.name = original.name.clone();
    assert_eq!(copy, original);
}

#[test]
fn rename_changes_the_name_and_not_the_id_and_updates_the_session() {
    let (dir, session) = folder();
    let id = create_sample(&session);
    let before = on_disk(&dir, &id);
    rename(&session, &id, "Renamed");
    let entry = listed(&session).into_iter().find(|h| h["id"] == id.as_str()).unwrap();
    assert_eq!(entry["name"], "Renamed", "the list shows the session's copy");
    assert_eq!(entry["unsaved"], true);
    assert_eq!(session.household(&id).unwrap().name, "Renamed");
    assert_eq!(on_disk(&dir, &id), before, "an edit is written by `save`");
    call(&session, "save", json!({})).unwrap();
    let after = on_disk(&dir, &id);
    assert_eq!((after.id.as_str(), after.name.as_str()), (id.as_str(), "Renamed"));
    assert_eq!(ids(&session), vec![id.clone()], "no second file");
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(session.household(&id).unwrap().name, before.name, "it can be undone");
}

#[test]
fn delete_previews_without_confirm_and_moves_the_file_to_the_trash_with_it() {
    let (dir, session) = folder();
    let id = create_sample(&session);
    let file = || std::fs::read(dir.path().join("households").join(format!("{id}.yaml")));
    let before = file().unwrap();
    let preview = call(&session, "delete_household", json!({"household": id})).unwrap();
    assert_eq!(preview["preview"], true);
    assert_eq!(file().unwrap(), before, "a preview changes nothing");
    assert!(ids(&session).contains(&id));

    call(&session, "delete_household", json!({"household": id, "confirm": true})).unwrap();
    assert!(!ids(&session).contains(&id));
    let trashed = std::fs::read_dir(dir.path().join(".trash")).unwrap().flatten().map(|e| std::fs::read(e.path()));
    assert!(trashed.flatten().any(|bytes| bytes == before), "the file is in the trash folder");
    assert_eq!(code(call(&session, "get_household", json!({"household": id}))), "household_not_found");
}

#[test]
fn snapshots_list_oldest_first_and_restore_brings_back_the_earlier_content() {
    let (dir, session) = folder();
    let id = create_sample(&session);
    let original = on_disk(&dir, &id);
    for name in ["First", "Second"] {
        rename(&session, &id, name);
        call(&session, "save", json!({})).unwrap();
    }
    let listed = call(&session, "list_snapshots", json!({"household": id})).unwrap();
    let numbers: Vec<u64> =
        listed["snapshots"].as_array().unwrap().iter().map(|s| s["snapshot"].as_u64().unwrap()).collect();
    assert_eq!(numbers.len(), 2, "one snapshot per save that replaced a file");
    assert!(numbers.windows(2).all(|w| w[0] < w[1]), "in order: {numbers:?}");

    let oldest = numbers[0];
    let preview = call(&session, "restore_snapshot", json!({"household": id, "snapshot": oldest})).unwrap();
    assert_eq!(preview["preview"], true);
    assert!(preview["changed"].as_array().unwrap().contains(&json!("name")));
    assert_eq!(on_disk(&dir, &id).name, "Second", "a preview changes nothing");

    call(&session, "restore_snapshot", json!({"household": id, "snapshot": oldest, "confirm": true})).unwrap();
    assert_eq!(on_disk(&dir, &id), original);
    assert_eq!(session.household(&id).unwrap(), original);
    let after = call(&session, "list_snapshots", json!({"household": id})).unwrap();
    assert!(after["snapshots"].as_array().unwrap().len() > numbers.len(), "the replaced file is kept");
    assert_eq!(
        code(call(&session, "restore_snapshot", json!({"household": id, "snapshot": 999_999, "confirm": true}))),
        "snapshot_not_found"
    );
}

#[test]
fn a_household_with_unsaved_changes_is_not_deleted_or_restored_without_discard_unsaved() {
    let (dir, session) = folder();
    let id = create_sample(&session);
    rename(&session, &id, "Saved");
    call(&session, "save", json!({})).unwrap();
    rename(&session, &id, "Unsaved");
    let snapshot = call(&session, "list_snapshots", json!({"household": id})).unwrap()["snapshots"][0]["snapshot"]
        .as_u64()
        .unwrap();
    let on_file = on_disk(&dir, &id);

    for (op, mut args) in [
        ("delete_household", json!({"household": id})),
        ("restore_snapshot", json!({"household": id, "snapshot": snapshot})),
    ] {
        let preview = call(&session, op, args.clone()).unwrap();
        assert_eq!(preview["unsaved_changes"], true, "{op}: the preview says so");
        assert_eq!(preview["warnings"][0]["code"], "unsaved_changes", "{op}");
        args["confirm"] = json!(true);
        assert_eq!(code(call(&session, op, args)), "unsaved_changes", "{op}");
        assert_eq!(on_disk(&dir, &id), on_file, "{op}: the file is as it was");
        assert_eq!(session.household(&id).unwrap().name, "Unsaved", "{op}: the edit is kept");
    }

    let restore = json!({"household": id, "snapshot": snapshot, "confirm": true, "discard_unsaved": true});
    call(&session, "restore_snapshot", restore).unwrap();
    assert!(session.dirty_households().is_empty(), "the unsaved edit was discarded");
    assert_ne!(session.household(&id).unwrap().name, "Unsaved");

    rename(&session, &id, "Unsaved again");
    call(&session, "delete_household", json!({"household": id, "confirm": true, "discard_unsaved": true})).unwrap();
    assert!(!ids(&session).contains(&id));
    assert!(session.dirty_households().is_empty());
}

fn household_path(dir: &tempfile::TempDir, id: &str) -> std::path::PathBuf {
    dir.path().join("households").join(format!("{id}.yaml"))
}

/// The sample saved under `id` twice more, renamed first to "First" and then to "Second": snapshot 1 holds the sample
/// as created, snapshot 2 holds "First".
fn with_two_snapshots(session: &Session) -> String {
    let id = create_sample(session);
    for name in ["First", "Second"] {
        rename(session, &id, name);
        call(session, "save", json!({})).unwrap();
    }
    id
}

/// A file that does not read as a household, of each kind a broken file can be.
fn broken_files(dir: &tempfile::TempDir, id: &str) -> Vec<(&'static str, Vec<u8>)> {
    let text = std::fs::read_to_string(household_path(dir, id)).unwrap();
    vec![
        ("not UTF-8", vec![0xff, 0xfe, 0x00, 0x80]),
        ("not YAML", b"schema_version: 1\nid: [unclosed\n".to_vec()),
        ("another id", text.replace(&format!("id: {id}\n"), "id: someone-else\n").into_bytes()),
    ]
}

#[test]
fn ops_never_create_a_sample_id_so_a_held_sample_hides_none_of_their_files() {
    let (dir, cli) = folder();
    let id = create_sample(&cli);
    assert_ne!(id, sample::ID, "the sample's own id is never a file's");
    for (op, args) in [
        ("create_sample", json!({"sample": sample::ID, "id": sample::ID})),
        ("duplicate_household", json!({"household": id, "name": "Copy", "id": sample::ID})),
    ] {
        assert_eq!(code(call(&cli, op, args)), "household_exists", "{op}");
    }
    let mut taken = new_household("uk", json!("eng"));
    taken["id"] = json!(sample::ID);
    assert_eq!(code(call(&cli, "create_household", taken)), "household_exists");

    // The window holds the built-in sample in memory, in a session of its own over the same folder.
    let window = Session::new(Store::new(dir.path()));
    window.hold(sample::household().unwrap()).unwrap();
    assert!(ids(&window).contains(&id), "the file is listed beside the held sample");
    let copy = call(&window, "duplicate_household", json!({"household": id, "name": "Copy"})).unwrap();
    assert_eq!(on_disk(&dir, copy["id"].as_str().unwrap()).sample, on_disk(&dir, &id).sample);
    call(&window, "delete_household", json!({"household": id, "confirm": true})).unwrap();
    assert!(!ids(&window).contains(&id));
    assert!(window.household(sample::ID).is_ok(), "the held sample is untouched");
}

#[test]
fn a_held_household_has_no_file_to_delete_or_restore() {
    let (_dir, session) = folder();
    session.hold(sample::household().unwrap()).unwrap();
    for (op, args) in [
        ("delete_household", json!({"household": sample::ID})),
        ("delete_household", json!({"household": sample::ID, "confirm": true})),
        ("restore_snapshot", json!({"household": sample::ID, "snapshot": 1})),
        ("restore_snapshot", json!({"household": sample::ID, "snapshot": 1, "confirm": true})),
    ] {
        assert_eq!(code(call(&session, op, args.clone())), "household_held", "{op} {args}");
    }
    assert!(session.household(sample::ID).is_ok());
}

#[test]
fn a_file_that_does_not_read_is_listed_as_a_warning() {
    let (dir, session) = folder();
    let good = create_sample(&session);
    let broken = broken_files(&dir, &good);
    for (i, (_, bytes)) in broken.iter().enumerate() {
        std::fs::write(household_path(&dir, &format!("broken-{i}")), bytes).unwrap();
    }
    let out = call(&session, "list_households", json!({})).unwrap();
    assert_eq!(ids(&session), vec![good]);
    let warned: Vec<&str> = out["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "household_unreadable")
        .map(|w| w["data"]["household"].as_str().unwrap())
        .collect();
    assert_eq!(warned.len(), broken.len(), "{out}");
}

#[test]
fn a_file_that_does_not_read_can_be_restored_from_a_snapshot_or_deleted() {
    let (dir, session) = folder();
    let id = with_two_snapshots(&session);
    let first = call(&session, "list_snapshots", json!({"household": id})).unwrap()["snapshots"][0]["snapshot"]
        .as_u64()
        .unwrap();
    let restored_from = Store::new(dir.path()).load_snapshot(&id, first, None).unwrap().unwrap().household;
    for (kind, bytes) in broken_files(&dir, &id) {
        std::fs::write(household_path(&dir, &id), &bytes).unwrap();
        let args = json!({"household": id, "snapshot": first});
        let preview = call(&session, "restore_snapshot", args.clone()).unwrap();
        assert!(preview["current_unreadable"].is_object(), "{kind}: {preview}");
        assert!(preview["changed"].is_null(), "{kind}");
        assert!(preview["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "household_unreadable"), "{kind}");
        assert_eq!(std::fs::read(household_path(&dir, &id)).unwrap(), bytes, "{kind}: a preview changes nothing");

        let mut apply = args;
        apply["confirm"] = json!(true);
        call(&session, "restore_snapshot", apply).unwrap();
        assert_eq!(on_disk(&dir, &id), restored_from, "{kind}: the file reads again");
    }

    std::fs::write(household_path(&dir, &id), [0xffu8, 0xfe]).unwrap();
    let preview = call(&session, "delete_household", json!({"household": id})).unwrap();
    assert!(preview["current_unreadable"].is_object());
    call(&session, "delete_household", json!({"household": id, "confirm": true})).unwrap();
    assert!(!household_path(&dir, &id).exists());
}

#[test]
fn two_snapshots_of_one_number_need_saved_ms_to_say_which() {
    let (dir, session) = folder();
    let id = with_two_snapshots(&session);
    let history = dir.path().join(".history").join(&id);
    let mut files: Vec<_> = std::fs::read_dir(&history).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    // As a folder synced from another machine can leave it: a second snapshot numbered 1, holding "First".
    std::fs::copy(&files[1], history.join("0000000001-1.yaml")).unwrap();

    for confirm in [false, true] {
        let args = json!({"household": id, "snapshot": 1, "confirm": confirm});
        let error = call(&session, "restore_snapshot", args).unwrap_err();
        assert_eq!(error.code(), "bad_arguments");
        assert!(error.to_string().contains("saved_ms"), "{error}");
    }
    assert_eq!(on_disk(&dir, &id).name, "Second", "nothing was restored");
    call(&session, "restore_snapshot", json!({"household": id, "snapshot": 1, "saved_ms": 1, "confirm": true}))
        .unwrap();
    assert_eq!(on_disk(&dir, &id).name, "First", "the snapshot taken at that time");
}

#[test]
fn a_file_changed_on_disk_is_not_deleted_or_restored_over_unsaved_changes() {
    let (dir, session) = folder();
    let id = with_two_snapshots(&session);
    rename(&session, &id, "Unsaved");
    let mut changed = std::fs::read(household_path(&dir, &id)).unwrap();
    changed.extend_from_slice(b"# changed by hand\n");
    std::fs::write(household_path(&dir, &id), &changed).unwrap();
    for (op, args) in [
        ("delete_household", json!({"household": id, "confirm": true, "discard_unsaved": true})),
        ("restore_snapshot", json!({"household": id, "snapshot": 1, "confirm": true, "discard_unsaved": true})),
    ] {
        assert_eq!(code(call(&session, op, args)), "changed_on_disk", "{op}");
        assert_eq!(std::fs::read(household_path(&dir, &id)).unwrap(), changed, "{op}: the file is as it was");
    }
}

#[test]
fn a_deleted_households_snapshots_go_with_it() {
    let (dir, session) = folder();
    let id = with_two_snapshots(&session);
    call(&session, "delete_household", json!({"household": id, "confirm": true})).unwrap();
    assert_eq!(code(call(&session, "list_snapshots", json!({"household": id}))), "household_not_found");
    // The file and its snapshots sit side by side in the trash, under one time.
    let names: Vec<String> = std::fs::read_dir(dir.path().join(".trash"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let file = names.iter().find(|n| n.ends_with(".yaml")).unwrap();
    assert!(names.contains(&file.replace(".yaml", ".history")), "{names:?}");
    // A new household under the same id starts with no snapshots.
    let mut again = new_household("uk", json!("eng"));
    again["id"] = json!(id);
    call(&session, "create_household", again).unwrap();
    let listed = call(&session, "list_snapshots", json!({"household": id})).unwrap();
    assert!(listed["snapshots"].as_array().unwrap().is_empty());
}

#[test]
fn a_file_from_a_newer_version_is_never_promised_a_restore_but_can_be_deleted() {
    let (dir, session) = folder();
    let id = with_two_snapshots(&session);
    let text = std::fs::read_to_string(household_path(&dir, &id)).unwrap();
    let current = format!(
        "schema_version: {}
",
        retirecraft_store::CURRENT_SCHEMA_VERSION
    );
    let newer = text.replacen(
        &current,
        "schema_version: 999
",
        1,
    );
    assert_ne!(newer, text);
    std::fs::write(household_path(&dir, &id), &newer).unwrap();
    for confirm in [false, true] {
        let args = json!({"household": id, "snapshot": 1, "confirm": confirm});
        assert_eq!(code(call(&session, "restore_snapshot", args)), "newer_schema", "confirm: {confirm}");
    }
    assert_eq!(std::fs::read_to_string(household_path(&dir, &id)).unwrap(), newer, "never rewritten");

    let preview = call(&session, "delete_household", json!({"household": id})).unwrap();
    assert_eq!(preview["current_unreadable"]["code"], "newer_schema");
    call(&session, "delete_household", json!({"household": id, "confirm": true})).unwrap();
    assert!(!household_path(&dir, &id).exists(), "moved to the trash, not rewritten");
}

#[test]
fn snapshots_left_under_an_id_are_never_inherited_unannounced() {
    let (dir, session) = folder();
    let left = dir.path().join(".history").join("our-plan");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("0000000001-1.yaml"), b"left behind").unwrap();

    let made = call(&session, "create_household", new_household("uk", json!("eng"))).unwrap();
    assert_ne!(made["id"], "our-plan", "a made id passes over them");
    assert!(made.get("warnings").is_none(), "{made}");

    let mut given = new_household("uk", json!("eng"));
    given["id"] = json!("our-plan");
    let made = call(&session, "create_household", given).unwrap();
    assert_eq!(made["id"], "our-plan");
    assert!(made["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "history_inherited"), "{made}");
}
