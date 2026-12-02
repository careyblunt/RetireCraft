//! Dependants (docs/07 §5.8). Issue #29 owns this file.

use serde::{Deserialize, Serialize};

use crate::model::ids::DependantId;
use crate::pack_data::PackData;
use crate::time::Date;

/// How a dependant is related to the household (§5.8). Labels only.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Relationship {
    /// A child.
    Child,
    /// A parent.
    Parent,
    /// Anyone else.
    Other,
}

/// Someone the household supports who is not one of its planners (§5.8). At 1.0 a dependant gives
/// timing and labels only: no accounts, income, tax or life expectancy.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Dependant {
    /// Their id.
    pub id: DependantId,
    /// Their name.
    pub name: String,
    /// Date of birth; may be in the future for a planned child.
    pub birth: Date,
    /// How they are related.
    pub relationship: Relationship,
    /// Empty at 1.0; a pack rejects any data here (R2).
    pub pack: PackData,
}
