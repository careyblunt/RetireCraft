//! The Events screen's tile and task screen "Change a shared event in this plan" (docs/ui-style-guide.md §3, §4, #507),
//! in the screen's place: which shared event, each by its name and how this plan has it; then whether it happens in this
//! plan, its start, its end and its amounts there, which change only what is typed; "Reset to the shared event" and "Make
//! this plan's own", each asking first; then the confirm and Cancel. With no shared event it says where to add one. It
//! reads the [`EventsModel`] and turns what the user does into [`EventsIntent`]s. It changes nothing itself.

use super::common::boundary_words;
use super::data::{Boundary, EventEdge, EventEndData};
use super::event_fields::{Anchors, effect_words, end_of, point_of};
use super::events::{EventsIntent, EventsModel, end_words};
use super::events_view::{Drawn, EventsScreen};
use super::fields::{Number, NumberInput, field_key, form, number_field, reading_notices};
use super::override_task::{OverrideField, OverrideIntent, OverrideTask, end_in_plan, start_in_plan};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, which_item};
use crate::flat;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{PromptChoice, StandardPrompt};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::notices::Notice;
use craft::ui::runtime::access::Politeness;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};

/// The icon of the tile.
const ICON: IconId = IconId::new("adjustments");

/// The id the task's questions keep their open state under, with their serial.
const ASK: &str = "retirecraft.events.override.ask";

/// A question the task asks before a command of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Before "Reset to the shared event", while something is typed.
    Reset,
    /// Before "Make this plan's own".
    Detach,
}

/// The control the focus goes to once the next pass has drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The task's tile: the task has just closed.
    Tile,
    /// The button that asked a question, once it is answered.
    Button(Ask),
}

/// What the view keeps of the task between passes: its frame, the shared event chosen while something was typed for the
/// one before, whether the choice takes the focus back, the question open, and where the focus goes next.
#[derive(Debug, Default)]
pub struct OverrideView {
    /// The frame of the task screen: its heading's focus and its question before a discard.
    pub(super) frame: TaskFrame,
    /// The shared event chosen while something was typed, waiting for the discard question's answer.
    switching: Option<String>,
    /// The choice in the first question takes the focus back: the discard was refused.
    focus_choice: bool,
    /// The question open, with its serial, so each opens afresh.
    asking: Option<(u64, Ask)>,
    /// How many questions have been asked.
    asked: u64,
    /// Where the focus goes once the next pass has drawn.
    back: Option<Back>,
    /// Where the focus goes once this pass's intents are carried out: set as a question is answered, so the request is
    /// made in the pass after the question has gone.
    next: Option<Back>,
}

/// What the tile and the task screen drew in a pass.
#[derive(Debug, Default)]
pub struct OverrideDrawn {
    /// The tile's button.
    pub(super) tile: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
    /// "Reset to the shared event", when it is drawn.
    reset: Option<Id>,
    /// "Make this plan's own", when it is drawn.
    detach: Option<Id>,
    /// The button pressed that asks first.
    pressed: Option<Ask>,
    /// The question answered: what it was, and whether to go ahead.
    answered: Option<(Ask, bool)>,
}

/// The key prefix the task's fields keep what is typed under: the draft's serial, which moves on each time a shared
/// event is chosen, so the fields of two drafts never share what is typed. Apart from the event task's, "!".
fn prefix(task: &OverrideTask) -> String {
    format!("~{}", task.serial())
}

/// The task's tile (docs/ui-style-guide.md §3). It is always offered: with no shared event its status says what it
/// needs first, and its task says where to get it.
pub(super) fn tile(model: &EventsModel) -> TaskTile {
    TaskTile {
        icon: ICON,
        title: tr("Change a shared event in this plan").to_owned(),
        description: tr(
            "Switches a shared event off in this plan, moves it or scales its amounts here, or makes it this plan's own.",
        )
        .to_owned(),
        status: model.override_tile_status(),
    }
}

impl EventsScreen {
    /// The key prefix of the task open, if one is.
    pub(super) fn override_prefix(&self) -> Option<String> {
        self.model.override_task().map(prefix)
    }

    /// The task screen "Change a shared event in this plan" (docs/ui-style-guide.md §4, #507), in the screen's place.
    pub(super) fn override_page(&mut self, ui: &mut Ui, task: &OverrideTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Events: change a shared event in this plan").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Events"))]),
            confirm: tr("Save the changes").to_owned(),
        };
        let key = prefix(task);
        let EventsScreen { model, state, over, .. } = self;
        let model: &EventsModel = model;
        let mut intents: Vec<EventsIntent> = Vec::new();
        let (mut reset, mut detach, mut pressed) = (None, None, None);
        let focus_choice = over.focus_choice;
        let drawn = over.frame.show(ui, &words, |ui| {
            if let Some(reading) = model.reading() {
                reading_notices(ui, reading);
            }
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            // A refusal by the core, or of the task as a whole, at the top (docs/ui-style-guide.md §8).
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            for warning in model.warnings() {
                crate::sentences::notice(warning).show(ui);
            }
            if let Some((OverrideField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            if model.scenario().is_none() {
                Text::new(tr("The household has no plan, so a shared event can't be changed in one.")).show(ui);
                return;
            }
            let items = model.override_items();
            if items.is_empty() {
                // Nothing to change: said, with the way to add a shared event (rule 15).
                Text::new(tr(
                    "The household has no shared event yet, so there is nothing to change in this plan. Add one with Add or change an event, choosing Shared by every plan.",
                ))
                .show(ui);
                let link = flat::icon_button(tr("Add or change an event"), flat::OPEN)
                    .description(tr("Opens the task that adds an event."))
                    .show(ui);
                if link.clicks > 0 {
                    intents.push(OverrideIntent::Close.into());
                    intents.push(EventsIntent::OpenTask(None));
                }
                return;
            }
            let alert = match &task.problem {
                Some((OverrideField::Which, why)) => Some(why.clone()),
                _ => None,
            };
            let label = tr("Which shared event");
            if let Some(Some(id)) = which_item(ui, label, &items, false, &task.which, focus_choice, alert.as_ref()) {
                intents.push(OverrideIntent::Choose(id).into());
            }
            let (Some(id), Some(stored)) = (task.which.clone(), task.stored().cloned()) else { return };
            let name = model.override_name(&id);
            let plan = model.scenario_name();
            let anchors = Anchors::of(model);
            let shared = &stored.shared;
            let effects = if shared.effects.is_empty() {
                tr("it does nothing: it is a date that other things can be anchored to").to_owned()
            } else {
                let currency = model.currency();
                shared.effects.iter().map(|e| effect_words(e, &anchors, currency)).collect::<Vec<_>>().join("; ")
            };
            Text::new(trf(
                "As every plan shares it: from {start}, {end}: {effects}.",
                &[
                    ("start", &boundary_words(&shared.start, &anchors.names)),
                    ("end", &end_words(shared.end.as_ref(), &anchors.names)),
                    ("effects", &effects),
                ],
            ))
            .shade(Shade::Muted)
            .show(ui);
            if stored.detached {
                // The plan holds its own copy, which the event task changes: the shared one stays off here.
                Text::new(trf(
                    "{plan} has its own copy of {name}, so the shared event stays off there. Change the copy with Add or change an event.",
                    &[("plan", &plan), ("name", &name)],
                ))
                .show(ui);
                return;
            }
            // Dated, in this plan, from an event it switches off, the event can't be dated here (#357).
            let start = start_in_plan(shared, &task.draft);
            let until = match end_in_plan(shared, &task.draft) {
                Some(EventEndData::Until(point)) => Some(point),
                _ => None,
            };
            let off = [Some(start), until].into_iter().flatten().find_map(|point| match point {
                Boundary::Event { id: on, .. } if *on != id && !anchors.events.iter().any(|(e, _)| e == on) => {
                    Some(on.clone())
                }
                _ => None,
            });
            if let Some(off) = off.filter(|_| task.draft.enabled != Some(false)) {
                let event = anchors.names.events.get(&off).cloned().unwrap_or(off);
                let says = trf(
                    "{event} is switched off in {plan}, so this event can't be dated there.",
                    &[("event", &event), ("plan", &plan)],
                );
                Notice::new(Tone::Warn, says).announce(Politeness::Polite).show(ui);
            }
            let title = trf("{name} in {plan}", &[("name", &name), ("plan", &plan)]);
            let level = outline::SUBSECTION_LEVEL;
            state.clear_waiting();
            let next = form(ui, level, &title, |ui| {
                let mut next = task.draft.clone();
                let anchors = Anchors { own: Some(id.clone()), ..anchors.clone() };
                let mut on = task.draft.enabled != Some(false);
                let shown = Checkbox::new(Bind::bound(&mut on))
                    .label(tr("Happens in this plan"))
                    .description(tr("Clear it to switch the shared event off in this plan."))
                    .show(ui);
                if let Some(on) = shown.events.committed() {
                    next.enabled = if *on { None } else { Some(false) };
                }
                let alert = |field: OverrideField| match &task.problem {
                    Some((at, why)) if *at == field => Some(why.clone()),
                    _ => None,
                };
                let start_alert = alert(OverrideField::Start);
                let starts = (tr("Starts in this plan"), start_alert.as_ref());
                let current = start_in_plan(shared, &task.draft);
                let start_key = field_key(&key, 1);
                if let Some(point) =
                    point_of(ui, starts, &start_key, Some(current), &anchors, EventEdge::Start, state)
                {
                    next.start = Some(point);
                }
                let end_alert = alert(OverrideField::End);
                let ends = (tr("Ends in this plan"), end_alert.as_ref());
                let current = end_in_plan(shared, &task.draft);
                if let Some(Some(end)) = end_of(ui, ends, &field_key(&key, 2), (current, false), &anchors, state) {
                    next.end = Some(end);
                }
                // The core's change to a shared event has no way to say "no end" (gap 158).
                Text::new(tr(
                    "A change in this plan can't make the event a single moment: make it this plan's own for that.",
                ))
                .shade(Shade::Muted)
                .show(ui);
                let scale_key = field_key(&key, 3);
                let input = NumberInput::new(tr("Amounts in this plan"), &scale_key, task.draft.scale, Number::Percent)
                    .range(Some(0.0), Some(1.0))
                    .help(tr("A share of the shared amounts. Empty: the shared amounts."));
                if let Some(scale) = number_field(ui, &mut state.buffers, input) {
                    next.scale = scale;
                }
                Some(next)
            });
            if let Some(next) = next.filter(|next| *next != task.draft) {
                intents.push(OverrideIntent::Edit(next).into());
            }
            // A field that waits for its value, such as a start still being chosen, is part of what was typed.
            let held = state.waiting_under(&key);
            if held != task.held() {
                intents.push(OverrideIntent::Hold(held).into());
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if stored.resettable() {
                    let button = flat::icon_button(tr("Reset to the shared event"), flat::RESET)
                        .description(tr("Drops this plan's changes, so it has the shared event again."))
                        .show(ui);
                    reset = Some(button.response.id);
                    if button.clicks > 0 {
                        pressed = Some(Ask::Reset);
                    }
                }
                let button = flat::icon_button(tr("Make this plan's own"), flat::COPY)
                    .description(tr(
                        "Copies the event, with this plan's changes, into this plan alone. Later changes to the shared event don't reach the copy.",
                    ))
                    .enabled(stored.enabled)
                    .show(ui);
                detach = Some(button.response.id);
                if button.clicks > 0 {
                    pressed = Some(Ask::Detach);
                }
            });
            if !stored.enabled {
                Text::new(tr(
                    "A shared event switched off in this plan can't be made its own: switch it on and save first.",
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
        });
        let answered =
            over.asking.and_then(|(serial, ask)| question(ui, serial, ask, task, model).map(|proceed| (ask, proceed)));
        out.intents.extend(intents);
        out.over.frame = Some(drawn);
        out.over.reset = reset;
        out.over.detach = detach;
        out.over.pressed = pressed;
        out.over.answered = answered;
    }

    /// Acts on what the task screen asked in the pass: a button that asks first opens its question, a question answered
    /// runs its command or gives the focus back, and the frame's confirm and leave run as the event task's do (docs/
    /// ui-style-guide.md §4).
    pub(super) fn settle_override(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.over.frame.take() else { return };
        let Some(task) = self.model.override_task() else { return };
        // A draft edited in this pass counts, as well as the task's.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            EventsIntent::Override(OverrideIntent::Edit(draft)) => Some(task.differs(draft)),
            _ => None,
        });
        let held = drawn.intents.iter().rev().find_map(|intent| match intent {
            EventsIntent::Override(OverrideIntent::Hold(held)) => Some(*held),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| task.differs(&task.draft)) || held.unwrap_or(task.held());
        let view = &mut self.over;
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(ctx) && !overlay::any_open(ctx, OpenFilter::Modal) {
            view.focus_choice = false;
        }
        if pass::real(ctx) {
            match drawn.over.pressed {
                // Nothing typed: nothing is lost, and Undo takes the reset back.
                Some(Ask::Reset) if !typed => drawn.intents.push(OverrideIntent::Reset.into()),
                Some(ask) if view.asking.is_none() => {
                    view.asked += 1;
                    view.asking = Some((view.asked, ask));
                }
                _ => {}
            }
            if let Some((ask, proceed)) = drawn.over.answered {
                view.asking = None;
                view.next = Some(Back::Button(ask));
                if proceed {
                    drawn.intents.push(match ask {
                        Ask::Reset => OverrideIntent::Reset.into(),
                        Ask::Detach => OverrideIntent::Detach.into(),
                    });
                }
            }
        }
        // Another shared event chosen while something is typed for this one asks first.
        let chosen = drawn.intents.iter().position(|i| matches!(i, EventsIntent::Override(OverrideIntent::Choose(_))));
        if typed
            && let Some(at) = chosen
            && let EventsIntent::Override(OverrideIntent::Choose(id)) = drawn.intents.remove(at)
        {
            view.switching = Some(id);
            view.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = view.asking.is_some() || shell.panel();
        let escaped = !others && view.frame.escape(ctx, rtl);
        match view.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(OverrideIntent::Confirm.into()),
            Some(TaskEnd::Leave) => drawn.intents.push(OverrideIntent::Close.into()),
            Some(TaskEnd::Switch) => {
                if let Some(id) = view.switching.take() {
                    drawn.intents.push(OverrideIntent::Choose(id).into());
                }
            }
            Some(TaskEnd::Stay) => {
                view.switching = None;
                view.focus_choice = true;
            }
            None => {}
        }
    }

    /// What opening, choosing or closing the task leaves for the view, given its prefix `before` the pass's intents: an
    /// opened task's heading takes the focus and its fields show its draft; a closed one gives the focus to its tile,
    /// unless the event task opened in its place.
    pub(super) fn after_override(&mut self, before: Option<&str>) {
        let now = self.override_prefix();
        if let Some(next) = self.over.next.take() {
            self.over.back = Some(next);
        }
        match (before, now.as_deref()) {
            (Some(was), None) => {
                self.state.forget(was);
                self.over.switching = None;
                self.over.asking = None;
                if self.model.event_task().is_none() {
                    self.over.back = Some(Back::Tile);
                }
            }
            (None, Some(now)) => {
                self.state.forget(now);
                self.over.frame.open();
            }
            (Some(was), Some(now)) if was != now => {
                self.state.forget(was);
                self.state.forget(now);
            }
            _ => {}
        }
    }

    /// The task closed on a refresh, by a change of plan, household or what-if mode, or of its shared event elsewhere:
    /// what was typed for it is dropped, and its tile takes the focus.
    pub(super) fn override_closed_by_refresh(&mut self, before: Option<&str>) {
        if let Some(was) = before
            && self.override_prefix().is_none()
        {
            self.state.forget(was);
            self.over.switching = None;
            self.over.asking = None;
            self.over.back = Some(Back::Tile);
        }
    }

    /// Puts the focus where the task last asked, on the control as this pass drew it (C9). A measuring run leaves it
    /// for the real run.
    pub(super) fn override_focus(&mut self, ctx: &Context, drawn: &Drawn) {
        let back = pass::take(ctx, &mut self.over.back).and_then(|back| match back {
            Back::Tile => drawn.over.tile,
            Back::Button(Ask::Reset) => drawn.over.reset.or(drawn.over.detach),
            Back::Button(Ask::Detach) => drawn.over.detach,
        });
        if let Some(id) = back {
            focus::request(ctx, FocusTarget::Id(id));
        }
        if self.over.back.is_some() {
            ctx.request_repaint();
        }
    }
}

/// The question `ask`, open as question `serial` over `task`: what the command does, then the button that runs it
/// beside the one that keeps things as they are. Escape and Enter keep them. `Some(true)` to go ahead, `Some(false)` to
/// keep, `None` while it waits.
fn question(ui: &mut Ui, serial: u64, ask: Ask, task: &OverrideTask, model: &EventsModel) -> Option<bool> {
    let name = task.which.as_deref().map(|id| model.override_name(id)).unwrap_or_default();
    let plan = model.scenario_name();
    let typed = task.changed();
    let (title, text, proceed, keep) = match ask {
        Ask::Reset => (
            tr("Reset to the shared event"),
            trf(
                "Reset {name} in {plan} to the shared event? What was typed is dropped, and {plan}'s changes to it are removed. Undo takes it back.",
                &[("name", &name), ("plan", &plan)],
            ),
            tr("Reset"),
            tr("Keep editing"),
        ),
        Ask::Detach => {
            let text = trf(
                "Make {name} {plan}'s own? {plan} gets its own copy of the event, with its changes in {plan}, and the shared event is switched off there. Later changes to the shared event don't reach the copy. Undo takes it back.",
                &[("name", &name), ("plan", &plan)],
            );
            let text =
                if typed { trf("{question} What was typed is not saved.", &[("question", &text)]) } else { text };
            (tr("Make this plan's own"), text, tr("Make it this plan's own"), tr("Keep it shared"))
        }
    };
    ui.push_id((ASK, serial), |ui| {
        StandardPrompt::custom(text)
            .title(title.to_owned())
            .button(PromptChoice::Proceed, proceed.to_owned())
            .button(PromptChoice::Cancel, keep.to_owned())
            // Enter and Escape keep things as they are: the command takes a deliberate choice.
            .default_choice(PromptChoice::Cancel)
            .show(ui)
            .answer
            .map(|answer| answer.choice == PromptChoice::Proceed)
    })
    .inner
}
