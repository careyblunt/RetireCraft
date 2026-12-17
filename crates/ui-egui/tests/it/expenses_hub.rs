//! The Expenses hub on Spending's first tab (docs/ui-style-guide.md §2, #508): the chart of the plan's yearly spending,
//! essential and discretionary, then the "Add or change an expense" tile, and nothing else; and Spending's two tabs.

use crate::accounts::{Got, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::hub::{hub_parts_of, screen_parts, tiles_at_least_the_grid_s_width};
use crate::outline::{deeper_inside, headings_in_order};
use crate::spending::{HEADING, RULE_HEADING, RULE_TILE, TILE, add_discretionary, landed, polled_until, quick_shell};
use crate::spending::{screen, spending_window};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ui::screens::data::SpendingClass;
use retirecraft_ui::screens::spending::SpendingIntent;
use retirecraft_ui::shell::{Intent, Shell, View};
use std::cell::RefCell;
use std::rc::Rc;

/// The start of the chart's title, which names it before the plan.
const CHART: &str = "Yearly spending in";

/// The hub's output, the chart's panel, and its one tile.
fn hub(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, CHART, &[TILE])
}

/// Expenses over the UK sample, its first run landed before it is drawn and the run's toasts taken unshown.
fn settled() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::Expenses));
    assert!(polled_until(&mut model, landed), "the run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::Expenses);
    Ok((dir, window, shell))
}

/// The names of the nodes of `role` the window shows.
fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

#[test]
fn the_hub_holds_the_chart_then_its_tile_and_nothing_else() -> Got<()> {
    let (_dir, window, _shell) = settled()?;
    let (chart, tiles) = hub(&window)?;
    assert_eq!(tiles.len(), 1, "the one tile is drawn: {tiles:?}");
    assert!(tiles.iter().all(|(_, tile)| tile.top() >= chart.bottom()), "the tile is under the chart");
    let parts = screen_parts(&window, "Expenses")?;
    let label = Some(Role::Node(AccessRole::Label));
    let group = Some(Role::Node(AccessRole::Group));
    // The pair's tabs and the screen's own heading, then its notices, which are text alone, then the chart and the
    // tile: no summary lines, list or form of the expenses (#501's stopgap lines are gone).
    let frame = |(role, name): &&(Option<Role>, String)| {
        (*role == Some(Role::Node(AccessRole::TabList)) && name == "Spending views")
            || (*role == Some(Role::Node(AccessRole::Heading)) && name == "Expenses")
    };
    let mut rest = parts.iter().skip_while(frame);
    let after_notices: Vec<&(Option<Role>, String)> = rest.by_ref().skip_while(|(role, _)| *role == label).collect();
    let listed: Vec<String> = after_notices.iter().map(|(role, name)| format!("{role:?} {name}")).collect();
    assert_eq!(after_notices.len(), 2, "the chart and the tile, and nothing else: {listed:?}");
    assert!(after_notices.iter().all(|(role, _)| *role == group), "each a group: {listed:?}");
    assert!(after_notices.first().is_some_and(|(_, n)| n.starts_with(CHART)), "the chart first: {listed:?}");
    assert!(after_notices.get(1).is_some_and(|(_, n)| n == TILE), "then the tile: {listed:?}");
    Ok(())
}

#[test]
fn the_keyboard_goes_through_the_chart_then_to_the_tile() -> Got<()> {
    let (_dir, mut window, _shell) = settled()?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (chart, _) = hub(&window)?;
    let mut landed: Vec<(String, Rect)> = Vec::new();
    for _ in 0..80 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let tree = window.tree();
        let key = tree.focused_key();
        let (Some(name), Some(rect)) = (tree.name_of(key), tree.bounds_of(key)) else { continue };
        if landed.iter().any(|(n, _)| n == name) {
            break;
        }
        landed.push((name.to_owned(), rect));
    }
    let names: Vec<&str> = landed.iter().map(|(n, _)| n.as_str()).collect();
    let on_chart: Vec<usize> =
        landed.iter().enumerate().filter(|(_, (_, rect))| chart.contains_rect(*rect)).map(|(at, _)| at).collect();
    let (Some(first), Some(last)) = (on_chart.first(), on_chart.last()) else {
        return Err(format!("Tab reaches the chart: {names:?}").into());
    };
    let tile = landed.iter().position(|(name, _)| name.starts_with(TILE)).ok_or(format!("the tile: {names:?}"))?;
    assert!(on_chart.windows(2).all(|p| p[1] == p[0] + 1), "the chart's stops come together: {names:?}");
    assert!(*first < tile && *last < tile, "the chart's stops, then the tile: {names:?}");
    // Its keyboard and screen-reader ways in are outside "About this chart": the slider and "Show as table".
    let chart_stops: Vec<&str> = on_chart.iter().filter_map(|at| names.get(*at).copied()).collect();
    assert!(chart_stops.iter().any(|n| n.starts_with("Year on the spending chart")), "the slider: {chart_stops:?}");
    assert!(chart_stops.iter().any(|n| n.starts_with("Show as table: Yearly spending")), "the table: {chart_stops:?}");
    Ok(())
}

#[test]
fn the_chart_reads_out_each_year_and_shows_the_same_as_a_table() -> Got<()> {
    let (_dir, mut window, _shell) = settled()?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let images = names_of(&window, AccessRole::Image);
    let chart = images.iter().find(|n| n.starts_with(CHART)).ok_or(format!("the chart is named: {images:?}"))?;
    assert!(chart.contains("in the money of the plan's start"), "its name says the money it is in: {chart}");
    assert!(chart.contains("Essential from") && chart.contains("in all from"), "and sums up its series: {chart}");
    let sliders = names_of(&window, AccessRole::Slider);
    assert!(sliders.iter().any(|n| n.starts_with("Year on the spending chart")), "a readout: {sliders:?}");
    let reached = tab_to(&mut window, "Show as table: Yearly spending");
    assert!(focused_name(&window).starts_with("Show as table"), "Tab reaches the table's toggle: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let tables = names_of(&window, AccessRole::Table);
    assert!(tables.iter().any(|n| n.starts_with(CHART)), "the table of the same data: {tables:?}");
    Ok(())
}

#[test]
fn each_year_adds_up_the_expenses_that_run_in_it_by_kind() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let before = model.yearly_spending();
    let essential: f64 = model.expenses_of(SpendingClass::Essential).iter().map(|s| s.annual_amount).sum();
    assert!(before.years.len() > 2, "the plan runs over several years: {before:?}");
    assert!(before.discretionary.iter().all(|v| *v == 0.0), "the sample has no discretionary spending: {before:?}");
    // A whole year inside the plan counts each essential expense that runs all of it at its yearly amount.
    let whole = before.essential.get(1).copied().ok_or("a second year")?;
    assert!(whole > 0.0 && whole <= essential + 0.5, "{whole} of {essential}");
    // An expense added for the plan's whole span is counted in its own kind, and only there.
    add_discretionary(&mut model, &mut shell, "Holidays", 8_000.0);
    model.refresh(&shell);
    let after = model.yearly_spending();
    assert_eq!(after.years, before.years, "the same years");
    assert_eq!(after.essential, before.essential, "the essential spending is unchanged");
    let second = after.discretionary.get(1).copied().unwrap_or_default();
    assert!((second - 8_000.0).abs() < 0.5, "a whole year counts the yearly amount: {after:?}");
    // The plan's first year counts only its months within the plan.
    let first = after.discretionary.first().copied().unwrap_or_default();
    let start = match model.timeline() {
        Some(Ok(timeline)) => timeline.start,
        _ => return Err("the timeline is worked out".into()),
    };
    let months = f64::from(13 - start.month);
    assert!((first - 8_000.0 * months / 12.0).abs() < 0.5, "{first} for {months} months from {start:?}");
    Ok(())
}

#[test]
fn an_expense_with_no_date_within_the_plan_is_counted_outside_the_fold_and_named_in_it() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Long ago", 1_000.0);
    model.refresh(&shell);
    // Its end before its start: it costs nothing, and the chart says why it is not on it.
    let id = model.expenses().iter().find(|s| s.name == "Long ago").map(|s| s.id.clone()).ok_or("added")?;
    model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
    model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(id)));
    let mut draft = model.expense_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
    draft.end =
        retirecraft_ui::screens::data::Boundary::Date(retirecraft_ui::shell::results::Month { year: 2000, month: 1 });
    model.apply(&mut shell, SpendingIntent::EditExpense(draft));
    model.apply(&mut shell, SpendingIntent::ConfirmExpense);
    assert!(model.expense_task().is_none(), "saved: {:?}", model.expense_task().and_then(|t| t.problem.clone()));
    model.refresh(&shell);
    let yearly = model.yearly_spending();
    assert!(yearly.undated.iter().any(|l| l.starts_with("Long ago")), "named with why: {yearly:?}");
    assert!(yearly.discretionary.iter().all(|v| *v == 0.0), "and nothing of it is charted: {yearly:?}");
    let (mut window, _shell) = window_over(shell, View::Expenses);
    window.idle(4);
    let texts = shown(&window);
    // The sample's own warnings about its dates are counted on the same line.
    let count = |t: &String| t.contains("1 item with no date within the plan") && t.ends_with("see About this chart.");
    assert!(texts.iter().any(count), "the line outside the fold counts it: {texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Long ago")), "the fold is closed at first: {texts:?}");
    let reached = tab_to(&mut window, "About this chart");
    assert!(focused_name(&window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(shown(&window).iter().any(|t| t.starts_with("Long ago")), "and it names it: {:?}", shown(&window));
    Ok(())
}

#[test]
fn the_tile_is_in_view_at_1920_by_1080_and_not_cut_at_the_right() -> Got<()> {
    let (_dir, mut window, _shell) = settled()?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (_, tiles) = hub(&window)?;
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Expenses"))
        .and_then(|k| tree.bounds_of(k))
        .ok_or("the screen's region")?;
    // In view means inside the screen's own region, above the status bar, not merely inside the window.
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    let (_, tile) = tiles.first().ok_or("the tile")?;
    assert!(tile.bottom() <= region.bottom() && tile.right() <= region.right(), "in view: {tile:?} {region:?}");
    tiles_at_least_the_grid_s_width(&window, &tiles);
    Ok(())
}

#[test]
fn the_rail_opens_expenses_and_the_keyboard_switches_to_the_spending_rule_tab_and_back() -> Got<()> {
    let (_dir, model) = quick_shell()?;
    let (mut window, shell) = window_over(model, View::Income);
    let rail = window.by_label("Spending").ok_or("the rail's entry")?;
    window.click(&rail).idle(4);
    assert_eq!(shell.borrow().model.view(), View::Expenses, "the rail opens the first tab");
    // F6 to the content lands on the shown tab; an arrow moves along the strip and Enter shows the tab there.
    let mut reached = Vec::new();
    for _ in 0..3 {
        window.key(Key::F6, Modifiers::NONE).idle(2);
        reached.push(focused_name(&window));
    }
    assert_eq!(focused_name(&window), "Expenses", "F6 reaches the strip on the shown tab: {reached:?}");
    window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::SpendingRule, "Enter shows Spending rule");
    assert!(window.by_label(RULE_TILE).is_some() && window.by_label(TILE).is_none(), "with its own tiles");
    window.key(Key::ArrowLeft, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::Expenses, "and back to Expenses");
    assert!(window.by_label(TILE).is_some() && window.by_label(RULE_TILE).is_none(), "with its tile");
    Ok(())
}

#[test]
fn a_task_kept_with_something_typed_shows_on_its_own_tab() -> Got<()> {
    let (_dir, mut window, shell) = spending_window(View::Expenses)?;
    let reached = tab_to(&mut window, TILE);
    assert!(focused_name(&window).starts_with(TILE), "Tab reaches the tile: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let reached = tab_to(&mut window, "Name");
    assert!(focused_name(&window).starts_with("Name"), "Tab reaches Name: {reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("Travel").key(Key::Enter, Modifiers::NONE).idle(2);
    // The expense task stays open, with what was typed, while Spending rule is shown: the tab shows its own hub.
    shell.borrow_mut().model.apply(Intent::Show(View::SpendingRule));
    window.idle(4);
    assert!(window.by_label(HEADING).is_none(), "the expense task is not on Spending rule");
    let reached = tab_to(&mut window, RULE_TILE);
    assert!(focused_name(&window).starts_with(RULE_TILE), "Tab reaches the rule's tile: {reached:?}");
    // Its tile asks for the rule's task: the expense task is kept, so its tab is shown, saying why.
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    assert_eq!(shell.borrow().model.view(), View::Expenses, "the kept task's tab is shown");
    assert!(said.iter().any(|s| s.starts_with("Add or change an expense is still open")), "{said:?}");
    assert_eq!(focused_name(&window), HEADING, "its heading takes the focus");
    assert!(window.by_label(RULE_HEADING).is_none(), "the rule's task did not open");
    Ok(())
}

#[test]
fn the_hub_s_headings_sit_inside_its_screen_and_its_chart() -> Got<()> {
    // #323 for this tab: a heading inside a section is deeper than that section.
    let (_dir, mut window, _shell) = settled()?;
    let reached = tab_to(&mut window, "About this chart");
    assert!(focused_name(&window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let headings = headings_in_order(&window);
    let chart = headings.iter().find(|(n, _)| n.starts_with(CHART)).map(|(n, _)| n.clone()).ok_or("the chart")?;
    assert_eq!(deeper_inside(&headings, "Expenses", &[&chart, TILE]), Vec::<String>::new(), "{headings:?}");
    assert_eq!(deeper_inside(&headings, &chart, &["About this chart"]), Vec::<String>::new(), "{headings:?}");
    Ok(())
}
