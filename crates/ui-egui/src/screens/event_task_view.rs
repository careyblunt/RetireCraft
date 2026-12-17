//! The Events screen's tile and task screen "Add or change an event" (docs/ui-style-guide.md §3, §4, #504), in the
//! screen's place: which event, each by its name and whether it is shared or this plan's own, then a new one; Remove for
//! one chosen; its fields and its effects, which change only what is typed; then the confirm and Cancel. It reads the
//! [`EventsModel`] and turns what the user does into [`EventsIntent`]s. It changes nothing itself.

use super::data::EventScope;
use super::event_fields::{Anchors, effect_key, task_fields};
use super::event_task::{EventField, EventTask, TILE_PRESETS, task_add, task_description, task_heading, task_title};
use super::events::{EffectField, EventsIntent, EventsModel, NewEffect};
use super::events_view::{Back, Drawn, EventsScreen};
use super::fields::{ask_remove_button, field_key, form, reading_notices};
use super::task::{TaskEnd, TaskTile, TaskWords, tile_grid, which_item};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::Show as _;
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;

/// The icon of the tile that opens the task with `preset`, each tile's its own (#505): the rail's Events icon for "Add
/// or change an event"; an arrow up for a payment out, down for a payment in; a line over time for a period of
/// spending, a clock for a period of income. For a purchase, the Home and debts hub's own property icon; for a sale, an
/// exchange, the property for money; for an early repayment, that hub's own debt icon (#506).
fn tile_icon(preset: Option<NewEffect>) -> IconId {
    IconId::new(match preset {
        Some(NewEffect::PaymentOut) => "arrow_up",
        Some(NewEffect::MoneyIn) => "arrow_down",
        Some(NewEffect::Spending) => "chart_line",
        Some(NewEffect::Income) => "clock",
        Some(NewEffect::BuyProperty) => "folder",
        Some(NewEffect::SellProperty) => "swap_horizontal",
        Some(NewEffect::Overpay) => "layers",
        _ => "flag",
    })
}

/// What a tile's task with `preset` needs before it can be done, and where to add it, when the household lacks it: a
/// property to sell, or a debt to pay off (#506).
fn needs_first(model: &EventsModel, preset: Option<NewEffect>) -> Option<&'static str> {
    match preset {
        Some(NewEffect::SellProperty) if model.properties_offered().is_empty() => Some(tr(
            "The household has no property to sell yet. Add one on Assets and debts, under Home and debts, or plan one with Buy a property first.",
        )),
        Some(NewEffect::Overpay) if model.debts_offered().is_empty() => Some(tr(
            "The household has no debt to pay off yet. Add one on Assets and debts, under Home and debts, first.",
        )),
        _ => None,
    }
}

/// The key of the Events screen's tile grid.
const TILES: &str = "retirecraft.events.tiles";

/// The key prefix the task's fields keep what is typed under: the draft's serial, which moves on each time an event is
/// chosen, so the fields of two drafts never share what is typed. Apart from the override's prefixes, "#" and "&".
fn task_prefix(task: &EventTask) -> String {
    format!("!{}", task.serial())
}

/// The field a problem with `field` is said beside, among those that keep what is typed under `prefix`: `None` for one
/// said beside a choice, or at the top.
fn alert_key(prefix: &str, field: EventField) -> Option<String> {
    let EventField::Effect(key, field) = field else {
        return (field == EventField::Name).then(|| field_key(prefix, 1));
    };
    let at = effect_key(prefix, key);
    Some(match field {
        EffectField::Amount => field_key(&at, 1),
        EffectField::Rate => field_key(&field_key(&at, 2), 1),
        EffectField::Factor => field_key(&at, 6),
        EffectField::Share => field_key(&at, 7),
        EffectField::Costs => field_key(&at, 8),
        EffectField::Name => field_key(&at, 9),
        EffectField::Loan => field_key(&field_key(&at, 11), 1),
        EffectField::End | EffectField::Account | EffectField::Stream | EffectField::Debt | EffectField::Property => {
            return None;
        }
    })
}

impl EventsScreen {
    /// The key prefix of the task open, if one is.
    pub(super) fn task_prefix(&self) -> Option<String> {
        self.model.event_task().map(task_prefix)
    }

    /// Drops what was typed for the task under `prefix`, and the choices held for it: the task closed, or its draft
    /// started afresh.
    pub(super) fn forget_task(&mut self, prefix: &str) {
        self.state.forget(prefix);
        self.switching = None;
    }

    /// The screen's task tiles (docs/ui-style-guide.md §3), where the two add buttons were until the Events hub
    /// (#510): the life-event tiles, each opening the task with its effect already chosen (#505), then "Add or change an
    /// event", then "Change a shared event in this plan" (#507).
    pub(super) fn tiles(&self, ui: &mut Ui, out: &mut Drawn) {
        let mut tiles: Vec<TaskTile> = TILE_PRESETS
            .iter()
            .map(|preset| TaskTile {
                icon: tile_icon(*preset),
                title: task_title(*preset).to_owned(),
                description: task_description(*preset).to_owned(),
                status: self.model.event_tile_status(*preset),
            })
            .collect();
        tiles.push(super::override_task_view::tile(&self.model));
        let shown = tile_grid(ui, TILES, &tiles, None);
        out.tiles = TILE_PRESETS.iter().copied().zip(shown.buttons.iter().copied()).collect();
        out.over.tile = shown.buttons.get(TILE_PRESETS.len()).copied().flatten();
        match shown.pressed {
            Some(at) if at == TILE_PRESETS.len() => out.intents.push(super::override_task::OverrideIntent::Open.into()),
            Some(at) => {
                if let Some(preset) = TILE_PRESETS.get(at) {
                    out.intents.push(EventsIntent::OpenTask(*preset));
                }
            }
            None => {}
        }
    }

    /// The task screen "Add or change an event" (docs/ui-style-guide.md §4, #504): first which event, each by its name
    /// and then a new one, with Remove for one chosen; then its fields and effects; then the confirm button, named for
    /// what it does, and Cancel.
    pub(super) fn task_page(&mut self, ui: &mut Ui, task: &EventTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: task_heading(task.preset).to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Events"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { task_add(task.preset) }.to_owned(),
        };
        let prefix = task_prefix(task);
        let EventsScreen { model, state, frame, focus_choice, .. } = self;
        let model: &EventsModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let mut fields = None;
        // A problem with a choice of a new effect is said beside that choice.
        state.alert_choice(match &task.problem {
            Some((EventField::Effect(key, field), why)) => Some((effect_key(&prefix, *key), *field, why.clone())),
            _ => None,
        });
        let drawn = frame.show(ui, &words, |ui| {
            if let Some(reading) = model.reading() {
                reading_notices(ui, reading);
            }
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            for warning in model.warnings() {
                crate::sentences::notice(warning).show(ui);
            }
            if let Some((EventField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            // With nothing to sell or to pay off, the task can't be done yet: it says so, and where to add one (rule 15).
            if let Some(why) = needs_first(model, task.preset) {
                Notice::new(Tone::Warn, why.to_owned()).show(ui);
            }
            let items = model.task_items(task.preset);
            if let Some(which) = which_item(ui, tr("Which event"), &items, true, &task.which, *focus_choice, None) {
                intents.push(EventsIntent::ChooseEvent(which));
            }
            if task.which.is_some() {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the event…"));
                remove = Some(button);
                if pressed {
                    intents.push(EventsIntent::AskRemove);
                }
            }
            let scope = task.which.as_ref().map_or(task.draft.scope, |key| key.scope);
            if task.which.is_some() && scope == EventScope::Household {
                Text::new(tr(
                    "This is the event as every plan shares it, without this plan's changes to it: a change here reaches every plan.",
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
            // A shared event follows shared events only, and scales only the streams every plan that has it holds; a
            // plan's own event follows the events on in the plan (#337).
            let anchors = Anchors::of(model);
            let anchors = match model.reading().filter(|_| scope == EventScope::Household) {
                Some(reading) => {
                    anchors.for_shared(&reading.household, task.which.as_ref().map(|key| key.id.as_str()))
                }
                None => anchors,
            };
            let title = match &task.which {
                Some(key) => model.task_item_name(key),
                None => tr("New event").to_owned(),
            };
            let plan = model.scenario().map(|_| model.scenario_name());
            let level = outline::SUBSECTION_LEVEL;
            state.clear_waiting();
            let drawn = form(ui, level, &title, |ui| {
                let at = (task, prefix.as_str(), level);
                Some(task_fields(ui, at, (&anchors, model.currency(), plan.as_deref()), state, &mut intents))
            });
            fields = drawn;
            // A field that waits for its value, such as a fixed rate picked and not typed, is part of what was typed.
            let held = state.waiting_under(&prefix);
            if held != task.held() {
                intents.push(EventsIntent::HoldTask(held));
            }
        });
        out.intents.extend(intents);
        out.task_remove = remove;
        out.fields = fields.unwrap_or_default();
        out.frame = Some(drawn);
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    pub(super) fn settle_task(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        let Some(task) = self.model.event_task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass. An effect added, moved or taken off is typed too.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            EventsIntent::EditTask(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let held = drawn.intents.iter().rev().find_map(|intent| match intent {
            EventsIntent::HoldTask(held) => Some(*held),
            _ => None,
        });
        let effects = drawn.intents.iter().any(|i| {
            matches!(
                i,
                EventsIntent::AddTaskEffect | EventsIntent::MoveTaskEffect { .. } | EventsIntent::RemoveTaskEffect(_)
            )
        });
        let typed = edited.unwrap_or_else(|| task.differs(&task.draft)) || held.unwrap_or(task.held()) || effects;
        // Another event chosen while something is typed for this one asks first.
        let chosen = drawn.intents.iter().position(|i| matches!(i, EventsIntent::ChooseEvent(_)));
        if typed && let Some(at) = chosen {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(EventsIntent::ConfirmTask),
            Some(TaskEnd::Leave) => drawn.intents.push(EventsIntent::CloseTask),
            Some(TaskEnd::Switch) => {
                if let Some(choose) = self.switching.take() {
                    drawn.intents.push(choose);
                }
            }
            // The choice is put back: it was never changed, and it takes the focus again.
            Some(TaskEnd::Stay) => {
                self.switching = None;
                self.focus_choice = true;
            }
            None => {}
        }
    }

    /// What opening, confirming or closing the task leaves for the view: an opened task's heading takes the focus and
    /// its fields show its draft; a closed one gives the focus back to its tile; a refused confirm says each problem
    /// beside its field.
    pub(super) fn after_task(&mut self, before: Option<&str>, opened: bool, confirmed: bool) {
        let now = self.task_prefix();
        // Opened, or kept with something typed over a request for it: its heading takes the focus and is said, which
        // says why it was kept.
        if opened && now.is_some() {
            self.frame.open();
        }
        let changed = self.model.event_task().is_some_and(EventTask::changed);
        match (before, now.as_deref()) {
            // Closed: confirmed, removed or left. Its tile takes the focus back.
            (Some(was), None) => {
                self.forget_task(was);
                self.focus_back = Some(Back::Tile);
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some(was), Some(prefix)) if opened && was == prefix && changed => {}
            // Opened, or another event chosen: the fields show the draft, not what was typed before.
            (was, Some(prefix)) if was != Some(prefix) || opened => {
                if let Some(was) = was {
                    self.forget_task(was);
                }
                self.forget_task(prefix);
            }
            _ => {}
        }
        if !confirmed {
            return;
        }
        let Some(task) = self.model.event_task() else { return };
        let prefix = task_prefix(task);
        if let Some((field, why)) = &task.problem
            && let Some(key) = alert_key(&prefix, *field)
        {
            self.state.buffers.alert(&key, why.clone());
        }
    }
}
