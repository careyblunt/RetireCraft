//! The Spending rule hub on Spending's second tab (docs/ui-style-guide.md §2, #509): the headline, the sustainable
//! spending beside the plan's own, and the cuts chart, with "About this chart" under it, then the "Set the spending
//! rule" and "Change the sustainable spending search" tiles, and nothing else.

use crate::accounts::{Got, focused_name, tab_to, uk_shell, window_over};
use crate::hub::{hub_parts_of, screen_parts, tiles_at_least_the_grid_s_width};
use crate::outline::{deeper_inside, headings_in_order};
use crate::scenarios::add_backwards_conversion;
use crate::spending::{RULE_TILE, SEARCH_TILE, add_discretionary, landed, polled_until, quick_shell, screen};
use crate::spending::{drawn_until, turn_on_guardrail};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ui::screens::rule_hub::{cuts_series_names, headline};
use retirecraft_ui::screens::spending_run::Settings;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View};
use std::cell::RefCell;
use std::rc::Rc;

/// The start of the output's title, which names it before the plan.
const OUTPUT: &str = "Sustainable spending and spending cuts in";
/// The start of the name of the cuts chart's "Show as table" toggle.
const SHOW_TABLE: &str = "Show as table: Sustainable spending and spending cuts";
/// The start of the name of the cuts chart's slider.
const SLIDER: &str = "Tax year on the cuts chart";
/// The fold under the chart.
const ABOUT: &str = "About this chart";
/// The first header of the table at each share of paths, which "About this chart" holds.
const TABLE_HEADER: &str = "Share of paths asked for";

/// The hub's output, the chart's panel, and its two tiles.
fn hub(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, OUTPUT, &[RULE_TILE, SEARCH_TILE])
}

/// The texts the window shows.
fn shown(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

/// The names of the nodes of `role` the window shows.
fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// Spending rule over the UK sample, after `prepare` has changed the shell, the run landed before it is drawn and its
/// toasts taken unshown.
fn settled_with(prepare: impl FnOnce(&mut ShellModel)) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = quick_shell()?;
    model.apply(Intent::Show(View::SpendingRule));
    prepare(&mut model);
    assert!(polled_until(&mut model, landed), "the run lands");
    model.take_toasts();
    let (mut window, shell) = window_over(model, View::SpendingRule);
    window.idle(4);
    Ok((dir, window, shell))
}

/// Spending rule over the UK sample as it is: no spending rule.
fn settled() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    settled_with(|_| {})
}

/// A discretionary expense and a guardrail that cuts it, as a user sets them in their tasks.
fn with_guardrail(model: &mut ShellModel) {
    let mut screen = screen(model);
    add_discretionary(&mut screen, model, "Holidays", 8_000.0);
    turn_on_guardrail(&mut screen, model);
}

/// Whether a text the window shows starts the way the headline's sustainable figure does, or the plan's own does.
fn shows_a_figure(window: &Fixture) -> bool {
    shown(window).iter().any(|t| {
        (t.starts_with("At ") && t.contains("simulated paths last")) || t.starts_with("The plan's own spending")
    })
}

#[test]
fn the_hub_holds_its_output_then_its_two_tiles_and_nothing_else() -> Got<()> {
    let (_dir, window, _shell) = settled()?;
    let (output, tiles) = hub(&window)?;
    assert_eq!(tiles.len(), 2, "both tiles are drawn: {tiles:?}");
    assert!(tiles.iter().all(|(_, tile)| tile.top() >= output.bottom()), "the tiles are under the output");
    let parts = screen_parts(&window, "Spending rule")?;
    let label = Some(Role::Node(AccessRole::Label));
    let group = Some(Role::Node(AccessRole::Group));
    // The pair's tabs and the screen's own heading, then its notices, which are text alone, then the output and the
    // two tiles: no heading over the tiles, no list, and no form.
    let frame = |(role, name): &&(Option<Role>, String)| {
        (*role == Some(Role::Node(AccessRole::TabList)) && name == "Spending views")
            || (*role == Some(Role::Node(AccessRole::Heading)) && name == "Spending rule")
    };
    let mut rest = parts.iter().skip_while(frame);
    let after_notices: Vec<&(Option<Role>, String)> = rest.by_ref().skip_while(|(role, _)| *role == label).collect();
    let listed: Vec<String> = after_notices.iter().map(|(role, name)| format!("{role:?} {name}")).collect();
    assert_eq!(after_notices.len(), 3, "the output and the two tiles, and nothing else: {listed:?}");
    assert!(after_notices.iter().all(|(role, _)| *role == group), "each a group: {listed:?}");
    assert!(after_notices.first().is_some_and(|(_, n)| n.starts_with(OUTPUT)), "the output first: {listed:?}");
    assert!(after_notices.get(1).is_some_and(|(_, n)| n == RULE_TILE), "then the rule's tile: {listed:?}");
    assert!(after_notices.get(2).is_some_and(|(_, n)| n == SEARCH_TILE), "then the search's: {listed:?}");
    Ok(())
}

#[test]
fn the_headline_gives_the_sustainable_spending_beside_the_plan_s_own_as_the_run_found_them() -> Got<()> {
    let (_dir, window, shell) = settled()?;
    let results = shell.borrow_mut().model.spending().and_then(|r| r.model()).ok_or("a result")?;
    let [chosen, own] = headline(&results);
    let texts = shown(&window);
    let at = |line: &str| texts.iter().position(|t| t == line);
    let (Some(chosen_at), Some(own_at)) = (at(&chosen), at(&own)) else {
        return Err(format!("the headline says {chosen:?} and {own:?}: {texts:?}").into());
    };
    assert!(chosen_at < own_at, "the level at the share chosen, then the plan's own beside it: {texts:?}");
    // In the words of docs/07 §7.10, each with the share of paths that last at it, and nothing judged (R17).
    for line in [&chosen, &own] {
        assert!(line.contains("simulated paths last to the end of the plan"), "{line}");
        assert!(!line.to_lowercase().contains("safe"), "never \"safely\": {line}");
    }
    // The table at each share of paths is in the fold, closed at first: only the headline is in view.
    assert!(!texts.iter().any(|t| t == TABLE_HEADER), "the table waits in About this chart: {texts:?}");
    Ok(())
}

#[test]
fn before_the_run_gives_a_result_no_figure_is_shown_and_its_progress_is() -> Got<()> {
    // The default share and paths, so the first run is still going while the window is read.
    let (_dir, model) = uk_shell()?;
    let (mut window, shell) = window_over(model, View::SpendingRule);
    window.idle(1);
    let going = shell.borrow_mut().model.spending().is_some_and(|r| r.running() && r.landed().is_none());
    assert!(going, "the first run is going");
    let texts = shown(&window);
    let steps = ["Projecting the single path", "Reading the cuts", "Running the simulated paths", "Searching for the"];
    assert!(texts.iter().any(|t| steps.iter().any(|s| t.starts_with(s))), "how far it has gone: {texts:?}");
    assert!(!shows_a_figure(&window), "no figure is made up before the run gives one: {texts:?}");
    let (output, tiles) = hub(&window)?;
    assert!(tiles.iter().all(|(_, tile)| tile.top() >= output.bottom()), "the run's state holds the output's place");
    shell.borrow_mut().model.apply(Intent::CancelRun);
    assert!(drawn_until(&mut window, &shell, |m| m.spending().is_some_and(|r| !r.running())), "it stops");
    window.idle(2);
    assert!(!shows_a_figure(&window), "nor once it was cancelled: {:?}", shown(&window));
    assert!(window.by_label("Run again").is_some(), "which offers Run again");
    Ok(())
}

#[test]
fn with_no_rule_there_is_no_line_of_cuts_and_the_headline_says_why() -> Got<()> {
    let (_dir, window, _shell) = settled()?;
    let images = names_of(&window, AccessRole::Image);
    assert!(!images.iter().any(|n| n.starts_with(OUTPUT)), "no picture of cuts never made: {images:?}");
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t.starts_with("No spending rule is set")), "the headline says why: {texts:?}");
    assert!(
        !texts.iter().any(|t| t.starts_with("Nothing is recorded yet")),
        "and the panel does not say it again: {texts:?}"
    );
    Ok(())
}

#[test]
fn about_this_chart_holds_the_paths_summary_and_the_table_and_the_warnings_are_counted_outside_it() -> Got<()> {
    let (_dir, mut window, shell) = settled_with(|model| {
        with_guardrail(model);
        add_backwards_conversion(model);
    })?;
    let warnings = shell.borrow_mut().model.spending().map(|r| r.warnings().len()).unwrap_or_default();
    assert!(warnings > 0, "the run warns");
    let texts = shown(&window);
    let counted = texts.iter().any(|t| t.ends_with("see About this chart.") && t.contains("warning"));
    assert!(counted, "the warnings are counted outside the fold: {texts:?}");
    let summary =
        |texts: &[String]| texts.iter().any(|t| t.starts_with("Of ") && t.contains("last to the end of the plan"));
    assert!(!summary(&texts) && !texts.iter().any(|t| t == TABLE_HEADER), "the fold starts closed: {texts:?}");
    let reached = tab_to(&mut window, ABOUT);
    assert!(focused_name(&window).starts_with(ABOUT), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    // Tall enough that all the fold holds is in view, and so read.
    window.window(vec2(1280.0, 3000.0)).idle(4);
    let texts = shown(&window);
    assert!(summary(&texts), "the paths summary is in the fold: {texts:?}");
    assert!(texts.iter().any(|t| t == TABLE_HEADER), "and the table at each share of paths: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Each tax year's cut is a share")), "and how to read a cut");
    assert!(texts.iter().any(|t| t.contains("warnings from the run") || t.contains("warning from the run")));
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn the_cuts_chart_has_a_line_for_the_single_path_and_one_for_the_simulated_paths_each_named_in_words() -> Got<()> {
    let (_dir, mut window, _shell) = settled_with(with_guardrail)?;
    let [single, simulated] = cuts_series_names();
    let images = names_of(&window, AccessRole::Image);
    let chart = images.iter().find(|n| n.starts_with(OUTPUT)).ok_or(format!("the chart is drawn: {images:?}"))?;
    for line in [single, simulated] {
        assert!(chart.contains(&format!("{line} from")), "its name sums up {line}: {chart}");
    }
    let sliders = names_of(&window, AccessRole::Slider);
    assert!(sliders.iter().any(|n| n.starts_with(SLIDER)), "a readout: {sliders:?}");
    let readout = shown(&window).into_iter().find(|t| t.contains(single) && t.contains(simulated));
    assert!(readout.is_some(), "which reads out both lines' shares: {:?}", shown(&window));
    let reached = tab_to(&mut window, SHOW_TABLE);
    assert!(focused_name(&window).starts_with(SHOW_TABLE), "Tab reaches the table's toggle: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t == single) && texts.iter().any(|t| t == simulated), "a column each: {texts:?}");
    Ok(())
}

#[test]
fn the_keyboard_goes_through_the_output_then_the_two_tiles() -> Got<()> {
    let (_dir, mut window, _shell) = settled_with(with_guardrail)?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let (output, _) = hub(&window)?;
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
    let on_output: Vec<usize> =
        landed.iter().enumerate().filter(|(_, (_, rect))| output.contains_rect(*rect)).map(|(at, _)| at).collect();
    let (Some(first), Some(last)) = (on_output.first(), on_output.last()) else {
        return Err(format!("Tab reaches the output: {names:?}").into());
    };
    let at = |tile: &str| landed.iter().position(|(name, _)| name.starts_with(tile));
    let (Some(rule), Some(search)) = (at(RULE_TILE), at(SEARCH_TILE)) else {
        return Err(format!("Tab reaches both tiles: {names:?}").into());
    };
    assert!(on_output.windows(2).all(|p| p[1] == p[0] + 1), "the output's stops come together: {names:?}");
    assert!(*first < rule && *last < rule && rule < search, "the output, then the tiles in order: {names:?}");
    let stops: Vec<&str> = on_output.iter().filter_map(|at| names.get(*at).copied()).collect();
    for way_in in [SLIDER, SHOW_TABLE, ABOUT] {
        assert!(stops.iter().any(|n| n.starts_with(way_in)), "{way_in} is on the output: {stops:?}");
    }
    Ok(())
}

/// The screen's region in `window`: where the content is drawn, right of the rail and above the status bar.
fn region(window: &Fixture) -> Got<Rect> {
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some("Spending rule"))
        .and_then(|k| tree.bounds_of(k))
        .ok_or("the screen's region")?;
    Ok(region)
}

/// The rail's width the project lead measured in the real app at 1920×1080: wider than the rail the tests draw.
const LEAD_S_RAIL: f32 = 318.0;

/// Asserts that both tiles are inside the screen's region of `window` at 1920×1080, and as wide as the grid promises;
/// then the same with the content as narrow as a rail of [`LEAD_S_RAIL`] leaves it, the rail drawn as it is and the
/// window narrowed by the difference, its height unchanged. The window is left at 1920×1080.
#[track_caller]
fn tiles_in_view(window: &mut Fixture, case: &str) -> Got<()> {
    let rail = region(window)?.left();
    for width in [1920.0, 1920.0 - (LEAD_S_RAIL - rail).max(0.0)] {
        window.window(vec2(width, 1080.0)).idle(4);
        let (_, tiles) = hub(window)?;
        assert_eq!(tiles.len(), 2, "{case} at {width}: both tiles are drawn: {tiles:?}");
        let region = region(window)?;
        // In view means inside the screen's own region, above the status bar, not merely inside the window.
        assert!(region.bottom() < 1080.0, "the region ends above the status bar: {region:?}");
        for (name, tile) in &tiles {
            assert!(
                tile.bottom() <= region.bottom() && tile.right() <= region.right(),
                "{case} at {width}: {name} {tile:?} {region:?} {:?}",
                shown(window)
            );
        }
        tiles_at_least_the_grid_s_width(window, &tiles);
    }
    window.window(vec2(1920.0, 1080.0)).idle(4);
    Ok(())
}

#[test]
fn the_tiles_are_in_view_at_1920_by_1080_with_a_run_going_or_a_what_if_notice() -> Got<()> {
    // The tallest output: a guardrail's two lines and its warnings counted, with the real rail and the real layout.
    let (_dir, mut window, shell) = settled_with(|model| {
        with_guardrail(model);
        add_backwards_conversion(model);
    })?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    tiles_in_view(&mut window, "settled")?;

    // A run going over the last result: its progress line, its bar and "Updating" sit over the output.
    shell.borrow_mut().model.set_spending_settings(Settings { paths: None, ..Settings::default() });
    window.idle(2);
    let going = shell.borrow_mut().model.spending().is_some_and(|r| r.running() && r.landed().is_some());
    assert!(going, "a run is going over the last result");
    let progress = names_of(&window, AccessRole::ProgressIndicator);
    assert!(!progress.is_empty() || shown(&window).iter().any(|t| t.starts_with("Updating")), "it shows");
    tiles_in_view(&mut window, "with a run going")?;
    shell.borrow_mut().model.apply(Intent::CancelRun);
    assert!(drawn_until(&mut window, &shell, |m| m.spending().is_some_and(|r| !r.running())), "it stops");

    // The what-if mode with a held edit: its notice over the output, and the result labelled as the copy's.
    {
        let model = &mut shell.borrow_mut().model;
        model.set_spending_settings(Settings { paths: Some(crate::spending::PATHS), ..Settings::default() });
        model.apply(Intent::SetWhatIf(true));
        let mut screen = screen(model);
        add_discretionary(&mut screen, model, "Boat", 20_000.0);
    }
    let copy =
        |m: &mut ShellModel| landed(m) && m.spending().and_then(|r| r.model()).is_some_and(|r| r.what_if.is_some());
    assert!(drawn_until(&mut window, &shell, copy), "the what-if run lands");
    shell.borrow_mut().model.take_toasts();
    window.idle(4);
    // The boat runs the savings out earlier, which changes what the fold warns of, so it opens on its own and says so
    // (ui-style-guide §2): that is the fold's rule, not the notice's room. It is closed again, as a user closes it.
    if shown(&window).iter().any(|t| t.ends_with("warnings from the run")) {
        let reached = tab_to(&mut window, ABOUT);
        assert!(focused_name(&window).starts_with(ABOUT), "Tab reaches the fold: {reached:?}");
        window.key(Key::Enter, Modifiers::NONE).idle(4);
    }
    let texts = shown(&window);
    let notices = texts.iter().filter(|t| t.starts_with("What-if: this screen shows")).count();
    assert_eq!(notices, 1, "the notice shows, once: {texts:?}");
    let (output, _) = hub(&window)?;
    let groups = names_of(&window, AccessRole::Group);
    let title = groups.iter().find(|n| n.starts_with(OUTPUT)).ok_or("the output")?;
    assert!(title.contains("what-if copy, not saved") && output.height() > 0.0, "labelled the copy's: {title}");
    tiles_in_view(&mut window, "with a what-if notice")?;

    // Both at once: a run going over the what-if result.
    shell.borrow_mut().model.set_spending_settings(Settings { paths: None, ..Settings::default() });
    window.idle(2);
    let going = shell.borrow_mut().model.spending().is_some_and(|r| r.running() && r.landed().is_some());
    assert!(going, "a run is going over the what-if result");
    tiles_in_view(&mut window, "with a what-if notice and a run going")?;
    shell.borrow_mut().model.apply(Intent::CancelRun);
    assert!(drawn_until(&mut window, &shell, |m| m.spending().is_some_and(|r| !r.running())), "it stops");
    Ok(())
}

#[test]
fn the_hub_s_headings_sit_inside_its_screen_and_its_output() -> Got<()> {
    // #323 for this tab: a heading inside a section is deeper than that section.
    let (_dir, mut window, _shell) = settled_with(with_guardrail)?;
    let reached = tab_to(&mut window, ABOUT);
    assert!(focused_name(&window).starts_with(ABOUT), "Tab reaches the fold: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let headings = headings_in_order(&window);
    let output = headings.iter().find(|(n, _)| n.starts_with(OUTPUT)).map(|(n, _)| n.clone()).ok_or("the output")?;
    let inside_screen = deeper_inside(&headings, "Spending rule", &[&output, RULE_TILE, SEARCH_TILE]);
    assert_eq!(inside_screen, Vec::<String>::new(), "{headings:?}");
    assert_eq!(deeper_inside(&headings, &output, &[ABOUT]), Vec::<String>::new(), "{headings:?}");
    Ok(())
}

#[test]
fn a_result_of_fewer_held_edits_than_the_screen_s_says_so_over_it() -> Got<()> {
    let (_dir, mut window, shell) = settled_with(|model| {
        model.apply(Intent::SetWhatIf(true));
        let mut screen = screen(model);
        add_discretionary(&mut screen, model, "Boat", 20_000.0);
    })?;
    let copy = "What-if: the results below are of the household with";
    let texts = shown(&window);
    assert!(
        !texts.iter().any(|t| t.starts_with(copy)),
        "with the result of every edit, the screen's notice says it: {texts:?}"
    );
    // A slow run, then a second held edit while it goes: the result shown is of the first edit alone.
    {
        let model = &mut shell.borrow_mut().model;
        model.set_spending_settings(Settings { paths: None, ..Settings::default() });
        let mut screen = screen(model);
        add_discretionary(&mut screen, model, "Car", 3_000.0);
    }
    window.idle(2);
    let going = shell.borrow_mut().model.spending().is_some_and(|r| r.running() && r.landed().is_some());
    assert!(going, "a run is going over the result of the first edit");
    let texts = shown(&window);
    let said = texts.iter().find(|t| t.starts_with(copy)).ok_or(format!("the result's notice: {texts:?}"))?;
    assert!(said.contains(" 1 held edit "), "it counts the edits the result has: {said}");
    assert!(
        texts.iter().any(|t| t.starts_with("What-if: this screen shows") && t.contains(" 2 held edits ")),
        "{texts:?}"
    );
    shell.borrow_mut().model.apply(Intent::CancelRun);
    assert!(drawn_until(&mut window, &shell, |m| m.spending().is_some_and(|r| !r.running())), "it stops");
    Ok(())
}

#[test]
fn a_tax_year_a_line_has_no_figure_for_reads_as_nothing_recorded_in_the_table_not_as_none() -> Got<()> {
    use retirecraft_ui::screens::fields::{Buffers, ChartKind, ChartParts, SeriesChart, series_chart};
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let held = buffers.clone();
    let mut window = Fixture::new(move |ui| {
        let labels = vec!["2026/27".to_owned(), "2027/28".to_owned()];
        let series = vec![("Cut".to_owned(), vec![0.1, f64::NAN])];
        let chart = SeriesChart {
            heading: "Cuts",
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency: "GBP",
            shares: true,
            point: "Tax year",
            parts: ChartParts::default(),
        };
        series_chart(ui, "cuts", &chart, &mut held.borrow_mut());
    });
    window.window(vec2(1280.0, 1200.0)).idle(3);
    let toggle = window.by_label("Show as table: Cuts").ok_or("the toggle")?;
    window.click(&toggle).idle(3);
    let texts = shown(&window);
    assert!(texts.iter().any(|t| t == "2027/28"), "the table shows: {texts:?}");
    assert!(texts.iter().any(|t| t == "nothing recorded"), "the gap says nothing is recorded: {texts:?}");
    assert!(!texts.iter().any(|t| t == "none"), "not none, which reads as no cut: {texts:?}");
    Ok(())
}
