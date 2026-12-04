//! The hostile-input sweep over the pack's `PackData` and figures files (docs/07 R9, §14.5):
//! damaged copies of valid input come back as a value or issues, never a panic.

use craft_testkit::hostile::{HammerConfig, hammer};
use retirecraft_core::{Jurisdiction, PackData};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::data::check;

const SEEDS: &[&str] = &[
    r#"{ "relief": "relief_at_source", "crystallised": 1000.5 }"#,
    r#"{ "basis": "qualifying_years", "qualifying_years": 20, "further_years": 5 }"#,
    r#"{ "mpaa_triggered": { "year": 2025, "month": 7 }, "lump_sum_allowance_used": 1e308, "lifetime_allowance_used_before_2024": 0.4 }"#,
    r#"{ "claim": { "year": 2031, "month": 13 }, "uprating": "fixed", "uprating_rate": -1 }"#,
    r#"{ "extra": [1, {"a": null}], "tax_free": "yes" }"#,
];

fn read(bytes: &[u8]) -> PackData {
    PackData(serde_json::from_slice(bytes).unwrap_or(serde_json::Value::Null))
}

#[test]
fn damaged_pack_data_is_read_or_refused_never_a_panic() {
    let pack = std::sync::Arc::new(UkPack::new());
    for seed in SEEDS {
        let pack = pack.clone();
        hammer(&HammerConfig::new("retirecraft-juris-uk pack data", 300), seed.as_bytes(), move |bytes| {
            let data = read(bytes);
            let _ = check(&data, pack.person_fields(), "person");
            let _ = check(&data, pack.scenario_fields(), "pack");
            for kind in pack.kinds() {
                let _ = check(&data, &kind.fields, "account");
                let _ = check(&data, &kind.policy_fields, "policy");
            }
            for kind in pack.entitlement_kinds() {
                let _ = check(&data, &kind.fields, "entitlement");
                let _ = check(&data, &kind.policy_fields, "policy");
            }
        });
    }
}

#[test]
fn damaged_figures_files_are_read_or_refused_never_a_panic() {
    let seeds = [
        r#"{ "years": { "2026": { "revisions": { "personal_allowance": 1, "basic_rate": 0 },
            "personal_allowance": 13000, "basic_rate": 0.2 } } }"#,
        r#"{ "years": { "2026": { "revisions": { "bogus": 0.5 }, "normal_minimum_pension_age": 57.5, "bogus": true } } }"#,
    ];
    let pack = std::sync::Arc::new(UkPack::new());
    for seed in seeds {
        let pack = pack.clone();
        hammer(&HammerConfig::new("retirecraft-juris-uk figures file", 300), seed.as_bytes(), move |bytes| {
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
