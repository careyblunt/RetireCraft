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

use crate::outline;
use craft::egui::{Stroke, StrokeKind, Ui};
use craft::ui::contract::{Gap, Pad, Props as _, ShowContainer as _};
use craft::ui::layout_components::Stack;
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
}

impl Panel {
    /// A panel titled `title` as a section of the screen: heading type, outline level 2 ([`outline::heading`]).
    pub fn new(title: impl Into<Label>) -> Panel {
        Panel::at(title, outline::SECTION_LEVEL)
    }

    /// A panel titled `title` in heading type at outline `level`: inside a section, a level below it.
    pub fn at(title: impl Into<Label>, level: usize) -> Panel {
        Panel { title: Some((title.into(), level, Look::Heading)) }
    }

    /// A panel titled `title` in strong body type at outline `level`, where the screen showed the chart's or table's
    /// title as a sub-heading.
    pub fn sub_at(title: impl Into<Label>, level: usize) -> Panel {
        Panel { title: Some((title.into(), level, Look::Subheading)) }
    }

    /// A panel with no title of its own: a table whose section heading also covers what is around it, which the table
    /// is named for.
    pub fn untitled() -> Panel {
        Panel { title: None }
    }

    /// Shows the panel in the flow of `ui`: its title, then what `body` draws. `body` may run twice in a pass, as any
    /// craft-ui body does (the measuring run, then the real run); the last run's value comes back.
    pub fn show<R>(self, ui: &mut Ui, mut body: impl FnMut(&mut Ui) -> R) -> Option<R> {
        let mut stack = Stack::new().fill_width().pad(Pad::Regular).gap(Gap::Stack);
        if let Some((title, _, _)) = &self.title {
            stack = stack.label(title.clone());
        }
        let shown = stack.show(ui, |ui, _| {
            if let Some((title, level, look)) = &self.title {
                match look {
                    Look::Heading => outline::heading_at(ui, title.clone(), *level),
                    Look::Subheading => outline::subheading_at(ui, title.clone(), *level),
                };
            }
            body(ui)
        });
        edge(ui, shown.output.rect);
        shown.inner
    }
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
