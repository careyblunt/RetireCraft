//! Dependants (docs/07 §5.8). Issue #29 owns this file.

use serde::{Deserialize, Serialize};

use crate::issue::Warning;
use crate::model::ids::DependantId;
use crate::pack_data::PackData;
use crate::time::{Date, YearMonth};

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

/// The age below which a dependant raises `dependants_not_in_tax` (§5.8): the age up to which a
/// child can count for a child-related tax rule, in either pack.
pub const DEPENDANT_TAX_AGE: u8 = 19;

impl Dependant {
    /// The month they reach `age` whole years: the month of that birthday. `None` for a date that
    /// is not on the calendar. A date of birth in the future gives a month in the future.
    pub fn month_at_age(&self, age: u8) -> Option<YearMonth> {
        self.birth.month_reaching_age(age)
    }

    /// Whether they are under [`DEPENDANT_TAX_AGE`] at `plan_start`, counted in whole months: one
    /// whose 19th birthday falls in the plan's first month counts as 19. A planned child, born
    /// after the start, is under 19. A date that is not on the calendar is not counted; validation
    /// reports it.
    pub fn under_tax_age_at(&self, plan_start: YearMonth) -> bool {
        self.month_at_age(DEPENDANT_TAX_AGE).is_some_and(|nineteenth| nineteenth > plan_start)
    }
}

/// The `dependants_not_in_tax` warning for each dependant under 19 at the plan's start (§5.8). At
/// 1.0 a dependant gives timing and labels only, so the child-related credits and benefits of
/// neither pack are modelled; the warning says so. The dependant is named in `data`, as a
/// dependant is not a person.
pub fn dependant_warnings(dependants: &[Dependant], plan_start: YearMonth) -> Vec<Warning> {
    dependants
        .iter()
        .filter(|d| d.under_tax_age_at(plan_start))
        .map(|d| Warning {
            code: "dependants_not_in_tax",
            period: None,
            person: None,
            account: None,
            data: serde_json::json!({ "dependant": d.id, "name": d.name }),
        })
        .collect()
}
