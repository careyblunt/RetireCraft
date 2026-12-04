//! The hostile-input sweep over the pack's `PackData` and figures parsing (docs/07 R9, §14.5):
//! truncated and damaged copies of valid input come back as a value or issues, never a panic.

use craft_testkit::hostile::{HammerConfig, hammer};
use retirecraft_core::{Jurisdiction, PackData};
use retirecraft_flat::FlatPack;
use retirecraft_flat::data::{ClaimData, FigureData, FixedAmountData, ScenarioData, expect_empty};

const SEEDS: &[&str] = &[
    r#"{ "rate": 0.25 }"#,
    r#"{ "zero_rate_band": 10000.5 }"#,
    r#"{ "annual_amount": 18000 }"#,
    r#"{ "claim_age": 67 }"#,
    r#"{ "rate": 1e308, "zero_rate_band": -1e308, "claim_age": 18446744073709551615 }"#,
    r#"{ "extra": [1, {"a": null}], "rate": "x" }"#,
];

fn read(bytes: &[u8]) -> PackData {
    PackData(serde_json::from_slice(bytes).unwrap_or(serde_json::Value::Null))
}

#[test]
fn damaged_pack_data_is_read_or_refused_never_a_panic() {
    for seed in SEEDS {
        hammer(&HammerConfig::new("retirecraft-flat pack data", 300), seed.as_bytes(), move |bytes| {
            let data = read(bytes);
            if let Ok(s) = ScenarioData::parse(&data, "pack") {
                assert!((0.0..=1.0).contains(&s.rate), "rate {} escaped its range", s.rate);
            }
            if let Ok(f) = FigureData::parse(&data, "figures") {
                assert!(f.zero_rate_band.is_finite() && f.zero_rate_band >= 0.0);
            }
            if let Ok(a) = FixedAmountData::parse(&data, "entitlement") {
                assert!(a.annual_amount.is_finite() && a.annual_amount >= 0.0);
            }
            let _ = ClaimData::parse(&data, "policy");
            let _ = expect_empty(&data, "person.pack");
        });
    }
}

#[test]
fn damaged_figures_files_are_read_or_refused_never_a_panic() {
    let seeds = [
        r#"{ "years": { "2026": { "revisions": { "zero_rate_band": 1 }, "zero_rate_band": 5000 }, "2027": { "revisions": {} } } }"#,
        r#"{ "years": { "2026": { "zero_rate_band": 5000, "bogus": true } } }"#,
    ];
    let pack = std::sync::Arc::new(FlatPack::new());
    for seed in seeds {
        let pack = pack.clone();
        hammer(&HammerConfig::new("retirecraft-flat figures file", 300), seed.as_bytes(), move |bytes| {
            let text = String::from_utf8_lossy(bytes);
            match pack.figures().parse_overrides(&text) {
                Err(issues) => assert!(!issues.is_empty(), "a refusal that names no problem"),
                // What reads is applied too, and comes back as figures or issues.
                Ok(overrides) => {
                    if let Err(issues) = retirecraft_core::figures_timeline(pack.figures(), &overrides) {
                        assert!(!issues.is_empty(), "a refusal that names no problem");
                    }
                }
            }
        });
    }
}
