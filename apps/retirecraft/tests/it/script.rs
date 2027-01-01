//! What a screenshot run asks the window to do before its picture (docs/07 §11.6, #309): each is done, and what was
//! not is said, not drawn as a picture of something else (AGENTS.md rule 15).

use crate::{RUN_TIMEOUT, region_guard, wait_until};
use craft::egui::vec2;
use craft::ui::shell::app::ShellApp as _;
use craft::ui::testing::Fixture;
use retirecraft::app::App;
use retirecraft::launch::{Launch, View};
use retirecraft::script::Form;
use retirecraft::settings::open;
use retirecraft_ui::shell::key_overrides;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The window size of screenshot mode.
const WINDOW: [f32; 2] = [1280.0, 720.0];

/// The window of `launch`, run until its script ends; how it ended, and the window.
fn scripted(launch: Launch) -> (Option<Result<(), String>>, Fixture) {
    let (store, report) = open(false);
    let launch = Launch { language: Some("en-GB".to_owned()), region: Some("en-GB".to_owned()), ..launch };
    let app = App::new(store, &report, &launch).script_settle(Duration::from_millis(200));
    let (root, host) = (app.root(), app.host());
    let app = Rc::new(RefCell::new(app));
    let shown = app.clone();
    let mut fixture = Fixture::new(move |ui| {
        let mut app = shown.borrow_mut();
        app.logic(ui.ctx());
        app.ui(ui);
    });
    fixture.root(root).host(host).overrides(key_overrides()).window(vec2(WINDOW[0], WINDOW[1]));
    wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        app.borrow().script_outcome().is_some()
    });
    let outcome = app.borrow().script_outcome().cloned();
    (outcome, fixture)
}

fn sample(id: &str) -> Launch {
    Launch { sample: Some(id.to_owned()), ..Launch::default() }
}

/// Whether a node of the window's tree is named `name`.
fn has(window: &Fixture, name: &str) -> bool {
    window.tree().update().nodes.iter().any(|(_, node)| node.label() == Some(name))
}

#[test]
fn every_form_opens_on_a_sample_and_its_controls_are_in_the_tree() {
    let _region = region_guard();
    for form in Form::ALL {
        let mut refusals = Vec::new();
        let opened = ["uk-england-couple", "uk-scotland-single"].iter().any(|id| {
            let (outcome, window) = scripted(Launch { form: Some(form), view: form.view(), ..sample(id) });
            match outcome {
                Some(Ok(())) => has(&window, form.submit()),
                other => {
                    refusals.push(format!("{id}: {other:?}"));
                    false
                }
            }
        });
        assert!(opened, "{} opens on a sample: {refusals:?}", form.key());
    }
}

#[test]
fn the_new_effect_task_adds_an_event_first_when_there_is_none() {
    let _region = region_guard();
    let (outcome, window) =
        scripted(Launch { form: Some(Form::Effect), view: View::Events, ..sample("uk-england-couple") });
    assert_eq!(outcome, Some(Ok(())));
    assert!(
        has(&window, "Save the changes") && has(&window, "What it does") && has(&window, "Remove effect 1"),
        "the task is open on the event added, with a new effect in what is typed"
    );
}

#[test]
fn the_shared_event_task_adds_a_shared_event_first_when_there_is_none() {
    let _region = region_guard();
    let (outcome, window) =
        scripted(Launch { form: Some(Form::Override), view: View::Events, ..sample("uk-england-couple") });
    assert_eq!(outcome, Some(Ok(())));
    assert!(
        has(&window, "Save the changes")
            && has(&window, "Happens in this plan")
            && has(&window, "Make this plan's own"),
        "the task is open on the shared event added"
    );
}

#[test]
fn what_if_and_the_warnings_panel_are_turned_on_as_their_controls_turn_them_on() {
    let _region = region_guard();
    let launch = Launch { what_if: true, warnings: true, view: View::Overview, ..sample("uk-england-couple") };
    let (outcome, window) = scripted(launch);
    assert_eq!(outcome, Some(Ok(())));
    let banner = window
        .tree()
        .update()
        .nodes
        .iter()
        .any(|(_, node)| node.label().is_some_and(|label| label.starts_with("What-if: not saved")));
    assert!(banner, "the what-if banner is shown");
    assert!(has(&window, "Close warnings"), "the warnings panel is open");
}

/// Whether the window has a disclosure, closed or open as `open` says, whose name starts with `name`.
fn fold(window: &Fixture, name: &str, open: bool) -> bool {
    window.tree().update().nodes.iter().any(|(_, node)| {
        node.role() == craft::egui::accesskit::Role::Button
            && node.label().is_some_and(|label| label.starts_with(name))
            && node.is_expanded() == Some(open)
    })
}

#[test]
fn the_folded_sections_are_opened_for_a_picture_that_asks_and_left_closed_for_one_that_does_not() {
    let _region = region_guard();
    let launch =
        Launch { view: View::Overview, scroll_to: Some("Top warnings".to_owned()), ..sample("uk-england-couple") };
    let (outcome, closed) = scripted(launch.clone());
    assert_eq!(outcome, Some(Ok(())));
    assert!(fold(&closed, "Assumptions used", false), "without RETIRECRAFT_FOLDS the sections stay closed");
    let (outcome, opened) = scripted(Launch { folds: true, ..launch.clone() });
    assert_eq!(outcome, Some(Ok(())));
    assert!(fold(&opened, "Assumptions used", true), "Assumptions used is opened for the picture");
    // The page is longer than the window, so what is read is what is in view: each fold is read where it is scrolled to.
    let launch = Launch { scroll_to: Some("Paths still paying".to_owned()), ..launch };
    let (outcome, figures) = scripted(Launch { folds: true, ..launch });
    assert_eq!(outcome, Some(Ok(())));
    assert!(fold(&figures, "Figures used", true), "Figures used is opened for the picture");
    let shows = |window: &Fixture, prefix: &str| {
        window.tree().update().nodes.iter().any(|(_, n)| n.label().is_some_and(|l| l.starts_with(prefix)))
    };
    assert!(shows(&opened, "Inflation: ") && shows(&figures, "Tax year "), "and what they hold is drawn");
}

#[test]
fn a_screen_with_a_date_field_and_no_folded_section_presses_nothing_and_says_so() {
    let _region = region_guard();
    // The task "Add or change an event", on a new event, has its dates' choices, which open and close too, but no
    // folded section: they are not pressed. (Accounts has had one since #430 folded a workplace pension's relief method under "Advanced",
    // Home and debts since #432 folded a property's technical questions and its later rates, and the Events hub since
    // #510 folds "About this chart" under its table.)
    let launch = Launch { view: View::Events, form: Some(Form::Event), folds: true, ..sample("uk-england-couple") };
    let (outcome, window) = scripted(launch);
    assert!(
        matches!(&outcome, Some(Err(message)) if message.contains("no folded section")),
        "the run ends with the reason: {outcome:?}"
    );
    let tree = window.tree();
    let opening: Vec<_> = tree.keys().into_iter().filter(|key| tree.expanded_of(*key).is_some()).collect();
    assert!(!opening.is_empty(), "the screen has a control that opens, which the script must leave alone");
    assert!(opening.iter().all(|key| tree.expanded_of(*key) == Some(false)), "nothing was opened");
}

#[test]
fn a_section_below_the_fold_is_scrolled_into_view() {
    let _region = region_guard();
    // The bottom of the event task, once an event and a new effect fill it, is below the fold of a 1280×720 window.
    let wanted = "Note";
    let launch = Launch { form: Some(Form::Effect), view: View::Events, ..sample("uk-england-couple") };
    let (_, before) = scripted(launch.clone());
    let below = before.by_label(wanted).map(|target| target.rect.top());
    assert!(below.is_some_and(|top| top > WINDOW[1]), "it starts below the fold: {below:?}");
    let (outcome, after) = scripted(Launch { scroll_to: Some(wanted.to_owned()), ..launch });
    assert_eq!(outcome, Some(Ok(())));
    let top = after.by_label(wanted).map(|target| target.rect.top());
    assert!(top.is_some_and(|top| (0.0..WINDOW[1]).contains(&top)), "it is in the window: {top:?}");
}

#[test]
fn a_section_or_a_form_that_is_not_there_ends_the_run_with_its_name() {
    let _region = region_guard();
    let launch =
        Launch { scroll_to: Some("No such section".to_owned()), view: View::Overview, ..sample("uk-england-couple") };
    let (outcome, _) = scripted(launch);
    assert!(matches!(&outcome, Some(Err(message)) if message.contains("No such section")), "{outcome:?}");
    // A couple fills the household, so the "Change the household" task offers no new person to choose.
    let launch = Launch { form: Some(Form::Person), view: View::Start, ..sample("uk-england-couple") };
    let (outcome, _) = scripted(launch);
    assert!(matches!(&outcome, Some(Err(message)) if message.contains("new-person")), "{outcome:?}");
}

/// A page that scrolls, with a list below its fold that scrolls on its own and draws every row: the target, a row the
/// list shows, is inside the list's region but outside the window until the page has scrolled too.
#[test]
fn a_section_inside_a_region_below_the_fold_is_brought_into_the_window_not_only_into_its_region() {
    use craft::egui::ScrollArea;
    use craft::ui::contract::{Props as _, Scroll, Show as _, ShowContainer as _};
    use craft::ui::display::Text;
    use craft::ui::layout_components::Stack;
    use craft::ui::runtime::env::RootEnv;
    use retirecraft::script::Script;
    use retirecraft_ops::Session;
    use retirecraft_ui::shell::ShellModel;
    let model = ShellModel::new(Session::without_store);
    let script =
        Rc::new(RefCell::new(Script::new(false, false, None, Some("Row 3".to_owned())).settle(Duration::ZERO)));
    let stepped = script.clone();
    let mut window = Fixture::new(move |ui| {
        stepped.borrow_mut().step(ui.ctx(), &model);
        Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
            ui.add_space(1500.0);
            // A region whose node is as tall as the list shows, with the list's rows reaching past it.
            Stack::new().label("List").show(ui, |ui, _| {
                ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    Stack::new().show(ui, |ui, _| {
                        for row in 0..40 {
                            Text::new(format!("Row {row}")).show(ui);
                        }
                    });
                });
            });
            ui.add_space(1500.0);
        });
    });
    window.root(RootEnv::new()).window(vec2(WINDOW[0], WINDOW[1]));
    wait_until(RUN_TIMEOUT, || {
        window.idle(1);
        script.borrow().outcome().is_some()
    });
    assert_eq!(script.borrow().outcome().cloned(), Some(Ok(())));
    let top = window.by_label("Row 3").map(|target| target.rect.top());
    assert!(top.is_some_and(|top| (0.0..WINDOW[1]).contains(&top)), "the row is in the window: {top:?}");
}
