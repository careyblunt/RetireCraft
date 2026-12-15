//! The Households screen's "Change the household" task (docs/07 §11.2 "Start", §11.9; docs/ui-style-guide.md §4;
//! #457): the open household's people, each with their name, date of birth and the pack's facts about them, a second
//! person added within the one-or-two limit, and one removed after the preview of what goes with them. Plain Rust: no
//! egui. The view turns what the user does into a [`HouseholdIntent`], and [`HouseholdModel::apply`] carries it out
//! through the shell's one command path (C4, C5), with `add_person`, `update_person` and `remove_person`, the commands
//! the CLI and MCP use (AGENTS.md rule 14).
//!
//! A person's retirement month and life expectancy differ between plans, so they are changed on Plans
//! ([`super::scenarios`]). A person added here is given the retirement and life expectancy typed with them in every
//! plan, as the Income screen gave them before (#457).
//!
//! Every pack fact of a person comes from the pack's person `FieldSet`, through `list_kinds`; the screen names no
//! country's benefit or allowance.

use super::common::{
    Outcome, PendingRemoval, Reading, Stamp, commit, new_id, read_household, scenario_names, stamp, warning_text,
};
use super::data::{
    Birth, FieldSet, Kinds, OfHousehold, PersonPolicyItem, PersonRow, PutPerson, RemovalPreview, Remove, args,
};
use super::fields::{missing_required, pack_defaults};
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_ops::edit::{ADD_PERSON, LIST_KINDS, REMOVE_PERSON, UPDATE_PERSON};
use serde_json::{Map, Value};

/// A person, as the task holds them: a new one, or one of the household's with the changes typed.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonDraft {
    /// Their name.
    pub name: String,
    /// Their date of birth, once typed.
    pub birth: Option<Birth>,
    /// The month they retire, given to every scenario: asked of a new person only.
    pub retirement: Option<Month>,
    /// The age the plan assumes they live to, given to every scenario: asked of a new person only.
    pub life_expectancy: Option<u8>,
    /// The pack's facts about them.
    pub pack: Map<String, Value>,
}

impl PersonDraft {
    /// The draft of `person` as the household holds them.
    fn of(person: &PersonRow) -> Self {
        PersonDraft {
            name: person.name.clone(),
            birth: Some(person.birth),
            retirement: None,
            life_expectancy: None,
            pack: person.pack.as_object().cloned().unwrap_or_default(),
        }
    }
}

/// Which field of the task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonField {
    /// The name.
    Name,
    /// The date of birth.
    Birth,
    /// The task as a whole: the person chosen, the dates every plan is given, the pack's facts, or the household.
    Whole,
}

/// The "Change the household" task: which person it changes, or a new one, and the draft of their fields. Nothing
/// reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct HouseholdTask {
    /// The person it changes, by id; `None` for a new one.
    pub which: Option<String>,
    /// The fields as the task holds them.
    pub draft: PersonDraft,
    /// The fields as they were when the person was chosen: what the draft is compared with to know whether anything
    /// was changed.
    start: PersonDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(PersonField, String)>,
    /// The household and the plan it was opened in, which it belongs to (docs/ui-style-guide.md §4).
    place: Place,
}

/// A household's id and the id of its plan shown, or of none.
type Place = (String, Option<String>);

/// The household and the plan `stamp` is of.
fn place_of(stamp: Option<&Stamp>) -> Place {
    stamp.map(|(household, _, scenario)| (household.clone(), scenario.clone())).unwrap_or_default()
}

impl HouseholdTask {
    /// Whether the draft differs from the person chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the person chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &PersonDraft) -> bool {
        *draft != self.start
    }
}

/// Something the user asked of the "Change the household" task.
#[derive(Clone, Debug, PartialEq)]
pub enum HouseholdIntent {
    /// Open the task, on the household's first person.
    Open,
    /// Choose in the task the person to change, by id, or `None` for a new one: its fields show their values.
    Choose(Option<String>),
    /// The task's draft changed.
    Edit(PersonDraft),
    /// Confirm the task: add the new person, or save the changes to the one chosen.
    Confirm,
    /// Close the task, dropping its draft.
    Close,
    /// Ask to remove the person chosen: the preview first.
    AskRemove(String),
    /// Remove them, as the preview said.
    ConfirmRemove,
    /// Keep them.
    CancelRemove,
}

/// The task's state, over the household the shell has open.
#[derive(Default)]
pub struct HouseholdModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    person_fields: FieldSet,
    error: Option<String>,
    task: Option<HouseholdTask>,
    removal: Option<PendingRemoval>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    /// How many removal questions have been asked.
    asked: u64,
}

impl HouseholdModel {
    /// Reads the household and the pack's person fields again when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &ShellModel) {
        let now = stamp(shell);
        if now == self.stamp {
            return;
        }
        // A task belongs to the household and the plan it was opened in: once either is another, it closes, and what
        // was typed for it is not saved into the other (docs/ui-style-guide.md §4).
        if let Some(task) = &self.task
            && task.place != place_of(now.as_ref())
        {
            let household = task.place.0 != place_of(now.as_ref()).0;
            let said = match (household, task.changed()) {
                (true, true) => tr("The household changed, so the task was closed, and what was typed was not saved."),
                (true, false) => tr("The household changed, so the task was closed."),
                (false, true) => tr("The plan changed, so the task was closed, and what was typed was not saved."),
                (false, false) => tr("The plan changed, so the task was closed."),
            };
            self.said.push(said.to_owned());
            self.task = None;
            self.removal = None;
        }
        self.stamp = now;
        self.revision += 1;
        if self.stamp.is_none() {
            self.reading = None;
            return;
        }
        match read_household(shell) {
            Ok(reading) => {
                let id = reading.household.id.clone();
                let kinds = retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &id }))
                    .and_then(read::<Kinds>);
                // Without the pack's kinds no person's pack facts can be shown: said, not hidden.
                self.error = match kinds {
                    Ok(kinds) => {
                        self.person_fields = kinds.person_fields;
                        None
                    }
                    Err(error) => {
                        self.person_fields = FieldSet::default();
                        Some(trf(
                            "The pack's facts about a person could not be read: {message} ({code})",
                            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                        ))
                    }
                };
                self.reading = Some(reading);
                // With nothing typed, the task shows the person as they are now: an Undo or a change made elsewhere is
                // not overwritten by the values it was opened with.
                if let Some(task) = &self.task
                    && !task.changed()
                    && let Some(id) = task.which.clone()
                    && let Some(person) = self.people().iter().find(|p| p.id == id)
                {
                    let draft = PersonDraft::of(person);
                    let place = task.place.clone();
                    self.task = Some(HouseholdTask {
                        which: Some(id),
                        draft: draft.clone(),
                        start: draft,
                        problem: None,
                        place,
                    });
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

    /// Why the household or the pack's person fields could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The household's name.
    pub fn name(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.name.as_str())
    }

    /// The household's people.
    pub fn people(&self) -> &[PersonRow] {
        self.reading.as_ref().map_or(&[], |r| r.household.people.as_slice())
    }

    /// A person's name, or their id when they are not in the household.
    pub fn person_name(&self, id: &str) -> String {
        self.people().iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| p.name.clone())
    }

    /// The pack's facts about a person, as fields in form order (§11.3); none when the pack keeps none.
    pub fn person_fields(&self) -> &FieldSet {
        &self.person_fields
    }

    /// Whether the household has a scenario: a new person's retirement and life expectancy are given to each.
    pub fn has_scenarios(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.household.scenarios.is_empty())
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The task, while it is open.
    pub fn task(&self) -> Option<&HouseholdTask> {
        self.task.as_ref()
    }

    /// A removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref()
    }

    /// A refusal of a command, while it stands.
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

    /// Whether another person can be added: a household has one or two people.
    pub fn can_add_person(&self) -> bool {
        self.people().len() < 2
    }

    /// Whether a person can be removed: a household keeps at least one person.
    pub fn can_remove_person(&self) -> bool {
        self.people().len() > 1
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: HouseholdIntent) {
        self.refresh(shell);
        match intent {
            // A task with something typed is kept when it is asked for again: what was typed is not dropped.
            HouseholdIntent::Open if self.task.as_ref().is_some_and(HouseholdTask::changed) => {}
            HouseholdIntent::Open => {
                if self.reading.is_none() {
                    return;
                }
                let place = place_of(self.stamp.as_ref());
                let which = self.people().first().map(|p| p.id.clone());
                let draft = self.draft_of(which.as_deref());
                self.task = Some(HouseholdTask { which, draft: draft.clone(), start: draft, problem: None, place });
                self.problem = None;
            }
            HouseholdIntent::Choose(which) => self.choose(which),
            HouseholdIntent::Edit(draft) => {
                if let Some(task) = self.task.as_mut() {
                    task.draft = draft;
                }
            }
            HouseholdIntent::Confirm => self.confirm(shell),
            HouseholdIntent::Close => {
                self.task = None;
                self.problem = None;
            }
            HouseholdIntent::AskRemove(id) => self.ask_remove(&id),
            HouseholdIntent::ConfirmRemove => self.confirm_remove(shell),
            HouseholdIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// The draft of person `which` as they are, or where a new person starts: no name or dates, and the pack's
    /// defaults.
    fn draft_of(&self, which: Option<&str>) -> PersonDraft {
        match which.and_then(|id| self.people().iter().find(|p| p.id == id)) {
            Some(person) => PersonDraft::of(person),
            None => PersonDraft {
                name: String::new(),
                birth: None,
                retirement: None,
                life_expectancy: None,
                pack: pack_defaults(&self.person_fields),
            },
        }
    }

    /// Chooses in the task the person to change, or a new one: the fields show their values, and what was typed for
    /// the one before is dropped.
    fn choose(&mut self, which: Option<String>) {
        let draft = self.draft_of(which.as_deref());
        let Some(task) = self.task.as_mut() else { return };
        let place = task.place.clone();
        *task = HouseholdTask { which, draft: draft.clone(), start: draft, problem: None, place };
        self.problem = None;
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_task(&mut self, field: PersonField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new person, or saves the changes to the one chosen. On success the task closes; on a
    /// refusal it stays open with its draft, and says why.
    fn confirm(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one household or plan is saved into another.
        if task.place != place_of(stamp(shell).as_ref()) {
            self.refuse_task(
                PersonField::Whole,
                tr("The household or the plan changed since this task was opened, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        }
        if task.draft.name.trim().is_empty() {
            self.refuse_task(PersonField::Name, tr("Give the person a name.").to_owned());
            return;
        }
        let Some(birth) = task.draft.birth else {
            self.refuse_task(PersonField::Birth, tr("Type the date of birth.").to_owned());
            return;
        };
        let pack = Value::Object(task.draft.pack.clone());
        let missing = missing_required(&self.person_fields, &pack);
        if !missing.is_empty() {
            self.refuse_task(
                PersonField::Whole,
                trf("Answer {fields} before the person is saved.", &[("fields", &missing.join(", "))]),
            );
            return;
        }
        let Some(id) = task.which.clone() else {
            if self.add_person(shell, task.draft, birth, pack) {
                self.task = None;
            }
            return;
        };
        let Some(stored) = self.people().iter().find(|p| p.id == id).cloned() else {
            self.refuse_task(
                PersonField::Whole,
                tr("This person is no longer in the household. Choose another, or a new one.").to_owned(),
            );
            return;
        };
        let next = PersonRow { name: task.draft.name.trim().to_owned(), birth, pack, ..stored.clone() };
        if next == stored {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf("Changed {name}.", &[("name", &next.name)]);
        let household = self.household();
        let request = args(&PutPerson { household: &household, person: &next, policy: None });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_PERSON, request, &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// Adds a new person from the task's draft, whose name, date of birth and pack facts are checked: whether they were
    /// added. Each scenario is given the retirement and life expectancy typed with them, and none is made up (rule 15).
    fn add_person(&mut self, shell: &mut ShellModel, draft: PersonDraft, birth: Birth, pack: Value) -> bool {
        if !self.can_add_person() {
            self.refuse_task(
                PersonField::Whole,
                tr("A household has one or two people, so no one else can be added.").to_owned(),
            );
            return false;
        }
        let policy = match (self.has_scenarios(), draft.retirement, draft.life_expectancy) {
            (false, _, _) => None,
            (true, Some(retirement), Some(life_expectancy_age)) => {
                Some(PersonPolicyItem { retirement, life_expectancy_age })
            }
            (true, _, _) => {
                self.refuse_task(
                    PersonField::Whole,
                    tr("Type the retirement month and the life expectancy: each scenario is given them.").to_owned(),
                );
                return false;
            }
        };
        let Some(reading) = self.reading.as_ref() else { return false };
        let h = &reading.household;
        let taken: Vec<&str> =
            h.people.iter().map(|p| p.id.as_str()).chain(h.dependants.iter().map(|d| d.id.as_str())).collect();
        let id = new_id(&draft.name, &taken);
        let person = PersonRow { id, name: draft.name.trim().to_owned(), birth, pack };
        let household = h.id.clone();
        let done = trf("Added {name}.", &[("name", &person.name)]);
        let request = args(&PutPerson { household: &household, person: &person, policy: policy.as_ref() });
        let outcome = commit(shell, Some(reading), ADD_PERSON, request, &done);
        self.took(outcome)
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, which the task
    /// shows and announces while what was typed stays.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &outcome.context)).collect();
                self.said.extend(outcome.announcements());
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again, so it shows only
                // what is held. The task keeps its draft.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Shows a problem the screen found itself, such as why a removal was not asked, and announces it, since nothing
    /// else does: the shell toasts only a refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    /// Previews the removal of person `id` in the session the screen reads (the copy, in the what-if mode), so nothing
    /// changes until it is confirmed (C5). The household's only person, and a person the operation refuses to remove
    /// while something still names them, are not asked about: the screen says why.
    fn ask_remove(&mut self, id: &str) {
        if !self.can_remove_person() {
            self.refuse(trf(
                "{name} is the household's only person, and a household has one or two people, so they can't be removed.",
                &[("name", &self.person_name(id))],
            ));
            return;
        }
        let Some(reading) = &self.reading else { return };
        let household = reading.household.id.clone();
        let name = self.person_name(id);
        let request = Remove { household: &household, id, confirm: false };
        let preview = retirecraft_ops::call(&reading.session, REMOVE_PERSON, args(&request))
            .and_then(read::<RemovalPreview>)
            .map(|p| (p.changes, p.warnings));
        match preview {
            Ok((changes, warnings)) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal = PendingRemoval::of(REMOVE_PERSON, id, &name, &changes, &warnings, &scenarios);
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

    /// Removes the person asked about, as the preview said: the task closes, for there is nothing left to change.
    fn confirm_remove(&mut self, shell: &mut ShellModel) {
        let Some(removal) = self.removal.take() else { return };
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = Remove { household: &household, id: &removal.id, confirm: true };
        let outcome = commit(shell, self.reading.as_ref(), REMOVE_PERSON, args(&request), &done);
        if self.took(outcome) && self.task.as_ref().and_then(|t| t.which.as_deref()) == Some(removal.id.as_str()) {
            self.task = None;
        }
    }
}
