//! What the results screens' charts share (docs/07 §11.4, §11.7 C9): the "show as table" toggle, and a chart's data as
//! a craft-ui table that a screen reader walks by row and column.
//!
//! A chart of `retirecraft-charts` paints only. The screen shows it in a `Picture` named by a sentence of its numbers,
//! a slider steps through its points and speaks each one, and this toggle puts the same numbers in a table.

use crate::i18n::tr;
use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource};
use craft::egui::Ui;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, ColumnSpec, Props as _, SelectMode, Show as _, ShowCollection as _, Sizing};
use craft::ui::list::ListRow;
use craft::ui::table::Table;
use std::borrow::Cow;

/// A chart's numbers as rows of text: a heading for each column, the first naming the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableData {
    /// The table's name: the chart's heading, so it says what the amounts are in (C6).
    pub label: String,
    /// The columns' headings, the row names' first.
    pub headers: Vec<String>,
    /// The rows, each a cell for each heading, the row's name first.
    pub rows: Vec<Vec<String>>,
}

/// The rows as the table's source, keyed by position.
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
    let toggle = ToggleButton::new(tr("Show as table"), Bind::given(*on)).description(description).show(ui);
    if toggle.clicks > 0 {
        *on = !*on;
    }
}

/// `data` as a table, at its full height inside the screen's scroll: one Tab stop, the arrow keys move along the
/// rows, and each cell is a node with its column. Two tables on one screen have different names.
pub fn table(ui: &mut Ui, data: &TableData) {
    let columns: Vec<ColumnSpec> = data
        .headers
        .iter()
        .enumerate()
        .map(|(i, header)| {
            let key = ColumnKey::index(u32::try_from(i).unwrap_or(u32::MAX));
            let spec = ColumnSpec::new(key, header.clone(), ColumnWidth::fill(1.0));
            if i == 0 { spec } else { spec.numeric() }
        })
        .collect();
    let rows = &data.rows;
    Table::<usize>::new(data.label.clone(), columns)
        // The table's name is its chart's heading, one to a screen: its id.
        .id_salt(data.label.as_str())
        .select(SelectMode::Single)
        .sizing(Sizing::FillWidth)
        // The screens scroll as a whole, so the table takes all its rows' height and owns no scroll (16.3).
        .natural_height(true)
        .show_items(ui, &Rows(rows), &mut |&at, icx| {
            let cells = rows.get(at).map(Vec::as_slice).unwrap_or_default();
            let mut row =
                ListRow::new(cells.first().cloned().unwrap_or_default()).cells(icx.cells()).striped(at % 2 == 1);
            for (i, cell) in cells.iter().enumerate().skip(1) {
                row = row.cell(ColumnKey::index(u32::try_from(i).unwrap_or(u32::MAX)), cell.clone());
            }
            row
        });
}
