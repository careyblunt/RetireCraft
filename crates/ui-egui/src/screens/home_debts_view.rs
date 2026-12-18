//! The Home and debts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`HomeDebtsModel`] and turns what
//! the user does into [`HomeDebtsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing
//! itself.
//!
//! The screen is a hub (docs/ui-style-guide.md §2, #471, #481): net worth, the chart of what is owed on each debt at each
//! year's end, then its task tiles, and nothing else. "Add or change a property" opens its task screen in the hub's
//! place ([`super::home_debts_tasks_view`], #477), and so do "Add or change a debt" ([`super::debt_task_view`], #478)
//! and "Record a value or balance" ([`super::value_task_view`], #479).

use super::data::{Growth, PropertyUse};
use super::fields::{
    Buffers, ChartKind, ChartNotes, ChartParts, Number, NumberInput, SeriesChart, about_count, choice, choice_alerted,
    field_key, number_field, reading_notices, removal_question, series_chart_headed,
};
use super::home_debts::{HomeDebtsIntent, HomeDebtsModel, OwedByYear, Schedule};
use super::task::{FrameDrawn, TaskFrame};
use super::value_task::ValueIntent;
use super::value_task_view::{self as value, ValueDrawn, ValueView};
use crate::chart::{TableData, TableOptions, table};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf, trn};
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Pad, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
use retirecraft_ops::facts::REMOVE_LIABILITY;
use std::collections::BTreeSet;

/// The key of the hub's chart of what is owed on each debt, which its slider and fold are kept under.
const OWED: &str = "retirecraft.homedebts.owed";

/// The Home and debts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct HomeDebtsScreen {
    /// The view model.
    pub model: HomeDebtsModel,
    pub(super) buffers: Buffers,
    /// Where the focus goes back to once the next pass has drawn: a question or a task closed.
    pub(super) focus_back: Option<Back>,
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

/// The control the focus goes back to when a question or a task closes, or goes to when a control it was on is gone
/// (C9).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Back {
    /// The owners choice of the task's item: a share field it had the focus in is gone.
    Owners,
    /// The button of the tile whose task has just closed (docs/ui-style-guide.md §4).
    Tile(Tile),
    /// The task's Remove, or, when its item is gone, the tile.
    TaskRemove,
    /// The debt task's "Add a later rate": the later rate whose remove button had the focus is gone (#481).
    AddStep,
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<HomeDebtsIntent>,
    /// The owners choice of the task's item.
    pub(super) owners: Option<Id>,
    /// A share typed made one person the owner, so the share field goes: the focus goes to the owners choice.
    pub(super) owners_focus: bool,
    /// The button of the "Add or change a property" tile.
    pub(super) tile: Option<Id>,
    /// The button of the "Add or change a debt" tile.
    pub(super) debt_tile: Option<Id>,
    /// The task's Remove, for a property or a debt chosen.
    pub(super) task_remove: Option<Id>,
    /// The debt task's "Add a later rate", while its fold is open.
    pub(super) add_step: Option<Id>,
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

pub(super) fn usage_entries() -> Vec<Entry<PropertyUse>> {
    [PropertyUse::MainHome, PropertyUse::Other]
        .into_iter()
        .map(|u| Entry::new(u, HomeDebtsModel::usage_name(u)))
        .collect()
}

/// The key prefix of the new item forms' fields.
pub(super) const NEW: &str = "+";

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
        // A question or a task closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it. A measuring run leaves it for the real run, which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Owners => drawn.owners,
            Back::Tile(Tile::Property) => drawn.tile,
            Back::Tile(Tile::Debt) => drawn.debt_tile,
            Back::Tile(Tile::Value) => drawn.value_tile,
            Back::TaskRemove => drawn.task_remove.or(drawn.tile),
            Back::AddStep => drawn.add_step,
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, HomeDebtsIntent::CancelRemove | HomeDebtsIntent::ConfirmRemove));
        let owners_focus = drawn.owners_focus;
        let removes_step = drawn.intents.iter().any(|i| matches!(i, HomeDebtsIntent::RemoveDebtStep(_)));
        let task_before = self.open_task();
        let value_before = value::open_prefix(&self.model);
        let opens_task = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::OpenPropertyTask | HomeDebtsIntent::OpenDebtTask));
        // A request for the value task while another task is kept with something typed puts the focus on the one kept.
        // No control asks for it while another task is open, since a task's page covers the tiles: the guard stands
        // for a link that may reach the hub from another screen, which none does yet (#481).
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
        // heading takes the focus. No control reaches this yet: the value task's links to the other tasks show only
        // with no property and no debt, when it has nothing to type, and its page covers the tiles (#479, #481).
        if opens_task
            && self.model.property_task().is_none()
            && self.model.debt_task().is_none()
            && value_before.is_some()
            && value::open_prefix(&self.model).is_some()
        {
            value::kept(&mut self.value);
        }
        // "Record a value or balance" closed: its tile takes the focus back. When the property or the debt task took its
        // place through the task's links, that task's page covers the tiles, so no tile is drawn to take the focus and
        // its own heading keeps it: no guard is needed, and none could be told apart by a test (#495 review, #481).
        if value::after(&mut self.value, &self.model, &mut self.buffers, value_before) {
            self.focus_back = Some(Back::Tile(Tile::Value));
        }
        // A removal answered in the task goes back to its Remove. One that closed the task, its item gone, leaves the
        // focus to the tile, as `after_task` set it.
        if closes_dialog && task_before.is_some() && self.open_task().is_some() {
            self.focus_back = Some(Back::TaskRemove);
        }
        if owners_focus {
            self.focus_back = Some(Back::Owners);
        }
        // A later rate taken off the debt task's draft: its remove button is gone, so the focus goes to the button that
        // adds one, as the contributions task does (#481).
        if removes_step && self.model.debt_task().is_some() {
            self.focus_back = Some(Back::AddStep);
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
        // The hub (docs/ui-style-guide.md §2): its notices, the output (net worth, then what is owed on each debt by
        // year), then the tiles, and nothing else. What the last command was refused for, or warned of, is said with the
        // notices, once its task has closed.
        reading_notices(ui, reading);
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        self.net_worth(ui);
        self.owed_chart(ui);
        self.tiles(ui, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title = if removal.op == REMOVE_LIABILITY { tr("Remove the debt") } else { tr("Remove the property") };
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
        // The column says what each amount is, and the table's name how they add up: no line under the table repeats
        // them, so the tiles stay in view at the reference size (ui-style-guide §2, #481).
        let headers =
            vec![tr("Part").to_owned(), tr("Latest recorded amount, in the money of the month recorded").to_owned()];
        let label = tr("Net worth: accounts plus property minus debts").to_owned();
        let data = TableData { label, headers, rows };
        Panel::new(tr("Net worth")).show(ui, |ui| table(ui, &data, &TableOptions::amounts()));
    }

    /// The second part of the hub's output (docs/07 §11.2, #481): what is owed on each debt at the end of each year, from
    /// its schedule in the current plan by its own terms, piled in a bar a year. Over the picture, outside the fold, the
    /// headline: when every debt is cleared, or how many are not within the plan. "About this chart", closed at first,
    /// holds when each debt is cleared, the schedules' warnings, each debt left off for having no schedule, and that
    /// overpayments events make are not in the schedules; the warnings and the debts left off are counted outside it.
    fn owed_chart(&mut self, ui: &mut Ui) {
        let model = &self.model;
        let owed = model.owed_by_year();
        let labels: Vec<String> = owed.years.iter().map(i32::to_string).collect();
        let currency = model.currency().to_owned();
        let chart = SeriesChart {
            heading: tr("Owed on each debt at each year's end, in the money of each year"),
            labels: &labels,
            series: &owed.series,
            kind: ChartKind::Stacked,
            currency: &currency,
            shares: false,
            point: tr("Year shown"),
            parts: ChartParts::default(),
        };
        let mut warnings: Vec<String> = Vec::new();
        if owed.no_plan {
            warnings.push(tr("The household has no plan, so no debt's schedule can be worked out.").to_owned());
        }
        warnings.extend(owed.failed.iter().cloned());
        for debt in model.debts() {
            if let Some(Schedule::Ready(schedule)) = model.schedule(&debt.id) {
                let context = &self.warning_context;
                warnings.extend(schedule.warnings.iter().map(|w| super::common::warning_text(w, context).line()));
            }
        }
        // The headline and the count of what the fold warns of share one line, so the tiles stay in view at the
        // reference size while a warning is said (#481 review).
        let headline = headline(model, &owed);
        let count = about_count(&warnings, &[]);
        let says_empty = !model.debts().is_empty() && owed.series.is_empty();
        let notes = ChartNotes::Headlined { warnings: &warnings, undated: &[], says_empty };
        let head = |ui: &mut Ui| match (&headline, &count) {
            (Some(line), Some(count)) => {
                Notice::new(Tone::Warn, trf("{headline} {count}", &[("headline", line), ("count", count)])).show(ui);
            }
            (None, Some(count)) => {
                Notice::new(Tone::Warn, count.clone()).show(ui);
            }
            (Some(line), None) => {
                Text::new(line.clone()).show(ui);
            }
            (None, None) => {}
        };
        series_chart_headed(ui, OWED, &chart, &mut self.buffers, notes, head, |ui, _| {
            for line in owed.notes.iter().chain(&warnings) {
                Text::new(line.clone()).shade(Shade::Muted).show(ui);
            }
            if owed.own_terms {
                Text::new(tr(
                    "Each schedule follows its debt's own terms: overpayments that events make are not in it.",
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
        });
    }
}

/// The owed chart's headline, outside "About this chart": with no debt, that nothing is owed; with debts but none on
/// the chart, as with no plan or no schedule worked out, that none is charted; with every debt on the chart cleared
/// within the plan, when the last is; otherwise how many are not.
fn headline(model: &HomeDebtsModel, owed: &OwedByYear) -> Option<String> {
    if model.debts().is_empty() {
        return Some(tr("No debt is recorded, so nothing is owed.").to_owned());
    }
    if owed.series.is_empty() {
        return Some(tr("No debt's schedule could be worked out, so none is charted.").to_owned());
    }
    if owed.uncleared > 0 {
        let n = u64::try_from(owed.uncleared).unwrap_or(u64::MAX);
        return Some(trn(n, "{n} debt is not cleared within the plan.", "{n} debts are not cleared within the plan."));
    }
    let month = month_text(owed.all_cleared?);
    Some(if owed.failed.is_empty() {
        trf("Every debt is cleared by {month}.", &[("month", &month)])
    } else {
        trf("Every debt on the chart is cleared by {month}.", &[("month", &month)])
    })
}
