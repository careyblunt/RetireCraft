//! A series chart's optional parts (#535): with each on, the summary in words, the table and the readout say what the
//! picture shows, and each mark is a control of its own; with none on, the chart says and tabulates what it did.

use crate::accounts::{focused_name, said_after, tab_to};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_charts::{AxisRow, Divider, EventMark, Overline, Stage};
use retirecraft_ui::screens::fields::{Buffers, ChartKind, ChartParts, SeriesChart, series_chart};
use std::cell::RefCell;
use std::rc::Rc;

const HEADING: &str = "Net worth by year";

/// A window drawing a stacked chart of savings and a debt over four years, with every part on when `parts` is set, and
/// its table shown when `table` is set.
fn window(parts: bool, table: bool) -> Fixture {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let labels: Vec<String> = (2026..2030).map(|y| y.to_string()).collect();
    let series = vec![
        ("Savings".to_owned(), vec![100_000.0, 110_000.0, 120_000.0, 130_000.0]),
        ("Mortgage".to_owned(), vec![-80_000.0, -60_000.0, -40_000.0, -20_000.0]),
    ];
    let ages: Vec<String> = (60..64).map(|a| a.to_string()).collect();
    let mut window = Fixture::new(move |ui| {
        let events = [EventMark { period: 1, label: "Move house" }, EventMark { period: 1, label: "A gift" }];
        let stages = [Stage { label: "Working", first: 0, last: 1 }, Stage { label: "Retired", first: 2, last: 3 }];
        let rows = [AxisRow { label: "Alex", values: &ages }];
        let chart_parts = if parts {
            ChartParts {
                line: Some(Overline::Total("Net worth")),
                divider: Some(Divider { at: 2, label: "Today" }),
                events: &events,
                stages: &stages,
                ages: &rows,
                places: &[],
                controls: None,
            }
        } else {
            ChartParts::default()
        };
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: chart_parts,
        };
        series_chart(ui, "test.parts", &chart, &mut buffers.borrow_mut());
    });
    window.window(vec2(1280.0, 1200.0)).idle(4);
    if table {
        let toggle = window.by_label(&format!("Show as table: {HEADING}"));
        assert!(toggle.is_some(), "the chart has its table toggle");
        if let Some(toggle) = toggle {
            window.click(&toggle).idle(4);
        }
    }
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

/// The names of the table's column headers and cells.
fn table(window: &Fixture) -> Vec<String> {
    let mut all = names_of(window, AccessRole::ColumnHeader);
    all.extend(names_of(window, AccessRole::Cell));
    all
}

fn texts(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

#[test]
fn with_no_part_on_the_chart_says_and_tabulates_only_its_series() {
    let window = window(false, true);
    let said = summary(&window);
    assert!(said.contains("Savings from") && said.contains("in all from"), "{said}");
    for part in ["Net worth", "Today", "Move house", "Stages", "Ages", "mark"] {
        assert!(!said.contains(part), "no {part} in {said}");
    }
    let shown = table(&window);
    for header in ["Period", "Savings", "Mortgage"] {
        assert!(shown.iter().any(|t| t == header), "the table has {header}: {shown:?}");
    }
    for header in ["Net worth", "Alex's age", "Stage", "Recorded or projected", "Marks"] {
        assert!(!shown.iter().any(|t| t == header), "no column {header}: {shown:?}");
    }
    assert!(names_of(&window, AccessRole::Button).iter().all(|n| !n.starts_with("Move house")), "no mark to press");
}

#[test]
fn with_every_part_on_the_summary_and_the_table_say_what_the_picture_shows() {
    let window = window(true, true);
    let said = summary(&window);
    for part in
        ["Net worth from", "Today: recorded to 2027, projected from 2028", "Move house in 2027", "A gift in 2027"]
    {
        assert!(said.contains(part), "the summary says {part}: {said}");
    }
    for part in ["Working from 2026 to 2027", "Retired from 2028 to 2029", "Alex aged 60 to 63"] {
        assert!(said.contains(part), "the summary says {part}: {said}");
    }
    let shown = table(&window);
    for header in ["Net worth", "Alex's age", "Stage", "Recorded or projected", "Marks"] {
        assert!(shown.iter().any(|t| t == header), "the table has the column {header}: {shown:?}");
    }
    for cell in ["Move house, A gift", "Retired", "recorded", "projected", "63"] {
        assert!(shown.iter().any(|t| t == cell), "the table shows {cell}: {shown:?}");
    }
}

#[test]
fn a_mark_is_a_named_control_that_puts_the_readout_on_its_period_and_says_so() {
    let mut window = window(true, false);
    let buttons = names_of(&window, AccessRole::Button);
    for name in ["Move house, 2027", "A gift, 2027"] {
        assert!(buttons.iter().any(|b| b == name), "the mark is a button named {name}: {buttons:?}");
    }
    // The readout starts on the last year.
    assert!(texts(&window).iter().any(|t| t.starts_with("2029:") && t.contains("Retired")), "{:?}", texts(&window));
    let reached = tab_to(&mut window, "Move house");
    assert!(focused_name(&window).starts_with("Move house"), "Tab reaches the mark: {reached:?}");
    let said = said_after(&mut window, 4, |w| {
        w.key(Key::Enter, Modifiers::NONE).idle(4);
    });
    let readout = texts(&window).into_iter().find(|t| t.starts_with("2027:")).unwrap_or_default();
    assert!(readout.contains("marks: Move house, A gift"), "the readout is on the mark's year and names it: {readout}");
    assert!(readout.contains("recorded") && readout.contains("Alex aged 61"), "{readout}");
    assert!(readout.contains("Net worth"), "the line's value is read out: {readout}");
    let readouts = said.iter().filter(|s| s.starts_with("2027:")).count();
    assert_eq!(readouts, 1, "the readout is announced, once: {said:?}");
    assert!(focused_name(&window).starts_with("Move house"), "the focus stays on the mark");
}
