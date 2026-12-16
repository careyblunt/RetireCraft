//! The Home and debts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`HomeDebtsModel`] and turns what
//! the user does into [`HomeDebtsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing
//! itself.
//!
//! The screen is becoming a hub (docs/ui-style-guide.md §2, #471): net worth, then its task tiles, then, until #481
//! removes them, the inline lists, forms and details. "Add or change a property" opens its task screen in the hub's
//! place ([`super::home_debts_tasks_view`], #477), and so do "Add or change a debt" ([`super::debt_task_view`], #478)
//! and "Record a value or balance" ([`super::value_task_view`], #479).

use super::common::{owners_text, people_names};
use super::data::{DebtItem, DebtKind, Growth, PropertyItem, PropertyUse, RateStep, Repayment};
use super::fields::{
    Buffers, ChartKind, Folded, Number, NumberInput, Questions, SeriesChart, choice, choice_alerted, field_key, form,
    month_field, number_field, pack_form_with, questions_fold, reading_notices, removal_question, required_text_field,
    series_chart, text_field_at,
};
use super::home_debts::{
    AmountDraft, DebtDraft, HomeDebtsIntent, HomeDebtsModel, Item, NewItem, PropertyDraft, RateDraft, RepaymentKind,
    Schedule,
};
use super::task::{FrameDrawn, TaskFrame};
use super::value_task::ValueIntent;
use super::value_task_view::{self as value, ValueDrawn, ValueView};
use crate::chart::{TableData, TableOptions, table};
use crate::flat::{self, flat};
use crate::format::{money, month_text, rate_trimmed};
use crate::i18n::{tr, trf};
use crate::outline::{self, SUBSECTION_LEVEL};
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
use serde_json::Value;
use std::collections::BTreeSet;

/// The Home and debts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct HomeDebtsScreen {
    /// The view model.
    pub model: HomeDebtsModel,
    pub(super) buffers: Buffers,
    /// The add form open now, whose add button the focus goes back to when it closes.
    adding: Option<Adding>,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
    pub(super) focus_back: Option<Back>,
    /// A debt switched to a fixed monthly payment, held until its amount is typed: the debt's id.
    to_payment: Option<String>,
    /// The growth fields switched to a fixed yearly rate, held until the rate is typed: their keys.
    pub(super) to_fixed: BTreeSet<String>,
    /// What the warnings' sentences name, read at the start of each pass.
    warning_context: crate::sentences::Context,
    /// The frame of the task screen, while a task is open: its heading's focus and its question before a discard.
    pub(super) frame: TaskFrame,
    /// The item chosen in the task's first question while something was typed for the one before, as the intent that
    /// chooses it: it waits for the discard question's answer.
    pub(super) switching: Option<HomeDebtsIntent>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    pub(super) focus_choice: bool,
    /// The "Record a value or balance" task's view, while it is open (#479).
    pub(super) value: ValueView,
}

/// Which add form is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Adding {
    Property,
    Debt,
}

/// The hub's tiles, each opening its task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tile {
    /// "Add or change a property".
    Property,
    /// "Add or change a debt".
    Debt,
    /// "Record a value or balance" (#479).
    Value,
}

/// The control the focus goes back to when a question or a form closes, or goes to when a form opens (C9).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Back {
    /// The remove button of the item shown, or the first add button when no item is left to show.
    Remove,
    /// The remove button of a rate step of the debt shown, or the button that adds a rate step once it is gone.
    Step(RateStep),
    /// The owners choice of the item shown: a share field it had the focus in is gone.
    Owners,
    /// The add button of a form.
    Add(Adding),
    /// The first field of the add form that has just opened.
    Form,
    /// The button of the tile whose task has just closed (docs/ui-style-guide.md §4).
    Tile(Tile),
    /// The task's Remove, or, when its item is gone, the tile.
    TaskRemove,
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<HomeDebtsIntent>,
    add_property: Option<Id>,
    add_debt: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
    /// The remove button of each rate step of the debt shown.
    step_removes: Vec<(RateStep, Id)>,
    /// The button that adds a rate step to the debt shown.
    add_step: Option<Id>,
    /// The owners choice of the item shown, or of the task's property.
    pub(super) owners: Option<Id>,
    /// A share typed made one person the owner, so the share field goes: the focus goes to the owners choice.
    pub(super) owners_focus: bool,
    /// The button of the "Add or change a property" tile.
    pub(super) tile: Option<Id>,
    /// The button of the "Add or change a debt" tile.
    pub(super) debt_tile: Option<Id>,
    /// The task's Remove, for a property or a debt chosen.
    pub(super) task_remove: Option<Id>,
    /// What the task screen's frame drew and was asked, while a task is open.
    pub(super) frame: Option<FrameDrawn>,
    /// The button of the "Record a value or balance" tile.
    pub(super) value_tile: Option<Id>,
    /// What the "Record a value or balance" task screen drew, while it is open.
    pub(super) value: ValueDrawn,
}

/// What the owners field drew and came to: the new owners when an edit commits, the id of its choice, and whether a
/// share typed made one person the owner, which takes the share field away.
#[derive(Default)]
pub(super) struct Owning {
    pub(super) owners: Option<Vec<(String, f64)>>,
    pub(super) choice: Option<Id>,
    pub(super) one_left: bool,
}

/// The outline level of a debt's rates form, inside the debt's form; its sub-heading sits below it.
const RATES_LEVEL: usize = 3;

/// The owner choices of a new item: each person, and every person in equal shares.
fn owner_entries(model: &HomeDebtsModel) -> Vec<Entry<Option<String>>> {
    let mut entries: Vec<Entry<Option<String>>> = model
        .reading()
        .map(|r| r.household.people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect())
        .unwrap_or_default();
    if entries.len() > 1 {
        entries.push(Entry::new(None, tr("Everyone, in equal shares")));
    }
    entries
}

/// The property a debt can be secured on, and none.
fn secured_entries(model: &HomeDebtsModel) -> Vec<Entry<Option<String>>> {
    let mut entries = vec![Entry::new(None, tr("Not secured on a property"))];
    entries.extend(model.properties().iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())));
    entries
}

fn kind_entries() -> Vec<Entry<DebtKind>> {
    [DebtKind::Mortgage, DebtKind::Loan, DebtKind::Other]
        .into_iter()
        .map(|k| Entry::new(k, HomeDebtsModel::debt_kind_name(k)))
        .collect()
}

pub(super) fn usage_entries() -> Vec<Entry<PropertyUse>> {
    [PropertyUse::MainHome, PropertyUse::Other]
        .into_iter()
        .map(|u| Entry::new(u, HomeDebtsModel::usage_name(u)))
        .collect()
}

fn repayment_entries() -> Vec<Entry<RepaymentKind>> {
    vec![
        Entry::new(RepaymentKind::Term, tr("Repaid by a month")),
        Entry::new(RepaymentKind::Payment, tr("A fixed monthly payment")),
        Entry::new(RepaymentKind::InterestOnly, tr("Interest only")),
    ]
}

/// The kind of a repayment.
fn repayment_kind(repayment: &Repayment) -> RepaymentKind {
    match repayment {
        Repayment::Payment { .. } => RepaymentKind::Payment,
        Repayment::Term { .. } => RepaymentKind::Term,
        Repayment::InterestOnly { .. } => RepaymentKind::InterestOnly,
    }
}

/// The key prefix of the new item forms' fields.
pub(super) const NEW: &str = "+";

/// The form that records an amount on the item shown: its heading, which names it, the key prefix of its fields, the
/// amount's label and the button's.
struct Record<'a> {
    heading: &'a str,
    prefix: &'a str,
    amount: &'a str,
    button: &'a str,
}

/// How a property's value grows, in words.
fn growth_text(growth: &Growth) -> String {
    let percent = |rate: f64| rate_trimmed(rate, 2);
    match growth {
        Growth::Inflation { floor: None, cap: None } => tr("Its value grows with inflation.").to_owned(),
        Growth::Inflation { floor, cap } => {
            let bound = |rate: &Option<f64>| rate.map_or_else(|| tr("none").to_owned(), percent);
            trf(
                "Its value grows with inflation, at least {floor} and at most {cap} a year.",
                &[("floor", &bound(floor)), ("cap", &bound(cap))],
            )
        }
        Growth::Fixed(rate) => trf("Its value grows by {rate} a year.", &[("rate", &percent(*rate))]),
        Growth::None => tr("Its value stays the same in the money of each year.").to_owned(),
    }
}

/// How a property's value grows, as a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rise {
    Inflation,
    Fixed,
    Flat,
}

impl Rise {
    fn of(growth: &Growth) -> Rise {
        match growth {
            Growth::Inflation { .. } => Rise::Inflation,
            Growth::Fixed(_) => Rise::Fixed,
            Growth::None => Rise::Flat,
        }
    }
}

/// How a property's value grows, labelled "Value grows": with inflation; by a fixed yearly rate; or not at all. A
/// switch to a fixed rate is held in `held` until the rate is typed. The new growth when one is complete. The floor and
/// cap of growth with inflation are advanced, asked by [`bounds_fields`].
pub(super) fn growth_field(
    ui: &mut Ui,
    buffers: &mut Buffers,
    held: &mut BTreeSet<String>,
    key: &str,
    current: &Growth,
) -> Option<Growth> {
    let set = Rise::of(current);
    let shown = if held.contains(key) { Rise::Fixed } else { set };
    let entries = vec![
        Entry::new(Rise::Inflation, tr("With inflation")),
        Entry::new(Rise::Fixed, tr("By a fixed yearly rate")),
        Entry::new(Rise::Flat, tr("Not at all, in the money of each year")),
    ];
    let mut out = None;
    if let Some(picked) = choice(ui, tr("Value grows"), shown, &entries)
        && picked != shown
    {
        held.remove(key);
        match picked {
            Rise::Inflation => out = Some(Growth::Inflation { floor: None, cap: None }),
            Rise::Flat => out = Some(Growth::None),
            Rise::Fixed if set != Rise::Fixed => {
                held.insert(key.to_owned());
            }
            Rise::Fixed => {}
        }
    }
    if held.contains(key) {
        Text::new(tr("Type the yearly rate: how the value grows changes once it is typed."))
            .shade(Shade::Muted)
            .show(ui);
    }
    match current {
        _ if held.contains(key) || matches!(current, Growth::Fixed(_)) => {
            let now = match current {
                Growth::Fixed(rate) if !held.contains(key) => Some(*rate),
                _ => None,
            };
            let rate_key = field_key(key, 1);
            let input = NumberInput::new(tr("Yearly growth"), &rate_key, now, Number::Percent)
                .range(Some(-1.0), Some(1.0))
                .required();
            if let Some(Some(rate)) = number_field(ui, buffers, input) {
                held.remove(key);
                out = Some(Growth::Fixed(rate));
            }
        }
        _ => {}
    }
    out
}

/// The floor and cap of a property's growth with inflation (#429 row 58, #432), keyed under the growth's `key`, when
/// `current` grows with inflation and no switch is held: the new growth when one commits.
fn bounds_fields(
    ui: &mut Ui,
    buffers: &mut Buffers,
    held: &BTreeSet<String>,
    key: &str,
    current: &Growth,
) -> Option<Growth> {
    let Growth::Inflation { floor, cap } = current else { return None };
    if held.contains(key) {
        return None;
    }
    let (floor_key, cap_key) = (field_key(key, 2), field_key(key, 3));
    let mut out = None;
    let input = NumberInput::new(tr("Lowest yearly growth"), &floor_key, *floor, Number::Percent)
        .range(Some(-1.0), Some(1.0))
        .help(tr("Optional: the value grows by at least this, whatever inflation is."));
    if let Some(floor) = number_field(ui, buffers, input) {
        out = Some(Growth::Inflation { floor, cap: *cap });
    }
    let input = NumberInput::new(tr("Highest yearly growth"), &cap_key, *cap, Number::Percent)
        .range(Some(-1.0), Some(1.0))
        .help(tr("Optional: the value grows by at most this, whatever inflation is."));
    if let Some(cap) = number_field(ui, buffers, input) {
        out = Some(Growth::Inflation { floor: *floor, cap });
    }
    out
}

/// Whether a property's advanced answers hold a value: a floor or a cap on its growth, or a cost basis.
pub(super) fn property_valued(growth: &Growth, cost_basis: Option<f64>) -> bool {
    matches!(growth, Growth::Inflation { floor, cap } if floor.is_some() || cap.is_some()) || cost_basis.is_some()
}

/// The property's advanced questions (#429 rows 58 and 59, #432), folded with the pack's advanced property facts: the
/// floor and cap of its growth, under `growth_key`, and its cost basis, under `basis_key`. Each committed edit is made
/// to `next`.
pub(super) struct PropertyQuestions<'a> {
    pub(super) growth_key: &'a str,
    pub(super) basis_key: &'a str,
    pub(super) held: &'a BTreeSet<String>,
    pub(super) currency: &'a str,
}

impl PropertyQuestions<'_> {
    /// Draws them over `growth` and `basis`, the values in force; gives back what [`Questions::body`] does.
    pub(super) fn draw(
        &self,
        ui: &mut Ui,
        buffers: &mut Buffers,
        growth: &Growth,
        basis: Option<f64>,
        next: (&mut Growth, &mut Option<f64>),
    ) -> Option<bool> {
        let (next_growth, next_basis) = next;
        let mut edited = false;
        if let Some(bounded) = bounds_fields(ui, buffers, self.held, self.growth_key, growth) {
            *next_growth = bounded;
            edited = true;
        }
        if let Some(b) = cost_basis_field(ui, buffers, self.basis_key, basis, self.currency) {
            *next_basis = b;
            edited = true;
        }
        edited.then(|| property_valued(next_growth, *next_basis))
    }

    /// The keys of their fields.
    pub(super) fn alerts(&self) -> Vec<String> {
        vec![field_key(self.growth_key, 2), field_key(self.growth_key, 3), self.basis_key.to_owned()]
    }
}

/// What a property cost, labelled "Cost basis", which may be left empty: the new cost basis when an edit commits.
fn cost_basis_field(
    ui: &mut Ui,
    buffers: &mut Buffers,
    key: &str,
    current: Option<f64>,
    currency: &str,
) -> Option<Option<f64>> {
    let input = NumberInput::new(tr("Cost basis"), key, current, Number::Money(currency))
        .range(Some(0.0), None)
        .help(tr("Optional: what it cost, which the tax on selling a property that isn't the main home needs."));
    number_field(ui, buffers, input)
}

/// Who owns an item, labelled "Owners": one person in full, or with two people both, in shares, with the first
/// person's share as a field and the rest the other's; or, with no owners yet, "No one chosen" until one is picked, as
/// a new debt starts (#495). With one person, nothing to choose. `alert`, when given, is said beside the choice: a
/// problem a task's confirm found with the owners.
pub(super) fn owners_field(
    ui: &mut Ui,
    model: &HomeDebtsModel,
    buffers: &mut Buffers,
    key: &str,
    owners: &[(String, f64)],
    alert: Option<&String>,
) -> Owning {
    let people = model.reading().map(|r| r.household.people.clone()).unwrap_or_default();
    let [first, second, ..] = people.as_slice() else { return Owning::default() };
    let mut entries = vec![
        Entry::new(Some(first.id.clone()), first.name.clone()),
        Entry::new(Some(second.id.clone()), second.name.clone()),
        Entry::new(None, tr("Both, in shares")),
    ];
    // No owner yet: shown as such, an empty id no person has, until one is picked.
    if owners.is_empty() {
        entries.push(Entry::new(Some(String::new()), tr("No one chosen")));
    }
    let shown = match owners {
        [] => Some(String::new()),
        [(one, _)] => Some(one.clone()),
        _ => None,
    };
    let mut out = None;
    let mut one_left = false;
    let (picked, choice_id) = choice_alerted(ui, tr("Owners"), shown.clone(), &entries, alert);
    if let Some(picked) = picked
        && picked != shown
    {
        out = Some(match picked {
            Some(id) => vec![(id, 1.0)],
            None => model.shares(0.5),
        });
    }
    if shown.is_none() {
        let share = owners.iter().find(|(id, _)| *id == first.id).map_or(0.0, |(_, s)| *s);
        let label = trf("{person}'s share", &[("person", &first.name)]);
        let help = trf("{person} owns the rest.", &[("person", &second.name)]);
        let input = NumberInput::new(&label, key, Some(share), Number::Percent)
            .range(Some(0.0), Some(1.0))
            .help(&help)
            .required();
        if let Some(Some(share)) = number_field(ui, buffers, input) {
            let owners = model.shares(share);
            one_left = owners.len() == 1;
            out = Some(owners);
        }
    }
    Owning { owners: out, choice: choice_id, one_left }
}

impl HomeDebtsScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        let task_was = self.open_task();
        let value_was = value::open_prefix(&self.model);
        self.model.refresh(shell);
        // "Record a value or balance" closed the same way: its item removed, or its plan or household changed.
        if value::after(&mut self.value, &self.model, &mut self.buffers, value_was) {
            self.focus_back = Some(Back::Tile(Tile::Value));
        }
        // The plan or the household changed under an open task, which closed it: its tile takes the focus.
        if let Some((tile, was)) = task_was
            && self.open_task().is_none()
        {
            self.forget_task(&was);
            self.focus_back = Some(Back::Tile(tile));
        }
        self.buffers.sync(self.model.revision());
        self.warning_context = super::common::warning_context(shell, self.model.reading());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
            value::focused_choice(&mut self.value);
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        let value_drawn = std::mem::take(&mut drawn.value);
        value::settle(&mut self.value, &ctx, rtl, shell, &self.model, &mut drawn.intents, value_drawn);
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to an add button when the item it was on is gone. A form opened last pass: the focus goes to its first
        // field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it for the real run,
        // which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_property),
            Back::Add(Adding::Property) => drawn.add_property,
            Back::Add(Adding::Debt) => drawn.add_debt,
            Back::Form => drawn.first_field,
            Back::Owners => drawn.owners,
            Back::Step(step) => {
                drawn.step_removes.iter().find(|(s, _)| *s == step).map(|(_, id)| *id).or(drawn.add_step)
            }
            Back::Tile(Tile::Property) => drawn.tile,
            Back::Tile(Tile::Debt) => drawn.debt_tile,
            Back::Tile(Tile::Value) => drawn.value_tile,
            Back::TaskRemove => drawn.task_remove.or(drawn.tile),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let mut opens_form = false;
        for intent in &drawn.intents {
            match intent {
                HomeDebtsIntent::OpenAddProperty => {
                    self.adding = Some(Adding::Property);
                    self.to_fixed.remove(&field_key(NEW, 5));
                }
                HomeDebtsIntent::OpenAddDebt => self.adding = Some(Adding::Debt),
                HomeDebtsIntent::Select(_) => {
                    self.to_payment = None;
                    self.to_fixed.clear();
                }
                _ => {}
            }
            opens_form |= matches!(intent, HomeDebtsIntent::OpenAddProperty | HomeDebtsIntent::OpenAddDebt);
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, HomeDebtsIntent::CancelRemove | HomeDebtsIntent::ConfirmRemove));
        let closes_form = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::CloseAdd | HomeDebtsIntent::AddProperty | HomeDebtsIntent::AddDebt));
        // A rate step's question gives the focus back to the step's remove button, or once the step is gone to the
        // button that adds one.
        let step = self.model.step_removal().cloned();
        let owners_focus = drawn.owners_focus;
        let task_before = self.open_task();
        let value_before = value::open_prefix(&self.model);
        let opens_task = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::OpenPropertyTask | HomeDebtsIntent::OpenDebtTask));
        // A request for the value task while another task is kept with something typed puts the focus on the one kept.
        let opens_value = drawn.intents.iter().any(|i| matches!(i, HomeDebtsIntent::Value(ValueIntent::Open)));
        let confirms_task = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::ConfirmPropertyTask | HomeDebtsIntent::ConfirmDebtTask));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        self.after_task(task_before.clone(), opens_task || opens_value, confirms_task);
        // "Record a value or balance" kept over a request for the property or the debt task, with something typed: its
        // heading takes the focus.
        if opens_task
            && self.model.property_task().is_none()
            && self.model.debt_task().is_none()
            && value_before.is_some()
            && value::open_prefix(&self.model).is_some()
        {
            value::kept(&mut self.value);
        }
        // "Record a value or balance" closed: its tile takes the focus back, unless the property task, the debt task or
        // the new debt form took its place, whose own focus is set here or below.
        if value::after(&mut self.value, &self.model, &mut self.buffers, value_before)
            && self.model.property_task().is_none()
            && self.model.debt_task().is_none()
            && self.model.new_item().is_none()
        {
            self.focus_back = Some(Back::Tile(Tile::Value));
        }
        // A removal answered in the task goes back to its Remove. One that closed the task, the property gone, leaves
        // the focus to the tile, as `after_task` set it.
        if closes_dialog && task_before.is_some() {
            if self.open_task().is_some() {
                self.focus_back = Some(Back::TaskRemove);
            }
        } else if closes_dialog {
            self.focus_back = Some(step.map_or(Back::Remove, Back::Step));
        }
        if owners_focus {
            self.focus_back = Some(Back::Owners);
        }
        if opens_form && self.model.new_item().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form
            && self.model.new_item().is_none()
            && let Some(adding) = self.adding.take()
        {
            self.focus_back = Some(Back::Add(adding));
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        // The task screen, while it is open, takes the hub's place (docs/ui-style-guide.md §4).
        if let Some(task) = self.model.property_task().cloned() {
            self.property_task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.debt_task().cloned() {
            self.debt_task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.value_task().cloned() {
            let HomeDebtsScreen { model, buffers, value: view, .. } = self;
            out.value.frame = Some(value::page(ui, model, buffers, view, &task, &mut out.intents));
            return;
        }
        reading_notices(ui, reading);
        self.net_worth(ui);
        // The hub's tiles, then, until #481 removes them, the inline lists, forms and details (#477).
        self.tiles(ui, out);
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        self.property_list(ui, out);
        self.debt_list(ui, out);
        match self.model.new_item().cloned() {
            Some(NewItem::Property(draft)) => self.add_property(ui, &draft, out),
            Some(NewItem::Debt(draft)) => self.add_debt(ui, &draft, out),
            None => {}
        }
        if let Some(property) = self.model.selected_property().cloned() {
            self.property_detail(ui, &property, out);
        } else if let Some(debt) = self.model.selected_debt().cloned() {
            self.debt_detail(ui, &debt, out);
        }
        self.removal_question(ui, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title = match self.model.selected() {
                _ if self.model.step_removal().is_some() => tr("Remove the rate step"),
                _ if self.model.property_task().is_some() => tr("Remove the property"),
                _ if self.model.debt_task().is_some() => tr("Remove the debt"),
                Some(Item::Debt(_)) => tr("Remove the debt"),
                _ => tr("Remove the property"),
            };
            match removal_question(ui, &removal, title) {
                Some(true) => out.intents.push(HomeDebtsIntent::ConfirmRemove),
                Some(false) => out.intents.push(HomeDebtsIntent::CancelRemove),
                None => {}
            }
        }
    }

    fn net_worth(&self, ui: &mut Ui) {
        let currency = self.model.currency();
        let worth = self.model.net_worth();
        if !worth.recorded {
            // Nothing to add up: a net worth of zero would read as a result (#392, rule 15).
            Panel::new(tr("Net worth")).show(ui, |ui| {
                Text::new(tr(
                    "No net worth yet: nothing is recorded. Net worth is accounts plus property minus debts; add an account on the Accounts tab, or a property or a debt below.",
                ))
                .shade(Shade::Muted)
                .show(ui);
            });
            return;
        }
        let amount = |v: f64| money(currency, v, Style::NoMinor);
        let rows = vec![
            vec![tr("Accounts").to_owned(), amount(worth.accounts)],
            vec![tr("Property").to_owned(), amount(worth.property)],
            vec![tr("Less debts").to_owned(), amount(-worth.debts)],
            vec![tr("Net worth").to_owned(), amount(worth.net)],
        ];
        let headers = vec![tr("Part").to_owned(), tr("Amount, in the money of the month recorded").to_owned()];
        let label = tr("Net worth: accounts plus property minus debts").to_owned();
        let data = TableData { label, headers, rows };
        let note = trf(
            "Net worth is accounts plus property minus debts: {net}. Each is its latest recorded amount, in the money of the month it was recorded.",
            &[("net", &amount(worth.net))],
        );
        Panel::new(tr("Net worth")).show(ui, |ui| {
            table(ui, &data, &TableOptions::amounts());
            Text::new(note.clone()).shade(Shade::Muted).show(ui);
        });
    }

    fn property_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        outline::heading(ui, tr("Property"));
        let values = self.model.values();
        let labels = values.labels();
        let chart = SeriesChart {
            heading: tr("Recorded property values, in the money of each month"),
            labels: &labels,
            series: &values.series,
            kind: ChartKind::Lines,
            currency: &currency,
            shares: false,
            point: tr("Month shown"),
        };
        series_chart(ui, &field_key(NEW, 0), &chart, &mut self.buffers);
        let model = &self.model;
        if model.properties().is_empty() {
            Text::new(tr("No property yet.")).shade(Shade::Muted).show(ui);
        }
        for property in model.properties() {
            let value = match property.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(&currency, o.value, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no value recorded").to_owned(),
            };
            let label = trf(
                "{name}: {usage}, {value}",
                &[("name", &property.name), ("usage", HomeDebtsModel::usage_name(property.usage)), ("value", &value)],
            );
            let item = Item::Property(property.id.clone());
            let on = model.selected() == Some(&item);
            if flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this property's values and settings."))
                    .show(ui)
            })
            .clicks
                > 0
            {
                out.intents.push(HomeDebtsIntent::Select(item));
            }
        }
        if model.new_item().is_none() {
            let add = flat::icon_button(tr("Add a property"), flat::ADD).show(ui);
            out.add_property = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(HomeDebtsIntent::OpenAddProperty);
            }
        }
    }

    fn debt_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let currency = model.currency().to_owned();
        outline::heading(ui, tr("Debts"));
        if model.debts().is_empty() {
            Text::new(tr("No debts yet.")).shade(Shade::Muted).show(ui);
        }
        for debt in model.debts() {
            let balance = match debt.latest() {
                Some(o) => trf(
                    "{amount} owed at {month}",
                    &[("amount", &money(&currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let cleared = match model.schedule(&debt.id) {
                Some(Schedule::Ready(s)) => match s.cleared {
                    Some(month) => trf("cleared in {month}", &[("month", &month_text(month))]),
                    None => tr("not cleared within the plan").to_owned(),
                },
                Some(Schedule::Failed(_)) => tr("no schedule").to_owned(),
                None => tr("no scenario to work out a schedule in").to_owned(),
            };
            let label = trf(
                "{name}: {kind}, {balance}, {cleared}",
                &[
                    ("name", &debt.name),
                    ("kind", HomeDebtsModel::debt_kind_name(debt.kind)),
                    ("balance", &balance),
                    ("cleared", &cleared),
                ],
            );
            let item = Item::Debt(debt.id.clone());
            let on = model.selected() == Some(&item);
            if flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this debt's schedule, balances and settings."))
                    .show(ui)
            })
            .clicks
                > 0
            {
                out.intents.push(HomeDebtsIntent::Select(item));
            }
        }
        if model.new_item().is_none() {
            let add = flat::icon_button(tr("Add a debt"), flat::ADD).show(ui);
            out.add_debt = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(HomeDebtsIntent::OpenAddDebt);
            }
        }
    }

    fn add_property(&mut self, ui: &mut Ui, draft: &PropertyDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers, held) = (&self.model, &mut self.buffers, &mut self.to_fixed);
        let (intents, first) = form(ui, 3, tr("New property"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(NEW, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(usage) = choice(ui, tr("Used as"), draft.usage, &usage_entries()) {
                next.usage = usage;
            }
            if let Some(owner) = choice(ui, tr("Owner"), draft.owner.clone(), &owner_entries(model)) {
                next.owner = owner;
            }
            let value_key = field_key(NEW, 2);
            let input = NumberInput::new(tr("Value"), &value_key, draft.value, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("Optional: the value to record with the property."));
            if let Some(value) = number_field(ui, buffers, input) {
                next.value = value;
            }
            if let Some(month) =
                month_field(ui, tr("Month of the value"), buffers, &field_key(NEW, 3), Some(draft.as_of))
            {
                next.as_of = month;
            }
            if let Some(growth) = growth_field(ui, buffers, held, &field_key(NEW, 5), &draft.growth) {
                next.growth = growth;
            }
            let (growth_key, basis_key) = (field_key(NEW, 5), field_key(NEW, 6));
            let asked = PropertyQuestions { growth_key: &growth_key, basis_key: &basis_key, held, currency: &currency };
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
            let folded = Folded { title: tr("Advanced: new property"), questions: Some(questions), scope: "" };
            let edits = pack_form_with(ui, &field_key(NEW, 4), fields, &pack, buffers, &currency, folded);
            for (name, value) in edits {
                if value.is_null() {
                    next.pack.remove(&name);
                } else {
                    next.pack.insert(name, value);
                }
            }
            if next != *draft {
                intents.push(HomeDebtsIntent::EditNewProperty(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the property"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::AddProperty);
                }
                if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn add_debt(&mut self, ui: &mut Ui, draft: &DebtDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers) = (&self.model, &mut self.buffers);
        let (intents, first) = form(ui, 3, tr("New debt"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(NEW, 11), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(kind) = choice(ui, tr("Kind"), draft.kind, &kind_entries()) {
                next.kind = kind;
            }
            if let Some(owner) = choice(ui, tr("Owner"), draft.owner.clone(), &owner_entries(model)) {
                next.owner = owner;
            }
            let balance_key = field_key(NEW, 12);
            let input = NumberInput::new(tr("Balance owed"), &balance_key, draft.balance, Number::Money(&currency))
                .range(Some(0.0), None);
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            if let Some(month) =
                month_field(ui, tr("Month of the balance"), buffers, &field_key(NEW, 13), Some(draft.as_of))
            {
                next.as_of = month;
            }
            let rate_key = field_key(NEW, 14);
            let input = NumberInput::new(tr("Yearly interest rate"), &rate_key, Some(draft.rate), Number::Percent)
                .range(Some(0.0), Some(1.0))
                .required();
            if let Some(Some(rate)) = number_field(ui, buffers, input) {
                next.rate = rate;
            }
            if let Some(repayment) = choice(ui, tr("Repayment"), draft.repayment, &repayment_entries()) {
                next.repayment = repayment;
            }
            match next.repayment {
                RepaymentKind::Payment => {
                    let monthly_key = field_key(NEW, 15);
                    let input =
                        NumberInput::new(tr("Monthly payment"), &monthly_key, draft.monthly, Number::Money(&currency))
                            .range(Some(0.0), None);
                    if let Some(monthly) = number_field(ui, buffers, input) {
                        next.monthly = monthly;
                    }
                }
                RepaymentKind::Term | RepaymentKind::InterestOnly => {
                    if let Some(month) =
                        month_field(ui, tr("Month it ends"), buffers, &field_key(NEW, 16), Some(draft.ends))
                    {
                        next.ends = month;
                    }
                }
            }
            if let Some(secured) = choice(ui, tr("Secured on"), draft.secured_on.clone(), &secured_entries(model)) {
                next.secured_on = secured;
            }
            if next != *draft {
                intents.push(HomeDebtsIntent::EditNewDebt(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the debt"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::AddDebt);
                }
                if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    /// The form to record an amount on the item shown, and its button.
    fn record_form(&mut self, ui: &mut Ui, record: &Record<'_>, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let draft = self.model.amount_draft();
        let buffers = &mut self.buffers;
        let intents = form(ui, 4, record.heading, |ui| {
            let mut intents = Vec::new();
            let mut next: AmountDraft = draft.clone();
            if let Some(month) =
                month_field(ui, tr("Month recorded"), buffers, &field_key(record.prefix, 21), Some(draft.as_of))
            {
                next.as_of = month;
            }
            let amount_key = field_key(record.prefix, 22);
            let input = NumberInput::new(record.amount, &amount_key, draft.amount, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("An amount recorded for a month that has one replaces it."));
            if let Some(amount) = number_field(ui, buffers, input) {
                next.amount = amount;
            }
            if next != draft {
                intents.push(HomeDebtsIntent::EditAmount(next));
            }
            if flat::icon_button(record.button.to_owned(), flat::CONFIRM).show(ui).clicks > 0 {
                intents.push(HomeDebtsIntent::Record);
            }
            intents
        });
        out.intents.extend(intents);
    }

    fn property_detail(&mut self, ui: &mut Ui, property: &PropertyItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        // Keyed apart from a debt's fields, so a property and a debt of the same id never share what is typed.
        let prefix = format!("#{}", property.id);
        let (model, buffers, held) = (&self.model, &mut self.buffers, &mut self.to_fixed);
        let changed = form(ui, 2, &property.name, |ui| {
            let mut next = property.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &property.name) {
                next.name = name;
            }
            if let Some(usage) = choice(ui, tr("Used as"), property.usage, &usage_entries()) {
                next.usage = usage;
            }
            let owning = owners_field(ui, model, buffers, &field_key(&prefix, 5), &property.owners, None);
            if let Some(owners) = owning.owners {
                next.owners = owners;
            }
            if let Some(growth) = growth_field(ui, buffers, held, &field_key(&prefix, 6), &property.growth) {
                next.growth = growth;
            }
            let (growth_key, basis_key) = (field_key(&prefix, 6), field_key(&prefix, 7));
            let asked = PropertyQuestions { growth_key: &growth_key, basis_key: &basis_key, held, currency: &currency };
            let (growth, basis) = (&property.growth, property.cost_basis);
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                asked.draw(ui, buffers, growth, basis, (&mut next.growth, &mut next.cost_basis))
            };
            let questions =
                Questions { valued: property_valued(growth, basis), alerts: asked.alerts(), body: &mut body };
            let fields = model.property_fields();
            let folded = Folded { title: tr("Advanced: about this property"), questions: Some(questions), scope: "" };
            let edits = pack_form_with(ui, &field_key(&prefix, 2), fields, &property.pack, buffers, &currency, folded);
            if !edits.is_empty() {
                let mut pack = next.pack.as_object().cloned().unwrap_or_default();
                for (name, value) in edits {
                    if value.is_null() {
                        pack.remove(&name);
                    } else {
                        pack.insert(name, value);
                    }
                }
                next.pack = Value::Object(pack);
            }
            ((next != *property).then_some(next), owning.choice, owning.one_left)
        });
        let (changed, owners, owners_focus) = changed;
        out.owners = owners;
        out.owners_focus |= owners_focus;
        if let Some(next) = changed {
            out.intents.push(HomeDebtsIntent::UpdateProperty(next));
        }
        Text::new(trf("Owned by {owners}.", &[("owners", &owners_text(&property.owners, &people))])).show(ui);
        Text::new(growth_text(&property.growth)).show(ui);
        let basis = match property.cost_basis {
            Some(basis) => trf("Cost basis: {amount}.", &[("amount", &money(&currency, basis, Style::Full))]),
            None => tr("No cost basis is recorded.").to_owned(),
        };
        Text::new(basis).show(ui);

        let mut observations = property.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let rows: Vec<Vec<String>> =
            observations.iter().map(|o| vec![month_text(o.as_of), money(&currency, o.value, Style::Full)]).collect();
        let headers = vec![tr("Month").to_owned(), tr("Value").to_owned()];
        let label = trf("Recorded values of {property}", &[("property", &property.name)]);
        let data = TableData { label, headers, rows };
        Panel::sub_at(tr("Recorded values, in the money of each month"), SUBSECTION_LEVEL)
            .show(ui, |ui| table(ui, &data, &TableOptions::amounts()));
        let record = Record {
            heading: tr("Record a value"),
            prefix: &prefix,
            amount: tr("Value to record"),
            button: tr("Record the value"),
        };
        self.record_form(ui, &record, out);
        let remove = flat::icon_button(tr("Remove the property…"), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(HomeDebtsIntent::AskRemove(Item::Property(property.id.clone())));
        }
    }

    fn debt_detail(&mut self, ui: &mut Ui, debt: &DebtItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        // Keyed apart from a property's fields, so a property and a debt of the same id never share what is typed.
        let prefix = format!("&{}", debt.id);
        let (model, buffers) = (&self.model, &mut self.buffers);
        // A switch to a fixed monthly payment is held here until its amount is typed: no payment is made up.
        let pending = &mut self.to_payment;
        let held = pending.as_deref() == Some(debt.id.as_str());
        let changed = form(ui, 2, &debt.name, |ui| {
            let mut next = debt.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &debt.name) {
                next.name = name;
            }
            if let Some(kind) = choice(ui, tr("Kind"), debt.kind, &kind_entries()) {
                next.kind = kind;
            }
            let owning = owners_field(ui, model, buffers, &field_key(&prefix, 5), &debt.owners, None);
            if let Some(owners) = owning.owners {
                next.owners = owners;
            }
            let kind = if held { RepaymentKind::Payment } else { repayment_kind(&debt.repayment) };
            let as_of = debt.latest().map_or(Month { year: 2000, month: 1 }, |o| o.as_of);
            if let Some(picked) = choice(ui, tr("Repayment"), kind, &repayment_entries())
                && picked != kind
            {
                let ends = match &debt.repayment {
                    Repayment::Term { ends } | Repayment::InterestOnly { ends } => *ends,
                    Repayment::Payment { .. } => Month { year: as_of.year + 20, month: as_of.month },
                };
                *pending = None;
                match picked {
                    RepaymentKind::Payment => *pending = Some(debt.id.clone()),
                    RepaymentKind::Term => next.repayment = Repayment::Term { ends },
                    RepaymentKind::InterestOnly => next.repayment = Repayment::InterestOnly { ends },
                }
            }
            let payment = match &debt.repayment {
                Repayment::Payment { monthly } => Some(Some(*monthly)),
                _ if pending.as_deref() == Some(debt.id.as_str()) => Some(None),
                _ => None,
            };
            if let Some(monthly) = payment {
                let monthly_key = field_key(&prefix, 3);
                let input = NumberInput::new(tr("Monthly payment"), &monthly_key, monthly, Number::Money(&currency))
                    .range(Some(0.0), None)
                    .required();
                if monthly.is_none() {
                    Text::new(tr("Type the monthly payment: the repayment changes once it is typed."))
                        .shade(Shade::Muted)
                        .show(ui);
                }
                if let Some(Some(amount)) = number_field(ui, buffers, input) {
                    next.repayment = Repayment::Payment { monthly: amount };
                    *pending = None;
                }
            } else if let Repayment::Term { ends } | Repayment::InterestOnly { ends } = &debt.repayment
                && let Some(month) = month_field(ui, tr("Month it ends"), buffers, &field_key(&prefix, 4), Some(*ends))
                && let Repayment::Term { ends: slot } | Repayment::InterestOnly { ends: slot } = &mut next.repayment
            {
                *slot = month;
            }
            if let Some(secured) = choice(ui, tr("Secured on"), debt.secured_on.clone(), &secured_entries(model)) {
                next.secured_on = secured;
            }
            ((next != *debt).then_some(next), owning.choice, owning.one_left)
        });
        let (changed, owners, owners_focus) = changed;
        out.owners = owners;
        out.owners_focus |= owners_focus;
        if let Some(next) = changed {
            out.intents.push(HomeDebtsIntent::UpdateDebt(next));
        }
        Text::new(trf(
            "Owed by {owners}; {terms}.",
            &[("owners", &owners_text(&debt.owners, &people)), ("terms", &self.model.repayment_text(debt))],
        ))
        .show(ui);
        self.rate_steps(ui, debt, &prefix, out);

        self.schedule(ui, debt);

        let mut observations = debt.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let rows: Vec<Vec<String>> =
            observations.iter().map(|o| vec![month_text(o.as_of), money(&currency, o.balance, Style::Full)]).collect();
        let headers = vec![tr("Month").to_owned(), tr("Balance").to_owned()];
        let label = trf("Recorded balances of {debt}", &[("debt", &debt.name)]);
        let data = TableData { label, headers, rows };
        Panel::sub_at(tr("Recorded balances, in the money of each month"), SUBSECTION_LEVEL)
            .show(ui, |ui| table(ui, &data, &TableOptions::amounts()));
        let record = Record {
            heading: tr("Record a balance"),
            prefix: &prefix,
            amount: tr("Balance to record"),
            button: tr("Record the balance"),
        };
        self.record_form(ui, &record, out);
        let remove = flat::icon_button(tr("Remove the debt…"), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(HomeDebtsIntent::AskRemove(Item::Debt(debt.id.clone())));
        }
    }

    /// The debt's rate steps, in the order they apply: each step's rate, the month each after the first applies from,
    /// and a button to remove it; then a form that adds a step, or sets the rate of a debt with none.
    fn rate_steps(&mut self, ui: &mut Ui, debt: &DebtItem, prefix: &str, out: &mut Drawn) {
        let mut steps = debt.rate.clone();
        steps.sort_by_key(|s| s.from);
        let draft = self.model.rate_draft();
        let buffers = &mut self.buffers;
        let none = steps.is_empty();
        let heading = if none { tr("Set the interest rate") } else { tr("Interest rates") };
        let (intents, removes, add) = form(ui, RATES_LEVEL, heading, |ui| {
            let mut intents = Vec::new();
            let mut removes = Vec::new();
            if none {
                Text::new(tr("No interest rate is set, so no interest is charged.")).show(ui);
            } else {
                Text::new(tr("The first rate applies from the start; each later rate from its month on."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            // The first rate is basic; the later steps and the form adding one are advanced (#429 row 62, #432):
            // folded away, open when the debt has a later step.
            if let Some(first) = steps.first() {
                rate_step(ui, buffers, prefix, 0, first, &mut intents, &mut removes);
            }
            let mut add = None;
            if none {
                add = add_rate(ui, buffers, prefix, &draft, none, &mut intents);
            } else {
                let later: Vec<String> = (1..steps.len())
                    .flat_map(|n| {
                        let key = field_key(&field_key(prefix, 40), u8::try_from(n).unwrap_or(u8::MAX));
                        [field_key(&key, 1), field_key(&key, 2)]
                    })
                    .chain([field_key(prefix, 41), field_key(prefix, 42)])
                    .collect();
                let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                    for (n, step) in steps.iter().enumerate().skip(1) {
                        rate_step(ui, buffers, prefix, n, step, &mut intents, &mut removes);
                    }
                    outline::subheading_at(ui, tr("Add a rate step"), RATES_LEVEL + 2);
                    add = add_rate(ui, buffers, prefix, &draft, none, &mut intents);
                    // An edit changes a step, never whether there is a later one.
                    None
                };
                let questions = Questions { valued: steps.len() > 1, alerts: later, body: &mut body };
                questions_fold(ui, &field_key(prefix, 43), tr("Advanced: later rates"), questions, buffers);
            }
            (intents, removes, add)
        });
        out.intents.extend(intents);
        out.step_removes = removes;
        out.add_step = add;
    }

    /// The debt's schedule in the current scenario: when it is cleared, and its payments, interest and balance by year.
    fn schedule(&mut self, ui: &mut Ui, debt: &DebtItem) {
        let currency = self.model.currency().to_owned();
        let amount = |v: f64| money(&currency, v, Style::NoMinor);
        outline::subheading(ui, tr("Schedule, in the money of each month"));
        let schedule = match self.model.schedule(&debt.id) {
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
        let years = self.model.schedule_years(&debt.id);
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
        for warning in &schedule.warnings {
            crate::sentences::notice(&super::common::warning_text(warning, &self.warning_context)).show(ui);
        }
        let labels: Vec<String> = years.iter().map(|y| y.year.to_string()).collect();
        let series =
            vec![(tr("Balance owed at the end of the year").to_owned(), years.iter().map(|y| y.balance).collect())];
        let chart = SeriesChart {
            heading: &trf("{debt}: balance owed by year", &[("debt", &debt.name)]),
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency: &currency,
            shares: false,
            point: tr("Year shown"),
        };
        series_chart(ui, &field_key(&debt.id, 30), &chart, &mut self.buffers);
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
        let label = trf("Schedule of {debt} by year", &[("debt", &debt.name)]);
        let data = TableData { label, headers, rows };
        // The schedule's own heading is above the lines that sum it up, so the table's panel has no title of its own.
        Panel::untitled().show(ui, |ui| table(ui, &data, &TableOptions::amounts()));
    }
}

/// The fields of the rate step at `n` in the order the steps apply: its rate, the month it applies from for each after
/// the first, and a button to remove it.
fn rate_step(
    ui: &mut Ui,
    buffers: &mut Buffers,
    prefix: &str,
    n: usize,
    step: &RateStep,
    intents: &mut Vec<HomeDebtsIntent>,
    removes: &mut Vec<(RateStep, Id)>,
) {
    // Each step's fields are kept under its place in the order the steps apply.
    let key = field_key(&field_key(prefix, 40), u8::try_from(n).unwrap_or(u8::MAX));
    let when = if n == 0 {
        tr("from the start").to_owned()
    } else {
        trf("from {month}", &[("month", &month_text(step.from))])
    };
    let label = if n == 0 {
        tr("Yearly interest rate").to_owned()
    } else {
        trf("Yearly interest rate {when}", &[("when", &when)])
    };
    let rate_key = field_key(&key, 1);
    let input = NumberInput::new(&label, &rate_key, Some(step.annual_rate), Number::Percent)
        .range(Some(0.0), Some(1.0))
        .required();
    if let Some(Some(rate)) = number_field(ui, buffers, input) {
        intents.push(HomeDebtsIntent::ChangeRateStep(step.clone(), RateStep { annual_rate: rate, ..step.clone() }));
    }
    if n > 0 {
        let month_label = trf("Month the rate of {rate} starts", &[("rate", &rate_trimmed(step.annual_rate, 2))]);
        if let Some(month) = month_field(ui, &month_label, buffers, &field_key(&key, 2), Some(step.from)) {
            intents.push(HomeDebtsIntent::ChangeRateStep(step.clone(), RateStep { from: month, ..step.clone() }));
        }
    }
    let remove = flat::icon_button(
        trf("Remove the rate of {rate} {when}…", &[("rate", &rate_trimmed(step.annual_rate, 2)), ("when", &when)]),
        flat::REMOVE,
    )
    .description(tr("Says which rate applies in its place, and asks before anything is removed."))
    .show(ui);
    removes.push((step.clone(), remove.response.id));
    if remove.clicks > 0 {
        intents.push(HomeDebtsIntent::AskRemoveRateStep(step.clone()));
    }
}

/// The form that adds a rate step to a debt, or sets the rate of one with `none`: its fields and its button, whose id it
/// gives back.
fn add_rate(
    ui: &mut Ui,
    buffers: &mut Buffers,
    prefix: &str,
    draft: &RateDraft,
    none: bool,
    intents: &mut Vec<HomeDebtsIntent>,
) -> Option<Id> {
    let mut next: RateDraft = draft.clone();
    if !none
        && let Some(month) =
            month_field(ui, tr("Month the new rate starts"), buffers, &field_key(prefix, 41), Some(draft.from))
    {
        next.from = month;
    }
    let rate_key = field_key(prefix, 42);
    let label = if none { tr("Yearly interest rate") } else { tr("New yearly interest rate") };
    let input = NumberInput::new(label, &rate_key, draft.rate, Number::Percent).range(Some(0.0), Some(1.0));
    if let Some(rate) = number_field(ui, buffers, input) {
        next.rate = rate;
    }
    if next != *draft {
        intents.push(HomeDebtsIntent::EditRateDraft(next));
    }
    let button = if none { tr("Set the rate") } else { tr("Add the rate step") };
    let add = flat::icon_button(button, flat::CONFIRM).show(ui);
    if add.clicks > 0 {
        intents.push(HomeDebtsIntent::AddRateStep);
    }
    Some(add.response.id)
}
