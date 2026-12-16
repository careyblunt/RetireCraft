//! The Accounts screen's view model (docs/07 §11.2 "Accounts", §11.7 C1): balances by role or owner over time, each
//! account's recorded balances with a draft to record another, the contributions the current scenario makes with the
//! drafts that add, change and remove them, and the drafts that add, change and remove accounts. Plain Rust: no egui. The view turns what the user does into an
//! [`AccountsIntent`], and [`AccountsModel::apply`] carries it out through the shell's one command path (C4, C5).
//!
//! The screen is becoming a hub (docs/ui-style-guide.md, #471): an account is added or changed in the "Add or change an
//! account" task, which holds an [`AccountTask`] draft and changes nothing until it is confirmed, through the commands
//! the CLI and MCP use (#474). The inline list, form and details stay under the tiles until #480 removes them.

use super::balance_task::{BalanceIntent, BalanceTask};
use super::common::{
    Group, Names, Outcome, PendingRemoval, Reading, Recorded, Stamp, boundary_words, commit, new_id, people_names,
    read_household, scenario_names, stamp,
};
use super::contributions_task::{ContributionsIntent, ContributionsTask};
use super::data::{
    AccountItem, AccountPolicyItem, Allocation, Boundary, ContributionItem, ContributionRule, EmployerItem, FieldSet,
    FieldType, Growth, KindSpec, Kinds, MatchTierItem, ObservationItem, ObservationSource, OfHousehold, OneTimeItem,
    PersonRow, PolicyKind, PutAccount, RecordBalance, RemovalPreview, Remove, Role, ScenarioItem, SetPolicy, args,
    empty_object,
};
use super::fields::{missing_fields, pack_defaults};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::{money, month_text, rate_trimmed};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::edit::{ADD_ACCOUNT, LIST_KINDS, RECORD_BALANCE, REMOVE_ACCOUNT, UPDATE_ACCOUNT};
use retirecraft_ops::scenarios::SET_POLICY;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How the chart of balances groups the accounts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Grouping {
    /// By role: pensions, tax-free wrappers, taxable accounts, cash and the rest.
    #[default]
    Role,
    /// By owner.
    Owner,
}

/// A new account, as its form holds it before it is added.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountDraft {
    /// Its name.
    pub name: String,
    /// Its owner's id.
    pub owner: String,
    /// The pack's kind.
    pub kind: String,
    /// How its money is invested.
    pub allocation: Allocation,
    /// The yearly charge, as a fraction.
    pub fee: f64,
    /// The balance to record with it, if any.
    pub balance: Option<f64>,
    /// The month of that balance.
    pub as_of: Month,
    /// The cost basis of that balance, for an account whose role has one.
    pub cost_basis: Option<f64>,
    /// The kind's own facts.
    pub pack: Map<String, Value>,
    /// The kind's policy fields, which every scenario is given for the account: its policy's `pack`.
    pub policy: Map<String, Value>,
    /// In the account task: switched to a fixed yearly rate whose rate is not yet typed. No rate is made up, so the
    /// confirm waits for it (#487 review).
    pub fixed_pending: bool,
}

/// A balance to record, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct BalanceDraft {
    /// The month it is for.
    pub as_of: Month,
    /// The balance.
    pub balance: Option<f64>,
    /// The cost basis, for an account whose role has one.
    pub cost_basis: Option<f64>,
}

/// Which of an account's contributions an add form adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adding {
    /// A recurring contribution.
    Recurring,
    /// A one-time contribution.
    OneTime,
    /// A tier of the employer's matching.
    Tier,
}

/// How a recurring contribution's amount is worked out, as its form offers it: [`ContributionRule`] without its
/// value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// A share of the owner's earnings.
    Share,
    /// A yearly amount, in today's money.
    Amount,
    /// The most the pack's rules allow each year.
    Most,
}

impl RuleKind {
    /// What `rule` is.
    pub fn of(rule: &ContributionRule) -> RuleKind {
        match rule {
            ContributionRule::PercentOfEarnings { .. } => RuleKind::Share,
            ContributionRule::FlatAmount { .. } => RuleKind::Amount,
            ContributionRule::PackMaximum => RuleKind::Most,
        }
    }

    /// The rule of this kind with `value`: a share, or an amount that grows with prices; `None` when the kind needs a
    /// value and has none.
    pub fn rule(self, value: Option<f64>) -> Option<ContributionRule> {
        match self {
            RuleKind::Share => value.map(|percent| ContributionRule::PercentOfEarnings { percent, step_up: None }),
            RuleKind::Amount => value.map(|amount| ContributionRule::FlatAmount {
                amount,
                growth: Growth::Inflation { floor: None, cap: None },
            }),
            RuleKind::Most => Some(ContributionRule::PackMaximum),
        }
    }
}

/// A new contribution, as its form holds it before it is added.
#[derive(Clone, Debug, PartialEq)]
pub enum ContributionDraft {
    /// A recurring contribution.
    Recurring {
        /// Its name.
        name: String,
        /// How its amount is worked out.
        rule: RuleKind,
        /// The share of earnings or the yearly amount, as the rule takes.
        value: Option<f64>,
        /// When it starts.
        start: Boundary,
        /// When it ends.
        end: Boundary,
    },
    /// A one-time contribution.
    OneTime {
        /// Its name.
        name: String,
        /// The amount, in today's money.
        amount: Option<f64>,
        /// When it is paid.
        date: Boundary,
    },
    /// A tier of the employer's matching.
    Tier {
        /// The slice of earnings the employee pays in, as a fraction.
        employee_percent: Option<f64>,
        /// The share of that slice the employer matches, as a fraction.
        match_percent: Option<f64>,
    },
}

impl ContributionDraft {
    /// What the draft adds.
    pub fn adding(&self) -> Adding {
        match self {
            ContributionDraft::Recurring { .. } => Adding::Recurring,
            ContributionDraft::OneTime { .. } => Adding::OneTime,
            ContributionDraft::Tier { .. } => Adding::Tier,
        }
    }
}

/// One part of an account's contributions in the current scenario.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyPart {
    /// A recurring contribution, by its id.
    Recurring(String),
    /// A one-time contribution, by its id.
    OneTime(String),
    /// The employer's contributions, with every matching tier.
    Employer,
    /// A tier of the employer's matching, by its place in the list.
    Tier(usize),
}

impl PolicyPart {
    /// The add form that adds a part of this kind: the employer's share is set in its own field, beside the tiers.
    pub fn adding(&self) -> Adding {
        match self {
            PolicyPart::Recurring(_) => Adding::Recurring,
            PolicyPart::OneTime(_) => Adding::OneTime,
            PolicyPart::Employer | PolicyPart::Tier(_) => Adding::Tier,
        }
    }
}

/// Where the screen says what became of the last thing the user asked: beside the list of accounts, or beside the
/// contributions of the account shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Beside the list of accounts.
    #[default]
    Accounts,
    /// Beside the contributions.
    Contributions,
}

/// What the account task's first question chooses among (docs/ui-style-guide.md §4): the household's accounts. #461
/// adds its pension incomes (today's entitlements) as a second kind of item, so the question lists both (#471,
/// decision 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holding {
    /// An account, by its id.
    Account(String),
}

/// A kind the account task offers a new item: one of the pack's account kinds, by its id. #461 adds the pack's
/// pension-income kinds to the same choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoldingKind {
    /// An account kind of the pack.
    Account(String),
}

/// One kind the account task offers, with its name from the pack (P2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskKind {
    /// The kind.
    pub key: HoldingKind,
    /// Its name, through the catalogue.
    pub name: String,
}

/// Which field of the account task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountField {
    /// The name.
    Name,
    /// Whose account it is.
    Owner,
    /// The fixed yearly rate, chosen and not yet typed.
    Rate,
    /// The decisions every plan is given for a new account: each unanswered one says so beside it.
    Decisions,
    /// The task as a whole: the account chosen, or the household.
    Whole,
}

/// The "Add or change an account" task (docs/ui-style-guide.md §4, #474): which account it changes, or a new one, and
/// the draft of its fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountTask {
    /// The item it changes; `None` for a new one.
    pub which: Option<Holding>,
    /// The fields as the task holds them. An existing account's draft holds no balance and no decisions: those are
    /// recorded and changed in their own tasks.
    pub draft: AccountDraft,
    /// The fields as they were when the item was chosen: what the draft is compared with to know whether anything was
    /// changed.
    start: AccountDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(AccountField, String)>,
    /// The account as it was when it was chosen: once the household holds it otherwise, changed or removed elsewhere,
    /// the task closes, so a confirm never puts back what was changed there (#487 review).
    stored: Option<AccountItem>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
    /// Whether the confirm was refused for a decision left unanswered: each one still unanswered says so beside it.
    decisions_asked: bool,
    /// Moves on each time the draft starts afresh: an item chosen, or a new kind. What was typed into the fields
    /// belongs to the draft it replaced.
    serial: u64,
}

impl AccountTask {
    /// Whether the draft differs from the item chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the item chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &AccountDraft) -> bool {
        *draft != self.start
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The account chosen, by its id.
    pub fn account(&self) -> Option<&str> {
        match &self.which {
            Some(Holding::Account(id)) => Some(id),
            None => None,
        }
    }
}

/// Something the user asked of the Accounts screen.
#[derive(Clone, Debug, PartialEq)]
pub enum AccountsIntent {
    /// Show an account's balances, contributions and settings.
    Select(String),
    /// Group the chart by role or by owner.
    Group(Grouping),
    /// Open the form for a new account.
    OpenAdd,
    /// Close it, dropping the draft.
    CloseAdd,
    /// The new account's draft changed.
    EditNew(AccountDraft),
    /// Add the new account.
    Add,
    /// A setting of the selected account was committed: the whole account as it is to be.
    Update(AccountItem),
    /// The balance draft changed.
    EditBalance(BalanceDraft),
    /// Record the drafted balance on the selected account.
    Record,
    /// Ask to remove an account: its preview first.
    AskRemove(String),
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
    /// A contribution setting of the account shown was committed: the whole policy of the current scenario for it, as
    /// it is to be.
    SetContributions(AccountPolicyItem),
    /// Open the form for a new contribution or matching tier.
    OpenAddContribution(Adding),
    /// Close it, dropping the draft.
    CloseAddContribution,
    /// The new contribution's draft changed.
    EditContribution(ContributionDraft),
    /// Add the new contribution to the account shown.
    AddContribution,
    /// Ask to remove a part of the account shown's contributions.
    AskRemoveContribution(PolicyPart),
    /// Open the "Add or change an account" task, on a new one.
    OpenAccountTask,
    /// Choose in the task the item to change, or `None` for a new one: its fields show its values.
    ChooseHolding(Option<Holding>),
    /// The task's draft changed.
    EditTask(AccountDraft),
    /// Confirm the task: add the new account, or save the changes to the one chosen.
    ConfirmTask,
    /// Close the task, dropping its draft.
    CloseTask,
    /// Something asked of the "Record a balance" task (#475).
    Balance(BalanceIntent),
    /// Something asked of the "Add or change contributions" task (#476).
    Contributions(ContributionsIntent),
}

/// One recurring or one-time contribution, or an employer's, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionLine {
    /// Its name.
    pub name: String,
    /// How much and when, in words.
    pub what: String,
}

/// The Accounts screen's state.
#[derive(Default)]
pub struct AccountsModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    kinds: Vec<KindSpec>,
    /// Why the household could not be read, while it stands.
    error: Option<String>,
    selected: Option<String>,
    grouping: Grouping,
    new: Option<AccountDraft>,
    balance: Option<BalanceDraft>,
    removal: Option<PendingRemoval>,
    /// A problem with a draft, said beside it.
    pub(super) problem: Option<String>,
    /// Whether the new account was refused for a policy field left unanswered: each one still unanswered then says so
    /// beside its input.
    policy_asked: bool,
    /// Moves on each time the new account's form starts afresh: opened, closed, or given another kind. What was typed
    /// into its fields belongs to the draft it replaced.
    new_serial: u64,
    /// Where the problem and the warnings are said.
    place: Place,
    /// The new contribution's draft, while its form is open.
    contribution: Option<ContributionDraft>,
    /// The part of the contributions waiting for the removal's confirmation.
    removing: Option<PolicyPart>,
    /// The warnings the last change carried.
    warnings: Vec<Said>,
    /// What to announce: what an action did, away from the focus.
    pub(super) said: Vec<String>,
    /// Moves on each time the household is read again or an edit is refused, so the fields show the values in force.
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
    /// Where the shell was when it was last read: what a task opened now belongs to.
    pub(super) shell_at: TaskPlace,
    /// The "Add or change an account" task, while it is open.
    task: Option<AccountTask>,
    /// How many times a task's draft has started afresh.
    pub(super) task_serial: u64,
    /// The "Add or change contributions" task, while it is open (#476).
    pub(super) contributions: Option<ContributionsTask>,
    /// The "Record a balance" task, while it is open (#475).
    pub(super) balance_task: Option<BalanceTask>,
    /// How many times its fields have started afresh.
    pub(super) balance_serial: u64,
}

impl AccountsModel {
    /// Reads the household again when the shell has changed since it was last read: another household or scenario, an
    /// edit, an undo or a redo, or a what-if edit.
    pub fn refresh(&mut self, shell: &ShellModel) {
        let now = stamp(shell);
        let here = TaskPlace::of(shell);
        if now.is_none() || (now == self.stamp && here == self.shell_at) {
            return;
        }
        // A task belongs to the household, the plan and the what-if mode it was opened in: once any is another, it
        // closes, and what was typed for it is saved into neither (docs/ui-style-guide.md §4).
        if let Some(said) = self.task.as_ref().and_then(|task| task.place.closes(&here, task.changed())) {
            self.said.push(said.to_owned());
            self.task = None;
            self.removal = None;
            self.removing = None;
        }
        self.close_balance_task_moved(&here);
        if let Some(said) = self.contributions_place().and_then(|(place, typed)| place.closes(&here, typed)) {
            self.said.push(said.to_owned());
            self.contributions = None;
        }
        self.shell_at = here;
        self.stamp = now;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                let kinds = retirecraft_ops::call(
                    &reading.session,
                    LIST_KINDS,
                    args(&OfHousehold { household: &reading.household.id }),
                )
                .and_then(read::<Kinds>);
                if self.selected.as_ref().is_none_or(|id| !reading.household.accounts.iter().any(|a| &a.id == id)) {
                    self.selected = reading.household.accounts.first().map(|a| a.id.clone());
                    self.balance = None;
                }
                self.reading = Some(reading);
                self.close_if_changed_elsewhere();
                self.close_balance_task_if_gone();
                self.close_contributions_if_changed(shell);
                // Without the pack's kinds no account can be added or shown with its facts: said, not hidden.
                match kinds {
                    Ok(kinds) => {
                        self.kinds = kinds.account_kinds;
                        self.error = None;
                    }
                    Err(error) => {
                        self.kinds = Vec::new();
                        self.error = Some(trf(
                            "The pack's account kinds could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ));
                    }
                }
            }
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the household could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's accounts.
    pub fn accounts(&self) -> &[AccountItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.accounts.as_slice())
    }

    /// The pack's account kinds.
    pub fn kinds(&self) -> &[KindSpec] {
        &self.kinds
    }

    /// The kind of id `kind`.
    pub fn kind(&self, kind: &str) -> Option<&KindSpec> {
        self.kinds.iter().find(|k| k.id == kind)
    }

    /// The kind's name, from the pack through the catalogue; the id for a kind the pack does not list.
    pub fn kind_name(&self, kind: &str) -> String {
        self.kind(kind).map_or_else(|| kind.to_owned(), |k| tr_text(&k.label_key))
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The account shown.
    pub fn selected(&self) -> Option<&AccountItem> {
        let id = self.selected.as_deref()?;
        self.accounts().iter().find(|a| a.id == id)
    }

    /// How the chart groups the accounts.
    pub fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// The new account's draft, while its form is open.
    pub fn new_account(&self) -> Option<&AccountDraft> {
        self.new.as_ref()
    }

    /// Moves on each time the new account's form starts afresh: opened, closed, or given another kind. Its view then
    /// drops what was typed into the form, so every field shows the draft's value, which is what is sent.
    pub fn new_serial(&self) -> u64 {
        self.new_serial
    }

    /// Whether the household has a scenario: only then is a new account given a policy, and its form asks the kind's
    /// policy fields.
    pub fn has_scenarios(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.household.scenarios.is_empty())
    }

    /// The policy fields the new account's form asks: its kind's, when the household has a scenario to give them to.
    pub fn new_policy_fields(&self) -> Option<&FieldSet> {
        self.policy_fields_of(&self.new.as_ref()?.kind)
    }

    /// The policy fields a new account of `kind` is given in every scenario, when the household has one to give them
    /// to and the kind has any.
    pub fn policy_fields_of(&self, kind: &str) -> Option<&FieldSet> {
        let fields = &self.kind(kind)?.policy_fields;
        (self.has_scenarios() && !fields.fields.is_empty()).then_some(fields)
    }

    /// Why each policy field of the new account is not yet answered, by the field's name: said beside its input once
    /// an add was refused for it, until it is answered.
    pub fn policy_alerts(&self) -> BTreeMap<String, String> {
        match &self.new {
            Some(draft) if self.policy_asked => self.unanswered(draft),
            _ => BTreeMap::new(),
        }
    }

    /// Why each decision of the task's new account is not yet answered, by the field's name: said beside its input once
    /// a confirm was refused for it, until it is answered.
    pub fn task_alerts(&self) -> BTreeMap<String, String> {
        match &self.task {
            Some(task) if task.decisions_asked && task.which.is_none() => self.unanswered(&task.draft),
            _ => BTreeMap::new(),
        }
    }

    /// Why each policy field of `draft`'s kind is not yet answered, by the field's name.
    fn unanswered(&self, draft: &AccountDraft) -> BTreeMap<String, String> {
        let Some(fields) = self.policy_fields_of(&draft.kind) else { return BTreeMap::new() };
        missing_fields(fields, &Value::Object(draft.policy.clone()))
            .into_iter()
            .map(|f| {
                let why = trf(
                    "{field} needs an answer before the account can be added.",
                    &[("field", &tr_text(&f.label_key))],
                );
                (f.name.clone(), why)
            })
            .collect()
    }

    /// The balance draft of the account shown.
    pub fn balance_draft(&self) -> BalanceDraft {
        self.balance.clone().unwrap_or_else(|| BalanceDraft {
            as_of: self.reading.as_ref().map_or(Month { year: 2000, month: 1 }, |r| r.household.as_of),
            balance: None,
            cost_basis: None,
        })
    }

    /// The household's people.
    pub fn people(&self) -> &[PersonRow] {
        self.reading.as_ref().map_or(&[], |r| r.household.people.as_slice())
    }

    /// The "Add or change an account" task, while it is open.
    pub fn task(&self) -> Option<&AccountTask> {
        self.task.as_ref()
    }

    /// Whether the "Add or change an account" task can be done: the pack has a kind to add, or there is an account to
    /// change (docs/ui-style-guide.md §3).
    pub fn offers_task(&self) -> bool {
        self.reading.is_some() && (!self.kinds.is_empty() || !self.accounts().is_empty())
    }

    /// The kinds the task offers a new item, each with its name from the pack: the pack's account kinds. #461 adds its
    /// pension-income kinds here.
    pub fn task_kinds(&self) -> Vec<TaskKind> {
        self.kinds
            .iter()
            .map(|k| TaskKind { key: HoldingKind::Account(k.id.clone()), name: self.kind_name(&k.id) })
            .collect()
    }

    /// The items the task's first question offers, each by its name with its kind, owner and latest balance as the
    /// detail: the household's accounts. #461 adds its pension incomes here. Two items of one name are told apart by
    /// their place among them, so no two choices share a name.
    pub fn task_items(&self) -> Vec<WhichItem<Holding>> {
        let currency = self.currency();
        let mut items = Vec::new();
        for account in self.accounts() {
            let name = named_apart(self.accounts(), &account.id);
            let balance = match account.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let detail = trf(
                "{kind}, {owner}, {balance}",
                &[
                    ("kind", &self.kind_name(&account.kind)),
                    ("owner", &self.person_name(&account.owner)),
                    ("balance", &balance),
                ],
            );
            items.push(WhichItem { key: Holding::Account(account.id.clone()), name, detail });
        }
        items
    }

    /// The name the task's first question gives the item `which`, as [`Self::task_items`] does: the removal question,
    /// what is announced and the tile use it too. An item no longer held is named by a word, never its id.
    pub fn holding_name(&self, which: &Holding) -> String {
        match which {
            Holding::Account(id) if self.accounts().iter().any(|a| &a.id == id) => named_apart(self.accounts(), id),
            Holding::Account(_) => tr("this account").to_owned(),
        }
    }

    /// The status of the "Add or change an account" tile (docs/ui-style-guide.md §3): it needs attention while an account
    /// has no balance recorded, since the plan starts it from nothing; otherwise how many accounts there are.
    pub fn tile_status(&self) -> TileStatus {
        let unrecorded: Vec<&AccountItem> = self.accounts().iter().filter(|a| a.latest().is_none()).collect();
        match (unrecorded.as_slice(), self.accounts().len()) {
            ([one], _) => TileStatus::Attention(trf(
                "{name} has no balance recorded",
                &[("name", &self.holding_name(&Holding::Account(one.id.clone())))],
            )),
            ([], 0) => TileStatus::Nothing,
            ([], n) => TileStatus::Count(trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} account", "{n} accounts")),
            (many, _) => TileStatus::Attention(trn(
                u64::try_from(many.len()).unwrap_or(u64::MAX),
                "{n} account has no balance recorded",
                "{n} accounts have no balance recorded",
            )),
        }
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// A problem with a draft, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Where the problem and the warnings are said.
    pub fn place(&self) -> Place {
        self.place
    }

    /// The new contribution's draft, while its form is open.
    pub fn new_contribution(&self) -> Option<&ContributionDraft> {
        self.contribution.as_ref()
    }

    /// The part of the contributions waiting for the removal's confirmation.
    pub fn removing(&self) -> Option<&PolicyPart> {
        self.removing.as_ref()
    }

    /// The current scenario, as read.
    pub(super) fn scenario(&self, shell: &ShellModel) -> Option<&ScenarioItem> {
        let reading = self.reading.as_ref()?;
        reading.household.scenarios.iter().find(|s| Some(s.id.as_str()) == shell.scenario())
    }

    /// The current scenario's policy for account `id`: its contributions.
    pub fn policy(&self, shell: &ShellModel, id: &str) -> Option<&AccountPolicyItem> {
        self.scenario(shell)?.accounts.get(id)
    }

    /// The names a point in the plan is written with.
    pub fn names(&self) -> Names {
        Names::with_people(self.reading.as_ref().map(|r| people_names(&r.household)).unwrap_or_default())
    }

    /// A part of account `id`'s contributions in words: its name.
    pub fn part_name(&self, shell: &ShellModel, id: &str, part: &PolicyPart) -> String {
        let policy = self.policy(shell, id);
        match part {
            PolicyPart::Recurring(c) => policy
                .and_then(|p| p.contributions.iter().find(|x| &x.id == c))
                .map_or_else(|| c.clone(), |x| x.name.clone()),
            PolicyPart::OneTime(c) => policy
                .and_then(|p| p.one_time.iter().find(|x| &x.id == c))
                .map_or_else(|| c.clone(), |x| x.name.clone()),
            PolicyPart::Employer => tr("the employer's contributions").to_owned(),
            PolicyPart::Tier(index) => trf("matching tier {n}", &[("n", &(index + 1).to_string())]),
        }
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The name of a person of the household.
    pub fn person_name(&self, id: &str) -> String {
        self.reading.as_ref().and_then(|r| people_names(&r.household).remove(id)).unwrap_or_else(|| id.to_owned())
    }

    /// A role's name.
    pub fn role_name(role: Role) -> &'static str {
        match role {
            Role::PreTaxPension => tr("Pensions"),
            Role::TaxFreeWrapper => tr("Tax-free savings"),
            Role::Taxable => tr("Taxable investments"),
            Role::Cash => tr("Cash"),
            Role::HealthWrapper => tr("Health savings"),
            Role::Other => tr("Other accounts"),
        }
    }

    /// The recorded balances as series over the months they were recorded in, one per role or per owner, the
    /// groups with no account left out.
    pub fn recorded(&self) -> Recorded {
        let observed = |a: &AccountItem| a.observations.iter().map(|o| (o.as_of, o.balance)).collect::<Vec<_>>();
        let groups: Vec<Group> = match self.grouping {
            Grouping::Role => Role::ALL
                .iter()
                .map(|role| {
                    let items = self.accounts().iter().filter(|a| a.role() == *role).map(observed).collect();
                    (Self::role_name(*role).to_owned(), items)
                })
                .collect(),
            Grouping::Owner => self
                .reading
                .as_ref()
                .map(|r| {
                    r.household
                        .people
                        .iter()
                        .map(|p| {
                            let items = self.accounts().iter().filter(|a| a.owner == p.id).map(observed).collect();
                            (p.name.clone(), items)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        Recorded::of(groups.into_iter().filter(|(_, items): &Group| !items.is_empty()).collect())
    }

    /// The sum of every account's latest recorded balance.
    pub fn total(&self) -> f64 {
        self.accounts().iter().filter_map(|a| a.latest().map(|o| o.balance)).sum()
    }

    /// The contributions the current scenario makes to account `id`, in words; `None` with no scenario.
    pub fn contributions(&self, shell: &ShellModel, id: &str) -> Option<(String, Vec<ContributionLine>)> {
        let scenario = self.scenario(shell)?;
        let names = self.names();
        let currency = self.currency();
        let mut lines = Vec::new();
        if let Some(policy) = scenario.accounts.get(id) {
            for c in &policy.contributions {
                let amount = match &c.rule {
                    ContributionRule::PercentOfEarnings { percent, .. } => {
                        trf("{percent} of earnings a year", &[("percent", &rate_trimmed(*percent, 1))])
                    }
                    ContributionRule::FlatAmount { amount, .. } => trf(
                        "{amount} a year, in today's money",
                        &[("amount", &money(currency, *amount, Style::NoMinor))],
                    ),
                    ContributionRule::PackMaximum => tr("the most the rules allow each year").to_owned(),
                };
                let what = trf(
                    "{amount}, from {start} to {end}",
                    &[
                        ("amount", &amount),
                        ("start", &boundary_words(&c.start, &names)),
                        ("end", &boundary_words(&c.end, &names)),
                    ],
                );
                lines.push(ContributionLine { name: c.name.clone(), what });
            }
            for c in &policy.one_time {
                let what = trf(
                    "{amount} once, in today's money, at {date}",
                    &[
                        ("amount", &money(currency, c.amount, Style::NoMinor)),
                        ("date", &boundary_words(&c.date, &names)),
                    ],
                );
                lines.push(ContributionLine { name: c.name.clone(), what });
            }
            if let Some(employer) = &policy.employer {
                let what = trf(
                    "{percent} of earnings, and {tiers} matching tiers",
                    &[
                        ("percent", &rate_trimmed(employer.fixed_percent, 1)),
                        ("tiers", &employer.tiers.len().to_string()),
                    ],
                );
                lines.push(ContributionLine { name: tr("Employer").to_owned(), what });
            }
        }
        Some((scenario.name.clone(), lines))
    }

    /// A draft for a new account: the first person and the first kind, with the kind's required choices at their
    /// first value, and a balance for the household's month.
    fn fresh_draft(&self) -> Option<AccountDraft> {
        let reading = self.reading.as_ref()?;
        let kind = self.kinds.first();
        Some(AccountDraft {
            name: String::new(),
            owner: reading.household.people.first().map(|p| p.id.clone()).unwrap_or_default(),
            kind: kind.map(|k| k.id.clone()).unwrap_or_default(),
            allocation: Allocation::Moderate,
            fee: 0.0,
            balance: None,
            as_of: reading.household.as_of,
            cost_basis: None,
            pack: kind.map(|k| pack_defaults(&k.fields)).unwrap_or_default(),
            policy: kind.map(|k| policy_defaults(&k.policy_fields)).unwrap_or_default(),
            fixed_pending: false,
        })
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: AccountsIntent) {
        self.refresh(shell);
        match intent {
            AccountsIntent::Select(id) => {
                if self.selected.as_deref() != Some(id.as_str()) {
                    self.selected = Some(id);
                    self.balance = None;
                    self.contribution = None;
                    self.problem = None;
                    // The fields show the new account's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            AccountsIntent::Group(grouping) => self.grouping = grouping,
            AccountsIntent::OpenAdd => {
                self.new = self.fresh_draft();
                self.problem = None;
                self.policy_asked = false;
                self.new_serial += 1;
            }
            AccountsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
                self.policy_asked = false;
                self.new_serial += 1;
            }
            AccountsIntent::EditNew(mut draft) => {
                // A new kind brings its own facts and policy fields: those of the old one would not fit it.
                if self.new.as_ref().is_some_and(|old| old.kind != draft.kind) {
                    let kind = self.kind(&draft.kind);
                    draft.pack = kind.map(|k| pack_defaults(&k.fields)).unwrap_or_default();
                    draft.policy = kind.map(|k| policy_defaults(&k.policy_fields)).unwrap_or_default();
                    self.policy_asked = false;
                    self.new_serial += 1;
                }
                // The user is answering: what was said about the draft before no longer stands. A field still
                // unanswered keeps saying so beside it.
                if self.new.as_ref() != Some(&draft) {
                    self.problem = None;
                }
                self.new = Some(draft);
            }
            AccountsIntent::Add => self.add(shell),
            AccountsIntent::Update(account) => self.update(shell, account),
            AccountsIntent::EditBalance(draft) => self.balance = Some(draft),
            AccountsIntent::Record => self.record(shell),
            AccountsIntent::AskRemove(id) => self.ask_remove(&id),
            AccountsIntent::ConfirmRemove => self.confirm_remove(shell),
            AccountsIntent::CancelRemove => {
                self.removing = None;
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
            AccountsIntent::SetContributions(policy) => {
                let Some(account) = self.selected().cloned() else { return };
                if self.policy(shell, &account.id) == Some(&policy) {
                    return;
                }
                let done = trf("Changed the contributions to {account}.", &[("account", &account.name)]);
                self.set_policy(shell, &account.id, &policy, &done);
            }
            AccountsIntent::OpenAddContribution(adding) => {
                self.contribution = self.fresh_contribution(adding);
                self.problem = None;
            }
            AccountsIntent::CloseAddContribution => {
                self.contribution = None;
                self.problem = None;
            }
            AccountsIntent::EditContribution(draft) => {
                if self.contribution.as_ref().is_some_and(|old| old.adding() == draft.adding()) {
                    self.contribution = Some(draft);
                }
            }
            AccountsIntent::AddContribution => self.add_contribution(shell),
            AccountsIntent::AskRemoveContribution(part) => self.ask_remove_contribution(shell, part),
            // A task with something typed is kept when it is asked for again, as another screen's link does: what was
            // typed is not dropped.
            AccountsIntent::OpenAccountTask if self.task.as_ref().is_some_and(AccountTask::changed) => {}
            // One task is open at a time: "Record a balance" with something typed is kept, as this task is, and the
            // link opens nothing over it (#491 review).
            AccountsIntent::OpenAccountTask if self.balance_task.as_ref().is_some_and(BalanceTask::changed) => {
                self.keep_balance_task();
            }
            // So is "Add or change contributions", in the same way.
            AccountsIntent::OpenAccountTask if self.contributions.as_ref().is_some_and(ContributionsTask::changed) => {
                self.keep_contributions_task();
            }
            AccountsIntent::OpenAccountTask => {
                let Some(draft) = self.new_task_draft() else { return };
                self.task_serial += 1;
                self.task = Some(AccountTask {
                    which: None,
                    draft: draft.clone(),
                    start: draft,
                    problem: None,
                    stored: None,
                    place: self.shell_at.clone(),
                    decisions_asked: false,
                    serial: self.task_serial,
                });
                self.problem = None;
                // One task is open at a time: a link to this one leaves "Record a balance", with nothing typed in it.
                self.balance_task = None;
                self.contributions = None;
            }
            AccountsIntent::ChooseHolding(which) => self.choose_holding(which),
            AccountsIntent::EditTask(draft) => self.edit_task(draft),
            AccountsIntent::ConfirmTask => self.confirm_task(shell),
            AccountsIntent::CloseTask => {
                self.task = None;
                self.problem = None;
            }
            AccountsIntent::Balance(intent) => self.apply_balance(shell, intent),
            AccountsIntent::Contributions(intent) => self.apply_contributions(shell, intent),
        }
    }

    /// Where a new account starts in the task: as the inline form's draft, but with whose it is left unchosen in a
    /// household of two, for the user to answer: none is made up.
    fn new_task_draft(&self) -> Option<AccountDraft> {
        let mut draft = self.fresh_draft()?;
        if self.people().len() != 1 {
            draft.owner = String::new();
        }
        Some(draft)
    }

    /// The draft of account `id`: its values as they are. Its balances and every plan's decisions for it are its own
    /// tasks' (#475, #476), so the draft holds none.
    fn account_draft(&self, id: &str) -> Option<AccountDraft> {
        let account = self.accounts().iter().find(|a| a.id == id)?;
        Some(AccountDraft {
            name: account.name.clone(),
            owner: account.owner.clone(),
            kind: account.kind.clone(),
            allocation: account.allocation,
            fee: account.fee,
            balance: None,
            as_of: self.reading.as_ref().map_or(Month { year: 2000, month: 1 }, |r| r.household.as_of),
            cost_basis: None,
            pack: account.pack.as_object().cloned().unwrap_or_default(),
            policy: Map::new(),
            fixed_pending: false,
        })
    }

    /// Chooses in the task the item to change, or a new one: the fields show its values, and what was typed for the one
    /// before is dropped.
    fn choose_holding(&mut self, which: Option<Holding>) {
        let draft = match &which {
            Some(Holding::Account(id)) => self.account_draft(id),
            None => self.new_task_draft(),
        };
        let stored = match &which {
            Some(Holding::Account(id)) => self.accounts().iter().find(|a| &a.id == id).cloned(),
            None => None,
        };
        let (Some(task), Some(draft)) = (self.task.as_mut(), draft) else { return };
        self.task_serial += 1;
        *task = AccountTask {
            which,
            draft: draft.clone(),
            start: draft,
            problem: None,
            stored,
            place: task.place.clone(),
            decisions_asked: false,
            serial: self.task_serial,
        };
        self.problem = None;
    }

    /// The task's draft changed. A new account given another kind takes that kind's own facts and decisions, starting
    /// afresh: those of the old kind would not fit it.
    fn edit_task(&mut self, mut draft: AccountDraft) {
        let Some(old) = self.task.as_ref().map(|t| t.draft.clone()) else { return };
        let new_kind = old.kind != draft.kind;
        if new_kind {
            let kind = self.kind(&draft.kind);
            draft.pack = kind.map(|k| pack_defaults(&k.fields)).unwrap_or_default();
            draft.policy = kind.map(|k| policy_defaults(&k.policy_fields)).unwrap_or_default();
            self.task_serial += 1;
        }
        let serial = self.task_serial;
        let Some(task) = self.task.as_mut() else { return };
        if new_kind {
            task.decisions_asked = false;
            task.serial = serial;
        }
        // The user is answering: what was said about the draft before no longer stands. A decision still unanswered
        // keeps saying so beside it.
        if old != draft {
            task.problem = None;
        }
        task.draft = draft;
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_task(&mut self, field: AccountField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new account through `add_account`, with every plan's decisions for it, or saves the
    /// changes to the one chosen through `update_account`, the commands the CLI and MCP use (AGENTS.md rule 14). On
    /// success the task closes; on a refusal it stays open with its draft, and says why.
    fn confirm_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan or household is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_task(AccountField::Whole, why.to_owned());
            return;
        }
        let draft = &task.draft;
        if draft.name.trim().is_empty() {
            self.refuse_task(AccountField::Name, tr("Give the account a name.").to_owned());
            return;
        }
        if !self.people().iter().any(|p| p.id == draft.owner) {
            self.refuse_task(AccountField::Owner, tr("Choose whose account it is.").to_owned());
            return;
        }
        // No rate is made up: a fixed rate chosen waits for its rate.
        if draft.fixed_pending {
            self.refuse_task(AccountField::Rate, tr("Type the fixed yearly rate.").to_owned());
            return;
        }
        match &task.which {
            None => self.confirm_new(shell, &task.draft),
            Some(Holding::Account(id)) => self.confirm_change(shell, &task, id),
        }
    }

    /// Adds the task's new account, once every decision its kind gives each plan is answered.
    fn confirm_new(&mut self, shell: &mut ShellModel, draft: &AccountDraft) {
        // Each plan is given the kind's decisions, and none is made up: the add waits for every required one.
        let missing: Vec<String> = self
            .policy_fields_of(&draft.kind)
            .map(|fields| missing_fields(fields, &Value::Object(draft.policy.clone())))
            .unwrap_or_default()
            .iter()
            .map(|f| tr_text(&f.label_key))
            .collect();
        if !missing.is_empty() {
            if let Some(task) = self.task.as_mut() {
                task.decisions_asked = true;
            }
            let why = trf(
                "Answer {fields} before adding the account: each plan is given these.",
                &[("fields", &missing.join(", "))],
            );
            self.refuse_task(AccountField::Decisions, why);
            return;
        }
        if self.put_new(shell, draft).is_some() {
            self.task = None;
        }
    }

    /// Saves the changes to account `id`, chosen in `task`, unless it was changed elsewhere since: then nothing is saved,
    /// as a backstop to the task closing when it is read so.
    fn confirm_change(&mut self, shell: &mut ShellModel, task: &AccountTask, id: &str) {
        let Some(stored) = self.accounts().iter().find(|a| a.id == id).cloned() else {
            self.refuse_task(
                AccountField::Whole,
                tr("This account is no longer in the household. Choose another, or a new one.").to_owned(),
            );
            return;
        };
        if !task.stored.as_ref().is_some_and(|was| same_settings(was, &stored)) {
            self.refuse_task(
                AccountField::Whole,
                tr("This account was changed elsewhere, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        }
        let draft = &task.draft;
        let next = AccountItem {
            name: draft.name.trim().to_owned(),
            owner: draft.owner.clone(),
            allocation: draft.allocation,
            fee: draft.fee,
            // The facts as stored when none was changed, so an account read with none is saved as it was.
            pack: if draft.pack == task.start.pack { stored.pack.clone() } else { Value::Object(draft.pack.clone()) },
            ..stored.clone()
        };
        if next == stored {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let Some(household) = self.reading.as_ref().map(|r| r.household.id.clone()) else { return };
        // Named as the task's first question will name it once it is saved.
        let after: Vec<AccountItem> =
            self.accounts().iter().map(|a| if a.id == id { next.clone() } else { a.clone() }).collect();
        let done = trf("Changed the account {name}.", &[("name", &named_apart(&after, id))]);
        let request = args(&PutAccount { household: &household, account: &next, policy: None });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_ACCOUNT, request, &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// Closes the task once the account it changes is held otherwise than when it was chosen: changed or removed
    /// elsewhere, by an undo, another screen or the automation interface. Saving it would put back what was changed
    /// there (#487 review).
    fn close_if_changed_elsewhere(&mut self) {
        let Some(task) = &self.task else { return };
        let Some(id) = task.account() else { return };
        let now = self.accounts().iter().find(|a| a.id == id);
        if let (Some(now), Some(was)) = (now, task.stored.as_ref())
            && same_settings(now, was)
        {
            return;
        }
        let said = if task.changed() {
            tr("This account was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This account was changed elsewhere, so its task was closed.")
        };
        self.said.push(said.to_owned());
        self.task = None;
        self.removal = None;
        self.removing = None;
    }

    /// A draft for a new contribution to the account shown: a recurring one runs from the start of the plan to its
    /// owner's retirement, and a one-time one is paid a year after the household's month.
    fn fresh_contribution(&self, adding: Adding) -> Option<ContributionDraft> {
        let account = self.selected()?;
        Some(match adding {
            Adding::Recurring => ContributionDraft::Recurring {
                name: String::new(),
                rule: RuleKind::Share,
                value: None,
                start: Boundary::PlanStart,
                end: Boundary::AtRetirement(account.owner.clone()),
            },
            // A one-time contribution lands on a month: the plan's start moves each time balances are recorded.
            Adding::OneTime => {
                let as_of = self.reading.as_ref().map_or(Month { year: 2000, month: 1 }, |r| r.household.as_of);
                let date = Boundary::Date(Month { year: as_of.year + 1, month: as_of.month });
                ContributionDraft::OneTime { name: String::new(), amount: None, date }
            }
            Adding::Tier => ContributionDraft::Tier { employee_percent: None, match_percent: None },
        })
    }

    /// Replaces the current scenario's policy for account `id` through `set_policy` (C2, C4); whether it was taken.
    pub(super) fn set_policy(
        &mut self,
        shell: &mut ShellModel,
        id: &str,
        policy: &AccountPolicyItem,
        done: &str,
    ) -> bool {
        let (Some(household), Some(scenario)) =
            (self.reading.as_ref().map(|r| r.household.id.clone()), shell.scenario().map(str::to_owned))
        else {
            return false;
        };
        let Ok(policy) = serde_json::to_value(policy) else { return false };
        let request = SetPolicy { household: &household, scenario: &scenario, kind: PolicyKind::Account, id, policy };
        let outcome = commit(shell, self.reading.as_ref(), SET_POLICY, args(&request), done);
        self.took_at(outcome, Place::Contributions)
    }

    fn add_contribution(&mut self, shell: &mut ShellModel) {
        let (Some(draft), Some(account)) = (self.contribution.clone(), self.selected().cloned()) else { return };
        let Some(mut policy) = self.policy(shell, &account.id).cloned() else { return };
        let done = match draft {
            ContributionDraft::Recurring { name, rule, value, start, end } => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return self.refuse_at(tr("Give the contribution a name.").to_owned(), Place::Contributions);
                }
                let Some(rule) = rule.rule(value) else {
                    let why = match rule {
                        RuleKind::Share => tr("Type the share of earnings to contribute."),
                        _ => tr("Type the yearly amount to contribute."),
                    };
                    return self.refuse_at(why.to_owned(), Place::Contributions);
                };
                let id = new_id(&name, &taken(&policy));
                let done =
                    trf("Added the contribution {name} to {account}.", &[("name", &name), ("account", &account.name)]);
                policy.contributions.push(ContributionItem { id, name, rule, start, end, rest: Map::new() });
                done
            }
            ContributionDraft::OneTime { name, amount, date } => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return self.refuse_at(tr("Give the contribution a name.").to_owned(), Place::Contributions);
                }
                let Some(amount) = amount else {
                    return self.refuse_at(tr("Type the amount to contribute.").to_owned(), Place::Contributions);
                };
                let id = new_id(&name, &taken(&policy));
                let done =
                    trf("Added the contribution {name} to {account}.", &[("name", &name), ("account", &account.name)]);
                let growth = Growth::Inflation { floor: None, cap: None };
                policy.one_time.push(OneTimeItem { id, name, amount, growth, date, rest: Map::new() });
                done
            }
            ContributionDraft::Tier { employee_percent, match_percent } => {
                let (Some(employee_percent), Some(match_percent)) = (employee_percent, match_percent) else {
                    return self
                        .refuse_at(tr("Type both shares of the matching tier.").to_owned(), Place::Contributions);
                };
                let employer = policy.employer.get_or_insert(EmployerItem {
                    fixed_percent: 0.0,
                    tiers: Vec::new(),
                    rest: Map::new(),
                });
                employer.tiers.push(MatchTierItem { employee_percent, match_percent });
                trf("Added a matching tier to {account}.", &[("account", &account.name)])
            }
        };
        if self.set_policy(shell, &account.id, &policy, &done) {
            self.contribution = None;
        }
    }

    /// Asks before a part of the account shown's contributions is removed (C5). Nothing else refers to a
    /// contribution, so the question says that nothing else changes.
    fn ask_remove_contribution(&mut self, shell: &ShellModel, part: PolicyPart) {
        let Some(account) = self.selected().cloned() else { return };
        if self.policy(shell, &account.id).is_none_or(|p| without(p, &part).is_none()) {
            return;
        }
        let name = self.part_name(shell, &account.id, &part);
        let scenarios = self.reading.as_ref().map(|r| scenario_names(&r.household)).unwrap_or_default();
        let mut removal = PendingRemoval::of(SET_POLICY, &account.id, &name, &[], &[], &scenarios);
        // Only the current scenario's contributions change: the question says which, since the others keep theirs.
        let scenario = self.scenario(shell).map_or_else(String::new, |s| s.name.clone());
        removal.changes = vec![trf(
            "Only {scenario} changes: the other scenarios keep their contributions.",
            &[("scenario", &scenario)],
        )];
        self.asked += 1;
        removal.serial = self.asked;
        self.removal = Some(removal);
        self.removing = Some(part);
        self.problem = None;
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    pub(super) fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        self.took_at(outcome, Place::Accounts)
    }

    /// [`Self::took`], said at `place`.
    fn took_at(&mut self, outcome: Result<Outcome, String>, place: Place) -> bool {
        self.place = place;
        match outcome {
            Ok(outcome) => {
                self.warnings =
                    outcome.warnings.iter().map(|w| super::common::warning_text(w, &outcome.context)).collect();
                self.said.extend(outcome.announcements());
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again, so it shows only
                // what is held.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Shows why a draft or a removal was not sent, and announces it, since nothing else does: the shell toasts only a
    /// refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.refuse_at(why, Place::Accounts);
    }

    /// [`Self::refuse`], said at `place`.
    fn refuse_at(&mut self, why: String, place: Place) {
        self.place = place;
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    fn add(&mut self, shell: &mut ShellModel) {
        let Some(draft) = self.new.clone() else { return };
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the account a name.").to_owned());
            return;
        }
        // Each scenario is given the kind's policy fields, and none is made up: the add waits for every required one.
        let policy_pack = Value::Object(draft.policy.clone());
        let asked = self.new_policy_fields().map(|fields| missing_fields(fields, &policy_pack));
        if let Some(missing) = asked.as_ref().filter(|m| !m.is_empty()) {
            let labels: Vec<String> = missing.iter().map(|f| tr_text(&f.label_key)).collect();
            let why = trf(
                "Answer {fields} before adding the account: each scenario is given these.",
                &[("fields", &labels.join(", "))],
            );
            self.policy_asked = true;
            self.refuse(why);
            return;
        }
        if let Some(id) = self.put_new(shell, &draft) {
            self.new = None;
            self.policy_asked = false;
            self.selected = Some(id);
            self.balance = None;
        }
    }

    /// Adds the account `draft` describes through `add_account`, with its kind's decisions given to every scenario when
    /// the household has one: its id, when it was added. Its name and decisions are checked by the caller.
    fn put_new(&mut self, shell: &mut ShellModel, draft: &AccountDraft) -> Option<String> {
        let policy = self.policy_fields_of(&draft.kind).map(|_| AccountPolicyItem {
            contributions: Vec::new(),
            one_time: Vec::new(),
            employer: None,
            rest: [("pack".to_owned(), Value::Object(draft.policy.clone()))].into_iter().collect(),
        });
        let reading = self.reading.as_ref()?;
        let taken: Vec<&str> = reading.household.accounts.iter().map(|a| a.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        let role = self.kind(&draft.kind).map_or(Role::Other, |k| k.role);
        let observations = draft
            .balance
            .map(|balance| ObservationItem {
                as_of: draft.as_of,
                balance,
                cost_basis: draft.cost_basis.filter(|_| role == Role::Taxable),
                source: ObservationSource::Manual,
            })
            .into_iter()
            .collect();
        let account = AccountItem {
            id: id.clone(),
            owner: draft.owner.clone(),
            name: draft.name.trim().to_owned(),
            kind: draft.kind.clone(),
            role: serde_json::to_value(role).unwrap_or(Value::Null),
            fee: draft.fee,
            allocation: draft.allocation,
            observations,
            pack: if draft.pack.is_empty() { empty_object() } else { Value::Object(draft.pack.clone()) },
            rest: Map::new(),
        };
        let household = reading.household.id.clone();
        // Named as the task's first question will name it once it is added.
        let after: Vec<AccountItem> = reading.household.accounts.iter().chain([&account]).cloned().collect();
        let done = trf("Added the account {name}.", &[("name", &named_apart(&after, &id))]);
        let request = args(&PutAccount { household: &household, account: &account, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_ACCOUNT, request, &done);
        self.took(outcome).then_some(id)
    }

    fn update(&mut self, shell: &mut ShellModel, account: AccountItem) {
        let Some(household) = self.reading.as_ref().map(|r| r.household.id.clone()) else { return };
        if self.accounts().contains(&account) {
            return;
        }
        let done = trf("Changed the account {name}.", &[("name", &account.name)]);
        let request = args(&PutAccount { household: &household, account: &account, policy: None });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_ACCOUNT, request, &done);
        self.took(outcome);
    }

    fn record(&mut self, shell: &mut ShellModel) {
        let (Some(account), Some(household)) =
            (self.selected().cloned(), self.reading.as_ref().map(|r| r.household.id.clone()))
        else {
            return;
        };
        let draft = self.balance_draft();
        let Some(balance) = draft.balance else {
            self.refuse(tr("Type the balance to record.").to_owned());
            return;
        };
        let cost_basis = draft.cost_basis.filter(|_| account.role() == Role::Taxable);
        let done = trf(
            "Recorded a balance of {amount} for {month} on {account}.",
            &[
                ("amount", &money(self.currency(), balance, Style::Full)),
                ("month", &month_text(draft.as_of)),
                ("account", &account.name),
            ],
        );
        let request =
            RecordBalance { household: &household, account: &account.id, as_of: draft.as_of, balance, cost_basis };
        let outcome = commit(shell, self.reading.as_ref(), RECORD_BALANCE, args(&request), &done);
        if self.took(outcome) {
            self.balance = None;
        }
    }

    /// Previews the removal of account `id` in the session the screen reads (the copy, in the what-if mode), so
    /// nothing changes until it is confirmed (C5).
    fn ask_remove(&mut self, id: &str) {
        let Some(reading) = &self.reading else { return };
        let name = self.holding_name(&Holding::Account(id.to_owned()));
        let request = Remove { household: &reading.household.id, id, confirm: false };
        let preview =
            retirecraft_ops::call(&reading.session, REMOVE_ACCOUNT, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal =
                    PendingRemoval::of(REMOVE_ACCOUNT, id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some(removal);
                // An account's removal: no part of the contributions waits for it.
                self.removing = None;
                self.problem = None;
            }
            Err(error) => {
                self.refuse(trf(
                    "{name} can't be removed: {message} ({code})",
                    &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    fn confirm_remove(&mut self, shell: &mut ShellModel) {
        if self.removal.as_ref().is_some_and(|r| r.op == SET_POLICY) {
            let (Some(removal), Some(part)) = (self.removal.take(), self.removing.take()) else { return };
            let Some(policy) = self.policy(shell, &removal.id).and_then(|p| without(p, &part)) else { return };
            let done = trf("Removed {name}.", &[("name", &removal.name)]);
            self.set_policy(shell, &removal.id, &policy, &done);
            return;
        }
        let (Some(removal), Some(household)) =
            (self.removal.take(), self.reading.as_ref().map(|r| r.household.id.clone()))
        else {
            return;
        };
        let done = trf("Removed the account {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), removal.op, args(&request), &done);
        if self.took(outcome) {
            if self.selected.as_deref() == Some(removal.id.as_str()) {
                self.selected = None;
            }
            // An account removed from its task closes the task: there is nothing left to change.
            if self.task.as_ref().and_then(AccountTask::account) == Some(removal.id.as_str()) {
                self.task = None;
            }
        }
    }
}

/// The policy fields a new account starts with: "no" for each required yes-or-no field, since a box shows an answer
/// whether or not one was given. A required choice starts unmade, for the person to answer: none is made up.
fn policy_defaults(fields: &FieldSet) -> Map<String, Value> {
    let mut values = pack_defaults(fields);
    values.retain(|name, _| fields.fields.iter().any(|f| &f.name == name && matches!(f.ty, FieldType::Bool)));
    values
}

/// The ids a policy's contributions have taken.
fn taken(policy: &AccountPolicyItem) -> Vec<&str> {
    policy.contributions.iter().map(|c| c.id.as_str()).chain(policy.one_time.iter().map(|c| c.id.as_str())).collect()
}

/// `policy` without `part`; `None` when it has no such part.
fn without(policy: &AccountPolicyItem, part: &PolicyPart) -> Option<AccountPolicyItem> {
    let mut next = policy.clone();
    match part {
        PolicyPart::Recurring(id) => {
            let at = next.contributions.iter().position(|c| &c.id == id)?;
            next.contributions.remove(at);
        }
        PolicyPart::OneTime(id) => {
            let at = next.one_time.iter().position(|c| &c.id == id)?;
            next.one_time.remove(at);
        }
        PolicyPart::Employer => {
            next.employer.take()?;
        }
        PolicyPart::Tier(index) => {
            let tiers = &mut next.employer.as_mut()?.tiers;
            if *index >= tiers.len() {
                return None;
            }
            tiers.remove(*index);
        }
    }
    Some(next)
}

/// The name of account `id` among `accounts`: its own, or, when another has the same name, that name with its place
/// among them, "Pot (2)", so no two items are named alike (#474).
pub(super) fn named_apart(accounts: &[AccountItem], id: &str) -> String {
    let Some(account) = accounts.iter().find(|a| a.id == id) else { return String::new() };
    let alike: Vec<&AccountItem> = accounts.iter().filter(|a| a.name == account.name).collect();
    if alike.len() < 2 {
        return account.name.clone();
    }
    let n = alike.iter().position(|a| a.id == id).map_or(1, |at| at + 1);
    trf("{name} ({n})", &[("name", &account.name), ("n", &n.to_string())])
}

/// Whether `a` and `b` hold the same of what the account task changes: name, owner, kind, how it is invested, fee and
/// the kind's facts. A balance recorded elsewhere changes none of these, so it leaves the task open (#487 re-review);
/// a change saved from the task keeps the balances as the household holds them then.
fn same_settings(a: &AccountItem, b: &AccountItem) -> bool {
    a.name == b.name
        && a.owner == b.owner
        && a.kind == b.kind
        && a.allocation == b.allocation
        && a.fee == b.fee
        && a.pack == b.pack
}
