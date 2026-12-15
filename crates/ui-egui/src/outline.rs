//! Headings a screen reader moves between (docs/07 §11.7 C9, AGENTS.md rule 21). craft-ui's `Text` draws a heading's
//! look through its type role, but its node is a `Label` whatever the role, so a screen-reader user could not move by
//! heading. These draw the same `Text` and then give its node the Heading role and its level in the outline.
//!
//! The levels follow what the screen shows inside what:
//! - level 1: the screen's name, which the shell gives the start of the content as a heading that is not drawn;
//! - level 2: a section of the screen, the selected item's form (its own section), and a screen's own title over its
//!   results (the household and the scenario), which sits beside its sections rather than over them;
//! - one level below its section or form: a table of a section, a sub-heading, an item's form inside a section, a form
//!   opened to add an item to a list;
//! - one level deeper again: a form or sub-heading under such a sub-heading or inside such a form (level 4, the
//!   deepest any screen goes).
//!
//! A screen's forms say their level through [`crate::screens::fields::form`].

use craft::egui::accesskit::Role;
use craft::egui::{Id, Rect, Response, Sense, Ui, WidgetInfo, vec2};
use craft::theme::TypeRole;
use craft::ui::contract::Show as _;
use craft::ui::display::{Shade, Text};
use craft::ui::runtime::env::Label;
use craft::ui::runtime::focus::{self, FocusTarget};

/// The outline level of the screen's name, which the shell gives the content.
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
/// screen's name.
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

/// How many frames the screen's heading asks for the focus before it gives up. egui runs more than one pass in some
/// frames, so frames are counted, not passes.
const FOCUS_FRAMES: u64 = 10;

/// The screen's name as its heading at outline level 1, for a screen reader alone: no text is drawn and no room is
/// taken (#388). On screen the rail's selected entry, and the selected tab where there are tabs, already name the
/// screen. Call it first in the content, so the heading is read before what it heads.
///
/// egui makes no node for a widget without its info, so the heading is a hover-only widget that takes no room, is no
/// tab stop, and gives its info. Its bounds are a strip a pixel high across the top of the content, not an empty
/// rectangle: AccessKit leaves out of the tree a node whose bounds miss those of a parent that clips
/// (`accesskit_consumer` `common_filter`), and an empty rectangle meets no other.
///
/// When `focus` is set, the heading takes the keyboard's focus, and the flag is cleared once it has it: for a screen a
/// form landed on (#391). It senses the focus only while it has it or is to take it, so it is never a Tab stop of its
/// own (craft-ui has no focusable heading: docs/craft-libs-requests.md CL-27).
pub fn screen_heading(ui: &mut Ui, text: &str, focus: &mut bool) -> Response {
    let pixel = ui.ctx().pixels_per_point().recip();
    let rect = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), pixel));
    let id = ui.scope_id().with(SCREEN_LEVEL);
    let holds = *focus || ui.ctx().memory(|m| m.has_focus(id));
    let sense = if holds { Sense::focusable_noninteractive() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    // Asked for until the heading has it, a request being carried out in a later frame, and for a few frames at most, so
    // it never takes the focus back from where the user put it. Each frame asks for the next: a window at rest draws
    // none until something changes.
    let since = id.with("focus-since");
    let ctx = ui.ctx().clone();
    if ctx.memory(|m| m.has_focus(id)) {
        *focus = false;
    } else if *focus && crate::pass::real(&ctx) {
        let now = ctx.cumulative_frame_nr();
        let first = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(since, || now));
        if now.saturating_sub(first) > FOCUS_FRAMES {
            *focus = false;
        } else {
            focus::request(&ctx, FocusTarget::Id(id));
            ctx.request_repaint();
        }
    }
    if !*focus {
        ctx.data_mut(|d| d.remove::<u64>(since));
    }
    // Made a heading from the start: egui writes a label's text as its value, and a heading is named by its label.
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    as_heading(ui, &response, SCREEN_LEVEL);
    response
}

/// A heading in heading type at outline `level` that takes the keyboard's focus, and is said, when `focus` is set: the
/// heading of a step of the Create form, or of a task screen as it opens (docs/ui-style-guide.md §4). The flag is cleared
/// once the focus is asked for, in the first real run.
///
/// craft-ui's `Text` takes no focus, and the framework drops a focus put on a component that has no stop (CL-27). So the
/// heading is drawn as text whose own node is hidden, under a widget of the app's own, keyed `id`, over the same place
/// that is the heading for a screen reader (its role, its name and its outline level), as [`screen_heading`] makes the
/// screen's. The keyboard's focus can rest on that widget; it senses the focus only while it has it, so Tab goes on to
/// the first control after it and Shift+Tab back, and it is never a Tab stop of its own.
pub fn focus_heading(ui: &mut Ui, id: Id, text: &str, level: usize, focus: &mut bool) {
    let shown = Text::new(text.to_owned()).role(TypeRole::Heading).show(ui);
    let ctx = ui.ctx().clone();
    // Only in the real run: the widget would be made twice in one pass.
    if !crate::pass::real(&ctx) {
        return;
    }
    // It senses the focus only while it has it or is to take it, so it is never a Tab stop of its own: the framework
    // keeps the focus only on a widget that senses it.
    let holds = *focus || ctx.memory(|m| m.has_focus(id));
    let sense = if holds { Sense::focusable_noninteractive() } else { Sense::hover() };
    let heading = ui.interact(shown.rect, id, sense);
    // The nodes only where the text wrote one: with no accessibility client there are none, and the focus still moves.
    if ctx.has_accesskit_node(shown.id) {
        heading.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
        ctx.accesskit_node_builder(shown.id, |node| node.set_hidden());
        ctx.accesskit_node_builder(id, |node| {
            node.set_role(Role::Heading);
            // AccessKit's level is zero-based (CL-1).
            node.set_level(level.saturating_sub(1));
        });
    }
    // Taken in the first real pass, so the top is brought into view once and then left where the user scrolls.
    if std::mem::take(focus) {
        focus::request(&ctx, FocusTarget::Id(id));
        crate::pass::announce(&ctx, || [text]);
    }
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
