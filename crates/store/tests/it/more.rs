//! The locking, link, id, history-order, error-text and alias behaviour added after review (docs/07 §8.2, R7, R8,
//! R16; RFC-0015).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use retirecraft_store::format::encode;
use retirecraft_store::lock::Lock;
use retirecraft_store::{HISTORY_KEPT, Store, StoreError};
use serde_yaml_ng::Value;

use crate::store::{edit_file, file_of, saved, store};
use crate::support::household;

fn lock_path(store: &Store, id: &str) -> PathBuf {
    store.root().join("households").join(format!("{id}.lock"))
}

#[test]
fn a_held_lock_refuses_the_write_and_a_released_one_does_not() {
    let (_dir, store) = store();
    let h = household();
    let base = saved(&store, &h, None);
    let mut changed = h.clone();
    changed.name = "Changed".to_owned();
    let before = fs::read(file_of(&store, &h.id)).unwrap_or_default();

    let held = Lock::acquire(&lock_path(&store, &h.id)).unwrap_or_else(|e| panic!("{e}"));
    let refused = store.save(&changed, Some(&base));
    assert!(matches!(refused, Err(StoreError::Locked { .. })), "{refused:?}");
    assert_eq!(fs::read(file_of(&store, &h.id)).unwrap_or_default(), before);

    // Another household is not held up by it.
    let mut other = h.clone();
    other.id = "other".to_owned();
    saved(&store, &other, None);

    drop(held);
    let done = store.save(&changed, Some(&base)).unwrap_or_else(|e| panic!("{e}"));
    assert!(done.written);
}

#[test]
fn of_many_writers_racing_for_one_lock_exactly_one_holds_it() {
    let (_dir, store) = store();
    let path = lock_path(&store, "h1");
    fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap_or_else(|e| panic!("{e}"));
    // A lock file left by an earlier writer that is long gone: the system holds the lock, not the file.
    fs::write(&path, "1\n0\n").unwrap_or_else(|e| panic!("{e}"));
    let writers = 8;
    let tried = Barrier::new(writers);
    let won = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..writers {
            scope.spawn(|| {
                let lock = Lock::acquire(&path);
                if lock.is_ok() {
                    won.fetch_add(1, Ordering::SeqCst);
                }
                // Everyone has tried before anyone lets go.
                tried.wait();
                drop(lock);
            });
        }
    });
    assert_eq!(won.load(Ordering::SeqCst), 1);
    assert!(Lock::acquire(&path).is_ok(), "the lock was not released");
}

/// Makes a symbolic link where the platform lets this process; `false` where it does not (Windows without the
/// privilege), so the test is skipped there.
#[cfg(test)]
pub(crate) fn try_symlink(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
        } else {
            std::os::windows::fs::symlink_file(target, link).is_ok()
        }
    }
}

#[test]
fn a_link_where_the_store_writes_is_refused_and_its_target_left_alone() {
    let (dir, store) = store();
    let mut h = household();
    let base = saved(&store, &h, None);
    let outside = dir.path().join("outside.txt");
    fs::write(&outside, "precious").unwrap_or_else(|e| panic!("{e}"));

    // The backup is a link to a file outside the data root.
    let backup = file_of(&store, &h.id).with_extension("yaml.bak");
    if !try_symlink(&outside, &backup) {
        return;
    }
    h.name = "Changed".to_owned();
    let refused = store.save(&h, Some(&base));
    assert!(matches!(refused, Err(StoreError::NotRegular { .. })), "{refused:?}");
    assert_eq!(fs::read_to_string(&outside).unwrap_or_default(), "precious");
    fs::remove_file(&backup).unwrap_or_else(|e| panic!("{e}"));

    // The history folder is a link to a folder outside the root.
    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap_or_else(|e| panic!("{e}"));
    if !try_symlink(&elsewhere, &store.root().join(".history")) {
        return;
    }
    let refused = store.save(&h, Some(&base));
    assert!(matches!(refused, Err(StoreError::NotRegular { .. })), "{refused:?}");
    assert!(
        fs::read_dir(&elsewhere).map(|mut d| d.next().is_none()).unwrap_or(false),
        "a snapshot went through the link"
    );
}

#[test]
fn a_household_file_that_is_a_link_is_refused() {
    let (dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    let path = file_of(&store, &h.id);
    let copy = dir.path().join("copy.yaml");
    fs::copy(&path, &copy).unwrap_or_else(|e| panic!("{e}"));
    fs::remove_file(&path).unwrap_or_else(|e| panic!("{e}"));
    if !try_symlink(&copy, &path) {
        return;
    }
    assert!(matches!(store.load(&h.id), Err(StoreError::NotRegular { .. })));
}

#[test]
fn a_copied_file_is_not_loaded_as_another_household() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    // The user copies h1.yaml to bob.yaml to start a variant.
    let copy = file_of(&store, "bob");
    fs::copy(file_of(&store, &h.id), &copy).unwrap_or_else(|e| panic!("{e}"));
    let before = fs::read(file_of(&store, &h.id)).unwrap_or_default();
    let refused = store.load("bob");
    let Err(StoreError::Invalid(issues)) = refused else { panic!("{refused:?}") };
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message.contains("bob") && issues[0].message.contains(&h.id), "{}", issues[0].message);
    assert_eq!(fs::read(file_of(&store, &h.id)).unwrap_or_default(), before);
}

#[test]
fn history_order_follows_the_save_sequence_not_the_clock() {
    let (_dir, store) = store();
    let mut h = household();
    let mut base = saved(&store, &h, None);
    let mut texts = vec![encode(&h).unwrap_or_default()];
    for i in 0..30 {
        h.name = format!("Edit {i}");
        base = saved(&store, &h, Some(&base));
        texts.push(encode(&h).unwrap_or_default());
        if i == 12 {
            // The clock jumped: every snapshot so far carries a time far in the future.
            for old in store.history(&h.id).unwrap_or_default() {
                let name = old.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
                let sequence = name.split('-').next().unwrap_or_default().to_owned();
                fs::rename(&old, old.with_file_name(format!("{sequence}-99999999999999.yaml")))
                    .unwrap_or_else(|e| panic!("{e}"));
            }
        }
    }
    let kept: Vec<String> =
        store.history(&h.id).unwrap_or_default().iter().map(|p| fs::read_to_string(p).unwrap_or_default()).collect();
    assert_eq!(kept.len(), HISTORY_KEPT);
    assert_eq!(kept.last(), texts.get(texts.len() - 2), "the newest snapshot was pruned");
}

#[test]
fn leftovers_of_an_interrupted_write_are_swept_on_the_next_save() {
    let (_dir, store) = store();
    let mut h = household();
    let base = saved(&store, &h, None);
    let leftover = store.root().join("households").join(craft::atomic::temp_name("h1.yaml"));
    fs::write(&leftover, "half a file").unwrap_or_else(|e| panic!("{e}"));
    let file = fs::OpenOptions::new().write(true).open(&leftover).unwrap_or_else(|e| panic!("{e}"));
    file.set_modified(SystemTime::now() - Duration::from_secs(7200)).unwrap_or_else(|e| panic!("{e}"));
    drop(file);

    h.name = "Changed".to_owned();
    saved(&store, &h, Some(&base));
    assert!(!leftover.exists(), "an old staging file was left");
}

#[test]
fn errors_name_the_problem_but_never_the_value() {
    const SECRET: &str = "Jane Doe salary 85000";
    type Edit = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(&str, Edit)> = vec![
        ("fee", Box::new(|v| v["accounts"][0]["fee"] = Value::from(SECRET))),
        ("as_of", Box::new(|v| v["as_of"] = Value::from(SECRET))),
        ("role", Box::new(|v| v["accounts"][0]["role"] = Value::from(SECRET))),
        ("field", Box::new(|v| v["people"][0][SECRET] = Value::from(1_u64))),
        ("version", Box::new(|v| v["schema_version"] = Value::from(SECRET))),
    ];
    for (label, edit) in cases {
        let (_dir, store) = store();
        let h = household();
        saved(&store, &h, None);
        edit_file(&store, &h.id, edit);
        let err = store.load(&h.id).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(!err.is_empty(), "{label}: it loaded");
        assert!(!err.contains("Jane") && !err.contains("85000") && !err.contains("salary"), "{label}: {err}");
        assert!(err.matches("line ").count() <= 1, "{label}: the position is given once: {err}");
    }
}

#[test]
fn text_with_anchor_marks_inside_a_value_is_not_mistaken_for_an_anchor() {
    let (_dir, store) = store();
    let mut h = household();
    h.name = "R&D *Co* &x *y".to_owned();
    h.accounts[0].name = "- &a *b #c".to_owned();
    saved(&store, &h, None);
    let loaded = store.load(&h.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.household, h);
}

#[test]
fn a_file_with_an_alias_is_refused_before_it_expands() {
    let (_dir, store) = store();
    let h = household();
    saved(&store, &h, None);
    // About 50 KB that would expand to tens of millions of values under accounts[0].pack.
    let bomb = format!("{{a: &a [{}], b: [{}]}}", vec!["x"; 5000].join(", "), vec!["*a"; 10000].join(", "));
    assert!(bomb.len() < 100_000);
    edit_file(&store, &h.id, |v| v["accounts"][0]["pack"] = Value::from("BOMB"));
    let path = file_of(&store, &h.id);
    let text = fs::read_to_string(&path).unwrap_or_default().replace("pack: BOMB", &format!("pack: {bomb}"));
    assert!(text.contains("*a"));
    fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
    let started = Instant::now();
    let err = store.load(&h.id);
    assert!(matches!(err, Err(StoreError::Parse { ref message, .. }) if message.contains("anchors")), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(5), "the refusal took {:?}", started.elapsed());
}

/// A file written before properties had pack facts (#104) has no `pack` on its properties. It still opens, as the same
/// schema version, with each property's facts empty.
#[test]
fn a_file_whose_properties_have_no_pack_still_loads_with_empty_facts() {
    let (_dir, store) = store();
    let h = household();
    assert!(!h.properties.is_empty(), "the fixture has a property");
    saved(&store, &h, None);
    edit_file(&store, &h.id, |v| {
        let Some(properties) = v["properties"].as_sequence_mut() else { panic!("no properties") };
        for property in properties {
            property.as_mapping_mut().and_then(|m| m.remove("pack")).unwrap_or_else(|| panic!("no pack: {property:?}"));
        }
    });
    let loaded = store.load(&h.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(loaded.migrated_from, None, "no migration: the schema version is unchanged");
    assert_eq!(loaded.household, h, "an absent pack reads as the empty one the household had");
}
