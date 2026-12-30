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
        policy["contributions"] = json!([]);
        let args = json!({ "household": UK, "scenario": plan(&shell), "kind": "account", "id": id, "policy": policy });
        shell.command(retirecraft_ops::scenarios::SET_POLICY, args)?;
    }
    let facts = facts(&shell)?;
    assert!(!facts.offered());
    assert!(facts.lines().is_empty());
    assert!(facts.event(FROM).is_none());
    let outcome = stop_saving::stop_from(&mut shell, FROM);
    assert_eq!(outcome, Outcome::Refused(Facts::none_to_stop()));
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
