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
use std::collections::BTreeMap;

/// What the Expenses hub's chart needs of a plan's events, as `list_events` lists them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventSpending {
    /// The class of the spending each event on in the plan adds, by the id the projection gives its line: `<event>.<n>`,
    /// `n` its effect's place in the event.
    pub classes: BTreeMap<String, SpendingClass>,
    /// Each event's name, by its id: the id a line of its one-time costs has.
    pub names: BTreeMap<String, String>,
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
            if let EffectData::Flow { direction: StreamDirection::Expense, class, .. } = effect {
                out.classes.entry(format!("{}.{at}", row.event.id)).or_insert(*class);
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
    /// Whether the amounts are in today's money, rather than in the money of each year.
    pub real: bool,
}

impl SpendingModel {
    /// The class of the spending line `id` of a tax year: its expense's, its expense's for a survivor's continuation,
    /// its effect's for an event's spending; `None` for a line that is no expense of either kind.
    pub fn class_of(&self, id: &str) -> Option<SpendingClass> {
        let mut id = id;
        while let Some(of) = id.strip_prefix(SURVIVOR) {
            id = of;
        }
        let own = self.expenses().into_iter().find(|s| s.id == id).map(|s| s.class);
        own.or_else(|| self.event_spending.classes.get(id).copied())
    }

    /// A line of a tax year's spending that is no expense, in words: a debt's payments, an event's one-time costs, by
    /// the name the household gives them; any other by the name the projection gives it.
    fn left_out_name(&self, id: &str, name: &str) -> String {
        let debts = self.reading().map(|r| r.household.liabilities.as_slice()).unwrap_or_default();
        if let Some(debt) = debts.iter().find(|d| d.id == id) {
            trf("{debt} (debt payments)", &[("debt", &debt.name)])
        } else if let Some(event) = self.event_spending.names.get(id) {
            trf("{event} (one-time costs)", &[("event", event)])
        } else {
            name.to_owned()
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
                match self.class_of(&line.id) {
                    Some(SpendingClass::Essential) => essential += line.amount,
                    Some(SpendingClass::Discretionary) => discretionary += line.amount,
                    None if line.amount != 0.0 => {
                        let name = self.left_out_name(&line.id, &line.name);
                        if !out.left_out.contains(&name) {
                            out.left_out.push(name);
                        }
                    }
                    None => {}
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
