//! The app's accent (#359): the theme the window draws with derives its accent from the app's seed, in light and dark.

use crate::region_guard;
use craft::egui::vec2;
use craft::theme::{ModeChoice, Tokens};
use craft::ui::runtime::env::Env;
use craft::ui::shell::app::ShellApp as _;
use craft::ui::testing::Fixture;
use retirecraft::app::{ACCENT, App};
use retirecraft::launch::Launch;
use retirecraft::settings::open;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The tokens the window draws with in `mode`, as the running app resolves them; `None` if it drew no frame.
fn tokens(mode: ModeChoice) -> Option<Arc<Tokens>> {
    let (store, report) = open(false);
    let launch = Launch { mode: Some(mode), ..Launch::default() };
    let mut app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let seen: Rc<RefCell<Option<Arc<Tokens>>>> = Rc::default();
    let into = seen.clone();
    let mut fixture = Fixture::new(move |ui| {
        *into.borrow_mut() = Some(Env::of(ui).tokens.tokens().clone());
        app.ui(ui);
    });
    fixture.root(root).host(host).window(vec2(1280.0, 720.0)).idle(2);
    seen.borrow().clone()
}

/// The distance between two OKLCH hues, in degrees.
fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The accent fill, accent text and focus line keep the seed's hue in both modes: the window takes the app's accent,
/// not the theme's own, and dark mode derives its accent from the same seed.
#[test]
fn the_window_s_accent_has_the_app_s_hue_in_light_and_dark() {
    let _region = region_guard();
    let seed = ACCENT.to_oklch().h;
    for mode in [ModeChoice::Light, ModeChoice::Dark] {
        let tokens = tokens(mode).expect("the window draws a frame");
        let accent = &tokens.color.accent;
        for (name, colour) in
            [("accent.solid", accent.solid), ("accent.text", accent.text), ("line.focus", tokens.color.line.focus)]
        {
            let hue = colour.to_oklch().h;
            assert!(
                hue_distance(hue, seed) < 20.0,
                "{mode:?} {name} {} has hue {hue:.0}, the seed {seed:.0}",
                colour.to_hex()
            );
        }
    }
}
