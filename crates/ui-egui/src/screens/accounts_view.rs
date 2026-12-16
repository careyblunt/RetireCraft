//! The Accounts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`AccountsModel`] and turns what the
//! user does into [`AccountsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The screen is becoming a hub (docs/ui-style-guide.md §2, #471): the chart, then its task tiles, then, until #480
//! removes them, the inline list, form and details of accounts. "Add or change an account" opens its task screen in the
//! hub's place ([`TaskFrame`], #474), where pension incomes are added, changed and removed too (#461).

use super::accounts::{
    AccountDraft, AccountField, AccountTask, AccountsIntent, AccountsModel, Adding, BalanceDraft, ContributionDraft,
    Grouping, Holding, HoldingKind, Place, PolicyPart, RuleKind,
};
use super::balance_task::BalanceIntent;
use super::balance_task_view::{self as balance, BalanceDrawn, BalanceView};
use super::common::people_names;
use super::contributions_task::ContributionsIntent;
use super::contributions_task_view::{self, ContributionsView};
use super::data::{
    AccountItem, AccountPolicyItem, Allocation, ContributionItem, ContributionRule, EmployerItem, OneTimeItem,
    PersonRow, Role,
};
use super::fields::{
    Buffers, ChartKind, ChartNotes, Ctx, Folded, Held, Number, NumberInput, Questions, SeriesChart, ask_remove_button,
    boundary_field, choice, choice_alerted, field_key, form, form_buttons, month_field, number_field, pack_form_with,
    questions_fold, reading_notices, removal_question, required_text_field, series_chart_with, text_field_at,
};
use super::needs::AddForm;
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, tile_grid, which_item};
use crate::chart::{TableData, TableOptions, table};
use crate::flat::{self, flat};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf};
use crate::outline::{self, SUBSECTION_LEVEL};
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Id, Ui};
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
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The Accounts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct AccountsScreen {
    /// The view model.
    pub model: AccountsModel,
    buffers: Buffers,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
    focus_back: Option<Back>,
    /// An account switched to a fixed yearly rate, held until its rate is typed: the account's id.
    to_fixed: Option<String>,
    /// The dates of contributions switched to a month or an age, held until it is typed, by field key.
    held: BTreeMap<String, Held>,
    /// The contributions switched to a share or an amount, held until it is typed, by field key.
    held_rule: BTreeMap<String, RuleKind>,
    /// The scenario the held choices were made in: another scenario has contributions of the same ids, so a choice
    /// held in one is dropped when the scenario changes, rather than shown and committed in the other.
    held_in: Option<String>,
    /// The new account form's serial the typed fields belong to ([`AccountsModel::new_serial`]).
    new_serial: u64,
    /// The frame of the task screen, while the task is open: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The item chosen in the task's first question while something was typed for the one before, as the intent that
    /// chooses it: it waits for the discard question's answer.
    switching: Option<AccountsIntent>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    focus_choice: bool,
    /// The "Record a balance" task's view, while it is open (#475).
    balance: BalanceView,
    /// The "Add or change contributions" task's view (#476).
    contributions: ContributionsView,
}

/// The icon of the "Add or change an account" tile: the rail's Assets and debts icon.
const ACCOUNT_ICON: IconId = IconId::new("folder");

/// The icon of the "Add or change contributions" tile.
const CONTRIBUTIONS_ICON: IconId = IconId::new("plus");

/// The key of the Accounts hub's tile grid.
const TILES: &str = "retirecraft.accounts.tiles";

/// The key prefix the task's fields keep what is typed under: the account's or the pension income's id, each with a
/// mark of its own, or the new item mark with the draft's serial for a new one, so the fields of two drafts never share
/// what is typed.
fn task_prefix(task: &AccountTask) -> String {
    match &task.which {
        Some(Holding::Account(id)) => format!("~{id}"),
        Some(Holding::PensionIncome(id)) => format!("{INCOME}{id}"),
        None => format!("{NEW}{}", task.serial()),
    }
}

/// The mark of a pension income's key prefix in the task.
const INCOME: &str = "^";

/// The kinds the task's kind choice offers, each named by the pack (P2): [`AccountsModel::task_kinds`], the account
/// kinds and then the pension-income kinds (#461).
fn kind_entries(model: &AccountsModel) -> Vec<Entry<HoldingKind>> {
    model.task_kinds().into_iter().map(|k| Entry::new(k.key, k.name)).collect()
}

/// The account kinds the inline new account form offers, each named by the pack (P2).
fn account_kind_entries(model: &AccountsModel) -> Vec<Entry<String>> {
    model.kinds().iter().map(|k| Entry::new(k.id.clone(), model.kind_name(&k.id))).collect()
}

/// The owner choices of an account: each person, and `current` when it is not among them, such as none yet chosen.
fn owner_entries(model: &AccountsModel, current: &str) -> Vec<Entry<String>> {
    let mut entries: Vec<Entry<String>> =
        model.people().iter().map(|p| Entry::new(p.id.clone(), p.name.clone())).collect();
    if !model.people().iter().any(|p| p.id == current) {
        let name = if current.is_empty() { tr("No one chosen").to_owned() } else { model.person_name(current) };
        entries.push(Entry::new(current.to_owned(), name));
    }
    entries
}

/// The control the focus goes back to when a question or a form closes, or goes to when the form opens (C9).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the item shown, or the add button when no item is left to show.
    Remove,
    /// The add button.
    Add,
    /// The first field of the add form that has just opened.
    Form,
    /// The remove button of a part of the contributions, or the add button of its kind when it is gone.
    Part(PolicyPart),
    /// The add button of a kind of contribution.
    AddPart(Adding),
    /// The first field of the contribution form that has just opened.
    PartForm,
    /// The button of the tile whose task has just closed (docs/ui-style-guide.md §4).
    Tile,
    /// The task's Remove, or, when its item is gone, the tile.
    TaskRemove,
    /// The "Record a balance" tile's button, its task closed (#475).
    BalanceTile,
    /// The button of the "Add or change contributions" tile, whose task has just closed.
    ContributionsTile,
}

/// The tiers an account's money can be invested at, as the form offers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    VeryAggressive,
    Aggressive,
    Moderate,
    Conservative,
    VeryConservative,
    Fixed,
}

impl Tier {
    fn of(allocation: Allocation) -> Tier {
        match allocation {
            Allocation::VeryAggressive => Tier::VeryAggressive,
            Allocation::Aggressive => Tier::Aggressive,
            Allocation::Moderate => Tier::Moderate,
            Allocation::Conservative => Tier::Conservative,
            Allocation::VeryConservative => Tier::VeryConservative,
            Allocation::FixedRate(_) => Tier::Fixed,
        }
    }

    fn allocation(self, rate: f64) -> Allocation {
        match self {
            Tier::VeryAggressive => Allocation::VeryAggressive,
            Tier::Aggressive => Allocation::Aggressive,
            Tier::Moderate => Allocation::Moderate,
            Tier::Conservative => Allocation::Conservative,
            Tier::VeryConservative => Allocation::VeryConservative,
            Tier::Fixed => Allocation::FixedRate(rate),
        }
    }

    fn entries() -> Vec<Entry<Tier>> {
        vec![
            Entry::new(Tier::VeryAggressive, tr("Very aggressive")),
            Entry::new(Tier::Aggressive, tr("Aggressive")),
            Entry::new(Tier::Moderate, tr("Moderate")),
            Entry::new(Tier::Conservative, tr("Conservative")),
            Entry::new(Tier::VeryConservative, tr("Very conservative")),
            Entry::new(Tier::Fixed, tr("A fixed yearly rate")),
        ]
    }
}

/// What the account's settings form committed.
#[derive(Default)]
struct Settings {
    name: Option<String>,
    owner: Option<String>,
    kind: Option<String>,
    allocation: Option<Allocation>,
    fee: Option<f64>,
    /// A new account's cost basis, when one was committed.
    cost_basis: Option<Option<f64>>,
    pack: Vec<(String, Value)>,
    /// The name field of a new account's draft, as drawn: the form's first field.
    name_field: Option<Id>,
}

/// What the settings form shows: an account's, or a new account's draft.
struct Shape<'a> {
    name: &'a str,
    owner: &'a str,
    kind: &'a str,
    allocation: Allocation,
    fee: f64,
    /// A new account's cost basis, asked when its kind is taxable; `None` for an account that exists, whose cost basis
    /// is recorded with each balance.
    cost_basis: Option<Option<f64>>,
    pack: &'a Value,
    /// An account that exists, rather than a new account's draft: its kind is shown, not changed.
    existing: bool,
    /// Each committed edit changes the account at once, as the inline details do: its name may not be emptied, and a
    /// switch to a fixed rate is held until its rate is typed. A task's draft changes nothing until it is confirmed.
    commits: bool,
    /// A problem with whose account it is, said beside the owner.
    owner_alert: Option<&'a String>,
    /// The kind is asked, or shown, by the caller ahead of these fields, as the account task does so that a kind can
    /// bring fields of its own (#461).
    kind_drawn: bool,
    /// A switch to a fixed rate is held until its rate is typed: no rate is made up. The inline details hold it since
    /// each edit is committed; the task holds it in its draft, and its confirm waits for the rate.
    holds_fixed: bool,
}

/// The kind of the account `shape` describes: shown as text once the account exists, since its facts and every
/// scenario's policy for it belong to its kind (rule 15: said, not offered and then refused); otherwise chosen among
/// the pack's account kinds. The kind picked, as the pack's id.
fn kind_field(ui: &mut Ui, model: &AccountsModel, shape: &Shape<'_>) -> Option<String> {
    if shape.existing {
        Text::new(trf("Kind: {kind}", &[("kind", &model.kind_name(shape.kind))])).show(ui);
        Text::new(tr("To change the kind, remove the account and add it again.")).shade(Shade::Muted).show(ui);
        return None;
    }
    choice(ui, tr("Kind"), shape.kind.to_owned(), &account_kind_entries(model))
}

/// The task's kind (#461): for a new item, chosen among the pack's account kinds and its pension-income kinds
/// ([`kind_entries`]), so choosing a pension-income kind makes the draft a pension income's; for an item chosen, shown
/// as text, since its facts and its decisions belong to its kind, and an account is never made a pension income. The
/// kind picked.
fn task_kind_field(ui: &mut Ui, model: &AccountsModel, task: &AccountTask) -> Option<HoldingKind> {
    let draft = &task.draft;
    let name = if task.of_income() { model.income_kind_name(&draft.kind) } else { model.kind_name(&draft.kind) };
    match &task.which {
        Some(Holding::Account(_)) => {
            Text::new(trf("Kind: {kind}", &[("kind", &name)])).show(ui);
            Text::new(tr("To change the kind, remove the account and add it again.")).shade(Shade::Muted).show(ui);
            None
        }
        Some(Holding::PensionIncome(_)) => {
            Text::new(trf("Kind: {kind}", &[("kind", &name)])).show(ui);
            None
        }
        None => {
            let current = if draft.income {
                HoldingKind::PensionIncome(draft.kind.clone())
            } else {
                HoldingKind::Account(draft.kind.clone())
            };
            choice(ui, tr("Kind"), current, &kind_entries(model))
        }
    }
}

/// The settings every account has, and its kind's own facts: the same form for a new account and for one shown. Each
/// field's committed edit comes back in [`Settings`].
fn settings_form(
    ui: &mut Ui,
    model: &AccountsModel,
    buffers: &mut Buffers,
    prefix: &str,
    shape: &Shape<'_>,
    to_fixed: &mut bool,
) -> Settings {
    let people = owner_entries(model, shape.owner);
    let currency = model.currency().to_owned();
    let (name, name_field) = if shape.commits {
        (required_text_field(ui, tr("Name"), buffers, &field_key(prefix, 1), shape.name), None)
    } else {
        text_field_at(ui, tr("Name"), buffers, &field_key(prefix, 1), shape.name)
    };
    let owner = choice_alerted(ui, tr("Owner"), shape.owner.to_owned(), &people, shape.owner_alert).0;
    let kind = if shape.kind_drawn { None } else { kind_field(ui, model, shape) };
    // A switch to a fixed rate is held until its rate is typed: no rate is made up. The inline new account's draft
    // takes the switch at once.
    let held = shape.holds_fixed && *to_fixed;
    let shown = if held { Tier::Fixed } else { Tier::of(shape.allocation) };
    let mut allocation = None;
    if let Some(tier) = choice(ui, tr("Invested as"), shown, &Tier::entries())
        && tier != shown
    {
        *to_fixed = shape.holds_fixed && tier == Tier::Fixed && !matches!(shape.allocation, Allocation::FixedRate(_));
        if !*to_fixed {
            allocation = Some(tier.allocation(0.0));
        }
    }
    let rate = match shape.allocation {
        Allocation::FixedRate(rate) if !(*to_fixed) => Some(Some(rate)),
        _ if shape.holds_fixed && *to_fixed => Some(None),
        _ => None,
    };
    if let Some(rate) = rate {
        let key = field_key(prefix, 2);
        let input = NumberInput::new(tr("Fixed yearly rate"), &key, rate, Number::Percent)
            .range(Some(-1.0), Some(1.0))
            .required();
        if rate.is_none() && shape.commits {
            Text::new(tr("Type the yearly rate: the account changes once it is typed.")).shade(Shade::Muted).show(ui);
        }
        if let Some(Some(rate)) = number_field(ui, buffers, input) {
            allocation = Some(Allocation::FixedRate(rate));
            *to_fixed = false;
        }
    }
    // The fee and a new taxable account's cost basis are advanced (#429 rows 45 and 46, #432): in the fold with the
    // kind's advanced facts. The fee starts at none, so a fee of the user's own opens it.
    let taxable = model.kind(kind.as_deref().unwrap_or(shape.kind)).is_some_and(|k| k.role == Role::Taxable);
    let basis = shape.cost_basis.filter(|_| taxable);
    let (fee_key, basis_key) = (field_key(prefix, 3), field_key(prefix, 7));
    let (mut fee, mut cost_basis) = (None, None);
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        let input = NumberInput::new(tr("Yearly fee"), &fee_key, Some(shape.fee), Number::Percent)
            .range(Some(0.0), Some(1.0))
            .help(tr("The yearly charge, as a share of the balance."))
            .required();
        fee = number_field(ui, buffers, input).flatten();
        if let Some(current) = basis {
            let input = NumberInput::new(tr("Cost basis"), &basis_key, current, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("What the investments cost, for the tax on gains."));
            cost_basis = number_field(ui, buffers, input);
        }
        (fee.is_some() || cost_basis.is_some())
            .then(|| fee.unwrap_or(shape.fee) != 0.0 || cost_basis.unwrap_or(basis.flatten()).is_some())
    };
    let questions = Questions {
        valued: shape.fee != 0.0 || basis.flatten().is_some(),
        alerts: vec![fee_key.clone(), basis_key.clone()],
        body: &mut body,
    };
    let fields = model.kind(shape.kind).map(|k| k.fields.clone()).unwrap_or_default();
    // A shown account's form is at outline level 2, and an "Advanced" fold's title has a fixed level of 4 (#356), so
    // the fold sits under a sub-heading at level 3, and no level is skipped.
    if shape.commits {
        outline::subheading(ui, tr("About this account"));
    }
    let title = if shape.existing { tr("Advanced: account settings") } else { tr("Advanced: new account") };
    let folded = Folded { title, questions: Some(questions), scope: "" };
    let pack = pack_form_with(ui, &field_key(prefix, 4), &fields, shape.pack, buffers, &currency, folded);
    Settings { name, owner, kind, allocation, fee, cost_basis, pack, name_field }
}

impl AccountsScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        let task_was = self.open_task();
        let balance_was = balance::open_prefix(&self.model);
        let contributions_was = ContributionsView::open_task(&self.model);
        self.model.refresh(shell);
        // "Record a balance" closed the same way: its account removed, or its plan or household changed.
        if balance::after(&mut self.balance, &self.model, &mut self.buffers, balance_was) {
            self.focus_back = Some(Back::BalanceTile);
        }
        // The contributions task closed under the plan, the household or a change elsewhere: its tile takes the focus.
        if self.contributions.after(&self.model, contributions_was, &[]) {
            self.focus_back = Some(Back::ContributionsTile);
        }
        // The plan or the household changed under an open task, which closed it: its tile takes the focus.
        if let Some(was) = task_was
            && self.open_task().is_none()
        {
            self.buffers.forget(&was);
            self.switching = None;
            self.focus_back = Some(Back::Tile);
        }
        self.buffers.sync(self.model.revision());
        // The form started afresh: what was typed into it belonged to the draft it replaced, and would be shown but
        // never sent.
        if self.new_serial != self.model.new_serial() {
            self.new_serial = self.model.new_serial();
            self.buffers.forget(NEW);
        }
        if self.held_in.as_deref() != shell.scenario() {
            self.held_in = shell.scenario().map(str::to_owned);
            self.held.clear();
            self.held_rule.clear();
        }
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, shell, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: the task opens on a new account, as its tile opens it (#392, #474).
        if pass::real(&ctx) && shell.take_form(AddForm::Account) {
            // A task open with something typed is kept, and says why; the model decides (#491 review).
            drawn.intents.push(AccountsIntent::OpenAccountTask);
        }
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
            balance::focused_choice(&mut self.balance);
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        let balance_drawn = std::mem::take(&mut drawn.balance);
        balance::settle(&mut self.balance, &ctx, rtl, shell, &self.model, &mut drawn.intents, balance_drawn);
        let contributions_page = drawn.contributions.take();
        if let Some(mut page) = contributions_page {
            let others = self.model.removal().is_some() || shell.panel();
            self.contributions.settle(&ctx, rtl, &self.model, &mut page, others);
            self.contributions.focus(&ctx, &page);
            drawn.intents.append(&mut page.intents);
        }
        let contributions_before = ContributionsView::open_task(&self.model);
        let contributions_asked: Vec<AccountsIntent> =
            drawn.intents.iter().filter(|i| matches!(i, AccountsIntent::Contributions(_))).cloned().collect();
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to the add button when the item it was on is gone. The form opened last pass: the focus goes to its
        // first field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it for the
        // real run, which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back);
        if let Some(id) = back.and_then(|back| drawn.target(&back)) {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let opens_form = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::OpenAdd));
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, AccountsIntent::CancelRemove | AccountsIntent::ConfirmRemove));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::CloseAdd | AccountsIntent::Add));
        let opens_part = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::OpenAddContribution(_)));
        let closes_part = drawn.intents.iter().find_map(|i| match i {
            AccountsIntent::CloseAddContribution | AccountsIntent::AddContribution => {
                self.model.new_contribution().map(ContributionDraft::adding)
            }
            _ => None,
        });
        // The part of the contributions the question asked about: the focus goes back to its remove button.
        let part = self.model.removing().cloned();
        let task_before = self.open_task();
        let balance_before = balance::open_prefix(&self.model);
        let opens_task = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::OpenAccountTask));
        let confirms_task = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::ConfirmTask));
        if drawn.intents.iter().any(|i| matches!(i, AccountsIntent::Select(_))) {
            self.to_fixed = None;
            self.held.clear();
            self.held_rule.clear();
        }
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        self.after_task(task_before.clone(), opens_task, confirms_task);
        // "Record a balance" kept over a link to the account task, with something typed: its heading takes the focus.
        if opens_task
            && self.model.task().is_none()
            && balance_before.is_some()
            && balance::open_prefix(&self.model).is_some()
        {
            balance::kept(&mut self.balance);
        }
        // "Record a balance" closed: its tile takes the focus back, unless the account task took its place.
        if balance::after(&mut self.balance, &self.model, &mut self.buffers, balance_before)
            && self.model.task().is_none()
        {
            self.focus_back = Some(Back::BalanceTile);
        }
        // The contributions task kept over a link to the account task, with something typed: its heading takes the
        // focus, as "Record a balance" does.
        if opens_task
            && self.model.task().is_none()
            && contributions_before.is_some()
            && ContributionsView::open_task(&self.model).is_some()
        {
            self.contributions.kept();
        }
        // The contributions task closed: its tile takes the focus back, unless it gave way to the account task.
        if self.contributions.after(&self.model, contributions_before, &contributions_asked)
            && self.model.task().is_none()
        {
            self.focus_back = Some(Back::ContributionsTile);
        }
        // A removal answered in the task goes back to its Remove. One that closed the task, the account gone, leaves
        // the focus to the tile, as `after_task` set it.
        if closes_dialog && task_before.is_some() {
            if self.open_task().is_some() {
                self.focus_back = Some(Back::TaskRemove);
            }
        } else if closes_dialog {
            self.focus_back = Some(part.map_or(Back::Remove, Back::Part));
        }
        if opens_part && self.model.new_contribution().is_some() {
            self.focus_back = Some(Back::PartForm);
        }
        if let Some(adding) = closes_part
            && self.model.new_contribution().is_none()
        {
            self.focus_back = Some(Back::AddPart(adding));
        }
        if opens_form && self.model.new_account().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form && self.model.new_account().is_none() {
            self.focus_back = Some(Back::Add);
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() || self.contributions.wants_focus() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, shell: &ShellModel, out: &mut Drawn) {
        let model = &self.model;
        if let Some(error) = model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = model.reading() else { return };
        // A task screen, while it is open, takes the hub's place (docs/ui-style-guide.md §4).
        if self.model.contributions_task().is_some() {
            out.contributions = Some(self.contributions.page(ui, &self.model, shell));
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.task().cloned() {
            self.task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.balance_task().cloned() {
            let AccountsScreen { model, buffers, balance: view, .. } = self;
            out.balance.frame = Some(balance::page(ui, model, buffers, view, &task, &mut out.intents));
            return;
        }
        reading_notices(ui, reading);
        self.chart(ui, out);
        // The hub's tiles, then, until #480 removes them, the inline list, form and details (#474).
        self.tiles(ui, shell, out);
        self.list(ui, out);
        if self.model.new_account().is_some() {
            self.add_form(ui, out);
        }
        if let Some(account) = self.model.selected().cloned() {
            self.detail(ui, shell, &account, out);
        }
        // Pension incomes are added, changed and removed in the account task (#461); the section says where, until the
        // final hub (#480) removes it.
        outline::heading(ui, tr("Pension incomes"));
        Text::new(tr("Pension incomes are added, changed and removed in “Add or change an account”."))
            .shade(Shade::Muted)
            .show(ui);
        self.removal_question(ui, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title = if self.model.removing().is_some() {
                tr("Remove from the contributions")
            } else if self.model.removing_income() {
                tr("Remove the pension income")
            } else {
                tr("Remove the account")
            };
            match removal_question(ui, &removal, title) {
                Some(true) => out.intents.push(AccountsIntent::ConfirmRemove),
                Some(false) => out.intents.push(AccountsIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The task open, by the key prefix its fields keep what is typed under.
    fn open_task(&self) -> Option<String> {
        self.model.task().map(task_prefix)
    }

    /// The hub's task tiles (docs/ui-style-guide.md §3): "Add or change an account", "Record a balance" and "Add or
    /// change contributions", each offered while it can be done.
    fn tiles(&self, ui: &mut Ui, shell: &ShellModel, out: &mut Drawn) {
        // Each tile with what its button opens; "Record a balance" is always offered (#475).
        let mut tiles = Vec::new();
        if self.model.offers_task() {
            let tile = TaskTile {
                icon: ACCOUNT_ICON,
                title: tr("Add or change an account").to_owned(),
                description: tr("Adds an account or a pension income, or changes or removes one.").to_owned(),
                status: self.model.tile_status(),
            };
            tiles.push((tile, Opens::Account));
        }
        tiles.push((balance::tile(&self.model), Opens::Balance));
        if self.model.offers_contributions() {
            let tile = TaskTile {
                icon: CONTRIBUTIONS_ICON,
                title: tr("Add or change contributions").to_owned(),
                description: tr("Adds, changes or removes the plan's contributions to an account.").to_owned(),
                status: self.model.contributions_status(shell),
            };
            tiles.push((tile, Opens::Contributions));
        }
        let drawn: Vec<TaskTile> = tiles.iter().map(|(tile, _)| tile.clone()).collect();
        let shown = tile_grid(ui, TILES, &drawn, None);
        for (at, (_, opens)) in tiles.iter().enumerate() {
            let button = shown.buttons.get(at).copied().flatten();
            match opens {
                Opens::Account => out.tile = button,
                Opens::Balance => out.balance_tile = button,
                Opens::Contributions => out.contributions_tile = button,
            }
            if shown.pressed == Some(at) {
                out.intents.push(match opens {
                    Opens::Account => AccountsIntent::OpenAccountTask,
                    Opens::Balance => AccountsIntent::Balance(BalanceIntent::Open),
                    Opens::Contributions => AccountsIntent::Contributions(ContributionsIntent::Open),
                });
            }
        }
    }

    /// The "Add or change an account" task screen (docs/ui-style-guide.md §4, #474): first which account, each by its
    /// name and then a new one, with Remove for one chosen; then its fields, whose it is among them; then the confirm
    /// button, named for what it does, and Cancel.
    fn task_page(&mut self, ui: &mut Ui, task: &AccountTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Accounts: add or change an account").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Accounts"))]),
            confirm: match (&task.which, task.of_income()) {
                (Some(_), _) => tr("Save the changes"),
                (None, true) => tr("Add the pension income"),
                (None, false) => tr("Add the account"),
            }
            .to_owned(),
        };
        let AccountsScreen { model, buffers, frame, focus_choice, .. } = self;
        let model: &AccountsModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let drawn = frame.show(ui, &words, |ui| {
            reading_notices_of(ui, model);
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            for warning in model.warnings() {
                crate::sentences::notice(warning).show(ui);
            }
            if let Some((AccountField::Whole | AccountField::Decisions, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            // Kept over a link with what was typed: why, at the top of the task, as "Record a balance" says it.
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            let label = tr("Which account or pension income");
            if let Some(which) = which_item(ui, label, &model.task_items(), true, &task.which, *focus_choice, None) {
                intents.push(AccountsIntent::ChooseHolding(which));
            }
            if let Some(id) = task.account() {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the account…"));
                remove = Some(button);
                if pressed {
                    intents.push(AccountsIntent::AskRemove(id.to_owned()));
                }
            }
            if let Some(id) = task.income() {
                let (button, pressed) = ask_remove_button(ui, tr("Remove the pension income…"));
                remove = Some(button);
                if pressed {
                    intents.push(AccountsIntent::AskRemoveIncome(id.to_owned()));
                }
            }
            if let Some(next) = task_fields(ui, model, buffers, task) {
                intents.push(AccountsIntent::EditTask(next));
            }
        });
        out.intents.extend(intents);
        out.task_remove = remove;
        out.frame = Some(drawn);
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        let Some(task) = self.model.task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            AccountsIntent::EditTask(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| task.changed());
        // Another item chosen while something is typed for this one asks first.
        let chosen = drawn.intents.iter().position(|i| matches!(i, AccountsIntent::ChooseHolding(_)));
        if typed && let Some(at) = chosen {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(AccountsIntent::ConfirmTask),
            Some(TaskEnd::Leave) => drawn.intents.push(AccountsIntent::CloseTask),
            Some(TaskEnd::Switch) => {
                if let Some(choose) = self.switching.take() {
                    drawn.intents.push(choose);
                }
            }
            // The choice is put back: it was never changed, and it takes the focus again.
            Some(TaskEnd::Stay) => {
                self.switching = None;
                self.focus_choice = true;
            }
            None => {}
        }
    }

    /// What opening, confirming or closing the task leaves for the view: an opened task's heading takes the focus and
    /// its fields show its draft; a closed one gives the focus back to its tile; a refused confirm says each problem
    /// beside its field.
    fn after_task(&mut self, before: Option<String>, opened: bool, confirmed: bool) {
        let now = self.open_task();
        if opened && now.is_some() {
            self.frame.open();
        }
        match (&before, &now) {
            // Closed: confirmed, removed or left. Its tile takes the focus back.
            (Some(was), None) => {
                self.buffers.forget(was);
                self.focus_back = Some(Back::Tile);
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some(was), Some(prefix))
                if opened && was == prefix && self.model.task().is_some_and(AccountTask::changed) => {}
            // Opened, another item chosen, or a new kind: the fields show the draft, not what was typed before.
            (was, Some(prefix)) if was.as_ref() != Some(prefix) || opened => {
                if let Some(was) = was {
                    self.buffers.forget(was);
                }
                self.buffers.forget(prefix);
            }
            _ => {}
        }
        if !confirmed {
            return;
        }
        if let Some(task) = self.model.task() {
            let key = match &task.problem {
                Some((AccountField::Name, why)) => Some((field_key(&task_prefix(task), 1), why.clone())),
                Some((AccountField::Rate, why)) => Some((field_key(&task_prefix(task), 2), why.clone())),
                _ => None,
            };
            if let Some((key, why)) = key {
                self.buffers.alert(&key, why);
            }
        }
    }

    fn chart(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let entries = vec![Entry::new(Grouping::Role, tr("By role")), Entry::new(Grouping::Owner, tr("By owner"))];
        if let Some(grouping) = choice(ui, tr("Group balances"), model.grouping(), &entries) {
            out.intents.push(AccountsIntent::Group(grouping));
        }
        let recorded = model.recorded();
        let labels = recorded.labels();
        let heading = match model.grouping() {
            Grouping::Role => tr("Recorded balances by role, in the money of each month"),
            Grouping::Owner => tr("Recorded balances by owner, in the money of each month"),
        };
        let currency = model.currency().to_owned();
        let chart = SeriesChart {
            heading,
            labels: &labels,
            series: &recorded.series,
            kind: ChartKind::Stacked,
            currency: &currency,
            shares: false,
            point: tr("Month shown"),
        };
        let total = money(&currency, self.model.total(), Style::NoMinor);
        // The total is what the chart adds up to: in its panel, once there is something to add up (#392, rule 15).
        let charted = !labels.is_empty() && !recorded.series.is_empty();
        series_chart_with(ui, "accounts", &chart, &mut self.buffers, ChartNotes::Shown, |ui, _| {
            if charted {
                Text::new(trf("All accounts: {amount}, each at its latest recorded balance.", &[("amount", &total)]))
                    .show(ui);
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        outline::heading(ui, tr("Accounts"));
        if model.place() == Place::Accounts {
            said_here(ui, model);
        }
        if model.accounts().is_empty() {
            Text::new(tr("No accounts yet.")).shade(Shade::Muted).show(ui);
        }
        let currency = model.currency().to_owned();
        let selected = model.selected().map(|a| a.id.clone());
        for account in model.accounts() {
            let balance = match account.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(&currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let label = trf(
                "{name}: {kind}, {owner}, {balance}",
                &[
                    ("name", &account.name),
                    ("kind", &model.kind_name(&account.kind)),
                    ("owner", &model.person_name(&account.owner)),
                    ("balance", &balance),
                ],
            );
            let on = selected.as_deref() == Some(account.id.as_str());
            if flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this account's balances, contributions and settings."))
                    .show(ui)
            })
            .clicks
                > 0
            {
                out.intents.push(AccountsIntent::Select(account.id.clone()));
            }
        }
        if model.new_account().is_none() {
            let add = flat::icon_button(tr("Add an account"), flat::ADD).show(ui);
            out.add_button = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(AccountsIntent::OpenAdd);
            }
        }
    }

    fn add_form(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some(draft) = self.model.new_account().cloned() else { return };
        let (model, buffers) = (&self.model, &mut self.buffers);
        let (intents, first) = form(ui, 3, tr("New account"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let pack = Value::Object(draft.pack.clone());
            let shape = Shape {
                name: &draft.name,
                owner: &draft.owner,
                kind: &draft.kind,
                allocation: draft.allocation,
                fee: draft.fee,
                cost_basis: Some(draft.cost_basis),
                pack: &pack,
                existing: false,
                commits: false,
                owner_alert: None,
                kind_drawn: false,
                holds_fixed: false,
            };
            let settings = settings_form(ui, model, buffers, NEW, &shape, &mut false);
            let first = settings.name_field;
            apply_to_draft(&mut next, settings);
            let currency = model.currency().to_owned();
            // The kind's policy fields, given to every scenario. A required choice starts unanswered: the add waits
            // for it, and says so beside it. A new kind starts the form afresh, and what was typed for the old one is
            // dropped (`new_serial`), so a field shows only what the draft holds.
            if let Some(fields) = model.new_policy_fields() {
                let policy = Value::Object(draft.policy.clone());
                let key = field_key(&format!("{NEW}/{}", draft.kind), 8);
                // Said beside each field through its buffer, as a refusal is: picking a value clears it.
                for (name, why) in model.policy_alerts() {
                    buffers.alert(&format!("{key}/{name}"), why);
                }
                let edits = form(ui, 4, tr("Decisions in every scenario"), |ui| {
                    Text::new(tr("Each scenario is given these for the account.")).shade(Shade::Muted).show(ui);
                    let folded = Folded::plain(tr("Advanced: decisions in every scenario"));
                    pack_form_with(ui, &key, fields, &policy, buffers, &currency, folded)
                });
                for (name, value) in edits {
                    if value.is_null() {
                        next.policy.remove(&name);
                    } else {
                        next.policy.insert(name, value);
                    }
                }
            }
            let key = field_key(NEW, 5);
            let input = NumberInput::new(tr("Balance"), &key, draft.balance, Number::Money(&currency))
                .help(tr("Optional: the balance to record with the account."));
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            let key = field_key(NEW, 6);
            if let Some(month) = month_field(ui, tr("Month of the balance"), buffers, &key, Some(draft.as_of)) {
                next.as_of = month;
            }
            if next != draft {
                intents.push(AccountsIntent::EditNew(next));
            }
            form_buttons(ui, tr("Add the account"), &mut intents, (AccountsIntent::Add, AccountsIntent::CloseAdd));
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn detail(&mut self, ui: &mut Ui, shell: &ShellModel, account: &AccountItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let prefix = format!("={}", account.id);
        let (model, buffers) = (&self.model, &mut self.buffers);
        // A switch to a fixed rate is held here until its rate is typed.
        let mut to_fixed = self.to_fixed.as_deref() == Some(account.id.as_str());
        let changed = form(ui, 2, &account.name, |ui| {
            let shape = Shape {
                name: &account.name,
                owner: &account.owner,
                kind: &account.kind,
                allocation: account.allocation,
                fee: account.fee,
                cost_basis: None,
                pack: &account.pack,
                existing: true,
                commits: true,
                owner_alert: None,
                kind_drawn: false,
                holds_fixed: true,
            };
            changed_account(account, settings_form(ui, model, buffers, &prefix, &shape, &mut to_fixed))
        });
        self.to_fixed = to_fixed.then(|| account.id.clone());
        if let Some(changed) = changed {
            out.intents.push(AccountsIntent::Update(changed));
        }

        let mut observations = account.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let taxable = account.role() == Role::Taxable;
        let mut headers = vec![tr("Month").to_owned(), tr("Balance").to_owned()];
        if taxable {
            headers.push(tr("Cost basis").to_owned());
        }
        let rows: Vec<Vec<String>> = observations
            .iter()
            .map(|o| {
                let mut row = vec![month_text(o.as_of), money(&currency, o.balance, Style::Full)];
                if taxable {
                    row.push(o.cost_basis.map_or_else(|| tr("none").to_owned(), |b| money(&currency, b, Style::Full)));
                }
                row
            })
            .collect();
        let data =
            TableData { label: trf("Recorded balances of {account}", &[("account", &account.name)]), headers, rows };
        Panel::sub_at(tr("Recorded balances, in the money of each month"), SUBSECTION_LEVEL)
            .show(ui, |ui| table(ui, &data, &TableOptions::amounts()));

        let draft = self.model.balance_draft();
        let buffers = &mut self.buffers;
        let intents = form(ui, 4, tr("Record a balance"), |ui| {
            let mut intents = Vec::new();
            let mut next: BalanceDraft = draft.clone();
            let key = field_key(&prefix, 8);
            let month_key = field_key(&key, 1);
            if let Some(month) = month_field(ui, tr("Month recorded"), buffers, &month_key, Some(draft.as_of)) {
                next.as_of = month;
            }
            let balance_key = field_key(&key, 2);
            let input =
                NumberInput::new(tr("Balance to record"), &balance_key, draft.balance, Number::Money(&currency))
                    .help(tr("A balance recorded for a month that has one replaces it."));
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            // The cost basis is advanced (#429 row 46, #432): folded away, open when it holds one.
            let basis_key = field_key(&key, 3);
            if taxable {
                let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                    let input = NumberInput::new(
                        tr("Cost basis to record"),
                        &basis_key,
                        draft.cost_basis,
                        Number::Money(&currency),
                    )
                    .range(Some(0.0), None);
                    let basis = number_field(ui, buffers, input)?;
                    next.cost_basis = basis;
                    Some(basis.is_some())
                };
                let questions =
                    Questions { valued: draft.cost_basis.is_some(), alerts: vec![basis_key.clone()], body: &mut body };
                questions_fold(ui, &field_key(&key, 4), tr("Advanced: cost basis"), questions, buffers);
            }
            if next != draft {
                intents.push(AccountsIntent::EditBalance(next));
            }
            if flat::icon_button(tr("Record the balance"), flat::CONFIRM).show(ui).clicks > 0 {
                intents.push(AccountsIntent::Record);
            }
            intents
        });
        out.intents.extend(intents);

        self.contributions(ui, shell, account, out);

        let remove = flat::icon_button(tr("Remove the account…"), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(AccountsIntent::AskRemove(account.id.clone()));
        }
    }
}

impl AccountsScreen {
    /// The contributions the current scenario makes to `account`: each in words, each with its own form to change or
    /// remove it, the employer's share and matching tiers, and the forms that add a contribution or a tier. Each change
    /// is one `set_policy` call through the model (C2, C5).
    fn contributions(&mut self, ui: &mut Ui, shell: &ShellModel, account: &AccountItem, out: &mut Drawn) {
        let Some((scenario, lines)) = self.model.contributions(shell, &account.id) else {
            Text::new(tr("The household has no scenario, so no contributions are planned."))
                .shade(Shade::Muted)
                .show(ui);
            return;
        };
        outline::heading(ui, trf("Contributions in {scenario}", &[("scenario", &scenario)]));
        Text::new(tr(
            "A change here applies to this scenario only. The rules' yearly limits apply when the plan is projected.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if self.model.place() == Place::Contributions {
            said_here(ui, &self.model);
        }
        if lines.is_empty() {
            Text::new(tr("This scenario makes no contributions to the account.")).shade(Shade::Muted).show(ui);
        }
        for line in lines {
            Text::new(trf("{name}: {what}", &[("name", &line.name), ("what", &line.what)])).show(ui);
        }
        let Some(policy) = self.model.policy(shell, &account.id).cloned() else {
            Text::new(tr("This scenario has no plan for the account, so its contributions can't be changed here."))
                .shade(Shade::Muted)
                .show(ui);
            return;
        };
        Text::new(tr("How a contribution rises each year is kept as it is: it can be changed from retirecraft-cli and over MCP with set_policy. A new contribution, or one whose amount is changed to another kind, grows with prices and has no yearly step-up."))
            .shade(Shade::Muted)
            .show(ui);
        let currency = self.model.currency().to_owned();
        let people: Vec<PersonRow> = self.model.reading().map(|r| r.household.people.clone()).unwrap_or_default();
        let names = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        let base = field_key(&format!("={}", account.id), 9);
        let adding = self.model.new_contribution().map(ContributionDraft::adding);
        let mut cx =
            Ctx { people: &people, names: &names, buffers: &mut self.buffers, held: &mut self.held, anchors: None };
        let held_rule = &mut self.held_rule;

        for (index, item) in policy.contributions.iter().enumerate() {
            let prefix = format!("{}/{}", field_key(&base, 1), item.id);
            let changed =
                form(ui, 3, &item.name, |ui| recurring_form(ui, &mut cx, held_rule, &prefix, item, &currency));
            if let Some(item) = changed {
                let mut next = policy.clone();
                if let Some(slot) = next.contributions.get_mut(index) {
                    *slot = item;
                }
                out.intents.push(AccountsIntent::SetContributions(next));
            }
            let part = PolicyPart::Recurring(item.id.clone());
            remove_part(ui, &trf("Remove {name}…", &[("name", &item.name)]), part, out);
        }
        add_part(ui, adding, Adding::Recurring, tr("Add a contribution"), out);

        outline::subheading(ui, tr("One-time contributions"));
        for (index, item) in policy.one_time.iter().enumerate() {
            let prefix = format!("{}/{}", field_key(&base, 2), item.id);
            let changed = form(ui, 4, &item.name, |ui| one_time_form(ui, &mut cx, &prefix, item, &currency));
            if let Some(next) = changed {
                let mut policy = policy.clone();
                if let Some(slot) = policy.one_time.get_mut(index) {
                    *slot = next;
                }
                out.intents.push(AccountsIntent::SetContributions(policy));
            }
            let part = PolicyPart::OneTime(item.id.clone());
            remove_part(ui, &trf("Remove {name}…", &[("name", &item.name)]), part, out);
        }
        if policy.one_time.is_empty() {
            Text::new(tr("No one-time contributions.")).shade(Shade::Muted).show(ui);
        }
        add_part(ui, adding, Adding::OneTime, tr("Add a one-time contribution"), out);

        let employer =
            form(ui, 3, tr("Employer contributions"), |ui| employer_form(ui, cx.buffers, &base, &policy, adding, out));
        if let Some(employer) = employer {
            let mut next = policy.clone();
            next.employer = employer;
            out.intents.push(AccountsIntent::SetContributions(next));
        }
        if policy.employer.is_some() {
            remove_part(ui, tr("Remove the employer's contributions…"), PolicyPart::Employer, out);
        }

        if let Some(draft) = self.model.new_contribution().cloned() {
            let mut cx =
                Ctx { people: &people, names: &names, buffers: &mut self.buffers, held: &mut self.held, anchors: None };
            let (intents, first) = new_contribution_form(ui, &mut cx, &draft, &currency);
            out.intents.extend(intents);
            out.part_field = first;
        }
    }
}

/// The problem and the warnings the model says at this place.
fn said_here(ui: &mut Ui, model: &AccountsModel) {
    if let Some(problem) = model.problem() {
        Notice::new(Tone::Warn, problem.to_owned()).show(ui);
    }
    for warning in model.warnings() {
        crate::sentences::notice(warning).show(ui);
    }
}

/// A button that asks to remove `part`, labelled `label`.
fn remove_part(ui: &mut Ui, label: &str, part: PolicyPart, out: &mut Drawn) {
    let shown = flat::icon_button(label.to_owned(), flat::REMOVE)
        .description(tr("Asks before anything is removed from this scenario's contributions."))
        .show(ui);
    out.part_removes.push((part.clone(), shown.response.id));
    if shown.clicks > 0 {
        out.intents.push(AccountsIntent::AskRemoveContribution(part));
    }
}

/// The button that opens the form adding `kind`, labelled `label`; not drawn while a contribution form is open.
fn add_part(ui: &mut Ui, open: Option<Adding>, kind: Adding, label: &str, out: &mut Drawn) {
    if open.is_some() {
        return;
    }
    let shown = flat::icon_button(label.to_owned(), flat::ADD).show(ui);
    out.part_adds.push((kind, shown.response.id));
    if shown.clicks > 0 {
        out.intents.push(AccountsIntent::OpenAddContribution(kind));
    }
}

/// How a recurring contribution's amount is worked out, as the choice offers it.
fn rule_entries() -> Vec<Entry<RuleKind>> {
    vec![
        Entry::new(RuleKind::Share, tr("A share of earnings")),
        Entry::new(RuleKind::Amount, tr("A yearly amount, in today's money")),
        Entry::new(RuleKind::Most, tr("The most the rules allow each year")),
    ]
}

/// The field of a rule's value: a share of earnings, or a yearly amount.
fn rule_value<'a>(kind: RuleKind, key: &'a str, current: Option<f64>, currency: &'a str) -> Option<NumberInput<'a>> {
    match kind {
        RuleKind::Share => {
            Some(NumberInput::new(tr("Share of earnings"), key, current, Number::Percent).range(Some(0.0), Some(1.0)))
        }
        RuleKind::Amount => Some(
            NumberInput::new(tr("Yearly amount, in today's money"), key, current, Number::Money(currency))
                .range(Some(0.0), None),
        ),
        RuleKind::Most => None,
    }
}

/// The form of a recurring contribution: its name, how its amount is worked out, and when it starts and ends. A switch
/// to a share or an amount is held until it is typed. The contribution as its committed edit makes it, if it changed.
fn recurring_form(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    held_rule: &mut BTreeMap<String, RuleKind>,
    prefix: &str,
    item: &ContributionItem,
    currency: &str,
) -> Option<ContributionItem> {
    let mut next = item.clone();
    if let Some(name) = required_text_field(ui, tr("Name"), cx.buffers, &field_key(prefix, 1), &item.name) {
        next.name = name;
    }
    let rule_key = field_key(prefix, 2);
    let set = RuleKind::of(&item.rule);
    let shown = held_rule.get(&rule_key).copied().unwrap_or(set);
    if let Some(picked) = choice(ui, tr("Amount"), shown, &rule_entries())
        && picked != shown
    {
        held_rule.remove(&rule_key);
        if picked == RuleKind::Most {
            next.rule = ContributionRule::PackMaximum;
        } else if picked != set {
            held_rule.insert(rule_key.clone(), picked);
        }
    }
    let kind = held_rule.get(&rule_key).copied().unwrap_or(set);
    let current = match (&item.rule, kind) {
        (ContributionRule::PercentOfEarnings { percent, .. }, RuleKind::Share) => Some(*percent),
        (ContributionRule::FlatAmount { amount, .. }, RuleKind::Amount) => Some(*amount),
        _ => None,
    };
    // The value field's key moves with the kind, so a share is never shown as an amount.
    let value_key = field_key(prefix, if kind == RuleKind::Share { 3 } else { 4 });
    if let Some(input) = rule_value(kind, &value_key, current, currency) {
        if current.is_none() {
            Text::new(tr("Type it: the contribution changes once it is typed.")).shade(Shade::Muted).show(ui);
        }
        if let Some(Some(value)) = number_field(ui, cx.buffers, input.required()) {
            held_rule.remove(&rule_key);
            next.rule = match (&item.rule, kind) {
                // A change of value keeps what else the rule holds: a share's yearly rise, an amount's growth.
                (ContributionRule::PercentOfEarnings { step_up, .. }, RuleKind::Share) => {
                    ContributionRule::PercentOfEarnings { percent: value, step_up: step_up.clone() }
                }
                (ContributionRule::FlatAmount { growth, .. }, RuleKind::Amount) => {
                    ContributionRule::FlatAmount { amount: value, growth: growth.clone() }
                }
                _ => kind.rule(Some(value)).unwrap_or_else(|| item.rule.clone()),
            };
        }
    }
    if let Some(start) = boundary_field(ui, cx, tr("Starts"), &field_key(prefix, 5), &item.start) {
        next.start = start;
    }
    if let Some(end) = boundary_field(ui, cx, tr("Ends"), &field_key(prefix, 6), &item.end) {
        next.end = end;
    }
    (next != *item).then_some(next)
}

/// The form of a one-time contribution: its name, amount and date. The contribution as its committed edit makes it,
/// if it changed.
fn one_time_form(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    item: &OneTimeItem,
    currency: &str,
) -> Option<OneTimeItem> {
    let mut next = item.clone();
    if let Some(name) = required_text_field(ui, tr("Name"), cx.buffers, &field_key(prefix, 1), &item.name) {
        next.name = name;
    }
    let key = field_key(prefix, 2);
    let input = NumberInput::new(tr("Amount, in today's money"), &key, Some(item.amount), Number::Money(currency))
        .range(Some(0.0), None)
        .required();
    if let Some(Some(amount)) = number_field(ui, cx.buffers, input) {
        next.amount = amount;
    }
    if let Some(date) = boundary_field(ui, cx, tr("Paid"), &field_key(prefix, 3), &item.date) {
        next.date = date;
    }
    (next != *item).then_some(next)
}

/// The employer's share and its matching tiers. With no employer, the share may be left empty; typed, it starts the
/// employer's contributions. The tiers, with their remove and add buttons, are advanced (#429 row 56, #432): folded
/// away, open when there is one. The employer as its committed edit makes it, if it changed.
fn employer_form(
    ui: &mut Ui,
    buffers: &mut Buffers,
    base: &str,
    policy: &AccountPolicyItem,
    adding: Option<Adding>,
    out: &mut Drawn,
) -> Option<Option<EmployerItem>> {
    let employer = policy.employer.clone();
    let key = field_key(base, 7);
    let mut input = NumberInput::new(
        tr("Employer's share of earnings"),
        &key,
        employer.as_ref().map(|e| e.fixed_percent),
        Number::Percent,
    )
    .range(Some(0.0), Some(1.0))
    .help(tr("Paid whatever the employee pays. Leave it empty for no employer contributions."));
    if employer.is_some() {
        input = input.required().help(tr("Paid whatever the employee pays."));
    }
    let mut next = employer.clone();
    if let Some(Some(share)) = number_field(ui, buffers, input) {
        next = Some(match employer.clone() {
            Some(mut employer) => {
                employer.fixed_percent = share;
                employer
            }
            None => EmployerItem { fixed_percent: share, tiers: Vec::new(), rest: Map::new() },
        });
    }
    let tiers = employer.as_ref().map(|e| e.tiers.as_slice()).unwrap_or_default();
    let tier_keys: Vec<String> = (0..tiers.len())
        .flat_map(|index| {
            let tier_key = format!("{}/{index}", field_key(base, 8));
            [field_key(&tier_key, 1), field_key(&tier_key, 2)]
        })
        .collect();
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        for (index, tier) in tiers.iter().enumerate() {
            let n = (index + 1).to_string();
            let tier_key = field_key(base, 8);
            let tier_key = format!("{tier_key}/{index}");
            let label = trf("Matching tier {n}: share of earnings the employee pays", &[("n", &n)]);
            let key = field_key(&tier_key, 1);
            let input = NumberInput::new(&label, &key, Some(tier.employee_percent), Number::Percent)
                .range(Some(0.0), Some(1.0))
                .required();
            if let Some(Some(value)) = number_field(ui, buffers, input)
                && let Some(slot) = next.as_mut().and_then(|e| e.tiers.get_mut(index))
            {
                slot.employee_percent = value;
            }
            let label = trf("Matching tier {n}: share of that the employer matches", &[("n", &n)]);
            let key = field_key(&tier_key, 2);
            let input = NumberInput::new(&label, &key, Some(tier.match_percent), Number::Percent)
                .range(Some(0.0), None)
                .required();
            if let Some(Some(value)) = number_field(ui, buffers, input)
                && let Some(slot) = next.as_mut().and_then(|e| e.tiers.get_mut(index))
            {
                slot.match_percent = value;
            }
            let name = trf("Remove matching tier {n}…", &[("n", &n)]);
            remove_part(ui, &name, PolicyPart::Tier(index), out);
        }
        add_part(ui, adding, Adding::Tier, tr("Add a matching tier"), out);
        // An edit changes a tier, never whether there is one.
        None
    };
    let questions = Questions { valued: !tiers.is_empty(), alerts: tier_keys, body: &mut body };
    questions_fold(ui, &field_key(base, 10), tr("Advanced: matching tiers"), questions, buffers);
    (next != employer).then_some(next)
}

/// The form of a new contribution or matching tier, with its add and cancel buttons: what the user asked in it, and
/// its first field.
fn new_contribution_form(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    draft: &ContributionDraft,
    currency: &str,
) -> (Vec<AccountsIntent>, Option<Id>) {
    let (title, add) = match draft {
        ContributionDraft::Recurring { .. } => (tr("New contribution"), tr("Add the contribution")),
        ContributionDraft::OneTime { .. } => (tr("New one-time contribution"), tr("Add the contribution")),
        ContributionDraft::Tier { .. } => (tr("New matching tier"), tr("Add the tier")),
    };
    form(ui, 3, title, |ui| {
        let mut intents = Vec::new();
        let mut next = draft.clone();
        let first;
        match &mut next {
            ContributionDraft::Recurring { name, rule, value, start, end } => {
                let (typed, id) = text_field_at(ui, tr("Name"), cx.buffers, &field_key(NEW_PART, 1), name);
                first = id;
                if let Some(typed) = typed {
                    *name = typed;
                }
                if let Some(picked) = choice(ui, tr("Amount"), *rule, &rule_entries())
                    && picked != *rule
                {
                    *rule = picked;
                    *value = None;
                }
                let key = field_key(NEW_PART, if *rule == RuleKind::Share { 3 } else { 4 });
                if let Some(input) = rule_value(*rule, &key, *value, currency)
                    && let Some(typed) = number_field(ui, cx.buffers, input)
                {
                    *value = typed;
                }
                if let Some(picked) = boundary_field(ui, cx, tr("Starts"), &field_key(NEW_PART, 5), start) {
                    *start = picked;
                }
                if let Some(picked) = boundary_field(ui, cx, tr("Ends"), &field_key(NEW_PART, 6), end) {
                    *end = picked;
                }
            }
            ContributionDraft::OneTime { name, amount, date } => {
                let (typed, id) = text_field_at(ui, tr("Name"), cx.buffers, &field_key(NEW_PART, 1), name);
                first = id;
                if let Some(typed) = typed {
                    *name = typed;
                }
                let key = field_key(NEW_PART, 2);
                let input = NumberInput::new(tr("Amount, in today's money"), &key, *amount, Number::Money(currency))
                    .range(Some(0.0), None);
                if let Some(typed) = number_field(ui, cx.buffers, input) {
                    *amount = typed;
                }
                if let Some(picked) = boundary_field(ui, cx, tr("Paid"), &field_key(NEW_PART, 3), date) {
                    *date = picked;
                }
            }
            ContributionDraft::Tier { employee_percent, match_percent } => {
                let key = field_key(NEW_PART, 8);
                let input = NumberInput::new(
                    tr("Share of earnings the employee pays"),
                    &key,
                    *employee_percent,
                    Number::Percent,
                )
                .range(Some(0.0), Some(1.0));
                let (typed, id) = super::fields::number_field_at(ui, cx.buffers, input);
                first = id;
                if let Some(typed) = typed {
                    *employee_percent = typed;
                }
                let key = field_key(NEW_PART, 9);
                let input =
                    NumberInput::new(tr("Share of that the employer matches"), &key, *match_percent, Number::Percent)
                        .range(Some(0.0), None);
                if let Some(typed) = number_field(ui, cx.buffers, input) {
                    *match_percent = typed;
                }
            }
        }
        if next != *draft {
            intents.push(AccountsIntent::EditContribution(next));
        }
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            if flat::icon_button(add, flat::CONFIRM).show(ui).clicks > 0 {
                intents.push(AccountsIntent::AddContribution);
            }
            if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                intents.push(AccountsIntent::CloseAddContribution);
            }
        });
        (intents, first)
    })
}

/// The key prefix of the new contribution form's fields.
const NEW_PART: &str = "++";

/// The key prefix of the new account form's fields.
const NEW: &str = "+";

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<AccountsIntent>,
    add_button: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
    /// The add buttons of the contributions, by what they add.
    part_adds: Vec<(Adding, Id)>,
    /// The remove buttons of the contributions, by what they remove.
    part_removes: Vec<(PolicyPart, Id)>,
    /// The first field of the contribution form drawn.
    part_field: Option<Id>,
    /// The button of the "Add or change an account" tile.
    tile: Option<Id>,
    /// The task's Remove, for an account or a pension income chosen.
    task_remove: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    frame: Option<FrameDrawn>,
    /// The button of the "Record a balance" tile.
    balance_tile: Option<Id>,
    /// What the "Record a balance" task screen drew, while it is open.
    balance: BalanceDrawn,
    /// The button of the "Add or change contributions" tile.
    contributions_tile: Option<Id>,
    /// What the "Add or change contributions" task drew and was asked, while it is open.
    contributions: Option<contributions_task_view::Page>,
}

/// What a tile of the hub opens.
#[derive(Clone, Copy, Debug)]
enum Opens {
    /// "Add or change an account".
    Account,
    /// "Record a balance".
    Balance,
    /// "Add or change contributions".
    Contributions,
}

impl Drawn {
    /// The control to focus among those this pass drew.
    fn target(&self, back: &Back) -> Option<Id> {
        let add = |kind: Adding| self.part_adds.iter().find(|(k, _)| *k == kind).map(|(_, id)| *id);
        match back {
            Back::Remove => self.remove_button.or(self.add_button),
            Back::Add => self.add_button,
            Back::Form => self.first_field,
            Back::Part(part) => {
                self.part_removes.iter().find(|(p, _)| p == part).map(|(_, id)| *id).or_else(|| add(part.adding()))
            }
            Back::AddPart(kind) => add(*kind),
            Back::PartForm => self.part_field,
            Back::Tile => self.tile,
            Back::TaskRemove => self.task_remove.or(self.tile),
            Back::BalanceTile => self.balance_tile,
            Back::ContributionsTile => self.contributions_tile,
        }
    }
}

/// What was read of the household: its notices, at the top of the task.
fn reading_notices_of(ui: &mut Ui, model: &AccountsModel) {
    if let Some(reading) = model.reading() {
        reading_notices(ui, reading);
    }
}

/// The task's fields (docs/ui-style-guide.md §4), under a group named for the item, or "New account" or "New pension
/// income": first its kind (shown as text once it exists); then, for an account, its name, whose it is, how it is
/// invested, and the fold of its fee, cost basis and kind's facts, and for a new account its kind's decisions in every
/// plan and the balance to record with it; for a pension income, [`income_fields`]. Each is keyed under the task's
/// prefix. The new draft when a field committed.
fn task_fields(ui: &mut Ui, model: &AccountsModel, buffers: &mut Buffers, task: &AccountTask) -> Option<AccountDraft> {
    let draft = &task.draft;
    let prefix = task_prefix(task);
    let currency = model.currency().to_owned();
    let title = match &task.which {
        Some(which) => model.holding_name(which),
        None if draft.income => tr("New pension income").to_owned(),
        None => tr("New account").to_owned(),
    };
    let owner_alert = match &task.problem {
        Some((AccountField::Owner, why)) => Some(why),
        _ => None,
    };
    let existing = task.which.is_some();
    let next = form(ui, outline::SUBSECTION_LEVEL, &title, |ui| {
        let mut next = draft.clone();
        let pack = Value::Object(draft.pack.clone());
        let shape = Shape {
            name: &draft.name,
            owner: &draft.owner,
            kind: &draft.kind,
            allocation: draft.allocation,
            fee: draft.fee,
            cost_basis: (!existing).then_some(draft.cost_basis),
            pack: &pack,
            existing,
            commits: false,
            owner_alert,
            kind_drawn: true,
            holds_fixed: true,
        };
        // The kind comes first: what else is asked depends on it.
        match task_kind_field(ui, model, task) {
            Some(HoldingKind::Account(kind)) => {
                next.kind = kind;
                next.income = false;
            }
            Some(HoldingKind::PensionIncome(kind)) => {
                next.kind = kind;
                next.income = true;
            }
            None => {}
        }
        if task.of_income() {
            income_fields(ui, model, buffers, task, owner_alert, &mut next);
            return Some(next);
        }
        let mut to_fixed = draft.fixed_pending;
        apply_to_draft(&mut next, settings_form(ui, model, buffers, &prefix, &shape, &mut to_fixed));
        next.fixed_pending = to_fixed;
        if existing {
            return Some(next);
        }
        // The kind's decisions, given to every plan. A required choice starts unanswered: the confirm waits for it,
        // and says so beside it. A new kind starts the draft afresh, under a prefix of its own.
        if let Some(fields) = model.policy_fields_of(&draft.kind) {
            let policy = Value::Object(draft.policy.clone());
            let key = field_key(&format!("{prefix}/{}", draft.kind), 8);
            for (name, why) in model.task_alerts() {
                buffers.alert(&format!("{key}/{name}"), why);
            }
            let edits = form(ui, outline::SUBSECTION_LEVEL + 1, tr("Decisions in every plan"), |ui| {
                Text::new(tr("Each plan is given these for the account.")).shade(Shade::Muted).show(ui);
                let folded = Folded::plain(tr("Advanced: decisions in every plan"));
                pack_form_with(ui, &key, fields, &policy, buffers, &currency, folded)
            });
            for (name, value) in edits {
                if value.is_null() {
                    next.policy.remove(&name);
                } else {
                    next.policy.insert(name, value);
                }
            }
        }
        let key = field_key(&prefix, 5);
        let input = NumberInput::new(tr("Opening balance"), &key, draft.balance, Number::Money(&currency))
            .help(tr("Optional: the balance to record with the account."));
        if let Some(balance) = number_field(ui, buffers, input) {
            next.balance = balance;
        }
        let key = field_key(&prefix, 6);
        if let Some(month) = month_field(ui, tr("Month of the opening balance"), buffers, &key, Some(draft.as_of)) {
            next.as_of = month;
        }
        Some(next)
    });
    next.filter(|next| next != draft)
}

/// A pension income's fields in the task (#461): its name; who it is paid to, chosen for a new one and fixed once it
/// is added; its kind's facts, the advanced ones in a fold; and its kind's decisions, in every plan for a new one and in
/// this plan for one chosen. Each committed edit is put into `next`.
fn income_fields(
    ui: &mut Ui,
    model: &AccountsModel,
    buffers: &mut Buffers,
    task: &AccountTask,
    owner_alert: Option<&String>,
    next: &mut AccountDraft,
) {
    let draft = &task.draft;
    let prefix = task_prefix(task);
    let existing = task.which.is_some();
    let currency = model.currency().to_owned();
    if let (Some(name), _) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name) {
        next.name = name;
    }
    if existing {
        Text::new(trf("Paid to {owner}", &[("owner", &model.person_name(&draft.owner))])).show(ui);
        Text::new(tr("To change who is paid or the kind, remove the pension income and add it again."))
            .shade(Shade::Muted)
            .show(ui);
    } else if let (Some(owner), _) =
        choice_alerted(ui, tr("Paid to"), draft.owner.clone(), &owner_entries(model, &draft.owner), owner_alert)
    {
        next.owner = owner;
    }
    let kind = model.income_kind(&draft.kind);
    if kind.is_none() {
        let why = tr("The pack has no such pension-income kind, so its facts can't be shown.");
        Notice::new(Tone::Warn, why.to_owned()).show(ui);
    }
    let fields = kind.map(|k| k.fields.clone()).unwrap_or_default();
    let pack = Value::Object(draft.pack.clone());
    let key = field_key(&format!("{prefix}/{}", draft.kind), 4);
    let title = if existing { tr("Advanced: about this pension income") } else { tr("Advanced: new pension income") };
    put_edits(&mut next.pack, pack_form_with(ui, &key, &fields, &pack, buffers, &currency, Folded::plain(title)));
    // Its decisions: a required one starts unanswered, and the confirm waits for it and says so beside it.
    let Some(decisions) = model.task_decisions(task) else { return };
    let policy = Value::Object(draft.policy.clone());
    let key = field_key(&format!("{prefix}/{}", draft.kind), 8);
    for (name, why) in model.task_alerts() {
        buffers.alert(&format!("{key}/{name}"), why);
    }
    let plan = model.plan().map(|p| (p.id.clone(), p.name.clone())).unwrap_or_default();
    let (heading, help, fold, scope) = if existing {
        (
            trf("Decisions in {plan}", &[("plan", &plan.1)]),
            tr("A change here applies to this plan only."),
            tr("Advanced: decisions in this plan"),
            plan.0.as_str(),
        )
    } else {
        (
            tr("Decisions in every plan").to_owned(),
            tr("Each plan is given these for the pension income."),
            tr("Advanced: decisions in every plan"),
            "",
        )
    };
    // The decisions in this plan are the plan's, so their fold is kept by it: one closed in a plan is not carried to
    // another.
    let edits = form(ui, outline::SUBSECTION_LEVEL + 1, &heading, |ui| {
        Text::new(help).shade(Shade::Muted).show(ui);
        pack_form_with(ui, &key, decisions, &policy, buffers, &currency, Folded::plain(fold).in_scope(scope))
    });
    put_edits(&mut next.policy, edits);
}

/// Puts a pack form's committed edits into `values`: an emptied or hidden field is taken out.
fn put_edits(values: &mut Map<String, Value>, edits: Vec<(String, Value)>) {
    for (name, value) in edits {
        if value.is_null() {
            values.remove(&name);
        } else {
            values.insert(name, value);
        }
    }
}

/// Puts what the settings form committed into a new account's draft.
fn apply_to_draft(draft: &mut AccountDraft, settings: Settings) {
    if let Some(name) = settings.name {
        draft.name = name;
    }
    if let Some(owner) = settings.owner {
        draft.owner = owner;
    }
    if let Some(kind) = settings.kind {
        draft.kind = kind;
    }
    if let Some(allocation) = settings.allocation {
        draft.allocation = allocation;
    }
    if let Some(fee) = settings.fee {
        draft.fee = fee;
    }
    if let Some(basis) = settings.cost_basis {
        draft.cost_basis = basis;
    }
    for (name, value) in settings.pack {
        if value.is_null() {
            draft.pack.remove(&name);
        } else {
            draft.pack.insert(name, value);
        }
    }
}

/// The account as the settings form's committed edits make it, if they change it.
fn changed_account(account: &AccountItem, settings: Settings) -> Option<AccountItem> {
    let mut next = account.clone();
    // The name field commits only a name that is not empty; the kind is not offered for an account that exists.
    if let Some(name) = settings.name {
        next.name = name;
    }
    if let Some(owner) = settings.owner {
        next.owner = owner;
    }
    if let Some(allocation) = settings.allocation {
        next.allocation = allocation;
    }
    if let Some(fee) = settings.fee {
        next.fee = fee;
    }
    if !settings.pack.is_empty() {
        let mut pack = next.pack.as_object().cloned().unwrap_or_default();
        for (name, value) in settings.pack {
            if value.is_null() {
                pack.remove(&name);
            } else {
                pack.insert(name, value);
            }
        }
        next.pack = Value::Object(pack);
    }
    (next != *account).then_some(next)
}
