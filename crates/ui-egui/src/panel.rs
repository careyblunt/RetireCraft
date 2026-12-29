//! The bordered panel each chart and table sits in (#347): a framed area that keeps a chart's title, the picture or the
//! table, its key, its readout and its "Show as table" toggle together, apart from the rest of the screen.
//!
//! This is an app copy of a panel, which AGENTS.md rule 9 asks us not to make. craft-ui's own framed containers don't fit
//! yet, and `docs/craft-libs-requests.md` records the debt:
//! - craft-libs CL-1: `GroupBox` writes its title's heading level as 3 and `Panel` as 2 into AccessKit's zero-based
//!   field, so a screen reader announces them as 4 and 3, and neither can be told another. A chart's title would skip
//!   outline levels (#316, #323). `Panel` also brings a scroll area that fills the height and an F6 stop, which a
//!   framed chart needs neither of. So the title here goes through [`crate::outline`], at the level the screen's
//!   outline gives it.
//! - craft-libs CL-2: `line.border`, the edge `GroupBox`'s frame draws, is the page's own colour in dark mode, and
//!   `radius.panel` is 0. So the edge here is `line.frame` (the frame around a picture), which shows against
//!   `surface.background` in both modes (1.50:1 light, 1.93:1 dark in the default theme), and the corners are
//!   `radius.window` (windows and dialogs), the corner a card shares with a dialog.
//!
//! When craft-ui has both, a `GroupBox` at the right level replaces this module.
//!
//! The panel is laid out by craft-ui's `Stack`: it fills the width it is offered, pads its content by `space.pad.regular`
//! (inside panels), and spaces it by `space.gap.stack`. It has no fill of its own, so the page's surface shows through,
//! which is what the charts' colours are checked against. It is not a Tab stop, has no scroll and is no F6 region: Tab
//! and F6 go through it to the controls inside. A titled panel is a group named by its title, as craft-ui's titled
//! containers are, so a screen reader can tell where the chart and its parts end.
//!
//! A panel may also carry an icon on an accent tile before its title, with a short description under the title, as
//! the cards of a home screen have them (Start's panels, #424): [`Panel::icon`] and [`Panel::description`].

use crate::outline;
use craft::behavior::IconId;
use craft::egui::{Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use craft::ui::contract::{Gap, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::primitives::{IconSpec, paint_icon};
use craft::ui::runtime::env::{Env, Label};
use craft::ui::style::StyleCx;

/// How a panel's title is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// In heading type, as [`outline::heading_at`] draws it.
    Heading,
    /// In strong body type, as [`outline::subheading_at`] draws it.
    Subheading,
}

/// A panel: its title, if it has one, and where the title sits in the screen's outline.
#[derive(Clone, Debug)]
pub struct Panel {
    title: Option<(Label, usize, Look)>,
    /// The icon shown in an accent tile before the title.
    icon: Option<IconId>,
    /// The line under the title that says what the panel holds.
    description: Option<Label>,
    /// The least height of the panel, edge to edge.
    least_height: Option<f32>,
    /// The name of a panel that has no title, which says it as a whole ([`Panel::named`]).
    named: Option<Label>,
}

impl Panel {
    /// A panel titled `title` as a section of the screen: heading type, outline level 2 ([`outline::heading`]).
    pub fn new(title: impl Into<Label>) -> Panel {
        Panel::at(title, outline::SECTION_LEVEL)
    }

    /// A panel titled `title` in heading type at outline `level`: inside a section, a level below it.
    pub fn at(title: impl Into<Label>, level: usize) -> Panel {
        Panel {
            title: Some((title.into(), level, Look::Heading)),
            icon: None,
            description: None,
            least_height: None,
            named: None,
        }
    }

    /// A panel titled `title` in strong body type at outline `level`, where the screen showed the chart's or table's
    /// title as a sub-heading.
    pub fn sub_at(title: impl Into<Label>, level: usize) -> Panel {
        Panel {
            title: Some((title.into(), level, Look::Subheading)),
            icon: None,
            description: None,
            least_height: None,
            named: None,
        }
    }

    /// A panel with no title of its own: a table whose section heading also covers what is around it, which the table
    /// is named for.
    pub fn untitled() -> Panel {
        Panel { title: None, icon: None, description: None, least_height: None, named: None }
    }

    /// The panel named `name` as a whole, for a panel with no title of its own: a group a screen reader reads as `name`,
    /// whose parts the body leaves out of the tree, as a key-figure tile does ([`crate::tile`]). A titled panel is named
    /// by its title and ignores this.
    pub fn named(mut self, name: impl Into<Label>) -> Panel {
        self.named = Some(name.into());
        self
    }

    /// The panel with `icon` in an accent tile before its title, as a card of a home screen has it (#424). The icon is
    /// decoration: the title beside it names the panel.
    pub fn icon(mut self, icon: IconId) -> Panel {
        self.icon = Some(icon);
        self
    }

    /// The panel with `description`, a short line in muted type under its title saying what the panel holds.
    pub fn description(mut self, description: impl Into<Label>) -> Panel {
        self.description = Some(description.into());
        self
    }

    /// The panel at least `points` high, edge to edge: panels side by side given the height of the tallest, which
    /// [`Panel::show_measured`] gives back, so their edges line up (#424).
    pub fn least_height(mut self, points: f32) -> Panel {
        self.least_height = Some(points);
        self
    }

    /// Shows the panel in the flow of `ui`: its title, then what `body` draws. `body` may run twice in a pass, as any
    /// craft-ui body does (the measuring run, then the real run); the last run's value comes back.
    pub fn show<R>(self, ui: &mut Ui, body: impl FnMut(&mut Ui) -> R) -> Option<R> {
        self.show_measured(ui, body).0
    }

    /// [`Panel::show`], and the height the panel's content takes, edge to edge, whatever [`Panel::least_height`] adds:
    /// the height panels side by side share.
    pub fn show_measured<R>(self, ui: &mut Ui, mut body: impl FnMut(&mut Ui) -> R) -> (Option<R>, f32) {
        let pad = Env::of(ui).tokens.space.pad.regular;
        let mut natural = 0.0;
        let named = self.title.as_ref().map(|(title, _, _)| title.clone()).or_else(|| self.named.clone());
        let stack = || {
            let stack = Stack::new().pad(Pad::Regular).gap(Gap::Stack);
            match named.clone() {
                Some(title) => stack.label(title),
                None => stack,
            }
        };
        let mut content = |ui: &mut Ui| {
            let top = ui.min_rect().top();
            match self.icon.clone() {
                // The tile, then the title with the description under it.
                Some(icon) => {
                    Row::new().fill_width().gap(Gap::Section).show(ui, |ui, _| {
                        tile(ui, icon.clone());
                        Stack::new().fill_width().gap(Gap::Tight).show(ui, |ui, _| self.head(ui));
                    });
                }
                None => self.head(ui),
            }
            let inner = body(ui);
            natural = ui.min_rect().bottom() - top + 2.0 * pad;
            inner
        };
        // A panel given a least height fills the line of a row that high, as a child that fills a row's line does.
        let shown = match self.least_height {
            Some(least) => {
                let mut inner = None;
                Row::new().fill_width().least_height(least).show(ui, |ui, _| {
                    let shown = stack().fill().show(ui, |ui, _| content(ui));
                    edge(ui, shown.output.rect);
                    inner = shown.inner;
                });
                inner
            }
            None => {
                let shown = stack().fill_width().show(ui, |ui, _| content(ui));
                edge(ui, shown.output.rect);
                shown.inner
            }
        };
        (shown, natural)
    }
}

impl Panel {
    /// The panel's title, at its level in the outline, and its description under it.
    fn head(&self, ui: &mut Ui) {
        if let Some((title, level, look)) = &self.title {
            match look {
                Look::Heading => outline::heading_at(ui, title.clone(), *level),
                Look::Subheading => outline::subheading_at(ui, title.clone(), *level),
            };
        }
        if let Some(description) = &self.description {
            Text::new(description.clone()).shade(Shade::Muted).show(ui);
        }
    }
}

/// The accent tile a panel's `icon` stands on: a square a medium thumbnail high (`size.thumb.md`, the app icon's side in
/// the rail's banner), filled with the strong accent and its corners the controls' (`radius.control`), with the icon at
/// the rail's side (`size.icon.lg`) in the ink made for it (`text.on_strong`, which meets the text minimum on
/// `accent.strong`). The tile is decoration, so it has no node; the title beside it names the panel.
///
/// craft-libs CL-30: craft-ui has no icon tile, so this paints one. Undo: show craft-ui's tile here.
fn tile(ui: &mut Ui, icon: IconId) {
    let env = Env::of(ui);
    let tokens = &env.tokens;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(tokens.size.thumb.md), Sense::hover());
    let cx = StyleCx::of_env(ui.ctx(), &env);
    ui.painter().rect_filled(rect, tokens.shape.radius.control, cx.color(tokens.color.accent.strong).egui());
    let ink = cx.color(tokens.color.text.on_strong);
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(tokens.size.icon.lg));
    paint_icon(ui.painter(), tokens, env.view().direction(), glyph, &IconSpec::from(icon).color(ink));
}

/// Draws the panel's edge just inside `rect`, from theme tokens (CL-2).
fn edge(ui: &Ui, rect: craft::egui::Rect) {
    let env = Env::of(ui);
    let cx = StyleCx::of_env(ui.ctx(), &env);
    let tokens = &env.tokens;
    let colour = cx.color(tokens.color.line.frame).egui();
    let stroke = Stroke::new(tokens.stroke.thin, colour);
    ui.painter().rect_stroke(rect, tokens.shape.radius.window, stroke, StrokeKind::Inside);
}
