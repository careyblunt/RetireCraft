//! The window: what it says, what a keyboard reaches and what a screen reader hears (docs/07 §11.1, §11.5; rules 15, 21).

use crate::region_guard;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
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
    assert!(shown.iter().any(|label| label.contains("not built yet") && label.contains("households")), "{shown:?}");
    assert!(window.by_label("Open the sample household").is_some(), "Start offers the sample");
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

#[test]
fn the_keyboard_reaches_the_shell_and_moves_the_focus_not_only_a_highlight() {
    let _region = region_guard();
    let mut window = window("en-US");
    assert!(window.focused().is_none(), "nothing has the focus at the start");
    window.key(Key::Tab, Modifiers::NONE);
    let tree = window.tree();
    let focused = tree.name_of(tree.focused_key()).map(str::to_owned);
    // Tab follows the order the shell draws, the top bar first; F6 moves between the regions (crates/ui-egui's tests).
    assert!(
        focused.is_some_and(|name| name.starts_with("Warnings")),
        "Tab lands on a control named by its visible label"
    );
    assert!(window.focused().is_some(), "egui's own focus is on it");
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
    let mut window = window("en-US");
    let sample = window.by_label("Open the sample household");
    assert!(sample.is_some(), "Start offers the sample");
    if let Some(sample) = sample {
        window.click(&sample).idle(4);
    }
    // The projection runs on its own thread while the window keeps drawing.
    for _ in 0..600 {
        if !window.tree().with_role(Role::Node(AccessRole::Image)).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        window.idle(1);
    }
    let images = window.tree().with_role(Role::Node(AccessRole::Image));
    assert!(!images.is_empty(), "Overview shows the projection's chart");
    assert!(labels(&window).iter().any(|label| label.contains("not advice")), "with the disclaimer (R18)");
    assert!(window.by_label(View::Overview.title()).is_some(), "the top bar names the view");
}
