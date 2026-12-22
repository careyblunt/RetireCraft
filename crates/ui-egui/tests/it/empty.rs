//! A new, empty household on every view (#392): one person, one scenario, and nothing else.

use crate::{QUICK_PATHS, RUN_TIMEOUT, wait_until};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::vec2;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_money::Style;
use retirecraft_ops::{edit, events, households, scenarios};
use retirecraft_store::Store;
use retirecraft_ui::format::money;
use retirecraft_ui::i18n::{set_lang, tr, trf};
use retirecraft_ui::screens::compare::result_name;
use retirecraft_ui::screens::data::SpendingClass;
use retirecraft_ui::screens::spending::{SpendingIntent, SpendingModel};
use retirecraft_ui::screens::spending_run::Settings as SpendingSettings;
use retirecraft_ui::shell::model::ToastKind;
use retirecraft_ui::shell::{Destination, Intent, Shell, ShellModel, Source, View, key_overrides};
use serde_json::{Value, json};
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
    empty_household_with(json!(0.025))
}

/// [`empty_household`] with `inflation` as its scenario's inflation: `null` when it is not entered.
fn empty_household_with(inflation: Value) -> std::io::Result<(tempfile::TempDir, ShellModel)> {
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
                "inflation": inflation,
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

/// Runs `op` on the open household through the shell, as a screen's command does, and checks it was applied.
fn command(model: &mut ShellModel, op: &str, args: Value) {
    let done = model.command(op, args);
    assert!(done.is_ok(), "{op}: {done:?}");
}

/// A cash account of Alex's, with a balance.
fn add_account(model: &mut ShellModel) {
    let account = json!({
        "id": "savings", "owner": "alex", "name": "Savings", "kind": "uk.cash", "role": "Cash", "fee": 0.0,
        "allocation": "VeryConservative",
        "observations": [{"as_of": {"year": 2026, "month": 4}, "balance": 40000.0, "cost_basis": null, "source": "Manual"}],
        "pack": {},
    });
    command(model, edit::ADD_ACCOUNT, json!({ "household": ID, "account": account }));
}

/// Living costs in the plan, added as a user adds them: in the Spending screen's "Add or change an expense" task, on a
/// new expense, its fields typed and the expense confirmed (#501).
fn add_expense(model: &mut ShellModel) {
    let mut spending = SpendingModel::default();
    spending.refresh(model);
    spending.apply(model, SpendingIntent::OpenExpenseTask);
    let opened = spending.expense_task().map(|t| t.draft.clone());
    assert!(opened.is_some(), "the expense task opens");
    let Some(mut draft) = opened else { return };
    draft.name = "Living costs".to_owned();
    draft.amount = Some(20_000.0);
    draft.class = SpendingClass::Essential;
    spending.apply(model, SpendingIntent::EditExpense(draft));
    spending.apply(model, SpendingIntent::ConfirmExpense);
    let refused = spending.expense_task().and_then(|t| t.problem.clone());
    assert!(spending.expense_task().is_none(), "the expense is added: {refused:?} {:?}", spending.problem());
}

/// The household as made, with `edit` applied, on `view` in a window, drawn once the runs the view starts have landed.
fn shown_with(
    view: View,
    edit: impl FnOnce(&mut ShellModel),
) -> std::io::Result<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    let (dir, mut model) = empty_household()?;
    edit(&mut model);
    model.set_spending_settings(SpendingSettings { paths: Some(QUICK_PATHS), ..SpendingSettings::default() });
    model.apply(Intent::Show(view));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let drawn = shell.clone();
    let mut fixture = Fixture::new(move |ui| drawn.borrow_mut().show(ui));
    fixture.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    settle(&mut fixture, &shell);
    Ok((dir, fixture, shell))
}

/// The empty household on `view`.
fn shown(view: View) -> std::io::Result<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    shown_with(view, |_| {})
}

/// Draws until the runs the view shown starts have landed: a screen that has nothing to project starts none.
fn settle(fixture: &mut Fixture, shell: &Rc<RefCell<Shell>>) {
    let view = shell.borrow().model.view();
    {
        let model = &mut shell.borrow_mut().model;
        let blocked = model.needs().len() == 2;
        match view {
            View::Overview if !blocked => {
                if let Some(screen) = model.projection() {
                    screen.set_paths(QUICK_PATHS);
                    screen.wait();
                }
            }
            View::Uncertainty if !blocked => {
                if let Some(screen) = model.uncertainty() {
                    screen.set_paths(QUICK_PATHS);
                    screen.wait();
                }
            }
            View::CashFlow | View::TaxYear | View::Withdrawals if !blocked => {
                if let Some(run) = model.cash_flow() {
                    run.wait();
                }
            }
            _ => {}
        }
    }
    let landed = wait_until(RUN_TIMEOUT, || {
        fixture.idle(1);
        let model = &mut shell.borrow_mut().model;
        !model.compare_run().is_some_and(|run| run.running()) && !model.spending().is_some_and(|run| run.running())
    });
    assert!(landed, "the runs of {view:?} land");
    fixture.idle(6);
}

/// Every name the window's tree gives, but its sliders': a slider's value says what is set, not a result.
fn names(fixture: &Fixture) -> Vec<String> {
    let tree = fixture.tree();
    tree.keys()
        .into_iter()
        .filter(|k| tree.role_of(*k) != Some(Role::Node(AccessRole::Slider)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect()
}

/// What a results screen says in place of a result, or above it, while the plan still needs something.
const NEEDS: &str = "What the plan still needs";

/// What a results screen says in place of what is measured against spending, while the plan has none.
const NEEDS_SPENDING: &str = "Whether spending is paid in full, and the share of paths that last";

/// What the Overview and Uncertainty say of the share of paths that last.
const LAST: &str = "Simulated paths that last";

/// What each view of a new household says is missing, and the buttons it offers to add it. Preferences (Settings and
/// Figures) hold no household data, so they have nothing to be empty of.
fn empty_states(view: View) -> Option<(&'static [&'static str], &'static [&'static str])> {
    let means: &[&str] = &["Add spending", "Add an account", "Add income"];
    Some(match view {
        View::Overview | View::Uncertainty | View::CashFlow | View::TaxYear | View::NetWorth => (&[NEEDS], means),
        View::Withdrawals => (&[NEEDS, "No conversions: no money is moved between accounts."], means),
        // Spending's own need is added on Expenses, in the expense task its tile opens, which says there is nothing yet;
        // the hub's chart, the projection's spending, says in its place what the plan still needs, linking to the rest
        // (#501, #508).
        View::Expenses => (&[NEEDS, "Nothing yet"], &["Add or change an expense", "Add an account", "Add income"]),
        // The Spending rule tab says what the plan still needs, with a link to add spending on Expenses (#508).
        View::SpendingRule => (
            &[NEEDS, "No rule set"],
            &[
                "Set the spending rule",
                "Change the sustainable spending search",
                "Add spending",
                "Add an account",
                "Add income",
            ],
        ),
        // The hub's chart says there is nothing to chart, the account tile that there is nothing yet, and the
        // contributions tile what it needs first; an account is added in its task (#480).
        View::Accounts => (
            &["Nothing is recorded yet, so there is nothing to chart.", "Nothing yet", "Needs an account first"],
            &["Add or change an account"],
        ),
        // The hub says there is no net worth yet and nothing owed; the property and debt tiles that there is nothing
        // yet, and the value tile what it needs first; each is added in its task (#481).
        View::HomeAndDebts => (
            &[
                "No net worth yet",
                "No debt is recorded, so nothing is owed.",
                "Nothing yet",
                "Needs a property or debt first",
            ],
            &["Add or change a property", "Add or change a debt", "Record a value or balance"],
        ),
        // An income, a pension income and an annuity purchase are added in their tasks: the income and pension income
        // tiles say there is none, and the annuity tile what it needs first (#455, #572, #456).
        View::Income => (
            &["Nothing yet", "Needs a pension pot or retirement account first"],
            &["Add or change an income", "Add or change a pension income", "Add or change an annuity purchase"],
        ),
        // An event is added in its task: the tile says there is none (#504).
        View::Events => (&["No events yet.", "Nothing yet"], &["Add or change an event"]),
        View::Timeline => (&["No events yet."], &["Add an event"]),
        // Two scenarios, so they are compared: the comparison says what they still need in place of its key results.
        View::Scenarios => {
            (&[NEEDS, "No moves: the household stays in its region."], &["Add a move", "Add an account"])
        }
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
            let (_dir, window, shell) = shown_with(view, |model| {
                if view == View::Scenarios {
                    let args = json!({ "household": ID, "from": "plan", "id": "other", "name": "Other" });
                    command(model, scenarios::CLONE_SCENARIO, args);
                }
            })
            .expect("the empty household in a data folder");
            crate::shell::named_by_its_heading(&window, view);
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
            // A zero is no result: what a results screen would draw from nothing is not drawn.
            assert!(!said.iter().any(|name| name.contains(&zero)), "{view:?} shows {zero} as a result: {said:?}");
            let model = &mut shell.borrow_mut().model;
            let errors: Vec<_> = model.take_toasts().into_iter().filter(|t| t.kind == ToastKind::Error).collect();
            assert!(errors.is_empty(), "{view:?} reports no error: {errors:?}");
            assert!(!said.iter().any(|name| name.contains("could not")), "{view:?} reads everything: {said:?}");
        }
    }
}

/// Whether the window shows a name that starts with `text`.
fn says(window: &Fixture, text: &'static str) -> bool {
    names(window).iter().any(|name| name.starts_with(tr(text)))
}

#[test]
fn expenses_says_what_the_plan_needs_in_place_of_its_chart_on_a_new_household() {
    // Nothing can be projected, so the chart is replaced, not drawn empty under a notice that it is worked out without
    // what is missing (#508).
    let (_dir, window, _shell) = shown(View::Expenses).expect("the empty household in a data folder");
    let said = names(&window);
    let replaced = |name: &String| name.contains(tr("so none are shown until it has these"));
    assert!(said.iter().any(replaced), "the needs replace the chart: {said:?}");
    let without = |name: &String| name.contains(tr("The results below are worked out without it."));
    assert!(!said.iter().any(without), "no chart is drawn under them: {said:?}");
    assert!(!says(&window, "Nothing is recorded yet"), "nor an empty chart: {said:?}");
}

#[test]
fn what_the_plan_needs_follows_the_household_through_edits_and_undo() {
    let (_dir, mut window, shell) = shown(View::Overview).expect("the empty household in a data folder");
    assert!(says(&window, NEEDS), "the empty plan says what it needs");
    {
        let model = &mut shell.borrow_mut().model;
        add_account(model);
        add_expense(model);
    }
    settle(&mut window, &shell);
    assert!(!says(&window, NEEDS), "with an account and spending, nothing is missing");
    assert!(says(&window, LAST), "and the results show: {:?}", names(&window));
    shell.borrow_mut().model.apply(Intent::Undo);
    settle(&mut window, &shell);
    assert!(says(&window, NEEDS) && says(&window, NEEDS_SPENDING), "undoing the expense brings the need back");
    assert!(!says(&window, LAST), "and the share of paths that last goes");
}

#[test]
fn a_plan_with_an_event_alone_is_projected() {
    let event = json!({
        "id": "fees", "name": "Course fees", "category": "Education", "about": null, "start": "PlanStart",
        "end": {"For": {"months": 24}}, "note": "",
        "effects": [{"Flow": {
            "direction": "Expense", "annual_amount": 5000.0, "growth": {"Inflation": {"floor": null, "cap": null}},
            "class": "Essential", "character": "Earnings", "counterparty": null,
        }}],
    });
    let (_dir, window, _shell) = shown_with(View::Overview, |model| {
        command(model, events::ADD_EVENT, json!({ "household": ID, "scope": "household", "event": event }));
    })
    .expect("the empty household in a data folder");
    assert!(!says(&window, NEEDS), "an event may bring money in or out, so nothing is said to be missing");
    assert!(says(&window, LAST), "and the plan is projected: {:?}", names(&window));
}

#[test]
fn a_plan_missing_one_thing_shows_its_results_under_what_it_still_needs() {
    // An account and no spending: the account's growth is real, but nothing measured against spending is.
    for view in [View::Overview, View::Uncertainty, View::CashFlow] {
        let (_dir, window, _shell) = shown_with(view, add_account).expect("the empty household in a data folder");
        assert!(
            says(&window, NEEDS) && window.by_label(tr("Add spending")).is_some(),
            "{view:?} names what is missing"
        );
        assert!(window.by_label(tr("Add an account")).is_none(), "{view:?} asks only for what is missing");
        assert!(says(&window, NEEDS_SPENDING), "{view:?} says why no share of paths that last is shown");
        assert!(!says(&window, LAST), "{view:?} shows no share of paths that last");
    }
    let (_dir, window, _shell) = shown_with(View::Overview, add_account).expect("the empty household in a data folder");
    assert!(says(&window, "Net worth"), "the Overview's net worth is shown: {:?}", names(&window));
    // Spending and nothing to pay it from: money runs out at once, which is a real result.
    let (_dir, window, _shell) = shown_with(View::Overview, add_expense).expect("the empty household in a data folder");
    assert!(says(&window, NEEDS) && window.by_label(tr("Add an account")).is_some(), "Overview names what is missing");
    assert!(says(&window, LAST), "and its results show: {:?}", names(&window));
}

#[test]
fn a_button_of_what_is_missing_opens_the_form_that_adds_it() {
    for (from, button, to, form, first) in [
        // The expense task opens on a new expense, its heading taking the focus (#501).
        (View::Overview, "Add spending", View::Expenses, "Add the expense", "Expenses: add or change an expense"),
        // The account task opens on a new account, its heading taking the focus (#474).
        (View::CashFlow, "Add an account", View::Accounts, "Add the account", "Accounts: add or change an account"),
        // The income task opens on a new income, its heading taking the focus (#455).
        (View::Uncertainty, "Add income", View::Income, "Add the income", "Income: add or change an income"),
        // The event task opens on a new event, its heading taking the focus (#504).
        (View::Timeline, "Add an event", View::Events, "Add the event", "Events: add or change an event"),
    ] {
        let (_dir, mut window, shell) = shown(from).expect("the empty household in a data folder");
        let found = window.by_label(tr(button));
        assert!(found.is_some(), "{from:?} offers {button:?}");
        if let Some(found) = found {
            window.click(&found).idle(6);
        }
        assert_eq!(shell.borrow().model.view(), to, "{button:?} on {from:?}");
        assert!(window.by_label(tr(form)).is_some(), "{button:?} opens the form: {:?}", names(&window));
        let focused = crate::accounts::focused_name(&window);
        assert!(focused.starts_with(tr(first)), "{button:?} puts the focus on the form's first field: {focused:?}");
    }
}

#[test]
fn a_comparison_judges_each_scenario_on_what_it_has() {
    // Plan, with spending and nothing to pay for it from, beside Other, copied while it was empty, with nothing.
    let (_dir, window, _shell) = compared(|_| {}).expect("the empty household in a data folder");
    let said = names(&window);
    let key = |name: &str| said.iter().any(|n| n.starts_with(name));
    for scenario in ["Other", "Plan"] {
        let title = trf("What {scenario} still needs", &[("scenario", scenario)]);
        assert!(key(&title), "{scenario}'s needs are named: {said:?}");
    }
    assert!(!key(tr(NEEDS)), "Plan has results of its own, so they are not replaced: {said:?}");
    let none = tr("Its results would show only what is missing, so none are shown until it has these.");
    assert!(said.iter().any(|n| n.contains(none)), "Other's notice says it has no results: {said:?}");
    assert!(key(&result_name("shortfall_total")), "the comparison's results show: {said:?}");
    assert!(key(tr("no result: nothing to project yet")), "Other's cells say it has nothing to project: {said:?}");
    // Plan's own results may be £0, a real result for a plan with nothing to pay from; Other's cells would say how they
    // differ from Plan's, and none is a £0 drawn from nothing.
    let zero = money("GBP", 0.0, Style::NoMinor);
    let from_nothing = format!("{zero} (");
    assert!(!said.iter().any(|n| n.starts_with(&from_nothing)), "Other shows no {zero} from nothing: {said:?}");
    // Third has income and no spending: its results are real, but not what is measured against spending.
    let (_dir, window, _shell) = compared(|model| {
        let args = json!({ "household": ID, "from": "other", "id": "third", "name": "Third" });
        command(model, scenarios::CLONE_SCENARIO, args);
        let stream = json!({
            "id": "pension", "name": "Pension", "owner": "alex", "direction": "Income", "annual_amount": 12000.0,
            "start": "PlanStart", "end": "PlanEnd", "growth": {"Inflation": {"floor": null, "cap": null}},
            "survivor_percentage": null, "kind": "General", "character": "Earnings", "class": "Essential",
        });
        command(model, scenarios::ADD_STREAM, json!({ "household": ID, "scenario": "third", "stream": stream }));
    })
    .expect("the empty household in a data folder");
    let said = names(&window);
    let measured = tr("not measured: no spending yet");
    assert!(said.iter().any(|n| n == measured), "Third's spending-measured cells say why they are empty: {said:?}");
}

/// The Scenarios screen comparing Plan, given spending, with Other, copied before it was, after `edit`.
fn compared(edit: impl FnOnce(&mut ShellModel)) -> std::io::Result<(tempfile::TempDir, Fixture, Rc<RefCell<Shell>>)> {
    shown_with(View::Scenarios, |model| {
        let args = json!({ "household": ID, "from": "plan", "id": "other", "name": "Other" });
        command(model, scenarios::CLONE_SCENARIO, args);
        add_expense(model);
        edit(model);
    })
}

#[test]
fn a_new_household_with_inflation_not_entered_says_what_the_plan_needs_not_that_it_cannot_run() {
    // What the plan needs comes first: with nothing to project, no run is started, so none is refused.
    let refused = ["can't run until", "can't be run until"];
    for view in
        [View::Overview, View::Uncertainty, View::CashFlow, View::Withdrawals, View::Expenses, View::SpendingRule]
    {
        let (_dir, mut model) = empty_household_with(Value::Null).expect("the empty household in a data folder");
        model.apply(Intent::Show(view));
        let shell = Rc::new(RefCell::new(Shell::new(model)));
        let drawn = shell.clone();
        let mut window = Fixture::new(move |ui| drawn.borrow_mut().show(ui));
        window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
        settle(&mut window, &shell);
        let said = names(&window);
        assert!(says(&window, NEEDS), "{view:?} says what the plan still needs: {said:?}");
        assert!(
            !said.iter().any(|name| refused.iter().any(|r| name.contains(r))),
            "{view:?} says no run was refused: {said:?}"
        );
    }
}

#[test]
fn with_no_pension_the_annuity_task_says_so_saves_nothing_and_links_to_assets_and_debts() {
    let (_dir, mut window, shell) = shown(View::Income).expect("the empty household in a data folder");
    let tile = window.by_label(tr("Add or change an annuity purchase"));
    assert!(tile.is_some(), "the annuity tile is offered: {:?}", names(&window));
    if let Some(tile) = tile {
        window.click(&tile).idle(6);
    }
    let generation = shell.borrow().model.generation();
    let confirm = window.by_label(tr("Add the annuity purchase"));
    assert!(confirm.is_some(), "the task opens: {:?}", names(&window));
    if let Some(confirm) = confirm {
        window.click(&confirm).idle(4);
    }
    assert_eq!(shell.borrow().model.generation(), generation, "confirm saves nothing");
    let link = window.by_label(tr("Add a pension pot or retirement account on Assets and debts"));
    assert!(link.is_some(), "the task links to where a pension is added: {:?}", names(&window));
    let said = crate::accounts::said_after(&mut window, 6, |window| {
        if let Some(link) = link {
            window.click(&link).idle(6);
        }
    });
    assert_eq!(shell.borrow().model.view(), View::Accounts, "the link opens Assets and debts");
    assert!(window.by_label(tr("Add the account")).is_some(), "with a new account's form: {:?}", names(&window));
    // The task's heading takes the focus and is said (#573).
    let heading = crate::account_task::HEADING;
    assert_eq!(crate::accounts::focused_name(&window), heading, "its heading takes the focus");
    assert!(said.iter().any(|s| s.starts_with(heading)), "and is said: {said:?}");
}

#[test]
fn a_pension_added_through_the_link_is_chosen_in_the_untouched_annuity_task_on_coming_back() {
    let (_dir, mut window, shell) = shown(View::Income).expect("the empty household in a data folder");
    if let Some(tile) = window.by_label(tr("Add or change an annuity purchase")) {
        window.click(&tile).idle(6);
    }
    if let Some(link) = window.by_label(tr("Add a pension pot or retirement account on Assets and debts")) {
        window.click(&link).idle(6);
    }
    assert_eq!(shell.borrow().model.view(), View::Accounts, "the link opens Assets and debts");
    let pension = json!({
        "id": "sipp", "owner": "alex", "name": "Alex SIPP", "kind": "uk.sipp", "role": "PreTaxPension", "fee": 0.004,
        "allocation": "Moderate",
        "observations": [{"as_of": {"year": 2026, "month": 4}, "balance": 200000.0, "cost_basis": null, "source": "Manual"}],
        "pack": {},
    });
    command(&mut shell.borrow_mut().model, edit::ADD_ACCOUNT, json!({ "household": ID, "account": pension }));
    shell.borrow_mut().model.apply(Intent::Show(View::Income));
    window.idle(6);
    let tree = window.tree();
    let from = window.by_label(tr("Bought from")).and_then(|f| tree.value_of(f.node).map(str::to_owned));
    assert_eq!(from.as_deref(), Some("Alex SIPP"), "the task, still open, buys from the pension added");
    assert!(
        window.by_label(tr("Add a pension pot or retirement account on Assets and debts")).is_none(),
        "and no longer asks for one"
    );
}
