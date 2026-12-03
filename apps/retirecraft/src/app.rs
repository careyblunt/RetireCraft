//! The window: a sidebar of screens, the content area and a status bar, in the craft-ui shell.

use crate::i18n::{catalogues, language_of, set_lang, set_region, tr, trf, trn};
use crate::launch::{Launch, View};
use crate::screenshot::Capture;
use crate::settings::Prefs;
use craft::behavior::placement::Defaults;
use craft::egui::{Context, Ui};
use craft::host::{AppInfo, Host};
use craft::i18n::{Direction, Lang, Region};
use craft::settings::{LoadReport, SaveStatus, SettingsStore};
use craft::theme::variant::Tone;
use craft::theme::{ModeChoice, TypeRole};
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Gap, Pad, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::env::{RootEnv, WindowKey};
use craft::ui::runtime::frame::FrameInput;
use craft::ui::shell::app::{AppSpec, ShellApp};
use craft::ui::shell::embed::CloseDecision;
use craft::ui::shell::{AppShell, Slot, SlotSize};
use retirecraft_ops::{Session, sample};
use retirecraft_ui::ProjectionScreen;
use std::sync::{Arc, PoisonError};
use std::time::Instant;

/// The window's first size and its smallest, in points.
const WINDOW: [f32; 2] = [1000.0, 640.0];
const WINDOW_MIN: [f32; 2] = [640.0, 420.0];

/// The app's name, which is a name and not a translation.
const NAME: &str = "RetireCraft";

/// The state of the window.
pub struct App {
    store: SettingsStore<Prefs>,
    /// What happened when the settings opened, said in the language in use: the window shows each (rule 15).
    notes: Vec<String>,
    /// Whether the last save of the settings failed.
    save_failed: bool,
    view: View,
    mode: ModeChoice,
    lang: Lang,
    /// The projection screen, over the sample household held in memory.
    projection: ProjectionScreen,
    /// Set in screenshot mode: takes the picture and closes the window.
    capture: Option<Capture>,
}

/// The projection screen of the flat pack's sample, held in memory: nothing is read from or written to the data folder.
/// Choosing a household of your own comes with the household operations (M2).
fn sample_projection() -> ProjectionScreen {
    let session = Session::without_store();
    // A sample that does not read is a bug the screen reports: it runs and says the household was not found.
    if let Ok(household) = sample::household() {
        let _ = session.hold(household);
    }
    ProjectionScreen::new(session, sample::ID, sample::SCENARIO)
}

impl App {
    /// The app over its settings, in the language, region and mode the run asks for, else the saved ones.
    pub fn new(store: SettingsStore<Prefs>, report: &LoadReport, launch: &Launch) -> Self {
        let prefs = store.get().clone();
        // Language and region are decided apart: neither is read from the other (docs/07 §12.1, R15).
        let lang = language_of(launch.language.as_deref().unwrap_or(&prefs.general.language));
        set_lang(lang);
        set_region(&Region::from_setting(launch.region.as_deref().unwrap_or(&prefs.general.region)));
        let mode = launch.mode.unwrap_or_else(|| prefs.appearance.mode_choice());
        App {
            store,
            notes: crate::settings::problems(report),
            save_failed: false,
            view: launch.view,
            mode,
            lang,
            projection: sample_projection(),
            capture: None,
        }
    }

    /// The root values of every frame: the theme's mode and the text direction of the language.
    pub fn root(&self) -> RootEnv {
        let direction = if catalogues().rtl(self.lang) { Direction::Rtl } else { Direction::Ltr };
        RootEnv::new().mode(self.mode).direction(direction)
    }

    /// The services the framework's own words and components read: who the app is and the catalogues in use.
    pub fn host(&self) -> Arc<Host> {
        let info = AppInfo { id: "retirecraft", name: NAME, version: env!("CARGO_PKG_VERSION") };
        Arc::new(Host::builder(info).i18n(catalogues().clone()).lang(self.lang).build())
    }

    /// The screen shown.
    pub fn view(&self) -> View {
        self.view
    }

    /// The projection screen.
    pub fn projection(&mut self) -> &mut ProjectionScreen {
        &mut self.projection
    }

    /// The sidebar: one entry for each screen that exists. Pressing one shows its screen.
    fn sidebar(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        Stack::new().pad(Pad::Control).gap(Gap::Tight).show(ui, |ui, _| {
            for view in View::ALL {
                if ToggleButton::new(view.title(), Bind::given(*view == self.view)).show(ui).clicks > 0 {
                    chosen = Some(*view);
                }
            }
        });
        if let Some(view) = chosen {
            self.view = view;
        }
    }

    /// The content area: the screen the sidebar chose.
    fn content(&mut self, ui: &mut Ui) {
        match self.view {
            View::Start => self.start(ui),
            View::Projection => {
                Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| self.projection.show(ui));
            }
        }
    }

    /// The start view says what is true: there are no households of your own yet.
    fn start(&self, ui: &mut Ui) {
        Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            Text::new(tr("Start")).role(TypeRole::Title).show(ui);
            Text::new(tr("RetireCraft is in early development and has no households of your own yet. The Projection screen shows a sample household.")).show(ui);
            Text::new(tr("There is nothing to organize yet. Households, scenarios and projections will appear here as they are built."))
                .shade(Shade::Muted)
                .show(ui);
            for note in &self.notes {
                Notice::new(Tone::Warn, note.clone()).show(ui);
            }
            if self.save_failed {
                Notice::new(Tone::Warn, tr("Your latest changes to the settings could not be saved. The app will try again.")).show(ui);
            }
        });
    }

    /// The status bar: what is true of the app now: the households of your own, and the sample while it is on screen. The
    /// scenario and tax year of docs/07 §11.1 come with households.
    fn status(&self, ui: &mut Ui) {
        Row::new().pad(Pad::Control).gap(Gap::Section).show(ui, |ui, _| {
            // The sample is not a household of your own, so the count stays at none and the sample is named apart.
            Text::new(trn(0, "{n} household", "{n} households")).show(ui);
            // Only where the sample is on screen: on another view it would name what is not shown.
            if let Some(output) =
                self.projection.output().filter(|o| o.household.sample && self.view == View::Projection)
            {
                Text::new(trf("Showing the sample: {household}", &[("household", &output.household.name)])).show(ui);
            }
            Text::new(trf("Version {version}", &[("version", env!("CARGO_PKG_VERSION"))])).shade(Shade::Muted).show(ui);
        });
    }
}

impl ShellApp for App {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.root()).host(self.host())
    }

    fn logic(&mut self, ctx: &Context) {
        if let Some(capture) = &mut self.capture {
            capture.step(ctx);
        }
    }

    fn tick(&mut self, now: Instant) -> Option<Instant> {
        let tick = self.store.tick(now);
        match tick.status {
            SaveStatus::Failed(_) => self.save_failed = true,
            SaveStatus::Saved => self.save_failed = false,
            _ => {}
        }
        tick.next_deadline
    }

    fn close_requested(&mut self) -> CloseDecision {
        // A failed save leaves the old file as it was; there is no one to ask at close, and nothing else is unsaved.
        if let Err(error) = self.store.flush() {
            eprintln!("{}", trf("Your settings could not be saved: {error}", &[("error", &error.to_string())]));
        }
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        AppShell::new(WindowKey::main())
            .window_title(tr(NAME))
            .body_label(self.view.title())
            .start(
                Slot::new("sidebar").size(SlotSize::Content).label(tr("Screens")),
                |_| None,
                |ui, _, app: &mut App| app.sidebar(ui),
            )
            .status(true, |_| None, |ui, _, app| app.status(ui))
            .body(|ui, _, app| app.content(ui))
            .show(ui, self);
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
    craft::ui::shell::app::run(spec, move |_| App { capture, ..App::new(store, &report, &launch) })
        .map_err(|e| trf("The window could not open: {error}", &[("error", &e.to_string())]))?;
    match outcome {
        Some(outcome) => {
            let ended = outcome.lock().unwrap_or_else(PoisonError::into_inner).take();
            ended.unwrap_or_else(|| Err(trf("The window closed before the picture was taken.", &[])))
        }
        None => Ok(()),
    }
}
