//! The Events hub's life-event tiles (#505): "Add a one-off payment out", "Add a one-off payment in", "Add a period of
//! extra spending" and "Add a period of extra income". Each opens the event task with its one effect already chosen:
//! its first question offers only the events that do just that, its confirm adds an event with that one effect, its
//! status counts those events, and the focus goes back to it when its task closes (docs/ui-style-guide.md §3, §4).
//! Then "Buy a property", "Sell a property" and "Pay off a debt early" (#506), on the same pattern, a sale and an early
//! repayment needing a property or a debt first.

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

/// The tiles of a purchase, a sale and an early repayment (#506), as [`TILES`] gives the others.
const PROPERTY_TILES: [(NewEffect, &str, &str, &str); 3] = [
    (NewEffect::BuyProperty, "Buy a property", "Events: buy a property", "Add the property purchase"),
    (NewEffect::SellProperty, "Sell a property", "Events: sell a property", "Add the property sale"),
    (NewEffect::Overpay, "Pay off a debt early", "Events: pay off a debt early", "Add the early repayment"),
];

/// Every life-event tile, in the order the hub offers them.
fn all_tiles() -> impl Iterator<Item = (NewEffect, &'static str, &'static str, &'static str)> {
    TILES.into_iter().chain(PROPERTY_TILES)
}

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

/// A purchase of a property named `name`, the property `id` owned by `owner`, with the loan `id`-loan named "`name`
/// loan" when `loan`, as stored.
fn purchase(id: &str, name: &str, owner: &str, loan: bool) -> Value {
    let loan = if loan {
        json!({ "id": format!("{id}-loan"), "name": format!("{name} loan"), "amount": 100_000.0, "annual_rate": 0.05,
            "repayment": { "Term": { "ends": { "year": 2045, "month": 1 } } } })
    } else {
        Value::Null
    };
    json!({ "BuyProperty": {
        "property": { "id": id, "name": name, "usage": "Other", "owners": [[owner, 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 200_000.0, "costs": 5_000.0, "from": null, "loan": loan,
    } })
}

/// A sale of half of the property `property`, its proceeds to the cash account, as stored.
fn sale(property: &str) -> Value {
    json!({ "SellProperty": { "property": property, "share": 0.5, "costs": 1_000.0, "proceeds_to": CASH } })
}

/// A repayment clearing the debt `debt`, as stored.
fn repayment(debt: &str) -> Value {
    json!({ "Overpay": { "liability": debt, "amount": "ClearInFull", "from": null } })
}

/// [`one_of_each`] with a purchase of a flat with a loan, a sale of the family home and a repayment of the flat's loan.
fn with_property_events() -> Vec<Value> {
    let mut events = one_of_each();
    events.push(event_of("buy", "Buy a flat", json!([purchase("flat", "Flat", "ellis", true)])));
    events.push(event_of("sell", "Sell the home", json!([sale("home")])));
    events.push(event_of("repay", "Clear the flat loan", json!([repayment("flat-loan")])));
    events
}

/// The ids of the events in `with_property_events` the tile with `preset` offers.
fn fitting(preset: NewEffect) -> &'static [&'static str] {
    match preset {
        NewEffect::PaymentOut => &["wedding"],
        NewEffect::MoneyIn => &["legacy"],
        NewEffect::Spending => &["fees"],
        NewEffect::Income => &["work"],
        NewEffect::BuyProperty => &["buy"],
        NewEffect::SellProperty => &["sell"],
        NewEffect::Overpay => &["repay"],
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
    let (_dir, shell) = shell_with(&with_property_events())?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    for (preset, title, heading, add) in all_tiles() {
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
            ("buy", "Buy a flat"),
            ("sell", "Sell the home"),
            ("repay", "Clear the flat loan"),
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
        assert!(!names.iter().any(|n| n.starts_with("Needs")), "with a property and a debt, needs nothing: {names:?}");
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
    let titles: Vec<&str> = all_tiles().map(|t| t.1).chain([GENERIC]).collect();
    let tiles = groups.into_iter().filter(|(name, _)| titles.contains(&name.as_str())).collect();
    Ok((tiles, region))
}

/// In this fixture's window of 1920×1080, every tile is drawn inside the screen's region, none is cut on the right, and
/// they come in reading order: with the sample's events, none, and with one of each kind under the interim list.
///
/// This does not show that the tiles fit the real app at 1920×1080: the fixture's rail is narrower than the app's, so
/// its tiles fall into rows of four, where the app's fall into rows of two and its last tiles are below the fold. That
/// fit is a known gap until the Events hub (#510) lays out its tiles.
#[test]
fn the_tiles_sit_in_the_fixture_s_region_in_reading_order_and_none_is_cut_on_the_right() -> Got<()> {
    for (case, events) in [("the sample's events", Vec::new()), ("one event of each kind", one_of_each())] {
        let (_dir, shell) = shell_with(&events)?;
        let (mut window, _shell) = window_of(shell, [1920.0, 1080.0]);
        window.idle(4);
        let (tiles, region) = tiles_and_region(&window)?;
        assert_eq!(tiles.len(), all_tiles().count() + 1, "with {case}, every tile is drawn: {tiles:?}");
        assert!(region.bottom() < 1080.0, "the fixture's region ends above its status bar: {region:?}");
        for (title, tile) in &tiles {
            let inside = tile.bottom() <= region.bottom();
            assert!(inside, "with {case}, {title} sits in the fixture's region: {tile:?} {region:?}");
            assert!(
                tile.right() <= region.right(),
                "with {case}, {title} is not cut on the right: {tile:?} {region:?}"
            );
        }
        // Reading order: by row, then from the left.
        let mut sorted: Vec<&(String, Rect)> = tiles.iter().collect();
        sorted.sort_by(|a, b| a.1.top().round().total_cmp(&b.1.top().round()).then(a.1.left().total_cmp(&b.1.left())));
        let order: Vec<&str> = sorted.iter().map(|(name, _)| name.as_str()).collect();
        let expected: Vec<&str> = all_tiles().map(|t| t.1).chain([GENERIC]).collect();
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
    let (_dir, shell) = shell_with(&with_property_events())?;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    for (preset, title, _, _) in all_tiles() {
        open_tile(&mut window, title);
        let shown = headings(&window);
        let what = retirecraft_ui::screens::events::new_effect_name(preset);
        assert!(shown.iter().any(|h| h == what), "a new one's effect is headed with what it does: {shown:?}");
        let name = match preset {
            NewEffect::PaymentOut => "Wedding",
            NewEffect::MoneyIn => "Legacy",
            NewEffect::Spending => "School fees",
            NewEffect::BuyProperty => "Buy a flat",
            NewEffect::SellProperty => "Sell the home",
            NewEffect::Overpay => "Clear the flat loan",
            _ => "Part-time work",
        };
        let found = window.by_label(name).ok_or(format!("{name} is offered"))?;
        window.click(&found).idle(4);
        assert!(window.by_label("Save the changes").is_some(), "{title}'s task is on {name}");
        let names = control_names(&window);
        for kind in ["Money in or out", "What it does", "Add an effect", "Remove effect 1"] {
            assert!(!names.iter().any(|n| n.starts_with(kind)), "{title} can't change the kind: {names:?}");
        }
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

/// The words a tile's live region names its event with, after "Added the".
fn thing(preset: NewEffect) -> &'static str {
    match preset {
        NewEffect::BuyProperty => "property purchase",
        NewEffect::SellProperty => "property sale",
        _ => "early repayment",
    }
}

/// #506: each confirm of a purchase, a sale or an early repayment adds an event with exactly its one effect, on the
/// property or debt chosen, says so in the tile's words, and its tile counts it.
#[test]
fn each_property_or_debt_confirm_adds_an_event_with_exactly_its_one_effect_and_says_so() -> Got<()> {
    let (_dir, mut shell) =
        shell_with(&[event_of("buy", "Buy a flat", json!([purchase("flat", "Flat", "ellis", true)]))])?;
    let mut model = model_of(&mut shell);
    for (preset, title, _, _) in PROPERTY_TILES {
        model.apply(&mut shell, EventsIntent::OpenTask(Some(preset)));
        let name = format!("From {title}");
        edit(&mut model, &mut shell, |d| {
            name.clone_into(&mut d.name);
            if let Some(EffectSlot::New(effect)) = d.effects.first_mut().map(|e| &mut e.effect) {
                match preset {
                    NewEffect::BuyProperty => {
                        "Cottage".clone_into(&mut effect.name);
                        effect.amount = Some(300_000.0);
                        effect.costs = Some(6_000.0);
                    }
                    NewEffect::SellProperty => {
                        effect.property = Some("home".to_owned());
                        effect.share = Some(0.25);
                        effect.costs = Some(0.0);
                        effect.account = Some(CASH.to_owned());
                    }
                    _ => effect.liability = Some("flat-loan".to_owned()),
                }
            }
        })?;
        model.take_said();
        confirm(&mut model, &mut shell).map_err(|why| format!("{title} is added: {why}"))?;
        let said = model.take_said();
        let words = format!("Added the {} {name}", thing(preset));
        assert!(said.iter().any(|s| s.starts_with(&words)), "{title}: {said:?}");
        let added = model.shared().iter().find(|e| e.name == name).ok_or(format!("{name} is stored"))?;
        let kinds: Vec<NewEffect> = added.effects.iter().map(kind_of).collect();
        assert_eq!(kinds, [preset], "{title} adds an event with just its effect");
        let on = match added.effects.first() {
            Some(EffectData::SellProperty { property, .. }) => property.clone(),
            Some(EffectData::Overpay { liability, .. }) => liability.clone(),
            Some(EffectData::BuyProperty { property, .. }) => property.name.clone(),
            other => format!("{other:?}"),
        };
        assert!(["home", "flat-loan", "Cottage"].contains(&on.as_str()), "{title} is on what was chosen: {on}");
    }
    let counts = [
        (NewEffect::BuyProperty, "2 property purchases"),
        (NewEffect::SellProperty, "1 property sale"),
        (NewEffect::Overpay, "1 early repayment"),
    ];
    for (preset, count) in counts {
        assert_eq!(model.event_tile_status(Some(preset)), TileStatus::Count(count.to_owned()), "{preset:?}");
    }
    Ok(())
}

/// #506, as #520's review asked: the confirm of a sale's task refuses its event turned into an early repayment, and saves
/// nothing.
#[test]
fn a_sale_s_confirm_refuses_its_event_turned_into_a_repayment() -> Got<()> {
    let (_dir, mut shell) = shell_with(&with_property_events())?;
    let mut model = model_of(&mut shell);
    model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::SellProperty)));
    model.apply(&mut shell, EventsIntent::ChooseEvent(Some(crate::events::shared("sell"))));
    let repay: EffectData = serde_json::from_value(repayment("flat-loan"))?;
    edit(&mut model, &mut shell, |d| {
        if let Some(slot) = d.effects.first_mut() {
            slot.effect = EffectSlot::Set(repay);
        }
    })?;
    let generation = shell.generation();
    let refused = confirm(&mut model, &mut shell);
    assert!(refused.as_ref().is_err_and(|why| why.contains("just this one thing")), "{refused:?}");
    assert_eq!(shell.generation(), generation, "nothing was saved");
    Ok(())
}

/// #506: with no property, "Sell a property" needs one first, and with no debt, "Pay off a debt early" needs one; each
/// tile is still offered, and its task says where to add one. Once a purchase with a loan is planned, neither needs
/// anything.
#[test]
fn a_sale_needs_a_property_and_a_repayment_a_debt_first_until_one_is_planned() -> Got<()> {
    let (_dir, mut shell) = crate::accounts::sample_shell(retirecraft_ops::sample::UK_SCOTLAND_SINGLE)?;
    let model = model_of(&mut shell);
    let property = TileStatus::Needs("Needs a property first".to_owned());
    let debt = TileStatus::Needs("Needs a debt first".to_owned());
    assert_eq!(model.event_tile_status(Some(NewEffect::SellProperty)), property, "nothing to sell");
    assert_eq!(model.event_tile_status(Some(NewEffect::Overpay)), debt, "nothing to pay off");
    assert_eq!(model.event_tile_status(Some(NewEffect::BuyProperty)), TileStatus::Nothing, "a purchase needs nothing");

    let (mut window, shell) = window_of(shell, [1280.0, 2400.0]);
    let shown = |window: &Fixture| window.texts().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    for line in ["Needs a property first", "Needs a debt first"] {
        assert!(shown(&window).iter().any(|t| t == line), "the tile is offered, and says {line}");
    }
    for (title, why) in [("Sell a property", "no property to sell"), ("Pay off a debt early", "no debt to pay off")] {
        open_tile(&mut window, title);
        let lines = shown(&window);
        let told = lines.iter().any(|t| t.contains(why) && t.contains("Assets and debts"));
        assert!(told, "{title}'s task says why, and where to add one: {lines:?}");
        tab_to(&mut window, "Cancel");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }

    let buy = event_of("buy", "Buy a flat", json!([purchase("flat", "Flat", "isla", true)]));
    shell
        .borrow_mut()
        .model
        .command(ADD_EVENT, json!({ "household": "uk-scotland-single", "scope": "household", "event": buy }))?;
    window.idle(4);
    let model = model_of(&mut shell.borrow_mut().model);
    for preset in [NewEffect::SellProperty, NewEffect::Overpay] {
        let status = model.event_tile_status(Some(preset));
        assert_eq!(status, TileStatus::Nothing, "{preset:?}: a planned purchase and its loan are enough");
    }
    let lines = shown(&window);
    assert!(!lines.iter().any(|t| t.starts_with("Needs a")), "the Needs lines are gone: {lines:?}");
    Ok(())
}

/// #506: a sale's property and a repayment's debt are chosen among the household's and those its events plan, two of one
/// name told apart by "(n)", in the model and in the task's choice.
#[test]
fn a_property_or_debt_of_one_name_is_told_apart_in_the_sale_and_the_repayment() -> Got<()> {
    let mut second = event_of("buy-2", "Buy another", json!([purchase("cottage", "Family home", "ellis", true)]));
    if let Some(loan) = second.pointer_mut("/effects/0/BuyProperty/loan/name") {
        *loan = json!("Flat loan");
    }
    let (_dir, mut shell) =
        shell_with(&[event_of("buy", "Buy a flat", json!([purchase("flat", "Flat", "ellis", true)])), second])?;
    let model = model_of(&mut shell);
    let names = |items: Vec<(String, String)>| items.into_iter().map(|(_, n)| n).collect::<Vec<_>>();
    let properties = names(model.properties_offered());
    assert_eq!(properties, ["Family home (1)", "Flat", "Family home (2)"], "the household's first, then those planned");
    assert_eq!(names(model.debts_offered()), ["Flat loan (1)", "Flat loan (2)"], "each planned loan by its own name");

    let (mut window, shell) = window_of(shell, [1280.0, 2400.0]);
    open_tile(&mut window, "Sell a property");
    crate::events::pick(&mut window, "Property", "Family home (2)")?;
    let chosen = field_value(&window, "Property").unwrap_or_default();
    assert!(chosen.starts_with("Family home (2)"), "the second is chosen by its own name: {chosen}");
    drop(window);
    let shell = Rc::try_unwrap(shell).map_err(|_| "the window is gone")?.into_inner().model;
    let (mut window, _shell) = window_of(shell, [1280.0, 2400.0]);
    open_tile(&mut window, "Pay off a debt early");
    crate::events::pick(&mut window, "Debt", "Flat loan (2)")?;
    let chosen = field_value(&window, "Debt").unwrap_or_default();
    assert!(chosen.starts_with("Flat loan (2)"), "the second loan is chosen by its own name: {chosen}");
    Ok(())
}

/// The words a tile's live region names its event with, after "Changed the", for every life-event tile.
fn changed_thing(preset: NewEffect) -> &'static str {
    match preset {
        NewEffect::PaymentOut => "one-off payment out",
        NewEffect::MoneyIn => "one-off payment in",
        NewEffect::Spending => "period of extra spending",
        NewEffect::Income => "period of extra income",
        other => thing(other),
    }
}

/// #523 review: each tile's task, on a stored event it offers, saves a change to it and says so in its own sentence,
/// not the generic one.
#[test]
fn each_tile_s_task_says_a_change_to_its_event_in_its_own_words() -> Got<()> {
    let (_dir, mut shell) = shell_with(&with_property_events())?;
    let mut model = model_of(&mut shell);
    for (preset, title, _, _) in all_tiles() {
        let id = fitting(preset).first().ok_or(format!("{title} has an event"))?;
        model.apply(&mut shell, EventsIntent::OpenTask(Some(preset)));
        model.apply(&mut shell, EventsIntent::ChooseEvent(Some(crate::events::shared(id))));
        let name = format!("Renamed by {title}");
        edit(&mut model, &mut shell, |d| name.clone_into(&mut d.name))?;
        model.take_said();
        confirm(&mut model, &mut shell).map_err(|why| format!("{title} saves the change: {why}"))?;
        let said = model.take_said();
        let words = format!("Changed the {} {name}, in every plan.", changed_thing(preset));
        assert!(said.iter().any(|s| *s == words), "{title} says {words}: {said:?}");
    }
    Ok(())
}

/// #523 review: a shared purchase that this plan switches off buys nothing in it, so the sale and the repayment still
/// need a property and a debt first, and neither its property nor its loan is offered.
#[test]
fn a_purchase_switched_off_in_this_plan_leaves_the_sale_and_the_repayment_needing_one() -> Got<()> {
    // The England sample, which has no debt, without its home.
    let mut household = crate::accounts::uk_household()?;
    let buy = event_of("buy", "Buy a flat", json!([purchase("flat", "Flat", "ellis", true)]));
    let fields = household.as_object_mut().ok_or("a household")?;
    fields.insert("properties".to_owned(), json!([]));
    fields.insert("events".to_owned(), json!([buy]));
    household.pointer_mut("/scenarios/0").ok_or("a plan")?["event_overrides"] = json!({ "buy": { "enabled": false } });
    let (_dir, mut shell) = crate::events::opened(household)?;
    let model = model_of(&mut shell);
    let property = TileStatus::Needs("Needs a property first".to_owned());
    let debt = TileStatus::Needs("Needs a debt first".to_owned());
    assert_eq!(model.event_tile_status(Some(NewEffect::SellProperty)), property, "the flat is not bought here");
    assert_eq!(model.event_tile_status(Some(NewEffect::Overpay)), debt, "nor its loan taken out");
    assert_eq!(model.properties_offered(), Vec::<(String, String)>::new(), "so the flat is not offered for sale");
    assert_eq!(model.debts_offered(), Vec::<(String, String)>::new(), "nor its loan for repayment");
    Ok(())
}
