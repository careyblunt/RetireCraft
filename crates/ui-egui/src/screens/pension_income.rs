//! Pension incomes: the household's entitlements of the pack, such as a state pension (#461). Their draft, their kinds'
//! facts and decisions, and the commands that add, change and remove one, `add_entitlement`, `update_entitlement`,
//! `set_policy` and `remove_entitlement`, which the CLI and MCP use too (AGENTS.md rule 14). Plain Rust: no egui. Their
//! fields' view is [`super::pension_income_view`].
//!
//! The module knows nothing of the task it is part of (#571). That task, Income's "Add or change a pension income"
//! (#572, [`super::pension_task`]), holds the draft, and is the [`Host`] the commands report to: what they announce, why
//! one was refused, and when the task closes.

use super::common::{Outcome, PendingRemoval, Reading, commit, new_id, read_household, scenario_names};
use super::data::{
    EntitlementItem, EntitlementPolicyItem, EntitlementSpec, FieldSet, HouseholdData, PolicyKind, PutEntitlement,
    RemovalPreview, Remove, SetPolicy, args, empty_object,
};
use super::fields::missing_fields;
use crate::i18n::{tr, tr_text, trf};
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::OpError;
use retirecraft_ops::edit::{ADD_ENTITLEMENT, REMOVE_ENTITLEMENT, UPDATE_ENTITLEMENT};
use retirecraft_ops::scenarios::SET_POLICY;
use serde_json::{Map, Value};

/// A pension income as a task's draft holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct PensionIncomeDraft {
    /// Its name.
    pub name: String,
    /// The id of the person it is paid to.
    pub owner: String,
    /// The pack's pension-income kind: one of its entitlement kinds.
    pub kind: String,
    /// The kind's own facts.
    pub pack: Map<String, Value>,
    /// The kind's decisions: its policy's `pack`, in every plan for a new one and in this plan for one chosen.
    pub policy: Map<String, Value>,
}

impl PensionIncomeDraft {
    /// The draft of pension income `income`: its name, who it is paid to, its kind, its facts, and `policy`, the plan's
    /// decisions about it.
    pub fn of(income: &EntitlementItem, policy: &Value) -> PensionIncomeDraft {
        PensionIncomeDraft {
            name: income.name.clone(),
            owner: income.owner.clone(),
            kind: income.kind.clone(),
            pack: income.pack.as_object().cloned().unwrap_or_default(),
            policy: policy.as_object().cloned().unwrap_or_default(),
        }
    }
}

/// Which part of its task a pension income's confirm was refused for, so it is said there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PensionIncomeField {
    /// Its decisions: each unanswered one says so beside it.
    Decisions,
    /// The task as a whole: the pension income chosen, or the household.
    Whole,
}

/// What a pension income's commands need of the task they run in.
pub trait Host {
    /// The decisions a pension income of `kind` takes in each plan, when the household has a plan and the kind has any.
    fn decisions(&self, kind: &str) -> Option<&FieldSet>;
    /// Refuses the confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse(&mut self, field: PensionIncomeField, why: String);
    /// A confirm was refused for a decision left unanswered: each one still unanswered says so beside it.
    fn ask_decisions(&mut self);
    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal; whether it was
    /// taken.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool;
    /// What to announce, away from the focus.
    fn said(&mut self) -> &mut Vec<String>;
    /// Clears why the last command was refused, said at the top of the task.
    fn clear_problem(&mut self);
    /// Closes the task: what it was for is done.
    fn close(&mut self);
    /// The first step of a change was saved: `held` is the pension income and the plan's decisions about it as the
    /// household now holds them, and `draft`'s name and facts are where the draft now starts.
    fn saved(&mut self, held: (EntitlementItem, Value), draft: &PensionIncomeDraft);
    /// The name the task gives pension income `id` once `household` holds `incomes` as its pension incomes.
    fn name(&self, household: &HouseholdData, incomes: &[EntitlementItem], id: &str) -> String;
}

/// The pension-income kind of id `kind` among the pack's `kinds`.
pub fn kind<'a>(kinds: &'a [EntitlementSpec], kind: &str) -> Option<&'a EntitlementSpec> {
    kinds.iter().find(|k| k.id == kind)
}

/// The pension-income kind's name, from the pack through the catalogue; the id for a kind the pack does not list.
pub fn kind_name(kinds: &[EntitlementSpec], kind: &str) -> String {
    self::kind(kinds, kind).map_or_else(|| kind.to_owned(), |k| tr_text(&k.label_key))
}

/// The decisions a pension income of `kind` takes in each plan, when the household has a plan (`has_scenarios`) and
/// the kind has any.
pub fn decisions_of<'a>(kinds: &'a [EntitlementSpec], kind: &str, has_scenarios: bool) -> Option<&'a FieldSet> {
    let fields = &self::kind(kinds, kind)?.policy_fields;
    (has_scenarios && !fields.fields.is_empty()).then_some(fields)
}

/// The plan `plan`'s decisions about pension income `id` in `household`: an empty object when it has none.
pub fn policy_in(household: &HouseholdData, plan: &str, id: &str) -> Value {
    household
        .scenarios
        .iter()
        .find(|s| s.id == plan)
        .and_then(|s| s.entitlements.get(id))
        .map_or_else(empty_object, |p| p.pack.clone())
}

/// Whether `a` and `b` hold the same of what a task changes of a pension income: its name and facts, with who it is
/// paid to and its kind, which it keeps.
pub fn same(a: &EntitlementItem, b: &EntitlementItem) -> bool {
    a.name == b.name && a.owner == b.owner && a.kind == b.kind && a.pack == b.pack
}

/// The labels of the decisions `draft` leaves unanswered; once there are some, each says so beside it.
fn unanswered_decisions(host: &mut impl Host, draft: &PensionIncomeDraft) -> Vec<String> {
    let missing: Vec<String> = host
        .decisions(&draft.kind)
        .map(|fields| missing_fields(fields, &Value::Object(draft.policy.clone())))
        .unwrap_or_default()
        .iter()
        .map(|f| tr_text(&f.label_key))
        .collect();
    if !missing.is_empty() {
        host.ask_decisions();
    }
    missing
}

/// Reads the household fresh from the shell, as a confirm must: what it saves is put onto what is held now, never onto
/// what was read before. A household that does not read refuses the confirm.
pub(super) fn fresh(host: &mut impl Host, shell: &ShellModel) -> Option<Reading> {
    match read_household(shell) {
        Ok(reading) => Some(reading),
        Err(error) => {
            let why = trf(
                "The household could not be read: {message} ({code})",
                &[("message", &tr_text(&error.to_string())), ("code", error.code())],
            );
            host.refuse(PensionIncomeField::Whole, why);
            None
        }
    }
}

/// Adds the new pension income `draft` through `add_entitlement`, once every decision its kind gives each plan is
/// answered: none is made up. Its name and who it is paid to are checked by the caller.
pub fn add(host: &mut impl Host, shell: &mut ShellModel, draft: &PensionIncomeDraft) {
    let missing = unanswered_decisions(host, draft);
    if !missing.is_empty() {
        let why = trf(
            "Answer {fields} before adding the pension income: each plan is given these.",
            &[("fields", &missing.join(", "))],
        );
        host.refuse(PensionIncomeField::Decisions, why);
        return;
    }
    let Some(reading) = fresh(host, shell) else { return };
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
    let done = trf("Added the pension income {name}.", &[("name", &host.name(&reading.household, &after, &id))]);
    let household = reading.household.id.clone();
    let request = args(&PutEntitlement { household: &household, entitlement: &income, policy: policy.as_ref() });
    let outcome = commit(shell, Some(&reading), ADD_ENTITLEMENT, request, &done);
    if host.took(outcome) {
        host.close();
    }
}

/// Saves the changes `draft` holds to pension income `id` onto it as the household holds it now: its name and facts
/// through `update_entitlement`, then its decisions in this plan through `set_policy`. `start` is where the draft
/// started, and `held` the pension income and the plan's decisions about it as they were when it was chosen. Nothing is
/// saved once it was changed or removed elsewhere since it was chosen, as a backstop to the task closing when it is
/// read so.
pub fn save(
    host: &mut impl Host,
    shell: &mut ShellModel,
    id: &str,
    draft: &PensionIncomeDraft,
    start: &PensionIncomeDraft,
    held: Option<(&EntitlementItem, &Value)>,
) {
    let Some(reading) = fresh(host, shell) else { return };
    let Some(now) = reading.household.entitlements.iter().find(|e| e.id == id).cloned() else {
        host.refuse(
            PensionIncomeField::Whole,
            tr("This pension income is no longer in the household. Choose another, or a new one.").to_owned(),
        );
        return;
    };
    let plan = shell.scenario().map(str::to_owned);
    let policy_now = plan.as_deref().map_or_else(empty_object, |plan| policy_in(&reading.household, plan, id));
    let unchanged = match held {
        Some((was, policy)) => same(was, &now) && *policy == policy_now,
        None => false,
    };
    if !unchanged {
        host.refuse(
            PensionIncomeField::Whole,
            tr("This pension income was changed elsewhere, so nothing was saved. Close the task and open it again.")
                .to_owned(),
        );
        return;
    }
    let decided = draft.policy != start.policy;
    if decided {
        let missing = unanswered_decisions(host, draft);
        if !missing.is_empty() {
            let why = trf("Answer {fields} before saving the changes.", &[("fields", &missing.join(", "))]);
            host.refuse(PensionIncomeField::Decisions, why);
            return;
        }
    }
    let next = EntitlementItem {
        name: draft.name.trim().to_owned(),
        // The facts as held when none was changed, so an item read with none is saved as it was.
        pack: if draft.pack == start.pack { now.pack.clone() } else { Value::Object(draft.pack.clone()) },
        ..now.clone()
    };
    if next == now && !decided {
        host.close();
        host.said().push(tr("Nothing was changed.").to_owned());
        return;
    }
    // Named as the task's first question will name it once it is saved.
    let after: Vec<EntitlementItem> =
        reading.household.entitlements.iter().map(|e| if e.id == id { next.clone() } else { e.clone() }).collect();
    let name = host.name(&reading.household, &after, id);
    let household = reading.household.id.clone();
    // What the first step announced as done, so a split save can take back that line, and only it: the warnings it
    // announced still stand.
    let mut saved: Option<(usize, String)> = None;
    if next != now {
        let done = trf("Changed the pension income {name}.", &[("name", &name)]);
        let request = args(&PutEntitlement { household: &household, entitlement: &next, policy: None });
        let outcome = commit(shell, Some(&reading), UPDATE_ENTITLEMENT, request, &done);
        let line = outcome.as_ref().map(|o| o.said.clone()).unwrap_or_default();
        let at = host.said().len();
        if !host.took(outcome) {
            return;
        }
        saved = Some((at, line));
        // What the task saved is no change made elsewhere: should its decisions be refused, it stays open on them.
        host.saved((next.clone(), policy_now.clone()), draft);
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
            host.took(Err(reason.clone()));
            if let Some((at, line)) = saved {
                // Half of the change stands: said plainly, beside the decisions, in place of "Changed …".
                if host.said().get(at) == Some(&line) {
                    host.said().remove(at);
                }
                host.clear_problem();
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
                host.refuse(PensionIncomeField::Decisions, why);
            }
            return;
        }
        host.took(outcome);
    }
    host.close();
}

/// Previews the removal of pension income `id`, named `name`, in the session `reading` was read from (the copy, in the
/// what-if mode), so nothing changes until it is confirmed (C5).
///
/// # Errors
/// The preview's refusal or failure.
pub fn preview_removal(reading: &Reading, id: &str, name: &str) -> Result<PendingRemoval, OpError> {
    let request = Remove { household: &reading.household.id, id, confirm: false };
    let preview =
        retirecraft_ops::call(&reading.session, REMOVE_ENTITLEMENT, args(&request)).and_then(read::<RemovalPreview>)?;
    let scenarios = scenario_names(&reading.household);
    Ok(PendingRemoval::of(REMOVE_ENTITLEMENT, id, name, &preview.changes, &preview.warnings, &scenarios))
}

/// Whether `removal` is of a pension income.
pub fn removes(removal: &PendingRemoval) -> bool {
    removal.op == REMOVE_ENTITLEMENT
}

/// Removes the pension income `removal` previewed from household `household` through `remove_entitlement`.
///
/// # Errors
/// The command's refusal, in words, as [`commit`] says it.
pub fn remove(
    shell: &mut ShellModel,
    reading: Option<&Reading>,
    household: &str,
    removal: &PendingRemoval,
) -> Result<Outcome, String> {
    let done = trf("Removed the pension income {name}.", &[("name", &removal.name)]);
    let request = Remove { household, id: &removal.id, confirm: true };
    commit(shell, reading, REMOVE_ENTITLEMENT, args(&request), &done)
}
