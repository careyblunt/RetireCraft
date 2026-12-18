//! The Home and debts hub's tasks (docs/ui-style-guide.md §4, docs/07 §11.2 "Home and debts", #471): the "Add or change a
//! property" task's draft, which changes nothing until it is confirmed, and its confirm, through the commands the CLI
//! and MCP use (`add_property`, `update_property`; AGENTS.md rule 14, #477). Removing the property chosen uses the
//! screen's own `remove_property` preview. Plain Rust: no egui. The view is in [`super::home_debts_tasks_view`].
//!
//! The "Add or change a debt" task is in [`super::debt_task`] (#478), and "Record a value or balance" (#479) in
//! [`super::value_task`]. One of the three is open at a time ([`HomeDebtsModel::make_way_for`]).

use super::common::{commit, new_id, owners_of};
use super::data::{Growth, PropertyItem, PropertyUse, PutProperty, ValueObservation, args, empty_object};
use super::fields::pack_defaults;
use super::home_debts::{HomeDebtsModel, growth_refusal};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf, trn};
use crate::shell::ShellModel;
use crate::shell::results::Month;
use retirecraft_money::Style;
use retirecraft_ops::facts::{ADD_PROPERTY, UPDATE_PROPERTY};
use serde_json::{Map, Value};

/// A property as the task holds it: every field the task asks, for a new property or one chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyTaskDraft {
    /// Its name.
    pub name: String,
    /// What it is used as.
    pub usage: PropertyUse,
    /// Its owners and their shares, which sum to 1.
    pub owners: Vec<(String, f64)>,
    /// How its value grows.
    pub growth: Growth,
    /// What it cost, for the tax on a sale.
    pub cost_basis: Option<f64>,
    /// The pack's property facts.
    pub pack: Map<String, Value>,
    /// The opening value, for a new property: recorded with it. A property chosen records its values in their own task
    /// (#479), so its draft holds none.
    pub value: Option<f64>,
    /// The month of the opening value.
    pub as_of: Month,
}

/// Which field of the property task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyField {
    /// The name.
    Name,
    /// Who owns it, and their shares.
    Owners,
    /// How its value grows.
    Growth,
    /// The yearly rate of a switch to a fixed rate, held until it is typed.
    Rate,
    /// The task as a whole: the property chosen, or the plan, household or what-if mode it was opened in.
    Whole,
}

/// The "Add or change a property" task (docs/ui-style-guide.md §4, #477): which property it changes, or a new one, and
/// the draft of its fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyTask {
    /// The property it changes, by its id; `None` for a new one.
    pub which: Option<String>,
    /// The fields as the task holds them.
    pub draft: PropertyTaskDraft,
    /// The fields as they were when the property was chosen: what the draft is compared with to know whether anything
    /// was changed.
    start: PropertyTaskDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(PropertyField, String)>,
    /// Why opening another task found this one open with something typed and kept it, said at the top of the task.
    pub kept: Option<String>,
    /// The property chosen as it was stored when it was chosen: once the household holds another, it was changed or
    /// removed elsewhere, as by Undo, and the task closes rather than undo that change on confirm.
    stored: Option<PropertyItem>,
    /// The growth was switched to a fixed yearly rate whose rate is not yet typed: the draft keeps the growth before,
    /// so this counts as typed, and the confirm refuses until the rate is typed.
    rate_held: bool,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
    /// Moves on each time the draft starts afresh, when a property is chosen: what was typed into the fields belongs to
    /// the draft it replaced.
    serial: u64,
}

impl PropertyTask {
    /// Whether the draft differs from the property chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start || self.rate_held
    }

    /// Whether `draft` differs from the property chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &PropertyTaskDraft) -> bool {
        *draft != self.start || self.rate_held
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Why the task must close, now that the shell is at `now`: the line to say, or `None` while it still belongs here.
    pub(super) fn closes(&self, now: &TaskPlace) -> Option<&'static str> {
        self.place.closes(now, self.changed())
    }

    /// Why the task must close now that the household holds `now` as the property chosen, `None` for none: the line to
    /// say once it was changed or removed elsewhere, or `None` while it is as it was chosen, or for a new property.
    pub(super) fn changed_elsewhere(&self, now: Option<&PropertyItem>) -> Option<&'static str> {
        if self.which.is_none() || self.holds_as_chosen(now) {
            return None;
        }
        Some(if self.changed() {
            tr("This property was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This property was changed elsewhere, so its task was closed.")
        })
    }
}

impl PropertyTask {
    /// Whether `now`, the property chosen as the household holds it, still holds what the task was started from in all
    /// the task changes ([`same_settings`]).
    fn holds_as_chosen(&self, now: Option<&PropertyItem>) -> bool {
        matches!((self.stored.as_ref(), now), (Some(was), Some(now)) if same_settings(was, now))
    }

    /// Whether a switch of the growth to a fixed yearly rate is held, waiting for the rate: the view says so.
    pub fn fixed_rate_held(&self) -> bool {
        self.rate_held
    }
}

/// Whether `a` and `b` hold the same of what the property task changes: name, use, owners, growth, cost basis and the
/// pack's facts. A value recorded elsewhere changes none of these, so it leaves the task open (#489 review), and a
/// change saved from the task keeps the values as the household holds them then.
fn same_settings(a: &PropertyItem, b: &PropertyItem) -> bool {
    a.name == b.name
        && a.usage == b.usage
        && a.owners == b.owners
        && a.growth == b.growth
        && a.cost_basis == b.cost_basis
        && a.pack == b.pack
}

/// The name of item `id` among `named`, each an id and a name, as the task's first question gives it: with "(2)" and
/// so on, by its place among those of the same name, when it shares its name. Its own name when `id` is not among them.
pub(super) fn told_apart(named: &[(&str, &str)], id: &str) -> String {
    let Some(name) = named.iter().find(|(at, _)| *at == id).map(|(_, name)| *name) else { return id.to_owned() };
    let same: Vec<&str> = named.iter().filter(|(_, n)| *n == name).map(|(at, _)| *at).collect();
    match same.iter().position(|at| *at == id) {
        Some(place) if same.len() > 1 => trf("{name} ({n})", &[("name", name), ("n", &(place + 1).to_string())]),
        _ => name.to_owned(),
    }
}

/// `items`, each an id and a name, with two of one name told apart by their place among them: "(2)" and so on.
pub(super) fn told_apart_all(items: &[(String, String)]) -> Vec<(String, String)> {
    let named: Vec<(&str, &str)> = items.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
    items.iter().map(|(id, _)| (id.clone(), told_apart(&named, id))).collect()
}

/// Whether `owners` are people of the household, each named once with a share above none and at most all, the shares
/// adding up to all of it.
pub(super) fn owners_hold(owners: &[(String, f64)], people: &[String]) -> bool {
    let mut seen: Vec<&str> = Vec::new();
    for (id, share) in owners {
        if !people.contains(id) || seen.contains(&id.as_str()) || !(*share > 0.0 && *share <= 1.0) {
            return false;
        }
        seen.push(id);
    }
    let total: f64 = owners.iter().map(|(_, share)| share).sum();
    !owners.is_empty() && (total - 1.0).abs() < 1e-9
}

/// One of the hub's tasks, each opened from its tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HubTask {
    /// "Add or change a property" (#477).
    Property,
    /// "Add or change a debt" (#478).
    Debt,
    /// "Record a value or balance" (#479).
    Value,
}

/// Why the task `kept`, holding something typed, stayed open over a request for `opening`: what to finish first, then
/// what was asked for. A task is not kept over a request for itself, which [`HomeDebtsModel::make_way_for`] never asks.
fn kept_why(kept: HubTask, opening: HubTask) -> &'static str {
    match (kept, opening) {
        (HubTask::Property, HubTask::Value) => tr(
            "Add or change a property is still open with what was typed: save the property or cancel it, then record the value or balance.",
        ),
        (HubTask::Property, _) => tr(
            "Add or change a property is still open with what was typed: save the property or cancel it, then add the debt.",
        ),
        (HubTask::Debt, HubTask::Value) => tr(
            "Add or change a debt is still open with what was typed: save the debt or cancel it, then record the value or balance.",
        ),
        (HubTask::Debt, _) => tr(
            "Add or change a debt is still open with what was typed: save the debt or cancel it, then add the property.",
        ),
        (HubTask::Value, HubTask::Debt) => tr(
            "Record a value or balance is still open with what was typed: record it or cancel it, then add the debt.",
        ),
        (HubTask::Value, _) => tr(
            "Record a value or balance is still open with what was typed: record it or cancel it, then add the property.",
        ),
    }
}

impl HomeDebtsModel {
    /// The "Add or change a property" task, while it is open.
    pub fn property_task(&self) -> Option<&PropertyTask> {
        self.property_task.as_ref()
    }

    /// The status of the "Add or change a property" tile (docs/ui-style-guide.md §3): how many properties there are.
    pub fn property_tile_status(&self) -> TileStatus {
        match self.properties().len() {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} property", "{n} properties")),
        }
    }

    /// The properties the task's first question offers, each by its name with its use and latest value as the detail.
    /// Two of one name are told apart by their place among them, "(2)" and so on, so no two choices share a name.
    pub fn property_items(&self) -> Vec<WhichItem<String>> {
        let currency = self.currency();
        let properties = self.properties();
        let named: Vec<(&str, &str)> = properties.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        let mut items = Vec::new();
        for property in properties {
            let name = told_apart(&named, &property.id);
            let value = match property.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(currency, o.value, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no value recorded").to_owned(),
            };
            let detail =
                trf("{usage}, {value}", &[("usage", HomeDebtsModel::usage_name(property.usage)), ("value", &value)]);
            items.push(WhichItem { key: property.id.clone(), name, detail });
        }
        items
    }

    /// The name the task's first question gives property `id`, as [`Self::property_items`] does.
    pub fn property_item_name(&self, id: &str) -> String {
        let named: Vec<(&str, &str)> = self.properties().iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        told_apart(&named, id)
    }

    /// The name property `id` is to have once it is named `name`, told apart from the others as the first question
    /// tells them: for a property added or renamed, said in the live region as it will be listed.
    fn name_once(&self, id: &str, name: &str) -> String {
        let mut named: Vec<(&str, &str)> = self
            .properties()
            .iter()
            .map(|p| (p.id.as_str(), if p.id == id { name } else { p.name.as_str() }))
            .collect();
        if !named.iter().any(|(at, _)| *at == id) {
            named.push((id, name));
        }
        told_apart(&named, id)
    }

    /// The property chosen in the task, as it is stored.
    pub fn task_property(&self) -> Option<&PropertyItem> {
        let id = self.property_task.as_ref()?.which.as_deref()?;
        self.properties().iter().find(|p| p.id == id)
    }

    /// Where a new property starts in the task: owned by every person in equal shares, as the hub's old form started it.
    fn new_property_draft(&self) -> Option<PropertyTaskDraft> {
        let reading = self.reading.as_ref()?;
        Some(PropertyTaskDraft {
            name: String::new(),
            usage: PropertyUse::MainHome,
            owners: owners_of(self.only_person().as_deref(), &reading.household),
            growth: Growth::Inflation { floor: None, cap: None },
            cost_basis: None,
            pack: pack_defaults(self.property_fields()),
            value: None,
            as_of: self.as_of(),
        })
    }

    /// The draft of property `id`: its values as they are, with no opening value.
    fn property_draft(&self, id: &str) -> Option<PropertyTaskDraft> {
        let property = self.properties().iter().find(|p| p.id == id)?;
        Some(PropertyTaskDraft {
            name: property.name.clone(),
            usage: property.usage,
            owners: property.owners.clone(),
            growth: property.growth.clone(),
            cost_basis: property.cost_basis,
            pack: property.pack.as_object().cloned().unwrap_or_default(),
            value: None,
            as_of: self.as_of(),
        })
    }

    /// Opens the task on a new property. A task with something typed is kept when it is asked for again: what was typed
    /// is not dropped. One task is open at a time ([`Self::make_way_for`]).
    pub(super) fn open_property_task(&mut self) {
        if self.property_task.as_ref().is_some_and(PropertyTask::changed) {
            return;
        }
        let Some(draft) = self.new_property_draft() else { return };
        if !self.make_way_for(HubTask::Property) {
            return;
        }
        self.task_serial += 1;
        self.property_task = Some(PropertyTask {
            which: None,
            draft: draft.clone(),
            start: draft,
            problem: None,
            kept: None,
            stored: None,
            rate_held: false,
            place: self.shell_at.clone(),
            serial: self.task_serial,
        });
        self.problem = None;
    }

    /// Chooses in the task the property to change, or a new one: the fields show its values, and what was typed for
    /// the one before is dropped.
    pub(super) fn choose_property(&mut self, which: Option<String>) {
        let draft = match &which {
            Some(id) => self.property_draft(id),
            None => self.new_property_draft(),
        };
        let stored = which.as_ref().and_then(|id| self.properties().iter().find(|p| &p.id == id).cloned());
        let (Some(task), Some(draft)) = (self.property_task.as_mut(), draft) else { return };
        self.task_serial += 1;
        *task = PropertyTask {
            which,
            draft: draft.clone(),
            start: draft,
            problem: None,
            kept: None,
            stored,
            rate_held: false,
            place: task.place.clone(),
            serial: self.task_serial,
        };
        self.problem = None;
    }

    /// The task's draft changed. The user is answering, so what was said about the draft before no longer stands.
    pub(super) fn edit_property_task(&mut self, draft: PropertyTaskDraft) {
        let Some(task) = self.property_task.as_mut() else { return };
        if task.draft != draft {
            task.problem = None;
        }
        task.draft = draft;
    }

    /// One task of the hub is open at a time (#478, #479). Before `opening` opens, another task that holds something
    /// typed is kept and says why `opening` did not open, in the live region and at its top, and `false` is given back;
    /// otherwise the others, holding nothing typed, are closed, and `true` is given back.
    pub(super) fn make_way_for(&mut self, opening: HubTask) -> bool {
        let typed = [
            (HubTask::Property, self.property_task.as_ref().is_some_and(PropertyTask::changed)),
            (HubTask::Debt, self.debt_task.as_ref().is_some_and(super::debt_task::DebtTask::changed)),
            (HubTask::Value, self.value_task.as_ref().is_some_and(super::value_task::ValueTask::changed)),
        ];
        if let Some((kept, _)) = typed.into_iter().find(|(task, typed)| *task != opening && *typed) {
            let why = kept_why(kept, opening);
            match kept {
                HubTask::Property => self.keep_property_task(why),
                HubTask::Debt => self.keep_debt_task(why),
                HubTask::Value => self.keep_value_task(why),
            }
            return false;
        }
        if opening != HubTask::Property {
            self.property_task = None;
        }
        if opening != HubTask::Debt {
            self.debt_task = None;
        }
        if opening != HubTask::Value {
            self.value_task = None;
        }
        true
    }

    /// The property task with something typed is kept over a request for another task, and says `why`, in the live
    /// region and at the top of the task.
    pub(super) fn keep_property_task(&mut self, why: &str) {
        self.said.push(why.to_owned());
        if let Some(task) = self.property_task.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// Whether a switch of the growth to a fixed rate is held in the task, waiting for its rate.
    pub(super) fn hold_rate(&mut self, held: bool) {
        if let Some(task) = self.property_task.as_mut()
            && task.rate_held != held
        {
            task.rate_held = held;
            if !held && matches!(task.problem, Some((PropertyField::Rate, _))) {
                task.problem = None;
            }
        }
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_property_task(&mut self, field: PropertyField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.property_task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new property through `add_property`, its opening value recorded with it, or saves
    /// the changes to the one chosen through `update_property` (AGENTS.md rule 14). On success the task closes; on a
    /// refusal it stays open with its draft, and says why beside the field it is about.
    pub(super) fn confirm_property_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.property_task.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_property_task(PropertyField::Whole, why.to_owned());
            return;
        }
        let Some((household, people)) = self
            .reading
            .as_ref()
            .map(|r| (r.household.id.clone(), r.household.people.iter().map(|p| p.id.clone()).collect::<Vec<_>>()))
        else {
            return;
        };
        if task.rate_held {
            let why = tr("Type the yearly rate, or choose another way for the value to grow.");
            self.refuse_property_task(PropertyField::Rate, why.to_owned());
            return;
        }
        let draft = task.draft.clone();
        let name = draft.name.trim().to_owned();
        if name.is_empty() {
            self.refuse_property_task(PropertyField::Name, tr("Give the property a name.").to_owned());
            return;
        }
        if !owners_hold(&draft.owners, &people) {
            let why = tr("Each owner must be a person of the household, and their shares must add up to 100%.");
            self.refuse_property_task(PropertyField::Owners, why.to_owned());
            return;
        }
        if let Some(why) = growth_refusal(&draft.growth) {
            self.refuse_property_task(PropertyField::Growth, why);
            return;
        }
        let Some(id) = task.which.clone() else {
            let Some(reading) = self.reading.as_ref() else { return };
            let (planned, _) = reading.household.planned_ids();
            let mut taken: Vec<&str> = reading.household.properties.iter().map(|p| p.id.as_str()).collect();
            taken.extend(planned.iter().map(String::as_str));
            let id = new_id(&name, &taken);
            let property = PropertyItem {
                id: id.clone(),
                name,
                usage: draft.usage,
                owners: draft.owners.clone(),
                observations: draft
                    .value
                    .map(|value| ValueObservation { as_of: draft.as_of, value })
                    .into_iter()
                    .collect(),
                cost_basis: draft.cost_basis,
                growth: draft.growth.clone(),
                pack: if draft.pack.is_empty() { empty_object() } else { Value::Object(draft.pack.clone()) },
                rest: Map::new(),
            };
            let done = trf("Added the property {name}.", &[("name", &self.name_once(&id, &property.name))]);
            let request = args(&PutProperty { household: &household, property: &property });
            let outcome = commit(shell, Some(reading), ADD_PROPERTY, request, &done);
            if self.took(outcome) {
                self.property_task = None;
            }
            return;
        };
        // A second guard: a property changed or removed elsewhere since it was chosen is not overwritten.
        let stored = self.properties().iter().find(|p| p.id == id).cloned();
        let Some(stored) = stored.filter(|now| task.holds_as_chosen(Some(now))) else {
            self.refuse_property_task(
                PropertyField::Whole,
                tr("This property was changed elsewhere since it was chosen, so nothing was saved. Close the task and open it again.")
                    .to_owned(),
            );
            return;
        };
        let next = PropertyItem {
            name,
            usage: draft.usage,
            owners: draft.owners.clone(),
            growth: draft.growth.clone(),
            cost_basis: draft.cost_basis,
            // The facts as stored when none was changed, so a property read with none is saved as it was.
            pack: if draft.pack == task.start.pack { stored.pack.clone() } else { Value::Object(draft.pack.clone()) },
            ..stored.clone()
        };
        if next == stored {
            self.property_task = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf("Changed the property {name}.", &[("name", &self.name_once(&id, &next.name))]);
        let request = args(&PutProperty { household: &household, property: &next });
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_PROPERTY, request, &done);
        if self.took(outcome) {
            self.property_task = None;
        }
    }
}
