//! The Expenses hub on Spending's first tab (docs/ui-style-guide.md §2, #508): the chart of the plan's spending by tax
//! year, essential and discretionary, as the projection works it out, then the "Add or change an expense" tile, and
//! nothing else; and Spending's two tabs.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::hub::{hub_parts_of, screen_parts, tiles_at_least_the_grid_s_width};
use crate::outline::{deeper_inside, headings_in_order};
use crate::spending::{HEADING, RULE_HEADING, RULE_TILE, SEARCH_HEADING, SEARCH_TILE, TILE, add_discretionary};
use crate::spending::{charted, polled_until};
use crate::spending::{quick_shell, screen, spending_window};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{events, scenarios};
use retirecraft_ui::screens::cash_flow::ExplainOut;
use retirecraft_ui::screens::expenses_hub::SpendingByYear;
use retirecraft_ui::screens::spending::SpendingModel;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The start of the chart's title, which names it before the plan.
pub const CHART: &str = "Spending by tax year in";
/// The start of the name of the chart's "Show as table" toggle.
const SHOW_TABLE: &str = "Show as table: Spending by tax year";
/// The start of the name of the chart's slider.
const SLIDER: &str = "Tax year on the spending chart";

/// The hub's output, the chart's panel, and its one tile.
pub fn hub(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, CHART, &[TILE])
}

/// Expenses over the UK sample, the chart's run landed before it is drawn and the run's toasts taken unshown.
pub fn settled() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::Expenses));
    assert!(polled_until(&mut model, charted), "the run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::Expenses);
    Ok((dir, window, shell))
}

/// The chart's figures over the shell's household as it is now, with the tax years they are read from and the view
/// model that sorted them.
pub fn by_year(shell: &mut ShellModel) -> Got<(SpendingByYear, Vec<ExplainOut>, SpendingModel)> {
    let model = screen(shell);
    let run = shell.cash_flow().ok_or("a household and a scenario are open")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the run lands: {failure:?}").into());
    }
    let landed = run.landed().ok_or("a result")?.clone();
    Ok((model.spending_by_year(&landed), landed.years, model))
}

/// The amount of line `id` in tax year `year`, 0 when it has none.
pub fn line(year: &ExplainOut, id: &str) -> f64 {
    year.spending.by_stream.iter().filter(|l| l.id == id).map(|l| l.amount).sum()
}

/// Whether `a` and `b` agree once each of `n` amounts behind them has been rounded to the penny.
pub fn agree(a: f64, b: f64, n: usize) -> bool {
    (a - b).abs() <= 0.005 * n as f64 + 1e-9
}

/// The names of the nodes of `role` the window shows.
pub fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// The texts the window shows.
pub fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// Waits, drawing, until `done` holds of the shell.
fn drawn_until(window: &mut Fixture, shell: &Rc<RefCell<Shell>>, done: impl Fn(&mut ShellModel) -> bool) -> bool {
    for _ in 0..6000 {
        window.idle(1);
        if done(&mut shell.borrow_mut().model) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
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
    assert!(chart_stops.iter().any(|n| n.starts_with(SLIDER)), "the slider: {chart_stops:?}");
    assert!(chart_stops.iter().any(|n| n.starts_with(SHOW_TABLE)), "the table: {chart_stops:?}");
    Ok(())
}

#[test]
fn the_chart_reads_out_each_tax_year_in_the_money_cash_flow_uses_and_shows_the_same_as_a_table() -> Got<()> {
    let (_dir, mut window, shell) = settled()?;
    let (yearly, _, _) = by_year(&mut shell.borrow_mut().model)?;
    let flow = shell.borrow_mut().model.cash_flow().and_then(|r| r.model()).ok_or("the Cash flow model")?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let images = names_of(&window, AccessRole::Image);
    let chart = images.iter().find(|n| n.starts_with(CHART)).ok_or(format!("the chart is named: {images:?}"))?;
    let money = if yearly.real { "in today's money" } else { "in the money of each year" };
    assert_eq!(yearly.real, flow.real, "the chart's money is Cash flow's");
    assert!(chart.contains(money), "its name says the money it is in: {chart}");
    // Labelled by tax year as Cash flow is.
    let labels: Vec<String> = flow.years.iter().map(|y| y.label.clone()).collect();
    assert_eq!(yearly.labels, labels, "the tax years Cash flow shows");
    let first = labels.first().ok_or("a tax year")?;
    assert!(chart.contains(first.as_str()) && chart.contains("Essential from"), "it sums up its series: {chart}");
    // The slider reads out a tax year, and moving it reads out the next.
    let sliders = names_of(&window, AccessRole::Slider);
    assert!(sliders.iter().any(|n| n.starts_with(SLIDER)), "a readout: {sliders:?}");
    let reached = tab_to(&mut window, SLIDER);
    assert!(focused_name(&window).starts_with(SLIDER), "Tab reaches the slider: {reached:?}");
    let value = |window: &Fixture| {
        let tree = window.tree();
        tree.value_of(tree.focused_key()).map(str::to_owned).unwrap_or_default()
    };
    // It reads out a tax year with its spending of each kind, and a step back reads out the tax year before.
    let at = |said: &str| labels.iter().position(|l| said.starts_with(&format!("{l}:")));
    let before = value(&window);
    let shown_at = at(&before).ok_or(format!("a tax year is read out: {before}"))?;
    assert!(before.contains("Essential") && before.contains("Discretionary"), "with each kind: {before}");
    window.key(Key::ArrowLeft, Modifiers::NONE).idle(2);
    let after = value(&window);
    assert_eq!(at(&after), shown_at.checked_sub(1), "a step back reads out the tax year before: {after}");
    let reached = tab_to(&mut window, SHOW_TABLE);
    assert!(focused_name(&window).starts_with("Show as table"), "Tab reaches the table's toggle: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let tables = names_of(&window, AccessRole::Table);
    assert!(tables.iter().any(|n| n.starts_with(CHART)), "the table of the same data: {tables:?}");
    let texts = shown(&window);
    // A row a tax year, from the first: the rows in view are drawn.
    assert!(labels.iter().take(3).all(|l| texts.contains(l)), "a row a tax year: {texts:?}");
    Ok(())
}

#[test]
fn each_tax_year_stacks_the_projection_s_spending_on_the_plan_s_expenses_by_kind() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (before, years, model) = by_year(&mut shell)?;
    assert!(before.labels.len() > 2, "the plan runs over several tax years: {before:?}");
    assert!(before.discretionary.iter().all(|v| *v == 0.0), "the sample has no discretionary spending: {before:?}");
    // Each bar is the projection's own spending on the plan's expenses that year, nothing of its own.
    let ids: Vec<String> = model.expenses().iter().map(|s| s.id.clone()).collect();
    for (at, year) in years.iter().enumerate() {
        let lines: Vec<f64> = ids.iter().map(|id| line(year, id)).collect();
        let stacked = before.essential[at] + before.discretionary[at];
        assert!(agree(stacked, lines.iter().sum(), lines.len()), "tax year {at}: {stacked} of {lines:?}");
        // And with what is left off it, the year's spending in all.
        assert!(agree(stacked, year.spending.total, lines.len() + 1), "tax year {at}: {stacked} of the total");
    }
    assert!(before.essential.iter().any(|v| *v > 0.0), "the sample's living costs are essential: {before:?}");
    // An expense added for the plan's whole span is counted in its own kind, and only there.
    let mut model = model;
    add_discretionary(&mut model, &mut shell, "Holidays", 8_000.0);
    let (after, years, model) = by_year(&mut shell)?;
    let id = model.expenses().iter().find(|s| s.name == "Holidays").map(|s| s.id.clone()).ok_or("added")?;
    assert_eq!(after.labels, before.labels, "the same tax years");
    for (at, year) in years.iter().enumerate() {
        assert!(agree(after.discretionary[at], line(year, &id), 1), "tax year {at}: {after:?}");
    }
    assert!(after.discretionary.iter().skip(1).all(|v| *v > 0.0), "every whole tax year has it: {after:?}");
    Ok(())
}

#[test]
fn household_spending_steps_down_after_the_first_death() -> Got<()> {
    // The sample's couple die at different ages, and its living costs are the household's: from the tax year after the
    // first death they are the survivor's share of what they were, and the chart shows what the projection spends.
    let (_dir, mut shell) = uk_shell()?;
    let (yearly, _, _) = by_year(&mut shell)?;
    let essential = &yearly.essential;
    let stepped = (0..essential.len().saturating_sub(2))
        .find(|at| essential[at + 1] < 0.9 * essential[*at] && essential[at + 2] < 0.9 * essential[*at]);
    assert!(stepped.is_some(), "a tax year after which essential spending is lower and stays lower: {essential:?}");
    Ok(())
}

#[test]
fn an_event_s_spending_is_charted_in_its_effect_s_kind_and_its_one_time_cost_is_named_off_the_chart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (before, _, _) = by_year(&mut shell)?;
    let flow = |amount: f64, class: &str| {
        json!({ "Flow": {
            "direction": "Expense", "annual_amount": amount,
            "growth": { "Inflation": { "floor": null, "cap": null } },
            "class": class, "character": "Earnings", "counterparty": null,
        } })
    };
    let lump = json!({ "LumpSum": {
        "direction": "Expense", "amount": 2_000.0, "real": true, "character": "Earnings", "account": null,
        "counterparty": null,
    } });
    let event = json!({
        "id": "sabbatical", "name": "Sabbatical", "category": "Other", "about": null, "start": "PlanStart",
        "end": { "For": { "months": 24 } }, "effects": [flow(5_000.0, "Essential"), flow(3_000.0, "Discretionary"), lump],
        "note": "",
    });
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    let (after, years, _) = by_year(&mut shell)?;
    for (at, year) in years.iter().enumerate() {
        let essential = after.essential[at] - before.essential[at];
        let discretionary = after.discretionary[at] - before.discretionary[at];
        assert!(agree(essential, line(year, "sabbatical.0"), 3), "tax year {at}: {essential} essential more");
        assert!(agree(discretionary, line(year, "sabbatical.1"), 3), "tax year {at}: {discretionary} more");
    }
    assert!(after.discretionary.first().is_some_and(|v| *v > 0.0), "the event spends in the first year: {after:?}");
    // The one-time cost is no expense of either kind: left off the chart, and named by its event.
    let cost = years.first().map(|y| line(y, "sabbatical")).unwrap_or_default();
    assert!(cost > 0.0, "the one-time cost is spent in the first tax year");
    assert_eq!(after.left_out, ["Sabbatical (one-time costs)"], "named off the chart: {after:?}");
    let (mut window, _shell) = window_over(shell, View::Expenses);
    let reached = tab_to(&mut window, "About this chart");
    assert!(focused_name(&window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let texts = shown(&window);
    let named = |t: &String| t.starts_with("Not on this chart") && t.contains("Sabbatical (one-time costs)");
    assert!(texts.iter().any(named), "the fold names it: {texts:?}");
    Ok(())
}

/// A spending `Flow` effect of `amount` a year, of `class`.
pub fn spending_flow(amount: f64, class: &str) -> serde_json::Value {
    json!({ "Flow": {
        "direction": "Expense", "annual_amount": amount,
        "growth": { "Inflation": { "floor": null, "cap": null } },
        "class": class, "character": "Earnings", "counterparty": null,
    } })
}

/// A one-time cost of `amount`.
pub fn one_time_cost(amount: f64) -> serde_json::Value {
    json!({ "LumpSum": {
        "direction": "Expense", "amount": amount, "real": true, "character": "Earnings", "account": null,
        "counterparty": null,
    } })
}

/// Adds the shared event `id`, named `name`, from the plan's start for two years, with `effects`.
pub fn add_event(shell: &mut ShellModel, id: &str, name: &str, effects: serde_json::Value) -> Got<()> {
    let event = json!({
        "id": id, "name": name, "category": "Other", "about": null, "start": "PlanStart",
        "end": { "For": { "months": 24 } }, "effects": effects, "note": "",
    });
    shell.command(events::ADD_EVENT, json!({ "household": UK, "scope": "household", "event": event }))?;
    Ok(())
}

#[test]
fn an_expense_whose_own_id_starts_as_a_survivor_s_does_is_charted_as_itself() -> Got<()> {
    // Its name gives it the id `survivor-support`: matched as it is, not as a survivor's share of `support`.
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Survivor support", 1_500.0);
    let (yearly, years, model) = by_year(&mut shell)?;
    let id = model.expenses().iter().find(|s| s.name == "Survivor support").map(|s| s.id.clone()).ok_or("added")?;
    assert_eq!(id, "survivor-support", "the id this test is about");
    for (at, year) in years.iter().enumerate() {
        assert!(agree(yearly.discretionary[at], line(year, &id), 1), "tax year {at}: {yearly:?}");
    }
    assert!(yearly.discretionary.iter().all(|v| *v > 0.0), "charted every tax year: {yearly:?}");
    assert!(yearly.left_out.is_empty() && yearly.unsorted.is_empty(), "nothing left off: {yearly:?}");
    Ok(())
}

#[test]
fn a_survivor_s_share_of_an_expense_is_charted_in_its_expense_s_kind_after_the_first_death() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let stream = json!({
        "id": "care", "name": "Care", "owner": "ellis", "direction": "Expense", "annual_amount": 6000.0,
        "start": "PlanStart", "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
        "survivor_percentage": 0.5, "kind": "General", "character": "Earnings", "class": "Discretionary",
    });
    shell.command(scenarios::ADD_STREAM, json!({ "household": UK, "scenario": scenario, "stream": stream }))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    let mut survived = 0;
    for (at, year) in years.iter().enumerate() {
        let (own, share) = (line(year, "care"), line(year, "survivor-care"));
        survived += usize::from(share > 0.0);
        assert!(agree(yearly.discretionary[at], own + share, 2), "tax year {at}: {own} and {share}: {yearly:?}");
    }
    assert!(survived > 0, "Ellis dies first, and Morgan's share runs after");
    assert!(yearly.left_out.is_empty(), "the share is not left off: {yearly:?}");
    Ok(())
}

#[test]
fn an_event_s_flow_after_its_one_time_cost_is_charted_by_its_own_place_in_the_event() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (before, _, _) = by_year(&mut shell)?;
    add_event(
        &mut shell,
        "gap-year",
        "Gap year",
        json!([one_time_cost(1_000.0), spending_flow(4_000.0, "Discretionary")]),
    )?;
    let (after, years, _) = by_year(&mut shell)?;
    for (at, year) in years.iter().enumerate() {
        let more = after.discretionary[at] - before.discretionary[at];
        assert!(agree(more, line(year, "gap-year.1"), 2), "tax year {at}: {more} more");
        assert!(agree(after.essential[at], before.essential[at], 2), "tax year {at}: essential unchanged");
    }
    assert!(after.discretionary.first().is_some_and(|v| *v > 0.0), "the flow is charted: {after:?}");
    Ok(())
}

#[test]
fn a_line_of_nothing_is_not_named_as_left_off() -> Got<()> {
    // A one-time cost of a tenth of a penny is spent, and the projection gives its line as nothing once rounded.
    let (_dir, mut shell) = uk_shell()?;
    add_event(&mut shell, "token", "Token", json!([one_time_cost(0.001)]))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    let listed = years.iter().any(|y| y.spending.by_stream.iter().any(|l| l.id == "token" && l.amount == 0.0));
    assert!(listed, "the projection lists the line, at nothing");
    assert!(yearly.left_out.is_empty(), "and it is not named as left off: {yearly:?}");
    Ok(())
}

#[test]
fn an_id_an_expense_shares_with_an_event_s_one_time_cost_is_left_off_and_says_why() -> Got<()> {
    // The expense "Sabbatical" has the id `sabbatical`, as the event does: the projection adds their lines up as one.
    let (_dir, mut shell) = uk_shell()?;
    let (before, _, _) = by_year(&mut shell)?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Sabbatical", 2_000.0);
    add_event(&mut shell, "sabbatical", "Sabbatical leave", json!([one_time_cost(3_000.0)]))?;
    let (after, _, _) = by_year(&mut shell)?;
    assert_eq!(after.discretionary, before.discretionary, "neither is charted as the expense: {after:?}");
    assert!(after.left_out.is_empty(), "nor named as the event's cost: {after:?}");
    let said = after.unsorted.first().ok_or(format!("it is named as unsorted: {after:?}"))?;
    assert!(said.starts_with("Sabbatical:") && said.contains("can't sort it by kind"), "with why: {said}");
    let (mut window, _shell) = window_over(shell, View::Expenses);
    // The line outside the fold counts it with the run's warnings, which the fold counts on their own.
    let texts = shown(&window);
    let counted = |end: &str| {
        texts.iter().find_map(|t| t.strip_suffix(end).and_then(|n| n.split(' ').next()?.parse::<usize>().ok()))
    };
    let outside = counted(" warnings: see About this chart.").ok_or(format!("the count line: {texts:?}"))?;
    let tree = window.tree();
    let names: Vec<String> = tree.keys().into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect();
    if !names.contains(said) {
        let reached = tab_to(&mut window, "About this chart");
        assert!(focused_name(&window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    let texts = shown(&window);
    let counted = |end: &str| {
        texts.iter().find_map(|t| t.strip_suffix(end).and_then(|n| n.split(' ').next()?.parse::<usize>().ok()))
    };
    let run = counted(" warnings from the projection").or(counted(" warning from the projection")).unwrap_or(0);
    assert_eq!(outside, run + 1, "the count outside the fold has the unsorted line too: {texts:?}");
    let tree = window.tree();
    let names: Vec<&str> = tree.keys().into_iter().filter_map(|k| tree.name_of(k)).collect();
    assert!(names.contains(&said.as_str()), "the fold says it: {names:?}");
    Ok(())
}

#[test]
fn an_expense_that_shares_its_name_with_an_event_of_flows_alone_is_charted() -> Got<()> {
    // An event writes a line under its own id only for a one-time cost: one of flows alone writes `holiday.0`, so the
    // expense "Holiday", id `holiday`, is the only line under its id.
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Holiday", 2_000.0);
    add_event(&mut shell, "holiday", "Holiday", json!([spending_flow(1_000.0, "Essential")]))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    assert!(yearly.unsorted.is_empty(), "nothing is unsorted: {yearly:?}");
    for (at, year) in years.iter().enumerate() {
        assert!(agree(yearly.discretionary[at], line(year, "holiday"), 1), "tax year {at}: {yearly:?}");
    }
    assert!(yearly.discretionary.iter().all(|v| *v > 0.0), "the expense is charted every tax year: {yearly:?}");
    Ok(())
}

#[test]
fn an_event_s_loan_is_named_off_the_chart_by_its_own_name() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let purchase = json!({ "BuyProperty": {
        "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [["ellis", 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 200000.0, "costs": 5000.0, "from": null,
        "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 100000.0, "annual_rate": 0.05,
            "repayment": { "Term": { "ends": { "year": 2045, "month": 1 } } } },
    } });
    add_event(&mut shell, "move", "Move", json!([purchase]))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    assert!(years.iter().any(|y| line(y, "flat-loan") > 0.0), "the loan is repaid");
    assert!(yearly.left_out.iter().any(|n| n == "Flat loan (debt payments)"), "named by its name: {yearly:?}");
    assert!(!yearly.left_out.iter().any(|n| n.contains("flat-loan")), "not by its id: {yearly:?}");
    Ok(())
}

#[test]
fn while_the_run_goes_the_chart_says_how_far_and_a_cancelled_one_says_so_with_run_again() -> Got<()> {
    let (_dir, model) = quick_shell()?;
    let (mut window, shell) = window_over(model, View::Expenses);
    window.idle(1);
    let progress = names_of(&window, AccessRole::ProgressIndicator);
    assert!(progress.iter().any(|n| n.starts_with("Spending chart progress")), "its progress: {progress:?}");
    shell.borrow_mut().model.apply(Intent::CancelRun);
    assert!(drawn_until(&mut window, &shell, |m| m.cash_flow().is_some_and(|r| !r.running())), "it stops");
    let cancelled = shell.borrow_mut().model.cash_flow().is_some_and(|r| r.cancelled() && r.landed().is_none());
    assert!(cancelled, "the first run was cancelled before it landed");
    window.idle(2);
    let notice = "The run was cancelled, so there is no spending to chart.";
    assert!(shown(&window).iter().any(|t| t == notice), "the chart says so: {:?}", shown(&window));
    let reached = tab_to(&mut window, "Run again");
    assert!(focused_name(&window).starts_with("Run again"), "Tab reaches Run again: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(drawn_until(&mut window, &shell, charted), "Run again starts a run that lands");
    window.idle(2);
    assert!(!shown(&window).iter().any(|t| t == notice), "the notice goes once the run lands");
    assert!(names_of(&window, AccessRole::Image).iter().any(|n| n.starts_with(CHART)), "and the chart shows");
    Ok(())
}

#[test]
fn the_rule_and_search_tasks_are_never_drawn_on_expenses() -> Got<()> {
    let (_dir, mut window, shell) = spending_window(View::SpendingRule)?;
    for (tile, heading) in [(RULE_TILE, RULE_HEADING), (SEARCH_TILE, SEARCH_HEADING)] {
        shell.borrow_mut().model.apply(Intent::Show(View::SpendingRule));
        window.idle(4);
        let reached = tab_to(&mut window, tile);
        assert!(focused_name(&window).starts_with(tile), "Tab reaches {tile}: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_some(), "{heading} opens on Spending rule");
        // Shown while the task stays open: Expenses shows its hub, not the task.
        shell.borrow_mut().model.apply(Intent::Show(View::Expenses));
        window.idle(4);
        assert!(window.by_label(heading).is_none(), "{heading} is not drawn on Expenses");
        assert!(window.by_label(TILE).is_some(), "Expenses shows its hub while {heading} stays open");
        shell.borrow_mut().model.apply(Intent::Show(View::SpendingRule));
        window.idle(4);
        assert!(window.by_label(heading).is_some(), "{heading} is still open on its own tab");
        window.key(Key::Escape, Modifiers::NONE).idle(4);
        assert!(window.by_label(heading).is_none(), "{heading} closes");
    }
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
