//! The Events hub's view (docs/07 §5.9, §11.2 "Events", §11.7 C1, C5, C7, C9, docs/ui-style-guide.md §2, #510): the
//! output, a table of the plan's events with "About this chart" under it, then the tiles of the tasks: the life-event
//! ones (#505, #506), "Add or change an event" (#504) and "Change a shared event in this plan" (#507), and nothing else.
//! It reads the [`EventsModel`] and turns what the user does into [`EventsIntent`]s, which it hands to the model once the
//! pass has drawn. It changes nothing itself.
//!
//! A task's screen takes the hub's place while it is open: "Add or change an event" in [`super::event_task_view`],
//! "Change a shared event in this plan" in [`super::override_task_view`]; the form's pieces are in
//! [`super::event_fields`].

use super::event_fields::{EditorState, TaskFieldsOut};
use super::events::{EventsIntent, EventsModel, NewEffect};
use super::events_hub::EventsTable;
use super::fields::{about_output, reading_notices, removal_question};
use super::needs::AddForm;
use super::override_task_view::{OverrideDrawn, OverrideView};
use super::task::{FrameDrawn, TaskFrame};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::i18n::{tr, trf};
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Scroll, SelectMode, Show as _, ShowContainer as _, Sizing};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};

/// The most events the hub's table shows at once: it scrolls the rest in its own scroll, so the tiles under it stay in
/// view at 1920×1080 (docs/ui-style-guide.md §2).
pub const TABLE_ROWS: u16 = 5;

/// The key the output's "About this chart" is kept under.
const ABOUT: &str = "retirecraft.events.table";

/// The Events screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct EventsScreen {
    /// The view model.
    pub model: EventsModel,
    pub(super) state: EditorState,
    /// Where the focus goes back to once the next pass has drawn.
    pub(super) focus_back: Option<Back>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
    /// The frame of the task screen, while the task is open: its heading's focus and its question before a discard.
    pub(super) frame: TaskFrame,
    /// The event chosen in the task's first question while something was typed for the one before, as the intent that
    /// chooses it: it waits for the discard question's answer.
    pub(super) switching: Option<EventsIntent>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    pub(super) focus_choice: bool,
    /// The preset of the task last seen open: once it closes, the focus goes back to the tile that opens it (#505).
    tile_of_task: Option<NewEffect>,
    /// The view of the task "Change a shared event in this plan" (#507).
    pub(super) over: OverrideView,
}

/// The control the focus goes back to when a question or the task closes, or goes to when a control it was on is gone
/// (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Back {
    /// The task's tile: the task has just closed (docs/ui-style-guide.md §4).
    Tile,
    /// The task's Remove: a removal answered with the task still open. One that removed the event closed the task, and
    /// its tile takes the focus as [`Back::Tile`].
    TaskRemove,
    /// The task's "Add an effect": the effect whose remove button had the focus is gone.
    AddEffect,
    /// The first control of the effect keyed so: it has just been added.
    EffectFirst(u64),
    /// The move button of the effect keyed so, just moved: the same way when it can go further, else the other.
    Moved(u64, bool),
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<EventsIntent>,
    /// The button of each tile, by the preset of the task it opens (#505).
    pub(super) tiles: Vec<(Option<NewEffect>, Option<Id>)>,
    /// The task's Remove, for an event chosen.
    pub(super) task_remove: Option<Id>,
    /// The output's table: the hub's first stop.
    pub(super) table: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
    /// What the task's fields drew.
    pub(super) fields: TaskFieldsOut,
    /// What the tile and the task screen "Change a shared event in this plan" drew.
    pub(super) over: OverrideDrawn,
}

impl Drawn {
    /// The button of the tile that opens the task with `preset`, as this pass drew it.
    fn tile_of(&self, preset: Option<NewEffect>) -> Option<Id> {
        self.tiles.iter().find(|(p, _)| *p == preset).and_then(|(_, id)| *id)
    }
}

impl EventsScreen {
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.note_task_tile();
        let task_was = self.task_prefix();
        let over_was = self.override_prefix();
        self.model.refresh(shell);
        self.override_closed_by_refresh(over_was.as_deref());
        // The plan, the household or the event changed under the open task, which closed it: its tile takes the focus.
        if let Some(was) = &task_was
            && self.task_prefix().is_none()
        {
            self.forget_task(was);
            self.focus_back = Some(Back::Tile);
        }
        // The Timeline's Open opened a task, or found one with something typed and kept it: its heading takes the focus
        // and is said.
        if pass::real(ui.ctx()) && self.model.take_heading_focus() {
            if self.model.override_task().is_some() { self.over.frame.open() } else { self.frame.open() }
        }
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for a new event: the task opens on a new one, as the tile opens it (#392, #504).
        if pass::real(&ctx) && shell.take_form(AddForm::Event) {
            drawn.intents.push(EventsIntent::OpenTask(None));
        }
        let first_tile = drawn.tiles.first().and_then(|(_, id)| *id);
        let over_first = drawn.over.frame.as_ref().and_then(|f| f.first);
        self.first = drawn.frame.as_ref().and_then(|f| f.first).or(over_first).or(drawn.table).or(first_tile);
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        self.settle_override(&ctx, rtl, shell, &mut drawn);
        // A question or the task closed last pass, or an effect was added, moved or taken off: the focus goes to the
        // control that stands for it, as this pass drew it (C9). A measuring run leaves it for the real run, which makes
        // the request (#212).
        let fields = &drawn.fields;
        // An effect's control never takes the focus out of the discard question asked over the task: moved out, the
        // question would close. Keep editing puts the focus back itself.
        if self.frame.asking() && !matches!(self.focus_back, None | Some(Back::Tile | Back::TaskRemove)) {
            self.focus_back = None;
        }
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Tile => drawn.tile_of(self.tile_of_task),
            Back::TaskRemove => drawn.task_remove,
            Back::AddEffect => fields.add_effect,
            Back::EffectFirst(key) => {
                fields.effect_first.iter().find(|(k, _)| *k == key).map(|(_, id)| *id).or(fields.add_effect)
            }
            Back::Moved(key, earlier) => fields.effect_buttons.iter().find(|(k, _)| *k == key).and_then(|(_, b)| {
                let (same, other) = if earlier { (b[0], b[1]) } else { (b[1], b[0]) };
                same.or(other).or(b[2])
            }),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        self.override_focus(&ctx, &drawn);
        self.apply_drawn(shell, drawn);
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    /// Notes the preset of the task open, if one is, so the focus goes back to its own tile once it closes. Called once,
    /// as a pass starts: a task is opened at the end of one pass and closes in a later one, by its own buttons or as the
    /// shell is read again, so the task open as the pass starts is the one that closes.
    fn note_task_tile(&mut self) {
        if let Some(task) = self.model.event_task() {
            self.tile_of_task = task.preset;
        }
    }

    /// Hands what the pass drew to the model, and sets where the focus goes once the next pass has drawn.
    fn apply_drawn(&mut self, shell: &mut ShellModel, drawn: Drawn) {
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, EventsIntent::CancelRemove | EventsIntent::ConfirmRemove));
        let opens_task = drawn.intents.iter().any(|i| matches!(i, EventsIntent::OpenTask(_)));
        let confirms_task = drawn.intents.iter().any(|i| matches!(i, EventsIntent::ConfirmTask));
        let adds_effect = drawn.intents.iter().any(|i| matches!(i, EventsIntent::AddTaskEffect));
        let mut effect_back = None;
        for intent in &drawn.intents {
            match intent {
                EventsIntent::RemoveTaskEffect(_) => effect_back = Some(Back::AddEffect),
                EventsIntent::MoveTaskEffect { key, earlier } => effect_back = Some(Back::Moved(*key, *earlier)),
                _ => {}
            }
        }
        let task_before = self.task_prefix();
        let over_before = self.override_prefix();
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        self.after_task(task_before.as_deref(), opens_task, confirms_task);
        self.after_override(over_before.as_deref());
        if let Some(task) = self.model.event_task() {
            if adds_effect && let Some(last) = task.draft.effects.last() {
                effect_back = Some(Back::EffectFirst(last.key));
            }
            if effect_back.is_some() && !self.frame.asking() {
                self.focus_back = effect_back;
            }
        }
        // A removal answered in the task goes back to its Remove. One that closed the task, its event gone, leaves the
        // focus to the tile, as `after_task` set it.
        if closes_dialog && task_before.is_some() && self.task_prefix().is_some() {
            self.focus_back = Some(Back::TaskRemove);
        }
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(reading) = self.model.reading()
            && self.model.event_task().is_none()
            && self.model.override_task().is_none()
        {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        // A task screen, while it is open, takes the screen's place (docs/ui-style-guide.md §4).
        if let Some(task) = self.model.override_task().cloned() {
            self.override_page(ui, &task, out);
            return;
        }
        if let Some(task) = self.model.event_task().cloned() {
            self.task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        out.table = Some(self.output(ui));
        self.tiles(ui, out);
    }

    /// The question before the event chosen in the task is removed, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the event")) {
                Some(true) => out.intents.push(EventsIntent::ConfirmRemove),
                Some(false) => out.intents.push(EventsIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The hub's output (docs/ui-style-guide.md §2): a table of the plan's events, at most [`TABLE_ROWS`] rows at once,
    /// in its panel; the line counting what "About this chart" holds; and that fold, closed at first, with the events on
    /// in the plan that have no date within it and the shared events the plan switches off.
    fn output(&mut self, ui: &mut Ui) -> Id {
        let EventsScreen { model, state, .. } = self;
        let title = trf("Events in {plan}", &[("plan", &model.scenario_name())]);
        let shown = model.events_table();
        let said: Vec<String> = shown.undated.iter().chain(&shown.off).cloned().collect();
        let buffers = &mut state.buffers;
        let mut first = Id::NULL;
        Panel::new(title.clone()).show(ui, |ui| {
            // Drawn with no rows too, saying so, so that the table is always the hub's first stop.
            let empty = if said.is_empty() { tr("No events yet.") } else { tr("No event has a date within the plan.") };
            let data = TableData { label: title.clone(), headers: EventsTable::headers(), rows: shown.rows.clone() };
            let options = TableOptions {
                widths: Widths::Text { wrap: &[1, 2, 3, 4] },
                max_rows: Some(TABLE_ROWS),
                empty: Some(empty),
                select: SelectMode::None,
                sizing: Sizing::FillWidth,
                named_id: true,
                striped: true,
            };
            first = table(ui, &data, &options);
            // Without when each event falls in the plan, every event on in it is in the table: the line says why.
            if let Err(why) = model.spans() {
                Notice::new(Tone::Warn, why.to_owned()).show(ui);
            }
            if let Some(line) = shown.count_line() {
                let tone = if shown.undated.is_empty() { Tone::Info } else { Tone::Warn };
                Notice::new(tone, line).show(ui);
            }
            about_output(ui, ABOUT, &said, buffers, |ui| about(ui, &shown));
        });
        first
    }
}

/// What "About this chart" under the events' table holds: what shared and the plan's own mean, then the events on in the
/// plan with no date within it, and the shared events it switches off, each a line.
fn about(ui: &mut Ui, shown: &EventsTable) {
    Text::new(tr(
        "A shared event is in every plan, and a change to it reaches them all; a plan can switch it off or change it in that plan alone. This plan's own event is in this plan alone.",
    ))
    .shade(Shade::Muted)
    .show(ui);
    for line in shown.undated.iter().chain(&shown.off) {
        Text::new(line.clone()).show(ui);
    }
}
