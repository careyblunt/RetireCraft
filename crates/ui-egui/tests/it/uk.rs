//! A UK household for the screens' tests, made through the operations until the UK samples exist (#163): the flat
//! sample read with `get_household`, moved under the UK pack, and held in a session or written to a data folder. Every
//! figure is the sample's, invented.

use craft::egui::{Ui, UiBuilder, vec2};
use craft::ui::contract::{Scroll, ShowContainer as _};
use craft::ui::layout_components::Stack;
use craft::ui::runtime::measure;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, households, sample};
use retirecraft_store::Store;
use retirecraft_ui::shell::{ShellModel, key_overrides};
use serde_json::{Value, json};

/// The UK household's id.
pub const ID: &str = "uk-test";

/// The flat sample under the UK pack, in Scotland: a workplace pension, an ISA, cash savings and a State Pension
/// forecast. With `living`, its living costs are that much a year instead of the sample's.
pub fn household(living: Option<f64>) -> Value {
    let session = Session::without_store();
    let held = sample::household().and_then(|h| session.hold(h));
    assert!(held.is_ok(), "{held:?}");
    let got = retirecraft_ops::call(&session, households::GET_HOUSEHOLD, json!({ "household": sample::ID }));
    let mut h = got.ok().and_then(|mut g| g.get_mut("household").map(Value::take)).unwrap_or_default();
    let Some(fields) = h.as_object_mut() else { return h };
    fields.insert("id".to_owned(), json!(ID));
    fields.insert("name".to_owned(), json!("UK test household"));
    fields.insert("jurisdiction".to_owned(), json!({ "pack": "uk", "region": "sct" }));
    fields.insert("currency".to_owned(), json!("GBP"));
    let mut pensions = Vec::new();
    for account in fields.get_mut("accounts").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(account) = account.as_object_mut() else { continue };
        let (kind, pack) = match account.get("role").and_then(Value::as_str) {
            Some("PreTaxPension") => {
                pensions.push(account.get("id").and_then(Value::as_str).unwrap_or_default().to_owned());
                ("uk.dc_workplace", json!({ "relief": "relief_at_source" }))
            }
            Some("TaxFreeWrapper") => ("uk.isa", json!({})),
            _ => ("uk.cash", json!({})),
        };
        account.insert("kind".to_owned(), json!(kind));
        account.insert("pack".to_owned(), pack);
    }
    let owner = h.pointer("/people/0/id").cloned().unwrap_or_default();
    if let Some(fields) = h.as_object_mut() {
        fields.insert(
            "entitlements".to_owned(),
            json!([{
                "id": "sp", "owner": owner, "name": "State Pension", "kind": "uk.state_pension",
                "pack": { "basis": "forecast", "weekly_forecast": 200.0 },
            }]),
        );
    }
    let scenarios = h.get_mut("scenarios").and_then(Value::as_array_mut).into_iter().flatten();
    for scenario in scenarios.filter_map(Value::as_object_mut) {
        scenario.insert("pack".to_owned(), json!({}));
        scenario.insert("entitlements".to_owned(), json!({ "sp": { "pack": { "uprating": "prices" } } }));
        if let Some(accounts) = scenario.get_mut("accounts").and_then(Value::as_object_mut) {
            for id in &pensions {
                let entry = accounts.entry(id.clone()).or_insert_with(|| json!({}));
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert("pack".to_owned(), json!({ "access_method": "drawdown" }));
                }
            }
        }
        let streams = scenario.get_mut("streams").and_then(Value::as_array_mut).into_iter().flatten();
        for stream in streams.filter_map(Value::as_object_mut) {
            if let (Some(amount), Some("Expense")) = (living, stream.get("direction").and_then(Value::as_str)) {
                stream.insert("annual_amount".to_owned(), json!(amount));
            }
        }
    }
    h
}

/// A session holding the UK household in memory.
pub fn session(living: Option<f64>) -> Session {
    session_of(household(living))
}

/// A session holding `household`, a household's JSON, in memory.
pub fn session_of(household: Value) -> Session {
    let session = Session::without_store();
    let held = serde_json::from_value(household)
        .map_err(|e| e.to_string())
        .and_then(|h| session.hold(h).map_err(|e| e.to_string()));
    assert!(held.is_ok(), "the household is held: {held:?}");
    session
}

/// A data folder holding the UK household, and a shell's way to open sessions over it.
pub fn stored(living: Option<f64>) -> std::io::Result<(tempfile::TempDir, impl Fn() -> Session + 'static)> {
    let dir = tempfile::tempdir()?;
    let store = Store::new(dir.path());
    let saved = serde_json::from_value(household(living))
        .map_err(|e| e.to_string())
        .and_then(|h| store.save(&h, None).map(|_| ()).map_err(|e| e.to_string()));
    assert!(saved.is_ok(), "the UK household is stored: {saved:?}");
    let root = dir.path().to_path_buf();
    Ok((dir, move || Session::new(Store::new(root.clone()))))
}

/// `show` inside a body that scrolls, as the shell shows a screen: a table on it must not scroll on its own (16.3).
pub fn scrolled(ui: &mut Ui, mut show: impl FnMut(&mut Ui)) {
    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| show(ui));
}

/// Runs `show` in a measuring run, in an invisible sizing scope, and then for real: the two runs of a pass whose
/// container measures its contents before it draws them.
pub fn measured(ui: &mut Ui, mut show: impl FnMut(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let sizing = UiBuilder::new().max_rect(ui.available_rect_before_wrap()).sizing_pass().invisible();
    measure::run(&ctx, || ui.scope_builder(sizing, |ui| show(ui)));
    show(ui);
}

/// A 1280×720 window that shows a screen over `shell`, measured and then drawn in every pass (#212).
pub fn measured_window(mut shell: ShellModel, mut show: impl FnMut(&mut Ui, &mut ShellModel) + 'static) -> Fixture {
    let mut fixture = Fixture::new(move |ui| measured(ui, |ui| show(ui, &mut shell)));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    fixture
}
