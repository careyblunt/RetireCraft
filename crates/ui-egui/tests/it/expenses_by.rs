//! The Expenses hub's chart grouped "By expense" (#540): a layer an item, each its own lines in the run, the year's
//! spending in all; the smallest piled as "Other expenses" past eight; the choice of grouping by keyboard, said, and
//! nothing in the household changed; each grouping keeping its own hidden layers; and the tile in view either way.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::expenses_hub::spending_flow;
use crate::expenses_hub::{CHART, add_event, agree, by_year, hub, line, names_of, one_time_cost, settled, shown};
use crate::home_debts::{loan, years_on};
use crate::spending::{TILE, add_discretionary, charted, polled_until, quick_shell, screen};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::households;
use retirecraft_ui::screens::expenses_hub::Grouping;
use retirecraft_ui::screens::expenses_hub::{ExpenseLayer, LayerKind, MOST_LAYERS, grouped};
use retirecraft_ui::screens::spending::SpendingIntent;
use retirecraft_ui::screens::spending_view::piled_note;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The name of the choice of grouping.
const GROUP: &str = "Group spending";

/// Tabs to "Group spending" and picks the entry `steps` down (up when below zero) from the one chosen, by keyboard:
/// what was said over the next frames.
fn group(window: &mut Fixture, steps: i32) -> Vec<String> {
    let reached = tab_to(window, GROUP);
    assert!(focused_name(window).starts_with(GROUP), "Tab reaches the choice: {reached:?}");
    said_after(window, 4, |window| {
        window.key(Key::ArrowDown, Modifiers::ALT).idle(2);
        let key = if steps < 0 { Key::ArrowUp } else { Key::ArrowDown };
        for _ in 0..steps.unsigned_abs() {
            window.key(key, Modifiers::NONE).idle(2);
        }
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    })
}

/// The names of the buttons the window shows: the layer switches among them.
fn buttons(window: &Fixture) -> Vec<String> {
    names_of(window, AccessRole::Button)
}

/// The chart's picture's name: its summary in words.
fn picture(window: &Fixture) -> String {
    names_of(window, AccessRole::Image).into_iter().find(|n| n.starts_with(CHART)).unwrap_or_default()
}

/// A purchase whose loan, "Flat loan", is repaid from the plan's start: a debt's payments in the run.
fn purchase() -> serde_json::Value {
    json!({ "BuyProperty": {
        "property": { "id": "flat", "name": "Flat", "usage": "Other", "owners": [["ellis", 1.0]],
            "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {} },
        "price": 200000.0, "costs": 5000.0, "from": null,
        "loan": { "id": "flat-loan", "name": "Flat loan", "amount": 100000.0, "annual_rate": 0.05,
            "repayment": { "Term": { "ends": { "year": 2045, "month": 1 } } } },
    } })
}

#[test]
fn by_expense_each_layer_is_its_item_s_own_lines_and_both_groupings_add_up_to_the_same_spending() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // With only expenses, both groupings pile the same spending each tax year.
    let (plain, _, _) = by_year(&mut shell)?;
    assert!(!plain.by_expense.is_empty(), "the sample's expenses are layers: {plain:?}");
    for (at, label) in plain.labels.iter().enumerate() {
        let kinds = plain.essential[at] + plain.discretionary[at];
        let layers: Vec<f64> = plain.by_expense.iter().filter_map(|l| l.values.get(at).copied()).collect();
        assert!(agree(kinds, layers.iter().sum(), layers.len() + 2), "{label}: {kinds} and {layers:?}");
    }
    // An expense with a survivor's share, an event's spending and one-time cost, and a loan's payments.
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let care = json!({
        "id": "care", "name": "Care", "owner": "ellis", "direction": "Expense", "annual_amount": 6000.0,
        "start": "PlanStart", "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
        "survivor_percentage": 0.5, "kind": "General", "character": "Earnings", "class": "Discretionary",
    });
    shell.command(
        retirecraft_ops::scenarios::ADD_STREAM,
        json!({ "household": UK, "scenario": scenario, "stream": care }),
    )?;
    let effects =
        json!([spending_flow(5_000.0, "Essential"), spending_flow(3_000.0, "Discretionary"), one_time_cost(2_000.0)]);
    add_event(&mut shell, "sabbatical", "Sabbatical", effects)?;
    add_event(&mut shell, "move", "Move", json!([purchase()]))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    let layer = |name: &str| yearly.by_expense.iter().find(|l| l.name == name);
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    let care = layer("Care").ok_or(format!("the expense is a layer by its name: {names:?}"))?;
    assert!(care.lines.iter().any(|l| l == "survivor-care"), "with its survivor's share: {care:?}");
    let event = layer("Sabbatical").ok_or(format!("the event's spending, by its name: {names:?}"))?;
    assert_eq!(event.lines, ["sabbatical.0", "sabbatical.1"], "both its flows, whatever their kind");
    assert!(layer("Sabbatical (one-time costs)").is_some(), "its one-time cost, as the hub names it: {names:?}");
    assert!(layer("Flat loan (debt payments)").is_some(), "the loan's payments, as the hub names them: {names:?}");
    // Each layer's values are its own lines in the run, and every line of the run is in one layer.
    for layer in &yearly.by_expense {
        for (at, year) in years.iter().enumerate() {
            let own: f64 = layer.lines.iter().map(|id| line(year, id)).sum();
            let value = layer.values.get(at).copied().unwrap_or_default();
            assert!(agree(value, own, layer.lines.len()), "{} in tax year {at}: {value} of {own}", layer.name);
        }
    }
    for year in &years {
        for spent in year.spending.by_stream.iter().filter(|l| l.amount != 0.0) {
            let holding = yearly.by_expense.iter().filter(|l| l.lines.contains(&spent.id)).count();
            assert_eq!(holding, 1, "{} is in one layer: {names:?}", spent.id);
        }
    }
    // The expenses' and events' layers add up to the bars of essential and discretionary spending; the debt's payments
    // and the one-time costs, which that grouping names off its chart, make the rest of the year's spending.
    for (at, year) in years.iter().enumerate() {
        let of = |kinds: &[LayerKind]| -> f64 {
            yearly.by_expense.iter().filter(|l| kinds.contains(&l.kind)).filter_map(|l| l.values.get(at)).sum()
        };
        let kinds = yearly.essential[at] + yearly.discretionary[at];
        let n = yearly.by_expense.len() + 2;
        assert!(agree(of(&[LayerKind::Expense, LayerKind::Event]), kinds, n), "tax year {at}: {kinds}");
        let all = of(&[LayerKind::Expense, LayerKind::Event, LayerKind::Debt, LayerKind::Cost, LayerKind::Other]);
        assert!(agree(all, year.spending.total, n), "tax year {at}: {all} is the year's spending");
    }
    Ok(())
}

#[test]
fn two_expenses_of_one_name_are_layers_told_apart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Gym", 600.0);
    add_discretionary(&mut model, &mut shell, "Gym", 900.0);
    let (yearly, _, _) = by_year(&mut shell)?;
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Gym (1)") && names.contains(&"Gym (2)"), "told apart as the hub tells them: {names:?}");
    Ok(())
}

/// A layer of `kind` named `name`, spending `values`.
fn layer(name: &str, kind: LayerKind, values: &[f64]) -> ExpenseLayer {
    ExpenseLayer { name: name.to_owned(), kind, lines: vec![name.to_owned()], values: values.to_vec() }
}

#[test]
fn past_eight_layers_the_smallest_are_piled_as_other_expenses_and_the_bars_are_unchanged() -> Got<()> {
    let total = |values: &[f64]| values.iter().sum::<f64>();
    // Eight are drawn as they are.
    let eight: Vec<ExpenseLayer> =
        (0..MOST_LAYERS).map(|i| layer(&format!("E{i}"), LayerKind::Expense, &[i as f64, 1.0])).collect();
    let drawn = grouped(&eight);
    assert_eq!(drawn.series.len(), eight.len(), "every layer: {drawn:?}");
    assert!(drawn.other.is_empty());
    // Twelve: the smallest go into one last layer, and a line that can't be sorted keeps its own though it is smallest.
    let mut many: Vec<ExpenseLayer> = (0..11)
        .map(|i| layer(&format!("E{i}"), LayerKind::Expense, &[(i * 10) as f64, ((11 - i) * 3) as f64]))
        .collect();
    many.push(layer("Unsorted", LayerKind::Unsorted, &[0.5, 0.5]));
    let drawn = grouped(&many);
    assert_eq!(drawn.series.len(), MOST_LAYERS, "at most eight: {drawn:?}");
    let (other_name, other) = drawn.series.last().ok_or("a last layer")?;
    assert_eq!(other_name, "Other expenses");
    assert!(drawn.series.iter().any(|(n, _)| n == "Unsorted"), "the unsorted line keeps its layer: {drawn:?}");
    assert!(!drawn.other.iter().any(|n| n == "Unsorted"));
    // "Other expenses" is the sum of what it holds, each smaller over the plan than every layer kept.
    let held: Vec<&ExpenseLayer> = many.iter().filter(|l| drawn.other.contains(&l.name)).collect();
    assert_eq!(held.len(), many.len() + 1 - MOST_LAYERS, "it holds the rest: {:?}", drawn.other);
    for (at, value) in other.iter().enumerate() {
        let sum: f64 = held.iter().filter_map(|l| l.values.get(at)).sum();
        assert!((value - sum).abs() < 1e-9, "year {at}: {value} is {sum}");
    }
    let kept: Vec<&ExpenseLayer> =
        many.iter().filter(|l| l.kind == LayerKind::Expense && !drawn.other.contains(&l.name)).collect();
    let largest_held = held.iter().map(|l| total(&l.values)).fold(f64::MIN, f64::max);
    assert!(kept.iter().all(|l| total(&l.values) >= largest_held), "the largest are kept: {drawn:?}");
    // Each year's bar is what it was.
    for at in 0..2 {
        let before: f64 = many.iter().filter_map(|l| l.values.get(at)).sum();
        let after: f64 = drawn.series.iter().filter_map(|(_, v)| v.get(at)).sum();
        assert!((before - after).abs() < 1e-9, "year {at}: {before} and {after}");
    }
    // An expense of the name "Other expenses" and the pile are told apart.
    many.insert(0, layer("Other expenses", LayerKind::Expense, &[1000.0, 1000.0]));
    let drawn = grouped(&many);
    let names: Vec<&str> = drawn.series.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"Other expenses (1)") && names.contains(&"Other expenses (2)"), "{names:?}");
    Ok(())
}

#[test]
fn group_spending_is_chosen_by_keyboard_said_and_changes_nothing_in_the_household() -> Got<()> {
    let (_dir, mut window, shell) = settled()?;
    let stored = |shell: &Rc<RefCell<Shell>>| {
        retirecraft_ops::call(shell.borrow().model.session(), households::GET_HOUSEHOLD, json!({ "household": UK }))
    };
    let before = stored(&shell)?;
    let generation = shell.borrow().model.generation();
    let (yearly, _, _) = by_year(&mut shell.borrow_mut().model)?;
    let first = yearly.by_expense.first().map(|l| l.name.clone()).ok_or("a layer")?;
    assert!(buttons(&window).iter().any(|b| b == "Essential"), "grouped by kind at first: {:?}", buttons(&window));
    let said = group(&mut window, 1);
    assert_eq!(said.iter().filter(|s| *s == "Spending grouped by expense").count(), 1, "said once: {said:?}");
    assert!(focused_name(&window).starts_with(GROUP), "the focus stays: {}", focused_name(&window));
    let now = buttons(&window);
    assert!(now.contains(&first) && !now.iter().any(|b| b == "Essential"), "a switch an item: {now:?}");
    assert!(picture(&window).contains(&format!("{first} from")), "the summary names its layers");
    let said = group(&mut window, -1);
    assert!(said.iter().any(|s| s == "Spending grouped as essential and discretionary"), "{said:?}");
    assert!(buttons(&window).iter().any(|b| b == "Essential"), "and back");
    {
        let model = &shell.borrow().model;
        assert_eq!(model.generation(), generation, "no edit was made");
        assert!(!model.unsaved(), "nothing to save");
    }
    assert_eq!(stored(&shell)?, before, "the household is as it was");
    Ok(())
}

/// How many tax years the chart's picture says it shows.
fn points(window: &Fixture) -> Option<usize> {
    let name = picture(window);
    let (_, rest) = name.split_once(": ")?;
    rest.split(' ').next()?.parse().ok()
}

#[test]
fn each_grouping_keeps_its_own_hidden_layers_and_the_years_shown_are_the_chart_s() -> Got<()> {
    let (_dir, mut window, shell) = settled()?;
    let (yearly, _, _) = by_year(&mut shell.borrow_mut().model)?;
    let first = yearly.by_expense.first().map(|l| l.name.clone()).ok_or("a layer")?;
    let reached = tab_to(&mut window, "Essential");
    assert_eq!(focused_name(&window), "Essential", "Tab reaches the switch: {reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(picture(&window).contains("Hidden: Essential"), "hidden: {}", picture(&window));
    // The years shown narrowed by kind are the years shown by expense.
    let whole = points(&window).ok_or(format!("a count of years: {}", picture(&window)))?;
    let reached = tab_to(&mut window, "Years shown");
    assert!(focused_name(&window).starts_with("Years shown"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let narrowed = points(&window).ok_or("a count of years")?;
    assert!(narrowed < whole, "a range narrows the chart: {narrowed} of {whole}");
    group(&mut window, 1);
    assert_eq!(points(&window), Some(narrowed), "the same years by expense: {}", picture(&window));
    assert!(!picture(&window).contains("Hidden:"), "by expense, nothing is hidden: {}", picture(&window));
    // A layer hidden by expense, then every one shown again there, leaves the other grouping's as it was.
    let reached = tab_to(&mut window, &first);
    assert_eq!(focused_name(&window), first, "Tab reaches the switch: {reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(picture(&window).contains(&format!("Hidden: {first}")), "hidden: {}", picture(&window));
    let reached = tab_to(&mut window, "Show all layers");
    assert_eq!(focused_name(&window), "Show all layers", "{reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    assert!(!picture(&window).contains("Hidden:"), "every layer shown: {}", picture(&window));
    // The whole plan chosen by expense is the chart's again by kind.
    let reached = tab_to(&mut window, "Years shown");
    assert!(focused_name(&window).starts_with("Years shown"), "{reached:?}");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowUp, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(points(&window), Some(whole), "the whole plan by expense: {}", picture(&window));
    group(&mut window, -1);
    assert!(picture(&window).contains("Hidden: Essential"), "kept for its grouping: {}", picture(&window));
    assert_eq!(points(&window), Some(whole), "and by kind: {}", picture(&window));
    Ok(())
}

#[test]
fn an_unsorted_line_is_a_layer_of_its_own_by_expense_and_its_warning_still_shows() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Sabbatical", 2_000.0);
    add_event(&mut shell, "sabbatical", "Sabbatical leave", json!([one_time_cost(3_000.0)]))?;
    let (yearly, _, _) = by_year(&mut shell)?;
    let said = yearly.unsorted_charted.first().ok_or(format!("said by expense: {yearly:?}"))?.clone();
    shell.apply(Intent::Show(View::Expenses));
    assert!(polled_until(&mut shell, charted), "the run lands");
    let (mut window, _shell) = window_over(shell, View::Expenses);
    group(&mut window, 1);
    let layer = "Sabbatical (not sorted by kind)";
    assert!(buttons(&window).iter().any(|b| b == layer), "its own layer: {:?}", buttons(&window));
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t.ends_with("warnings: see About this chart.")), "still counted: {texts:?}");
    let reached = tab_to(&mut window, "About this chart");
    assert!(focused_name(&window).starts_with("About this chart"), "Tab reaches the fold: {reached:?}");
    // A notice is named by its text.
    let named = |window: &Fixture| {
        let tree = window.tree();
        tree.keys().into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect::<Vec<String>>()
    };
    if !named(&window).contains(&said) {
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    let names = named(&window);
    assert!(names.contains(&said), "the fold says why, by expense: {names:?}");
    assert!(said.starts_with("Sabbatical:") && said.contains(layer), "naming its layer: {said}");
    Ok(())
}

#[test]
fn with_many_expenses_the_tile_is_in_view_at_1920_by_1080_in_both_groupings() -> Got<()> {
    let (_dir, mut shell) = quick_shell()?;
    let mut model = screen(&mut shell);
    for (n, name) in ["Holidays abroad", "Gardening", "Car running costs", "Gifts to family", "Club memberships"]
        .iter()
        .chain(&["Home insurance", "Charitable giving", "Hobbies and crafts", "Eating out"])
        .enumerate()
    {
        add_discretionary(&mut model, &mut shell, name, 500.0 * (n + 1) as f64);
    }
    shell.apply(Intent::Show(View::Expenses));
    assert!(polled_until(&mut shell, charted), "the run lands");
    shell.take_toasts();
    let (mut window, _shell) = window_over(shell, View::Expenses);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    for steps in [0, 1] {
        if steps == 1 {
            group(&mut window, 1);
            let names = buttons(&window);
            assert!(names.iter().any(|b| b == "Other expenses"), "the smallest piled: {names:?}");
            // The fold names what the pile holds.
            let reached = tab_to(&mut window, "About this chart");
            assert!(focused_name(&window).starts_with("About this chart"), "{reached:?}");
            window.key(Key::Enter, Modifiers::NONE).idle(4);
            let texts = shown(&window);
            let named = |t: &String| t.starts_with("Other expenses piles the smallest") && t.contains("Gardening");
            assert!(texts.iter().any(named), "{texts:?}");
            window.key(Key::Enter, Modifiers::NONE).idle(4);
        }
        let (_, tiles) = hub(&window)?;
        let tree = window.tree();
        let region = tree
            .with_role(Role::Node(AccessRole::Group))
            .into_iter()
            .find(|k| tree.name_of(*k) == Some("Expenses"))
            .and_then(|k| tree.bounds_of(k))
            .ok_or("the screen's region")?;
        let (_, tile) = tiles.iter().find(|(n, _)| n == TILE).ok_or("the tile")?;
        assert!(tile.bottom() <= region.bottom(), "in view grouped {steps}: {tile:?} {region:?}");
    }
    Ok(())
}

/// Adds the discretionary expense `id`, named `name`, of `amount` a year, from the start of the tax year `from` (the
/// plan's start when `None`) to the plan's end.
fn add_expense(shell: &mut ShellModel, (id, name): (&str, &str), amount: f64, from: Option<i32>) -> Got<()> {
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let start = match from {
        Some(year) => json!({ "Date": { "year": year, "month": 4 } }),
        None => json!("PlanStart"),
    };
    let stream = json!({
        "id": id, "name": name, "owner": null, "direction": "Expense", "annual_amount": amount,
        "start": start, "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
        "survivor_percentage": null, "kind": "General", "character": "Earnings", "class": "Discretionary",
    });
    shell.command(
        retirecraft_ops::scenarios::ADD_STREAM,
        json!({ "household": UK, "scenario": scenario, "stream": stream }),
    )?;
    Ok(())
}

#[test]
fn the_layers_are_piled_expenses_in_the_plan_s_order_then_events_debts_and_one_time_costs() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    // "Later" is the plan's second expense but first spends some years in, after "Now" and the event have.
    let later = years_on(&mut shell, 5)?.year;
    add_expense(&mut shell, ("later", "Later"), 1_000.0, Some(later))?;
    add_expense(&mut shell, ("now", "Now"), 1_000.0, None)?;
    let effects = json!([one_time_cost(2_000.0), spending_flow(1_000.0, "Discretionary")]);
    add_event(&mut shell, "trip", "Trip", effects)?;
    let ends = years_on(&mut shell, 10)?;
    loan(&mut shell, "car", "Car loan", ends)?;
    let (yearly, _, model) = by_year(&mut shell)?;
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    let expenses: Vec<String> = model.expenses().iter().map(|s| s.name.clone()).collect();
    let charted: Vec<&str> =
        yearly.by_expense.iter().filter(|l| l.kind == LayerKind::Expense).map(|l| l.name.as_str()).collect();
    assert_eq!(charted, expenses, "the expenses in the plan's order: {names:?}");
    let kinds: Vec<LayerKind> = yearly.by_expense.iter().map(|l| l.kind).collect();
    assert!(kinds.windows(2).all(|k| k[0] <= k[1]), "expenses, events, debts, then one-time costs: {names:?}");
    for kind in [LayerKind::Event, LayerKind::Debt, LayerKind::Cost] {
        assert!(kinds.contains(&kind), "a layer of {kind:?}: {names:?}");
    }
    Ok(())
}

#[test]
fn an_expense_and_an_event_of_one_name_are_told_apart_by_kind() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Holiday", 2_000.0);
    add_event(&mut shell, "holiday-event", "Holiday", json!([spending_flow(1_000.0, "Essential")]))?;
    let (yearly, _, _) = by_year(&mut shell)?;
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Holiday"), "the expense keeps the hub's name: {names:?}");
    assert!(names.contains(&"Holiday (event's spending)"), "the event says its kind: {names:?}");
    // An expense whose own name is the event's told apart: no two layers, and so no two switches, share a name.
    add_discretionary(&mut model, &mut shell, "Holiday (event's spending)", 500.0);
    let (yearly, _, _) = by_year(&mut shell)?;
    let mut names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Holiday"), "the expense still keeps its name: {names:?}");
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "each name once: {names:?}");
    Ok(())
}

#[test]
fn an_event_s_layer_is_named_as_the_events_task_names_it_among_all_the_plan_s_events() -> Got<()> {
    // Two events named "Trip": the first spends only once, the second has a flow. The Events task calls the second
    // "Trip (2)", and so does its layer, though it is the only event's spending drawn.
    let (_dir, mut shell) = uk_shell()?;
    add_event(&mut shell, "trip-a", "Trip", json!([one_time_cost(500.0)]))?;
    add_event(&mut shell, "trip-b", "Trip", json!([spending_flow(1_000.0, "Discretionary")]))?;
    let (yearly, _, _) = by_year(&mut shell)?;
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Trip (2)"), "the second event's spending: {names:?}");
    assert!(names.contains(&"Trip (1) (one-time costs)"), "the first event's cost: {names:?}");
    Ok(())
}

#[test]
fn two_debts_of_one_name_are_told_apart_in_both_groupings() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let ends = years_on(&mut shell, 10)?;
    loan(&mut shell, "car-a", "Car loan", ends)?;
    loan(&mut shell, "car-b", "Car loan", ends)?;
    let (yearly, _, _) = by_year(&mut shell)?;
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    for name in ["Car loan (1) (debt payments)", "Car loan (2) (debt payments)"] {
        assert!(names.contains(&name), "by expense: {names:?}");
        assert!(yearly.left_out.iter().any(|n| n == name), "named off the other: {:?}", yearly.left_out);
    }
    Ok(())
}

#[test]
fn an_unsorted_layer_is_named_by_its_expense_told_apart() -> Got<()> {
    // Two expenses named "Sabbatical": the first has the id `sabbatical`, which the event's one-time cost has too.
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    add_discretionary(&mut model, &mut shell, "Sabbatical", 2_000.0);
    add_discretionary(&mut model, &mut shell, "Sabbatical", 1_000.0);
    add_event(&mut shell, "sabbatical", "Sabbatical leave", json!([one_time_cost(3_000.0)]))?;
    let (yearly, _, model) = by_year(&mut shell)?;
    let ids: Vec<&str> = model.expenses().iter().map(|s| s.id.as_str()).collect();
    assert!(ids.iter().position(|id| *id == "sabbatical") < ids.iter().rposition(|id| id.starts_with("sabbatical")));
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(names.contains(&"Sabbatical (1) (not sorted by kind)"), "{names:?}");
    assert!(names.contains(&"Sabbatical (2)"), "{names:?}");
    Ok(())
}

#[test]
fn a_line_of_nothing_in_every_year_is_no_layer() -> Got<()> {
    // A one-time cost of a tenth of a penny: the projection lists its line, at nothing once rounded.
    let (_dir, mut shell) = uk_shell()?;
    add_event(&mut shell, "token", "Token", json!([one_time_cost(0.001)]))?;
    let (yearly, years, _) = by_year(&mut shell)?;
    assert!(years.iter().any(|y| y.spending.by_stream.iter().any(|l| l.id == "token")), "the line is listed");
    let names: Vec<&str> = yearly.by_expense.iter().map(|l| l.name.as_str()).collect();
    assert!(!yearly.by_expense.iter().any(|l| l.lines.iter().any(|id| id == "token")), "no layer: {names:?}");
    Ok(())
}

#[test]
fn choosing_the_grouping_already_chosen_says_nothing() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    model.take_said();
    model.apply(&mut shell, SpendingIntent::GroupSpending(Grouping::Kind));
    assert_eq!(model.take_said(), Vec::<String>::new(), "nothing changed, nothing said");
    model.apply(&mut shell, SpendingIntent::GroupSpending(Grouping::Expense));
    assert_eq!(model.take_said(), ["Spending grouped by expense"]);
    model.apply(&mut shell, SpendingIntent::GroupSpending(Grouping::Expense));
    assert_eq!(model.take_said(), Vec::<String>::new(), "chosen again, nothing said");
    Ok(())
}

#[test]
fn the_layers_piled_are_the_smallest_over_the_whole_plan_not_its_first_year() -> Got<()> {
    // Nine layers: "Late" spends least in the first year but most over the plan.
    let mut many: Vec<ExpenseLayer> =
        (0..8).map(|i| layer(&format!("E{i}"), LayerKind::Expense, &[10.0 + i as f64, 10.0])).collect();
    many.push(layer("Late", LayerKind::Expense, &[0.0, 100.0]));
    let drawn = grouped(&many);
    assert!(drawn.series.iter().any(|(n, _)| n == "Late"), "kept for its total: {drawn:?}");
    assert_eq!(drawn.other, ["E1", "E0"], "the two smallest over the plan: {drawn:?}");
    Ok(())
}

#[test]
fn of_two_layers_the_same_the_one_piled_first_is_kept() -> Got<()> {
    // Nine layers, room for seven: the seventh and eighth largest are the same, and the earlier is kept.
    let piled = [
        ("A", 9.0),
        ("B", 8.0),
        ("C", 7.0),
        ("D", 6.0),
        ("E", 5.0),
        ("F", 4.0),
        ("Tied first", 3.0),
        ("Tied second", 3.0),
        ("G", 1.0),
    ];
    let many: Vec<ExpenseLayer> =
        piled.iter().map(|(name, total)| layer(name, LayerKind::Expense, &[*total])).collect();
    let drawn = grouped(&many);
    assert!(drawn.series.iter().any(|(n, _)| n == "Tied first"), "{drawn:?}");
    assert!(drawn.other.iter().any(|n| n == "Tied second"), "{drawn:?}");
    Ok(())
}

#[test]
fn unsorted_layers_count_within_the_eight_and_past_eight_of_them_the_chart_says_it_draws_more() -> Got<()> {
    let unsorted = |n: usize| (0..n).map(|i| layer(&format!("U{i}"), LayerKind::Unsorted, &[1.0])).collect::<Vec<_>>();
    let sorted = |n: usize| (0..n).map(|i| layer(&format!("E{i}"), LayerKind::Expense, &[10.0])).collect::<Vec<_>>();
    // Seven that can't be sorted and three expenses: the seven and one pile of the three.
    let drawn = grouped(&[unsorted(7), sorted(3)].concat());
    assert_eq!(drawn.series.len(), MOST_LAYERS, "{drawn:?}");
    assert!(!drawn.over(), "the eight hold");
    // Nine that can't be sorted: each keeps its layer, every expense is piled, and the chart says it draws more.
    let drawn = grouped(&[unsorted(9), sorted(2)].concat());
    assert_eq!(drawn.other.len(), 2, "{drawn:?}");
    assert!(drawn.over() && drawn.series.len() > MOST_LAYERS, "{drawn:?}");
    Ok(())
}

/// The note under the chart says how layers that share a colour are told apart as "Patterns on charts" has it (#556):
/// by a fill pattern each with it on; with it off, a layer whose colour repeats an earlier one's is hatched (#201).
/// Within the eight, no layer shares a colour, and the note is the same either way.
#[test]
fn the_note_on_more_than_eight_layers_follows_the_patterns_setting() {
    let unsorted = |n: usize| (0..n).map(|i| layer(&format!("U{i}"), LayerKind::Unsorted, &[1.0])).collect::<Vec<_>>();
    let sorted = |n: usize| (0..n).map(|i| layer(&format!("E{i}"), LayerKind::Expense, &[10.0])).collect::<Vec<_>>();
    let over = grouped(&[unsorted(9), sorted(2)].concat());
    let (on, off) = (piled_note(&over, true).unwrap_or_default(), piled_note(&over, false).unwrap_or_default());
    assert!(on.contains("a colour and a fill pattern") && !on.contains("hatched"), "on: {on}");
    assert!(off.contains("repeats an earlier layer's is hatched") && !off.contains("fill pattern"), "off: {off}");
    let within = grouped(&sorted(MOST_LAYERS + 2));
    assert!(!within.over(), "{within:?}");
    assert_eq!(piled_note(&within, true), piled_note(&within, false), "within the eight, the setting says nothing");
    assert!(piled_note(&grouped(&sorted(2)), false).is_none(), "and nothing is piled with fewer");
}
