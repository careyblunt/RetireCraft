//! Overview's "Paths still paying" (#664): the share of simulated paths that have paid spending in every year so far,
//! under the fan. Its figures are `monte_carlo`'s counts of the paths that first ran short in each tax year, summed.

use crate::QUICK_PATHS;
use crate::overview::open_fold;
use crate::uk::{self, scrolled};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, sample};
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::UncertaintyScreen;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::overview::OverviewModel;
use retirecraft_ui::still_paying::StillPaying;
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

fn still_paying(living: f64) -> Got<(StillPaying, f64)> {
    let screen = screen(uk::session(Some(living)), PATHS);
    let model = screen.overview().ok_or("a result")?;
    let rate = model.gauge.ok_or("a share of paths that last")?.success_rate;
    Ok((model.still_paying.ok_or("the paths still paying")?, rate))
}

#[test]
fn the_share_never_rises_and_ends_at_the_share_of_paths_that_last() -> Got<()> {
    let (still, rate) = still_paying(STRETCHED)?;
    assert!(still.failed() > 0, "the stretched household has paths that run short");
    let shares = still.shares();
    assert!(
        shares.windows(2).all(|w| w[1] <= w[0]),
        "a path that ran short is never counted as paying again: {shares:?}"
    );
    assert!(shares.first().is_some_and(|s| *s <= 1.0) && shares.iter().all(|s| (0.0..=1.0).contains(s)));
    let last = shares.last().copied().ok_or("a last year")?;
    assert!((last - rate).abs() < 1e-9, "it ends at the success share: {last} against {rate}");
    Ok(())
}

#[test]
fn each_step_is_that_year_s_count_of_paths_that_first_ran_short() -> Got<()> {
    let (still, _) = still_paying(STRETCHED)?;
    let paths = f64::from(still.paths);
    let mut before = 1.0;
    for (i, year) in still.years.iter().enumerate() {
        let share = still.share(i).ok_or("a share")?;
        let step = before - share;
        assert!((step - f64::from(year.first_short) / paths).abs() < 1e-9, "{}: the step is its count", year.label);
        assert_eq!(year.paying, still.paths - year.ran_short, "{}", year.label);
        before = share;
    }
    let first_short: u32 = still.years.iter().map(|y| y.first_short).sum();
    assert_eq!(first_short, still.failed());
    Ok(())
}

#[test]
fn the_counts_are_the_ones_uncertainty_shows() -> Got<()> {
    let session = uk::session(Some(STRETCHED));
    let (still, _) = {
        let overview = screen(session.clone(), PATHS).overview().ok_or("a result")?;
        (overview.still_paying.ok_or("the paths still paying")?, ())
    };
    set_lang(craft::i18n::Lang::EN);
    let mut uncertainty = UncertaintyScreen::new(session, uk::ID, sample::SCENARIO, None);
    uncertainty.set_paths(PATHS);
    uncertainty.wait();
    let depletion = uncertainty.model().and_then(|m| m.depletion).ok_or("Uncertainty's counts")?;
    assert_eq!(depletion.failed, still.failed(), "the same paths ran short");
    for bin in &depletion.bins {
        let year = still.years.iter().find(|y| y.label == bin.tax_year).ok_or("the tax year is on the chart")?;
        assert_eq!(year.first_short, bin.paths, "{}", bin.tax_year);
    }
    Ok(())
}

fn window_of(screen: ProjectionScreen) -> Fixture {
    let screen = Rc::new(RefCell::new(screen));
    let mut fixture = Fixture::new(move |ui| scrolled(ui, |ui| screen.borrow_mut().show(ui)));
    fixture.window(vec2(1280.0, 1800.0)).idle(4);
    fixture
}

fn names(fixture: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|key| tree.name_of(key).map(str::to_owned)).collect()
}

fn texts(fixture: &Fixture) -> Vec<String> {
    fixture.texts().iter().map(|t| t.text.clone()).collect()
}

#[test]
fn the_chart_is_named_by_its_heading_and_the_readout_says_the_counts_of_the_year_the_slider_is_on() -> Got<()> {
    let screen = screen(uk::session(Some(STRETCHED)), PATHS);
    let still = screen.overview().and_then(|m| m.still_paying).ok_or("the paths still paying")?;
    let mut window = window_of(screen);
    let images = names(&window, AccessRole::Image);
    assert!(images.iter().any(|n| n.starts_with("Paths still paying: Chart from tax year")), "{images:?}");
    let readout = still.readout(0);
    assert!(readout.starts_with("By ") && readout.contains(" had run short; "), "{readout}");
    assert!(texts(&window).contains(&readout), "the readout is on the screen: {readout}");
    // The slider moves the year, and the readout follows it; the slider says it too, for a screen reader (rule 21).
    let on_slider = |window: &Fixture| {
        let tree = window.tree();
        let key = tree.focused_key();
        tree.name_of(key).is_some_and(|n| n.starts_with("Tax year"))
    };
    for _ in 0..120 {
        if on_slider(&window) {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    assert!(on_slider(&window), "the keyboard reaches the year slider");
    for _ in 0..5 {
        window.key(Key::ArrowRight, Modifiers::NONE).idle(2);
    }
    let later = still.readout(5);
    assert_ne!(later, readout, "a later year says other counts");
    assert!(texts(&window).contains(&later), "the readout follows the slider: {later}");
    let bars_later = still.first_short_readout(5);
    assert!(texts(&window).contains(&bars_later), "and so does the bars': {bars_later}");
    let values: Vec<String> = {
        let tree = window.tree();
        tree.with_role(Role::Node(AccessRole::Slider))
            .into_iter()
            .filter_map(|k| tree.value_of(k).map(str::to_owned))
            .collect()
    };
    assert!(
        values.iter().any(|v| v.contains(&later) && v.contains(&bars_later)),
        "the slider's value says both: {values:?}"
    );
    let headings = names(&window, AccessRole::Heading);
    assert!(headings.iter().any(|h| h == "Paths still paying"), "{headings:?}");
    Ok(())
}

#[test]
fn with_no_path_short_there_is_a_sentence_and_no_chart() -> Got<()> {
    let screen = screen(uk::session(Some(FRUGAL)), PATHS);
    let still = screen.overview().and_then(|m| m.still_paying).ok_or("the paths still paying")?;
    assert_eq!(still.failed(), 0);
    let window = window_of(screen);
    let images = names(&window, AccessRole::Image);
    assert!(!images.iter().any(|n| n.starts_with("Paths still paying")), "no flat line: {images:?}");
    assert!(!images.iter().any(|n| n.starts_with("When paths first ran short")), "and no bars: {images:?}");
    assert!(!names(&window, AccessRole::Heading).iter().any(|h| h == "When paths first ran short"), "nor their panel");
    let said = format!("None of the {PATHS} simulated paths ran short, so every one paid spending in every year.");
    assert!(texts(&window).contains(&said), "{said}");
    Ok(())
}

#[test]
fn a_what_if_result_says_why_it_has_no_chart() -> Got<()> {
    let (_dir, model, edits) = crate::overview::what_if_shell()?;
    let mut screen = ProjectionScreen::hosted(model.session().clone(), uk::ID, sample::SCENARIO, Some(edits));
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    let model = screen.overview().ok_or("a result")?;
    assert!(model.what_if && model.still_paying.is_none(), "what_if has no diagnostics, and none are made up");
    let window = window_of(screen);
    let said = "Not shown for a what-if result yet: what-if gives the share of paths that last, but not the tax year each path that ran short first did so in.";
    assert!(texts(&window).iter().any(|t| t == said), "{:?}", texts(&window));
    assert!(!names(&window, AccessRole::Image).iter().any(|n| n.starts_with("Paths still paying")));
    Ok(())
}

#[test]
fn a_result_without_diagnostics_gives_none() -> Got<()> {
    let output = screen(uk::session(Some(STRETCHED)), QUICK_PATHS).output().cloned().ok_or("a result")?;
    let model = OverviewModel::of(&output, None, false);
    assert!(model.gauge.is_some() && model.still_paying.is_none());
    Ok(())
}

#[test]
fn the_figures_and_disclaimer_are_inside_about_this_chart_which_starts_closed() -> Got<()> {
    let mut window = window_of(screen(uk::session(Some(STRETCHED)), QUICK_PATHS));
    assert_eq!(crate::overview::expanded(&window, "About this chart"), Some(false), "it starts closed");
    assert!(!texts(&window).iter().any(|t| t.contains("not advice")), "the disclaimer is inside it");
    open_fold(&mut window, "About this chart");
    assert!(texts(&window).iter().any(|t| t.contains("not advice")), "and shows once it is open (R18)");
    Ok(())
}

#[test]
fn the_bars_are_uncertainty_s_counts_a_bar_for_each_year_and_their_name_says_the_busiest_year() -> Got<()> {
    let session = uk::session(Some(STRETCHED));
    let screen = screen(session.clone(), PATHS);
    let still = screen.overview().and_then(|m| m.still_paying).ok_or("the paths still paying")?;
    let window = window_of(screen);
    set_lang(craft::i18n::Lang::EN);
    let mut uncertainty = UncertaintyScreen::new(session, uk::ID, sample::SCENARIO, None);
    uncertainty.set_paths(PATHS);
    uncertainty.wait();
    let depletion = uncertainty.model().and_then(|m| m.depletion).ok_or("Uncertainty's counts")?;
    let bars: u32 = still.years.iter().map(|y| y.first_short).sum();
    assert_eq!(bars, depletion.failed, "the bars add up to the paths that ran short");
    for bin in &depletion.bins {
        let at = still.years.iter().position(|y| y.label == bin.tax_year).ok_or("the year is on the axis")?;
        let said = still.first_short_readout(at);
        assert_eq!(still.years[at].first_short, bin.paths, "{}", bin.tax_year);
        assert!(said.starts_with(&retirecraft_ui::format::integer(u64::from(bin.paths))), "{}: {said}", bin.tax_year);
        assert!(said.contains(&bin.tax_year) && said.contains(&bin.ages), "{said}");
    }
    let busiest = depletion.fullest().and_then(|i| depletion.bins.get(i)).ok_or("a busiest year")?;
    let images = names(&window, AccessRole::Image);
    let wanted = format!("the most paths first ran short in {}, {} of them", busiest.tax_year, busiest.paths);
    assert!(
        images.iter().any(|n| n.starts_with("When paths first ran short: ") && n.contains(&wanted)),
        "{wanted} in {images:?}"
    );
    Ok(())
}
