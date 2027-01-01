//! Times `what_if` from a held edit of the pack to the redrawn chart (docs/07 §14.7, #35).
//!
//! `what_if` is an operation (#114; `retirecraft-ops`' `what_if_ops` bench times it), and the screen projects through
//! it when the shell holds what-if edits. This bench times what the screen does when an edit of the pack is held:
//! [`ProjectionScreen::rerun`] starts `what_if` with the edit (the deterministic path and 1,000 Monte Carlo paths)
//! through the registry on a thread of its own, and one frame then draws the screen: the fan chart, its key, the
//! table and the figures. The frame is drawn headless in craft's test fixture, so it covers laying the screen out
//! and building every shape and the accessibility tree. It does not cover tessellating the shapes or the GPU. Run it through `cargo xtask bench`.

#[path = "../../ops/benches/harness/mod.rs"]
mod harness;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use craft::egui::vec2;
use craft::ui::testing::Fixture;
use harness::Measure;
use retirecraft_ops::Session;
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::i18n::set_lang;
use serde_json::json;

/// The what-if edit that sets the pack's tax rate: the route a held edit of the pack takes in the shell.
fn rate_edit(scenario: &str, pack: &serde_json::Value, rate: f64) -> serde_json::Value {
    let mut pack = pack.clone();
    if let Some(fields) = pack.as_object_mut() {
        fields.insert("rate".to_owned(), json!(rate));
    }
    json!({ "op": "set_scenario_pack", "args": { "scenario": scenario, "pack": pack } })
}

const TEXT: &str = include_str!("../../../fixtures/households/bench-60.yaml");

fn main() -> Result<(), Box<dyn Error>> {
    set_lang(craft::i18n::Lang::EN);
    let household = retirecraft_store::format::decode(TEXT, std::path::Path::new("bench-60.yaml"))?.household;
    let (id, scenario) = (household.id.clone(), household.scenarios.first().map(|s| s.id.clone()).unwrap_or_default());
    let session = Session::without_store();
    session.hold(household)?;
    // The screen's first run is not timed.
    let mut screen = ProjectionScreen::new(session, id, scenario.clone());
    screen.wait();
    let pack = screen.output().map(|o| o.scenario_pack.clone()).unwrap_or_default();
    let screen = Rc::new(RefCell::new(screen));
    let shown = screen.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.window(vec2(1000.0, 1400.0)).idle(4);
    if screen.borrow().output().is_none() {
        return Err("the projection screen has no result to draw".into());
    }

    // One frame of the finished screen: what the redraw costs on its own.
    Measure { name: "redraw_frame", target_ms: None, warmup: 5, reps: 50 }.run(|_| {
        fixture.frame(Vec::new());
        Ok::<_, String>(())
    })?;
    // An edit to the single path redrawn. The Monte Carlo run it starts is let finish before the next edit, outside the
    // time, so it does not compete with the frame.
    Measure { name: "what_if", target_ms: Some(100.0), warmup: 5, reps: 50 }.run_after(
        |_| screen.borrow_mut().wait(),
        |i| {
            screen.borrow_mut().rerun(Some(vec![rate_edit(&scenario, &pack, 0.15 + f64::from(i % 20) / 100.0)]));
            fixture.frame(Vec::new());
            match screen.borrow().output() {
                Some(output) if output.monte_carlo.is_none() => Ok(()),
                _ => Err("the edit did not draw its single path alone".to_owned()),
            }
        },
    )?;
    // The same edit, on to the frame that draws the fan.
    Measure { name: "what_if, until the fan lands", target_ms: None, warmup: 2, reps: 20 }.run(|i| {
        screen.borrow_mut().rerun(Some(vec![rate_edit(&scenario, &pack, 0.15 + f64::from(i % 20) / 100.0)]));
        screen.borrow_mut().wait();
        fixture.frame(Vec::new());
        match screen.borrow().output() {
            Some(output) if output.monte_carlo.is_some() => Ok(()),
            _ => Err("the edited run did not draw its fan".to_owned()),
        }
    })?;
    Ok(())
}
