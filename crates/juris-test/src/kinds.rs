//! The pack's account kinds, one for each role, its one entitlement kind and the schemas of its
//! data (docs/07 §6.5).

use retirecraft_core::model::account::Role;
use retirecraft_core::{ConversionSpec, EntitlementSpec, FieldSet, FieldSpec, FieldType, KindSpec};

use crate::data::{FIXED_AMOUNT_KIND, GAIN_EXEMPT_SHARE};

/// The pre-tax pension kind.
pub const PRETAX: &str = "flat.pretax";
/// The tax-free wrapper kind.
pub const TAX_FREE: &str = "flat.tax_free";
/// The taxable investment kind.
pub const TAXABLE: &str = "flat.taxable";
/// The cash kind.
pub const CASH: &str = "flat.cash";
/// The health wrapper kind.
pub const HEALTH: &str = "flat.health";
/// The kind for anything else.
pub const OTHER: &str = "flat.other";

/// One kind for each role.
pub fn kind_specs() -> Vec<KindSpec> {
    let kind = |id: &str, role, label_key| KindSpec {
        id: id.to_owned(),
        role,
        label_key,
        fields: FieldSet::default(),
        policy_fields: FieldSet::default(),
    };
    vec![
        kind(PRETAX, Role::PreTaxPension, "Pre-tax pension"),
        kind(TAX_FREE, Role::TaxFreeWrapper, "Tax-free wrapper"),
        kind(TAXABLE, Role::Taxable, "Taxable investments"),
        kind(CASH, Role::Cash, "Cash"),
        kind(HEALTH, Role::HealthWrapper, "Health wrapper"),
        kind(OTHER, Role::Other, "Other"),
    ]
}

/// The fixed-amount entitlement.
pub fn entitlement_specs() -> Vec<EntitlementSpec> {
    vec![EntitlementSpec {
        id: FIXED_AMOUNT_KIND.to_owned(),
        label_key: "Fixed yearly amount",
        fields: FieldSet {
            fields: vec![FieldSpec {
                name: "annual_amount",
                label_key: "Yearly amount",
                ty: FieldType::Money { min: Some(0.0), max: None },
                required: true,
                shown_when: None,
                help_key: None,
                unit_key: None,
                advanced: false,
            }],
        },
        policy_fields: FieldSet {
            fields: vec![FieldSpec {
                name: "claim_age",
                label_key: "Age it starts",
                ty: FieldType::Integer { min: Some(0), max: Some(120) },
                required: false,
                shown_when: None,
                help_key: Some("Leave empty to start paying from the plan's start."),
                unit_key: Some("years"),
                advanced: false,
            }],
        },
    }]
}

/// The scenario's decisions.
pub fn scenario_fields() -> FieldSet {
    FieldSet {
        fields: vec![FieldSpec {
            name: "rate",
            label_key: "Flat tax rate",
            ty: FieldType::Rate { min: Some(0.0), max: Some(1.0) },
            required: false,
            shown_when: None,
            help_key: Some("The share of each person's taxable income above the zero-rate band paid in tax."),
            unit_key: None,
            advanced: false,
        }],
    }
}

/// A property's facts (#104): one optional field, so the seam has a property schema to test.
pub fn property_schema() -> Vec<FieldSpec> {
    vec![FieldSpec {
        name: GAIN_EXEMPT_SHARE,
        label_key: "Share of a gain not taxed",
        ty: FieldType::Rate { min: Some(0.0), max: Some(1.0) },
        required: false,
        shown_when: None,
        help_key: Some("The share of the gain on selling this property that the flat pack does not tax."),
        unit_key: None,
        advanced: false,
    }]
}

/// The one conversion pair.
pub fn conversion_specs() -> Vec<ConversionSpec> {
    vec![ConversionSpec {
        from: PRETAX.to_owned(),
        to: TAX_FREE.to_owned(),
        label_key: "Convert to a tax-free wrapper",
    }]
}
