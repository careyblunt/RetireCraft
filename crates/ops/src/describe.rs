//! `describe_pack` (docs/07 §9.2, §11.8, #401): what a form needs to know of a pack before any household exists, its
//! regions, currency, person and scenario fields, and its cited defaults, and the checks that keep a pack's citation
//! honest on a scenario's assumptions.
//!
//! **The defaults' figures year** is the pack's latest year of built-in figures, as `list_targets` takes it. A
//! household has no figures year of its own, so the same year is the one `set_assumptions` restores a default from.
//!
//! **A cited source must be real.** A scenario written with a `Cited` source is accepted only when the source is the
//! pack's own default for that assumption exactly: the household's pack, the source id, a figures year the pack has the
//! default for, and the value (within 1e-12). Anything else is refused with `assumption_source_mismatch` (an `invalid_plan` issue),
//! rather than recorded as `Entered`: relabelling a figure would hide that the caller's claim was wrong.
//!
//! **Back to the cited default.** In `set_assumptions`, a value that changes to the pack's default (within 1e-12) for the
//! defaults' figures year takes back the pack's `Cited` source, so typing the default in again is not recorded as the
//! user's own figure; so does a value that was the default already, recorded `Entered`, when the call's `sources` give
//! it a `Cited` one (#431). Any other value that does not change keeps its source, as before.

use retirecraft_core::model::assumptions::{Assumption, AssumptionSource, Assumptions, Correlation, Tier};
use retirecraft_core::{CitedDefault, DefaultAssumptions, DefaultSource, Issue, Jurisdiction};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs::{self, pack};
use crate::project::RunControl;
use crate::session::Session;

/// `describe_pack`.
pub const DESCRIBE_PACK: &str = "describe_pack";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    pack: String,
    #[serde(default)]
    birth_years: Vec<i32>,
}

/// The figures year a pack's defaults are taken from: its latest year of built-in figures, `None` when it has none.
pub(crate) fn defaults_year(pack: &dyn Jurisdiction) -> Option<i32> {
    pack.figures().built_in_years().iter().max().copied()
}

/// The pack's defaults for its defaults' figures year; none when it has no built-in figures.
fn defaults_of(pack: &dyn Jurisdiction) -> DefaultAssumptions {
    defaults_year(pack).map(|year| pack.figures().default_assumptions(year)).unwrap_or_default()
}

fn source_json(source: &DefaultSource) -> Value {
    json!({ "id": source.id, "title": source.title, "figures_year": source.figures_year })
}

fn cited_json(d: &CitedDefault) -> Value {
    json!({ "value": d.value, "source": source_json(&d.source) })
}

/// The tiers that have a default, by name; a tier with none is left out.
fn tiers_json(of: impl Fn(Tier) -> Option<CitedDefault>) -> Value {
    let map: Map<String, Value> =
        Tier::ALL.iter().filter_map(|t| of(*t).map(|d| (t.name().to_owned(), cited_json(&d)))).collect();
    Value::Object(map)
}

/// `describe_pack`: a pack's regions, currency, person and scenario fields, cited defaults and, for each birth year
/// given, the life expectancy default.
pub fn describe_pack(_: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Args { pack: id, birth_years } = parse(args)?;
    let found = packs::find(&id)?;
    let year = defaults_year(found);
    let d = defaults_of(found);
    let mut defaults = Map::new();
    if let Some(x) = &d.inflation {
        defaults.insert("inflation".to_owned(), cited_json(x));
    }
    defaults.insert("returns".to_owned(), tiers_json(|t| *d.returns.get(t)));
    defaults.insert("volatility".to_owned(), tiers_json(|t| *d.volatility.get(t)));
    if let Some(x) = &d.correlation {
        defaults.insert("correlation".to_owned(), cited_json(x));
    }
    if let Some(x) = &d.survivor_expense_factor {
        defaults.insert("survivor_expense_factor".to_owned(), cited_json(x));
    }
    // A cited return is the rate the source describes, so the deterministic line grows at it as entered (§7.5, §11.8).
    if Tier::ALL.iter().any(|t| d.returns.get(*t).is_some()) {
        defaults.insert("deterministic_rate".to_owned(), json!("Arithmetic"));
    }
    let life: Vec<Value> = birth_years
        .iter()
        .map(|birth| {
            let default = year.and_then(|y| found.figures().life_expectancy(y, *birth));
            json!({
                "birth_year": birth,
                "default": default.map(|x| json!({ "age": x.age, "source": source_json(&x.source) })),
            })
        })
        .collect();
    Ok(json!({
        "pack": found.id(),
        "figures_year": year,
        "regions": found.regions(),
        "currency": found.currency(),
        "role_names": role_names_json(found),
        "annuity_tax_free_share": found.annuity_tax_free_share(),
        "person_fields": found.person_fields(),
        "scenario_fields": found.scenario_fields(),
        "defaults": defaults,
        "life_expectancy": life,
    }))
}

/// The pack's names for its account roles, `{role, name}` each, in the pack's order: `role` is the role as the plan
/// stores it and `name` the English text, the translation key (#595, #626). A role the pack does not name is left out.
pub(crate) fn role_names_json(pack: &dyn Jurisdiction) -> Value {
    Value::Array(pack.role_names().iter().map(|(role, name)| json!({ "role": role, "name": name })).collect())
}

/// The schema of `describe_pack`.
pub fn describe_pack_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["pack"],
        "properties": {
            "pack": {"type": "string", "description": "The pack's id, as `about` lists it."},
            "birth_years": {"type": "array", "items": {"type": "integer"}, "description": "Birth years to give the life expectancy default for, one entry each in the result's `life_expectancy`."}
        }
    })
}

/// The value `assumption` has in `a`, when it is one number: a rate, a correlation that is one value for every pair, or
/// the survivor expense factor.
fn number(a: &Assumptions, assumption: Assumption) -> Option<f64> {
    match assumption {
        Assumption::Inflation => a.inflation,
        Assumption::Return(t) => *a.returns.get(t),
        Assumption::Volatility(t) => *a.volatility.get(t),
        Assumption::Correlation => match &a.correlation {
            Some(Correlation::Uniform(v)) => Some(*v),
            Some(Correlation::Matrix(_)) | None => None,
        },
        Assumption::SurvivorExpenseFactor => a.survivor_expense_factor,
    }
}

/// Whether `value` is the default `default`, within a tolerance far below any figure's precision, so a value a form
/// works out from text (`7.0 * 0.01` is not `0.07` exactly) still matches.
fn same(value: Option<f64>, default: f64) -> bool {
    value.is_some_and(|v| (v - default).abs() <= 1e-12)
}

/// The problems with each `Cited` source in `a`, a scenario's assumptions at `base` (such as `scenarios[1]`), in a
/// household under the pack `household_pack`: each must be that pack's default for the assumption, for the figures
/// year it names, with the same source id and the same value.
///
/// # Errors
/// `pack_refused` when a source cites the household's pack and the build refused that pack (#428).
pub(crate) fn check_cited(household_pack: &str, a: &Assumptions, base: &str) -> Result<Vec<Issue>, OpError> {
    let mut out = Vec::new();
    for assumption in Assumption::all() {
        let AssumptionSource::Cited { pack: cited_pack, source, figures_year } = a.source(assumption) else {
            continue;
        };
        let found = if cited_pack == household_pack {
            match packs::find(household_pack) {
                Ok(found) => Some(found),
                Err(OpError::UnknownPack(_)) => None,
                Err(other) => return Err(other),
            }
        } else {
            None
        };
        let matches = found.is_some_and(|p| {
            p.figures().default_assumptions(*figures_year).get(assumption).is_some_and(|d| {
                d.source.id == source && d.source.figures_year == *figures_year && same(number(a, assumption), d.value)
            })
        });
        if !matches {
            out.push(Issue {
                code: "assumption_source_mismatch".to_owned(),
                path: format!("{base}.assumptions.sources.{}", assumption.path()),
                message: format!(
                    "A cited source must be the household's pack's own default: {source} of the pack \
                     {cited_pack:?} for {figures_year} is not the default of the pack {household_pack:?} for this \
                     assumption with this value."
                ),
                citation: None,
            });
        }
    }
    Ok(out)
}

/// The pack `household_pack`'s cited survivor expense factor for the defaults' figures year, with its `Cited` source:
/// what a couple's plan starts with when the caller gives none (#431). `None` when the pack has none, or the build does
/// not have the pack.
pub(crate) fn cited_survivor(household_pack: &str) -> Option<(f64, AssumptionSource)> {
    let found = pack(household_pack)?;
    let d = found.figures().default_assumptions(defaults_year(found)?).survivor_expense_factor?;
    let source = AssumptionSource::Cited {
        pack: found.id().to_owned(),
        source: d.source.id.to_owned(),
        figures_year: d.source.figures_year,
    };
    Some((d.value, source))
}

/// After `set_assumptions` has stamped `a` from `before`: each value that is the default (within 1e-12) of the
/// household's pack, for the defaults' figures year, takes back the pack's `Cited` source when it changed to it, or when
/// it was the default already, recorded as the user's own (`Entered`), and the call's `sent` sources ask for a `Cited`
/// one for it: so typing the published figure over an equal value of one's own cites it (#431). Any other unchanged
/// value keeps its source, the user's own figure at the default included.
pub(crate) fn recite(household_pack: &str, before: &Assumptions, sent: &Assumptions, a: &mut Assumptions) {
    let Some(found) = pack(household_pack) else { return };
    let Some(year) = defaults_year(found) else { return };
    let defaults = found.figures().default_assumptions(year);
    let mut sources = a.sources.clone();
    for assumption in Assumption::all() {
        let Some(d) = defaults.get(assumption) else { continue };
        let now = number(a, assumption);
        let changed = now != number(before, assumption);
        let own = matches!(before.source(assumption), AssumptionSource::Entered)
            && matches!(sent.source(assumption), AssumptionSource::Cited { .. });
        if (changed || own) && same(now, d.value) {
            let slot = match assumption {
                Assumption::Inflation => &mut sources.inflation,
                Assumption::Return(t) => sources.returns.get_mut(t),
                Assumption::Volatility(t) => sources.volatility.get_mut(t),
                Assumption::Correlation => &mut sources.correlation,
                Assumption::SurvivorExpenseFactor => &mut sources.survivor_expense_factor,
            };
            *slot = AssumptionSource::Cited {
                pack: found.id().to_owned(),
                source: d.source.id.to_owned(),
                figures_year: d.source.figures_year,
            };
        }
    }
    a.sources = sources;
}
