//! The app's buttons (#346, #387): craft-ui's buttons, each with an icon where one helps, flat (no edge or fill at
//! rest) in rows of tools and filled in the content, as other Craft apps draw theirs. The icons the app's buttons show
//! are named here, so one meaning has one icon wherever it is shown.

use craft::behavior::IconId;
use craft::egui::Ui;
use craft::theme::Variant;
use craft::ui::buttons::{Button, ControlPlace};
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
/// Adds something, or opens the form that adds it.
pub const ADD: IconId = IconId::new("plus");
/// Removes or deletes something.
pub const REMOVE: IconId = IconId::new("trash");
/// Closes a form or a panel, or cancels what it was doing.
pub const CLOSE: IconId = IconId::new("close");
/// Makes a copy.
pub const COPY: IconId = IconId::new("copy");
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

/// A push button named `label`, with the look of the place it is shown in, as craft-ui gives a button that asks for no
/// variant: in the content, craft-ui's filled neutral tile (`PushButtonLook::Filled`, which the shell sets there, #387);
/// in a row of tools ([`flat`]), the ghost face, with no edge or fill until the pointer is over it. Where neither is set
/// it is craft-ui's outline; a button that must stay flat there asks for [`GHOST`] itself.
pub fn button<'a>(label: impl Into<Label>) -> Button<'a> {
    Button::new(label)
}

/// The flat variant, for a button shown outside the content and outside a row of tools that must still be flat.
pub const GHOST: Variant = Variant::GHOST;

/// A flat push button named `label` with `icon` before its words.
pub fn icon_button<'a>(label: impl Into<Label>, icon: IconId) -> Button<'a> {
    button(label).icon(icon)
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
