//! What the command line and the environment can ask for (docs/07 §11.6).

use retirecraft::launch::{DataFolder, Launch, LaunchError, View, parse};
use retirecraft::script::Form;
use std::collections::HashMap;
use std::path::PathBuf;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    move |name| map.get(name).cloned()
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn every_screen_that_exists_opens_by_its_key() {
    for view in View::ALL {
        let launch = parse(args(&[]), env(&[("RETIRECRAFT_START_VIEW", view.key())]));
        assert_eq!(launch.map(|l| l.view), Ok(*view));
    }
}

#[test]
fn a_screen_that_does_not_exist_is_refused_and_named() {
    // The refusal is what keeps a misspelt view from silently showing the start view (rule 15).
    let error = parse(args(&[]), env(&[("RETIRECRAFT_START_VIEW", "overveiw")])).err();
    assert_eq!(error, Some(LaunchError::UnknownView("overveiw".to_owned())));
    assert!(error.is_some_and(|e| e.message().contains("overveiw") && e.message().contains("overview")));
}

#[test]
fn a_theme_other_than_light_or_dark_is_refused() {
    let error = parse(args(&[]), env(&[("RETIRECRAFT_THEME", "sepia")])).err();
    assert_eq!(error, Some(LaunchError::UnknownTheme("sepia".to_owned())));
}

#[test]
fn patterns_are_turned_on_or_off_for_a_run_and_any_other_value_is_refused() {
    let read = |value: &str| parse(args(&[]), env(&[("RETIRECRAFT_PATTERNS", value)]));
    assert_eq!(read("ON").map(|l| l.patterns), Ok(Some(true)));
    assert_eq!(read("off").map(|l| l.patterns), Ok(Some(false)));
    assert_eq!(parse(args(&[]), env(&[])).map(|l| l.patterns), Ok(None), "left out, the saved setting is used");
    assert_eq!(read("striped").err(), Some(LaunchError::UnknownPatterns("striped".to_owned())));
}

#[test]
fn the_language_and_the_region_are_asked_for_apart() {
    let launch = parse(args(&[]), env(&[("RETIRECRAFT_LANG", "en-GB")])).unwrap_or_default();
    assert_eq!((launch.language.as_deref(), launch.region.as_deref()), (Some("en-GB"), None));
    let launch = parse(args(&[]), env(&[("RETIRECRAFT_REGION", "de-DE")])).unwrap_or_default();
    assert_eq!((launch.language.as_deref(), launch.region.as_deref()), (None, Some("de-DE")));
}

#[test]
fn a_screenshot_needs_a_file_and_nothing_else_is_an_option() {
    assert_eq!(
        parse(args(&["--screenshot"]), env(&[])).err(),
        Some(LaunchError::MissingValue("--screenshot".to_owned()))
    );
    assert_eq!(parse(args(&["--bogus"]), env(&[])).err(), Some(LaunchError::UnknownOption("--bogus".to_owned())));
    let launch = parse(args(&["--screenshot", "out.png"]), env(&[])).unwrap_or_default();
    assert!(launch.screenshot.is_some());
    assert_eq!(Launch::default().screenshot, None, "no picture unless one is asked for");
}

#[test]
fn a_screenshot_value_that_is_another_option_or_not_a_png_is_refused() {
    // Nothing is written for these: the parse fails before a window opens.
    let missing = Some(LaunchError::MissingValue("--screenshot".to_owned()));
    assert_eq!(parse(args(&["--screenshot", "--bogus"]), env(&[])).err(), missing);
    assert_eq!(parse(args(&["--screenshot", "-"]), env(&[])).err(), missing);
    assert_eq!(
        parse(args(&["--screenshot", "out.txt"]), env(&[])).err(),
        Some(LaunchError::NotPng("out.txt".to_owned()))
    );
    assert_eq!(parse(args(&["--screenshot", "out"]), env(&[])).err(), Some(LaunchError::NotPng("out".to_owned())));
    assert!(parse(args(&["--screenshot", "OUT.PNG"]), env(&[])).is_ok());
}

#[test]
fn a_language_no_catalogue_offers_and_a_region_that_is_no_tag_are_refused() {
    // No English picture stands in for a language that was asked for and cannot be shown.
    let error = parse(args(&[]), env(&[("RETIRECRAFT_LANG", "xx-YY")])).err();
    assert_eq!(error, Some(LaunchError::UnknownLanguage("xx-YY".to_owned())));
    assert!(error.is_some_and(|e| e.message().contains("xx-YY")));
    let error = parse(args(&[]), env(&[("RETIRECRAFT_REGION", "not a region!")])).err();
    assert_eq!(error, Some(LaunchError::UnknownRegion("not a region!".to_owned())));
    for good in ["auto", "de-DE", "en_GB.UTF-8", "pl", "C"] {
        assert!(parse(args(&[]), env(&[("RETIRECRAFT_REGION", good)])).is_ok(), "{good}");
    }
    for good in ["auto", "en", "en-GB"] {
        assert!(parse(args(&[]), env(&[("RETIRECRAFT_LANG", good)])).is_ok(), "{good}");
    }
}

#[test]
fn every_refusal_is_said_in_words_with_nothing_left_unfilled() {
    let refusals = [
        LaunchError::UnknownOption("--x".to_owned()),
        LaunchError::MissingValue("--x".to_owned()),
        LaunchError::UnknownTheme("x".to_owned()),
        LaunchError::UnknownView("x".to_owned()),
        LaunchError::UnknownSample("x".to_owned()),
        LaunchError::UnknownLanguage("x".to_owned()),
        LaunchError::UnknownRegion("x".to_owned()),
        LaunchError::NotPng("x".to_owned()),
    ];
    for refusal in refusals {
        let message = refusal.message();
        assert!(!message.contains('{') && !message.is_empty(), "{message}");
    }
}

#[test]
fn every_sample_of_the_build_is_chosen_by_its_id_and_any_other_is_refused_with_the_list() {
    // The default build offers every sample, the US ones included (#553).
    for sample in retirecraft_ops::sample::SAMPLES {
        let launch = parse(args(&[]), env(&[("RETIRECRAFT_SAMPLE", sample.id)]));
        assert_eq!(launch.map(|l| l.sample), Ok(Some(sample.id.to_owned())));
    }
    // A pack the window does not offer is refused as any unknown id is.
    let hidden = retirecraft_ui::packs::offering(&["uk"], || {
        parse(args(&[]), env(&[("RETIRECRAFT_SAMPLE", retirecraft_ops::sample::US_TEXAS_SINGLE)])).err()
    });
    assert_eq!(hidden, Some(LaunchError::UnknownSample(retirecraft_ops::sample::US_TEXAS_SINGLE.to_owned())));
    assert_eq!(parse(args(&[]), env(&[])).map(|l| l.sample), Ok(None));
    let error = parse(args(&[]), env(&[("RETIRECRAFT_SAMPLE", "uk-wales")])).err();
    assert_eq!(error, Some(LaunchError::UnknownSample("uk-wales".to_owned())));
    assert!(error.is_some_and(|e| e.message().contains("uk-wales") && e.message().contains("uk-england-couple")));
}

#[test]
fn a_form_opens_on_its_own_view_and_an_unknown_one_is_refused_with_the_forms() {
    let shot = || args(&["--screenshot", "out.png"]);
    let launch = parse(shot(), env(&[("RETIRECRAFT_FORM", "new-effect")])).unwrap_or_default();
    assert_eq!((launch.form, launch.view), (Some(Form::Effect), Form::Effect.view()));
    let error = parse(shot(), env(&[("RETIRECRAFT_FORM", "new-efect")])).err();
    assert_eq!(error, Some(LaunchError::UnknownForm("new-efect".to_owned())));
    assert!(error.is_some_and(|e| e.message().contains("new-efect") && e.message().contains("new-effect")));
    // A view chosen apart that is not the form's is refused, not drawn without the form (rule 15).
    let error = parse(shot(), env(&[("RETIRECRAFT_FORM", "new-effect"), ("RETIRECRAFT_START_VIEW", "overview")]));
    assert_eq!(error.err(), Some(LaunchError::FormElsewhere("new-effect".to_owned(), View::Events)));
}

#[test]
fn what_if_and_the_warnings_panel_take_only_their_two_values() {
    let shot = || args(&["--screenshot", "out.png"]);
    let launch = parse(shot(), env(&[("RETIRECRAFT_WHAT_IF", "on"), ("RETIRECRAFT_WARNINGS", "open")]));
    assert_eq!(launch.map(|l| (l.what_if, l.warnings, l.opens_household())), Ok((true, true, true)));
    let error = parse(shot(), env(&[("RETIRECRAFT_WHAT_IF", "yes")])).err();
    assert_eq!(error, Some(LaunchError::UnknownWhatIf("yes".to_owned())));
    let error = parse(shot(), env(&[("RETIRECRAFT_WARNINGS", "shown")])).err();
    assert_eq!(error, Some(LaunchError::UnknownWarnings("shown".to_owned())));
    let launch = parse(shot(), env(&[("RETIRECRAFT_FOLDS", "OPEN")]));
    assert_eq!(launch.map(|l| l.folds), Ok(true));
    let error = parse(shot(), env(&[("RETIRECRAFT_FOLDS", "unfolded")])).err();
    assert_eq!(error, Some(LaunchError::UnknownFolds("unfolded".to_owned())));
}

#[test]
fn the_variables_that_drive_the_window_are_refused_without_a_screenshot() {
    // Left in the environment, they would press buttons and scroll in the user's own window.
    for (name, value) in [
        ("RETIRECRAFT_WHAT_IF", "on"),
        ("RETIRECRAFT_WARNINGS", "open"),
        ("RETIRECRAFT_FORM", "new-effect"),
        ("RETIRECRAFT_FOLDS", "open"),
        ("RETIRECRAFT_SCROLL_TO", "Effects"),
    ] {
        let error = parse(args(&[]), env(&[(name, value)])).err();
        assert_eq!(error, Some(LaunchError::NeedsScreenshot(name.to_owned())));
        assert!(error.is_some_and(|e| e.message().contains(name) && e.message().contains("--screenshot")));
        assert!(
            parse(args(&["--screenshot", "out.png"]), env(&[(name, value)])).is_ok(),
            "{name} is taken with a picture"
        );
    }
}

#[test]
fn the_window_reads_the_data_folder_and_a_picture_only_one_that_is_named_for_it() {
    let window = parse(args(&[]), env(&[])).unwrap_or_default();
    assert_eq!(window.data, DataFolder::Root(None), "the window lists and saves households in the data folder");
    // A picture goes in a pull request: it never shows the user's own households, even with the variable the
    // command-line tool reads set.
    let picture =
        parse(args(&["--screenshot", "out.png"]), env(&[("RETIRECRAFT_DATA_DIR", "mine")])).unwrap_or_default();
    assert_eq!(picture.data, DataFolder::None);
    let named = parse(args(&["--screenshot", "out.png"]), env(&[("RETIRECRAFT_SCREENSHOT_DATA_DIR", "folder")]));
    assert_eq!(named.map(|l| l.data), Ok(DataFolder::Root(Some(PathBuf::from("folder")))));
}

#[test]
fn data_dir_comes_before_the_variable_as_the_command_line_tool_takes_them() {
    let both = parse(args(&["--data-dir", "flag"]), env(&[("RETIRECRAFT_DATA_DIR", "variable")]));
    assert_eq!(both.map(|l| l.data), Ok(DataFolder::Root(Some(PathBuf::from("flag")))));
    let variable = parse(args(&[]), env(&[("RETIRECRAFT_DATA_DIR", "variable")]));
    assert_eq!(variable.map(|l| l.data), Ok(DataFolder::Root(Some(PathBuf::from("variable")))));
    assert_eq!(parse(args(&["--data-dir"]), env(&[])).err(), Some(LaunchError::MissingValue("--data-dir".to_owned())));
    let blank =
        parse(args(&["--screenshot", "out.png", "--data-dir", " "]), env(&[("RETIRECRAFT_DATA_DIR", "variable")]));
    assert_eq!(
        blank.err(),
        Some(LaunchError::MissingValue("--data-dir".to_owned())),
        "a blank folder must not fall back to the user's own"
    );
}
