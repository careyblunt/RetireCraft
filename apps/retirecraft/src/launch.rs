//! What the command line and the environment ask for (docs/07 §11.6).

use crate::i18n::{language_named, region_is_readable, trf};
use crate::script::Form;
use craft::theme::ModeChoice;
use retirecraft_ops::sample::{SAMPLES, sample};
use retirecraft_ui::packs::offered;
use std::path::{Path, PathBuf};

/// A view of the app: the shell's, whose keys `RETIRECRAFT_START_VIEW` takes (docs/07 §11.6).
pub use retirecraft_ui::shell::View;

/// What this run was asked to do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launch {
    /// Render the window to this PNG and quit (`--screenshot`).
    pub screenshot: Option<PathBuf>,
    /// The mode to show instead of the saved one (`RETIRECRAFT_THEME`).
    pub mode: Option<ModeChoice>,
    /// Whether the charts draw fill patterns, instead of the saved setting (`RETIRECRAFT_PATTERNS`, #556).
    pub patterns: Option<bool>,
    /// The language to show instead of the saved one (`RETIRECRAFT_LANG`).
    pub language: Option<String>,
    /// The region to write numbers and dates for, instead of the saved one (`RETIRECRAFT_REGION`).
    pub region: Option<String>,
    /// The screen to open on (`RETIRECRAFT_START_VIEW`).
    pub view: View,
    /// The id of the built-in sample to draw instead of the flat one (`RETIRECRAFT_SAMPLE`).
    pub sample: Option<String>,
    /// Whether what-if mode is turned on (`RETIRECRAFT_WHAT_IF`).
    pub what_if: bool,
    /// Whether the warnings panel is opened (`RETIRECRAFT_WARNINGS`).
    pub warnings: bool,
    /// The form to open, on its own view (`RETIRECRAFT_FORM`).
    pub form: Option<Form>,
    /// The name of the section, or control, to scroll to the top of the screen (`RETIRECRAFT_SCROLL_TO`).
    pub scroll_to: Option<String>,
    /// Whether the folded sections of the screen are opened (`RETIRECRAFT_FOLDS`).
    pub folds: bool,
    /// Where households are read from and saved to.
    pub data: DataFolder,
}

/// Where the window reads and saves households (docs/07 §8.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DataFolder {
    /// None: households are held in memory only. A `Launch` made in code has none, and so does screenshot mode unless
    /// `--data-dir` or `RETIRECRAFT_SCREENSHOT_DATA_DIR` names one, so that a picture never shows the user's own
    /// households: it never reads `RETIRECRAFT_DATA_DIR`, which the command-line tool reads too.
    #[default]
    None,
    /// The data root: the folder given (`--data-dir`, else `RETIRECRAFT_DATA_DIR`; in screenshot mode `--data-dir`,
    /// else `RETIRECRAFT_SCREENSHOT_DATA_DIR`), else the one the operations find, `RetireCraft` in Documents.
    Root(Option<PathBuf>),
}

impl Launch {
    /// Whether the run opens a household: on a view other than Start, for a named sample, or for what-if mode, which
    /// works on one.
    pub fn opens_household(&self) -> bool {
        self.view != View::Start || self.sample.is_some() || self.what_if
    }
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
    /// A `RETIRECRAFT_SAMPLE` that is not the id of a sample this build's window offers: one of its registry, of a
    /// pack the window offers (#164).
    UnknownSample(String),
    /// A `RETIRECRAFT_LANG` that no catalogue offers.
    UnknownLanguage(String),
    /// A `RETIRECRAFT_REGION` that is not a locale tag.
    UnknownRegion(String),
    /// A `--screenshot` file that is not a `.png`.
    NotPng(String),
    /// A `RETIRECRAFT_WHAT_IF` that is not `on` or `off`.
    UnknownWhatIf(String),
    /// A `RETIRECRAFT_PATTERNS` that is not `on` or `off`.
    UnknownPatterns(String),
    /// A `RETIRECRAFT_WARNINGS` that is not `open` or `closed`.
    UnknownWarnings(String),
    /// A `RETIRECRAFT_FORM` that names no form.
    UnknownForm(String),
    /// A `RETIRECRAFT_FOLDS` that is not `open` or `closed`.
    UnknownFolds(String),
    /// A variable that only screenshot mode takes, set for a run with no `--screenshot`: it would press buttons in the
    /// user's own window.
    NeedsScreenshot(String),
    /// A `RETIRECRAFT_FORM` on another view than the `RETIRECRAFT_START_VIEW` asked for: the form and the view it is on.
    FormElsewhere(String, View),
}

impl LaunchError {
    /// The message for the person who started the app.
    pub fn message(&self) -> String {
        match self {
            LaunchError::UnknownOption(option) => trf(
                "Unknown option {option}. The options are --screenshot FILE, which saves a picture of the window, and --data-dir FOLDER, which chooses the folder households are kept in.",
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
            LaunchError::UnknownSample(value) => {
                let known: Vec<&str> =
                    SAMPLES.iter().filter(|sample| offered(sample.pack)).map(|sample| sample.id).collect();
                trf(
                    "RETIRECRAFT_SAMPLE is {value}, but the samples are: {known}.",
                    &[("value", value), ("known", &known.join(", "))],
                )
            }
            LaunchError::UnknownWhatIf(value) => {
                trf("RETIRECRAFT_WHAT_IF is {value}, but it must be on or off.", &[("value", value)])
            }
            LaunchError::UnknownPatterns(value) => {
                trf("RETIRECRAFT_PATTERNS is {value}, but it must be on or off.", &[("value", value)])
            }
            LaunchError::UnknownWarnings(value) => {
                trf("RETIRECRAFT_WARNINGS is {value}, but it must be open or closed.", &[("value", value)])
            }
            LaunchError::UnknownFolds(value) => {
                trf("RETIRECRAFT_FOLDS is {value}, but it must be open or closed.", &[("value", value)])
            }
            LaunchError::UnknownForm(value) => {
                let known: Vec<&str> = Form::ALL.iter().map(|form| form.key()).collect();
                trf(
                    "RETIRECRAFT_FORM is {value}, but the forms are: {known}.",
                    &[("value", value), ("known", &known.join(", "))],
                )
            }
            LaunchError::NeedsScreenshot(name) => trf(
                "{name} is only for screenshot mode: it presses buttons and scrolls the window before the picture. Start the app with --screenshot FILE, or unset {name}.",
                &[("name", name)],
            ),
            LaunchError::FormElsewhere(form, view) => trf(
                "RETIRECRAFT_FORM is {form}, which is on the {view} screen, but RETIRECRAFT_START_VIEW asks for another. Leave RETIRECRAFT_START_VIEW out, or set it to {key}.",
                &[("form", form), ("view", view.title()), ("key", view.key())],
            ),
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
    if let Some(value) = var("RETIRECRAFT_PATTERNS") {
        launch.patterns = Some(switch(&value, "on", "off").ok_or(LaunchError::UnknownPatterns(value))?);
    }
    if let Some(view) = var("RETIRECRAFT_START_VIEW") {
        launch.view = View::from_key(&view).ok_or(LaunchError::UnknownView(view))?;
    }
    if let Some(id) = var("RETIRECRAFT_SAMPLE") {
        sample(&id).filter(|found| offered(found.pack)).ok_or_else(|| LaunchError::UnknownSample(id.clone()))?;
        launch.sample = Some(id);
    }
    if let Some(value) = var("RETIRECRAFT_WHAT_IF") {
        launch.what_if = switch(&value, "on", "off").ok_or(LaunchError::UnknownWhatIf(value))?;
    }
    if let Some(value) = var("RETIRECRAFT_WARNINGS") {
        launch.warnings = switch(&value, "open", "closed").ok_or(LaunchError::UnknownWarnings(value))?;
    }
    if let Some(key) = var("RETIRECRAFT_FORM") {
        let form = Form::from_key(&key).ok_or_else(|| LaunchError::UnknownForm(key.clone()))?;
        // The form chooses its view; a view chosen apart must be the same one.
        if var("RETIRECRAFT_START_VIEW").is_some() && launch.view != form.view() {
            return Err(LaunchError::FormElsewhere(key, form.view()));
        }
        launch.view = form.view();
        launch.form = Some(form);
    }
    if let Some(value) = var("RETIRECRAFT_FOLDS") {
        launch.folds = switch(&value, "open", "closed").ok_or(LaunchError::UnknownFolds(value))?;
    }
    launch.scroll_to = var("RETIRECRAFT_SCROLL_TO");
    let mut args = args.into_iter();
    let mut flag_dir = None;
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
            "--data-dir" => {
                let dir = args
                    .next()
                    .filter(|dir| !dir.starts_with('-') && !dir.trim().is_empty())
                    .ok_or(LaunchError::MissingValue(arg))?;
                flag_dir = Some(PathBuf::from(dir));
            }
            _ => return Err(LaunchError::UnknownOption(arg)),
        }
    }
    // The folder given on the command line comes first, as the command-line tool takes it (docs/07 §8.1). A picture
    // reads only a folder named for it, never `RETIRECRAFT_DATA_DIR`, which the command-line tool reads too.
    launch.data = if launch.screenshot.is_some() {
        flag_dir
            .or_else(|| var("RETIRECRAFT_SCREENSHOT_DATA_DIR").map(PathBuf::from))
            .map_or(DataFolder::None, |dir| DataFolder::Root(Some(dir)))
    } else {
        DataFolder::Root(flag_dir.or_else(|| var("RETIRECRAFT_DATA_DIR").map(PathBuf::from)))
    };
    // These drive the window by themselves, so they act only before a picture, never in the user's own window.
    if launch.screenshot.is_none() {
        let scripted = [
            "RETIRECRAFT_WHAT_IF",
            "RETIRECRAFT_WARNINGS",
            "RETIRECRAFT_FORM",
            "RETIRECRAFT_FOLDS",
            "RETIRECRAFT_SCROLL_TO",
        ];
        if let Some(name) = scripted.into_iter().find(|name| var(name).is_some()) {
            return Err(LaunchError::NeedsScreenshot(name.to_owned()));
        }
    }
    Ok(launch)
}

/// `Some(true)` for `on`, `Some(false)` for `off`, in any case; `None` for anything else.
fn switch(value: &str, on: &str, off: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case(on) {
        Some(true)
    } else if value.eq_ignore_ascii_case(off) {
        Some(false)
    } else {
        None
    }
}
