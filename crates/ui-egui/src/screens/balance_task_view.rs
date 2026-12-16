//! The "Record a balance" task screen on the Accounts hub (docs/ui-style-guide.md §4, #475): its tile, and the task
//! drawn in the hub's place. First which account, each with its latest balance; then that account's recorded balances,
//! and the month, the balance and, for a taxable account, the cost basis in an "Advanced" fold; then the confirm and
//! Cancel. With no account, the task says so and links to "Add or change an account". The [`AccountsScreen`] calls these
//! from its own pass, and hands what they ask to the model as [`AccountsIntent`]s.
//!
//! [`AccountsScreen`]: super::accounts_view::AccountsScreen

use super::accounts::{AccountsIntent, AccountsModel};
use super::balance_task::{BalanceEntry, BalanceField, BalanceIntent, BalanceTask};
use super::data::Role;
use super::fields::{
    Buffers, Number, NumberInput, Questions, field_key, form, month_field, number_field, questions_fold,
};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, which_item};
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

/// The icon of the "Record a balance" tile: balances over time.
const ICON: IconId = IconId::new("chart_line");

/// The task's title, which its tile's button is named by.
pub(super) fn title() -> &'static str {
    tr("Record a balance")
}

/// What the view keeps of the task between passes: its frame, the account chosen while something was typed for the one
/// before, and whether the choice takes the focus back.
#[derive(Debug, Default)]
pub(super) struct BalanceView {
    /// The frame of the task screen: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The account chosen in the first question while something was typed, waiting for the discard question's answer.
    switching: Option<String>,
    /// The choice in the first question takes the focus back: the discard was refused.
    focus_choice: bool,
}

/// What the task screen drew in a pass: its frame, and the link to the account task with no account.
#[derive(Debug, Default)]
pub(super) struct BalanceDrawn {
    /// The frame, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
}

/// The key prefix the task's fields keep what is typed under: one per start of its fields, so an account chosen anew
/// never shows what was typed for the one before.
fn prefix(task: &BalanceTask) -> String {
    format!("${}", task.serial())
}

/// The task open, by the key prefix of its fields.
pub(super) fn open_prefix(model: &AccountsModel) -> Option<String> {
    model.balance_task().map(prefix)
}

/// The "Record a balance" tile (docs/ui-style-guide.md §3). It is always offered: with no account its status says what
/// it needs first, and its task says where to get it.
pub(super) fn tile(model: &AccountsModel) -> TaskTile {
    TaskTile {
        icon: ICON,
        title: title().to_owned(),
        description: tr("Records an account's balance for a month.").to_owned(),
        status: model.balance_tile_status(),
    }
}

/// The task screen, in the hub's place: what it asks goes into `intents`.
pub(super) fn page(
    ui: &mut Ui,
    model: &AccountsModel,
    buffers: &mut Buffers,
    view: &mut BalanceView,
    task: &BalanceTask,
    intents: &mut Vec<AccountsIntent>,
) -> FrameDrawn {
    let words = TaskWords {
        heading: tr("Accounts: record a balance").to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Accounts"))]),
        confirm: tr("Record the balance").to_owned(),
    };
    let BalanceView { frame, focus_choice, .. } = view;
    let mut asked = Vec::new();
    let drawn = frame.show(ui, &words, |ui| {
        if let Some(reading) = model.reading() {
            super::fields::reading_notices(ui, reading);
        }
        // A refusal of the command, or of the task as a whole, at the top (docs/ui-style-guide.md §8).
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        if let Some(why) = task.problem(BalanceField::Whole) {
            Notice::new(Tone::Warn, why.to_owned()).show(ui);
        }
        if let Some(why) = &task.kept {
            Notice::new(Tone::Info, why.clone()).show(ui);
        }
        if model.accounts().is_empty() {
            // Nothing to record on: said, with the way to add one while there is one (rule 15), and the confirm refuses.
            Text::new(tr("The household has no account yet, so there is nothing to record a balance on.")).show(ui);
            if !model.offers_task() {
                Text::new(tr("No account can be added either: the pack offers no kinds of account.")).show(ui);
                return;
            }
            let link = flat::icon_button(tr("Add or change an account"), flat::OPEN)
                .description(tr("Opens the task that adds an account."))
                .show(ui);
            if link.clicks > 0 {
                asked.push(BalanceIntent::Close.into());
                asked.push(AccountsIntent::OpenAccountTask);
            }
            return;
        }
        // A refusal of the choice is said beside the question, as its status (#491 review).
        let alert = task.problem(BalanceField::Account).map(str::to_owned);
        let items = model.balance_items();
        let label = tr("Which account");
        if let Some(Some(id)) = which_item(ui, label, &items, false, &task.account, *focus_choice, alert.as_ref()) {
            asked.push(BalanceIntent::Choose(id).into());
        }
        if let Some(next) = fields(ui, model, buffers, task) {
            asked.push(BalanceIntent::Edit(next).into());
        }
    });
    intents.extend(asked);
    drawn
}

/// The chosen account's recorded balances, then the fields of the new one: the month, the balance, and a taxable
/// account's cost basis folded under "Advanced". The entry as a field committed it, when one did.
fn fields(ui: &mut Ui, model: &AccountsModel, buffers: &mut Buffers, task: &BalanceTask) -> Option<BalanceEntry> {
    let account = model.balance_account()?.clone();
    let name = model.balance_items().into_iter().find(|i| i.key == account.id).map(|i| i.name).unwrap_or_default();
    let currency = model.currency().to_owned();
    let taxable = account.role() == Role::Taxable;
    let mut observations = account.observations.clone();
    observations.sort_by_key(|o| o.as_of);
    let mut headers = vec![tr("Month").to_owned(), tr("Balance").to_owned()];
    if taxable {
        headers.push(tr("Cost basis").to_owned());
    }
    let rows = observations
        .iter()
        .map(|o| {
            let mut row = vec![month_text(o.as_of), money(&currency, o.balance, Style::Full)];
            if taxable {
                row.push(o.cost_basis.map_or_else(|| tr("none").to_owned(), |b| money(&currency, b, Style::Full)));
            }
            row
        })
        .collect();
    let data = TableData { label: trf("Recorded balances of {account}", &[("account", &name)]), headers, rows };
    let heading = trf("Recorded balances of {account}, in the money of each month", &[("account", &name)]);
    Panel::sub_at(heading, SUBSECTION_LEVEL).show(ui, |ui| table(ui, &data, &TableOptions::amounts()));

    let entry = &task.entry;
    let key = prefix(task);
    let (month_key, balance_key, basis_key) = (field_key(&key, 1), field_key(&key, 2), field_key(&key, 3));
    // A refused confirm is said beside each field, until it is answered.
    for (field, at) in [(BalanceField::Month, &month_key), (BalanceField::Balance, &balance_key)] {
        match task.problem(field) {
            Some(why) if buffers.alert_of(at).is_none() => buffers.alert(at, why.to_owned()),
            _ => {}
        }
    }
    let title = trf("New balance for {account}", &[("account", &name)]);
    let next = form(ui, SUBSECTION_LEVEL, &title, |ui| {
        let mut next = entry.clone();
        if let Some(month) = month_field(ui, tr("Month recorded"), buffers, &month_key, entry.as_of) {
            next.as_of = Some(month);
        }
        // A month that has a balance is given the new one in its place, as `record_balance` does: said before it is,
        // with its cost basis when it holds one, which an empty cost basis removes. None is filled in (#491 review).
        let held = next.as_of.and_then(|month| account.observations.iter().find(|o| o.as_of == month));
        if let Some(held) = held {
            let month = month_text(held.as_of);
            let line = if held.cost_basis.is_some() {
                trf(
                    "{month} already has a balance and a cost basis recorded: recording replaces both, and a cost basis left empty is removed.",
                    &[("month", &month)],
                )
            } else {
                trf("{month} already has a balance recorded: recording replaces it.", &[("month", &month)])
            };
            Text::new(line).shade(Shade::Muted).show(ui);
        }
        let input =
            NumberInput::new(tr("Balance to record"), &balance_key, entry.balance, Number::Money(&currency)).required();
        if let Some(balance) = number_field(ui, buffers, input) {
            next.balance = balance;
        }
        // The cost basis is advanced (#429 row 46, #432): folded away, open when it holds one.
        if taxable {
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                let input = NumberInput::new(
                    tr("Cost basis to record"),
                    &basis_key,
                    entry.cost_basis,
                    Number::Money(&currency),
                )
                .range(Some(0.0), None)
                .help(tr("What the investments cost, for the tax on gains."));
                let basis = number_field(ui, buffers, input)?;
                next.cost_basis = basis;
                Some(basis.is_some())
            };
            let questions =
                Questions { valued: entry.cost_basis.is_some(), alerts: vec![basis_key.clone()], body: &mut body };
            questions_fold(ui, &field_key(&key, 4), tr("Advanced: cost basis"), questions, buffers);
        }
        Some(next)
    });
    next.filter(|next| next != entry)
}

/// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm records
/// the balance, a leave closes the task, asking first when something was typed, and another account chosen after
/// typing asks first too (docs/ui-style-guide.md §4).
pub(super) fn settle(
    view: &mut BalanceView,
    ctx: &Context,
    rtl: bool,
    shell: &ShellModel,
    model: &AccountsModel,
    intents: &mut Vec<AccountsIntent>,
    drawn: BalanceDrawn,
) {
    let Some(frame_drawn) = drawn.frame else { return };
    let Some(task) = model.balance_task() else { return };
    // An entry edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
    // field in the same pass.
    let edited = intents.iter().rev().find_map(|intent| match intent {
        AccountsIntent::Balance(BalanceIntent::Edit(entry)) => Some(BalanceTask::differs(entry)),
        _ => None,
    });
    let typed = edited.unwrap_or_else(|| task.changed());
    let chosen = intents.iter().position(|i| matches!(i, AccountsIntent::Balance(BalanceIntent::Choose(_))));
    if typed && let Some(at) = chosen {
        if let AccountsIntent::Balance(BalanceIntent::Choose(id)) = intents.remove(at) {
            view.switching = Some(id);
        }
        view.frame.ask_switch(ctx);
    }
    // Escape belongs to the warnings panel while it is open.
    let escaped = !shell.panel() && view.frame.escape(ctx, rtl);
    match view.frame.settle(ctx, &frame_drawn, escaped, typed) {
        Some(TaskEnd::Confirm) => intents.push(BalanceIntent::Confirm.into()),
        Some(TaskEnd::Leave) => intents.push(BalanceIntent::Close.into()),
        Some(TaskEnd::Switch) => {
            if let Some(id) = view.switching.take() {
                intents.push(BalanceIntent::Choose(id).into());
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
pub(super) fn focused_choice(view: &mut BalanceView) {
    view.focus_choice = false;
}

/// What opening, choosing or closing in the pass leaves for the view, given the task open `before` it, by its prefix:
/// an opened task's heading takes the focus and its fields show its entry; fields started afresh drop what was typed.
/// Whether the task closed, for its tile to take the focus back.
pub(super) fn after(
    view: &mut BalanceView,
    model: &AccountsModel,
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

/// A link elsewhere asked for the account task while this one holds something typed: this one is kept, and its heading
/// takes the focus and is said, as an open task asked for again does (docs/ui-style-guide.md §4).
pub(super) fn kept(view: &mut BalanceView) {
    view.frame.open();
}
