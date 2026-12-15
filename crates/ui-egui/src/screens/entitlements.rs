//! The Entitlements section's view model (docs/07 §11.2 "Accounts", §11.7 C1): the household's entitlements with the
//! pack's facts and the current scenario's decisions, and the drafts that add, change and remove them. It sits at the
//! foot of Assets and debts (#458); it moved there unchanged from the Income screen, whose timeline still shows each
//! entitlement's income. Plain Rust: no egui. The view turns what the user does into an [`EntitlementsIntent`], and
//! [`EntitlementsModel::apply`] carries it out through the shell's one command path (C4, C5).
//!
//! Every label and field of an entitlement comes from the pack's `EntitlementSpec`, through `list_kinds`; the section
//! names no country's benefit or allowance.

use super::common::{Outcome, PendingRemoval, Reading, Stamp, commit, new_id, read_household, scenario_names, stamp};
use super::data::{
    EntitlementItem, EntitlementPolicyItem, EntitlementSpec, Kinds, OfHousehold, PersonRow, PolicyKind, PutEntitlement,
    RemovalPreview, Remove, ScenarioItem, SetPolicy, args, empty_object,
};
use super::fields::{missing_required, pack_defaults};
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::edit::{ADD_ENTITLEMENT, LIST_KINDS, REMOVE_ENTITLEMENT, UPDATE_ENTITLEMENT};
use retirecraft_ops::scenarios::SET_POLICY;
use serde_json::{Map, Value, json};

/// A new entitlement, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct EntitlementDraft {
    /// Its name.
    pub name: String,
    /// The person entitled.
    pub owner: String,
    /// The pack's kind.
    pub kind: String,
    /// The kind's facts.
    pub pack: Map<String, Value>,
    /// The kind's decisions, given to every scenario: its policy's `pack`.
    pub policy: Map<String, Value>,
}

/// Something the user asked of the Entitlements section.
#[derive(Clone, Debug, PartialEq)]
pub enum EntitlementsIntent {
    /// Show an entitlement, by id.
    Select(String),
    /// Show no entitlement: an account was chosen beside it, so its details show instead.
    Deselect,
    /// Open the form for a new entitlement.
    OpenAddEntitlement,
    /// Close the open form, dropping its draft.
    CloseAdd,
    /// The open form's draft changed.
    EditNew(EntitlementDraft),
    /// Add the entitlement the open form describes.
    Add,
    /// A fact of the entitlement shown was committed: the whole entitlement as it is to be.
    UpdateEntitlement(EntitlementItem),
    /// A decision about the entitlement in the current scenario was committed: the whole of the pack's decisions.
    SetEntitlementPolicy(String, Value),
    /// Ask to remove an entitlement, by id: its preview first.
    AskRemove(String),
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
}

/// The Entitlements section's state.
#[derive(Default)]
pub struct EntitlementsModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    kinds: Vec<EntitlementSpec>,
    error: Option<String>,
    selected: Option<String>,
    new: Option<EntitlementDraft>,
    removal: Option<PendingRemoval>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
}

impl EntitlementsModel {
    /// Reads the household and the pack's entitlement kinds again when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        // A question asked in another scenario is not this one's to answer, as on the Income screen it came from.
        let scenario_of = |stamp: &Option<Stamp>| stamp.as_ref().and_then(|(_, _, s)| s.clone());
        if scenario_of(&now) != scenario_of(&self.stamp) {
            self.removal = None;
        }
        self.stamp = now;
        self.revision += 1;
        match read_household(shell) {
            Ok(reading) => {
                let id = reading.household.id.clone();
                let kinds = retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &id }))
                    .and_then(read::<Kinds>);
                // Without the pack's kinds no entitlement can be shown with its facts or added: said, not hidden.
                let kinds_error = match kinds {
                    Ok(kinds) => {
                        self.kinds = kinds.entitlement_kinds;
                        None
                    }
                    Err(error) => {
                        self.kinds = Vec::new();
                        Some(trf(
                            "The pack's entitlement kinds could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ))
                    }
                };
                self.reading = Some(reading);
                if !self.selected.as_ref().is_some_and(|id| self.entitlements().iter().any(|e| &e.id == id)) {
                    self.selected = None;
                }
                self.error = kinds_error;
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

    /// Why the household or the pack's kinds could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's people.
    pub fn people(&self) -> &[PersonRow] {
        self.reading.as_ref().map_or(&[], |r| r.household.people.as_slice())
    }

    /// A person's name, or their id when they are not in the household.
    pub fn person_name(&self, id: &str) -> String {
        self.people().iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| p.name.clone())
    }

    /// The household's entitlements.
    pub fn entitlements(&self) -> &[EntitlementItem] {
        self.reading.as_ref().map_or(&[], |r| r.household.entitlements.as_slice())
    }

    /// The pack's entitlement kinds.
    pub fn kinds(&self) -> &[EntitlementSpec] {
        &self.kinds
    }

    /// The pack's entitlement kind `id`.
    pub fn kind(&self, id: &str) -> Option<&EntitlementSpec> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// The name of the pack's entitlement kind `id`, from its label; the id itself for a kind the pack doesn't list.
    pub fn kind_name(&self, id: &str) -> String {
        self.kind(id).map_or_else(|| id.to_owned(), |k| tr_text(&k.label_key))
    }

    /// The current scenario, as read.
    pub fn scenario(&self) -> Option<&ScenarioItem> {
        let id = self.stamp.as_ref().and_then(|(_, _, scenario)| scenario.as_deref())?;
        self.reading.as_ref()?.household.scenarios.iter().find(|s| s.id == id)
    }

    /// Whether the household has a scenario: a new entitlement's decisions are given to each.
    pub fn has_scenarios(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.household.scenarios.is_empty())
    }

    /// The current scenario's name.
    pub fn scenario_name(&self) -> String {
        self.scenario().map(|s| s.name.clone()).unwrap_or_default()
    }

    /// The current scenario's decisions about entitlement `id`: the pack's fields, an empty object when it has none.
    pub fn entitlement_policy(&self, id: &str) -> Value {
        self.scenario().and_then(|s| s.entitlements.get(id)).map_or_else(empty_object, |p| p.pack.clone())
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The id of the entitlement shown.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The entitlement shown.
    pub fn selected_entitlement(&self) -> Option<&EntitlementItem> {
        let id = self.selected.as_ref()?;
        self.entitlements().iter().find(|e| &e.id == id)
    }

    /// The form open for a new entitlement.
    pub fn new_item(&self) -> Option<&EntitlementDraft> {
        self.new.as_ref()
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// A problem with a draft or an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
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

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: EntitlementsIntent) {
        self.refresh(shell);
        match intent {
            EntitlementsIntent::Select(id) => {
                if self.selected.as_ref() != Some(&id) {
                    self.selected = Some(id);
                    self.problem = None;
                    // The fields show the new item's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            EntitlementsIntent::Deselect => {
                if self.selected.take().is_some() {
                    self.problem = None;
                    self.revision += 1;
                }
            }
            EntitlementsIntent::OpenAddEntitlement => {
                let kind = self.kinds.first().map(|k| k.id.clone()).unwrap_or_default();
                let pack = self.kind(&kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
                let owner = self.people().first().map(|p| p.id.clone()).unwrap_or_default();
                // The decisions start unmade: none is chosen for the person.
                let policy = Map::new();
                self.new = Some(EntitlementDraft { name: String::new(), owner, kind, pack, policy });
                self.problem = None;
            }
            EntitlementsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            EntitlementsIntent::EditNew(draft) => self.edit_new(draft),
            EntitlementsIntent::Add => {
                if let Some(draft) = self.new.clone() {
                    self.add_entitlement(shell, draft);
                }
            }
            EntitlementsIntent::UpdateEntitlement(entitlement) => {
                if !self.entitlements().contains(&entitlement) {
                    let done = trf("Changed {name}.", &[("name", &entitlement.name)]);
                    let household = self.household();
                    let request =
                        args(&PutEntitlement { household: &household, entitlement: &entitlement, policy: None });
                    let outcome = commit(shell, self.reading.as_ref(), UPDATE_ENTITLEMENT, request, &done);
                    self.took(outcome);
                }
            }
            EntitlementsIntent::SetEntitlementPolicy(id, pack) => {
                if self.entitlement_policy(&id) != pack {
                    let name = self.entitlements().iter().find(|e| e.id == id).map(|e| e.name.clone());
                    let done = trf(
                        "Changed the decisions about {name} in {scenario}.",
                        &[("name", &name.unwrap_or_else(|| id.clone())), ("scenario", &self.scenario_name())],
                    );
                    let policy = json!(EntitlementPolicyItem { pack });
                    self.set_policy(shell, &id, policy, &done);
                }
            }
            EntitlementsIntent::AskRemove(id) => self.ask_remove(&id),
            EntitlementsIntent::ConfirmRemove => self.confirm_remove(shell),
            EntitlementsIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// Takes the open form's new draft. A new entitlement kind starts its facts and decisions afresh: the old kind's
    /// don't fit it.
    fn edit_new(&mut self, mut next: EntitlementDraft) {
        if let Some(old) = &self.new
            && next.kind != old.kind
        {
            next.pack = self.kind(&next.kind).map(|k| pack_defaults(&k.fields)).unwrap_or_default();
            next.policy = Map::new();
        }
        self.new = Some(next);
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// The current scenario's id.
    fn scenario_id(&self) -> String {
        self.stamp.as_ref().and_then(|(_, _, s)| s.clone()).unwrap_or_default()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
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

    /// Replaces the current scenario's policy for one entitlement.
    fn set_policy(&mut self, shell: &mut ShellModel, id: &str, policy: Value, done: &str) {
        let (household, scenario) = (self.household(), self.scenario_id());
        let request =
            SetPolicy { household: &household, scenario: &scenario, kind: PolicyKind::Entitlement, id, policy };
        let outcome = commit(shell, self.reading.as_ref(), SET_POLICY, args(&request), done);
        self.took(outcome);
    }

    /// Shows a problem the section found itself, such as why a draft or a removal was not sent, and announces it,
    /// since nothing else does: the shell toasts only a refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    fn add_entitlement(&mut self, shell: &mut ShellModel, draft: EntitlementDraft) {
        if self.reading.is_none() {
            return;
        }
        if draft.name.trim().is_empty() {
            self.refuse(tr("Give the entitlement a name.").to_owned());
            return;
        }
        // Each scenario is given the kind's decisions, and none is made up: the add waits for every required one.
        let policy = self.has_scenarios().then(|| EntitlementPolicyItem { pack: Value::Object(draft.policy.clone()) });
        if let Some(policy) = &policy {
            let missing = self.kind(&draft.kind).map(|k| missing_required(&k.policy_fields, &policy.pack));
            if let Some(missing) = missing.filter(|m| !m.is_empty()) {
                self.refuse(trf(
                    "Answer {fields} before adding the entitlement: each scenario is given these decisions.",
                    &[("fields", &missing.join(", "))],
                ));
                return;
            }
        }
        let Some(reading) = self.reading.as_ref() else { return };
        let taken: Vec<&str> = reading.household.entitlements.iter().map(|e| e.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        let entitlement = EntitlementItem {
            id: id.clone(),
            owner: draft.owner,
            name: draft.name.trim().to_owned(),
            kind: draft.kind,
            pack: Value::Object(draft.pack),
        };
        let household = reading.household.id.clone();
        let done = trf("Added {name}.", &[("name", &entitlement.name)]);
        let request =
            args(&PutEntitlement { household: &household, entitlement: &entitlement, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_ENTITLEMENT, request, &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(id);
        }
    }

    /// Previews the removal of entitlement `id` in the session the section reads (the copy, in the what-if mode), so
    /// nothing changes until it is confirmed (C5).
    fn ask_remove(&mut self, id: &str) {
        let Some(reading) = &self.reading else { return };
        let household = reading.household.id.clone();
        let name = self.entitlements().iter().find(|e| e.id == id).map_or_else(|| id.to_owned(), |e| e.name.clone());
        let request = Remove { household: &household, id, confirm: false };
        let preview = retirecraft_ops::call(&reading.session, REMOVE_ENTITLEMENT, args(&request))
            .and_then(read::<RemovalPreview>)
            .map(|p| (p.changes, p.warnings));
        match preview {
            Ok((changes, warnings)) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal = PendingRemoval::of(REMOVE_ENTITLEMENT, id, &name, &changes, &warnings, &scenarios);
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
        let Some(removal) = self.removal.take() else { return };
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), removal.op, args(&request), &done);
        if self.took(outcome) {
            self.selected = None;
        }
    }
}
