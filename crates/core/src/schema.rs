//! The schemas a pack declares for its data, from which the interface builds its forms with no
//! country-specific code (docs/07 §5.6, §11.3). Seam-owned; the field list below is defined in
//! the seam PR (#23) from §5.6's description.

use serde::Serialize;

use crate::model::account::Role;
use crate::model::ids::{EntitlementKindId, KindId};
use crate::pack_data::PackData;

/// A value a condition compares a field with (§5.6).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum FieldValue {
    /// A number.
    Number(f64),
    /// A yes or no.
    Bool(bool),
    /// A choice's code.
    Choice(&'static str),
}

/// A comparison in a `shown_when` condition (§5.6): equality and comparison on one field only.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    /// Equal.
    Eq,
    /// Not equal.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

/// When a field is shown, from another field of the same schema (§5.6). Anything richer is a pack
/// validation `Issue`, not form logic.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Condition {
    /// The other field's name.
    pub field: &'static str,
    /// The comparison.
    pub op: CmpOp,
    /// The value compared with.
    pub value: FieldValue,
}

/// One option of a choice field.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ChoiceSpec {
    /// The code stored in `PackData`.
    pub code: &'static str,
    /// The translatable label.
    pub label_key: &'static str,
}

/// A field's type and range (§5.6).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum FieldType {
    /// An amount of money.
    Money {
        /// The lowest value allowed.
        min: Option<f64>,
        /// The highest value allowed.
        max: Option<f64>,
    },
    /// A rate or share, as a fraction.
    Rate {
        /// The lowest value allowed.
        min: Option<f64>,
        /// The highest value allowed.
        max: Option<f64>,
    },
    /// A whole number, such as an age or a count of years.
    Integer {
        /// The lowest value allowed.
        min: Option<i64>,
        /// The highest value allowed.
        max: Option<i64>,
    },
    /// Yes or no.
    Bool,
    /// One of a list.
    Choice(Vec<ChoiceSpec>),
    /// A month.
    YearMonth,
    /// A calendar date.
    Date,
    /// A nested group of fields, stored as a map under this field's name, such as facts known
    /// to date in the tax year (§5.6, §7.7). `shown_when` inside it names fields of the group.
    Group {
        /// The group's fields.
        fields: FieldSet,
        /// Whether the whole group may be left out.
        optional: bool,
    },
    /// Free text.
    Text,
    /// Names one of the household's people, stored as their id (#434). The interface offers the
    /// people by name; [`crate::validation::validate_plan`] refuses an id that names no one in the
    /// household.
    Person,
}

/// One field of a pack schema (§5.6).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FieldSpec {
    /// The key in `PackData`.
    pub name: &'static str,
    /// The translatable label.
    pub label_key: &'static str,
    /// Its type and range.
    pub ty: FieldType,
    /// Whether a value must be given.
    pub required: bool,
    /// When the field is shown, if not always.
    pub shown_when: Option<Condition>,
    /// Translatable help shown with the field (§11.3), English as the key (R14).
    pub help_key: Option<&'static str>,
    /// Translatable unit shown after the value where the type doesn't imply one, such as "years"
    /// or "months" on an `Integer`. Money and Rate fields take their unit from the type.
    pub unit_key: Option<&'static str>,
    /// Whether the field is advanced: a technical fact most users won't know offhand and that
    /// matters only to some households (§11.3, #428). The form that creates a household asks no
    /// advanced field; every other form folds them away under "Advanced". A required field is
    /// never advanced, which [`crate::validation::validate_pack_schemas`] checks.
    pub advanced: bool,
    /// The regions the field applies to, by region code (§5.6, #626). Empty means every region.
    /// A household whose region is not listed is not asked the field, and a value already stored
    /// for it is kept, not deleted. A household with no region is asked every field. Not both
    /// `required` and limited to regions, which [`crate::validation::validate_field_set`] checks;
    /// only a set's own fields are filtered by region, not a group's inner fields.
    pub regions: &'static [&'static str],
}

impl FieldSpec {
    /// Whether the field applies to a household in `regions`, its own region and any it moves to:
    /// the field names no regions, the household has none, or one of them is among those named.
    pub fn applies_in(&self, regions: &[&str]) -> bool {
        self.regions.is_empty() || regions.is_empty() || regions.iter().any(|r| self.regions.contains(r))
    }
}

/// The fields of one place pack data appears (§5.6).
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct FieldSet {
    /// The fields, in form order.
    pub fields: Vec<FieldSpec>,
}

impl FieldSet {
    /// The fields that apply to a household in `regions` ([`FieldSpec::applies_in`]), in form order.
    #[must_use]
    pub fn in_regions(&self, regions: &[&str]) -> FieldSet {
        FieldSet { fields: self.fields.iter().filter(|f| f.applies_in(regions)).cloned().collect() }
    }

    /// `data` without the values of the fields that do not apply in `regions`: what a check or a
    /// run reads, so a field out of region is ignored. The stored data is not changed, so a value
    /// kept for a field the household is out of region for comes back if the region does.
    #[must_use]
    pub fn data_in_regions(&self, data: &PackData, regions: &[&str]) -> PackData {
        let mut out = data.clone();
        if let Some(map) = out.0.as_object_mut() {
            for field in self.fields.iter().filter(|f| !f.applies_in(regions)) {
                map.remove(field.name);
            }
        }
        out
    }
}

/// An account kind a pack offers, with its fields (§5.6, §6.1).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KindSpec {
    /// The pack-namespaced kind.
    pub id: KindId,
    /// Its neutral role (§5.2).
    pub role: Role,
    /// The translatable label.
    pub label_key: &'static str,
    /// Facts on an account of this kind.
    pub fields: FieldSet,
    /// Decisions on a scenario's account policy for this kind.
    pub policy_fields: FieldSet,
}

/// An entitlement kind a pack offers, with its fields (§5.5, §6.1).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EntitlementSpec {
    /// The pack-namespaced kind.
    pub id: EntitlementKindId,
    /// The translatable label.
    pub label_key: &'static str,
    /// Facts on an entitlement of this kind.
    pub fields: FieldSet,
    /// Decisions on a scenario's entitlement policy, such as when to claim.
    pub policy_fields: FieldSet,
}
