//! Property (docs/07 §5.7). Illiquid: it changes the plan's cash only through a sale or a
//! purchase. Issue #30 owns this file and adds its growth and the sale arithmetic.

use serde::{Deserialize, Serialize};

use crate::model::ids::{PersonId, PropertyId};
use crate::model::stream::GrowthRule;
use crate::pack_data::PackData;
use crate::time::YearMonth;

/// Whether a property is the household's main home (§5.7). The pack decides what that means for
/// tax on a sale.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum PropertyUse {
    /// The main home.
    MainHome,
    /// Any other property.
    Other,
}

/// A property's value on a date (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ValueObservation {
    /// The month.
    pub as_of: YearMonth,
    /// The value.
    pub value: f64,
}

/// A home or other property: a fact (§5.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Property {
    /// Its id.
    pub id: PropertyId,
    /// Its name.
    pub name: String,
    /// Main home or other.
    pub usage: PropertyUse,
    /// Owners' shares, summing to 1.
    pub owners: Vec<(PersonId, f64)>,
    /// Values over time.
    pub observations: Vec<ValueObservation>,
    /// Needed only to tax the sale of a property that isn't the main home.
    pub cost_basis: Option<f64>,
    /// How its value grows: inflation (the default), fixed or none.
    pub growth: GrowthRule,
    /// Empty at 1.0.
    pub pack: PackData,
}
