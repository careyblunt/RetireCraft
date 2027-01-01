//! Start's Create form (docs/07 §11.8, #391): a household and its first plan, made by keyboard through one
//! `create_household` call, landing on Income; the same file as the operation makes; a refusal that keeps what was
//! typed; and the cited defaults sent as `Cited` until they are changed.

use crate::RegionGuard;
use crate::accounts::{focused_name, tab_to};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, vec2};
use craft::ui::contract::Role;
use craft::ui::runtime::env::RootEnv;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::{Assumption, Session, call, describe, households, project};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::data::Birth;
use retirecraft_ui::shell::model::create::{CreateForm, CreateIntent, Relationship, Step};
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

type Got<T> = Result<T, Box<dyn std::error::Error>>;

/// An empty data folder, and a shell over it with no household open, on Start.
fn empty_folder() -> Got<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    Ok((dir, ShellModel::new(move || Session::new(Store::new(root.clone())))))
}

/// The shell over `model`, in a window, drawn for a few frames.
fn window_of(model: ShellModel) -> (Fixture, Rc<RefCell<Shell>>) {
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut fixture = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    (fixture, shell)
}

/// The household `id` as a new session over the data folder at `root` reads it from its file.
fn stored(root: &Path, id: &str) -> Got<Value> {
    let session = Session::new(Store::new(root));
    let got = call(&session, households::GET_HOUSEHOLD, json!({ "household": id }))?;
    got.get("household").cloned().ok_or_else(|| "the household".into())
}

/// Tabs to the control named `start`, checking it was reached.
fn reach(window: &mut Fixture, start: &str) {
    let reached = tab_to(window, start);
    assert!(focused_name(window).starts_with(start), "Tab reaches {start}: {reached:?}");
}

/// Tabs to the field named `start`, types `text` into it and commits it with Enter.
fn type_into(window: &mut Fixture, start: &str, text: &str) {
    reach(window, start);
    window.key(Key::A, Modifiers::COMMAND).type_text(text).key(Key::Enter, Modifiers::NONE).idle(2);
}

/// Presses the button named `start`, reached by Tab.
fn press(window: &mut Fixture, start: &str) {
    reach(window, start);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
}

/// The UK pack's default life expectancy for a year of birth, as `describe_pack` gives it.
fn life_default(year: i32) -> Got<u64> {
    let session = Session::without_store();
    let found = call(&session, describe::DESCRIBE_PACK, json!({ "pack": "uk", "birth_years": [year] }))?;
    found
        .pointer("/life_expectancy/0/default/age")
        .and_then(Value::as_u64)
        .ok_or_else(|| "a default for the year".into())
}

/// The labels of the UK pack's advanced person fields, as `describe_pack` gives them.
fn advanced_person_labels() -> Got<Vec<String>> {
    let session = Session::without_store();
    let found = call(&session, describe::DESCRIBE_PACK, json!({ "pack": "uk" }))?;
    let fields = found.pointer("/person_fields/fields").and_then(Value::as_array).ok_or("the person fields")?;
    Ok(fields
        .iter()
        .filter(|f| f["advanced"] == true)
        .filter_map(|f| f["label_key"].as_str().map(str::to_owned))
        .collect())
}

#[test]
fn a_uk_couple_with_a_dependant_is_created_by_keyboard_lands_on_income_projects_and_reopens_the_same() -> Got<()> {
    // Create chooses the pack of the region's country, and the window now offers the US pack too (#553): a UK region
    // makes the keyboard walk a UK one on any machine.
    let _region = RegionGuard::set("en-GB");
    let (dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    assert!(focused_name(&window).starts_with("Step 1 of 4"), "the step's heading takes the focus");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    type_into(&mut window, "Household name", "Test household");
    reach(&mut window, "Region");
    // The list starts on "Choose a region"; the next entry is England.
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    press(&mut window, "Next: People");
    assert!(focused_name(&window).starts_with("Step 2 of 4"), "moving on puts the focus on the step's heading");
    type_into(&mut window, "Name, person 1", "Alex");
    type_into(&mut window, "Date of birth, person 1", "1970-02-01");
    press(&mut window, "Add a second person");
    assert!(focused_name(&window).starts_with("Name, person 2"), "the new person's name takes the focus");
    window.type_text("Sam").key(Key::Enter, Modifiers::NONE).idle(2);
    type_into(&mut window, "Date of birth, person 2", "1972-06-15");
    // The step asks only the basic person details: none of the pack's advanced facts, not even folded away (#428).
    let advanced = advanced_person_labels()?;
    assert!(!advanced.is_empty(), "the UK pack has advanced person facts");
    for label in advanced.iter().map(String::as_str).chain(["Advanced"]) {
        assert!(!has_control(&window, label), "step 2 does not ask {label}");
    }
    press(&mut window, "Next: Dependants");
    press(&mut window, "Add a dependant");
    assert!(focused_name(&window).starts_with("Name, dependant 1"), "the new dependant's name takes the focus");
    window.type_text("Robin").key(Key::Enter, Modifiers::NONE).idle(2);
    type_into(&mut window, "Date of birth, dependant 1", "2015-03-10");
    press(&mut window, "Next: The first plan");
    assert!(focused_name(&window).starts_with("Step 4 of 4"), "{}", focused_name(&window));
    type_into(&mut window, "Retirement month, Alex", "2035-02");
    type_into(&mut window, "Retirement month, Sam", "2037-06");
    // The form asks no survivor share (#431).
    assert!(!has_control(&window, "Spending that continues after the first death"), "no survivor share is asked");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    press(&mut window, "Create the household");
    window.idle(4);
    // The landing screen's heading is asked for the focus and holds it in the test window. It does not yet hold it in
    // the running app, where the window keeps the focus (CL-27, docs/gaps.d/391-landing-focus.md).
    assert!(
        focused_name(&window).starts_with("Income"),
        "the landing heading is asked for the focus and holds it in the test window: {}",
        focused_name(&window)
    );

    let id = shell.borrow().model.household().map(str::to_owned).ok_or("the household is open")?;
    assert_eq!(shell.borrow().model.view(), View::Income, "it lands on Income");
    assert!(!shell.borrow().model.unsaved(), "it is saved as it is created");
    let file = stored(dir.path(), &id)?;
    assert_eq!(file["name"], "Test household");
    assert_eq!(file["jurisdiction"], json!({ "pack": "uk", "region": "eng" }));
    let people: Vec<&str> =
        file["people"].as_array().ok_or("people")?.iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(people, ["Alex", "Sam"]);
    assert_eq!(file["people"][0]["birth"], json!({ "year": 1970, "month": 2, "day": 1 }));
    assert_eq!(file["dependants"][0]["name"], "Robin");
    assert_eq!(file["dependants"][0]["relationship"], "Child");
    let plan = &file["scenarios"][0];
    let alex = file["people"][0]["id"].as_str().ok_or("an id")?;
    assert_eq!(plan["people"][alex]["retirement"], json!({ "year": 2035, "month": 2 }));
    assert_eq!(plan["people"][alex]["life_expectancy_age"].as_u64(), Some(life_default(1970)?), "the default age");
    // A couple's plan starts at the UK pack's cited share, 0.67 from DWP's HBAI scale (uk.md §21.7) [S170], recorded
    // as cited.
    assert_eq!(plan["assumptions"]["survivor_expense_factor"].as_f64(), Some(0.67));
    assert_eq!(plan["assumptions"]["sources"]["survivor_expense_factor"]["Cited"]["source"], "S170");
    // The cited defaults were left as they were: each goes with its source.
    assert!(plan["assumptions"]["sources"]["inflation"].get("Cited").is_some(), "{}", plan["assumptions"]);

    let asked: Vec<&str> = file["people"]
        .as_array()
        .ok_or("people")?
        .iter()
        .filter_map(|p| p["pack"].as_object())
        .flat_map(|p| p.keys())
        .map(String::as_str)
        .collect();
    assert!(asked.is_empty(), "no person fact is sent, not even a default: {asked:?}");
    let scenario = plan["id"].as_str().ok_or("a plan")?;
    let args = json!({ "household": id, "scenario": scenario, "method": "deterministic" });
    let projected = call(shell.borrow().model.session(), project::NAME, args);
    assert!(projected.is_ok(), "a projection runs on it: {projected:?}");

    let root = dir.path().to_path_buf();
    let mut again = ShellModel::new(move || Session::new(Store::new(root.clone())));
    again.apply(Intent::Open(Source::Stored(id.clone())));
    assert_eq!(again.household(), Some(id.as_str()), "it opens again");
    let reread = call(again.session(), households::GET_HOUSEHOLD, json!({ "household": id }))?["household"].clone();
    assert_eq!(reread, file, "reopened, it holds the same values");
    Ok(())
}

#[test]
fn the_step_heading_holds_the_focus_without_trapping_it() -> Got<()> {
    let (_dir, model) = empty_folder()?;
    let (mut window, _shell) = window_of(model);
    press(&mut window, "Create a household");
    assert!(focused_name(&window).starts_with("Step 1 of 4"), "{}", focused_name(&window));
    window.key(Key::Tab, Modifiers::NONE).idle(2);
    assert!(focused_name(&window).starts_with("Household name"), "Tab goes on: {}", focused_name(&window));
    window.key(Key::Tab, Modifiers::SHIFT).idle(2);
    window.key(Key::Tab, Modifiers::SHIFT).idle(2);
    let back = focused_name(&window);
    assert!(!back.starts_with("Step 1 of 4") && !back.starts_with("Household name"), "Shift+Tab goes back: {back}");
    press(&mut window, "Cancel");
    assert!(focused_name(&window).starts_with("Create a household"), "Cancel gives the focus back");
    Ok(())
}

/// A form over `model`'s session filled in as a UK couple with a dependant, every default left as it is.
fn uk_couple(model: &ShellModel) -> CreateForm {
    let session = model.session();
    let mut form = CreateForm::open(session);
    let birth = |year, month, day| Birth { year, month, day };
    for intent in [
        CreateIntent::SetPack("uk".to_owned()),
        CreateIntent::SetName("Test household".to_owned()),
        CreateIntent::SetRegion(Some("eng".to_owned())),
        CreateIntent::SetPersonName(0, "Alex".to_owned()),
        CreateIntent::SetBirth(0, birth(1970, 2, 1)),
        CreateIntent::AddPerson,
        CreateIntent::SetPersonName(1, "Sam".to_owned()),
        CreateIntent::SetBirth(1, birth(1972, 6, 15)),
        CreateIntent::AddDependant,
        CreateIntent::SetDependantName(0, "Robin".to_owned()),
        CreateIntent::SetDependantBirth(0, birth(2015, 3, 10)),
        CreateIntent::SetRelationship(0, Relationship::Child),
        CreateIntent::SetRetirement(0, Month { year: 2035, month: 2 }),
        CreateIntent::SetRetirement(1, Month { year: 2037, month: 6 }),
    ] {
        form.apply(session, intent);
    }
    form
}

/// Creates `form`'s household in `model`; its file.
fn created(form: &mut CreateForm, model: &mut ShellModel, root: &Path) -> Got<Value> {
    assert!(form.create(model), "created: {:?} {:?}", form.errors(), form.other_problems());
    let id = model.household().ok_or("the household is open")?.to_owned();
    stored(root, &id)
}

#[test]
fn the_form_and_the_operation_make_the_same_file() -> Got<()> {
    let (dir, mut model) = empty_folder()?;
    let mut form = uk_couple(&model);
    let by_form = created(&mut form, &mut model, dir.path())?;
    // The plan starts this month, where the form starts it.
    let as_of = form.draft().as_of;

    // The same household, written as a caller of the operation would, with the pack's defaults cited as given.
    let (other, model) = empty_folder()?;
    let session = model.session();
    let pack = call(session, describe::DESCRIBE_PACK, json!({ "pack": "uk", "birth_years": [1970, 1972] }))?;
    let age = |i: usize| pack["life_expectancy"][i]["default"]["age"].clone();
    let cited = |d: &Value| json!({ "Cited": { "pack": "uk", "source": d["source"]["id"], "figures_year": d["source"]["figures_year"] } });
    let defaults = &pack["defaults"];
    let tiers = |value: &dyn Fn(Option<&Value>) -> Value, of: &str| -> Value {
        ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"]
            .iter()
            .map(|t| ((*t).to_owned(), value(defaults[of].get(*t))))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let value = |d: Option<&Value>| d.map_or(Value::Null, |d| d["value"].clone());
    let source = |d: Option<&Value>| d.map_or(json!("NotEntered"), cited);
    let args = json!({
        "name": "Test household", "pack": "uk", "region": "eng", "currency": "GBP", "as_of": { "year": as_of.year, "month": as_of.month },
        "people": [
            { "id": "alex", "name": "Alex", "birth": { "year": 1970, "month": 2, "day": 1 }, "pack": {} },
            { "id": "sam", "name": "Sam", "birth": { "year": 1972, "month": 6, "day": 15 }, "pack": {} },
        ],
        "dependants": [
            { "id": "robin", "name": "Robin", "birth": { "year": 2015, "month": 3, "day": 10 }, "relationship": "Child", "pack": {} },
        ],
        "scenario": {
            "name": "My plan",
            "people": {
                "alex": { "retirement": { "year": 2035, "month": 2 }, "life_expectancy_age": age(0) },
                "sam": { "retirement": { "year": 2037, "month": 6 }, "life_expectancy_age": age(1) },
            },
            "assumptions": {
                "inflation": value(defaults.get("inflation")),
                "returns": tiers(&value, "returns"),
                "volatility": tiers(&value, "volatility"),
                "correlation": defaults.get("correlation").map(|d| json!({ "Uniform": d["value"] })),
                "sources": {
                    "inflation": source(defaults.get("inflation")),
                    "returns": tiers(&source, "returns"),
                    "volatility": tiers(&source, "volatility"),
                    "correlation": source(defaults.get("correlation")),
                },
            },
        },
    });
    let made = call(session, households::CREATE_HOUSEHOLD, args)?;
    let by_ops = stored(other.path(), made["id"].as_str().ok_or("an id")?)?;
    assert_eq!(by_form, by_ops, "the form writes what the operation writes");
    Ok(())
}

#[test]
fn a_changed_default_goes_as_entered_and_an_unchanged_one_as_cited() -> Got<()> {
    let (dir, mut model) = empty_folder()?;
    let mut form = uk_couple(&model);
    let cited = form.value(Assumption::Inflation).ok_or("a cited inflation")?;
    form.apply(model.session(), CreateIntent::SetFigure(Assumption::Inflation, Some(cited + 0.01)));
    // The moderate return is typed as it was: still the cited figure.
    let moderate = Assumption::Return(retirecraft_ops::Tier::Moderate);
    let typed = form.value(moderate).ok_or("a cited moderate return")?;
    form.apply(model.session(), CreateIntent::SetFigure(moderate, Some(typed)));
    let file = created(&mut form, &mut model, dir.path())?;
    let a = &file["scenarios"][0]["assumptions"];
    assert_eq!(a["sources"]["inflation"], "Entered", "{a}");
    assert!((a["inflation"].as_f64().unwrap_or_default() - (cited + 0.01)).abs() < 1e-12, "{a}");
    assert!(a["sources"]["returns"]["moderate"].get("Cited").is_some(), "{a}");
    Ok(())
}

#[test]
fn a_refused_plan_field_keeps_what_was_typed_and_says_the_problem_beside_it() -> Got<()> {
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    {
        let mut shell = shell.borrow_mut();
        let filled = uk_couple(&shell.model);
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        *form = filled;
        form.apply(model.session(), CreateIntent::Show(Step::Plan));
    }
    window.idle(4);
    // Alex was born in 1970: a retirement month before it is refused by the core (`retirement_before_birth`).
    type_into(&mut window, "Retirement month, Alex", "1960-01");
    press(&mut window, "Create the household");
    let shell_now = shell.borrow();
    assert_eq!(shell_now.model.household(), None, "nothing was created");
    let form = shell_now.create.form().ok_or("the form stays open")?;
    assert_eq!(form.step(), Step::Plan);
    assert_eq!(form.draft().people[0].retirement, Some(Month { year: 1960, month: 1 }), "the input is kept");
    let said = form.error("scenario.people[0].retirement").ok_or("the problem is kept by its field")?.clone();
    drop(shell_now);
    let tree = window.tree();
    let beside = tree.keys().into_iter().filter(|k| {
        tree.name_of(*k).is_some_and(|n| n.starts_with("Retirement month, Alex"))
            && tree.description_of(*k).is_some_and(|d| d.contains(&said))
    });
    assert!(beside.count() > 0, "the field says its problem: {said}");
    Ok(())
}

#[test]
fn a_refused_pack_plan_field_keeps_what_was_chosen_and_says_the_problem_beside_it() -> Got<()> {
    // A pack's plan field the form asks, the US filing status: married filing jointly for one person is refused by the
    // pack (`joint_needs_two` at `pack.filing_status`), and the problem is said beside the field, not with the others.
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    {
        let mut shell = shell.borrow_mut();
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        for intent in [
            CreateIntent::SetPack("us".to_owned()),
            CreateIntent::SetName("Test household".to_owned()),
            CreateIntent::SetRegion(Some("fl".to_owned())),
            CreateIntent::SetAsOf(Month { year: 2026, month: 12 }),
            CreateIntent::SetPersonName(0, "Alex".to_owned()),
            CreateIntent::SetBirth(0, Birth { year: 1970, month: 2, day: 1 }),
            CreateIntent::SetRetirement(0, Month { year: 2035, month: 2 }),
            CreateIntent::SetLifeExpectancy(0, Some(90)),
            CreateIntent::SetScenarioPack("filing_status".to_owned(), json!("married_filing_jointly")),
            CreateIntent::Show(Step::Plan),
        ] {
            form.apply(model.session(), intent);
        }
    }
    window.idle(4);
    press(&mut window, "Create the household");
    let shell_now = shell.borrow();
    assert_eq!(shell_now.model.household(), None, "nothing was created");
    let form = shell_now.create.form().ok_or("the form stays open")?;
    assert_eq!(form.step(), Step::Plan);
    assert_eq!(
        form.draft().scenario_pack.get("filing_status"),
        Some(&json!("married_filing_jointly")),
        "the choice is kept"
    );
    let said = form.error("scenario.pack.filing_status").ok_or("the problem is kept by its field")?.clone();
    assert!(
        !form.other_problems().iter().any(|p| p.contains("filing_status")),
        "and not with the form's other problems: {:?}",
        form.other_problems()
    );
    drop(shell_now);
    window.idle(4);
    let tree = window.tree();
    let beside = tree.keys().into_iter().filter(|k| {
        tree.name_of(*k).is_some_and(|n| n.starts_with("Filing status"))
            && tree.description_of(*k).is_some_and(|d| d.contains(&said))
    });
    assert!(beside.count() > 0, "the field says its problem: {said}");
    Ok(())
}

#[test]
fn marriage_allowance_is_left_to_later_so_a_refused_one_is_said_with_the_form_s_other_problems() -> Got<()> {
    // #429 row 18, #432: an optional plan decision is asked later, on the plan's own choices, not on Create.
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    let label = "Marriage Allowance: who transfers it";
    assert!(!has_control(&window, label), "the plan step does not ask it");
    {
        let mut shell = shell.borrow_mut();
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        // As another caller could send it.
        form.apply(
            model.session(),
            CreateIntent::SetScenarioPack("marriage_allowance_from".to_owned(), json!("nobody")),
        );
    }
    window.idle(4);
    press(&mut window, "Create the household");
    let shell_now = shell.borrow();
    assert_eq!(shell_now.model.household(), None, "nothing was created");
    let form = shell_now.create.form().ok_or("the form stays open")?;
    assert_eq!(form.error("scenario.pack.marriage_allowance_from"), None, "not kept for a field the form hides");
    let said = form
        .other_problems()
        .iter()
        .find(|p| p.contains("marriage_allowance_from"))
        .ok_or("the problem is with the form's others")?
        .clone();
    drop(shell_now);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains(&said)), "the form shows it: {said} in {texts:?}");
    Ok(())
}

/// The text the window shows that starts with `start`.
fn text_starting(window: &Fixture, start: &str) -> Option<String> {
    window.texts().iter().map(|t| t.text.clone()).find(|t| t.starts_with(start))
}

#[test]
fn the_plan_step_folds_its_assumptions_with_a_line_that_names_the_cited_figures_and_what_is_not_entered() -> Got<()> {
    // #429 rows 21 to 25, #432, #451: the twelve figures and the line that names them fold away under "Assumptions",
    // closed to begin with.
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    // Long enough for a fold that opens to show what it holds.
    window.idle(30);
    let fold = "Assumptions";
    assert!(has_control(&window, fold), "the fold is a control");
    assert!(!has_control(&window, "Inflation"), "closed, it hides the figures");
    assert_eq!(text_starting(&window, "The plan assumes"), None, "and the line that names them");
    // The keyboard reaches the fold and opens it on the line.
    press(&mut window, fold);
    window.idle(30);
    let session = Session::without_store();
    let pack = call(&session, describe::DESCRIBE_PACK, json!({ "pack": "uk" }))?;
    let source = |at: &str| pack.pointer(at).and_then(Value::as_str).map(str::to_owned).ok_or("a cited source");
    let inflation = source("/defaults/inflation/source/id")?;
    let moderate = source("/defaults/returns/moderate/source/id")?;
    let line = text_starting(&window, "The plan assumes").ok_or("the line in the fold")?;
    assert!(line.contains(&format!("[{inflation}]")) && line.contains(&format!("[{moderate}]")), "{line}");
    assert!(line.contains("inflation") && line.contains("the moderate return"), "it names the figures: {line}");
    // uk.md §24 (#614): the pack cites every tier's return and spread and the correlation, so nothing is left out.
    let (spread, correlation) =
        (source("/defaults/volatility/moderate/source/id")?, source("/defaults/correlation/source/id")?);
    assert!(
        line.contains(&format!("[{spread}]"))
            && line.contains("the correlation at 0.82")
            && line.contains(&format!("[{correlation}]")),
        "it names the spreads and the correlation too: {line}"
    );
    assert!(!line.contains("Figures not entered"), "and nothing is left not entered: {line}");
    assert!(!line.contains("Your own figures"), "none is the user's own yet: {line}");
    press(&mut window, fold);
    window.idle(30);
    assert!(!has_control(&window, "Inflation"), "closed again by the keyboard");

    // A figure of the user's own: the line says so, and the fold opens on its own, so nothing set is hidden.
    {
        let mut shell = shell.borrow_mut();
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        form.apply(model.session(), CreateIntent::SetFigure(Assumption::Correlation, Some(0.5)));
    }
    window.idle(30);
    assert!(has_control(&window, "Correlation between allocations"), "the fold opened itself");
    let line = text_starting(&window, "The plan assumes").ok_or("the line in the fold")?;
    assert!(line.contains("Your own figures: the correlation"), "{line}");
    assert!(!line.contains("the correlation)"), "no longer among those not entered: {line}");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

/// Whether any text the window shows contains `part`.
fn shows_text(window: &Fixture, part: &str) -> bool {
    window.texts().iter().any(|t| t.text.contains(part))
}

#[test]
fn the_plan_step_shows_the_people_and_says_what_explains_an_assumption_only_in_its_fold() -> Got<()> {
    // #451: outside the fold, the plan's name and each person's retirement and life expectancy; the life expectancy's
    // working, with its source, and a couple's survivor share are in the fold, and the field's note points there.
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    window.idle(30);
    let session = Session::without_store();
    let pack = call(&session, describe::DESCRIBE_PACK, json!({ "pack": "uk", "birth_years": [1970, 1972] }))?;
    let life = pack.pointer("/life_expectancy/0/default/source/id").and_then(Value::as_str).ok_or("a life source")?;
    let survivor = pack
        .pointer("/defaults/survivor_expense_factor/source/id")
        .and_then(Value::as_str)
        .ok_or("a survivor source")?;
    for person in ["Alex", "Sam"] {
        assert!(has_control(&window, &format!("Retirement month, {person}")), "{person}'s retirement is on the step");
        let label = format!("Life expectancy, {person}");
        let field = window.by_label(&label).ok_or("the life expectancy field")?;
        let note = window.tree().description_of(field.node).unwrap_or_default().to_owned();
        assert!(note.contains("see Assumptions"), "{person}'s note points into the fold: {note}");
        assert!(!note.contains(life), "and leaves the source to it: {note}");
    }
    let moved =
        ["worked out by the app", "Spending after the first death", "The plan assumes", "No month is suggested"];
    for text in moved {
        assert!(!shows_text(&window, text), "closed, the fold hides {text}");
    }
    // The note names the fold; the fold, opened by the keyboard, says each person's working once, with its source, and
    // the survivor share, each where a screen reader reads it.
    press(&mut window, "Assumptions");
    window.idle(30);
    for (i, person) in ["Alex", "Sam"].into_iter().enumerate() {
        let start = format!("Life expectancy for {person}:");
        let said: Vec<String> =
            window.texts().iter().map(|t| t.text.clone()).filter(|t| t.starts_with(&start)).collect();
        assert_eq!(said.len(), 1, "{person}'s working is said once: {said:?}");
        let age = shell.borrow().create.form().and_then(|f| f.life_expectancy(i)).ok_or("an age")?;
        assert!(said[0].contains(&format!("[{life}]")) && said[0].contains(&age.to_string()), "{}", said[0]);
        assert!(has_control(&window, &start), "{person}'s working is in the tree");
    }
    let share = text_starting(&window, "Spending after the first death").ok_or("the survivor share in the fold")?;
    assert!(share.contains(&format!("[{survivor}]")), "{share}");
    assert!(has_control(&window, "Spending after the first death"), "in the tree");
    assert!(shows_text(&window, "The plan assumes"), "and the line that names the figures");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    Ok(())
}

#[test]
fn where_no_published_figure_gives_a_life_expectancy_the_step_does_not_blame_the_age() -> Got<()> {
    // #452 review: where no published figure covers a person (here the flat test pack, which has no table at all), the note and the fold say the figure is missing, not that the age has none.
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    apply_all(
        &shell,
        vec![
            CreateIntent::SetPack("flat".to_owned()),
            CreateIntent::SetPersonName(0, "Alex".to_owned()),
            CreateIntent::SetBirth(0, Birth { year: 1970, month: 2, day: 1 }),
            CreateIntent::Show(Step::Plan),
        ],
    )?;
    window.idle(30);
    assert_eq!(shell.borrow().create.form().and_then(|f| f.life_default(0)), Some(None), "a year, no default");
    let field = window.by_label("Life expectancy, Alex").ok_or("the life expectancy field")?;
    let note = window.tree().description_of(field.node).unwrap_or_default().to_owned();
    press(&mut window, "Assumptions");
    window.idle(30);
    let fold = text_starting(&window, "Life expectancy for Alex:").ok_or("the fold's life expectancy text")?;
    for said in [&note, &fold] {
        assert!(said.contains("No published figure") || said.contains("no published figure"), "{said}");
        assert!(!said.contains("age:") && !said.contains("this age"), "the age is not the reason: {said}");
    }
    Ok(())
}

/// Applies `intents` to the open form.
fn apply_all(shell: &Rc<RefCell<Shell>>, intents: Vec<CreateIntent>) -> Got<()> {
    let mut shell = shell.borrow_mut();
    let Shell { model, create, .. } = &mut *shell;
    let form = create.form_mut().ok_or("the form is open")?;
    for intent in intents {
        form.apply(model.session(), intent);
    }
    Ok(())
}

/// Each of the twelve figures set to a value of the user's own.
fn every_figure() -> Vec<CreateIntent> {
    Assumption::all()
        .filter(|a| *a != Assumption::SurvivorExpenseFactor)
        .map(|a| CreateIntent::SetFigure(a, Some(if a == Assumption::Correlation { 0.5 } else { 0.03 })))
        .collect()
}

#[test]
fn a_line_outside_the_fold_says_exactly_when_an_assumption_not_entered_keeps_the_plan_from_running() -> Got<()> {
    // #451, rule 15: a blocker is never hidden in the fold. Only a plan that can't be projected at all says so outside
    // it; what a figure not entered keeps from running otherwise is said in the fold.
    let blocker = "Some assumptions aren't entered yet";
    let whole = "so the plan can't be projected";
    // A UK couple as a new plan starts: published inflation, moderate return and survivor share, so it projects.
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    window.idle(30);
    assert!(!has_control(&window, "Inflation"), "the fold is closed");
    assert_eq!(text_starting(&window, blocker), None, "a new UK plan projects: no line");
    // Every figure entered: nothing blocks, so no line.
    apply_all(&shell, every_figure())?;
    window.idle(30);
    assert_eq!(text_starting(&window, blocker), None, "nothing blocks");
    // Inflation emptied: no projection can run.
    apply_all(&shell, vec![CreateIntent::SetFigure(Assumption::Inflation, None)])?;
    window.idle(30);
    let line = text_starting(&window, blocker).ok_or("the blocker line")?;
    assert!(line.contains(whole), "{line}");

    // A US couple: the pack publishes inflation, the most cautious tier's return and the survivor share (#593), so it
    // projects too. Its other tiers' returns are not entered, and that only keeps a plan with an account in one from
    // running, which is said where the run is refused.
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    apply_all(
        &shell,
        vec![
            CreateIntent::SetPack("us".to_owned()),
            CreateIntent::SetName("Test household".to_owned()),
            CreateIntent::SetRegion(Some("fl".to_owned())),
            CreateIntent::SetPersonName(0, "Alex".to_owned()),
            CreateIntent::SetBirth(0, Birth { year: 1970, month: 2, day: 1 }),
            CreateIntent::AddPerson,
            CreateIntent::SetPersonName(1, "Sam".to_owned()),
            CreateIntent::SetBirth(1, Birth { year: 1972, month: 6, day: 15 }),
            CreateIntent::Show(Step::Plan),
        ],
    )?;
    window.idle(30);
    assert!(!has_control(&window, "Inflation"), "the fold is closed");
    assert_eq!(text_starting(&window, blocker), None, "a new US plan projects: no line");
    // Inflation emptied: no projection can run, and the line says so.
    apply_all(&shell, vec![CreateIntent::SetFigure(Assumption::Inflation, None)])?;
    window.idle(30);
    let line = text_starting(&window, blocker).ok_or("the blocker line")?;
    assert!(line.contains(whole) && line.contains("see Assumptions"), "{line}");

    // A couple on the flat test pack, which publishes no survivor share (#431): even with every figure entered nothing
    // runs, and Create says the country has no published figure for it.
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    apply_all(
        &shell,
        vec![
            CreateIntent::SetPack("flat".to_owned()),
            CreateIntent::SetName("Test household".to_owned()),
            CreateIntent::SetPersonName(0, "Alex".to_owned()),
            CreateIntent::SetBirth(0, Birth { year: 1970, month: 2, day: 1 }),
            CreateIntent::AddPerson,
            CreateIntent::SetPersonName(1, "Sam".to_owned()),
            CreateIntent::SetBirth(1, Birth { year: 1972, month: 6, day: 15 }),
            CreateIntent::Show(Step::Plan),
        ],
    )?;
    window.idle(30);
    assert!(!has_control(&window, "Inflation"), "the fold is closed");
    let line = text_starting(&window, blocker).ok_or("the blocker line outside the closed fold")?;
    assert!(line.contains(whole) && line.contains("see Assumptions"), "a couple's plan can't run: {line}");
    apply_all(&shell, every_figure())?;
    window.idle(30);
    let line = text_starting(&window, blocker).ok_or("the blocker line with every figure entered")?;
    assert!(line.contains(whole), "the survivor share still keeps it from running: {line}");
    let said = "The share of spending that continues after the first death is not entered";
    if text_starting(&window, said).is_none() {
        press(&mut window, "Assumptions");
        window.idle(30);
    }
    assert!(text_starting(&window, said).is_some(), "the fold says the country has no published figure for the share");
    Ok(())
}

#[test]
fn the_household_step_folds_the_currency_and_the_start_and_says_what_they_are() -> Got<()> {
    // #429 rows 2 and 3, #432: both are filled in, so they fold away under a line that says them.
    let (_dir, mut window, _shell) = filled_on(Step::Household)?;
    // Long enough for a fold that opens to show what it holds.
    window.idle(30);
    assert!(has_control(&window, "Advanced: currency and start"), "the fold is a control");
    assert!(!has_control(&window, "Currency") && !has_control(&window, "Plan starts"), "closed, it hides both");
    let line = text_starting(&window, "Amounts are in").ok_or("the line above the fold")?;
    assert!(line.contains("GBP"), "it names the currency: {line}");
    // The keyboard reaches the fold and opens it on both fields.
    press(&mut window, "Advanced: currency and start");
    window.idle(30);
    assert!(has_control(&window, "Currency") && has_control(&window, "Plan starts"), "open, it shows both");
    Ok(())
}

#[test]
fn a_refused_advanced_person_field_keeps_what_was_sent_and_is_said_with_the_form_s_other_problems() -> Got<()> {
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    {
        let mut shell = shell.borrow_mut();
        let filled = uk_couple(&shell.model);
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        *form = filled;
        // A figure the pack refuses, as another caller could send it: the form itself asks no advanced field (#428).
        let field = "lump_sum_allowance_used".to_owned();
        form.apply(model.session(), CreateIntent::SetPersonPack(1, field, json!(-5.0)));
        form.apply(model.session(), CreateIntent::Show(Step::Plan));
    }
    window.idle(4);
    press(&mut window, "Create the household");
    let shell_now = shell.borrow();
    assert_eq!(shell_now.model.household(), None, "nothing was created");
    let form = shell_now.create.form().ok_or("the form stays open")?;
    assert_eq!(form.draft().people[1].pack.get("lump_sum_allowance_used"), Some(&json!(-5.0)), "the input is kept");
    // Step 2 has no field to say it beside, so it is said with the form's other problems, naming the field's path.
    assert_eq!(form.error("people[1].pack.lump_sum_allowance_used"), None, "not kept for a field the form hides");
    let said = form
        .other_problems()
        .iter()
        .find(|p| p.contains("lump_sum_allowance_used"))
        .ok_or("the problem is with the form's others")?
        .clone();
    drop(shell_now);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains(&said)), "the form shows it: {said} in {texts:?}");
    Ok(())
}

/// The value of the field labelled `label`, as the window's tree gives it.
fn field_value(window: &Fixture, label: &str) -> Option<String> {
    let field = window.by_label(label)?;
    window.tree().value_of(field.node).map(str::to_owned)
}

/// Whether any control's name starts with `start`.
fn has_control(window: &Fixture, start: &str) -> bool {
    let tree = window.tree();
    tree.keys().into_iter().any(|k| tree.name_of(k).is_some_and(|n| n.starts_with(start)))
}

/// The window with the Create form open and filled in as [`uk_couple`], on `step`.
fn filled_on(step: Step) -> Got<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    press(&mut window, "Create a household");
    {
        let mut shell = shell.borrow_mut();
        let filled = uk_couple(&shell.model);
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        *form = filled;
        form.apply(model.session(), CreateIntent::Show(step));
    }
    window.idle(4);
    Ok((dir, window, shell))
}

#[test]
fn removing_the_first_person_or_dependant_shows_the_next_ones_values_in_its_fields() -> Got<()> {
    // The plan step is drawn first, so its fields hold what they show before the person they are for is removed. Dates
    // are written for the system's region, so each field is compared with what Sam's own field showed before.
    let (_dir, mut window, _shell) = filled_on(Step::Plan)?;
    let sams_retirement = field_value(&window, "Retirement month, Sam").ok_or("Sam's retirement")?;
    assert_ne!(field_value(&window, "Retirement month, Alex"), Some(sams_retirement.clone()), "two months apart");
    press(&mut window, "Back: Dependants");
    press(&mut window, "Add a dependant");
    window.type_text("Kim").key(Key::Enter, Modifiers::NONE).idle(2);
    press(&mut window, "Remove dependant 1");
    assert_eq!(field_value(&window, "Name, dependant 1").as_deref(), Some("Kim"), "the second dependant moves up");
    press(&mut window, "Back: People");
    let sams_birth = field_value(&window, "Date of birth, person 2").ok_or("Sam's date of birth")?;
    assert_ne!(field_value(&window, "Date of birth, person 1"), Some(sams_birth.clone()), "two dates apart");
    press(&mut window, "Remove person 1");
    assert_eq!(field_value(&window, "Name, person 1").as_deref(), Some("Sam"), "the second person moves up");
    let born = field_value(&window, "Date of birth, person 1").unwrap_or_default();
    assert_eq!(born, sams_birth, "Sam's date of birth");
    assert!(!has_control(&window, "Name, person 2"), "one person is left");
    press(&mut window, "Next: Dependants");
    press(&mut window, "Next: The first plan");
    let retires = field_value(&window, "Retirement month, Sam").unwrap_or_default();
    assert_eq!(retires, sams_retirement, "Sam's retirement, not Alex's");
    let age = field_value(&window, "Life expectancy, Sam").unwrap_or_default();
    assert!(age.contains(&life_default(1972)?.to_string()), "Sam's default age: {age}");
    Ok(())
}

#[test]
fn a_date_of_birth_typed_after_the_plan_step_was_seen_moves_the_default_age_shown() -> Got<()> {
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    let before = field_value(&window, "Life expectancy, Alex").unwrap_or_default();
    assert!(before.contains(&life_default(1970)?.to_string()), "{before}");
    press(&mut window, "Back: Dependants");
    press(&mut window, "Back: People");
    type_into(&mut window, "Date of birth, person 1", "1940-02-01");
    press(&mut window, "Next: Dependants");
    press(&mut window, "Next: The first plan");
    let sent = shell.borrow().create.form().and_then(|f| f.life_expectancy(0)).ok_or("an age to send")?;
    let shown = field_value(&window, "Life expectancy, Alex").unwrap_or_default();
    assert!(shown.contains(&sent.to_string()), "the field shows the age that is sent, {sent}: {shown}");
    assert_ne!(Some(u64::from(sent)), life_default(1970).ok(), "the default moved with the year of birth");
    Ok(())
}

#[test]
fn a_refusal_on_two_steps_goes_to_the_earlier_and_names_each_step_once() -> Got<()> {
    let (_dir, mut window, shell) = filled_on(Step::Plan)?;
    {
        let mut shell = shell.borrow_mut();
        let Shell { model, create, .. } = &mut *shell;
        let form = create.form_mut().ok_or("the form is open")?;
        // Problems on the household (its name and its region, apart in path order), on the people and on the plan.
        for intent in [
            CreateIntent::SetName(String::new()),
            CreateIntent::SetRegion(None),
            CreateIntent::SetPersonName(1, String::new()),
            CreateIntent::SetPlanName(String::new()),
        ] {
            form.apply(model.session(), intent);
        }
    }
    window.idle(4);
    press(&mut window, "Create the household");
    assert_eq!(shell.borrow().create.form().map(CreateForm::step), Some(Step::Household), "the earliest step");
    let tree = window.tree();
    let notice = tree
        .keys()
        .into_iter()
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .find(|n| n.starts_with("The household was not created."))
        .ok_or("the notice of the steps with problems")?;
    assert_eq!(notice.matches("The household,").count(), 1, "each step named once: {notice}");
    Ok(())
}

#[test]
fn a_refusal_on_the_people_and_the_plan_goes_to_the_people() -> Got<()> {
    let (_dir, mut model) = empty_folder()?;
    let mut form = uk_couple(&model);
    form.apply(model.session(), CreateIntent::SetPersonName(1, String::new()));
    form.apply(model.session(), CreateIntent::SetPlanName(String::new()));
    form.apply(model.session(), CreateIntent::Show(Step::Plan));
    assert!(!form.create(&mut model), "refused");
    assert_eq!(form.step(), Step::People, "the earlier of the two steps with problems");
    Ok(())
}

#[test]
fn without_an_accessibility_client_the_form_brings_its_top_into_view_once() -> Got<()> {
    let (_dir, model) = empty_folder()?;
    let (mut window, shell) = window_of(model);
    window.ctx().disable_accesskit();
    {
        let mut shell = shell.borrow_mut();
        let Shell { model, create, .. } = &mut *shell;
        create.open(model.session(), None);
        assert!(create.reveals_top(), "a form that opens shows its top");
    }
    window.idle(4);
    assert!(!shell.borrow().create.reveals_top(), "and then leaves the scroll where the user puts it");
    Ok(())
}

/// Whether the group named `group` holds, at any depth, a node whose name starts with `start`.
fn group_holds(window: &Fixture, group: &str, start: &str) -> bool {
    let tree = window.tree();
    let named = |k| tree.name_of(k) == Some(group) && tree.role_of(k) == Some(Role::Node(AccessRole::Group));
    let Some(panel) = tree.keys().into_iter().find(|k| named(*k)) else { return false };
    let mut pending = tree.seen_children_of(panel);
    while let Some(key) = pending.pop() {
        if tree.name_of(key).is_some_and(|n| n.starts_with(start)) {
            return true;
        }
        pending.extend(tree.seen_children_of(key));
    }
    false
}

#[test]
fn each_step_s_fields_sit_in_its_panel_which_tab_enters_from_the_heading_and_the_buttons_stay_outside() -> Got<()> {
    let (_dir, model) = empty_folder()?;
    let (mut window, _shell) = window_of(model);
    press(&mut window, "Create a household");
    // Each step: its heading, its panel, its first field, its Back and Next, and what it adds to show the headings
    // inside the panel (the button, then the heading it brings).
    let steps = [
        ("Step 1 of 4", "Household details", "Household name", None, Some("Next: People"), None),
        (
            "Step 2 of 4",
            "People's details",
            "Name, person 1",
            Some("Back: The household"),
            Some("Next: Dependants"),
            Some(("Add a second person", "Person 2")),
        ),
        (
            "Step 3 of 4",
            "Dependants' details",
            "Add a dependant",
            Some("Back: People"),
            Some("Next: The first plan"),
            Some(("Add a dependant", "Dependant 1")),
        ),
        ("Step 4 of 4", "Plan details", "Plan name", Some("Back: Dependants"), None, None),
    ];
    for (heading, panel, field, back, next, add) in steps {
        assert!(focused_name(&window).starts_with(heading), "{heading} takes the focus: {}", focused_name(&window));
        assert!(group_holds(&window, panel, field), "{heading}: the {panel} group holds {field}");
        // Tab goes from the heading into the panel, to the step's first field.
        window.key(Key::Tab, Modifiers::NONE).idle(2);
        assert!(focused_name(&window).starts_with(field), "{heading}: Tab reaches {field}: {}", focused_name(&window));
        let mut inner = None;
        if let Some((button, added)) = add {
            press(&mut window, button);
            inner = Some(added);
        }
        let buttons = [back, next, Some("Create the household"), Some("Cancel")];
        for outside in std::iter::once(heading).chain(buttons.into_iter().flatten()) {
            assert!(has_control(&window, outside), "{heading}: {outside} is shown");
            assert!(!group_holds(&window, panel, outside), "{heading}: {outside} is outside the {panel} group");
        }
        // The step's headings nest: the panel's title under the step's heading, a heading inside the panel under the
        // panel's title, and none skips a level.
        let headings = crate::outline::headings_in_order(&window);
        let level = |start: &str| headings.iter().find(|(n, _)| n.starts_with(start)).and_then(|(_, l)| *l);
        assert!(level(panel) > level(heading), "{heading}: the panel's title is under it: {headings:?}");
        if let Some(inner) = inner {
            assert!(group_holds(&window, panel, inner), "{heading}: {inner} is inside the {panel} group");
            assert!(level(inner) > level(panel), "{heading}: {inner} is under the panel's title: {headings:?}");
        }
        let skipped = crate::outline::skipped_levels(&headings);
        assert_eq!(skipped, Vec::<String>::new(), "{heading}: no level skipped");
        if let Some(next) = next {
            press(&mut window, next);
        }
    }
    Ok(())
}

/// The accessible descriptions of the nodes whose names start with `start`: the field's, and its label's, which has none.
fn descriptions_starting(window: &Fixture, start: &str) -> Vec<String> {
    let tree = window.tree();
    tree.keys()
        .into_iter()
        .filter(|k| tree.name_of(*k).is_some_and(|n| n.starts_with(start)))
        .filter_map(|k| tree.description_of(k).map(str::to_owned))
        .collect()
}

#[test]
fn a_month_field_and_a_date_field_each_say_how_to_type_them_in_their_description() -> Got<()> {
    // Until the fields take the region's month form (#425), each says the form it takes (#470), and a screen reader
    // hears it with the field.
    let (_dir, window, _shell) = filled_on(Step::Plan)?;
    let month = descriptions_starting(&window, "Retirement month, Alex");
    assert!(month.iter().any(|d| d.contains("YYYY-MM") && !d.contains("YYYY-MM-DD")), "a month, not a day: {month:?}");
    // A day field shows the region's short date and reads it too, so its tip names that form as well as ISO.
    let _region = RegionGuard::set("en-GB");
    let example = retirecraft_ui::format::date_text(1960, 9, 21);
    assert!(!example.contains("1960-09"), "en-GB writes a day in its own form: {example}");
    let (_dir, window, _shell) = filled_on(Step::People)?;
    let day = descriptions_starting(&window, "Date of birth, person 1");
    assert!(day.iter().any(|d| d.contains("YYYY-MM-DD") && d.contains(&example)), "a day, both ways: {day:?}");
    Ok(())
}

#[test]
fn the_plan_starts_by_default_in_the_month_of_the_window_s_today() -> Got<()> {
    // The window's today, which its calendars open on, also gives the plan's start (#470): one clock, so a picture's
    // start and its calendars agree. A year no clock reads today, so only the window's today can give it.
    let today = craft::i18n::CalendarDate { year: 2041, month: 7, day: 15 };
    let (_dir, model) = empty_folder()?;
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.root(RootEnv::new().today(today)).overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    press(&mut window, "Create a household");
    let starts = shell.borrow().create.form().map(|form| form.draft().as_of).ok_or("the form is open")?;
    assert_eq!((i64::from(starts.year), starts.month), (today.year, u32::from(today.month)), "the plan starts then");
    Ok(())
}

/// #553: Create offers the US pack beside the UK's, and a narrowed list hides it (Create filters through `offered`).
#[test]
fn create_offers_the_us_pack_and_a_narrowed_list_hides_it() {
    let session = Session::without_store();
    let offers = |form: &CreateForm, id: &str| form.packs().iter().any(|p| p == id);
    let form = CreateForm::open(&session);
    assert!(offers(&form, "uk") && offers(&form, "us"), "{:?}", form.packs());
    let narrowed = retirecraft_ui::packs::offering(&["uk"], || CreateForm::open(&session));
    assert!(offers(&narrowed, "uk") && !offers(&narrowed, "us"), "{:?}", narrowed.packs());
}
