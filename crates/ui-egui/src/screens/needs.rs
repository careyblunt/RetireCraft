//! What a plan still needs before its results mean anything (#392; docs/07 §2 P6, AGENTS rule 15). A new household
//! starts with its people and a scenario and nothing else: no spending, and nothing to pay for spending from.
//!
//! - **Both missing:** a projection is all zeros, which a results screen would draw as if it were a result. The screen
//!   shows what the plan still needs in place of its results, and starts no run.
//! - **One missing:** the results are real (an account grows, income is taxed, with no money spending runs short at
//!   once), so they show, under a notice that names what is missing.
//! - **Spending missing:** whatever is measured against spending (the share of paths that last, shortfalls, cuts) means
//!   nothing yet, so it is not shown: a line says it needs spending first.
//!
//! Each need has a button that opens the form that adds it, on the screen that has it ([`AddForm`]).

use super::data::{HouseholdData, StreamDirection};
use crate::i18n::tr;
use crate::shell::View;
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::notices::{Notice, NoticeAction, NoticeLayout};

/// Something a plan needs before its results mean anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Spending: no expense in the scenario and no debt in the household.
    Spending,
    /// Something to pay for spending from: no account, no entitlement and no income in the scenario.
    Means,
}

impl Need {
    /// What is missing, in a sentence.
    pub fn text(self) -> &'static str {
        match self {
            Need::Spending => tr("It has no spending yet: no expenses and no debts."),
            Need::Means => {
                tr("It has nothing to pay for spending from yet: no accounts, no income and no pension incomes.")
            }
        }
    }

    /// Each button the need offers: its words, which say what it adds, and the form that adds it.
    fn links(self) -> Vec<(&'static str, AddForm)> {
        match self {
            Need::Spending => vec![(tr("Add spending"), AddForm::Expense)],
            Need::Means => vec![(tr("Add an account"), AddForm::Account), (tr("Add income"), AddForm::Income)],
        }
    }
}

/// A form that adds something a plan needs, on the screen that has it. A screen asked for it opens it when next shown
/// ([`crate::shell::ShellModel::ask_form`]), as its own "Add …" button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddForm {
    /// Accounts' new account form.
    Account,
    /// Income's new income stream form.
    Income,
    /// Income's "Add or change a pension income" task, on a new pension income (#573).
    PensionIncome,
    /// Spending's "Add or change an expense" task, on a new expense (#501).
    Expense,
    /// Events: "Add or change an event", on a new event.
    Event,
}

impl AddForm {
    /// The view the form is on.
    pub fn view(self) -> View {
        match self {
            AddForm::Account => View::Accounts,
            AddForm::Income | AddForm::PensionIncome => View::Income,
            AddForm::Expense => View::Expenses,
            AddForm::Event => View::Events,
        }
    }
}

/// Whether the plan has nothing to project: neither spending nor anything to pay for it from, so a result would be all
/// zeros and none is shown.
pub fn blocks(needs: &[Need]) -> bool {
    needs.contains(&Need::Spending) && needs.contains(&Need::Means)
}

/// Whether the plan has no spending, so nothing measured against spending means anything yet.
pub fn no_spending(needs: &[Need]) -> bool {
    needs.contains(&Need::Spending)
}

/// The line shown in place of a figure measured against spending, such as the share of paths that last.
pub fn needs_spending(ui: &mut Ui) {
    Text::new(tr(
        "Whether spending is paid in full, and the share of paths that last, are measured against the plan's spending, and it has none yet, so neither is shown.",
    ))
    .show(ui);
}

/// What `scenario` of `household` still needs, in the order a plan is built (§11.1: income, then accounts, then
/// spending). None when the household or the scenario has an event: an event may bring in or pay out money, so its plan
/// is projected as it is. An unknown scenario needs nothing here: the screens say why it can't be read.
pub fn of(household: &HouseholdData, scenario: &str) -> Vec<Need> {
    let Some(plan) = household.scenarios.iter().find(|s| s.id == scenario) else { return Vec::new() };
    if !household.events.is_empty() || !plan.events.is_empty() {
        return Vec::new();
    }
    let streams = |direction: StreamDirection| plan.streams.iter().any(|s| s.direction == direction);
    let mut needs = Vec::new();
    if household.accounts.is_empty() && household.entitlements.is_empty() && !streams(StreamDirection::Income) {
        needs.push(Need::Means);
    }
    if household.liabilities.is_empty() && !streams(StreamDirection::Expense) {
        needs.push(Need::Spending);
    }
    needs
}

/// What the plan still needs, with a button for each form that adds it, leaving out the forms on `here`, the screen
/// it is drawn on, which has its own "Add …" buttons. When the plan has nothing to project it is an empty state in
/// place of the results; otherwise a notice above them. The form whose button was pressed.
pub fn show(ui: &mut Ui, needs: &[Need], here: View) -> Option<AddForm> {
    notice(ui, tr("What the plan still needs"), needs, here, blocks(needs))
}

/// [`show`] under `title`, such as what one of several scenarios still needs. `replaces`: whether it stands in place of
/// the results, or sits above results worked out without what is missing.
pub fn notice(ui: &mut Ui, title: &str, needs: &[Need], here: View, replaces: bool) -> Option<AddForm> {
    let mut message: Vec<&str> = needs.iter().map(|need| need.text()).collect();
    let layout = if replaces {
        message.push(tr("Its results would show only what is missing, so none are shown until it has these."));
        NoticeLayout::Centred
    } else {
        message.push(tr("The results below are worked out without it."));
        NoticeLayout::Bar
    };
    let links: Vec<(&str, AddForm)> =
        needs.iter().flat_map(|need| need.links()).filter(|(_, form)| form.view() != here).collect();
    let mut notice = Notice::new(Tone::Neutral, message.join(" ")).layout(layout).title(title.to_owned());
    for (label, _) in &links {
        notice = notice.action(NoticeAction::new(*label));
    }
    let shown = notice.show(ui);
    shown.action.and_then(|index| links.get(index)).map(|(_, form)| *form)
}

/// [`show`] as a whole page, padded and scrolling as a screen's content: for a results screen that has nothing else to
/// show until the plan has what it needs.
pub fn page(ui: &mut Ui, needs: &[Need], here: View) -> Option<AddForm> {
    let mut shown = Stack::new()
        .pad(Pad::Page)
        .gap(Gap::Section)
        .scroll(Scroll::vertical())
        .show(ui, |ui, _| show(ui, needs, here));
    // The body may run twice, measuring and then for real: the real run's press, once.
    shown.settle(|_, picked| picked.take()).flatten()
}
