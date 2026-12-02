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

/// The window in `language`, drawn for a few frames.
fn window(language: &str) -> Fixture {
    let (store, report) = open(false);
    let launch = Launch { language: Some(language.to_owned()), region: Some("en-US".to_owned()), ..Launch::default() };
    let mut app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let mut fixture = Fixture::new(move |ui| app.ui(ui));
    fixture.root(root).host(host).window(vec2(1000.0, 640.0)).idle(4);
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
fn the_start_view_says_that_nothing_is_built_yet_and_shows_no_stand_in_screen() {
    let _region = region_guard();
    let window = window("en-US");
    assert!(labels(&window).iter().any(|label| label.contains("early development") && label.contains("no households")));
    // One sidebar entry for each screen that exists, and no other control: nothing pretends to work (rule 15).
    assert_eq!(window.by_role(Role::Node(AccessRole::Button)).len(), View::ALL.len());
}

#[test]
fn the_words_follow_the_language() {
    let _region = region_guard();
    let (us, gb) = (labels(&window("en-US")), labels(&window("en-GB")));
    assert_ne!(us, gb, "the same window reads differently in en-GB");
    assert!(us.iter().any(|label| label.contains("organize")) && gb.iter().any(|label| label.contains("organise")));
}

#[test]
fn every_control_has_a_name_and_the_runtime_finds_nothing_wrong() {
    let _region = region_guard();
    let window = window("en-GB");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
}

#[test]
fn the_keyboard_reaches_the_sidebar_and_moves_the_focus_not_only_a_highlight() {
    let _region = region_guard();
    let mut window = window("en-US");
    assert!(window.focused().is_none(), "nothing has the focus at the start");
    window.key(Key::Tab, Modifiers::NONE);
    let tree = window.tree();
    let focused = tree.name_of(tree.focused_key()).map(str::to_owned);
    assert_eq!(focused.as_deref(), Some(View::Start.title()), "Tab lands on the entry named by its visible label");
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
    fixture.root(root).host(host).window(vec2(1000.0, 640.0)).idle(4);
    let shown = labels(&fixture);
    let _ = std::fs::remove_dir_all(&folder);
    assert!(!moved.is_empty());
    assert!(shown.iter().any(|label| label.contains(&moved) && label.contains("default")), "{shown:?}");
}

#[test]
fn the_sidebar_opens_the_projection_screen() {
    let _region = region_guard();
    let mut window = window("en-US");
    let entry = window.by_label(View::Projection.title());
    assert!(entry.is_some(), "the sidebar has an entry for the projection");
    if let Some(entry) = entry {
        window.click(&entry).idle(4);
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
    assert!(!images.is_empty(), "the projection screen shows its chart");
    assert!(labels(&window).iter().any(|label| label.contains("not advice")), "with the disclaimer (R18)");
}
