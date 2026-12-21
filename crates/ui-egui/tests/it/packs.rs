//! The window's packs (#164, #553): it offers the UK and US packs on Start and when a household is opened. A pack it
//! does not offer is left off Start and refused, which these tests check by narrowing the list. The CLI and the MCP
//! server are not limited.

use crate::QUICK_PATHS;
use craft::egui::vec2;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, call, households, sample, scenarios};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::packs::{offered, offering};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, key_overrides};
use serde_json::json;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn the_window_offers_the_uk_and_us_packs_and_not_one_ops_lacks() {
    assert!(offered("uk") && offered("us"), "both packs are offered");
    assert!(!offered("ux"), "a pack no build has is not");
    offering(&["uk"], || assert!(offered("uk") && !offered("us"), "a narrowed list offers only its packs"));
    assert!(offered("us"), "the list is put back");
}

#[test]
fn start_offers_each_sample_of_an_offered_pack_and_none_for_another() -> Got<()> {
    // Every pack offered: every sample is on Start. Then only the UK pack: the US samples are left off.
    start_lists_the_samples_of_the_offered_packs()?;
    offering(&["uk"], start_lists_the_samples_of_the_offered_packs)
}

fn start_lists_the_samples_of_the_offered_packs() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let mut window = Fixture::new({
        let mut shell = Shell::new(ShellModel::new(Session::without_store));
        move |ui| shell.show(ui)
    });
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    // The samples are the entries of Start's sample choice, read with it open.
    let choice = window.by_label("Sample").ok_or("Start shows the sample choice")?;
    window.click(&choice).idle(2);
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
    assert!(shown > 0, "Start offers the samples of an offered pack");
    Ok(())
}

#[test]
fn a_us_household_file_is_refused_with_an_error_before_any_question_and_the_open_household_stays() -> Got<()> {
    offering(&["uk", "flat"], refusal_of_a_pack_not_offered)
}

fn refusal_of_a_pack_not_offered() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(dir.path()));
    let uk =
        call(&session, households::CREATE_SAMPLE, json!({ "sample": sample::UK_ENGLAND_COUPLE, "id": "uk-home" }))?;
    // Neither its id nor its name holds the pack's code, so the message's naming of the pack is checked on its own.
    let abroad = json!({
        "id": "abroad", "name": "Ann's plan", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, abroad)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));

    model.apply(Intent::Open(Source::Stored("uk-home".to_owned())));
    assert_eq!(model.household(), Some("uk-home"), "a UK household file opens: {uk}");
    // Another scenario than the first, the what-if mode on, and its run's warnings in: the state a refusal keeps.
    let last = model.scenarios().last().map(|s| s.id.clone()).ok_or("the UK sample has scenarios")?;
    model.apply(Intent::SelectScenario(last));
    model.apply(Intent::SetWhatIf(true));
    if let Some(screen) = model.projection() {
        screen.set_paths(QUICK_PATHS);
        screen.wait();
    }
    model.poll();
    model.take_toasts();
    let before = (model.what_if(), model.scenario().map(str::to_owned), model.warning_count());
    assert!(before.0 && before.2.is_some(), "the what-if mode is on and its run's warnings are in: {before:?}");

    let refused = |model: &mut ShellModel| {
        let toasts = model.take_toasts();
        toasts.iter().any(|t| t.kind == ToastKind::Error && t.text.contains("US pack") && t.text.contains("Ann's plan"))
    };
    model.apply(Intent::Open(Source::Stored("abroad".to_owned())));
    assert_eq!(model.household(), Some("uk-home"), "the US household is not opened, and the UK one stays open");
    assert!(refused(&mut model), "the refusal is said, naming the pack and the household");
    let after = (model.what_if(), model.scenario().map(str::to_owned), model.warning_count());
    assert_eq!(after, before, "the what-if mode, the scenario and the warnings are as they were");

    // With unsaved changes, the refusal comes before the question: nothing asks to save for an open that can't happen.
    model.apply(Intent::SetWhatIf(false));
    let renamed = model.command(
        scenarios::RENAME_SCENARIO,
        json!({ "household": "uk-home", "id": model.scenario().unwrap_or_default(), "name": "Renamed" }),
    );
    assert!(renamed.is_ok() && model.unsaved(), "{renamed:?}");
    model.apply(Intent::Open(Source::Stored("abroad".to_owned())));
    assert!(model.pending().is_none(), "no unsaved-changes question for a household that will not open");
    assert!(refused(&mut model), "the refusal is said at once");
    assert_eq!((model.household(), model.unsaved()), (Some("uk-home"), true));
    Ok(())
}

#[test]
fn a_household_of_a_pack_the_app_does_not_know_is_the_unknown_pack_error_not_a_refusal() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let store = Store::new(dir.path());
    let found = sample::sample(sample::UK_ENGLAND_COUPLE).ok_or("the England sample is built in")?;
    let mut household = found.household()?;
    household.id = "uk-home".to_owned();
    store.save(&household, None)?;
    // A hand-edited copy whose pack no build has.
    household.id = "edited".to_owned();
    household.jurisdiction.pack = "ux".to_owned();
    store.save(&household, None)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    model.apply(Intent::Open(Source::Stored("uk-home".to_owned())));
    assert_eq!(model.household(), Some("uk-home"));
    model.take_toasts();

    model.apply(Intent::Open(Source::Stored("edited".to_owned())));
    assert_eq!(model.household(), Some("uk-home"), "the open household is unchanged");
    let toasts: Vec<String> = model.take_toasts().into_iter().map(|t| t.text).collect();
    assert!(toasts.iter().any(|t| t.contains("unknown_pack")), "the unknown-pack error is said: {toasts:?}");
    assert!(!toasts.iter().any(|t| t.contains("does not offer")), "not that the pack is merely not offered");
    Ok(())
}

#[test]
fn start_lists_a_household_of_a_pack_the_build_hides_and_says_it_cant_open_it() -> Got<()> {
    offering(&["uk", "flat"], hidden_household_is_listed)
}

fn hidden_household_is_listed() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let session = Session::new(Store::new(dir.path()));
    call(&session, households::CREATE_SAMPLE, json!({ "sample": sample::UK_ENGLAND_COUPLE, "id": "uk-home" }))?;
    let abroad = json!({
        "id": "abroad", "name": "Ann's plan", "pack": "us", "region": "oh", "currency": "USD",
        "as_of": { "year": 2026, "month": 1 },
        "people": [{ "id": "ann", "name": "Ann", "birth": { "year": 1961, "month": 5, "day": 20 }, "pack": {} }],
    });
    call(&session, households::CREATE_HOUSEHOLD, abroad)?;
    let root = dir.path().to_path_buf();
    let model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    let rows = model.start_rows().unwrap_or_default();
    let (home, abroad) = (
        rows.iter().find(|row| row.id == "uk-home").ok_or("the UK household is listed")?,
        rows.iter().find(|row| row.id == "abroad").ok_or("the US household is listed, not left out")?,
    );
    assert!(home.opens(), "{home:?}");
    let why = abroad.reason.as_deref().ok_or("the US household can't be opened here")?;
    assert!(why.contains("US pack"), "the reason names the pack: {why}");
    Ok(())
}
