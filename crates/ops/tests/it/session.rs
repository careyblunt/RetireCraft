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
    assert_eq!(session.can_undo_redo().unwrap(), (false, true));
    add_account(&session, "second").unwrap();
    assert_eq!(session.can_undo_redo().unwrap(), (true, false));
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
        ("remove_account", json!({"household": sample::ID, "id": "pension"})),
        ("remove_account", json!({"household": sample::ID, "id": "not-there", "confirm": true})),
        ("undo", json!({"surprise": true})),
    ];
    for (op, args) in cases {
        let error = call(&session, op, args.clone()).unwrap_err();
        assert!(matches!(error, OpError::BadArgs(_)), "{op} {args}: {error}");
        assert_eq!(household(&session), before, "{op} {args}");
    }
    assert_eq!(session.can_undo_redo().unwrap(), (false, false), "a refused write is not journalled");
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

    let mut entitlement =
        json!({"id": "state", "owner": "alex", "name": "State pension", "kind": "flat.fixed_amount", "pack": {}});
    let added = call(&session, "add_entitlement", json!({"household": sample::ID, "entitlement": entitlement}));
    // The kind's own fields are the pack's to check when the plan is projected, so the add itself succeeds.
    added.unwrap();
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
    assert!(!session.is_dirty().unwrap());
    add_account(&session, "extra").unwrap();
    assert!(session.is_dirty().unwrap());
    // Nothing is on disk until the save.
    assert_ne!(store.load(sample::ID).unwrap().household, household(&session));

    let saved = call(&session, "save", json!({})).unwrap();
    assert_eq!(saved["saved"][0]["household"], sample::ID);
    assert!(!session.is_dirty().unwrap());
    let reopened = Session::new(store);
    assert_eq!(household(&reopened), household(&session));

    // Undo after a save is a new unsaved change, and a second save writes it.
    call(&session, "undo", json!({})).unwrap();
    assert!(session.is_dirty().unwrap());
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
    assert_eq!(error.code(), "store", "{error}");
    assert!(session.is_dirty().unwrap(), "the edit is kept, not lost");
}

#[test]
fn a_household_held_in_memory_is_never_saved() {
    let error = call(&session(), "save", json!({"household": sample::ID})).unwrap_err();
    assert!(matches!(error, OpError::NoDataRoot), "{error}");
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
    record(1000.0).unwrap();
    record(2000.0).unwrap();
    let listed = call(&session, "list_balances", json!({"household": sample::ID, "account": "pension"})).unwrap();
    let rows = listed["balances"].as_array().unwrap();
    let in_month: Vec<_> = rows.iter().filter(|r| r["as_of"] == month).collect();
    assert_eq!(in_month.len(), 1, "one observation a month");
    assert_eq!(in_month[0]["balance"], 2000.0);
    assert!(rows.windows(2).all(|w| w[0]["as_of"]["year"].as_i64() <= w[1]["as_of"]["year"].as_i64()));
    let bad = call(
        &session,
        "record_balance",
        json!({"household": sample::ID, "account": "nope", "as_of": month, "balance": 1.0}),
    );
    assert!(matches!(bad, Err(OpError::BadArgs(_))));
    call(&session, "undo", json!({})).unwrap();
    call(&session, "undo", json!({})).unwrap();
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
