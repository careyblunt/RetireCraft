//! The sweep over household YAML (docs/07 §14.5, R9): truncations and damaged copies of a valid file come back as a
//! household or an error, never a panic or a hang. A crash fix adds its input here (AGENTS.md rule 29).

use std::path::Path;

use craft_testkit::hostile::{HammerConfig, hammer};
use retirecraft_store::decode_history;
use retirecraft_store::format::{decode, decode_figures, encode};

use crate::support::household;

fn parse(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let _ = decode(&text, Path::new("hostile.yaml"));
}

#[test]
fn damaged_household_files_never_panic() {
    let seed = encode(&household()).unwrap_or_default();
    assert!(!seed.is_empty(), "the seed household did not encode");
    hammer(&HammerConfig::new("retirecraft-store household yaml", 400), seed.as_bytes(), parse);
}

#[test]
fn a_small_household_survives_the_same_sweep() {
    let mut small = household();
    small.accounts.clear();
    small.scenarios.clear();
    small.events.clear();
    let seed = encode(&small).unwrap_or_default();
    hammer(&HammerConfig::new("retirecraft-store small household", 600), seed.as_bytes(), parse);
}

/// A version 1 file goes through the migration to version 2 (#401) before it is read, so its damaged copies sweep that
/// step too, as do the shapes it leaves for the typed reading to refuse.
#[test]
fn damaged_version_1_files_never_panic_in_their_migration() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("migrations").join("v1.yaml");
    let seed = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(seed.contains("schema_version: 1"), "the version 1 file did not read");
    hammer(&HammerConfig::new("retirecraft-store version 1 household", 400), seed.as_bytes(), parse);
    for odd in [
        "schema_version: 1
",
        "schema_version: 1
scenarios: 5
",
        "schema_version: 1
scenarios: [5, {assumptions: 3}, {assumptions: {sources: x}}, {assumptions: null}]
",
        "schema_version: 1
scenarios: {a: {assumptions: {}}}
",
    ] {
        assert!(decode(odd, Path::new("odd.yaml")).is_err(), "{odd:?} read as a household");
    }
}

#[test]
fn deep_nesting_and_alias_bombs_are_refused_not_followed() {
    let deep = format!("schema_version: 1\nid: x\nname: {}", "[".repeat(5000));
    parse(deep.as_bytes());
    let nested = format!("schema_version: 1\npeople: {}", "{a: ".repeat(2000));
    parse(nested.as_bytes());

    let mut bomb = String::from("schema_version: 1\nl0: &l0 [x, x, x, x, x, x, x, x, x]\n");
    for i in 1..12 {
        let refs = vec![format!("*l{}", i - 1); 9].join(", ");
        bomb.push_str(&format!("l{i}: &l{i} [{refs}]\n"));
    }
    assert!(decode(&bomb, Path::new("bomb.yaml")).is_err(), "an alias bomb read as a household");

    // The same, where it would be expanded: inside a free-form `pack` value.
    let small = encode(&household()).unwrap_or_default();
    let in_pack = format!("{{a: &a [{}], b: [{}]}}", vec!["x"; 5000].join(", "), vec!["*a"; 10000].join(", "));
    let planted = small.replacen("pack: {}", &format!("pack: {in_pack}"), 1);
    assert_ne!(planted, small, "the bomb was not planted");
    assert!(decode(&planted, Path::new("bomb.yaml")).is_err(), "an alias bomb in a pack value was read");
    parse(planted.as_bytes());
}

#[test]
fn damaged_figures_files_never_panic() {
    let seed =
        "schema_version: 1\nyears:\n  2026:\n    revision: 1\n    zero_rate_band: 5000.5\n  2027: {revision: 2}\n";
    hammer(&HammerConfig::new("retirecraft-store figures yaml", 400), seed.as_bytes(), |bytes| {
        let text = String::from_utf8_lossy(bytes);
        if let Ok(json) = decode_figures(&text, Path::new("flat-2026.yaml")) {
            assert!(serde_json::from_str::<serde_json::Value>(&json).is_ok(), "the pack is handed JSON");
        }
    });
}

#[test]
fn deep_nesting_and_alias_bombs_in_figures_files_are_refused_not_followed() {
    let file = Path::new("flat-2026.yaml");
    let deep = format!("schema_version: 1\nyears: {}", "[".repeat(5000));
    assert!(decode_figures(&deep, file).is_err());
    let nested = format!("schema_version: 1\nyears: {}", "{a: ".repeat(2000));
    assert!(decode_figures(&nested, file).is_err());

    let mut bomb = String::from("schema_version: 1\nl0: &l0 [x, x, x, x, x, x, x, x, x]\n");
    for i in 1..12 {
        let refs = vec![format!("*l{}", i - 1); 9].join(", ");
        bomb.push_str(&format!("l{i}: &l{i} [{refs}]\n"));
    }
    assert!(decode_figures(&bomb, file).is_err(), "an alias bomb read as a figures file");
}

#[test]
fn migrating_a_version_1_figures_file_never_grows_it_far_beyond_its_size() {
    // A long `revision` copied to each of many keys would grow a file at the size cap past any memory (#118).
    let keys: String = (0..2000).map(|i| format!("    k{i}: 1\n")).collect();
    for revision in [format!("\"{}\"", "x".repeat(20_000)), "1".to_owned()] {
        let text = format!("schema_version: 1\nyears:\n  2026:\n    revision: {revision}\n{keys}");
        let decoded = decode_figures(&text, Path::new("flat-2026.yaml")).unwrap_or_default();
        assert!(!decoded.is_empty(), "the file is read for the pack to judge");
        assert!(decoded.len() < 4 * text.len(), "{} bytes from {}", decoded.len(), text.len());
    }
}

#[test]
fn damaged_history_files_never_panic() {
    let seed = "year,stocks,bonds,inflation
1990,0.12,0.08,0.04
1991,-0.05,0.1,0.03
1992,0.2,0.01,0.02
";
    hammer(&HammerConfig::new("retirecraft-store history csv", 400), seed.as_bytes(), |bytes| {
        let text = String::from_utf8_lossy(bytes);
        let _ = decode_history(&text, Path::new("history.csv"));
    });
    // A very long row and a very long file are refused or read, never followed past the caps.
    let long = format!(
        "year,stocks,bonds,inflation
{}",
        "1990,0.1,0.1,0.1
"
        .repeat(5000)
    );
    assert!(decode_history(&long, Path::new("history.csv")).is_err(), "more years than the cap were read");
    let wide = format!(
        "year,stocks,bonds,inflation
1990,{}
",
        "9,".repeat(100_000)
    );
    assert!(decode_history(&wide, Path::new("history.csv")).is_err());
}
