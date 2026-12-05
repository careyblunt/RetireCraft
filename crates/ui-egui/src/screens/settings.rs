//! The Settings screen's view model (docs/07 §11.2 "Settings", §11.7 C1, §12.1): the app's own settings, which the app
//! keeps in `config.toml` (§8.1), and what the screen says about the household's currency, updates and agents. Plain
//! Rust: no egui.
//!
//! Language, region, jurisdiction and currency are four separate settings, and none is ever set from another (R15).
//! Language and region are the app's: the screen changes them, and the theme, as [`Preferences`] that the app takes with
//! [`SettingsModel::take_change`] and saves. Jurisdiction and currency belong to a household and are shown, not changed:
//! no operation changes a household's currency once it is created. The update check is the `updates` operation, the
//! only network use the app may make (R16), and it is asked for, never run on its own.

use super::common::read_household;
use crate::i18n::{catalogues, language_named, region_is_readable, tr, tr_text, trf};
use crate::shell::ShellModel;
use crate::shell::results::read;
use craft::i18n::{Digits, Format, Region};
use craft::theme::ModeChoice;
use retirecraft_ops::OpError;
use retirecraft_ops::app::{ABOUT, UPDATES};
use serde::Deserialize;
use serde_json::json;

/// The value of a language or region setting that follows the system.
pub const AUTO: &str = "auto";

/// The window's theme: light, dark, or the system's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Follows the system's light or dark mode.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl Theme {
    /// Every theme, in the order the screen lists them.
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    /// The value `config.toml` keeps.
    pub fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// The theme a saved value names, in any case; anything but `light` and `dark` follows the system.
    pub fn from_key(key: &str) -> Theme {
        match key.trim().to_ascii_lowercase().as_str() {
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            _ => Theme::System,
        }
    }

    /// The window's mode for the theme.
    pub fn mode(self) -> ModeChoice {
        match self {
            Theme::System => ModeChoice::System,
            Theme::Light => ModeChoice::Light,
            Theme::Dark => ModeChoice::Dark,
        }
    }

    /// Its name on the screen.
    pub fn title(self) -> &'static str {
        match self {
            Theme::System => tr("Follow the system"),
            Theme::Light => tr("Light"),
            Theme::Dark => tr("Dark"),
        }
    }
}

/// The app's settings the screen changes, as `config.toml` keeps them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// A language tag such as `en-GB`, or `auto`. Decides the words only.
    pub language: String,
    /// A locale tag such as `en-US`, or `auto`. Decides how numbers and dates are written only.
    pub region: String,
    /// The theme.
    pub theme: Theme,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences { language: AUTO.to_owned(), region: AUTO.to_owned(), theme: Theme::System }
    }
}

/// What the user asks of the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsIntent {
    /// Use the language a tag names, or `auto`.
    SetLanguage(String),
    /// Write numbers and dates for the region a tag names, or `auto`; as typed, so it is checked first.
    SetRegion(String),
    /// Use a theme.
    SetTheme(Theme),
    /// Ask the `updates` operation whether a newer release exists.
    CheckForUpdates,
}

/// `about`: the parts the screen shows.
#[derive(Clone, Debug, Deserialize)]
pub struct AboutResult {
    /// This build's version.
    pub version: String,
    /// The engine's version.
    pub engine_version: String,
}

/// The household's currency, as the screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdCurrency {
    /// The household's name.
    pub household: String,
    /// The ISO 4217 code of its money.
    pub code: String,
}

/// The Settings screen's view model.
#[derive(Debug, Default)]
pub struct SettingsModel {
    /// The settings as saved, with the user's latest change on top.
    prefs: Preferences,
    /// Whether the user changed a setting the app has not yet taken.
    changed: bool,
    /// Why the region last typed was not taken.
    region_problem: Option<String>,
    /// What the last update check said.
    update: Option<String>,
    /// What is to be announced: the update check's answer, which appears away from the button.
    announcements: Vec<String>,
    /// `about`, read once: this build's version, or why it could not be read.
    about: Option<Result<AboutResult, String>>,
}

impl SettingsModel {
    /// Puts the settings as the app has them. A change the app has not taken yet is kept.
    pub fn set(&mut self, prefs: Preferences) {
        if !self.changed {
            self.prefs = prefs;
        }
    }

    /// The settings shown.
    pub fn prefs(&self) -> &Preferences {
        &self.prefs
    }

    /// The settings the user changed, once: the app saves and applies them.
    pub fn take_change(&mut self) -> Option<Preferences> {
        std::mem::take(&mut self.changed).then(|| self.prefs.clone())
    }

    /// Why the region last typed was not taken, until a region is taken.
    pub fn region_problem(&self) -> Option<&str> {
        self.region_problem.as_deref()
    }

    /// What the last update check said; nothing before one is asked for.
    pub fn update_status(&self) -> Option<&str> {
        self.update.as_deref()
    }

    /// What is to be announced, once.
    pub fn take_announcements(&mut self) -> Vec<String> {
        std::mem::take(&mut self.announcements)
    }

    /// Carries out what the user asked.
    pub fn apply(&mut self, intent: SettingsIntent, shell: &ShellModel) {
        match intent {
            SettingsIntent::SetLanguage(tag) => {
                let tag = tag.trim();
                let tag = if tag.is_empty() { AUTO } else { tag };
                // Only a language a catalogue offers is taken; the list offers no other.
                if language_named(tag).is_some() && tag != self.prefs.language {
                    self.prefs.language = tag.to_owned();
                    self.changed = true;
                }
            }
            SettingsIntent::SetRegion(typed) => {
                let typed = typed.trim();
                let tag = if typed.is_empty() { AUTO } else { typed };
                if !region_is_readable(tag) {
                    self.region_problem = Some(trf(
                        "{value} is not a locale tag such as en-GB, so the region was not changed. Type auto to follow the system.",
                        &[("value", typed)],
                    ));
                    return;
                }
                self.region_problem = None;
                // `AUTO` in any case is the one setting.
                let tag = if tag.eq_ignore_ascii_case(AUTO) { AUTO } else { tag };
                if tag != self.prefs.region {
                    self.prefs.region = tag.to_owned();
                    self.changed = true;
                }
            }
            SettingsIntent::SetTheme(theme) => {
                if theme != self.prefs.theme {
                    self.prefs.theme = theme;
                    self.changed = true;
                }
            }
            SettingsIntent::CheckForUpdates => {
                let answer = match retirecraft_ops::call(shell.session(), UPDATES, json!({})) {
                    Err(OpError::NotYet { .. }) => {
                        tr("The update check is not built yet, so nothing was checked and no network request was made.")
                            .to_owned()
                    }
                    Err(error) => trf(
                        "The update check failed: {message} ({code})",
                        &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                    ),
                    // The operation answers nothing else yet; an answer the screen can't read is not shown as one.
                    Ok(_) => tr("The update check answered, but this version of the screen can't read the answer.")
                        .to_owned(),
                };
                self.announcements.push(answer.clone());
                self.update = Some(answer);
            }
        }
    }

    /// The languages to choose from, as `(setting, name)`: following the system first, naming the language it gives,
    /// then each language a catalogue offers. A saved tag no catalogue offers is listed too, saying that English shows.
    pub fn languages(&self) -> Vec<(String, String)> {
        let i18n = catalogues();
        let system = i18n.name(i18n.system_lang());
        let mut out = vec![(AUTO.to_owned(), trf("Follow the system ({language})", &[("language", system)]))];
        out.extend(i18n.languages().into_iter().map(|lang| (i18n.code(lang).to_owned(), i18n.name(lang).to_owned())));
        let saved = &self.prefs.language;
        if !out.iter().any(|(tag, _)| tag.eq_ignore_ascii_case(saved)) {
            out.push((saved.clone(), trf("{tag} (not installed, so English is shown)", &[("tag", saved)])));
        }
        out
    }

    /// The region the setting names: the system's for `auto`.
    pub fn region(&self) -> Region {
        Region::from_setting(&self.prefs.region)
    }

    /// The locale tag the system's region is, which `auto` follows.
    pub fn system_region() -> String {
        Region::system().numbers
    }

    /// A number as the region writes it, so the user sees what the setting does.
    pub fn number_example(&self) -> String {
        Format::new(&self.region(), Digits::Locale).number(1_234_567.89, 2)
    }

    /// The open household's currency, or why it could not be read; `None` with no household open.
    pub fn currency(shell: &ShellModel) -> Option<Result<HouseholdCurrency, String>> {
        shell.household()?;
        Some(
            read_household(shell)
                .map(|reading| HouseholdCurrency {
                    household: reading.household.name,
                    code: reading.household.currency,
                })
                .map_err(|error| {
                    trf("{message} ({code})", &[("message", &tr_text(&error.to_string())), ("code", error.code())])
                }),
        )
    }

    /// This build's version, from `about`, read the first time it is asked for; or why it could not be read.
    pub fn about(&mut self, shell: &ShellModel) -> Result<&AboutResult, &str> {
        let about = self.about.get_or_insert_with(|| {
            retirecraft_ops::call(shell.session(), ABOUT, json!({})).and_then(read::<AboutResult>).map_err(|error| {
                trf("{message} ({code})", &[("message", &tr_text(&error.to_string())), ("code", error.code())])
            })
        });
        about.as_ref().map_err(String::as_str)
    }
}
