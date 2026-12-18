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
use retirecraft_charts::{AxisRow, EventMark, LegendSwatch, Overline, StackedBar};
use retirecraft_ops::households;
use retirecraft_ui::chart::ChartPatterns;
use retirecraft_ui::screens::chart_view::{Shown, plan_ranges, retirement_ranges, swatches};
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::fields::{
    Buffers, ChartControls, ChartKind, ChartParts, ChartPick, ChartRange, ChartView, SeriesChart, series_chart,
};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Shell, View};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const HEADING: &str = "Net worth by year";
const RANGE: &str = "First three years";
/// A range that starts after the first period, as a chart of history then projection would offer.
const LATER: &str = "Later years";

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
    vec![
        ChartRange { label: RANGE.to_owned(), first: 0, last: 2 },
        ChartRange { label: LATER.to_owned(), first: 2, last: 4 },
    ]
}

/// A window drawing a stacked chart of three layers over six years, with its total line, a mark in its second and its
/// fifth year, Alex's age under each, and its controls; its table shown.
fn window() -> Fixture {
    window_picked(Rc::new(Cell::new(ChartPick::default())))
}

/// [`window`], keeping in `picked` what the chart picked each pass.
fn window_picked(picked: Rc<Cell<ChartPick>>) -> Fixture {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let (labels, series, ranges) = (labels(), series(), ranges());
    let ages: Vec<String> = (60..66).map(|a| a.to_string()).collect();
    let mut window = Fixture::new(move |ui| {
        let events = [EventMark { period: 1, label: "Move house" }, EventMark { period: 4, label: "A gift" }];
        let rows = [AxisRow { label: "Alex", values: &ages }];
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
                ages: &rows,
                controls: Some(ChartControls { ranges: &ranges, kept: None, lead: None }),
                ..ChartParts::default()
            },
        };
        picked.set(series_chart(ui, "test.view", &chart, &mut buffers.borrow_mut()));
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

/// Tabs to the control named exactly `name` and presses Space: what the announcements over the next frames were.
fn switch(window: &mut Fixture, name: &str) -> Vec<String> {
    let mut reached = Vec::new();
    while focused_name(window) != name && reached.len() < 200 {
        window.key(Key::Tab, Modifiers::NONE).idle(1);
        reached.push(focused_name(window));
    }
    assert_eq!(focused_name(window), name, "Tab reaches {name}: {reached:?}");
    said_after(window, 4, |w| {
        w.key(Key::Space, Modifiers::NONE).idle(4);
    })
}

/// Whether the switch named `name` says it is on, by its toggled state.
fn switch_on(window: &Fixture, name: &str) -> Option<bool> {
    let tree = window.tree();
    let key = tree.with_role(Role::Node(AccessRole::Button)).into_iter().find(|k| tree.name_of(*k) == Some(name))?;
    match tree.toggled_of(key)? {
        craft::behavior::Mixed::Same(on) => Some(on),
        craft::behavior::Mixed::Mixed => None,
    }
}

#[test]
fn hiding_a_layer_leaves_it_out_of_the_summary_the_readout_and_the_table_until_show_all() {
    let mut window = window();
    let before = summary(&window);
    assert!(before.contains("Property from"), "{before}");
    assert!(headers(&window).iter().any(|h| h == "Property"), "{:?}", headers(&window));
    assert!(readout(&window).contains("Property"), "{}", readout(&window));

    assert_eq!(switch_on(&window, "Property"), Some(true), "a shown layer's switch says it is on");
    let said = switch(&mut window, "Property");
    assert_eq!(said.iter().filter(|s| *s == "Property hidden").count(), 1, "said once: {said:?}");
    assert!(focused_name(&window).starts_with("Property"), "the switch keeps the focus");
    assert_eq!(switch_on(&window, "Property"), Some(false), "and off once hidden");
    assert_eq!(switch_on(&window, "Savings"), Some(true), "the others stay on");
    let after = summary(&window);
    assert!(!after.contains("Property from"), "{after}");
    assert!(after.contains("Hidden: Property"), "the summary names the hidden layer: {after}");
    assert!(after.contains("Net worth (of what is shown)"), "the total line says what it adds: {after}");
    assert!(!headers(&window).iter().any(|h| h == "Property"), "{:?}", headers(&window));
    assert!(headers(&window).iter().any(|h| h == "Savings"), "the shown layers stay: {:?}", headers(&window));
    let shown = readout(&window);
    assert!(
        !shown.contains("Property") && shown.contains("Savings") && shown.contains("Net worth (of what is shown)"),
        "{shown}"
    );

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
    let mut picked = Ok(());
    let said = said_after(&mut window, 4, |w| picked = pick(w, "Years shown", RANGE));
    picked?;
    let range_said = format!("Years shown: {RANGE}");
    assert_eq!(said.iter().filter(|s| **s == range_said).count(), 1, "said once, by name: {said:?}");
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

#[test]
fn each_switch_shows_its_own_layer_s_swatch_as_the_chart_s_legend_would() {
    let (labels, series) = (labels(), series());
    let chart = |kind| SeriesChart {
        heading: HEADING,
        labels: &labels,
        series: &series,
        kind,
        currency: "GBP",
        shares: false,
        point: "Year shown",
        parts: ChartParts { line: Some(Overline::Total("Net worth")), ..ChartParts::default() },
    };
    let stacked = swatches(&chart(ChartKind::Stacked));
    let n = series.len();
    assert_eq!(stacked.len(), n + 1, "one a layer, the line included");
    assert!(stacked.iter().take(n).enumerate().all(|(i, s)| *s == LegendSwatch::Fill(i)), "each its fill: {stacked:?}");
    assert_eq!(stacked.last(), Some(&LegendSwatch::Overline), "the line over the bars has the line's swatch");
    let lines = swatches(&chart(ChartKind::Lines));
    assert!(lines.iter().enumerate().all(|(i, s)| *s == LegendSwatch::Line(i)), "each its dash and marker: {lines:?}");
}

#[test]
fn hiding_the_line_over_the_stacks_leaves_it_out_of_the_readout_the_table_and_the_summary() {
    let mut window = window();
    assert!(readout(&window).contains("Net worth"), "{}", readout(&window));
    let said = switch(&mut window, "Net worth");
    assert_eq!(said.iter().filter(|s| *s == "Net worth hidden").count(), 1, "{said:?}");
    let shown = readout(&window);
    assert!(!shown.contains("Net worth"), "the readout leaves the line out: {shown}");
    assert!(shown.contains("in all"), "the bars' total is said again, as no line says it: {shown}");
    assert!(!headers(&window).iter().any(|h| h.starts_with("Net worth")), "{:?}", headers(&window));
    let said = summary(&window);
    assert!(said.contains("Hidden: Net worth") && !said.contains("Net worth from"), "{said}");
}

#[test]
fn a_range_that_starts_later_counts_the_pick_the_ages_and_the_marks_from_the_chart_s_own_periods() -> Got<()> {
    let picked = Rc::new(Cell::new(ChartPick::default()));
    let mut window = window_picked(picked.clone());
    pick(&mut window, "Years shown", LATER)?;
    window.idle(4);
    assert_eq!(years(&window), ["2028", "2029", "2030"], "the table's periods are the range's");
    let shown = readout(&window);
    assert!(shown.starts_with("2030:") && shown.contains("Alex aged 64"), "the age is the period's own: {shown}");
    assert_eq!(picked.get().index, 4, "the pick is the chart's own period, not the range's");
    let said = summary(&window);
    assert!(said.contains("A gift in 2030") && !said.contains("Move house"), "only the range's marks: {said}");
    assert!(said.contains("Alex aged 62 to 64"), "the ages are the range's: {said}");
    Ok(())
}

#[test]
fn a_chart_with_nothing_to_draw_says_so_and_draws_no_picture() {
    let labels = labels();
    let nothing = vec![("Savings".to_owned(), vec![f64::NAN; 6])];
    let mut window = Fixture::new(move |ui| {
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &nothing,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: ChartParts { line: Some(Overline::Total("Net worth")), ..ChartParts::default() },
        };
        series_chart(ui, "test.nothing", &chart, &mut Buffers::default());
    });
    window.window(vec2(1280.0, 800.0)).idle(4);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.starts_with("Nothing is recorded yet")), "{texts:?}");
    assert!(!names_of(&window, AccessRole::Image).iter().any(|n| n.starts_with(HEADING)), "no empty plot");
}

/// Tax years from April 2026, `n` of them, as `YYYY-MM`.
fn starts(n: i32) -> Vec<String> {
    (2026..2026 + n).map(|y| format!("{y}-04")).collect()
}

#[test]
fn a_range_to_retirement_is_offered_only_when_it_ends_within_the_plan_and_before_its_end() {
    let at = |year, month| Some(Month { year, month });
    let cases: [(&str, Option<Month>, usize, Option<usize>); 6] = [
        ("before the start", at(2020, 1), 20, None),
        ("in the first tax year", at(2026, 6), 20, Some(0)),
        ("in the middle", at(2031, 3), 20, Some(4)),
        ("in the last tax year", at(2045, 5), 20, None),
        ("after the end", at(2060, 1), 20, None),
        ("not set", None, 20, None),
    ];
    for (what, retires, n, last) in cases {
        let starts = starts(i32::try_from(n).unwrap_or_default());
        let starts: Vec<&str> = starts.iter().map(String::as_str).collect();
        let ranges = retirement_ranges(&[("Alex".to_owned(), retires)], &starts);
        let to = ranges.iter().find(|r| r.label.ends_with("'s retirement")).map(|r| r.last);
        assert_eq!(to, last, "retiring {what}: {ranges:?}");
    }
}

#[test]
fn the_next_ten_years_is_offered_only_for_a_longer_plan() {
    for (n, offered) in [(10, false), (11, true)] {
        let starts = starts(n);
        let starts: Vec<&str> = starts.iter().map(String::as_str).collect();
        let ranges = retirement_ranges(&[], &starts);
        assert_eq!(ranges.iter().any(|r| r.label == "Next ten years"), offered, "{n} periods: {ranges:?}");
    }
}

#[test]
fn each_person_has_a_range_and_people_who_share_a_name_are_told_apart() {
    let starts = starts(20);
    let starts: Vec<&str> = starts.iter().map(String::as_str).collect();
    let retires = |year| Some(Month { year, month: 6 });
    let two = [("Alex".to_owned(), retires(2030)), ("Sam".to_owned(), retires(2033))];
    let labels: Vec<String> = retirement_ranges(&two, &starts).into_iter().map(|r| r.label).collect();
    assert!(labels.contains(&"To Alex's retirement".to_owned()) && labels.contains(&"To Sam's retirement".to_owned()));
    let same = [("Alex".to_owned(), retires(2030)), ("Alex".to_owned(), retires(2033))];
    let ranges = retirement_ranges(&same, &starts);
    let to: Vec<&ChartRange> = ranges.iter().filter(|r| r.label.ends_with("'s retirement")).collect();
    assert_eq!(to.len(), 2, "each keeps their range: {ranges:?}");
    assert!(to.first().zip(to.get(1)).is_some_and(|(a, b)| a.label != b.label && a.last < b.last), "{ranges:?}");
    assert!(to.iter().all(|r| r.label.contains("Alex (")), "told apart as elsewhere: {ranges:?}");
}

#[test]
fn with_its_controls_on_the_chart_paints_no_legend_of_its_own_beside_the_switches() {
    let (labels, series, ranges) = (labels(), series(), ranges());
    let draw = move |controls: bool| {
        let (labels, series, ranges) = (labels.clone(), series.clone(), ranges.clone());
        let mut window = Fixture::new(move |ui| {
            let chart = SeriesChart {
                heading: HEADING,
                labels: &labels,
                series: &series,
                kind: ChartKind::Stacked,
                currency: "GBP",
                shares: false,
                point: "Year shown",
                parts: ChartParts {
                    controls: controls.then_some(ChartControls { ranges: &ranges, kept: None, lead: None }),
                    ..ChartParts::default()
                },
            };
            series_chart(ui, "test.legend", &chart, &mut Buffers::default());
        });
        window.window(vec2(1280.0, 900.0)).idle(4);
        window.texts().iter().filter(|t| t.text == "Property").count()
    };
    assert!(draw(false) >= 1, "without controls, the chart's legend names the layer");
    assert_eq!(draw(true), 1, "with them, only its switch does");
}

/// What the switches' use is called: on each switch, and in the line on reading the chart.
const HOW: &str = "Select a name to hide or show it.";

#[test]
fn each_switch_and_the_key_line_say_a_name_can_be_selected_only_when_the_controls_are_on() {
    let window = window();
    let tree = window.tree();
    let described: Vec<Option<&str>> = ["Savings", "Property", "Mortgage", "Net worth"]
        .iter()
        .map(|name| {
            let key =
                tree.with_role(Role::Node(AccessRole::Button)).into_iter().find(|k| tree.name_of(*k) == Some(name));
            key.and_then(|k| tree.description_of(k))
        })
        .collect();
    assert!(described.iter().all(|d| *d == Some(HOW)), "each switch says how to use it: {described:?}");
    let says = |window: &Fixture| window.texts().iter().any(|t| t.text.contains(HOW));
    assert!(says(&window), "the key line says it with the controls on");

    let (labels, series) = (labels(), series());
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let mut plain = Fixture::new(move |ui| {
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
        series_chart(ui, "test.plain", &chart, &mut buffers.borrow_mut());
    });
    // With patterns on, as this test was written for: the key line names the fill patterns (#556).
    plain.root_value(ChartPatterns(true));
    plain.window(vec2(1280.0, 1400.0)).idle(4);
    assert!(plain.texts().iter().any(|t| t.text.contains("fill pattern")), "the key line is drawn");
    assert!(!says(&plain), "but says nothing of selecting with no controls");
}

/// The chart's key line says how its bars are told apart as the "Patterns on charts" setting has them (#556): by fill
/// pattern with it on, by colour alone with it off, the default.
#[test]
fn the_key_line_names_the_fill_patterns_only_while_they_are_drawn() {
    let draw = |patterns: Option<bool>| {
        key_line_says(patterns, series())
            .map(|said| (said.contains("its own fill pattern"), said.contains("its own colour")))
    };
    assert_eq!(draw(Some(true)), Some((true, false)), "on, the key line names the patterns");
    assert_eq!(draw(Some(false)), Some((false, true)), "off, it names the colours");
    assert_eq!(draw(None), Some((false, true)), "and off is where nothing sets it");
}

/// With patterns off, a chart of more layers than colours hatches those whose colour repeats (#201), and its key line
/// says so.
#[test]
fn the_key_line_says_a_layer_whose_colour_repeats_is_hatched_when_patterns_are_off() {
    let many: Vec<(String, Vec<f64>)> = (0..12).map(|i| (format!("Layer {i}"), vec![10.0; 6])).collect();
    let said = key_line_says(Some(false), many).unwrap_or_default();
    assert!(said.contains("repeats an earlier series' is hatched"), "{said}");
    let said = key_line_says(Some(false), series()).unwrap_or_default();
    assert!(!said.contains("hatched"), "a chart whose layers each have a colour says nothing of it: {said}");
}

/// The key line of a stacked chart of `series`, drawn with patterns as `patterns` sets them.
fn key_line_says(patterns: Option<bool>, series: Vec<(String, Vec<f64>)>) -> Option<String> {
    let labels = labels();
    let mut window = Fixture::new(move |ui| {
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: ChartParts::default(),
        };
        series_chart(ui, "test.key", &chart, &mut Buffers::default());
    });
    if let Some(on) = patterns {
        window.root_value(ChartPatterns(on));
    }
    window.window(vec2(1280.0, 1400.0)).idle(4);
    window.texts().iter().map(|t| t.text.clone()).find(|t| t.starts_with("Each bar piles"))
}

/// The straight segments painted in `window` whose bounds `within` takes, nested lists opened: the pattern lines among
/// them come and go with the "Patterns on charts" setting (#556), while the axes and the grid stay.
pub fn segments_in(window: &mut Fixture, within: &dyn Fn(craft::egui::Rect) -> bool) -> usize {
    use craft::egui::Shape;
    let mut shapes: Vec<Shape> = window.frame_shapes();
    let mut count = 0;
    while let Some(shape) = shapes.pop() {
        match shape {
            Shape::Vec(inner) => shapes.extend(inner),
            Shape::LineSegment { .. } if within(shape.visual_bounding_rect()) => count += 1,
            _ => {}
        }
    }
    count
}

/// The rects of the nodes with `role` whose name `pick` takes.
pub fn rects_of(window: &mut Fixture, role: AccessRole, pick: &dyn Fn(&str) -> bool) -> Vec<craft::egui::Rect> {
    let tree = window.tree();
    let keys: Vec<_> =
        tree.with_role(Role::Node(role)).into_iter().filter(|k| tree.name_of(*k).is_some_and(pick)).collect();
    keys.into_iter().filter_map(|k| window.target(k).map(|t| t.rect)).collect()
}

/// The pattern lines (as segments) in a stacked chart with its switches, drawn with patterns as `on` sets them: those
/// in the picture, then those in the switches' swatches.
fn chart_and_swatch_lines(on: bool) -> (usize, usize) {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let (labels, series, ranges) = (labels(), series(), ranges());
    let mut window = Fixture::new(move |ui| {
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: ChartParts {
                controls: Some(ChartControls { ranges: &ranges, kept: None, lead: None }),
                ..ChartParts::default()
            },
        };
        series_chart(ui, "test.patterns", &chart, &mut buffers.borrow_mut());
    });
    window.root_value(ChartPatterns(on));
    window.window(vec2(1280.0, 1400.0)).idle(4);
    let names: Vec<String> = self::series().into_iter().map(|(name, _)| name).collect();
    let picture = rects_of(&mut window, AccessRole::Image, &|n| n.starts_with(HEADING));
    let switches = rects_of(&mut window, AccessRole::Button, &|n| names.iter().any(|s| s == n));
    assert!(!picture.is_empty() && switches.len() == names.len(), "the picture and a switch for each layer");
    let inside =
        |rects: &[craft::egui::Rect], r: craft::egui::Rect| rects.iter().any(|a| a.expand(1.0).contains_rect(r));
    (segments_in(&mut window, &|r| inside(&picture, r)), segments_in(&mut window, &|r| inside(&switches, r)))
}

/// The series chart and each switch's swatch draw the fill patterns as the setting has them (#556): more lines with
/// it on, in the picture and in the swatches.
#[test]
fn the_chart_and_its_switches_draw_fill_patterns_only_with_the_setting_on() {
    let (off, on) = (chart_and_swatch_lines(false), chart_and_swatch_lines(true));
    assert!(on.0 > off.0, "the picture's layers are hatched with it on: {off:?} → {on:?}");
    assert!(on.1 > off.1, "and so are the swatches: {off:?} → {on:?}");
}
