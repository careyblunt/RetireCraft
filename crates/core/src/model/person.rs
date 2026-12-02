// Type shape ported from `crates/engine/src/model/person.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the full date of birth; retirement and life expectancy move to `PersonPolicy`; the
// penalty-free month goes to the pack that needs it.
//
//! A planner in the household (docs/07 §5.2). Issue #26 owns this file.

use serde::{Deserialize, Serialize};

use crate::model::ids::PersonId;
use crate::pack_data::PackData;
use crate::time::Date;

/// One of the household's one or two planners: a fact (§5.2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// Their id.
    pub id: PersonId,
    /// Their name.
    pub name: String,
    /// The full date of birth (§5.1): some age rules turn on the day, which the pack reads.
    pub birth: Date,
    /// Per-person pack facts, such as allowances used to date (§5.6).
    pub pack: PackData,
}
