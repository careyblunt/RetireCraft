//! What a pack offers a scenario's drawdown and conversions (docs/07 §9.2, #106): the targets a phase or conversion
//! may fill, and the conversion pairs. Asked of the pack alone, with no household, they are the pack's defaults, so a
//! form can offer them before anything is projected; a plan may change them (a US couple filing jointly fills each
//! target as a household). Asked with a household and a scenario, they are what that scenario's prepared rules give.
//! They change nothing.
//!
//! `list_warning_texts` gives the English text of every warning the core and a pack can raise (#110), from which the
//! interface writes each warning in the language in use; ops renders the same English in each warning's `message`.

use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{ConversionSpec, Jurisdiction, TargetSpec};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs::pack;
use crate::project::RunControl;
use crate::queries::{Figs, Need, prepare_in};
use crate::session::Session;
use crate::warning::{WarningTextOut, WarningTextsOut, texts};

/// `list_targets`.
pub const LIST_TARGETS: &str = "list_targets";
/// `list_conversion_pairs`.
pub const LIST_CONVERSION_PAIRS: &str = "list_conversion_pairs";
/// `list_warning_texts`.
pub const LIST_WARNING_TEXTS: &str = "list_warning_texts";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    tax_year: Option<i32>,
    #[serde(default)]
    household: Option<String>,
    #[serde(default)]
    scenario: Option<String>,
}

/// What the lists are read from.
enum Listed {
    /// The pack alone, for a tax year: its defaults.
    Pack(&'static dyn Jurisdiction, i32),
    /// A scenario's prepared rules: its own lists, from the whole plan, so with no tax year.
    Plan(&'static dyn Jurisdiction, Vec<TargetSpec>, Vec<ConversionSpec>),
}

fn listed(session: &Session, args: Value) -> Result<Listed, OpError> {
    let a: Args = parse(args)?;
    match (&a.household, &a.scenario) {
        (None, None) => {
            let id = a.pack.ok_or_else(|| OpError::BadArgs("pass `pack`, or `household` and `scenario`".to_owned()))?;
            let found = pack(&id).ok_or(OpError::UnknownPack(id))?;
            let year = match a.tax_year {
                Some(year) => year,
                None => found.figures().built_in_years().iter().max().copied().ok_or_else(|| {
                    OpError::BadArgs(
                        "the pack has no built-in figures to take a tax year from: pass `tax_year`".to_owned(),
                    )
                })?,
            };
            Ok(Listed::Pack(found, year))
        }
        (Some(household), Some(scenario)) => {
            let h = session.household(household)?;
            if let Some(id) = a.pack.as_ref().filter(|id| **id != h.jurisdiction.pack) {
                return Err(OpError::BadArgs(format!(
                    "the household plans under the pack {:?}, not {id:?}",
                    h.jurisdiction.pack
                )));
            }
            let figs = Figs::load(session, &h.jurisdiction.pack)?;
            let prepared = prepare_in(&h, scenario, &figs, Need::Dates)?;
            let plan = prepared.run.plan();
            // The lists hold ids and labels, which no price changes, so inflation not entered is no refusal (§11.8).
            let prices = PriceLevel::Constant(plan.assumptions.inflation.unwrap_or(0.0));
            let rules = figs.jurisdiction.prepare(plan, &figs.figures, &prices).map_err(OpError::Invalid)?;
            Ok(Listed::Plan(figs.jurisdiction, rules.targets().to_vec(), rules.conversions().to_vec()))
        }
        _ => Err(OpError::BadArgs("`household` and `scenario` are given together".to_owned())),
    }
}

/// `list_targets`: the bands and allowances a drawdown phase or conversion may fill (§7.4).
pub fn list_targets(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Ok(match listed(session, args)? {
        Listed::Pack(pack, year) => json!({ "pack": pack.id(), "tax_year": year, "targets": pack.targets(year) }),
        Listed::Plan(pack, targets, _) => json!({ "pack": pack.id(), "targets": targets }),
    })
}

/// `list_conversion_pairs`: the kinds money may be converted from and to (§7.8).
pub fn list_conversion_pairs(session: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    Ok(match listed(session, args)? {
        Listed::Pack(pack, year) => {
            json!({ "pack": pack.id(), "tax_year": year, "conversion_pairs": pack.conversion_pairs(year) })
        }
        Listed::Plan(pack, _, pairs) => json!({ "pack": pack.id(), "conversion_pairs": pairs }),
    })
}

/// The schema of `list_targets` and `list_conversion_pairs`.
pub fn of_pack_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "pack": {"type": "string", "description": "The pack's id. Without a household, the list is the pack's default, which a plan may change. Needed unless `household` and `scenario` are given."},
            "tax_year": {"type": "integer", "description": "The year the tax year starts in; the pack's latest year of built-in figures when left out. Not used with `household` and `scenario`, whose lists come from the whole plan."},
            "household": {"type": "string", "description": "A household's id, with `scenario`: the list that scenario's plan gives."},
            "scenario": {"type": "string", "description": "The scenario's id, with `household`."}
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfPack {
    pack: String,
}

/// `list_warning_texts`: the English text of each warning the core and the pack can raise, the core's first (§7.6).
pub fn list_warning_texts(_: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let OfPack { pack: id } = parse(args)?;
    let found = pack(&id).ok_or(OpError::UnknownPack(id))?;
    let out = WarningTextsOut { pack: found.id().to_owned(), texts: texts(found).map(WarningTextOut::from).collect() };
    serde_json::to_value(out).map_err(|e| OpError::Internal(format!("the result could not be written as JSON: {e}")))
}

/// The schema of `list_warning_texts`.
pub fn warning_texts_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["pack"],
        "properties": {
            "pack": {"type": "string", "description": "The pack's id."}
        }
    })
}
