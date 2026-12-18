//! The pieces hubs and tasks share (docs/ui-style-guide.md §2–§4, #455, #473): the grid of task tiles, a task's first
//! question, and the fold a chart's notes go in.

use crate::accounts::focused_name;
use crate::overview::{expanded, open_fold};
use craft::behavior::IconId;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Rect, vec2};
use craft::ui::contract::{Role, Show as _};
use craft::ui::display::Text;
use craft::ui::testing::Fixture;
use retirecraft_ui::screens::fields::{Buffers, ChartKind, ChartNotes, ChartParts, SeriesChart, series_chart_with};
use retirecraft_ui::screens::task::{TaskPlace, TaskTile, TileStatus, WhichItem, tile_grid, which_item};
use retirecraft_ui::shell::Intent;
use std::cell::RefCell;
use std::rc::Rc;

/// Three tiles whose descriptions differ in length, so their own heights differ.
fn tiles() -> Vec<TaskTile> {
    let tile = |title: &str, description: &str| TaskTile {
        icon: IconId::new("layers"),
        title: title.to_owned(),
        description: description.to_owned(),
        status: TileStatus::Nothing,
    };
    vec![
        tile("Add or change a short thing", "One line."),
        tile(
            "Add or change a long thing",
            "A description long enough to wrap over several lines in a tile, so that this tile's own height is more \
             than the others': its words go on, and on, past the width of one line, and then past another, and then \
             past another again.",
        ),
        tile("Add or change a third thing", "One line too."),
    ]
}

/// The bounds of each tile, by its title: a tile is a group named by its title.
fn tile_bounds(window: &Fixture, tiles: &[TaskTile]) -> Vec<Rect> {
    let tree = window.tree();
    tiles
        .iter()
        .filter_map(|tile| {
            tree.keys()
                .into_iter()
                .filter(|k| {
                    tree.name_of(*k) == Some(tile.title.as_str())
                        && tree.role_of(*k) == Some(Role::Node(AccessRole::Group))
                })
                .find_map(|k| tree.bounds_of(k))
        })
        .collect()
}

#[test]
fn the_tiles_of_a_row_are_as_high_as_the_tallest_and_a_narrow_window_wraps_them() {
    let shown = tiles();
    let drawn = shown.clone();
    let mut window = Fixture::new(move |ui| {
        tile_grid(ui, "test.tiles", &drawn, None);
    });
    window.window(vec2(1280.0, 720.0)).idle(6);
    let wide = tile_bounds(&window, &shown);
    assert_eq!(wide.len(), shown.len(), "each tile is a group named by its title: {wide:?}");
    let first = wide[0];
    for (tile, rect) in shown.iter().zip(&wide) {
        assert!((rect.top() - first.top()).abs() < 0.5, "{} is in the first row: {wide:?}", tile.title);
        assert!((rect.bottom() - first.bottom()).abs() < 0.5, "{} is as high as the tallest: {wide:?}", tile.title);
    }
    // Too narrow for two side by side: one under another, in reading order, each its own height.
    window.window(vec2(480.0, 1400.0)).idle(6);
    let narrow = tile_bounds(&window, &shown);
    assert_eq!(narrow.len(), shown.len());
    assert!(narrow.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "they wrap into a column: {narrow:?}");
    assert!(narrow[1].height() > narrow[0].height() + 1.0, "a tile alone in its row keeps its own height: {narrow:?}");
}

/// What a window drawing [`which_item`] is given, and what it got back.
#[derive(Default)]
struct Asked {
    /// The task's choice: an item's key, or `None` for a new one.
    chosen: Option<u32>,
    /// Whether "A new one" is offered.
    new_one: bool,
    /// Whether the choice made takes the focus.
    focus: bool,
    /// Each choice `which_item` said was made, in order.
    picked: Vec<Option<u32>>,
}

/// A window drawing a first question over two items, as `asked` says.
fn question(asked: &Rc<RefCell<Asked>>) -> Fixture {
    let items = vec![
        WhichItem { key: 1, name: "Salary".to_owned(), detail: "Thirty a year".to_owned() },
        WhichItem { key: 2, name: "Pension".to_owned(), detail: "Ten a year".to_owned() },
    ];
    let asked = Rc::clone(asked);
    let mut window = Fixture::new(move |ui| {
        let (chosen, new_one, focus) = {
            let a = asked.borrow();
            (a.chosen, a.new_one, a.focus)
        };
        if let Some(picked) = which_item(ui, "Which thing", &items, new_one, &chosen, focus, None) {
            let mut a = asked.borrow_mut();
            a.chosen = picked;
            a.picked.push(picked);
        }
    });
    window.window(vec2(800.0, 600.0)).idle(4);
    window
}

#[test]
fn the_first_question_offers_each_item_then_a_new_one_and_says_the_choice_made() {
    let asked = Rc::new(RefCell::new(Asked { new_one: true, ..Asked::default() }));
    let mut window = question(&asked);
    for name in ["Salary", "Pension", "A new one"] {
        assert!(window.by_label(name).is_some(), "{name} is a choice");
    }
    let tree = window.tree();
    let words: Vec<String> = tree
        .keys()
        .into_iter()
        .flat_map(|k| [tree.name_of(k), tree.description_of(k)])
        .flatten()
        .map(str::to_owned)
        .collect();
    for detail in ["Thirty a year", "Ten a year"] {
        assert!(words.iter().any(|w| w.contains(detail)), "each item's detail is said: {detail} in {words:?}");
    }
    assert!(asked.borrow().picked.is_empty(), "nothing is chosen by drawing it");
    let pension = window.by_label("Pension");
    assert!(pension.is_some());
    if let Some(pension) = pension {
        window.click(&pension).idle(4);
    }
    assert_eq!(asked.borrow().picked, vec![Some(2)], "the item clicked is said once, by its key");
    let new = window.by_label("A new one");
    if let Some(new) = new {
        window.click(&new).idle(4);
    }
    assert_eq!(asked.borrow().picked, vec![Some(2), None], "and a new one, as none");
    // An item chosen, with no new one to offer: only the items.
    {
        let mut a = asked.borrow_mut();
        a.chosen = Some(1);
        a.new_one = false;
    }
    window.idle(4);
    assert!(window.by_label("A new one").is_none(), "a new one is offered only when asked");
    assert!(window.by_label("Salary").is_some() && window.by_label("Pension").is_some());
}

#[test]
fn the_first_question_says_nothing_when_the_choice_made_is_chosen_again() {
    let asked = Rc::new(RefCell::new(Asked { chosen: Some(2), new_one: true, ..Asked::default() }));
    let mut window = question(&asked);
    let pension = window.by_label("Pension");
    assert!(pension.is_some(), "the choice made is offered");
    if let Some(pension) = pension {
        window.click(&pension).idle(4);
    }
    assert!(asked.borrow().picked.is_empty(), "choosing it again is no change: {:?}", asked.borrow().picked);
    assert_eq!(asked.borrow().chosen, Some(2));
}

#[test]
fn the_first_question_s_choice_takes_the_focus_when_asked() {
    let asked = Rc::new(RefCell::new(Asked { chosen: Some(2), new_one: true, ..Asked::default() }));
    let mut window = question(&asked);
    assert!(
        !focused_name(&window).starts_with("Pension"),
        "nothing takes the focus unasked: {}",
        focused_name(&window)
    );
    asked.borrow_mut().focus = true;
    window.idle(4);
    assert!(focused_name(&window).starts_with("Pension"), "the choice made takes it: {}", focused_name(&window));
    assert!(asked.borrow().picked.is_empty(), "taking the focus chooses nothing");
}

/// A note the screen draws about the chart.
const NOTE: &str = "A note the screen draws under the chart.";

/// The line on reading a stacked chart.
const KEY_LINE: &str = "Each bar piles the series named in the legend";

/// A window drawing a series chart with a warning and a note, its notes folded when `folded` is set.
fn series_window(folded: bool) -> Fixture {
    let mut buffers = Buffers::default();
    let warnings = vec!["Something about these amounts needs a look.".to_owned()];
    let labels = vec!["2030".to_owned(), "2031".to_owned()];
    let series = vec![("Savings".to_owned(), vec![10.0, 20.0])];
    let mut window = Fixture::new(move |ui| {
        let chart = SeriesChart {
            heading: "Savings by year",
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: "GBP",
            shares: false,
            point: "Year shown",
            parts: ChartParts::default(),
        };
        let notes = if folded { ChartNotes::Folded { warnings: &warnings, undated: &[] } } else { ChartNotes::Shown };
        series_chart_with(ui, "test.chart", &chart, &mut buffers, notes, |ui, _| {
            Text::new(NOTE).show(ui);
        });
    });
    window.window(vec2(1000.0, 900.0)).idle(6);
    window
}

/// Whether the window paints a text that holds `part`.
fn paints(window: &Fixture, part: &str) -> bool {
    window.texts().iter().any(|t| t.text.contains(part))
}

#[test]
fn a_series_chart_s_notes_fold_into_about_this_chart_with_their_count_outside() {
    let about = "About this chart";
    let shown = series_window(false);
    assert!(paints(&shown, NOTE) && paints(&shown, KEY_LINE), "shown, the notes are under the chart");
    assert_eq!(expanded(&shown, about), None, "with no fold");
    let mut window = series_window(true);
    let count = window.texts().iter().map(|t| t.text.clone()).find(|t| t.contains(about));
    assert!(
        count.as_deref().is_some_and(|c| c.starts_with('1') && c.contains("warning")),
        "counted outside: {count:?}"
    );
    assert_eq!(expanded(&window, about), Some(false), "the fold starts closed");
    assert!(!paints(&window, NOTE) && !paints(&window, KEY_LINE), "the notes and the key line are folded away");
    open_fold(&mut window, about);
    assert!(paints(&window, NOTE) && paints(&window, KEY_LINE), "the open fold holds them");
}

#[test]
fn a_task_s_binding_names_what_changed_when_closing_and_when_refusing() -> crate::accounts::Got<()> {
    let (_dir, mut shell) = crate::accounts::uk_shell()?;
    let opened = TaskPlace::of(&shell);
    assert_eq!(opened.closes(&TaskPlace::of(&shell), true), None, "nothing changed: the task stays");
    assert_eq!(opened.refuses(&TaskPlace::of(&shell)), None);
    shell.apply(Intent::SetWhatIf(true));
    let now = TaskPlace::of(&shell);
    let closes = opened.closes(&now, false).unwrap_or_default();
    assert!(closes.starts_with("What-if was switched on"), "{closes}");
    let refuses = opened.refuses(&now).unwrap_or_default();
    assert!(refuses.starts_with("What-if was switched on") && refuses.contains("nothing was saved"), "{refuses}");
    Ok(())
}
