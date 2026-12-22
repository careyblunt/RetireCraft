//! The window: the app shell of `retirecraft-ui` (docs/07 §11.1) in the craft-ui runtime, with the settings, the
//! language and screenshot mode around it.

use crate::i18n::{catalogues, language_of, set_lang, set_region, tr, trf};
use crate::launch::{DataFolder, Launch, View};
use crate::screenshot::Capture;
use crate::script::Script;
use crate::settings::Prefs;
use craft::behavior::placement::Defaults;
use craft::egui::{Context, Ui, ViewportId};
use craft::host::{AppInfo, Host};
use craft::i18n::{CalendarDate, DateTime, Direction, Lang, Region, TimeZone};
use craft::settings::{LoadReport, SaveStatus, SettingsError, SettingsStore, SharedSettings};
use craft::theme::{ModeChoice, Rgba};
use craft::ui::runtime::commands::CommandInput;
use craft::ui::runtime::env::RootEnv;
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::runtime::windows::{WindowAction, WindowHost};
use craft::ui::shell::app::{AppSpec, ShellApp};
use craft::ui::shell::embed::CloseDecision;
use craft::ui::tabs::TextTabLook;
use retirecraft_ops::Session;
use retirecraft_ui::chart::ChartPatterns;
use retirecraft_ui::screens::settings::{Preferences, RunChoices, Theme};
use retirecraft_ui::shell::{AccentSeed, Intent, Shell, ShellModel, Source, key_overrides};
use std::sync::{Arc, PoisonError};
use std::time::{Instant, SystemTime};

/// The window's first size and its smallest, in points: the screens fit 1280×720 (docs/07 §11.7 C7).
const WINDOW: [f32; 2] = [1280.0, 720.0];
const WINDOW_MIN: [f32; 2] = [640.0, 420.0];

/// The accent the theme derives from, the tortoise purple of the app's mark (#359): a seed over the theme in both modes,
/// whose ramp craft-theme derives per mode and fits to contrast, so every accent use follows it in light and dark.
pub const ACCENT: Rgba = Rgba::rgb(0x74, 0x09, 0xB1);

/// The look of the views' text tabs (#359): the selected tab's label semibold over an underline in the accent, a small
/// mark of the strong accent; weight, brightness and the underline each show the selection.
const TEXT_TABS: TextTabLook = TextTabLook::Accent;

/// The day screenshot mode takes as today, so that a picture is the same whenever it is taken (#470): a day of the
/// month the UK samples' plans start in.
pub const SCREENSHOT_TODAY: CalendarDate = CalendarDate { year: 2026, month: 4, day: 15 };

/// The app's name, which is a name and not a translation.
const NAME: &str = "RetireCraft";

/// The state of the window.
pub struct App {
    /// The settings, shared with the host: the framework's remembered state (a section's open state, #344) is kept in
    /// the same file, beside the app's own settings.
    store: SharedSettings<Prefs>,
    /// What happened when the settings opened, said in the language in use: Start shows each (rule 15).
    notes: Vec<String>,
    /// Whether the last save of the settings failed.
    save_failed: bool,
    /// Whether the answer to the question asked at close let the window close: the close it sends is not asked again.
    close_cleared: bool,
    mode: ModeChoice,
    /// Whether the charts draw fill patterns (#556): the setting, else what the run chose.
    patterns: bool,
    lang: Lang,
    /// What this run uses in place of a saved setting, because a variable chose it; each until the user changes it.
    run: RunChoices,
    /// The shell and its screens.
    shell: Shell,
    /// Set in screenshot mode: takes the picture and closes the window.
    capture: Option<Capture>,
    /// What the run asks the window to do first: open a form, open the folded sections, scroll to a section, and check
    /// what-if and the panel.
    script: Option<Script>,
    /// Today, read once when the app starts, which every date field's calendar opens on, rings and picks with its
    /// Today link (#470); [`SCREENSHOT_TODAY`] in screenshot mode.
    today: CalendarDate,
}

impl App {
    /// The app over its settings, in the language, region and mode the run asks for, else the saved ones. A run that
    /// asks for a view other than Start, for a sample (`RETIRECRAFT_SAMPLE`) or for what-if mode, opens that sample on
    /// the view, as screenshot mode draws one (§11.6): the flat one unless a sample is named. What-if mode and the
    /// warnings panel are asked of the shell as its controls ask; the form and the section, by the script.
    pub fn new(store: SettingsStore<Prefs>, report: &LoadReport, launch: &Launch) -> Self {
        let prefs = store.get().clone();
        let store = SharedSettings::new(store);
        // Language and region are decided apart: neither is read from the other (docs/07 §12.1, R15).
        let lang = language_of(launch.language.as_deref().unwrap_or(&prefs.general.language));
        set_lang(lang);
        set_region(&Region::from_setting(launch.region.as_deref().unwrap_or(&prefs.general.region)));
        let mode = launch.mode.unwrap_or_else(|| prefs.appearance.mode_choice());
        let patterns = launch.patterns.unwrap_or(prefs.appearance.patterns);
        // Households are read from and saved to the data folder, which Start lists (#389). A data root that can't be
        // found leaves households in memory only, and Start says why.
        let mut model = match &launch.data {
            DataFolder::None => ShellModel::new(Session::without_store),
            DataFolder::Root(dir) => {
                let dir = dir.clone();
                ShellModel::new(move || Session::open(dir.as_deref()).unwrap_or_else(|_| Session::without_store()))
            }
        };
        // A picture reads no data folder unless one is named for it, and Start says so plainly.
        if launch.screenshot.is_some() && launch.data == DataFolder::None {
            model.set_unread(tr("Screenshot mode doesn't read your households.").to_owned());
        }
        if launch.opens_household() {
            model.apply(Intent::Open(launch.sample.clone().map_or(Source::Sample, Source::Registry)));
            model.apply(Intent::Show(launch.view));
        }
        let mut shell = Shell::new(model);
        if launch.what_if {
            shell.request(Intent::SetWhatIf(true));
        }
        if launch.warnings {
            shell.request(Intent::SetPanel(true));
        }
        let scripted =
            launch.what_if || launch.warnings || launch.form.is_some() || launch.folds || launch.scroll_to.is_some();
        let script = scripted.then(|| {
            let script = Script::new(launch.what_if, launch.warnings, launch.form, launch.scroll_to.clone());
            if launch.folds { script.unfolding() } else { script }
        });
        App {
            store,
            notes: crate::settings::problems(report),
            save_failed: false,
            close_cleared: false,
            mode,
            patterns,
            lang,
            run: RunChoices {
                language: launch.language.clone(),
                region: launch.region.clone(),
                theme: launch.mode.map(Theme::of_mode),
                patterns: launch.patterns,
            },
            shell,
            capture: None,
            script,
            // Read once, through craft-i18n, whose calendar is chrono's (AGENTS.md rule 12).
            today: if launch.screenshot.is_some() {
                SCREENSHOT_TODAY
            } else {
                DateTime::from_system(SystemTime::now(), TimeZone::Local).date
            },
        }
    }

    /// The root values of every frame: the theme's mode, the app's accent (for the theme and for the rail's selected row)
    /// and look of text tabs, the text direction of the language, today, which an empty date field's calendar opens on
    /// (#470), and whether the charts draw fill patterns (#556), read here once a frame for every chart.
    pub fn root(&self) -> RootEnv {
        let direction = if catalogues().rtl(self.lang) { Direction::Rtl } else { Direction::Ltr };
        let mut root = RootEnv::new().mode(self.mode).accent(Some(ACCENT)).direction(direction).today(self.today);
        root.values.set(TEXT_TABS);
        // The same seed again for the rail, whose selected row takes a light tone of it from the theme's ramp (#375).
        // craft-libs CL-19: craft-ui keeps the seed `accent` sets private, so it is given a second time.
        root.values.set(AccentSeed(Some(ACCENT)));
        root.values.set(ChartPatterns(self.patterns));
        root
    }

    /// The services the framework's own words and components read: who the app is, the catalogues in use, and the
    /// settings, where the components keep what they remember across runs.
    pub fn host(&self) -> Arc<Host> {
        let info = AppInfo { id: "retirecraft", name: NAME, version: env!("CARGO_PKG_VERSION") };
        let settings = Arc::new(self.store.clone());
        Arc::new(Host::builder(info).i18n(catalogues().clone()).lang(self.lang).settings(settings).build())
    }

    /// The commands' input of every frame: the shell's key overrides, which leave F6 to it.
    pub fn commands() -> CommandInput {
        CommandInput::new().overrides(key_overrides())
    }

    /// The same app with another day as today: for a test, whose calendars then open on the same page whenever it runs.
    #[must_use]
    pub fn today(mut self, today: CalendarDate) -> Self {
        self.today = today;
        self
    }

    /// The view shown.
    pub fn view(&self) -> View {
        self.shell.model.view()
    }

    /// The same app with another time between the steps of its script.
    #[must_use]
    pub fn script_settle(mut self, settle: std::time::Duration) -> Self {
        self.script = self.script.map(|script| script.settle(settle));
        self
    }

    /// How the run's script ended: `None` while it runs or when the run has none, else whether it did all it was to.
    pub fn script_outcome(&self) -> Option<&Result<(), String>> {
        self.script.as_ref().and_then(Script::outcome)
    }

    /// The shell.
    pub fn shell(&mut self) -> &mut Shell {
        &mut self.shell
    }

    /// The settings as saved.
    pub fn prefs(&self) -> Prefs {
        self.store.lock().get().clone()
    }

    /// Writes every change to the settings now, the framework's remembered state with them, as closing the window does.
    ///
    /// # Errors
    /// Why the settings file could not be written.
    pub fn flush(&self) -> Result<(), SettingsError> {
        self.store.lock().flush()
    }

    /// The theme's mode in use.
    pub fn mode(&self) -> ModeChoice {
        self.mode
    }

    /// Whether the charts draw fill patterns (#556).
    pub fn patterns(&self) -> bool {
        self.patterns
    }

    /// Saves each setting the Settings screen changed, and only those, and puts it in use from the next frame, in place
    /// of what a variable chose for the run. A setting the user did not change is neither written nor put in use, so a
    /// run's own choice of it stays. Each is set on its own: the language never sets the region, nor the region the
    /// language (docs/07 §12.1, R15). Both sides are compared trimmed: the screen holds a hand-padded saved value as it is.
    fn change(&mut self, changed: Preferences) {
        let before = self.prefs();
        let mut store = self.store.lock();
        if !changed.language.trim().eq_ignore_ascii_case(before.general.language.trim()) {
            store.update(|prefs| prefs.general.language.clone_from(&changed.language));
            self.lang = language_of(&changed.language);
            set_lang(self.lang);
            self.run.language = None;
        }
        if !changed.region.trim().eq_ignore_ascii_case(before.general.region.trim()) {
            store.update(|prefs| prefs.general.region.clone_from(&changed.region));
            set_region(&Region::from_setting(&changed.region));
            self.run.region = None;
        }
        if changed.theme != Theme::from_key(&before.appearance.mode) {
            store.update(|prefs| prefs.appearance.mode = changed.theme.key().to_owned());
            self.mode = changed.theme.mode();
            self.run.theme = None;
        }
        if changed.patterns != before.appearance.patterns {
            store.update(|prefs| prefs.appearance.patterns = changed.patterns);
            self.patterns = changed.patterns;
            self.run.patterns = None;
        }
    }
}

impl ShellApp for App {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.root()).host(self.host()).commands(App::commands())
    }

    fn logic(&mut self, ctx: &Context) {
        // An answer to the question asked at close that lets the window close: close it through the close path again.
        if self.shell.model.take_close_cleared() {
            self.close_cleared = true;
            WindowHost::of(ctx).act(ViewportId::ROOT, WindowAction::Close);
        }
        if let Some(script) = &mut self.script {
            script.step(ctx, &self.shell.model);
        }
        let ready = match &self.script {
            Some(script) => script.outcome().cloned(),
            None => Some(Ok(())),
        };
        // A script comes only with a picture (`launch::parse` refuses its variables otherwise), whose capture ends the
        // run with the script's failure.
        if let Some(capture) = &mut self.capture {
            capture.step(ctx, ready);
        }
    }

    fn tick(&mut self, now: Instant) -> Option<Instant> {
        let tick = self.store.lock().tick(now);
        match tick.status {
            SaveStatus::Failed(_) => self.save_failed = true,
            SaveStatus::Saved => self.save_failed = false,
            _ => {}
        }
        tick.next_deadline
    }

    fn output(&mut self, output: FrameOutput) {
        // The shell's commands, by chord, by their control or by automation (AGENTS.md rule 14).
        self.shell.run(&output.fired);
    }

    fn close_requested(&mut self) -> CloseDecision {
        // Households with unsaved changes are asked about first: the window stays open, brought forward, while the
        // shell shows the question, and `logic` closes it once the answer allows (#417).
        // An answer that allowed the close lets one through, and is used up: a close that is refused later is asked
        // about again. A screenshot run ends by closing the window and has no one to ask.
        let cleared = std::mem::take(&mut self.close_cleared);
        if !cleared && self.capture.is_none() && !self.shell.model.ask_close() {
            return CloseDecision::Hold;
        }
        // A failed save leaves the old file as it was; there is no one to ask at close, and nothing else is unsaved.
        if let Err(error) = self.flush() {
            eprintln!("{}", trf("Your settings could not be saved: {error}", &[("error", &error.to_string())]));
        }
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        let mut notes = self.notes.clone();
        if self.save_failed {
            notes
                .push(tr("Your latest changes to the settings could not be saved. The app will try again.").to_owned());
        }
        self.shell.set_notes(notes);
        let prefs = self.prefs();
        self.shell.set_preferences(
            Preferences {
                language: prefs.general.language.clone(),
                region: prefs.general.region.clone(),
                theme: Theme::from_key(&prefs.appearance.mode),
                patterns: prefs.appearance.patterns,
            },
            self.run.clone(),
        );
        self.shell.show(ui);
        if let Some(changed) = self.shell.take_preferences() {
            self.change(changed);
        }
    }
}

/// Replaces winit's macOS app menu with one whose Quit (Cmd-Q) asks the root window to close, so the unsaved-households
/// question (#417) runs as it does for the close button (#632). The shell's close path then ends in the platform quit.
/// Does nothing on other platforms. It must run in the eframe creator, before the first frame.
fn install_app_menu(ctx: &Context) {
    let text = |english: &'static str| tr(english).to_owned();
    let options = craft::menu::LayoutOptions::new(tr(NAME)).label(&text);
    if let Err(error) = craft::menu::mac::install_app_menu_with(ctx, &options) {
        // winit's menu stays, so Cmd-Q then quits without asking: the app is still usable.
        eprintln!("{}", trf("The application menu could not be set up: {error}", &[("error", &error.to_string())]));
    }
}

/// Opens the window and runs the app until it closes. In screenshot mode it takes a picture of the window and closes it.
///
/// # Errors
/// Why the window could not open or the picture could not be made, as a message for the person who started the app.
pub fn run(launch: Launch) -> Result<(), String> {
    // A picture reads and writes none of the user's settings: it is the same on every machine.
    let (store, report) = crate::settings::open(launch.screenshot.is_none());
    let (capture, outcome) = match launch.screenshot.clone().map(Capture::new) {
        Some((capture, outcome)) => (Some(capture), Some(outcome)),
        None => (None, None),
    };
    let spec = AppSpec::new("retirecraft", tr(NAME), Defaults::new(WINDOW, WINDOW_MIN));
    craft::ui::shell::app::run(spec, move |ctx| {
        install_app_menu(ctx);
        App { capture, ..App::new(store, &report, &launch) }
    })
        .map_err(|e| trf("The window could not open: {error}", &[("error", &e.to_string())]))?;
    match outcome {
        Some(outcome) => {
            let ended = outcome.lock().unwrap_or_else(PoisonError::into_inner).take();
            ended.unwrap_or_else(|| Err(trf("The window closed before the picture was taken.", &[])))
        }
        None => Ok(()),
    }
}
