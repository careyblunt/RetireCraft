//! The Overview screen on a UK household: its view model run headless (docs/07 §11.7 C11), and what a keyboard and a
//! screen reader reach in it (C9, rule 21).

use crate::QUICK_PATHS;
use crate::uk::{self, scrolled};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::access::violations;
use craft::ui::testing::focus::AccessActionKind;
use craft::ui::testing::{Fixture, Target};
use retirecraft_ops::analysis::MONTE_CARLO;
use retirecraft_ops::project::{self, Output};
use retirecraft_ops::{Session, households, sample, scenarios, what_if};
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::projection::read_what_if;
use retirecraft_ui::sentences::{Context, Raised, sentence};
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use retirecraft_ui::spendable::FanView;
use retirecraft_ui::uncertainty::MonteCarloOut;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The Overview of the UK household, its first run, of few paths, landed.
fn screen(session: Session) -> ProjectionScreen {
    set_lang(craft::i18n::Lang::EN);
    let mut screen = ProjectionScreen::new(session, uk::ID, sample::SCENARIO);
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    screen
}

/// The success rate `monte_carlo` gives for the UK household's scenario, run on its own with the screen's paths.
fn monte_carlo_rate(session: &Session) -> Option<f64> {
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": QUICK_PATHS });
    retirecraft_ops::call(session, MONTE_CARLO, args)
        .and_then(read::<MonteCarloOut>)
        .ok()
        .map(|o| o.result.success_rate)
}

#[test]
fn the_gauge_is_a_share_of_paths_and_matches_monte_carlo() {
    let session = uk::session(None);
    let screen = screen(session.clone());
    let gauge = screen.overview().and_then(|m| m.gauge);
    let Some(gauge) = gauge else { panic!("the first run lands with its simulated paths") };
    assert!((0.0..=1.0).contains(&gauge.success_rate), "{}", gauge.success_rate);
    assert_eq!(
        Some(gauge.success_rate),
        monte_carlo_rate(&session),
        "the gauge is monte_carlo's rate, same seed and paths"
    );
}

#[test]
fn key_dates_are_in_date_order_and_carry_the_pack_s_milestones_and_the_retirement() {
    let screen = screen(uk::session(None));
    let Some(model) = screen.overview() else { panic!("a result") };
    let months: Vec<_> = model.key_dates.iter().map(|d| d.month).collect();
    assert!(months.windows(2).all(|w| w[0] <= w[1]), "in date order: {months:?}");
    let texts: Vec<&str> = model.key_dates.iter().map(|d| d.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("State Pension age")), "the pack's milestone, in its words: {texts:?}");
    assert!(texts.iter().any(|t| t.contains("retires")), "{texts:?}");
    assert!(model.key_dates.iter().all(|d| !d.ages.is_empty()), "each date has the ages then");
    assert!(!model.timeline_left_out);
}

#[test]
fn a_fixed_rate_account_keeps_the_key_dates_and_the_assumptions_and_is_on_the_card() {
    let mut household = uk::household(None);
    let account = household.pointer_mut("/accounts/0/allocation");
    assert!(account.is_some(), "the household has an account with an allocation");
    if let Some(allocation) = account {
        *allocation = json!({ "FixedRate": 0.03 });
    }
    let screen = screen(uk::session_of(household));
    let Some(model) = screen.overview() else { panic!("a result") };
    assert!(model.unread.is_empty(), "everything was read: {:?}", model.unread);
    let texts: Vec<&str> = model.key_dates.iter().map(|d| d.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("retires")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("State Pension age")), "{texts:?}");
    let names: Vec<&str> = model.assumptions.iter().map(|(name, _)| name.as_str()).collect();
    assert!(names.contains(&"Fixed rate"), "the fixed rate is on the card: {names:?}");
    assert!(names.contains(&"Inflation"), "and the scenario's assumptions with it: {names:?}");
}

#[test]
fn the_assumptions_say_tax_on_pay_is_not_taken_off_only_when_the_run_has_pay() {
    // #608: the line follows the pack's warning, so it shows with pay and not once everyone has retired.
    let line = |household: Value| {
        let screen = screen(uk::session_of(household));
        let Some(model) = screen.overview() else { panic!("a result") };
        model.assumptions.iter().find(|(name, _)| name == "Tax on pay").map(|(_, text)| text.clone())
    };
    let with_pay = line(uk::household(None));
    assert!(with_pay.is_some_and(|t| t.contains("not taken off")), "the sample's people have pay");
    let mut retired = uk::household(None);
    if let Some(people) = retired.pointer_mut("/scenarios/0/people").and_then(Value::as_object_mut) {
        for policy in people.values_mut() {
            policy["retirement"] = json!({ "year": 2000, "month": 1 });
        }
    }
    assert!(line(retired).is_none(), "everyone retired: no pay");
}

/// Opens the stored UK household in a shell, in the what-if mode, with a held edit that lowers every return.
pub fn what_if_shell() -> Result<(tempfile::TempDir, ShellModel, Vec<Value>), std::io::Error> {
    set_lang(craft::i18n::Lang::EN);
    let (dir, sessions) = uk::stored(None)?;
    let mut model = ShellModel::new(sessions);
    model.apply(Intent::Open(Source::Stored(uk::ID.to_owned())));
    let got = retirecraft_ops::call(model.session(), households::GET_HOUSEHOLD, json!({ "household": uk::ID }));
    let assumptions = got.ok().and_then(|g| g.pointer("/household/scenarios/0/assumptions").cloned());
    let mut assumptions = assumptions.unwrap_or_default();
    if let Some(returns) = assumptions.get_mut("returns").and_then(Value::as_object_mut) {
        for rate in returns.values_mut() {
            *rate = json!(rate.as_f64().unwrap_or_default() - 0.03);
        }
    }
    model.apply(Intent::SetWhatIf(true));
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "assumptions": assumptions });
    assert!(model.command(scenarios::SET_ASSUMPTIONS, args.clone()).is_ok(), "the edit is held");
    let edits = vec![json!({ "op": scenarios::SET_ASSUMPTIONS, "args": args })];
    Ok((dir, model, edits))
}

/// `what_if` with `edits` on the UK household, with `paths` paths, as the ops give it.
fn what_if_output(session: &Session, edits: &[Value], paths: u32) -> Option<Output> {
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "edits": edits, "paths": paths });
    retirecraft_ops::call(session, what_if::NAME, args).and_then(read_what_if).ok()
}

#[test]
fn in_the_what_if_mode_the_overview_and_uncertainty_show_the_what_if_result() {
    let Ok((_dir, mut model, edits)) = what_if_shell() else { panic!("a data folder") };
    let Some(screen) = model.projection() else { panic!("Overview's screen") };
    screen.set_paths(60);
    screen.wait();
    let shown = screen.output().cloned();
    let overview = screen.overview();
    let expected = what_if_output(model.session(), &edits, 60);
    assert!(expected.is_some());
    assert_eq!(shown, expected, "the Overview shows what_if's result");
    let saved = retirecraft_ops::call(
        model.session(),
        project::NAME,
        json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": 60 }),
    )
    .and_then(read::<Output>)
    .ok();
    assert_ne!(shown.map(|o| o.periods), saved.map(|o| o.periods), "which is not the household's as saved");
    let Some(overview) = overview else { panic!("a result") };
    assert!(overview.what_if && overview.timeline_left_out, "the dates of the saved household are not passed off");
    assert_eq!(
        overview.gauge.map(|g| g.success_rate),
        expected.and_then(|o| o.monte_carlo).map(|mc| mc.success_rate),
        "the gauge is the what-if's"
    );

    let Some(uncertainty) = model.uncertainty() else { panic!("Uncertainty's screen") };
    uncertainty.set_paths(60);
    uncertainty.wait();
    let Some(shown) = uncertainty.model() else { panic!("a result") };
    let expected = what_if_output(model.session(), &edits, 60).and_then(|o| o.monte_carlo);
    assert!(shown.what_if, "Uncertainty shows the what-if too");
    assert_eq!(Some(shown.gauge.success_rate), expected.map(|mc| mc.success_rate));
    assert!(shown.depletion.is_none(), "what_if gives no diagnostics, and none are made up");
}

// The view: names, roles and the keyboard (C9).

fn window(session: Session) -> (Fixture, Rc<RefCell<ProjectionScreen>>) {
    let screen = Rc::new(RefCell::new(screen(session)));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    fixture.window(vec2(1280.0, 1400.0)).idle(4);
    (fixture, screen)
}

fn names(fixture: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

#[test]
fn the_uk_overview_names_every_part_and_the_runtime_finds_nothing_wrong() {
    let (mut window, _) = window(uk::session(None));
    open_fold(&mut window, "About this chart");
    open_fold(&mut window, "Figures used");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let tiles = names(&window, AccessRole::Group);
    assert!(
        tiles.iter().any(|n| n.starts_with("Simulated paths that last: ") && n.contains('%')),
        "the first tile's name starts with its visible label and says its share: {tiles:?}"
    );
    assert!(
        tiles.iter().any(|n| n.starts_with("Median net worth at the plan's end: ")),
        "the second tile's name starts with its visible label: {tiles:?}"
    );
    let headings = names(&window, AccessRole::Heading);
    for heading in ["Key ages and dates", "Top warnings", "Assumptions used"] {
        assert!(headings.iter().any(|l| l == heading), "{heading}: {headings:?}");
    }
    let labels = names(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("not advice")), "the not-advice line (R17, R18)");
    assert!(labels.iter().any(|l| l.contains("Income Tax Act")), "the UK figures name their source");
}

// The key-figure tiles (#561).

/// The names of the Overview's key-figure tiles: the groups whose name starts with a tile's label.
fn tile_names(window: &Fixture) -> Vec<String> {
    names(window, AccessRole::Group)
        .into_iter()
        .filter(|n| n.starts_with("Simulated paths that last") || n.starts_with("Median net worth at the plan's end"))
        .collect()
}

#[test]
fn the_overview_leaves_the_tax_over_the_plan_to_cash_flow() {
    let (window, _) = window(uk::session(None));
    let said: Vec<String> = texts(&window);
    assert!(!said.iter().any(|t| t.contains("Tax over the whole plan")), "said on Cash flow, once: {said:?}");
}

#[test]
fn the_overview_says_the_sample_note_and_the_one_path_note_once_each() {
    let (window, _) = window(uk::session(None));
    let said = texts(&window);
    // The result has simulated paths, so it does not say it is one path.
    assert_eq!(
        said.iter().filter(|t| t.contains("This is a sample household, not a real one.")).count(),
        1,
        "{said:?}"
    );
    assert!(
        !said.iter().any(|t| t.contains("shows no spread and no chance")),
        "simulated paths are not one path: {said:?}"
    );
}

#[test]
fn the_overview_has_no_input_field() {
    let (window, _) = window(uk::session(None));
    for role in [
        AccessRole::TextInput,
        AccessRole::MultilineTextInput,
        AccessRole::SearchInput,
        AccessRole::PasswordInput,
        AccessRole::SpinButton,
        AccessRole::CheckBox,
        AccessRole::RadioButton,
    ] {
        assert!(names(&window, role).is_empty(), "no {role:?} on the Overview: {:?}", names(&window, role));
    }
    // The two choices of what the chart shows are the view's own and change nothing of the plan (#666): no other
    // choice is on the screen.
    let choices = names(&window, AccessRole::ComboBox);
    assert_eq!(choices.len(), 2, "only the chart's two switches: {choices:?}");
    assert!(choices.iter().any(|n| n.starts_with("Chart shows")), "{choices:?}");
    assert!(choices.iter().any(|n| n.starts_with("Amounts shown in")), "{choices:?}");
}

#[test]
fn the_tiles_show_the_run_s_share_of_paths_that_last_and_its_median_net_worth_at_the_end() {
    use retirecraft_money::Style;
    use retirecraft_ui::format::{integer, money, percent};
    let session = uk::session(Some(48_000.0));
    let (window, screen) = window(session.clone());
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": QUICK_PATHS });
    let op = retirecraft_ops::call(&session, MONTE_CARLO, args).and_then(read::<MonteCarloOut>).ok();
    let Some(op) = op else { panic!("monte_carlo runs") };
    let tiles = tile_names(&window);
    assert_eq!(tiles.len(), 2, "two tiles: {tiles:?}");

    let share = percent(op.result.success_rate);
    let first = tiles.iter().find(|n| n.starts_with("Simulated paths that last")).cloned().unwrap_or_default();
    assert!(first.starts_with(&format!("Simulated paths that last: {share}. ")), "the share is monte_carlo's: {first}");
    let short = op.result.paths - op.result.succeeded;
    assert!(short > 0, "the stretched household has paths that ran short");
    let ran =
        format!("{} of {} simulated paths ran short", integer(u64::from(short)), integer(u64::from(op.result.paths)));
    assert!(first.contains(&ran), "how many paths ran short: {first}");
    let diagnostics = &op.result.diagnostics;
    assert_eq!(diagnostics.depletion_by_tax_year.iter().map(|b| b.paths).sum::<u32>(), short);
    assert!(first.contains(" first did so at age "), "and the median age they first did: {first}");

    let end = op.result.bands.last().map(|b| money(&op.currency, b.band.p50, Style::NoMinor)).unwrap_or_default();
    let second = tiles.iter().find(|n| n.starts_with("Median net worth")).cloned().unwrap_or_default();
    assert!(
        second.starts_with(&format!("Median net worth at the plan's end: {end}. ")),
        "monte_carlo's median: {second}"
    );
    // The model says the same, and the figures are whole units.
    let model = screen.borrow().overview();
    let Some(median) = model.and_then(|m| m.median_end) else { panic!("the model has the median") };
    assert_eq!(money(&median.currency, median.amount, Style::NoMinor), end);
}

/// Checks, for the household `id` held in `session`, that the age the Overview names for the median of the paths that
/// ran short is the age of a bin of `monte_carlo`'s histogram with at least half of the failed paths in the bins up to
/// it and at least half in the bins from it on. Returns the age named and the number of paths that ran short, or what
/// went wrong.
fn median_age_is_where_the_failed_paths_split(
    session: &Session,
    id: &str,
    scenario: &str,
) -> Result<(String, u32), String> {
    set_lang(craft::i18n::Lang::EN);
    let mut screen = ProjectionScreen::new(session.clone(), id, scenario);
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    let args = json!({ "household": id, "scenario": scenario, "paths": QUICK_PATHS });
    let op = retirecraft_ops::call(session, MONTE_CARLO, args)
        .and_then(read::<MonteCarloOut>)
        .map_err(|e| format!("monte_carlo: {e:?}"))?;
    let bins = &op.result.diagnostics.depletion_by_tax_year;
    let failed: u32 = bins.iter().map(|b| b.paths).sum();
    if failed == 0 {
        return Err("no path ran short".to_owned());
    }
    let named = screen.overview().and_then(|m| m.median_short_at).ok_or("the tile names no age")?;
    let output = screen.output().cloned().ok_or("the run did not land")?;
    // How a period's ages read: one person's age alone; with more people, each by name.
    let ages_of_year = |tax_year: i32| {
        let period = output.periods.iter().find(|p| p.tax_year == tax_year)?;
        if output.people.len() > 1 {
            let each: Vec<String> =
                output.people.iter().zip(&period.ages).map(|(p, age)| format!("{} {age}", p.name)).collect();
            Some(format!("ages {}", each.join(", ")))
        } else {
            period.ages.first().map(|age| format!("age {age}"))
        }
    };
    let at = bins
        .iter()
        .position(|b| ages_of_year(b.tax_year).as_deref() == Some(named.as_str()))
        .ok_or_else(|| format!("the age named, {named}, is not that of a bin of the histogram"))?;
    let up_to: u32 = bins.iter().take(at + 1).map(|b| b.paths).sum();
    let from: u32 = bins.iter().skip(at).map(|b| b.paths).sum();
    if 2 * up_to < failed {
        return Err(format!("fewer than half of the {failed} failed paths ran short by {named}: {up_to}"));
    }
    if 2 * from < failed {
        return Err(format!("fewer than half of the {failed} failed paths ran short at {named} or later: {from}"));
    }
    Ok((named, failed))
}

#[test]
fn the_median_age_the_paths_first_ran_short_is_where_half_of_the_failed_paths_are_on_each_side() {
    let split = median_age_is_where_the_failed_paths_split(&uk::session(Some(48_000.0)), uk::ID, sample::SCENARIO);
    let (named, _) = split.expect("the median age splits the failed paths");
    assert!(named.starts_with("age "), "one person is given an age: {named}");
}

/// A household of two is given each person's age, which the single-person case does not reach.
#[test]
fn a_couple_s_median_age_the_paths_first_ran_short_names_each_person_and_splits_the_failed_paths() {
    let Some(found) = sample::SAMPLES.iter().find(|s| s.id == sample::UK_ENGLAND_COUPLE) else { panic!("the sample") };
    let mut household = serde_json::to_value(found.household().expect("the sample reads")).expect("it is JSON");
    let Some(scenario) = household.pointer("/scenarios/0/id").and_then(Value::as_str).map(str::to_owned) else {
        panic!("the sample has a scenario")
    };
    let scenarios = household.get_mut("scenarios").and_then(Value::as_array_mut).into_iter().flatten();
    for stream in scenarios.filter_map(|s| s.get_mut("streams")).filter_map(Value::as_array_mut).flatten() {
        if stream.get("direction").and_then(Value::as_str) == Some("Expense") {
            stream["annual_amount"] = json!(300_000.0);
        }
    }
    let split =
        median_age_is_where_the_failed_paths_split(&uk::session_of(household), sample::UK_ENGLAND_COUPLE, &scenario);
    let (named, failed) = split.expect("the median age splits the failed paths");
    assert!(failed > 0 && named.starts_with("ages "), "each person's age is named: {named}");
}

#[test]
fn the_share_of_paths_that_last_is_said_once_on_the_overview_as_a_figure_and_not_as_a_bar_or_a_sentence() {
    use retirecraft_ui::format::percent;
    let (window, screen) = window(uk::session(None));
    let rate = screen.borrow().overview().and_then(|m| m.gauge).map(|g| g.success_rate);
    let Some(rate) = rate else { panic!("a result with paths") };
    let share = percent(rate);
    assert_eq!(tile_names(&window).iter().filter(|n| n.starts_with("Simulated paths that last")).count(), 1);
    let said: Vec<String> = [AccessRole::Label, AccessRole::Heading, AccessRole::Image, AccessRole::Group]
        .into_iter()
        .flat_map(|role| names(&window, role))
        .filter(|n| n.contains("paths last to the end of the plan") || n.starts_with("Simulated paths that last"))
        .collect();
    assert_eq!(said.len(), 1, "once, in the tile's name: {said:?}");
    // The chart under the fan may write the same percentage on its axis, in small text: the figure is the large one.
    let same: Vec<f32> = window.texts().iter().filter(|t| t.text == share).map(|t| t.rect.height()).collect();
    let largest = same.iter().copied().fold(0.0, f32::max);
    let drawn = same.iter().filter(|h| (**h - largest).abs() < 0.5).count();
    assert_eq!(drawn, 1, "the figure is drawn once: {share}");
}

#[test]
fn the_keyboard_reaches_the_table_toggle_and_it_swaps_the_chart_for_a_table() {
    let (mut window, _) = window(uk::session(None));
    assert!(names(&window, AccessRole::Table).is_empty(), "the chart shows first");
    let mut found = false;
    for _ in 0..12 {
        window.key(Key::Tab, Modifiers::NONE);
        let tree = window.tree();
        if tree.name_of(tree.focused_key()).is_some_and(|n| n.starts_with("Show as table")) {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches the toggle, and egui's focus is on it");
    window.key(Key::Space, Modifiers::NONE).idle(3);
    let tables = names(&window, AccessRole::Table);
    assert!(tables.iter().any(|n| n.starts_with("Spendable money: ")), "the fan's numbers as a table: {tables:?}");
    assert!(
        !names(&window, AccessRole::Image).iter().any(|n| n.starts_with("Spendable money")),
        "in place of the chart"
    );
    let tree = window.tree();
    let toggle = tree.focused_key();
    assert!(tree.name_of(toggle).is_some_and(|n| n.starts_with("Show as table")), "the focus stays on the toggle");
    assert!(tree.toggled_of(toggle).is_some(), "which says whether it is on");
    assert!(!window.by_role(Role::Node(AccessRole::Cell)).is_empty(), "each value is a cell");
}

// The top warnings in words (#306, C8).

/// The label names of the England sample's Overview, its first run of few paths landed, in a window tall enough for
/// the top warnings; and that run's result.
fn england_overview() -> Result<(Vec<String>, Output), Box<dyn std::error::Error>> {
    let (_dir, mut model) = crate::accounts::uk_shell()?;
    model.apply(Intent::Show(View::Overview));
    let screen = model.projection().ok_or("the Overview makes its results")?;
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    let output = screen.output().cloned().ok_or("the run landed")?;
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 3000.0)).idle(4);
    Ok((names(&window, AccessRole::Label), output))
}

#[test]
fn the_top_warnings_say_the_catalogue_sentence_and_never_the_code() -> Result<(), Box<dyn std::error::Error>> {
    let (labels, output) = england_overview()?;
    let code = "uk.mpaa_triggered";
    let first = output.warnings.iter().find(|w| w.code == code).ok_or("the England sample triggers the MPAA")?;
    let mut context = Context::of_output(&output);
    context.add_texts(retirecraft_ui::sentences::read_texts(&retirecraft_ops::Session::without_store(), &output.pack));
    let data = first.data.clone().unwrap_or_default();
    let raised = Raised { code, data: &data, account: first.account.as_deref(), context: &context };
    let expected = sentence(&raised).ok_or("the catalogue has a sentence for it")?;
    let shown = labels.iter().any(|l| l.contains(&expected));
    assert!(shown, "the top warning says the catalogue's sentence {expected:?}: {labels:?}");
    assert!(labels.iter().all(|l| !l.starts_with(code)), "no line leads with the code: {labels:?}");
    assert!(labels.iter().all(|l| !l.contains(code)), "the code is not shown, as a line or in one: {labels:?}");
    Ok(())
}

// The folded sections (#344): the assumptions and the figures are there when needed, and the disclaimer always.

/// The disclosure of the folded section whose name starts with `name`: the button with an expanded state.
pub fn disclosure(fixture: &Fixture, name: &str) -> Option<Target> {
    let tree = fixture.tree();
    fixture.by_role(Role::Node(AccessRole::Button)).into_iter().find(|button| {
        tree.name_of(button.node).is_some_and(|n| n.starts_with(name)) && tree.expanded_of(button.node).is_some()
    })
}

/// Whether the section whose name starts with `name` is open, as its disclosure says.
pub fn expanded(fixture: &Fixture, name: &str) -> Option<bool> {
    disclosure(fixture, name).and_then(|found| fixture.tree().expanded_of(found.node))
}

/// Opens the folded section whose name starts with `name` through its disclosure's AccessKit node, as a screen reader
/// does: it may be below the fold of the window.
pub fn open_fold(fixture: &mut Fixture, name: &str) {
    let found = disclosure(fixture, name);
    assert!(found.is_some(), "a disclosure named {name}");
    if let Some(found) = found
        && fixture.tree().expanded_of(found.node) == Some(false)
    {
        fixture.access(AccessActionKind::Click, &found).idle(3);
    }
    assert_eq!(expanded(fixture, name), Some(true), "{name} opened");
}

#[test]
fn assumptions_and_figures_start_folded_their_header_names_the_tax_year_and_the_disclaimer_shows() {
    let (mut window, screen) = window(uk::session(None));
    for name in ["Assumptions used", "About this chart"] {
        assert_eq!(expanded(&window, name), Some(false), "{name} starts closed");
    }
    let labels = names(&window, AccessRole::Label);
    assert!(!labels.iter().any(|l| l.starts_with("Inflation: ")), "the assumptions are folded away: {labels:?}");
    assert!(!labels.iter().any(|l| l.contains("not advice")), "the disclaimer is inside About this chart (#660)");
    let years: Vec<String> =
        screen.borrow().output().map(|o| o.figures.years.iter().map(|y| y.label.clone()).collect()).unwrap_or_default();
    assert!(!years.is_empty(), "the result has a tax year with figures");
    let title = disclosure(&window, "About this chart").and_then(|f| window.tree().name_of(f.node).map(str::to_owned));
    let title = title.unwrap_or_default();
    assert!(years.iter().all(|y| title.contains(y.as_str())), "the closed fold names the tax year {years:?}: {title}");
    open_fold(&mut window, "About this chart");
    assert_eq!(expanded(&window, "Figures used"), Some(false), "the figures start closed inside it");
    let labels = names(&window, AccessRole::Label);
    assert!(!labels.iter().any(|l| l.contains("Income Tax Act")), "and so are the sources: {labels:?}");
    assert!(labels.iter().any(|l| l.contains("not advice")), "the disclaimer shows with the figures closed (R18)");
    let header =
        disclosure(&window, "Figures used").and_then(|found| window.tree().name_of(found.node).map(str::to_owned));
    let header = header.unwrap_or_default();
    assert!(years.iter().all(|year| header.contains(year.as_str())), "the closed header names {years:?}: {header}");
}

#[test]
fn the_keyboard_opens_each_fold_its_content_shows_and_the_focus_stays_on_its_header() {
    let (mut window, _) = window(uk::session(None));
    for (name, inside) in [
        ("About this chart", "A simulated path has paid"),
        ("Figures used", "Tax year "),
        ("Assumptions used", "Inflation: "),
    ] {
        for _ in 0..80 {
            let tree = window.tree();
            let key = tree.focused_key();
            let on = tree.name_of(key).is_some_and(|n| n.starts_with(name)) && tree.expanded_of(key).is_some();
            if on {
                break;
            }
            window.key(Key::Tab, Modifiers::NONE);
        }
        assert_eq!(expanded(&window, name), Some(false), "{name} is closed before");
        window.key(Key::Space, Modifiers::NONE).idle(3);
        assert_eq!(expanded(&window, name), Some(true), "Space on its header opens {name}");
        let labels = names(&window, AccessRole::Label);
        assert!(labels.iter().any(|l| l.starts_with(inside)), "{name} shows what it holds: {labels:?}");
        let tree = window.tree();
        let focused = tree.name_of(tree.focused_key()).unwrap_or_default().to_owned();
        assert!(focused.starts_with(name) && window.focused().is_some(), "the focus stays on the header: {focused}");
    }
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

// The Results charts in the accent's purple (#411): their marks hold 3:1 on the surface actually painted behind them.

/// The app's accent seed (#359).
const SEED: craft::theme::Rgba = craft::theme::Rgba::rgb(0x74, 0x09, 0xB1);

/// Each stroke painted inside `within`: its colour, its bounds and where in the paint order it is.
fn strokes(
    shapes: &[craft::egui::Shape],
    within: &[craft::egui::Rect],
) -> Vec<(craft::egui::Color32, craft::egui::Rect, usize)> {
    use craft::egui::Shape;
    use craft::egui::epaint::ColorMode;
    let mut out = Vec::new();
    for (at, shape) in shapes.iter().enumerate() {
        let colour = match shape {
            Shape::Path(path) => match path.stroke.color {
                ColorMode::Solid(c) if path.stroke.width > 0.0 => Some(c),
                _ => None,
            },
            Shape::LineSegment { stroke, .. } if stroke.width > 0.0 => Some(stroke.color),
            Shape::Rect(rect) if rect.stroke.width > 0.0 => Some(rect.stroke.color),
            _ => None,
        };
        let bounds = shape.visual_bounding_rect();
        if let Some(c) = colour.filter(|c| c.a() > 0)
            && within.iter().any(|r| r.expand(4.0).contains_rect(bounds))
        {
            out.push((c, bounds, at));
        }
    }
    out
}

/// The opaque surface painted under `bounds` before paint step `before`: every rect fill that covers it, blended in
/// paint order over the window's background.
fn behind(
    shapes: &[craft::egui::Shape],
    bounds: craft::egui::Rect,
    before: usize,
    base: craft::theme::Rgba,
) -> craft::theme::Rgba {
    let mut under = base;
    for shape in shapes.iter().take(before) {
        if let craft::egui::Shape::Rect(rect) = shape
            && rect.fill.a() > 0
            && rect.rect.contains_rect(bounds)
        {
            under = craft::theme::over(craft::theme::Rgba(rect.fill.to_srgba_unmultiplied()), under);
        }
    }
    under
}

#[test]
fn the_fan_draws_in_the_accent_and_holds_3_to_1_on_the_surface_behind_it_in_light_and_dark()
-> Result<(), Box<dyn std::error::Error>> {
    use craft::theme::{Mode, Rgba, contrast_ratio};
    use craft::ui::runtime::env::{Env, RootEnv};
    for (mode, view, name) in [
        (Mode::Light, FanView::Spendable, "Spendable money"),
        (Mode::Dark, FanView::Spendable, "Spendable money"),
        (Mode::Light, FanView::NetWorth, "Net worth"),
        (Mode::Dark, FanView::NetWorth, "Net worth"),
    ] {
        let (_dir, mut model) = crate::accounts::uk_shell()?;
        model.apply(Intent::Show(View::Overview));
        let screen = model.projection().ok_or("the Overview makes its results")?;
        screen.set_fan_view(view);
        screen.set_paths(QUICK_PATHS);
        screen.wait();
        let shell = Rc::new(RefCell::new(Shell::new(model)));
        let shown = shell.clone();
        let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
        window
            .overrides(key_overrides())
            .window(vec2(1280.0, 3000.0))
            .root(RootEnv::new().mode(mode).accent(Some(SEED)))
            .idle(4);
        let tree = window.tree();
        let charts: Vec<_> = tree
            .with_role(Role::Node(AccessRole::Image))
            .into_iter()
            .filter(|key| tree.name_of(*key).is_some_and(|n| n.starts_with(name)))
            .filter_map(|key| tree.bounds_of(key))
            .collect();
        assert_eq!(charts.len(), 1, "{mode:?} {view:?}: the fan is shown, and no bar of the share of paths beside it");
        let tokens = (*Env::of_root(window.ctx()).tokens).clone();
        let accent = tokens.color.accent.solid;
        let shapes = window.frame_shapes();
        // A colour in the accent's hue, not a grey.
        let in_hue = |colour: Rgba| {
            let d = (colour.to_oklch().h - accent.to_oklch().h).rem_euclid(360.0);
            colour.to_oklch().c > 0.04 && d.min(360.0 - d) < 20.0
        };
        let purple: Vec<_> =
            strokes(&shapes, &charts).into_iter().filter(|(c, _, _)| in_hue(Rgba(c.to_srgba_unmultiplied()))).collect();
        for chart in &charts {
            let marks: Vec<_> = purple.iter().filter(|(_, b, _)| chart.expand(4.0).contains_rect(*b)).collect();
            assert!(!marks.is_empty(), "{mode:?}: the chart at {chart:?} draws its marks in the accent's hue");
            // The fills the marks lie on: the chart's meshes in the accent's hue, each colour once, in paint order.
            let mut fills: Vec<Rgba> = Vec::new();
            for shape in &shapes {
                if let craft::egui::Shape::Mesh(mesh) = shape
                    && let Some(vertex) = mesh.vertices.first()
                    && chart.expand(4.0).contains_rect(shape.visual_bounding_rect())
                {
                    let colour = Rgba(vertex.color.to_srgba_unmultiplied());
                    if vertex.color.a() > 0 && in_hue(colour) && !fills.contains(&colour) {
                        fills.push(colour);
                    }
                }
            }
            assert!(!fills.is_empty(), "{mode:?}: the chart at {chart:?} has a tint fill");
            for (colour, bounds, at) in marks {
                let mark = Rgba(colour.to_srgba_unmultiplied());
                // The surface behind the chart, then each fill laid over it in turn, as the nested bands are.
                let mut under = behind(&shapes, *bounds, *at, tokens.color.surface.background);
                let mut backdrops = vec![under];
                for fill in &fills {
                    under = craft::theme::over(*fill, under);
                    backdrops.push(under);
                }
                for backdrop in backdrops {
                    let ratio = contrast_ratio(mark, backdrop);
                    assert!(
                        ratio >= 3.0,
                        "{mode:?}: a mark {} is {ratio:.2}:1 on {}",
                        mark.to_hex(),
                        backdrop.to_hex()
                    );
                }
            }
        }
    }
    Ok(())
}

// The pack's choices for a US household (#594).

type Got<T> = Result<T, Box<dyn std::error::Error>>;
type Shown = Rc<RefCell<ProjectionScreen>>;

/// The Overview of the Illinois sample, its first run landed, drawn in a window.
fn us_window() -> Got<(Fixture, Shown)> {
    us_window_in("il")
}

/// [`us_window`] for the sample living in `region`: a pack field is asked only in its regions (#626).
fn us_window_in(region: &str) -> Got<(Fixture, Shown)> {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    let mut household = sample::household_of(sample::US_ILLINOIS_COUPLE)?;
    household.jurisdiction.region = Some(region.to_owned());
    session.hold(household)?;
    let mut screen = ProjectionScreen::new(session, sample::US_ILLINOIS_COUPLE, "retire-at-65");
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    let screen = Rc::new(RefCell::new(screen));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    fixture.window(vec2(1280.0, 2400.0)).idle(4);
    Ok((fixture, screen))
}

fn texts(fixture: &Fixture) -> Vec<String> {
    fixture.texts().iter().map(|t| t.text.clone()).collect()
}

#[test]
fn a_us_household_s_choices_are_on_plans_and_not_repeated_on_overview() -> Got<()> {
    let _region = crate::RegionGuard::set("en-US");
    let (fixture, _screen) = us_window()?;
    let said = texts(&fixture);
    assert!(fixture.by_label("Filing status").is_none(), "the choice is made on Plans: {said:?}");
    assert!(!said.iter().any(|t| t == "Choices for this plan"), "{said:?}");
    assert!(!said.iter().any(|t| t.contains("can't be changed on this screen yet")), "{said:?}");
    Ok(())
}

#[test]
fn key_dates_leave_out_what_is_before_the_plan_starts() -> Got<()> {
    let _region = crate::RegionGuard::set("en-US");
    let (_fixture, screen) = us_window()?;
    let screen = screen.borrow();
    let model = screen.overview().ok_or("the Overview has its model")?;
    let output = screen.output().ok_or("the run landed")?;
    let first = output.periods.first().ok_or("a period")?.start.clone();
    let (year, month) = first.split_once('-').ok_or("a month")?;
    let start = (year.parse::<i32>()?, month.get(..2).unwrap_or(month).parse::<u32>()?);
    assert!(!model.key_dates.is_empty());
    assert!(
        model.key_dates.iter().all(|d| (d.month.year, d.month.month) >= start),
        "{:?} from {start:?}",
        model.key_dates
    );
    Ok(())
}
