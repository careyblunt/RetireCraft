//! What the command line and the environment can ask for (docs/07 §11.6).

use retirecraft::launch::{Launch, LaunchError, View, parse};
use std::collections::HashMap;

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
    // The refusal is what keeps a future `overview` from silently showing the start view (rule 15).
    let error = parse(args(&[]), env(&[("RETIRECRAFT_START_VIEW", "overview")])).err();
    assert_eq!(error, Some(LaunchError::UnknownView("overview".to_owned())));
    assert!(error.is_some_and(|e| e.message().contains("overview")));
}

#[test]
fn a_theme_other_than_light_or_dark_is_refused() {
    let error = parse(args(&[]), env(&[("RETIRECRAFT_THEME", "sepia")])).err();
    assert_eq!(error, Some(LaunchError::UnknownTheme("sepia".to_owned())));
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
fn every_refusal_is_said_in_words_with_nothing_left_unfilled() {
    let refusals = [
        LaunchError::UnknownOption("--x".to_owned()),
        LaunchError::MissingValue("--x".to_owned()),
        LaunchError::UnknownTheme("x".to_owned()),
        LaunchError::UnknownView("x".to_owned()),
    ];
    for refusal in refusals {
        let message = refusal.message();
        assert!(!message.contains('{') && !message.is_empty(), "{message}");
    }
}
