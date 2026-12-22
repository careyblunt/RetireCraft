//! The pieces a hub and its task screens share (docs/ui-style-guide.md §2–§4, docs/07 §11.9, #455). Income is the
//! first hub; each later hub uses the same pieces.
//!
//! - [`TaskTile`] and [`tile_grid`]: a tile is a [`Panel`] with its icon, its title and one sentence, then its status
//!   line ([`TileStatus`]) and its one button, named as the title is. The grid puts the tiles in rows that wrap to the
//!   width, every tile of a row as high as the tallest (§3).
//! - [`TaskFrame`]: a task screen's heading, "Back to <hub>", the body the screen draws, the confirm button and Cancel
//!   (§4). It puts the focus on the heading when the task opens and says it, asks before a draft with something typed
//!   is discarded, takes Escape that no control took, and says when the task is left with nothing changed.
//! - [`TaskPlace`]: the household, the plan and the what-if mode a task was opened in, which it belongs to, and why it
//!   must close once one of them is another (§4, #468).
//! - [`which_item`]: an "add or change" task's first question, which item, as one radio group (§4).
//!
//! The screen holds the task's draft and runs its command when the frame says it was confirmed (AGENTS.md rule 14): the
//! frame changes no household data. Its body may run twice in a pass, as any craft-ui body does, so [`TaskFrame::show`]
//! only draws and reports what was pressed; [`TaskFrame::settle`] then acts on what the pass's last run reported.

use crate::flat;
use crate::i18n::tr;
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::behavior::{ColumnWidth, IconId, Value};
use craft::egui::{Context, Event, Id, Key, Rect, Ui};
use craft::ui::choice::{Radio, RadioGroup};
use craft::ui::contract::{Bind, Gap, Lazy, LeastWidth, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::dialog::{PromptChoice, StandardPrompt};
use craft::ui::display::{Shade, Text};
use craft::ui::layout::CellAlign;
use craft::ui::layout_components::{Grid, Row, Stack};
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::runtime::keys::{Intent as KeyIntent, escape_mods, with_window_intents};
use craft::ui::runtime::overlay::{self, Rank};

/// What a tile's status line says (§3). The planning journey reads a stage's state from these same states (#460).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileStatus {
    /// The collection is empty: "Nothing yet".
    Nothing,
    /// How many items it holds, in the collection's own word: "3 incomes".
    Count(String),
    /// Something the task covers stops a run or raises a warning: the reason, in a few words.
    Attention(String),
    /// The task can't be done yet: what it needs first, as the whole line, such as "Needs a pension pot or retirement account first". The
    /// tile is still offered, and its task says how to get it (#466 review).
    Needs(String),
}

impl TileStatus {
    /// The line, in words: never colour alone.
    pub fn text(&self) -> String {
        match self {
            TileStatus::Nothing => tr("Nothing yet").to_owned(),
            TileStatus::Count(count) => count.clone(),
            TileStatus::Attention(why) => crate::i18n::trf("Needs attention: {reason}", &[("reason", why)]),
            TileStatus::Needs(line) => line.clone(),
        }
    }
}

/// A task tile (§3): a small panel for one task, with its icon on the accent tile, its title (verb first), one sentence
/// saying what the task does, its status line and one button, named as the title is, that opens the task.
#[derive(Clone, Debug)]
pub struct TaskTile {
    /// The icon on the tile's accent square, from the project's icon set.
    pub icon: IconId,
    /// The task, verb first; also the button's name.
    pub title: String,
    /// One sentence saying what the task does.
    pub description: String,
    /// The status line.
    pub status: TileStatus,
}

/// What a grid of tiles drew: the tile whose button was pressed, and each tile's button, for the focus to go back to.
#[derive(Clone, Debug, Default)]
pub struct Tiles {
    /// The tile whose button was pressed, by its place in the grid.
    pub pressed: Option<usize>,
    /// Each tile's button, by its place in the grid, as this run drew it.
    pub buttons: Vec<Option<Id>>,
}

/// The grid's columns, by how many fit: as many fill columns as tiles fit side by side, up to four.
const COLUMNS: [&[ColumnWidth]; 4] = [
    &[ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
    &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)],
];

/// Shows `tiles` in rows that wrap to the width, in reading order, so Tab follows it (§3). A tile is at least a dialog's
/// least content wide (`size.dialog.least`), as Start's panels are (#424), and as many sit in a row as fit, up to four.
/// Each tile of a row is as high as the tallest: the heights the last pass measured ([`Panel::show_measured`]) are kept
/// under `key`, and a height that changed draws the window again, so the edges line up whatever the width and the size
/// of the text. That stays until craft-libs gives a grid with equal heights (CL-29).
///
/// `focus`, when set, is the tile whose button takes the focus: the tile whose task has just closed (§4).
pub fn tile_grid(ui: &mut Ui, key: &str, tiles: &[TaskTile], focus: Option<usize>) -> Tiles {
    // The grid takes the whole width it is given, whatever else the hub shows: else a measuring run sizes its fill
    // columns from the tiles' own unwrapped width, and a tile spills past its cell (#515 review).
    let room = ui.available_width();
    if room.is_finite() {
        ui.set_min_width(room);
    }
    let tokens = Env::of(ui).tokens.clone();
    let least = LeastWidth::Dialog.points(&tokens);
    let gap = tokens.space.gap.section;
    let fit = ((ui.available_width() + gap) / (least + gap)).floor();
    // A count of columns, from one to four: the cast is of a whole number in that range.
    let columns = fit.clamp(1.0, COLUMNS.len() as f32) as usize;
    let id = ui.scope_id().with(key).with("tile-heights");
    let kept: Vec<f32> = ui.ctx().data(|d| d.get_temp::<Vec<f32>>(id)).unwrap_or_default();
    let mut drawn = Tiles { pressed: None, buttons: vec![None; tiles.len()] };
    let mut heights = vec![0.0_f32; tiles.len().div_ceil(columns)];
    let layout = COLUMNS.get(columns.saturating_sub(1)).copied().unwrap_or(COLUMNS[0]);
    // Across the width it is given, which its fill columns share: a grid is content-sized by default, so it took only
    // its tiles' own width and shared that, and a lone tile, or a row in a wider window, shrank (#517).
    Grid::new(layout).sizing(Sizing::FillWidth).cells(CellAlign::Top).gap(Gap::Section).show(ui, |ui, _| {
        for (at, tile) in tiles.iter().enumerate() {
            let row = at / columns;
            let mut panel =
                Panel::new(tile.title.clone()).icon(tile.icon.clone()).description(tile.description.clone());
            if let Some(height) = kept.get(row).copied().filter(|h| *h > 0.0) {
                panel = panel.least_height(height);
            }
            let (shown, natural) = panel.show_measured(ui, |ui| {
                let status = Text::new(tile.status.text());
                match tile.status {
                    TileStatus::Attention(_) | TileStatus::Needs(_) => status.show(ui),
                    _ => status.shade(Shade::Muted).show(ui),
                };
                let mut button = flat::icon_button(tile.title.clone(), flat::ROW_CLOSED);
                if focus == Some(at) {
                    button = button.request_focus(FocusRequest::Take);
                }
                let out = button.show(ui);
                (out.clicks > 0, out.response.id)
            });
            if let Some((clicked, button)) = shown {
                if clicked {
                    drawn.pressed = Some(at);
                }
                if let Some(slot) = drawn.buttons.get_mut(at) {
                    *slot = Some(button);
                }
            }
            if let Some(tallest) = heights.get_mut(row) {
                *tallest = tallest.max(natural);
            }
        }
    });
    // A height that changed is the tiles' next pass's: the window draws again to give it them.
    let moved = kept.len() != heights.len() || kept.iter().zip(&heights).any(|(was, now)| (was - now).abs() > 0.5);
    if pass::real(ui.ctx()) && moved {
        ui.ctx().data_mut(|d| d.insert_temp(id, heights));
        // The frame at the heights before is never shown (#465 review).
        ui.ctx().request_discard("the task tiles' row heights changed");
    }
    drawn
}

/// The words of a task screen (§4).
#[derive(Clone, Debug)]
pub struct TaskWords {
    /// The heading, naming the hub and the task: "Income: add or change an income".
    pub heading: String,
    /// The button back to the hub: "Back to Income".
    pub back: String,
    /// The confirm button, named for what it does: "Add the income", "Save the changes".
    pub confirm: String,
}

/// How the user asked to leave a task without confirming it, so the focus can go back where they were if they keep it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leaving {
    Back,
    Cancel,
    Escape,
    /// Another item was chosen in the task's first question.
    Switch,
}

/// What a run of a task screen's frame was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Confirm,
    Leave(Leaving),
    Discard,
    KeepEditing,
}

/// What one run of [`TaskFrame::show`] drew and was asked, for [`TaskFrame::settle`].
#[derive(Clone, Debug, Default)]
pub struct FrameDrawn {
    asked: Option<Asked>,
    /// Where the task screen fell in this run: what the focus is in when it is on one of the task's controls.
    area: Option<Rect>,
    /// "Back to <hub>": the task screen's first control, where F6 puts the focus.
    pub first: Option<Id>,
}

/// How a task screen ended, as [`TaskFrame::settle`] says: the screen runs its command on `Confirm`, and closes the
/// task with its draft dropped on `Leave`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskEnd {
    /// The confirm button was pressed.
    Confirm,
    /// Cancel, Back or Escape, with nothing typed or the discard confirmed.
    Leave,
    /// The discard was confirmed for another item asked for with [`TaskFrame::ask_switch`]: the screen chooses it.
    Switch,
    /// The draft was kept when another item was asked for: the screen keeps its choice and puts the focus back on it.
    Stay,
}

/// Where the focus was as a task screen's last real pass ended, which Escape in this pass is read by: egui has cleared
/// the focus by the time the app's code sees the key.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    /// On the heading, the app's own widget, which takes no window intent.
    heading: bool,
    /// On another of the task's controls, such as a text field, which gives the focus up on Escape.
    control: bool,
    /// A list or menu was open: Escape is its own, to close it.
    popup: bool,
}

/// The frame of a task screen and what it keeps between passes: whether its heading is to take the focus, the
/// question that asks before a draft is discarded, and the control the focus goes back to when the draft is kept.
#[derive(Debug, Default)]
pub struct TaskFrame {
    /// The heading is to take the focus: the task has just opened.
    focus_heading: bool,
    /// The discard question is open, with its serial and what asked it.
    asking: Option<(u64, Leaving)>,
    /// How many discard questions have been asked, so each opens afresh.
    asked: u64,
    /// The control that takes the focus once the draft was kept.
    refocus: Option<Leaving>,
    /// Where the focus was as the last real pass ended.
    held: Held,
    /// Escape was pressed in this frame, as a run before the real one saw it: only a frame's first pass carries its
    /// events, and a field that ends its typing on the key asks for another.
    escape_seen: bool,
}

/// The id of a task screen's heading: one task screen shows at a time.
const HEADING: &str = "retirecraft.task.heading";

/// The icon of "Back to <hub>".
const BACK: IconId = IconId::new("chevron_left");

impl TaskFrame {
    /// A task has opened: its heading takes the focus and is said once it is drawn (§4).
    pub fn open(&mut self) {
        self.focus_heading = true;
        self.asking = None;
        self.refocus = None;
    }

    /// Another item was chosen in the task's first question while something is typed for this one: the discard question
    /// asks first, in a real run. [`TaskFrame::settle`] then says [`TaskEnd::Switch`] or [`TaskEnd::Stay`].
    pub fn ask_switch(&mut self, ctx: &Context) {
        if pass::real(ctx) && self.asking.is_none() {
            self.asked += 1;
            self.asking = Some((self.asked, Leaving::Switch));
        }
    }

    /// Whether the discard question is open: it takes Escape and Enter while it is.
    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// Draws the frame around `body` in the flow of `ui`: the heading, "Back to <hub>", the body, then the confirm
    /// button and Cancel; and, while it is asked, the question before a draft is discarded. It changes nothing: what was
    /// pressed goes to [`TaskFrame::settle`].
    pub fn show(&mut self, ui: &mut Ui, words: &TaskWords, body: impl FnOnce(&mut Ui)) -> FrameDrawn {
        let mut drawn = FrameDrawn::default();
        let top = ui.cursor().top();
        // The top comes into view when the heading takes the focus: a task opened from a tile low on a scrolled hub is
        // read from its top. The heading's widget is the app's own, so craft-ui's scroll owner does not bring it into view
        // as it does a focused component (CL-27).
        Lazy::new("retirecraft.task.top", 0.0).reveal(self.focus_heading).show(ui, |_| ());
        outline::focus_heading(
            ui,
            Id::unique(HEADING),
            &words.heading,
            outline::SECTION_LEVEL,
            &mut self.focus_heading,
        );
        let mut back = flat::icon_button(words.back.clone(), BACK);
        if self.refocus == Some(Leaving::Back) {
            back = back.request_focus(FocusRequest::Take);
        }
        let back = back.show(ui);
        drawn.first = Some(back.response.id);
        if back.clicks > 0 {
            drawn.asked = Some(Asked::Leave(Leaving::Back));
        }
        body(ui);
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            if flat::icon_button(words.confirm.clone(), flat::CONFIRM).show(ui).clicks > 0 {
                drawn.asked = Some(Asked::Confirm);
            }
            let mut cancel = flat::icon_button(tr("Cancel"), flat::CLOSE);
            if self.refocus == Some(Leaving::Cancel) {
                cancel = cancel.request_focus(FocusRequest::Take);
            }
            if cancel.show(ui).clicks > 0 {
                drawn.asked = Some(Asked::Leave(Leaving::Cancel));
            }
        });
        let bottom = ui.min_rect().bottom().max(top);
        drawn.area = Some(Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=bottom));
        if let Some((serial, _)) = self.asking {
            // The prompt keeps whether it is open under its place in the page: each question gets a place of its own,
            // so it opens afresh whatever became of the one before.
            let answer = ui
                .push_id(("retirecraft.task.discard", serial), |ui| {
                    StandardPrompt::custom(tr("Discard what was typed? Nothing has been changed yet."))
                        .title(tr("Discard the changes"))
                        .button(PromptChoice::Proceed, tr("Discard"))
                        .button(PromptChoice::Cancel, tr("Keep editing"))
                        // Enter and Escape keep what was typed: discarding it takes a deliberate choice.
                        .default_choice(PromptChoice::Cancel)
                        .show(ui)
                        .answer
                })
                .inner;
            if let Some(answer) = answer {
                drawn.asked =
                    Some(if answer.choice == PromptChoice::Proceed { Asked::Discard } else { Asked::KeepEditing });
            }
        }
        drawn
    }

    /// Takes Escape, in a real run, as a request to leave the task (§4): call it once a pass, after the task screen is
    /// drawn, while no other question is open on it. egui clears the focus on Escape before the app's code runs, so the
    /// frame reads where the focus was as the last pass ended, as [`TaskFrame::settle`] kept it: on the heading, the
    /// app's own widget, which takes no window intent, or on another of the task's controls, such as a text field that
    /// gave the focus up on the key. An Escape that closed an open list or menu is the list's (#465 review). Otherwise
    /// the window's unused Cancel is the signal.
    pub fn escape(&mut self, ctx: &Context, rtl: bool) -> bool {
        // Escape pressed in the pass, whichever control took it: a field that had the focus may have taken its Cancel.
        // The heading, the app's own widget, gets the key as an event.
        let event = |e: &Event| matches!(e, Event::Key { key: Key::Escape, pressed: true, .. });
        self.escape_seen |= escape_mods(ctx).is_some() || ctx.input(|i| i.raw.events.iter().any(event));
        if !pass::real(ctx) {
            return false;
        }
        let seen = std::mem::take(&mut self.escape_seen);
        if self.asking.is_some() {
            return false;
        }
        let window = with_window_intents(ctx, rtl, |intents| intents.take(KeyIntent::Cancel));
        let held = self.held;
        // A list or menu open as the last pass ended takes its Escape to close.
        let popup = held.popup || popup_open(ctx);
        window || ((held.heading || held.control) && !popup && seen)
    }

    /// Acts on what the pass's last run of [`TaskFrame::show`] reported, and on Escape taken by [`TaskFrame::escape`]:
    /// leaving with something `typed` asks first; leaving with nothing typed, or confirming the discard, ends the task and
    /// says nothing was changed; keeping the draft gives the focus back to the control that asked. A measuring run
    /// changes nothing.
    pub fn settle(&mut self, ctx: &Context, drawn: &FrameDrawn, escaped: bool, typed: bool) -> Option<TaskEnd> {
        if !pass::real(ctx) {
            return None;
        }
        // The control asked for in this pass has been drawn with its request.
        self.refocus = None;
        let focused = ctx.memory(|m| m.focused());
        let heading = focused == Some(Id::unique(HEADING));
        let inside = focused
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|r| drawn.area.is_some_and(|area| area.contains_rect(r.rect)));
        self.held = Held { heading, control: inside && !heading, popup: ctx.any_popup_open() || popup_open(ctx) };
        let asked = drawn.asked.or(escaped.then_some(Asked::Leave(Leaving::Escape)));
        match asked? {
            Asked::Confirm => Some(TaskEnd::Confirm),
            Asked::Leave(_) if self.asking.is_some() => None,
            Asked::Leave(how) if typed => {
                self.asked += 1;
                self.asking = Some((self.asked, how));
                None
            }
            Asked::Discard if matches!(self.asking, Some((_, Leaving::Switch))) => {
                self.asking = None;
                Some(TaskEnd::Switch)
            }
            Asked::Leave(_) | Asked::Discard => {
                self.asking = None;
                pass::announce(ctx, || [tr("Nothing was changed.")]);
                Some(TaskEnd::Leave)
            }
            Asked::KeepEditing => {
                match self.asking.take().map(|(_, how)| how) {
                    // The screen's own choice takes the focus back.
                    Some(Leaving::Switch) => return Some(TaskEnd::Stay),
                    // Escape came from no control: the heading takes the focus back, and is said.
                    Some(Leaving::Escape) | None => self.focus_heading = true,
                    Some(how) => self.refocus = Some(how),
                }
                None
            }
        }
    }
}

/// What a task belongs to (§4): the household and the plan it was opened in, and whether the what-if mode was on. A
/// screen records it as the task opens, and checks it whenever the shell changes: once any of them is another, the task
/// closes, and what was typed for it is saved into neither (#465 review, #468).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskPlace {
    /// The open household's id; empty with none open.
    household: String,
    /// The plan shown, by its scenario id, or none.
    plan: Option<String>,
    /// Whether the what-if mode is on: an edit then lands on the what-if copy, not the plan.
    what_if: bool,
}

impl TaskPlace {
    /// Where the shell is now.
    pub fn of(shell: &ShellModel) -> Self {
        Self {
            household: shell.household().unwrap_or_default().to_owned(),
            plan: shell.scenario().map(str::to_owned),
            what_if: shell.what_if(),
        }
    }

    /// Why a task opened here must close, now that the shell is at `now`: the line the live region says, which adds
    /// that what was `typed` was not saved. `None` while the task still belongs where it is. A household changed is
    /// said before a plan, and a plan before the what-if mode, since each of the first takes the later with it.
    pub fn closes(&self, now: &TaskPlace, typed: bool) -> Option<&'static str> {
        let said = if self.household != now.household {
            if typed {
                tr("The household changed, so the task was closed, and what was typed was not saved.")
            } else {
                tr("The household changed, so the task was closed.")
            }
        } else if self.plan != now.plan {
            if typed {
                tr("The plan changed, so the task was closed, and what was typed was not saved.")
            } else {
                tr("The plan changed, so the task was closed.")
            }
        } else if self.what_if != now.what_if {
            match (now.what_if, typed) {
                (true, true) => {
                    tr("What-if was switched on, so the task was closed, and what was typed was not saved.")
                }
                (true, false) => tr("What-if was switched on, so the task was closed."),
                (false, true) => {
                    tr("What-if was switched off, so the task was closed, and what was typed was not saved.")
                }
                (false, false) => tr("What-if was switched off, so the task was closed."),
            }
        } else {
            return None;
        };
        Some(said)
    }

    /// Why confirming a task opened here is refused, now that the shell is at `now`, naming what changed as
    /// [`TaskPlace::closes`] does: a second guard, should the task still be open. `None` while it still belongs here.
    pub fn refuses(&self, now: &TaskPlace) -> Option<&'static str> {
        let why = if self.household != now.household {
            tr(
                "The household changed since this task was opened, so nothing was saved. Close the task and open it again.",
            )
        } else if self.plan != now.plan {
            tr("The plan changed since this task was opened, so nothing was saved. Close the task and open it again.")
        } else if self.what_if != now.what_if {
            if now.what_if {
                tr(
                    "What-if was switched on since this task was opened, so nothing was saved. Close the task and open it again.",
                )
            } else {
                tr(
                    "What-if was switched off since this task was opened, so nothing was saved. Close the task and open it again.",
                )
            }
        } else {
            return None;
        };
        Some(why)
    }
}

/// One choice of a task's first question ([`which_item`]): an existing item, by its key, its name and a short detail,
/// such as an income's yearly amount.
#[derive(Clone, Debug)]
pub struct WhichItem<K> {
    /// What the screen knows the item by: an id, or a place in a list.
    pub key: K,
    /// Its name: the radio's label. No two items share one.
    pub name: String,
    /// A short line about it.
    pub detail: String,
}

/// An "add or change" task's first question (§4, §8): which item it changes, as one radio group labelled `label`, one
/// Tab stop whose arrows move between the choices. Each of `items` by its name with its detail, then "A new one" when
/// `new_one` is set. `chosen` is the task's choice, `None` for a new one; with `focus` set, its radio takes the focus,
/// as after the discard question was answered Keep editing. `alert`, when set, is a refusal of the choice, said beside the
/// question as its status, so a screen reader hears it with the group (#491 review). The choice made, when it changed.
pub fn which_item<K: Value>(
    ui: &mut Ui,
    label: &str,
    items: &[WhichItem<K>],
    new_one: bool,
    chosen: &Option<K>,
    focus: bool,
    alert: Option<&String>,
) -> Option<Option<K>> {
    let mut which = chosen.clone();
    // The choice made takes the focus when asked to.
    let take = |radio: Radio<Option<K>>, is_chosen: bool| {
        if focus && is_chosen { radio.request_focus(FocusRequest::Take) } else { radio }
    };
    let shown = super::fields::labelled(label, alert, None).show(ui, |ui, _| {
        RadioGroup::new(label.to_owned(), Bind::bound(&mut which)).show(ui, |ui, _| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for item in items {
                    let radio = Radio::new(Some(item.key.clone())).label(item.name.clone()).detail(item.detail.clone());
                    take(radio, chosen.as_ref() == Some(&item.key)).show(ui);
                }
                if new_one {
                    take(Radio::new(None::<K>).label(tr("A new one")), chosen.is_none()).show(ui);
                }
            });
        })
    });
    let picked = shown.inner.and_then(|group| group.output.events.committed().cloned())?;
    (picked != *chosen).then_some(picked)
}

/// Whether a list, menu or question is open over the screen, and would take its Escape: the layer that takes keys on
/// top is a popup or a modal. A toast is neither, though craft-ui counts one with a button among the layers that take
/// keys (`OpenFilter::Keys`), so while a "new warnings" toast is up, Escape is still the task's to close (#574). A popup
/// or a modal always sorts above a toast in craft-ui's order, so the top layer is the one to ask.
fn popup_open(ctx: &Context) -> bool {
    overlay::top(ctx)
        .and_then(|id| overlay::entry(ctx, id))
        .is_some_and(|entry| entry.rank == Rank::Popup || entry.rank.is_modal())
}
