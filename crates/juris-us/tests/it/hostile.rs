//! The hostile-input sweep over the pack's `PackData` and figures parsing (docs/07 R9, §14.5):
//! truncated and damaged copies of valid input come back as a value or issues, never a panic.

use craft_testkit::hostile::{HammerConfig, hammer};
use retirecraft_core::{FieldSet, Jurisdiction, PackData};
use retirecraft_juris_us::{UsPack, YearFigures, schema};

const SEEDS: &[&str] = &[
    r#"{ "filing_status": "married_filing_jointly" }"#,
    r#"{ "prior_year_end_balance": 250000.5, "contribution_basis": 1e308 }"#,
    r#"{ "coverage": "family", "hdhp_coverage": true, "higher_limit": false }"#,
    r#"{ "benefit_at_full_retirement_age": 24000, "in_payment": false }"#,
    r#"{ "claim_month": { "year": 2030, "month": 13 } }"#,
    r#"{ "extra": [1, {"a": null}], "contribution_basis": "x", "coverage": 3 }"#,
];

fn every_field_set(pack: &UsPack) -> Vec<FieldSet> {
    let mut sets: Vec<FieldSet> =
        pack.kinds().iter().flat_map(|k| [k.fields.clone(), k.policy_fields.clone()]).collect();
    sets.extend(pack.entitlement_kinds().iter().flat_map(|e| [e.fields.clone(), e.policy_fields.clone()]));
    sets.extend([pack.person_fields().clone(), pack.scenario_fields().clone()]);
    sets
}

#[test]
fn damaged_pack_data_is_read_or_refused_never_a_panic() {
    let sets = std::sync::Arc::new(every_field_set(&UsPack::new()));
    for seed in SEEDS {
        let sets = sets.clone();
        hammer(&HammerConfig::new("retirecraft-juris-us pack data", 300), seed.as_bytes(), move |bytes| {
            let data = PackData(serde_json::from_slice(bytes).unwrap_or(serde_json::Value::Null));
            for set in sets.iter() {
                if let Err(issues) = schema::read(set, &data, "pack") {
                    assert!(!issues.is_empty(), "a refusal that names no problem");
                }
            }
            let _ = YearFigures::parse(&data, "figures");
        });
    }
}

#[test]
fn damaged_figures_files_are_read_or_refused_never_a_panic() {
    let seeds = [
        r#"{ "years": { "2026": { "revisions": { "standard_deduction_single": 4, "brackets_joint": 1 },
            "standard_deduction_single": 16100,
            "brackets_joint": [ { "over": 0, "rate": 0.1 }, { "over": 24800, "rate": 0.12 } ] } } }"#,
        r#"{ "years": { "2026": { "standard_deduction_joint": -1, "bogus": true }, "2027": { "revisions": { "x": 4 } } } }"#,
    ];
    let pack = std::sync::Arc::new(UsPack::new());
    for seed in seeds {
        let pack = pack.clone();
        hammer(&HammerConfig::new("retirecraft-juris-us figures file", 300), seed.as_bytes(), move |bytes| {
            let text = String::from_utf8_lossy(bytes);
            match pack.figures().parse_overrides(&text) {
                Err(issues) => assert!(!issues.is_empty(), "a refusal that names no problem"),
                Ok(overrides) => {
                    if let Err(issues) = retirecraft_core::figures_timeline(pack.figures(), &overrides) {
                        assert!(!issues.is_empty(), "a refusal that names no problem");
                    }
                }
            }
        });
    }
}
