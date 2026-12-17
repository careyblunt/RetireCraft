//! The Events screen's task "Change a shared event in this plan" (docs/ui-style-guide.md §4, docs/07 §5.9, #507): which
//! shared event, then whether it happens in this plan, its start, its end and its amounts there, saved by one confirm
//! through `set_event_override`, the command the CLI and MCP use (AGENTS.md rule 14). Inside the task, "Reset to the
//! shared event" runs `clear_event_override` and "Make this plan's own" runs `detach_event`. Plain Rust: no egui. The
//! view is in [`super::override_task_view`].
//!
//! **What the draft is.** The draft is the plan's override as it is to be, whole: it starts from the override stored,
//! or from none. A field shows the override's value, or the shared event's as stored where the override sets none, and
//! a field changed sets the override's value. Nothing is saved until the confirm.
//!
//! **When it closes.** The task belongs to the household, the plan and the what-if mode it was opened in
//! ([`TaskPlace`]), and to its shared event as stored and the plan's override of it: once either is changed elsewhere,
//! the task closes and says so. A change to another event leaves it open.

use super::common::{Reading, commit, read_household};
use super::data::{
    Boundary, EventData, EventEndData, EventOverrideData, EventRow, EventScope, OfEvent, SetOverride, args,
};
use super::event_task::{fresh_events, point_problem, task_title};
use super::events::{EventKey, EventsIntent, EventsModel};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::shell::ShellModel;
use retirecraft_ops::events::{CLEAR_EVENT_OVERRIDE, DETACH_EVENT, SET_EVENT_OVERRIDE};

/// Which part of the task a problem is about, so it is said beside it (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideField {
    /// The first question: which shared event.
    Which,
    /// Its start in this plan.
    Start,
    /// Its end in this plan.
    End,
    /// The task as a whole: the plan, household or what-if mode it was opened in, the event changed elsewhere, a field
    /// that waits for its value, or a refusal of "Reset" or "Make this plan's own".
    Whole,
}

/// A shared event as this plan has it: what the task is bound to, and closes on once it is otherwise.
#[derive(Clone, Debug, PartialEq)]
pub struct InPlan {
    /// The shared event as stored, which every plan shares.
    pub shared: EventData,
    /// The plan's override of it, as stored.
    pub over: Option<EventOverrideData>,
    /// Whether it happens in the plan.
    pub enabled: bool,
    /// Whether the plan holds its own copy of it, made by "Make this plan's own": the shared event then stays off there.
    pub detached: bool,
}

impl InPlan {
    /// The shared event `id` as the plan whose rows are `rows` has it, from the shared events as stored, `shared`.
    fn of(id: &str, shared: &[EventData], rows: &[EventRow]) -> Option<InPlan> {
        let event = shared.iter().find(|e| e.id == id)?.clone();
        let row = rows.iter().find(|r| r.scope == EventScope::Household && r.event.id == id);
        Some(InPlan {
            shared: event,
            over: row.and_then(|r| r.over.clone()),
            enabled: row.is_none_or(|r| r.enabled),
            detached: rows.iter().any(|r| r.scope == EventScope::Scenario && r.event.id == id),
        })
    }

    /// Whether the plan has an override of it that "Reset to the shared event" can drop: not while the plan holds its
    /// own copy, whose shared event the override keeps off.
    pub fn resettable(&self) -> bool {
        self.over.is_some() && !self.detached
    }

    /// Whether the plan's override `over` leaves the shared event as stored: it happens, with the shared start, end and
    /// amounts. Saved, such an override changes nothing, so the plan has the shared event again instead.
    pub fn as_shared(&self, over: &EventOverrideData) -> bool {
        over.enabled.is_none_or(|on| on)
            && over.start.as_ref().is_none_or(|start| *start == self.shared.start)
            && over.end.as_ref().is_none_or(|end| Some(end) == self.shared.end.as_ref())
            && over.scale.is_none_or(|scale| (scale - 1.0).abs() < f64::EPSILON)
    }
}

/// Something the user asked of the task "Change a shared event in this plan".
#[derive(Clone, Debug, PartialEq)]
pub enum OverrideIntent {
    /// Open the task: on the household's one shared event, or with none chosen. A task with something typed is kept.
    Open,
    /// Choose the shared event, by its id: the fields start afresh.
    Choose(String),
    /// The draft changed.
    Edit(EventOverrideData),
    /// Whether a field waits for a value before it changes the draft, such as a start still being chosen: that counts
    /// as typed, and the confirm refuses while it waits.
    Hold(bool),
    /// Save the draft as the plan's override, through `set_event_override`.
    Confirm,
    /// Drop the plan's override, through `clear_event_override`: the plan has the shared event again.
    Reset,
    /// Make the shared event the plan's own, through `detach_event`.
    Detach,
    /// Close the task, dropping its draft.
    Close,
}

impl From<OverrideIntent> for EventsIntent {
    fn from(intent: OverrideIntent) -> Self {
        EventsIntent::Override(intent)
    }
}

/// The task "Change a shared event in this plan": the shared event chosen and the draft of the plan's override of it.
/// Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct OverrideTask {
    /// The shared event chosen, by its id; `None` until one is. A household of one shared event starts on it.
    pub which: Option<String>,
    /// The plan's override as it is to be.
    pub draft: EventOverrideData,
    /// The override as it was when the event was chosen: what the draft is compared with.
    start: EventOverrideData,
    /// Why the last confirm was refused, and the part it is about.
    pub problem: Option<(OverrideField, String)>,
    /// Why a request for another task found this one open with something typed and kept it, said at its top.
    pub kept: Option<String>,
    /// The shared event chosen, as this plan had it when it was chosen.
    stored: Option<InPlan>,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time the draft starts afresh.
    serial: u64,
    /// A field waits for a value before it changes the draft.
    held: bool,
}

impl OverrideTask {
    /// Whether the draft differs from the override as it was when the event was chosen, or a field waits for a value.
    pub fn changed(&self) -> bool {
        self.draft != self.start || self.held
    }

    /// Whether `draft` differs from the override as it was when the event was chosen: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &EventOverrideData) -> bool {
        *draft != self.start
    }

    /// Whether a field waits for its value.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The shared event chosen, as this plan had it when it was chosen.
    pub fn stored(&self) -> Option<&InPlan> {
        self.stored.as_ref()
    }

    /// Why the task must close now that the plan has the event chosen as `now`: the line to say once the shared event
    /// or the plan's override of it was changed or removed elsewhere, or `None` while it is as it was chosen, or none is.
    pub(super) fn changed_elsewhere(&self, now: Option<&InPlan>) -> Option<&'static str> {
        if self.which.is_none() || self.stored.as_ref() == now {
            return None;
        }
        Some(if self.changed() {
            tr(
                "This shared event or its change in this plan was changed elsewhere, so the task was closed, and what was typed was not saved.",
            )
        } else {
            tr("This shared event or its change in this plan was changed elsewhere, so the task was closed.")
        })
    }
}

/// What a command of the task runs on, read afresh from the shell.
struct Fresh {
    /// The plan's id.
    scenario: String,
    /// The shared event's id.
    id: String,
    /// The household as read.
    reading: Reading,
    /// The shared events as stored.
    shared: Vec<EventData>,
    /// The plan's rows.
    rows: Vec<EventRow>,
}

/// What the first question says of a shared event beside its name: how this plan has it.
fn plan_words(row: &EventRow, detached: bool) -> &'static str {
    match (detached, row.enabled, row.overridden) {
        (true, _, _) => tr("made this plan's own"),
        (false, false, _) => tr("switched off in this plan"),
        (false, true, true) => tr("changed in this plan"),
        (false, true, false) => tr("as every plan shares it"),
    }
}

/// A count as the plural rules take it.
fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

impl EventsModel {
    /// The task "Change a shared event in this plan", while it is open.
    pub fn override_task(&self) -> Option<&OverrideTask> {
        self.over_task.as_ref()
    }

    /// The shared events as this plan lists them, with their override.
    fn shared_rows(&self) -> impl Iterator<Item = &EventRow> {
        self.rows.iter().filter(|r| r.scope == EventScope::Household)
    }

    /// The shared event `id` as this plan has it now.
    pub fn in_plan(&self, id: &str) -> Option<InPlan> {
        InPlan::of(id, &self.shared, &self.rows)
    }

    /// The choices of the task's first question: each shared event by its name, told apart by "(2)" as the task "Add or
    /// change an event" tells them apart, with how this plan has it as the detail. There is no new one.
    pub fn override_items(&self) -> Vec<WhichItem<String>> {
        self.shared_rows()
            .map(|row| {
                let id = row.event.id.clone();
                let detached = self.in_plan(&id).is_some_and(|p| p.detached);
                let name = self.override_name(&id);
                WhichItem { key: id, name, detail: plan_words(row, detached).to_owned() }
            })
            .collect()
    }

    /// The name the first question gives the shared event `id`.
    pub fn override_name(&self, id: &str) -> String {
        self.task_item_name(&EventKey { scope: EventScope::Household, id: id.to_owned() })
    }

    /// The status of the task's tile (docs/ui-style-guide.md §3): how many shared events this plan changes, "Nothing
    /// yet" when it changes none, or, with no shared event, what it needs first. One the plan has made its own is not
    /// counted: the first question says so of it.
    pub fn override_tile_status(&self) -> TileStatus {
        if self.shared.is_empty() {
            return TileStatus::Needs(tr("Needs a shared event first").to_owned());
        }
        let own = |id: &str| self.rows.iter().any(|r| r.scope == EventScope::Scenario && r.event.id == id);
        match self.shared_rows().filter(|r| r.overridden && !own(&r.event.id)).count() {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(
                count(n),
                "{n} shared event changed in this plan",
                "{n} shared events changed in this plan",
            )),
        }
    }

    /// Carries out what the user asked of the task.
    pub(super) fn apply_override(&mut self, shell: &mut ShellModel, intent: OverrideIntent) {
        match intent {
            OverrideIntent::Open => self.open_override(),
            OverrideIntent::Choose(id) => self.choose_override(Some(id)),
            OverrideIntent::Edit(draft) => {
                let Some(task) = self.over_task.as_mut() else { return };
                // The user is answering, so what was said about the draft before no longer stands.
                if task.draft != draft {
                    task.problem = None;
                    self.problem = None;
                }
                task.draft = draft;
            }
            OverrideIntent::Hold(held) => {
                if let Some(task) = self.over_task.as_mut() {
                    task.held = held;
                }
            }
            OverrideIntent::Confirm => self.confirm_override(shell),
            OverrideIntent::Reset => self.reset_override(shell),
            OverrideIntent::Detach => self.detach_override(shell),
            OverrideIntent::Close => self.close_override(),
        }
    }

    /// Closes the task, dropping its draft, and what was refused with it.
    pub(super) fn close_override(&mut self) {
        self.over_task = None;
        self.problem = None;
    }

    /// The task on the shared event `which`, or on none, belonging to `place`.
    fn override_on(&mut self, which: Option<String>, place: TaskPlace) -> Option<OverrideTask> {
        self.reading.as_ref()?;
        let stored = match &which {
            Some(id) => Some(self.in_plan(id)?),
            None => None,
        };
        let start = stored.as_ref().and_then(|s| s.over.clone()).unwrap_or_default();
        self.task_serial += 1;
        Some(OverrideTask {
            which,
            draft: start.clone(),
            start,
            problem: None,
            kept: None,
            stored,
            place,
            serial: self.task_serial,
            held: false,
        })
    }

    /// Opens the task: on the household's one shared event, or with none chosen, since with more none is chosen for the
    /// user. A task with something typed is kept, and says why.
    fn open_override(&mut self) {
        if self.over_task.as_ref().is_some_and(OverrideTask::changed) {
            self.keep_override(tr(
                "Change a shared event in this plan is still open with what was typed: save it or cancel it first.",
            ));
            return;
        }
        // One task screen at a time: "Add or change an event" with something typed is kept, and says why; with nothing
        // typed it gives way.
        if let Some(task) = self.task.as_mut() {
            if task.changed() {
                // Named as its tile names it: a life-event tile's task by its own title (#505).
                let why = trf(
                    "{task} is still open with what was typed: save it or cancel it, then change the shared event.",
                    &[("task", task_title(task.preset))],
                );
                self.said.push(why.clone());
                task.kept = Some(why);
                self.heading_focus = true;
                return;
            }
            self.task = None;
            self.removal = None;
        }
        let only = match self.shared.as_slice() {
            [only] => Some(only.id.clone()),
            _ => None,
        };
        let place = self.shell_at.clone();
        if let Some(task) = self.override_on(only, place) {
            self.over_task = Some(task);
            // What the hub said before belongs to it, not to this task.
            self.problem = None;
        }
    }

    /// Chooses the shared event `which`: the fields show its values, and what was typed for the one before is dropped.
    fn choose_override(&mut self, which: Option<String>) {
        let Some(place) = self.over_task.as_ref().map(|t| t.place.clone()) else { return };
        if which.as_ref().is_some_and(|id| self.in_plan(id).is_none()) {
            return;
        }
        if let Some(task) = self.override_on(which, place) {
            self.over_task = Some(task);
            self.problem = None;
        }
    }

    /// Keeps the task over a request for another, and says `why`, in the live region and at its top; its heading takes
    /// the focus once the screen is drawn.
    fn keep_override(&mut self, why: &str) {
        self.said.push(why.to_owned());
        if let Some(task) = self.over_task.as_mut() {
            task.kept = Some(why.to_owned());
        }
        self.heading_focus = true;
    }

    /// Whether the task gives way to another task, or to an event opened elsewhere: with nothing typed it closes; with
    /// something typed it is kept and says `why` (docs/ui-style-guide.md §4). `true` when there is no task, or it gave
    /// way.
    pub(super) fn override_gives_way(&mut self, why: &str) -> bool {
        match &self.over_task {
            None => true,
            Some(task) if task.changed() => {
                self.keep_override(why);
                false
            }
            Some(_) => {
                self.close_override();
                true
            }
        }
    }

    /// Closes the task once the household, the plan or the what-if mode it belongs to is another, as `here` says, or
    /// once its shared event or the plan's override of it was changed elsewhere, as the screen has just read it.
    pub(super) fn close_override_if_moved(&mut self, here: &TaskPlace) {
        let Some(task) = &self.over_task else { return };
        let said = task.place.closes(here, task.changed()).or_else(|| {
            let now = task.which.as_deref().and_then(|id| self.in_plan(id));
            task.changed_elsewhere(now.as_ref())
        });
        if let Some(said) = said {
            self.said.push(said.to_owned());
            self.close_override();
        }
    }

    /// Refuses the task's confirm, or its reset or detach: says why beside `field`, and announces it (rule 21).
    fn refuse_override(&mut self, field: OverrideField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.over_task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// What a command of the task runs on, read afresh from the shell. Else the part a refusal is about and why: the
    /// task no longer belongs where the shell is, no event is chosen, there is no plan, or the event was changed
    /// elsewhere since it was chosen (a backstop to the task closing when that is read).
    fn override_fresh(&self, shell: &ShellModel, task: &OverrideTask) -> Result<Fresh, (OverrideField, String)> {
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return Err((OverrideField::Whole, why.to_owned()));
        }
        let Some(id) = task.which.clone() else {
            return Err((OverrideField::Which, tr("Choose the shared event to change in this plan.").to_owned()));
        };
        let Some(scenario) = self.scenario.clone() else {
            return Err((
                OverrideField::Whole,
                tr("The household has no plan, so a shared event can't be changed in one.").to_owned(),
            ));
        };
        let fresh = read_household(shell).map_err(|error| {
            let why = trf(
                "The household could not be read, so nothing was saved: {message} ({code})",
                &[("message", &tr_text(&error.to_string())), ("code", error.code())],
            );
            (OverrideField::Whole, why)
        })?;
        let (shared, rows) = fresh_events(&fresh, Some(&scenario)).map_err(|why| (OverrideField::Whole, why))?;
        if InPlan::of(&id, &shared, &rows) != task.stored {
            let why = tr(
                "This shared event or its change in this plan was changed elsewhere since it was chosen, so nothing was saved. Close the task and open it again.",
            );
            return Err((OverrideField::Whole, why.to_owned()));
        }
        Ok(Fresh { scenario, id, reading: fresh, shared, rows })
    }

    /// Why the draft's start or end in this plan can't be, beside the field it is about, as the task "Add or change an
    /// event" refuses them: a start from the event itself, an end at its own end, a point dated from an event that is not
    /// on in this plan, or from the end of an event with no end. Only a point the task sets is checked, so a stored one
    /// is left as it is (#337, #357, #384).
    fn override_points(
        &self,
        task: &OverrideTask,
        id: &str,
        (shared, rows): (&[EventData], &[EventRow]),
    ) -> Option<(OverrideField, String)> {
        let (follow, open) = super::event_task::followed(EventScope::Scenario, shared, rows);
        let names = self.names();
        let named = |id: &str| names.events.get(id).cloned().unwrap_or_else(|| id.to_owned());
        if task.draft.start != task.start.start
            && let Some(start) = &task.draft.start
            && let Some(why) = point_problem(start, false, Some(id), (&follow, &open), named)
        {
            return Some((OverrideField::Start, why));
        }
        if task.draft.end != task.start.end
            && let Some(EventEndData::Until(point)) = &task.draft.end
            && let Some(why) = point_problem(point, true, Some(id), (&follow, &open), named)
        {
            return Some((OverrideField::End, why));
        }
        None
    }

    /// Confirms the task: saves the draft as the plan's override through one `set_event_override` (AGENTS.md rule 14).
    /// A draft as it was when the event was chosen saves nothing, and says so. A draft that leaves the shared event as
    /// stored, such as one switched back on, drops the override through one `clear_event_override` instead, so the plan
    /// has the shared event again. On success the task closes; on a refusal
    /// it stays open with its draft, and says why beside the part it is about.
    fn confirm_override(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.over_task.clone() else { return };
        let Fresh { scenario, id, reading: fresh, shared, rows } = match self.override_fresh(shell, &task) {
            Ok(found) => found,
            Err((field, why)) => return self.refuse_override(field, why),
        };
        // The plan holds its own copy of the shared event, which keeps the shared event off there: an override saved now
        // could switch it on beside the copy. The task's fields are hidden then, but a direct intent can still reach here.
        if task.stored.as_ref().is_some_and(|s| s.detached) {
            let why = trf(
                "{plan} has its own copy of {name}, so the shared event can't be changed there: change the copy with Add or change an event.",
                &[("plan", &self.scenario_name()), ("name", &self.override_name(&id))],
            );
            return self.refuse_override(OverrideField::Whole, why);
        }
        if task.held {
            let why =
                tr("A field still waits for its value: finish it, or change it back, as the line beside it says.");
            return self.refuse_override(OverrideField::Whole, why.to_owned());
        }
        if task.draft == task.start {
            self.close_override();
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        if let Some(stored) = task.stored.as_ref().filter(|s| s.as_shared(&task.draft)) {
            if stored.resettable() {
                return self.clear_in_plan(shell, &fresh, &scenario, id);
            }
            if stored.over.is_none() {
                self.close_override();
                self.said.push(tr("Nothing was changed.").to_owned());
                return;
            }
        }
        if let Some((field, why)) = self.override_points(&task, &id, (&shared, &rows)) {
            return self.refuse_override(field, why);
        }
        let name = self.override_name(&id);
        let done = trf("Changed {name} in {plan} only.", &[("name", &name), ("plan", &self.scenario_name())]);
        let household = fresh.household.id.clone();
        let request = SetOverride { household: &household, scenario: &scenario, event: &id, over: &task.draft };
        let outcome = commit(shell, Some(&fresh), SET_EVENT_OVERRIDE, args(&request), &done);
        if self.took(outcome) {
            self.over_task = None;
        }
    }

    /// Drops the plan's override of the shared event chosen through `clear_event_override`: the plan has the shared
    /// event again. Only while it has an override, and not while it holds its own copy. On success the task closes.
    fn reset_override(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.over_task.clone() else { return };
        let Fresh { scenario, id, reading: fresh, .. } = match self.override_fresh(shell, &task) {
            Ok(found) => found,
            Err((field, why)) => return self.refuse_override(field, why),
        };
        if !task.stored.as_ref().is_some_and(InPlan::resettable) {
            let why = tr("This plan has the shared event as it is, so there is nothing to reset.");
            return self.refuse_override(OverrideField::Whole, why.to_owned());
        }
        self.clear_in_plan(shell, &fresh, &scenario, id);
    }

    /// Drops the plan's override of the shared event `id` through `clear_event_override`, as read in `fresh`; on success
    /// the task closes.
    fn clear_in_plan(&mut self, shell: &mut ShellModel, fresh: &Reading, scenario: &str, id: String) {
        let name = self.override_name(&id);
        let done =
            trf("{name} in {plan} is the shared event again.", &[("name", &name), ("plan", &self.scenario_name())]);
        let household = fresh.household.id.clone();
        let request = OfEvent { household: &household, scenario, event: &id };
        let outcome = commit(shell, Some(fresh), CLEAR_EVENT_OVERRIDE, args(&request), &done);
        if self.took(outcome) {
            self.over_task = None;
            self.revision += 1;
        }
    }

    /// Makes the shared event chosen the plan's own through `detach_event`: the plan holds a copy, with its changes, and
    /// the shared event is switched off there. Only while it happens in the plan. On success the task closes, and the
    /// copy is the event shown.
    fn detach_override(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.over_task.clone() else { return };
        let Fresh { scenario, id, reading: fresh, .. } = match self.override_fresh(shell, &task) {
            Ok(found) => found,
            Err((field, why)) => return self.refuse_override(field, why),
        };
        if !task.stored.as_ref().is_some_and(|s| s.enabled && !s.detached) {
            let why = tr("A shared event switched off in this plan can't be made its own: switch it on first.");
            return self.refuse_override(OverrideField::Whole, why.to_owned());
        }
        let name = self.override_name(&id);
        let done = trf(
            "{name} is now {plan}'s own: later changes to the shared event don't reach it there.",
            &[("name", &name), ("plan", &self.scenario_name())],
        );
        let household = fresh.household.id.clone();
        let request = OfEvent { household: &household, scenario: &scenario, event: &id };
        let outcome = commit(shell, Some(&fresh), DETACH_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.over_task = None;
            self.revision += 1;
        }
    }
}

/// The start the plan has for `shared` under `over`: the override's, or the shared event's as stored.
pub fn start_in_plan<'a>(shared: &'a EventData, over: &'a EventOverrideData) -> &'a Boundary {
    over.start.as_ref().unwrap_or(&shared.start)
}

/// The end the plan has for `shared` under `over`: the override's, or the shared event's as stored.
pub fn end_in_plan<'a>(shared: &'a EventData, over: &'a EventOverrideData) -> Option<&'a EventEndData> {
    over.end.as_ref().or(shared.end.as_ref())
}

/// The confirm's guards, which the task closing on a refresh stands in front of: [`EventsModel::apply`] reads the shell
/// first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::events::{ADD_EVENT, UPDATE_EVENT};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// The shared event "fees", as stored, with a note `note`.
    fn fees(note: &str) -> serde_json::Value {
        json!({
            "id": "fees", "name": "Fees", "category": "Other", "about": null, "start": "PlanStart",
            "end": { "For": { "months": 24 } }, "effects": [], "note": note,
        })
    }

    /// A shell over the England sample with the shared event "fees", its amounts in the plan at three quarters, and a
    /// model over it with the task open on it and its amounts in this plan halved.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        shell.command(ADD_EVENT, json!({ "household": id, "scope": "household", "event": fees("") }))?;
        let scenario = shell.scenario().ok_or("a plan")?.to_owned();
        let over = json!({ "household": id, "scenario": scenario, "event": "fees", "override": { "scale": 0.75 } });
        shell.command(SET_EVENT_OVERRIDE, over)?;
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        model.apply(&mut shell, OverrideIntent::Open.into());
        let task = model.override_task().ok_or("the task opens")?;
        assert_eq!(task.which.as_deref(), Some("fees"), "on the one shared event");
        let draft = EventOverrideData { scale: Some(0.5), ..EventOverrideData::default() };
        model.apply(&mut shell, OverrideIntent::Edit(draft).into());
        Ok((dir, shell, model))
    }

    /// The plan's override of "fees" as the shell holds it now.
    fn held(shell: &ShellModel) -> Option<EventOverrideData> {
        let fresh = read_household(shell).ok()?;
        let (shared, rows) = fresh_events(&fresh, shell.scenario()).ok()?;
        InPlan::of("fees", &shared, &rows)?.over
    }

    #[test]
    fn a_confirm_after_the_what_if_mode_changed_unread_is_refused_and_nothing_is_saved() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_override(&mut shell);
        let problem = model.override_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((OverrideField::Whole, why)) if why.contains("What-if")),
            "the place guard refuses: {problem:?}"
        );
        assert!(shell.what_if_edits().is_empty(), "nothing is held in the what-if copy");
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(held(&shell).and_then(|o| o.scale), Some(0.75), "nor saved");
        Ok(())
    }

    /// Review fix (#518, in #510): with the plan holding its own copy of the shared event, the confirm refuses a draft
    /// that would switch the shared event back on beside the copy, though the task's fields are hidden then: an intent
    /// can still ask for it.
    #[test]
    fn a_confirm_on_a_shared_event_the_plan_holds_its_own_copy_of_is_refused_and_nothing_is_sent() -> Got<()> {
        let (_dir, mut shell, _) = typed_task()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let scenario = shell.scenario().ok_or("a plan")?.to_owned();
        shell.command(DETACH_EVENT, json!({ "household": id, "scenario": scenario, "event": "fees" }))?;
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        model.apply(&mut shell, OverrideIntent::Open.into());
        let detached = model.override_task().and_then(OverrideTask::stored).is_some_and(|s| s.detached);
        assert!(detached, "the task is on the shared event the plan holds its own copy of");
        let on = EventOverrideData { enabled: Some(true), ..EventOverrideData::default() };
        model.apply(&mut shell, OverrideIntent::Edit(on).into());
        let generation = shell.generation();
        model.confirm_override(&mut shell);
        let problem = model.override_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((OverrideField::Whole, why)) if why.contains("its own copy")),
            "the confirm refuses: {problem:?}"
        );
        assert_eq!(shell.generation(), generation, "and nothing is sent");
        Ok(())
    }

    #[test]
    fn a_confirm_reset_or_detach_after_the_event_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        for intent in [OverrideIntent::Confirm, OverrideIntent::Reset, OverrideIntent::Detach] {
            let (_dir, mut shell, mut model) = typed_task()?;
            let id = sample::UK_ENGLAND_COUPLE;
            shell.command(UPDATE_EVENT, json!({ "household": id, "scope": "household", "event": fees("Changed") }))?;
            let generation = shell.generation();
            match intent {
                OverrideIntent::Confirm => model.confirm_override(&mut shell),
                OverrideIntent::Reset => model.reset_override(&mut shell),
                _ => model.detach_override(&mut shell),
            }
            let problem = model.override_task().and_then(|t| t.problem.clone());
            assert!(
                matches!(&problem, Some((OverrideField::Whole, why)) if why.contains("changed elsewhere")),
                "{intent:?}: the backstop refuses: {problem:?}"
            );
            assert_eq!(shell.generation(), generation, "{intent:?}: and nothing is sent");
        }
        Ok(())
    }
}
