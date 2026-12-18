//! The Accounts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`AccountsModel`] and turns what the
//! user does into [`AccountsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The screen is a hub (docs/ui-style-guide.md §2, #471, #480): the recorded balances' chart, with its way of grouping
//! them and its total, then the task tiles, and nothing else. Each tile opens its task screen in the hub's place
//! ([`TaskFrame`]): "Add or change an account" (#474), where pension incomes are added, changed and removed too (#461),
//! "Record a balance" (#475) and "Add or change contributions" (#476).

use super::accounts::{
    AccountDraft, AccountField, AccountTask, AccountsIntent, AccountsModel, Grouping, Holding, HoldingKind,
};
use super::balance_task::BalanceIntent;
use super::balance_task_view::{self as balance, BalanceDrawn, BalanceView};
use super::chart_parts::EventMark;
use super::contributions_task::ContributionsIntent;
use super::contributions_task_view::{self, ContributionsView};
use super::data::{Allocation, Role};
use super::fields::{
    Buffers, ChartKind, ChartNotes, ChartParts, Folded, Number, NumberInput, Questions, SeriesChart, ask_remove_button,
    choice, choice_alerted, field_key, form, month_field, number_field, pack_form_with, reading_notices,
    removal_question, series_chart_headed, text_field_at,
};
use super::needs::AddForm;
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, tile_grid, which_item};
use crate::flat;
use crate::format::money;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::{ShellModel, View};
use craft::behavior::IconId;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
use serde_json::{Map, Value};

/// The Accounts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct AccountsScreen {
    /// The view model.
    pub model: AccountsModel,
    buffers: Buffers,
    /// Where the focus goes back to once the next pass has drawn: a question or a task closed.
    focus_back: Option<Back>,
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

/// The mark of a new item's key prefix in the task.
const NEW: &str = "+";

/// The kinds the task's kind choice offers, each named by the pack (P2): [`AccountsModel::task_kinds`], the account
/// kinds and then the pension-income kinds (#461).
fn kind_entries(model: &AccountsModel) -> Vec<Entry<HoldingKind>> {
    model.task_kinds().into_iter().map(|k| Entry::new(k.key, k.name)).collect()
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

/// The control the focus goes back to when a question or a task closes (C9).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Back {
    /// The button of the "Add or change an account" tile, whose task has just closed (docs/ui-style-guide.md §4).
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

/// What the settings form committed.
#[derive(Default)]
struct Settings {
    name: Option<String>,
    owner: Option<String>,
    allocation: Option<Allocation>,
    fee: Option<f64>,
    /// A new account's cost basis, when one was committed.
    cost_basis: Option<Option<f64>>,
    pack: Vec<(String, Value)>,
}

/// What the settings form shows: an account's draft in the task, chosen or new.
struct Shape<'a> {
    name: &'a str,
    owner: &'a str,
    kind: &'a str,
    allocation: Allocation,
    fee: f64,
    /// A new account's cost basis, asked when its kind is taxable; `None` for an account that exists, whose cost basis
    /// is recorded with each balance, in "Record a balance".
    cost_basis: Option<Option<f64>>,
    pack: &'a Value,
    /// An account that exists, rather than a new account's draft.
    existing: bool,
    /// A problem with whose account it is, said beside the owner.
    owner_alert: Option<&'a String>,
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

/// The settings every account has, and its kind's own facts, under the kind the task asks first (#461): its name, whose
/// it is, how it is invested, and the fold of its fee, a new taxable account's cost basis and the kind's advanced facts.
/// Each field's committed edit comes back in [`Settings`]. A switch to a fixed rate is held, in `to_fixed`, until its
/// rate is typed: no rate is made up, and the task's confirm waits for it.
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
    let name = text_field_at(ui, tr("Name"), buffers, &field_key(prefix, 1), shape.name).0;
    let owner = choice_alerted(ui, tr("Owner"), shape.owner.to_owned(), &people, shape.owner_alert).0;
    let shown = if *to_fixed { Tier::Fixed } else { Tier::of(shape.allocation) };
    let mut allocation = None;
    if let Some(tier) = choice(ui, tr("Invested as"), shown, &Tier::entries())
        && tier != shown
    {
        *to_fixed = tier == Tier::Fixed && !matches!(shape.allocation, Allocation::FixedRate(_));
        if !*to_fixed {
            allocation = Some(tier.allocation(0.0));
        }
    }
    let rate = match shape.allocation {
        Allocation::FixedRate(rate) if !(*to_fixed) => Some(Some(rate)),
        _ if *to_fixed => Some(None),
        _ => None,
    };
    if let Some(rate) = rate {
        let key = field_key(prefix, 2);
        let input = NumberInput::new(tr("Fixed yearly rate"), &key, rate, Number::Percent)
            .range(Some(-1.0), Some(1.0))
            .required();
        if let Some(Some(rate)) = number_field(ui, buffers, input) {
            allocation = Some(Allocation::FixedRate(rate));
            *to_fixed = false;
        }
    }
    // The fee and a new taxable account's cost basis are advanced (#429 rows 45 and 46, #432): in the fold with the
    // kind's advanced facts. The fee starts at none, so a fee of the user's own opens it.
    let taxable = model.kind(shape.kind).is_some_and(|k| k.role == Role::Taxable);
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
    let title = if shape.existing { tr("Advanced: account settings") } else { tr("Advanced: new account") };
    let folded = Folded { title, questions: Some(questions), scope: "" };
    let pack = pack_form_with(ui, &field_key(prefix, 4), &fields, shape.pack, buffers, &currency, folded);
    Settings { name, owner, allocation, fee, cost_basis, pack }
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
        let mut to_plans = false;
        if let Some(mut page) = contributions_page {
            let others = self.model.removal().is_some() || shell.panel();
            self.contributions.settle(&ctx, rtl, &self.model, &mut page, others);
            self.contributions.focus(&ctx, &page);
            drawn.intents.append(&mut page.intents);
            to_plans = page.to_plans;
        }
        let contributions_before = ContributionsView::open_task(&self.model);
        let contributions_asked: Vec<AccountsIntent> =
            drawn.intents.iter().filter(|i| matches!(i, AccountsIntent::Contributions(_))).cloned().collect();
        // A question or a task closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it (C9). A measuring run leaves it for the real run, which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back);
        if let Some(id) = back.and_then(|back| drawn.target(&back)) {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, AccountsIntent::CancelRemove | AccountsIntent::ConfirmRemove));
        let task_before = self.open_task();
        let balance_before = balance::open_prefix(&self.model);
        let opens_task = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::OpenAccountTask));
        let confirms_task = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::ConfirmTask));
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
        if closes_dialog && task_before.is_some() && self.open_task().is_some() {
            self.focus_back = Some(Back::TaskRemove);
        }
        // The link to Net worth, in "About this chart": nothing here keeps the focus, which goes to its heading.
        if drawn.to_net_worth {
            self.focus_back = None;
            shell.go_to(View::NetWorth);
        }
        // The contributions task's link to Plans, once the task has closed.
        if to_plans {
            // Nothing here keeps the focus: it goes to the Plans screen's heading, and coming back finds none pending.
            self.focus_back = None;
            self.contributions.drop_focus();
            shell.go_to(View::Scenarios);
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
        // The hub (docs/ui-style-guide.md §2): its notices, the chart, then the tiles, and nothing else. What the last
        // command was refused for, or warned of, is said with the notices, once its task has closed.
        reading_notices(ui, reading);
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        self.chart(ui, out);
        self.tiles(ui, shell, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title =
                if self.model.removing_income() { tr("Remove the pension income") } else { tr("Remove the account") };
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
        // "Add or change contributions" is always offered; with no account or no plan its status says which it needs.
        let tile = TaskTile {
            icon: CONTRIBUTIONS_ICON,
            title: tr("Add or change contributions").to_owned(),
            description: tr("Adds, changes or removes the plan's contributions to an account.").to_owned(),
            status: self.model.contributions_status(shell),
        };
        tiles.push((tile, Opens::Contributions));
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

    /// The hub's output (docs/ui-style-guide.md §2): the recorded balances, in a panel that holds, over the picture, the
    /// total they add up to, the output's headline, and "Group balances", a way of viewing them; under it, the chart's
    /// slider and table, and "About this chart", closed at first, with the line on reading it, each account first recorded
    /// after the chart's first month (marked where it starts, #538) and the accounts it leaves out for having no balance
    /// recorded (rule 15). The grouping is the view's own: it changes nothing in the household.
    fn chart(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let recorded = model.recorded();
        let labels = recorded.labels();
        let heading = match model.grouping() {
            Grouping::Role => tr("Recorded balances by role, in the money of each month"),
            Grouping::Owner => tr("Recorded balances by owner, in the money of each month"),
        };
        let currency = model.currency().to_owned();
        // Spaced by date, as points joined by lines (#538): a line a group keeps each group's own amounts readable, and
        // a gap of two years reads as one. An account first recorded after the first month starts at a mark of its own.
        let places = recorded.places();
        let started: Vec<String> =
            recorded.starts.iter().map(|s| trf("{account} first recorded", &[("account", &s.name)])).collect();
        let marks: Vec<EventMark<'_>> =
            recorded.starts.iter().zip(&started).map(|(s, label)| EventMark { period: s.period, label }).collect();
        let chart = SeriesChart {
            heading,
            labels: &labels,
            series: &recorded.series,
            kind: ChartKind::Lines,
            currency: &currency,
            shares: false,
            point: tr("Month shown"),
            parts: ChartParts { events: &marks, places: &places, ..ChartParts::default() },
        };
        let total = money(&currency, model.total(), Style::NoMinor);
        // The total is what the chart adds up to: in its panel, once there is something to add up (#392, rule 15).
        let charted = !labels.is_empty() && !recorded.series.is_empty();
        let unrecorded: Vec<String> = model
            .accounts()
            .iter()
            .filter(|a| a.latest().is_none())
            .map(|a| {
                trf(
                    "{name} has no balance recorded, so it is not on the chart.",
                    &[("name", &model.account_name(&a.id))],
                )
            })
            .collect();
        // What each start mark means, in "About this chart": nothing is made up for the months before it.
        let starts: Vec<String> = recorded
            .starts
            .iter()
            .map(|s| {
                let month = labels.get(s.period).cloned().unwrap_or_default();
                if s.opens {
                    trf(
                        "{account} was first recorded in {month}: {group}'s line starts there.",
                        &[("account", &s.name), ("month", &month), ("group", &s.group)],
                    )
                } else {
                    trf(
                        "{account} was first recorded in {month}: {group} counts it from there, so the rise is not growth.",
                        &[("account", &s.name), ("month", &month), ("group", &s.group)],
                    )
                }
            })
            .collect();
        let grouping = model.grouping();
        let entries = vec![Entry::new(Grouping::Role, tr("By role")), Entry::new(Grouping::Owner, tr("By owner"))];
        let mut picked = None;
        let notes = ChartNotes::Folded { warnings: &[], undated: &[] };
        let head = |ui: &mut Ui| {
            if charted {
                Text::new(trf("All accounts: {amount}, each at its latest recorded balance.", &[("amount", &total)]))
                    .show(ui);
            }
            if let Some(grouping) = choice(ui, tr("Group balances"), grouping, &entries) {
                picked = Some(grouping);
            }
        };
        let mut to_net_worth = false;
        series_chart_headed(ui, "accounts", &chart, &mut self.buffers, notes, head, |ui, _| {
            for line in starts.iter().chain(&unrecorded) {
                Text::new(line.clone()).shade(Shade::Muted).show(ui);
            }
            // Net worth, with property, debts and the plan's path, is a destination of its own in Check (#537).
            Text::new(tr("Net worth over time, with property, debts and the plan's path to its end, is on Net worth."))
                .shade(Shade::Muted)
                .show(ui);
            let link = flat::icon_button(tr("Go to Net worth"), flat::ROW_CLOSED)
                .description(tr("Opens Net worth, in Check."))
                .show(ui);
            to_net_worth |= link.clicks > 0;
        });
        out.to_net_worth |= to_net_worth;
        if let Some(grouping) = picked {
            out.intents.push(AccountsIntent::Group(grouping));
        }
    }
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<AccountsIntent>,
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
    /// The link to Net worth was pressed (#537).
    to_net_worth: bool,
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
        match back {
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
            owner_alert,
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

/// Puts what the settings form committed into the task's draft.
fn apply_to_draft(draft: &mut AccountDraft, settings: Settings) {
    if let Some(name) = settings.name {
        draft.name = name;
    }
    if let Some(owner) = settings.owner {
        draft.owner = owner;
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
