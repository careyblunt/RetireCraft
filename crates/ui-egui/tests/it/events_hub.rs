//! The Events hub (#510, docs/ui-style-guide.md §2): its output, a table of the plan's events with "About this chart"
//! under it, then its nine tiles in the order #499 gives, and nothing else; and the Timeline's Open, which opens an
//! event's own task with it chosen.

use crate::accounts::{Got, UK, focused_name, tab_to};
use crate::event_tiles::{GENERIC, all_tiles, event_of, flow, model_of, one_of_each, shell_with, with_property_events};
use crate::events::labels;
use crate::hub::{hub_parts_of, screen_parts, tiles_at_least_the_grid_s_width};
use crate::override_task::OVER_TILE;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::events::{ADD_EVENT, DETACH_EVENT, SET_EVENT_OVERRIDE};
use retirecraft_ui::format::money_typed;
use retirecraft_ui::screens::events::NewEffect;
use retirecraft_ui::screens::events_view::TABLE_ROWS;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The start of the output's title, which names the plan after it.
const OUTPUT: &str = "Events in";
/// The fold under the table.
const ABOUT: &str = "About this chart";

/// Every tile's title, in the order the hub offers them.
fn titles() -> Vec<&'static str> {
    all_tiles().map(|t| t.1).chain([GENERIC, OVER_TILE]).collect()
}

/// A shared event `id` named `name`, from January of `year` for two years, spending £1,000 a year.
fn dated(id: &str, name: &str, year: i32) -> Value {
    let mut event = event_of(id, name, json!([flow("Expense", 1_000.0)]));
    if let Some(start) = event.get_mut("start") {
        *start = json!({ "Date": { "year": year, "month": 1 } });
    }
    event
}

/// The England sample with shared events dated in 2034, 2028, 2031 (named as the one in 2034), and 2190, past the
/// plan's end; one in 2030 the plan switches off; one in 2032 the plan scales; and the plan's own event in 2029.
fn varied() -> Got<(tempfile::TempDir, ShellModel)> {
    let events = [
        dated("late", "Late trip", 2034),
        dated("early", "Early trip", 2028),
        dated("never", "Far off", 2190),
        dated("off", "Switched off", 2030),
        dated("dup", "Late trip", 2031),
        dated("scaled", "Scaled", 2032),
    ];
    let (dir, mut shell) = shell_with(&events)?;
    let scenario = shell.scenario().ok_or("a plan")?.to_owned();
    for (event, over) in [("off", json!({ "enabled": false })), ("scaled", json!({ "scale": 0.5 }))] {
        let args = json!({ "household": UK, "scenario": scenario, "event": event, "override": over });
        shell.command(SET_EVENT_OVERRIDE, args)?;
    }
    let own =
        json!({ "household": UK, "scope": "scenario", "scenario": scenario, "event": dated("mine", "My own", 2029) });
    shell.command(ADD_EVENT, own)?;
    shell.take_toasts();
    Ok((dir, shell))
}

/// `count` shared events, each spending a year from a year of its own.
fn many(count: i32) -> Vec<Value> {
    (0..count).map(|n| dated(&format!("e{n}"), &format!("Event {n}"), 2027 + n)).collect()
}

/// `shell` showing Events, in a window of `size` drawn for a few frames.
fn window_of(mut shell: ShellModel, size: [f32; 2]) -> (Fixture, Rc<RefCell<Shell>>) {
    shell.apply(Intent::Show(View::Events));
    let shell = Rc::new(RefCell::new(Shell::new(shell)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(size[0], size[1])).idle(6);
    (window, shell)
}

/// The bounds of the screen's region, where its content is drawn: right of the rail and above the status bar.
fn region(window: &Fixture) -> Got<Rect> {
    let tree = window.tree();
    let region = tree.with_role(Role::Node(AccessRole::Group)).into_iter().find(|k| tree.name_of(*k) == Some("Events"));
    Ok(region.and_then(|k| tree.bounds_of(k)).ok_or("the screen's region")?)
}

/// The bounds of the table, named as the output is.
fn table_bounds(window: &Fixture) -> Option<Rect> {
    let tree = window.tree();
    [AccessRole::Table, AccessRole::Grid, AccessRole::TreeGrid, AccessRole::ListBox]
        .into_iter()
        .flat_map(|role| tree.with_role(Role::Node(role)))
        .filter(|k| tree.name_of(*k).is_some_and(|n| n.starts_with(OUTPUT)))
        .find_map(|k| tree.bounds_of(k))
}

#[test]
fn the_table_lists_each_dated_event_in_the_order_it_starts_and_about_this_chart_the_rest() -> Got<()> {
    let (_dir, mut shell) = varied()?;
    let table = model_of(&mut shell).events_table();
    let names: Vec<&str> = table.rows.iter().filter_map(|r| r.first().map(String::as_str)).collect();
    // The two of one name told apart as the tasks' first question tells them, by the order they are stored.
    assert_eq!(names, ["Early trip", "My own", "Late trip (2)", "Scaled", "Late trip (1)"], "in the order they start");
    let row = |name: &str| table.rows.iter().find(|r| r.first().is_some_and(|n| n == name)).cloned();
    let early = row("Early trip").ok_or("the early trip")?;
    assert_eq!(early.len(), 5, "name, starts, ends, what it does, shared or own: {early:?}");
    assert_eq!(early[2], "lasts 24 months", "its end in words");
    assert!(early[3].starts_with("Spending of"), "what it does in words: {early:?}");
    assert_eq!(early[4], "shared by every plan");
    assert_eq!(row("My own").map(|r| r[4].clone()).as_deref(), Some("this plan's own"));
    assert_eq!(row("Scaled").map(|r| r[4].clone()).as_deref(), Some("shared by every plan, changed in this plan"));
    // What it does is the plan's: its scaled amount, not the shared one's.
    let scaled = row("Scaled").ok_or("the scaled event")?;
    assert_ne!(scaled[3], early[3], "the plan halves its spending: {scaled:?} {early:?}");
    // Not in the table: the event past the plan's end, and the one the plan switches off, each said in the fold.
    assert!(!names.iter().any(|n| *n == "Far off" || *n == "Switched off"), "{names:?}");
    assert!(table.undated.len() == 1 && table.undated[0].starts_with("Far off"), "{:?}", table.undated);
    assert!(table.off.len() == 1 && table.off[0].starts_with("Switched off"), "{:?}", table.off);
    assert_eq!(table.notice, None, "the dates are known, so the table is in date order and nothing says otherwise");
    assert_eq!(
        table.count_line().as_deref(),
        Some(
            "1 event with no date within the plan and 1 shared event switched off in this plan: see About this chart."
        ),
        "the line outside the fold counts both"
    );
    Ok(())
}

#[test]
fn the_hub_holds_its_output_then_its_nine_tiles_in_order_and_nothing_else() -> Got<()> {
    let (_dir, shell) = varied()?;
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let parts = screen_parts(&window, "Events")?;
    let label = Some(Role::Node(AccessRole::Label));
    // The screen's own heading, then its notices, which are text alone, then the output and the tiles: no list of
    // events, no event picked and no line of its details.
    let mut rest =
        parts.iter().skip_while(|(role, name)| *role == Some(Role::Node(AccessRole::Heading)) && name == "Events");
    let after: Vec<String> =
        rest.by_ref().skip_while(|(role, _)| *role == label).map(|(_, name)| name.clone()).collect();
    let expected: Vec<String> =
        std::iter::once("Events in Retire at 60".to_owned()).chain(titles().into_iter().map(str::to_owned)).collect();
    assert_eq!(after, expected, "the output, then the tiles in #499's order, and nothing else");
    Ok(())
}

#[test]
fn about_this_chart_starts_closed_with_its_count_outside_and_holds_the_events_left_out_of_the_table() -> Got<()> {
    let (_dir, shell) = varied()?;
    let (mut window, _shell) = window_of(shell, [1920.0, 1080.0]);
    let count =
        "1 event with no date within the plan and 1 shared event switched off in this plan: see About this chart.";
    let shown = labels(&window);
    assert!(shown.iter().any(|l| l == count), "the count is outside the fold: {shown:?}");
    assert!(!shown.iter().any(|l| l.starts_with("Far off") || l.starts_with("Switched off")), "closed: {shown:?}");
    let reached = tab_to(&mut window, ABOUT);
    assert!(focused_name(&window).starts_with(ABOUT), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let shown = labels(&window);
    assert!(shown.iter().any(|l| l.starts_with("Far off")), "the event past the plan's end: {shown:?}");
    assert!(shown.iter().any(|l| l.starts_with("Switched off")), "the event the plan switches off: {shown:?}");
    Ok(())
}

#[test]
fn the_keyboard_goes_through_the_table_and_its_fold_then_the_tiles_in_order() -> Got<()> {
    let (_dir, shell) = varied()?;
    let (mut window, _shell) = window_of(shell, [1920.0, 1080.0]);
    let mut landed: Vec<String> = Vec::new();
    for _ in 0..80 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let name = focused_name(&window);
        if landed.contains(&name) {
            break;
        }
        landed.push(name);
    }
    let at = |start: &str| landed.iter().position(|n| n.starts_with(start));
    let table = at(OUTPUT).ok_or(format!("Tab reaches the table: {landed:?}"))?;
    let fold = at(ABOUT).ok_or(format!("Tab reaches the fold: {landed:?}"))?;
    let tiles: Vec<usize> = titles().into_iter().filter_map(at).collect();
    assert_eq!(tiles.len(), 9, "Tab reaches each tile: {landed:?}");
    assert!(table < fold, "the table, then its fold: {landed:?}");
    assert!(tiles.first().is_some_and(|first| fold < *first), "then the tiles: {landed:?}");
    assert!(tiles.windows(2).all(|p| p[0] < p[1]), "in their order: {landed:?}");
    Ok(())
}

/// Asserts that every tile and the output are inside the screen's region of `window`, at 1920×1080: above the status
/// bar, not cut on the right, each tile as wide as the grid promises, the tiles under the output in reading order, four
/// to a row as the real app draws them.
fn all_in_view(window: &Fixture, case: &str) -> Got<()> {
    let region = region(window)?;
    assert!(region.bottom() < 1080.0, "{case}: the region ends above the status bar: {region:?}");
    let (output, tiles) = hub_parts_of(window, OUTPUT, &titles())?;
    assert_eq!(tiles.len(), 9, "{case}: every tile is drawn: {tiles:?}");
    assert!(output.bottom() <= region.bottom() && output.top() >= region.top(), "{case}: the output {output:?}");
    for (title, tile) in &tiles {
        assert!(tile.top() >= output.bottom(), "{case}: {title} is under the output: {tile:?} {output:?}");
        assert!(tile.bottom() <= region.bottom(), "{case}: {title} is in view: {tile:?} {region:?}");
        assert!(tile.right() <= region.right(), "{case}: {title} is not cut on the right: {tile:?} {region:?}");
    }
    tiles_at_least_the_grid_s_width(window, &tiles);
    let mut sorted: Vec<&(String, Rect)> = tiles.iter().collect();
    sorted.sort_by(|a, b| a.1.top().round().total_cmp(&b.1.top().round()).then(a.1.left().total_cmp(&b.1.left())));
    let order: Vec<&str> = sorted.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(order, titles(), "{case}: the tiles in reading order");
    // The real app at 1920×1080 and 100% scaling draws its rail as wide as this window's, and its tiles four to a row
    // (#510, measured from its accessibility tree): this layout is that one.
    let top = sorted.first().map(|(_, r)| r.top()).ok_or(format!("{case}: no tiles"))?;
    let first_row = sorted.iter().filter(|(_, r)| (r.top() - top).abs() < 1.0).count();
    assert_eq!(first_row, 4, "{case}: four tiles to a row, as in the real app: {order:?}");
    Ok(())
}

/// #510: all nine tiles and the output are in view at the reference window size, 1920×1080: with no events, with so
/// many that the table is at its height limit, with the what-if notice, and with a tile that needs something first.
#[test]
fn the_output_and_all_nine_tiles_are_in_view_at_1920_by_1080() -> Got<()> {
    // No events: the table says so; the sample has no debt, so "Pay off a debt early" needs one first.
    let (_dir, shell) = shell_with(&[])?;
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    assert!(labels(&window).iter().any(|l| l == "No events yet."), "{:?}", labels(&window));
    assert!(labels(&window).iter().any(|l| l == "Needs a debt first"), "a tile needs a debt first");
    all_in_view(&window, "no events, a tile needing a debt first")?;

    // Many events, each in the table: it is at its height limit, and scrolls the rest itself.
    let (_dir, shell) = shell_with(&many(30))?;
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    all_in_view(&window, "many events")?;

    // With the what-if notice over the hub, and the many events.
    let (_dir, mut shell) = shell_with(&many(30))?;
    shell.apply(Intent::SetWhatIf(true));
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    assert!(labels(&window).iter().any(|l| l.starts_with("What-if:")), "the what-if notice is drawn");
    all_in_view(&window, "many events, with the what-if notice")?;

    // With the line outside the fold too, and one of each kind of event, the tiles counting them.
    let (_dir, shell) = varied()?;
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    all_in_view(&window, "with the fold's count line")?;
    Ok(())
}

#[test]
fn the_table_shows_at_most_its_height_limit_and_scrolls_the_rest() -> Got<()> {
    let height = |events: &[Value]| -> Got<f32> {
        let (_dir, shell) = shell_with(events)?;
        let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
        Ok(table_bounds(&window).ok_or("the table is drawn")?.height())
    };
    let limit = i32::from(TABLE_ROWS);
    let one = height(&many(1))?;
    let at_limit = height(&many(limit))?;
    let past = height(&many(limit * 4))?;
    assert!(at_limit > one, "rows up to the limit each add height: {one} {at_limit}");
    assert!((past - at_limit).abs() < 1.0, "rows past it scroll in the table: {at_limit} {past}");
    Ok(())
}

/// #510: the Timeline's Open opens the event's task with it chosen: the life-event tile's task for an event that does
/// just that tile's one thing, else "Add or change an event".
#[test]
fn opening_an_event_opens_its_tile_s_task_when_it_fits_one_else_the_generic_task_with_it_chosen() -> Got<()> {
    let expected = [
        ("wedding", Some(NewEffect::PaymentOut)),
        ("legacy", Some(NewEffect::MoneyIn)),
        ("fees", Some(NewEffect::Spending)),
        ("work", Some(NewEffect::Income)),
        ("buy", Some(NewEffect::BuyProperty)),
        ("sell", Some(NewEffect::SellProperty)),
        ("repay", Some(NewEffect::Overpay)),
        // Two things, or none: the generic task.
        ("move", None),
        ("date", None),
    ];
    for (id, preset) in expected {
        let (_dir, mut shell) = shell_with(&with_property_events())?;
        let mut model = model_of(&mut shell);
        assert!(model.open(&mut shell, id), "{id} opens");
        let task = model.event_task().ok_or(format!("{id}: a task opens"))?;
        assert_eq!(task.preset, preset, "{id}: its tile's task");
        assert_eq!(task.which.as_ref().map(|k| k.id.as_str()), Some(id), "{id}: with it chosen");
    }
    let (_dir, mut shell) = shell_with(&one_of_each())?;
    let mut model = model_of(&mut shell);
    assert!(!model.open(&mut shell, "nothing"), "an event the plan lacks opens nothing");
    assert!(model.event_task().is_none(), "and no task");
    Ok(())
}

/// A shared event `id` named `name`, starting when the event `from` starts.
fn dated_from(id: &str, name: &str, from: &str) -> Value {
    let mut event = event_of(id, name, json!([flow("Expense", 1_000.0)]));
    if let Some(start) = event.get_mut("start") {
        *start = json!({ "Event": { "id": from, "edge": "Start", "offset_months": 0 } });
    }
    event
}

/// The England sample with "Zoo trip" in 2028 and "Art course" in 2033; "Long trip" in 2030, which the plan switches
/// off; "Move abroad", dated from it; and the plan's own "Own plan", dated from "Move abroad".
fn chained() -> Got<(tempfile::TempDir, ShellModel)> {
    let events = [
        dated("zoo", "Zoo trip", 2028),
        dated("art", "Art course", 2033),
        dated("trip", "Long trip", 2030),
        dated_from("abroad", "Move abroad", "trip"),
    ];
    let (dir, mut shell) = shell_with(&events)?;
    let scenario = shell.scenario().ok_or("a plan")?.to_owned();
    let off = json!({ "household": UK, "scenario": scenario, "event": "trip", "override": { "enabled": false } });
    shell.command(SET_EVENT_OVERRIDE, off)?;
    let own = dated_from("own", "Own plan", "abroad");
    shell.command(ADD_EVENT, json!({ "household": UK, "scope": "scenario", "scenario": scenario, "event": own }))?;
    shell.take_toasts();
    Ok((dir, shell))
}

#[test]
fn an_event_dated_through_another_from_one_switched_off_is_in_the_fold_and_a_notice_says_the_rest_are_by_name()
-> Got<()> {
    let (_dir, mut shell) = chained()?;
    let table = model_of(&mut shell).events_table();
    let names: Vec<&str> = table.rows.iter().filter_map(|r| r.first().map(String::as_str)).collect();
    // The dates can't be worked out for the plan, so the events with dates of their own come by name, not by date.
    assert_eq!(names, ["Art course", "Zoo trip"], "only those with a date, by name: {:?}", table.undated);
    let line = |start: &str| table.undated.iter().any(|l| l.starts_with(start));
    assert!(line("Move abroad is dated from Long trip, switched off in"), "directly: {:?}", table.undated);
    assert!(line("Own plan is dated from Move abroad, which has no date in"), "through it: {:?}", table.undated);
    assert!(table.off.iter().any(|l| l.starts_with("Long trip")), "{:?}", table.off);
    let notice = table.notice.clone().ok_or("a notice says why the table is not in date order")?;
    assert!(notice.starts_with("Some events are dated from an event this plan switches off"), "{notice}");
    assert!(!notice.contains("There is no event") && !notice.contains("events["), "in the app's words: {notice}");
    let (window, _shell) = window_of(shell, [1920.0, 1080.0]);
    assert!(labels(&window).contains(&notice), "the hub shows it: {:?}", labels(&window));
    Ok(())
}

#[test]
fn a_shared_event_switched_off_says_when_the_plan_has_its_own_copy_of_it() -> Got<()> {
    let (_dir, mut shell) = shell_with(&[dated("fees", "Course fees", 2030), dated("trip", "Trip", 2031)])?;
    let scenario = shell.scenario().ok_or("a plan")?.to_owned();
    shell.command(DETACH_EVENT, json!({ "household": UK, "scenario": scenario, "event": "fees" }))?;
    let off = json!({ "household": UK, "scenario": scenario, "event": "trip", "override": { "enabled": false } });
    shell.command(SET_EVENT_OVERRIDE, off)?;
    shell.take_toasts();
    let table = model_of(&mut shell).events_table();
    let copied = table.off.iter().find(|l| l.contains("Course fees")).ok_or(format!("{:?}", table.off))?;
    assert!(copied.ends_with("switched off in this plan, which has its own copy of it."), "{copied}");
    let off = table.off.iter().find(|l| l.starts_with("Trip")).ok_or(format!("{:?}", table.off))?;
    assert!(!off.contains("own copy"), "no copy of the trip: {off}");
    Ok(())
}

#[test]
fn the_count_line_warns_of_an_event_with_no_date_and_only_informs_of_one_switched_off() -> Got<()> {
    let off_only = |shell: &mut ShellModel| -> Got<()> {
        let scenario = shell.scenario().ok_or("a plan")?.to_owned();
        let off = json!({ "household": UK, "scenario": scenario, "event": "a", "override": { "enabled": false } });
        shell.command(SET_EVENT_OVERRIDE, off)?;
        Ok(())
    };
    let (_dir, mut shell) = shell_with(&[dated("a", "A", 2030), dated("b", "B", 2031)])?;
    off_only(&mut shell)?;
    let table = model_of(&mut shell).events_table();
    assert!(table.count_line().is_some() && !table.count_warns(), "switched off is the plan's choice: informs");
    let (_dir, mut shell) = shell_with(&[dated("a", "A", 2030), dated("never", "Far off", 2190)])?;
    let table = model_of(&mut shell).events_table();
    assert!(table.count_line().is_some() && table.count_warns(), "no date within the plan: warns");
    let (_dir, mut shell) = varied()?;
    assert!(model_of(&mut shell).events_table().count_warns(), "both: warns");
    Ok(())
}

/// The amounts `text` holds, each word read back as the region writes money in `currency`.
fn amounts_in(text: &str, currency: &str) -> Vec<f64> {
    text.split_whitespace()
        .map(|word| word.trim_end_matches([',', ';', '.']))
        .filter(|word| word.chars().any(|c| c.is_ascii_digit()) && !word.ends_with('%'))
        .filter_map(|word| money_typed(currency, word))
        .collect()
}

/// #541: what each event does says each amount it has, in the plan's money; one with none keeps its words.
#[test]
fn what_each_event_does_says_its_amounts_and_one_with_none_keeps_its_words() -> Got<()> {
    let mut events = with_property_events();
    let part = json!([{ "Overpay": { "liability": "flat-loan", "amount": { "Fixed": 10_000.0 }, "from": null } }]);
    events.push(event_of("part", "Pay some of the flat loan", part));
    // A purchase and a sale with no costs: no costs are said.
    let bare = json!([{ "BuyProperty": {
        "property": { "id": "plot", "name": "Plot", "usage": "Other", "owners": [["ellis", 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 80_000.0, "costs": 0.0, "from": null, "loan": null,
    } }]);
    events.push(event_of("plot", "Buy a plot", bare));
    let sale =
        json!([{ "SellProperty": { "property": "home", "share": 0.25, "costs": 0.0, "proceeds_to": "ellis-cash" } }]);
    events.push(event_of("quarter", "Sell a quarter", sale));
    let (_dir, mut shell) = shell_with(&events)?;
    let model = model_of(&mut shell);
    let currency = model.currency().to_owned();
    let table = model.events_table();
    let does =
        |name: &str| table.rows.iter().find(|r| r.first().is_some_and(|n| n == name)).and_then(|r| r.get(3)).cloned();
    let expected: [(&str, &[f64]); 11] = [
        ("Wedding", &[20_000.0]),
        ("Legacy", &[50_000.0]),
        ("School fees", &[9_000.0]),
        ("Part-time work", &[12_000.0]),
        ("Move house", &[1_000.0, 5_000.0]),
        // The price, the buying costs and the loan.
        ("Buy a flat", &[200_000.0, 5_000.0, 100_000.0]),
        // The selling costs: what the sale brings in is the projection's.
        ("Sell the home", &[1_000.0]),
        ("Pay some of the flat loan", &[10_000.0]),
        ("Clear the flat loan", &[]),
        ("Buy a plot", &[80_000.0]),
        ("Sell a quarter", &[]),
    ];
    for (name, amounts) in expected {
        let words = does(name).ok_or(format!("{name} is in the table: {:?}", table.rows))?;
        let found = amounts_in(&words, &currency);
        for amount in amounts {
            assert!(found.iter().any(|f| (f - amount).abs() < 0.005), "{name} says {amount}: {words}");
        }
        assert_eq!(found.len(), amounts.len(), "{name} says no other amount: {words}");
    }
    // No costs clause where the costs are nothing.
    for name in ["Buy a plot", "Sell a quarter"] {
        let words = does(name).ok_or(format!("{name} is in the table"))?;
        assert!(!words.contains("costs"), "{name} says no costs: {words}");
    }
    // A price, costs, a loan and a repayment of a fixed amount are in the money of the event's date, and say so.
    for name in ["Buy a flat", "Sell the home", "Pay some of the flat loan", "Buy a plot"] {
        let words = does(name).ok_or(format!("{name} is in the table"))?;
        assert!(words.contains("in the money of its date"), "{name} says its money: {words}");
    }
    let nothing = does("Grandchild born").ok_or("the event that does nothing")?;
    assert!(amounts_in(&nothing, &currency).is_empty(), "{nothing}");
    assert!(nothing.starts_with("Nothing"), "it keeps its words: {nothing}");
    Ok(())
}
