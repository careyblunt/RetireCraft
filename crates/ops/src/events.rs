//! Event write operations (docs/07 §5.9, §9.2). A shared event is a fact every scenario holds (`scope: "household"`);
//! a scenario's own event is a decision (`scope: "scenario"`, with `scenario`). A scenario changes a shared event only
//! through an override, or detaches it.

use retirecraft_core::model::event::{Event, EventOverride};
use retirecraft_core::model::household::{Household, apply_override};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cascade::{self, Target};
use crate::edit::{add, added, parse, remove_or_preview, replace};
use crate::error::OpError;
use crate::project::RunControl;
use crate::scenarios::scenario_mut;
use crate::session::Session;

/// `list_events`.
pub const LIST_EVENTS: &str = "list_events";
/// `add_event`.
pub const ADD_EVENT: &str = "add_event";
/// `update_event`.
pub const UPDATE_EVENT: &str = "update_event";
/// `remove_event`.
pub const REMOVE_EVENT: &str = "remove_event";
/// `set_event_override`.
pub const SET_EVENT_OVERRIDE: &str = "set_event_override";
/// `clear_event_override`.
pub const CLEAR_EVENT_OVERRIDE: &str = "clear_event_override";
/// `detach_event`.
pub const DETACH_EVENT: &str = "detach_event";

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Scope {
    Household,
    Scenario,
}

/// Where an event lives: `None` for the household's shared events.
fn scope_of(scope: Scope, scenario: Option<String>) -> Result<Option<String>, OpError> {
    match (scope, scenario) {
        (Scope::Household, None) => Ok(None),
        (Scope::Scenario, Some(id)) => Ok(Some(id)),
        (Scope::Household, Some(_)) => Err(OpError::BadArgs(
            "`scenario` is for `scope: \"scenario\"`; a shared event belongs to the household".to_owned(),
        )),
        (Scope::Scenario, None) => Err(OpError::BadArgs("`scope: \"scenario\"` needs `scenario`".to_owned())),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutEvent {
    household: String,
    scope: Scope,
    #[serde(default)]
    scenario: Option<String>,
    event: Event,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveEvent {
    household: String,
    scope: Scope,
    #[serde(default)]
    scenario: Option<String>,
    id: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListEvents {
    household: String,
    #[serde(default)]
    scenario: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetOverride {
    household: String,
    scenario: String,
    event: String,
    #[serde(rename = "override")]
    over: EventOverride,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfEvent {
    household: String,
    scenario: String,
    event: String,
}

fn events_of<'a>(h: &'a mut Household, scenario: Option<&str>) -> Result<&'a mut Vec<Event>, OpError> {
    match scenario {
        None => Ok(&mut h.events),
        Some(id) => Ok(&mut scenario_mut(h, id)?.events),
    }
}

/// `list_events`: the household's shared events and, with `scenario`, that scenario's own events, each with the
/// scenario's override applied. A shared event the scenario switches off is listed with `enabled: false`.
pub fn list_events(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let ListEvents { household, scenario } = parse(args)?;
    let mut h = session.household(&household)?;
    let mut rows = Vec::new();
    let chosen = match &scenario {
        Some(id) => Some(scenario_mut(&mut h, id)?.clone()),
        None => None,
    };
    for event in &h.events {
        let over = chosen.as_ref().and_then(|s| s.event_overrides.get(&event.id));
        let (shown, enabled) = match over {
            Some(over) => match apply_override(event, over) {
                Some(applied) => (applied, true),
                None => (event.clone(), false),
            },
            None => (event.clone(), true),
        };
        rows.push(json!({ "scope": "household", "enabled": enabled, "overridden": over.is_some(), "override": over, "event": shown }));
    }
    if let Some(s) = &chosen {
        for event in &s.events {
            rows.push(
                json!({ "scope": "scenario", "enabled": true, "overridden": false, "override": null, "event": event }),
            );
        }
    }
    Ok(json!({ "events": rows }))
}

/// `add_event`.
pub fn add_event(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutEvent { household, scope, scenario, event } = parse(args)?;
    let at = scope_of(scope, scenario)?;
    let id = event.id.clone();
    let edited =
        session.edit(ADD_EVENT, &household, |h| add(events_of(h, at.as_deref())?, event, |e| &e.id, "event"))?;
    Ok(added(&id, edited.warnings))
}

/// `update_event`.
pub fn update_event(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutEvent { household, scope, scenario, event } = parse(args)?;
    let at = scope_of(scope, scenario)?;
    let id = event.id.clone();
    let edited =
        session.edit(UPDATE_EVENT, &household, |h| replace(events_of(h, at.as_deref())?, event, |e| &e.id, "event"))?;
    Ok(added(&id, edited.warnings))
}

/// `remove_event`.
pub fn remove_event(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let RemoveEvent { household, scope, scenario, id, confirm } = parse(args)?;
    let target = Target::Event { scenario: scope_of(scope, scenario)?, id: id.clone() };
    remove_or_preview(session, REMOVE_EVENT, &household, ("event", &id), confirm, |h, figs| {
        let dates = cascade::Dates::from(h, figs.get());
        cascade::remove(h, target, &dates)
    })
}

/// `set_event_override`: the scenario's override of a shared event, replaced.
pub fn set_event_override(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let SetOverride { household, scenario, event, over } = parse(args)?;
    let edited = session.edit(SET_EVENT_OVERRIDE, &household, |h| {
        if !h.events.iter().any(|e| e.id == event) {
            return Err(OpError::BadArgs(format!("there is no shared event with the id {event:?} to override")));
        }
        scenario_mut(h, &scenario)?.event_overrides.insert(event.clone(), over);
        Ok(())
    })?;
    Ok(added(&event, edited.warnings))
}

/// `clear_event_override`.
pub fn clear_event_override(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfEvent { household, scenario, event } = parse(args)?;
    let edited = session.edit(CLEAR_EVENT_OVERRIDE, &household, |h| {
        scenario_mut(h, &scenario)?
            .event_overrides
            .remove(&event)
            .map(|_| ())
            .ok_or_else(|| OpError::BadArgs(format!("the scenario has no override of the event {event:?}")))
    })?;
    Ok(added(&event, edited.warnings))
}

/// `detach_event`: copies a shared event into the scenario, with the scenario's override applied, and switches the
/// shared one off there (§5.9).
pub fn detach_event(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfEvent { household, scenario, event } = parse(args)?;
    let edited = session.edit(DETACH_EVENT, &household, |h| {
        let shared = h
            .events
            .iter()
            .find(|e| e.id == event)
            .cloned()
            .ok_or_else(|| OpError::BadArgs(format!("there is no shared event with the id {event:?}")))?;
        let s = scenario_mut(h, &scenario)?;
        let over = s.event_overrides.get(&event).cloned().unwrap_or_default();
        if over.enabled == Some(false) {
            return Err(OpError::BadArgs(format!("the scenario has already switched the event {event:?} off")));
        }
        let own = apply_override(&shared, &over).unwrap_or(shared);
        s.events.push(own);
        s.event_overrides.insert(event.clone(), EventOverride { enabled: Some(false), ..EventOverride::default() });
        Ok(())
    })?;
    Ok(added(&event, edited.warnings))
}

// ---- schemas ----

fn base(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "household": {"type": "string", "description": "The household's id."} });
    if let (Some(map), Some(more)) = (properties.as_object_mut(), extra.as_object()) {
        map.extend(more.clone());
    }
    json!({ "type": "object", "additionalProperties": false, "required": required, "properties": properties })
}

fn scope_properties() -> Value {
    json!({
        "scope": {"enum": ["household", "scenario"], "description": "`household`: an event every scenario shares. `scenario`: an event of one scenario only."},
        "scenario": {"type": "string", "description": "The scenario's id; required for `scope: \"scenario\"`, not allowed otherwise."},
    })
}

/// The schema of `list_events`.
pub fn list_events_schema() -> Value {
    base(
        json!({"scenario": {"type": "string", "description": "A scenario's id: its own events are listed too, and overrides applied."}}),
        &["household"],
    )
}
/// The schema of `add_event` and `update_event`.
pub fn put_event_schema() -> Value {
    let mut extra = scope_properties();
    if let Some(map) = extra.as_object_mut() {
        map.insert("event".to_owned(), json!({"type": "object", "description": "The event as stored; `update_event` replaces the one with the same id."}));
    }
    base(extra, &["household", "scope", "event"])
}
/// The schema of `remove_event`.
pub fn remove_event_schema() -> Value {
    let mut schema = crate::edit::remove_schema("event");
    if let (Some(map), Some(more)) =
        (schema.get_mut("properties").and_then(Value::as_object_mut), scope_properties().as_object())
    {
        map.extend(more.clone());
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push(json!("scope"));
    }
    schema
}
/// The schema of `set_event_override`.
pub fn set_event_override_schema() -> Value {
    base(
        json!({
            "scenario": {"type": "string", "description": "The scenario's id."},
            "event": {"type": "string", "description": "The shared event's id."},
            "override": {"type": "object", "description": "{enabled, start, end, scale}: each optional. `enabled: false` switches the event off; `scale` multiplies its amounts."},
        }),
        &["household", "scenario", "event", "override"],
    )
}
/// The schema of `clear_event_override` and `detach_event`.
pub fn of_event_schema() -> Value {
    base(
        json!({
            "scenario": {"type": "string", "description": "The scenario's id."},
            "event": {"type": "string", "description": "The shared event's id."},
        }),
        &["household", "scenario", "event"],
    )
}
