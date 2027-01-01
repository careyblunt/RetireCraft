//! The window: what it says, what a keyboard reaches and what a screen reader hears (docs/07 §11.1, §11.5; rules 15, 21).

use crate::{RUN_TIMEOUT, region_guard, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, MouseWheelUnit, ViewportId, pos2, vec2};
use craft::keymap::Mods;
use craft::ui::contract::Role;
use craft::ui::runtime::windows::WindowHost;
use craft::ui::shell::app::ShellApp as _;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft::app::App;
use retirecraft::launch::{Launch, View};
use retirecraft::settings::open;
use retirecraft_ui::shell::key_overrides;

/// The window in `language`, drawn for a few frames.
fn window(language: &str) -> Fixture {
    let (store, report) = open(false);
    let launch = Launch { language: Some(language.to_owned()), region: Some("en-US".to_owned()), ..Launch::default() };
    let mut app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let mut fixture = Fixture::new(move |ui| app.ui(ui));
    fixture.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    fixture
}

/// The names of the labels the window shows.
fn labels(fixture: &Fixture) -> Vec<String> {
    let tree = fixture.tree();
    tree.with_role(Role::Node(AccessRole::Label))
        .into_iter()
        .filter_map(|key| tree.name_of(key).map(str::to_owned))
        .collect()
}

#[test]
fn the_start_view_says_what_is_not_built_yet_and_offers_the_sample() {
    let _region = region_guard();
    let window = window("en-US");
    let shown = labels(&window);
    assert!(shown.iter().any(|label| label.contains("later release") && label.contains("households")), "{shown:?}");
    assert!(window.by_label("Go").is_some(), "Start offers the sample");
}

#[test]
fn the_words_follow_the_language() {
    let _region = region_guard();
    let (us, gb) = (labels(&window("en-US")), labels(&window("en-GB")));
    assert_ne!(us, gb, "the same window reads differently in en-GB");
    assert!(us.iter().any(|label| label.contains("organizing")) && gb.iter().any(|label| label.contains("organising")));
}

#[test]
fn every_control_has_a_name_and_the_runtime_finds_nothing_wrong() {
    let _region = region_guard();
    let window = window("en-GB");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

/// The window with the sample household open, from Start, as a user opens it.
fn with_sample(language: &str) -> Fixture {
    let mut window = window(language);
    // The first sample is chosen to begin with, and Go opens it.
    let sample = window.by_label("Go");
    assert!(sample.is_some(), "Start offers the sample");
    if let Some(sample) = sample {
        window.click(&sample).idle(4);
    }
    window
}

fn focused_name(window: &Fixture) -> String {
    let tree = window.tree();
    tree.name_of(tree.focused_key()).unwrap_or_default().to_owned()
}

#[test]
fn the_keyboard_reaches_the_shell_and_moves_the_focus_not_only_a_highlight() {
    let _region = region_guard();
    let mut window = window("en-US");
    assert!(window.focused().is_none(), "nothing has the focus at the start");
    window.key(Key::Tab, Modifiers::NONE);
    assert!(window.focused().is_some(), "egui's own focus is on a control");
    assert!(!focused_name(&window).is_empty(), "named by its visible label");
}

#[test]
fn tab_visits_the_regions_in_the_order_the_craft_shell_draws_them() {
    let _region = region_guard();
    let mut window = with_sample("en-US");
    let mut visited: Vec<String> = Vec::new();
    for _ in 0..40 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        let name = focused_name(&window);
        // Round to the first control again: every stop is visited.
        if visited.first() == Some(&name) {
            break;
        }
        visited.push(name);
    }
    let at = |start: &str| visited.iter().position(|name| name.starts_with(start));
    // The content's first stop is the view tabs: one stop, on the tab shown, which opens on Overview.
    let (top, status, rail, content) =
        (visited.iter().position(|name| name == "Plan"), at("Figures:"), at("Households"), at("Overview"));
    assert!([top, status, rail, content].iter().all(Option::is_some), "Tab reaches every region: {visited:?}");
    // Not the reading order C9 asks for (rail, top bar, content, panel, status bar): craft-ui's AppShell draws its
    // slots top, bottom, start, end and then the body, and Tab follows the drawing. The departure is recorded in the
    // pull request; F6 does follow C9 (crates/ui-egui's tests).
    assert!(top < status && status < rail && rail < content, "Tab order {visited:?}");
}

#[test]
fn what_if_says_in_words_that_nothing_in_it_is_saved() {
    let _region = region_guard();
    let mut window = with_sample("en-US");
    // One click: the switch stays where it is when a run lands, so a click aimed at it lands on it (#301).
    let switch = window.by_label("What-if").expect("the top bar has the what-if switch");
    window.click(&switch);
    window.idle(3);
    // The what-if mode works now (#152); its banner says in words that nothing in it is saved.
    let tree = window.tree();
    let named =
        |text: &str| tree.update().nodes.iter().any(|(_, node)| node.label().is_some_and(|label| label.contains(text)));
    assert!(named("What-if: not saved"), "the banner says nothing is saved");
    assert!(!named("not available yet"), "and no longer that what-if does not work");
}

#[test]
fn a_damaged_settings_file_is_said_in_the_window_with_where_it_went() {
    let _region = region_guard();
    let folder = std::env::temp_dir().join(format!("retirecraft-shell-damaged-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(folder.join("config.toml"), "this is [not toml");
    let (store, report) = craft::settings::SettingsStore::<retirecraft::settings::Prefs>::open(
        craft::settings::Location::Dir(folder.clone()),
    );
    let moved = report
        .broken_moved_to
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let launch = Launch { language: Some("en-US".to_owned()), region: Some("en-US".to_owned()), ..Launch::default() };
    let mut app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let mut fixture = Fixture::new(move |ui| app.ui(ui));
    fixture.root(root).host(host).window(vec2(1280.0, 720.0)).idle(4);
    let shown = labels(&fixture);
    let _ = std::fs::remove_dir_all(&folder);
    assert!(!moved.is_empty());
    assert!(shown.iter().any(|label| label.contains(&moved) && label.contains("default")), "{shown:?}");
}

#[test]
fn the_sample_opens_on_overview_with_the_projection() {
    let _region = region_guard();
    let mut window = with_sample("en-US");
    // The projection runs on its own thread while the window keeps drawing.
    wait_until(RUN_TIMEOUT, || {
        if !window.tree().with_role(Role::Node(AccessRole::Image)).is_empty() {
            return true;
        }
        window.idle(1);
        false
    });
    let images = window.tree().with_role(Role::Node(AccessRole::Image));
    assert!(!images.is_empty(), "Overview shows the projection's chart");
    // The simulated paths land after the projection and add the panels above the fold, moving it: wait for them.
    let landed = |window: &Fixture| {
        let tree = window.tree();
        tree.with_role(Role::Node(AccessRole::Label))
            .into_iter()
            .chain(tree.with_role(Role::Node(AccessRole::Group)))
            .any(|key| tree.name_of(key).is_some_and(|n| n.starts_with("Simulated paths that last")))
    };
    wait_until(RUN_TIMEOUT, || {
        if landed(&window) {
            return true;
        }
        window.idle(1);
        false
    });
    window.idle(3);
    // The figures and the disclaimer (R18) are in the chart's fold (#660): closed at first, its header names the tax year.
    assert_eq!(fold_state(&window, "About this chart"), Some(false), "the fold starts closed");
    assert!(!labels(&window).iter().any(|label| label.contains("not advice")), "the disclaimer is inside it");
    let header = |window: &Fixture| {
        let tree = window.tree();
        tree.with_role(Role::Node(AccessRole::Button))
            .into_iter()
            .find(|key| tree.name_of(*key).is_some_and(|n| n.starts_with("About this chart: figures for tax year")))
    };
    let fold = header(&window).and_then(|key| window.target(key));
    assert!(fold.is_some(), "its header names the figures' tax year");
    if let Some(fold) = fold {
        window.access(craft::ui::testing::focus::AccessActionKind::Click, &fold).idle(3);
    }
    // The page is longer than the window, and a widget outside it is not on the screen: turn the page down, with the
    // wheel over the fold's own header (a chart or table under it could take the wheel), until the disclaimer is there.
    let host = WindowHost::of(window.ctx());
    for _ in 0..8 {
        if labels(&window).iter().any(|label| label.contains("not advice")) {
            break;
        }
        let tree = window.tree();
        let bounds = header(&window).and_then(|key| tree.bounds_of(key));
        let at = bounds
            .map_or(pos2(640.0, 360.0), |b| pos2(b.center().x.clamp(1.0, 1279.0), b.center().y.clamp(1.0, 719.0)));
        host.inject_wheel(ViewportId::ROOT, at, vec2(0.0, -300.0), MouseWheelUnit::Point, Mods::default());
        window.idle(3);
    }
    let seen = {
        let tree = window.tree();
        let shown: Vec<String> =
            labels(&window).into_iter().filter(|l| l.contains("advice") || l.contains("Figures")).collect();
        let fold_bounds = header(&window).and_then(|key| tree.bounds_of(key));
        format!(
            "fold expanded: {:?}; fold bounds: {fold_bounds:?}; the paths landed: {}; labels with advice or Figures: {shown:?}",
            fold_state(&window, "About this chart"),
            landed(&window)
        )
    };
    assert!(
        labels(&window).iter().any(|label| label.contains("not advice")),
        "opened, it holds the disclaimer (R18): {seen}"
    );
    // The top bar shows no title (#388): the content's heading names the view.
    let tree = window.tree();
    let headings = tree.with_role(Role::Node(AccessRole::Heading));
    let named = headings.iter().any(|key| tree.name_of(*key) == Some(View::Overview.title()));
    assert!(named, "a heading names the view");
}

#[test]
fn start_offers_every_sample_of_the_registry_by_name_and_each_one_opens() {
    let _region = region_guard();
    for sample in retirecraft_ops::sample::SAMPLES {
        let Ok(household) = sample.household() else { panic!("{} reads", sample.id) };
        let mut window = window("en-US");
        // The default build, the one released, offers the samples of every pack, the US ones included (#553).
        if sample.id == retirecraft_ops::sample::ID {
            continue;
        }
        // The sample choice offers it by name, and Go opens the one chosen.
        let Some(choice) = window.by_label("Sample") else { panic!("Start shows the sample choice") };
        window.click(&choice).idle(2);
        let item = window.by_label(&household.name);
        assert!(item.is_some(), "Start offers {}", household.name);
        let stale = labels(&window).iter().any(|label| label.contains("are not built yet"));
        assert!(!stale, "Start no longer says the samples are not built");
        if let Some(item) = item {
            window.click(&item).idle(4);
        }
        let Some(go) = window.by_label("Go") else { panic!("Start shows Go") };
        window.click(&go).idle(4);
        assert!(labels(&window).iter().any(|label| label.contains(&household.name)), "{} is open", household.name);
        assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    }
}

#[test]
fn a_region_set_on_the_settings_screen_is_saved_and_used_and_the_language_is_left_alone() {
    let _region = region_guard();
    let (mut store, report) = open(false);
    // Saved in a case the app would not write: a change to the region must not rewrite it.
    store.update(|prefs| prefs.appearance.mode = "DARK".to_owned());
    let launch = Launch { view: View::Settings, ..Launch::default() };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch)));
    let before = app.borrow().prefs().clone();
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let tag = if before.general.region == "de-DE" { "en-US" } else { "de-DE" };
    for _ in 0..200 {
        if focused_name(&window).starts_with("Region") {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(&window).starts_with("Region"), "Tab reaches the region");
    window.key(Key::A, Modifiers::COMMAND).type_text(tag).key(Key::Enter, Modifiers::NONE).idle(3);
    let after = app.borrow().prefs().clone();
    assert_eq!(after.general.region, tag, "the region is saved");
    assert_eq!(after.general.language, before.general.language, "the language is not set from it (R15)");
    assert_eq!(after.appearance.mode, "DARK", "a setting not changed is not written, not even normalised");
    assert_eq!(retirecraft::i18n::region(), craft::i18n::Region::from_tag(tag), "and money is written for it");
}

#[test]
fn patterns_on_charts_set_on_the_settings_screen_are_saved_and_drawn_from_the_next_frame() {
    let _region = region_guard();
    let (store, report) = open(false);
    let launch = Launch { view: View::Settings, ..Launch::default() };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch)));
    assert!(!app.borrow().patterns() && !app.borrow().prefs().appearance.patterns, "off by default (#556)");
    assert!(!drawn_patterns(&app.borrow()), "and a chart under the app's root draws none");
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    for _ in 0..200 {
        if focused_name(&window).starts_with("Patterns on charts") {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(&window).starts_with("Patterns on charts"), "Tab reaches the setting");
    window.key(Key::Space, Modifiers::NONE).idle(3);
    let after = app.borrow().prefs().clone();
    assert!(after.appearance.patterns, "the setting is saved");
    assert!(app.borrow().patterns(), "and the charts draw with it");
    assert!(drawn_patterns(&app.borrow()), "a chart under the app's next root draws them");
    assert_eq!(after.appearance.mode, "system", "the theme is left alone");
}

/// Whether a chart drawn under `app`'s root for the next frame draws fill patterns, as every chart reads them.
fn drawn_patterns(app: &App) -> bool {
    let seen = std::rc::Rc::new(std::cell::Cell::new(false));
    let probe = seen.clone();
    let mut window = Fixture::new(move |ui| probe.set(retirecraft_ui::chart::patterns(ui)));
    window.root(app.root()).idle(1);
    seen.get()
}

/// A run that chose the patterns says so until the setting is changed on the screen, which then is the one in use.
#[test]
fn the_patterns_launch_note_goes_once_the_setting_is_changed() {
    let _region = region_guard();
    let (store, report) = open(false);
    let launch = Launch { view: View::Settings, patterns: Some(false), ..Launch::default() };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch)));
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let note = "started without patterns on charts";
    assert!(labels(&window).iter().any(|l| l.contains(note)), "the run's choice is said: {:?}", labels(&window));
    for _ in 0..200 {
        if focused_name(&window).starts_with("Patterns on charts") {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    window.key(Key::Space, Modifiers::NONE).idle(3);
    assert!(app.borrow().patterns(), "the change is in use");
    let shown = labels(&window);
    assert!(!shown.iter().any(|l| l.contains("patterns on charts, from its launch")), "the note is gone: {shown:?}");
}

#[test]
fn a_run_that_chose_the_patterns_uses_them_over_the_saved_setting() {
    let (mut store, report) = open(false);
    store.update(|prefs| prefs.appearance.patterns = true);
    let app = App::new(store, &report, &Launch { patterns: Some(false), ..Launch::default() });
    assert!(!app.patterns(), "RETIRECRAFT_PATTERNS=off is drawn");
    assert!(app.prefs().appearance.patterns, "and the saved setting is not written");
}

/// The window on Settings for a run whose environment chose `language` and `region`, over saved settings that follow
/// the system, but for the language `saved_language` when one is given.
fn settings_run(
    language: &str,
    region: &str,
    saved_language: Option<&str>,
) -> (std::rc::Rc<std::cell::RefCell<App>>, Fixture) {
    let (mut store, report) = open(false);
    if let Some(saved) = saved_language {
        store.update(|prefs| prefs.general.language = saved.to_owned());
    }
    let launch = Launch {
        view: View::Settings,
        language: Some(language.to_owned()),
        region: Some(region.to_owned()),
        ..Launch::default()
    };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch)));
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    (app, window)
}

#[test]
fn a_run_that_chose_the_language_keeps_it_when_the_region_is_changed_and_says_where_it_came_from() {
    let _region = region_guard();
    let (app, mut window) = settings_run("en-GB", "en-US", None);
    let before = app.borrow().prefs().clone();
    let lang = retirecraft::i18n::lang();
    let shown = labels(&window);
    assert!(
        shown.iter().any(|l| l.contains("This run uses en-GB") && l.contains("RETIRECRAFT_LANG")),
        "the screen says which language this run uses and why: {shown:?}"
    );
    assert!(shown.iter().any(|l| l.contains("RETIRECRAFT_REGION")), "{shown:?}");
    for _ in 0..200 {
        if focused_name(&window).starts_with("Region") {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    window.key(Key::A, Modifiers::COMMAND).type_text("de-DE").key(Key::Enter, Modifiers::NONE).idle(3);
    let after = app.borrow().prefs().clone();
    assert_eq!(after.general.region, "de-DE", "the region changed is saved");
    assert_eq!(after.general.language, before.general.language, "the saved language is not written");
    assert_eq!(retirecraft::i18n::lang(), lang, "and the language the run chose stays in use");
    assert_eq!(retirecraft::i18n::region(), craft::i18n::Region::from_tag("de-DE"), "the new region is in use");
    let shown = labels(&window);
    assert!(!shown.iter().any(|l| l.contains("RETIRECRAFT_REGION")), "the region is now the saved one: {shown:?}");
    assert!(shown.iter().any(|l| l.contains("RETIRECRAFT_LANG")), "the language is still the run's: {shown:?}");
}

#[test]
fn a_padded_saved_language_is_not_changed_when_only_the_region_is() {
    let _region = region_guard();
    // A hand-edited config.toml can pad the tag; the screen holds it as saved (#257).
    let (app, mut window) = settings_run("en-US", "en-US", Some(" en-GB "));
    let before = app.borrow().prefs().clone();
    let lang = retirecraft::i18n::lang();
    for _ in 0..200 {
        if focused_name(&window).starts_with("Region") {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    window.key(Key::A, Modifiers::COMMAND).type_text("de-DE").key(Key::Enter, Modifiers::NONE).idle(3);
    let after = app.borrow().prefs().clone();
    assert_ne!(after.general.region, before.general.region, "the region changed is saved");
    assert_eq!(after.general.language, before.general.language, "the padded saved language is not written");
    assert_eq!(retirecraft::i18n::lang(), lang, "the language the run chose stays in use");
    let shown = labels(&window);
    assert!(shown.iter().any(|l| l.contains("RETIRECRAFT_LANG")), "the language is still the run's: {shown:?}");
}

/// The window over the settings in `folder`, on Overview with the sample, drawn until its projection has landed; and the
/// app, to flush its settings as closing the window does.
fn overview_over(folder: &std::path::Path) -> (std::rc::Rc<std::cell::RefCell<App>>, Fixture) {
    let (store, report) = craft::settings::SettingsStore::<retirecraft::settings::Prefs>::open(
        craft::settings::Location::Dir(folder.to_path_buf()),
    );
    let launch = Launch {
        view: View::Overview,
        language: Some("en-US".to_owned()),
        region: Some("en-US".to_owned()),
        ..Launch::default()
    };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch)));
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    wait_until(RUN_TIMEOUT, || {
        if window.by_label("Assumptions used").is_some() {
            return true;
        }
        window.idle(1);
        false
    });
    (app, window)
}

/// The state of the disclosure whose name starts with `name`.
fn fold_state(window: &Fixture, name: &str) -> Option<bool> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Button))
        .into_iter()
        .find(|key| tree.name_of(*key).is_some_and(|n| n.starts_with(name)) && tree.expanded_of(*key).is_some())
        .and_then(|key| tree.expanded_of(key))
}

#[test]
fn a_folded_section_opened_in_one_run_is_open_in_the_next() {
    use craft::ui::testing::focus::AccessActionKind;
    let _region = region_guard();
    let folder = std::env::temp_dir().join(format!("retirecraft-shell-folds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::create_dir_all(&folder);
    {
        let (app, mut window) = overview_over(&folder);
        assert_eq!(fold_state(&window, "Assumptions used"), Some(false), "it starts closed");
        let tree = window.tree();
        let disclosure = tree
            .with_role(Role::Node(AccessRole::Button))
            .into_iter()
            .find(|key| tree.name_of(*key).is_some_and(|n| n.starts_with("Assumptions used")))
            .and_then(|key| window.target(key));
        if let Some(disclosure) = disclosure {
            window.access(AccessActionKind::Click, &disclosure).idle(3);
        }
        assert_eq!(fold_state(&window, "Assumptions used"), Some(true), "it is opened");
        assert!(app.borrow().flush().is_ok(), "the settings are written as the window closes");
    }
    let (_app, window) = overview_over(&folder);
    let state = fold_state(&window, "Assumptions used");
    let about = fold_state(&window, "About this chart");
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(state, Some(true), "the next run shows it open");
    assert_eq!(about, Some(false), "and the section left closed, closed");
}

/// Tabs on until the focus is on a control whose name starts with `start`, checking it was reached.
fn tab_to(window: &mut Fixture, start: &str) {
    for _ in 0..200 {
        if focused_name(window).starts_with(start) {
            break;
        }
        window.key(Key::Tab, Modifiers::NONE).idle(1);
    }
    assert!(focused_name(window).starts_with(start), "Tab reaches {start}");
}

#[test]
fn an_empty_month_field_s_calendar_opens_on_the_app_s_today_not_on_1970() {
    use retirecraft_ui::shell::Shell;
    use retirecraft_ui::shell::model::create::{CreateIntent, Step};
    let _region = region_guard();
    let (store, report) = open(false);
    let launch = Launch { language: Some("en-US".to_owned()), region: Some("en-US".to_owned()), ..Launch::default() };
    // A day of a year no other default lands on, so the page it opens on can only be today's.
    let today = craft::i18n::CalendarDate { year: 2041, month: 7, day: 15 };
    let app = std::rc::Rc::new(std::cell::RefCell::new(App::new(store, &report, &launch).today(today)));
    let (root, host) = (app.borrow().root(), app.borrow().host());
    let shown = app.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().ui(ui));
    window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    tab_to(&mut window, "Create a household");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    {
        let mut app = app.borrow_mut();
        let Shell { model, create, .. } = app.shell();
        let form = create.form_mut();
        assert!(form.is_some(), "the Create form is open");
        if let Some(form) = form {
            for intent in [CreateIntent::SetPersonName(0, "Alex".to_owned()), CreateIntent::Show(Step::Plan)] {
                form.apply(model.session(), intent);
            }
        }
    }
    window.idle(4);
    // The retirement month is empty: its calendar opens on today's page.
    tab_to(&mut window, "Retirement month, Alex");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(4);
    let tree = window.tree();
    let cells: Vec<String> = tree
        .with_role(Role::Node(AccessRole::GridCell))
        .into_iter()
        .filter_map(|key| tree.name_of(key).map(str::to_owned))
        .collect();
    assert!(!cells.is_empty(), "the calendar is open");
    let year = today.year.to_string();
    assert!(cells.iter().all(|cell| cell.contains(&year) && !cell.contains("1970")), "on today's year: {cells:?}");
}

/// The word for users is "plan" (#558): nothing a screen reader reaches on a main screen, or in the top bar's plan
/// picker, says "scenario". The screens are read from the accessibility tree, so a name, a heading, a note, a
/// description and a value are all covered, and only the absence of the old word is asserted.
#[test]
fn no_text_on_the_main_screens_says_scenario() {
    let _region = region_guard();
    for view in [View::Overview, View::Uncertainty, View::CashFlow] {
        let (store, report) = open(false);
        let launch = Launch {
            view,
            sample: Some("uk-england-couple".to_owned()),
            language: Some("en-US".to_owned()),
            region: Some("en-US".to_owned()),
            ..Launch::default()
        };
        let mut app = App::new(store, &report, &launch);
        let (root, host) = (app.root(), app.host());
        let mut window = Fixture::new(move |ui| app.ui(ui));
        window.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
        let loaded = wait_until(RUN_TIMEOUT, || {
            let tree = window.tree();
            let named = tree
                .with_role(Role::Node(AccessRole::Heading))
                .iter()
                .any(|key| tree.name_of(*key) == Some(view.title()));
            if named {
                return true;
            }
            window.idle(1);
            false
        });
        assert!(loaded, "{view:?} did not load");
        window.idle(20);
        let read = retirecraft::screenshot::describe(window.tree());
        let picker = read.lines().any(|line| line.trim_start().starts_with("ComboBox \"Plan\""));
        assert!(picker, "{view:?}: the top bar's plan picker is in the tree");
        let found: Vec<&str> = read.lines().filter(|line| line.to_lowercase().contains("scenario")).collect();
        assert!(found.is_empty(), "{view:?} still says scenario: {found:?}");
    }
}
