//! Migrations (docs/07 §8.2, §14.2): one fixture file per old schema version opens and migrates. No old version exists
//! yet, so the first test finds nothing to open; the others prove the harness on a made-up chain, so the first real
//! migration only has to add its file and its step.

use std::path::{Path, PathBuf};

use retirecraft_store::format::{CURRENT_SCHEMA_VERSION, Migration, decode, decode_with, encode};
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

/// A made-up old version that called `name` `title`.
fn rename_title(value: &mut Value) -> Result<(), String> {
    let map = value.as_mapping_mut().ok_or("not a mapping")?;
    let title = map.remove("title").ok_or("no title")?;
    map.insert(Value::from("name"), title);
    Ok(())
}

/// The sample household's text as version 1 of a two-version history: its `name` is still called `title`.
fn old_file_text() -> String {
    let text = encode(&household()).unwrap_or_default();
    let old = text.replacen("\nname:", "\ntitle:", 1);
    assert_ne!(old, text, "the made-up old file was not made");
    old
}

#[test]
fn a_file_of_an_old_version_is_migrated_in_memory() {
    let chain: &[Migration] = &[rename_title];
    let decoded = decode_with(&old_file_text(), Path::new("old.yaml"), 2, chain);
    let Ok(decoded) = decoded else { panic!("{decoded:?}") };
    assert_eq!(decoded.migrated_from, Some(1));
    assert_eq!(decoded.household.name, household().name);
    assert_eq!(decoded.household.schema_version, 2);
}

fn fails(_: &mut Value) -> Result<(), String> {
    Err("cannot".to_owned())
}

#[test]
fn a_missing_step_or_a_failing_step_is_an_error_naming_the_file() {
    let none = decode_with(&old_file_text(), Path::new("old.yaml"), 2, &[]);
    assert!(matches!(none, Err(StoreError::Migration { ref path, .. }) if path.ends_with("old.yaml")), "{none:?}");
    let failing = decode_with(&old_file_text(), Path::new("old.yaml"), 2, &[fails]);
    assert!(matches!(failing, Err(StoreError::Migration { .. })), "{failing:?}");
}

#[test]
fn a_file_newer_than_the_reader_is_refused() {
    let text = encode(&household()).unwrap_or_default();
    let newer = text.replace("schema_version: 1", "schema_version: 2");
    let refused = decode_with(&newer, Path::new("new.yaml"), 1, &[]);
    assert!(matches!(refused, Err(StoreError::NewerSchema { found: 2, supported: 1, .. })), "{refused:?}");
}

#[test]
fn a_version_too_big_for_a_number_is_a_newer_file() {
    let text = encode(&household()).unwrap_or_default();
    let big = text.replace("schema_version: 1", "schema_version: 99999999999");
    let refused = decode_with(&big, Path::new("new.yaml"), 1, &[]);
    assert!(matches!(refused, Err(StoreError::NewerSchema { .. })), "{refused:?}");
}

#[test]
fn an_old_file_with_an_alias_is_refused_before_migration_expands_it() {
    let text = old_file_text().replace("people:", "extra: &e [1, 2]\ncopy: *e\npeople:");
    let chain: &[Migration] = &[rename_title];
    let refused = decode_with(&text, Path::new("old.yaml"), 2, chain);
    assert!(
        matches!(refused, Err(StoreError::Parse { ref message, .. }) if message.contains("anchors")),
        "{refused:?}"
    );
}
