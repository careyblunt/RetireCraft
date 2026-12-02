//! The settings kept in `config.toml` (craft-settings, docs/settings-storage in craft-libs).
//!
//! Language and region are two settings, each `auto` (the system's) until the user sets it, and neither is ever derived
//! from the other (docs/07 §12.1, R15). Jurisdiction and currency belong to a household and come with households.

use craft::settings::{DocumentMut, LoadReport, Location, MigrateError, Settings, SettingsStore};
use craft::theme::ModeChoice;
use serde::{Deserialize, Serialize};

/// The value of a setting that follows the system.
pub const AUTO: &str = "auto";

/// Everything the app keeps in `config.toml`.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Prefs {
    /// Language and region.
    pub general: General,
    /// How the window looks.
    pub appearance: Appearance,
}

/// The words of the interface and the way numbers and dates are written.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct General {
    /// A language tag such as `en-GB`, or `auto` for the system's language. Decides the words only.
    pub language: String,
    /// A locale tag such as `en-US`, or `auto` for the system's region. Decides number, date and paper formats only.
    pub region: String,
}

impl Default for General {
    fn default() -> Self {
        General { language: AUTO.to_owned(), region: AUTO.to_owned() }
    }
}

/// The window's look.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Appearance {
    /// `light`, `dark` or `system`.
    pub mode: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance { mode: "system".to_owned() }
    }
}

impl Appearance {
    /// The mode the setting names; anything but `light` and `dark` follows the system.
    pub fn mode_choice(&self) -> ModeChoice {
        mode_of(&self.mode).unwrap_or(ModeChoice::System)
    }
}

/// The mode a `light` or `dark` names, in any case.
pub fn mode_of(name: &str) -> Option<ModeChoice> {
    match name.trim().to_ascii_lowercase().as_str() {
        "light" => Some(ModeChoice::Light),
        "dark" => Some(ModeChoice::Dark),
        _ => None,
    }
}

impl Settings for Prefs {
    const APP_ID: &'static str = "retirecraft";
    const SCHEMA_VERSION: u32 = 1;

    fn migrate(_from: u32, _doc: &mut DocumentMut) -> Result<(), MigrateError> {
        Ok(())
    }
}

/// Opens the settings in the user's config folder (`RETIRECRAFT_CONFIG_DIR` and a portable marker are honoured by
/// craft-settings), or, with `persist` off, in memory only, touching no file.
pub fn open(persist: bool) -> (SettingsStore<Prefs>, LoadReport) {
    SettingsStore::open(if persist { Location::Auto } else { Location::Memory })
}
