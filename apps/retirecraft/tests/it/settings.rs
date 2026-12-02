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
