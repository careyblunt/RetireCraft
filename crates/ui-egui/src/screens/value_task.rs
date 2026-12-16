//! The Home and debts hub's "Record a value or balance" task (docs/ui-style-guide.md §4, #479): which property or debt,
//! then the month and the amount, recorded through `record_property_value` for a property or `record_debt_balance` for a
//! debt, the commands the CLI and MCP use (AGENTS.md rule 14). One amount per confirm. Plain Rust: no egui. The view is
//! in [`super::value_task_view`].
//!
//! The task belongs to the household, the plan and the what-if mode it was opened in ([`TaskPlace`]), and to the item
//! chosen: once that item is removed elsewhere the task closes and says so. Any other change to it, a new name or an
//! amount recorded elsewhere, leaves the task open, and its list of recorded amounts shows the change.

use super::common::commit;
use super::data::{RecordDebt, RecordValue, args};
use super::home_debts::{HomeDebtsIntent, HomeDebtsModel, Item};
use super::home_debts_tasks::told_apart;
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf, trn};
use crate::shell::ShellModel;
use crate::shell::results::Month;
use retirecraft_money::Style;
use retirecraft_ops::facts::{RECORD_DEBT_BALANCE, RECORD_PROPERTY_VALUE};

/// What the task's fields hold: each starts empty, so nothing is recorded that was not typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueEntry {
    /// The month the amount is for.
    pub as_of: Option<Month>,
    /// The amount: a property's value or a debt's balance.
    pub amount: Option<f64>,
}

/// Which part of the task a problem is about, so it is said beside it (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueField {
    /// The first question: which property or debt.
    Item,
    /// The month.
    Month,
    /// The amount.
    Amount,
    /// The task as a whole: the household, the plan or the what-if mode changed, or there is nothing to record on.
    Whole,
}

/// The "Record a value or balance" task: the item chosen and what is typed for it. Nothing reaches the household until
/// it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueTask {
    /// The property or debt chosen; `None` until one is. A household of one property and no debt, or one debt and no
    /// property, starts on it.
    pub item: Option<Item>,
    /// What the fields hold.
    pub entry: ValueEntry,
    /// Why the last confirm was refused, each beside the part it is about.
    pub problems: Vec<(ValueField, String)>,
    /// Why a link to the property task found this task open and kept it, said at the top of the task.
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time the fields start afresh: opened, or another item chosen.
    serial: u64,
}

impl ValueTask {
    /// Whether anything was typed: the fields start empty, so choosing an item is not typing.
    pub fn changed(&self) -> bool {
        self.entry != ValueEntry::default()
    }

    /// Whether `entry` holds anything typed: for an entry edited in the pass that is not yet the task's.
    pub fn differs(entry: &ValueEntry) -> bool {
        *entry != ValueEntry::default()
    }

    /// Moves on each time the fields start afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Why the last confirm was refused about `field`.
    pub fn problem(&self, field: ValueField) -> Option<&str> {
        self.problems.iter().find(|(f, _)| *f == field).map(|(_, why)| why.as_str())
    }
}

/// Something the user asked of the "Record a value or balance" task.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueIntent {
    /// Open the task: on the household's one property or debt, or with none chosen.
    Open,
    /// Choose the property or debt: the fields start afresh.
    Choose(Item),
    /// What the fields hold changed.
    Edit(ValueEntry),
    /// Record the amount.
    Confirm,
    /// Close the task, dropping what was typed.
    Close,
}

/// An amount recorded on a property or a debt, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recorded {
    /// The month.
    pub as_of: Month,
    /// The value or the balance.
    pub amount: f64,
}

impl HomeDebtsModel {
    /// The "Record a value or balance" task, while it is open.
    pub fn value_task(&self) -> Option<&ValueTask> {
        self.value_task.as_ref()
    }

    /// Whether `item` is in the household now.
    fn holds(&self, item: &Item) -> bool {
        match item {
            Item::Property(id) => self.properties().iter().any(|p| &p.id == id),
            Item::Debt(id) => self.debts().iter().any(|d| &d.id == id),
        }
    }

    /// The name of `item` as the task gives it everywhere: told apart from those of its kind by "(2)" and so on, as
    /// its own task names it; and, should a property and a debt still share a name, with its kind after it, so no two
    /// choices of the first question share one.
    pub fn value_item_name(&self, item: &Item) -> String {
        let properties: Vec<(&str, &str)> =
            self.properties().iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        let debts: Vec<(&str, &str)> = self.debts().iter().map(|d| (d.id.as_str(), d.name.as_str())).collect();
        let (own, others, kind) = match item {
            Item::Property(id) => (told_apart(&properties, id), &debts, tr("property")),
            Item::Debt(id) => (told_apart(&debts, id), &properties, tr("debt")),
        };
        if others.iter().any(|(id, _)| told_apart(others, id) == own) {
            trf("{name}, {kind}", &[("name", &own), ("kind", kind)])
        } else {
            own
        }
    }

    /// The choices of the task's first question: each property, then each debt, by its name ([`Self::value_item_name`]),
    /// with its kind and its latest amount as the detail. There is no new one.
    pub fn value_items(&self) -> Vec<WhichItem<Item>> {
        let currency = self.currency();
        let at = |amount: f64, month: Month| {
            trf(
                "{amount} at {month}",
                &[("amount", &money(currency, amount, Style::NoMinor)), ("month", &month_text(month))],
            )
        };
        let mut items = Vec::new();
        for property in self.properties() {
            let latest = match property.latest() {
                Some(o) => at(o.value, o.as_of),
                None => tr("no value recorded").to_owned(),
            };
            let item = Item::Property(property.id.clone());
            let detail =
                trf("{kind}, {latest}", &[("kind", HomeDebtsModel::usage_name(property.usage)), ("latest", &latest)]);
            items.push(WhichItem { name: self.value_item_name(&item), key: item, detail });
        }
        for debt in self.debts() {
            let latest = match debt.latest() {
                Some(o) => trf("{amount} owed", &[("amount", &at(o.balance, o.as_of))]),
                None => tr("no balance recorded").to_owned(),
            };
            let item = Item::Debt(debt.id.clone());
            let detail =
                trf("{kind}, {latest}", &[("kind", HomeDebtsModel::debt_kind_name(debt.kind)), ("latest", &latest)]);
            items.push(WhichItem { name: self.value_item_name(&item), key: item, detail });
        }
        items
    }

    /// The amounts recorded on `item` as the household holds it now, in the order of their months; `None` once it is
    /// gone.
    pub fn value_recorded(&self, item: &Item) -> Option<Vec<Recorded>> {
        let mut recorded: Vec<Recorded> = match item {
            Item::Property(id) => self
                .properties()
                .iter()
                .find(|p| &p.id == id)?
                .observations
                .iter()
                .map(|o| Recorded { as_of: o.as_of, amount: o.value })
                .collect(),
            Item::Debt(id) => self
                .debts()
                .iter()
                .find(|d| &d.id == id)?
                .observations
                .iter()
                .map(|o| Recorded { as_of: o.as_of, amount: o.balance })
                .collect(),
        };
        recorded.sort_by_key(|r| r.as_of);
        Some(recorded)
    }

    /// The status of the "Record a value or balance" tile (docs/ui-style-guide.md §3): how many values and balances
    /// are recorded across the properties and debts, "Nothing yet", or, with neither, what it needs first.
    pub fn value_tile_status(&self) -> TileStatus {
        if self.properties().is_empty() && self.debts().is_empty() {
            return TileStatus::Needs(tr("Needs a property or debt first").to_owned());
        }
        let values: usize = self.properties().iter().map(|p| p.observations.len()).sum();
        let balances: usize = self.debts().iter().map(|d| d.observations.len()).sum();
        match values + balances {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(
                u64::try_from(n).unwrap_or(u64::MAX),
                "{n} value or balance recorded",
                "{n} values and balances recorded",
            )),
        }
    }

    /// Carries out what the user asked of the task.
    pub(super) fn apply_value(&mut self, shell: &mut ShellModel, intent: ValueIntent) {
        match intent {
            // A task with something typed is kept when it is asked for again: what was typed is not dropped.
            ValueIntent::Open if self.value_task.as_ref().is_some_and(ValueTask::changed) => {}
            ValueIntent::Open => {
                if self.reading().is_none() {
                    return;
                }
                // One item is the only one it can be; with more, none is chosen for the user.
                let item = match (self.properties(), self.debts()) {
                    ([only], []) => Some(Item::Property(only.id.clone())),
                    ([], [only]) => Some(Item::Debt(only.id.clone())),
                    _ => None,
                };
                self.value_serial += 1;
                self.value_task = Some(ValueTask {
                    item,
                    entry: ValueEntry::default(),
                    problems: Vec::new(),
                    kept: None,
                    place: TaskPlace::of(shell),
                    serial: self.value_serial,
                });
                // What was said of an edit before belongs to the hub, not to this task.
                self.problem = None;
            }
            ValueIntent::Choose(item) => {
                if !self.holds(&item) {
                    return;
                }
                self.value_serial += 1;
                let serial = self.value_serial;
                if let Some(task) = self.value_task.as_mut() {
                    task.item = Some(item);
                    task.entry = ValueEntry::default();
                    task.problems.clear();
                    // What was typed is gone, so the note that it was kept is too.
                    task.kept = None;
                    task.serial = serial;
                }
            }
            ValueIntent::Edit(entry) => {
                if let Some(task) = self.value_task.as_mut() {
                    // What was said about a part no longer stands once it is answered.
                    if entry.as_of.is_some() {
                        task.problems.retain(|(f, _)| *f != ValueField::Month);
                    }
                    if entry.amount.is_some() {
                        task.problems.retain(|(f, _)| *f != ValueField::Amount);
                    }
                    task.entry = entry;
                }
            }
            ValueIntent::Confirm => self.confirm_value(shell),
            ValueIntent::Close => {
                self.value_task = None;
                self.problem = None;
            }
        }
    }

    /// Records the task's amount through `record_property_value` or `record_debt_balance`, from the household as it is
    /// now. A month that already has an amount is given the new one in its place, as the commands do. On success the
    /// task closes; on a refusal it stays open with what was typed, and says why beside each part.
    fn confirm_value(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.value_task.clone() else { return };
        // A second guard: nothing typed in one plan or household is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_value(vec![(ValueField::Whole, why.to_owned())]);
        }
        if self.properties().is_empty() && self.debts().is_empty() {
            let why = tr("The household has no property or debt yet, so nothing can be recorded. Add one first.");
            return self.refuse_value(vec![(ValueField::Whole, why.to_owned())]);
        }
        let item = task.item.clone();
        let mut problems = Vec::new();
        if item.is_none() {
            problems.push((ValueField::Item, tr("Choose the property or debt to record on.").to_owned()));
        }
        if task.entry.as_of.is_none() {
            problems.push((ValueField::Month, tr("Choose the month to record.").to_owned()));
        }
        if task.entry.amount.is_none() {
            let why = match &item {
                Some(Item::Debt(_)) => tr("Type the balance to record."),
                Some(Item::Property(_)) => tr("Type the value to record."),
                None => tr("Type the amount to record."),
            };
            problems.push((ValueField::Amount, why.to_owned()));
        }
        let (Some(item), Some(as_of), Some(amount), true) =
            (item, task.entry.as_of, task.entry.amount, problems.is_empty())
        else {
            return self.refuse_value(problems);
        };
        let Some(household) = self.reading().map(|r| r.household.id.clone()) else { return };
        let replaces = self.value_recorded(&item).is_some_and(|held| held.iter().any(|r| r.as_of == as_of));
        let (text, month, name) =
            (money(self.currency(), amount, Style::Full), month_text(as_of), self.value_item_name(&item));
        let outcome = match &item {
            Item::Property(id) => {
                let done = if replaces {
                    trf(
                        "Replaced the value for {month} on {name} with {amount}.",
                        &[("amount", &text), ("month", &month), ("name", &name)],
                    )
                } else {
                    trf(
                        "Recorded a value of {amount} for {month} on {name}.",
                        &[("amount", &text), ("month", &month), ("name", &name)],
                    )
                };
                let request = RecordValue { household: &household, property: id, as_of, value: amount };
                commit(shell, self.reading(), RECORD_PROPERTY_VALUE, args(&request), &done)
            }
            Item::Debt(id) => {
                let done = if replaces {
                    trf(
                        "Replaced the balance for {month} on {name} with {amount}.",
                        &[("amount", &text), ("month", &month), ("name", &name)],
                    )
                } else {
                    trf(
                        "Recorded a balance of {amount} for {month} on {name}.",
                        &[("amount", &text), ("month", &month), ("name", &name)],
                    )
                };
                let request = RecordDebt { household: &household, liability: id, as_of, balance: amount };
                commit(shell, self.reading(), RECORD_DEBT_BALANCE, args(&request), &done)
            }
        };
        if self.took(outcome) {
            self.value_task = None;
        }
    }

    /// Refuses the task's confirm: says each problem beside its part, and announces them, since nothing else does.
    fn refuse_value(&mut self, problems: Vec<(ValueField, String)>) {
        self.said.extend(problems.iter().map(|(_, why)| why.clone()));
        if let Some(task) = self.value_task.as_mut() {
            task.problems = problems;
        }
    }

    /// A link asked for the property task while this one holds something typed: this one is kept, and says why the
    /// property task did not open, in the live region and at the top of the task.
    pub(super) fn keep_value_task(&mut self) {
        let why = tr(
            "Record a value or balance is still open with what was typed: record it or cancel it, then add the property.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.value_task.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Closes the task once the household, the plan or the what-if mode it belongs to is another, as
    /// [`HomeDebtsModel::refresh`] reads it at `here`.
    pub(super) fn close_value_task_moved(&mut self, here: &TaskPlace) {
        if let Some(said) = self.value_task.as_ref().and_then(|task| task.place.closes(here, task.changed())) {
            self.said.push(said.to_owned());
            self.value_task = None;
        }
    }

    /// Closes the task once the item it chose is no longer in the household: removed elsewhere, by an undo, another
    /// screen or the automation interface. Any other change leaves it open.
    pub(super) fn close_value_task_if_gone(&mut self) {
        let Some(task) = &self.value_task else { return };
        let Some(item) = &task.item else { return };
        if self.holds(item) {
            return;
        }
        let said = match (item, task.changed()) {
            (Item::Property(_), true) => {
                tr("This property was removed elsewhere, so its task was closed, and what was typed was not saved.")
            }
            (Item::Property(_), false) => tr("This property was removed elsewhere, so its task was closed."),
            (Item::Debt(_), true) => {
                tr("This debt was removed elsewhere, so its task was closed, and what was typed was not saved.")
            }
            (Item::Debt(_), false) => tr("This debt was removed elsewhere, so its task was closed."),
        };
        self.said.push(said.to_owned());
        self.value_task = None;
    }
}

impl From<ValueIntent> for HomeDebtsIntent {
    fn from(intent: ValueIntent) -> Self {
        HomeDebtsIntent::Value(intent)
    }
}

/// The confirm's guard on where the task belongs, which the task closing on a refresh stands in front of:
/// [`HomeDebtsModel::apply`] reads the shell first, so it is reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, kept in a data folder, and a screen's model read over it with the task open on
    /// the sample's home and a value typed for a month it has none for.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, HomeDebtsModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = HomeDebtsModel::default();
        model.refresh(&mut shell);
        model.apply(&mut shell, ValueIntent::Open.into());
        let item = model.value_task().and_then(|t| t.item.clone()).ok_or("the sample's one property is chosen")?;
        let latest = model.value_recorded(&item).and_then(|r| r.last().copied()).ok_or("a recorded value")?;
        let month = Month { year: latest.as_of.year + 1, month: latest.as_of.month };
        model.apply(&mut shell, ValueIntent::Edit(ValueEntry { as_of: Some(month), amount: Some(1.0) }).into());
        Ok((dir, shell, model))
    }

    /// How many values the household's properties hold, as the shell holds them now.
    fn values(shell: &ShellModel) -> usize {
        let reading = crate::screens::common::read_household(shell);
        reading.map_or(0, |r| r.household.properties.iter().map(|p| p.observations.len()).sum())
    }

    #[test]
    fn a_confirm_after_the_plan_changed_unread_is_refused_and_records_nothing() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let first = shell.scenario().map(str::to_owned).ok_or("a plan")?;
        let reading = crate::screens::common::read_household(&shell).map_err(|e| e.to_string())?;
        let other = reading.household.scenarios.iter().map(|s| s.id.clone()).find(|s| *s != first).ok_or("a second")?;
        let before = values(&shell);
        shell.apply(Intent::SelectScenario(other));
        model.confirm_value(&mut shell);
        let task = model.value_task().ok_or("the task stays open")?;
        assert!(task.problem(ValueField::Whole).is_some_and(|w| w.contains("plan changed")), "{:?}", task.problems);
        assert_eq!(values(&shell), before, "nothing is recorded");
        Ok(())
    }

    #[test]
    fn a_confirm_after_what_if_was_switched_on_unread_is_refused_and_records_nothing() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let before = values(&shell);
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_value(&mut shell);
        let task = model.value_task().ok_or("the task stays open")?;
        assert!(task.problem(ValueField::Whole).is_some_and(|w| w.contains("What-if")), "{:?}", task.problems);
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(values(&shell), before, "nothing is recorded");
        Ok(())
    }
}
