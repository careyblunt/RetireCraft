//! "Stop saving from…" in Try a change (#558): the edit it holds, what it shows, and that it reaches `what_if` without
//! the interface.

use crate::accounts::{Got, UK, uk_shell};
use retirecraft_ops::{call, events, what_if};
use retirecraft_ui::screens::stop_saving::{self, EVENT_ID, Facts, Outcome, Surplus};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, ShellModel};
use serde_json::{Value, json};

const FROM: Month = Month { year: 2026, month: 10 };

/// `what_if` of the base plan with `edits`, the deterministic path, with every year explained.
fn run(shell: &ShellModel, edits: &[Value]) -> Got<Value> {
    let args = json!({
        "household": UK, "scenario": plan(shell), "edits": edits, "method": "deterministic",
        "include": ["years"],
    });
    Ok(call(shell.session(), what_if::NAME, args)?)
}

/// The id of the plan the shell shows.
fn plan(shell: &ShellModel) -> String {
    shell.scenario().unwrap_or_default().to_owned()
}

fn held_edits(shell: &ShellModel) -> Vec<Value> {
    shell.what_if_edits().iter().map(|e| json!({ "op": e.op, "args": e.args })).collect()
}

/// Each year's contributions, by the year it starts in.
fn contributions(result: &Value) -> Vec<(i64, f64)> {
    result["years"]
        .as_array()
        .map(|years| {
            years
                .iter()
                .map(|y| {
                    (
                        y.pointer("/tax_year/tax_year").and_then(Value::as_i64).unwrap_or_default(),
                        y.pointer("/contributions/total").and_then(Value::as_f64).unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn facts(shell: &ShellModel) -> Got<Facts> {
    stop_saving::facts_of(shell).ok_or_else(|| "the plan reads".into())
}

#[test]
fn stopping_from_a_month_stops_every_contribution_from_then_and_changes_nothing_before() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let base = contributions(&run(&shell, &[])?);
    assert!(base.iter().any(|(_, c)| *c > 0.0), "the sample saves: {base:?}");
    let facts = facts(&shell)?;
    assert!(facts.offered());

    let outcome = stop_saving::stop_from(&mut shell, FROM);
    assert!(matches!(outcome, Outcome::Held(_)), "{outcome:?}");
    assert_eq!(stop_saving::held(&shell), Some(FROM));
    let event = facts.event(FROM).expect("an event");
    assert_eq!(event.effects.len(), facts.accounts.len(), "one effect for each account with a contribution");

    let stopped = contributions(&run(&shell, &held_edits(&shell))?);
    assert_eq!(base.len(), stopped.len());
    for ((year, before), (_, after)) in base.iter().zip(&stopped) {
        if *year < i64::from(FROM.year) {
            assert_eq!(before, after, "{year} is before the stop and unchanged");
        } else if *year == i64::from(FROM.year) {
            assert!(*after > 0.0 && after < before, "{year} saves until the stop only: {after} of {before}");
        } else {
            // What goes on is an employer's share that does not depend on the member's, which the lines say.
            assert!(*after < *before || *before == 0.0, "{year} saves less: {after} against {before}");
            assert!(
                *after == 0.0 || facts.fixed_employer_goes_on,
                "{year} still saves {after}, and the lines don't say why"
            );
        }
    }
    Ok(())
}

#[test]
fn nothing_is_saved_and_keeping_the_what_if_stores_the_event_in_the_new_plan() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let before = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    let original = plan(&shell);
    stop_saving::stop_from(&mut shell, FROM);
    let during = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    assert_eq!(before, during, "the household is unchanged");
    assert!(!shell.unsaved());

    shell.apply(Intent::KeepWhatIf);
    assert!(!shell.what_if(), "keeping ends the mode");
    let kept = call(shell.session(), events::LIST_EVENTS, json!({ "household": UK, "scenario": plan(&shell) }))?;
    let found = kept["events"].as_array().is_some_and(|rows| rows.iter().any(|r| r["event"]["id"] == EVENT_ID));
    assert!(found, "the new plan holds the change: {kept}");
    let base = call(shell.session(), events::LIST_EVENTS, json!({ "household": UK, "scenario": original }))?;
    assert!(base["events"].as_array().is_some_and(|rows| rows.iter().all(|r| r["event"]["id"] != EVENT_ID)));
    Ok(())
}

#[test]
fn another_month_replaces_the_change_and_undo_redo_and_clearing_restore_the_base() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let base = contributions(&run(&shell, &[])?);
    let later = Month { year: 2027, month: 2 };
    stop_saving::stop_from(&mut shell, FROM);
    assert_eq!(stop_saving::stop_from(&mut shell, FROM), Outcome::Unchanged);
    stop_saving::stop_from(&mut shell, later);
    assert_eq!(stop_saving::held(&shell), Some(later), "the later month replaced the earlier");
    let with_later = contributions(&run(&shell, &held_edits(&shell))?);

    shell.apply(Intent::Undo);
    assert_eq!(stop_saving::held(&shell), Some(FROM), "Undo takes back the replacing");
    shell.apply(Intent::Redo);
    assert_eq!(stop_saving::held(&shell), Some(later));
    assert_eq!(contributions(&run(&shell, &held_edits(&shell))?), with_later, "Redo gives the same result");

    assert!(matches!(stop_saving::clear(&mut shell), Outcome::Held(_)));
    assert_eq!(stop_saving::held(&shell), None);
    assert_eq!(contributions(&run(&shell, &held_edits(&shell))?), base, "clearing restores the base");
    shell.apply(Intent::Undo);
    assert_eq!(stop_saving::held(&shell), Some(later), "Undo of the clearing brings it back");
    shell.apply(Intent::Undo);
    shell.apply(Intent::Undo);
    assert_eq!(stop_saving::held(&shell), None);
    assert_eq!(contributions(&run(&shell, &held_edits(&shell))?), base, "undone all the way, the base");
    Ok(())
}

#[test]
fn a_plan_with_no_contributions_says_so_and_holds_no_change() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // Take every recurring contribution out of the plan, as an edit made for real.
    let household = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    let accounts = household["household"]["scenarios"][0]["accounts"].as_object().cloned().unwrap_or_default();
    for (id, mut policy) in accounts {
        put(&mut policy, "contributions", json!([]));
        let args = json!({ "household": UK, "scenario": plan(&shell), "kind": "account", "id": id, "policy": policy });
        shell.command(retirecraft_ops::scenarios::SET_POLICY, args)?;
    }
    let facts = facts(&shell)?;
    assert!(!facts.offered());
    assert!(facts.lines().is_empty());
    assert!(facts.event(FROM).is_none());
    let outcome = stop_saving::stop_from(&mut shell, FROM);
    assert_eq!(outcome, Outcome::Refused(facts.none_line()));
    assert!(!shell.what_if(), "no mode was started for a change that does nothing");
    assert!(shell.what_if_edits().is_empty());
    Ok(())
}

#[test]
fn the_lines_say_what_stops_and_what_the_surplus_rule_does_and_never_advise() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let facts = facts(&shell)?;
    let lines = facts.lines();
    assert_eq!(
        lines.first().map(String::as_str),
        Some("Shows the plan if every contribution stops from the month chosen.")
    );
    let text = lines.join(" ");
    assert!(text.contains("surplus rule"), "{text}");
    for word in ["should", "best", "recommend", "earliest", "scenario"] {
        assert!(!text.to_lowercase().contains(word), "{word} in {text}");
    }
    let mut spent = facts.clone();
    spent.surplus = Surplus::Spent;
    assert!(spent.surplus_line().contains("counts as spent"));
    let mut reinvested = facts;
    reinvested.surplus = Surplus::Reinvested { from: "2040".to_owned(), into: Some("Cash".to_owned()) };
    let line = reinvested.surplus_line();
    assert!(line.contains("reinvests") && line.contains("saves it again"), "{line}");
    Ok(())
}

#[test]
fn the_held_edit_is_a_plain_what_if_edit_the_cli_can_send() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let facts = facts(&shell)?;
    let edit = stop_saving::event_edit(UK, &plan(&shell), &facts, FROM, false).expect("an edit");
    assert_eq!(edit.op, events::ADD_EVENT);
    // The same JSON, typed by hand as a CLI or MCP caller would, with no help from the interface.
    let accounts: Vec<Value> =
        facts.accounts.iter().map(|(id, _)| json!({ "ScaleContribution": { "account": id, "factor": 0.0 } })).collect();
    let by_hand = json!({ "op": "add_event", "args": { "scope": "scenario", "scenario": plan(&shell), "event": {
        "id": EVENT_ID, "name": "Stop saving", "category": "Other", "about": null,
        "start": { "Date": { "year": FROM.year, "month": FROM.month } }, "end": null,
        "effects": accounts, "note": "" } } });
    let base = contributions(&run(&shell, &[])?);
    let mine = contributions(&run(&shell, &[json!({ "op": edit.op, "args": edit.args })])?);
    let theirs = contributions(&run(&shell, &[by_hand])?);
    assert_eq!(mine, theirs, "the hand-written edit gives the same result");
    assert_ne!(base, mine);
    Ok(())
}

// ---- through the Try a change task ----

use crate::accounts::{focused_name, tab_to};
use crate::scenarios::{confirm, open_task, press, screen, task_heading, window, window_after};
use craft::egui::{Key, Modifiers};
use retirecraft_ui::screens::scenarios::{PlanDraft, PlanTaskKind, ScenariosIntent};

/// Types `month` into the task's "Stop saving from" field, reached by Tab.
fn type_month(window: &mut craft::ui::testing::Fixture, month: Month) {
    let reached = tab_to(window, "Stop saving from");
    assert!(focused_name(window).starts_with("Stop saving from"), "Tab reaches the month: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text(&month.iso()).key(Key::Enter, Modifiers::NONE).idle(4);
}

/// How many events of the current plan hold the change, as the what-if copy has them.
fn events_of_the_change(shell: &ShellModel) -> Got<usize> {
    let reading = retirecraft_ui::screens::common::read_household(shell)?;
    let plan = shell.what_if_base().or_else(|| shell.scenario()).ok_or("a plan")?;
    let scenario = reading.household.scenarios.iter().find(|s| s.id == plan).ok_or("the plan")?;
    Ok(scenario.events.len())
}

#[test]
fn the_task_stops_saving_from_a_typed_month_on_the_copy_and_nothing_is_saved() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    let base = contributions(&run(&shell.borrow().model, &[])?);
    assert!(!shell.borrow().model.what_if());
    open_task(&mut window, PlanTaskKind::Try)?;
    type_month(&mut window, FROM);
    confirm(&mut window, "Try these changes")?;
    assert!(window.by_label(task_heading(PlanTaskKind::Try)).is_none(), "the task closed");
    let model = &shell.borrow().model;
    assert!(model.what_if(), "the what-if mode is on");
    assert_eq!(stop_saving::held(model), Some(FROM));
    assert!(!model.unsaved(), "nothing is saved");
    let stopped = contributions(&run(model, &held_edits(model))?);
    let later = |c: &[(i64, f64)]| c.iter().filter(|(y, _)| *y > i64::from(FROM.year)).map(|(_, v)| *v).sum::<f64>();
    assert!(later(&stopped) < later(&base), "the results show lower contributions from the month");
    assert!(
        focused_name(&window).starts_with(PlanTaskKind::Try.title()),
        "the focus is on the tile: {}",
        focused_name(&window)
    );
    Ok(())
}

#[test]
fn reopening_shows_the_month_and_a_second_confirm_changes_or_clears_it_without_a_second_event() -> Got<()> {
    let (_dir, mut shell) = crate::accounts::uk_shell()?;
    let base = contributions(&run(&shell, &[])?);
    let mut model = screen(&shell);
    let later = Month { year: 2027, month: 2 };
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = Some(FROM);
        }
    });
    assert!(model.task().is_none(), "the task closed");
    model.apply(&mut shell, ScenariosIntent::OpenTask(PlanTaskKind::Try));
    let shown = model.task().map(|t| t.draft.clone());
    assert!(
        matches!(shown, Some(PlanDraft::Try(ref t)) if t.stop == Some(FROM)),
        "reopened it shows the month: {shown:?} {:?}",
        stop_saving::held(&shell)
    );
    model.apply(&mut shell, ScenariosIntent::CloseTask);
    let before = events_of_the_change(&shell)?;

    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = Some(later);
        }
    });
    assert_eq!(stop_saving::held(&shell), Some(later));
    assert_eq!(events_of_the_change(&shell)?, before, "still one event");

    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = None;
        }
    });
    assert_eq!(stop_saving::held(&shell), None);
    assert_eq!(events_of_the_change(&shell)?, before - 1, "the event is gone");
    assert_eq!(contributions(&run(&shell, &held_edits(&shell))?), base, "the base comes back");
    Ok(())
}

#[test]
fn cancelling_after_choosing_a_month_asks_first() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PlanTaskKind::Try)?;
    type_month(&mut window, FROM);
    press(&mut window, "Cancel")?;
    assert!(window.by_label("Keep editing").is_some(), "Cancel after a month was chosen asks first");
    assert!(!shell.borrow().model.what_if(), "nothing was tried by asking");
    Ok(())
}

#[test]
fn a_plan_with_no_contributions_says_so_in_the_task_and_offers_no_month() -> Got<()> {
    let (_dir, mut window, shell) = window_after(|shell| {
        let household = call(shell.session(), retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }));
        let accounts = household
            .ok()
            .and_then(|h| h.pointer("/household/scenarios/0/accounts").and_then(Value::as_object).cloned())
            .unwrap_or_default();
        let plan = shell.scenario().unwrap_or_default().to_owned();
        for (id, mut policy) in accounts {
            put(&mut policy, "contributions", json!([]));
            let args = json!({ "household": UK, "scenario": plan, "kind": "account", "id": id, "policy": policy });
            let _ = shell.command(retirecraft_ops::scenarios::SET_POLICY, args);
        }
    })?;
    open_task(&mut window, PlanTaskKind::Try)?;
    assert!(window.by_label("Stop saving from").is_none(), "no month control");
    let line = screen(&shell.borrow().model).stop_facts().map(Facts::none_line).unwrap_or_default();
    let said = window.texts().iter().any(|t| t.text == line);
    assert!(said, "the sentence is shown");
    Ok(())
}

// ---- the plan's own events and policies ----

use retirecraft_ui::screens::common::new_id;
use retirecraft_ui::screens::stop_saving::state_of;

/// The current plan's JSON, as saved or on the what-if copy: the shell's session when the mode is off.
fn plan_json(shell: &ShellModel) -> Got<Value> {
    let reading = retirecraft_ui::screens::common::read_household(shell)?;
    let id = plan(shell);
    // Read the raw household, which keeps every field, from the session the screens read.
    let raw = call(&reading.session, retirecraft_ops::households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    raw.pointer("/household/scenarios")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str())))
        .cloned()
        .ok_or_else(|| "the plan".into())
}

/// The policy of each account of the plan, by account id.
fn policies(shell: &ShellModel) -> Got<Vec<(String, Value)>> {
    let plan = plan_json(shell)?;
    Ok(plan
        .get("accounts")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default())
}

/// Sets the policy of account `id` of the plan, as an edit: held in the what-if mode, made for real outside it.
fn set_policy(shell: &mut ShellModel, id: &str, policy: Value) -> Got<()> {
    let args = json!({ "household": UK, "scenario": plan(shell), "kind": "account", "id": id, "policy": policy });
    shell.command(retirecraft_ops::scenarios::SET_POLICY, args)?;
    Ok(())
}

/// Leaves only the first account that has a contribution with one, and no employer or one-time money anywhere:
/// returns its id and the contribution.
fn one_contributor(shell: &mut ShellModel) -> Got<(String, Value)> {
    let mut kept = None;
    for (id, mut policy) in policies(shell)? {
        let contribution = policy.pointer("/contributions/0").cloned();
        let keep = kept.is_none() && contribution.is_some();
        if keep {
            kept = contribution.map(|c| (id.clone(), c));
        } else {
            put(&mut policy, "contributions", json!([]));
        }
        put(&mut policy, "employer", Value::Null);
        put(&mut policy, "one_time", json!([]));
        set_policy(shell, &id, policy)?;
    }
    kept.ok_or_else(|| "an account with a contribution".into())
}

/// Sets field `key` of the JSON object `value`.
fn put(value: &mut Value, key: &str, to: Value) {
    if let Some(object) = value.as_object_mut() {
        object.insert(key.to_owned(), to);
    }
}

fn user_event(start: Value, factor: f64, account: &str) -> Value {
    json!({ "id": EVENT_ID, "name": "My own pause", "category": "Other", "about": null, "start": start, "end": null,
        "effects": [{ "ScaleContribution": { "account": account, "factor": factor } }], "note": "" })
}

fn add_event(shell: &mut ShellModel, event: Value) -> Got<()> {
    let args = json!({ "household": UK, "scope": "scenario", "scenario": plan(shell), "event": event });
    shell.command(events::ADD_EVENT, args)?;
    Ok(())
}

fn event_ids(shell: &ShellModel) -> Got<Vec<String>> {
    let reading = retirecraft_ui::screens::common::read_household(shell)?;
    let listed = call(&reading.session, events::LIST_EVENTS, json!({ "household": UK, "scenario": plan(shell) }))?;
    Ok(listed
        .get("events")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter().filter_map(|r| r.pointer("/event/id").and_then(Value::as_str).map(str::to_owned)).collect()
        })
        .unwrap_or_default())
}

#[test]
fn the_changes_id_can_never_be_one_an_event_named_by_the_user_gets() {
    assert!(EVENT_ID.chars().any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')));
    for name in ["Stop saving", "stop_saving", "STOP SAVING", "stop-saving", "stop.saving"] {
        assert_ne!(new_id(name, &[]), EVENT_ID, "{name}");
    }
}

#[test]
fn an_event_of_the_users_with_the_changes_id_is_named_and_left_alone_and_nothing_is_held() -> Got<()> {
    for (start, factor) in
        [(json!({ "AtRetirement": "ellis" }), 0.0), (json!({ "Date": { "year": 2030, "month": 1 } }), 0.5)]
    {
        let (_dir, mut shell) = uk_shell()?;
        let account = facts(&shell)?.accounts.first().map(|(id, _)| id.clone()).ok_or("an account")?;
        add_event(&mut shell, user_event(start, factor, &account))?;
        let before = event_ids(&shell)?;
        let Outcome::Refused(why) = stop_saving::stop_from(&mut shell, FROM) else { return Err("refused".into()) };
        assert!(
            why.contains("My own pause") && why.contains("Events"),
            "it names the event and points to Events: {why}"
        );
        assert!(!shell.what_if() && shell.what_if_edits().is_empty(), "nothing is held, and the mode was not started");
        assert_eq!(stop_saving::clear(&mut shell), Outcome::Unchanged, "and it is not taken for the stop");
        assert_eq!(stop_saving::held(&shell), None);
        assert_eq!(event_ids(&shell)?, before, "the event is still there");
    }
    Ok(())
}

#[test]
fn a_contribution_added_after_the_stop_is_brought_in_by_the_next_confirm() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (_first, contribution) = one_contributor(&mut shell)?;
    let other = policies(&shell)?.into_iter().map(|(id, _)| id).find(|id| *id != _first).ok_or("another account")?;
    let mut model = screen(&shell);
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = Some(FROM);
        }
    });
    assert_eq!(stop_saving::held(&shell), Some(FROM));
    assert!(!state_of(&shell).ok_or("state")?.stale(), "the stop covers its one account");
    // Another account gets a contribution in the same what-if.
    let mut policy = policies(&shell)?.into_iter().find(|(id, _)| *id == other).map(|(_, p)| p).ok_or("policy")?;
    put(&mut policy, "contributions", json!([contribution]));
    set_policy(&mut shell, &other, policy)?;
    assert!(state_of(&shell).ok_or("state")?.stale(), "the held stop no longer covers every account");
    model.refresh(&shell);
    assert!(model.stop_stale(), "the task says so");
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.refresh_stop = true;
        }
    });
    let now = state_of(&shell).ok_or("state")?;
    assert!(!now.stale(), "brought up to date");
    assert_eq!(now.stop.map(|e| e.effects.len()), Some(2), "both accounts, in the one event");
    assert_eq!(event_ids(&shell)?.iter().filter(|id| *id == EVENT_ID).count(), 1);
    // The same month, with nothing out of date, changes nothing.
    assert_eq!(stop_saving::stop_from(&mut shell, FROM), Outcome::Unchanged);
    Ok(())
}

#[test]
fn a_plan_whose_only_contributions_are_an_employers_share_says_it_has_none_of_its_own() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut first = true;
    for (id, mut policy) in policies(&shell)? {
        put(&mut policy, "contributions", json!([]));
        put(&mut policy, "employer", if first { json!({ "fixed_percent": 0.05, "tiers": [] }) } else { Value::Null });
        first = false;
        set_policy(&mut shell, &id, policy)?;
    }
    let facts = facts(&shell)?;
    assert!(!facts.offered() && facts.fixed_employer_goes_on);
    assert_ne!(facts.none_line(), Facts::none_to_stop(), "it does not say there are no contributions");
    assert_eq!(stop_saving::stop_from(&mut shell, FROM), Outcome::Refused(facts.none_line()));
    Ok(())
}

/// The facts of the plan after `change` made to its accounts' policies and assumptions, as edits.
fn facts_with(change: impl Fn(&mut ShellModel, &str, &str) -> Got<()>) -> Got<Facts> {
    let (_dir, mut shell) = uk_shell()?;
    let (first, _) = one_contributor(&mut shell)?;
    let other = policies(&shell)?.into_iter().map(|(id, _)| id).find(|id| *id != first).ok_or("another account")?;
    change(&mut shell, &first, &other)?;
    facts(&shell)
}

fn with_policy(shell: &mut ShellModel, id: &str, set: impl Fn(&mut Value)) -> Got<()> {
    let mut policy = policies(shell)?.into_iter().find(|(i, _)| i == id).map(|(_, p)| p).ok_or("policy")?;
    set(&mut policy);
    set_policy(shell, id, policy)
}

fn with_sweep(shell: &mut ShellModel, from: Value, into: Value) -> Got<()> {
    let mut assumptions = plan_json(shell)?.get("assumptions").cloned().ok_or("assumptions")?;
    put(&mut assumptions, "sweep_surplus_from", from);
    put(&mut assumptions, "reinvest_into", into);
    let args = json!({ "household": UK, "scenario": plan(shell), "assumptions": assumptions });
    shell.command(retirecraft_ops::scenarios::SET_ASSUMPTIONS, args)?;
    Ok(())
}

#[test]
fn the_lines_follow_what_the_plan_has_an_employers_match_a_fixed_share_one_time_money_and_a_sweep() -> Got<()> {
    let plain = facts_with(|_, _, _| Ok(()))?;
    let matched = facts_with(|shell, first, _| {
        with_policy(shell, first, |p| {
            p["employer"] =
                json!({ "fixed_percent": 0.0, "tiers": [{ "employee_percent": 0.05, "match_percent": 0.5 }] })
        })
    })?;
    let fixed = facts_with(|shell, first, _| {
        with_policy(shell, first, |p| put(p, "employer", json!({ "fixed_percent": 0.03, "tiers": [] })))
    })?;
    let one_time = facts_with(|shell, first, _| {
        with_policy(shell, first, |p| {
            put(
                p,
                "one_time",
                json!([{ "id": "gift", "name": "Gift", "amount": 1000.0,
            "growth": { "Fixed": 0.0 }, "date": { "Date": { "year": 2030, "month": 6 } } }]),
            )
        })
    })?;
    assert!(!plain.match_stops && !plain.fixed_employer_goes_on && !plain.one_time_goes_on);
    assert!(matched.match_stops && !matched.fixed_employer_goes_on && !matched.one_time_goes_on);
    assert!(fixed.fixed_employer_goes_on && !fixed.match_stops);
    assert!(one_time.one_time_goes_on && !one_time.match_stops && !one_time.fixed_employer_goes_on);
    // Each has a line the plain plan does not, and the three are different lines.
    let extra = |facts: &Facts| facts.lines().into_iter().filter(|l| !plain.lines().contains(l)).collect::<Vec<_>>();
    assert!(plain.lines().len() < matched.lines().len());
    let (a, b, c) = (extra(&matched), extra(&fixed), extra(&one_time));
    assert!(!a.is_empty() && !b.is_empty() && !c.is_empty());
    assert!(a != b && b != c && a != c, "{a:?} {b:?} {c:?}");

    // The surplus rule: spent, or reinvested from a point into an account the line names.
    let spent = facts_with(|shell, _, _| with_sweep(shell, Value::Null, Value::Null))?;
    let reinvested =
        facts_with(|shell, _, other| with_sweep(shell, json!({ "Date": { "year": 2031, "month": 3 } }), json!(other)))?;
    assert_eq!(spent.surplus, Surplus::Spent);
    assert_ne!(spent.surplus_line(), reinvested.surplus_line());
    let line = reinvested.surplus_line();
    let Surplus::Reinvested { from, into } = &reinvested.surplus else { return Err("it reinvests".into()) };
    assert!(
        line.contains(from.as_str()) && from.contains("2031")
            || line.contains(&retirecraft_ui::format::month_text(Month { year: 2031, month: 3 }))
    );
    assert!(into.as_ref().is_some_and(|name| line.contains(name.as_str())), "it names the account: {line}");
    Ok(())
}

#[test]
fn a_partial_confirm_refused_at_the_stop_leaves_the_task_open_and_an_undo_after_it_closes_it_as_changed_elsewhere()
-> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = facts(&shell)?.accounts.first().map(|(id, _)| id.clone()).ok_or("an account")?;
    add_event(&mut shell, user_event(json!({ "Date": { "year": 2030, "month": 1 } }), 0.5, &account))?;
    let mut model = screen(&shell);
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            if let Some(age) = t.ages.first_mut() {
                age.1 += 2;
            }
            t.stop = Some(FROM);
        }
    });
    assert!(model.task().is_some(), "the refusal keeps the task open");
    assert!(model.stop_problem().is_some_and(|p| p.contains("My own pause")), "and says why beside the field");
    assert_eq!(shell.what_if_edits().len(), 1, "the age step was taken, the stop was not held");
    model.take_said();
    shell.apply(Intent::Undo);
    model.refresh(&shell);
    assert!(model.task().is_none(), "the task closed");
    assert!(model.take_said().iter().any(|s| s.contains("was changed elsewhere")), "and said it was changed elsewhere");
    Ok(())
}

#[test]
fn an_emptied_month_by_keyboard_holds_nothing_and_the_dont_stop_button_gives_the_focus_to_the_field() -> Got<()> {
    let (_dir, mut window, shell) = window()?;
    open_task(&mut window, PlanTaskKind::Try)?;
    type_month(&mut window, FROM);
    window.key(Key::A, Modifiers::COMMAND).key(Key::Delete, Modifiers::NONE).key(Key::Enter, Modifiers::NONE).idle(4);
    confirm(&mut window, "Try these changes")?;
    {
        let model = &shell.borrow().model;
        assert_eq!(stop_saving::held(model), None, "an emptied field stops nothing");
        assert!(model.what_if_edits().is_empty());
    }
    open_task(&mut window, PlanTaskKind::Try)?;
    type_month(&mut window, FROM);
    press(&mut window, "Don't stop saving")?;
    window.idle(4);
    assert!(
        focused_name(&window).starts_with("Stop saving from"),
        "the focus goes to the field: {}",
        focused_name(&window)
    );
    assert!(window.by_label("Don't stop saving").is_none(), "the month is out of the draft");
    Ok(())
}

#[test]
fn a_refusal_of_the_stop_ends_with_its_task_and_is_not_shown_when_it_is_opened_again() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let account = facts(&shell)?.accounts.first().map(|(id, _)| id.clone()).ok_or("an account")?;
    add_event(&mut shell, user_event(json!({ "Date": { "year": 2030, "month": 1 } }), 0.5, &account))?;
    let mut model = screen(&shell);
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = Some(FROM);
        }
    });
    assert!(model.stop_problem().is_some(), "the refusal is shown beside the field");
    model.apply(&mut shell, ScenariosIntent::CloseTask);
    model.apply(&mut shell, ScenariosIntent::OpenTask(PlanTaskKind::Try));
    assert!(model.task().is_some(), "the task opens again");
    assert_eq!(model.stop_problem(), None, "and shows no refusal from before");
    Ok(())
}

#[test]
fn emptying_the_month_and_asking_for_an_update_are_announced_in_words_that_are_true() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    crate::scenarios::through_task(&mut model, &mut shell, PlanTaskKind::Try, |d| {
        if let PlanDraft::Try(t) = d {
            t.stop = Some(FROM);
        }
    });
    model.apply(&mut shell, ScenariosIntent::OpenTask(PlanTaskKind::Try));
    model.take_said();
    let Some(PlanDraft::Try(mut draft)) = model.task().map(|t| t.draft.clone()) else { return Err("the draft".into()) };
    draft.stop = None;
    model.apply(&mut shell, ScenariosIntent::EditTask(PlanDraft::Try(draft.clone())));
    let said = model.take_said().join(" ");
    assert!(said.contains("Confirm") && !said.contains("will not stop"), "{said}");
    draft.refresh_stop = true;
    model.apply(&mut shell, ScenariosIntent::EditTask(PlanDraft::Try(draft)));
    assert!(!model.take_said().is_empty(), "the update is announced");
    Ok(())
}
