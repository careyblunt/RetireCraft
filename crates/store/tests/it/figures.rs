//! The user's figures files (docs/07 §8.1, §8.2): which files are a pack's, and the household reader's guards on each.

use std::fs;
use std::path::PathBuf;

use retirecraft_store::{FIGURES_SCHEMA_VERSION, MAX_FILE_BYTES, Store, StoreError};

use crate::more::try_symlink;
use crate::store::store;

const GOOD: &str = "schema_version: 1\nyears:\n  2026:\n    revision: 1\n    zero_rate_band: 5000\n";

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
    let text = GOOD.replace("schema_version: 1", &format!("schema_version: {FIGURES_SCHEMA_VERSION}"));
    fs::write(&file, text).unwrap_or_else(|e| panic!("{e}"));
    let files = store.figures_files("flat").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(files.len(), 1);
}

#[test]
fn a_figures_file_without_a_version_or_from_a_newer_build_is_refused() {
    let (_dir, store) = store();
    let file = figures_dir(&store).join("flat-2026.yaml");
    fs::write(&file, GOOD.replace("schema_version: 1\n", "")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.figures_files("flat"), Err(StoreError::Parse { .. })));
    fs::write(&file, GOOD.replace("schema_version: 1", "schema_version: 99")).unwrap_or_else(|e| panic!("{e}"));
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
