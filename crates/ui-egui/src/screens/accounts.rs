//! The Accounts screen's view model (docs/07 §11.2 "Accounts", §11.7 C1): balances by role or owner over time, each
//! account's recorded balances with a draft to record another, the contributions the current scenario makes with the
//! drafts that add, change and remove them, and the drafts that add, change and remove accounts. Plain Rust: no egui. The view turns what the user does into an
//! [`AccountsIntent`], and [`AccountsModel::apply`] carries it out through the shell's one command path (C4, C5).

use super::common::{
    Group, Names, Outcome, PendingRemoval, Reading, Recorded, Stamp, boundary_words, commit, new_id, people_names,
    read_household, scenario_names, stamp,
};
use super::data::{
    AccountItem, AccountPolicyItem, Allocation, Boundary, ContributionItem, ContributionRule, EmployerItem, FieldSet,
    FieldType, Growth, KindSpec, Kinds, MatchTierItem, ObservationItem, ObservationSource, OfHousehold, OneTimeItem,
    PolicyKind, PutAccount, RecordBalance, RemovalPreview, Remove, Role, ScenarioItem, SetPolicy, args, empty_object,
};
use super::fields::{missing_fields, pack_defaults};
use crate::format::{money, month_text, rate_trimmed};
use crate::i18n::{tr, tr_text, trf};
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
    problem: Option<String>,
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
    said: Vec<String>,
    /// Moves on each time the household is read again or an edit is refused, so the fields show the values in force.
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
}

impl AccountsModel {
    /// Reads the household again when the shell has changed since it was last read: another household or scenario, an
    /// edit, an undo or a redo, or a what-if edit.
    pub fn refresh(&mut self, shell: &ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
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
        let draft = self.new.as_ref()?;
        let fields = &self.kind(&draft.kind)?.policy_fields;
        (self.has_scenarios() && !fields.fields.is_empty()).then_some(fields)
    }

    /// Why each policy field of the new account is not yet answered, by the field's name: said beside its input once
    /// an add was refused for it, until it is answered.
    pub fn policy_alerts(&self) -> BTreeMap<String, String> {
        let (Some(draft), Some(fields)) = (self.new.as_ref(), self.new_policy_fields()) else { return BTreeMap::new() };
        if !self.policy_asked {
            return BTreeMap::new();
        }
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
    fn scenario(&self, shell: &ShellModel) -> Option<&ScenarioItem> {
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
        }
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
    fn set_policy(&mut self, shell: &mut ShellModel, id: &str, policy: &AccountPolicyItem, done: &str) -> bool {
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
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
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
        let (Some(draft), Some(reading)) = (self.new.clone(), self.reading.as_ref()) else { return };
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
        let policy = asked.is_some().then(|| AccountPolicyItem {
            contributions: Vec::new(),
            one_time: Vec::new(),
            employer: None,
            rest: [("pack".to_owned(), policy_pack)].into_iter().collect(),
        });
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
        let done = trf("Added the account {name}.", &[("name", &account.name)]);
        let request = args(&PutAccount { household: &household, account: &account, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_ACCOUNT, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.policy_asked = false;
            self.selected = Some(id);
            self.balance = None;
        }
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
        let name = reading.household.accounts.iter().find(|a| a.id == id).map_or(id, |a| a.name.as_str()).to_owned();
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
        if self.took(outcome) && self.selected.as_deref() == Some(removal.id.as_str()) {
            self.selected = None;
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
