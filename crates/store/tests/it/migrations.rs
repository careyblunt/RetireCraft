//! Migrations (docs/07 §8.2, §14.2): one fixture file per old schema version opens and migrates, and the harness is
//! proved on a made-up step past the current version.

use std::path::{Path, PathBuf};

use retirecraft_core::model::assumptions::{AssumptionSource, AssumptionSources};
use retirecraft_store::format::{CURRENT_SCHEMA_VERSION, MIGRATIONS, Migration, decode, decode_with, encode};
use retirecraft_store::{Store, StoreError};
use serde_yaml_ng::Value;

use crate::support::household;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("migrations")
}

/// Every version before the current one has `tests/migrations/v<N>.yaml`, which reads as a household of the current
/// version, says which version it was, and is stable once saved.
#[test]
fn every_old_schema_version_has_a_file_that_opens_and_migrates() {
    for version in 1..=CURRENT_SCHEMA_VERSION.saturating_sub(1) {
        let file = fixture_dir().join(format!("v{version}.yaml"));
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let decoded = decode(&text, &file).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(decoded.migrated_from, Some(version), "{}", file.display());
        assert_eq!(decoded.household.schema_version, CURRENT_SCHEMA_VERSION);

        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let store = Store::new(dir.path());
        let saved = store.save(&decoded.household, None).unwrap_or_else(|e| panic!("{e}"));
        let loaded = store.load(&decoded.household.id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(loaded.household, decoded.household);
        assert_eq!(loaded.migrated_from, None, "a saved file is already current");
        assert_eq!(loaded.hash, saved.hash);
    }
}

/// Version 1 (#401) recorded no source for an assumption, and every value was given: each reads as the user's own.
#[test]
fn a_version_1_file_reads_every_assumption_as_entered() {
    let file = fixture_dir().join("v1.yaml");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    assert!(!text.contains("\n    sources:"), "the version 1 file gives no assumption a source");
    let decoded = decode(&text, &file).unwrap_or_else(|e| panic!("{e}"));
    assert!(!decoded.household.scenarios.is_empty());
    for scenario in &decoded.household.scenarios {
        assert_eq!(scenario.assumptions.sources, AssumptionSources::entered(), "{}", scenario.id);
    }
}

/// Version 2 (#431) recorded no source for the survivor expense factor, which it always gave: it reads as the user's
/// own, and the other sources stay as the file gives them.
#[test]
fn a_version_2_file_reads_its_survivor_factor_as_entered() {
    let file = fixture_dir().join("v2.yaml");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    assert!(
        text.contains(
            "
    sources:"
        ),
        "the version 2 file gives the other assumptions a source"
    );
    assert!(!text.contains("      survivor_expense_factor:"), "but not the survivor factor");
    let decoded = decode(&text, &file).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(decoded.migrated_from, Some(2));
    assert!(!decoded.household.scenarios.is_empty());
    for scenario in &decoded.household.scenarios {
        let a = &scenario.assumptions;
        assert_eq!(a.survivor_expense_factor, Some(0.7), "the file's factor: {}", scenario.id);
        assert_eq!(a.sources.survivor_expense_factor, AssumptionSource::Entered, "{}", scenario.id);
        // A source the file gives is kept as it is.
        assert_eq!(a.inflation, None);
        assert_eq!(
            a.sources,
            AssumptionSources { inflation: AssumptionSource::NotEntered, ..AssumptionSources::entered() },
            "{}",
            scenario.id
        );
    }
}

/// The real chain, then a made-up step from the current version to the next.
fn chain_past_current(step: Migration) -> Vec<Migration> {
    MIGRATIONS.iter().copied().chain(std::iter::once(step)).collect()
}

/// A made-up old version that called `name` `title`.
fn rename_title(value: &mut Value) -> Result<(), String> {
    let map = value.as_mapping_mut().ok_or("not a mapping")?;
    let title = map.remove("title").ok_or("no title")?;
    map.insert(Value::from("name"), title);
    Ok(())
}

/// The sample household's text as the current version of a made-up history one version longer: its `name` is still
/// called `title`.
fn old_file_text() -> String {
    let text = encode(&household()).unwrap_or_default();
    let old = text.replacen("\nname:", "\ntitle:", 1);
    assert_ne!(old, text, "the made-up old file was not made");
    old
}

#[test]
fn a_file_of_an_old_version_is_migrated_in_memory() {
    let next = CURRENT_SCHEMA_VERSION + 1;
    let decoded = decode_with(&old_file_text(), Path::new("old.yaml"), next, &chain_past_current(rename_title));
    let Ok(decoded) = decoded else { panic!("{decoded:?}") };
    assert_eq!(decoded.migrated_from, Some(CURRENT_SCHEMA_VERSION));
    assert_eq!(decoded.household.name, household().name);
    assert_eq!(decoded.household.schema_version, next);
}

fn fails(_: &mut Value) -> Result<(), String> {
    Err("cannot".to_owned())
}

#[test]
fn a_missing_step_or_a_failing_step_is_an_error_naming_the_file() {
    let next = CURRENT_SCHEMA_VERSION + 1;
    let none = decode_with(&old_file_text(), Path::new("old.yaml"), next, MIGRATIONS);
    assert!(matches!(none, Err(StoreError::Migration { ref path, .. }) if path.ends_with("old.yaml")), "{none:?}");
    let failing = decode_with(&old_file_text(), Path::new("old.yaml"), next, &chain_past_current(fails));
    assert!(matches!(failing, Err(StoreError::Migration { .. })), "{failing:?}");
}

#[test]
fn a_file_newer_than_the_reader_is_refused() {
    let text = encode(&household()).unwrap_or_default();
    let current = format!("schema_version: {CURRENT_SCHEMA_VERSION}");
    let next = CURRENT_SCHEMA_VERSION + 1;
    let newer = text.replace(&current, &format!("schema_version: {next}"));
    assert_ne!(newer, text);
    let refused = decode(&newer, Path::new("new.yaml"));
    assert!(
        matches!(refused, Err(StoreError::NewerSchema { found, supported, .. }) if found == next && supported == CURRENT_SCHEMA_VERSION),
        "{refused:?}"
    );
}

#[test]
fn a_version_too_big_for_a_number_is_a_newer_file() {
    let text = encode(&household()).unwrap_or_default();
    let big = text.replace(&format!("schema_version: {CURRENT_SCHEMA_VERSION}"), "schema_version: 99999999999");
    assert_ne!(big, text);
    let refused = decode(&big, Path::new("new.yaml"));
    assert!(matches!(refused, Err(StoreError::NewerSchema { .. })), "{refused:?}");
}

#[test]
fn an_old_file_with_an_alias_is_refused_before_migration_expands_it() {
    let text = old_file_text().replace("people:", "extra: &e [1, 2]\ncopy: *e\npeople:");
    let refused =
        decode_with(&text, Path::new("old.yaml"), CURRENT_SCHEMA_VERSION + 1, &chain_past_current(rename_title));
    assert!(
        matches!(refused, Err(StoreError::Parse { ref message, .. }) if message.contains("anchors")),
        "{refused:?}"
    );
}
