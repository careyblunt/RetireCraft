//! A new, empty household on every view (#392): one person, one scenario, and nothing else.

use craft::egui::accesskit::Role as AccessRole;
use craft::egui::vec2;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_money::Style;
use retirecraft_ops::{households, scenarios};
use retirecraft_store::Store;
use retirecraft_ui::format::money;
use retirecraft_ui::i18n::{set_lang, tr};
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::{Destination, Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

/// The id the empty household is made under.
const ID: &str = "empty";

/// A data folder with a new household made through ops as a person would make one: `create_household` with one person,
/// then `create_scenario` with that person's policy and assumptions, and nothing else. The shell is over the folder with
/// the household open on its scenario.
///
/// The assumptions are copied from the sample `uk-scotland-single` (`fixtures/households/uk-scotland-single.yaml`) for
/// now: #391 decides the defaults a new scenario gets (docs/07 §19 q12).
pub fn empty_household() -> std::io::Result<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || retirecraft_ops::Session::new(Store::new(root.clone())));
    let created = retirecraft_ops::call(
        model.session(),
        households::CREATE_HOUSEHOLD,
        json!({
            "id": ID,
            "name": "New household",
            "pack": "uk",
            "region": "eng",
            "currency": "GBP",
            "as_of": {"year": 2026, "month": 4},
            "people": [{"id": "alex", "name": "Alex", "birth": {"year": 1970, "month": 3, "day": 1}, "pack": {}}],
        }),
    );
    assert!(created.is_ok(), "{created:?}");
    model.apply(Intent::Open(Source::Stored(ID.to_owned())));
    let scenario = model.command(
        scenarios::CREATE_SCENARIO,
        json!({ "household": ID, "scenario": {
            "id": "plan",
            "name": "Plan",
            "people": {"alex": {"retirement": {"year": 2035, "month": 3}, "life_expectancy_age": 90}},
            "accounts": {},
            "entitlements": {},
            "streams": [],
            "events": [],
            "event_overrides": {},
            "assumptions": {
                "inflation": 0.025,
                "returns": {"very_aggressive": 0.08, "aggressive": 0.07, "moderate": 0.055, "conservative": 0.04, "very_conservative": 0.03},
                "volatility": {"very_aggressive": 0.2, "aggressive": 0.16, "moderate": 0.11, "conservative": 0.07, "very_conservative": 0.04},
                "shape": "LogNormal",
                "deterministic_rate": "Median",
                "correlation": {"Uniform": 1.0},
                "sweep_surplus_from": null,
                "reinvest_into": null,
                "survivor_expense_factor": 0.7
            },
            "drawdown": "Proportional",
            "moves": [],
            "annuities": [],
            "conversions": [],
            "spending_rule": "None",
            "stress": [],
            "pack": {},
            "display": {"real": true}
        }}),
    );
    assert!(scenario.is_ok(), "{scenario:?}");
    assert_eq!(model.scenario(), Some("plan"), "the new scenario is the current one");
    Ok((dir, model))
}

/// The empty household on `view`, in a window, drawn for a few frames.
fn shown(view: View) -> std::io::Result<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = empty_household()?;
    model.apply(Intent::Show(view));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let drawn = shell.clone();
    let mut fixture = Fixture::new(move |ui| drawn.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(6);
    Ok((dir, fixture, shell))
}

/// Every name the window's tree gives.
fn names(fixture: &Fixture) -> Vec<String> {
    let tree = fixture.tree();
    tree.keys().into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// What a results screen says in place of a result while the plan has nothing to project.
const NEEDS: &str = "What the plan still needs";

/// What each view of a new household says is missing, and the buttons it offers to add it. Preferences (Settings and
/// Figures) hold no household data, so they have nothing to be empty of.
fn empty_states(view: View) -> Option<(&'static [&'static str], &'static [&'static str])> {
    let means: &[&str] = &["Add spending", "Add an account", "Add income"];
    Some(match view {
        View::Overview | View::Uncertainty | View::CashFlow | View::TaxYear => (&[NEEDS], means),
        View::Withdrawals => (&[NEEDS, "No conversions: no money is moved between accounts."], means),
        // Spending's own need is added on the screen itself, with its "Add an expense".
        View::Spending => (
            &[NEEDS, "No essential expenses.", "No discretionary expenses."],
            &["Add an expense", "Add an account", "Add income"],
        ),
        View::Accounts => (&["No accounts yet."], &["Add an account"]),
        View::HomeAndDebts => (&["No property yet.", "No debts yet."], &["Add a property", "Add a debt"]),
        View::Income => (&["No income streams yet.", "No entitlements yet."], &["Add an income", "Add an entitlement"]),
        View::Events => (&["No events yet."], &["Add a shared event"]),
        View::Timeline => (&["No events yet."], &["Add an event"]),
        View::Scenarios => (&["No moves: the household stays in its region."], &["Add a move"]),
        View::Start | View::Settings | View::Figures => return None,
    })
}

#[test]
fn every_view_of_a_new_household_says_what_is_missing_and_offers_to_add_it_and_draws_no_zeros_as_a_result() {
    let zero = money("GBP", 0.0, Style::NoMinor);
    for destination in Destination::ALL.into_iter().filter(|d| *d != Destination::Preferences) {
        for view in destination.views().iter().copied() {
            let Some((lines, buttons)) = empty_states(view) else {
                panic!("{view:?} has no empty state listed");
            };
            let (_dir, window, shell) = shown(view).expect("the empty household in a data folder");
            let said = names(&window);
            for line in lines.iter().copied() {
                assert!(said.iter().any(|name| name.starts_with(tr(line))), "{view:?} says {line:?}: {said:?}");
            }
            for button in buttons.iter().copied() {
                let found = window.by_label(tr(button));
                assert!(
                    found.is_some_and(|b| window.tree().role_of(b.node) == Some(Role::Node(AccessRole::Button))),
                    "{view:?} offers a button {button:?}"
                );
            }
            // A zero is no result: what a results screen would draw from nothing is not drawn. The Scenarios screen's
            // spending slider says, rightly, that the saved spending is nothing a year.
            if view != View::Scenarios {
                assert!(!said.iter().any(|name| name.contains(&zero)), "{view:?} shows {zero} as a result: {said:?}");
            }
            let model = &mut shell.borrow_mut().model;
            let errors: Vec<_> = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).collect();
            assert!(errors.is_empty(), "{view:?} reports no error: {errors:?}");
            assert!(!said.iter().any(|name| name.contains("could not")), "{view:?} reads everything: {said:?}");
        }
    }
}

#[test]
fn a_results_screen_goes_to_the_screen_that_adds_what_the_plan_needs() {
    for (from, button, to) in [
        (View::Overview, "Add spending", View::Spending),
        (View::CashFlow, "Add an account", View::Accounts),
        (View::Timeline, "Add an event", View::Events),
    ] {
        let (_dir, mut window, shell) = shown(from).expect("the empty household in a data folder");
        let found = window.by_label(tr(button));
        assert!(found.is_some(), "{from:?} offers {button:?}");
        if let Some(found) = found {
            window.click(&found).idle(4);
        }
        assert_eq!(shell.borrow().model.view(), to, "{button:?} on {from:?}");
    }
}
