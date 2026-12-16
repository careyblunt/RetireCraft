//! The Accounts hub's "Add or change contributions" task (docs/ui-style-guide.md §4, docs/07 §11.2, #476): which
//! account in the plan shown, then that plan's contributions to it, its recurring and one-time contributions and its
//! employer's with the matching tiers, all held as one draft. Items are added and removed in the draft; nothing reaches
//! the household until the task is confirmed, which runs one `set_policy` for that account in that plan (AGENTS.md
//! rule 14, #471 decision 6). Plain Rust: no egui.
//!
//! A new item starts with no name, no amount, no month and no rate: none is made up, and the confirm refuses beside
//! each field left empty. The task belongs to the plan it was opened in ([`TaskPlace`]), to the account chosen and to
//! that plan's contributions to it as they were when it was chosen: once the account is removed, or its contributions
//! in the plan are changed elsewhere, the task closes and says so. A change elsewhere to anything else, such as a
//! balance recorded, leaves it open.

use super::accounts::{AccountsModel, RuleKind};
use super::common::new_id;
use super::data::{
    AccountItem, AccountPolicyItem, Boundary, ContributionItem, ContributionRule, EmployerItem, Growth, MatchTierItem,
    OneTimeItem,
};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::i18n::{tr, trf, trn};
use crate::shell::ShellModel;
use serde_json::Map;

/// A recurring contribution, as the task's draft holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct RecurringDraft {
    /// What the view keys its fields by: it stays with the item while others are added or removed.
    key: u64,
    /// The contribution as stored, for one the plan already makes: its id, and what the task does not change.
    stored: Option<ContributionItem>,
    /// Its name.
    pub name: String,
    /// How its amount is worked out.
    pub rule: RuleKind,
    /// The share of earnings or the yearly amount, as the rule takes; `None` until typed.
    pub value: Option<f64>,
    /// When it starts; `None` while a kind of date that needs a value waits for it.
    pub start: Option<Boundary>,
    /// When it ends; `None` while a kind of date that needs a value waits for it.
    pub end: Option<Boundary>,
}

impl RecurringDraft {
    /// What the view keys its fields by.
    pub fn key(&self) -> u64 {
        self.key
    }
}

/// A one-time contribution, as the task's draft holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct OneTimeDraft {
    /// What the view keys its fields by.
    key: u64,
    /// The contribution as stored, for one the plan already makes.
    stored: Option<OneTimeItem>,
    /// Its name.
    pub name: String,
    /// The amount, in today's money; `None` until typed.
    pub amount: Option<f64>,
    /// When it is paid; `None` until a month or another date is given.
    pub date: Option<Boundary>,
}

impl OneTimeDraft {
    /// What the view keys its fields by.
    pub fn key(&self) -> u64 {
        self.key
    }
}

/// A tier of the employer's matching, as the task's draft holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TierDraft {
    /// What the view keys its fields by.
    key: u64,
    /// The slice of earnings the employee pays in, as a fraction; `None` until typed.
    pub employee: Option<f64>,
    /// The share of that slice the employer matches, as a fraction; `None` until typed.
    pub matched: Option<f64>,
}

impl TierDraft {
    /// What the view keys its fields by.
    pub fn key(&self) -> u64 {
        self.key
    }
}

/// The employer's contributions, as the task's draft holds them.
#[derive(Clone, Debug, PartialEq)]
pub struct EmployerDraft {
    /// The share of earnings paid whatever the employee pays; `None` until typed.
    pub share: Option<f64>,
    /// The matching tiers.
    pub tiers: Vec<TierDraft>,
    /// What the task does not change, kept as it came.
    rest: Map<String, serde_json::Value>,
}

/// The plan's contributions to one account, as the task's draft holds them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContributionsDraft {
    /// The recurring contributions.
    pub recurring: Vec<RecurringDraft>,
    /// The one-time contributions.
    pub one_time: Vec<OneTimeDraft>,
    /// The employer's contributions, if the plan has any.
    pub employer: Option<EmployerDraft>,
}

/// A kind of item the task adds to its draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContributionKind {
    /// A recurring contribution.
    Recurring,
    /// A one-time contribution.
    OneTime,
    /// The employer's contributions, with no tier yet.
    Employer,
    /// A tier of the employer's matching.
    Tier,
}

/// An item of the draft, to remove from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftPart {
    /// A recurring contribution, by its key.
    Recurring(u64),
    /// A one-time contribution, by its key.
    OneTime(u64),
    /// The employer's contributions, with every tier.
    Employer,
    /// A matching tier, by its key.
    Tier(u64),
}

/// Which field of the task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContributionField {
    /// A recurring contribution's name, by the item's key.
    RecurringName(u64),
    /// A recurring contribution's share of earnings or yearly amount.
    RecurringValue(u64),
    /// When a recurring contribution starts.
    RecurringStart(u64),
    /// When a recurring contribution ends.
    RecurringEnd(u64),
    /// A one-time contribution's name.
    OneTimeName(u64),
    /// A one-time contribution's amount.
    OneTimeAmount(u64),
    /// When a one-time contribution is paid.
    OneTimeDate(u64),
    /// The employer's share of earnings.
    EmployerShare,
    /// A matching tier's share the employee pays, by the tier's key.
    TierEmployee(u64),
    /// A matching tier's share the employer matches.
    TierMatch(u64),
    /// The task as a whole: the plan, the household or the account.
    Whole,
}

/// The "Add or change contributions" task: the account chosen, and the draft of the plan's contributions to it.
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionsTask {
    /// The account chosen, by its id; `None` while the household has no account.
    pub which: Option<String>,
    /// The contributions as the task holds them.
    pub draft: ContributionsDraft,
    /// The contributions as they were when the account was chosen: what the draft is compared with.
    start: ContributionsDraft,
    /// The plan's policy for the account as it was when it was chosen: once the plan holds it otherwise, the task
    /// closes, so a confirm never puts back what was changed elsewhere. `None` when the plan has none for it.
    stored: Option<AccountPolicyItem>,
    /// Why the last confirm was refused, each beside its field.
    pub problems: Vec<(ContributionField, String)>,
    /// Why a link to the account task found this task open and kept it, said at the top of the task.
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time the draft starts afresh: opened, or another account chosen.
    serial: u64,
    /// The next key to give an item added to the draft.
    next_key: u64,
}

impl ContributionsTask {
    /// Whether the draft differs from the contributions as they were when the account was chosen.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from them: for a draft edited in the pass that is not yet the task's.
    pub fn differs(&self, draft: &ContributionsDraft) -> bool {
        *draft != self.start
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Whether the plan holds contributions for the account chosen: without, nothing can be saved.
    pub fn has_policy(&self) -> bool {
        self.stored.is_some()
    }

    /// Whether a contribution the plan makes to the account chosen changes each year otherwise than the task sets a new
    /// one to, which the task keeps but does not show: a share of earnings with a yearly step-up, or an amount whose
    /// growth is not prices alone (a fixed rate, prices held between limits, or flat). The task says so outside its "About contributions" fold, so it is not hidden (rule
    /// 15).
    pub fn rises_otherwise(&self) -> bool {
        let by_prices = |growth: &Growth| matches!(growth, Growth::Inflation { floor: None, cap: None });
        self.stored.as_ref().is_some_and(|policy| {
            policy.contributions.iter().any(|c| match &c.rule {
                ContributionRule::PercentOfEarnings { step_up, .. } => step_up.is_some(),
                ContributionRule::FlatAmount { growth, .. } => !by_prices(growth),
                ContributionRule::PackMaximum => false,
            }) || policy.one_time.iter().any(|c| !by_prices(&c.growth))
        })
    }

    /// The problem said beside `field`, after a refused confirm.
    pub fn problem(&self, field: ContributionField) -> Option<&str> {
        self.problems.iter().find(|(f, _)| *f == field).map(|(_, why)| why.as_str())
    }
}

/// Something the user asked of the "Add or change contributions" task.
#[derive(Clone, Debug, PartialEq)]
pub enum ContributionsIntent {
    /// Open the task, on the household's first account.
    Open,
    /// Choose the account, by its id: the fields show the plan's contributions to it.
    Choose(String),
    /// The draft changed.
    Edit(ContributionsDraft),
    /// Add an item of a kind to the draft.
    Add(ContributionKind),
    /// Remove an item from the draft.
    Remove(DraftPart),
    /// Save the draft with one `set_policy`.
    Confirm,
    /// Close the task, dropping its draft.
    Close,
}

/// The draft of `policy`: each item as it is stored, keyed from `next`, which moves on past the keys given.
fn draft_of(policy: &AccountPolicyItem, next: &mut u64) -> ContributionsDraft {
    let mut key = || {
        *next += 1;
        *next
    };
    let recurring = policy
        .contributions
        .iter()
        .map(|c| {
            let (rule, value) = match &c.rule {
                ContributionRule::PercentOfEarnings { percent, .. } => (RuleKind::Share, Some(*percent)),
                ContributionRule::FlatAmount { amount, .. } => (RuleKind::Amount, Some(*amount)),
                ContributionRule::PackMaximum => (RuleKind::Most, None),
            };
            RecurringDraft {
                key: key(),
                stored: Some(c.clone()),
                name: c.name.clone(),
                rule,
                value,
                start: Some(c.start.clone()),
                end: Some(c.end.clone()),
            }
        })
        .collect();
    let one_time = policy
        .one_time
        .iter()
        .map(|c| OneTimeDraft {
            key: key(),
            stored: Some(c.clone()),
            name: c.name.clone(),
            amount: Some(c.amount),
            date: Some(c.date.clone()),
        })
        .collect();
    let employer = policy.employer.as_ref().map(|e| EmployerDraft {
        share: Some(e.fixed_percent),
        tiers: e
            .tiers
            .iter()
            .map(|t| TierDraft { key: key(), employee: Some(t.employee_percent), matched: Some(t.match_percent) })
            .collect(),
        rest: e.rest.clone(),
    });
    ContributionsDraft { recurring, one_time, employer }
}

/// The problems with `draft`, each beside its field, in the order the fields are drawn: every name, amount, month and
/// rate that a new item, or a kind switched to, still waits for.
fn problems(draft: &ContributionsDraft) -> Vec<(ContributionField, String)> {
    let mut found = Vec::new();
    for c in &draft.recurring {
        if c.name.trim().is_empty() {
            found.push((ContributionField::RecurringName(c.key), tr("Give the contribution a name.").to_owned()));
        }
        if c.rule != RuleKind::Most && c.value.is_none() {
            let why = match c.rule {
                RuleKind::Share => tr("Type the share of earnings to contribute."),
                _ => tr("Type the yearly amount to contribute."),
            };
            found.push((ContributionField::RecurringValue(c.key), why.to_owned()));
        }
        if c.start.is_none() {
            found.push((ContributionField::RecurringStart(c.key), tr("Type when the contribution starts.").to_owned()));
        }
        if c.end.is_none() {
            found.push((ContributionField::RecurringEnd(c.key), tr("Type when the contribution ends.").to_owned()));
        }
    }
    for c in &draft.one_time {
        if c.name.trim().is_empty() {
            found.push((ContributionField::OneTimeName(c.key), tr("Give the contribution a name.").to_owned()));
        }
        if c.amount.is_none() {
            found.push((ContributionField::OneTimeAmount(c.key), tr("Type the amount to contribute.").to_owned()));
        }
        if c.date.is_none() {
            found.push((ContributionField::OneTimeDate(c.key), tr("Type when the contribution is paid.").to_owned()));
        }
    }
    if let Some(employer) = &draft.employer {
        if employer.share.is_none() {
            let why = tr("Type the employer's share of earnings, or remove the employer's contributions.");
            found.push((ContributionField::EmployerShare, why.to_owned()));
        }
        for (at, tier) in employer.tiers.iter().enumerate() {
            if tier.employee.is_none() {
                let why =
                    trf("Type the share of earnings the employee pays in tier {n}.", &[("n", &(at + 1).to_string())]);
                found.push((ContributionField::TierEmployee(tier.key), why));
            }
            if tier.matched.is_none() {
                let why = trf("Type the share the employer matches in tier {n}.", &[("n", &(at + 1).to_string())]);
                found.push((ContributionField::TierMatch(tier.key), why));
            }
        }
    }
    found
}

/// The policy `draft` makes of `stored`, the plan's policy as it is now: what the task does not change kept as it is,
/// each new item given an id of its own. `None` while a field still waits for a value.
fn policy_of(draft: &ContributionsDraft, stored: &AccountPolicyItem) -> Option<AccountPolicyItem> {
    let mut taken: Vec<String> = draft
        .recurring
        .iter()
        .filter_map(|c| c.stored.as_ref().map(|s| s.id.clone()))
        .chain(draft.one_time.iter().filter_map(|c| c.stored.as_ref().map(|s| s.id.clone())))
        .collect();
    let mut id_for = |name: &str, stored: Option<&str>| match stored {
        Some(id) => id.to_owned(),
        None => {
            let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
            let id = new_id(name, &refs);
            taken.push(id.clone());
            id
        }
    };
    let mut contributions = Vec::new();
    for c in &draft.recurring {
        let name = c.name.trim().to_owned();
        // A change of value keeps what else the rule holds: a share's yearly rise, an amount's growth.
        let rule = match (c.stored.as_ref().map(|s| &s.rule), c.rule, c.value) {
            (_, RuleKind::Most, _) => ContributionRule::PackMaximum,
            (Some(ContributionRule::PercentOfEarnings { step_up, .. }), RuleKind::Share, Some(percent)) => {
                ContributionRule::PercentOfEarnings { percent, step_up: step_up.clone() }
            }
            (Some(ContributionRule::FlatAmount { growth, .. }), RuleKind::Amount, Some(amount)) => {
                ContributionRule::FlatAmount { amount, growth: growth.clone() }
            }
            (_, kind, value) => kind.rule(value)?,
        };
        let id = id_for(&name, c.stored.as_ref().map(|s| s.id.as_str()));
        let rest = c.stored.as_ref().map(|s| s.rest.clone()).unwrap_or_default();
        contributions.push(ContributionItem { id, name, rule, start: c.start.clone()?, end: c.end.clone()?, rest });
    }
    let mut one_time = Vec::new();
    for c in &draft.one_time {
        let name = c.name.trim().to_owned();
        let id = id_for(&name, c.stored.as_ref().map(|s| s.id.as_str()));
        let growth = c.stored.as_ref().map_or(Growth::Inflation { floor: None, cap: None }, |s| s.growth.clone());
        let rest = c.stored.as_ref().map(|s| s.rest.clone()).unwrap_or_default();
        one_time.push(OneTimeItem { id, name, amount: c.amount?, growth, date: c.date.clone()?, rest });
    }
    let employer = match &draft.employer {
        None => None,
        Some(e) => {
            let mut tiers = Vec::new();
            for t in &e.tiers {
                tiers.push(MatchTierItem { employee_percent: t.employee?, match_percent: t.matched? });
            }
            Some(EmployerItem { fixed_percent: e.share?, tiers, rest: e.rest.clone() })
        }
    };
    Some(AccountPolicyItem { contributions, one_time, employer, rest: stored.rest.clone() })
}

/// Whether `a` and `b` hold the same of what the task edits: the recurring and one-time contributions and the
/// employer's. The rest of a policy, such as the pack's decisions, is not the task's.
fn same_contributions(a: Option<&AccountPolicyItem>, b: Option<&AccountPolicyItem>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.contributions == b.contributions && a.one_time == b.one_time && a.employer == b.employer
        }
        (None, None) => true,
        _ => false,
    }
}

/// The contributions a policy makes, in a few words: the detail of its account in the first question.
fn summary(policy: Option<&AccountPolicyItem>) -> String {
    let Some(policy) = policy else { return tr("no contributions in this plan").to_owned() };
    let n = policy.contributions.len() + policy.one_time.len();
    let count = trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} contribution", "{n} contributions");
    match (n, policy.employer.is_some()) {
        (0, false) => tr("no contributions in this plan").to_owned(),
        (0, true) => tr("the employer's contributions").to_owned(),
        (_, false) => count,
        (_, true) => trf("{count} and the employer's", &[("count", &count)]),
    }
}

impl AccountsModel {
    /// The "Add or change contributions" task, while it is open.
    pub fn contributions_task(&self) -> Option<&ContributionsTask> {
        self.contributions.as_ref()
    }

    /// The name of the plan shown, which the task's first question names.
    pub fn plan_name(&self, shell: &ShellModel) -> String {
        self.scenario(shell).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// The accounts the task's first question offers, each by its name, told apart by "(2)" and so on as the account
    /// task names them, with its kind, owner and the plan's contributions to it as the detail.
    pub fn contribution_items(&self, shell: &ShellModel) -> Vec<WhichItem<String>> {
        self.accounts()
            .iter()
            .map(|account| {
                let detail = trf(
                    "{kind}, {owner}: {contributions}",
                    &[
                        ("kind", &self.kind_name(&account.kind)),
                        ("owner", &self.person_name(&account.owner)),
                        ("contributions", &summary(self.policy(shell, &account.id))),
                    ],
                );
                WhichItem { key: account.id.clone(), name: self.account_name(&account.id), detail }
            })
            .collect()
    }

    /// The name of account `id`, as the task's questions name it: "(2)" added when two share a name.
    pub fn account_name(&self, id: &str) -> String {
        self.holding_name(&super::accounts::Holding::Account(id.to_owned()))
    }

    /// The status of the "Add or change contributions" tile (docs/ui-style-guide.md §3): how many contributions the
    /// plan makes, counting the employer's as one; with no account, that one is needed first.
    pub fn contributions_status(&self, shell: &ShellModel) -> TileStatus {
        if self.accounts().is_empty() {
            return TileStatus::Needs(tr("Needs an account first").to_owned());
        }
        // Contributions belong to a plan: with none, the tile stays and says so, as its task does (rule 15).
        if !self.has_scenarios() {
            return TileStatus::Needs(tr("Needs a plan first").to_owned());
        }
        let n: usize = self
            .accounts()
            .iter()
            .filter_map(|a| self.policy(shell, &a.id))
            .map(|p| p.contributions.len() + p.one_time.len() + usize::from(p.employer.is_some()))
            .sum();
        if n == 0 {
            return TileStatus::Nothing;
        }
        TileStatus::Count(trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} contribution", "{n} contributions"))
    }

    /// A task on account `which`, or on none, with the plan's contributions to it as its draft.
    fn contributions_on(&mut self, shell: &ShellModel, which: Option<String>, place: TaskPlace) -> ContributionsTask {
        self.task_serial += 1;
        let stored = which.as_deref().and_then(|id| self.policy(shell, id)).cloned();
        let mut next_key = 0;
        let draft = stored.as_ref().map(|p| draft_of(p, &mut next_key)).unwrap_or_default();
        ContributionsTask {
            which,
            draft: draft.clone(),
            start: draft,
            stored,
            problems: Vec::new(),
            kept: None,
            place,
            serial: self.task_serial,
            next_key,
        }
    }

    /// Carries out what the user asked of the "Add or change contributions" task.
    pub(super) fn apply_contributions(&mut self, shell: &mut ShellModel, intent: ContributionsIntent) {
        match intent {
            // A task with something typed is kept when it is asked for again: what was typed is not dropped.
            ContributionsIntent::Open if self.contributions.as_ref().is_some_and(ContributionsTask::changed) => {}
            ContributionsIntent::Open => {
                let first = self.accounts().first().map(|a| a.id.clone());
                let place = self.shell_at.clone();
                let task = self.contributions_on(shell, first, place);
                self.contributions = Some(task);
                self.problem = None;
            }
            ContributionsIntent::Choose(id) => {
                let Some(place) = self.contributions.as_ref().map(|t| t.place.clone()) else { return };
                if !self.accounts().iter().any(|a| a.id == id) {
                    return;
                }
                let task = self.contributions_on(shell, Some(id), place);
                self.contributions = Some(task);
                self.problem = None;
            }
            ContributionsIntent::Edit(draft) => {
                let Some(task) = self.contributions.as_mut() else { return };
                // The user is answering: a problem said before stands only for a field still left empty.
                if task.draft != draft {
                    let left = problems(&draft);
                    task.problems.retain(|(field, _)| left.iter().any(|(f, _)| f == field));
                }
                task.draft = draft;
            }
            ContributionsIntent::Add(kind) => self.add_to_draft(kind),
            ContributionsIntent::Remove(part) => {
                let Some(task) = self.contributions.as_mut() else { return };
                let draft = &mut task.draft;
                match part {
                    DraftPart::Recurring(key) => draft.recurring.retain(|c| c.key != key),
                    DraftPart::OneTime(key) => draft.one_time.retain(|c| c.key != key),
                    DraftPart::Employer => draft.employer = None,
                    DraftPart::Tier(key) => {
                        if let Some(employer) = draft.employer.as_mut() {
                            employer.tiers.retain(|t| t.key != key);
                        }
                    }
                }
                // What was said beside an item removed goes with it.
                let left = problems(&task.draft);
                task.problems.retain(|(field, _)| left.iter().any(|(f, _)| f == field));
            }
            ContributionsIntent::Confirm => self.confirm_contributions(shell),
            ContributionsIntent::Close => {
                self.contributions = None;
                self.problem = None;
            }
        }
    }

    /// Adds an item of `kind` to the draft, with no name, amount, month or rate: none is made up. A recurring
    /// contribution runs from the start of the plan to its owner's retirement, as one added on the inline form does.
    fn add_to_draft(&mut self, kind: ContributionKind) {
        let owner = self
            .contributions
            .as_ref()
            .and_then(|t| t.which.as_deref())
            .and_then(|id| self.accounts().iter().find(|a| a.id == id))
            .map(|a: &AccountItem| a.owner.clone());
        let Some(task) = self.contributions.as_mut() else { return };
        if !task.has_policy() {
            return;
        }
        task.next_key += 1;
        let key = task.next_key;
        let draft = &mut task.draft;
        match kind {
            ContributionKind::Recurring => draft.recurring.push(RecurringDraft {
                key,
                stored: None,
                name: String::new(),
                rule: RuleKind::Share,
                value: None,
                start: Some(Boundary::PlanStart),
                end: Some(owner.map_or(Boundary::PlanEnd, Boundary::AtRetirement)),
            }),
            ContributionKind::OneTime => {
                draft.one_time.push(OneTimeDraft { key, stored: None, name: String::new(), amount: None, date: None });
            }
            ContributionKind::Employer => {
                if draft.employer.is_none() {
                    draft.employer = Some(EmployerDraft { share: None, tiers: Vec::new(), rest: Map::new() });
                }
            }
            ContributionKind::Tier => {
                if let Some(employer) = draft.employer.as_mut() {
                    employer.tiers.push(TierDraft { key, employee: None, matched: None });
                }
            }
        }
    }

    /// A link asked for the account task while this one holds something typed: this one is kept, and says why the
    /// account task did not open, in the live region and at the top of the task, as "Record a balance" does.
    pub(super) fn keep_contributions_task(&mut self) {
        let why = tr(
            "Add or change contributions is still open with what was typed: save the contributions or cancel them, then add the account.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.contributions.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Refuses the task's confirm: says each problem beside its field, and announces the first, since nothing else
    /// does (rule 21).
    fn refuse_contributions(&mut self, found: Vec<(ContributionField, String)>) {
        if let Some((_, first)) = found.first() {
            self.said.push(first.clone());
        }
        if let Some(task) = self.contributions.as_mut() {
            task.problems = found;
        }
    }

    /// Confirms the task: replaces the plan's policy for the account chosen with the draft's, through one `set_policy`,
    /// the command the CLI and MCP use (AGENTS.md rule 14). On success the task closes; on a refusal it stays open with
    /// its draft, and says why.
    fn confirm_contributions(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.contributions.clone() else { return };
        let whole = |why: &str| vec![(ContributionField::Whole, why.to_owned())];
        // A second guard: nothing typed in one plan or household is saved into another.
        if let Some(why) = task.place.refuses(&super::task::TaskPlace::of(shell)) {
            return self.refuse_contributions(whole(why));
        }
        let Some(id) = task.which.clone() else {
            return self.refuse_contributions(whole(tr(
                "The household has no account to contribute to, so nothing was saved. Add an account first.",
            )));
        };
        // With no plan there are no contributions to save, and the task says where a plan is made (#497 review).
        if shell.scenario().is_none() {
            return self.refuse_contributions(whole(tr(
                "The household has no plan, so nothing was saved. Make a plan on Plans first.",
            )));
        }
        // Read from the shell as it is now, not as this screen last read it: the guard is for a change the screen has
        // not yet read (#492 review).
        // A household that can't be read is refused with why, not as though it held no contributions (#492 review).
        let fresh = match super::common::read_household(shell) {
            Ok(fresh) => fresh,
            Err(error) => {
                let why = trf(
                    "The household could not be read, so nothing was saved: {message} ({code})",
                    &[("message", &crate::i18n::tr_text(&error.to_string())), ("code", error.code())],
                );
                return self.refuse_contributions(vec![(ContributionField::Whole, why)]);
            }
        };
        let household = Some(&fresh.household);
        let held = household.is_some_and(|h| h.accounts.iter().any(|a| a.id == id));
        let now = household
            .and_then(|h| h.scenarios.iter().find(|s| Some(s.id.as_str()) == shell.scenario()))
            .and_then(|s| s.accounts.get(&id))
            .cloned();
        let (Some(was), Some(now)) = (task.stored.as_ref(), now) else {
            return self.refuse_contributions(whole(tr(
                "This plan holds no contributions for this account, so they can't be changed here.",
            )));
        };
        // A backstop to the task closing when it is read so: what was changed elsewhere is never put back. The plan's
        // decisions for the account are not the task's: one changed elsewhere is kept, as `policy_of` takes them from now.
        if !same_contributions(Some(was), Some(&now)) || !held {
            return self.refuse_contributions(whole(tr(
                "These contributions were changed elsewhere, so nothing was saved. Close the task and open it again.",
            )));
        }
        let found = problems(&task.draft);
        if !found.is_empty() {
            return self.refuse_contributions(found);
        }
        let Some(policy) = policy_of(&task.draft, &now) else { return };
        if policy == now {
            self.contributions = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf("Changed the contributions to {account}.", &[("account", &self.account_name(&id))]);
        if self.set_policy(shell, &id, &policy, &done) {
            self.contributions = None;
        }
    }

    /// Closes the task once the account it was opened on is removed, or the plan's contributions to it are changed
    /// elsewhere: by an undo, another screen or the automation interface. Saving it would put back what was changed
    /// there. Anything else changed, such as a balance recorded or the plan's decisions for the account, leaves it
    /// open: what was typed is not thrown away for what the task does not edit.
    pub(super) fn close_contributions_if_changed(&mut self, shell: &ShellModel) {
        let Some(task) = &self.contributions else { return };
        let Some(id) = task.which.as_deref() else {
            // Opened with no account: once there is one, it opens on it, as nothing was typed.
            if let Some(first) = self.accounts().first().map(|a| a.id.clone()) {
                let place = task.place.clone();
                self.contributions = Some(self.contributions_on(shell, Some(first), place));
            }
            return;
        };
        let held = self.accounts().iter().any(|a| a.id == id);
        if held && same_contributions(self.policy(shell, id), task.stored.as_ref()) {
            return;
        }
        let said = match (held, task.changed()) {
            (false, true) => tr(
                "This account was removed elsewhere, so its contributions task was closed, and what was typed was not saved.",
            ),
            (false, false) => tr("This account was removed elsewhere, so its contributions task was closed."),
            (true, true) => tr(
                "These contributions were changed elsewhere, so their task was closed, and what was typed was not saved.",
            ),
            (true, false) => tr("These contributions were changed elsewhere, so their task was closed."),
        };
        self.said.push(said.to_owned());
        self.contributions = None;
    }

    /// The contributions task's place: what a refresh checks the shell against.
    pub(super) fn contributions_place(&self) -> Option<(&TaskPlace, bool)> {
        self.contributions.as_ref().map(|t| (&t.place, t.changed()))
    }
}

/// The confirm's two guards, which the task closing on a refresh stands in front of: [`AccountsModel::apply`] reads the
/// shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::accounts::AccountsIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, kept in a data folder, and a screen's model read over it with the task open on
    /// the first account and an employer's share typed.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, AccountsModel, String)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = AccountsModel::default();
        model.refresh(&shell);
        model.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Open));
        let mut draft = model.contributions_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        let employer = draft.employer.as_mut().ok_or("the sample's employer")?;
        employer.share = employer.share.map(|s| s + 0.01);
        model.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Edit(draft)));
        let account = model.contributions_task().and_then(|t| t.which.clone()).ok_or("an account chosen")?;
        Ok((dir, shell, model, account))
    }

    /// The plan `scenario`'s policy for account `id`, as the shell holds it now.
    fn held(shell: &ShellModel, scenario: &str, id: &str) -> Option<AccountPolicyItem> {
        let reading = crate::screens::common::read_household(shell).ok()?;
        reading.household.scenarios.into_iter().find(|s| s.id == scenario)?.accounts.get(id).cloned()
    }

    #[test]
    fn a_confirm_after_the_plan_changed_unread_is_refused_and_saves_into_neither_plan() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let first = shell.scenario().map(str::to_owned).ok_or("a plan")?;
        let reading = crate::screens::common::read_household(&shell).map_err(|e| e.to_string())?;
        let other = reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first).ok_or("a second")?;
        let before = (held(&shell, &first, &id), held(&shell, &other, &id));
        shell.apply(Intent::SelectScenario(other.clone()));
        model.confirm_contributions(&mut shell);
        let task = model.contributions_task().ok_or("the task stays open")?;
        assert!(
            task.problem(ContributionField::Whole).is_some_and(|w| w.contains("plan changed")),
            "{:?}",
            task.problems
        );
        assert_eq!((held(&shell, &first, &id), held(&shell, &other, &id)), before, "neither plan is changed");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_contributions_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let plan = shell.scenario().map(str::to_owned).ok_or("a plan")?;
        // Another view takes the employer's contributions away, through its own task.
        let mut other = AccountsModel::default();
        other.refresh(&shell);
        other.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Open));
        other.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Choose(id.clone())));
        other.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Remove(DraftPart::Employer)));
        other.apply(&mut shell, AccountsIntent::Contributions(ContributionsIntent::Confirm));
        assert!(other.contributions_task().is_none(), "{:?}", other.contributions_task().map(|t| &t.problems));
        let policy = held(&shell, &plan, &id).ok_or("the plan's policy")?;
        assert!(policy.employer.is_none(), "the change elsewhere is made: the employer's contributions are gone");
        model.confirm_contributions(&mut shell);
        let task = model.contributions_task().ok_or("the task stays open")?;
        let whole = task.problem(ContributionField::Whole);
        assert!(whole.is_some_and(|w| w.contains("changed elsewhere")), "{:?}", task.problems);
        assert_eq!(held(&shell, &plan, &id), Some(policy), "and stands");
        Ok(())
    }
}
