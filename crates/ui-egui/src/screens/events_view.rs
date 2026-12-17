//! The Events screen's view (docs/07 §5.9, §11.2 "Timeline", §11.7 C1, C5, C7, C9): the events of the current scenario,
//! the tiles of the event task, the life-event ones (#505) and "Add or change an event", the event picked, in a line,
//! and for a shared one the scenario's override, "Reset" and "Make this scenario's own". It reads the [`EventsModel`]
//! and turns what the user does into [`EventsIntent`]s, which it hands to the model once the pass has drawn. It changes
//! nothing itself.
//!
//! **Interim, until the Events hub (#510).** The list with its picked event, its line and its override section stays as
//! it was; the task's tile stands where the two add buttons were. Adding an event and changing its fields and effects
//! is the task's (#504), in [`super::event_task_view`]; the form's pieces are in [`super::event_fields`].

use super::common::boundary_words;
use super::data::{Boundary, EventData, EventEndData, EventRow, EventScope};
use super::event_fields::{
    Anchors, EditorState, InScenario, TaskFieldsOut, detached, effect_words, named, override_fields,
};
use super::events::{EventKey, EventsIntent, EventsModel, NewEffect};
use super::fields::{field_key, form, reading_notices, removal_question};
use super::needs::AddForm;
use super::task::{FrameDrawn, TaskFrame};
use crate::flat::{self, flat};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::access::Politeness;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};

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
}

/// The control the focus goes back to when a question or the task closes, or goes to when a control it was on is gone
/// (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Back {
    /// The task's tile: the task has just closed (docs/ui-style-guide.md §4).
    Tile,
    /// The task's Remove, or, when its event is gone, the tile.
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
    /// The first control of the screen: the first event of the list.
    first: Option<Id>,
    /// The task's Remove, for an event chosen.
    pub(super) task_remove: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
    /// What the task's fields drew.
    pub(super) fields: TaskFieldsOut,
}

/// The key prefix of the override fields of the event `key` names.
fn event_prefix(key: &EventKey) -> String {
    match key.scope {
        EventScope::Household => format!("#{}", key.id),
        EventScope::Scenario => format!("&{}", key.id),
    }
}

/// What a row of the list says of an event: shared or the scenario's own, and changed or switched off there.
fn status(row: &EventRow) -> &'static str {
    match (row.scope, row.enabled, row.overridden) {
        (EventScope::Scenario, _, _) => tr("this scenario's own"),
        (EventScope::Household, false, _) => tr("shared, switched off in this scenario"),
        (EventScope::Household, true, true) => tr("shared, changed in this scenario"),
        (EventScope::Household, true, false) => tr("shared"),
    }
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
        self.model.refresh(shell);
        // The plan, the household or the event changed under the open task, which closed it: its tile takes the focus.
        if let Some(was) = &task_was
            && self.task_prefix().is_none()
        {
            self.forget_task(was);
            self.focus_back = Some(Back::Tile);
        }
        // The Timeline's Open found the task with something typed and kept it: its heading takes the focus and is said.
        if pass::real(ui.ctx()) && self.model.take_kept_task() {
            self.frame.open();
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
        self.first = drawn.frame.as_ref().and_then(|f| f.first).or(drawn.first).or(first_tile);
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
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
            Back::TaskRemove => drawn.task_remove.or_else(|| drawn.tile_of(self.tile_of_task)),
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
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        self.after_task(task_before.as_deref(), opens_task, confirms_task);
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
        // The task screen, while it is open, takes the screen's place (docs/ui-style-guide.md §4).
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
        let anchors = Anchors::of(&self.model);
        self.list(ui, &anchors, out);
        self.tiles(ui, out);
        self.detail(ui, &anchors, out);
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

    fn list(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let model = &self.model;
        let scenario = model.scenario_name();
        outline::heading(ui, trf("Events in {scenario}", &[("scenario", &scenario)]));
        Text::new(tr(
            "A shared event is a fact every scenario holds: a change to it reaches them all. A scenario can switch it off, move it or scale its amounts in its own override, or make it its own copy. A scenario's own event is in that scenario alone.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if model.rows().is_empty() {
            Text::new(tr("No events yet.")).shade(Shade::Muted).show(ui);
        }
        for row in model.rows() {
            let label = trf(
                "{name}: {status}, from {start}",
                &[
                    ("name", &row.event.name),
                    ("status", status(row)),
                    ("start", &boundary_words(&row.event.start, &anchors.names)),
                ],
            );
            let key = EventKey::of(row);
            let on = model.selected() == Some(&key);
            let shown = flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows what this event does, and for a shared one this scenario's changes to it."))
                    .show(ui)
            });
            out.first = out.first.or(Some(shown.edit.response.id));
            if shown.clicks > 0 {
                out.intents.push(EventsIntent::Select(key));
            }
        }
    }

    /// The event picked: a line of what it does, read only, since the task changes it; whether it can be dated in this
    /// scenario; and for a shared one, this scenario's override.
    fn detail(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let (Some(row), Some(event)) = (self.model.selected_row().cloned(), self.model.editable().cloned()) else {
            return;
        };
        let currency = self.model.currency().to_owned();
        let scenario = self.model.scenario_name();
        let shared = row.scope == EventScope::Household;
        let effects = if event.effects.is_empty() {
            tr("it does nothing: it is a date that other things can be anchored to").to_owned()
        } else {
            event.effects.iter().map(|e| effect_words(e, anchors, &currency)).collect::<Vec<_>>().join("; ")
        };
        Text::new(trf(
            "{name}, from {start}: {effects}.",
            &[("name", &event.name), ("start", &boundary_words(&event.start, &anchors.names)), ("effects", &effects)],
        ))
        .show(ui);
        if shared && row.enabled {
            // Dated, in this scenario, from an event it switches off, the event can't be dated here (#357).
            let over = row.over.as_ref();
            let start = over.and_then(|o| o.start.as_ref()).unwrap_or(&event.start);
            let until = match over.and_then(|o| o.end.as_ref()).or(event.end.as_ref()) {
                Some(EventEndData::Until(point)) => Some(point),
                _ => None,
            };
            let off = [Some(start), until].into_iter().flatten().find_map(|point| match point {
                Boundary::Event { id, .. } if !anchors.events.iter().any(|(on, _)| on == id) => Some(id),
                _ => None,
            });
            if let Some(id) = off {
                let name = named(&anchors.shared_events, id);
                let says = trf(
                    "{event} is switched off in {scenario}, so this event can't be dated there.",
                    &[("event", &name), ("scenario", &scenario)],
                );
                Notice::new(Tone::Warn, says).announce(Politeness::Polite).show(ui);
            }
        }
        if shared {
            let prefix = event_prefix(&EventKey::of(&row));
            self.override_section(ui, &row, &event, anchors, &prefix, out);
        }
    }

    fn override_section(
        &mut self,
        ui: &mut Ui,
        row: &EventRow,
        shared: &EventData,
        anchors: &Anchors,
        prefix: &str,
        out: &mut Drawn,
    ) {
        if self.model.scenario().is_none() {
            Text::new(tr("The household has no scenario, so the event can't be changed in one.")).show(ui);
            return;
        }
        let over = row.over.clone().unwrap_or_default();
        let scenario = self.model.scenario_name();
        let heading = trf("{name} in {scenario} only", &[("name", &shared.name), ("scenario", &scenario)]);
        let state = &mut self.state;
        let key = field_key(prefix, 90);
        let there = InScenario { enabled: row.enabled, detached: detached(self.model.rows(), &shared.id) };
        let changed = form(ui, 3, &heading, |ui| override_fields(ui, shared, &over, there, &key, anchors, state));
        if let Some(next) = changed {
            out.intents.push(EventsIntent::SetOverride(next));
        }
        let state_text = match (row.enabled, row.overridden) {
            (false, _) => tr("It is switched off in this scenario."),
            (true, true) => tr("This scenario changes it."),
            (true, false) => tr("This scenario has it as shared."),
        };
        Text::new(state_text).show(ui);
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            let reset = flat::icon_button(tr("Reset"), flat::RESET)
                .description(if there.detached {
                    tr("This scenario has its own copy of the event: remove that copy to have the shared event again.")
                } else {
                    tr("Drops this scenario's changes, so it has the shared event again.")
                })
                .enabled(row.overridden && !there.detached)
                .show(ui);
            if reset.clicks > 0 {
                out.intents.push(EventsIntent::ClearOverride);
            }
            let detach = flat::icon_button(tr("Make this scenario's own"), flat::COPY)
                .description(tr(
                    "Copies the event, with this scenario's changes, into this scenario alone. Later changes to the shared event don't reach the copy.",
                ))
                .enabled(row.enabled)
                .show(ui);
            if detach.clicks > 0 {
                out.intents.push(EventsIntent::Detach);
            }
        });
        if !row.enabled {
            Text::new(tr("A shared event switched off here can't be made this scenario's own: switch it on first."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
}
