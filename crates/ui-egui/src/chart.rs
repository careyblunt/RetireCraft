//! What the screens' charts and tables share (docs/07 §11.4, §11.7 C9): the "show as table" toggle, and rows of text
//! as a craft-ui table that a screen reader walks by row and column.
//!
//! A chart of `retirecraft-charts` paints only. The screen shows it in a `Picture` named by a sentence of its numbers,
//! a slider steps through its points and speaks each one, and this toggle puts the same numbers in a table.

use crate::flat::{self, flat};
use crate::i18n::tr;
use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource};
use craft::egui::Ui;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{
    Bind, ColumnAlign, ColumnSpec, Outcome as _, Props as _, SelectMode, Show as _, ShowCollection as _, Sizing,
};
use craft::ui::list::ListRow;
use craft::ui::runtime::env::{Env, EnvValue};
use craft::ui::table::Table;
use retirecraft_charts::ChartStyle;
use std::borrow::Cow;

/// Whether the charts draw fill patterns: the app's "Patterns on charts" setting (#556), which the app sets at the root
/// of every frame, so each chart reads the same value in a frame. Off where nothing sets it, as the setting is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChartPatterns(pub bool);

impl EnvValue for ChartPatterns {
    fn root() -> Self {
        ChartPatterns(false)
    }
}

impl craft::ui::contract::MemoProps for ChartPatterns {
    fn key(&self, key: &mut craft::ui::contract::MemoKey) {
        key.write(&[u8::from(self.0)]);
    }
}

/// Whether the charts under `ui` draw fill patterns ([`ChartPatterns`]).
pub fn patterns(ui: &Ui) -> bool {
    Env::of(ui).get::<ChartPatterns>().0
}

/// `style` with fill patterns as the setting has them under `ui`.
pub fn with_setting(ui: &Ui, style: ChartStyle) -> ChartStyle {
    style.with_patterns(patterns(ui))
}

/// A table's numbers as rows of text: a heading for each column, the first naming the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableData {
    /// The table's name: the chart's heading, so it says what the amounts are in (C6).
    pub label: String,
    /// The columns' headings, the row names' first.
    pub headers: Vec<String>,
    /// The rows, each a cell for each heading, the row's name first.
    pub rows: Vec<Vec<String>>,
}

/// How wide a table's columns are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widths {
    /// The columns share the width equally.
    Fill,
    /// Every column is as wide as its widest cell or its heading, whichever is wider, so no amount or heading is cut
    /// short.
    Amounts,
    /// Every column is as wide as its widest cell or its heading, so no name is cut short, except the columns at the
    /// positions `wrap` lists: they share the width that is left and wrap their text onto more lines. The first column
    /// names the rows and never wraps.
    Text {
        /// The positions of the columns that wrap.
        wrap: &'static [usize],
    },
}

/// How a table is shown. [`TableOptions::full_height`] and [`TableOptions::amounts`] are the two ways the screens show
/// one.
#[derive(Clone, Copy, Debug)]
pub struct TableOptions {
    /// How wide the columns are.
    pub widths: Widths,
    /// The most rows shown at once: past them the table scrolls the rest in its own scroll, which it owns inside the
    /// screen's scroll too, since its height is bounded. `None` shows every row at its full height, owning no scroll.
    pub max_rows: Option<u16>,
    /// What the table says when it has no rows.
    pub empty: Option<&'static str>,
    /// How many rows may be picked.
    pub select: SelectMode,
    /// How the table takes the space it is given.
    pub sizing: Sizing,
    /// The table's id comes from its name, so two tables on one screen must have different names.
    pub named_id: bool,
    /// Every other row is striped.
    pub striped: bool,
}

impl TableOptions {
    /// A results screen's table: every row at its full height inside the screen's scroll, the columns sharing the
    /// width, one row picked at a time and every other striped.
    pub fn full_height() -> TableOptions {
        TableOptions {
            widths: Widths::Fill,
            max_rows: None,
            empty: None,
            select: SelectMode::Single,
            sizing: Sizing::FillWidth,
            named_id: true,
            striped: true,
        }
    }

    /// An editing screen's table of recorded amounts: columns as wide as their amounts and headings, at most
    /// [`TABLE_ROWS`] rows shown at once, and "Nothing yet" when there are none.
    pub fn amounts() -> TableOptions {
        TableOptions {
            widths: Widths::Amounts,
            max_rows: Some(TABLE_ROWS),
            empty: Some(tr("Nothing yet")),
            select: SelectMode::Multi,
            sizing: Sizing::Fill,
            named_id: false,
            striped: false,
        }
    }
}

/// The most rows a table of recorded amounts shows at once; it scrolls the rest, so a long schedule keeps the page's
/// own scroll short.
pub const TABLE_ROWS: u16 = 10;

/// The rows as the table's source, keyed by position: each row's first cell names it.
struct Rows<'a>(&'a [Vec<String>]);

impl DisplayOrder<usize> for Rows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).and_then(|row| row.first()).map(|name| Cow::Borrowed(name.as_str()))
    }
}

impl ItemSource<usize> for Rows<'_> {}

/// The toggle that shows a chart's numbers as a table, in place of the picture. It changes what the screen draws, not
/// the household, so it is the view's own state.
pub fn table_toggle(ui: &mut Ui, on: &mut bool) {
    let description = if *on {
        tr("Shows the chart again in place of the table.")
    } else {
        tr("Shows the chart's numbers as a table, in place of the picture.")
    };
    let toggle = flat(ui, |ui| {
        ToggleButton::new(tr("Show as table"), Bind::given(*on))
            .icon(flat::TABLE_OFF)
            .on_icon(flat::TABLE_ON)
            .description(description)
            .show(ui)
    });
    if toggle.clicks > 0 {
        *on = !*on;
    }
}

/// The key of a table's column `i`.
fn column(i: usize) -> ColumnKey {
    ColumnKey::index(u32::try_from(i).unwrap_or(u32::MAX))
}

/// `data` as a read-only table shown as `options` say: one Tab stop, the arrow keys move along the rows, and each cell
/// is a node with its column.
pub fn table(ui: &mut Ui, data: &TableData, options: &TableOptions) -> craft::egui::Id {
    let columns: Vec<ColumnSpec> = data
        .headers
        .iter()
        .enumerate()
        .map(|(i, header)| match (options.widths, i) {
            (Widths::Fill, 0) => ColumnSpec::new(column(i), header.clone(), ColumnWidth::fill(1.0)),
            (Widths::Fill, _) => ColumnSpec::new(column(i), header.clone(), ColumnWidth::fill(1.0)).numeric(),
            (Widths::Amounts | Widths::Text { .. }, 0) => {
                ColumnSpec::new(column(i), header.clone(), ColumnWidth::Content)
            }
            (Widths::Text { wrap }, _) if wrap.contains(&i) => {
                ColumnSpec::new(column(i), header.clone(), ColumnWidth::fill(1.0))
            }
            // At the end edge, as `numeric` puts it, but without its tabular figures: craft-ui measures a cell's width
            // in proportional figures and paints it in tabular ones, so a column as wide as its content would cut it
            // short.
            (Widths::Amounts | Widths::Text { .. }, _) => {
                ColumnSpec::new(column(i), header.clone(), ColumnWidth::Content).align(ColumnAlign::End)
            }
        })
        .collect();
    let rows = &data.rows;
    let mut shown = Table::<usize>::new(data.label.clone(), columns)
        .select(options.select)
        .sizing(options.sizing)
        // Without a row cap the table takes all its rows' height and owns no scroll, so it sits in the screen's (16.3).
        .natural_height(options.max_rows.is_none());
    if options.named_id {
        shown = shown.id_salt(data.label.as_str());
    }
    if let Some(empty) = options.empty {
        shown = shown.empty(empty);
    }
    if let Some(max) = options.max_rows {
        shown = shown.max_rows(max);
    }
    let striped = options.striped;
    let wraps = |i: usize| matches!(options.widths, Widths::Text { wrap } if wrap.contains(&i));
    let out = shown.show_items(ui, &Rows(rows), &mut |&at, icx| {
        let cells = rows.get(at).map(Vec::as_slice).unwrap_or_default();
        let mut row =
            ListRow::new(cells.first().cloned().unwrap_or_default()).cells(icx.cells()).striped(striped && at % 2 == 1);
        for (i, cell) in cells.iter().enumerate().skip(1) {
            row = if wraps(i) { row.cell_lines(column(i), cell.clone()) } else { row.cell(column(i), cell.clone()) };
        }
        row
    });
    out.response().id
}
