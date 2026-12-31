//! The Plans hub's tasks, on the model's side (docs/ui-style-guide.md §3, §4, #558). Plain Rust: no egui. The view of
//! them is in [`super::super::scenarios_tasks_view`].
//!
//! Each task holds a draft of what it changes and the plan, household and what-if mode it was opened in
//! ([`TaskPlace`]); nothing reaches the household before the confirm. The confirm runs the commands the CLI and MCP
//! use, the ones the screen's fields sent one by one before the hub became tiles (AGENTS.md rule 14):
//!
//! | Task | Commands |
//! |---|---|
//! | Copy, rename or delete a plan | `rename_scenario`, `clone_scenario`; Delete asks `delete_scenario` first |
//! | Retirement and life expectancy | `set_policy`, `set_assumptions` (the survivor share) |
//! | Inflation and returns | `set_assumptions` |
//! | Country rules for this plan | `set_scenario_pack` |
//! | Moves between regions | `set_moves` |
//! | Try a change | `set_policy`, `update_stream`, `set_assumptions` and `add_event`, `update_event` or `remove_event` (Stop saving from…), held on the what-if copy |
//!
//! "Try a change" holds [`TryDraft`], one field for each change it can try, so another is added as another field of
//! the draft, another control in its view and another step of its confirm.

use super::super::common::{Names, boundary_words, people_names};
use super::super::data::{Assumptions, RegionMoveData};
use super::super::stop_saving::{self, Outcome as Stopped};
use super::super::task::{TaskPlace, TileStatus};
use super::{MoveDraft, PersonDates, ScenariosModel};
use crate::i18n::{tr, trf, trn};
use crate::shell::model::create::{Figure, Figures, asked};
use crate::shell::results::Month;
use crate::shell::{Intent, ShellModel};
use retirecraft_ops::Assumption;
use serde_json::Value;

/// A task of the Plans hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanTaskKind {
    /// Copy, rename or delete a plan.
    Manage,
    /// Each person's retirement month and life expectancy, and the spending after a death.
    Dates,
    /// Inflation and the returns.
    Figures,
    /// The pack's decisions for the plan.
    Rules,
    /// Dated moves between regions.
    Moves,
    /// The what-if sliders.
    Try,
}

impl PlanTaskKind {
    /// Every task, in the order the hub's tiles are in.
    pub const ALL: [PlanTaskKind; 6] = [
        PlanTaskKind::Manage,
        PlanTaskKind::Dates,
        PlanTaskKind::Figures,
        PlanTaskKind::Rules,
        PlanTaskKind::Moves,
        PlanTaskKind::Try,
    ];

    /// The task, as its tile and its button name it.
    pub fn title(self) -> &'static str {
        match self {
            PlanTaskKind::Manage => tr("Copy, rename or delete a plan"),
            PlanTaskKind::Dates => tr("Retirement and life expectancy"),
            PlanTaskKind::Figures => tr("Inflation and returns"),
            PlanTaskKind::Rules => tr("Country rules for this plan"),
            PlanTaskKind::Moves => tr("Moves between regions"),
            PlanTaskKind::Try => tr("Try a change"),
        }
    }

    /// One sentence saying what the task does.
    pub fn description(self) -> &'static str {
        match self {
            PlanTaskKind::Manage => tr("Copies a plan, renames one, or deletes one."),
            PlanTaskKind::Dates => tr("Sets when each person retires and the age the plan assumes they live to."),
            PlanTaskKind::Figures => tr("Sets the yearly inflation and the returns this plan assumes."),
            PlanTaskKind::Rules => tr("Sets the choices this country's rules ask of the plan."),
            PlanTaskKind::Moves => tr("Sets the dates the household moves to another region."),
            PlanTaskKind::Try => tr("Tries a change on a copy, to be shown on every results screen, saving nothing."),
        }
    }
}

/// What "Copy, rename or delete a plan" holds: which plan, whether it is copied or renamed, and the name.
#[derive(Clone, Debug, PartialEq)]
pub struct ManageDraft {
    /// The id of the plan chosen.
    pub plan: String,
    /// Whether the plan is copied; else it is renamed.
    pub copy: bool,
    /// The name typed.
    pub name: String,
    /// The name the field starts with for this choice: the plan's own, or "<plan> (copy)".
    default_name: String,
}

impl ManageDraft {
    /// The draft for `plan`, named `name`, renamed or copied: the name starts at the default for that choice.
    pub fn of(plan: &str, name: &str, copy: bool) -> Self {
        let default_name = if copy { trf("{plan} (copy)", &[("plan", name)]) } else { name.to_owned() };
        ManageDraft { plan: plan.to_owned(), copy, name: default_name.clone(), default_name }
    }

    /// Whether the name differs from the one the field starts with.
    pub fn typed(&self) -> bool {
        self.name != self.default_name
    }
}

/// What "Retirement and life expectancy" holds: each person's dates in the plan, and the survivor share.
#[derive(Clone, Debug, PartialEq)]
pub struct DatesDraft {
    /// Each person's retirement month and life expectancy in the plan.
    pub people: Vec<PersonDates>,
    /// The share of spending that continues after the first death, for a couple's plan; `None` when the plan does not
    /// use one.
    pub survivor: Option<Option<f64>>,
}

/// What "Moves between regions" holds: the plan's moves, and the new one being filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct MovesDraft {
    /// The moves the plan will have, in order.
    pub moves: Vec<RegionMoveData>,
    /// A move to add, once it is filled in.
    pub new: MoveDraft,
}

/// What "Try a change" holds: one field for each change the task tries (docs/ui-style-guide.md §4).
#[derive(Clone, Debug, PartialEq)]
pub struct TryDraft {
    /// Each person's retirement age, by person id.
    pub ages: Vec<(String, u8)>,
    /// The spending, as a share of the spending as saved.
    pub spending: f64,
    /// The shift of every mean return from the saved one.
    pub shift: f64,
    /// The month every contribution stops from ("Stop saving from…"); `None` when they do not stop.
    pub stop: Option<Month>,
    /// The stop held leaves out an account that has a contribution now, and the confirm is to bring it up to date.
    pub refresh_stop: bool,
}

/// What an open task's fields hold.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanDraft {
    /// "Copy, rename or delete a plan".
    Manage(ManageDraft),
    /// "Retirement and life expectancy".
    Dates(DatesDraft),
    /// "Inflation and returns": the plan's assumptions, whole.
    Figures(Box<Assumptions>),
    /// "Country rules for this plan": the plan's pack decisions, whole.
    Rules(Value),
    /// "Moves between regions".
    Moves(MovesDraft),
    /// "Try a change".
    Try(TryDraft),
}

impl PlanDraft {
    /// The task the draft is of.
    pub fn kind(&self) -> PlanTaskKind {
        match self {
            PlanDraft::Manage(_) => PlanTaskKind::Manage,
            PlanDraft::Dates(_) => PlanTaskKind::Dates,
            PlanDraft::Figures(_) => PlanTaskKind::Figures,
            PlanDraft::Rules(_) => PlanTaskKind::Rules,
            PlanDraft::Moves(_) => PlanTaskKind::Moves,
            PlanDraft::Try(_) => PlanTaskKind::Try,
        }
    }
}

/// An open task: its draft, what it started from, and where it belongs. Nothing reaches the household until it is
/// confirmed.
#[derive(Clone, Debug)]
pub struct PlanTask {
    /// What the fields hold.
    pub draft: PlanDraft,
    /// What the task started from: what the draft is compared with to know whether anything was typed.
    start: PlanDraft,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time a task opens, so its fields start afresh.
    serial: u64,
    /// A confirm was refused partway: the commits its earlier steps made are the task's own, so the next read of the
    /// household takes what it holds as what the task started from, and they never count as a change elsewhere.
    rebase: bool,
    /// A confirm is running its steps: each commit is the task's own.
    confirming: bool,
}

impl PlanTask {
    /// The task the draft is of.
    pub fn kind(&self) -> PlanTaskKind {
        self.draft.kind()
    }

    /// Moves on each time a task opens.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Whether something was typed that confirming would change.
    pub fn typed(&self) -> bool {
        self.differs(&self.draft)
    }

    /// Whether `draft`, which may be one edited in this pass and not yet the task's, differs from what the task started
    /// from. A name the field starts with, or a plan chosen, is nothing typed.
    pub fn differs(&self, draft: &PlanDraft) -> bool {
        match draft {
            PlanDraft::Manage(manage) => manage.typed(),
            other => *other != self.start,
        }
    }
}

/// The yearly figures differ by more than the sliders' step.
fn moved(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-9
}

impl ScenariosModel {
    /// The draft each task starts from, over the current plan as it is; `None` when the task can't be done there.
    pub fn start_draft(&self, kind: PlanTaskKind) -> Option<PlanDraft> {
        let plan = self.current()?;
        match kind {
            PlanTaskKind::Manage => Some(PlanDraft::Manage(ManageDraft::of(&plan.id, &plan.name, false))),
            PlanTaskKind::Dates => {
                let people = self.dates();
                if people.is_empty() {
                    return None;
                }
                let survivor = self.plan_assumptions().first().map(|a| a.value);
                Some(PlanDraft::Dates(DatesDraft { people, survivor }))
            }
            PlanTaskKind::Figures => self.figures().map(|_| PlanDraft::Figures(Box::new(plan.assumptions.clone()))),
            PlanTaskKind::Rules => self.decisions().map(|(_, values)| {
                PlanDraft::Rules(if values.is_null() { Value::Object(serde_json::Map::new()) } else { values.clone() })
            }),
            PlanTaskKind::Moves => (!self.regions().is_empty() || !plan.moves.is_empty())
                .then(|| PlanDraft::Moves(MovesDraft { moves: plan.moves.clone(), new: MoveDraft::default() })),
            PlanTaskKind::Try => self.sliders().map(|s| {
                let ages = s.ages.iter().map(|a| (a.person.clone(), a.age)).collect();
                PlanDraft::Try(TryDraft {
                    ages,
                    spending: s.spending,
                    shift: s.return_shift,
                    stop: self.stopped(),
                    refresh_stop: false,
                })
            }),
        }
    }

    /// The tile's status line for `kind`, or `None` when the task can't be done in the current plan, so its tile is
    /// left out (docs/ui-style-guide.md §3).
    pub fn tile_status(&self, kind: PlanTaskKind) -> Option<TileStatus> {
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        self.start_draft(kind)?;
        let plan = self.current()?;
        Some(match kind {
            PlanTaskKind::Manage => TileStatus::Count(trn(count(self.scenarios().len()), "{n} plan", "{n} plans")),
            PlanTaskKind::Dates => {
                let set = self.dates().iter().filter(|p| p.dates.is_some()).count();
                if set == 0 {
                    TileStatus::Nothing
                } else {
                    TileStatus::Count(trn(count(set), "Dates set for {n} person", "Dates set for {n} people"))
                }
            }
            PlanTaskKind::Figures => {
                let figures = self.figures_of(&plan.assumptions);
                let missing = asked().filter(|a| matches!(figures.figure(*a), Figure::NotEntered)).count();
                if missing == 0 {
                    TileStatus::Count(tr("Every figure is entered").to_owned())
                } else {
                    TileStatus::Attention(trn(count(missing), "{n} figure not entered", "{n} figures not entered"))
                }
            }
            PlanTaskKind::Rules => {
                let chosen = plan.pack.as_object().map_or(0, serde_json::Map::len);
                if chosen == 0 {
                    TileStatus::Nothing
                } else {
                    TileStatus::Count(trn(count(chosen), "{n} choice made", "{n} choices made"))
                }
            }
            PlanTaskKind::Moves => {
                if plan.moves.is_empty() {
                    TileStatus::Nothing
                } else {
                    TileStatus::Count(trn(count(plan.moves.len()), "{n} move", "{n} moves"))
                }
            }
            PlanTaskKind::Try => TileStatus::Count(if self.what_if_base.is_some() {
                tr("What-if is on: changes are held").to_owned()
            } else {
                tr("Nothing tried").to_owned()
            }),
        })
    }

    /// Opens the task `kind` on the current plan as it is. One already open stays as it is.
    pub(super) fn open_task(&mut self, shell: &ShellModel, kind: PlanTaskKind) {
        if self.task.is_some() || self.reading.is_none() {
            return;
        }
        let Some(start) = self.start_draft(kind) else { return };
        self.task_serial += 1;
        self.task = Some(PlanTask {
            draft: start.clone(),
            start,
            place: TaskPlace::of(shell),
            serial: self.task_serial,
            rebase: false,
            confirming: false,
        });
        // A problem the hub showed is not the task's.
        self.problem = None;
        self.stop_problem = None;
    }

    /// Takes what the open task's fields hold. What was said about the draft before no longer stands once the user
    /// answers.
    pub(super) fn edit_task(&mut self, draft: PlanDraft) {
        let Some(task) = self.task.as_mut() else { return };
        if task.draft.kind() != draft.kind() {
            return;
        }
        if task.draft != draft {
            self.problem = None;
            self.stop_problem = None;
        }
        // Emptying the month, by keyboard or with "Don't stop saving", is said, and what it does with it.
        if let (PlanDraft::Try(was), PlanDraft::Try(now)) = (&task.draft, &draft)
            && was.stop.is_some()
            && now.stop.is_none()
        {
            self.said.push(tr("The month to stop saving from is empty. Confirm to take the stop back.").to_owned());
        }
        if let (PlanDraft::Try(was), PlanDraft::Try(now)) = (&task.draft, &draft)
            && now.refresh_stop
            && !was.refresh_stop
        {
            self.said.push(tr("The change will cover every account when you confirm.").to_owned());
        }
        task.draft = draft;
    }

    /// Closes the open task, dropping what was typed.
    pub(super) fn close_task(&mut self) {
        self.task = None;
        self.problem = None;
        self.stop_problem = None;
    }

    /// Closes the task once the household, the plan or the what-if mode is another than the one it was opened in, and
    /// says why (docs/ui-style-guide.md §4). Read on every refresh.
    pub(super) fn close_task_if_moved(&mut self, shell: &ShellModel) {
        let Some(task) = &self.task else { return };
        if let Some(said) = task.place.closes(&TaskPlace::of(shell), task.typed()) {
            self.said.push(said.to_owned());
            self.task = None;
            self.problem = None;
            self.stop_problem = None;
        }
    }

    /// Closes the task once what it is about is gone: the plan it renames, copies or deletes.
    pub(super) fn close_task_if_gone(&mut self) {
        let gone = match self.task.as_ref().map(|t| &t.draft) {
            Some(PlanDraft::Manage(manage)) => !self.scenarios().iter().any(|s| s.id == manage.plan),
            Some(_) => self.current().is_none(),
            None => false,
        };
        if gone {
            self.task = None;
            return;
        }
        // The commits of a confirm refused partway are the task's own: it starts again from what they left.
        if self.task.as_ref().is_some_and(|t| t.rebase || t.confirming) {
            self.rebase_task();
            return;
        }
        // What the task started from was changed elsewhere, by Undo, another screen or a command: what it holds is stale.
        if self.changed_elsewhere() {
            self.said.push(self.changed_text());
            self.task = None;
            self.problem = None;
            self.stop_problem = None;
        }
    }

    /// Takes what the plan holds now as what the open task started from, so what its own commits made is not taken for
    /// a change elsewhere.
    fn rebase_task(&mut self) {
        let fresh = self.task.as_ref().and_then(|t| self.start_draft(t.kind()));
        if let Some(task) = self.task.as_mut() {
            task.rebase = false;
            if let Some(fresh) = fresh {
                task.start = fresh;
            }
        }
    }

    /// Said when the open task is closed because what it started from was changed elsewhere; what was typed is said
    /// not to be saved only when something was typed.
    fn changed_text(&self) -> String {
        if self.task.as_ref().is_some_and(PlanTask::typed) {
            tr("This plan was changed elsewhere, so its task was closed, and what was typed was not saved.").to_owned()
        } else {
            tr("This plan was changed elsewhere, so its task was closed.").to_owned()
        }
    }

    /// Whether the plan's data the open task started from is other than it was when the task opened.
    fn changed_elsewhere(&self) -> bool {
        let Some(task) = &self.task else { return false };
        self.start_draft(task.kind()).is_none_or(|now| now != task.start)
    }

    /// Confirms the open task: runs its commands. On success it closes and the commands' own words are announced; on a
    /// refusal it stays open with what was typed, and says why.
    pub(super) fn confirm_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is saved in another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse(why.to_owned());
        }
        // A backstop for a task that is still open though what it started from was changed.
        if self.changed_elsewhere() {
            self.said.push(self.changed_text());
            self.task = None;
            return;
        }
        // A copy is made whatever its name; a rename to the name the plan has, and a draft as it started, change nothing.
        let changed = match &task.draft {
            PlanDraft::Manage(manage) => manage.copy || manage.typed() || !self.can_rename_or_copy(&manage.plan),
            draft => *draft != task.start,
        };
        let before = super::stamp(shell);
        if let Some(open) = self.task.as_mut() {
            open.confirming = true;
        }
        let done = if changed { self.run_task(shell, &task) } else { true };
        if let Some(open) = self.task.as_mut() {
            open.confirming = false;
        }
        if !done {
            // Steps that were taken before the refusal are the task's own commits.
            // They are taken as the task's start at once, not left for a later read, so an Undo afterwards is a change
            // elsewhere.
            if super::stamp(shell) != before {
                if let Some(open) = self.task.as_mut() {
                    open.rebase = true;
                }
                self.refresh(shell);
                self.rebase_task();
            }
            return;
        }
        if !changed {
            self.said.push(tr("Nothing was changed.").to_owned());
        }
        self.task = None;
        self.problem = None;
        self.stop_problem = None;
    }

    /// Runs the commands of `task`, each only if it changes something. Whether none was refused.
    fn run_task(&mut self, shell: &mut ShellModel, task: &PlanTask) -> bool {
        match (&task.draft, &task.start) {
            (PlanDraft::Manage(draft), _) => self.confirm_manage(shell, draft),
            (PlanDraft::Dates(draft), PlanDraft::Dates(start)) => {
                for (now, was) in draft.people.iter().zip(&start.people) {
                    if let Some(dates) = now.dates
                        && now.dates != was.dates
                        && !self.set_dates(shell, &now.person, dates)
                    {
                        return false;
                    }
                }
                match draft.survivor {
                    Some(share) if draft.survivor != start.survivor => {
                        self.set_figure(shell, Assumption::SurvivorExpenseFactor, share)
                    }
                    _ => true,
                }
            }
            (PlanDraft::Figures(draft), _) => {
                let done = trf(
                    "Changed the inflation and returns of {plan}.",
                    &[("plan", &self.current().map(|p| p.name.clone()).unwrap_or_default())],
                );
                self.set_assumptions(shell, draft, &done)
            }
            (PlanDraft::Rules(draft), PlanDraft::Rules(start)) => {
                let (now, was) = (draft.as_object(), start.as_object());
                let empty = serde_json::Map::new();
                let (now, was) = (now.unwrap_or(&empty), was.unwrap_or(&empty));
                let mut edits: Vec<(String, Value)> =
                    now.iter().filter(|(k, v)| was.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect();
                edits.extend(was.keys().filter(|k| !now.contains_key(*k)).map(|k| (k.clone(), Value::Null)));
                self.set_decisions(shell, edits)
            }
            (PlanDraft::Moves(draft), _) => self.confirm_moves(shell, draft),
            (PlanDraft::Try(draft), PlanDraft::Try(start)) => self.confirm_try(shell, draft, start),
            _ => true,
        }
    }

    /// Renames or copies the plan chosen, as the draft says.
    fn confirm_manage(&mut self, shell: &mut ShellModel, draft: &ManageDraft) -> bool {
        if !self.can_rename_or_copy(&draft.plan) {
            self.refuse(self.what_if_limits().unwrap_or_default());
            return false;
        }
        if draft.copy {
            self.make_clone(shell, &draft.plan, &draft.name)
        } else {
            self.rename(shell, &draft.plan, &draft.name)
        }
    }

    /// Sets the moves the draft holds: its list, then the new move when it is filled in.
    fn confirm_moves(&mut self, shell: &mut ShellModel, draft: &MovesDraft) -> bool {
        let Some(plan) = self.current().cloned() else { return true };
        let mut moves = draft.moves.clone();
        let adding = draft.new != MoveDraft::default();
        if adding {
            let Some(from) = draft.new.from.clone() else {
                self.refuse(tr("Choose when the move happens.").to_owned());
                return false;
            };
            let region = draft.new.region.trim().to_owned();
            if region.is_empty() {
                self.refuse(tr("Choose the region moved to.").to_owned());
                return false;
            }
            moves.push(RegionMoveData { from, region });
        }
        if moves == plan.moves {
            return true;
        }
        let done = match moves.last() {
            Some(last) if adding => trf(
                "Added a move to {region} in {plan}.",
                &[("region", &self.region_name(&last.region)), ("plan", &plan.name)],
            ),
            _ => trf("Changed the moves in {plan}. Undo puts them back.", &[("plan", &plan.name)]),
        };
        self.set_moves(shell, &moves, &done)
    }

    /// Tries the draft's changes on the what-if copy: each is the edit its slider made before, held on the copy and never
    /// saved. The mode is switched on here, by this confirm, so the task belongs to the mode as it is then.
    fn confirm_try(&mut self, shell: &mut ShellModel, draft: &TryDraft, start: &TryDraft) -> bool {
        // The mode is switched on here, by this confirm: the task belongs to it from then on, before the next read of
        // the shell could take the change for another's.
        if !shell.what_if() {
            shell.apply(Intent::SetWhatIf(true));
            if let Some(task) = self.task.as_mut() {
                task.place = TaskPlace::of(shell);
            }
        }
        if !self.turn_on_what_if(shell) {
            return false;
        }
        for ((person, age), (_, was)) in draft.ages.iter().zip(&start.ages) {
            if age != was && !self.set_age(shell, person, *age) {
                return false;
            }
        }
        if moved(draft.spending, start.spending) && !self.set_spending(shell, draft.spending) {
            return false;
        }
        if moved(draft.shift, start.shift) && !self.set_return(shell, draft.shift) {
            return false;
        }
        if (draft.stop != start.stop || draft.refresh_stop) && !self.confirm_stop(shell, draft.stop) {
            return false;
        }
        true
    }

    /// Stops saving from the month the draft holds, or takes the stop back: one held event, changed or removed, never
    /// a second. Whether nothing stood in the way.
    fn confirm_stop(&mut self, shell: &mut ShellModel, stop: Option<Month>) -> bool {
        let outcome = match stop {
            Some(month) => stop_saving::stop_from(shell, month),
            None => stop_saving::clear(shell),
        };
        // The commit is the task's own: read it, so the held month is the one the next step and the view see.
        self.refresh(shell);
        match outcome {
            Stopped::Held(said) => {
                self.said.push(said);
                true
            }
            Stopped::Unchanged => true,
            Stopped::Refused(why) => {
                // Said beside the field and announced, not at the top of the task.
                self.said.push(why.clone());
                self.stop_problem = Some(why);
                false
            }
        }
    }

    /// A move's point in words, as the household's people and milestones name it.
    pub fn move_point(&self, m: &RegionMoveData) -> String {
        let people = self.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        boundary_words(&m.from, &Names::with_people(people))
    }

    /// The month the timeline places the move `m` at, found by the move itself among the plan's saved moves, not by its
    /// place in a list a draft has taken moves out of; `None` when the timeline can't place it.
    pub fn move_month(&self, m: &RegionMoveData) -> Option<crate::shell::results::Month> {
        let at = self.current()?.moves.iter().position(|saved| saved == m)?;
        self.moves_placed.get(&at).copied()
    }

    /// Closes the task when the plan it renames, copies or deletes is deleted: the hub then shows the plans left.
    pub(super) fn drop_task_of(&mut self, id: &str) {
        if matches!(self.task.as_ref().map(|t| &t.draft), Some(PlanDraft::Manage(m)) if m.plan == id) {
            self.task = None;
        }
    }
}
