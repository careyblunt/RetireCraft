//! Overview's fan of spendable money (#666, epic #669): the accounts' balance across the simulated paths, its bands down
//! to the 2nd percentile, the readout for a year, and the switch between today's money and the money of each year.
//! Its figures are `monte_carlo`'s own (`bands[].accounts`, `at_zero`, `deflator_end`).

use crate::QUICK_PATHS;
use crate::accounts::{focused_name, said_after, tab_to};
use crate::uk::{self, scrolled};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_money::Style;
use retirecraft_ops::analysis::MONTE_CARLO;
use retirecraft_ops::{Session, sample};
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::format::{integer, money};
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::shell::results::read;
use retirecraft_ui::spendable::{FanView, Spendable};
use retirecraft_ui::uncertainty::MonteCarloOut;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// Living costs the UK household's savings can't always carry, so some simulated paths run short.
const STRETCHED: f64 = 48_000.0;

/// Living costs the UK household's savings carry on every simulated path.
const FRUGAL: f64 = 8_000.0;

const PATHS: u32 = 200;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

fn screen(session: Session, paths: u32) -> ProjectionScreen {
    set_lang(craft::i18n::Lang::EN);
    let mut screen = ProjectionScreen::new(session, uk::ID, sample::SCENARIO);
    screen.set_paths(paths);
    screen.wait();
    screen
}

fn spendable(screen: &ProjectionScreen) -> Got<Spendable> {
    Ok(screen.overview().and_then(|m| m.spendable).ok_or("the accounts' balance of the run")?)
}

fn monte_carlo(session: &Session) -> Got<MonteCarloOut> {
    let args = json!({ "household": uk::ID, "scenario": sample::SCENARIO, "paths": PATHS });
    Ok(retirecraft_ops::call(session, MONTE_CARLO, args).and_then(read::<MonteCarloOut>)?)
}

fn window_of(screen: ProjectionScreen) -> (Fixture, Rc<RefCell<ProjectionScreen>>) {
    let screen = Rc::new(RefCell::new(screen));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    fixture.window(vec2(1280.0, 1800.0)).idle(4);
    (fixture, screen)
}

fn names(fixture: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

fn texts(fixture: &Fixture) -> Vec<String> {
    fixture.texts().iter().map(|t| t.text.clone()).collect()
}

fn chart_name(fixture: &Fixture) -> Option<String> {
    names(fixture, AccessRole::Image).into_iter().find(|n| n.starts_with("Spendable money: accounts, without"))
}

#[test]
fn each_band_is_the_results_percentiles_of_the_accounts_balance_and_they_nest() -> Got<()> {
    let session = uk::session(Some(STRETCHED));
    let spendable = spendable(&screen(session.clone(), PATHS))?;
    let op = monte_carlo(&session)?;
    assert_eq!(spendable.years.len(), op.result.bands.len(), "a year for each of the result's");
    assert_eq!(spendable.paths, op.result.paths);
    for (i, band) in op.result.bands.iter().enumerate() {
        let got = spendable.figures(i, op.result.real).ok_or("a year's figures")?;
        let a = &band.accounts;
        assert_eq!(
            (got.p2, got.p10, got.p25, got.p50, got.p75, got.p90, got.p98, got.at_zero),
            (a.p2, a.p10, a.p25, a.p50, a.p75, a.p90, a.p98, band.at_zero),
            "{}",
            band.band.label
        );
        assert!(
            got.p2 <= got.p10 && got.p10 <= got.p25 && got.p25 <= got.p50 && got.p50 <= got.p75,
            "the bands nest in {}",
            band.band.label
        );
        assert!(got.p75 <= got.p90 && got.p90 <= got.p98, "and the upper edges in {}", band.band.label);
    }
    Ok(())
}

#[test]
fn a_plan_where_paths_run_short_has_its_lower_bands_at_zero_in_the_years_they_are() -> Got<()> {
    let screen = screen(uk::session(Some(STRETCHED)), PATHS);
    let spendable = spendable(&screen)?;
    let paths = f64::from(spendable.paths);
    let (mut low_edge_at_zero, mut seen) = (false, false);
    for (i, year) in spendable.years.iter().enumerate() {
        let f = spendable.figures(i, screen.output().is_none_or(|o| o.real)).ok_or("figures")?;
        let share = f64::from(year.at_zero) / paths;
        seen |= year.at_zero > 0;
        // A path at zero is below half a unit, which is what rounds to 0: the band's edge is there once that many paths are.
        if share >= 0.02 {
            low_edge_at_zero = true;
            assert!(f.p2 < 0.5, "{}: {} paths at zero, yet the 2nd percentile is {}", year.label, year.at_zero, f.p2);
        }
        if share >= 0.10 {
            assert!(f.p10 < 0.5, "{}: the 10th percentile is {}", year.label, f.p10);
        }
        if share < 0.02 {
            assert!(f.p2 >= 0.0, "{}: a balance is never below zero", year.label);
        }
    }
    assert!(seen && low_edge_at_zero, "the stretched plan has years with paths at zero");
    // At zero is never undone by a later year for a plan nobody tops up, so the count does not fall at the end.
    let first = spendable.years.iter().map(|y| y.at_zero).max().unwrap_or(0);
    assert!(spendable.years.last().is_some_and(|y| y.at_zero > 0 && y.at_zero <= first));
    Ok(())
}

#[test]
fn a_plan_no_path_runs_short_in_has_none_at_zero() -> Got<()> {
    let screen = screen(uk::session(Some(FRUGAL)), PATHS);
    let spendable = spendable(&screen)?;
    assert!(spendable.years.iter().all(|y| y.at_zero == 0), "no path is at zero");
    let real = screen.output().is_none_or(|o| o.real);
    assert!(
        (0..spendable.years.len()).all(|i| spendable.figures(i, real).is_some_and(|f| f.p2 > 0.5)),
        "and even the 2nd percentile has money"
    );
    Ok(())
}

#[test]
fn the_other_basis_is_each_years_figure_times_its_deflator_and_starts_no_run() -> Got<()> {
    let mut screen = screen(uk::session(Some(STRETCHED)), PATHS);
    let plan_real = screen.output().map(|o| o.real).ok_or("a result")?;
    assert_eq!(screen.basis_real(), Some(plan_real), "the switch starts at the plan's own basis");
    let spendable = spendable(&screen)?;
    let runs = screen.runs();
    let mut moved = false;
    for (i, year) in spendable.years.iter().enumerate() {
        let (held, other) = (spendable.figures(i, plan_real), spendable.figures(i, !plan_real));
        let (held, other) = (held.ok_or("held")?, other.ok_or("other")?);
        let (real, nominal) = if plan_real { (held, other) } else { (other, held) };
        let d = year.deflator_end;
        assert!(d > 0.0, "{}: prices at the year's end are a positive multiple of the start's", year.label);
        for (r, n) in [(real.p2, nominal.p2), (real.p10, nominal.p10), (real.p50, nominal.p50), (real.p98, nominal.p98)]
        {
            assert!((n - r * d).abs() <= 1e-9 * n.abs().max(1.0), "{}: {n} is {r} times {d}", year.label);
        }
        assert_eq!(real.at_zero, nominal.at_zero, "a count of paths does not change with the money");
        moved |= (d - 1.0).abs() > 1e-9 && nominal.p50 != real.p50;
    }
    assert!(moved, "a year's prices differ from the start's, so the two bases differ");
    screen.set_basis_real(!plan_real);
    assert_eq!(screen.basis_real(), Some(!plan_real));
    assert_eq!(screen.runs(), runs, "choosing a basis runs nothing");
    assert!(!screen.running());
    Ok(())
}

#[test]
fn the_fan_is_named_by_its_heading_and_the_readout_says_the_year_s_percentiles_and_paths_at_zero() -> Got<()> {
    let screen = screen(uk::session(Some(STRETCHED)), PATHS);
    let spendable = spendable(&screen)?;
    let output = screen.output().cloned().ok_or("a result")?;
    let (window, _screen) = window_of(screen);
    let headings = names(&window, AccessRole::Heading);
    assert!(headings.iter().any(|h| h == "Spendable money: accounts, without your home or debts"), "{headings:?}");
    assert!(!headings.iter().any(|h| h.starts_with("Net worth, ")), "net worth is behind the switch: {headings:?}");
    let name = chart_name(&window).ok_or("the chart is named by its heading")?;
    let last = spendable.years.len() - 1;
    let end = spendable.figures(last, output.real).ok_or("the last year")?;
    let cur = |v: f64| money(&output.currency, v, Style::NoMinor);
    for part in [cur(end.p2), cur(end.p10), cur(end.p50), cur(end.p90), cur(end.p98)] {
        assert!(name.contains(&part), "the chart's name says {part}: {name}");
    }
    assert!(name.contains("at zero"), "and how many are at zero: {name}");
    // The year the slider is on is the first.
    let first = spendable.figures(0, output.real).ok_or("the first year")?;
    let readout = texts(&window)
        .into_iter()
        .find(|t| t.starts_with("Tax year ") && t.contains("Spendable money"))
        .ok_or("the readout")?;
    for (figure, said) in [
        (first.p2, "at the 2nd percentile"),
        (first.p10, "at the 10th"),
        (first.p50, "at the median"),
        (first.p90, "at the 90th"),
        (first.p98, "at the 98th"),
    ] {
        assert!(readout.contains(&format!("{} {said}", cur(figure))), "{said}: {readout}");
    }
    let zero = format!("{} of {} paths are at zero.", integer(u64::from(first.at_zero)), integer(u64::from(PATHS)));
    assert!(readout.contains(&zero), "{zero}: {readout}");
    Ok(())
}

#[test]
fn the_paths_still_paying_line_and_the_first_shortfall_bars_stay_under_the_fan() -> Got<()> {
    let (window, _) = window_of(screen(uk::session(Some(STRETCHED)), PATHS));
    let tree = window.tree();
    // Where each chart's top is on the screen: the tree does not list its nodes in the order they are drawn.
    let top = |start: &str| {
        tree.with_role(Role::Node(AccessRole::Image))
            .into_iter()
            .filter(|key| tree.name_of(*key).is_some_and(|n| n.starts_with(start)))
            .find_map(|key| tree.bounds_of(key))
            .map(|b| b.top())
    };
    let (fan, bars, line) = (top("Spendable money"), top("When paths first ran short"), top("Paths still paying"));
    let (Some(fan), Some(bars), Some(line)) = (fan, bars, line) else { return Err("the three charts".into()) };
    assert!(fan < bars && bars < line, "the fan, then the bars, then the line: {fan} {bars} {line}");
    Ok(())
}

#[test]
fn the_choice_of_fan_and_of_basis_are_reached_by_keyboard_keep_the_focus_and_are_announced() -> Got<()> {
    let screen = screen(uk::session(Some(STRETCHED)), PATHS);
    let plan_real = screen.output().map(|o| o.real).ok_or("a result")?;
    let (mut window, shown) = window_of(screen);
    let runs = shown.borrow().runs();
    let before = chart_name(&window).ok_or("the chart")?;
    let reached = tab_to(&mut window, "Amounts shown in");
    assert!(focused_name(&window).starts_with("Amounts shown in"), "Tab reaches the basis switch: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    // Today's money is the list's first entry and the money of each year its second: a step toward the other one.
    let (toward, now, word) = if plan_real {
        (Key::ArrowDown, false, "Amounts shown in the money of each year.")
    } else {
        (Key::ArrowUp, true, "Amounts shown in today's money.")
    };
    let said = said_after(&mut window, 4, |window| {
        window.key(toward, Modifiers::NONE).idle(2);
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert_eq!(shown.borrow().basis_real(), Some(now), "the other basis is chosen");
    assert!(said.iter().any(|s| s == word), "announced: {said:?}");
    let after = chart_name(&window).ok_or("the chart")?;
    assert_ne!(after, before, "the chart's name says the new figures");
    assert!(focused_name(&window).starts_with("Amounts shown in"), "the focus stays on the switch");
    assert_eq!(shown.borrow().runs(), runs, "nothing ran");
    let reached = tab_to(&mut window, "Chart shows");
    assert!(focused_name(&window).starts_with("Chart shows"), "Tab reaches the choice of fan: {reached:?}");
    Ok(())
}

#[test]
fn net_worth_is_still_there_behind_the_choice_of_fan_with_its_single_path() -> Got<()> {
    let mut screen = screen(uk::session(Some(STRETCHED)), PATHS);
    screen.set_fan_view(FanView::NetWorth);
    let (window, _) = window_of(screen);
    let headings = names(&window, AccessRole::Heading);
    assert!(headings.iter().any(|h| h.starts_with("Net worth, ")), "{headings:?}");
    assert!(!headings.iter().any(|h| h.starts_with("Spendable money")), "{headings:?}");
    assert!(window.by_label("Chart shows").is_some(), "the choice is still there to go back");
    assert!(window.by_label("Amounts shown in").is_none(), "the basis switch is the spendable fan's");
    assert!(names(&window, AccessRole::Image).iter().any(|n| n.contains("one path at the plan's assumptions")));
    Ok(())
}

#[test]
fn a_what_if_result_says_it_has_no_fan_of_spendable_money_and_shows_net_worth() -> Got<()> {
    let (_dir, model, edits) = crate::overview::what_if_shell()?;
    let mut screen = ProjectionScreen::hosted(model.session().clone(), uk::ID, sample::SCENARIO, Some(edits));
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    assert!(screen.overview().is_some_and(|m| m.what_if && m.spendable.is_none()), "none is made up");
    let (window, _) = window_of(screen);
    let said = "Spendable money is not shown for a what-if result yet: what-if gives net worth's bands, not the accounts' balance.";
    assert!(texts(&window).iter().any(|t| t == said), "{:?}", texts(&window));
    assert!(names(&window, AccessRole::Heading).iter().any(|h| h.starts_with("Net worth, ")));
    Ok(())
}

#[test]
fn each_fan_has_its_numbers_as_a_table_with_the_heading_and_basis_in_its_name() -> Got<()> {
    for (view, start) in [
        (FanView::Spendable, "Spendable money: accounts, without your home or debts, in "),
        (FanView::NetWorth, "Net worth, in "),
    ] {
        let mut screen = screen(uk::session(Some(STRETCHED)), QUICK_PATHS);
        screen.set_fan_view(view);
        screen.set_table(true);
        let (window, _) = window_of(screen);
        let tables = names(&window, AccessRole::Table);
        assert!(tables.iter().any(|n| n.starts_with(start) && n.ends_with(", as a table")), "{view:?}: {tables:?}");
    }
    Ok(())
}
