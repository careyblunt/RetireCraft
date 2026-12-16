//! The Accounts screen's view model (docs/07 §11.2 "Accounts", §11.7 C1): balances by role or owner over time, each
//! account's recorded balances with a draft to record another, the contributions the current scenario makes with the
//! drafts that add, change and remove them, and the drafts that add, change and remove accounts. Plain Rust: no egui. The view turns what the user does into an
//! [`AccountsIntent`], and [`AccountsModel::apply`] carries it out through the shell's one command path (C4, C5).
//!
//! The screen is becoming a hub (docs/ui-style-guide.md, #471): an account is added or changed in the "Add or change an
//! account" task, which holds an [`AccountTask`] draft and changes nothing until it is confirmed, through the commands
//! the CLI and MCP use (#474). A pension income (an entitlement of the pack, such as a state pension) is added, changed
//! and removed in the same task (#461, #471 decision 2). The inline list, form and details of accounts stay under the
//! tiles until #480 removes them.

use super::balance_task::{BalanceIntent, BalanceTask};
use super::common::{
    Group, Names, Outcome, PendingRemoval, Reading, Recorded, Stamp, boundary_words, commit, new_id, people_names,
    read_household, scenario_names, stamp,
};
use super::contributions_task::{ContributionsIntent, ContributionsTask};
use super::data::{
    AccountItem, AccountPolicyItem, Allocation, Boundary, ContributionItem, ContributionRule, EmployerItem,
    EntitlementItem, EntitlementPolicyItem, EntitlementSpec, FieldSet, FieldType, Growth, HouseholdData, KindSpec,
    Kinds, MatchTierItem, ObservationItem, ObservationSource, OfHousehold, OneTimeItem, PersonRow, PolicyKind,
    PutAccount, PutEntitlement, RecordBalance, RemovalPreview, Remove, Role, ScenarioItem, SetPolicy, args,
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
use retirecraft_ops::edit::{
    ADD_ACCOUNT, ADD_ENTITLEMENT, LIST_KINDS, RECORD_BALANCE, REMOVE_ACCOUNT, REMOVE_ENTITLEMENT, UPDATE_ACCOUNT,
    UPDATE_ENTITLEMENT,
};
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
    /// In the account task: the draft is of a pension income, whose kind is one of the pack's pension-income kinds,
    /// rather than of an account (#461). Only its name, who it is paid to, its kind's facts and its decisions are
    /// asked and sent; the account's own fields are kept as they started and not used.
    pub income: bool,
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

/// What the account task's first question chooses among (docs/ui-style-guide.md §4): the household's accounts and its
/// pension incomes (the household's entitlements), so the question lists both (#461, #471 decision 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holding {
    /// An account, by its id.
    Account(String),
    /// A pension income, by its entitlement's id.
    PensionIncome(String),
}

/// A kind the account task offers a new item: one of the pack's account kinds or one of its pension-income kinds, by
/// its id (#461).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoldingKind {
    /// An account kind of the pack.
    Account(String),
    /// A pension-income kind of the pack: one of its entitlement kinds.
    PensionIncome(String),
}

/// The item the task's change was made over, as it was when it was chosen: once the household holds it otherwise, the
/// task closes, and its confirm refuses (#487 review, #461).
#[derive(Clone, Debug, PartialEq)]
enum Stored {
    /// An account.
    Account(AccountItem),
    /// A pension income, with the plan's decisions about it.
    Income(EntitlementItem, Value),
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
    /// Why a link to this task found it holding something typed and kept it, said at the top of the task, as "Record a
    /// balance" says it (#493 review).
    pub kept: Option<String>,
    /// The item as it was when it was chosen: once the household holds it otherwise, changed or removed elsewhere, the
    /// task closes, so a confirm never puts back what was changed there (#487 review).
    stored: Option<Stored>,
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
            Some(Holding::PensionIncome(_)) | None => None,
        }
    }

    /// The pension income chosen, by its entitlement's id.
    pub fn income(&self) -> Option<&str> {
        match &self.which {
            Some(Holding::PensionIncome(id)) => Some(id),
            Some(Holding::Account(_)) | None => None,
        }
    }

    /// Whether the task is of a pension income: one chosen, or a new one given a pension-income kind.
    pub fn of_income(&self) -> bool {
        match &self.which {
            Some(Holding::PensionIncome(_)) => true,
            Some(Holding::Account(_)) => false,
            None => self.draft.income,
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
    /// Ask to remove a pension income, by its entitlement's id: its preview first.
    AskRemoveIncome(String),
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
    /// The pack's pension-income kinds: its entitlement kinds.
    income_kinds: Vec<EntitlementSpec>,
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
                        self.income_kinds = kinds.entitlement_kinds;
                        self.error = None;
                    }
                    Err(error) => {
                        self.kinds = Vec::new();
                        self.income_kinds = Vec::new();
                        self.error = Some(trf(
                            "The pack's kinds could not be read: {message} ({code})",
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

    /// The household's pension incomes: its entitlements.
    pub fn incomes(&self) -> &[EntitlementItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.entitlements.as_slice())
    }

    /// The pack's pension-income kinds: its entitlement kinds.
    pub fn income_kinds(&self) -> &[EntitlementSpec] {
        &self.income_kinds
    }

    /// The pension-income kind of id `kind`.
    pub fn income_kind(&self, kind: &str) -> Option<&EntitlementSpec> {
        self.income_kinds.iter().find(|k| k.id == kind)
    }

    /// The pension-income kind's name, from the pack through the catalogue; the id for a kind the pack does not list.
    pub fn income_kind_name(&self, kind: &str) -> String {
        self.income_kind(kind).map_or_else(|| kind.to_owned(), |k| tr_text(&k.label_key))
    }

    /// The decisions a pension income of `kind` takes in each plan, when the household has a plan and the kind has any.
    pub fn income_policy_fields(&self, kind: &str) -> Option<&FieldSet> {
        let fields = &self.income_kind(kind)?.policy_fields;
        (self.has_scenarios() && !fields.fields.is_empty()).then_some(fields)
    }

    /// The plan shown, by its scenario id, as the household was last read.
    fn plan_id(&self) -> Option<&str> {
        self.stamp.as_ref().and_then(|(_, _, plan)| plan.as_deref())
    }

    /// The plan shown, as read.
    pub fn plan(&self) -> Option<&ScenarioItem> {
        let id = self.plan_id()?;
        self.reading.as_ref()?.household.scenarios.iter().find(|s| s.id == id)
    }

    /// The plan's decisions about pension income `id`, as read: an empty object when it has none.
    pub fn income_policy(&self, id: &str) -> Value {
        match (&self.reading, self.plan_id()) {
            (Some(reading), Some(plan)) => income_policy_in(&reading.household, plan, id),
            _ => empty_object(),
        }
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

    /// Why each decision of the task's item is not yet answered, by the field's name: said beside its input once a
    /// confirm was refused for it, until it is answered.
    pub fn task_alerts(&self) -> BTreeMap<String, String> {
        let Some(task) = self.task.as_ref().filter(|t| t.decisions_asked) else { return BTreeMap::new() };
        let Some(fields) = self.task_decisions(task) else { return BTreeMap::new() };
        let why = |field: &str| match (&task.which, task.of_income()) {
            (None, false) => trf("{field} needs an answer before the account can be added.", &[("field", field)]),
            (None, true) => trf("{field} needs an answer before the pension income can be added.", &[("field", field)]),
            (Some(_), _) => trf("{field} needs an answer before the changes can be saved.", &[("field", field)]),
        };
        missing_fields(fields, &Value::Object(task.draft.policy.clone()))
            .into_iter()
            .map(|f| (f.name.clone(), why(&tr_text(&f.label_key))))
            .collect()
    }

    /// The decisions the task asks: those a new account's kind gives every plan, and a pension income's, in every plan
    /// for a new one and in this plan for one chosen. An account chosen has its decisions changed in their own task.
    pub fn task_decisions(&self, task: &AccountTask) -> Option<&FieldSet> {
        match (&task.which, task.of_income()) {
            (Some(Holding::Account(_)), _) => None,
            (None, false) => self.policy_fields_of(&task.draft.kind),
            (_, true) | (Some(Holding::PensionIncome(_)), _) => self.income_policy_fields(&task.draft.kind),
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

    /// Whether the "Add or change an account" task can be done: the pack has a kind to add, or there is an account or a
    /// pension income to change (docs/ui-style-guide.md §3).
    pub fn offers_task(&self) -> bool {
        self.reading.is_some()
            && (!self.kinds.is_empty()
                || !self.income_kinds.is_empty()
                || !self.accounts().is_empty()
                || !self.incomes().is_empty())
    }

    /// The kinds the task offers a new item, each with its name from the pack (P2): the pack's account kinds, then its
    /// pension-income kinds (#461).
    pub fn task_kinds(&self) -> Vec<TaskKind> {
        let accounts = self
            .kinds
            .iter()
            .map(|k| TaskKind { key: HoldingKind::Account(k.id.clone()), name: self.kind_name(&k.id) });
        let incomes = self
            .income_kinds
            .iter()
            .map(|k| TaskKind { key: HoldingKind::PensionIncome(k.id.clone()), name: self.income_kind_name(&k.id) });
        accounts.chain(incomes).collect()
    }

    /// The names of the task's items, accounts then pension incomes, as the household holds them now.
    fn holding_names(&self) -> Vec<(Holding, String)> {
        holding_names(self.accounts(), self.incomes())
    }

    /// The items the task's first question offers, each by its name: the household's accounts, with their kind, owner
    /// and latest balance as the detail, then its pension incomes, with their kind and who they are paid to (#461). Two
    /// items of one name are told apart by their place among them, so no two choices share a name.
    pub fn task_items(&self) -> Vec<WhichItem<Holding>> {
        let currency = self.currency();
        let names = self.holding_names();
        let mut items = Vec::new();
        for account in self.accounts() {
            let name = named_apart(&names, &Holding::Account(account.id.clone()));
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
        for income in self.incomes() {
            let key = Holding::PensionIncome(income.id.clone());
            let detail = trf(
                "{kind}, paid to {owner}",
                &[("kind", &self.income_kind_name(&income.kind)), ("owner", &self.person_name(&income.owner))],
            );
            items.push(WhichItem { name: named_apart(&names, &key), key, detail });
        }
        items
    }

    /// The name the task's first question gives the item `which`, as [`Self::task_items`] does: the removal question,
    /// what is announced, the headings and the tile use it too. An item no longer held is named by a word, never its id.
    pub fn holding_name(&self, which: &Holding) -> String {
        let names = self.holding_names();
        match which {
            _ if names.iter().any(|(held, _)| held == which) => named_apart(&names, which),
            Holding::Account(_) => tr("this account").to_owned(),
            Holding::PensionIncome(_) => tr("this pension income").to_owned(),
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
            ([], 0) if self.incomes().is_empty() => TileStatus::Nothing,
            ([], n) => {
                let accounts = trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} account", "{n} accounts");
                let incomes = u64::try_from(self.incomes().len()).unwrap_or(u64::MAX);
                TileStatus::Count(match (n, incomes) {
                    (_, 0) => accounts,
                    (0, m) => trn(m, "{n} pension income", "{n} pension incomes"),
                    (_, m) => trf(
                        "{accounts} and {incomes}",
                        &[("accounts", &accounts), ("incomes", &trn(m, "{n} pension income", "{n} pension incomes"))],
                    ),
                })
            }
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
            income: false,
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
            AccountsIntent::AskRemove(id) => self.ask_remove(&Holding::Account(id)),
            AccountsIntent::AskRemoveIncome(id) => self.ask_remove(&Holding::PensionIncome(id)),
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
            // typed is not dropped, and the live region says why the task asked for is not shown afresh.
            AccountsIntent::OpenAccountTask if self.task.as_ref().is_some_and(AccountTask::changed) => {
                self.keep_account_task();
            }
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
                    kept: None,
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
            income: false,
        })
    }

    /// The draft of pension income `id`: its name, who it is paid to, its kind, its facts, and the plan's decisions
    /// about it. The account's own fields start as a new account's and are not used.
    fn income_draft(&self, id: &str) -> Option<AccountDraft> {
        let income = self.incomes().iter().find(|e| e.id == id)?;
        let mut draft = self.fresh_draft()?;
        draft.name = income.name.clone();
        draft.owner = income.owner.clone();
        draft.kind = income.kind.clone();
        draft.pack = income.pack.as_object().cloned().unwrap_or_default();
        draft.policy = self.income_policy(id).as_object().cloned().unwrap_or_default();
        draft.income = true;
        Some(draft)
    }

    /// The item `which` as the household holds it now, as the task keeps it to know whether it was changed elsewhere.
    fn stored_now(&self, which: &Holding) -> Option<Stored> {
        match which {
            Holding::Account(id) => self.accounts().iter().find(|a| &a.id == id).cloned().map(Stored::Account),
            Holding::PensionIncome(id) => {
                self.incomes().iter().find(|e| &e.id == id).map(|e| Stored::Income(e.clone(), self.income_policy(id)))
            }
        }
    }

    /// Chooses in the task the item to change, or a new one: the fields show its values, and what was typed for the one
    /// before is dropped.
    fn choose_holding(&mut self, which: Option<Holding>) {
        let draft = match &which {
            Some(Holding::Account(id)) => self.account_draft(id),
            Some(Holding::PensionIncome(id)) => self.income_draft(id),
            None => self.new_task_draft(),
        };
        let stored = which.as_ref().and_then(|which| self.stored_now(which));
        let (Some(task), Some(draft)) = (self.task.as_mut(), draft) else { return };
        self.task_serial += 1;
        *task = AccountTask {
            which,
            draft: draft.clone(),
            start: draft,
            problem: None,
            // What was typed is gone, so the note that it was kept is too.
            kept: None,
            stored,
            place: task.place.clone(),
            decisions_asked: false,
            serial: self.task_serial,
        };
        self.problem = None;
    }

    /// The task's draft changed. A new item given another kind takes that kind's own facts and decisions, starting
    /// afresh: those of the old kind would not fit it. A pension income's decisions start unmade: none is chosen for the
    /// person. An item chosen keeps its kind, and whether it is an account or a pension income.
    fn edit_task(&mut self, mut draft: AccountDraft) {
        let Some((old, chosen)) = self.task.as_ref().map(|t| (t.draft.clone(), t.which.is_some())) else { return };
        if chosen {
            draft.kind = old.kind.clone();
            draft.income = old.income;
        }
        let new_kind = old.kind != draft.kind || old.income != draft.income;
        if new_kind && draft.income {
            draft.pack = self.income_kind(&draft.kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
            draft.policy = Map::new();
            self.task_serial += 1;
        } else if new_kind {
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
            // The draft starts afresh: what was typed is gone, and with it the note that it was kept.
            task.kept = None;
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
    /// changes to the one chosen through `update_account`; adds a new pension income through `add_entitlement`, with
    /// every plan's decisions about it, or saves the changes to the one chosen through `update_entitlement` and, for
    /// its decisions in this plan, `set_policy`. These are the commands the CLI and MCP use (AGENTS.md rule 14). On
    /// success the task closes; on a refusal it stays open with its draft, and says why.
    fn confirm_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan or household is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_task(AccountField::Whole, why.to_owned());
            return;
        }
        let income = task.of_income();
        let draft = &task.draft;
        if draft.name.trim().is_empty() {
            let why = if income { tr("Give the pension income a name.") } else { tr("Give the account a name.") };
            self.refuse_task(AccountField::Name, why.to_owned());
            return;
        }
        if !self.people().iter().any(|p| p.id == draft.owner) {
            let why = if income { tr("Choose who it is paid to.") } else { tr("Choose whose account it is.") };
            self.refuse_task(AccountField::Owner, why.to_owned());
            return;
        }
        // No rate is made up: a fixed rate chosen waits for its rate.
        if !income && draft.fixed_pending {
            self.refuse_task(AccountField::Rate, tr("Type the fixed yearly rate.").to_owned());
            return;
        }
        match &task.which {
            None if income => self.confirm_new_income(shell, &task),
            None => self.confirm_new(shell, &task.draft),
            Some(Holding::Account(id)) => self.confirm_change(shell, &task, id),
            Some(Holding::PensionIncome(id)) => self.confirm_income_change(shell, &task, id),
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

    /// The labels of the decisions the task asks that its draft leaves unanswered; once there are some, each says so
    /// beside it.
    fn unanswered_decisions(&mut self, task: &AccountTask) -> Vec<String> {
        let missing: Vec<String> = self
            .task_decisions(task)
            .map(|fields| missing_fields(fields, &Value::Object(task.draft.policy.clone())))
            .unwrap_or_default()
            .iter()
            .map(|f| tr_text(&f.label_key))
            .collect();
        if !missing.is_empty()
            && let Some(open) = self.task.as_mut()
        {
            open.decisions_asked = true;
        }
        missing
    }

    /// Reads the household fresh from the shell, as a confirm must: what it saves is put onto what is held now, never
    /// onto what was read before. A household that does not read refuses the confirm.
    fn fresh(&mut self, shell: &ShellModel) -> Option<Reading> {
        match read_household(shell) {
            Ok(reading) => Some(reading),
            Err(error) => {
                let why = trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                );
                self.refuse_task(AccountField::Whole, why);
                None
            }
        }
    }

    /// Adds the task's new pension income through `add_entitlement`, once every decision its kind gives each plan is
    /// answered: none is made up.
    fn confirm_new_income(&mut self, shell: &mut ShellModel, task: &AccountTask) {
        let missing = self.unanswered_decisions(task);
        if !missing.is_empty() {
            let why = trf(
                "Answer {fields} before adding the pension income: each plan is given these.",
                &[("fields", &missing.join(", "))],
            );
            self.refuse_task(AccountField::Decisions, why);
            return;
        }
        let Some(reading) = self.fresh(shell) else { return };
        let draft = &task.draft;
        let taken: Vec<&str> = reading.household.entitlements.iter().map(|e| e.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        let income = EntitlementItem {
            id: id.clone(),
            owner: draft.owner.clone(),
            name: draft.name.trim().to_owned(),
            kind: draft.kind.clone(),
            pack: Value::Object(draft.pack.clone()),
        };
        let policy = (!reading.household.scenarios.is_empty())
            .then(|| EntitlementPolicyItem { pack: Value::Object(draft.policy.clone()) });
        // Named as the task's first question will name it once it is added.
        let after: Vec<EntitlementItem> = reading.household.entitlements.iter().chain([&income]).cloned().collect();
        let names = holding_names(&reading.household.accounts, &after);
        let done =
            trf("Added the pension income {name}.", &[("name", &named_apart(&names, &Holding::PensionIncome(id)))]);
        let household = reading.household.id.clone();
        let request = args(&PutEntitlement { household: &household, entitlement: &income, policy: policy.as_ref() });
        let outcome = commit(shell, Some(&reading), ADD_ENTITLEMENT, request, &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// Saves the changes to pension income `id`, chosen in `task`, onto it as the household holds it now: its name and
    /// facts through `update_entitlement`, then its decisions in this plan through `set_policy`. Nothing is saved once
    /// it was changed or removed elsewhere since it was chosen, as a backstop to the task closing when it is read so.
    fn confirm_income_change(&mut self, shell: &mut ShellModel, task: &AccountTask, id: &str) {
        let Some(reading) = self.fresh(shell) else { return };
        let Some(now) = reading.household.entitlements.iter().find(|e| e.id == id).cloned() else {
            self.refuse_task(
                AccountField::Whole,
                tr("This pension income is no longer in the household. Choose another, or a new one.").to_owned(),
            );
            return;
        };
        let plan = shell.scenario().map(str::to_owned);
        let policy_now =
            plan.as_deref().map_or_else(empty_object, |plan| income_policy_in(&reading.household, plan, id));
        let unchanged = match &task.stored {
            Some(Stored::Income(was, policy)) => same_income(was, &now) && *policy == policy_now,
            _ => false,
        };
        if !unchanged {
            self.refuse_task(
                AccountField::Whole,
                tr("This pension income was changed elsewhere, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        }
        let draft = &task.draft;
        let decided = draft.policy != task.start.policy;
        if decided {
            let missing = self.unanswered_decisions(task);
            if !missing.is_empty() {
                let why = trf("Answer {fields} before saving the changes.", &[("fields", &missing.join(", "))]);
                self.refuse_task(AccountField::Decisions, why);
                return;
            }
        }
        let next = EntitlementItem {
            name: draft.name.trim().to_owned(),
            // The facts as held when none was changed, so an item read with none is saved as it was.
            pack: if draft.pack == task.start.pack { now.pack.clone() } else { Value::Object(draft.pack.clone()) },
            ..now.clone()
        };
        if next == now && !decided {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        // Named as the task's first question will name it once it is saved.
        let after: Vec<EntitlementItem> =
            reading.household.entitlements.iter().map(|e| if e.id == id { next.clone() } else { e.clone() }).collect();
        let name = named_apart(&holding_names(&reading.household.accounts, &after), &Holding::PensionIncome(id.into()));
        let household = reading.household.id.clone();
        // What the first step announced as done, so a split save can take back that line, and only it: the warnings
        // it announced still stand.
        let mut saved: Option<(usize, String)> = None;
        if next != now {
            let done = trf("Changed the pension income {name}.", &[("name", &name)]);
            let request = args(&PutEntitlement { household: &household, entitlement: &next, policy: None });
            let outcome = commit(shell, Some(&reading), UPDATE_ENTITLEMENT, request, &done);
            let line = outcome.as_ref().map(|o| o.said.clone()).unwrap_or_default();
            let at = self.said.len();
            if !self.took(outcome) {
                return;
            }
            saved = Some((at, line));
            // What the task saved is no change made elsewhere: should its decisions be refused, it stays open on them.
            if let Some(open) = self.task.as_mut() {
                open.stored = Some(Stored::Income(next.clone(), policy_now.clone()));
                open.start.name.clone_from(&draft.name);
                open.start.pack.clone_from(&draft.pack);
            }
        }
        if decided && let Some(plan) = plan {
            let plan_name = reading.household.scenarios.iter().find(|s| s.id == plan).map(|s| s.name.clone());
            let plan_name = plan_name.unwrap_or_default();
            let done = trf("Changed the decisions about {name} in {plan}.", &[("name", &name), ("plan", &plan_name)]);
            let pack = EntitlementPolicyItem { pack: Value::Object(draft.policy.clone()) };
            let outcome = serde_json::to_value(pack).map_err(|error| error.to_string()).and_then(|policy| {
                let request =
                    SetPolicy { household: &household, scenario: &plan, kind: PolicyKind::Entitlement, id, policy };
                commit(shell, Some(&reading), SET_POLICY, args(&request), &done)
            });
            if let Err(reason) = outcome {
                self.took(Err(reason.clone()));
                if let Some((at, line)) = saved {
                    // Half of the change stands: said plainly, beside the decisions, in place of "Changed …".
                    if self.said.get(at) == Some(&line) {
                        self.said.remove(at);
                    }
                    self.problem = None;
                    let why = if shell.what_if() {
                        trf(
                            "The name and facts were held as a what-if edit; the decisions in {plan} were not: {reason}",
                            &[("plan", &plan_name), ("reason", &reason)],
                        )
                    } else {
                        trf(
                            "The name and facts were saved; the decisions in {plan} were not: {reason}",
                            &[("plan", &plan_name), ("reason", &reason)],
                        )
                    };
                    self.refuse_task(AccountField::Decisions, why);
                }
                return;
            }
            self.took(outcome);
        }
        self.task = None;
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
        if !matches!(&task.stored, Some(Stored::Account(was)) if same_settings(was, &stored)) {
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
        let names = holding_names(&after, self.incomes());
        let done = trf("Changed the account {name}.", &[("name", &named_apart(&names, &Holding::Account(id.into())))]);
        let request = args(&PutAccount { household: &household, account: &next, policy: None });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_ACCOUNT, request, &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// Closes the task once the item it changes is held otherwise than when it was chosen: changed or removed elsewhere,
    /// by an undo, another screen or the automation interface. Saving it would put back what was changed there (#487
    /// review). Only what the task changes counts: a balance recorded elsewhere leaves it open.
    fn close_if_changed_elsewhere(&mut self) {
        let Some(task) = &self.task else { return };
        let Some(which) = &task.which else { return };
        if let (Some(now), Some(was)) = (self.stored_now(which), task.stored.as_ref())
            && same_stored(&now, was)
        {
            return;
        }
        let said = match (which, task.changed()) {
            (Holding::Account(_), true) => {
                tr("This account was changed elsewhere, so its task was closed, and what was typed was not saved.")
            }
            (Holding::Account(_), false) => tr("This account was changed elsewhere, so its task was closed."),
            (Holding::PensionIncome(_), true) => tr(
                "This pension income was changed elsewhere, so its task was closed, and what was typed was not saved.",
            ),
            (Holding::PensionIncome(_), false) => {
                tr("This pension income was changed elsewhere, so its task was closed.")
            }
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
        let names = holding_names(&after, &reading.household.entitlements);
        let done = trf("Added the account {name}.", &[("name", &named_apart(&names, &Holding::Account(id.clone())))]);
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

    /// A link asked for this task while it holds something typed: it is kept as it is, and says why the new account
    /// asked for is not shown, in the live region and at the top of the task, as "Record a balance" and "Add or change
    /// contributions" say it.
    fn keep_account_task(&mut self) {
        let why = tr(
            "Add or change an account is still open with what was typed: save it or cancel it, then add the account.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.task.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Previews the removal of the account or pension income `which` in the session the screen reads (the copy, in the
    /// what-if mode), so nothing changes until it is confirmed (C5).
    fn ask_remove(&mut self, which: &Holding) {
        let Some(reading) = &self.reading else { return };
        let name = self.holding_name(which);
        let (op, id) = match which {
            Holding::Account(id) => (REMOVE_ACCOUNT, id.as_str()),
            Holding::PensionIncome(id) => (REMOVE_ENTITLEMENT, id.as_str()),
        };
        let request = Remove { household: &reading.household.id, id, confirm: false };
        let preview = retirecraft_ops::call(&reading.session, op, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal = PendingRemoval::of(op, id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some(removal);
                // An item's removal: no part of the contributions waits for it.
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
        let income = removal.op == REMOVE_ENTITLEMENT;
        let done = if income {
            trf("Removed the pension income {name}.", &[("name", &removal.name)])
        } else {
            trf("Removed the account {name}.", &[("name", &removal.name)])
        };
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), removal.op, args(&request), &done);
        if self.took(outcome) {
            let gone = if income { Holding::PensionIncome(removal.id) } else { Holding::Account(removal.id) };
            if let Holding::Account(id) = &gone
                && self.selected.as_ref() == Some(id)
            {
                self.selected = None;
            }
            // An item removed from its task closes the task: there is nothing left to change.
            if self.task.as_ref().is_some_and(|task| task.which.as_ref() == Some(&gone)) {
                self.task = None;
            }
        }
    }

    /// Whether the removal waiting for its confirmation is of a pension income.
    pub fn removing_income(&self) -> bool {
        self.removal.as_ref().is_some_and(|r| r.op == REMOVE_ENTITLEMENT)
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

/// The names of the account task's items: the accounts, then the pension incomes, in the household's order.
fn holding_names(accounts: &[AccountItem], incomes: &[EntitlementItem]) -> Vec<(Holding, String)> {
    let accounts = accounts.iter().map(|a| (Holding::Account(a.id.clone()), a.name.clone()));
    let incomes = incomes.iter().map(|e| (Holding::PensionIncome(e.id.clone()), e.name.clone()));
    accounts.chain(incomes).collect()
}

/// The name of item `which` among `names` ([`holding_names`]): its own, or, when another item, an account or a pension
/// income, has the same name, that name with its place among them, "Pot (2)", so no two items are named alike (#474,
/// #461).
fn named_apart(names: &[(Holding, String)], which: &Holding) -> String {
    let Some((_, name)) = names.iter().find(|(held, _)| held == which) else { return String::new() };
    let alike: Vec<&Holding> = names.iter().filter(|(_, n)| n == name).map(|(held, _)| held).collect();
    if alike.len() < 2 {
        return name.clone();
    }
    let n = alike.iter().position(|held| *held == which).map_or(1, |at| at + 1);
    trf("{name} ({n})", &[("name", name), ("n", &n.to_string())])
}

/// The plan `plan`'s decisions about pension income `id` in `household`: an empty object when it has none.
fn income_policy_in(household: &HouseholdData, plan: &str, id: &str) -> Value {
    household
        .scenarios
        .iter()
        .find(|s| s.id == plan)
        .and_then(|s| s.entitlements.get(id))
        .map_or_else(empty_object, |p| p.pack.clone())
}

/// Whether `a` and `b` hold the same of what the account task changes.
fn same_stored(a: &Stored, b: &Stored) -> bool {
    match (a, b) {
        (Stored::Account(a), Stored::Account(b)) => same_settings(a, b),
        (Stored::Income(a, policy_a), Stored::Income(b, policy_b)) => same_income(a, b) && policy_a == policy_b,
        _ => false,
    }
}

/// Whether `a` and `b` hold the same of what the account task changes of a pension income: its name and facts, with
/// who it is paid to and its kind, which it keeps.
fn same_income(a: &EntitlementItem, b: &EntitlementItem) -> bool {
    a.name == b.name && a.owner == b.owner && a.kind == b.kind && a.pack == b.pack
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

#[cfg(test)]
mod tests {
    //! The confirm's own guards for a pension income (#461): an integration test reaches the confirm only through
    //! `apply`, which reads the household first and closes the task when it changed, so these call the confirm
    //! directly, over a reading made stale by a change elsewhere.

    use super::{AccountDraft, AccountField, AccountsIntent, AccountsModel, Holding};
    use crate::shell::{Intent, ShellModel, Source};
    use retirecraft_ops::{Session, sample};
    use serde_json::json;

    /// The England sample's State Pension of Ellis.
    const SP: &str = "ellis-sp";

    /// The England sample, open in a shell of its own.
    fn shell() -> ShellModel {
        let mut shell = ShellModel::new(Session::without_store);
        shell.apply(Intent::Open(Source::Registry(sample::UK_ENGLAND_COUPLE.to_owned())));
        assert_eq!(shell.household(), Some(sample::UK_ENGLAND_COUPLE), "the sample opens");
        shell
    }

    /// A model over `shell` with its task open on the State Pension and `edit` made to its draft.
    fn task(shell: &mut ShellModel, edit: impl FnOnce(&mut AccountDraft)) -> AccountsModel {
        let mut model = AccountsModel::default();
        model.refresh(shell);
        model.apply(shell, AccountsIntent::OpenAccountTask);
        model.apply(shell, AccountsIntent::ChooseHolding(Some(Holding::PensionIncome(SP.to_owned()))));
        let mut draft = model.task().map(|t| t.draft.clone()).expect("the task is open");
        edit(&mut draft);
        model.apply(shell, AccountsIntent::EditTask(draft));
        model
    }

    /// Changes the State Pension elsewhere, through another model's task, as `edit` does to its draft.
    fn elsewhere(shell: &mut ShellModel, edit: impl FnOnce(&mut AccountDraft)) {
        let mut other = task(shell, edit);
        other.apply(shell, AccountsIntent::ConfirmTask);
        assert!(other.task().is_none(), "changed elsewhere: {:?}", other.task().map(|t| &t.problem));
    }

    /// The State Pension as the shell holds it, read afresh: its name and the plan's decisions about it.
    fn held(shell: &ShellModel) -> (Option<String>, serde_json::Value) {
        let mut model = AccountsModel::default();
        model.refresh(shell);
        let name = model.incomes().iter().find(|e| e.id == SP).map(|e| e.name.clone());
        (name, model.income_policy(SP))
    }

    /// The field the task's last confirm was refused for.
    fn refused(model: &AccountsModel) -> Option<AccountField> {
        model.task().and_then(|t| t.problem.as_ref().map(|(field, _)| *field))
    }

    #[test]
    fn the_confirm_refuses_once_the_plan_changed_and_saves_nothing() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        let plan = shell.scenario().map(str::to_owned);
        let other = model.reading().and_then(|r| r.household.scenarios.iter().find(|s| Some(&s.id) != plan.as_ref()));
        let other = other.map(|s| s.id.clone()).expect("a second plan");
        shell.apply(Intent::SelectScenario(other));
        model.confirm_task(&mut shell);
        let why = model.task().and_then(|t| t.problem.clone());
        assert!(
            why.as_ref()
                .is_some_and(|(field, why)| *field == AccountField::Whole && why.starts_with("The plan changed")),
            "the confirm refuses, saying the plan changed: {why:?}"
        );
        assert_eq!(held(&shell).0.as_deref(), Some("Ellis State Pension"), "and saves nothing");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_renamed_elsewhere_read_afresh_and_the_rename_stands() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        elsewhere(&mut shell, |d| d.name = "Renamed elsewhere".to_owned());
        // The model's reading is stale: only a fresh one shows the rename.
        model.confirm_task(&mut shell);
        assert_eq!(refused(&model), Some(AccountField::Whole), "the confirm refuses");
        assert_eq!(held(&shell).0.as_deref(), Some("Renamed elsewhere"), "and the rename stands");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_whose_decisions_in_the_plan_changed_elsewhere() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        elsewhere(&mut shell, |d| {
            d.policy.insert("uprating".to_owned(), json!("none"));
        });
        model.confirm_task(&mut shell);
        assert_eq!(refused(&model), Some(AccountField::Whole), "the confirm refuses");
        let (name, policy) = held(&shell);
        assert_eq!(name.as_deref(), Some("Ellis State Pension"), "the name typed is not saved");
        assert_eq!(policy.get("uprating"), Some(&json!("none")), "and the decision made elsewhere stands");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_removed_elsewhere() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        let mut other = AccountsModel::default();
        other.refresh(&shell);
        other.apply(&mut shell, AccountsIntent::AskRemoveIncome(SP.to_owned()));
        other.apply(&mut shell, AccountsIntent::ConfirmRemove);
        assert_eq!(held(&shell).0, None, "removed elsewhere");
        model.confirm_task(&mut shell);
        assert_eq!(refused(&model), Some(AccountField::Whole), "the confirm refuses");
        assert_eq!(held(&shell).0, None, "and puts nothing back");
    }
}
