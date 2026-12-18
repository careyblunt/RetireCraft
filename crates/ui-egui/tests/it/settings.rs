//! The Settings screen: its view model run headless over the England sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, focused_name, tab_to, uk_shell};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::app::ABOUT;
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ui::screens::settings::{
    AUTO, AboutResult, Preferences, RunChoices, SettingsIntent, SettingsModel, Theme,
};
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The screen's model over saved settings that follow the system.
fn model() -> SettingsModel {
    let mut model = SettingsModel::default();
    model.set(Preferences::default(), RunChoices::default());
    model
}

#[test]
fn about_reads_into_its_result() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let about: AboutResult = read(retirecraft_ops::call(shell.session(), ABOUT, json!({}))?)?;
    assert!(!about.version.is_empty() && !about.engine_version.is_empty());
    Ok(())
}

#[test]
fn setting_the_language_leaves_the_region_alone_and_the_other_way_round() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    let other = model.languages().into_iter().map(|(tag, _)| tag).find(|tag| tag != AUTO).ok_or("a language")?;
    model.apply(SettingsIntent::SetLanguage(other.clone()), &shell);
    let changed = model.take_change().ok_or("the language change is given to the app")?;
    assert_eq!((changed.language.as_str(), changed.region.as_str()), (other.as_str(), AUTO), "the region stays");

    model.set(changed, RunChoices::default());
    model.apply(SettingsIntent::SetRegion("de-DE".to_owned()), &shell);
    let changed = model.take_change().ok_or("the region change is given to the app")?;
    assert_eq!((changed.language.as_str(), changed.region.as_str()), (other.as_str(), "de-DE"), "the language stays");
    assert_eq!(changed.theme, Theme::System, "and so does the theme");
    assert!(model.take_change().is_none(), "a change is given once");
    Ok(())
}

#[test]
fn a_region_that_is_not_a_locale_tag_is_refused_and_says_why_until_one_is_taken() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    model.apply(SettingsIntent::SetRegion("not a region!".to_owned()), &shell);
    assert!(model.take_change().is_none(), "nothing is saved");
    assert_eq!(model.prefs(), &Preferences::default());
    assert!(model.region_problem().is_some_and(|why| why.contains("not a region!")), "the field says why");
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("not a region!")), "and announces it: {said:?}");
    model.apply(SettingsIntent::SetRegion("en-GB".to_owned()), &shell);
    assert!(model.region_problem().is_none(), "a tag clears it");
    assert!(model.take_change().is_some_and(|p| p.region == "en-GB"));
    Ok(())
}

#[test]
fn a_saved_tag_in_another_case_is_the_list_entry_and_choosing_it_changes_nothing() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = SettingsModel::default();
    let entry = model.languages().into_iter().map(|(tag, _)| tag).find(|tag| tag != AUTO && tag.contains('-'));
    let entry = entry.ok_or("a regional language such as en-gb")?;
    // Saved as a person or another app writes it, in another case than the catalogue's key.
    let saved = entry.to_ascii_uppercase();
    model.set(Preferences { language: saved.clone(), ..Preferences::default() }, RunChoices::default());
    assert_eq!(model.language_key(), entry, "the list shows the saved language as its entry");
    let listed = model.languages().iter().filter(|(tag, _)| tag.eq_ignore_ascii_case(&saved)).count();
    assert_eq!(listed, 1, "and lists it once, not again as a language that is not installed");
    model.apply(SettingsIntent::SetLanguage(entry), &shell);
    assert!(model.take_change().is_none(), "choosing the entry it already is saves nothing");
    model.set(Preferences { language: "AUTO".to_owned(), ..Preferences::default() }, RunChoices::default());
    assert_eq!(model.language_key(), AUTO);
    Ok(())
}

#[test]
fn the_number_example_follows_the_region_this_run_uses() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    model.apply(SettingsIntent::SetRegion("en-US".to_owned()), &shell);
    let saved = model.take_change().ok_or("a change")?;
    model.set(saved.clone(), RunChoices::default());
    let us = model.number_example();
    model.set(saved, RunChoices { region: Some("de-DE".to_owned()), ..RunChoices::default() });
    assert_ne!(model.number_example(), us, "a region a variable chose for the run is the one the example uses");
    Ok(())
}

#[test]
fn the_number_example_follows_the_region() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    model.apply(SettingsIntent::SetRegion("en-US".to_owned()), &shell);
    let us = model.number_example();
    model.apply(SettingsIntent::SetRegion("de-DE".to_owned()), &shell);
    assert_ne!(model.number_example(), us, "a region with other separators writes the number differently");
    Ok(())
}

#[test]
fn a_change_not_yet_taken_survives_the_saved_settings_being_put_again() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    model.apply(SettingsIntent::SetTheme(Theme::Dark), &shell);
    // The app puts the saved settings every frame, before it takes the change.
    model.set(Preferences::default(), RunChoices::default());
    assert_eq!(model.take_change().map(|p| p.theme), Some(Theme::Dark));
    model.set(Preferences::default(), RunChoices::default());
    assert_eq!(model.prefs().theme, Theme::System, "once taken, the saved settings are shown again");
    Ok(())
}

#[test]
fn the_currency_is_the_households_own_and_no_setting_changes_it() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let household = shell.household().ok_or("open")?.to_owned();
    let got: Value = retirecraft_ops::call(shell.session(), GET_HOUSEHOLD, json!({ "household": household }))?;
    let stored = got.pointer("/household/currency").and_then(Value::as_str).ok_or("a currency")?.to_owned();
    let mut model = model();
    let shown = |model: &SettingsModel| model.currency().and_then(|c| c.as_ref().ok()).map(|c| c.code.clone());
    assert!(shown(&model).is_none(), "nothing is read until the screen is refreshed");
    model.refresh(&shell);
    assert_eq!(shown(&model).as_deref(), Some(stored.as_str()), "the household's currency, as get_household gives it");
    model.apply(SettingsIntent::SetRegion("en-US".to_owned()), &shell);
    model.apply(SettingsIntent::SetLanguage(AUTO.to_owned()), &shell);
    model.refresh(&shell);
    assert_eq!(shown(&model).as_deref(), Some(stored.as_str()), "neither the region nor the language sets it");
    let none = ShellModel::new(retirecraft_ops::Session::without_store);
    model.refresh(&none);
    assert!(model.currency().is_none(), "with no household open there is none to show");
    Ok(())
}

#[test]
fn checking_for_updates_says_what_the_operation_answered_and_announces_it() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    assert!(model.update_status().is_none(), "nothing is checked until asked");
    model.apply(SettingsIntent::CheckForUpdates, &shell);
    let status = model.update_status().ok_or("an answer")?.to_owned();
    // The operation is not built yet (`not_yet`): the screen says so rather than reporting that all is up to date.
    assert!(status.contains("not built"), "{status}");
    assert_eq!(model.take_announcements(), vec![status], "the answer is announced, once");
    assert!(model.take_announcements().is_empty());
    assert!(model.take_change().is_none(), "and no setting changed");
    Ok(())
}

// The view: names, roles and the keyboard (C9).

/// The shell over the England sample on Settings, in a window drawn for a few frames.
fn window() -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    window_sized(vec2(1280.0, 720.0))
}

/// [`window`] in a window `size` points.
fn window_sized(size: craft::egui::Vec2) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = uk_shell()?;
    model.apply(Intent::Show(View::Settings));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    shell.borrow_mut().set_preferences(Preferences::default(), RunChoices::default());
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(size).idle(4);
    Ok((dir, fixture, shell))
}

/// The names of the nodes with `role`.
fn named(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

#[test]
fn the_settings_name_their_controls_by_their_labels_and_the_runtime_finds_nothing_wrong() {
    let (_dir, window, _shell) = window().expect("the window opens");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let combos = named(&window, AccessRole::ComboBox);
    for label in ["Language", "Theme"] {
        assert!(combos.iter().any(|n| n.starts_with(label)), "a list named {label}: {combos:?}");
    }
    let inputs = named(&window, AccessRole::TextInput);
    assert!(inputs.iter().any(|n| n.starts_with("Region")), "a field named Region: {inputs:?}");
    let buttons = named(&window, AccessRole::Button);
    assert!(buttons.iter().any(|n| n.starts_with("Check for updates")), "{buttons:?}");
    let labels = named(&window, AccessRole::Label);
    assert!(!labels.iter().any(|l| l.contains("is not built yet") && l.starts_with("Settings")), "no placeholder");
    // The command itself is in the agents' fold, which starts closed (#563): see the test of the fold.
    assert!(labels.iter().any(|l| l.contains("MCP server")), "agents are told how they reach the app");
}

#[test]
fn the_keyboard_reaches_every_setting_and_checks_for_updates() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    for label in ["Language", "Region", "Theme", "Check for updates"] {
        let reached = tab_to(&mut window, label);
        assert!(focused_name(&window).starts_with(label), "Tab reaches {label}: {reached:?}");
    }
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    let labels = named(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("update check is not built")), "the answer is shown: {labels:?}");
    assert!(shell.borrow_mut().take_preferences().is_none(), "checking changes no setting");
}

#[test]
fn a_region_typed_and_entered_is_given_to_the_app_and_the_language_is_left_alone() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Region");
    assert!(focused_name(&window).starts_with("Region"), "{reached:?}");
    window.key(Key::A, Modifiers::COMMAND).idle(1);
    window.type_text("de-DE").idle(1);
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    let changed = shell.borrow_mut().take_preferences();
    assert_eq!(changed.map(|p| (p.region, p.language)), Some(("de-DE".to_owned(), AUTO.to_owned())));
}

#[test]
fn a_refused_region_is_announced_and_the_focus_stays_in_the_field() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Region");
    assert!(focused_name(&window).starts_with("Region"), "{reached:?}");
    window.key(Key::A, Modifiers::COMMAND).type_text("no such place!").idle(1);
    take_output(window.ctx());
    window.key(Key::Enter, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..4 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    assert!(said.iter().any(|s| s.contains("no such place!")), "the refusal is announced: {said:?}");
    assert_eq!(said.iter().filter(|s| s.contains("no such place!")).count(), 1, "once: {said:?}");
    assert!(focused_name(&window).starts_with("Region"), "the focus stays in the field to type again");
    assert!(shell.borrow_mut().take_preferences().is_none(), "and nothing is saved");
}

// Patterns on charts (#556) and the panels (#563).

#[test]
fn patterns_on_charts_start_off_and_a_change_is_given_to_the_app_once_and_said() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let mut model = model();
    assert!(!model.prefs().patterns, "off by default");
    model.apply(SettingsIntent::SetPatterns(false), &shell);
    assert!(model.take_change().is_none() && model.take_announcements().is_empty(), "off again changes nothing");
    model.apply(SettingsIntent::SetPatterns(true), &shell);
    let changed = model.take_change().ok_or("the change is given to the app")?;
    assert!(changed.patterns, "turned on");
    assert_eq!((changed.theme, changed.region.as_str()), (Theme::System, AUTO), "and nothing else changed");
    let said = model.take_announcements();
    assert!(said.iter().any(|s| s.contains("Patterns on charts") && s.contains("on")), "{said:?}");
    // A run's own choice is kept beside the saved setting, which it does not change; the app draws with it
    // (apps/retirecraft `a_run_that_chose_the_patterns_uses_them_over_the_saved_setting`).
    model.set(Preferences::default(), RunChoices { patterns: Some(true), ..RunChoices::default() });
    assert!(
        model.run().patterns == Some(true) && !model.prefs().patterns,
        "the run's choice, beside the saved setting"
    );
    Ok(())
}

/// The rectangle of the group named `name`.
fn group(window: &Fixture, name: &str) -> Got<craft::egui::Rect> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some(name))
        .and_then(|k| tree.bounds_of(k))
        .ok_or_else(|| format!("a panel named {name}").into())
}

const PANELS: [&str; 4] = ["Language and region", "Appearance", "Updates and privacy", "AI agents"];

#[test]
fn each_group_of_settings_is_a_panel_with_its_heading_under_the_preferences_heading() -> Got<()> {
    let (_dir, window, _shell) = window()?;
    let headings = named(&window, AccessRole::Heading);
    assert!(headings.iter().any(|h| h == "Preferences"), "the screen is headed Preferences: {headings:?}");
    for panel in PANELS {
        group(&window, panel)?;
        assert!(headings.iter().any(|h| h == panel), "the panel {panel} has its heading: {headings:?}");
    }
    let tabs = named(&window, AccessRole::Tab);
    assert!(["Settings", "Figures"].iter().all(|t| tabs.iter().any(|n| n == t)), "the tabs keep their names: {tabs:?}");
    Ok(())
}

#[test]
fn the_panels_sit_two_to_a_row_in_a_wide_window_and_one_to_a_row_in_a_narrow_one() -> Got<()> {
    let (_dir, wide, _shell) = window_sized(vec2(1920.0, 1080.0))?;
    let [language, appearance, updates, agents] = PANELS.map(|p| group(&wide, p));
    let (language, appearance, updates, agents) = (language?, appearance?, updates?, agents?);
    assert!(appearance.left() > language.right(), "Appearance beside Language and region");
    assert!(agents.left() > updates.right(), "AI agents beside Updates and privacy");
    assert!(updates.top() >= language.bottom(), "the second row under the first");
    assert!((language.height() - appearance.height()).abs() < 1.0, "a row's panels are as high as each other");
    let (_dir, narrow, _shell) = window_sized(vec2(800.0, 900.0))?;
    let [language, appearance, _, _] = PANELS.map(|p| group(&narrow, p));
    let (language, appearance) = (language?, appearance?);
    assert!(appearance.top() >= language.bottom(), "narrow, Appearance under Language and region");
    assert!(appearance.left() < language.right(), "in the same column");
    Ok(())
}

#[test]
fn the_currency_line_names_the_open_household_s_currency() -> Got<()> {
    let (_dir, window, _shell) = window()?;
    let labels = named(&window, AccessRole::Label);
    assert!(labels.iter().any(|l| l.contains("plans in GBP")), "the England sample plans in GBP: {labels:?}");
    Ok(())
}

#[test]
fn the_agents_fold_starts_closed_and_holds_the_command_which_can_be_copied() -> Got<()> {
    let (_dir, mut window, _shell) = window()?;
    let has_command = |w: &Fixture| named(w, AccessRole::Label).iter().any(|l| l.contains("--automation-read-root"));
    assert!(!has_command(&window), "the fold starts closed");
    let reached = tab_to(&mut window, "How to connect an agent");
    assert!(focused_name(&window).starts_with("How to connect an agent"), "{reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(has_command(&window), "open, it holds the command");
    let reached = tab_to(&mut window, "Copy the command");
    assert!(focused_name(&window).starts_with("Copy the command"), "{reached:?}");
    take_output(window.ctx());
    // The press and the release one frame each, so the clipboard of each frame is seen.
    let enter = |pressed| craft::egui::Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let (mut said, mut copied) = (Vec::new(), Vec::new());
    for events in [vec![enter(true)], vec![enter(false)], vec![], vec![], vec![]] {
        window.frame(events);
        said.extend(take_output(window.ctx()).announcements);
        copied.extend(window.copied().iter().cloned());
    }
    assert!(said.iter().any(|s| s.contains("Copied")), "the copy is said: {said:?}");
    let command = named(&window, AccessRole::Label).into_iter().find(|l| l.contains("--automation-read-root"));
    assert!(command.is_some(), "the command is shown");
    assert_eq!(copied, command.into_iter().collect::<Vec<_>>(), "the command shown is what is copied, once");
    Ok(())
}

#[test]
fn a_region_typed_applies_when_the_box_loses_the_focus() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Region");
    assert!(focused_name(&window).starts_with("Region"), "{reached:?}");
    window.key(Key::A, Modifiers::COMMAND).idle(1);
    window.type_text("en-US").idle(1);
    window.key(Key::Tab, Modifiers::NONE).idle(2);
    let changed = shell.borrow_mut().take_preferences();
    assert_eq!(changed.map(|p| p.region), Some("en-US".to_owned()), "Tab away applies it, with no Enter");
}

#[test]
fn patterns_on_charts_is_reached_by_tab_and_a_press_changes_it_says_so_and_keeps_the_focus() {
    let (_dir, mut window, shell) = window().expect("the window opens");
    let reached = tab_to(&mut window, "Patterns on charts");
    assert!(focused_name(&window).starts_with("Patterns on charts"), "{reached:?}");
    take_output(window.ctx());
    window.key(Key::Space, Modifiers::NONE);
    let mut said = take_output(window.ctx()).announcements;
    for _ in 0..3 {
        window.frame(vec![]);
        said.extend(take_output(window.ctx()).announcements);
    }
    let changed = shell.borrow_mut().take_preferences();
    assert_eq!(changed.map(|p| p.patterns), Some(true), "the setting is given to the app, on");
    assert!(said.iter().any(|s| s.contains("Patterns on charts")), "and said: {said:?}");
    assert!(focused_name(&window).starts_with("Patterns on charts"), "the focus stays on it");
}
