//! What a plan still needs before its results mean anything (#392; docs/07 §2 P6, AGENTS rule 15). A new household
//! starts with its people and a scenario and nothing else: no spending, and nothing to pay for spending from. A
//! projection of it is all zeros, which a results screen would draw as if it were a result. So a results screen shows
//! what the plan still needs instead, with a button to the screen that adds each, and draws no result until it has
//! them.

use super::data::{HouseholdData, StreamDirection};
use crate::i18n::tr;
use crate::shell::View;
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Scroll, Show as _, ShowContainer as _};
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
                tr("It has nothing to pay for spending from yet: no accounts, no income and no entitlements.")
            }
        }
    }

    /// Each button the need offers: its words, which say what it adds, and the screen that adds it.
    fn links(self) -> Vec<(&'static str, View)> {
        match self {
            Need::Spending => vec![(tr("Add spending"), View::Spending)],
            Need::Means => vec![(tr("Add an account"), View::Accounts), (tr("Add income"), View::Income)],
        }
    }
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

/// What the plan still needs, as an empty state: a heading, what is missing and why no result is shown, and a button
/// for each that opens the screen that adds it, leaving out those to `here`, the screen it is drawn on. The screen the
/// button pressed goes to.
pub fn show(ui: &mut Ui, needs: &[Need], here: View) -> Option<View> {
    let mut message: Vec<&str> = needs.iter().map(|need| need.text()).collect();
    message.push(tr("Its results would show only what is missing, so none are shown until it has these."));
    let links: Vec<(&str, View)> =
        needs.iter().flat_map(|need| need.links()).filter(|(_, view)| *view != here).collect();
    let mut notice = Notice::new(Tone::Neutral, message.join(" "))
        .layout(NoticeLayout::Centred)
        .title(tr("What the plan still needs"));
    for (label, _) in &links {
        notice = notice.action(NoticeAction::new(*label));
    }
    let shown = notice.show(ui);
    shown.action.and_then(|index| links.get(index)).map(|(_, view)| *view)
}

/// [`show`] as a whole page, padded and scrolling as a screen's content: for a results screen that has nothing else to
/// show until the plan has what it needs.
pub fn page(ui: &mut Ui, needs: &[Need], here: View) -> Option<View> {
    let mut shown = Stack::new()
        .pad(Pad::Page)
        .gap(Gap::Section)
        .scroll(Scroll::vertical())
        .show(ui, |ui, _| show(ui, needs, here));
    // The body may run twice, measuring and then for real: the real run's press, once.
    shown.settle(|_, picked| picked.take()).flatten()
}
