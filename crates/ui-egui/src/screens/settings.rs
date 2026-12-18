//! The Settings tab of Preferences: its view model (docs/07 §11.2 "Settings", §11.7 C1, §12.1): the app's own settings,
//! which the app keeps in `config.toml` (§8.1), and what the screen says about the household's currency, updates and
//! agents. Plain Rust: no egui.
//!
//! Language, region, jurisdiction and currency are four separate settings, and none is ever set from another (R15).
//! Language and region are the app's: the screen changes them, the theme and "Patterns on charts" (#556), as
//! [`Preferences`] that the app takes with
//! [`SettingsModel::take_change`] and saves. Jurisdiction and currency belong to a household and are shown, not changed:
//! no operation changes a household's currency once it is created. The update check is the `updates` operation, the
//! only network use the app may make (R16), and it is asked for, never run on its own.

use super::common::{Stamp, read_household, stamp};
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
    /// Whether the charts' fills carry patterns (#556): off by default.
    pub patterns: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences { language: AUTO.to_owned(), region: AUTO.to_owned(), theme: Theme::System, patterns: false }
    }
}

/// What this run uses in place of a saved setting, because a variable chose it when the app started (docs/07 §11.6). A
/// setting the user changes on the screen is used from then on, in place of the variable's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunChoices {
    /// The language `RETIRECRAFT_LANG` chose.
    pub language: Option<String>,
    /// The region `RETIRECRAFT_REGION` chose.
    pub region: Option<String>,
    /// The theme `RETIRECRAFT_THEME` chose.
    pub theme: Option<Theme>,
    /// Whether `RETIRECRAFT_PATTERNS` turned the charts' patterns on or off.
    pub patterns: Option<bool>,
}

/// The variable that chose the language for this run.
pub const LANGUAGE_VARIABLE: &str = "RETIRECRAFT_LANG";
/// The variable that chose the region for this run.
pub const REGION_VARIABLE: &str = "RETIRECRAFT_REGION";

impl Theme {
    /// The theme a window mode is.
    pub fn of_mode(mode: ModeChoice) -> Theme {
        match mode {
            ModeChoice::Light => Theme::Light,
            ModeChoice::Dark => Theme::Dark,
            ModeChoice::System => Theme::System,
        }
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
    /// Draw the charts' fills with patterns, or without (#556).
    SetPatterns(bool),
    /// Ask the `updates` operation whether a newer release exists.
    CheckForUpdates,
    /// The agents' command was put on the clipboard: say so.
    CopyAgentCommand,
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
    /// What this run uses in place of a saved setting.
    run: RunChoices,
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
    /// The open household's currency, or why it could not be read, as last read; `None` with no household open.
    currency: Option<Result<HouseholdCurrency, String>>,
    /// What the currency was read for: it is read again when the household or its generation moves on.
    read_for: Option<Stamp>,
}

impl SettingsModel {
    /// Puts the settings as the app has them saved, and what this run uses in their place. A change the app has not
    /// taken yet is kept.
    pub fn set(&mut self, prefs: Preferences, run: RunChoices) {
        if !self.changed {
            self.prefs = prefs;
            self.run = run;
        }
    }

    /// What this run uses in place of a saved setting.
    pub fn run(&self) -> &RunChoices {
        &self.run
    }

    /// The key of the language list's entry that is the saved language: tags are matched without regard to case, so a
    /// saved `en-GB` or `AUTO` is the entry `en-gb` or `auto`.
    pub fn language_key(&self) -> String {
        let saved = &self.prefs.language;
        self.languages()
            .into_iter()
            .map(|(tag, _)| tag)
            .find(|tag| tag.eq_ignore_ascii_case(saved.trim()))
            .unwrap_or_else(|| saved.clone())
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
                let tag = if tag.is_empty() || tag.eq_ignore_ascii_case(AUTO) { AUTO } else { tag };
                // Only a language a catalogue offers is taken; the list offers no other. Tags that differ only in case name
                // the same language.
                if language_named(tag).is_some() && !tag.eq_ignore_ascii_case(self.prefs.language.trim()) {
                    self.prefs.language = tag.to_owned();
                    self.changed = true;
                }
            }
            SettingsIntent::SetRegion(typed) => {
                let typed = typed.trim();
                let tag = if typed.is_empty() { AUTO } else { typed };
                if !region_is_readable(tag) {
                    let problem = trf(
                        "{value} is not a locale tag such as en-GB, so the region was not changed. Type auto to follow the system.",
                        &[("value", typed)],
                    );
                    // Said as well as shown: the help line under the field is no live region (rule 21).
                    self.announcements.push(problem.clone());
                    self.region_problem = Some(problem);
                    return;
                }
                self.region_problem = None;
                // `AUTO` in any case is the one setting.
                let tag = if tag.eq_ignore_ascii_case(AUTO) { AUTO } else { tag };
                if !tag.eq_ignore_ascii_case(self.prefs.region.trim()) {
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
            SettingsIntent::SetPatterns(on) => {
                if on != self.prefs.patterns {
                    self.prefs.patterns = on;
                    self.changed = true;
                    // Said, as the check box's own state is, so a screen reader hears what the charts now do (rule 21).
                    self.announcements.push(
                        if on { tr("Patterns on charts are on.") } else { tr("Patterns on charts are off.") }
                            .to_owned(),
                    );
                }
            }
            SettingsIntent::CopyAgentCommand => {
                self.announcements.push(tr("Copied the command.").to_owned());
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
        let saved = self.prefs.language.trim();
        if !out.iter().any(|(tag, _)| tag.eq_ignore_ascii_case(saved)) {
            out.push((saved.to_owned(), trf("{tag} (not installed, so English is shown)", &[("tag", saved)])));
        }
        out
    }

    /// Whether the charts draw patterns in this run: as a variable chose for the run, else as the setting is.
    pub fn patterns(&self) -> bool {
        self.run.patterns.unwrap_or(self.prefs.patterns)
    }

    /// The region this run writes numbers and dates for: the one a variable chose for the run, else the setting's, the
    /// system's for `auto`.
    pub fn region(&self) -> Region {
        Region::from_setting(self.run.region.as_deref().unwrap_or(&self.prefs.region))
    }

    /// The locale tag the system's region is, which `auto` follows.
    pub fn system_region() -> String {
        Region::system().numbers
    }

    /// A number as the region writes it, so the user sees what the setting does.
    pub fn number_example(&self) -> String {
        Format::new(&self.region(), Digits::Locale).number(1_234_567.89, 2)
    }

    /// Reads the open household's currency again when the household or its generation has moved on since it was last
    /// read (C4: read lazily, when the screen is shown).
    pub fn refresh(&mut self, shell: &ShellModel) {
        let now = stamp(shell);
        if now != self.read_for || (now.is_none() && self.currency.is_some()) {
            self.currency = Self::read_currency(shell);
            self.read_for = now;
        }
    }

    /// The open household's currency, as last read, or why it could not be read; `None` with no household open.
    pub fn currency(&self) -> Option<&Result<HouseholdCurrency, String>> {
        self.currency.as_ref()
    }

    /// Reads the open household's currency; `None` with no household open.
    fn read_currency(shell: &ShellModel) -> Option<Result<HouseholdCurrency, String>> {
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
