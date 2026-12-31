//! Choices in place of typed codes (#434): a pack field that names a person offers the household's people by name and
//! stores the id chosen, and a move's region is chosen from the pack's regions by name and stored as its code.

use crate::QUICK_PATHS;
use crate::accounts::{Got, add_form_takes_the_focus, said_after, uk_shell};
use crate::events::{offered_by, pick, value_shown};
use crate::scenarios::current_scenario;
use crate::uk::{measured_window, scrolled};
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::runtime::frame::take_output;
use craft::ui::testing::Fixture;
use retirecraft_ops::{Session, sample};
use retirecraft_store::Store;
use retirecraft_ui::ProjectionScreen;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::data::{FieldSet, FieldSpec, FieldType};
use retirecraft_ui::screens::fields::{Buffers, pack_form};
use retirecraft_ui::screens::scenarios::PlanTaskKind;
use retirecraft_ui::screens::scenarios_view::ScenariosScreen;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

const MARRIAGE: &str = "Marriage Allowance: who transfers it";

/// A form of one optional field that names a person, over the people `people`, each an id and a name; the edits it
/// sends are kept in `sent`.
fn person_form(people: Vec<(String, String)>, sent: Rc<RefCell<Vec<(String, Value)>>>) -> Fixture {
    person_form_of(people, false, sent)
}

/// [`person_form`], its field required when `required`.
fn person_form_of(people: Vec<(String, String)>, required: bool, sent: Rc<RefCell<Vec<(String, Value)>>>) -> Fixture {
    set_lang(craft::i18n::Lang::EN);
    let fields = FieldSet {
        fields: vec![FieldSpec {
            name: "who".to_owned(),
            label_key: "Who it is".to_owned(),
            ty: FieldType::Person,
            required,
            shown_when: None,
            help_key: None,
            unit_key: None,
            advanced: false,
            regions: Vec::new(),
        }],
    };
    let mut buffers = Buffers::default();
    buffers.offer_people(people);
    let mut window = Fixture::new(move |ui| {
        let edits = pack_form(ui, "form", &fields, &json!({}), &mut buffers, "GBP");
        sent.borrow_mut().extend(edits);
    });
    window.overrides(key_overrides()).window(vec2(800.0, 600.0)).idle(4);
    window
}

#[test]
fn a_field_that_names_a_person_offers_the_people_by_name_and_the_choice_stores_the_id() -> Got<()> {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let people = vec![("alex".to_owned(), "Alex".to_owned()), ("p2".to_owned(), String::new())];
    let mut window = person_form(people, sent.clone());
    let mut offered = offered_by(&mut window, "Who it is")?;
    offered.sort();
    // A person with no name is offered by their place in the household, never by their id.
    assert_eq!(offered, ["Alex", "No one", "Person 2"]);
    pick(&mut window, "Who it is", "Person 2")?;
    assert_eq!(sent.borrow().last(), Some(&("who".to_owned(), json!("p2"))), "the id is stored");
    Ok(())
}

#[test]
fn a_required_person_field_with_no_value_asks_for_a_person_rather_than_naming_someone_not_in_the_household() -> Got<()>
{
    let sent = Rc::new(RefCell::new(Vec::new()));
    let mut window = person_form_of(vec![("alex".to_owned(), "Alex".to_owned())], true, sent.clone());
    assert_eq!(value_shown(&window, "Who it is")?, "Choose a person", "an empty value is not someone unknown");
    let offered = offered_by(&mut window, "Who it is")?;
    assert!(!offered.iter().any(|o| o == "Someone not in the household" || o == "No one"), "{offered:?}");
    assert!(sent.borrow().is_empty(), "nothing is stored until a person is chosen");
    pick(&mut window, "Who it is", "Alex")?;
    assert_eq!(sent.borrow().last(), Some(&("who".to_owned(), json!("alex"))));
    Ok(())
}

/// The England couple's sample as its file is saved, with the first plan's Marriage Allowance transferred by `from`:
/// read as the store reads a file, so a household saved before the field was a choice loads as it is (R7).
fn saved_with_giver(from: &str) -> Got<String> {
    let file = include_str!("../../../../fixtures/households/uk-england-couple.yaml");
    let before = "  pack: {}\n  display:";
    if !file.contains(before) {
        return Err("the sample's first plan has empty pack decisions".into());
    }
    let text = file.replacen(before, &format!("  pack:\n    marriage_allowance_from: {from}\n  display:"), 1);
    Ok(text)
}

/// The household a file holds, as the store reads it.
macro_rules! household_of {
    ($text:expr) => {
        retirecraft_store::format::decode(&$text, Path::new("uk-england-couple.yaml"))?.household
    };
}

/// The choices of a plan are Plans' (#561): a household saved with a person's id shows that person there, and Overview, which
/// has no field for it, still runs with the stored id.
#[test]
fn a_household_saved_with_a_person_s_id_shows_that_person_on_plans_and_a_choice_stores_the_other_s_id() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let household = household_of!(saved_with_giver("morgan")?);
    let dir = tempfile::tempdir()?;
    Store::new(dir.path()).save(&household, None)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    model.apply(Intent::Open(Source::Stored(sample::UK_ENGLAND_COUPLE.to_owned())));
    model.apply(Intent::Show(View::Scenarios));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 2400.0)).idle(4);
    crate::scenarios::open_task(&mut window, PlanTaskKind::Rules)?;
    assert_eq!(value_shown(&window, MARRIAGE)?, "Morgan (sample)", "the stored id shows as its person");
    pick(&mut window, MARRIAGE, "Ellis (sample)")?;
    crate::scenarios::confirm(&mut window, "Save the changes")?;
    window.idle(4);
    let pack = current_scenario(&shell.borrow().model)?.get("pack").cloned().unwrap_or(Value::Null);
    assert_eq!(pack.get("marriage_allowance_from"), Some(&json!("ellis")), "the id is stored: {pack}");
    Ok(())
}

/// Overview has no field for a plan's choices, and runs with the id stored in the household.
#[test]
fn overview_runs_with_the_stored_person_s_id_and_offers_no_field_for_it() -> Got<()> {
    set_lang(craft::i18n::Lang::EN);
    let session = Session::without_store();
    session.hold(household_of!(saved_with_giver("morgan")?))?;
    let mut screen = ProjectionScreen::new(session, sample::UK_ENGLAND_COUPLE, "retire-at-60");
    screen.set_paths(QUICK_PATHS);
    screen.wait();
    let used = screen.output().and_then(|o| o.scenario_pack.get("marriage_allowance_from").cloned());
    assert_eq!(used, Some(json!("morgan")), "the run takes the stored person's id");
    let screen = Rc::new(RefCell::new(screen));
    let shown = screen.clone();
    let mut window = Fixture::new(move |ui| scrolled(ui, |ui| shown.borrow_mut().show(ui)));
    window.overrides(key_overrides()).window(vec2(1280.0, 1400.0)).idle(4);
    assert!(window.by_label(MARRIAGE).is_none(), "the choice is made on Plans");
    Ok(())
}

#[test]
fn the_move_form_offers_the_pack_s_regions_by_name_and_stores_the_code() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let screen = Rc::new(RefCell::new(ScenariosScreen::default()));
    let shown = screen.clone();
    let mut window = measured_window(shell, move |ui, shell| shown.borrow_mut().show(ui, shell));
    // Tall enough for the open list of regions to show below the form, at the foot of the screen.
    window.window(vec2(1280.0, 2400.0)).idle(4);
    add_form_takes_the_focus(&mut window, "Moves between regions", "Your plans: moves between regions");
    let offered = offered_by(&mut window, "Region moved to")?;
    assert!(offered.iter().any(|o| o == "Scotland"), "the regions by name: {offered:?}");
    assert!(!offered.iter().any(|o| o == "sct" || o == "eng"), "no code is offered: {offered:?}");
    pick(&mut window, "Region moved to", "Scotland")?;
    let region = match screen.borrow().model.task().map(|t| t.draft.clone()) {
        Some(retirecraft_ui::screens::scenarios::PlanDraft::Moves(moves)) => Some(moves.new.region),
        _ => None,
    };
    assert_eq!(region.as_deref(), Some("sct"), "the move keeps the pack's code");
    Ok(())
}

/// Moved from the Overview's inline test, which drew its own scenario form (#561): a money or whole-number choice left
/// with Tab outside its range, or a fraction in a whole-number field, is refused, said beside the field and announced
/// once. Plans' pack form is the one that draws these fields now.
#[test]
fn a_money_or_whole_number_choice_out_of_its_range_is_refused_said_and_announced_once() {
    set_lang(craft::i18n::Lang::EN);
    let money = FieldType::Money { min: Some(0.0), max: Some(100.0) };
    let integer = FieldType::Integer { min: Some(0), max: Some(120) };
    for (ty, kind, label, typed, said_word) in [
        (money, "money", "Yearly gift", "150", "outside what Yearly gift takes"),
        (integer.clone(), "integer", "Age it stops", "130", "outside what Age it stops takes"),
        (integer, "integer", "Age it stops", "70.5", "Age it stops takes whole numbers only"),
    ] {
        // A second field, so that Tab leaves the first for it, as it does on Plans.
        let field = |name: &str, label: &str, ty| FieldSpec {
            name: name.to_owned(),
            label_key: label.to_owned(),
            ty,
            required: false,
            shown_when: None,
            help_key: None,
            unit_key: None,
            advanced: false,
            regions: Vec::new(),
        };
        let fields = FieldSet {
            fields: vec![
                field("choice", label, ty),
                field("next", "Another amount", FieldType::Money { min: None, max: None }),
            ],
        };
        let sent = Rc::new(RefCell::new(Vec::new()));
        let kept = sent.clone();
        let mut buffers = Buffers::default();
        let mut window = Fixture::new(move |ui| {
            let edits = pack_form(ui, "form", &fields, &json!({}), &mut buffers, "GBP");
            kept.borrow_mut().extend(edits);
        });
        window.overrides(key_overrides()).window(vec2(800.0, 600.0)).idle(4);
        let field = window.by_label(label).expect("the field");
        window.click(&field);
        window.key(Key::A, Modifiers::COMMAND).type_text(typed);
        take_output(window.ctx());
        let said = said_after(&mut window, 6, |window| {
            window.key(Key::Tab, Modifiers::NONE);
        });
        assert!(sent.borrow().is_empty(), "{typed} in {kind}: nothing is sent");
        let refused: Vec<&String> = said.iter().filter(|s| s.contains(said_word)).collect();
        assert_eq!(refused.len(), 1, "{typed} in {kind}: the refusal is announced, once: {said:?}");
        let texts: Vec<&str> = window.texts().iter().map(|t| t.text.as_str()).collect();
        assert!(texts.contains(&refused[0].as_str()), "in the words shown beside the field: {texts:?}");
    }
}

/// A drag on a rate field of a pack form commits once, on release, not on each frame of the drag, so a screen that
/// commits per field has one Undo step for it. (Plans' tasks hold the value until their confirm; this is the field.)
#[test]
fn a_drag_on_a_rate_field_commits_once_on_release() {
    set_lang(craft::i18n::Lang::EN);
    let spec = FieldSpec {
        name: "rate".to_owned(),
        label_key: "Flat tax rate".to_owned(),
        ty: FieldType::Rate { min: Some(0.0), max: Some(1.0) },
        required: false,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced: false,
        regions: Vec::new(),
    };
    let fields = FieldSet { fields: vec![spec] };
    let sent = Rc::new(RefCell::new(Vec::new()));
    let kept = sent.clone();
    let mut buffers = Buffers::default();
    let mut window = Fixture::new(move |ui| {
        let edits = pack_form(ui, "form", &fields, &json!({ "rate": 0.2 }), &mut buffers, "GBP");
        kept.borrow_mut().extend(edits);
    });
    window.overrides(key_overrides()).window(vec2(800.0, 600.0)).idle(4);
    let field = window.by_label("Flat tax rate").expect("the field");
    let at = field.rect.center();
    window.drag_hold_at(at, vec2(30.0, 0.0)).idle(2);
    assert!(sent.borrow().is_empty(), "nothing is committed mid-drag");
    window.release_at(at + vec2(30.0, 0.0)).idle(3);
    assert_eq!(sent.borrow().len(), 1, "the release commits it once: {:?}", sent.borrow());
}
