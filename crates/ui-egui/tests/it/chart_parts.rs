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
    let events = vec![(1, "Move house".to_owned()), (1, "A gift".to_owned())];
    window_of(events, vec2(1280.0, 1200.0), parts, table)
}

/// [`window`] with the marks `events` (period, label), `size` large.
fn window_of(events: Vec<(usize, String)>, size: craft::egui::Vec2, parts: bool, table: bool) -> Fixture {
    window_as(ChartKind::Stacked, events, size, parts, table)
}

/// [`window_of`] drawn as a chart of `kind`.
fn window_as(
    kind: ChartKind,
    events: Vec<(usize, String)>,
    size: craft::egui::Vec2,
    parts: bool,
    table: bool,
) -> Fixture {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    let labels: Vec<String> = (2026..2030).map(|y| y.to_string()).collect();
    let series = vec![
        ("Savings".to_owned(), vec![100_000.0, 110_000.0, 120_000.0, 130_000.0]),
        ("Mortgage".to_owned(), vec![-80_000.0, -60_000.0, -40_000.0, -20_000.0]),
    ];
    let ages: Vec<String> = (60..64).map(|a| a.to_string()).collect();
    let mut window = Fixture::new(move |ui| {
        let events: Vec<EventMark<'_>> =
            events.iter().map(|(period, label)| EventMark { period: *period, label }).collect();
        let stages = [
            Stage { label: "Working", first: 0, last: 1 },
            Stage { label: "Retired", first: 2, last: 3 },
            Stage { label: "Part-time", first: 1, last: 2 },
        ];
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
                skip_zero: false,
                zero_line: false,
                skip_missing: false,
            }
        } else {
            ChartParts::default()
        };
        let chart = SeriesChart {
            heading: HEADING,
            labels: &labels,
            series: &series,
            kind,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: chart_parts,
        };
        series_chart(ui, "test.parts", &chart, &mut buffers.borrow_mut());
    });
    window.window(size).idle(4);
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
    assert!(readout.contains("stages: Working and Part-time"), "every stage of the year, as a list: {readout}");
    assert!(readout.contains("Net worth"), "the line's value is read out: {readout}");
    assert!(!readout.contains("in all"), "the total is said once, as the line's: {readout}");
    let readouts = said.iter().filter(|s| s.starts_with("2027:")).count();
    assert_eq!(readouts, 1, "the readout is announced, once: {said:?}");
    assert!(focused_name(&window).starts_with("Move house"), "the focus stays on the mark");
}

/// The cells of the table's row for `period`: those level with the cell that names it.
fn row(window: &Fixture, period: &str) -> Vec<String> {
    let tree = window.tree();
    let cells = tree.with_role(Role::Node(AccessRole::Cell));
    let Some(y) = cells.iter().find(|k| tree.name_of(**k) == Some(period)).and_then(|k| tree.bounds_of(*k)) else {
        return Vec::new();
    };
    cells
        .iter()
        .filter(|k| tree.bounds_of(**k).is_some_and(|b| (b.center().y - y.center().y).abs() < 1.0))
        .filter_map(|k| tree.name_of(*k).map(str::to_owned))
        .collect()
}

/// The digits of `text`, as a number.
fn digits(text: &str) -> Option<u64> {
    let d: String = text.chars().filter(char::is_ascii_digit).collect();
    d.parse().ok()
}

#[test]
fn each_row_of_the_table_says_its_own_side_of_the_divider_and_the_line_s_value() {
    let window = window(true, true);
    let first = row(&window, "2026");
    let third = row(&window, "2028");
    assert!(first.iter().any(|c| c == "recorded") && !first.iter().any(|c| c == "projected"), "{first:?}");
    assert!(third.iter().any(|c| c == "projected") && !third.iter().any(|c| c == "recorded"), "{third:?}");
    // 2027: savings of 110,000 less a mortgage of 60,000.
    let second = row(&window, "2027");
    assert!(second.iter().any(|c| digits(c) == Some(50_000)), "the line's column has the total: {second:?}");
    assert!(second.iter().any(|c| c == "Move house, A gift"), "{second:?}");
    assert!(second.iter().any(|c| c == "Working, Part-time"), "every stage of the year is named: {second:?}");
}

#[test]
fn the_key_line_says_what_the_parts_on_show() {
    let window = window(true, false);
    let key = texts(&window).into_iter().find(|t| t.starts_with("Each bar piles")).unwrap_or_default();
    for part in ["dashed line with diamond markers is Net worth", "Before Today", "drawn hollow", "stages", "boxes"] {
        assert!(key.contains(part), "the key line says {part}: {key}");
    }
    let plain = window_of(Vec::new(), vec2(1280.0, 1200.0), false, false);
    let key = texts(&plain).into_iter().find(|t| t.starts_with("Each bar piles")).unwrap_or_default();
    assert!(!key.contains("hollow") && !key.contains("stages"), "with no parts, the key is as it was: {key}");
    // On a line chart the line is one more line, in a series' own style.
    let lines = window_as(ChartKind::Lines, Vec::new(), vec2(1280.0, 1200.0), true, false);
    let key = texts(&lines).into_iter().find(|t| t.starts_with("Each line is")).unwrap_or_default();
    assert!(key.contains("Net worth is one of the lines"), "the line is named as a line: {key}");
    assert!(!key.contains("diamond"), "and not as the stacks' line: {key}");
}

#[test]
fn a_focused_mark_has_a_ring_around_it() {
    let mut window = window(true, false);
    let tree = window.tree();
    let mark =
        tree.with_role(Role::Node(AccessRole::Button)).into_iter().find(|k| tree.name_of(*k) == Some("A gift, 2027"));
    let Some(bounds) = mark.and_then(|k| tree.bounds_of(k)) else {
        assert!(mark.is_some(), "the mark is a button");
        return;
    };
    let ringed = |shapes: &[craft::egui::Shape]| {
        shapes.iter().any(|s| match s {
            craft::egui::Shape::Rect(r) => {
                r.stroke.width > 0.0
                    && r.rect.contains_rect(bounds)
                    && r.rect.width() > bounds.width() + 0.5
                    && r.rect.width() < bounds.width() + 20.0
            }
            _ => false,
        })
    };
    assert!(!ringed(&window.frame_shapes()), "no ring before the mark has the focus");
    tab_to(&mut window, "A gift");
    assert!(focused_name(&window).starts_with("A gift"));
    assert!(ringed(&window.frame_shapes()), "a ring around the mark with the focus");
}

#[test]
fn marks_with_no_room_are_gathered_in_a_box_named_with_them_that_reads_out_their_period() {
    let events: Vec<(usize, String)> = (0..10).map(|i| (1, format!("Event {i}"))).collect();
    let mut window = window_of(events, vec2(800.0, 700.0), true, false);
    let buttons = names_of(&window, AccessRole::Button);
    let more = buttons.iter().find(|b| b.starts_with('+')).cloned().unwrap_or_default();
    assert!(more.contains("more, 2027: ") && more.contains("Event 9"), "a box names the marks it holds: {buttons:?}");
    let own = buttons.iter().filter(|b| b.starts_with("Event ")).count();
    assert!(own < 10 && own + more.matches("Event ").count() == 10, "each mark is named once: {buttons:?}");
    let reached = tab_to(&mut window, "+");
    assert!(focused_name(&window).starts_with('+'), "Tab reaches the box: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let readout = texts(&window).into_iter().find(|t| t.starts_with("2027:")).unwrap_or_default();
    assert!((0..10).all(|i| readout.contains(&format!("Event {i}"))), "the readout lists every mark: {readout}");
}

/// The key line calls the stage strips patterned only while "Patterns on charts" draws them so (#556).
#[test]
fn the_key_line_calls_the_stage_strips_patterned_only_with_the_patterns_on() {
    let stages = [Stage { label: "Working", first: 0, last: 1 }];
    let parts = ChartParts { stages: &stages, ..ChartParts::default() };
    let strips =
        |patterns: bool| parts.key(true, patterns).into_iter().find(|l| l.contains("stages")).unwrap_or_default();
    let (on, off) = (strips(true), strips(false));
    assert!(on.contains("patterned strips"), "on: {on}");
    assert!(!off.is_empty() && !off.contains("patterned"), "off, the strips are still named: {off}");
}
