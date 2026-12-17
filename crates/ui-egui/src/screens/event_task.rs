//! The Events screen's task "Add or change an event" (docs/ui-style-guide.md §4, docs/07 §5.9, #504): its draft, with
//! the event's effects in it, which changes nothing until it is confirmed, and its confirm, through the commands the CLI
//! and MCP use (`add_event`, `update_event`; AGENTS.md rule 14). Removing the event chosen uses the screen's own
//! `remove_event` preview. Plain Rust: no egui. The view is in [`super::event_task_view`].
//!
//! **Effects in the draft.** Each effect is an item of the draft: one the event holds, changed in place, or a new one
//! still being typed, held as an [`EffectDraft`] until the confirm makes it. Adding, moving and taking one off change
//! the draft only; the one confirm sends the whole event (#499, decision 3).
//!
//! **A preset.** The task can be opened with one kind of effect already chosen (`preset`), for the life-event tiles
//! (#505, #506): its first question then lists only the events that do just that one thing, and a new event starts with
//! that effect.

use super::common::{Reading, commit, new_id, read_household};
use super::data::{
    Boundary, EffectData, EventCategory, EventData, EventEdge, EventEndData, EventRow, EventScope, EventsResult,
    ListEvents, PutEvent, Who, args,
};
use super::events::{EffectDraft, EffectField, EventKey, EventsModel, NewEffect};
use super::home_debts_tasks::told_apart;
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::shell::ShellModel;
use crate::shell::results::read;
use retirecraft_ops::events::{ADD_EVENT, LIST_EVENTS, UPDATE_EVENT};

/// An effect of the task's draft: one the event holds, as it is to be, or a new one, held until the confirm makes it.
#[derive(Clone, Debug, PartialEq)]
pub enum EffectSlot {
    /// An effect the event holds, with what was changed in it.
    Set(EffectData),
    /// A new effect, as it is typed.
    New(EffectDraft),
}

impl EffectSlot {
    /// What it does.
    pub fn kind(&self) -> NewEffect {
        match self {
            EffectSlot::Set(effect) => NewEffect::of(effect),
            EffectSlot::New(draft) => draft.kind,
        }
    }
}

/// An effect of the task's draft and the key its fields keep what is typed under, so moving or taking one off never
/// moves what was typed into another.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectItem {
    /// Its key in the draft.
    pub key: u64,
    /// The effect.
    pub effect: EffectSlot,
}

/// An event as the task holds it: every field the task asks, and its effects.
#[derive(Clone, Debug, PartialEq)]
pub struct EventTaskDraft {
    /// Shared by every plan, or this plan's own: a field for a new event, fixed for one chosen.
    pub scope: EventScope,
    /// Its name.
    pub name: String,
    /// Its group.
    pub category: EventCategory,
    /// The person or dependant it is about.
    pub about: Option<Who>,
    /// When it starts.
    pub start: Boundary,
    /// When it ends; `None` for a single moment.
    pub end: Option<EventEndData>,
    /// What it does, in order.
    pub effects: Vec<EffectItem>,
    /// A note.
    pub note: String,
}

impl EventTaskDraft {
    /// Where a new event starts: shared by every plan, as the first of the old add buttons gave it, with no name, from
    /// the start of the plan, a single moment, about no one, doing `preset` when there is one, else nothing yet.
    fn fresh(preset: Option<NewEffect>) -> (EventTaskDraft, u64) {
        let effects: Vec<EffectItem> = preset
            .map(|kind| EffectItem { key: 1, effect: EffectSlot::New(EffectDraft::new(kind)) })
            .into_iter()
            .collect();
        let next = effects.len() as u64;
        let draft = EventTaskDraft {
            scope: EventScope::Household,
            name: String::new(),
            category: EventCategory::Other,
            about: None,
            start: Boundary::PlanStart,
            end: None,
            effects,
            note: String::new(),
        };
        (draft, next)
    }

    /// The draft of `event`, living in `scope`, its effects keyed from 1; and the key the next effect added takes.
    fn of(scope: EventScope, event: &EventData) -> (EventTaskDraft, u64) {
        let effects: Vec<EffectItem> = event
            .effects
            .iter()
            .zip(1_u64..)
            .map(|(effect, key)| EffectItem { key, effect: EffectSlot::Set(effect.clone()) })
            .collect();
        let next = effects.len() as u64;
        let draft = EventTaskDraft {
            scope,
            name: event.name.clone(),
            category: event.category,
            about: event.about.clone(),
            start: event.start.clone(),
            end: event.end.clone(),
            effects,
            note: event.note.clone(),
        };
        (draft, next)
    }

    /// The place of the effect keyed `key`, from 0.
    pub fn place_of(&self, key: u64) -> Option<usize> {
        self.effects.iter().position(|e| e.key == key)
    }
}

/// Which field of the event task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventField {
    /// The name.
    Name,
    /// When it starts.
    Start,
    /// When it ends.
    End,
    /// A field of the effect keyed so.
    Effect(u64, EffectField),
    /// The task as a whole: the event chosen, the plan, household or what-if mode it was opened in, or a field that
    /// waits for its value.
    Whole,
}

/// The task "Add or change an event" (docs/ui-style-guide.md §4, #504): which event it changes, or a new one, and the
/// draft of its fields and effects. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct EventTask {
    /// The event it changes; `None` for a new one.
    pub which: Option<EventKey>,
    /// The one kind of effect the task is for, when it was opened from a life-event tile: its first question lists only
    /// the events that do just that, and a new event starts with it.
    pub preset: Option<NewEffect>,
    /// The fields as the task holds them.
    pub draft: EventTaskDraft,
    /// The fields as they were when the event was chosen, or where a new one starts: what the draft is compared with to
    /// know whether anything was changed.
    start: EventTaskDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(EventField, String)>,
    /// Why a request for the task found it open with something typed and kept it, said at its top.
    pub kept: Option<String>,
    /// The event chosen as it was stored when it was chosen: once the household holds it otherwise, it was changed or
    /// removed elsewhere, and the task closes rather than undo that change.
    stored: Option<EventData>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
    /// Moves on each time the draft starts afresh, when an event is chosen.
    serial: u64,
    /// The key the next effect added is given.
    next_key: u64,
    /// A field waits for a value before it changes the draft, such as a fixed rate picked and not typed.
    held: bool,
}

impl EventTask {
    /// Whether the draft differs from the event chosen, or from where a new one starts, or a field waits for a value.
    pub fn changed(&self) -> bool {
        self.draft != self.start || self.held
    }

    /// Whether `draft` differs from the event chosen, or from where a new one starts: for a draft edited in the pass
    /// that is not yet the task's.
    pub fn differs(&self, draft: &EventTaskDraft) -> bool {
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

    /// Why the task must close, now that the shell is at `now`: the line to say, or `None` while it still belongs here.
    pub(super) fn closes(&self, now: &TaskPlace) -> Option<&'static str> {
        self.place.closes(now, self.changed())
    }

    /// Why the task must close now that the household holds `now` as the event chosen, `None` for none: the line to say
    /// once it was changed or removed elsewhere, or `None` while it is as it was chosen, or for a new event.
    pub(super) fn changed_elsewhere(&self, now: Option<&EventData>) -> Option<&'static str> {
        if self.which.is_none() || self.stored.as_ref() == now {
            return None;
        }
        Some(if self.changed() {
            tr("This event was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This event was changed elsewhere, so its task was closed.")
        })
    }
}

/// The presets of the Events hub's tiles, in the order they are offered (#499): the life-event tiles, each opening the
/// task with its one effect already chosen, then the generic task, `None`. A life-event tile is added by giving its
/// preset a place here and its words in [`task_title`] and the functions after it.
pub const TILE_PRESETS: [Option<NewEffect>; 8] = [
    Some(NewEffect::PaymentOut),
    Some(NewEffect::MoneyIn),
    Some(NewEffect::Spending),
    Some(NewEffect::Income),
    Some(NewEffect::BuyProperty),
    Some(NewEffect::SellProperty),
    Some(NewEffect::Overpay),
    None,
];

/// The title of the tile that opens the task with `preset`, verb first; also its button's name.
pub fn task_title(preset: Option<NewEffect>) -> &'static str {
    match preset {
        Some(NewEffect::PaymentOut) => tr("Add a one-off payment out"),
        Some(NewEffect::MoneyIn) => tr("Add a one-off payment in"),
        Some(NewEffect::Spending) => tr("Add a period of extra spending"),
        Some(NewEffect::Income) => tr("Add a period of extra income"),
        Some(NewEffect::BuyProperty) => tr("Buy a property"),
        Some(NewEffect::SellProperty) => tr("Sell a property"),
        Some(NewEffect::Overpay) => tr("Pay off a debt early"),
        _ => tr("Add or change an event"),
    }
}

/// The one sentence the tile that opens the task with `preset` says of it.
pub fn task_description(preset: Option<NewEffect>) -> &'static str {
    match preset {
        Some(NewEffect::PaymentOut) => {
            tr("Adds or changes a single payment out on one date, such as a wedding, a car or a gift to family.")
        }
        Some(NewEffect::MoneyIn) => {
            tr("Adds or changes a single sum coming in on one date, such as an inheritance, a windfall or a gift.")
        }
        Some(NewEffect::Spending) => {
            tr("Adds or changes spending each year from a start to an end, such as school fees or care costs.")
        }
        Some(NewEffect::Income) => {
            tr("Adds or changes income each year from a start to an end, such as part-time work or a rental.")
        }
        Some(NewEffect::BuyProperty) => tr(
            "Adds or changes the purchase of a property on one date, with a loan or without, such as a smaller home.",
        ),
        Some(NewEffect::SellProperty) => {
            tr("Adds or changes the sale of all or part of a property on one date, the proceeds going to an account.")
        }
        Some(NewEffect::Overpay) => {
            tr("Adds or changes a payment on one date that clears a debt, or pays part of it off, ahead of its plan.")
        }
        _ => tr("Adds an event, or changes or removes one: when it happens and what it does."),
    }
}

/// The heading of the task screen opened with `preset`, naming the hub and the task.
pub fn task_heading(preset: Option<NewEffect>) -> &'static str {
    match preset {
        Some(NewEffect::PaymentOut) => tr("Events: add a one-off payment out"),
        Some(NewEffect::MoneyIn) => tr("Events: add a one-off payment in"),
        Some(NewEffect::Spending) => tr("Events: add a period of extra spending"),
        Some(NewEffect::Income) => tr("Events: add a period of extra income"),
        Some(NewEffect::BuyProperty) => tr("Events: buy a property"),
        Some(NewEffect::SellProperty) => tr("Events: sell a property"),
        Some(NewEffect::Overpay) => tr("Events: pay off a debt early"),
        _ => tr("Events: add or change an event"),
    }
}

/// The confirm of the task opened with `preset`, on a new event.
pub fn task_add(preset: Option<NewEffect>) -> &'static str {
    match preset {
        Some(NewEffect::PaymentOut) => tr("Add the one-off payment out"),
        Some(NewEffect::MoneyIn) => tr("Add the one-off payment in"),
        Some(NewEffect::Spending) => tr("Add the period of extra spending"),
        Some(NewEffect::Income) => tr("Add the period of extra income"),
        Some(NewEffect::BuyProperty) => tr("Add the property purchase"),
        Some(NewEffect::SellProperty) => tr("Add the property sale"),
        Some(NewEffect::Overpay) => tr("Add the early repayment"),
        _ => tr("Add the event"),
    }
}

/// What the live region says once the task opened with `preset` has added an event named `name`, living in `scope`, in
/// the plan named `plan`: a whole sentence for each task, so no phrase is put into another sentence (rule 16).
fn said_added(preset: Option<NewEffect>, scope: EventScope, name: &str, plan: &str) -> String {
    match (preset, scope) {
        (Some(NewEffect::PaymentOut), EventScope::Household) => {
            trf("Added the one-off payment out {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::PaymentOut), EventScope::Scenario) => {
            trf("Added the one-off payment out {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::MoneyIn), EventScope::Household) => {
            trf("Added the one-off payment in {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::MoneyIn), EventScope::Scenario) => {
            trf("Added the one-off payment in {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Spending), EventScope::Household) => {
            trf("Added the period of extra spending {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::Spending), EventScope::Scenario) => {
            trf("Added the period of extra spending {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Income), EventScope::Household) => {
            trf("Added the period of extra income {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::Income), EventScope::Scenario) => {
            trf("Added the period of extra income {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::BuyProperty), EventScope::Household) => {
            trf("Added the property purchase {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::BuyProperty), EventScope::Scenario) => {
            trf("Added the property purchase {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::SellProperty), EventScope::Household) => {
            trf("Added the property sale {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::SellProperty), EventScope::Scenario) => {
            trf("Added the property sale {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Overpay), EventScope::Household) => {
            trf("Added the early repayment {name}, shared by every plan.", &[("name", name)])
        }
        (Some(NewEffect::Overpay), EventScope::Scenario) => {
            trf("Added the early repayment {name}, in {plan} only.", &[("name", name), ("plan", plan)])
        }
        (_, EventScope::Household) => trf("Added the event {name}, shared by every plan.", &[("name", name)]),
        (_, EventScope::Scenario) => trf("Added the event {name}, in {plan} only.", &[("name", name), ("plan", plan)]),
    }
}

/// What the live region says once the task opened with `preset` has changed the event named `name`, as
/// [`said_added`] says an event added.
fn said_changed(preset: Option<NewEffect>, scope: EventScope, name: &str, plan: &str) -> String {
    match (preset, scope) {
        (Some(NewEffect::PaymentOut), EventScope::Household) => {
            trf("Changed the one-off payment out {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::PaymentOut), EventScope::Scenario) => {
            trf("Changed the one-off payment out {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::MoneyIn), EventScope::Household) => {
            trf("Changed the one-off payment in {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::MoneyIn), EventScope::Scenario) => {
            trf("Changed the one-off payment in {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Spending), EventScope::Household) => {
            trf("Changed the period of extra spending {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::Spending), EventScope::Scenario) => {
            trf("Changed the period of extra spending {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Income), EventScope::Household) => {
            trf("Changed the period of extra income {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::Income), EventScope::Scenario) => {
            trf("Changed the period of extra income {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::BuyProperty), EventScope::Household) => {
            trf("Changed the property purchase {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::BuyProperty), EventScope::Scenario) => {
            trf("Changed the property purchase {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::SellProperty), EventScope::Household) => {
            trf("Changed the property sale {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::SellProperty), EventScope::Scenario) => {
            trf("Changed the property sale {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (Some(NewEffect::Overpay), EventScope::Household) => {
            trf("Changed the early repayment {name}, in every plan.", &[("name", name)])
        }
        (Some(NewEffect::Overpay), EventScope::Scenario) => {
            trf("Changed the early repayment {name}, in {plan}.", &[("name", name), ("plan", plan)])
        }
        (_, EventScope::Household) => trf("Changed the event {name}, in every plan.", &[("name", name)]),
        (_, EventScope::Scenario) => trf("Changed the event {name}, in {plan}.", &[("name", name), ("plan", plan)]),
    }
}

/// How many events the tile with `preset` counts, `n` of them, in its own words: "2 one-off payments out".
fn tile_count(preset: Option<NewEffect>, n: u64) -> String {
    match preset {
        Some(NewEffect::PaymentOut) => trn(n, "{n} one-off payment out", "{n} one-off payments out"),
        Some(NewEffect::MoneyIn) => trn(n, "{n} one-off payment in", "{n} one-off payments in"),
        Some(NewEffect::Spending) => trn(n, "{n} period of extra spending", "{n} periods of extra spending"),
        Some(NewEffect::Income) => trn(n, "{n} period of extra income", "{n} periods of extra income"),
        Some(NewEffect::BuyProperty) => trn(n, "{n} property purchase", "{n} property purchases"),
        Some(NewEffect::SellProperty) => trn(n, "{n} property sale", "{n} property sales"),
        Some(NewEffect::Overpay) => trn(n, "{n} early repayment", "{n} early repayments"),
        _ => trn(n, "{n} event", "{n} events"),
    }
}

/// Whether `event` is one a task with `preset` offers: any, with none; with one, an event whose effects are just one
/// effect of that kind (#499: an event with several effects, or with none, is changed through the generic task).
pub fn fits(event: &EventData, preset: Option<NewEffect>) -> bool {
    match preset {
        None => true,
        Some(kind) => matches!(event.effects.as_slice(), [one] if NewEffect::of(one) == kind),
    }
}

/// The key a row's event is told apart by among the rows: its scope's mark and its id, since a plan's own copy of a
/// shared event has the shared event's id.
fn row_key(key: &EventKey) -> String {
    match key.scope {
        EventScope::Household => format!("#{}", key.id),
        EventScope::Scenario => format!("&{}", key.id),
    }
}

/// What the first question says of an event beside its name: shared by every plan or this plan's own, and whether this
/// plan switches a shared one off or changes it.
pub(super) fn kind_words(row: &EventRow) -> &'static str {
    match (row.scope, row.enabled, row.overridden) {
        (EventScope::Scenario, _, _) => tr("this plan's own"),
        (EventScope::Household, false, _) => tr("shared by every plan, switched off in this plan"),
        (EventScope::Household, true, true) => tr("shared by every plan, changed in this plan"),
        (EventScope::Household, true, false) => tr("shared by every plan"),
    }
}

/// `items`, each an id and a name, with two of one name told apart by their place among them: "(2)" and so on.
fn told_apart_all(items: &[(String, String)]) -> Vec<(String, String)> {
    let named: Vec<(&str, &str)> = items.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
    items.iter().map(|(id, _)| (id.clone(), told_apart(&named, id))).collect()
}

/// A count as the plural rules take it.
fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The events a point can follow for an event living in `scope`, and those of them with no end, by id: for a shared
/// event the shared events as stored, for a plan's own those on in the plan (#337, #384).
pub(super) fn followed<'a>(
    scope: EventScope,
    shared: &'a [EventData],
    rows: &'a [EventRow],
) -> (Vec<&'a str>, Vec<&'a str>) {
    match scope {
        EventScope::Household => (
            shared.iter().map(|e| e.id.as_str()).collect(),
            shared.iter().filter(|e| e.end.is_none()).map(|e| e.id.as_str()).collect(),
        ),
        EventScope::Scenario => {
            let on = rows.iter().filter(|r| r.enabled);
            (
                on.clone().map(|r| r.event.id.as_str()).collect(),
                on.filter(|r| r.event.end.is_none()).map(|r| r.event.id.as_str()).collect(),
            )
        }
    }
}

/// Why `point`, the start (`end` false) or end of the event `own` (none for a new one), can't be dated so, given the
/// events it can `follow` and those of them with `open` ends, each event named by `name`: not among those it can follow,
/// a start from itself, or a date from an end that is not there (#337, #357, #384).
pub(super) fn point_problem(
    point: &Boundary,
    end: bool,
    own: Option<&str>,
    (follow, open): (&[&str], &[&str]),
    name: impl Fn(&str) -> String,
) -> Option<String> {
    let Boundary::Event { id, edge, .. } = point else { return None };
    let itself = own == Some(id.as_str());
    if itself && !end {
        return Some(tr("An event can't start from itself: choose another point.").to_owned());
    }
    if itself && *edge == EventEdge::End {
        return Some(tr("An event can't end at its own end. Choose its start.").to_owned());
    }
    if !itself && !follow.contains(&id.as_str()) {
        return Some(trf(
            "{event} is not among the events this point can follow here, so it can't be worked out from it. Choose another.",
            &[("event", &name(id))],
        ));
    }
    if *edge == EventEdge::End && open.contains(&id.as_str()) {
        return Some(trf(
            "{event} has no end, so nothing can be dated from its end. Choose its start.",
            &[("event", &name(id))],
        ));
    }
    None
}

/// The shared events as stored, and the events as `scenario` sees them, read afresh from `reading`.
pub(super) fn fresh_events(
    reading: &Reading,
    scenario: Option<&str>,
) -> Result<(Vec<EventData>, Vec<EventRow>), String> {
    let household = reading.household.id.as_str();
    let list = |scenario: Option<&str>| {
        retirecraft_ops::call(&reading.session, LIST_EVENTS, args(&ListEvents { household, scenario }))
            .and_then(read::<EventsResult>)
    };
    let shared = list(None).map(|s| s.events.into_iter().map(|r| r.event).collect());
    let rows = match scenario {
        Some(_) => list(scenario).map(|r| r.events),
        None => Ok(Vec::new()),
    };
    shared.and_then(|shared| Ok((shared, rows?))).map_err(|error| {
        trf(
            "The events could not be read, so nothing was saved: {message} ({code})",
            &[("message", &tr_text(&error.to_string())), ("code", error.code())],
        )
    })
}

impl EventsModel {
    /// The task "Add or change an event", while it is open.
    pub fn event_task(&self) -> Option<&EventTask> {
        self.task.as_ref()
    }

    /// The rows the task offers with `preset`: every event the plan sees, shared and its own, or, with a preset, those
    /// that do just that one thing.
    fn offered_rows(&self, preset: Option<NewEffect>) -> impl Iterator<Item = &EventRow> {
        self.rows.iter().filter(move |row| self.editable_of(&EventKey::of(row)).is_some_and(|e| fits(e, preset)))
    }

    /// Each row's key and name, for telling two of one name apart.
    fn named_rows(&self) -> Vec<(String, String)> {
        self.rows.iter().map(|r| (row_key(&EventKey::of(r)), r.event.name.clone())).collect()
    }

    /// The events the task's first question offers with `preset`, each by its name with whether it is shared or this
    /// plan's own as the detail. Two of one name are told apart by their place among them, "(2)" and so on, so no two
    /// choices share a name.
    pub fn task_items(&self, preset: Option<NewEffect>) -> Vec<WhichItem<EventKey>> {
        let named = self.named_rows();
        let named: Vec<(&str, &str)> = named.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
        self.offered_rows(preset)
            .map(|row| {
                let key = EventKey::of(row);
                let name = told_apart(&named, &row_key(&key));
                WhichItem { key, name, detail: kind_words(row).to_owned() }
            })
            .collect()
    }

    /// The name the task's first question gives event `key`, as [`Self::task_items`] does.
    pub fn task_item_name(&self, key: &EventKey) -> String {
        let named = self.named_rows();
        let named: Vec<(&str, &str)> = named.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
        let name = told_apart(&named, &row_key(key));
        if name == row_key(key) { key.id.clone() } else { name }
    }

    /// The name event `key` is to have once it is named `name`, told apart from the others as the first question tells
    /// them: for an event added or renamed, said in the live region as it will be listed.
    fn name_once(&self, key: &EventKey, name: &str) -> String {
        let at = row_key(key);
        let mut named = self.named_rows();
        match named.iter_mut().find(|(k, _)| *k == at) {
            Some(slot) => name.clone_into(&mut slot.1),
            None => named.push((at.clone(), name.to_owned())),
        }
        let named: Vec<(&str, &str)> = named.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
        told_apart(&named, &at)
    }

    /// The events on in this plan that are dated from an event it switches off, each by name with the name of the
    /// event it is dated from: their dates can't be worked out (#357). Read from the events as the plan has them, its
    /// changes to the shared ones applied.
    pub fn dated_from_off(&self) -> Vec<(String, String)> {
        let names = self.names();
        self.dated_from_off_rows()
            .into_iter()
            .map(|(row, off)| {
                (row.event.name.clone(), names.events.get(off).cloned().unwrap_or_else(|| off.to_owned()))
            })
            .collect()
    }

    /// The rows on in this plan dated from an event it switches off, each with the id of that event.
    pub(super) fn dated_from_off_rows(&self) -> Vec<(&EventRow, &str)> {
        let on: Vec<&str> = self.rows.iter().filter(|r| r.enabled).map(|r| r.event.id.as_str()).collect();
        self.rows
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|row| {
                let until = match &row.event.end {
                    Some(EventEndData::Until(point)) => Some(point),
                    _ => None,
                };
                let off = [Some(&row.event.start), until].into_iter().flatten().find_map(|point| match point {
                    Boundary::Event { id, .. } if !on.contains(&id.as_str()) => Some(id.as_str()),
                    _ => None,
                })?;
                Some((row, off))
            })
            .collect()
    }

    /// The status of the task's tile with `preset` (docs/ui-style-guide.md §3): how many events it offers, or that it
    /// needs attention while one of them is dated from an event switched off in this plan. Each event is named as the
    /// first question names it, and matched to those offered by its key, so two of one name are never taken for each
    /// other.
    pub fn event_tile_status(&self, preset: Option<NewEffect>) -> TileStatus {
        // A sale needs a property to sell, and an early repayment a debt to pay: the tile is still offered, and its task
        // says where to add one (#506).
        if preset == Some(NewEffect::SellProperty) && self.properties_offered().is_empty() {
            return TileStatus::Needs(tr("Needs a property first").to_owned());
        }
        if preset == Some(NewEffect::Overpay) && self.debts_offered().is_empty() {
            return TileStatus::Needs(tr("Needs a debt first").to_owned());
        }
        let offered: Vec<EventKey> = self.offered_rows(preset).map(EventKey::of).collect();
        let names = self.names();
        let stray: Vec<(String, String)> = self
            .dated_from_off_rows()
            .into_iter()
            .filter(|(row, _)| offered.contains(&EventKey::of(row)))
            .map(|(row, off)| {
                let off = names.events.get(off).cloned().unwrap_or_else(|| off.to_owned());
                (self.task_item_name(&EventKey::of(row)), off)
            })
            .collect();
        match (offered.len(), stray.as_slice()) {
            (0, _) => TileStatus::Nothing,
            (n, []) => TileStatus::Count(tile_count(preset, count(n))),
            (_, [(event, off)]) => TileStatus::Attention(trf(
                "{event} is dated from {off}, switched off in this plan",
                &[("event", event), ("off", off)],
            )),
            (_, many) => TileStatus::Attention(trn(
                count(many.len()),
                "{n} event is dated from an event switched off in this plan",
                "{n} events are dated from events switched off in this plan",
            )),
        }
    }

    /// The properties a sale can sell: the household's own, then those the events this plan runs buy, each by its id and
    /// its name. Two
    /// of one name are told apart by their place among them, "(2)" and so on, as the Home and debts hub tells them.
    pub fn properties_offered(&self) -> Vec<(String, String)> {
        let mut properties: Vec<(String, String)> = self
            .reading
            .as_ref()
            .map(|r| r.household.properties.iter().map(|p| (p.id.clone(), p.name.clone())).collect())
            .unwrap_or_default();
        for effect in self.planned_effects() {
            if let EffectData::BuyProperty { property, .. } = effect
                && !properties.iter().any(|(id, _)| *id == property.id)
            {
                properties.push((property.id.clone(), property.name.clone()));
            }
        }
        told_apart_all(&properties)
    }

    /// The debts an early repayment can pay: the household's own, then the loans the purchases this plan runs take out,
    /// each by its id and its name, two of one name told apart as [`Self::properties_offered`] tells them.
    pub fn debts_offered(&self) -> Vec<(String, String)> {
        let mut debts: Vec<(String, String)> = self
            .reading
            .as_ref()
            .map(|r| r.household.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())).collect())
            .unwrap_or_default();
        for effect in self.planned_effects() {
            if let EffectData::BuyProperty { loan: Some(loan), .. } = effect
                && !debts.iter().any(|(id, _)| *id == loan.id)
            {
                debts.push((loan.id.clone(), loan.name.clone()));
            }
        }
        told_apart_all(&debts)
    }

    /// The effects of the events this plan runs, as it has them: a shared event it switches off plans nothing here, so
    /// what it buys is neither sold nor paid off in it (#523 review).
    fn planned_effects(&self) -> impl Iterator<Item = &EffectData> {
        self.rows.iter().filter(|r| r.enabled).flat_map(|r| &r.event.effects)
    }

    /// The task on event `which`, or on a new one, with `preset`, belonging to `place`.
    pub(super) fn task_on(
        &mut self,
        which: Option<EventKey>,
        preset: Option<NewEffect>,
        place: TaskPlace,
    ) -> Option<EventTask> {
        self.reading.as_ref()?;
        let stored = match &which {
            Some(key) => Some(self.editable_of(key)?.clone()),
            None => None,
        };
        let (draft, next_key) = match (&which, &stored) {
            (Some(key), Some(event)) => EventTaskDraft::of(key.scope, event),
            _ => EventTaskDraft::fresh(preset),
        };
        self.task_serial += 1;
        Some(EventTask {
            which,
            preset,
            draft: draft.clone(),
            start: draft,
            problem: None,
            kept: None,
            stored,
            place,
            serial: self.task_serial,
            next_key,
            held: false,
        })
    }

    /// Opens the task on a new event, its effect of the kind `preset` already chosen when there is one. A task with
    /// something typed is kept when it is asked for again, as another screen's link asks: what was typed is not dropped,
    /// and it says why, in the live region and at its top.
    pub(super) fn open_task(&mut self, preset: Option<NewEffect>) {
        if let Some(task) = self.task.as_mut().filter(|task| task.changed()) {
            let why = trf(
                "{task} is still open with what was typed: save it or cancel it, then add the event.",
                &[("task", task_title(task.preset))],
            );
            self.said.push(why.clone());
            task.kept = Some(why);
            return;
        }
        let place = self.shell_at.clone();
        if let Some(task) = self.task_on(None, preset, place) {
            self.task = Some(task);
            self.removal = None;
            self.problem = None;
        }
    }

    /// Chooses in the task the event to change, or a new one: the fields show its values, and what was typed for the
    /// one before is dropped, with the note that it was kept.
    pub(super) fn choose_event(&mut self, which: Option<EventKey>) {
        let Some((place, preset)) = self.task.as_ref().map(|t| (t.place.clone(), t.preset)) else { return };
        if which.as_ref().is_some_and(|key| self.editable_of(key).is_none()) {
            return;
        }
        if let Some(task) = self.task_on(which, preset, place) {
            self.task = Some(task);
            self.problem = None;
        }
    }

    /// The task's draft changed. The user is answering, so what was said about the draft before no longer stands.
    pub(super) fn edit_task(&mut self, draft: EventTaskDraft) {
        let Some(task) = self.task.as_mut() else { return };
        if task.draft != draft {
            task.problem = None;
            self.problem = None;
        }
        task.draft = draft;
    }

    /// Adds an effect to the draft, after its others: of the task's preset kind, or an amount each year for an event
    /// that lasts and a payment out for a single moment, as the effect form always started. Nothing is saved.
    pub(super) fn add_task_effect(&mut self) {
        let Some(task) = self.task.as_mut() else { return };
        let kind =
            task.preset.unwrap_or(if task.draft.end.is_some() { NewEffect::Spending } else { NewEffect::PaymentOut });
        task.next_key += 1;
        task.draft.effects.push(EffectItem { key: task.next_key, effect: EffectSlot::New(EffectDraft::new(kind)) });
        task.problem = None;
        self.problem = None;
        let n = task.draft.effects.len().to_string();
        self.said.push(trf("Effect {n} added to what is typed: choose what it does.", &[("n", &n)]));
    }

    /// Moves the effect keyed `key` before the one above it, or after the one below it. Nothing is saved.
    pub(super) fn move_task_effect(&mut self, key: u64, earlier: bool) {
        let Some(task) = self.task.as_mut() else { return };
        let Some(from) = task.draft.place_of(key) else { return };
        let to = if earlier { from.checked_sub(1) } else { from.checked_add(1) };
        let Some(to) = to.filter(|to| *to < task.draft.effects.len()) else { return };
        task.draft.effects.swap(from, to);
        let (from, to) = ((from + 1).to_string(), (to + 1).to_string());
        self.said.push(trf("Effect {from} is now effect {to}, in what is typed.", &[("from", &from), ("to", &to)]));
    }

    /// Takes the effect keyed `key` off the draft, and what was said beside it. Nothing is saved, so nothing is asked.
    pub(super) fn remove_task_effect(&mut self, key: u64) {
        let Some(task) = self.task.as_mut() else { return };
        let Some(at) = task.draft.place_of(key) else { return };
        task.draft.effects.remove(at);
        if matches!(task.problem, Some((EventField::Effect(k, _), _)) if k == key) {
            task.problem = None;
        }
        let n = (at + 1).to_string();
        self.said.push(trf("Effect {n} taken off what is typed.", &[("n", &n)]));
    }

    /// Whether a field of the task waits for its value.
    pub(super) fn hold_task(&mut self, held: bool) {
        if let Some(task) = self.task.as_mut() {
            task.held = held;
        }
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_task(&mut self, field: EventField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.task.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: adds the new event through `add_event`, shared or this plan's own, or saves every change to
    /// the one chosen, its effects with them, through one `update_event` (AGENTS.md rule 14). The household is read
    /// afresh from the shell, and an event changed elsewhere since it was chosen is not overwritten. On success the task
    /// closes; on a refusal it stays open with its draft, and says why beside the field it is about.
    pub(super) fn confirm_task(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.task.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_task(EventField::Whole, why.to_owned());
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
                return self.refuse_task(EventField::Whole, why);
            }
        };
        let (shared, rows) = match fresh_events(&fresh, self.scenario.as_deref()) {
            Ok(events) => events,
            Err(why) => return self.refuse_task(EventField::Whole, why),
        };
        let now = task.which.as_ref().map(|key| match key.scope {
            EventScope::Household => shared.iter().find(|e| e.id == key.id).cloned(),
            EventScope::Scenario => rows.iter().find(|r| EventKey::of(r) == *key).map(|r| r.event.clone()),
        });
        // A backstop to the task closing when it is read so: an event changed or removed elsewhere since it was chosen
        // is not overwritten.
        if let Some(now) = &now
            && *now != task.stored
        {
            let why = tr(
                "This event was changed elsewhere since it was chosen, so nothing was saved. Close the task and open it again.",
            );
            return self.refuse_task(EventField::Whole, why.to_owned());
        }
        let draft = &task.draft;
        let scope = task.which.as_ref().map_or(draft.scope, |key| key.scope);
        let scenario = match self.scope_scenario(scope) {
            Ok(scenario) => scenario,
            Err(why) => return self.refuse_task(EventField::Whole, why),
        };
        let event = match self.task_event(&task, (&shared, &rows)) {
            Ok(event) => event,
            Err((field, why)) => return self.refuse_task(field, why),
        };
        let household = fresh.household.id.clone();
        let plan = self.scenario_name();
        let key = EventKey { scope, id: event.id.clone() };
        let name = self.name_once(&key, &event.name);
        let request = PutEvent { household: &household, scope, scenario: scenario.as_deref(), event: &event };
        let (op, done) = match now.flatten() {
            None => (ADD_EVENT, said_added(task.preset, scope, &name, &plan)),
            Some(now) if now == event => {
                self.task = None;
                self.said.push(tr("Nothing was changed.").to_owned());
                return;
            }
            Some(_) => (UPDATE_EVENT, said_changed(task.preset, scope, &name, &plan)),
        };
        let outcome = commit(shell, Some(&fresh), op, args(&request), &done);
        if self.took(outcome) {
            self.task = None;
        }
    }

    /// The event the task's draft makes, its effects in order, with a new id for a new one; or the first problem with
    /// the draft, the field it is about and why, in the order the fields are asked. `events` are the shared events as
    /// stored and the rows of the plan, read afresh.
    fn task_event(
        &self,
        task: &EventTask,
        (shared, rows): (&[EventData], &[EventRow]),
    ) -> Result<EventData, (EventField, String)> {
        let draft = &task.draft;
        let name = draft.name.trim();
        if name.is_empty() {
            return Err((EventField::Name, tr("Give the event a name.").to_owned()));
        }
        let scope = task.which.as_ref().map_or(draft.scope, |key| key.scope);
        let own = task.which.as_ref().map(|key| key.id.as_str());
        let (follow, open) = followed(scope, shared, rows);
        let names = self.names();
        let named = |id: &str| names.events.get(id).cloned().unwrap_or_else(|| id.to_owned());
        // A point already stored is left as it is: only one the task sets is checked, so an event whose stored date the
        // task would refuse can still be renamed (#337, #357, #384).
        if draft.start != task.start.start
            && let Some(why) = point_problem(&draft.start, false, own, (&follow, &open), named)
        {
            return Err((EventField::Start, why));
        }
        if draft.end != task.start.end
            && let Some(EventEndData::Until(point)) = &draft.end
            && let Some(why) = point_problem(point, true, own, (&follow, &open), named)
        {
            return Err((EventField::End, why));
        }
        let has_end = draft.end.is_some();
        if !has_end && draft.effects.iter().any(|e| e.effect.kind().yearly()) {
            return Err((
                EventField::End,
                tr("An amount each year needs an end: choose when the event ends.").to_owned(),
            ));
        }
        // Each new effect in turn, a purchase's ids taken from those planned before it, the draft's own included.
        let mut planning = self.planning();
        let mut effects = Vec::new();
        for item in &draft.effects {
            let made = match &item.effect {
                EffectSlot::Set(effect) => Some(effect.clone()),
                EffectSlot::New(effect) => effect.effect(has_end, &planning).map_err(|(field, why)| match field {
                    EffectField::End => (EventField::End, why),
                    field => (EventField::Effect(item.key, field), why),
                })?,
            };
            if let Some(EffectData::BuyProperty { property, loan, .. }) = &made {
                planning.properties.push(property.id.clone());
                planning.debts.extend(loan.iter().map(|l| l.id.clone()));
            }
            effects.extend(made);
        }
        // A life-event tile's task saves only an event its tile offers: one that does just its one thing (#505 review).
        if let Some(kind) = task.preset
            && !matches!(effects.as_slice(), [one] if NewEffect::of(one) == kind)
        {
            let why = trf(
                "{task} saves only an event that does just this one thing: change this one through Add or change an event.",
                &[("task", task_title(Some(kind)))],
            );
            return Err((EventField::Whole, why));
        }
        if task.held {
            return Err((
                EventField::Whole,
                tr("A field still waits for its value: finish it, or change it back, as the line beside it says.")
                    .to_owned(),
            ));
        }
        let id = match &task.which {
            Some(key) => key.id.clone(),
            None => {
                let mut taken: Vec<&str> = shared.iter().map(|e| e.id.as_str()).collect();
                taken.extend(rows.iter().map(|r| r.event.id.as_str()));
                new_id(name, &taken)
            }
        };
        Ok(EventData {
            id,
            name: name.to_owned(),
            category: draft.category,
            about: draft.about.clone(),
            start: draft.start.clone(),
            end: draft.end.clone(),
            effects,
            note: draft.note.clone(),
        })
    }
}

/// The preset filter, and the confirm's guards, which the task closing on a refresh stands in front of:
/// [`EventsModel::apply`] reads the shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::events::EventsIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shared event `id`, named `name`, with `effects` as stored.
    fn event(id: &str, name: &str, effects: serde_json::Value) -> serde_json::Value {
        json!({
            "id": id, "name": name, "category": "Other", "about": null, "start": "PlanStart",
            "end": { "For": { "months": 24 } }, "effects": effects, "note": "",
        })
    }

    /// Spending of `amount` a year, as stored.
    fn spending(amount: f64) -> serde_json::Value {
        json!({ "Flow": {
            "direction": "Expense", "annual_amount": amount, "growth": { "Inflation": { "floor": null, "cap": null } },
            "class": "Essential", "character": "Earnings", "counterparty": null,
        } })
    }

    /// One payment out of `amount`, as stored.
    fn payment(amount: f64) -> serde_json::Value {
        json!({ "LumpSum": {
            "direction": "Expense", "amount": amount, "real": true, "character": "Earnings", "account": null,
            "counterparty": null,
        } })
    }

    /// A shell over the England sample, kept in a data folder, with `events` added as shared events, and a model read
    /// over it.
    fn with_events(events: &[serde_json::Value]) -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        for event in events {
            shell.command(ADD_EVENT, json!({ "household": id, "scope": "household", "event": event }))?;
        }
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        Ok((dir, shell, model))
    }

    #[test]
    fn a_preset_offers_only_events_of_just_that_one_effect_and_a_new_event_starts_with_it() -> Got<()> {
        let (_dir, mut shell, mut model) = with_events(&[
            event("fees", "Fees", json!([spending(5_000.0)])),
            event("both", "Both", json!([spending(1_000.0), payment(2_000.0)])),
            event("gift", "Gift", json!([payment(3_000.0)])),
            event("date", "Date", json!([])),
        ])?;
        let ids = |preset| model.task_items(preset).into_iter().map(|i| i.key.id).collect::<Vec<_>>();
        assert_eq!(ids(None), ["fees", "both", "gift", "date"], "with no preset, every event");
        assert_eq!(ids(Some(NewEffect::Spending)), ["fees"], "spending alone, not spending and a payment");
        assert_eq!(ids(Some(NewEffect::PaymentOut)), ["gift"], "a payment out alone");
        assert_eq!(ids(Some(NewEffect::MoneyIn)), Vec::<String>::new(), "a payment out is not money in");
        assert_eq!(
            model.event_tile_status(Some(NewEffect::PaymentOut)),
            TileStatus::Count("1 one-off payment out".to_owned())
        );
        model.apply(&mut shell, EventsIntent::OpenTask(Some(NewEffect::PaymentOut)));
        let task = model.event_task().ok_or("the task opens")?;
        let kinds: Vec<NewEffect> = task.draft.effects.iter().map(|e| e.effect.kind()).collect();
        assert_eq!(kinds, [NewEffect::PaymentOut], "a new event starts with the preset's effect");
        assert!(!task.changed(), "which is where it starts, not something typed");
        Ok(())
    }

    /// The task open on event `fees`, its name typed.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, EventsModel)> {
        let (dir, mut shell, mut model) = with_events(&[event("fees", "Fees", json!([spending(5_000.0)]))])?;
        model.apply(&mut shell, EventsIntent::OpenTask(None));
        let key = EventKey { scope: EventScope::Household, id: "fees".to_owned() };
        model.apply(&mut shell, EventsIntent::ChooseEvent(Some(key)));
        let mut draft = model.event_task().map(|t| t.draft.clone()).ok_or("the task is open")?;
        draft.name = "Renamed fees".to_owned();
        model.apply(&mut shell, EventsIntent::EditTask(Box::new(draft)));
        Ok((dir, shell, model))
    }

    /// The shared event `id` as the shell holds it now.
    fn held(shell: &ShellModel, id: &str) -> Option<EventData> {
        let fresh = read_household(shell).ok()?;
        fresh_events(&fresh, None).ok()?.0.into_iter().find(|e| e.id == id)
    }

    #[test]
    fn a_confirm_after_the_what_if_mode_changed_unread_is_refused_and_nothing_is_saved() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let before = held(&shell, "fees");
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_task(&mut shell);
        let problem = model.event_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((EventField::Whole, why)) if why.contains("What-if")),
            "the place guard refuses: {problem:?}"
        );
        assert!(shell.what_if_edits().is_empty(), "nothing is held in the what-if copy");
        shell.apply(Intent::SetWhatIf(false));
        assert_eq!(held(&shell, "fees"), before, "nor saved");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_event_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let changed = event("fees", "Fees", json!([spending(7_000.0)]));
        let id = sample::UK_ENGLAND_COUPLE;
        shell.command(UPDATE_EVENT, json!({ "household": id, "scope": "household", "event": changed }))?;
        let after = held(&shell, "fees");
        model.confirm_task(&mut shell);
        let problem = model.event_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((EventField::Whole, why)) if why.contains("changed elsewhere")),
            "the backstop refuses: {problem:?}"
        );
        assert_eq!(held(&shell, "fees"), after, "and the change made elsewhere stands");
        Ok(())
    }
}
