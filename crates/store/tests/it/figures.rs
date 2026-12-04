//! The user's figures files (docs/07 §8.1, §8.2): which files are a pack's, and the household reader's guards on each.

use std::fs;
use std::path::PathBuf;

use retirecraft_store::{FIGURES_SCHEMA_VERSION, MAX_FILE_BYTES, Store, StoreError};

use crate::more::try_symlink;
use crate::store::store;

const GOOD: &str =
    "schema_version: 2\nyears:\n  2026:\n    revisions:\n      zero_rate_band: 1\n    zero_rate_band: 5000\n";

/// A version 1 file: one `revision` for the year, which every figure changed was made against.
const V1: &str = "schema_version: 1\nyears:\n  2026:\n    revision: 3\n    zero_rate_band: 5000\n    rate: 0.25\n";

fn figures_dir(store: &Store) -> PathBuf {
    let dir = store.root().join("figures");
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

#[test]
fn no_figures_folder_means_no_files() {
    let (_dir, store) = store();
    assert!(store.figures_files("flat").unwrap_or_else(|e| panic!("{e}")).is_empty());
}

#[test]
fn only_the_pack_s_files_named_by_a_plain_year_are_read_in_year_order() {
    let (_dir, store) = store();
    let dir = figures_dir(&store);
    for name in
        ["flat-2027.yaml", "flat-2026.yaml", "other-2026.yaml", "flat-x.yaml", "flat-2026.yml", "flat-02026.yaml"]
    {
        fs::write(dir.join(name), GOOD).unwrap_or_else(|e| panic!("{e}"));
    }
    let files = store.figures_files("flat").unwrap_or_else(|e| panic!("{e}"));
    let years: Vec<i32> = files.iter().map(|f| f.tax_year).collect();
    assert_eq!(years, [2026, 2027]);
    // The pack gets JSON with the store's own field taken out.
    let first: serde_json::Value =
        serde_json::from_str(files.first().map_or("", |f| f.text.as_str())).unwrap_or_else(|e| panic!("{e}"));
    assert!(first.get("schema_version").is_none() && first.get("years").is_some(), "{first}");
}

#[test]
fn a_figures_file_of_the_figures_version_opens_whatever_the_household_version() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    let text = GOOD.replace("schema_version: 2", &format!("schema_version: {FIGURES_SCHEMA_VERSION}"));
    fs::write(&file, text).unwrap_or_else(|e| panic!("{e}"));
    let files = store.figures_files("flat").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(files.len(), 1);
}

fn read_one(store: &Store) -> serde_json::Value {
    let files = store.figures_files("flat").unwrap_or_else(|e| panic!("{e}"));
    serde_json::from_str(files.first().map_or("", |f| f.text.as_str())).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_version_1_file_reads_with_each_figure_given_the_year_s_revision_and_is_not_rewritten() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    fs::write(&file, V1).unwrap_or_else(|e| panic!("{e}"));
    let year = read_one(&store)["years"]["2026"].clone();
    let revisions = year["revisions"].as_object().cloned().unwrap_or_default();
    // Every figure, and nothing else, carries the year's old revision; the year-level one is gone.
    let figures: Vec<&String> =
        year.as_object().into_iter().flatten().map(|(k, _)| k).filter(|k| *k != "revisions").collect();
    assert!(!figures.is_empty(), "{year}");
    assert_eq!(revisions.keys().collect::<Vec<_>>(), figures, "{year}");
    assert!(revisions.values().all(|r| r.as_u64() == Some(3)), "{year}");
    assert!(year.get("revision").is_none(), "{year}");
    // Reading changes nothing on disk.
    assert_eq!(fs::read_to_string(&file).unwrap_or_default(), V1);
}

#[test]
fn a_write_after_reading_a_version_1_file_makes_it_the_current_version() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    fs::write(&file, V1).unwrap_or_else(|e| panic!("{e}"));
    let read = read_one(&store);
    store.save_figures("flat", 2026, Some(&read)).unwrap_or_else(|e| panic!("{e}"));
    let written: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(&fs::read_to_string(&file).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    let version = written.get("schema_version").and_then(serde_yaml_ng::Value::as_u64);
    assert!(version.is_some_and(|v| v > 1 && v == u64::from(FIGURES_SCHEMA_VERSION)), "{written:?}");
    assert_eq!(read_one(&store), read, "the same changes, now in the current version");
}

#[test]
fn a_figures_file_without_a_version_or_from_a_newer_build_is_refused() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    fs::write(&file, GOOD.replace("schema_version: 2\n", "")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.figures_files("flat"), Err(StoreError::Parse { .. })));
    fs::write(&file, GOOD.replace("schema_version: 2", "schema_version: 99")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.figures_files("flat"), Err(StoreError::NewerSchema { .. })));
    fs::write(&file, format!("{GOOD}x: &a [1]\ny: *a\n")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.figures_files("flat"), Err(StoreError::Parse { .. })), "an alias is refused");
}

#[test]
fn an_oversize_figures_file_is_refused() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    let padding = " ".repeat(usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX));
    fs::write(&file, format!("{GOOD}{padding}")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.figures_files("flat"), Err(StoreError::TooLarge { .. })));
}

#[test]
fn a_figures_file_or_folder_that_is_a_link_is_refused() {
    let (dir, store) = store();
    let outside = dir.path().join("outside.yaml");
    fs::write(&outside, GOOD).unwrap_or_else(|e| panic!("{e}"));
    if !try_symlink(&outside, &figures_dir(&store).join("flat-2026.yaml")) {
        return;
    }
    assert!(matches!(store.figures_files("flat"), Err(StoreError::NotRegular { .. })));

    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap_or_else(|e| panic!("{e}"));
    fs::write(elsewhere.join("flat-2026.yaml"), GOOD).unwrap_or_else(|e| panic!("{e}"));
    fs::remove_dir_all(store.root().join("figures")).unwrap_or_else(|e| panic!("{e}"));
    if !try_symlink(&elsewhere, &store.root().join("figures")) {
        return;
    }
    assert!(matches!(store.figures_files("flat"), Err(StoreError::NotRegular { .. })));
    // Removing a year's file does not reach through the linked folder either.
    assert!(matches!(store.save_figures("flat", 2026, None), Err(StoreError::NotRegular { .. })));
    assert!(elsewhere.join("flat-2026.yaml").exists(), "the file the link points at is left alone");
}
