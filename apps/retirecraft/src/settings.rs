//! The settings kept in `config.toml` (craft-settings, docs/settings-storage in craft-libs).
//!
//! Language and region are two settings, each `auto` (the system's) until the user sets it, and neither is ever derived
//! from the other (docs/07 §12.1, R15). Jurisdiction and currency belong to a household and come with households.

use crate::i18n::{tr, trf, trn};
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
    /// Whether the charts' fills carry patterns (#556). Off by default: a lead's decision, and a departure from AGENTS.md
    /// rule 21's SHOULD that colour is not the only signal, which docs/07 §11.2 records.
    pub patterns: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance { mode: "system".to_owned(), patterns: false }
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

/// What to tell the user about the opening of the settings, one sentence for each thing that happened, in the language in
/// use. Nothing when the settings opened cleanly. The sentences say what is true (rule 15): a damaged file means every
/// setting is back at its default, and whether changes are saved depends on `read_only`.
pub fn problems(report: &LoadReport) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(moved) = &report.broken_moved_to {
        notes.push(trf(
            "Your settings file could not be read, so every setting is back at its default. The damaged file was moved to {path}, and changes you make from now on are saved.",
            &[("path", &moved.display().to_string())],
        ));
    } else if let Some(damaged) = &report.damaged {
        notes.push(trf(
            "Your settings file {path} could not be read, so every setting is back at its default. The file was left where it is.",
            &[("path", &damaged.display().to_string())],
        ));
    }
    if !report.section_errors.is_empty() {
        notes.push(trn(
            u64::try_from(report.section_errors.len()).unwrap_or(u64::MAX),
            "{n} setting could not be read and was reset to its default.",
            "{n} settings could not be read and were reset to their defaults.",
        ));
    }
    if report.read_only.is_some() {
        notes.push(
            tr("Your settings cannot be saved, so changes you make to them are lost when the app closes.").to_owned(),
        );
    }
    if let Some(warning) = &report.warning {
        notes.push(trf(
            "The folder for your settings could not be used, so the standard one is used instead: {reason}",
            &[("reason", warning)],
        ));
    }
    notes
}
