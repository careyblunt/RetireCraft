//! What a pack offers a scenario's drawdown and conversions, asked of the pack itself with no household (docs/07
//! §9.2, #106): the targets a phase or conversion may fill, and the conversion pairs. They are the lists a prepared
//! run's rules give, so a form can offer them before anything is projected. They change nothing.

use retirecraft_core::Jurisdiction;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::packs::pack;
use crate::project::RunControl;
use crate::session::Session;

/// `list_targets`.
pub const LIST_TARGETS: &str = "list_targets";
/// `list_conversion_pairs`.
pub const LIST_CONVERSION_PAIRS: &str = "list_conversion_pairs";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfPack {
    pack: String,
    #[serde(default)]
    tax_year: Option<i32>,
}

/// The pack and the tax year asked about: the one given, else the pack's latest year of built-in figures.
fn pack_and_year(args: Value) -> Result<(&'static dyn Jurisdiction, i32), OpError> {
    let a: OfPack = parse(args)?;
    let found = pack(&a.pack).ok_or(OpError::UnknownPack(a.pack))?;
    let year = match a.tax_year {
        Some(year) => year,
        None => found.figures().built_in_years().iter().max().copied().ok_or_else(|| {
            OpError::BadArgs("the pack has no built-in figures to take a tax year from: pass `tax_year`".to_owned())
        })?,
    };
    Ok((found, year))
}

/// `list_targets`: the bands and allowances a drawdown phase or conversion may fill (§7.4).
pub fn list_targets(_: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let (pack, year) = pack_and_year(args)?;
    Ok(json!({ "pack": pack.id(), "tax_year": year, "targets": pack.targets(year) }))
}

/// `list_conversion_pairs`: the kinds money may be converted from and to (§7.8).
pub fn list_conversion_pairs(_: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let (pack, year) = pack_and_year(args)?;
    Ok(json!({ "pack": pack.id(), "tax_year": year, "conversion_pairs": pack.conversion_pairs(year) }))
}

/// The schema of `list_targets` and `list_conversion_pairs`.
pub fn of_pack_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["pack"],
        "properties": {
            "pack": {"type": "string", "description": "The pack's id, such as a household's `jurisdiction.pack`."},
            "tax_year": {"type": "integer", "description": "The year the tax year starts in; the pack's latest year of built-in figures when left out."}
        }
    })
}
