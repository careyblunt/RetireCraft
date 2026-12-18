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
//!
//! Grouped "By expense" (#540), the same lines are charted a layer an item ([`SpendingByYear::by_expense`]): each
//! expense with its survivor's share, each event's spending, and, since nothing then sorts them by kind, each debt's
//! payments, each event's one-time costs and each line that can't be sorted, so its bars are the year's spending in all.
//! With more than [`MOST_LAYERS`] layers, the smallest are piled as one, "Other expenses" ([`grouped`]).

use super::cash_flow::Landed;
use super::data::{EffectData, EventRow, SpendingClass, StreamDirection};
use super::event_task::row_key;
use super::events::EventKey;
use super::home_debts_tasks::{told_apart, told_apart_all};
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
/// each `Flow` effect that spends, and each one's name, as the Events task names it: two of one name among all the
/// plan's events told apart by "(2)" and so on. An event the plan switches off adds nothing.
pub fn event_spending(rows: &[EventRow]) -> EventSpending {
    let mut out = EventSpending::default();
    let named: Vec<(String, String)> =
        rows.iter().map(|row| (row_key(&EventKey::of(row)), row.event.name.clone())).collect();
    let told = told_apart_all(&named);
    for (row, (_, name)) in rows.iter().zip(told).filter(|(row, _)| row.enabled) {
        out.names.entry(row.event.id.clone()).or_insert(name);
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
    /// What the "By expense" grouping says of each line that can't be sorted by kind, each once: it charts it as a
    /// layer of its own.
    pub unsorted_charted: Vec<String>,
    /// The "By expense" grouping (#540): a layer an item, in the order they are piled.
    pub by_expense: Vec<ExpenseLayer>,
    /// Whether the amounts are in today's money, rather than in the money of each year.
    pub real: bool,
}

/// What the layer a line of a tax year's spending goes to in the "By expense" grouping is (#540), in the order the
/// layers are piled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerKind {
    /// An expense of the plan, with its survivor's share.
    Expense,
    /// An event's spending.
    Event,
    /// A debt's payments.
    Debt,
    /// An event's one-time costs.
    Cost,
    /// A line no item of the household names.
    Other,
    /// An expense's id that a debt or an event's one-time costs have too: their lines added up as one.
    Unsorted,
}

/// One layer of the "By expense" grouping (#540): the lines of one item, a value a tax year.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpenseLayer {
    /// Its name, as the Expenses hub names the item, two of one name told apart by "(2)" and so on.
    pub name: String,
    /// What it is.
    pub kind: LayerKind,
    /// The ids of the lines it adds up, as the projection gives them.
    pub lines: Vec<String>,
    /// Its spending in each tax year.
    pub values: Vec<f64>,
}

/// A layer as it is built: its key, where it is piled (its kind, then its expense's place or the order it first came),
/// and the layer.
type Piling = ((LayerKind, String), (LayerKind, usize), ExpenseLayer);

/// Where a line of a tax year's spending goes: its kind, and its layer in the "By expense" grouping.
struct Placed {
    kind: LineKind,
    layer: LayerKind,
    /// The layer's key among the layers: its kind and the item's id.
    key: (LayerKind, String),
    /// The layer's name, before two of one name are told apart.
    name: String,
    /// Where its item stands among the plan's expenses, for an expense: the layers are piled in that order.
    order: Option<usize>,
    /// What the "By expense" grouping says of a line that can't be sorted, which it charts as its own layer.
    charted: Option<String>,
}

impl SpendingModel {
    /// What the spending line `id` of a tax year, named `name` by the projection, is. The id is matched as it is first:
    /// only one that matches no item is taken as a survivor's continuation (`survivor-<id>`) of the item it names, so an
    /// expense whose own id starts so is charted as itself.
    pub fn line_kind(&self, id: &str, name: &str) -> LineKind {
        self.place(id, name).kind
    }

    /// Where the spending line `id`, named `name` by the projection, goes: [`Self::line_kind`], with its layer in the
    /// "By expense" grouping.
    fn place(&self, id: &str, name: &str) -> Placed {
        let expenses = self.expenses();
        let named: Vec<(&str, &str)> = expenses.iter().map(|s| (s.id.as_str(), s.name.as_str())).collect();
        let debts = self.reading().map(|r| r.household.liabilities.as_slice()).unwrap_or_default();
        let debts_named: Vec<(&str, &str)> = debts.iter().map(|d| (d.id.as_str(), d.name.as_str())).collect();
        let placed = |kind: LineKind, layer: LayerKind, at: &str, name: String| Placed {
            kind,
            layer,
            key: (layer, at.to_owned()),
            name,
            order: None,
            charted: None,
        };
        let mut at = id;
        loop {
            let own = expenses.iter().position(|s| s.id == at);
            let expense = own.and_then(|i| expenses.get(i)).map(|s| (s.name.clone(), s.class));
            // An event's spending is `<event>.<n>`: its layer is the event's, by the event's name.
            let event_flow = self.event_spending.classes.get(at).map(|class| {
                let event = at.rsplit_once('.').map_or(at, |(event, _)| event);
                let event_name = self.event_spending.names.get(event).cloned().unwrap_or_else(|| name.to_owned());
                (event.to_owned(), event_name, *class)
            });
            let expense = expense.or_else(|| event_flow.as_ref().map(|(_, _, class)| (name.to_owned(), *class)));
            let debt = debts.iter().find(|d| d.id == at).map(|_| told_apart(&debts_named, at));
            let debt = debt.or_else(|| self.event_spending.loans.get(at).cloned());
            // Only an event with a one-time cost writes a line under its own id.
            let costs = self.event_spending.costs.contains(at);
            let event = self.event_spending.names.get(at).filter(|_| costs).cloned();
            // An expense that shares its id with a debt or an event's cost: the projection adds their lines up as one.
            // The id comes from the name it was added under, and stays when it is renamed.
            if let Some((item, _)) = expense.as_ref().filter(|_| debt.is_some() || event.is_some()) {
                let item_name = if own.is_some() { told_apart(&named, at) } else { item.clone() };
                let mut out = placed(
                    LineKind::Unsorted(trf(
                        "{item}: it was added under the same name as a debt or an event, so the projection adds their spending up as one and can't sort it by kind. It is not on this chart; Cash flow shows it. To chart it, remove it and add it again under another name.",
                        &[("item", item)],
                    )),
                    LayerKind::Unsorted,
                    at,
                    trf("{item} (not sorted by kind)", &[("item", &item_name)]),
                );
                out.charted = Some(trf(
                    "{item}: it was added under the same name as a debt or an event, so the projection adds their spending up as one and can't sort it by kind. Its layer, {layer}, holds both. To tell them apart, remove it and add it again under another name.",
                    &[("item", item), ("layer", &out.name)],
                ));
                return out;
            }
            if let Some((_, class)) = expense {
                if own.is_some() {
                    let mut out = placed(LineKind::Expense(class), LayerKind::Expense, at, told_apart(&named, at));
                    out.order = own;
                    return out;
                }
                if let Some((event, event_name, _)) = event_flow {
                    return placed(LineKind::Expense(class), LayerKind::Event, &event, event_name);
                }
            }
            if let Some(debt) = debt {
                let said = trf("{debt} (debt payments)", &[("debt", &debt)]);
                return placed(LineKind::NotExpense(said.clone()), LayerKind::Debt, at, said);
            }
            if let Some(event) = event {
                let said = trf("{event} (one-time costs)", &[("event", &event)]);
                return placed(LineKind::NotExpense(said.clone()), LayerKind::Cost, at, said);
            }
            match at.strip_prefix(SURVIVOR) {
                Some(of) => at = of,
                None => return placed(LineKind::NotExpense(name.to_owned()), LayerKind::Other, id, name.to_owned()),
            }
        }
    }

    /// Why the plan's events could not be listed, if they could not: their spending is then left off the chart.
    pub fn events_error(&self) -> Option<&str> {
        self.events_error.as_deref()
    }

    /// The plan's spending in each tax year of `landed`, a Cash flow run, sorted by kind, and a layer an item.
    pub fn spending_by_year(&self, landed: &Landed) -> SpendingByYear {
        let mut out = SpendingByYear { real: landed.output.real, ..SpendingByYear::default() };
        let years = landed.years.len();
        // Each layer by its key, with where it stands: its kind, then its expense's place or the order it first came.
        let mut layers: Vec<Piling> = Vec::new();
        for (y, year) in landed.years.iter().enumerate() {
            let (mut essential, mut discretionary) = (0.0, 0.0);
            for line in &year.spending.by_stream {
                let named = |list: &mut Vec<String>, said: String| {
                    if line.amount != 0.0 && !list.contains(&said) {
                        list.push(said);
                    }
                };
                let placed = self.place(&line.id, &line.name);
                match placed.kind {
                    LineKind::Expense(SpendingClass::Essential) => essential += line.amount,
                    LineKind::Expense(SpendingClass::Discretionary) => discretionary += line.amount,
                    LineKind::NotExpense(said) => named(&mut out.left_out, said),
                    LineKind::Unsorted(said) => named(&mut out.unsorted, said),
                }
                if let Some(said) = placed.charted {
                    named(&mut out.unsorted_charted, said);
                }
                let at = match layers.iter().position(|(key, _, _)| *key == placed.key) {
                    Some(at) => at,
                    None => {
                        let rank = (placed.layer, placed.order.unwrap_or(layers.len()));
                        let layer = ExpenseLayer {
                            name: placed.name,
                            kind: placed.layer,
                            lines: Vec::new(),
                            values: vec![0.0; years],
                        };
                        layers.push((placed.key, rank, layer));
                        layers.len() - 1
                    }
                };
                if let Some((_, _, layer)) = layers.get_mut(at) {
                    if !layer.lines.contains(&line.id) {
                        layer.lines.push(line.id.clone());
                    }
                    if let Some(value) = layer.values.get_mut(y) {
                        *value += line.amount;
                    }
                }
            }
            out.labels.push(year.tax_year.label.clone());
            out.essential.push(essential);
            out.discretionary.push(discretionary);
        }
        // A layer of nothing in every year is no layer.
        layers.retain(|(_, _, layer)| layer.values.iter().any(|v| *v != 0.0));
        layers.sort_by_key(|(_, rank, _)| *rank);
        let mut by_expense: Vec<ExpenseLayer> = layers.into_iter().map(|(_, _, layer)| layer).collect();
        // An event's spending, or a line no item names, that has the name of a layer of another kind is told apart by
        // its kind, so an expense keeps the name the hub gives it; "(2)" and so on only for two of one kind, as the
        // tasks tell them, and for a name still shared after that.
        let kinds: Vec<(String, LayerKind)> = by_expense.iter().map(|l| (l.name.clone(), l.kind)).collect();
        for layer in &mut by_expense {
            let shared = kinds.iter().any(|(name, kind)| *name == layer.name && *kind != layer.kind);
            let kind = match layer.kind {
                LayerKind::Event => Some(tr("event's spending")),
                LayerKind::Other => Some(tr("other spending")),
                _ => None,
            };
            if let Some(kind) = kind.filter(|_| shared) {
                layer.name = trf("{name} ({kind})", &[("name", &layer.name), ("kind", kind)]);
            }
        }
        let names: Vec<String> = by_expense.iter().map(|l| l.name.clone()).collect();
        for (layer, name) in by_expense.iter_mut().zip(told_apart_names(&names)) {
            layer.name = name;
        }
        out.by_expense = by_expense;
        out
    }
}

/// The most layers the "By expense" grouping draws (#540): as many as the chart has colours and fill patterns, so no
/// two layers share both. With more, the smallest are piled as one, "Other expenses".
pub const MOST_LAYERS: usize = 8;

/// The "By expense" grouping as the chart draws it: its series, and the names of the layers "Other expenses" holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grouped {
    /// Each series: its name and its spending in each tax year.
    pub series: Vec<(String, Vec<f64>)>,
    /// The layers piled as "Other expenses", by name, largest first; none when every layer is drawn.
    pub other: Vec<String>,
}

impl Grouped {
    /// Whether more than [`MOST_LAYERS`] are drawn: only when eight or more lines can't be sorted, each its own layer.
    pub fn over(&self) -> bool {
        self.series.len() > MOST_LAYERS
    }
}

/// `layers` as the chart draws them: each as it is while there are at most [`MOST_LAYERS`]; with more, the largest by
/// their total over the plan kept in their order, and the rest piled as one last layer, "Other expenses". A layer that
/// can't be sorted is always kept, as its warning names it, within the eight; with eight or more of those, every other
/// layer is piled and more than eight are drawn ([`Grouped::over`]).
pub fn grouped(layers: &[ExpenseLayer]) -> Grouped {
    let series = |layer: &ExpenseLayer| (layer.name.clone(), layer.values.clone());
    if layers.len() <= MOST_LAYERS {
        return Grouped { series: layers.iter().map(series).collect(), other: Vec::new() };
    }
    let total = |layer: &ExpenseLayer| layer.values.iter().sum::<f64>();
    let kept_always = layers.iter().filter(|l| l.kind == LayerKind::Unsorted).count();
    let room = (MOST_LAYERS - 1).saturating_sub(kept_always);
    let mut ranked: Vec<(usize, &ExpenseLayer)> =
        layers.iter().enumerate().filter(|(_, l)| l.kind != LayerKind::Unsorted).collect();
    // Largest first; of two the same, the one piled first.
    ranked.sort_by(|(a, x), (b, y)| total(y).total_cmp(&total(x)).then(a.cmp(b)));
    let rest: Vec<(usize, &ExpenseLayer)> = ranked.into_iter().skip(room).collect();
    if rest.is_empty() {
        return Grouped { series: layers.iter().map(series).collect(), other: Vec::new() };
    }
    let years = layers.iter().map(|l| l.values.len()).max().unwrap_or(0);
    let mut other = vec![0.0; years];
    for (_, layer) in &rest {
        for (sum, value) in other.iter_mut().zip(&layer.values) {
            *sum += value;
        }
    }
    let piled = |i: usize| rest.iter().any(|(at, _)| *at == i);
    let mut out: Vec<(String, Vec<f64>)> =
        layers.iter().enumerate().filter(|(i, _)| !piled(*i)).map(|(_, l)| series(l)).collect();
    out.push((tr("Other expenses").to_owned(), other));
    let names: Vec<String> = out.iter().map(|(name, _)| name.clone()).collect();
    for ((name, _), told) in out.iter_mut().zip(told_apart_names(&names)) {
        *name = told;
    }
    Grouped { series: out, other: rest.iter().map(|(_, l)| l.name.clone()).collect() }
}

/// `names`, two of one name told apart by their place among them: "(2)" and so on.
fn told_apart_names(names: &[String]) -> Vec<String> {
    let keyed: Vec<(String, String)> = names.iter().enumerate().map(|(at, n)| (at.to_string(), n.clone())).collect();
    told_apart_all(&keyed).into_iter().map(|(_, name)| name).collect()
}

/// The heading of the Expenses hub's chart, naming the plan and the money its amounts are in, as Cash flow's does
/// (§11.7 C6).
pub fn chart_heading(plan: &str, real: bool) -> String {
    trf("Spending by tax year in {plan}, {basis}", &[("plan", plan), ("basis", basis(real))])
}

/// How the Expenses hub's chart groups the plan's spending (#540): a way of viewing it, never kept in the household.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    /// Essential and discretionary, as at first.
    #[default]
    Kind,
    /// A layer an expense, debt and event.
    Expense,
}

/// The names of the chart's two series, essential then discretionary.
pub fn series_names() -> [&'static str; 2] {
    [tr("Essential"), tr("Discretionary")]
}
