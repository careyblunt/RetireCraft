//! Saving, loading, change detection, history and the lock (docs/07 §8.2, R7, R8).

use std::fs;
use std::path::Path;

use retirecraft_core::Issue;
use retirecraft_core::model::household::Household;
use retirecraft_store::format::encode;
use retirecraft_store::{FileHash, HISTORY_KEPT, Store, StoreError};

use crate::support::household;

/// A store over a fresh folder, which lives as long as the returned guard.
#[cfg(test)]
fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let store = Store::new(dir.path().join("RetireCraft"));
    (dir, store)
}

#[cfg(test)]
fn file_of(store: &Store, id: &str) -> std::path::PathBuf {
    store.household_path(id).unwrap_or_else(|e| panic!("{e}"))
}

#[cfg(test)]
fn saved(store: &Store, h: &Household, base: Option<&FileHash>) -> FileHash {
    store.save(h, base).unwrap_or_else(|e| panic!("{e}")).hash
}

#[test]
fn saving_then_loading_returns_an_equal_household() {
    let (_dir, store) = store();
    let h = household();
    let hash = saved(&store, &h, None);
    let loaded = store.load(&h.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.household, h);
    assert_eq!(loaded.hash, hash);
    assert_eq!(loaded.migrated_from, None);
}

#[test]
fn saving_twice_gives_identical_bytes_and_the_second_save_writes_nothing() {
    let (_dir, store) = store();
    let h = household();
    let first = saved(&store, &h, None);
    let bytes_once = fs::read(file_of(&store, &h.id)).unwrap_or_default();

    let again = store.save(&h, Some(&first)).unwrap_or_else(|e| panic!("{e}"));
    let bytes_twice = fs::read(file_of(&store, &h.id)).unwrap_or_default();
    assert_eq!(bytes_once, bytes_twice);
    assert!(!again.written);
    assert!(store.history(&h.id).unwrap_or_default().is_empty(), "an unchanged save kept a snapshot");

    // The same household, loaded and saved again, is the same text too.
    let loaded = store.load(&h.id).unwrap_or_else(|e| panic!("{e}"));
    store.save(&loaded.household, Some(&loaded.hash)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(bytes_once, fs::read(file_of(&store, &h.id)).unwrap_or_default());
}

#[test]
fn floats_are_written_so_that_they_read_back_exactly() {
    let (_dir, store) = store();
    let mut h = household();
    h.accounts[0].fee = 0.1 + 0.2;
    saved(&store, &h, None);
    let loaded = store.load(&h.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.household.accounts[0].fee.to_bits(), h.accounts[0].fee.to_bits());
}

#[test]
fn a_newer_schema_version_is_refused_and_the_file_is_left_alone() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    let path = file_of(&store, &h.id);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let newer = text.replace("schema_version: 1", "schema_version: 99");
    assert_ne!(text, newer);
    fs::write(&path, &newer).unwrap_or_else(|e| panic!("{e}"));

    let load = store.load(&h.id);
    assert!(matches!(load, Err(StoreError::NewerSchema { found: 99, .. })), "{load:?}");

    // Even a session whose base matches the file as it now is cannot overwrite it.
    let base = FileHash::of(newer.as_bytes());
    let write = store.save(&h, Some(&base));
    assert!(matches!(write, Err(StoreError::NewerSchema { .. })), "{write:?}");
    assert_eq!(fs::read_to_string(&path).unwrap_or_default(), newer);
    assert!(store.history(&h.id).unwrap_or_default().is_empty());
}

#[test]
fn a_write_is_refused_when_the_file_changed_since_it_was_loaded() {
    let (_dir, store) = store();
    let h = household();
    let base = saved(&store, &h, None);
    let path = file_of(&store, &h.id);

    // Another session writes.
    let mut theirs = h.clone();
    theirs.name = "Theirs".to_owned();
    store.save(&theirs, Some(&base)).unwrap_or_else(|e| panic!("{e}"));
    let after_theirs = fs::read(&path).unwrap_or_default();

    let mut mine = h.clone();
    mine.name = "Mine".to_owned();
    let refused = store.save(&mine, Some(&base));
    assert!(matches!(refused, Err(StoreError::ChangedOnDisk { .. })), "{refused:?}");
    assert_eq!(fs::read(&path).unwrap_or_default(), after_theirs, "a refused write changed the file");
}

#[test]
fn a_new_household_does_not_overwrite_a_file_that_appeared() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    let refused = store.save(&h, None);
    assert!(matches!(refused, Err(StoreError::ChangedOnDisk { .. })), "{refused:?}");

    // And a session that loaded a file which has since been deleted does not recreate it silently.
    let (_dir2, other) = self::store();
    let gone = other.save(&h, Some(&FileHash::of(b"x")));
    assert!(matches!(gone, Err(StoreError::ChangedOnDisk { .. })), "{gone:?}");
}

#[test]
fn history_keeps_the_last_twenty_and_drops_the_oldest() {
    let (_dir, store) = store();
    let mut h = household();
    let mut base = saved(&store, &h, None);
    let mut texts = vec![encode(&h).unwrap_or_default()];
    let edits = HISTORY_KEPT + 5;
    for i in 0..edits {
        h.name = format!("Edit {i}");
        base = saved(&store, &h, Some(&base));
        texts.push(encode(&h).unwrap_or_default());
    }
    let history = store.history(&h.id).unwrap_or_default();
    assert_eq!(history.len(), HISTORY_KEPT);

    // Each snapshot is a pre-edit version: the newest is the version before the last edit, and the very first
    // version has been dropped.
    let kept: Vec<String> = history.iter().map(|p| fs::read_to_string(p).unwrap_or_default()).collect();
    assert_eq!(kept.last(), texts.get(texts.len() - 2));
    assert!(!kept.contains(&texts[0]), "the oldest snapshot was kept");
    assert_eq!(kept.first(), texts.get(texts.len() - 1 - HISTORY_KEPT));
}

#[test]
fn the_backup_holds_the_version_before_the_last_save() {
    let (_dir, store) = store();
    let mut h = household();
    let base = saved(&store, &h, None);
    let before = fs::read(file_of(&store, &h.id)).unwrap_or_default();
    h.name = "Changed".to_owned();
    saved(&store, &h, Some(&base));
    let backup = file_of(&store, &h.id).with_extension("yaml.bak");
    assert_eq!(fs::read(backup).unwrap_or_default(), before);
}

#[test]
fn a_fresh_lock_refuses_the_write_and_a_stale_one_is_taken_over() {
    let (_dir, store) = store();
    let h = household();
    let base = saved(&store, &h, None);
    let lock = store.root().join("households").join(format!("{}.lock", h.id));
    let mut changed = h.clone();
    changed.name = "Changed".to_owned();

    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    fs::write(&lock, format!("{}\n{now}\n", std::process::id())).unwrap_or_else(|e| panic!("{e}"));
    let before = fs::read(file_of(&store, &h.id)).unwrap_or_default();
    let refused = store.save(&changed, Some(&base));
    assert!(matches!(refused, Err(StoreError::Locked { .. })), "{refused:?}");
    assert_eq!(fs::read(file_of(&store, &h.id)).unwrap_or_default(), before);
    assert!(lock.exists(), "a refused write removed someone else's lock");

    // A lock from long ago, by a process that may well be gone.
    fs::write(&lock, "1\n0\n").unwrap_or_else(|e| panic!("{e}"));
    let done = store.save(&changed, Some(&base)).unwrap_or_else(|e| panic!("{e}"));
    assert!(done.written && done.took_over_stale_lock);
    assert!(!lock.exists(), "the lock outlived the write");
}

#[test]
fn only_plain_ids_name_files() {
    let (_dir, store) = store();
    for bad in ["", "..", "../x", "a/b", "a\\b", ".hidden", "a.b", "con", "COM1", "nul", "C:x", &"x".repeat(65)] {
        assert!(matches!(store.household_path(bad), Err(StoreError::BadId(_))), "{bad:?} was accepted");
    }
    let mut h = household();
    h.id = "../escape".to_owned();
    assert!(matches!(store.save(&h, None), Err(StoreError::BadId(_))));
    assert!(!store.root().exists(), "a refused id created folders");
}

#[test]
fn a_failed_check_writes_nothing() {
    let (_dir, store) = store();
    let h = household();
    let issue = Issue { code: "t.bad".into(), path: "name".into(), message: "bad".into(), citation: None };
    let refused = store.save_checked(&h, None, &|_| vec![issue.clone()]);
    assert!(matches!(refused, Err(StoreError::Invalid(ref v)) if v.len() == 1), "{refused:?}");
    assert!(!file_of(&store, &h.id).exists());
}

#[test]
fn a_household_that_cannot_read_back_is_not_written() {
    let (_dir, store) = store();
    let mut h = household();
    h.accounts[0].fee = f64::NAN;
    let refused = store.save(&h, None);
    assert!(matches!(refused, Err(StoreError::NotRepresentable(_))), "{refused:?}");
    assert!(!file_of(&store, &h.id).exists());
}

#[test]
fn a_household_of_another_schema_version_is_not_written() {
    let (_dir, store) = store();
    let mut h = household();
    h.schema_version += 1;
    assert!(matches!(store.save(&h, None), Err(StoreError::WrongSchemaVersion { .. })));
}

/// The file written by the store, parsed, changed and written back by hand.
#[cfg(test)]
fn edit_file(store: &Store, id: &str, edit: impl FnOnce(&mut serde_yaml_ng::Value)) {
    let path = file_of(store, id);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut value: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    edit(&mut value);
    fs::write(&path, serde_yaml_ng::to_string(&value).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_damaged_file_is_reported_with_its_path_and_the_yaml_path() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    edit_file(&store, &h.id, |v| v["accounts"][0]["fee"] = serde_yaml_ng::Value::from("lots"));
    let err = store.load(&h.id);
    let Err(StoreError::Parse { path, yaml_path, line, .. }) = err else { panic!("{err:?}") };
    assert_eq!(path, file_of(&store, &h.id));
    assert!(yaml_path.contains("accounts[0].fee"), "{yaml_path}");
    assert!(line.is_some());
}

#[test]
fn a_misspelt_field_is_an_error_not_a_default() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    edit_file(&store, &h.id, |v| v["people"][0]["nickname"] = serde_yaml_ng::Value::from("Al"));
    let err = store.load(&h.id);
    assert!(matches!(err, Err(StoreError::Parse { ref yaml_path, .. }) if yaml_path.contains("people[0]")), "{err:?}");
}

#[test]
fn a_file_over_the_cap_a_folder_and_a_second_document_are_refused() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    let path = file_of(&store, &h.id);
    let good = fs::read_to_string(&path).unwrap_or_default();

    fs::write(&path, vec![b'#'; usize::try_from(retirecraft_store::MAX_FILE_BYTES).unwrap_or(0) + 1])
        .unwrap_or_default();
    assert!(matches!(store.load(&h.id), Err(StoreError::TooLarge { .. })));

    fs::write(&path, format!("{good}---\n{good}")).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.load(&h.id), Err(StoreError::Parse { .. })));

    fs::remove_file(&path).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(store.load(&h.id), Err(StoreError::NotRegular { .. })));
}

#[test]
fn a_missing_household_is_not_found_and_listing_finds_the_saved_ones() {
    let (_dir, store) = store();
    assert!(store.list().unwrap_or_default().is_empty());
    assert!(matches!(store.load("nobody"), Err(StoreError::NotFound { .. })));
    let mut a = household();
    a.id = "alpha".to_owned();
    let mut b = household();
    b.id = "beta".to_owned();
    saved(&store, &b, None);
    saved(&store, &a, None);
    assert_eq!(store.list().unwrap_or_default(), vec!["alpha".to_owned(), "beta".to_owned()]);
}

#[test]
fn trashing_moves_the_file_unless_it_changed() {
    let (_dir, store) = store();
    let h = household();
    let base = saved(&store, &h, None);
    let stale = FileHash::of(b"not the file");
    assert!(matches!(store.trash(&h.id, &stale), Err(StoreError::ChangedOnDisk { .. })));
    assert!(file_of(&store, &h.id).exists());

    let moved = store.trash(&h.id, &base).unwrap_or_else(|e| panic!("{e}"));
    assert!(!file_of(&store, &h.id).exists());
    assert!(moved.starts_with(store.root().join(".trash")) && moved.exists());
    assert!(store.list().unwrap_or_default().is_empty());
}

#[test]
fn nothing_but_the_expected_folders_appear_in_the_root() {
    let (_dir, store) = store();
    let mut h = household();
    let base = saved(&store, &h, None);
    h.name = "Again".to_owned();
    saved(&store, &h, Some(&base));
    let mut names: Vec<String> = fs::read_dir(store.root())
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    assert_eq!(names, vec![".history".to_owned(), "households".to_owned()]);
    let leftovers: Vec<_> = fs::read_dir(store.root().join("households"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    assert!(leftovers.iter().all(|p: &std::path::PathBuf| is_household_file(p)), "{leftovers:?}");
}

fn is_household_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "yaml" || e == "bak")
}
