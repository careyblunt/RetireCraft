//! Closing the window asks about unsaved households first (#417). The `ViewportCommand::Close` that ends the window
//! is not run here: only the app's decision and the frame that follows an answer are.

use crate::region_guard;
use craft::egui::vec2;
use craft::ui::shell::app::ShellApp as _;
use craft::ui::shell::embed::CloseDecision;
use craft::ui::testing::Fixture;
use retirecraft::app::App;
use retirecraft::launch::{DataFolder, Launch};
use retirecraft::settings::open;
use retirecraft_ops::sample;
use retirecraft_store::Store;
use retirecraft_ui::shell::model::OpenAnswer;
use retirecraft_ui::shell::{Intent, Source, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn a_window_with_an_unsaved_household_holds_until_the_answer_and_then_closes() {
    let _region = region_guard();
    let dir = tempfile::tempdir().expect("a data folder");
    let mut household = sample::household().expect("the sample");
    household.id = "first".to_owned();
    Store::new(dir.path()).save(&household, None).expect("stored");

    let (store, report) = open(false);
    let launch = Launch {
        language: Some("en-GB".to_owned()),
        region: Some("en-GB".to_owned()),
        data: DataFolder::Root(Some(dir.path().to_path_buf())),
        ..Launch::default()
    };
    let app = App::new(store, &report, &launch);
    let (root, host) = (app.root(), app.host());
    let app = Rc::new(RefCell::new(app));
    let shown = app.clone();
    let mut fixture = Fixture::new(move |ui| {
        let mut app = shown.borrow_mut();
        app.logic(ui.ctx());
        app.ui(ui);
    });
    fixture.root(root).host(host).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(2);

    assert_eq!(app.borrow_mut().close_requested(), CloseDecision::Close, "nothing is unsaved: it closes at once");
    {
        let mut app = app.borrow_mut();
        let model = &mut app.shell().model;
        model.apply(Intent::Open(Source::Stored("first".to_owned())));
        let edit = json!({ "household": "first", "id": sample::SCENARIO, "name": "Changed" });
        assert!(model.command(retirecraft_ops::scenarios::RENAME_SCENARIO, edit).is_ok());
    }
    assert_eq!(app.borrow_mut().close_requested(), CloseDecision::Hold, "an unsaved change holds the window");
    app.borrow_mut().shell().model.apply(Intent::AnswerClose(OpenAnswer::DontSave));
    fixture.idle(1);
    assert_eq!(app.borrow_mut().close_requested(), CloseDecision::Close, "the answer lets it close");
    assert_eq!(app.borrow_mut().close_requested(), CloseDecision::Hold, "and is used up: the next close asks again");
}
