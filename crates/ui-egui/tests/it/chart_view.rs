//! A series chart's controls (#536): a switch for each layer, "Show all layers", and the years shown. Hiding a layer
//! takes it out of the picture, the summary, the readout and the table, and the total line follows what is shown; the
//! years shown narrow the slider and the table; the keyboard reaches each switch and each change is said once; and
//! nothing in the household changes.

use crate::accounts::{Got, UK, focused_name, said_after, tab_to};
use crate::cash_flow::landed;
use crate::events::pick;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_charts::{EventMark, Overline, StackedBar};
use retirecraft_ops::households;
use retirecraft_ui::screens::chart_view::{Shown, plan_ranges};
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::fields::{
    Buffers, ChartControls, ChartKind, ChartParts, ChartRange, ChartView, SeriesChart, series_chart,
};
use retirecraft_ui::shell::{Shell, View};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

const HEADING: &str = "Net worth by year";
const RANGE: &str = "First three years";

fn labels() -> Vec<String> {
    (2026..2032).map(|y| y.to_string()).collect()
}

fn series() -> Vec<(String, Vec<f64>)> {
    vec![
        ("Savings".to_owned(), vec![100.0, 110.0, 120.0, 130.0, 140.0, 150.0]),
        ("Property".to_owned(), vec![300.0, 310.0, 320.0, 330.0, 340.0, 350.0]),
        ("Mortgage".to_owned(), vec![-80.0, -60.0, -40.0, -20.0, -10.0, -5.0]),
    ]
}

fn ranges() -> Vec<ChartRange> {
    vec![ChartRange { label: RANGE.to_owned(), first: 0, last: 2 }]
}

/// A window drawing a stacked chart of three layers over six years, with its total line, a mark in its second and its
/// fifth year, and its controls; its table shown.
fn window() -> Fixture {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let (labels, series, ranges) = (labels(), series(), ranges());
    let mut window = Fixture::new(move |ui| {
        let events = [EventMark { period: 1, label: "Move house" }, EventMark { period: 4, label: "A gift" }];
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: ChartParts {
                line: Some(Overline::Total("Net worth")),
                events: &events,
                controls: Some(ChartControls { ranges: &ranges }),
                ..ChartParts::default()
            },
        };
        series_chart(ui, "test.view", &chart, &mut buffers.borrow_mut());
    });
    window.window(vec2(1280.0, 1400.0)).idle(4);
    let reached = tab_to(&mut window, &format!("Show as table: {HEADING}"));
    assert!(focused_name(&window).starts_with("Show as table"), "Tab reaches the table's toggle: {reached:?}");
    window.key(Key::Space, Modifiers::NONE).idle(4);
    window
}

fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// What the picture's name says after the heading.
fn summary(window: &Fixture) -> String {
    let name = names_of(window, AccessRole::Image).into_iter().find(|n| n.starts_with(HEADING)).unwrap_or_default();
    name.trim_start_matches(HEADING).to_owned()
}

fn headers(window: &Fixture) -> Vec<String> {
    names_of(window, AccessRole::ColumnHeader)
}

/// The text of the readout under the slider.
fn readout(window: &Fixture) -> String {
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    texts
        .into_iter()
        .find(|t| t.len() > 5 && t.starts_with("20") && t.as_bytes().get(4) == Some(&b':'))
        .unwrap_or_default()
}

/// Tabs to the switch named `name` and presses Space: what the announcements over the next frames were.
fn switch(window: &mut Fixture, name: &str) -> Vec<String> {
    let reached = tab_to(window, name);
    assert!(focused_name(window).starts_with(name), "Tab reaches {name}: {reached:?}");
    said_after(window, 4, |w| {
        w.key(Key::Space, Modifiers::NONE).idle(4);
    })
}

#[test]
fn hiding_a_layer_leaves_it_out_of_the_summary_the_readout_and_the_table_until_show_all() {
    let mut window = window();
    let before = summary(&window);
    assert!(before.contains("Property from"), "{before}");
    assert!(headers(&window).iter().any(|h| h == "Property"), "{:?}", headers(&window));
    assert!(readout(&window).contains("Property"), "{}", readout(&window));

    let said = switch(&mut window, "Property");
    assert_eq!(said.iter().filter(|s| *s == "Property hidden").count(), 1, "said once: {said:?}");
    assert!(focused_name(&window).starts_with("Property"), "the switch keeps the focus");
    let after = summary(&window);
    assert!(!after.contains("Property from"), "{after}");
    assert!(after.contains("Hidden: Property"), "the summary names the hidden layer: {after}");
    assert!(after.contains("Net worth (of what is shown)"), "the total line says what it adds: {after}");
    assert!(!headers(&window).iter().any(|h| h == "Property"), "{:?}", headers(&window));
    assert!(headers(&window).iter().any(|h| h == "Savings"), "the shown layers stay: {:?}", headers(&window));
    let shown = readout(&window);
    assert!(!shown.contains("Property") && shown.contains("Savings") && shown.contains("in all shown"), "{shown}");

    let said = switch(&mut window, "Show all layers");
    assert_eq!(said.iter().filter(|s| *s == "Every layer shown").count(), 1, "said once: {said:?}");
    assert_eq!(summary(&window), before, "the summary is as it was");
    assert!(headers(&window).iter().any(|h| h == "Property"));
    assert!(focused_name(&window).starts_with("Savings"), "the focus goes to the first switch, not out of the chart");
    assert!(!names_of(&window, AccessRole::Button).iter().any(|b| b == "Show all layers"), "gone with nothing hidden");
}

#[test]
fn the_switches_come_after_the_heading_and_before_the_picture_in_legend_order() {
    let mut window = window();
    let reached = tab_to(&mut window, "Year shown");
    let at = |name: &str| reached.iter().position(|r| r == name || r.starts_with(&format!("{name},")));
    let order: Vec<Option<usize>> =
        ["Savings", "Property", "Mortgage", "Net worth", "Years shown", "Move house"].iter().map(|n| at(n)).collect();
    assert!(order.iter().all(Option::is_some), "each is reached: {reached:?}");
    assert!(
        order.windows(2).all(|p| p[0] < p[1]),
        "in the legend's order, then the years, then the marks: {reached:?}"
    );
}

#[test]
fn hiding_a_layer_takes_it_out_of_the_picture_and_the_total_line_follows_what_is_shown() {
    let (labels, series) = (labels(), series());
    let chart = SeriesChart {
        heading: HEADING,
        labels: &labels,
        series: &series,
        kind: ChartKind::Stacked,
        currency: "GBP",
        shares: false,
        point: "Year shown",
        parts: ChartParts { line: Some(Overline::Total("Net worth")), ..ChartParts::default() },
    };
    let all = Shown::of(&chart, &ChartView::default(), &[]);
    let view = ChartView { hidden: ["Mortgage".to_owned()].into(), range: None };
    let some = Shown::of(&chart, &view, &[]);
    let (all_series, some_series) = (all.series(), some.series());
    let (all_parts, some_parts) = (all.parts(), some.parts());
    let all_bars = StackedBar::new(all.labels, &all_series);
    let some_bars = StackedBar::new(some.labels, &some_series);
    // A slice with no height draws nothing.
    let drawn = |bars: &StackedBar<'_>, layer: usize| {
        (0..labels.len()).filter(|i| bars.slices(*i).get(layer).is_some_and(|s| s.high > s.low)).count()
    };
    assert_eq!(drawn(&all_bars, 2), labels.len(), "the mortgage is drawn in every year while shown");
    assert_eq!(drawn(&some_bars, 2), 0, "and in none once hidden");
    assert_eq!(drawn(&some_bars, 0), drawn(&all_bars, 0), "the other layers are drawn as before");
    assert_eq!(some.legend_hidden(), &[2], "the legend marks it hidden, in its own place");
    for i in 0..labels.len() {
        let line = |parts: &ChartParts<'_>, s: &[retirecraft_charts::Series<'_>]| parts.line.and_then(|l| l.at(s, i));
        let (with, without) = (line(&all_parts, &all_series), line(&some_parts, &some_series));
        let shown: f64 = series.iter().take(2).filter_map(|(_, v)| v.get(i)).sum();
        assert!(without.is_some_and(|v| (v - shown).abs() < 1e-9), "the line is the total of what is shown at {i}");
        assert!(with.zip(without).is_some_and(|(a, b)| a < b), "a debt hidden lifts the total at {i}");
    }
}

/// The periods the table has a row of, in order.
fn years(window: &Fixture) -> Vec<String> {
    let mut years: Vec<String> =
        names_of(window, AccessRole::Cell).into_iter().filter(|c| labels().contains(c)).collect();
    years.sort();
    years
}

#[test]
fn the_years_shown_narrow_the_table_the_slider_and_the_marks_to_the_range() -> Got<()> {
    let mut window = window();
    pick(&mut window, "Years shown", RANGE)?;
    window.idle(4);
    assert_eq!(years(&window), ["2026", "2027", "2028"], "the table's periods are the range's");
    assert!(readout(&window).starts_with("2028:"), "the readout is on the range's last year: {}", readout(&window));
    let said = summary(&window);
    assert!(said.contains("3 points from 2026 to 2028"), "{said}");
    assert!(said.contains("Move house in 2027") && !said.contains("A gift"), "only the range's marks: {said}");
    pick(&mut window, "Years shown", "Whole plan")?;
    window.idle(4);
    assert_eq!(years(&window), labels(), "every period again");
    Ok(())
}

#[test]
fn a_layer_hidden_on_cash_flow_changes_nothing_in_the_household() -> Got<()> {
    let (_dir, mut window, shell) = landed(View::CashFlow)?;
    let stored = |shell: &Rc<RefCell<Shell>>| {
        let args = json!({ "household": UK });
        retirecraft_ops::call(shell.borrow().model.session(), households::GET_HOUSEHOLD, args)
    };
    let before = stored(&shell)?;
    let generation = shell.borrow().model.generation();
    let name = "Tax (below zero)";
    let said = switch(&mut window, name);
    assert!(said.iter().any(|s| s == "Tax (below zero) hidden"), "{said:?}");
    let pictures = names_of(&window, AccessRole::Image);
    assert!(pictures.iter().any(|p| p.contains("Hidden: Tax (below zero)")), "the chart left it out: {pictures:?}");
    let model = &shell.borrow().model;
    assert_eq!(model.generation(), generation, "no edit was made");
    assert!(!model.unsaved(), "nothing to save");
    assert_eq!(stored(&shell)?, before, "the household is as it was");
    Ok(())
}

#[test]
fn each_person_s_retirement_ends_its_range_in_the_tax_year_they_retire() -> Got<()> {
    let (_dir, _window, shell) = landed(View::CashFlow)?;
    let mut shell = shell.borrow_mut();
    let household = read_household(&shell.model).map_err(|e| e.to_string())?.household;
    let landed = shell.model.cash_flow().and_then(|r| r.landed().cloned()).ok_or("a result")?;
    let starts: Vec<&str> = landed.years.iter().map(|y| y.start.as_str()).collect();
    let scenario = household.scenarios.iter().find(|s| s.id == landed.output.scenario.id).ok_or("its scenario")?;
    let ranges = plan_ranges(Some(&household), &scenario.id, &starts);
    let retiring: Vec<&ChartRange> = ranges.iter().filter(|r| r.label.ends_with("'s retirement")).collect();
    assert!(!retiring.is_empty(), "the sample's people retire within the plan: {ranges:?}");
    for range in retiring {
        let person = household
            .people
            .iter()
            .find(|p| range.label.contains(&p.name))
            .ok_or(format!("{} names a person", range.label))?;
        let retires = scenario.people.get(&person.id).ok_or("their policy")?.retirement;
        let retires = format!("{:04}-{:02}", retires.year, retires.month);
        let last = starts.get(range.last).ok_or("the range's last year")?;
        let next = starts.get(range.last + 1).ok_or("a year after it")?;
        assert!(**last <= *retires && *retires < **next, "{}: {last} to {next} holds {retires}", range.label);
    }
    assert!(ranges.iter().any(|r| r.label == "Next ten years" && r.last + 1 < starts.len()), "{ranges:?}");
    Ok(())
}
