//! The Events hub's life-event tiles (#505): "Add a one-off payment out", "Add a one-off payment in", "Add a period of
//! extra spending" and "Add a period of extra income". Each opens the event task with its one effect already chosen:
//! its first question offers only the events that do just that, its confirm adds an event with that one effect, its
//! status counts those events, and the focus goes back to it when its task closes (docs/ui-style-guide.md §3, §4).

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell};
use crate::events::{confirm, draft, edit, field_value, put, type_into};
use crate::income::{control_names, shared_names};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::events::ADD_EVENT;
use retirecraft_ui::screens::data::{EffectData, EventEndData, StreamDirection};
use retirecraft_ui::screens::event_task::EffectSlot;
use retirecraft_ui::screens::events::{EventsIntent, EventsModel, NewEffect};
use retirecraft_ui::screens::needs::AddForm;
use retirecraft_ui::screens::task::TileStatus;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The generic tile.
const GENERIC: &str = "Add or change an event";

/// Each life-event tile: its preset, its title, its task's heading and its confirm on a new event.
const TILES: [(NewEffect, &str, &str, &str); 4] = [
    (
        NewEffect::PaymentOut,
        "Add a one-off payment out",
        "Events: add a one-off payment out",
        "Add the one-off payment out",
    ),
    (NewEffect::MoneyIn, "Add a one-off payment in", "Events: add a one-off payment in", "Add the one-off payment in"),
    (
        NewEffect::Spending,
        "Add a period of extra spending",
        "Events: add a period of extra spending",
        "Add the period of extra spending",
    ),
    (
        NewEffect::Income,
        "Add a period of extra income",
        "Events: add a period of extra income",
        "Add the period of extra income",
    ),
];

/// The England sample's cash account, which money in can go to.
const CASH: &str = "ellis-cash";

/// One payment of `amount`, out or in, as stored.
fn lump(direction: &str, amount: f64) -> Value {
    let account = if direction == "Income" { json!(CASH) } else { Value::Null };
    json!({ "LumpSum": {
        "direction": direction, "amount": amount, "real": true, "character": "Windfall", "account": account,
        "counterparty": null,
    } })
}

/// An amount each year, spending or income, as stored.
fn flow(direction: &str, amount: f64) -> Value {
    json!({ "Flow": {
        "direction": direction, "annual_amount": amount, "growth": { "Inflation": { "floor": null, "cap": null } },
        "class": "Essential", "character": "Earnings", "counterparty": null,
    } })
}

/// A shared event `id` named `name`, from the plan's start for two years, doing `effects`.
fn event_of(id: &str, name: &str, effects: Value) -> Value {
    json!({
        "id": id, "name": name, "category": "Other", "about": null, "start": "PlanStart",
        "end": { "For": { "months": 24 } }, "effects": effects, "note": "",
    })
}

/// One event of each life-event kind, one that does two things and one that does nothing.
fn one_of_each() -> Vec<Value> {
    vec![
        event_of("wedding", "Wedding", json!([lump("Expense", 20_000.0)])),
        event_of("legacy", "Legacy", json!([lump("Income", 50_000.0)])),
        event_of("fees", "School fees", json!([flow("Expense", 9_000.0)])),
        event_of("work", "Part-time work", json!([flow("Income", 12_000.0)])),
        event_of("move", "Move house", json!([flow("Expense", 1_000.0), lump("Expense", 5_000.0)])),
        event_of("date", "Grandchild born", json!([])),
    ]
}

/// The ids of the events in `one_of_each` the tile with `preset` offers.
fn fitting(preset: NewEffect) -> &'static [&'static str] {
    match preset {
        NewEffect::PaymentOut => &["wedding"],
        NewEffect::MoneyIn => &["legacy"],
        NewEffect::Spending => &["fees"],
        NewEffect::Income => &["work"],
        _ => &[],
    }
}

/// The England sample with `events` added as shared events.
fn shell_with(events: &[Value]) -> Got<(tempfile::TempDir, ShellModel)> {
    let (dir, mut shell) = uk_shell()?;
    for event in events {
        shell.command(ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    }
    shell.take_toasts();
    Ok((dir, shell))
}

/// The screen's model, read over `shell`.
fn model_of(shell: &mut ShellModel) -> EventsModel {
    let mut model = EventsModel::default();
    model.refresh(shell);
    model
}

/// `shell` showing the Events screen, in a window of `size` drawn for a few frames.
fn window_of(mut shell: ShellModel, size: [f32; 2]) -> (Fixture, Rc<RefCell<Shell>>) {
    shell.apply(Intent::Show(View::Events));
    let shell = Rc::new(RefCell::new(Shell::new(shell)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(size[0], size[1])).idle(4);
    (fixture, shell)
}

/// Tabs to the tile `title`'s button and presses Enter.
fn open_tile(window: &mut Fixture, title: &str) {
    let reached = tab_to(window, title);
    assert!(focused_name(window).starts_with(title), "Tab reaches {title}: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// Fills in the new effect of the task's draft as its fields do: an amount, and for money in the cash account.
fn fill_effect(model: &mut EventsModel, shell: &mut ShellModel, amount: f64) -> Got<()> {
    edit(model, shell, |d| {
        if let Some(EffectSlot::New(effect)) = d.effects.first_mut().map(|e| &mut e.effect) {
            effect.amount = Some(amount);
            if effect.kind == NewEffect::MoneyIn {
                effect.account = Some(CASH.to_owned());
            }
        }
    })
}

/// What `effect` does, as a tile's preset names it.
fn kind_of(effect: &EffectData) -> NewEffect {
    NewEffect::of(effect)
}

#[test]
fn each_tile_opens_its_own_task_with_its_effect_chosen_and_cancel_gives_the_focus_back_to_it() -> Got<()> {
    let (_dir, shell) = shell_with(&one_of_each())?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    for (preset, title, heading, add) in TILES {
        open_tile(&mut window, title);
        assert_eq!(focused_name(&window), heading, "{title} opens its own task, its heading focused");
        assert!(window.by_label(add).is_some(), "on a new event, its confirm named for it");
        // Its first question: only the events that do just its one thing, then a new one.
        for (id, name) in [
            ("wedding", "Wedding"),
            ("legacy", "Legacy"),
            ("fees", "School fees"),
            ("work", "Part-time work"),
            ("move", "Move house"),
            ("date", "Grandchild born"),
        ] {
            let offered = window.by_label(name).is_some();
            assert_eq!(offered, fitting(preset).contains(&id), "{title} offers {name}: {offered}");
        }
        assert!(window.by_label("A new one").is_some(), "and a new one");
        // Only what its effect needs: no other kind offered, and none added or taken off.
        let names = control_names(&window);
        for absent in ["What it does", "Add an effect", "Remove effect 1"] {
            assert!(!names.iter().any(|n| n.starts_with(absent)), "{title} offers no {absent}: {names:?}");
        }
        let ends = names.iter().any(|n| n.starts_with("Ends"));
        assert_eq!(ends, preset.yearly(), "{title} asks for an end only for a period: {names:?}");
        assert!(names.iter().any(|n| n.starts_with("Which plans have it")), "it keeps the plan choice: {names:?}");
        assert_eq!(shared_names(names), Vec::<String>::new(), "no name twice");
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "{title}'s task");
        let reached = tab_to(&mut window, "Cancel");
        assert!(focused_name(&window).starts_with("Cancel"), "Tab reaches Cancel: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_none(), "with nothing typed {title}'s task closes at once");
        assert!(focused_name(&window).starts_with(title), "the focus goes back to {title}: {}", focused_name(&window));
    }
    Ok(())
}

#[test]
fn a_period_task_says_its_end_is_still_to_be_chosen_and_offers_no_single_moment() -> Got<()> {
    let (_dir, shell) = shell_with(&[])?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    open_tile(&mut window, "Add a period of extra spending");
    let ends = field_value(&window, "Ends").unwrap_or_default();
    assert!(ends.starts_with("Not chosen yet"), "the end is still to be chosen: {ends}");
    // The generic task's new event starts as a single moment, and says so.
    tab_to(&mut window, "Cancel");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    open_tile(&mut window, GENERIC);
    let ends = field_value(&window, "Ends").unwrap_or_default();
    assert!(ends.starts_with("No end"), "a new event of the generic task is a single moment: {ends}");
    Ok(())
}

#[test]
fn each_confirm_adds_an_event_with_exactly_its_one_effect_and_says_so_with_the_tile_s_words() -> Got<()> {
    let (_dir, mut shell) = shell_with(&[])?;
    let mut model = model_of(&mut shell);
    for (preset, title, _, _) in TILES {
        model.apply(&mut shell, EventsIntent::OpenTask(Some(preset)));
        let name = format!("From {title}");
        edit(&mut model, &mut shell, |d| name.clone_into(&mut d.name))?;
        fill_effect(&mut model, &mut shell, 4_000.0)?;
        if preset.yearly() {
            // A period needs an end: refused beside it until one is chosen.
            let refused = confirm(&mut model, &mut shell);
            assert!(refused.as_ref().is_err_and(|why| why.contains("needs an end")), "{title}: {refused:?}");
            edit(&mut model, &mut shell, |d| d.end = Some(EventEndData::For { months: 36 }))?;
        }
        model.take_said();
        confirm(&mut model, &mut shell).map_err(|why| format!("{title} is added: {why}"))?;
        let said = model.take_said();
        let thing = title.trim_start_matches("Add a ");
        assert!(said.iter().any(|s| s.starts_with(&format!("Added the {thing} {name}"))), "{title}: {said:?}");
        let added = model.shared().iter().find(|e| e.name == name).ok_or(format!("{name} is stored"))?;
        let kinds: Vec<NewEffect> = added.effects.iter().map(kind_of).collect();
        assert_eq!(kinds, [preset], "{title} adds an event with just its effect");
    }
    // Each was added once, and each tile now counts its own.
    for (preset, title, _, _) in TILES {
        let status = model.event_tile_status(Some(preset));
        assert!(matches!(&status, TileStatus::Count(n) if n.starts_with("1 ")), "{title}: {status:?}");
    }
    let money_in = model.shared().iter().flat_map(|e| &e.effects).find(|e| kind_of(e) == NewEffect::MoneyIn);
    let to_cash = matches!(money_in, Some(EffectData::LumpSum { direction: StreamDirection::Income, account: Some(a), .. }) if a == CASH);
    assert!(to_cash, "the payment in goes to the account chosen: {money_in:?}");
    Ok(())
}

#[test]
fn each_tile_counts_only_its_own_events_in_its_own_words() -> Got<()> {
    let (_dir, mut shell) = shell_with(&[])?;
    for (preset, title, _, _) in TILES {
        assert_eq!(model_of(&mut shell).event_tile_status(Some(preset)), TileStatus::Nothing, "{title}: none yet");
    }
    let mut events = one_of_each();
    events.push(event_of("gift", "Gift", json!([lump("Expense", 3_000.0)])));
    let (_dir, mut shell) = shell_with(&events)?;
    let model = model_of(&mut shell);
    let words = [
        (NewEffect::PaymentOut, "2 one-off payments out"),
        (NewEffect::MoneyIn, "1 one-off payment in"),
        (NewEffect::Spending, "1 period of extra spending"),
        (NewEffect::Income, "1 period of extra income"),
    ];
    for (preset, count) in words {
        assert_eq!(model.event_tile_status(Some(preset)), TileStatus::Count(count.to_owned()), "{preset:?}");
    }
    // The generic tile counts every event, those that do two things or nothing among them.
    let all = model.event_tile_status(None);
    assert!(matches!(&all, TileStatus::Count(n) if n.starts_with(&events.len().to_string())), "{all:?}");
    Ok(())
}

#[test]
fn two_payments_of_one_name_are_told_apart_and_a_third_is_said_with_its_place() -> Got<()> {
    let mut second = event_of("gift-2", "Gift", json!([lump("Expense", 1_000.0)]));
    put(&mut second, "note", json!("The second"));
    let (_dir, mut shell) = shell_with(&[event_of("gift", "Gift", json!([lump("Expense", 3_000.0)])), second])?;
    let mut model = model_of(&mut shell);
    let names: Vec<String> = model.task_items(Some(NewEffect::PaymentOut)).into_iter().map(|i| i.name).collect();
    assert_eq!(shared_names(names.clone()), Vec::<String>::new(), "no two share a name: {names:?}");
    assert!(names.iter().any(|n| n == "Gift (2)"), "the second is told apart by its place: {names:?}");
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::PaymentOut)));
    edit(&mut model, &mut shell, |d| "Gift".clone_into(&mut d.name))?;
    fill_effect(&mut model, &mut shell, 500.0)?;
    model.take_said();
    confirm(&mut model, &mut shell)?;
    let said = model.take_said();
    assert!(said.iter().any(|s| s.starts_with("Added the one-off payment out Gift (3)")), "{said:?}");
    Ok(())
}

#[test]
fn a_task_with_something_typed_is_kept_over_another_tile_s_link_and_one_with_nothing_gives_way() -> Got<()> {
    let (_dir, mut shell) = shell_with(&[])?;
    let mut model = model_of(&mut shell);
    // Nothing typed: the task gives way to the one asked for.
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::Spending)));
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::Income)));
    assert_eq!(model.event_task().and_then(|t| t.preset), Some(NewEffect::Income), "the untyped task gave way");
    model.apply(&mut shell, EventsIntent::OpenTask(None));
    assert_eq!(model.event_task().map(|t| t.preset), Some(None), "to the generic task too");
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::PaymentOut)));
    // Something typed: kept, with what was typed, and it says which task is open.
    edit(&mut model, &mut shell, |d| "Wedding".clone_into(&mut d.name))?;
    model.take_said();
    for asked in [None, Some(NewEffect::MoneyIn)] {
        model.apply(&mut shell, EventsIntent::OpenTask(asked));
        let task = model.event_task().ok_or("the task is kept")?;
        assert_eq!(task.preset, Some(NewEffect::PaymentOut), "kept over {asked:?}");
        assert_eq!(draft(&model)?.name, "Wedding", "with what was typed");
        let said = model.take_said();
        let why = "Add a one-off payment out is still open with what was typed";
        assert!(said.iter().any(|s| s.starts_with(why)), "and it says which: {said:?}");
    }
    Ok(())
}

#[test]
fn a_link_finds_a_tile_s_task_typed_keeps_it_and_its_heading_takes_the_focus() -> Got<()> {
    let (_dir, shell) = shell_with(&[])?;
    let (mut window, shell) = window_of(shell, [1280.0, 2400.0]);
    let (_, title, heading, _) = TILES[0];
    open_tile(&mut window, title);
    type_into(&mut window, "Name", "Wedding")?;
    tab_to(&mut window, "Cancel");
    let said = said_after(&mut window, 4, |window| {
        shell.borrow_mut().model.ask_form(AddForm::Event);
        window.idle(2);
    });
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Wedding"), "what was typed is kept");
    assert!(said.iter().any(|s| s.starts_with("Add a one-off payment out is still open")), "{said:?}");
    assert_eq!(focused_name(&window), heading, "its heading takes the focus");
    Ok(())
}

#[test]
fn adding_from_a_tile_gives_the_focus_back_to_that_tile() -> Got<()> {
    let (_dir, shell) = shell_with(&[])?;
    let (mut window, shell) = window_of(shell, [1280.0, 2400.0]);
    let (_, title, heading, add) = TILES[0];
    open_tile(&mut window, title);
    type_into(&mut window, "Name", "Wedding")?;
    type_into(&mut window, "Amount", "20000")?;
    let said = said_after(&mut window, 4, |window| {
        if let Some(button) = window.by_label(add) {
            window.click(&button).idle(4);
        }
    });
    assert!(window.by_label(heading).is_none(), "the task closes: {said:?}");
    assert!(said.iter().any(|s| s.starts_with("Added the one-off payment out Wedding")), "{said:?}");
    assert!(focused_name(&window).starts_with(title), "the focus goes to {title}: {}", focused_name(&window));
    let status = model_of(&mut shell.borrow_mut().model).event_tile_status(Some(NewEffect::PaymentOut));
    assert_eq!(status, TileStatus::Count("1 one-off payment out".to_owned()), "and its tile counts it");
    Ok(())
}

/// The bounds of each of the hub's tiles, by title, and of the screen's region.
fn tiles_and_region(window: &Fixture) -> Got<(Vec<(String, Rect)>, Rect)> {
    let tree = window.tree();
    let groups: Vec<(String, Rect)> = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .filter_map(|k| Some((tree.name_of(k)?.to_owned(), tree.bounds_of(k)?)))
        .collect();
    let region = groups.iter().find(|(name, _)| name == "Events").map(|(_, r)| *r).ok_or("the screen's region")?;
    let titles: Vec<&str> = TILES.iter().map(|t| t.1).chain([GENERIC]).collect();
    let tiles = groups.into_iter().filter(|(name, _)| titles.contains(&name.as_str())).collect();
    Ok((tiles, region))
}

/// The lead's ruling: at the reference window size, 1920×1080, the tiles are seen without scrolling (ui-style-guide
/// §2), inside the screen's region, above the status bar, and none cut on the right. Until the Events hub (#510), the
/// interim list of events stands over them: with the sample's events, none, and with one of each kind.
#[test]
fn the_tiles_are_in_view_at_1920_by_1080_and_none_is_cut_on_the_right() -> Got<()> {
    for (case, events) in [("the sample's events", Vec::new()), ("one event of each kind", one_of_each())] {
        let (_dir, shell) = shell_with(&events)?;
        let (mut window, _shell) = window_of(shell, [1920.0, 1080.0]);
        window.idle(4);
        let (tiles, region) = tiles_and_region(&window)?;
        assert_eq!(tiles.len(), TILES.len() + 1, "with {case}, every tile is drawn: {tiles:?}");
        assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
        for (title, tile) in &tiles {
            assert!(tile.bottom() <= region.bottom(), "with {case}, {title} ends in view: {tile:?} {region:?}");
            assert!(
                tile.right() <= region.right(),
                "with {case}, {title} is not cut on the right: {tile:?} {region:?}"
            );
        }
        // Reading order: by row, then from the left.
        let mut sorted: Vec<&(String, Rect)> = tiles.iter().collect();
        sorted.sort_by(|a, b| a.1.top().round().total_cmp(&b.1.top().round()).then(a.1.left().total_cmp(&b.1.left())));
        let order: Vec<&str> = sorted.iter().map(|(name, _)| name.as_str()).collect();
        let expected: Vec<&str> = TILES.iter().map(|t| t.1).chain([GENERIC]).collect();
        assert_eq!(order, expected, "with {case}, the life-event tiles come first, in reading order");
    }
    Ok(())
}

/// The names of the window's headings.
fn headings(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Heading))
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// Review fix (#520): a tile's task on an event it offers never turns that event into another kind. It asks nothing that
/// changes what the effect does, its heading says what that is, and a period shows the end the event has.
#[test]
fn a_tile_s_task_on_its_event_asks_nothing_that_changes_its_kind_and_shows_its_end() -> Got<()> {
    let (_dir, shell) = shell_with(&one_of_each())?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    for (preset, title, _, _) in TILES {
        open_tile(&mut window, title);
        let shown = headings(&window);
        let what = retirecraft_ui::screens::events::new_effect_name(preset);
        assert!(shown.iter().any(|h| h == what), "a new one's effect is headed with what it does: {shown:?}");
        let name = match preset {
            NewEffect::PaymentOut => "Wedding",
            NewEffect::MoneyIn => "Legacy",
            NewEffect::Spending => "School fees",
            _ => "Part-time work",
        };
        let found = window.by_label(name).ok_or(format!("{name} is offered"))?;
        window.click(&found).idle(4);
        assert!(window.by_label("Save the changes").is_some(), "{title}'s task is on {name}");
        let names = control_names(&window);
        assert!(!names.iter().any(|n| n.starts_with("Money in or out")), "{title} can't change the kind: {names:?}");
        if preset.yearly() {
            let ends = field_value(&window, "Ends").unwrap_or_default();
            assert!(ends.starts_with("After a number of months"), "{title} shows {name}'s end: {ends}");
            let months = field_value(&window, "Ends: months").unwrap_or_default();
            assert!(months.starts_with("24"), "{title}: its months, {months}");
        }
        tab_to(&mut window, "Cancel");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    Ok(())
}

/// Review fix (#520): the confirm of a tile's task refuses an event that would no longer be one its tile offers, and
/// saves nothing.
#[test]
fn a_tile_s_confirm_refuses_an_event_turned_into_another_kind() -> Got<()> {
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::Spending)));
    model.apply(&mut shell, EventsIntent::ChooseEvent(Some(crate::events::shared("fees"))));
    edit(&mut model, &mut shell, |d| {
        if let Some(EffectSlot::Set(EffectData::Flow { direction, .. })) = d.effects.first_mut().map(|e| &mut e.effect)
        {
            *direction = StreamDirection::Income;
        }
    })?;
    let generation = shell.generation();
    let refused = confirm(&mut model, &mut shell);
    assert!(refused.as_ref().is_err_and(|why| why.contains("just this one thing")), "{refused:?}");
    assert_eq!(shell.generation(), generation, "nothing was saved");
    Ok(())
}

/// Review fix (#520): a one-off payment's task asks no end, and keeps the end its event has.
#[test]
fn a_one_off_task_keeps_the_end_its_event_has() -> Got<()> {
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::PaymentOut)));
    model.apply(&mut shell, EventsIntent::ChooseEvent(Some(crate::events::shared("wedding"))));
    edit(&mut model, &mut shell, |d| "Big wedding".clone_into(&mut d.name))?;
    confirm(&mut model, &mut shell)?;
    let stored = model.shared().iter().find(|e| e.id == "wedding").ok_or("the wedding is stored")?;
    assert_eq!(stored.name, "Big wedding", "renamed");
    assert_eq!(stored.end, Some(EventEndData::For { months: 24 }), "with its end kept");
    Ok(())
}

/// Review fix (#520): "A new one" chosen after an event starts afresh with the tile's own effect.
#[test]
fn a_new_one_chosen_after_an_event_starts_with_the_tile_s_effect() -> Got<()> {
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::Spending)));
    model.apply(&mut shell, EventsIntent::ChooseEvent(Some(crate::events::shared("fees"))));
    model.apply(&mut shell, EventsIntent::ChooseEvent(None));
    let kinds: Vec<NewEffect> = draft(&model)?.effects.iter().map(|e| e.effect.kind()).collect();
    assert_eq!(kinds, [NewEffect::Spending], "a new one starts with spending each year");
    Ok(())
}

/// Review fix (#520): the Timeline's Open finds a tile's task typed and says which task is open.
#[test]
fn the_timeline_s_open_names_the_tile_s_task_it_keeps() -> Got<()> {
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::MoneyIn)));
    edit(&mut model, &mut shell, |d| "Windfall".clone_into(&mut d.name))?;
    model.take_said();
    assert!(model.open(&mut shell, "wedding"), "the open is taken");
    let said = model.take_said();
    let why = "Add a one-off payment in is still open with what was typed: save it or cancel it, then open the event.";
    assert!(said.iter().any(|s| s == why), "{said:?}");
    Ok(())
}

/// Review fix (#520): an event removed in a tile's task gives the focus back to that tile.
#[test]
fn removing_the_event_in_a_tile_s_task_gives_the_focus_back_to_that_tile() -> Got<()> {
    let (_dir, shell) = shell_with(&one_of_each())?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    let (_, title, heading, _) = TILES[2];
    open_tile(&mut window, title);
    for label in ["School fees", "Remove the event…", "Remove"] {
        let found = window.by_label(label).ok_or(format!("{label} is on the screen"))?;
        window.click(&found).idle(4);
    }
    assert!(window.by_label(heading).is_none(), "the removal closes the task");
    assert!(focused_name(&window).starts_with(title), "the focus goes to {title}: {}", focused_name(&window));
    Ok(())
}

/// Review fix (#520): a tile needs attention only for an event it offers.
#[test]
fn a_tile_needs_attention_only_for_its_own_events() -> Got<()> {
    let mut household = crate::events::anchored(false)?;
    // "Move abroad", dated from the trip the plan switches off, is a payment out; "Fees" is spending, dated on its own.
    *household.pointer_mut("/events/1/effects").ok_or("the move")? = json!([lump("Expense", 5_000.0)]);
    let fees = event_of("fees", "Fees", json!([flow("Expense", 2_000.0)]));
    household.pointer_mut("/events").and_then(Value::as_array_mut).ok_or("the events")?.push(fees);
    let (_dir, mut shell) = crate::events::opened(household)?;
    let model = model_of(&mut shell);
    let out = model.event_tile_status(Some(NewEffect::PaymentOut));
    assert!(matches!(&out, TileStatus::Attention(why) if why.contains("Move abroad")), "{out:?}");
    let spending = model.event_tile_status(Some(NewEffect::Spending));
    assert_eq!(spending, TileStatus::Count("1 period of extra spending".to_owned()), "not the move's attention");
    Ok(())
}

/// Merge with #507: the task "Change a shared event in this plan", asked for over a tile's task with something typed,
/// keeps that task and names it as its tile does.
#[test]
fn the_shared_event_task_keeps_a_tile_s_typed_task_and_names_it() -> Got<()> {
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::Spending)));
    edit(&mut model, &mut shell, |d| "Care".clone_into(&mut d.name))?;
    model.take_said();
    model.apply(&mut shell, retirecraft_ui::screens::override_task::OverrideIntent::Open.into());
    assert_eq!(model.event_task().and_then(|t| t.preset), Some(NewEffect::Spending), "the tile's task is kept");
    let said = model.take_said();
    let why = "Add a period of extra spending is still open with what was typed";
    assert!(said.iter().any(|s| s.starts_with(why)), "and named: {said:?}");
    Ok(())
}
