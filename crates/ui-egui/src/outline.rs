//! Headings a screen reader moves between (docs/07 §11.7 C9, AGENTS.md rule 21). craft-ui's `Text` draws a heading's
//! look through its type role, but its node is a `Label` whatever the role, so a screen-reader user could not move by
//! heading. These draw the same `Text` and then give its node the Heading role and its level in the outline.
//!
//! The levels follow what the screen shows inside what:
//! - level 1: the shell's title of the screen;
//! - level 2: a section of the screen, the selected item's form (its own section), and a screen's own title over its
//!   results (the household and the scenario), which sits beside its sections rather than over them;
//! - one level below its section or form: a table of a section, a sub-heading, an item's form inside a section, a form
//!   opened to add an item to a list;
//! - one level deeper again: a form or sub-heading under such a sub-heading or inside such a form (level 4, the
//!   deepest any screen goes).
//!
//! A screen's forms say their level through [`crate::screens::fields::form`].

use craft::egui::accesskit::Role;
use craft::egui::{Response, Ui};
use craft::theme::TypeRole;
use craft::ui::contract::Show as _;
use craft::ui::display::{Shade, Text};
use craft::ui::runtime::env::Label;

/// The outline level of the screen's title, which the shell draws.
pub const SCREEN_LEVEL: usize = 1;
/// The outline level of each heading inside a screen.
pub const SECTION_LEVEL: usize = 2;
/// The outline level of a heading inside a section.
pub const SUBSECTION_LEVEL: usize = 3;

/// A section heading inside a screen: heading type, outline level 2.
pub fn heading(ui: &mut Ui, text: impl Into<Label>) -> Response {
    shown(ui, text, TypeRole::Heading, SECTION_LEVEL)
}

/// A heading inside a section that is drawn as a section heading (a table of the section): heading type, outline
/// level 3.
pub fn inner_heading(ui: &mut Ui, text: impl Into<Label>) -> Response {
    shown(ui, text, TypeRole::Heading, SUBSECTION_LEVEL)
}

/// A sub-heading inside a section (a group of fields, one item of a list): strong body type, outline level 3.
pub fn subheading(ui: &mut Ui, text: impl Into<Label>) -> Response {
    shown(ui, text, TypeRole::BodyStrong, SUBSECTION_LEVEL)
}

/// A screen's own title over its results (the household and the scenario): title type, outline level 2, under the
/// shell's title of the screen.
pub fn title(ui: &mut Ui, text: impl Into<Label>) -> Response {
    shown(ui, text, TypeRole::Title, SECTION_LEVEL)
}

/// A heading in heading type at outline `level`: a form's name, at the level of where the form sits.
pub fn heading_at(ui: &mut Ui, text: impl Into<Label>, level: usize) -> Response {
    shown(ui, text, TypeRole::Heading, level)
}

/// A sub-heading in strong body type at outline `level`: one inside a form, a level below the form's name.
pub fn subheading_at(ui: &mut Ui, text: impl Into<Label>, level: usize) -> Response {
    shown(ui, text, TypeRole::BodyStrong, level)
}

/// A heading over a group of the rail's entries (docs/07 §11.1): section caption type, muted, outline level 2, beside the
/// screen's sections rather than over them. Like every heading here it is no tab stop: Tab goes from entry to entry.
pub fn group_heading(ui: &mut Ui, text: impl Into<Label>) -> Response {
    let response = Text::new(text).role(TypeRole::SectionCaption).shade(Shade::Muted).show(ui);
    as_heading(ui, &response, SECTION_LEVEL);
    response
}

/// The shell's title of the screen: title type, outline level 1.
pub fn screen_title(ui: &mut Ui, text: impl Into<Label>) -> Response {
    shown(ui, text, TypeRole::Title, SCREEN_LEVEL)
}

fn shown(ui: &mut Ui, text: impl Into<Label>, role: TypeRole, level: usize) -> Response {
    let response = Text::new(text).role(role).show(ui);
    as_heading(ui, &response, level);
    response
}

/// Gives the node of the text `response` drew the Heading role at outline `level`.
fn as_heading(ui: &Ui, response: &Response, level: usize) {
    // Only the node the text wrote in this run: a container's measuring run writes none, and a node made here would
    // sit at the window's root, out of reading order.
    if ui.ctx().has_accesskit_node(response.id) {
        // AccessKit's level is zero-based (its Windows adapter adds one for UI Automation), so outline level 1 is 0.
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(level.saturating_sub(1));
        });
    }
}
