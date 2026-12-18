//! The settings in `config.toml` (docs/07 §12.1, R15).

use craft::settings::{Location, SettingsStore};
use retirecraft::settings::{AUTO, Prefs};
use std::path::PathBuf;

/// A folder of its own for one test, removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("retirecraft-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Folder(path)
    }

    fn open(&self) -> SettingsStore<Prefs> {
        SettingsStore::<Prefs>::open(Location::Dir(self.0.clone())).0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn setting_the_language_leaves_the_region_alone_and_the_other_way_round() {
    let folder = Folder::new("language-region");
    let mut store = folder.open();
    store.update(|prefs| prefs.general.language = "en-GB".to_owned());
    assert!(store.flush().is_ok());
    let mut store = folder.open();
    assert_eq!((store.get().general.language.as_str(), store.get().general.region.as_str()), ("en-GB", AUTO));
    store.update(|prefs| prefs.general.region = "de-DE".to_owned());
    assert!(store.flush().is_ok());
    let store = folder.open();
    assert_eq!((store.get().general.language.as_str(), store.get().general.region.as_str()), ("en-GB", "de-DE"));
}

#[test]
fn the_first_start_writes_a_file_that_holds_both_settings() {
    let folder = Folder::new("first-start");
    let mut store = folder.open();
    assert!(store.flush().is_ok());
    let text = std::fs::read_to_string(folder.0.join("config.toml")).unwrap_or_default();
    assert!(text.contains("language") && text.contains("region"), "{text}");
    assert_eq!(store.get(), &Prefs::default());
}

/// The notes for the file in a folder: `bytes` is written as `config.toml` first.
fn notes_for(folder: &Folder, bytes: &str) -> (Vec<String>, SettingsStore<Prefs>) {
    let _ = std::fs::create_dir_all(&folder.0);
    let _ = std::fs::write(folder.0.join("config.toml"), bytes);
    let (store, report) = SettingsStore::<Prefs>::open(Location::Dir(folder.0.clone()));
    (retirecraft::settings::problems(&report), store)
}

#[test]
fn settings_that_open_cleanly_say_nothing() {
    let folder = Folder::new("clean");
    let (_, report) = SettingsStore::<Prefs>::open(Location::Dir(folder.0.clone()));
    assert!(retirecraft::settings::problems(&report).is_empty());
}

#[test]
fn a_damaged_file_is_said_to_be_reset_and_moved_aside_with_where_to() {
    let folder = Folder::new("damaged");
    let (notes, store) = notes_for(&folder, "this is [not toml");
    assert_eq!(store.get(), &Prefs::default(), "the settings are back at their defaults");
    let moved = std::fs::read_dir(&folder.0)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n != "config.toml"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert_eq!(moved.len(), 1, "the damaged file is kept beside the new one: {moved:?}");
    assert_eq!(notes.len(), 1, "{notes:?}");
    let name = moved.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    assert!(
        !name.is_empty() && notes.iter().all(|n| n.contains(&name) && !n.contains('{')),
        "{notes:?} should name {name}"
    );
}

#[test]
fn a_value_that_cannot_be_read_is_counted_and_reset() {
    let folder = Folder::new("section");
    let (notes, store) = notes_for(&folder, "[appearance]\nmode = 3\n");
    assert_eq!(store.get().appearance, Prefs::default().appearance);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes.iter().all(|n| n.contains('1') && !n.contains('{')), "{notes:?}");
}

#[test]
fn patterns_on_charts_start_off_and_are_kept_across_a_restart() {
    let folder = Folder::new("patterns");
    let mut store = folder.open();
    assert!(!store.get().appearance.patterns, "off by default (#556)");
    store.update(|prefs| prefs.appearance.patterns = true);
    assert!(store.flush().is_ok());
    let store = folder.open();
    assert!(store.get().appearance.patterns, "kept in config.toml");
    assert_eq!(store.get().appearance.mode, Prefs::default().appearance.mode, "beside the theme, which is unchanged");
}
