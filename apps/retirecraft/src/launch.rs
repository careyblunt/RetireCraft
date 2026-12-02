//! What the command line and the environment ask for (docs/07 §11.6).

use crate::i18n::{tr, trf};
use craft::theme::ModeChoice;
use std::path::PathBuf;

/// A screen of the app. Only the start view exists in M0; each later screen adds a variant here, and
/// `RETIRECRAFT_START_VIEW` accepts only the ones that exist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Where the households will be listed.
    #[default]
    Start,
}

impl View {
    /// Every screen that exists.
    pub const ALL: &'static [View] = &[View::Start];

    /// The name `RETIRECRAFT_START_VIEW` takes.
    pub fn key(self) -> &'static str {
        match self {
            View::Start => "start",
        }
    }

    /// The name the sidebar and the window's body show.
    pub fn title(self) -> &'static str {
        match self {
            View::Start => tr("Start"),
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
/// An option or a variable the app does not take.
pub fn parse(
    args: impl IntoIterator<Item = String>,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Launch, LaunchError> {
    let var = |name: &str| env(name).map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());
    let mut launch =
        Launch { language: var("RETIRECRAFT_LANG"), region: var("RETIRECRAFT_REGION"), ..Launch::default() };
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
                let path = args.next().ok_or(LaunchError::MissingValue(arg))?;
                launch.screenshot = Some(PathBuf::from(path));
            }
            _ => return Err(LaunchError::UnknownOption(arg)),
        }
    }
    Ok(launch)
}
