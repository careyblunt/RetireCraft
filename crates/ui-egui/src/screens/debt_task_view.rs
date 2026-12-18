//! The "Add or change a debt" task screen (docs/ui-style-guide.md §4, #478), in the Home and debts hub's place: which
//! debt, its fields, its later rates in an "Advanced" fold, and for a debt chosen its schedule, from `debt_schedule`, as
//! the annuity task shows what its purchase does. It reads the [`HomeDebtsModel`] and turns what the user does into
//! [`HomeDebtsIntent`]s. It changes nothing itself.

use super::data::DebtKind;
use super::debt_task::{DebtField, DebtTask, DebtTaskDraft};
use super::fields::{
    Buffers, ChartKind, ChartParts, Number, NumberInput, Questions, SeriesChart, ask_remove_button, choice_alerted,
    field_key, form, month_field, number_field, questions_fold, reading_notices, series_chart_at, text_field_at,
};
use super::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item, RepaymentKind, Schedule};
use super::home_debts_view::{Drawn, HomeDebtsScreen, NEW, owners_field};
use super::task::{TaskWords, which_item};
use crate::chart::{TableData, TableOptions, table};
use crate::flat;
use crate::format::{money, month_text};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::panel::Panel;
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Props as _, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use retirecraft_money::Style;

/// The mark a debt task's key prefix starts with, so its fields never share what is typed with a property's.
const DEBT: &str = "&";

/// The key prefix the debt task's fields keep what is typed under: the debt's id, or the new item mark with the draft's
/// serial for a new one, so the fields of two drafts never share what is typed.
pub(super) fn debt_prefix(task: &DebtTask) -> String {
    match &task.which {
        Some(id) => format!("{DEBT}~{id}"),
        None => format!("{DEBT}{NEW}{}", task.serial()),
    }
}

/// The key of the later rate keyed `key` under `prefix`; its month and rate are keyed under it.
fn step_key(prefix: &str, key: u64) -> String {
    format!("{prefix}/11/{key}")
}

/// The field a problem with `field` is said beside, under `prefix`: `None` for one said beside a choice, or at the top.
pub(super) fn debt_alert_key(prefix: &str, field: DebtField) -> Option<String> {
    Some(match field {
        DebtField::Name => field_key(prefix, 1),
        DebtField::Balance => field_key(prefix, 2),
        DebtField::Rate => field_key(prefix, 4),
        DebtField::Monthly => field_key(prefix, 6),
        DebtField::Ends => field_key(prefix, 7),
        DebtField::StepFrom(key) => field_key(&step_key(prefix, key), 1),
        DebtField::StepRate(key) => field_key(&step_key(prefix, key), 2),
        DebtField::Kind | DebtField::Owners | DebtField::Repayment | DebtField::Whole => return None,
    })
}

/// The kinds of debt, and "Not chosen" while none is.
fn kind_entries(current: Option<DebtKind>) -> Vec<Entry<Option<DebtKind>>> {
    let mut entries: Vec<Entry<Option<DebtKind>>> = [DebtKind::Mortgage, DebtKind::Loan, DebtKind::Other]
        .into_iter()
        .map(|k| Entry::new(Some(k), HomeDebtsModel::debt_kind_name(k)))
        .collect();
    if current.is_none() {
        entries.push(Entry::new(None, tr("Not chosen")));
    }
    entries
}

/// The ways a debt is repaid, and "Not chosen" while none is.
fn repayment_entries(current: Option<RepaymentKind>) -> Vec<Entry<Option<RepaymentKind>>> {
    let mut entries = vec![
        Entry::new(Some(RepaymentKind::Term), tr("Repaid by a month")),
        Entry::new(Some(RepaymentKind::Payment), tr("A fixed monthly payment")),
        Entry::new(Some(RepaymentKind::InterestOnly), tr("Interest only")),
    ];
    if current.is_none() {
        entries.push(Entry::new(None, tr("Not chosen")));
    }
    entries
}

/// The properties a debt can be secured on, each named as the property task names it, "(2)" telling two of one name
/// apart, and none.
fn secured_entries(model: &HomeDebtsModel) -> Vec<Entry<Option<String>>> {
    let mut entries = vec![Entry::new(None, tr("Not secured on a property"))];
    entries.extend(model.properties().iter().map(|p| Entry::new(Some(p.id.clone()), model.property_item_name(&p.id))));
    entries
}

impl HomeDebtsScreen {
    /// The "Add or change a debt" task screen (docs/ui-style-guide.md §4, #478): first which debt, each by its name and
    /// then a new one, with Remove for one chosen; then its fields; for one chosen, its schedule; then the confirm
    /// button, named for what it does, and Cancel.
    pub(super) fn debt_task_page(&mut self, ui: &mut Ui, task: &DebtTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Home and debts: add or change a debt").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Home and debts"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the debt") }.to_owned(),
        };
        let HomeDebtsScreen { model, buffers, frame, focus_choice, .. } = self;
        let model: &HomeDebtsModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let mut owning = None;
        let mut add_step = None;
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
            if let Some((DebtField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            let label = tr("Which debt");
            if let Some(which) = which_item(ui, label, &model.debt_items(), true, &task.which, *focus_choice, None) {
                intents.push(HomeDebtsIntent::ChooseDebt(which));
            }
            if let Some(id) = &task.which {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the debt…"));
                remove = Some(button);
                if pressed {
                    intents.push(HomeDebtsIntent::AskRemove(Item::Debt(id.clone())));
                }
            }
            let (next, owners) = debt_fields(ui, model, buffers, task, (&mut intents, &mut add_step));
            if let Some(next) = next {
                intents.push(HomeDebtsIntent::EditDebtTask(next));
            }
            owning = Some(owners);
            schedule(ui, model, buffers, task);
        });
        out.intents.extend(intents);
        out.task_remove = remove;
        out.add_step = add_step;
        if let Some((choice, one_left)) = owning {
            out.owners = choice;
            out.owners_focus |= one_left;
        }
        out.frame = Some(drawn);
    }
}

/// The task's fields (docs/ui-style-guide.md §4), under a group named for the debt, or "New debt": its name, kind and
/// owners; for a new one its balance owed and that balance's month; its yearly interest rate; how it is repaid, with the
/// monthly payment or the month it ends; the property it is secured on; and the "Advanced" fold with its later rates.
/// Each is keyed under the task's prefix. The new draft when a field committed, and the owners choice drawn with
/// whether a share typed made one person the owner. Adding or removing a later rate goes to `intents`, and the button that
/// adds one to `add`.
fn debt_fields(
    ui: &mut Ui,
    model: &HomeDebtsModel,
    buffers: &mut Buffers,
    task: &DebtTask,
    (intents, add): (&mut Vec<HomeDebtsIntent>, &mut Option<craft::egui::Id>),
) -> (Option<DebtTaskDraft>, (Option<craft::egui::Id>, bool)) {
    let draft = &task.draft;
    let prefix = debt_prefix(task);
    let currency = model.currency().to_owned();
    let new = task.which.is_none();
    // Named as the first question names it, "(2)" and so on telling two of one name apart.
    let title = match &task.which {
        Some(id) => model.debt_item_name(id),
        None => tr("New debt").to_owned(),
    };
    let alert = |field: DebtField| match &task.problem {
        Some((at, why)) if *at == field => Some(why.clone()),
        _ => None,
    };
    let (kind_alert, owners_alert, repayment_alert) =
        (alert(DebtField::Kind), alert(DebtField::Owners), alert(DebtField::Repayment));
    let (next, owners) = form(ui, outline::SUBSECTION_LEVEL, &title, |ui| {
        let mut next = draft.clone();
        let (name, _) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name);
        if let Some(name) = name {
            next.name = name;
        }
        let (kind, _) = choice_alerted(ui, tr("Kind"), draft.kind, &kind_entries(draft.kind), kind_alert.as_ref());
        if let Some(kind) = kind {
            next.kind = kind;
        }
        let owning = owners_field(ui, model, buffers, &field_key(&prefix, 5), &draft.owners, owners_alert.as_ref());
        if let Some(owners) = owning.owners {
            next.owners = owners;
        }
        if new {
            let balance_key = field_key(&prefix, 2);
            let input = NumberInput::new(tr("Balance owed"), &balance_key, draft.balance, Number::Money(&currency))
                .range(Some(0.0), None)
                .required();
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            let month_key = field_key(&prefix, 3);
            if let Some(month) = month_field(ui, tr("Month of the balance"), buffers, &month_key, Some(draft.as_of)) {
                next.as_of = month;
            }
        }
        let rate_key = field_key(&prefix, 4);
        let input = NumberInput::new(tr("Yearly interest rate"), &rate_key, draft.rate, Number::Percent)
            .range(Some(0.0), Some(1.0))
            .help(tr("The rate from the start; a later rate is set under Advanced."));
        // A new debt needs its rate; one chosen with none keeps none until one is typed.
        let input = if new { input.required() } else { input };
        if let Some(rate) = number_field(ui, buffers, input) {
            next.rate = rate;
        }
        // A debt chosen may have no rate: said, since an empty field reads as nothing typed (#481).
        if !new && draft.rate.is_none() {
            Text::new(tr("No interest rate is set, so no interest is charged.")).shade(Shade::Muted).show(ui);
        }
        let (repayment, _) = choice_alerted(
            ui,
            tr("Repayment"),
            draft.repayment,
            &repayment_entries(draft.repayment),
            repayment_alert.as_ref(),
        );
        if let Some(repayment) = repayment {
            next.repayment = repayment;
        }
        match next.repayment {
            Some(RepaymentKind::Payment) => {
                let monthly_key = field_key(&prefix, 6);
                let input =
                    NumberInput::new(tr("Monthly payment"), &monthly_key, draft.monthly, Number::Money(&currency))
                        .range(Some(0.0), None)
                        .required();
                if let Some(monthly) = number_field(ui, buffers, input) {
                    next.monthly = monthly;
                }
            }
            Some(RepaymentKind::Term | RepaymentKind::InterestOnly) => {
                if let Some(month) = month_field(ui, tr("Month it ends"), buffers, &field_key(&prefix, 7), draft.ends) {
                    next.ends = Some(month);
                }
            }
            None => {}
        }
        let secured = choice_alerted(ui, tr("Secured on"), draft.secured_on.clone(), &secured_entries(model), None);
        if let Some(secured) = secured.0 {
            next.secured_on = secured;
        }
        *add = later_rates(ui, buffers, &prefix, task, &mut next, intents);
        (Some(next), (owning.choice, owning.one_left))
    });
    (next.filter(|next| next != draft), owners)
}

/// The debt's later rates, each from its month on, in an "Advanced" fold, open while it holds one (#429 row 62): each
/// one's month and yearly rate and a button that takes it off the draft, then a button that adds one, whose id it gives
/// back while the fold is open. Edits are made to `next`; adding and removing go to `intents`.
fn later_rates(
    ui: &mut Ui,
    buffers: &mut Buffers,
    prefix: &str,
    task: &DebtTask,
    next: &mut DebtTaskDraft,
    intents: &mut Vec<HomeDebtsIntent>,
) -> Option<craft::egui::Id> {
    let mut add = None;
    let draft = &task.draft;
    let alerts: Vec<String> = draft
        .steps
        .iter()
        .flat_map(|s| [field_key(&step_key(prefix, s.key), 1), field_key(&step_key(prefix, s.key), 2)])
        .collect();
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        Text::new(tr("Each later rate applies from its month on, in place of the rate before it."))
            .shade(Shade::Muted)
            .show(ui);
        for (n, step) in draft.steps.iter().enumerate() {
            let place = (n + 1).to_string();
            let key = step_key(prefix, step.key);
            let label = trf("Later rate {n}: month it starts", &[("n", &place)]);
            if let Some(month) = month_field(ui, &label, buffers, &field_key(&key, 1), step.from)
                && let Some(slot) = next.steps.iter_mut().find(|s| s.key == step.key)
            {
                slot.from = Some(month);
            }
            let label = trf("Later rate {n}: yearly interest rate", &[("n", &place)]);
            let rate_key = field_key(&key, 2);
            let input = NumberInput::new(&label, &rate_key, step.rate, Number::Percent).range(Some(0.0), Some(1.0));
            if let Some(rate) = number_field(ui, buffers, input)
                && let Some(slot) = next.steps.iter_mut().find(|s| s.key == step.key)
            {
                slot.rate = rate;
            }
            let remove = flat::icon_button(trf("Remove later rate {n}", &[("n", &place)]), flat::REMOVE)
                .description(tr("Takes it off what is typed; nothing is saved until the task is confirmed."))
                .show(ui);
            if remove.clicks > 0 {
                intents.push(HomeDebtsIntent::RemoveDebtStep(step.key));
            }
        }
        let button = flat::icon_button(tr("Add a later rate"), flat::ADD).show(ui);
        add = Some(button.response.id);
        if button.clicks > 0 {
            intents.push(HomeDebtsIntent::AddDebtStep);
        }
        // An edit changes a rate, never whether there is a later one.
        None
    };
    let questions = Questions { valued: !draft.steps.is_empty(), alerts, body: &mut body };
    questions_fold(ui, &field_key(prefix, 10), tr("Advanced: later rates"), questions, buffers);
    add
}

/// For a debt chosen, its schedule in the current plan, by its own terms (#478): when it is cleared, what is paid and
/// how much of it is interest, its balance owed by year as a chart under the task's heading, at the level of its fields'
/// group, and the same by year as a table. It shows the debt as stored, not as the task would change it: what the task
/// changes is seen once it is saved.
fn schedule(ui: &mut Ui, model: &HomeDebtsModel, buffers: &mut Buffers, task: &DebtTask) {
    let Some(debt) = model.task_debt() else { return };
    // Named as the first question names it, "(2)" and so on telling two of one name apart.
    let name = model.debt_item_name(&debt.id);
    let currency = model.currency().to_owned();
    let amount = |v: f64| money(&currency, v, Style::NoMinor);
    let schedule = match model.schedule(&debt.id) {
        Some(Schedule::Ready(schedule)) => schedule.clone(),
        Some(Schedule::Failed(why)) => {
            Notice::new(Tone::Warn, why.clone()).show(ui);
            return;
        }
        None => {
            Text::new(tr("The household has no scenario, so no schedule can be worked out.")).show(ui);
            return;
        }
    };
    let years = model.schedule_years(&debt.id);
    let labels: Vec<String> = years.iter().map(|y| y.year.to_string()).collect();
    let series =
        vec![(tr("Balance owed at the end of the year").to_owned(), years.iter().map(|y| y.balance).collect())];
    let heading = trf("Schedule of {debt}: balance owed by year, in the money of each month", &[("debt", &name)]);
    let chart = SeriesChart {
        heading: &heading,
        labels: &labels,
        series: &series,
        kind: ChartKind::Lines,
        currency: &currency,
        shares: false,
        point: tr("Year shown"),
        parts: ChartParts::default(),
    };
    // Under the task's heading, at the level of its fields' group (#489 review).
    series_chart_at(ui, &field_key(&debt_prefix(task), 30), &chart, buffers, outline::SUBSECTION_LEVEL);
    let payments: f64 = years.iter().map(|y| y.payments).sum();
    let interest: f64 = years.iter().map(|y| y.interest).sum();
    let cleared = match schedule.cleared {
        Some(month) => trf("It is cleared in {month}.", &[("month", &month_text(month))]),
        None => tr("It is not cleared within the plan.").to_owned(),
    };
    Text::new(trf(
        "From {opening} owed, {payments} is paid in all, {interest} of it interest. {cleared}",
        &[
            ("opening", &amount(schedule.opening)),
            ("payments", &amount(payments)),
            ("interest", &amount(interest)),
            ("cleared", &cleared),
        ],
    ))
    .show(ui);
    if !schedule.overpayments_included {
        Text::new(tr("The schedule follows the debt's own terms: overpayments that events make are not in it."))
            .shade(Shade::Muted)
            .show(ui);
    }
    let headers = vec![
        tr("Year").to_owned(),
        tr("Payments").to_owned(),
        tr("Interest").to_owned(),
        tr("Balance at the end").to_owned(),
    ];
    let rows: Vec<Vec<String>> = years
        .iter()
        .map(|y| vec![y.year.to_string(), amount(y.payments), amount(y.interest), amount(y.balance)])
        .collect();
    let label = trf("Schedule of {debt} by year", &[("debt", &name)]);
    let data = TableData { label, headers, rows };
    Panel::untitled().show(ui, |ui| table(ui, &data, &TableOptions::amounts()));
}
