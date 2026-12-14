//! The session's writes, journal and save, through the registry as the GUI, the CLI and MCP call them (docs/07 §9.1).
//! Each check is a relation between the household before and after, not a value we chose (rule 28).

use retirecraft_core::model::household::Household;
use retirecraft_ops::{OpError, Session, call, sample};
use retirecraft_store::Store;
use serde_json::{Value, json};

fn session() -> Session {
    let session = Session::without_store();
    session.hold(sample::household().unwrap()).unwrap();
    session
}

fn household(session: &Session) -> Household {
    session.household(sample::ID).unwrap()
}

/// A copy of the sample's first account under a new id: a valid account of a kind the pack has.
fn new_account(id: &str) -> Value {
    let mut account = serde_json::to_value(&sample::household().unwrap().accounts[0]).unwrap();
    account["id"] = json!(id);
    account["name"] = json!("Another account");
    account
}

fn add_account(session: &Session, id: &str) -> Result<Value, OpError> {
    call(session, "add_account", json!({"household": sample::ID, "account": new_account(id)}))
}

#[test]
fn a_write_then_undo_gives_back_the_earlier_household() {
    let session = session();
    let before = household(&session);
    add_account(&session, "extra").unwrap();
    let after = household(&session);
    assert_ne!(after, before);
    assert_eq!(after.accounts.len(), before.accounts.len() + 1);
    assert!(after.scenarios.iter().all(|s| s.accounts.contains_key("extra")), "every scenario has a policy for it");

    let undone = call(&session, "undo", json!({})).unwrap();
    assert_eq!(undone["operation"], "add_account");
    assert_eq!(household(&session), before);
}

#[test]
fn redo_reapplies_what_undo_took_back() {
    let session = session();
    add_account(&session, "extra").unwrap();
    let after = household(&session);
    call(&session, "undo", json!({})).unwrap();
    assert_ne!(household(&session), after);
    call(&session, "redo", json!({})).unwrap();
    assert_eq!(household(&session), after);
}

#[test]
fn a_new_write_clears_what_could_be_redone() {
    let session = session();
    add_account(&session, "first").unwrap();
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(session.can_undo_redo(), (false, true));
    add_account(&session, "second").unwrap();
    assert_eq!(session.can_undo_redo(), (true, false));
    assert_eq!(call(&session, "redo", json!({})).unwrap_err().code(), "nothing_to_redo");
    // Undo walks back through the journal one change at a time.
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(call(&session, "undo", json!({})).unwrap_err().code(), "nothing_to_undo");
}

#[test]
fn bad_arguments_give_bad_args_and_leave_the_household_unchanged() {
    let session = session();
    let before = household(&session);
    let mut wrong_kind = new_account("extra");
    wrong_kind["kind"] = json!("nowhere.no_such_kind");
    let mut stranger = new_account("extra");
    stranger["owner"] = json!("nobody");
    let cases = [
        ("add_account", json!({"household": sample::ID, "account": wrong_kind})),
        ("add_account", json!({"household": sample::ID, "account": stranger})),
        ("add_account", json!({"household": sample::ID, "account": new_account("pension")})),
        ("add_account", json!({"household": sample::ID, "account": new_account("x"), "surprise": true})),
        ("add_account", json!({"household": sample::ID})),
        ("update_account", json!({"household": sample::ID, "account": new_account("not-there")})),
        ("remove_account", json!({"household": sample::ID, "id": "not-there", "confirm": true})),
        ("undo", json!({"surprise": true})),
    ];
    for (op, args) in cases {
        let error = call(&session, op, args.clone()).unwrap_err();
        assert!(matches!(error, OpError::BadArgs(_)), "{op} {args}: {error}");
        assert_eq!(household(&session), before, "{op} {args}");
    }
    assert_eq!(session.can_undo_redo(), (false, false), "a refused write is not journalled");
}

#[test]
fn a_removal_that_would_leave_a_reference_dangling_is_refused_and_lists_it() {
    let session = session();
    let before = household(&session);
    // The sample's one person owns its accounts.
    let error =
        call(&session, "remove_person", json!({"household": sample::ID, "id": "alex", "confirm": true})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
    assert!(error.issues().iter().any(|i| i.code == "unknown_reference"), "{:?}", error.issues());
    assert_eq!(household(&session), before);
}

#[test]
fn what_an_add_put_in_a_removal_takes_out_and_the_plan_still_projects() {
    let session = session();
    let before = household(&session);
    add_account(&session, "extra").unwrap();
    call(&session, "remove_account", json!({"household": sample::ID, "id": "extra", "confirm": true})).unwrap();
    assert_eq!(household(&session), before, "the account and its scenario policies are gone");
    let args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "method": "deterministic"});
    call(&session, "project", args).unwrap();
}

#[test]
fn people_dependants_and_entitlements_are_added_updated_and_removed() {
    let session = session();
    let start = household(&session);
    let dependant = json!({
        "id": "kid", "name": "Kit", "birth": {"year": 2015, "month": 3, "day": 2},
        "relationship": "Child", "pack": {}
    });
    call(&session, "add_dependant", json!({"household": sample::ID, "dependant": dependant})).unwrap();
    let mut renamed = dependant.clone();
    renamed["name"] = json!("Kit R.");
    call(&session, "update_dependant", json!({"household": sample::ID, "dependant": renamed})).unwrap();
    assert_eq!(household(&session).dependants[0].name, "Kit R.");
    call(&session, "remove_dependant", json!({"household": sample::ID, "id": "kid", "confirm": true})).unwrap();
    assert_eq!(household(&session), start);

    // A second person needs the scenarios' policy for them: asking without it is refused.
    let person = json!({"id": "sam", "name": "Sam", "birth": {"year": 1968, "month": 2, "day": 3}, "pack": {}});
    let refused = call(&session, "add_person", json!({"household": sample::ID, "person": person}));
    assert!(matches!(refused, Err(OpError::BadArgs(_))), "{refused:?}");
    let policy = json!({"retirement": {"year": 2034, "month": 2}, "life_expectancy_age": 90});
    call(&session, "add_person", json!({"household": sample::ID, "person": person, "policy": policy})).unwrap();
    let with_sam = household(&session);
    assert_eq!(with_sam.people.len(), 2);
    assert!(with_sam.scenarios.iter().all(|s| s.people.contains_key("sam")));
    call(&session, "remove_person", json!({"household": sample::ID, "id": "sam", "confirm": true})).unwrap();
    assert_eq!(household(&session), start);

    let mut entitlement = json!({"id": "state", "owner": "alex", "name": "State pension", "kind": "flat.fixed_amount", "pack": {"annual_amount": 5000.0}});
    call(&session, "add_entitlement", json!({"household": sample::ID, "entitlement": entitlement})).unwrap();
    entitlement["name"] = json!("State pension, forecast");
    call(&session, "update_entitlement", json!({"household": sample::ID, "entitlement": entitlement})).unwrap();
    call(&session, "remove_entitlement", json!({"household": sample::ID, "id": "state", "confirm": true})).unwrap();
    assert_eq!(household(&session), start);
}

#[test]
fn two_handles_of_a_shared_session_see_each_others_writes() {
    let a = session();
    let b = a.clone();
    add_account(&b, "from-b").unwrap();
    assert!(household(&a).accounts.iter().any(|x| x.id == "from-b"));
    call(&a, "undo", json!({})).unwrap();
    assert!(!household(&b).accounts.iter().any(|x| x.id == "from-b"), "an undo through one handle shows in the other");
}

#[test]
fn a_projection_on_another_thread_runs_while_edits_land() {
    let session = session();
    let before = household(&session);
    let worker = session.clone();
    let handle = std::thread::spawn(move || {
        let args = json!({"household": sample::ID, "scenario": sample::SCENARIO, "paths": 200});
        call(&worker, "project", args)
    });
    for i in 0..20 {
        add_account(&session, &format!("extra{i}")).unwrap();
    }
    handle.join().unwrap().unwrap();
    assert_eq!(household(&session).accounts.len(), before.accounts.len() + 20);
}

#[test]
fn save_then_reopen_round_trips_and_the_session_is_dirty_until_it_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();

    let session = Session::new(store.clone());
    assert!(!session.is_dirty());
    add_account(&session, "extra").unwrap();
    assert!(session.is_dirty());
    // Nothing is on disk until the save.
    assert_ne!(store.load(sample::ID).unwrap().household, household(&session));

    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["saved"][0]["household"], sample::ID);
    assert!(!session.is_dirty());
    let reopened = Session::new(store);
    assert_eq!(household(&reopened), household(&session));

    // Undo after a save is a new unsaved change, and a second save writes it.
    call(&session, "undo", json!({})).unwrap();
    assert!(session.is_dirty());
    call(&session, "save", json!({})).unwrap();
    assert_eq!(reopened.household(sample::ID).unwrap(), household(&session));
}

#[test]
fn a_save_is_refused_when_the_file_changed_since_it_was_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let original = sample::household().unwrap();
    store.save(&original, None).unwrap();
    let session = Session::new(store.clone());
    add_account(&session, "extra").unwrap();

    let mut elsewhere = original;
    elsewhere.name = "Changed in another program".to_owned();
    let on_disk = store.load(sample::ID).unwrap();
    store.save(&elsewhere, Some(&on_disk.hash)).unwrap();

    let error = call(&session, "save", json!({})).unwrap_err();
    assert_eq!(error.code(), "changed_on_disk", "{error}");
    assert!(session.is_dirty(), "the edit is kept, not lost");
    assert_eq!(store.load(sample::ID).unwrap().household.name, "Changed in another program", "the other version stays");
}

#[test]
fn a_save_the_store_refuses_for_its_checks_gives_the_problems() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    // A household with a problem already in its file: edits that add none are taken, and the save is refused.
    let mut h = sample::household().unwrap();
    h.accounts[0].fee = 5.0;
    assert!(!retirecraft_core::validation::validate_household(&h).is_empty(), "the household has a problem");
    store.save(&h, None).unwrap();
    let session = Session::new(store);
    let scenario = h.scenarios[0].id.clone();
    call(&session, "rename_scenario", json!({"household": sample::ID, "id": scenario, "name": "Renamed"})).unwrap();

    let error = call(&session, "save", json!({})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan", "{error}");
    assert!(!error.issues().is_empty(), "the problems come with the refusal: {error}");
}

#[test]
fn a_household_held_in_memory_is_never_saved() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let session = Session::new(store.clone());
    session.hold(sample::household().unwrap()).unwrap();
    add_account(&session, "extra").unwrap();
    let error = call(&session, "save", json!({"household": sample::ID})).unwrap_err();
    assert_eq!(error.code(), "bad_arguments", "{error}");
    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["saved"], json!([]));
    assert!(store.list().unwrap().is_empty(), "nothing was written");
}

#[test]
fn recording_a_balance_is_journalled_replaces_its_month_and_is_listed() {
    let session = session();
    let before = household(&session);
    let month = json!({"year": 2026, "month": 6});
    let record = |balance: f64| {
        call(
            &session,
            "record_balance",
            json!({"household": sample::ID, "account": "pension", "as_of": month, "balance": balance}),
        )
    };
    let earlier = json!({"year": 2025, "month": 6});
    call(
        &session,
        "record_balance",
        json!({"household": sample::ID, "account": "pension", "as_of": earlier, "balance": 1.0}),
    )
    .unwrap();
    record(1000.0).unwrap();
    record(2000.0).unwrap();
    let listed = call(&session, "list_balances", json!({"household": sample::ID, "account": "pension"})).unwrap();
    let rows = listed["balances"].as_array().unwrap();
    let in_month: Vec<_> = rows.iter().filter(|r| r["as_of"] == month).collect();
    assert_eq!(in_month.len(), 1, "one observation a month");
    assert_eq!(in_month[0]["balance"], 2000.0);
    let key = |r: &Value| (r["as_of"]["year"].as_i64(), r["as_of"]["month"].as_i64());
    assert!(rows.iter().any(|r| r["as_of"] == earlier));
    assert!(rows.windows(2).all(|w| key(&w[0]) <= key(&w[1])), "oldest first: {rows:?}");
    let bad = call(
        &session,
        "record_balance",
        json!({"household": sample::ID, "account": "nope", "as_of": month, "balance": 1.0}),
    );
    assert!(matches!(bad, Err(OpError::BadArgs(_))));
    for _ in 0..3 {
        call(&session, "undo", json!({})).unwrap();
    }
    assert_eq!(household(&session), before);
}

#[test]
fn the_pack_s_kinds_are_listed_and_include_those_the_sample_uses() {
    let listed = call(&session(), "list_kinds", json!({"household": sample::ID})).unwrap();
    let kinds: Vec<&str> =
        listed["account_kinds"].as_array().unwrap().iter().filter_map(|k| k["id"].as_str()).collect();
    for account in &sample::household().unwrap().accounts {
        assert!(kinds.contains(&account.kind.as_str()), "{kinds:?}");
    }
}

#[test]
fn removing_an_earlier_item_is_not_refused_over_a_problem_that_was_already_there() {
    use retirecraft_core::model::account::AccountPolicy;
    use retirecraft_core::validation::validate_household;
    let mut h = sample::household().unwrap();
    let mut first = h.accounts[0].clone();
    first.id = "unref1".to_owned();
    let mut second = first.clone();
    second.id = "unref2".to_owned();
    second.fee = 5.0;
    h.accounts.insert(0, second);
    h.accounts.insert(0, first);
    for scenario in &mut h.scenarios {
        scenario.accounts.insert("unref1".to_owned(), AccountPolicy::default());
        scenario.accounts.insert("unref2".to_owned(), AccountPolicy::default());
    }
    assert!(!validate_household(&h).is_empty(), "the household has a problem to begin with");
    let session = Session::without_store();
    session.hold(h).unwrap();
    // The second account's problem moves from `accounts[1]` to `accounts[0]`: it is the same problem.
    call(&session, "remove_account", json!({"household": sample::ID, "id": "unref1", "confirm": true})).unwrap();
    assert!(!household(&session).accounts.iter().any(|a| a.id == "unref1"));
    // Adding a second problem of the same kind is still refused.
    let mut worse = new_account("worse");
    worse["fee"] = json!(5.0);
    let error = call(&session, "add_account", json!({"household": sample::ID, "account": worse})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan");
}

#[test]
fn undoing_back_to_the_saved_state_leaves_the_session_clean() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store);
    add_account(&session, "extra").unwrap();
    call(&session, "save", json!({})).unwrap();
    add_account(&session, "more").unwrap();
    assert!(session.is_dirty());
    call(&session, "undo", json!({})).unwrap();
    assert!(!session.is_dirty(), "the saved state is back");
    call(&session, "redo", json!({})).unwrap();
    assert!(session.is_dirty());
}

fn status(session: &Session) -> Value {
    call(session, "session_status", json!({})).unwrap()
}

/// A session over a data root that holds the sample.
fn stored() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    (dir, Session::new(store))
}

#[test]
fn session_status_of_a_fresh_session_is_clean_with_nothing_to_undo_or_redo() {
    let (_dir, session) = stored();
    let fresh = status(&session);
    assert_eq!(fresh["dirty"], json!({"households": [], "figures": []}));
    assert_eq!((&fresh["can_undo"], &fresh["can_redo"]), (&json!(false), &json!(false)));
    assert!(fresh.get("undo_label").is_none() && fresh.get("redo_label").is_none(), "{fresh}");
}

#[test]
fn session_status_follows_an_edit_its_undo_and_its_redo() {
    let (_dir, session) = stored();
    add_account(&session, "extra").unwrap();
    let edited = status(&session);
    assert_eq!(edited["dirty"]["households"], json!([sample::ID]));
    assert_eq!((&edited["can_undo"], &edited["can_redo"]), (&json!(true), &json!(false)));
    // The label is what `undo` itself would give back.
    let label = edited["undo_label"].clone();
    assert_eq!(label["operation"], "add_account");
    assert!(edited.get("redo_label").is_none(), "{edited}");

    assert_eq!(call(&session, "undo", json!({})).unwrap(), label);
    let undone = status(&session);
    assert_eq!((&undone["can_undo"], &undone["can_redo"]), (&json!(false), &json!(true)));
    assert_eq!(undone["redo_label"], label);
    assert!(undone.get("undo_label").is_none(), "{undone}");
    assert_eq!(undone["dirty"]["households"], json!([]), "undone back to the saved state");
}

#[test]
fn session_status_is_clean_after_a_save() {
    let (_dir, session) = stored();
    add_account(&session, "extra").unwrap();
    assert_ne!(status(&session)["dirty"]["households"], json!([]));
    call(&session, "save", json!({})).unwrap();
    let saved = status(&session);
    assert_eq!(saved["dirty"], json!({"households": [], "figures": []}));
    assert_eq!(saved["can_undo"], true, "a save keeps the journal");
}

#[test]
fn a_clean_household_is_read_from_the_file_each_time_so_it_is_never_stale() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let original = sample::household().unwrap();
    store.save(&original, None).unwrap();
    let session = Session::new(store.clone());
    add_account(&session, "extra").unwrap();
    call(&session, "save", json!({})).unwrap();

    let mut elsewhere = store.load(sample::ID).unwrap();
    elsewhere.household.name = "Renamed elsewhere".to_owned();
    store.save(&elsewhere.household, Some(&elsewhere.hash)).unwrap();
    assert_eq!(household(&session).name, "Renamed elsewhere");
    // The next edit builds on the file, and the journal made against the old file is dropped.
    add_account(&session, "later").unwrap();
    let edited = household(&session);
    assert_eq!(edited.name, "Renamed elsewhere");
    assert!(edited.accounts.iter().any(|a| a.id == "later"));
    call(&session, "undo", json!({})).unwrap();
    assert_eq!(call(&session, "undo", json!({})).unwrap_err().code(), "nothing_to_undo");
}

#[test]
fn a_store_refusal_of_the_household_s_checks_lists_its_problems_and_the_codes_are_distinct() {
    use retirecraft_core::Issue;
    use retirecraft_store::StoreError;
    let issue = Issue { code: "x".to_owned(), path: "p".to_owned(), message: "m".to_owned(), citation: None };
    let error = OpError::from(StoreError::Invalid(vec![issue.clone()]));
    assert_eq!(error.issues(), [issue]);
    let path = std::path::PathBuf::from("a.yaml");
    let codes: Vec<&str> = [
        StoreError::ChangedOnDisk { path: path.clone() },
        StoreError::NewerSchema { path: path.clone(), found: 9, supported: 1 },
        StoreError::Locked { path },
    ]
    .into_iter()
    .map(|e| OpError::from(e).code())
    .collect();
    assert_eq!(codes, ["changed_on_disk", "newer_schema", "locked"]);
}

#[test]
fn a_cost_basis_is_refused_for_an_account_whose_role_has_none() {
    let session = session();
    let before = household(&session);
    let args = json!({"household": sample::ID, "account": "pension", "as_of": {"year": 2026, "month": 2}, "balance": 1.0, "cost_basis": 1.0});
    assert!(matches!(call(&session, "record_balance", args), Err(OpError::BadArgs(_))));
    assert_eq!(household(&session), before);
}

#[test]
fn edits_and_saves_from_two_threads_lose_nothing_and_never_fail_spuriously() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    let each = 15;
    let editor = |tag: &'static str, session: Session| {
        std::thread::spawn(move || {
            for i in 0..each {
                add_account(&session, &format!("{tag}{i}")).unwrap();
                // A save from either thread may land between any two edits.
                call(&session, "save", json!({})).unwrap();
            }
        })
    };
    let (a, b) = (editor("a", session.clone()), editor("b", session.clone()));
    a.join().unwrap();
    b.join().unwrap();
    call(&session, "save", json!({})).unwrap();
    let on_disk = store.load(sample::ID).unwrap().household;
    for tag in ["a", "b"] {
        for i in 0..each {
            let id = format!("{tag}{i}");
            assert!(on_disk.accounts.iter().any(|x| x.id == id), "{id} is missing");
        }
    }
    assert_eq!(on_disk, household(&session));
    // Every edit is in the journal: undoing them all gives back the start.
    while call(&session, "undo", json!({})).is_ok() {}
    assert_eq!(household(&session), sample::household().unwrap());
}

#[test]
fn undo_after_the_file_changed_outside_the_session_finds_nothing_to_undo() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    add_account(&session, "extra").unwrap();
    call(&session, "save", json!({})).unwrap();
    let mut elsewhere = store.load(sample::ID).unwrap();
    elsewhere.household.name = "Renamed elsewhere".to_owned();
    store.save(&elsewhere.household, Some(&elsewhere.hash)).unwrap();
    assert_eq!(call(&session, "undo", json!({})).unwrap_err().code(), "nothing_to_undo");
    assert_eq!(household(&session).name, "Renamed elsewhere", "the other program's version stands");
}

/// The sample under another id, saved to the store.
fn other_household(store: &Store, id: &str) {
    let mut value = serde_json::to_value(sample::household().unwrap()).unwrap();
    value["id"] = json!(id);
    let household: Household = serde_json::from_value(value).unwrap();
    store.save(&household, None).unwrap();
}

#[test]
fn a_save_that_fails_on_one_household_lists_the_others_and_tries_them_all() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    other_household(&store, "flat-second");
    other_household(&store, "flat-third");
    let session = Session::new(store.clone());
    for id in [sample::ID, "flat-second", "flat-third"] {
        call(&session, "add_account", json!({"household": id, "account": new_account("extra")})).unwrap();
    }
    let mut elsewhere = store.load("flat-second").unwrap();
    elsewhere.household.name = "Changed in another program".to_owned();
    store.save(&elsewhere.household, Some(&elsewhere.hash)).unwrap();

    let saved = call(&session, "save", json!({})).unwrap();
    let listed: Vec<&str> =
        saved["saved"].as_array().unwrap().iter().map(|s| s["household"].as_str().unwrap()).collect();
    assert_eq!(listed, [sample::ID, "flat-third"], "the one before and the one after the failure are both written");
    let warning = saved["warnings"].as_array().unwrap().iter().find(|w| w["code"] == "household_not_saved").unwrap();
    assert_eq!(warning["data"]["code"], "changed_on_disk");
    assert_eq!(warning["data"]["failed"][0]["household"], "flat-second");
    assert_eq!(session.dirty_households(), ["flat-second"], "only what was not saved is still dirty");
    // With nothing else to save, the failure is the error.
    assert_eq!(call(&session, "save", json!({})).unwrap_err().code(), "changed_on_disk");
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_on_undo_and_keeps_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());
    add_account(&session, "extra").unwrap();
    call(&session, "save", json!({})).unwrap();
    std::fs::write(dir.path().join("households").join(format!("{}.yaml", sample::ID)), "not: [a household").unwrap();

    let error = call(&session, "undo", json!({})).unwrap_err();
    assert_ne!(error.code(), "nothing_to_undo", "{error}");
    assert!(session.can_undo_redo().0, "the journal is kept");
}

/// A property of the sample's person, with `pack` as its pack facts (#104).
fn property_with(pack: Value) -> Value {
    json!({
        "id": "cottage", "name": "Cottage", "usage": "Other", "owners": [["alex", 1.0]],
        "observations": [{"as_of": {"year": 2026, "month": 1}, "value": 200000.0}],
        "cost_basis": 150000.0, "growth": "None", "pack": pack,
    })
}

#[test]
fn a_property_s_pack_fact_is_listed_checked_saved_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());

    // The pack declares the field, so a client can build the form.
    let listed = call(&session, "list_kinds", json!({"household": sample::ID})).unwrap();
    let field = listed["property_fields"][0]["name"].as_str().unwrap().to_owned();

    let facts = json!({ field.as_str(): 0.25 });
    call(&session, "add_property", json!({"household": sample::ID, "property": property_with(facts.clone())})).unwrap();
    call(&session, "save", json!({})).unwrap();
    let reopened = Session::new(store);
    let read = serde_json::to_value(household(&reopened)).unwrap();
    assert_eq!(read["properties"][0]["pack"], facts, "the fact comes back as it was written");

    // The same fact out of its range is refused by the pack, and nothing changes.
    let before = household(&session);
    let wrong = property_with(json!({ field.as_str(): 2.0 }));
    let error = call(&session, "update_property", json!({"household": sample::ID, "property": wrong})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan", "{error}");
    assert!(error.issues().iter().any(|i| i.path.ends_with(&format!("pack.{field}"))), "{:?}", error.issues());
    assert_eq!(household(&session), before);
}

#[test]
fn a_property_fact_the_pack_does_not_declare_is_refused_with_its_path() {
    let session = session();
    let before = household(&session);
    let property = property_with(json!({"undeclared": 1.0}));
    let error = call(&session, "add_property", json!({"household": sample::ID, "property": property})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan", "{error}");
    assert!(
        error.issues().iter().any(|i| i.code.starts_with("flat.") && i.path.ends_with("pack.undeclared")),
        "{:?}",
        error.issues()
    );
    assert_eq!(household(&session), before);
}

#[test]
fn targets_and_conversion_pairs_are_listed_for_a_pack_with_no_household() {
    let empty = Session::without_store();
    for (op, key) in [("list_targets", "targets"), ("list_conversion_pairs", "conversion_pairs")] {
        let listed = call(&empty, op, json!({"pack": "flat"})).unwrap();
        assert!(!listed[key].as_array().unwrap().is_empty(), "{op}: {listed}");
        let year = listed["tax_year"].as_i64().unwrap();
        // A year given is the year listed, and the flat pack's lists do not change with it.
        let later = call(&empty, op, json!({"pack": "flat", "tax_year": year + 5})).unwrap();
        assert_eq!(later["tax_year"], year + 5);
        assert_eq!(later[key], listed[key], "{op}");
        // Every pack this build has answers, and an unknown one is said to be unknown.
        for pack in ["uk", "us"] {
            assert!(call(&empty, op, json!({"pack": pack})).unwrap()[key].is_array(), "{op} {pack}");
        }
        assert_eq!(call(&empty, op, json!({"pack": "nowhere"})).unwrap_err().code(), "unknown_pack");
    }
}

#[test]
fn the_flat_pack_lists_no_person_facts_so_a_person_round_trips_without_any_and_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    store.save(&sample::household().unwrap(), None).unwrap();
    let session = Session::new(store.clone());

    let listed = call(&session, "list_kinds", json!({"household": sample::ID})).unwrap();
    assert_eq!(listed["person_fields"]["fields"], json!([]), "{listed}");

    // A person written with the facts the pack lists, none, comes back as written.
    let mut person = serde_json::to_value(&household(&session).people[0]).unwrap();
    person["name"] = json!("Renamed");
    person["pack"] = json!({});
    call(&session, "update_person", json!({"household": sample::ID, "person": person})).unwrap();
    call(&session, "save", json!({})).unwrap();
    let read = serde_json::to_value(&household(&Session::new(store)).people[0]).unwrap();
    assert_eq!(read, person);

    // A fact the pack does not list is refused by the pack, at its path, and nothing changes.
    let before = household(&session);
    person["pack"] = json!({"undeclared": 1.0});
    let error = call(&session, "update_person", json!({"household": sample::ID, "person": person})).unwrap_err();
    assert_eq!(error.code(), "invalid_plan", "{error}");
    assert!(
        error.issues().iter().any(|i| i.code.starts_with("flat.") && i.path.ends_with("person.pack.undeclared")),
        "{:?}",
        error.issues()
    );
    assert_eq!(household(&session), before);
}

/// A field that names a person is the core's to check, not the pack's (#434): the test pack takes any text in its
/// pension's `paid_to`, so an id of no one in the household is refused only because the operations run the core's check
/// beside the pack's, on an edit, on a run (`project`) and on a run's preparation (`list_timeline`).
#[test]
fn a_person_field_naming_no_one_in_the_household_is_refused_by_the_core_on_an_edit_and_on_a_run() {
    let session = session();
    let mut account = new_account("decided");
    account["kind"] = json!("flat.decided_pension");
    account["role"] = json!("PreTaxPension");
    let policy = |who: &str| json!({"contributions": [], "one_time": [], "employer": null, "pack": {"payout": "income", "paid_to": who}});
    let refused = |error: &OpError| {
        error.issues().iter().any(|i| i.code == "unknown_person" && i.path.ends_with("policy.pack.paid_to"))
    };
    let add = |who: &str| {
        let args = json!({"household": sample::ID, "account": account.clone(), "policy": policy(who)});
        call(&session, "add_account", args)
    };
    let error = add("nobody").unwrap_err();
    assert!(refused(&error), "the edit is refused at the field: {:?}", error.issues());
    let person = household(&session).people[0].id.clone();
    add(&person).unwrap();

    // A household that holds an id of no one, as a file can, is refused when it is run.
    let mut held = household(&session);
    let scenario = held.scenarios[0].id.clone();
    for s in &mut held.scenarios {
        if let Some(p) = s.accounts.get_mut("decided") {
            p.pack.0["paid_to"] = json!("nobody");
        }
    }
    let other = Session::without_store();
    other.hold(held).unwrap();
    let args = json!({"household": sample::ID, "scenario": scenario, "method": "deterministic"});
    let error = call(&other, "project", args).unwrap_err();
    assert!(refused(&error), "the run is refused at the field: {:?}", error.issues());
    let error = call(&other, "list_timeline", json!({"household": sample::ID, "scenario": scenario})).unwrap_err();
    assert!(refused(&error), "and so is its preparation: {:?}", error.issues());
}

/// `add_account` gives every scenario the policy it is passed, and without it a pack that needs a policy field refuses
/// the add, naming the field (#421). The test pack's pension with a decision has one; no country pack does since #430.
#[test]
fn adding_an_account_whose_kind_needs_a_policy_field_is_refused_without_it_and_given_it_in_every_scenario() {
    let session = session();
    let mut account = new_account("decided");
    account["kind"] = json!("flat.decided_pension");
    account["role"] = json!("PreTaxPension");
    let without = json!({"household": sample::ID, "account": account.clone()});
    let error = call(&session, "add_account", without).unwrap_err().to_string();
    assert!(error.contains("payout"), "{error}");
    let policy = json!({"contributions": [], "one_time": [], "employer": null, "pack": {"payout": "income"}});
    call(&session, "add_account", json!({"household": sample::ID, "account": account, "policy": policy})).unwrap();
    let held = household(&session);
    assert!(!held.scenarios.is_empty());
    for scenario in &held.scenarios {
        assert_eq!(scenario.accounts.get("decided").map(|p| &p.pack.0), Some(&policy["pack"]), "{}", scenario.id);
    }
}
