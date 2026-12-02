//! What the command line and the environment ask for (docs/07 §11.6).

use crate::i18n::{language_named, region_is_readable, tr, trf};
use craft::theme::ModeChoice;
use std::path::{Path, PathBuf};

/// A screen of the app. Each screen adds a variant here, and `RETIRECRAFT_START_VIEW` accepts only the ones that exist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Where the households will be listed.
    #[default]
    Start,
    /// A scenario's projection: the sample household's until households can be chosen.
    Projection,
}

impl View {
    /// Every screen that exists.
    pub const ALL: &'static [View] = &[View::Start, View::Projection];

    /// The name `RETIRECRAFT_START_VIEW` takes.
    pub fn key(self) -> &'static str {
        match self {
            View::Start => "start",
            View::Projection => "projection",
        }
    }

    /// The name the sidebar and the window's body show.
    pub fn title(self) -> &'static str {
        match self {
            View::Start => tr("Start"),
            View::Projection => tr("Projection"),
        }
    }

    /// The screen a key names.
    pub fn from_key(key: &str) -> Option<View> {
        View::ALL.iter().copied().find(|view| view.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// What this run was asked to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launch {
    /// Render the window to this PNG and quit (`--screenshot`).
    pub screenshot: Option<PathBuf>,
    /// The mode to show instead of the saved one (`RETIRECRAFT_THEME`).
    pub mode: Option<ModeChoice>,
    /// The language to show instead of the saved one (`RETIRECRAFT_LANG`).
    pub language: Option<String>,
    /// The region to write numbers and dates for, instead of the saved one (`RETIRECRAFT_REGION`).
    pub region: Option<String>,
    /// The screen to open on (`RETIRECRAFT_START_VIEW`).
    pub view: View,
}

/// A request the app refuses, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// An argument that is not an option of the app.
    UnknownOption(String),
    /// An option that needs a value.
    MissingValue(String),
    /// A `RETIRECRAFT_THEME` that is not `light` or `dark`.
    UnknownTheme(String),
    /// A `RETIRECRAFT_START_VIEW` that names no screen.
    UnknownView(String),
    /// A `RETIRECRAFT_LANG` that no catalogue offers.
    UnknownLanguage(String),
    /// A `RETIRECRAFT_REGION` that is not a locale tag.
    UnknownRegion(String),
    /// A `--screenshot` file that is not a `.png`.
    NotPng(String),
}

impl LaunchError {
    /// The message for the person who started the app.
    pub fn message(&self) -> String {
        match self {
            LaunchError::UnknownOption(option) => trf(
                "Unknown option {option}. The only option is --screenshot FILE, which saves a picture of the window.",
                &[("option", option)],
            ),
            LaunchError::MissingValue(option) => trf("The option {option} needs a value.", &[("option", option)]),
            LaunchError::UnknownTheme(value) => {
                trf("RETIRECRAFT_THEME is {value}, but it must be light or dark.", &[("value", value)])
            }
            LaunchError::UnknownLanguage(value) => trf(
                "RETIRECRAFT_LANG is {value}, but no translation for it is installed. Use auto, or a language that is.",
                &[("value", value)],
            ),
            LaunchError::UnknownRegion(value) => trf(
                "RETIRECRAFT_REGION is {value}, but it is not a locale tag such as de-DE. Use auto, or a tag.",
                &[("value", value)],
            ),
            LaunchError::NotPng(path) => {
                trf("The picture must be saved as a .png file, but the file is {path}.", &[("path", path)])
            }
            LaunchError::UnknownView(value) => {
                let known: Vec<&str> = View::ALL.iter().map(|view| view.key()).collect();
                trf(
                    "RETIRECRAFT_START_VIEW is {value}, but the screens are: {known}.",
                    &[("value", value), ("known", &known.join(", "))],
                )
            }
        }
    }
}

/// Reads the arguments (without the program name) and the environment, `env` being the lookup of a variable.
///
/// # Errors
/// An option or a variable the app does not take, a language or region it cannot read, or a picture that is not a `.png`.
pub fn parse(
    args: impl IntoIterator<Item = String>,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Launch, LaunchError> {
    let var = |name: &str| env(name).map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());
    let mut launch =
        Launch { language: var("RETIRECRAFT_LANG"), region: var("RETIRECRAFT_REGION"), ..Launch::default() };
    if let Some(language) = &launch.language {
        language_named(language).ok_or_else(|| LaunchError::UnknownLanguage(language.clone()))?;
    }
    if let Some(region) = &launch.region {
        region_is_readable(region).then_some(()).ok_or_else(|| LaunchError::UnknownRegion(region.clone()))?;
    }
    if let Some(theme) = var("RETIRECRAFT_THEME") {
        launch.mode = Some(crate::settings::mode_of(&theme).ok_or(LaunchError::UnknownTheme(theme))?);
    }
    if let Some(view) = var("RETIRECRAFT_START_VIEW") {
        launch.view = View::from_key(&view).ok_or(LaunchError::UnknownView(view))?;
    }
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--screenshot" => {
                // A value that starts with `-` is the next option, not a file: nothing is written for it.
                let path = args.next().filter(|path| !path.starts_with('-')).ok_or(LaunchError::MissingValue(arg))?;
                if !Path::new(&path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) {
                    return Err(LaunchError::NotPng(path));
                }
                launch.screenshot = Some(PathBuf::from(path));
            }
            _ => return Err(LaunchError::UnknownOption(arg)),
        }
    }
    Ok(launch)
}
