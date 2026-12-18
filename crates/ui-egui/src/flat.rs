//! The app's buttons (#346, #387): craft-ui's buttons, each with an icon where one helps, flat (no edge or fill at
//! rest) in rows of tools and filled in the content, as other Craft apps draw theirs. The icons the app's buttons show
//! are named here, so one meaning has one icon wherever it is shown.

use craft::behavior::IconId;
use craft::egui::Ui;
use craft::theme::{
    Contrast, CustomVariant, RadiusStep, Tokens, Variant, VariantLook, contrast_ratio, non_text_contrast_min,
};
use craft::ui::buttons::button::ButtonStyleKey;
use craft::ui::buttons::{Button, ControlPlace, FILLED};
use craft::ui::contract::Props as _;
use craft::ui::runtime::env::{Label, with_env};

/// Save.
pub const SAVE: IconId = IconId::new("save");
/// Undo.
pub const UNDO: IconId = IconId::new("undo");
/// Redo.
pub const REDO: IconId = IconId::new("redo");
/// The warnings: their count and the panel's button.
pub const WARNINGS: IconId = IconId::new("warning");
/// What-if while it is off: a switch to the left.
pub const WHAT_IF_OFF: IconId = IconId::new("toggle_left");
/// What-if while it is on: the switch to the right, so the on state shows in the icon's shape, not its colour alone.
pub const WHAT_IF_ON: IconId = IconId::new("toggle_right");
/// A row of a list whose details are not shown: pressing it shows them.
pub const ROW_CLOSED: IconId = IconId::new("chevron_right");
/// The row of a list whose details are shown below: the chevron turns down, so the state shows in its shape.
pub const ROW_OPEN: IconId = IconId::new("chevron_down");
/// A chart's numbers shown as a picture: the toggle puts them in a table.
pub const TABLE_OFF: IconId = IconId::new("grid");
/// A chart's numbers shown as a table: a check mark, so the on state shows in the icon's shape.
pub const TABLE_ON: IconId = IconId::new("check");
/// A chart's layer shown: its switch is on (#536).
pub const LAYER_SHOWN: IconId = IconId::new("eye");
/// A chart's layer hidden: its switch is off, and the icon is struck through, so the state shows in its shape.
pub const LAYER_HIDDEN: IconId = IconId::new("eye_off");
/// Adds something, or opens the form that adds it.
pub const ADD: IconId = IconId::new("plus");
/// Removes or deletes something.
pub const REMOVE: IconId = IconId::new("trash");
/// Closes a form or a panel, or cancels what it was doing.
pub const CLOSE: IconId = IconId::new("close");
/// Makes a copy.
pub const COPY: IconId = IconId::new("copy");
/// Renames.
pub const RENAME: IconId = IconId::new("pencil");
/// Runs again, or checks again.
pub const AGAIN: IconId = IconId::new("refresh");
/// Goes back to the built-in value.
pub const RESET: IconId = IconId::new("reset");
/// Moves something earlier.
pub const EARLIER: IconId = IconId::new("arrow_up");
/// Moves something later.
pub const LATER: IconId = IconId::new("arrow_down");
/// Opens something in another view.
pub const OPEN: IconId = IconId::new("open");
/// Opens a household.
pub const OPEN_HOUSEHOLD: IconId = IconId::new("folder_open");
/// Takes a value the form holds.
pub const CONFIRM: IconId = IconId::new("check");
/// Looks at something in detail.
pub const INSPECT: IconId = IconId::new("search");

/// A content push button named `label`: [`CONTENT`], a light grey tile on the content's surface (#387).
pub fn button<'a>(label: impl Into<Label>) -> Button<'a> {
    Button::new(label).variant(CONTENT)
}

/// A content push button named `label` with `icon` before its words: [`button`] with its icon.
pub fn icon_button<'a>(label: impl Into<Label>, icon: IconId) -> Button<'a> {
    button(label).icon(icon)
}

/// The flat variant, for a button outside the content (the warnings panel, the status bar) that stays flat.
pub const GHOST: Variant = Variant::GHOST;

/// The variant of a push button in the content (#387), with the control's small corners (`radius.control`), not a pill,
/// so the content's buttons are rounded rectangles as the rail's rows are (#386). Where the focus ring reads on the
/// filled tile it is craft-ui's filled neutral tile (`surface.control`, no edge at rest, the pointer's and the press's
/// fills by state): light grey on the content's surface. Where it doesn't, as in dark mode, the button is flat (the
/// ghost face), so its ring lies on the surface.
// craft-libs CL-22: craft-ui's filled push button (`PushButtonLook::Filled`) takes `radius.button`, a pill in the
// suite's size sets, and offers no corners of its own. It shares #386's `CustomVariant` approach. Undo: show content
// buttons as craft-ui's filled push button once it can have small corners, and delete `content_look`.
pub const CONTENT: Variant =
    Variant::Custom(CustomVariant::new::<ButtonStyleKey>("retirecraft.content-button", content_look));

/// The look of [`CONTENT`] in `tokens`: craft-ui's filled neutral look where the focus ring (`line.focus`) reaches the
/// non-text minimum on its fill (`surface.control`), else the ghost's; with control corners either way.
// craft-libs CL-17: craft-ui draws a button's focus ring on its edge, inside the fill, and craft-theme doesn't check
// `line.focus` against `surface.control`. In dark mode the ring is 2.83:1 on the filled tile, so the lead ruled dark
// content buttons flat until it reaches 3:1 there (#387). Undo: always use `FILLED`'s look.
fn content_look(tokens: &Tokens) -> VariantLook {
    let colour = &tokens.color;
    let ring = contrast_ratio(colour.line.focus, colour.surface.control);
    let base = if ring >= non_text_contrast_min(Contrast::Standard) { FILLED } else { Variant::GHOST };
    base.resolve(tokens).radius(RadiusStep::Control)
}

/// Runs `body` with craft-ui's flat look for the buttons and toggles in it. craft-ui gives a labelled toggle button no
/// flat variant of its own: it draws one flat where controls are placed in a row of tools (`ControlPlace::Ribbon`),
/// with the accent's on plate while it is on, and a push button there takes the ghost face with the row's close sides.
/// Only buttons and toggles are shown in it: a select there would size itself as a ribbon's does.
pub fn flat<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    with_env(
        ui,
        |overrides| {
            overrides.values.set(ControlPlace::Ribbon);
        },
        body,
    )
}
