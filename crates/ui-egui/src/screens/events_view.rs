//! The event editor's view (docs/07 §5.9, §11.2 "Timeline", §11.7 C1, C5, C7, C9): the events of the current scenario,
//! the form for a new one, the editor of the event shown with its dates, anchors and effects, and for a shared event the
//! scenario's override, "Reset" and "Make this scenario's own". It reads the [`EventsModel`] and turns what the user
//! does into [`EventsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The form's pieces, which other screens share, are in [`super::event_fields`].

use super::common::{PendingRemoval, boundary_words, owners_text, people_names};
use super::data::{Boundary, EffectData, EventData, EventEndData, EventRow, EventScope};
use super::event_fields::{
    Anchors, EVENT_FORM_LEVEL, EditorState, EventOut, InScenario, detached, draft_fields, effect_words, event_fields,
    named, override_fields,
};
use super::events::{EventDraft, EventKey, EventsIntent, EventsModel};
use super::fields::{field_key, form, reading_notices, removal_question};
use super::needs::AddForm;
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
use craft::ui::runtime::focus::{self, FocusTarget};

/// The event editor: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct EventsScreen {
    /// The view model.
    pub model: EventsModel,
    state: EditorState,
    /// The add form open now, whose add button the focus goes back to when it closes.
    adding: Option<EventScope>,
    /// Where the focus goes back to once the next pass has drawn.
    focus_back: Option<Back>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// strip over a destination of one view.
    first: Option<Id>,
}

/// The control the focus goes back to when a question or a form closes (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the event shown, or the first add button when no event is left to show.
    Remove,
    /// The add button of a form.
    Add(EventScope),
    /// The first field of the new event form, just opened: the add button that opened it is no longer drawn.
    Form,
    /// The "Add an effect" button of the event shown.
    AddEffect,
    /// The first field of the new effect form, just opened.
    EffectForm,
    /// The remove button of an effect, by its place, or "Add an effect" when it is gone.
    RemoveEffect(usize),
    /// The move button of an effect just moved, by its new place: the same way when it can go further, else the other.
    Moved(usize, bool),
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<EventsIntent>,
    add_shared: Option<Id>,
    add_own: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the new event form.
    first_field: Option<Id>,
    /// The first control of the screen: the first event of the list.
    first: Option<Id>,
    /// What the event's fields drew.
    event: EventOut,
}

/// The key prefix of the new event form's fields.
const NEW: &str = "+";

/// The key prefix of the fields of the event `key` names; its new effect's fields are under it and "+".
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

impl EventsScreen {
    /// Shows the event editor over the shell's household and carries out what the user asked in it.
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: it opens as this screen's own button opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Event) {
            drawn.intents.push(EventsIntent::OpenAdd(EventScope::Household));
        }
        // With no event listed, the first control is an add button, or the new event form's first field.
        self.first = drawn.first.or(drawn.add_shared).or(drawn.first_field);
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to an add button when the event it was on is gone. A form opened last pass: the focus goes to its
        // first field, since the add buttons are no longer drawn (C9). A measuring run leaves it for the real run, which
        // makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_shared),
            Back::Add(EventScope::Household) => drawn.add_shared,
            Back::Add(EventScope::Scenario) => drawn.add_own,
            Back::Form => drawn.first_field,
            Back::AddEffect => drawn.event.add_effect,
            Back::EffectForm => drawn.event.effect_first,
            Back::RemoveEffect(i) => drawn.event.effect_buttons.get(i).and_then(|b| b[2]).or(drawn.event.add_effect),
            Back::Moved(i, earlier) => drawn.event.effect_buttons.get(i).and_then(|b| {
                let (same, other) = if earlier { (b[0], b[1]) } else { (b[1], b[0]) };
                same.or(other).or(b[2])
            }),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let mut opens_form = false;
        for intent in &drawn.intents {
            if let EventsIntent::OpenAdd(scope) = intent {
                self.adding = Some(*scope);
                opens_form = true;
            }
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, EventsIntent::CancelRemove | EventsIntent::ConfirmRemove));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, EventsIntent::CloseAdd | EventsIntent::Add));
        let opens_effect = drawn.intents.iter().any(|i| matches!(i, EventsIntent::OpenAddEffect));
        let closes_effect =
            drawn.intents.iter().any(|i| matches!(i, EventsIntent::CloseAddEffect | EventsIntent::AddEffect));
        let mut effect_back = None;
        for intent in &drawn.intents {
            match intent {
                EventsIntent::CancelRemoveEffect => {
                    effect_back = self.model.effect_removal().map(|r| Back::RemoveEffect(r.index));
                }
                EventsIntent::ConfirmRemoveEffect => effect_back = Some(Back::AddEffect),
                EventsIntent::MoveEffect { index, earlier } => {
                    let to = if *earlier { index.saturating_sub(1) } else { index + 1 };
                    effect_back = Some(Back::Moved(to, *earlier));
                }
                _ => {}
            }
        }
        // A form that opens or closes drops what was typed into it before, which its new draft doesn't hold.
        let shown_prefix = self.model.selected_row().map(|row| event_prefix(&EventKey::of(row)));
        for intent in &drawn.intents {
            match intent {
                EventsIntent::OpenAdd(_) | EventsIntent::CloseAdd => self.state.forget(NEW),
                EventsIntent::OpenAddEffect | EventsIntent::CloseAddEffect => {
                    if let Some(prefix) = &shown_prefix {
                        self.state.forget(&format!("{prefix}+"));
                    }
                }
                _ => {}
            }
        }
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if effect_back.is_some() {
            self.focus_back = effect_back;
        }
        if opens_effect && self.model.new_effect().is_some() {
            self.focus_back = Some(Back::EffectForm);
        }
        if closes_effect && self.model.new_effect().is_none() {
            self.focus_back = Some(Back::AddEffect);
        }
        if closes_dialog {
            self.focus_back = Some(Back::Remove);
        }
        if opens_form && self.model.new_event().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form
            && self.model.new_event().is_none()
            && let Some(adding) = self.adding.take()
        {
            self.focus_back = Some(Back::Add(adding));
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(reading) = self.model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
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
        if let Some(draft) = self.model.new_event().cloned() {
            self.add_form(ui, &draft, &anchors, out);
        }
        self.detail(ui, &anchors, out);
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the event")) {
                Some(true) => out.intents.push(EventsIntent::ConfirmRemove),
                Some(false) => out.intents.push(EventsIntent::CancelRemove),
                None => {}
            }
        }
        if let Some(removal) = self.model.effect_removal().cloned() {
            let words = effect_words(&removal.effect, &anchors, self.model.currency());
            let n = (removal.index + 1).to_string();
            let question = PendingRemoval {
                op: retirecraft_ops::events::UPDATE_EVENT,
                id: removal.key.id.clone(),
                name: trf(
                    "effect {n} of {event} ({effect})",
                    &[("n", &n), ("event", &removal.event), ("effect", &words)],
                ),
                changes: removal.changes.clone(),
                warnings: Vec::new(),
                serial: removal.serial,
            };
            match removal_question(ui, &question, tr("Remove the effect")) {
                Some(true) => out.intents.push(EventsIntent::ConfirmRemoveEffect),
                Some(false) => out.intents.push(EventsIntent::CancelRemoveEffect),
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
                    .description(tr("Shows this event's dates and effects, and lets you change them."))
                    .show(ui)
            });
            out.first = out.first.or(Some(shown.edit.response.id));
            if shown.clicks > 0 {
                out.intents.push(EventsIntent::Select(key));
            }
        }
        if model.new_event().is_none() {
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                let add = flat::icon_button(tr("Add a shared event"), flat::ADD)
                    .description(tr("Adds an event every scenario shares."))
                    .show(ui);
                out.add_shared = Some(add.response.id);
                if add.clicks > 0 {
                    out.intents.push(EventsIntent::OpenAdd(EventScope::Household));
                }
                if model.scenario().is_some() {
                    let own = flat::icon_button(
                        trf("Add an event to {scenario} only", &[("scenario", &scenario)]),
                        flat::ADD,
                    )
                    .description(tr("Adds an event that only this scenario has."))
                    .show(ui);
                    out.add_own = Some(own.response.id);
                    if own.clicks > 0 {
                        out.intents.push(EventsIntent::OpenAdd(EventScope::Scenario));
                    }
                }
            });
        }
    }

    fn add_form(&mut self, ui: &mut Ui, draft: &EventDraft, anchors: &Anchors, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let shared = self.model.reading().filter(|_| draft.scope == EventScope::Household);
        let anchors = &match shared {
            Some(reading) => anchors.for_shared(&reading.household, None),
            None => anchors.clone(),
        };
        let heading = match draft.scope {
            EventScope::Household => tr("New shared event").to_owned(),
            EventScope::Scenario => trf("New event for {scenario} only", &[("scenario", &self.model.scenario_name())]),
        };
        let state = &mut self.state;
        let (intents, first) = form(ui, 3, &heading, |ui| {
            let mut intents = Vec::new();
            let (next, first) = draft_fields(ui, draft, NEW, anchors, &currency, state);
            if let Some(next) = next {
                intents.push(EventsIntent::EditNew(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the event"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(EventsIntent::Add);
                }
                if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(EventsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn detail(&mut self, ui: &mut Ui, anchors: &Anchors, out: &mut Drawn) {
        let (Some(row), Some(event)) = (self.model.selected_row().cloned(), self.model.editable().cloned()) else {
            return;
        };
        let currency = self.model.currency().to_owned();
        let scenario = self.model.scenario_name();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        let shared = row.scope == EventScope::Household;
        // A shared event follows shared events only; its change in this scenario, like a scenario's own event, follows
        // the events on in the scenario (#337).
        let in_scenario = anchors;
        let anchors = &match self.model.reading().filter(|_| shared) {
            Some(reading) => anchors.for_shared(&reading.household, Some(&event.id)),
            None => anchors.clone(),
        };
        // Keyed apart from a scenario's own copy of the same id, so the two never share what is typed.
        let prefix = event_prefix(&EventKey::of(&row));
        let heading = if shared {
            trf("{name}, shared by every scenario", &[("name", &event.name)])
        } else {
            trf("{name}, {scenario}'s own", &[("name", &event.name), ("scenario", &scenario)])
        };
        if shared {
            Text::new(tr(
                "Changes here reach every scenario. To change it in this scenario only, use the section below.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        if shared && row.enabled {
            // Dated, in this scenario, from an event it switches off, the event can't be dated here (#357).
            let over = row.over.as_ref();
            let start = over.and_then(|o| o.start.as_ref()).unwrap_or(&event.start);
            let until = match over.and_then(|o| o.end.as_ref()).or(event.end.as_ref()) {
                Some(EventEndData::Until(point)) => Some(point),
                _ => None,
            };
            let off = [Some(start), until].into_iter().flatten().find_map(|point| match point {
                Boundary::Event { id, .. } if !in_scenario.events.iter().any(|(on, _)| on == id) => Some(id),
                _ => None,
            });
            if let Some(id) = off {
                let name = named(&in_scenario.shared_events, id);
                let says = trf(
                    "{event} is switched off in {scenario}, so this event can't be dated there.",
                    &[("event", &name), ("scenario", &scenario)],
                );
                Notice::new(Tone::Warn, says).announce(Politeness::Polite).show(ui);
            }
        }
        let state = &mut self.state;
        let new_effect = self.model.new_effect().cloned();
        let mut drawn = form(ui, EVENT_FORM_LEVEL, &heading, |ui| {
            event_fields(ui, &event, new_effect.as_ref(), &prefix, anchors, &currency, state)
        });
        out.intents.append(&mut drawn.intents);
        out.event = drawn;
        if let Some(EffectData::BuyProperty { property, .. }) =
            event.effects.iter().find(|e| matches!(e, EffectData::BuyProperty { .. }))
        {
            Text::new(trf(
                "{property} is owned by {owners}.",
                &[("property", &property.name), ("owners", &owners_text(&property.owners, &people))],
            ))
            .show(ui);
        }
        if shared {
            self.override_section(ui, &row, &event, in_scenario, &prefix, out);
        }
        let remove = flat::icon_button(tr("Remove the event…"), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(EventsIntent::AskRemove);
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
        // Keyed apart from the event's own fields, which use numbers below 90.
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
