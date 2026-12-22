//! Scenario write operations (docs/07 §9.2, §5.3): scenarios, the policies in them, streams and the decisions a
//! scenario holds (assumptions, drawdown, conversions, spending rule, stress tests, annuity purchases and moves). Every
//! one changes the household through [`Session::edit`], so it is journalled, undoable and checked (§9.1).
//!
//! `create_scenario` and the `set_*` operations take the whole item as it is stored and replace what was there, as
//! `add_*` and `update_*` do for the facts. Every operation takes `household` and, except for the scenario ones,
//! `scenario` (the scenario's id).

use retirecraft_core::PackData;
use retirecraft_core::model::account::AccountPolicy;
use retirecraft_core::model::assumptions::Assumptions;
use retirecraft_core::model::drawdown::DrawdownPolicy;
use retirecraft_core::model::household::{EntitlementPolicy, Household, PersonPolicy, Scenario};
use retirecraft_core::model::policy::{AnnuityEvent, ConversionPolicy, RegionMove};
use retirecraft_core::model::stream::CashFlowStream;
use retirecraft_core::returns::StressSequence;
use retirecraft_core::spending::SpendingRule;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cascade::{self, Change, Target};
use crate::describe;
use crate::edit::{add, added, parse, remove_or_preview, replace};
use crate::error::OpError;
use crate::project::RunControl;
use crate::session::Session;

/// `list_scenarios`.
pub const LIST_SCENARIOS: &str = "list_scenarios";
/// `create_scenario`.
pub const CREATE_SCENARIO: &str = "create_scenario";
/// `clone_scenario`.
pub const CLONE_SCENARIO: &str = "clone_scenario";
/// `rename_scenario`.
pub const RENAME_SCENARIO: &str = "rename_scenario";
/// `delete_scenario`.
pub const DELETE_SCENARIO: &str = "delete_scenario";
/// `set_policy`.
pub const SET_POLICY: &str = "set_policy";
/// `add_stream`.
pub const ADD_STREAM: &str = "add_stream";
/// `update_stream`.
pub const UPDATE_STREAM: &str = "update_stream";
/// `remove_stream`.
pub const REMOVE_STREAM: &str = "remove_stream";
/// `set_assumptions`.
pub const SET_ASSUMPTIONS: &str = "set_assumptions";
/// `set_drawdown`.
pub const SET_DRAWDOWN: &str = "set_drawdown";
/// `set_conversions`.
pub const SET_CONVERSIONS: &str = "set_conversions";
/// `set_spending_rule`.
pub const SET_SPENDING_RULE: &str = "set_spending_rule";
/// `set_stress`.
pub const SET_STRESS: &str = "set_stress";
/// `set_annuity_purchases`.
pub const SET_ANNUITY_PURCHASES: &str = "set_annuity_purchases";
/// `set_scenario_pack`.
pub const SET_SCENARIO_PACK: &str = "set_scenario_pack";
/// `set_moves`.
pub const SET_MOVES: &str = "set_moves";

/// The scenario `id` of `h`, for change.
pub(crate) fn scenario_mut<'a>(h: &'a mut Household, id: &str) -> Result<&'a mut Scenario, OpError> {
    let known: Vec<String> = h.scenarios.iter().map(|s| s.id.clone()).collect();
    let household = h.id.clone();
    h.scenarios.iter_mut().find(|s| s.id == id).ok_or_else(|| OpError::NoScenario {
        household,
        scenario: id.to_owned(),
        known: known.join(", "),
    })
}

/// The error for a scenario `id` that `h` does not have.
pub(crate) fn no_scenario(h: &Household, id: &str) -> OpError {
    let known: Vec<String> = h.scenarios.iter().map(|s| s.id.clone()).collect();
    OpError::NoScenario { household: h.id.clone(), scenario: id.to_owned(), known: known.join(", ") }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnlyHousehold {
    household: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutScenario {
    household: String,
    scenario: Scenario,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CloneScenario {
    household: String,
    from: String,
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameScenario {
    household: String,
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteScenario {
    household: String,
    id: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum PolicyKind {
    Person,
    Account,
    Entitlement,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetPolicy {
    household: String,
    scenario: String,
    kind: PolicyKind,
    id: String,
    policy: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutStream {
    household: String,
    scenario: String,
    stream: CashFlowStream,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveStream {
    household: String,
    scenario: String,
    id: String,
    #[serde(default)]
    confirm: bool,
}

/// `list_scenarios`: each scenario's id and name.
pub fn list_scenarios(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OnlyHousehold { household } = parse(args)?;
    let h = session.household(&household)?;
    let rows: Vec<Value> = h
        .scenarios
        .iter()
        .map(|s| json!({ "id": s.id, "name": s.name, "streams": s.streams.len(), "events": s.events.len() }))
        .collect();
    Ok(json!({ "scenarios": rows }))
}

/// `create_scenario`.
pub fn create_scenario(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutScenario { household, scenario } = parse(args)?;
    let id = scenario.id.clone();
    let edited = session.edit(CREATE_SCENARIO, &household, |h| {
        // A cited source must be the pack's own default, exactly (§11.8, #401).
        let found = describe::check_cited(
            &h.jurisdiction.pack,
            &scenario.assumptions,
            &format!("scenarios[{}]", h.scenarios.len()),
        )?;
        if !found.is_empty() {
            return Err(OpError::Invalid(found));
        }
        // Compared with every scenario's purchases, not only this one's: a new scenario may carry a copy of a stored
        // purchase, as `clone_scenario` makes, and a copy is not new.
        let held: Vec<AnnuityEvent> = h.scenarios.iter().flat_map(|s| s.annuities.iter().cloned()).collect();
        check_annuities(&h.jurisdiction.pack, &held, &scenario.annuities)?;
        add(&mut h.scenarios, scenario, |s| &s.id, "scenario")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `clone_scenario`.
pub fn clone_scenario(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let CloneScenario { household, from, id, name } = parse(args)?;
    let edited = session.edit(CLONE_SCENARIO, &household, |h| {
        let mut copy = scenario_mut(h, &from)?.clone();
        copy.id = id.clone();
        copy.name = name;
        add(&mut h.scenarios, copy, |s| &s.id, "scenario")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `rename_scenario`.
pub fn rename_scenario(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let RenameScenario { household, id, name } = parse(args)?;
    let edited = session.edit(RENAME_SCENARIO, &household, |h| {
        scenario_mut(h, &id)?.name = name;
        Ok(())
    })?;
    Ok(added(&id, edited.warnings))
}

/// `delete_scenario`: destructive, so it previews until `confirm: true` (§9.4). Nothing refers to a scenario.
pub fn delete_scenario(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let DeleteScenario { household, id, confirm } = parse(args)?;
    remove_or_preview(session, DELETE_SCENARIO, &household, ("scenario", &id), confirm, |h, _| {
        let at = h.scenarios.iter().position(|s| s.id == id).ok_or_else(|| no_scenario(h, &id))?;
        let gone = h.scenarios.remove(at);
        Ok(vec![Change {
            scenario: Some(gone.id.clone()),
            item: format!("scenario {:?}", gone.name),
            change: format!(
                "removed with its {} streams, {} events and every decision in it",
                gone.streams.len(),
                gone.events.len()
            ),
        }])
    })
}

/// `set_policy`: the person, account or entitlement policy of one scenario, replaced.
pub fn set_policy(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let SetPolicy { household, scenario, kind, id, policy } = parse(args)?;
    let edited = session.edit(SET_POLICY, &household, |h| {
        let s = scenario_mut(h, &scenario)?;
        let missing = || OpError::BadArgs(format!("the household has no such item with the id {id:?}"));
        match kind {
            PolicyKind::Person => {
                let policy: PersonPolicy = parse(policy)?;
                *s.people.get_mut(&id).ok_or_else(missing)? = policy;
            }
            PolicyKind::Account => {
                let policy: AccountPolicy = parse(policy)?;
                *s.accounts.get_mut(&id).ok_or_else(missing)? = policy;
            }
            PolicyKind::Entitlement => {
                let policy: EntitlementPolicy = parse(policy)?;
                *s.entitlements.get_mut(&id).ok_or_else(missing)? = policy;
            }
        }
        Ok(())
    })?;
    Ok(added(&id, edited.warnings))
}

/// `add_stream`.
pub fn add_stream(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutStream { household, scenario, stream } = parse(args)?;
    let id = stream.id.clone();
    let edited = session
        .edit(ADD_STREAM, &household, |h| add(&mut scenario_mut(h, &scenario)?.streams, stream, |x| &x.id, "stream"))?;
    Ok(added(&id, edited.warnings))
}

/// `update_stream`.
pub fn update_stream(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let PutStream { household, scenario, stream } = parse(args)?;
    let id = stream.id.clone();
    let edited = session.edit(UPDATE_STREAM, &household, |h| {
        replace(&mut scenario_mut(h, &scenario)?.streams, stream, |x| &x.id, "stream")
    })?;
    Ok(added(&id, edited.warnings))
}

/// `remove_stream`.
pub fn remove_stream(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let RemoveStream { household, scenario, id, confirm } = parse(args)?;
    let target = Target::Stream { scenario, id: id.clone() };
    remove_or_preview(session, REMOVE_STREAM, &household, ("stream", &id), confirm, |h, figs| {
        let dates = cascade::Dates::from(h, figs.get());
        cascade::remove(h, target, &dates)
    })
}

fn set<T: serde::de::DeserializeOwned>(
    session: &Session,
    op: &'static str,
    args: Value,
    key: &str,
    apply: impl FnOnce(&mut Scenario, T),
) -> Result<Value, OpError> {
    set_in(session, op, args, key, |_, s, v| {
        apply(s, v);
        Ok(())
    })
}

/// As [`set`], for a change that needs the household's pack id.
fn set_in<T: serde::de::DeserializeOwned>(
    session: &Session,
    op: &'static str,
    args: Value,
    key: &str,
    apply: impl FnOnce(&str, &mut Scenario, T) -> Result<(), OpError>,
) -> Result<Value, OpError> {
    let Value::Object(mut map) = args else {
        return Err(OpError::BadArgs("the arguments must be an object".to_owned()));
    };
    let mut take = |name: &str| map.remove(name).ok_or_else(|| OpError::BadArgs(format!("missing field `{name}`")));
    let household: String = parse(take("household")?)?;
    let scenario: String = parse(take("scenario")?)?;
    let value: T = parse(take(key)?)?;
    if let Some(extra) = map.keys().next() {
        return Err(OpError::BadArgs(format!("unknown field `{extra}`")));
    }
    let edited = session.edit(op, &household, |h| {
        let pack = h.jurisdiction.pack.clone();
        apply(&pack, scenario_mut(h, &scenario)?, value)
    })?;
    Ok(added(&scenario, edited.warnings))
}

/// `set_assumptions`. The sources are worked out, not taken (§11.8, #401): a value that changed becomes `Entered`, or
/// `NotEntered` when it was taken away, and one that did not change keeps its source. A value that changed to the
/// pack's cited default takes back the pack's `Cited` source, as does one that is that default already, recorded
/// `Entered`, when the call's `sources` give it a `Cited` one ([`describe::recite`]).
pub fn set_assumptions(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set_in(session, SET_ASSUMPTIONS, args, "assumptions", |pack, s, mut v: Assumptions| {
        let sent = v.clone();
        v.restamp_from(&s.assumptions);
        describe::recite(pack, &s.assumptions, &sent, &mut v);
        s.assumptions = v;
        Ok(())
    })
}
/// `set_drawdown`.
pub fn set_drawdown(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_DRAWDOWN, args, "drawdown", |s, v: DrawdownPolicy| s.drawdown = v)
}
/// `set_conversions`.
pub fn set_conversions(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_CONVERSIONS, args, "conversions", |s, v: Vec<ConversionPolicy>| s.conversions = v)
}
/// `set_spending_rule`.
pub fn set_spending_rule(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_SPENDING_RULE, args, "spending_rule", |s, v: SpendingRule| s.spending_rule = v)
}
/// `set_stress`.
pub fn set_stress(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_STRESS, args, "stress", |s, v: Vec<StressSequence>| s.stress = v)
}
/// `set_annuity_purchases`.
pub fn set_annuity_purchases(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set_in(session, SET_ANNUITY_PURCHASES, args, "annuities", |pack, s, v: Vec<AnnuityEvent>| {
        check_annuities(pack, &s.annuities, &v)?;
        s.annuities = v;
        Ok(())
    })
}

/// Refuses a purchase that asks for the tax-free share first in a pack that has none ([`Jurisdiction::annuity_tax_free_share`],
/// #626), rather than leaving the flag to be ignored in silence (rule 15). A pack this build doesn't have is not checked.
///
/// Only a purchase that is new or changed is refused: one equal to a purchase in `stored` passes, so a household whose
/// scenario kept the flag from before the pack said so can still add, change or remove its other purchases.
/// `clone_scenario` copies stored purchases and so needs no check.
fn check_annuities(pack: &str, stored: &[AnnuityEvent], purchases: &[AnnuityEvent]) -> Result<(), OpError> {
    let Some(found) = crate::packs::pack(pack) else { return Ok(()) };
    if found.annuity_tax_free_share() {
        return Ok(());
    }
    match purchases.iter().enumerate().find(|(_, a)| a.tax_free_first && !stored.contains(a)) {
        Some((n, purchase)) => Err(OpError::BadArgs(format!(
            "the pack {pack:?} has no tax-free share to take first on an annuity purchase, so `tax_free_first` \
             must be false (annuity purchase #{} from {:?}); `describe_pack` gives `annuity_tax_free_share`",
            n + 1,
            purchase.from
        ))),
        None => Ok(()),
    }
}
/// `set_moves`.
pub fn set_moves(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_MOVES, args, "moves", |s, v: Vec<RegionMove>| s.moves = v)
}

/// `set_scenario_pack`: the scenario's pack decisions, replaced; the pack's scenario schema checks them (R2).
pub fn set_scenario_pack(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    set(session, SET_SCENARIO_PACK, args, "pack", |s, v: Value| s.pack = PackData(v))
}

// ---- schemas ----

fn base(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "household": {"type": "string", "description": "The household's id."} });
    if let (Some(map), Some(more)) = (properties.as_object_mut(), extra.as_object()) {
        map.extend(more.clone());
    }
    json!({ "type": "object", "additionalProperties": false, "required": required, "properties": properties })
}

fn scenario_id() -> Value {
    json!({"type": "string", "description": "The scenario's id."})
}

/// The schema of `list_scenarios`.
pub fn list_scenarios_schema() -> Value {
    base(json!({}), &["household"])
}
/// The schema of `create_scenario`.
pub fn create_scenario_schema() -> Value {
    base(
        json!({"scenario": {"type": "object", "description": "The scenario as stored: id, name, a policy for every person, account and entitlement, streams, assumptions and the other decisions. Its annuity purchases may set `tax_free_first` only where the pack's `annuity_tax_free_share` (`describe_pack`) is true, unless the household's scenarios already hold the same purchase; otherwise the call is refused."}}),
        &["household", "scenario"],
    )
}
/// The schema of `clone_scenario`.
pub fn clone_scenario_schema() -> Value {
    base(
        json!({
            "from": {"type": "string", "description": "The id of the scenario to copy."},
            "id": {"type": "string", "description": "The copy's id."},
            "name": {"type": "string", "description": "The copy's name."},
        }),
        &["household", "from", "id", "name"],
    )
}
/// The schema of `rename_scenario`.
pub fn rename_scenario_schema() -> Value {
    base(
        json!({"id": scenario_id(), "name": {"type": "string", "description": "The new name."}}),
        &["household", "id", "name"],
    )
}
/// The schema of `delete_scenario`.
pub fn delete_scenario_schema() -> Value {
    crate::edit::remove_schema("scenario")
}
/// The schema of `set_policy`.
pub fn set_policy_schema() -> Value {
    base(
        json!({
            "scenario": scenario_id(),
            "kind": {"enum": ["person", "account", "entitlement"], "description": "Which policy."},
            "id": {"type": "string", "description": "The person's, account's or entitlement's id."},
            "policy": {"type": "object", "description": "The policy as stored, replacing the scenario's: a person's retirement month and life expectancy age; an account's contributions, one-time amounts, employer rule and pack fields; an entitlement's pack fields."},
        }),
        &["household", "scenario", "kind", "id", "policy"],
    )
}
/// The schema of `add_stream` and `update_stream`.
pub fn put_stream_schema() -> Value {
    base(
        json!({"scenario": scenario_id(), "stream": {"type": "object", "description": "The stream as stored; `update_stream` replaces the one with the same id."}}),
        &["household", "scenario", "stream"],
    )
}
/// The schema of `remove_stream`.
pub fn remove_stream_schema() -> Value {
    let mut schema = crate::edit::remove_schema("stream");
    if let Some(map) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        map.insert("scenario".to_owned(), scenario_id());
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push(json!("scenario"));
    }
    schema
}
/// The schema of a `set_*` operation that replaces the scenario's `key`.
pub fn set_schema(key: &str, kind: Value, what: &str) -> Value {
    base(json!({"scenario": scenario_id(), key: {"type": kind, "description": what}}), &["household", "scenario", key])
}

/// The schema of `set_assumptions`.
pub fn set_assumptions_schema() -> Value {
    set_schema(
        "assumptions",
        json!("object"),
        "The assumptions as stored: inflation, returns and volatility by tier, shape, deterministic rate, correlation, surplus rule and survivor factor. Inflation, each tier's return and volatility, the correlation and the survivor factor may be null: not entered, so a run that needs it is refused with `assumption_not_entered` (a couple's run needs the survivor factor; a one-person plan's is never used). Leaving out a key, at any level (`inflation`, `correlation`, `survivor_expense_factor`, or a tier under `returns` or `volatility`), is the same as null. `sources` may be left out and is otherwise not used: a value that changes becomes `Entered` (`NotEntered` when set to null), one that changes to the pack's cited default takes back the pack's `Cited` source, and one that does not change keeps its source, except that a value at the pack's default recorded `Entered` takes back the `Cited` source when `sources` gives it a `Cited` one.",
    )
}
/// The schema of `set_drawdown`.
pub fn set_drawdown_schema() -> Value {
    set_schema(
        "drawdown",
        json!(["object", "string"]),
        "The drawdown policy as stored: `Proportional`, or `Phased` with its phases.",
    )
}
/// The schema of `set_conversions`.
pub fn set_conversions_schema() -> Value {
    set_schema(
        "conversions",
        json!("array"),
        "The scenario's whole list of conversion policies, replacing it; empty for none.",
    )
}
/// The schema of `set_spending_rule`.
pub fn set_spending_rule_schema() -> Value {
    set_schema("spending_rule", json!(["object", "string"]), "The spending rule as stored: `None`, or a `Guardrail`.")
}
/// The schema of `set_stress`.
pub fn set_stress_schema() -> Value {
    set_schema("stress", json!("array"), "The scenario's whole list of stress tests, replacing it; empty for none.")
}
/// The schema of `set_annuity_purchases`.
pub fn set_annuity_purchases_schema() -> Value {
    set_schema(
        "annuities",
        json!("array"),
        "The scenario's whole list of annuity purchases, replacing it; empty for none. A purchase may set `tax_free_first` only where the pack's `annuity_tax_free_share` (`describe_pack`) is true; for any other pack the call is refused.",
    )
}
/// The schema of `set_moves`.
pub fn set_moves_schema() -> Value {
    set_schema(
        "moves",
        json!("array"),
        "The scenario's whole list of moves between regions, replacing it; empty to stay put.",
    )
}

/// The schema of `set_scenario_pack`.
pub fn set_scenario_pack_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["household", "scenario", "pack"],
        "properties": {
            "household": {"type": "string", "description": "The household's id."},
            "scenario": scenario_id(),
            "pack": {"type": "object", "description": "The pack's decisions for the scenario, replacing them; `list_kinds` and the pack's scenario fields say which. A field of type `Person` takes the id of one of the household's people."}
        }
    })
}
