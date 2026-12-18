//! The Income hub's second view of its output, "Income by year" (#539, epic #533 I1, R8): each source's income in each
//! tax year piled a bar a tax year, with the year's spending and tax as a line over the bars, read from the shell's
//! Cash flow run; and the choice between it and the timeline.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to, uk_shell, window_over};
use crate::empty::empty_household;
use crate::hub::{hub_parts_of, tiles_at_least_the_grid_s_width};
use crate::income::{ANNUITY_TILE, TILE};
use crate::spending::{charted, polled_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{households, scenarios};
use retirecraft_ui::screens::cash_flow::Landed;
use retirecraft_ui::screens::income::IncomeModel;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The start of the chart's title, which names it before the plan.
const CHART: &str = "Income by tax year in";
/// The start of the timeline's title.
const TIMELINE: &str = "When each starts and stops";
/// The name of the choice of view.
const VIEW: &str = "View";
/// The name of the line over the bars.
const LINE: &str = "Spending and tax";

/// The Income screen's view model over the shell, and the shell's Cash flow run, landed.
fn landed(shell: &mut ShellModel) -> Got<(IncomeModel, Landed)> {
    let mut model = IncomeModel::default();
    model.refresh(shell);
    let run = shell.cash_flow().ok_or("a household and a scenario are open")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the run lands: {failure:?}").into());
    }
    let landed = run.landed().ok_or("a result")?.clone();
    Ok((model, landed))
}

/// Whether `a` and `b` agree once each of `n` amounts behind them has been rounded to the penny.
fn agree(a: f64, b: f64, n: usize) -> bool {
    (a - b).abs() <= 0.005 * n as f64 + 1e-9
}

/// Income over the UK sample, the Cash flow run landed before it is drawn and its toasts taken unshown.
fn settled() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    model.apply(Intent::Show(View::Income));
    assert!(polled_until(&mut model, charted), "the run lands");
    model.take_toasts();
    let (window, shell) = window_over(model, View::Income);
    Ok((dir, window, shell))
}

/// Chooses a view by keyboard: Tab to the choice, open it, move with `arrow` to the other view and press Enter. What
/// was said over the next frames.
fn choose(window: &mut Fixture, arrow: Key) -> Vec<String> {
    let reached = tab_to(window, VIEW);
    assert!(focused_name(window).starts_with(VIEW), "Tab reaches the choice: {reached:?}");
    said_after(window, 4, |w| {
        w.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(arrow, Modifiers::NONE).idle(2);
        w.key(Key::Enter, Modifiers::NONE).idle(4);
    })
}

/// Shows the income by year, by keyboard.
fn by_year(window: &mut Fixture) -> Vec<String> {
    choose(window, Key::ArrowDown)
}

fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// The name of the chart's picture: its summary in words.
fn picture(window: &Fixture) -> String {
    names_of(window, AccessRole::Image).into_iter().find(|n| n.starts_with(CHART)).unwrap_or_default()
}

#[test]
fn each_year_s_bars_add_up_to_the_run_s_income_and_the_line_is_its_spending_and_tax() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, landed) = landed(&mut shell)?;
    let yearly = model.income_by_year(&landed);
    assert!(yearly.series.len() > 1, "the sample has several sources: {yearly:?}");
    assert_eq!(yearly.labels.len(), landed.years.len(), "a bar a tax year");
    for (at, year) in landed.years.iter().enumerate() {
        let bars: f64 = yearly.series.iter().filter_map(|(_, v)| v.get(at)).sum();
        let lines = year.income.by_stream.len();
        assert!(agree(bars, year.income.total, lines), "tax year {at}: {bars} and {}", year.income.total);
        let line = yearly.outgoings.get(at).copied().unwrap_or(f64::NAN);
        assert!(agree(line, year.spending.total + year.tax.total, 0), "tax year {at}: the line is spending and tax");
    }
    // Some years pay more than is spent and some less, or the line would show no gap and no surplus.
    assert!(yearly.totals.iter().any(|t| *t > 0.0), "income is paid: {:?}", yearly.totals);
    Ok(())
}

#[test]
fn each_layer_is_named_as_the_income_hub_names_it_and_alike_names_are_told_apart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
    let stream = |id: &str, survivor: Option<f64>| {
        json!({
            "id": id, "name": "Rent", "owner": "ellis", "direction": "Income", "annual_amount": 3000.0,
            "start": "PlanStart", "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
            "survivor_percentage": survivor, "kind": "General", "character": "Earnings", "class": "Essential",
        })
    };
    for (id, survivor) in [("rent-a", None), ("rent-b", Some(0.5))] {
        let args = json!({ "household": UK, "scenario": scenario, "stream": stream(id, survivor) });
        shell.command(scenarios::ADD_STREAM, args)?;
    }
    let (model, landed) = landed(&mut shell)?;
    let yearly = model.income_by_year(&landed);
    let names: Vec<&str> = yearly.series.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"Rent (1)") && names.contains(&"Rent (2)"), "told apart: {names:?}");
    assert!(names.iter().any(|n| n.starts_with("Rent") && n.contains("survivor's share")), "{names:?}");
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "each layer has a name of its own: {names:?}");
    // Each of the plan's incomes and entitlements that pays is named as the hub names it, not by an id.
    for name in
        model.streams().iter().map(|s| s.name.as_str()).chain(model.entitlements().iter().map(|e| e.name.as_str()))
    {
        if name == "Rent" {
            continue;
        }
        let paid = landed.years.iter().flat_map(|y| &y.income.by_stream).any(|l| l.name == name && l.amount != 0.0);
        assert!(!paid || names.contains(&name), "{name} is a layer: {names:?}");
    }
    Ok(())
}

#[test]
fn the_view_is_chosen_by_keyboard_said_and_changes_nothing_in_the_household() -> Got<()> {
    let (_dir, mut window, shell) = settled()?;
    let stored = |shell: &Rc<RefCell<Shell>>| {
        let args = json!({ "household": UK });
        retirecraft_ops::call(shell.borrow().model.session(), households::GET_HOUSEHOLD, args)
    };
    let before = stored(&shell)?;
    let generation = shell.borrow().model.generation();
    assert!(hub_parts_of(&window, TIMELINE, &[TILE, ANNUITY_TILE]).is_ok(), "the timeline is the first view");
    let said = by_year(&mut window);
    assert_eq!(said.iter().filter(|s| *s == "Showing income by year").count(), 1, "said once: {said:?}");
    assert!(focused_name(&window).starts_with(VIEW), "the choice keeps the focus: {}", focused_name(&window));
    assert!(hub_parts_of(&window, CHART, &[TILE, ANNUITY_TILE]).is_ok(), "the income by year, then the tiles");
    assert!(hub_parts_of(&window, TIMELINE, &[]).is_err(), "in the timeline's place");
    let chart = picture(&window);
    assert!(chart.contains("in today's money") || chart.contains("in the money of each year"), "{chart}");
    assert!(chart.contains(&format!("{LINE} from")), "the line is summed up: {chart}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let said = choose(&mut window, Key::ArrowUp);
    assert_eq!(said.iter().filter(|s| *s == "Showing when each starts and stops").count(), 1, "said once: {said:?}");
    assert!(focused_name(&window).starts_with(VIEW), "the choice keeps the focus: {}", focused_name(&window));
    assert!(hub_parts_of(&window, TIMELINE, &[TILE, ANNUITY_TILE]).is_ok(), "the timeline again");
    let model = &shell.borrow().model;
    assert_eq!(model.generation(), generation, "no edit was made");
    assert!(!model.unsaved(), "nothing to save");
    assert_eq!(stored(&shell)?, before, "the household is as it was");
    Ok(())
}

#[test]
fn hiding_a_source_leaves_it_out_of_the_picture_the_table_and_the_summary() -> Got<()> {
    let (_dir, mut window, shell) = settled()?;
    by_year(&mut window);
    let (model, landed) = landed(&mut shell.borrow_mut().model)?;
    let yearly = model.income_by_year(&landed);
    let (name, _) = yearly.series.iter().find(|(_, v)| v.iter().any(|x| *x != 0.0)).ok_or("a source that pays")?;
    let reached = tab_to(&mut window, "Show as table");
    assert!(focused_name(&window).starts_with("Show as table"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let headers = |window: &Fixture| names_of(window, AccessRole::ColumnHeader);
    assert!(picture(&window).contains(&format!("{name} from")), "{}", picture(&window));
    assert!(headers(&window).contains(name), "{:?}", headers(&window));
    let mut reached = Vec::new();
    while focused_name(&window) != *name && reached.len() < 200 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        reached.push(focused_name(&window));
    }
    assert_eq!(focused_name(&window), *name, "Tab reaches its switch: {reached:?}");
    let said = said_after(&mut window, 4, |w| {
        w.key(Key::Space, Modifiers::NONE).idle(4);
    });
    assert!(said.iter().any(|s| *s == format!("{name} hidden")), "{said:?}");
    let after = picture(&window);
    assert!(!after.contains(&format!("{name} from")) && after.contains(&format!("Hidden: {name}")), "{after}");
    assert!(!headers(&window).contains(name), "{:?}", headers(&window));
    assert!(headers(&window).iter().any(|h| h == LINE), "the line stays: {:?}", headers(&window));
    Ok(())
}

/// The screen's region and the tiles, at 1920×1080: each tile in view inside the region.
fn tiles_in_view(window: &mut Fixture, output: &str) -> Got<()> {
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (_, tiles) = hub_parts_of(window, output, &[TILE, ANNUITY_TILE])?;
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Income"))
        .and_then(|k| tree.bounds_of(k))
        .ok_or("the screen's region")?;
    // In view means inside the screen's own region, above the status bar, not merely inside the window.
    assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
    assert_eq!(tiles.len(), 2, "{output}: both tiles: {tiles:?}");
    for (title, tile) in &tiles {
        assert!(tile.bottom() <= region.bottom(), "{output}: {title} is in view: {tile:?} {region:?}");
    }
    tiles_at_least_the_grid_s_width(window, &tiles);
    Ok(())
}

#[test]
fn the_tiles_are_in_view_at_1920_by_1080_in_both_views() -> Got<()> {
    let (_dir, mut window, _shell) = settled()?;
    tiles_in_view(&mut window, TIMELINE)?;
    by_year(&mut window);
    tiles_in_view(&mut window, CHART)
}

#[test]
fn while_the_run_goes_the_income_by_year_says_how_far_and_a_cancelled_one_says_so_with_run_again() -> Got<()> {
    let (_dir, model) = uk_shell()?;
    let (mut window, shell) = window_over(model, View::Income);
    by_year(&mut window);
    let progress = names_of(&window, AccessRole::ProgressIndicator);
    assert!(progress.iter().any(|n| n.starts_with("Income chart progress")), "its progress: {progress:?}");
    shell.borrow_mut().model.apply(Intent::CancelRun);
    let stopped = |window: &mut Fixture, shell: &Rc<RefCell<Shell>>, done: &dyn Fn(&mut ShellModel) -> bool| {
        for _ in 0..6000 {
            window.idle(1);
            if done(&mut shell.borrow_mut().model) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    };
    assert!(stopped(&mut window, &shell, &|m| m.cash_flow().is_some_and(|r| !r.running())), "it stops");
    let cancelled = shell.borrow_mut().model.cash_flow().is_some_and(|r| r.cancelled() && r.landed().is_none());
    assert!(cancelled, "the first run was cancelled before it landed");
    window.idle(2);
    let texts = || window.texts().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    let notice = "The run was cancelled, so there is no income to chart.";
    assert!(texts().iter().any(|t| t == notice), "the panel says so: {:?}", texts());
    let reached = tab_to(&mut window, "Run again");
    assert!(focused_name(&window).starts_with("Run again"), "Tab reaches Run again: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    assert!(stopped(&mut window, &shell, &charted), "Run again starts a run that lands");
    window.idle(2);
    assert!(!picture(&window).is_empty(), "and the chart shows");
    Ok(())
}

#[test]
fn a_plan_with_no_income_offers_no_choice_of_view() -> Got<()> {
    let (_dir, model) = empty_household()?;
    let (window, _shell) = window_over(model, View::Income);
    let combos = names_of(&window, AccessRole::ComboBox);
    assert!(!combos.iter().any(|n| n.starts_with(VIEW)), "no choice: {combos:?}");
    let (_dir, window, _shell) = settled()?;
    let combos = names_of(&window, AccessRole::ComboBox);
    assert!(combos.iter().any(|n| n.starts_with(VIEW)), "with income, the choice: {combos:?}");
    Ok(())
}
