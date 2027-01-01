//! The Cash flow screen and the Tax year inspector on the England sample: their view models run headless (docs/07
//! §11.7 C11), the typed `explain_year` result (C2), the run in the shell (C3, C4, C8), and what a keyboard and a screen
//! reader reach in them (C9, rule 21).

use crate::RegionGuard;
use crate::accounts::{Got, UK, focused_name, said_after, sample_shell, tab_to, uk_shell, window, window_over};
use crate::scenarios::{add_backwards_conversion, rename};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_money::Style;
use retirecraft_ops::analysis::EXPLAIN_YEAR;
use retirecraft_ops::project::{self, Output};
use retirecraft_ops::{households, sample, scenarios};
use retirecraft_ui::format::money;
use retirecraft_ui::screens::cash_flow::{
    CashFlowRun, ExplainOut, Flow, FlowSeries, InspectorModel, LineRow, MOST_INCOME_LAYERS, MarginRow,
    key_figure_tiles, pile_income,
};
use retirecraft_ui::screens::cash_flow_view::inspector_tiles;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The shell's Cash flow run, finished.
fn run_of(model: &mut ShellModel) -> Got<&mut CashFlowRun> {
    let run = model.cash_flow().ok_or("a household and a scenario are open")?;
    run.wait();
    if let Some(failure) = run.failure() {
        return Err(format!("the run lands: {failure:?}").into());
    }
    Ok(run)
}

/// The single path of the current scenario, as `project` gives it.
fn projected(model: &ShellModel) -> Got<Output> {
    let scenario = model.scenario().ok_or("a scenario")?;
    let args = json!({ "household": UK, "scenario": scenario, "method": "deterministic" });
    Ok(read(retirecraft_ops::call(model.session(), project::NAME, args)?)?)
}

/// Whether `a` and `b` agree once each of `n` amounts behind them has been rounded to the penny.
fn agree(a: f64, b: f64, n: usize) -> bool {
    (a - b).abs() <= 0.005 * (n as f64 + 1.0) + 1e-9
}

#[test]
fn explain_year_reads_as_its_typed_result() -> Got<()> {
    let (_dir, model) = uk_shell()?;
    let scenario = model.scenario().ok_or("a scenario")?.to_owned();
    let first = projected(&model)?.periods.first().map(|p| p.tax_year).ok_or("a tax year")?;
    let args = json!({ "household": UK, "scenario": scenario, "tax_year": first });
    let explained: ExplainOut = read(retirecraft_ops::call(model.session(), EXPLAIN_YEAR, args)?)?;
    assert_eq!(explained.tax_year.tax_year, first);
    assert!(!explained.tax.margins.is_empty(), "each person of the couple has a margin");
    Ok(())
}

/// The inspector's model of a year whose tax is `tax`, with a line charging each of `amounts`.
fn inspected(tax: f64, amounts: &[f64]) -> InspectorModel {
    let line = |amount: &f64| LineRow {
        label: String::new(),
        person: String::new(),
        household: true,
        base: 1000.0,
        amount: *amount,
    };
    InspectorModel {
        index: 0,
        label: String::new(),
        ages: String::new(),
        currency: String::new(),
        real: true,
        what_if: None,
        income: Vec::new(),
        income_total: 0.0,
        withdrawals: Vec::new(),
        withdrawals_total: 0.0,
        lines: amounts.iter().map(line).collect(),
        tax,
        on_withdrawals: 0.0,
        penalties: 0.0,
        margins: Vec::new(),
    }
}

#[test]
fn the_inspector_says_the_lines_add_up_only_when_they_do_to_within_their_rounding() {
    // Three lines, one of them a reduction, each rounded on its own.
    let lines = [5000.004, -1000.003, 300.004];
    let sum: f64 = lines.iter().sum();
    assert!(inspected(sum, &lines).lines_add_up());
    assert!(inspected(sum + 0.012, &lines).lines_add_up(), "within half a penny a line");
    assert!(inspected(100.4999, &[100.5001]).lines_add_up(), "a whole pound apart as shown, not in fact");
    assert!(!inspected(sum - 0.02, &lines).lines_add_up(), "more than the lines' rounding apart");
    assert!(!inspected(sum + 1.0, &lines).lines_add_up());
    assert!(!inspected(sum, &[5000.004, 300.004]).lines_add_up(), "a dropped reduction shows");
}

#[test]
fn a_cancelled_first_run_says_so_and_run_again_brings_the_cash_flow() -> Got<()> {
    let (_dir, mut window, shell) = window(View::CashFlow)?;
    window.idle(1);
    shell.borrow_mut().model.apply(Intent::CancelRun);
    let settled = |shell: &Rc<RefCell<Shell>>| shell.borrow_mut().model.cash_flow().is_some_and(|r| !r.running());
    for _ in 0..6000 {
        window.idle(1);
        if settled(&shell) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let cancelled = shell.borrow_mut().model.cash_flow().is_some_and(|r| r.cancelled() && r.landed().is_none());
    assert!(cancelled, "the first run was cancelled before it landed");
    window.idle(2);
    let notice = "The run was cancelled, so there is no cash flow to show.";
    assert!(window.texts().iter().any(|t| t.text == notice), "the screen says so");
    let reached = tab_to(&mut window, "Run again");
    assert!(focused_name(&window).starts_with("Run again"), "Tab reaches Run again: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    for _ in 0..6000 {
        window.idle(1);
        if shell.borrow_mut().model.cash_flow().is_some_and(|r| r.landed().is_some() && !r.running()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let landed = shell.borrow_mut().model.cash_flow().is_some_and(|r| r.landed().is_some() && !r.cancelled());
    assert!(landed, "Run again starts a run that lands");
    window.idle(2);
    assert!(!window.texts().iter().any(|t| t.text == notice), "the notice goes once the run lands");
    Ok(())
}

#[test]
fn each_bar_stacks_the_year_s_income_above_zero_and_its_spending_and_tax_below() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    let output = projected(&model)?;
    let flow = run_of(&mut model)?.model().ok_or("a result")?;
    assert!(flow.series.iter().filter(|s| s.flow == Flow::Income).count() > 1, "income shows stream by stream");
    let of = |flow_kind: Flow, index: usize| {
        flow.series.iter().find(|s| s.flow == flow_kind).and_then(|s| s.values.get(index).copied())
    };
    for (index, period) in output.periods.iter().enumerate() {
        let streams = flow.series.len();
        assert!(agree(flow.stacked_income(index), period.income, streams), "{}: income", period.label);
        assert!(of(Flow::Spending, index).is_some_and(|v| v <= 0.0 && agree(-v, period.expenses, 1)));
        assert!(of(Flow::Tax, index).is_some_and(|v| v <= 0.0 && agree(-v, period.taxes, 1)));
        assert!(of(Flow::Withdrawals, index).is_some_and(|v| v >= 0.0), "withdrawals are money in");
    }
    Ok(())
}

/// Holds, in the what-if mode, an edit that makes the current scenario's living costs half as much again.
fn raise_living_costs(model: &mut ShellModel) -> Got<()> {
    let scenario = model.scenario().ok_or("a scenario")?.to_owned();
    let got = retirecraft_ops::call(model.session(), households::GET_HOUSEHOLD, json!({ "household": UK }))?;
    let scenarios = got.pointer("/household/scenarios").and_then(Value::as_array).ok_or("scenarios")?;
    let streams = scenarios
        .iter()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(scenario.as_str()))
        .and_then(|s| s.get("streams"))
        .and_then(Value::as_array)
        .ok_or("streams")?;
    let mut living = streams
        .iter()
        .find(|s| s.get("direction").and_then(Value::as_str) == Some("Expense"))
        .cloned()
        .ok_or("an expense")?;
    let amount = living.get("annual_amount").and_then(Value::as_f64).ok_or("its amount")?;
    if let Some(fields) = living.as_object_mut() {
        fields.insert("annual_amount".to_owned(), json!(amount * 1.5));
    }
    model.apply(Intent::SetWhatIf(true));
    let args = json!({ "household": UK, "scenario": scenario, "stream": living });
    model.command(scenarios::UPDATE_STREAM, args)?;
    Ok(())
}

#[test]
fn in_the_what_if_mode_the_cash_flow_shows_the_held_edit_and_says_so() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    let saved = run_of(&mut model)?.model().ok_or("a result")?;
    raise_living_costs(&mut model)?;
    let shown = run_of(&mut model)?.model().ok_or("a what-if result")?;
    assert!(shown.what_if.as_ref().is_some_and(|r| r.applied == 1 && r.refused.is_none()), "it says it is a what-if");
    let spending = |m: &retirecraft_ui::screens::cash_flow::CashFlowModel| m.years.first().map(|y| y.spending);
    assert!(spending(&shown) > spending(&saved), "the held edit raises the first year's spending");
    assert!(!model.unsaved(), "nothing reached the household");
    let inspector = model.cash_flow().and_then(|r| r.inspector()).ok_or("the inspector")?;
    assert!(inspector.what_if.is_some(), "the inspector shows the same copy, and says so");
    model.apply(Intent::DiscardWhatIf);
    let back = run_of(&mut model)?.model().ok_or("a result")?;
    assert_eq!(spending(&back), spending(&saved), "discarding shows the household as saved again");
    assert!(back.what_if.is_none());
    Ok(())
}

/// The "N new warnings" toasts of the Cash flow run, made again after a poll as the window makes it.
fn cash_flow_toasts(model: &mut ShellModel) -> Got<Vec<String>> {
    model.poll();
    model.take_toasts();
    run_of(model)?;
    model.poll();
    Ok(model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Warnings).map(|t| t.text).collect())
}

#[test]
fn an_edit_that_changes_no_warning_does_not_say_the_cash_flows_again() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    add_backwards_conversion(&mut model);
    assert!(!cash_flow_toasts(&mut model)?.is_empty(), "the first run's warnings are new");
    for name in ["Retire later", "Retire later still"] {
        rename(&mut model, name)?;
        let toasts = cash_flow_toasts(&mut model)?;
        assert!(toasts.is_empty(), "after renaming to {name}, nothing is toasted: {toasts:?}");
    }
    Ok(())
}

#[test]
fn a_run_that_finishes_behind_another_view_is_taken_and_announced() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    model.apply(Intent::Show(View::CashFlow));
    let _ = model.cash_flow();
    model.apply(Intent::Show(View::Accounts));
    let mut said = Vec::new();
    for _ in 0..6000 {
        model.poll();
        said.extend(model.take_announcements());
        if model.cash_flow().is_some_and(|r| !r.running()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(said.iter().any(|s| s.starts_with("Cash flow updated")), "{said:?}");
    assert!(model.warning_count().is_some(), "its warnings are stored, on whatever view");
    assert_eq!(model.status().progress, None, "the finished run no longer shows as going");
    Ok(())
}

// The view: names, roles and the keyboard (C9).

/// The shell on `view` over the England sample, drawn until the Cash flow run has landed.
pub fn landed(view: View) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, window, shell) = window(view)?;
    landing(dir, window, shell)
}

/// The shell on `view` over the built-in sample `id`, drawn until the Cash flow run has landed.
fn landed_on(id: &str, view: View) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, model) = sample_shell(id)?;
    let (window, shell) = window_over(model, view);
    landing(dir, window, shell)
}

fn landing(
    dir: tempfile::TempDir,
    mut window: Fixture,
    shell: Rc<RefCell<Shell>>,
) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    for _ in 0..6000 {
        window.idle(1);
        if shell.borrow_mut().model.cash_flow().is_some_and(|r| r.landed().is_some() && !r.running()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    window.idle(3);
    Ok((dir, window, shell))
}

/// The names of the nodes of `role`.
fn names(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

/// The names that more than one control of `roles` carries.
fn duplicates(window: &Fixture, roles: &[AccessRole]) -> Vec<String> {
    let mut all: Vec<String> = roles.iter().flat_map(|role| names(window, *role)).collect();
    all.sort();
    let mut twice: Vec<String> =
        all.iter().zip(all.iter().skip(1)).filter(|(a, b)| a == b).map(|(a, _)| a.clone()).collect();
    twice.dedup();
    twice
}

const CONTROLS: [AccessRole; 4] = [AccessRole::Button, AccessRole::Slider, AccessRole::ComboBox, AccessRole::Table];

/// The names of the controls, pictures and texts that reach past the right edge of the 1280-wide window: none, when the
/// view fits without a horizontal scroll (C7).
fn past_the_edge(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let roles = CONTROLS.iter().chain(&[AccessRole::Image, AccessRole::Label, AccessRole::Cell]);
    let nodes: Vec<_> = roles.flat_map(|role| tree.with_role(Role::Node(*role))).collect();
    let wide = nodes.iter().filter_map(|key| tree.bounds_of(*key)).any(|rect| rect.right() > 640.0);
    assert!(wide, "the nodes have bounds, so the check is of something");
    nodes
        .into_iter()
        .filter(|key| tree.bounds_of(*key).is_some_and(|rect| rect.right() > 1280.5))
        .map(|key| tree.name_of(key).unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn cash_flow_names_its_chart_and_controls_by_their_labels() -> Got<()> {
    let (_dir, window, _shell) = landed(View::CashFlow)?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|n| n.starts_with("Money in and out by tax year, in")), "{images:?}");
    let buttons = names(&window, AccessRole::Button);
    assert!(buttons.iter().any(|n| n.starts_with("Inspect tax year ")), "{buttons:?}");
    assert!(buttons.iter().any(|n| n.starts_with("Show as table: Money in and out")), "{buttons:?}");
    assert_eq!(duplicates(&window, &CONTROLS), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(past_the_edge(&window), Vec::<String>::new(), "everything fits 1280 wide");
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("not advice")), "the not-advice line (R18)");
    Ok(())
}

#[test]
fn many_income_streams_pile_their_smallest_as_other_income_and_lose_nothing() {
    let stream = |name: &str, values: [f64; 2]| FlowSeries {
        flow: Flow::Income,
        name: name.to_owned(),
        values: values.to_vec(),
    };
    let few: Vec<FlowSeries> = (0..MOST_INCOME_LAYERS).map(|i| stream(&format!("S{i}"), [1.0, 2.0])).collect();
    let (same, none) = pile_income(few.clone());
    assert_eq!((same, none.len()), (few, 0), "up to the most, every stream has a layer");

    let many: Vec<FlowSeries> =
        (0..MOST_INCOME_LAYERS + 3).map(|i| stream(&format!("S{i}"), [i as f64, 1.0])).collect();
    let (piled, names) = pile_income(many.clone());
    assert_eq!(piled.len(), MOST_INCOME_LAYERS, "at most the most layers");
    assert_eq!(piled.last().map(|s| s.name.as_str()), Some("Other income"));
    assert_eq!(names.len(), 4, "the streams in the last layer are named: {names:?}");
    assert!(names.iter().all(|n| piled.iter().all(|s| &s.name != n)), "and have no layer of their own");
    assert!(piled.iter().any(|s| s.name == format!("S{}", MOST_INCOME_LAYERS + 2)), "the largest is kept");
    for year in 0..2 {
        let at = |s: &FlowSeries| s.values.get(year).copied().unwrap_or_default();
        let before: f64 = many.iter().map(at).sum();
        let after: f64 = piled.iter().map(at).sum();
        assert!((before - after).abs() < 1e-9, "year {year}: the income is the same piled");
    }
}

// The key figures (#639, #560).

/// The names of the Cash flow screen's key-figure tiles: the groups whose name starts with a tile's label.
fn tile_names(window: &Fixture) -> Vec<String> {
    names(window, AccessRole::Group)
        .into_iter()
        .filter(|n| {
            ["Withdrawals overtake income", "Largest yearly withdrawal", "Tax over the plan"]
                .iter()
                .any(|label| n.starts_with(label))
        })
        .collect()
}

#[test]
fn each_key_figure_is_the_summary_s_own() -> Got<()> {
    let (_dir, window, shell) = landed(View::CashFlow)?;
    let mut model = shell.borrow_mut();
    let output = model.model.cash_flow().and_then(|r| r.landed()).ok_or("the run landed")?.output.clone();
    let summary = &output.summary;
    let tiles = tile_names(&window);
    assert_eq!(tiles.len(), 3, "three tiles: {tiles:?}");
    let find = |label: &str| tiles.iter().find(|n| n.starts_with(label)).cloned().unwrap_or_default();
    let (currency, whole) = (&output.currency, Style::NoMinor);

    let largest = summary.largest_withdrawal.as_ref().ok_or("the sample draws on its accounts")?;
    let said = find("Largest yearly withdrawal");
    assert!(
        said.starts_with(&format!("Largest yearly withdrawal: {}. ", money(currency, largest.amount, whole))),
        "{said}"
    );
    assert!(said.contains(&format!("tax year {}", largest.tax_year.label)), "its tax year: {said}");

    let tax = find("Tax over the plan");
    assert!(tax.starts_with(&format!("Tax over the plan: {}. ", money(currency, summary.total_tax, whole))), "{tax}");

    let overtake = find("Withdrawals overtake income");
    match &summary.withdrawals_exceed_income {
        Some(year) => assert!(overtake.starts_with(&format!("Withdrawals overtake income: Tax year {}. ", year.label))),
        None => assert!(overtake.contains("never exceed income in any tax year"), "{overtake}"),
    }
    Ok(())
}

#[test]
fn a_plan_whose_withdrawals_never_overtake_income_says_so_in_words() -> Got<()> {
    let (_dir, _window, shell) = landed(View::CashFlow)?;
    let mut model = shell.borrow_mut();
    let mut output = model.model.cash_flow().and_then(|r| r.landed()).ok_or("the run landed")?.output.clone();
    output.summary.withdrawals_exceed_income = None;
    output.summary.largest_withdrawal = None;
    let tiles = key_figure_tiles(&output);
    let sentences: Vec<String> = tiles.iter().map(|t| t.sentence()).collect();
    assert!(sentences.iter().any(|s| s.contains("withdrawals from accounts never exceed income in any tax year")));
    assert!(sentences.iter().any(|s| s.contains("nothing is taken out of accounts in any tax year")));
    for tile in &tiles {
        for text in [tile.figure(), tile.line()] {
            assert!(!text.trim().is_empty() && text.trim() != "-" && text.trim() != "\u{2014}", "{text:?}");
        }
    }
    Ok(())
}

#[test]
fn the_key_figures_sit_above_the_chart() -> Got<()> {
    let (_dir, window, _shell) = landed(View::CashFlow)?;
    let tree = window.tree();
    let top_of = |role: AccessRole, start: &str| {
        tree.with_role(Role::Node(role))
            .into_iter()
            .filter(|key| tree.name_of(*key).is_some_and(|n| n.starts_with(start)))
            .filter_map(|key| tree.bounds_of(key))
            .map(|rect| rect.top())
            .fold(f32::INFINITY, f32::min)
    };
    let chart = top_of(AccessRole::Image, "Money in and out");
    assert!(chart.is_finite(), "the chart is drawn");
    for label in ["Withdrawals overtake income", "Largest yearly withdrawal", "Tax over the plan"] {
        let tile = top_of(AccessRole::Group, label);
        assert!(tile < chart, "{label} ({tile}) is above the chart ({chart})");
    }
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_readout_leaves_out_the_layers_that_are_zero_in_the_year() -> Got<()> {
    let (_dir, window, shell) = landed(View::CashFlow)?;
    let (model, index) = {
        let mut shell = shell.borrow_mut();
        let run = shell.model.cash_flow().ok_or("the run")?;
        (run.model().ok_or("a result")?, run.selected())
    };
    let label = model.years.get(index).map(|y| y.label.clone()).ok_or("a year")?;
    let zero: Vec<&str> = model
        .series
        .iter()
        .filter(|s| s.values.get(index).is_some_and(|v| *v == 0.0))
        .map(|s| s.name.as_str())
        .collect();
    assert!(!zero.is_empty(), "the last year has a layer that is zero: {:?}", model.series);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let readout = texts
        .iter()
        .find(|t| t.starts_with(&format!("{label}: ")) && t.contains("Spending (below zero)"))
        .ok_or_else(|| format!("the readout of {label}: {texts:?}"))?;
    let parts = readout_parts(readout, &label);
    for name in zero {
        let named = parts.iter().any(|p| *p == name || p.starts_with(&format!("{name} ")));
        assert!(!named, "{name} is zero in {label}, so the readout leaves it out: {readout}");
    }
    assert!(parts.iter().any(|p| p == "nothing from any other layer"), "and says it did: {readout}");
    Ok(())
}

/// The comma-separated parts of a readout of `label`'s year, after "label: ".
fn readout_parts(readout: &str, label: &str) -> Vec<String> {
    let rest = readout.strip_prefix(&format!("{label}: ")).unwrap_or(readout);
    rest.split(", ").map(str::to_owned).collect()
}

#[test]
fn with_a_layer_switched_off_the_readout_does_not_say_the_hidden_one_is_nothing() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::CashFlow)?;
    let (model, index) = {
        let mut shell = shell.borrow_mut();
        let run = shell.model.cash_flow().ok_or("the run")?;
        (run.model().ok_or("a result")?, run.selected())
    };
    let label = model.years.get(index).map(|y| y.label.clone()).ok_or("a year")?;
    let hidden = "Tax (below zero)";
    assert!(
        model.series.iter().any(|s| s.name == hidden && s.values.get(index).is_some_and(|v| *v != 0.0)),
        "the layer to hide is not zero in {label}"
    );
    let reached = tab_to(&mut window, hidden);
    assert!(focused_name(&window).starts_with(hidden), "Tab reaches its switch: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let readout = texts
        .iter()
        .find(|t| t.starts_with(&format!("{label}: ")) && t.contains("Spending (below zero)"))
        .ok_or_else(|| format!("the readout of {label}: {texts:?}"))?;
    let parts = readout_parts(readout, &label);
    assert!(!parts.iter().any(|p| p.starts_with(hidden)), "the hidden layer is not in it: {readout}");
    assert!(parts.iter().any(|p| p == "nothing from any other shown layer"), "{readout}");
    assert!(!readout.contains("any other layer"), "a hidden layer may not be nothing: {readout}");
    Ok(())
}

#[test]
fn the_keyboard_opens_the_year_on_the_slider_in_the_inspector_and_moves_the_focus_there() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::CashFlow)?;
    let reached = tab_to(&mut window, "Year on the chart");
    assert!(focused_name(&window).starts_with("Year on the chart"), "Tab reaches the slider: {reached:?}");
    window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    let picked = shell.borrow_mut().model.cash_flow().map(|r| r.selected());
    assert_eq!(picked, Some(2), "the slider picks the year");
    let label = shell.borrow_mut().model.cash_flow().and_then(|r| r.inspector()).map(|m| m.label).unwrap_or_default();
    let reached = tab_to(&mut window, "Inspect tax year");
    assert_eq!(focused_name(&window), format!("Inspect tax year {label}"), "the button names the year: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert_eq!(shell.borrow().model.view(), View::TaxYear, "Enter opens the inspector");
    assert!(focused_name(&window).starts_with("Previous tax year"), "the focus moved to the year stepper");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.starts_with(&format!("Tax year {label}"))), "on that year: {texts:?}");
    Ok(())
}

#[test]
fn a_click_on_a_bar_opens_the_inspector_on_that_bar_s_year() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::CashFlow)?;
    let chart = {
        let tree = window.tree();
        let images = tree.with_role(Role::Node(AccessRole::Image));
        let chart =
            images.into_iter().find(|key| tree.name_of(*key).is_some_and(|n| n.starts_with("Money in and out")));
        chart.and_then(|key| tree.bounds_of(key)).ok_or("the chart is drawn")?
    };
    let years = shell.borrow_mut().model.cash_flow().and_then(|r| r.landed()).map_or(0, |l| l.years.len());
    // A bar is picked by where the pointer is across the chart, so the click is in the part of the chart the window shows:
    // the key figures over it push its lower half past the window's foot.
    let at = craft::egui::pos2(chart.center().x, chart.top() + 60.0);
    window.click_at(at).idle(3);
    assert_eq!(shell.borrow().model.view(), View::TaxYear, "the click opens the inspector: {chart:?}");
    let picked = shell.borrow_mut().model.cash_flow().map_or(0, |r| r.selected());
    assert!(
        picked > 0 && picked + 1 < years,
        "on a year from the middle of the chart, not an end: {picked} of {years}"
    );
    Ok(())
}

#[test]
fn the_inspector_names_its_tables_and_says_what_it_does_not_show() -> Got<()> {
    let (_dir, mut window, _shell) = landed(View::TaxYear)?;
    crate::overview::open_fold(&mut window, "Tax line by line");
    crate::overview::open_fold(&mut window, "About this tax year");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let tables = names(&window, AccessRole::Table);
    for start in ["Income in tax year", "Tax in tax year"] {
        assert!(tables.iter().any(|n| n.starts_with(start) && n.contains(", in ")), "{start}: {tables:?}");
    }
    let buttons = names(&window, AccessRole::Button);
    for stepper in ["Previous tax year", "Next tax year"] {
        assert!(buttons.iter().any(|n| n.starts_with(stepper)), "{stepper}: {buttons:?}");
    }
    assert_eq!(duplicates(&window, &CONTROLS), Vec::<String>::new(), "no two controls share a name");
    assert_eq!(past_the_edge(&window), Vec::<String>::new(), "everything fits 1280 wide");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains("retirement-account income")), "each person's margin: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Not shown yet")), "the bands say they are not shown");
    assert!(texts.iter().any(|t| t.starts_with("Income by character and by person is not shown")));
    Ok(())
}

// The Tax year tab (#560).

/// The shell's selected tax year.
fn inspected_year(shell: &Rc<RefCell<Shell>>) -> Option<usize> {
    shell.borrow_mut().model.cash_flow().map(|r| r.selected())
}

/// The names of the key-figure tiles of the Tax year tab.
fn year_tiles(window: &Fixture) -> Vec<String> {
    names(window, AccessRole::Group)
        .into_iter()
        .filter(|n| {
            ["Income: ", "Withdrawals from accounts: ", "Tax: ", "Tax as a share of income and withdrawals: "]
                .iter()
                .any(|label| n.starts_with(label))
        })
        .collect()
}

#[test]
fn the_tax_year_key_figures_are_the_totals_of_the_tables_below_them() -> Got<()> {
    let (_dir, window, shell) = landed(View::TaxYear)?;
    let model = shell.borrow_mut().model.cash_flow().and_then(|r| r.inspector()).ok_or("the year is inspected")?;
    let sum = |rows: &[(String, f64)]| rows.iter().map(|(_, v)| v).sum::<f64>();
    assert!(agree(model.income_total, sum(&model.income), model.income.len()), "the income table adds up");
    assert!(agree(model.withdrawals_total, sum(&model.withdrawals), model.withdrawals.len()));
    assert!(model.lines_add_up(), "the tax lines add up to the tax");
    let tiles = year_tiles(&window);
    assert_eq!(tiles.len(), 4, "four tiles: {tiles:?}");
    let whole = |v: f64| money(&model.currency, v, Style::NoMinor);
    let find = |label: &str| tiles.iter().find(|n| n.starts_with(label)).cloned().unwrap_or_default();
    assert!(find("Income: ").starts_with(&format!("Income: {}. ", whole(model.income_total))));
    assert!(
        find("Withdrawals from accounts: ")
            .starts_with(&format!("Withdrawals from accounts: {}. ", whole(model.withdrawals_total)))
    );
    assert!(find("Tax: ").starts_with(&format!("Tax: {}. ", whole(model.tax))));
    let share = retirecraft_ui::format::percent(model.tax / (model.income_total + model.withdrawals_total));
    let label = "Tax as a share of income and withdrawals";
    assert!(find(label).starts_with(&format!("{label}: {share}. ")), "{:?}", find(label));
    // The tiles are the first thing under the year's heading: above the tables.
    let tree = window.tree();
    let top_of = |role: AccessRole, start: &str| {
        tree.with_role(Role::Node(role))
            .into_iter()
            .filter(|key| tree.name_of(*key).is_some_and(|n| n.starts_with(start)))
            .filter_map(|key| tree.bounds_of(key))
            .map(|rect| rect.top())
            .fold(f32::INFINITY, f32::min)
    };
    assert!(top_of(AccessRole::Group, "Income: ") < top_of(AccessRole::Table, "Income in tax year"));
    Ok(())
}

#[test]
fn a_year_with_no_withdrawals_says_so_in_one_sentence_and_draws_no_panel() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::TaxYear)?;
    let empty = {
        let mut model = shell.borrow_mut();
        let run = model.model.cash_flow().ok_or("the run")?;
        let landed = run.landed().ok_or("landed")?;
        let at = landed.years.iter().position(|y| y.withdrawals.by_account.is_empty()).ok_or("a year with none")?;
        run.select(at);
        at
    };
    window.idle(3);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let sentence = "Nothing was taken out of accounts in this tax year.";
    assert_eq!(texts.iter().filter(|t| *t == sentence).count(), 1, "year {empty}: {texts:?}");
    for role in [AccessRole::Group, AccessRole::Table, AccessRole::Heading, AccessRole::Region] {
        let said = names(&window, role);
        assert!(!said.iter().any(|n| n.starts_with("Withdrawals from accounts in tax year")), "{role:?}: {said:?}");
    }
    Ok(())
}

#[test]
fn the_stepper_moves_the_year_by_one_both_ways_by_keyboard_and_stops_at_the_ends() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::TaxYear)?;
    let years = shell.borrow_mut().model.cash_flow().and_then(|r| r.landed()).map_or(0, |l| l.years.len());
    assert!(years > 3);
    shell.borrow_mut().model.cash_flow().map(|r| r.select(0));
    window.idle(3);
    let press = |window: &mut Fixture, name: &str| -> Vec<String> {
        let reached = tab_to(window, name);
        assert!(focused_name(window).starts_with(name), "Tab reaches {name}: {reached:?}");
        said_after(window, 3, |window| {
            window.key(Key::Enter, Modifiers::NONE);
        })
    };
    let label_of = |at: usize| -> String {
        let mut model = shell.borrow_mut();
        let landed = model.model.cash_flow().and_then(|r| r.landed());
        landed.and_then(|l| l.years.get(at)).map(|y| y.tax_year.label.clone()).unwrap_or_default()
    };
    let said = press(&mut window, "Previous tax year");
    assert!(said.iter().any(|s| s == "This is the plan's first tax year."), "the end is said: {said:?}");
    assert_eq!(inspected_year(&shell), Some(0), "stops at the first year");
    assert!(focused_name(&window).starts_with("Previous tax year"), "the focus stays on the button");
    let said = press(&mut window, "Next tax year");
    assert_eq!(inspected_year(&shell), Some(1));
    assert!(said.iter().any(|s| *s == format!("Tax year {}.", label_of(1))), "the new year is said: {said:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert_eq!(inspected_year(&shell), Some(2), "Enter again steps again");
    press(&mut window, "Previous tax year");
    assert_eq!(inspected_year(&shell), Some(1));
    shell.borrow_mut().model.cash_flow().map(|r| r.select(years - 1));
    window.idle(3);
    let said = press(&mut window, "Next tax year");
    assert_eq!(inspected_year(&shell), Some(years - 1), "stops at the last year");
    assert!(said.iter().any(|s| s == "This is the plan's last tax year."), "the end is said: {said:?}");
    Ok(())
}

#[test]
fn the_line_by_line_fold_and_the_about_fold_start_closed_and_open_only_on_a_click() -> Got<()> {
    use crate::overview::{expanded, open_fold};
    let (_dir, mut window, _shell) = landed(View::TaxYear)?;
    for fold in ["Tax line by line", "About this tax year"] {
        assert_eq!(expanded(&window, fold), Some(false), "{fold} starts closed");
    }
    window.idle(5);
    assert_eq!(expanded(&window, "Tax line by line"), Some(false), "and stays closed");
    assert!(!names(&window, AccessRole::Table).iter().any(|n| n.starts_with("Tax in tax year")));
    open_fold(&mut window, "Tax line by line");
    assert!(names(&window, AccessRole::Table).iter().any(|n| n.starts_with("Tax in tax year")), "its table is inside");
    Ok(())
}

#[test]
fn the_sample_note_and_the_one_path_note_are_each_said_once_on_each_check_screen() -> Got<()> {
    let said_once = |window: &Fixture, view: &str| {
        let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
        for note in ["This is a sample household, not a real one.", "One path at the plan's own assumptions"] {
            let n = texts.iter().filter(|t| t.contains(note)).count();
            assert_eq!(n, 1, "{view}: \"{note}\" said {n} times: {texts:?}");
        }
    };
    for (view, name) in [(View::CashFlow, "Cash flow"), (View::TaxYear, "Tax year")] {
        let (_dir, window, _shell) = landed(view)?;
        said_once(&window, name);
    }
    // Net worth's projection is read as the window draws, as its own tests draw it.
    let (_dir, shell) = sample_shell(sample::UK_ENGLAND_COUPLE)?;
    let (window, _shell) = window_over(shell, View::NetWorth);
    said_once(&window, "Net worth");
    Ok(())
}

#[test]
fn the_share_of_income_and_withdrawals_stays_within_a_whole_when_withdrawals_are_large() {
    let mut model = inspected(2500.0, &[2500.0]);
    model.income_total = 100.0;
    model.withdrawals_total = 50_000.0;
    model.currency = "GBP".to_owned();
    let tiles = inspector_tiles(&model);
    let share = tiles.iter().find(|t| t.label() == "Tax as a share of income and withdrawals");
    let Some(share) = share else { panic!("the tile: {tiles:?}") };
    let percent: f64 = share.figure().trim_end_matches('%').parse().unwrap_or(f64::NAN);
    assert!((0.0..=100.0).contains(&percent), "a share of the money in: {}", share.figure());
    assert!(percent > 0.0, "and not nothing: {}", share.figure());
    // Taxed withdrawals alone, with no income, are still a share of something.
    model.income_total = 0.0;
    let tiles = inspector_tiles(&model);
    assert!(tiles.iter().any(|t| t.figure().ends_with('%')), "withdrawals alone: {tiles:?}");
}

/// Whether `text` holds a source's id in parentheses, such as "(S56)".
fn has_source_id(text: &str) -> bool {
    text.match_indices("(S").any(|(at, _)| {
        let after = &text[at + 2..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0 && after[digits..].starts_with(')')
    })
}

#[test]
fn a_us_inspector_shows_the_base_of_a_line_that_charges_nothing_and_no_tax_for_it() -> Got<()> {
    let _region = RegionGuard::set("en-US");
    let (_dir, mut window, shell) = landed_on(sample::US_ILLINOIS_COUPLE, View::TaxYear)?;
    crate::overview::open_fold(&mut window, "Tax line by line");
    let model = shell.borrow_mut().model.cash_flow().and_then(|r| r.inspector()).ok_or("the year is inspected")?;
    let information: Vec<&LineRow> = model.lines.iter().filter(|l| l.is_information()).collect();
    assert!(!information.is_empty(), "the US return shows figures it is worked from: {:?}", model.lines);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let nothing = money(&model.currency, 0.0, Style::NoMinor);
    // A year that takes nothing from accounts has a withdrawals tile that reads so; no tax line does.
    let zeros = texts.iter().filter(|t| **t == nothing).count();
    assert_eq!(zeros, usize::from(model.withdrawals_total == 0.0), "no \"{nothing}\" tax is drawn: {texts:?}");
    for line in information {
        let base = money(&model.currency, line.base, Style::NoMinor);
        assert!(texts.contains(&base), "the base {base} of {} is drawn: {texts:?}", line.label);
    }
    Ok(())
}

#[test]
fn no_source_id_reaches_a_us_screen_or_its_figures() -> Got<()> {
    let (_dir, window, shell) = landed_on(sample::US_ILLINOIS_COUPLE, View::TaxYear)?;
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(!texts.iter().any(|t| has_source_id(t)), "drawn: {texts:?}");
    let mut model = shell.borrow_mut();
    let landed = model.model.cash_flow().and_then(|r| r.landed()).ok_or("the run landed")?;
    let sources: Vec<String> = landed
        .output
        .figures
        .years
        .iter()
        .flat_map(|y| y.sources.iter().flat_map(|s| [s.document.clone(), s.section.clone()]))
        .collect();
    assert!(!sources.is_empty(), "the run cites sources");
    assert!(!sources.iter().any(|s| has_source_id(s)), "cited: {sources:?}");
    Ok(())
}

#[test]
fn a_joint_return_has_one_marginal_line_and_two_people_filing_apart_have_one_each() -> Got<()> {
    let (_dir, window, shell) = landed_on(sample::US_ILLINOIS_COUPLE, View::TaxYear)?;
    let model = shell.borrow_mut().model.cash_flow().and_then(|r| r.inspector()).ok_or("the year is inspected")?;
    assert!(model.margins.len() > 1, "the couple has a margin each: {:?}", model.margins);
    assert_eq!(model.margin_rows().len(), 1, "one for the joint return");
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    let said = texts.iter().filter(|t| t.contains("retirement-account income")).count();
    assert_eq!(said, 1, "{texts:?}");
    let (_dir, window, _shell) = landed(View::TaxYear)?;
    let said = window.texts().iter().filter(|t| t.text.contains("retirement-account income")).count();
    assert!(said > 1, "each person of the England couple has a line");
    Ok(())
}

#[test]
fn equal_margins_merge_into_one_row_only_on_a_return_the_household_shares() {
    let margin = |person: &str| MarginRow {
        person: person.to_owned(),
        household: false,
        rate: 0.2,
        next_threshold: Some(5000.0),
    };
    let line = |person: &str, household: bool| LineRow {
        label: String::new(),
        person: person.to_owned(),
        household,
        base: 1000.0,
        amount: 200.0,
    };
    let mut model = inspected(400.0, &[200.0, 200.0]);
    model.margins = vec![margin("Ana"), margin("Bo")];
    // Each person files alone, and one has an empty name: the same margins stay a row each.
    model.lines = vec![line("Ana", false), line("", false)];
    assert_eq!(model.margin_rows().len(), 2, "people filing apart keep a row each");
    // One return the household shares: one row, the household's.
    model.lines = vec![line("", true)];
    let rows = model.margin_rows();
    assert_eq!(rows.len(), 1, "a shared return has one row");
    assert!(rows.iter().all(|r| r.household));
    // A shared return whose people differ keeps both.
    model.margins[1].rate = 0.4;
    assert_eq!(model.margin_rows().len(), 2, "different margins are not merged");
}
