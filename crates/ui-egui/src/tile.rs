//! The key-figure tile (docs/ui-style-guide.md §8, #561): one large figure, a short label over it and one line under it
//! saying what the figure means. A row of tiles ([`key_figures`]) sits above the chart of a results screen, so the
//! few numbers a reader came for are the first thing on it. Results → Overview uses it first; Cash flow (#639), Net
//! worth (#640) and Uncertainty (#641) reuse it.
//!
//! A tile is one accessible group whose name is the label, the figure and the line in one sentence, so it starts with
//! the visible label (AGENTS.md rule 21). Its three texts are left out of the tree, so a screen reader says the
//! figure once, in full, and not as three loose fragments. The tile is a figure, never a verdict: it carries no
//! colour for good or bad, and what it says is in words (R17).
//!
//! The tiles of a row share its width and are as high as the tallest, as task tiles are
//! ([`crate::screens::task::tile_grid`]): the heights the last pass measured are kept under the row's key, and a
//! height that changed draws the window again, so the edges line up whatever the width and the size of the text.
//! Sizes, gaps and colours are the panel's, from theme tokens.
//!
//! This is an app copy of a card, which AGENTS.md rule 9 asks us not to make: craft-libs has no key-figure card at
//! rev 58cc5b8 (craft-libs CL-38 in `docs/craft-libs-requests.md`, not yet raised). When craft-libs has one, it
//! replaces this module.

use crate::i18n::trf;
use crate::panel::Panel;
use crate::pass;
use craft::behavior::ColumnWidth;
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::ui::contract::{Gap, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::{Shade, Text};
use craft::ui::layout::CellAlign;
use craft::ui::layout_components::Grid;
use craft::ui::runtime::env::Env;

/// The columns of a row of one to four tiles: each takes an equal share of the width.
const COLUMNS: [&[ColumnWidth]; 4] = [
    &[ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
];

/// One key figure: its label, its figure and the line that says what it means. All three are already in the words of
/// the region in use (the figure is written by [`crate::format`], so money is in whole units on every screen).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyFigure {
    label: String,
    figure: String,
    line: String,
    name: Option<String>,
}

impl KeyFigure {
    /// A tile: the short `label` over the large `figure`, then one `line` saying what it means, as a whole sentence.
    /// A figure with nothing to show is a plain sentence in `figure` or `line`, never a blank or a dash.
    pub fn new(label: impl Into<String>, figure: impl Into<String>, line: impl Into<String>) -> KeyFigure {
        KeyFigure { label: label.into(), figure: figure.into(), line: line.into(), name: None }
    }

    /// The tile named `name` for a screen reader instead of its own sentence. The name must start with the label.
    pub fn named(mut self, name: impl Into<String>) -> KeyFigure {
        self.name = Some(name.into());
        self
    }

    /// The label shown over the figure.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The large figure.
    pub fn figure(&self) -> &str {
        &self.figure
    }

    /// The line under the figure.
    pub fn line(&self) -> &str {
        &self.line
    }

    /// What a screen reader reads for the tile: its label, then its figure and its line, in one sentence.
    pub fn sentence(&self) -> String {
        match &self.name {
            Some(name) => name.clone(),
            None => trf(
                "{label}: {figure}. {line}",
                &[("label", &self.label), ("figure", &self.figure), ("line", &self.line)],
            ),
        }
    }

    /// Draws the tile as a panel: label, figure and line, with the panel's edge, at least `least` high.
    /// Returns the height its content takes, for the row to share.
    fn show(&self, ui: &mut Ui, least: Option<f32>) -> f32 {
        let mut panel = Panel::untitled().named(self.sentence());
        if let Some(least) = least {
            panel = panel.least_height(least);
        }
        let (_, natural) = panel.show_measured(ui, |ui| {
            let label = Text::new(self.label.clone()).role(TypeRole::Label).shade(Shade::Muted).show(ui);
            let figure = Text::new(self.figure.clone()).role(TypeRole::Display).show(ui);
            let line = Text::new(self.line.clone()).shade(Shade::Muted).show(ui);
            // The tile's name says all three, so none of them is a node of its own. Only the nodes the texts wrote in
            // this run: a measuring run writes none.
            let ctx = ui.ctx().clone();
            for text in [label, figure, line] {
                if ctx.has_accesskit_node(text.id) {
                    ctx.accesskit_node_builder(text.id, |node| node.set_hidden());
                }
            }
        });
        natural
    }
}

/// Shows `tiles` in one row that wraps to the width, in reading order so Tab and a screen reader follow it, each tile
/// as high as the tallest of its row. `key` tells this row from another on the same screen: it holds the heights the
/// last pass measured.
///
/// A tile is at least a dialog's least content wide (`size.dialog.least`), and as many sit in a row as fit, up to
/// four.
pub fn key_figures(ui: &mut Ui, key: &str, tiles: &[KeyFigure]) {
    if tiles.is_empty() {
        return;
    }
    // The row takes the whole width it is given, whatever else the screen shows: else a measuring run sizes its fill
    // columns from the tiles' own unwrapped width, and a tile spills past its cell (as for task tiles, #515 review).
    let room = ui.available_width();
    if room.is_finite() {
        ui.set_min_width(room);
    }
    let tokens = Env::of(ui).tokens.clone();
    let least = LeastWidth::Dialog.points(&tokens);
    let gap = tokens.space.gap.section;
    let fit = ((ui.available_width() + gap) / (least + gap)).floor();
    // A count of columns, from one to the most: the cast is of a whole number in that range.
    let columns = (fit.clamp(1.0, COLUMNS.len() as f32) as usize).min(tiles.len());
    let layout = COLUMNS.get(columns.saturating_sub(1)).copied().unwrap_or(COLUMNS[0]);
    let id = ui.scope_id().with(key).with("key-figure-heights");
    let kept: Vec<f32> = ui.ctx().data(|d| d.get_temp::<Vec<f32>>(id)).unwrap_or_default();
    let mut heights = vec![0.0_f32; tiles.len().div_ceil(columns)];
    Grid::new(layout).sizing(Sizing::FillWidth).cells(CellAlign::Top).gap(Gap::Section).show(ui, |ui, _| {
        for (at, tile) in tiles.iter().enumerate() {
            let row = at / columns;
            let tallest = kept.get(row).copied().filter(|h| *h > 0.0);
            let natural = tile.show(ui, tallest);
            if let Some(slot) = heights.get_mut(row) {
                *slot = slot.max(natural);
            }
        }
    });
    // A height that changed is the tiles' next pass's: the window draws again to give it them.
    let moved = kept.len() != heights.len() || kept.iter().zip(&heights).any(|(was, now)| (was - now).abs() > 0.5);
    if pass::real(ui.ctx()) && moved {
        ui.ctx().data_mut(|d| d.insert_temp(id, heights));
        ui.ctx().request_discard("the key-figure tiles' row heights changed");
    }
}
