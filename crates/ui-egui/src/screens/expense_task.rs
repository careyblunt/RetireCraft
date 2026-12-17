//! The Spending screen's "Add or change an expense" task (docs/ui-style-guide.md §4, docs/07 §11.2 "Spending", #501):
//! its draft, which changes nothing until it is confirmed, and its confirm, through the commands the CLI and MCP use
//! (`add_stream`, `update_stream`; AGENTS.md rule 14). Removing the expense chosen uses the screen's own
//! `remove_stream` preview. Plain Rust: no egui. The view is in [`super::expense_task_view`].

use super::common::{commit, new_id, read_household};
use super::data::{
    Boundary, Growth, IncomeCharacter, PutStream, SpendingClass, StreamDirection, StreamItem, StreamKind, args,
};
use super::home_debts_tasks::told_apart;
use super::spending::SpendingModel;
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::money;
use crate::i18n::{tr, tr_text, trf, trn};
use crate::shell::ShellModel;
use retirecraft_money::Style;
use retirecraft_ops::scenarios::{ADD_STREAM, UPDATE_STREAM};
use serde_json::Map;

/// An expense as the task holds it: every field the task asks, for a new expense or one chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpenseDraft {
    /// Its name.
    pub name: String,
    /// The person it belongs to, or `None` for the household.
    pub owner: Option<String>,
    /// The yearly amount, in plan-start money; `None` until typed.
    pub amount: Option<f64>,
    /// When it starts.
    pub start: Boundary,
    /// When it ends.
    pub end: Boundary,
    /// How it grows.
    pub growth: Growth,
    /// Whether a guardrail may cut it.
    pub class: SpendingClass,
}

impl ExpenseDraft {
    /// Where a new expense starts, as the screen's old form started it: no name or amount, none being made up; the
    /// household's; from the plan's start to its end, rising with prices, and discretionary.
    fn new() -> Self {
        ExpenseDraft {
            name: String::new(),
            owner: None,
            amount: None,
            start: Boundary::PlanStart,
            end: Boundary::PlanEnd,
            growth: Growth::Inflation { floor: None, cap: None },
            class: SpendingClass::Discretionary,
        }
    }

    /// The draft of `stream`: its values as they are.
    fn of(stream: &StreamItem) -> Self {
        ExpenseDraft {
            name: stream.name.clone(),
            owner: stream.owner.clone(),
            amount: Some(stream.annual_amount),
            start: stream.start.clone(),
            end: stream.end.clone(),
            growth: stream.growth.clone(),
            class: stream.class,
        }
    }
}

/// Which field of the expense task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpenseField {
    /// The name.
    Name,
    /// The yearly amount.
    Amount,
    /// The task as a whole: the expense chosen, or the plan, household or what-if mode it was opened in.
    Whole,
}

/// The "Add or change an expense" task (docs/ui-style-guide.md §4, #501): which expense of the current plan it changes,
/// or a new one, and the draft of its fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpenseTask {
    /// The expense it changes, by its id; `None` for a new one.
    pub which: Option<String>,
    /// The fields as the task holds them.
    pub draft: ExpenseDraft,
    /// The fields as they were when the expense was chosen: what the draft is compared with to know whether anything
    /// was changed.
    start: ExpenseDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(ExpenseField, String)>,
    /// Why a request to open the task again found it open with something typed and kept it, said at its top.
    pub kept: Option<String>,
    /// The expense chosen as it was stored when it was chosen: once the plan holds it otherwise in what the task
    /// changes, it was changed or removed elsewhere, as by Undo, and the task closes rather than undo that change.
    stored: Option<StreamItem>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
}

impl ExpenseTask {
    /// Whether the draft differs from the expense chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the expense chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &ExpenseDraft) -> bool {
        *draft != self.start
    }

    /// Why the task must close, now that the shell is at `now`: the line to say, or `None` while it still belongs here.
    pub(super) fn closes(&self, now: &TaskPlace) -> Option<&'static str> {
        self.place.closes(now, self.changed())
    }

    /// Why the task must close now that the plan holds `now` as the expense chosen, `None` for none: the line to say
    /// once it was changed or removed elsewhere, or `None` while it is as it was chosen, or for a new expense.
    pub(super) fn changed_elsewhere(&self, now: Option<&StreamItem>) -> Option<&'static str> {
        if self.which.is_none() || self.holds_as_chosen(now) {
            return None;
        }
        Some(if self.changed() {
            tr("This expense was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This expense was changed elsewhere, so its task was closed.")
        })
    }

    /// Whether `now`, the expense chosen as the plan holds it, still holds what the task was started from in all the
    /// task changes ([`same_settings`]).
    fn holds_as_chosen(&self, now: Option<&StreamItem>) -> bool {
        matches!((self.stored.as_ref(), now), (Some(was), Some(now)) if same_settings(was, now))
    }
}

/// Whether `a` and `b` hold the same of what the expense task changes: name, owner, yearly amount, start, end, growth
/// and kind of spending. Anything else on the stream is the task's to keep, not to compare.
fn same_settings(a: &StreamItem, b: &StreamItem) -> bool {
    a.name == b.name
        && a.owner == b.owner
        && a.annual_amount == b.annual_amount
        && a.start == b.start
        && a.end == b.end
        && a.growth == b.growth
        && a.class == b.class
}

/// The first problem with `draft`, the field it is about and why, in the order the fields are asked: a name, and a
/// yearly amount, none being made up (rule 15).
fn draft_problem(draft: &ExpenseDraft) -> Option<(ExpenseField, String)> {
    if draft.name.trim().is_empty() {
        return Some((ExpenseField::Name, tr("Give the expense a name.").to_owned()));
    }
    if draft.amount.is_none() {
        return Some((ExpenseField::Amount, tr("Type the yearly amount.").to_owned()));
    }
    None
}

/// A count as the plural rules take it.
fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

impl SpendingModel {
    /// The "Add or change an expense" task, while it is open.
    pub fn expense_task(&self) -> Option<&ExpenseTask> {
        self.task.as_ref()
    }

    /// The status of the "Add or change an expense" tile (docs/ui-style-guide.md §3): how many expenses the plan has.
    pub fn expense_tile_status(&self) -> TileStatus {
        match self.expenses().len() {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(count(n), "{n} expense", "{n} expenses")),
        }
    }

    /// The expenses the task's first question offers, each by its name with its yearly amount and kind as the detail.
    /// Two of one name are told apart by their place among them, "(2)" and so on, so no two choices share a name.
    pub fn expense_items(&self) -> Vec<WhichItem<String>> {
        let currency = self.currency();
        let expenses = self.expenses();
        let named: Vec<(&str, &str)> = expenses.iter().map(|s| (s.id.as_str(), s.name.as_str())).collect();
        expenses
            .iter()
            .map(|stream| {
                let kind = match stream.class {
                    SpendingClass::Essential => tr("essential"),
                    SpendingClass::Discretionary => tr("discretionary"),
                };
                let detail = trf(
                    "{amount} a year, {kind}",
                    &[("amount", &money(currency, stream.annual_amount, Style::NoMinor)), ("kind", kind)],
                );
                WhichItem { key: stream.id.clone(), name: told_apart(&named, &stream.id), detail }
            })
            .collect()
    }

    /// The name the task's first question gives expense `id`, as [`Self::expense_items`] does.
    pub fn expense_item_name(&self, id: &str) -> String {
        let named: Vec<(&str, &str)> = self.expenses().iter().map(|s| (s.id.as_str(), s.name.as_str())).collect();
        told_apart(&named, id)
    }

    /// The name expense `id` is to have once it is named `name` among the plan's `streams`, told apart from the other
    /// expenses as the first question tells them: for an expense added or renamed, said in the live region as it will
    /// be listed.
    fn expense_name_once(streams: &[StreamItem], id: &str, name: &str) -> String {
        let mut named: Vec<(&str, &str)> = streams
            .iter()
            .filter(|s| s.direction == StreamDirection::Expense)
            .map(|s| (s.id.as_str(), if s.id == id { name } else { s.name.as_str() }))
            .collect();
        if !named.iter().any(|(at, _)| *at == id) {
            named.push((id, name));
        }
        told_apart(&named, id)
    }

    /// The task on expense `which`, or on a new one, belonging to `place`; `None` for an expense the plan does not hold.
    fn expense_task_on(&self, which: Option<String>, place: TaskPlace) -> Option<ExpenseTask> {
        let stored = match &which {
            Some(id) => Some(self.expenses().into_iter().find(|s| &s.id == id)?.clone()),
            None => None,
        };
        let draft = stored.as_ref().map_or_else(ExpenseDraft::new, ExpenseDraft::of);
        Some(ExpenseTask { which, draft: draft.clone(), start: draft, problem: None, kept: None, stored, place })
    }

    /// Opens the task on a new expense. A task with something typed is kept when it is asked for again, as a link from
    /// another screen asks for it: what was typed is not dropped, and the task says why it is still open.
    pub(super) fn open_expense_task(&mut self) {
        if self.task.as_ref().is_some_and(ExpenseTask::changed) {
            let why = tr(
                "Add or change an expense is still open with what was typed: save it or cancel it, then add the expense.",
            );
            self.said.push(why.to_owned());
            if let Some(task) = self.task.as_mut() {
                task.kept = Some(why.to_owned());
            }
            return;
        }
        if self.reading.is_none() || self.scenario().is_none() {
            return;
        }
        self.task = self.expense_task_on(None, self.place.clone());
        self.problem = None;
    }

    /// Chooses in the task the expense to change, or a new one: the fields show its values, and what was typed for the
    /// one before is dropped.
    pub(super) fn choose_expense(&mut self, which: Option<String>) {
        let Some(place) = self.task.as_ref().map(|t| t.place.clone()) else { return };
        if let Some(task) = self.expense_task_on(which, place) {
            self.task = Some(task);
            self.problem = None;
        }
    }

    /// The task's draft changed. The user is answering, so what was said about the draft before no longer stands.
    pub(super) fn edit_expense(&mut self, draft: ExpenseDraft) {
        let Some(task) = self.task.as_mut() else { return };
        if task.draft != draft {
            task.problem = None;
        }
        task.draft = draft;
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_expense(&mut self, field: ExpenseField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new expense through `add_stream`, or saves the changes to the one chosen through
    /// one `update_stream` (AGENTS.md rule 14). The household is read afresh from the shell, and only what the task
    /// changes is put on the expense, so nothing changed elsewhere is put back. On success the task closes; on a
    /// refusal it stays open with its draft, and says why beside the field it is about.
    pub(super) fn confirm_expense(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_expense(ExpenseField::Whole, why.to_owned());
        }
        if let Some((field, why)) = draft_problem(&task.draft) {
            return self.refuse_expense(field, why);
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
                return self.refuse_expense(ExpenseField::Whole, why);
            }
        };
        let scenario_id = shell.scenario().unwrap_or_default().to_owned();
        let Some(scenario) = fresh.household.scenarios.iter().find(|s| s.id == scenario_id) else {
            let why = tr("The household has no scenario to add the expense to.");
            return self.refuse_expense(ExpenseField::Whole, why.to_owned());
        };
        let draft = &task.draft;
        let (name, amount) = (draft.name.trim().to_owned(), draft.amount.unwrap_or_default());
        let household = fresh.household.id.clone();
        let Some(id) = task.which.clone() else {
            let taken: Vec<&str> = scenario.streams.iter().map(|s| s.id.as_str()).collect();
            let id = new_id(&name, &taken);
            let stream = StreamItem {
                id: id.clone(),
                name,
                owner: draft.owner.clone(),
                direction: StreamDirection::Expense,
                annual_amount: amount,
                start: draft.start.clone(),
                end: draft.end.clone(),
                growth: draft.growth.clone(),
                survivor_percentage: None,
                kind: StreamKind::General,
                // Not read for spending; the core's own default.
                character: IncomeCharacter::Earnings.code(),
                class: draft.class,
                rest: Map::new(),
            };
            let done = trf(
                "Added the expense {name} to {scenario}.",
                &[
                    ("name", &Self::expense_name_once(&scenario.streams, &id, &stream.name)),
                    ("scenario", &scenario.name),
                ],
            );
            let request = args(&PutStream { household: &household, scenario: &scenario_id, stream: &stream });
            let outcome = commit(shell, Some(&fresh), ADD_STREAM, request, &done);
            if self.took(outcome) {
                self.task = None;
            }
            return;
        };
        let now = scenario.streams.iter().find(|s| s.id == id && s.direction == StreamDirection::Expense);
        // A backstop to the task closing when it is read so: an expense changed or removed elsewhere since it was
        // chosen is not overwritten, nor added back.
        let Some(now) = now.filter(|now| task.holds_as_chosen(Some(now))).cloned() else {
            let why = tr(
                "This expense was changed elsewhere since it was chosen, so nothing was saved. Close the task and open it again.",
            );
            return self.refuse_expense(ExpenseField::Whole, why.to_owned());
        };
        // Only what the task changes is put on the expense as it is now: anything it does not name stays.
        let next = StreamItem {
            name,
            owner: draft.owner.clone(),
            annual_amount: amount,
            start: draft.start.clone(),
            end: draft.end.clone(),
            growth: draft.growth.clone(),
            class: draft.class,
            ..now.clone()
        };
        if next == now {
            self.task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf(
            "Changed the expense {name}.",
            &[("name", &Self::expense_name_once(&scenario.streams, &now.id, &next.name))],
        );
        let request = args(&PutStream { household: &household, scenario: &scenario_id, stream: &next });
        let outcome = commit(shell, Some(&fresh), UPDATE_STREAM, request, &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// The expenses of `class`, counted and added up, in words: a line of the summary the screen keeps under its tile
    /// until the Expenses hub's chart replaces it (#508).
    pub fn class_summary(&self, class: SpendingClass) -> String {
        let expenses = self.expenses_of(class);
        if expenses.is_empty() {
            return match class {
                SpendingClass::Essential => tr("No essential expenses."),
                SpendingClass::Discretionary => tr("No discretionary expenses."),
            }
            .to_owned();
        }
        let total: f64 = expenses.iter().map(|s| s.annual_amount).sum();
        let counted = match class {
            SpendingClass::Essential => {
                trn(count(expenses.len()), "{n} essential expense, never cut", "{n} essential expenses, never cut")
            }
            SpendingClass::Discretionary => trn(
                count(expenses.len()),
                "{n} discretionary expense, which a guardrail may cut",
                "{n} discretionary expenses, which a guardrail may cut",
            ),
        };
        trf(
            "{counted}: {amount} a year in all.",
            &[("counted", &counted), ("amount", &money(self.currency(), total, Style::NoMinor))],
        )
    }
}

/// The confirm's guards, which the task closing on a refresh stands in front of: [`SpendingModel::apply`] reads the
/// shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::spending::{RuleKind, SpendingIntent};
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, kept in a data folder, and a screen's model read over it with the task open on
    /// the sample's first expense and its name typed; and that expense's id.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, SpendingModel, String)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = SpendingModel::default();
        model.refresh(&shell);
        let expense = model.expenses().first().map(|s| s.id.clone()).ok_or("an expense")?;
        model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
        model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(expense.clone())));
        let mut draft = model.expense_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.name = "Renamed costs".to_owned();
        model.apply(&mut shell, SpendingIntent::EditExpense(draft));
        Ok((dir, shell, model, expense))
    }

    /// The expense `id` of the current plan as the shell holds it now.
    fn held(shell: &ShellModel, id: &str) -> Option<StreamItem> {
        let scenario = shell.scenario()?.to_owned();
        let household = read_household(shell).ok()?.household;
        household.scenarios.into_iter().find(|s| s.id == scenario)?.streams.into_iter().find(|s| s.id == id)
    }

    #[test]
    fn a_confirm_after_what_if_was_switched_unread_is_refused_and_nothing_is_saved() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let before = held(&shell, &id);
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_expense(&mut shell);
        let problem = model.expense_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((ExpenseField::Whole, why)) if why.contains("What-if")),
            "the place guard refuses: {problem:?}"
        );
        assert!(shell.what_if_edits().is_empty(), "nothing is held in the what-if copy");
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(held(&shell, &id), before, "nor saved");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_expense_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let mut changed = held(&shell, &id).ok_or("the expense")?;
        // Another screen, the CLI or Undo changes its amount.
        changed.annual_amount += 1_000.0;
        let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
        let request = json!({ "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "stream": changed });
        shell.command(UPDATE_STREAM, request)?;
        let after = held(&shell, &id);
        model.confirm_expense(&mut shell);
        let problem = model.expense_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((ExpenseField::Whole, why)) if why.contains("changed elsewhere")),
            "the backstop refuses: {problem:?}"
        );
        assert_eq!(held(&shell, &id), after, "and the change made elsewhere stands");
        // Read, the task closes and says so.
        model.refresh(&shell);
        assert!(model.expense_task().is_none(), "the task closes once the change is read");
        assert!(model.take_said().iter().any(|s| s.contains("changed elsewhere")), "and says why");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_expense_was_removed_unread_is_refused_and_does_not_add_it_back() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
        let request =
            json!({ "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "id": id, "confirm": true });
        shell.command(retirecraft_ops::scenarios::REMOVE_STREAM, request)?;
        model.confirm_expense(&mut shell);
        let problem = model.expense_task().and_then(|t| t.problem.clone());
        assert!(matches!(&problem, Some((ExpenseField::Whole, _))), "the backstop refuses: {problem:?}");
        assert_eq!(held(&shell, &id), None, "and the expense is not added back");
        Ok(())
    }

    #[test]
    fn another_expense_changed_elsewhere_leaves_the_task_open_with_what_was_typed() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
        let other = json!({
            "id": "garden", "name": "Garden", "owner": null, "direction": "Expense", "annual_amount": 500.0,
            "start": "PlanStart", "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
            "survivor_percentage": null, "kind": "General", "character": "Earnings", "class": "Discretionary",
        });
        let request = json!({ "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "stream": other });
        shell.command(ADD_STREAM, request)?;
        model.refresh(&shell);
        let task = model.expense_task().ok_or("the task stays open")?;
        assert_eq!(task.draft.name, "Renamed costs", "with what was typed");
        assert_eq!(task.which.as_deref(), Some(id.as_str()), "on the expense chosen");
        Ok(())
    }

    /// Puts `stream` on the current plan whole, as another screen, the command line or an undo would.
    fn put_elsewhere(shell: &mut ShellModel, stream: &StreamItem) -> Got<()> {
        let scenario = shell.scenario().ok_or("a scenario")?.to_owned();
        let request = json!({ "household": sample::UK_ENGLAND_COUPLE, "scenario": scenario, "stream": stream });
        shell.command(UPDATE_STREAM, request)?;
        Ok(())
    }

    #[test]
    fn a_kind_changed_elsewhere_is_not_put_back_and_closes_the_task() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        let mut changed = held(&shell, &id).ok_or("the expense")?;
        changed.class = match changed.class {
            SpendingClass::Essential => SpendingClass::Discretionary,
            SpendingClass::Discretionary => SpendingClass::Essential,
        };
        put_elsewhere(&mut shell, &changed)?;
        model.confirm_expense(&mut shell);
        let now = held(&shell, &id).map(|s| s.class);
        assert_eq!(now, Some(changed.class), "a confirm not yet told of it does not put the old kind back");
        model.refresh(&shell);
        assert!(model.expense_task().is_none(), "the task closes once the change is read");
        Ok(())
    }

    #[test]
    fn a_confirmed_change_keeps_what_the_task_does_not_ask_about() -> Got<()> {
        let (_dir, mut shell, mut model, id) = typed_task()?;
        // A survivor's share, which only the command line sets on an expense, on one owned by a person.
        let person = read_household(&shell)?.household.people.first().map(|p| p.id.clone()).ok_or("a person")?;
        let mut set = held(&shell, &id).ok_or("the expense")?;
        set.owner = Some(person);
        set.survivor_percentage = Some(0.5);
        put_elsewhere(&mut shell, &set)?;
        let before = held(&shell, &id).ok_or("the expense")?;
        assert_eq!(before.survivor_percentage, Some(0.5), "the share is set");
        model.refresh(&shell);
        model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
        model.apply(&mut shell, SpendingIntent::ChooseExpense(Some(id.clone())));
        let mut draft = model.expense_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.name = "Renamed costs".to_owned();
        model.edit_expense(draft);
        model.confirm_expense(&mut shell);
        assert!(model.expense_task().is_none(), "the change is saved: {:?}", model.expense_task().map(|t| &t.problem));
        let after = held(&shell, &id).ok_or("the expense")?;
        assert_ne!(after.name, before.name, "the name is changed");
        assert_eq!(after.survivor_percentage, before.survivor_percentage, "the survivor's share is kept");
        assert_eq!(after.rest, before.rest, "and every field the screen does not name");
        Ok(())
    }

    #[test]
    fn typing_after_a_refusal_of_the_whole_task_takes_the_refusal_away() -> Got<()> {
        let (_dir, mut shell, mut model, _) = typed_task()?;
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_expense(&mut shell);
        let problem = model.expense_task().and_then(|t| t.problem.clone());
        assert!(matches!(problem, Some((ExpenseField::Whole, _))), "the confirm is refused: {problem:?}");
        let mut draft = model.expense_task().map(|t| t.draft.clone()).ok_or("the task stays open")?;
        draft.name.push('s');
        model.edit_expense(draft);
        let problem = model.expense_task().and_then(|t| t.problem.clone());
        assert!(problem.is_none(), "what was said no longer stands once the user answers: {problem:?}");
        Ok(())
    }

    #[test]
    fn a_problem_the_hub_shows_is_not_carried_into_the_task_opened_after_it() -> Got<()> {
        let (_dir, mut shell, mut model, _) = typed_task()?;
        model.apply(&mut shell, SpendingIntent::CloseExpenseTask);
        assert!(model.expense_task().is_none(), "the task is closed");
        // A release on the wrong side of the trigger: the rule is held, and the hub says why.
        let mut draft = model.rule_draft();
        draft.kind = RuleKind::Guardrail;
        model.apply(&mut shell, SpendingIntent::EditRule(draft));
        let mut draft = model.rule_draft();
        draft.trigger = Some(1.2);
        draft.release = Some(0.8);
        draft.cut = Some(0.1);
        model.apply(&mut shell, SpendingIntent::EditRule(draft));
        assert!(model.problem().is_some(), "the hub shows a problem");
        model.apply(&mut shell, SpendingIntent::OpenExpenseTask);
        assert!(model.expense_task().is_some(), "the task opens");
        assert!(model.problem().is_none(), "without the hub's problem: {:?}", model.problem());
        Ok(())
    }
}
