//! The Home and debts hub's "Add or change a debt" task (docs/ui-style-guide.md §4, docs/07 §11.2 "Home and debts",
//! #478): its draft, which changes nothing until it is confirmed, and its confirm, through the commands the CLI and MCP
//! use (`add_liability`, `update_liability`; AGENTS.md rule 14). Removing the debt chosen uses the screen's own
//! `remove_liability` preview, and its schedule is the screen's `debt_schedule` reading. Plain Rust: no egui. The view
//! is in [`super::debt_task_view`].

use super::common::{commit, new_id, owners_of, read_household};
use super::data::{DebtItem, DebtKind, DebtObservation, PutDebt, RateStep, Repayment, args};
use super::home_debts::{HomeDebtsModel, Item, RepaymentKind, Schedule};
use super::home_debts_tasks::{owners_hold, told_apart};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::{money, month_text};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::shell::ShellModel;
use crate::shell::results::Month;
use retirecraft_money::Style;
use retirecraft_ops::facts::{ADD_LIABILITY, UPDATE_LIABILITY};
use serde_json::Map;

/// A later rate of a debt, as the task holds it: from a month on, at a yearly rate. Both start empty for one added in
/// the task: none is made up.
#[derive(Clone, Debug, PartialEq)]
pub struct StepDraft {
    /// What its fields keep what is typed under, so removing one never moves what was typed into another.
    pub key: u64,
    /// The month it applies from.
    pub from: Option<Month>,
    /// The yearly rate, as a fraction.
    pub rate: Option<f64>,
}

/// A debt as the task holds it: every field the task asks, for a new debt or one chosen. What is required starts empty
/// for a new debt, so nothing is made up (#478).
#[derive(Clone, Debug, PartialEq)]
pub struct DebtTaskDraft {
    /// Its name.
    pub name: String,
    /// What it is, once chosen.
    pub kind: Option<DebtKind>,
    /// Its owners and their shares, which sum to 1.
    pub owners: Vec<(String, f64)>,
    /// What is owed, for a new debt: recorded with it. A debt chosen records its balances in their own task (#479), so
    /// its draft holds none.
    pub balance: Option<f64>,
    /// The month of that balance, which its first rate applies from.
    pub as_of: Month,
    /// The yearly interest rate from the start, as a fraction.
    pub rate: Option<f64>,
    /// Its later rates, each from its month on: advanced.
    pub steps: Vec<StepDraft>,
    /// How it is repaid, once chosen.
    pub repayment: Option<RepaymentKind>,
    /// The monthly payment, for a fixed payment.
    pub monthly: Option<f64>,
    /// The month it ends, for a term or interest only.
    pub ends: Option<Month>,
    /// The property it is secured on.
    pub secured_on: Option<String>,
}

/// Which field of the debt task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebtField {
    /// The name.
    Name,
    /// What kind of debt it is.
    Kind,
    /// Who owes it, and their shares.
    Owners,
    /// The balance owed, for a new debt.
    Balance,
    /// The yearly interest rate from the start.
    Rate,
    /// How it is repaid.
    Repayment,
    /// The monthly payment.
    Monthly,
    /// The month it ends.
    Ends,
    /// The month a later rate applies from, by its key.
    StepFrom(u64),
    /// The yearly rate of a later rate, by its key.
    StepRate(u64),
    /// The task as a whole: the debt chosen, or the plan, household or what-if mode it was opened in.
    Whole,
}

/// The "Add or change a debt" task (docs/ui-style-guide.md §4, #478): which debt it changes, or a new one, and the draft
/// of its fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct DebtTask {
    /// The debt it changes, by its id; `None` for a new one.
    pub which: Option<String>,
    /// The fields as the task holds them.
    pub draft: DebtTaskDraft,
    /// The fields as they were when the debt was chosen: what the draft is compared with to know whether anything was
    /// changed.
    start: DebtTaskDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(DebtField, String)>,
    /// Why opening another task found this one open with something typed and kept it, said at the top of the task.
    pub kept: Option<String>,
    /// The debt chosen as it was stored when it was chosen: once the household holds it otherwise in what the task
    /// changes, it was changed or removed elsewhere, as by Undo, and the task closes rather than undo that change.
    stored: Option<DebtItem>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
    /// Moves on each time the draft starts afresh, when a debt is chosen: what was typed into the fields belongs to the
    /// draft it replaced.
    serial: u64,
    /// The key the next later rate added is given.
    next_key: u64,
    /// The owners were preset by the task, to every person in equal shares, as a new mortgage's are: a kind other than a
    /// mortgage clears them again, while owners the user picked are kept whatever the kind (lead, #495).
    owners_preset: bool,
}

impl DebtTask {
    /// Whether the draft differs from the debt chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the debt chosen, or from where a new one starts: for a draft edited in the pass that
    /// is not yet the task's.
    pub fn differs(&self, draft: &DebtTaskDraft) -> bool {
        *draft != self.start
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Why the task must close, now that the shell is at `now`: the line to say, or `None` while it still belongs here.
    pub(super) fn closes(&self, now: &TaskPlace) -> Option<&'static str> {
        self.place.closes(now, self.changed())
    }

    /// Why the task must close now that the household holds `now` as the debt chosen, `None` for none: the line to say
    /// once it was changed or removed elsewhere, or `None` while it is as it was chosen, or for a new debt.
    pub(super) fn changed_elsewhere(&self, now: Option<&DebtItem>) -> Option<&'static str> {
        if self.which.is_none() || self.holds_as_chosen(now) {
            return None;
        }
        Some(if self.changed() {
            tr("This debt was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This debt was changed elsewhere, so its task was closed.")
        })
    }

    /// Whether `now`, the debt chosen as the household holds it, still holds what the task was started from in all the
    /// task changes ([`same_settings`]).
    fn holds_as_chosen(&self, now: Option<&DebtItem>) -> bool {
        matches!((self.stored.as_ref(), now), (Some(was), Some(now)) if same_settings(was, now))
    }
}

/// Whether `a` and `b` hold the same of what the debt task changes: name, kind, owners, rates, repayment and the
/// property it is secured on. A balance recorded elsewhere changes none of these, so it leaves the task open, and a
/// change saved from the task keeps the balances as the household holds them then (#489 review).
fn same_settings(a: &DebtItem, b: &DebtItem) -> bool {
    a.name == b.name
        && a.kind == b.kind
        && a.owners == b.owners
        && a.rate == b.rate
        && a.repayment == b.repayment
        && a.secured_on == b.secured_on
}

/// The kind of a repayment.
pub(super) fn repayment_kind(repayment: &Repayment) -> RepaymentKind {
    match repayment {
        Repayment::Payment { .. } => RepaymentKind::Payment,
        Repayment::Term { .. } => RepaymentKind::Term,
        Repayment::InterestOnly { .. } => RepaymentKind::InterestOnly,
    }
}

/// The months a debt's draft is checked against: its latest balance's, which it can't end before, and its first rate's,
/// which a later rate starts after.
#[derive(Clone, Copy)]
struct Since {
    balance: Option<Month>,
    first: Month,
}

/// The first problem with `draft`, the field it is about and why, in the order the fields are asked; `new` for a new
/// debt, which also needs its balance; `rates` when the rates are typed, so a debt chosen whose rates the task leaves as
/// they are is not held back by rates it did not type (#495 review).
fn draft_problem(
    draft: &DebtTaskDraft,
    new: bool,
    rates: bool,
    since: Since,
    people: &[String],
) -> Option<(DebtField, String)> {
    let first = since.first;
    let said = |field: DebtField, why: &str| Some((field, why.to_owned()));
    if draft.name.trim().is_empty() {
        return said(DebtField::Name, tr("Give the debt a name."));
    }
    if draft.kind.is_none() {
        return said(DebtField::Kind, tr("Choose what kind of debt it is."));
    }
    if draft.owners.is_empty() {
        return said(DebtField::Owners, tr("Choose who owes the debt."));
    }
    if !owners_hold(&draft.owners, people) {
        return said(
            DebtField::Owners,
            tr("Each owner must be a person of the household, and their shares must add up to 100%."),
        );
    }
    if new && draft.balance.is_none() {
        return said(DebtField::Balance, tr("Type the balance owed."));
    }
    // A debt chosen that has no rate keeps none until one is typed; a later rate needs a first one to follow.
    if rates && draft.rate.is_none() && (new || !draft.steps.is_empty()) {
        return said(DebtField::Rate, tr("Type the yearly interest rate."));
    }
    match draft.repayment {
        None => return said(DebtField::Repayment, tr("Choose how the debt is repaid.")),
        Some(RepaymentKind::Payment) if draft.monthly.is_none() => {
            return said(DebtField::Monthly, tr("Type the monthly payment."));
        }
        Some(RepaymentKind::Term | RepaymentKind::InterestOnly) => match (draft.ends, since.balance) {
            (None, _) => return said(DebtField::Ends, tr("Choose the month it ends.")),
            // The schedule could not be worked out: it is said here, where it can be put right.
            (Some(ends), Some(balance)) if ends < balance => {
                return Some((
                    DebtField::Ends,
                    trf("It can't end before {month}, the month of its balance.", &[("month", &month_text(balance))]),
                ));
            }
            _ => {}
        },
        _ => {}
    }
    if !rates {
        return None;
    }
    let mut taken = vec![first];
    for step in &draft.steps {
        let Some(from) = step.from else {
            return said(DebtField::StepFrom(step.key), tr("Choose the month this rate starts."));
        };
        if from <= first {
            return Some((
                DebtField::StepFrom(step.key),
                trf(
                    "A later rate starts after {month}, when the first applies from.",
                    &[("month", &month_text(first))],
                ),
            ));
        }
        if taken.contains(&from) {
            return Some((
                DebtField::StepFrom(step.key),
                trf("Another rate already starts in {month}: pick another month.", &[("month", &month_text(from))]),
            ));
        }
        taken.push(from);
        if step.rate.is_none() {
            return said(DebtField::StepRate(step.key), tr("Type this rate."));
        }
    }
    None
}

/// The rate steps `draft` makes, its first from `first`, in the order they apply.
fn steps_of(draft: &DebtTaskDraft, first: Month) -> Vec<RateStep> {
    let mut steps: Vec<RateStep> =
        draft.rate.map(|rate| RateStep { from: first, annual_rate: rate }).into_iter().collect();
    for step in &draft.steps {
        if let (Some(from), Some(rate)) = (step.from, step.rate) {
            steps.push(RateStep { from, annual_rate: rate });
        }
    }
    steps.sort_by_key(|s| s.from);
    steps
}

/// The repayment `draft` makes, once it is complete.
fn repayment_of(draft: &DebtTaskDraft) -> Option<Repayment> {
    match draft.repayment? {
        RepaymentKind::Payment => draft.monthly.map(|monthly| Repayment::Payment { monthly }),
        RepaymentKind::Term => draft.ends.map(|ends| Repayment::Term { ends }),
        RepaymentKind::InterestOnly => draft.ends.map(|ends| Repayment::InterestOnly { ends }),
    }
}

impl HomeDebtsModel {
    /// The "Add or change a debt" task, while it is open.
    pub fn debt_task(&self) -> Option<&DebtTask> {
        self.debt_task.as_ref()
    }

    /// The status of the "Add or change a debt" tile (docs/ui-style-guide.md §3): how many debts there are, or that it
    /// needs attention while a debt has no schedule, since its payments and interest can't then be worked out.
    pub fn debt_tile_status(&self) -> TileStatus {
        let debts = self.debts();
        let unscheduled = debts.iter().filter(|d| !matches!(self.schedule(&d.id), Some(Schedule::Ready(_)))).count();
        match (debts.len(), unscheduled) {
            (0, _) => TileStatus::Nothing,
            (_, 0) => TileStatus::Count(trn(count(debts.len()), "{n} debt", "{n} debts")),
            (_, n) => TileStatus::Attention(trn(count(n), "{n} debt has no schedule", "{n} debts have no schedule")),
        }
    }

    /// The debts the task's first question offers, each by its name with its kind and latest balance as the detail.
    /// Two of one name are told apart by their place among them, "(2)" and so on, so no two choices share a name.
    pub fn debt_items(&self) -> Vec<WhichItem<String>> {
        let currency = self.currency();
        let debts = self.debts();
        let named: Vec<(&str, &str)> = debts.iter().map(|d| (d.id.as_str(), d.name.as_str())).collect();
        let mut items = Vec::new();
        for debt in debts {
            let balance = match debt.latest() {
                Some(o) => trf(
                    "{amount} owed at {month}",
                    &[("amount", &money(currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let detail =
                trf("{kind}, {balance}", &[("kind", HomeDebtsModel::debt_kind_name(debt.kind)), ("balance", &balance)]);
            items.push(WhichItem { key: debt.id.clone(), name: told_apart(&named, &debt.id), detail });
        }
        items
    }

    /// The name the task's first question gives debt `id`, as [`Self::debt_items`] does.
    pub fn debt_item_name(&self, id: &str) -> String {
        let named: Vec<(&str, &str)> = self.debts().iter().map(|d| (d.id.as_str(), d.name.as_str())).collect();
        told_apart(&named, id)
    }

    /// The name debt `id` is to have once it is named `name` among `debts`, told apart from the others as the first
    /// question tells them: for a debt added or renamed, said in the live region as it will be listed.
    fn debt_name_once(debts: &[DebtItem], id: &str, name: &str) -> String {
        let mut named: Vec<(&str, &str)> =
            debts.iter().map(|d| (d.id.as_str(), if d.id == id { name } else { d.name.as_str() })).collect();
        if !named.iter().any(|(at, _)| *at == id) {
            named.push((id, name));
        }
        told_apart(&named, id)
    }

    /// The debt chosen in the task, as it is stored.
    pub fn task_debt(&self) -> Option<&DebtItem> {
        let id = self.debt_task.as_ref()?.which.as_deref()?;
        self.debts().iter().find(|d| d.id == id)
    }

    /// Where a new debt starts in the task: no name, kind, balance, rate or repayment, none being made up; owed by the
    /// household's one person, or with two by no one yet, since a debt other than a mortgage is normally one person's
    /// (lead, #495); its balance's month the household's. None while no household is read.
    fn new_debt_draft(&self) -> Option<DebtTaskDraft> {
        self.reading.as_ref()?;
        Some(DebtTaskDraft {
            name: String::new(),
            kind: None,
            owners: self.only_person().map(|one| vec![(one, 1.0)]).unwrap_or_default(),
            balance: None,
            as_of: self.as_of(),
            rate: None,
            steps: Vec::new(),
            repayment: None,
            monthly: None,
            ends: None,
            secured_on: None,
        })
    }

    /// The draft of debt `id`: its values as they are, with no balance, and its later rates keyed from 1; and the key
    /// the next later rate takes.
    fn debt_draft(&self, id: &str) -> Option<(DebtTaskDraft, u64)> {
        let debt = self.debts().iter().find(|d| d.id == id)?;
        let mut rates = debt.rate.clone();
        rates.sort_by_key(|s| s.from);
        let mut next_key = 0;
        let steps = rates
            .iter()
            .skip(1)
            .map(|s| {
                next_key += 1;
                StepDraft { key: next_key, from: Some(s.from), rate: Some(s.annual_rate) }
            })
            .collect();
        let (monthly, ends) = match &debt.repayment {
            Repayment::Payment { monthly } => (Some(*monthly), None),
            Repayment::Term { ends } | Repayment::InterestOnly { ends } => (None, Some(*ends)),
        };
        let draft = DebtTaskDraft {
            name: debt.name.clone(),
            kind: Some(debt.kind),
            owners: debt.owners.clone(),
            balance: None,
            as_of: self.as_of(),
            rate: rates.first().map(|s| s.annual_rate),
            steps,
            repayment: Some(repayment_kind(&debt.repayment)),
            monthly,
            ends,
            secured_on: debt.secured_on.clone(),
        };
        Some((draft, next_key))
    }

    /// The month the first rate of the task's debt applies from: a new debt's balance month; a debt chosen, its first
    /// rate's, or with none its latest balance's, or the household's month.
    fn first_rate_month(task: &DebtTask, now: Option<&DebtItem>) -> Month {
        match now {
            None => task.draft.as_of,
            Some(debt) => debt
                .rate
                .iter()
                .map(|s| s.from)
                .min()
                .or_else(|| debt.latest().map(|o| o.as_of))
                .unwrap_or(task.draft.as_of),
        }
    }

    /// The task on debt `which`, or on a new one, belonging to `place`.
    fn debt_task_on(&mut self, which: Option<String>, place: TaskPlace) -> Option<DebtTask> {
        let (draft, next_key) = match &which {
            Some(id) => self.debt_draft(id)?,
            None => (self.new_debt_draft()?, 0),
        };
        let stored = which.as_ref().and_then(|id| self.debts().iter().find(|d| &d.id == id).cloned());
        self.task_serial += 1;
        Some(DebtTask {
            which,
            draft: draft.clone(),
            start: draft,
            problem: None,
            kept: None,
            stored,
            place,
            serial: self.task_serial,
            next_key,
            owners_preset: false,
        })
    }

    /// Opens the task on a new debt. A task with something typed is kept when it is asked for again: what was typed is
    /// not dropped. One task is open at a time: the property task with something typed is kept, and says why the debt
    /// task did not open; with nothing typed it gives way.
    pub(super) fn open_debt_task(&mut self) {
        if self.debt_task.as_ref().is_some_and(DebtTask::changed) {
            return;
        }
        if self.property_task.as_ref().is_some_and(super::home_debts_tasks::PropertyTask::changed) {
            let why = tr(
                "Add or change a property is still open with what was typed: save the property or cancel it, then add the debt.",
            );
            self.keep_property_task(why);
            return;
        }
        let place = self.shell_at.clone();
        let Some(task) = self.debt_task_on(None, place) else { return };
        self.debt_task = Some(task);
        self.property_task = None;
        self.problem = None;
    }

    /// The debt task with something typed is kept over a request for the property task, and says why, in the live
    /// region and at the top of the task.
    pub(super) fn keep_debt_task(&mut self) {
        let why = tr(
            "Add or change a debt is still open with what was typed: save the debt or cancel it, then add the property.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.debt_task.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Chooses in the task the debt to change, or a new one: the fields show its values, and what was typed for the one
    /// before is dropped, with the note that it was kept.
    pub(super) fn choose_debt(&mut self, which: Option<String>) {
        let Some(place) = self.debt_task.as_ref().map(|t| t.place.clone()) else { return };
        if which.as_ref().is_some_and(|id| !self.debts().iter().any(|d| &d.id == id)) {
            return;
        }
        if let Some(task) = self.debt_task_on(which, place) {
            self.debt_task = Some(task);
            self.problem = None;
        }
    }

    /// The task's draft changed. The user is answering, so what was said about the draft before no longer stands.
    pub(super) fn edit_debt_task(&mut self, mut draft: DebtTaskDraft) {
        let everyone = self.reading.as_ref().map(|r| owners_of(None, &r.household)).unwrap_or_default();
        let Some(task) = self.debt_task.as_mut() else { return };
        if task.draft != draft {
            task.problem = None;
        }
        let owners_typed = draft.owners != task.draft.owners;
        if owners_typed {
            // The user picked the owners: they are kept whatever the kind.
            task.owners_preset = false;
        } else if task.which.is_none() && draft.kind != task.draft.kind {
            // A new mortgage is owed by every person in equal shares, unless the owners were picked; a new debt of
            // another kind is one person's, so a preset made for a mortgage is cleared (lead, #495).
            let mortgage = draft.kind == Some(DebtKind::Mortgage);
            if mortgage && draft.owners.is_empty() && everyone.len() > 1 {
                draft.owners = everyone;
                task.owners_preset = true;
            } else if !mortgage && task.owners_preset {
                draft.owners = Vec::new();
                task.owners_preset = false;
            }
        }
        task.draft = draft;
    }

    /// Adds a later rate to the draft, with no month or rate: none is made up.
    pub(super) fn add_debt_step(&mut self) {
        let Some(task) = self.debt_task.as_mut() else { return };
        task.next_key += 1;
        task.draft.steps.push(StepDraft { key: task.next_key, from: None, rate: None });
        task.problem = None;
    }

    /// Takes the later rate keyed `key` off the draft, and what was said beside it.
    pub(super) fn remove_debt_step(&mut self, key: u64) {
        let Some(task) = self.debt_task.as_mut() else { return };
        task.draft.steps.retain(|s| s.key != key);
        if matches!(task.problem, Some((DebtField::StepFrom(k) | DebtField::StepRate(k), _)) if k == key) {
            task.problem = None;
        }
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_debt_task(&mut self, field: DebtField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.debt_task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new debt through `add_liability`, its balance recorded with it, or saves the changes
    /// to the one chosen through `update_liability` (AGENTS.md rule 14). The household is read afresh from the shell,
    /// and only what the task changes is put on it, so nothing changed elsewhere is put back (#492 review). On success
    /// the task closes; on a refusal it stays open with its draft, and says why beside the field it is about.
    pub(super) fn confirm_debt_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.debt_task.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_debt_task(DebtField::Whole, why.to_owned());
        }
        // Read from the shell as it is now, not as this screen last read it: the guard is for a change the screen has
        // not yet read.
        let fresh = match read_household(shell) {
            Ok(fresh) => fresh,
            Err(error) => {
                let why = trf(
                    "The household could not be read, so nothing was saved: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                );
                return self.refuse_debt_task(DebtField::Whole, why);
            }
        };
        let household = &fresh.household;
        let people: Vec<String> = household.people.iter().map(|p| p.id.clone()).collect();
        let now = task.which.as_ref().map(|id| household.liabilities.iter().find(|d| &d.id == id).cloned());
        // A backstop to the task closing when it is read so: a debt changed or removed elsewhere since it was chosen is
        // not overwritten.
        if let Some(now) = &now
            && !task.holds_as_chosen(now.as_ref())
        {
            let why = tr(
                "This debt was changed elsewhere since it was chosen, so nothing was saved. Close the task and open it again.",
            );
            return self.refuse_debt_task(DebtField::Whole, why.to_owned());
        }
        let now = now.flatten();
        let first = Self::first_rate_month(&task, now.as_ref());
        let balance = match &now {
            None => Some(task.draft.as_of),
            Some(debt) => debt.latest().map(|o| o.as_of),
        };
        // A new debt's rates are all typed; a debt chosen keeps its own unless the task changes them.
        let rates_typed = now.is_none() || task.draft.rate != task.start.rate || task.draft.steps != task.start.steps;
        if let Some((field, why)) =
            draft_problem(&task.draft, now.is_none(), rates_typed, Since { balance, first }, &people)
        {
            return self.refuse_debt_task(field, why);
        }
        let draft = &task.draft;
        let (Some(kind), Some(repayment)) = (draft.kind, repayment_of(draft)) else { return };
        let name = draft.name.trim().to_owned();
        let Some(now) = now else {
            let (_, planned) = household.planned_ids();
            let mut taken: Vec<&str> = household.liabilities.iter().map(|d| d.id.as_str()).collect();
            taken.extend(planned.iter().map(String::as_str));
            let id = new_id(&name, &taken);
            let debt = DebtItem {
                id: id.clone(),
                name,
                kind,
                owners: draft.owners.clone(),
                observations: draft
                    .balance
                    .map(|balance| DebtObservation { as_of: draft.as_of, balance })
                    .into_iter()
                    .collect(),
                rate: steps_of(draft, first),
                repayment,
                secured_on: draft.secured_on.clone(),
                rest: Map::new(),
            };
            let done = trf(
                "Added the debt {name}.",
                &[("name", &Self::debt_name_once(&household.liabilities, &id, &debt.name))],
            );
            let request = args(&PutDebt { household: &household.id, liability: &debt });
            let outcome = commit(shell, Some(&fresh), ADD_LIABILITY, request, &done);
            if self.took(outcome) {
                self.debt_task = None;
                self.selected = Some(Item::Debt(id));
                self.amount = None;
            }
            return;
        };
        // Only what the task changes is put on the debt as it is now: its balances, and anything it does not name, stay.
        let next = DebtItem {
            name,
            kind,
            owners: draft.owners.clone(),
            rate: if rates_typed { steps_of(draft, first) } else { now.rate.clone() },
            repayment,
            secured_on: draft.secured_on.clone(),
            ..now.clone()
        };
        if next == now {
            self.debt_task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf(
            "Changed the debt {name}.",
            &[("name", &Self::debt_name_once(&household.liabilities, &now.id, &next.name))],
        );
        let request = args(&PutDebt { household: &household.id, liability: &next });
        let outcome = commit(shell, Some(&fresh), UPDATE_LIABILITY, request, &done);
        if self.took(outcome) {
            self.debt_task = None;
        }
    }
}

/// A count as the plural rules take it.
fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The confirm's guards, which the task closing on a refresh stands in front of: [`HomeDebtsModel::apply`] reads the
/// shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::home_debts::HomeDebtsIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample with a debt added, kept in a data folder, and a screen's model read over it with
    /// the task open on the debt and its name typed.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, HomeDebtsModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let debt = json!({
            "household": id,
            "liability": {
                "id": "loan", "name": "Car loan", "kind": "Loan", "owners": [["ellis", 1.0]],
                "observations": [{ "as_of": { "year": 2026, "month": 4 }, "balance": 9000.0 }],
                "rate": [{ "from": { "year": 2026, "month": 4 }, "annual_rate": 0.06 }],
                "repayment": { "Payment": { "monthly": 300.0 } },
                "secured_on": null,
            },
        });
        shell.command(ADD_LIABILITY, debt)?;
        let mut model = HomeDebtsModel::default();
        model.refresh(&mut shell);
        model.apply(&mut shell, HomeDebtsIntent::OpenDebtTask);
        model.apply(&mut shell, HomeDebtsIntent::ChooseDebt(Some("loan".to_owned())));
        let mut draft = model.debt_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.name = "Renamed loan".to_owned();
        model.apply(&mut shell, HomeDebtsIntent::EditDebtTask(draft));
        Ok((dir, shell, model))
    }

    /// The debt `id` as the shell holds it now.
    fn held(shell: &ShellModel, id: &str) -> Option<DebtItem> {
        read_household(shell).ok()?.household.liabilities.into_iter().find(|d| d.id == id)
    }

    #[test]
    fn a_confirm_after_the_plan_changed_unread_is_refused_and_nothing_is_saved() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let before = held(&shell, "loan");
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_debt_task(&mut shell);
        let problem = model.debt_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((DebtField::Whole, why)) if why.contains("What-if")),
            "the place guard refuses: {problem:?}"
        );
        assert!(shell.what_if_edits().is_empty(), "nothing is held in the what-if copy");
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(held(&shell, "loan"), before, "nor saved");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_debt_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let mut changed = serde_json::to_value(held(&shell, "loan").ok_or("the loan")?)?;
        // Another screen, the CLI or Undo makes it owed by both, in equal shares.
        let people: Vec<String> = read_household(&shell)?.household.people.iter().map(|p| p.id.clone()).collect();
        changed["owners"] = json!(people.iter().map(|p| json!([p, 0.5])).collect::<Vec<_>>());
        shell.command(UPDATE_LIABILITY, json!({ "household": sample::UK_ENGLAND_COUPLE, "liability": changed }))?;
        let after = held(&shell, "loan");
        model.confirm_debt_task(&mut shell);
        let problem = model.debt_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((DebtField::Whole, why)) if why.contains("changed elsewhere")),
            "the backstop refuses: {problem:?}"
        );
        assert_eq!(held(&shell, "loan"), after, "and the change made elsewhere stands");
        Ok(())
    }

    /// Each setting the task changes, as another screen, the CLI or Undo could change it on the loan.
    type Change = Box<dyn Fn(&mut serde_json::Value, &[String])>;

    /// Each setting the task changes, as another screen, the CLI or Undo could change it on the loan, given the
    /// household's people.
    fn settings_changed_elsewhere() -> Vec<(&'static str, Change)> {
        vec![
            ("name", Box::new(|d, _| d["name"] = json!("Car loan from the bank"))),
            ("kind", Box::new(|d, _| d["kind"] = json!("Other"))),
            (
                "owners",
                Box::new(|d, people| d["owners"] = json!(people.iter().map(|p| json!([p, 0.5])).collect::<Vec<_>>())),
            ),
            ("rates", Box::new(|d, _| d["rate"][0]["annual_rate"] = json!(0.07))),
            ("repayment", Box::new(|d, _| d["repayment"] = json!({ "Payment": { "monthly": 350.0 } }))),
            ("secured on", Box::new(|d, _| d["secured_on"] = json!("house"))),
        ]
    }

    #[test]
    fn each_setting_changed_elsewhere_closes_the_task_and_the_confirm_refuses_to_undo_it() -> Got<()> {
        for (setting, change) in settings_changed_elsewhere() {
            let (_dir, mut shell, mut model) = typed_task()?;
            let household = read_household(&shell)?.household;
            let people: Vec<String> = household.people.iter().map(|p| p.id.clone()).collect();
            let house = json!({
                "id": "house", "name": "House", "usage": "Other", "owners": [[people.first().ok_or("a person")?, 1.0]],
                "observations": [{ "as_of": { "year": 2026, "month": 4 }, "value": 300000.0 }],
                "cost_basis": null, "growth": { "Inflation": { "floor": null, "cap": null } }, "pack": {},
            });
            shell.command(
                retirecraft_ops::facts::ADD_PROPERTY,
                json!({ "household": sample::UK_ENGLAND_COUPLE, "property": house }),
            )?;
            let mut debt = serde_json::to_value(held(&shell, "loan").ok_or("the loan")?)?;
            change(&mut debt, &people);
            shell.command(UPDATE_LIABILITY, json!({ "household": sample::UK_ENGLAND_COUPLE, "liability": debt }))?;
            let after = held(&shell, "loan");
            assert_ne!(after, None, "{setting}: the change is made");
            // Unread, the confirm's backstop refuses.
            model.confirm_debt_task(&mut shell);
            let problem = model.debt_task().and_then(|t| t.problem.clone());
            assert!(
                matches!(&problem, Some((DebtField::Whole, why)) if why.contains("changed elsewhere")),
                "{setting}: the backstop refuses: {problem:?}"
            );
            assert_eq!(held(&shell, "loan"), after, "{setting}: the change made elsewhere stands");
            // Read, the task closes and says so.
            model.refresh(&mut shell);
            assert!(model.debt_task().is_none(), "{setting}: the task closes once the change is read");
        }
        Ok(())
    }

    #[test]
    fn a_balance_recorded_elsewhere_leaves_the_task_open_once_read() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let record = json!({
            "household": sample::UK_ENGLAND_COUPLE, "liability": "loan",
            "as_of": { "year": 2027, "month": 4 }, "balance": 6000.0,
        });
        shell.command(retirecraft_ops::facts::RECORD_DEBT_BALANCE, record)?;
        model.refresh(&mut shell);
        let task = model.debt_task().ok_or("the task stays open")?;
        assert_eq!(task.draft.name, "Renamed loan", "with what was typed");
        Ok(())
    }

    #[test]
    fn a_confirm_after_a_balance_recorded_unread_saves_the_change_and_keeps_that_balance() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let record = json!({
            "household": sample::UK_ENGLAND_COUPLE, "liability": "loan",
            "as_of": { "year": 2027, "month": 4 }, "balance": 6000.0,
        });
        shell.command(retirecraft_ops::facts::RECORD_DEBT_BALANCE, record)?;
        model.confirm_debt_task(&mut shell);
        assert!(model.debt_task().is_none(), "the change is saved: {:?}", model.debt_task().map(|t| &t.problem));
        let saved = held(&shell, "loan").ok_or("the loan")?;
        assert_eq!(saved.name, "Renamed loan");
        assert!(saved.observations.len() > 1, "the balance recorded since the screen read it is kept: {saved:?}");
        Ok(())
    }
}
