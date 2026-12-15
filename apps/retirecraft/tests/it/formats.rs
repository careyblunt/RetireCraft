//! Money follows the household's currency and dates follow the region setting (docs/07 §12.1, C6; #166).

use crate::{RUN_TIMEOUT, region_guard, wait_until};
use craft::egui::vec2;
use craft::i18n::Region;
use craft::ui::shell::app::ShellApp as _;
use craft::ui::testing::Fixture;
use craft::ui::testing::focus::AccessActionKind;
use retirecraft::app::App;
use retirecraft::launch::{Launch, View};
use retirecraft::settings::open;
use retirecraft_ops::sample::UK_ENGLAND_COUPLE;
use retirecraft_ui::format::month_text;
use retirecraft_ui::i18n::set_region;
use retirecraft_ui::shell::key_overrides;
use retirecraft_ui::shell::results::Month;

/// The names of everything the UK sample's "Change the household" task shows, with their descriptions, written for the
/// region `region`: the people, each with their date of birth (#457); then the incomes the Income screen's task offers
/// with their descriptions.
fn income_names(region: &str) -> Vec<String> {
    let (store, report) = open(false);
    let launch = Launch {
        language: Some("en-GB".to_owned()),
        region: Some(region.to_owned()),
        view: View::Start,
        sample: Some(UK_ENGLAND_COUPLE.to_owned()),
        ..Launch::default()
    };
    let mut app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let mut fixture = Fixture::new(move |ui| app.ui(ui));
    fixture.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    // Each name written as "name: description", as a screen reader says a choice with its detail.
    let described = |fixture: &Fixture| -> Vec<String> {
        let tree = fixture.tree();
        tree.update()
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let (label, description) = (node.label()?, node.description()?);
                Some(format!("{label}: {description}"))
            })
            .collect()
    };
    // The open household's task, pressed through its AccessKit node, as a screen reader presses it.
    let mut shown = Vec::new();
    let listed = wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        let tree = fixture.tree();
        let change = tree
            .update()
            .nodes
            .iter()
            .find_map(|(_, node)| node.label().filter(|label| label.starts_with("Change ")).map(str::to_owned));
        if let Some(change) = change
            && let Some(button) = fixture.by_label(&change)
        {
            fixture.access(AccessActionKind::Click, &button).idle(4);
        }
        shown = described(&fixture);
        shown.iter().any(|name| name.contains(": born "))
    });
    assert!(listed, "the household's task lists the people: {shown:?}");
    // The incomes and their amounts are in the "Add or change an income" task, each choice named by its income with its
    // yearly amount after it (#455). Income is reached from the rail, and the tile pressed, as a screen reader does.
    if let Some(cancel) = fixture.by_label("Cancel") {
        fixture.access(AccessActionKind::Click, &cancel).idle(4);
    }
    if let Some(income) = fixture.by_label("Income") {
        fixture.access(AccessActionKind::Click, &income).idle(4);
    }
    let tiled = wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        fixture.by_label("Add or change an income").is_some()
    });
    assert!(tiled, "the Income screen shows its tile");
    if let Some(tile) = fixture.by_label("Add or change an income") {
        fixture.access(AccessActionKind::Click, &tile).idle(4);
    }
    assert!(fixture.by_label("Add the income").is_some(), "the tile opens the income task");
    shown.extend(described(&fixture));
    shown
}

/// The numbers of the date of birth the person `who` is listed with, in the order they are written.
fn birth_numbers(shown: &[String], who: &str) -> Vec<u32> {
    let listed = shown.iter().find(|name| name.starts_with(who) && name.contains(": born "));
    let born = listed.and_then(|name| name.split(": born ").nth(1)).and_then(|rest| rest.split(',').next());
    born.unwrap_or_default().split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// The amount a stream named `stream` is listed with.
fn stream_amount<'a>(shown: &'a [String], stream: &str) -> &'a str {
    let prefix = format!("{stream}: ");
    shown.iter().find_map(|name| name.strip_prefix(prefix.as_str())).unwrap_or_default()
}

#[test]
fn a_uk_household_writes_pounds_and_its_dates_follow_the_region() {
    let _region = region_guard();
    // Morgan, in the sample, is born on the 21st of September: a day that can't be read as a month.
    let (day, month) = (21, 9);
    let order = |numbers: &[u32]| (numbers.iter().position(|n| *n == day), numbers.iter().position(|n| *n == month));
    let gb = income_names("en-GB");
    let (gb_day, gb_month) = order(&birth_numbers(&gb, "Morgan"));
    assert!(gb_day.is_some() && gb_month.is_some(), "a day and a month: {gb:?}");
    assert!(gb_day < gb_month, "en-GB writes the day before the month: {gb:?}");
    assert!(stream_amount(&gb, "Morgan pay").starts_with('£'), "a UK household's money is in pounds: {gb:?}");

    let us = income_names("en-US");
    let (us_day, us_month) = order(&birth_numbers(&us, "Morgan"));
    assert!(us_day.is_some() && us_month.is_some(), "a day and a month: {us:?}");
    assert!(us_month < us_day, "the order is the region's: en-US writes the month first: {us:?}");
    assert!(stream_amount(&us, "Morgan pay").starts_with('£'), "the currency is the household's, whatever the region");
}

#[test]
fn a_month_is_written_for_the_region_not_as_iso() {
    let _region = region_guard();
    set_region(&Region::from_tag("en-GB"));
    let (september, october) = (Month { year: 2035, month: 9 }, Month { year: 2035, month: 10 });
    let text = month_text(september);
    assert_ne!(text, september.iso(), "en-GB writes a month in words, not as YYYY-MM");
    assert!(text.contains("2035"), "with its year: {text}");
    assert_ne!(text, month_text(october), "and its month: {text}");
}
