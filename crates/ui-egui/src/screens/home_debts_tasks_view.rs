//! The Home and debts hub's tiles and task screens (docs/ui-style-guide.md §3, §4, #471): the "Add or change a property"
//! tile, and its task screen in the hub's place (#477). It reads the [`HomeDebtsModel`] and turns what the user does into
//! [`HomeDebtsIntent`]s, which the screen hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The "Add or change a debt" tile is here too, and its task screen in [`super::debt_task_view`] (#478). "Record a
//! value or balance" (#479) has its tile here and its task screen in [`super::value_task_view`].

use super::common::Recorded;
use super::debt_task_view::{debt_alert_key, debt_prefix};
use super::fields::{
    Buffers, ChartKind, ChartParts, Folded, Number, NumberInput, Questions, SeriesChart, ask_remove_button, field_key,
    form, month_field, number_field, pack_form_with, reading_notices, series_chart_at, text_field_at,
};
use super::home_debts::{HomeDebtsIntent, HomeDebtsModel};
use super::home_debts_tasks::{PropertyField, PropertyTask, PropertyTaskDraft};
use super::home_debts_view::{
    Back, Drawn, HomeDebtsScreen, NEW, PropertyQuestions, Tile, growth_field, owners_field, property_valued,
    usage_entries,
};
use super::task::{TaskEnd, TaskTile, TaskWords, tile_grid, which_item};
use super::value_task::ValueIntent;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::Show as _;
use craft::ui::notices::Notice;
use serde_json::Value;

/// The icon of the "Add or change a property" tile: the rail's Assets and debts icon.
const PROPERTY_ICON: IconId = IconId::new("folder");

/// The icon of the "Add or change a debt" tile.
const DEBT_ICON: IconId = IconId::new("layers");

/// What a tile of the Home and debts hub opens: each tile is known by it, not by its place in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// "Add or change a property".
    Property,
    /// "Add or change a debt" (#478).
    Debt,
    /// "Record a value or balance" (#479).
    Value,
}

/// The key of the Home and debts hub's tile grid.
const TILES: &str = "retirecraft.homedebts.tiles";

/// The key prefix the property task's fields keep what is typed under: the property's id, or the new item mark with the
/// draft's serial for a new one, so the fields of two drafts never share what is typed.
fn task_prefix(task: &PropertyTask) -> String {
    match &task.which {
        Some(id) => format!("~{id}"),
        None => format!("{NEW}{}", task.serial()),
    }
}

/// The key of the growth field under `prefix`; its floor and cap are keyed under it.
fn growth_key(prefix: &str) -> String {
    field_key(prefix, 6)
}

/// The field a refusal of the growth `growth` is said beside: the fixed rate, or the lowest or highest yearly growth.
fn growth_alert_key(prefix: &str, growth: &super::data::Growth) -> String {
    use super::data::Growth;
    let key = growth_key(prefix);
    match growth {
        Growth::Fixed(_) => field_key(&key, 1),
        Growth::Inflation { floor: Some(floor), .. } if *floor <= -1.0 => field_key(&key, 2),
        Growth::Inflation { cap: Some(cap), .. } if *cap <= -1.0 => field_key(&key, 3),
        _ => field_key(&key, 2),
    }
}

impl HomeDebtsScreen {
    /// The property or debt task open, by its tile and the key prefix its fields keep what is typed under. The value
    /// task keeps its own frame and buffers' prefix ([`super::value_task_view`]).
    pub(super) fn open_task(&self) -> Option<(Tile, String)> {
        if let Some(task) = self.model.property_task() {
            return Some((Tile::Property, task_prefix(task)));
        }
        self.model.debt_task().map(|task| (Tile::Debt, debt_prefix(task)))
    }

    /// Whether the task open holds something typed.
    fn task_changed(&self) -> bool {
        self.model.property_task().is_some_and(PropertyTask::changed)
            || self.model.debt_task().is_some_and(super::debt_task::DebtTask::changed)
    }

    /// Drops what was typed for the task under `prefix`, and the choices held for it: the task closed, or its draft
    /// started afresh.
    pub(super) fn forget_task(&mut self, prefix: &str) {
        self.buffers.forget(prefix);
        let under = |key: &String| key.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'));
        self.to_fixed.retain(|key| !under(key));
        self.switching = None;
    }

    /// The hub's task tiles (docs/ui-style-guide.md §3): "Add or change a property", "Add or change a debt" and
    /// "Record a value or balance", which is always offered (#479). Each tile is listed with what its button opens, so a
    /// press and the focus go to the tile's own task whatever its place in the grid.
    pub(super) fn tiles(&self, ui: &mut Ui, out: &mut Drawn) {
        let tiles = [
            (
                TaskTile {
                    icon: PROPERTY_ICON,
                    title: tr("Add or change a property").to_owned(),
                    description: tr("Adds a home or other property, or changes or removes one.").to_owned(),
                    status: self.model.property_tile_status(),
                },
                Opens::Property,
            ),
            (
                TaskTile {
                    icon: DEBT_ICON,
                    title: tr("Add or change a debt").to_owned(),
                    description: tr(
                        "Adds a mortgage, loan or other debt, or changes or removes one, and shows its schedule.",
                    )
                    .to_owned(),
                    status: self.model.debt_tile_status(),
                },
                Opens::Debt,
            ),
            (super::value_task_view::tile(&self.model), Opens::Value),
        ];
        let shown_tiles: Vec<TaskTile> = tiles.iter().map(|(tile, _)| tile.clone()).collect();
        let shown = tile_grid(ui, TILES, &shown_tiles, None);
        for (at, (_, opens)) in tiles.iter().enumerate() {
            let button = shown.buttons.get(at).copied().flatten();
            match opens {
                Opens::Property => out.tile = button,
                Opens::Debt => out.debt_tile = button,
                Opens::Value => out.value_tile = button,
            }
            if shown.pressed == Some(at) {
                out.intents.push(match opens {
                    Opens::Property => HomeDebtsIntent::OpenPropertyTask,
                    Opens::Debt => HomeDebtsIntent::OpenDebtTask,
                    Opens::Value => ValueIntent::Open.into(),
                });
            }
        }
    }

    /// The "Add or change a property" task screen (docs/ui-style-guide.md §4, #477): first which property, each by its
    /// name and then a new one, with Remove for one chosen; then its fields; for one chosen, its recorded values; then
    /// the confirm button, named for what it does, and Cancel.
    pub(super) fn property_task_page(&mut self, ui: &mut Ui, task: &PropertyTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Home and debts: add or change a property").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Home and debts"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the property") }.to_owned(),
        };
        let HomeDebtsScreen { model, buffers, frame, focus_choice, to_fixed, .. } = self;
        let model: &HomeDebtsModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let mut owning = None;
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
            if let Some((PropertyField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            let label = tr("Which property");
            if let Some(which) = which_item(ui, label, &model.property_items(), true, &task.which, *focus_choice, None)
            {
                intents.push(HomeDebtsIntent::ChooseProperty(which));
            }
            if let Some(id) = &task.which {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the property…"));
                remove = Some(button);
                if pressed {
                    intents.push(HomeDebtsIntent::AskRemove(super::home_debts::Item::Property(id.clone())));
                }
            }
            let (next, owners) = task_fields(ui, model, buffers, to_fixed, task);
            if let Some(next) = next {
                intents.push(HomeDebtsIntent::EditPropertyTask(next));
            }
            // A switch to a fixed rate, held until its rate is typed, is part of what was typed (#489 review).
            let held = to_fixed.contains(&growth_key(&task_prefix(task)));
            if held != task.fixed_rate_held() {
                intents.push(HomeDebtsIntent::HoldPropertyRate(held));
            }
            owning = Some(owners);
            values_chart(ui, model, buffers, task);
        });
        out.intents.extend(intents);
        out.task_remove = remove;
        if let Some((choice, one_left)) = owning {
            out.owners = choice;
            out.owners_focus |= one_left;
        }
        out.frame = Some(drawn);
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    pub(super) fn settle_task(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        let Some((tile, _)) = self.open_task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let (property, debt) = (self.model.property_task(), self.model.debt_task());
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            HomeDebtsIntent::EditPropertyTask(draft) => property.map(|t| t.differs(draft)),
            HomeDebtsIntent::EditDebtTask(draft) => debt.map(|t| t.differs(draft)),
            _ => None,
        });
        let held = drawn.intents.iter().rev().find_map(|intent| match intent {
            HomeDebtsIntent::HoldPropertyRate(held) => Some(*held),
            _ => None,
        });
        // A later rate added or taken off in this pass is typed too.
        let stepped = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::AddDebtStep | HomeDebtsIntent::RemoveDebtStep(_)));
        let typed = edited.unwrap_or_else(|| self.task_changed()) || held == Some(true) || stepped;
        // Another item chosen while something is typed for this one asks first.
        let chosen = drawn
            .intents
            .iter()
            .position(|i| matches!(i, HomeDebtsIntent::ChooseProperty(_) | HomeDebtsIntent::ChooseDebt(_)));
        if typed && let Some(at) = chosen {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        // `open_task` gives only the property or the debt task: the value task is settled by its own view,
        // [`super::value_task_view::settle`] (#495 review).
        let (confirm, leave) = if tile == Tile::Property {
            (HomeDebtsIntent::ConfirmPropertyTask, HomeDebtsIntent::ClosePropertyTask)
        } else {
            (HomeDebtsIntent::ConfirmDebtTask, HomeDebtsIntent::CloseDebtTask)
        };
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(confirm),
            Some(TaskEnd::Leave) => drawn.intents.push(leave),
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
    pub(super) fn after_task(&mut self, before: Option<(Tile, String)>, opened: bool, confirmed: bool) {
        let now = self.open_task();
        // Opened, or kept with something typed over a request for it or for the other task: its heading takes the
        // focus and is said, which says why it was kept.
        if opened && now.is_some() {
            self.frame.open();
        }
        match (&before, &now) {
            // Closed: confirmed, removed or left. Its tile takes the focus back.
            (Some((tile, was)), None) => {
                self.forget_task(was);
                self.focus_back = Some(Back::Tile(*tile));
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some((_, was)), Some((_, prefix))) if opened && was == prefix && self.task_changed() => {}
            // Opened, or another item chosen: the fields show the draft, not what was typed before.
            (was, Some((_, prefix))) if was.as_ref().map(|(_, w)| w) != Some(prefix) || opened => {
                if let Some((_, was)) = was {
                    self.forget_task(was);
                }
                self.forget_task(prefix);
            }
            _ => {}
        }
        if !confirmed {
            return;
        }
        if let Some(task) = self.model.debt_task() {
            let prefix = debt_prefix(task);
            if let Some((field, why)) = &task.problem
                && let Some(key) = debt_alert_key(&prefix, *field)
            {
                self.buffers.alert(&key, why.clone());
            }
            return;
        }
        let Some(task) = self.model.property_task() else { return };
        let prefix = task_prefix(task);
        let key = match &task.problem {
            Some((PropertyField::Name, _)) => field_key(&prefix, 1),
            Some((PropertyField::Growth, _)) => growth_alert_key(&prefix, &task.draft.growth),
            Some((PropertyField::Rate, _)) => field_key(&growth_key(&prefix), 1),
            _ => return,
        };
        if let Some((_, why)) = &task.problem {
            self.buffers.alert(&key, why.clone());
        }
    }
}

/// The task's fields (docs/ui-style-guide.md §4), under a group named for the property, or "New property": its name,
/// what it is used as, who owns it, for a new one its opening value and month, how its value grows, and the "Advanced"
/// fold with the floor and cap of its growth, its cost basis and the pack's property facts. Each is keyed under the
/// task's prefix. The new draft when a field committed, and the owners choice drawn with whether a share typed made one
/// person the owner.
fn task_fields(
    ui: &mut Ui,
    model: &HomeDebtsModel,
    buffers: &mut Buffers,
    to_fixed: &mut std::collections::BTreeSet<String>,
    task: &PropertyTask,
) -> (Option<PropertyTaskDraft>, (Option<craft::egui::Id>, bool)) {
    let draft = &task.draft;
    let prefix = task_prefix(task);
    let currency = model.currency().to_owned();
    let existing = task.which.is_some();
    let title = match &task.which {
        Some(id) => model.property_item_name(id),
        None => tr("New property").to_owned(),
    };
    let alert = |field: PropertyField| match &task.problem {
        Some((at, why)) if *at == field => Some(why.clone()),
        _ => None,
    };
    let owners_alert = alert(PropertyField::Owners);
    let (next, owners) = form(ui, outline::SUBSECTION_LEVEL, &title, |ui| {
        let mut next = draft.clone();
        let (name, _) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name);
        if let Some(name) = name {
            next.name = name;
        }
        if let Some(usage) = super::fields::choice(ui, tr("Used as"), draft.usage, &usage_entries()) {
            next.usage = usage;
        }
        let owning = owners_field(ui, model, buffers, &field_key(&prefix, 5), &draft.owners, owners_alert.as_ref());
        if let Some(owners) = owning.owners {
            next.owners = owners;
        }
        if !existing {
            let value_key = field_key(&prefix, 2);
            let input = NumberInput::new(tr("Opening value"), &value_key, draft.value, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("Optional: the value to record with the property."));
            if let Some(value) = number_field(ui, buffers, input) {
                next.value = value;
            }
            let month_key = field_key(&prefix, 3);
            if let Some(month) =
                month_field(ui, tr("Month of the opening value"), buffers, &month_key, Some(draft.as_of))
            {
                next.as_of = month;
            }
        }
        let growth_key = growth_key(&prefix);
        if let Some(growth) = growth_field(ui, buffers, to_fixed, &growth_key, &draft.growth) {
            next.growth = growth;
        }
        let basis_key = field_key(&prefix, 7);
        let asked =
            PropertyQuestions { growth_key: &growth_key, basis_key: &basis_key, held: &*to_fixed, currency: &currency };
        let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
            asked.draw(ui, buffers, &draft.growth, draft.cost_basis, (&mut next.growth, &mut next.cost_basis))
        };
        let questions = Questions {
            valued: property_valued(&draft.growth, draft.cost_basis),
            alerts: asked.alerts(),
            body: &mut body,
        };
        let pack = Value::Object(draft.pack.clone());
        let fields = model.property_fields();
        let title = if existing { tr("Advanced: about this property") } else { tr("Advanced: new property") };
        let folded = Folded { title, questions: Some(questions), scope: "" };
        let edits = pack_form_with(ui, &field_key(&prefix, 4), fields, &pack, buffers, &currency, folded);
        for (name, value) in edits {
            if value.is_null() {
                next.pack.remove(&name);
            } else {
                next.pack.insert(name, value);
            }
        }
        (Some(next), (owning.choice, owning.one_left))
    });
    (next.filter(|next| next != draft), owners)
}

/// For a property chosen, its recorded values over the months they were recorded in (#477): what the task changes is
/// seen with what it holds. Recording another value is its own task (#479).
fn values_chart(ui: &mut Ui, model: &HomeDebtsModel, buffers: &mut Buffers, task: &PropertyTask) {
    let Some(property) = model.task_property() else { return };
    // Named as the first question names it, "(2)" and so on telling two of one name apart.
    let name = model.property_item_name(&property.id);
    let observed = property.observations.iter().map(|o| (o.as_of, o.value)).collect();
    let values = Recorded::of(vec![(name.clone(), vec![(name.clone(), observed)])]);
    let labels = values.labels();
    // Spaced by date (#538): two records two years apart lie further apart than two a month apart.
    let places = values.places();
    let heading = trf("Recorded values of {property}, in the money of each month", &[("property", &name)]);
    let chart = SeriesChart {
        heading: &heading,
        labels: &labels,
        series: &values.series,
        kind: ChartKind::Lines,
        currency: model.currency(),
        shares: false,
        point: tr("Month shown"),
        parts: ChartParts { places: &places, ..ChartParts::default() },
    };
    // Under the task's heading, at the level of its fields' group (#489 review).
    series_chart_at(ui, &field_key(&task_prefix(task), 30), &chart, buffers, outline::SUBSECTION_LEVEL);
}
