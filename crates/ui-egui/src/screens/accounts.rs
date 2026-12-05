//! The Accounts screen's view model (docs/07 §11.2 "Accounts", §11.7 C1): balances by role or owner over time, each
//! account's recorded balances with a draft to record another, the contributions the current scenario makes, and the
//! drafts that add, change and remove accounts. Plain Rust: no egui. The view turns what the user does into an
//! [`AccountsIntent`], and [`AccountsModel::apply`] carries it out through the shell's one command path (C4, C5).

use super::common::{
    Group, Outcome, PendingRemoval, Reading, Recorded, Stamp, boundary_text, commit, new_id, people_names,
    read_household, scenario_names, stamp,
};
use super::data::{
    AccountItem, Allocation, ContributionRule, KindSpec, Kinds, ObservationItem, ObservationSource, OfHousehold,
    PutAccount, RecordBalance, RemovalPreview, Remove, Role, args, empty_object,
};
use super::fields::pack_defaults;
use crate::format::{money, month_text};
use crate::i18n::{tr, tr_text, trf};
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_money::Style;
use retirecraft_ops::edit::{ADD_ACCOUNT, LIST_KINDS, RECORD_BALANCE, REMOVE_ACCOUNT, UPDATE_ACCOUNT};
use serde_json::{Map, Value};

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
    /// The warnings the last change carried.
    warnings: Vec<String>,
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

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[String] {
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
        let reading = self.reading.as_ref()?;
        let scenario = reading.household.scenarios.iter().find(|s| Some(s.id.as_str()) == shell.scenario())?;
        let people = people_names(&reading.household);
        let currency = reading.household.currency.as_str();
        let mut lines = Vec::new();
        if let Some(policy) = scenario.accounts.get(id) {
            for c in &policy.contributions {
                let amount = match &c.rule {
                    ContributionRule::PercentOfEarnings { percent } => trf(
                        "{percent}% of earnings a year",
                        &[("percent", &((percent * 1000.0).round() / 10.0).to_string())],
                    ),
                    ContributionRule::FlatAmount { amount } => trf(
                        "{amount} a year, in today's money",
                        &[("amount", &money(currency, *amount, Style::NoMinor))],
                    ),
                    ContributionRule::PackMaximum => tr("the most the rules allow each year").to_owned(),
                };
                let what = trf(
                    "{amount}, from {start} to {end}",
                    &[
                        ("amount", &amount),
                        ("start", &boundary_text(&c.start, &people)),
                        ("end", &boundary_text(&c.end, &people)),
                    ],
                );
                lines.push(ContributionLine { name: c.name.clone(), what });
            }
            for c in &policy.one_time {
                let what = trf(
                    "{amount} once, in today's money, at {date}",
                    &[
                        ("amount", &money(currency, c.amount, Style::NoMinor)),
                        ("date", &boundary_text(&c.date, &people)),
                    ],
                );
                lines.push(ContributionLine { name: c.name.clone(), what });
            }
            if let Some(employer) = &policy.employer {
                let what = trf(
                    "{percent}% of earnings, and {tiers} matching tiers",
                    &[
                        ("percent", &((employer.fixed_percent * 1000.0).round() / 10.0).to_string()),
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
                    self.problem = None;
                    // The fields show the new account's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            AccountsIntent::Group(grouping) => self.grouping = grouping,
            AccountsIntent::OpenAdd => {
                self.new = self.fresh_draft();
                self.problem = None;
            }
            AccountsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            AccountsIntent::EditNew(mut draft) => {
                // A new kind brings its own facts: those of the old one would not fit it.
                if self.new.as_ref().is_some_and(|old| old.kind != draft.kind) {
                    draft.pack = self.kind(&draft.kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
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
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                let context = super::common::warning_context(self.reading.as_ref());
                self.warnings = outcome.warnings.iter().map(|w| super::common::warning_text(w, &context)).collect();
                self.said.extend(outcome.announcements(&context));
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
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    fn add(&mut self, shell: &mut ShellModel) {
        let (Some(draft), Some(reading)) = (self.new.clone(), self.reading.as_ref()) else { return };
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the account a name.").to_owned());
            return;
        }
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
        let request = args(&PutAccount { household: &household, account: &account });
        let outcome = commit(shell, Some(reading), ADD_ACCOUNT, request, &done);
        if self.took(outcome) {
            self.new = None;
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
        let request = args(&PutAccount { household: &household, account: &account });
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
