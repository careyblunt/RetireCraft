//! What the Expenses hub's chart shows (docs/07 §11.2 "Spending", docs/ui-style-guide.md §2, #508): the plan's spending
//! in each tax year, essential and discretionary, piled a bar a tax year, as the projection works it out. Plain Rust: no
//! egui.
//!
//! The figures are the single path's own: `explain_year`'s `spending.by_stream` of each tax year, read by the shell's
//! Cash flow run ([`super::cash_flow::CashFlowRun`]), which the Cash flow and Withdrawals screens read too, so nothing
//! runs twice. So they are what the projection spends, with each expense's growth, the events that add or scale
//! spending, the step-down in household spending after the first death, and a spending rule's cuts on the single path.
//! Nothing here works out spending of its own (AGENTS.md rule 15).
//!
//! Each line is sorted by the expense it comes from: a household expense by its own class, a survivor's continuation of
//! one (`survivor-<id>`) by that expense's, and an event's spending (`<event>.<n>`, its effect's place) by its effect's.
//! The lines of the year's spending that are no expense of either kind, a debt's payments and an event's one-time costs,
//! are left off the chart, and the chart's notes name each ([`SpendingByYear::left_out`]).

use super::cash_flow::Landed;
use super::data::{EffectData, EventRow, SpendingClass, StreamDirection};
use super::spending::SpendingModel;
use crate::format::basis;
use crate::i18n::{tr, trf};
use std::collections::{BTreeMap, BTreeSet};

/// What the Expenses hub's chart needs of a plan's events, as `list_events` lists them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventSpending {
    /// The class of the spending each event on in the plan adds, by the id the projection gives its line: `<event>.<n>`,
    /// `n` its effect's place in the event.
    pub classes: BTreeMap<String, SpendingClass>,
    /// Each event's name, by its id: the id a line of its one-time costs has.
    pub names: BTreeMap<String, String>,
    /// The events with a one-time cost, which the projection writes under the event's own id: money out in one amount,
    /// an overpayment, a purchase's cash, a sale that does not cover its debt. An event of flows alone writes none.
    pub costs: BTreeSet<String>,
    /// The name of each loan an event takes out, by its id: the id a line of its payments has. It is in no list of the
    /// household's debts.
    pub loans: BTreeMap<String, String>,
}

/// What a line of a tax year's spending is, by its id among the household's items.
#[derive(Clone, Debug, PartialEq)]
pub enum LineKind {
    /// An expense's, or a survivor's continuation of one, or an event's spending: of its class.
    Expense(SpendingClass),
    /// No expense of either kind: a debt's payments, an event's one-time costs, or a line no item of the household
    /// names. In words.
    NotExpense(String),
    /// An expense's id that a debt or an event's one-time costs have too, whose lines the projection adds up as one: it
    /// can't be sorted by kind. In words, with why.
    Unsorted(String),
}

/// The prefix of the id of a survivor's continuation of a stream, before the stream's own id.
const SURVIVOR: &str = "survivor-";

/// What the chart needs of `rows`, the events of a plan as `list_events` lists them: of those on in it, the class of
/// each `Flow` effect that spends, and each one's name. An event the plan switches off adds nothing.
pub fn event_spending(rows: &[EventRow]) -> EventSpending {
    let mut out = EventSpending::default();
    for row in rows.iter().filter(|row| row.enabled) {
        out.names.entry(row.event.id.clone()).or_insert_with(|| row.event.name.clone());
        for (at, effect) in row.event.effects.iter().enumerate() {
            match effect {
                EffectData::Flow { direction: StreamDirection::Expense, class, .. } => {
                    out.classes.entry(format!("{}.{at}", row.event.id)).or_insert(*class);
                }
                EffectData::BuyProperty { loan, .. } => {
                    out.costs.insert(row.event.id.clone());
                    if let Some(loan) = loan {
                        out.loans.entry(loan.id.clone()).or_insert_with(|| loan.name.clone());
                    }
                }
                EffectData::LumpSum { direction: StreamDirection::Expense, .. }
                | EffectData::Overpay { .. }
                | EffectData::SellProperty { .. } => {
                    out.costs.insert(row.event.id.clone());
                }
                _ => {}
            }
        }
    }
    out
}

/// The plan's spending in each tax year, as the Expenses hub charts it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpendingByYear {
    /// Each tax year of the single path, by the pack's label, as Cash flow labels it.
    pub labels: Vec<String>,
    /// The essential spending in each tax year.
    pub essential: Vec<f64>,
    /// The discretionary spending in each tax year, after any cut a spending rule made.
    pub discretionary: Vec<f64>,
    /// The year's spending that is no expense of either kind, by its name, each once: a debt's payments and an event's
    /// one-time costs. Left off the chart, and named in its notes.
    pub left_out: Vec<String>,
    /// The lines that can't be sorted by kind, each once, in words with why: left off the chart, and named in its notes.
    pub unsorted: Vec<String>,
    /// Whether the amounts are in today's money, rather than in the money of each year.
    pub real: bool,
}

impl SpendingModel {
    /// What the spending line `id` of a tax year, named `name` by the projection, is. The id is matched as it is first:
    /// only one that matches no item is taken as a survivor's continuation (`survivor-<id>`) of the item it names, so an
    /// expense whose own id starts so is charted as itself.
    pub fn line_kind(&self, id: &str, name: &str) -> LineKind {
        let mut at = id;
        loop {
            let expense = self.expenses().into_iter().find(|s| s.id == at).map(|s| (s.name.clone(), s.class));
            let expense =
                expense.or_else(|| self.event_spending.classes.get(at).map(|class| (name.to_owned(), *class)));
            let debts = self.reading().map(|r| r.household.liabilities.as_slice()).unwrap_or_default();
            let debt = debts.iter().find(|d| d.id == at).map(|d| d.name.clone());
            let debt = debt.or_else(|| self.event_spending.loans.get(at).cloned());
            // Only an event with a one-time cost writes a line under its own id.
            let costs = self.event_spending.costs.contains(at);
            let event = self.event_spending.names.get(at).filter(|_| costs).cloned();
            // An expense that shares its id with a debt or an event's cost: the projection adds their lines up as one.
            // The id comes from the name it was added under, and stays when it is renamed.
            if let Some((item, _)) = expense.as_ref().filter(|_| debt.is_some() || event.is_some()) {
                return LineKind::Unsorted(trf(
                    "{item}: it was added under the same name as a debt or an event, so the projection adds their spending up as one and can't sort it by kind. It is not on this chart; Cash flow shows it. To chart it, remove it and add it again under another name.",
                    &[("item", item)],
                ));
            }
            if let Some((_, class)) = expense {
                return LineKind::Expense(class);
            }
            if let Some(debt) = debt {
                return LineKind::NotExpense(trf("{debt} (debt payments)", &[("debt", &debt)]));
            }
            if let Some(event) = event {
                return LineKind::NotExpense(trf("{event} (one-time costs)", &[("event", &event)]));
            }
            match at.strip_prefix(SURVIVOR) {
                Some(of) => at = of,
                None => return LineKind::NotExpense(name.to_owned()),
            }
        }
    }

    /// Why the plan's events could not be listed, if they could not: their spending is then left off the chart.
    pub fn events_error(&self) -> Option<&str> {
        self.events_error.as_deref()
    }

    /// The plan's spending in each tax year of `landed`, a Cash flow run, sorted by kind.
    pub fn spending_by_year(&self, landed: &Landed) -> SpendingByYear {
        let mut out = SpendingByYear { real: landed.output.real, ..SpendingByYear::default() };
        for year in &landed.years {
            let (mut essential, mut discretionary) = (0.0, 0.0);
            for line in &year.spending.by_stream {
                let named = |list: &mut Vec<String>, said: String| {
                    if line.amount != 0.0 && !list.contains(&said) {
                        list.push(said);
                    }
                };
                match self.line_kind(&line.id, &line.name) {
                    LineKind::Expense(SpendingClass::Essential) => essential += line.amount,
                    LineKind::Expense(SpendingClass::Discretionary) => discretionary += line.amount,
                    LineKind::NotExpense(said) => named(&mut out.left_out, said),
                    LineKind::Unsorted(said) => named(&mut out.unsorted, said),
                }
            }
            out.labels.push(year.tax_year.label.clone());
            out.essential.push(essential);
            out.discretionary.push(discretionary);
        }
        out
    }
}

/// The heading of the Expenses hub's chart, naming the plan and the money its amounts are in, as Cash flow's does
/// (§11.7 C6).
pub fn chart_heading(plan: &str, real: bool) -> String {
    trf("Spending by tax year in {plan}, {basis}", &[("plan", plan), ("basis", basis(real))])
}

/// The names of the chart's two series, essential then discretionary.
pub fn series_names() -> [&'static str; 2] {
    [tr("Essential"), tr("Discretionary")]
}
