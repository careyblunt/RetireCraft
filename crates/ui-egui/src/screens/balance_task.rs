//! The Accounts hub's "Record a balance" task (docs/ui-style-guide.md §4, #475): which account, then the month and the
//! balance, and a taxable account's cost basis, recorded through `record_balance`, the command the CLI and MCP use
//! (AGENTS.md rule 14). One account per confirm (#471, decision 5). Plain Rust: no egui.
//!
//! The task belongs to the household, the plan and the what-if mode it was opened in ([`TaskPlace`]), and to the account
//! chosen: once that account is removed elsewhere the task closes and says so. Any other change to it, a new name or a
//! balance recorded elsewhere, leaves the task open, and its list of balances shows the change.

use super::accounts::{AccountsIntent, AccountsModel, Holding};
use super::common::commit;
use super::data::{AccountItem, RecordBalance, Role, args};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf, trn};
use crate::shell::ShellModel;
use crate::shell::results::Month;
use retirecraft_money::Style;
use retirecraft_ops::edit::RECORD_BALANCE;

/// What the task's fields hold: each starts empty, so nothing is recorded that was not typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BalanceEntry {
    /// The month the balance is for.
    pub as_of: Option<Month>,
    /// The balance.
    pub balance: Option<f64>,
    /// The cost basis, for a taxable account.
    pub cost_basis: Option<f64>,
}

/// Which part of the task a problem is about, so it is said beside it (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceField {
    /// The first question: which account.
    Account,
    /// The month.
    Month,
    /// The balance.
    Balance,
    /// The task as a whole: the household, the plan or the what-if mode changed, or there is no account.
    Whole,
}

/// The "Record a balance" task: the account chosen and what is typed for it. Nothing reaches the household until it is
/// confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct BalanceTask {
    /// The account chosen, by its id; `None` until one is. A household of one account starts on it.
    pub account: Option<String>,
    /// What the fields hold.
    pub entry: BalanceEntry,
    /// Why the last confirm was refused, each beside the part it is about.
    pub problems: Vec<(BalanceField, String)>,
    /// Why a link to the account task found this task open and kept it, said at the top of the task (#491 review).
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time the fields start afresh: opened, or another account chosen.
    serial: u64,
}

impl BalanceTask {
    /// Whether anything was typed: the fields start empty, so choosing an account is not typing.
    pub fn changed(&self) -> bool {
        self.entry != BalanceEntry::default()
    }

    /// Whether `entry` holds anything typed: for an entry edited in the pass that is not yet the task's.
    pub fn differs(entry: &BalanceEntry) -> bool {
        *entry != BalanceEntry::default()
    }

    /// Moves on each time the fields start afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Why the last confirm was refused about `field`.
    pub fn problem(&self, field: BalanceField) -> Option<&str> {
        self.problems.iter().find(|(f, _)| *f == field).map(|(_, why)| why.as_str())
    }
}

/// Something the user asked of the "Record a balance" task.
#[derive(Clone, Debug, PartialEq)]
pub enum BalanceIntent {
    /// Open the task: on the household's one account, or with none chosen.
    Open,
    /// Choose the account, by its id: the fields start afresh.
    Choose(String),
    /// What the fields hold changed.
    Edit(BalanceEntry),
    /// Record the balance.
    Confirm,
    /// Close the task, dropping what was typed.
    Close,
}

impl AccountsModel {
    /// The "Record a balance" task, while it is open.
    pub fn balance_task(&self) -> Option<&BalanceTask> {
        self.balance_task.as_ref()
    }

    /// The choices of the task's first question: each account by its name, told apart by "(2)" as everywhere it is
    /// named, with its latest balance as the detail. There is no new one.
    pub fn balance_items(&self) -> Vec<WhichItem<String>> {
        let currency = self.currency();
        self.accounts()
            .iter()
            .map(|account| {
                let detail = match account.latest() {
                    Some(o) => trf(
                        "{amount} at {month}",
                        &[("amount", &money(currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                    ),
                    None => tr("no balance recorded").to_owned(),
                };
                WhichItem {
                    key: account.id.clone(),
                    name: self.holding_name(&Holding::Account(account.id.clone())),
                    detail,
                }
            })
            .collect()
    }

    /// The account the task has chosen, as the household holds it now.
    pub fn balance_account(&self) -> Option<&AccountItem> {
        let id = self.balance_task.as_ref()?.account.as_deref()?;
        self.accounts().iter().find(|a| a.id == id)
    }

    /// The status of the "Record a balance" tile (docs/ui-style-guide.md §3): how many balances are recorded across
    /// the accounts, "Nothing yet", or, with no account, what it needs first.
    pub fn balance_tile_status(&self) -> TileStatus {
        if self.accounts().is_empty() {
            return TileStatus::Needs(tr("Needs an account first").to_owned());
        }
        let recorded: usize = self.accounts().iter().map(|a| a.observations.len()).sum();
        match recorded {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(
                u64::try_from(n).unwrap_or(u64::MAX),
                "{n} balance recorded",
                "{n} balances recorded",
            )),
        }
    }

    /// Carries out what the user asked of the task.
    pub(super) fn apply_balance(&mut self, shell: &mut ShellModel, intent: BalanceIntent) {
        match intent {
            // A task with something typed is kept when it is asked for again: what was typed is not dropped.
            BalanceIntent::Open if self.balance_task.as_ref().is_some_and(BalanceTask::changed) => {}
            BalanceIntent::Open => {
                if self.reading().is_none() {
                    return;
                }
                // One account is the only one it can be; with more, none is chosen for the user.
                let account = match self.accounts() {
                    [only] => Some(only.id.clone()),
                    _ => None,
                };
                self.balance_serial += 1;
                self.balance_task = Some(BalanceTask {
                    account,
                    entry: BalanceEntry::default(),
                    problems: Vec::new(),
                    kept: None,
                    place: TaskPlace::of(shell),
                    serial: self.balance_serial,
                });
                // What was said of an edit before belongs to the hub, not to this task.
                self.problem = None;
            }
            BalanceIntent::Choose(id) => {
                if !self.accounts().iter().any(|a| a.id == id) {
                    return;
                }
                self.balance_serial += 1;
                let serial = self.balance_serial;
                if let Some(task) = self.balance_task.as_mut() {
                    task.account = Some(id);
                    task.entry = BalanceEntry::default();
                    task.problems.clear();
                    // What was typed is gone, so the note that it was kept is too.
                    task.kept = None;
                    task.serial = serial;
                }
            }
            BalanceIntent::Edit(entry) => {
                if let Some(task) = self.balance_task.as_mut() {
                    // What was said about a part no longer stands once it is answered.
                    if entry.as_of.is_some() {
                        task.problems.retain(|(f, _)| *f != BalanceField::Month);
                    }
                    if entry.balance.is_some() {
                        task.problems.retain(|(f, _)| *f != BalanceField::Balance);
                    }
                    task.entry = entry;
                }
            }
            BalanceIntent::Confirm => self.confirm_balance(shell),
            BalanceIntent::Close => {
                self.balance_task = None;
                self.problem = None;
            }
        }
    }

    /// Records the task's balance through `record_balance`. A month that already has a balance is given the new one in
    /// its place, as the command does. On success the task closes; on a refusal it stays open with what was typed, and
    /// says why beside each part.
    fn confirm_balance(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.balance_task.clone() else { return };
        // A second guard: nothing typed in one plan or household is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_balance(vec![(BalanceField::Whole, why.to_owned())]);
        }
        if self.accounts().is_empty() {
            // Only where an account can be added is the user told to add one (#491 re-review).
            let why = if self.offers_task() {
                tr("The household has no account yet, so no balance can be recorded. Add an account first.")
            } else {
                tr(
                    "The household has no account, and the pack offers no kind of account, so no balance can be recorded.",
                )
            };
            return self.refuse_balance(vec![(BalanceField::Whole, why.to_owned())]);
        }
        let account = self.balance_account().cloned();
        let mut problems = Vec::new();
        if account.is_none() {
            problems.push((BalanceField::Account, tr("Choose the account to record a balance on.").to_owned()));
        }
        if task.entry.as_of.is_none() {
            problems.push((BalanceField::Month, tr("Choose the month of the balance.").to_owned()));
        }
        if task.entry.balance.is_none() {
            problems.push((BalanceField::Balance, tr("Type the balance to record.").to_owned()));
        }
        let (Some(account), Some(as_of), Some(balance), true) =
            (account, task.entry.as_of, task.entry.balance, problems.is_empty())
        else {
            return self.refuse_balance(problems);
        };
        let Some(household) = self.reading().map(|r| r.household.id.clone()) else { return };
        let taxable = account.role() == Role::Taxable;
        let cost_basis = task.entry.cost_basis.filter(|_| taxable);
        let (amount, month) = (money(self.currency(), balance, Style::Full), month_text(as_of));
        let name = self.holding_name(&Holding::Account(account.id.clone()));
        let done = if account.observations.iter().any(|o| o.as_of == as_of) {
            trf(
                "Replaced the balance for {month} on {account} with {amount}.",
                &[("month", &month), ("account", &name), ("amount", &amount)],
            )
        } else {
            trf(
                "Recorded a balance of {amount} for {month} on {account}.",
                &[("amount", &amount), ("month", &month), ("account", &name)],
            )
        };
        // A cost basis typed for an account that no longer takes one, its kind changed elsewhere, is not sent: the
        // command would refuse the whole balance. Said, not dropped silently (rule 15).
        let done = if task.entry.cost_basis.is_some() && !taxable {
            trf(
                "{done} The cost basis typed was not recorded: {account} no longer takes one.",
                &[("done", &done), ("account", &name)],
            )
        } else {
            done
        };
        let request = RecordBalance { household: &household, account: &account.id, as_of, balance, cost_basis };
        let outcome = commit(shell, self.reading(), RECORD_BALANCE, args(&request), &done);
        if self.took(outcome) {
            self.balance_task = None;
        }
    }

    /// Refuses the task's confirm: says each problem beside its part, and announces them, since nothing else does.
    fn refuse_balance(&mut self, problems: Vec<(BalanceField, String)>) {
        self.said.extend(problems.iter().map(|(_, why)| why.clone()));
        if let Some(task) = self.balance_task.as_mut() {
            task.problems = problems;
        }
    }

    /// A link asked for the account task while this one holds something typed: this one is kept, and says why the
    /// account task did not open, in the live region and at the top of the task (#491 review).
    pub(super) fn keep_balance_task(&mut self) {
        let why = tr(
            "Record a balance is still open with what was typed: record the balance or cancel it, then add the account.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.balance_task.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Closes the task once the household, the plan or the what-if mode it belongs to is another, as
    /// [`AccountsModel::refresh`] reads it at `here`.
    pub(super) fn close_balance_task_moved(&mut self, here: &TaskPlace) {
        if let Some(said) = self.balance_task.as_ref().and_then(|task| task.place.closes(here, task.changed())) {
            self.said.push(said.to_owned());
            self.balance_task = None;
        }
    }

    /// Closes the task once the account it chose is no longer in the household: removed elsewhere, by an undo, another
    /// screen or the automation interface. Any other change leaves it open.
    pub(super) fn close_balance_task_if_gone(&mut self) {
        let Some(task) = &self.balance_task else { return };
        let Some(id) = task.account.as_deref() else { return };
        if self.accounts().iter().any(|a| a.id == id) {
            return;
        }
        let said = if task.changed() {
            tr("This account was removed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This account was removed elsewhere, so its task was closed.")
        };
        self.said.push(said.to_owned());
        self.balance_task = None;
    }
}

impl From<BalanceIntent> for AccountsIntent {
    fn from(intent: BalanceIntent) -> Self {
        AccountsIntent::Balance(intent)
    }
}
