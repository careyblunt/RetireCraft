//! The "Record a value or balance" task screen on the Home and debts hub (docs/ui-style-guide.md §4, #479): its tile,
//! and the task drawn in the hub's place. First which property or debt, each with its kind and latest amount; then that
//! item's recorded amounts, the month and the amount; then the confirm and Cancel. With no property and no debt, the task
//! says so and links to adding one. The [`HomeDebtsScreen`] calls these from its own pass, and hands what they ask to the
//! model as [`HomeDebtsIntent`]s.
//!
//! [`HomeDebtsScreen`]: super::home_debts_view::HomeDebtsScreen

use super::fields::{Buffers, Number, NumberInput, field_key, form, month_field, number_field, reading_notices};
use super::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, which_item};
use super::value_task::{ValueEntry, ValueField, ValueIntent, ValueTask};
use crate::chart::{TableData, TableOptions, table};
use crate::flat;
use crate::format::{money, month_text};
use crate::i18n::{tr, trf};
use crate::outline::SUBSECTION_LEVEL;
use crate::panel::Panel;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Props as _, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use retirecraft_money::Style;

/// The icon of the "Record a value or balance" tile: amounts over time, as "Record a balance" on Accounts has.
const ICON: IconId = IconId::new("chart_line");

/// The mark the task's field keys start with, before the serial of its fields: no other key of the screen starts with
/// it (the new item forms use `+`, a property shown `#`, a debt shown `&` and the property task `~`).
const MARK: &str = "=";

/// The task's title, which its tile's button is named by.
pub(super) fn title() -> &'static str {
    tr("Record a value or balance")
}

/// What the view keeps of the task between passes: its frame, the item chosen while something was typed for the one
/// before, and whether the choice takes the focus back.
#[derive(Debug, Default)]
pub(super) struct ValueView {
    /// The frame of the task screen: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The item chosen in the first question while something was typed, waiting for the discard question's answer.
    switching: Option<Item>,
    /// The choice in the first question takes the focus back: the discard was refused.
    focus_choice: bool,
}

/// What the task screen drew in a pass: its frame.
#[derive(Debug, Default)]
pub(super) struct ValueDrawn {
    /// The frame, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
}

/// The key prefix the task's fields keep what is typed under: one per start of its fields, so an item chosen anew never
/// shows what was typed for the one before.
fn prefix(task: &ValueTask) -> String {
    format!("{MARK}{}", task.serial())
}

/// The task open, by the key prefix of its fields.
pub(super) fn open_prefix(model: &HomeDebtsModel) -> Option<String> {
    model.value_task().map(prefix)
}

/// The "Record a value or balance" tile (docs/ui-style-guide.md §3). It is always offered: with no property and no
/// debt its status says what it needs first, and its task says where to get one.
pub(super) fn tile(model: &HomeDebtsModel) -> TaskTile {
    TaskTile {
        icon: ICON,
        title: title().to_owned(),
        description: tr("Records a property's value or a debt's balance for a month.").to_owned(),
        status: model.value_tile_status(),
    }
}

/// The confirm button, named for what it records.
fn confirm(item: Option<&Item>) -> &'static str {
    match item {
        Some(Item::Property(_)) => tr("Record the value"),
        Some(Item::Debt(_)) => tr("Record the balance"),
        None => tr("Record the value or balance"),
    }
}

/// The task screen, in the hub's place: what it asks goes into `intents`.
pub(super) fn page(
    ui: &mut Ui,
    model: &HomeDebtsModel,
    buffers: &mut Buffers,
    view: &mut ValueView,
    task: &ValueTask,
    intents: &mut Vec<HomeDebtsIntent>,
) -> FrameDrawn {
    let words = TaskWords {
        heading: tr("Home and debts: record a value or balance").to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Home and debts"))]),
        confirm: confirm(task.item.as_ref()).to_owned(),
    };
    let ValueView { frame, focus_choice, .. } = view;
    let mut asked = Vec::new();
    let drawn = frame.show(ui, &words, |ui| {
        if let Some(reading) = model.reading() {
            reading_notices(ui, reading);
        }
        // A refusal of the command, or of the task as a whole, at the top (docs/ui-style-guide.md §8).
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        if let Some(why) = task.problem(ValueField::Whole) {
            Notice::new(Tone::Warn, why.to_owned()).show(ui);
        }
        if let Some(why) = &task.kept {
            Notice::new(Tone::Info, why.clone()).show(ui);
        }
        if model.properties().is_empty() && model.debts().is_empty() {
            // Nothing to record on: said, with the ways to add one (rule 15), and the confirm refuses.
            Text::new(tr(
                "The household has no property or debt yet, so there is nothing to record a value or balance on.",
            ))
            .show(ui);
            let property = flat::icon_button(tr("Add or change a property"), flat::OPEN)
                .description(tr("Opens the task that adds a property."))
                .show(ui);
            if property.clicks > 0 {
                asked.push(ValueIntent::Close.into());
                asked.push(HomeDebtsIntent::OpenPropertyTask);
            }
            let debt = flat::icon_button(tr("Add a debt"), flat::OPEN)
                .description(tr("Goes back to Home and debts, with its form for a new debt open."))
                .show(ui);
            if debt.clicks > 0 {
                asked.push(ValueIntent::Close.into());
                asked.push(HomeDebtsIntent::OpenAddDebt);
            }
            return;
        }
        // A refusal of the choice is said beside the question, as its status.
        let alert = task.problem(ValueField::Item).map(str::to_owned);
        let items = model.value_items();
        let label = tr("Which property or debt");
        if let Some(Some(item)) = which_item(ui, label, &items, false, &task.item, *focus_choice, alert.as_ref()) {
            asked.push(ValueIntent::Choose(item).into());
        }
        if let Some(next) = fields(ui, model, buffers, task) {
            asked.push(ValueIntent::Edit(next).into());
        }
    });
    intents.extend(asked);
    drawn
}

/// The words of the chosen item's part of the task: its recorded amounts' table and heading, the form's title, the
/// amount's field, and the line said when the month typed has an amount already.
struct Words {
    column: &'static str,
    table: String,
    heading: String,
    title: String,
    amount: &'static str,
    held: String,
}

impl Words {
    fn of(item: &Item, name: &str, month: &str) -> Words {
        match item {
            Item::Property(_) => Words {
                column: tr("Value"),
                table: trf("Recorded values of {name}", &[("name", name)]),
                heading: trf("Recorded values of {name}, in the money of each month", &[("name", name)]),
                title: trf("New value for {name}", &[("name", name)]),
                amount: tr("Value to record"),
                held: trf("{month} already has a value recorded: recording replaces it.", &[("month", month)]),
            },
            Item::Debt(_) => Words {
                column: tr("Balance"),
                table: trf("Recorded balances of {name}", &[("name", name)]),
                heading: trf("Recorded balances of {name}, in the money of each month", &[("name", name)]),
                title: trf("New balance for {name}", &[("name", name)]),
                amount: tr("Balance to record"),
                held: trf("{month} already has a balance recorded: recording replaces it.", &[("month", month)]),
            },
        }
    }
}

/// The chosen item's recorded amounts, then the fields of the new one: the month and the amount. The entry as a field
/// committed it, when one did.
fn fields(ui: &mut Ui, model: &HomeDebtsModel, buffers: &mut Buffers, task: &ValueTask) -> Option<ValueEntry> {
    let item = task.item.clone()?;
    let recorded = model.value_recorded(&item)?;
    // Named as the first question names it, "(2)" and so on telling two of one name apart.
    let name = model.value_item_name(&item);
    let currency = model.currency().to_owned();
    let entry = &task.entry;
    let held = |month| recorded.iter().find(|r| r.as_of == month).map(|r| month_text(r.as_of));
    let words = Words::of(&item, &name, &entry.as_of.and_then(held).unwrap_or_default());
    let rows = recorded.iter().map(|r| vec![month_text(r.as_of), money(&currency, r.amount, Style::Full)]).collect();
    let data =
        TableData { label: words.table.clone(), headers: vec![tr("Month").to_owned(), words.column.to_owned()], rows };
    Panel::sub_at(words.heading.clone(), SUBSECTION_LEVEL).show(ui, |ui| table(ui, &data, &TableOptions::amounts()));

    let key = prefix(task);
    let (month_key, amount_key) = (field_key(&key, 1), field_key(&key, 2));
    // A refused confirm is said beside each field, until it is answered.
    for (field, at) in [(ValueField::Month, &month_key), (ValueField::Amount, &amount_key)] {
        match task.problem(field) {
            Some(why) if buffers.alert_of(at).is_none() => buffers.alert(at, why.to_owned()),
            _ => {}
        }
    }
    let next = form(ui, SUBSECTION_LEVEL, &words.title, |ui| {
        let mut next = entry.clone();
        if let Some(month) = month_field(ui, tr("Month recorded"), buffers, &month_key, entry.as_of) {
            next.as_of = Some(month);
        }
        // A month that has an amount is given the new one in its place, as the commands do: said before it is.
        if let Some(held) = next.as_of.and_then(held) {
            let line = Words::of(&item, &name, &held).held;
            Text::new(line).shade(Shade::Muted).show(ui);
        }
        let input = NumberInput::new(words.amount, &amount_key, entry.amount, Number::Money(&currency))
            .range(Some(0.0), None)
            .required();
        if let Some(amount) = number_field(ui, buffers, input) {
            next.amount = amount;
        }
        Some(next)
    });
    next.filter(|next| next != entry)
}

/// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm records
/// the amount, a leave closes the task, asking first when something was typed, and another item chosen after typing
/// asks first too (docs/ui-style-guide.md §4).
pub(super) fn settle(
    view: &mut ValueView,
    ctx: &Context,
    rtl: bool,
    shell: &ShellModel,
    model: &HomeDebtsModel,
    intents: &mut Vec<HomeDebtsIntent>,
    drawn: ValueDrawn,
) {
    let Some(frame_drawn) = drawn.frame else { return };
    let Some(task) = model.value_task() else { return };
    // An entry edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
    // field in the same pass.
    let edited = intents.iter().rev().find_map(|intent| match intent {
        HomeDebtsIntent::Value(ValueIntent::Edit(entry)) => Some(ValueTask::differs(entry)),
        _ => None,
    });
    let typed = edited.unwrap_or_else(|| task.changed());
    let chosen = intents.iter().position(|i| matches!(i, HomeDebtsIntent::Value(ValueIntent::Choose(_))));
    if typed && let Some(at) = chosen {
        if let HomeDebtsIntent::Value(ValueIntent::Choose(item)) = intents.remove(at) {
            view.switching = Some(item);
        }
        view.frame.ask_switch(ctx);
    }
    // Escape belongs to the warnings panel while it is open.
    let escaped = !shell.panel() && view.frame.escape(ctx, rtl);
    match view.frame.settle(ctx, &frame_drawn, escaped, typed) {
        Some(TaskEnd::Confirm) => intents.push(ValueIntent::Confirm.into()),
        Some(TaskEnd::Leave) => intents.push(ValueIntent::Close.into()),
        Some(TaskEnd::Switch) => {
            if let Some(item) = view.switching.take() {
                intents.push(ValueIntent::Choose(item).into());
            }
        }
        // The choice is put back: it was never changed, and it takes the focus again.
        Some(TaskEnd::Stay) => {
            view.switching = None;
            view.focus_choice = true;
        }
        None => {}
    }
}

/// The choice asked to take the focus has been drawn with its request.
pub(super) fn focused_choice(view: &mut ValueView) {
    view.focus_choice = false;
}

/// What opening, choosing or closing in the pass leaves for the view, given the task open `before` it, by its prefix:
/// an opened task's heading takes the focus and its fields show its entry; fields started afresh drop what was typed.
/// Whether the task closed, for its tile to take the focus back.
pub(super) fn after(
    view: &mut ValueView,
    model: &HomeDebtsModel,
    buffers: &mut Buffers,
    before: Option<String>,
) -> bool {
    let now = open_prefix(model);
    match (&before, &now) {
        (Some(was), None) => {
            buffers.forget(was);
            view.switching = None;
            true
        }
        (None, Some(now)) => {
            buffers.forget(now);
            view.frame.open();
            false
        }
        (Some(was), Some(now)) if was != now => {
            buffers.forget(was);
            buffers.forget(now);
            false
        }
        _ => false,
    }
}

/// A link asked for the property task while this one holds something typed: this one is kept, and its heading takes
/// the focus and is said, as an open task asked for again does (docs/ui-style-guide.md §4).
pub(super) fn kept(view: &mut ValueView) {
    view.frame.open();
}
