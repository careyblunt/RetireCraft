//! The "Add or change an expense" task screen (docs/ui-style-guide.md §4, #501), in the Spending screen's place: which
//! expense, then its fields. It reads the [`SpendingModel`] and turns what the user does into [`SpendingIntent`]s. It
//! changes nothing itself.

use super::data::SpendingClass;
use super::expense_task::{ExpenseDraft, ExpenseField, ExpenseTask};
use super::fields::{
    Ctx, Number, NumberInput, ask_remove_button, boundary_field, choice, field_key, form, number_field,
    reading_notices, text_field,
};
use super::income_view::{growth_field, owner_entries};
use super::spending::{SpendingIntent, SpendingModel};
use super::spending_view::{Drawn, SpendingScreen};
use super::task::{TaskWords, which_item};
use crate::i18n::{tr, trf};
use crate::outline;
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Show as _};
use craft::ui::notices::Notice;

/// The mark the expense task's key prefix starts with, so its fields never share what is typed with the rule's or the
/// run's.
const EXPENSE: &str = "$";

/// The key prefix the task's fields keep what is typed under: the expense's id, or the new item mark for a new one, so
/// the fields of two expenses never share what is typed.
pub(super) fn expense_prefix(task: &ExpenseTask) -> String {
    match &task.which {
        Some(id) => format!("{EXPENSE}~{id}"),
        None => format!("{EXPENSE}+"),
    }
}

/// The field a problem with `field` is said beside, under `prefix`: `None` for one said at the top of the task.
pub(super) fn expense_alert_key(prefix: &str, field: ExpenseField) -> Option<String> {
    match field {
        ExpenseField::Name => Some(field_key(prefix, 1)),
        ExpenseField::Amount => Some(field_key(prefix, 2)),
        ExpenseField::Whole => None,
    }
}

/// The kinds of spending: whether a guardrail may cut it.
fn class_entries() -> Vec<Entry<SpendingClass>> {
    vec![
        Entry::new(SpendingClass::Essential, tr("Essential: never cut")),
        Entry::new(SpendingClass::Discretionary, tr("Discretionary: a guardrail may cut it")),
    ]
}

impl SpendingScreen {
    /// The "Add or change an expense" task screen (docs/ui-style-guide.md §4): first which expense, each of the current
    /// plan's by its name and then a new one, with Remove for one chosen; then its fields; then the confirm button,
    /// named for what it does, and Cancel.
    pub(super) fn expense_task_page(&mut self, ui: &mut Ui, task: &ExpenseTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Spending: add or change an expense").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Spending"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the expense") }.to_owned(),
        };
        let SpendingScreen { model, buffers, held, frame, focus_choice, .. } = self;
        let model: &SpendingModel = model;
        let people = model.people().to_vec();
        let names = model.names();
        let mut intents = Vec::new();
        let mut remove = None;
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
            if let Some((ExpenseField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            let label = trf("Which expense in {scenario}", &[("scenario", &model.scenario_name())]);
            let items = model.expense_items();
            if let Some(which) = which_item(ui, &label, &items, true, &task.which, *focus_choice, None) {
                intents.push(SpendingIntent::ChooseExpense(which));
            }
            if let Some(id) = &task.which {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the expense…"));
                remove = Some(button);
                if pressed {
                    intents.push(SpendingIntent::AskRemove(id.clone()));
                }
            }
            // Named as the first question names it, "(2)" and so on telling two of one name apart.
            let title = match &task.which {
                Some(id) => model.expense_item_name(id),
                None => tr("New expense").to_owned(),
            };
            let mut cx = Ctx { people: &people, names: &names, buffers, held, anchors: None };
            let prefix = expense_prefix(task);
            let fields = (prefix.as_str(), title.as_str(), model.currency());
            if let Some(next) = expense_fields(ui, &mut cx, fields, &task.draft) {
                intents.push(SpendingIntent::EditExpense(next));
            }
        });
        out.intents.extend(intents);
        out.remove_button = remove;
        out.first = drawn.first;
        out.frame = Some(drawn);
    }
}

/// An expense's fields, as its task holds them (docs/ui-style-guide.md §4), under a group named `title`: its name, who
/// pays it, its yearly amount, when it starts and ends, how it rises and its kind of spending. Each is keyed under
/// `prefix`. The new draft when a field committed.
fn expense_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    (prefix, title, currency): (&str, &str, &str),
    draft: &ExpenseDraft,
) -> Option<ExpenseDraft> {
    let next = form(ui, outline::SUBSECTION_LEVEL, title, |ui| {
        let mut next = draft.clone();
        if let Some(name) = text_field(ui, tr("Name"), cx.buffers, &field_key(prefix, 1), &draft.name) {
            next.name = name;
        }
        if let Some(owner) = choice(ui, tr("Paid by"), draft.owner.clone(), &owner_entries(cx.people)) {
            next.owner = owner;
        }
        let amount_key = field_key(prefix, 2);
        let input = NumberInput::new(tr("Yearly amount"), &amount_key, draft.amount, Number::Money(currency))
            .range(Some(0.0), None)
            .help(tr("In the money of the plan's start."));
        if let Some(amount) = number_field(ui, cx.buffers, input) {
            next.amount = amount;
        }
        if let Some(start) = boundary_field(ui, cx, tr("Starts"), &field_key(prefix, 3), &draft.start) {
            next.start = start;
        }
        if let Some(end) = boundary_field(ui, cx, tr("Ends"), &field_key(prefix, 4), &draft.end) {
            next.end = end;
        }
        if let Some(growth) = growth_field(ui, cx, &field_key(prefix, 5), &draft.growth) {
            next.growth = growth;
        }
        if let Some(class) = choice(ui, tr("Kind of spending"), draft.class, &class_entries()) {
            next.class = class;
        }
        Some(next)
    });
    next.filter(|next| next != draft)
}
