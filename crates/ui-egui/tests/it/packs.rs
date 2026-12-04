//! The tester build's packs (#164): without the `all-packs` feature the window offers the UK pack and not the US pack,
//! on Start and when a household is opened. The CLI and the MCP server are not limited.

use craft::egui::vec2;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, call, households, sample};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::packs::offered;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, key_overrides};
use serde_json::json;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn the_tester_build_offers_the_uk_pack_and_not_the_us_pack() {
    assert!(offered("uk"), "the UK pack is offered");
    assert!(!offered("us"), "the US pack is not");
}

#[test]
fn start_has_a_button_for_each_sample_of_an_offered_pack_and_none_for_another() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let mut window = Fixture::new({
        let mut shell = Shell::new(ShellModel::new(Session::without_store));
        move |ui| shell.show(ui)
    });
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let mut shown = 0;
    for found in sample::SAMPLES.iter().filter(|s| s.id != sample::ID) {
        let name = found.household()?.name;
        let button = window.by_label(&name).is_some();
        assert_eq!(
            button,
            offered(found.pack),
            "{} of the {} pack is on Start only if its pack is",
            found.id,
            found.pack
        );
        shown += usize::from(button);
    }
    assert!(shown > 0, "Start offers the UK samples");
    Ok(())
}

#[test]
fn a_us_household_file_is_refused_with_an_error_and_the_open_household_stays() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(dir.path()));
    let uk =
        call(&session, households::CREATE_SAMPLE, json!({ "sample": sample::UK_ENGLAND_COUPLE, "id": "uk-home" }))?;
    let us = json!({
        "id": "us-home", "name": "A US household", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, us)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));

    model.apply(Intent::Open(Source::Stored("uk-home".to_owned())));
    assert_eq!(model.household(), Some("uk-home"), "a UK household file opens: {uk}");
    model.take_toasts();

    model.apply(Intent::Open(Source::Stored("us-home".to_owned())));
    assert_eq!(model.household(), Some("uk-home"), "the US household is not opened, and the UK one stays open");
    let toasts = model.take_toasts();
    assert!(
        toasts.iter().any(|t| t.kind == ToastKind::Error && t.text.contains("us") && t.text.contains("us-home")),
        "the refusal is said, naming the pack and the household: {:?}",
        toasts.iter().map(|t| &t.text).collect::<Vec<_>>()
    );
    Ok(())
}
