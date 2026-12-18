//! Net worth (#537, epic #533 N1–N7): its own destination in Check, between Timeline and Cash flow. Its layers add up
//! to the projection's net worth, "Today" falls between the last recorded month and the first projected period, the
//! key figures take each person's retirement from the period they retire in, its links go where they say, and its layer
//! switches and years shown work on it.

use crate::QUICK_PATHS;
use crate::accounts::{Got, UK, focused_name, record_elsewhere, tab_to, uk_shell, window_over};
use crate::events::pick;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::facts::ADD_LIABILITY;
use retirecraft_ops::project::Output;
use retirecraft_ui::format::month_text;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::net_worth::{NetWorthModel, debts_layer, property_layer};
use retirecraft_ui::screens::net_worth_view::NetWorthScreen;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Destination, ShellModel, View};
use serde_json::json;

/// `n` months before `month`.
fn months_before(month: Month, n: i32) -> Month {
    let count = month.year * 12 + i32::try_from(month.month).unwrap_or(1) - 1 - n;
    Month { year: count.div_euclid(12), month: u32::try_from(count.rem_euclid(12) + 1).unwrap_or(1) }
}

/// The England sample with a history: its first account recorded two years and three months before the household's
/// month too, and a loan recorded a year before it and at it.
fn with_history() -> Got<(tempfile::TempDir, ShellModel)> {
    let (dir, mut shell) = uk_shell()?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let account = household.accounts.first().map(|a| a.id.clone()).ok_or("an account")?;
    let as_of = household.as_of;
    record_elsewhere(&mut shell, &account, months_before(as_of, 24), 1000.0)?;
    record_elsewhere(&mut shell, &account, months_before(as_of, 3), 2000.0)?;
    let year_ago = months_before(as_of, 12);
    let loan = json!({
        "id": "car", "name": "Car loan", "kind": "Loan", "owners": [["ellis", 1.0]],
        "observations": [{ "as_of": year_ago, "balance": 12000.0 }, { "as_of": as_of, "balance": 9000.0 }],
        "rate": [{ "from": year_ago, "annual_rate": 0.06 }],
        "repayment": { "Payment": { "monthly": 300.0 } },
        "secured_on": null,
    });
    shell.command(ADD_LIABILITY, json!({ "household": UK, "liability": loan }))?;
    Ok((dir, shell))
}

/// The model the screen builds over `shell`, and the projection it reads.
fn model_of(shell: &mut ShellModel) -> Got<(NetWorthModel, Output)> {
    if let Some(screen) = shell.projection() {
        screen.set_paths(QUICK_PATHS);
    }
    let mut screen = NetWorthScreen::default();
    screen.refresh(shell);
    let model = screen.model().cloned().ok_or("the screen read a result")?;
    let output = shell.projection().and_then(|s| s.output().cloned()).ok_or("a result")?;
    Ok((model, output))
}

/// The names of the nodes of `role`.
fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// The chart's name: its heading, then what it shows in words.
fn summary(window: &Fixture) -> String {
    names_of(window, AccessRole::Image).into_iter().find(|n| n.starts_with("Net worth by kind")).unwrap_or_default()
}

/// Tabs to the control named `start` and presses `key`.
fn press_by_keyboard(window: &mut Fixture, start: &str, key: Key) {
    let reached = tab_to(window, start);
    assert!(focused_name(window).starts_with(start), "Tab reaches {start}: {reached:?}");
    window.key(key, Modifiers::NONE).idle(4);
}

#[test]
fn at_each_projected_period_the_layers_add_up_to_the_projection_s_net_worth() -> Got<()> {
    let (_dir, mut shell) = with_history()?;
    let (model, output) = model_of(&mut shell)?;
    assert!(!output.periods.is_empty());
    for (i, period) in output.periods.iter().enumerate() {
        let at = model.recorded + i;
        let sum: f64 = model.series.iter().filter_map(|(_, values)| values.get(at)).sum();
        // Each part is rounded once, and the net worth once.
        let parts = period.accounts.len() + period.properties.len() + period.debts.len();
        let room = 0.005 * (parts as f64 + 1.0) + 1e-6;
        assert!((sum - period.net_worth).abs() <= room, "{}: {sum} against {}", period.label, period.net_worth);
    }
    let layer = |name: &str| model.series.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_default();
    assert!(layer(debts_layer()).iter().any(|v| *v < 0.0), "debts are below zero");
    assert!(layer(property_layer()).iter().any(|v| *v > 0.0), "property above it");
    Ok(())
}

#[test]
fn today_falls_between_the_last_recorded_month_and_the_first_projected_period() -> Got<()> {
    let (_dir, mut shell) = with_history()?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let (model, output) = model_of(&mut shell)?;
    let recorded: Vec<Month> = household
        .accounts
        .iter()
        .flat_map(|a| a.observations.iter().map(|o| o.as_of))
        .chain(household.liabilities.iter().flat_map(|d| d.observations.iter().map(|o| o.as_of)))
        .chain(household.properties.iter().flat_map(|p| p.observations.iter().map(|o| o.as_of)))
        .filter(|m| *m <= household.as_of)
        .collect();
    let last = recorded.iter().max().copied().ok_or("something recorded")?;
    assert!(model.recorded >= 3, "the history's months: {:?}", model.labels);
    assert_eq!(model.labels.get(model.recorded - 1), Some(&month_text(last)), "the last recorded month before it");
    let first = output.periods.first().map(|p| p.label.clone()).ok_or("a period")?;
    assert_eq!(model.labels.get(model.recorded), Some(&first), "the first projected period after it");
    // Placed by date: later is further right, and the history is spaced by its months.
    assert!(model.places.windows(2).all(|w| w[0] < w[1]), "{:?}", model.places);
    let gap = |a: usize| model.places[a + 1] - model.places[a];
    assert!(gap(0) > gap(model.recorded - 2), "two years ago lies further back than three months: {:?}", model.places);
    let (mut window, _shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    let said = summary(&window);
    let today = format!("Today: recorded to {}, projected from {first}.", month_text(last));
    assert!(said.contains(&today), "the chart says it: {said}");
    Ok(())
}

#[test]
fn net_worth_sits_in_check_between_timeline_and_cash_flow_and_the_keyboard_opens_it() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let (mut window, shell) = window_over(shell, View::Timeline);
    // The rail's entries down the screen, each with its top.
    let tree = window.tree();
    let mut rows: Vec<(f32, String)> = tree
        .with_role(Role::Node(AccessRole::Button))
        .into_iter()
        .filter_map(|k| Some((tree.bounds_of(k)?.top(), tree.name_of(k)?.to_owned())))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |d: Destination| rows.iter().position(|(_, name)| name == d.title());
    let (timeline, net_worth, cash) = (at(Destination::Timeline), at(Destination::NetWorth), at(Destination::CashFlow));
    assert!(timeline.is_some() && net_worth.is_some() && cash.is_some(), "{rows:?}");
    let next = |a: Option<usize>| a.map(|a| a + 1);
    assert!(next(timeline) == net_worth && next(net_worth) == cash, "Timeline, Net worth, Cash and tax: {rows:?}");
    assert_eq!(Destination::NetWorth.group(), Destination::Timeline.group(), "in Check");
    press_by_keyboard(&mut window, Destination::NetWorth.title(), Key::Enter);
    assert_eq!(shell.borrow().model.view(), View::NetWorth, "Enter on its entry opens it");
    Ok(())
}

#[test]
fn its_links_go_to_where_each_part_is_changed_and_overview_and_accounts_link_to_it() -> Got<()> {
    for (link, view) in [("Go to Accounts", View::Accounts), ("Go to Home and debts", View::HomeAndDebts)] {
        let (_dir, shell) = uk_shell()?;
        let (mut window, shell) = window_over(shell, View::NetWorth);
        press_by_keyboard(&mut window, link, Key::Enter);
        assert_eq!(shell.borrow().model.view(), view, "{link}");
    }
    let (_dir, shell) = uk_shell()?;
    let (mut window, shell) = window_over(shell, View::Overview);
    press_by_keyboard(&mut window, "See what net worth is made of", Key::Enter);
    assert_eq!(shell.borrow().model.view(), View::NetWorth, "Overview's link");
    let (_dir, shell) = uk_shell()?;
    let (mut window, shell) = window_over(shell, View::Accounts);
    press_by_keyboard(&mut window, "About this chart", Key::Enter);
    press_by_keyboard(&mut window, "Go to Net worth", Key::Enter);
    assert_eq!(shell.borrow().model.view(), View::NetWorth, "Accounts' line");
    Ok(())
}

#[test]
fn net_worth_at_retirement_is_of_the_period_each_person_retires_in() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, output) = model_of(&mut shell)?;
    assert!(!model.retirements.is_empty(), "the sample's people retire within the plan");
    let starts: Vec<Month> = output
        .periods
        .iter()
        .map(|p| {
            let (year, month) = p.start.split_once('-').unwrap_or_default();
            Month { year: year.parse().unwrap_or_default(), month: month.parse().unwrap_or_default() }
        })
        .collect();
    for at in &model.retirements {
        let j = at.period - model.recorded;
        assert!(starts[j] <= at.month, "{} retires in or after its start", at.person);
        assert!(starts.get(j + 1).is_none_or(|next| at.month < *next), "{} retires before the next", at.person);
        assert_eq!(at.amount, output.periods[j].net_worth, "{}: the period's net worth", at.person);
        assert_eq!(at.label, output.periods[j].label);
    }
    let (window, _shell) = window_over(shell, View::NetWorth);
    // Each figure is said in full, as its label's name, while its label on screen is short.
    let names = names_of(&window, AccessRole::Label);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    for at in &model.retirements {
        let start = format!("At {}'s retirement, aged", at.person);
        let line = names.iter().find(|t| t.starts_with(&start)).ok_or(format!("{start}: {names:?}"))?;
        assert!(line.contains(&format!("in tax year {}:", at.label)), "{line}");
        let shown = format!("At {}'s retirement (", at.person);
        let label = texts.iter().find(|t| t.starts_with(&shown)).ok_or(format!("{shown}: {texts:?}"))?;
        assert!(label.contains(&at.label) && line.len() > label.len(), "{label} is shorter than {line}");
    }
    Ok(())
}

/// The height of a painted rectangle over its width.
fn tallness(rect: Rect) -> f32 {
    rect.height() / rect.width().max(1.0)
}

/// The bounds of the chart picture whose name starts with `heading`.
fn picture(window: &Fixture, heading: &str) -> Option<Rect> {
    let tree = window.tree();
    tree.with_role(Role::Node(AccessRole::Image))
        .into_iter()
        .find(|k| tree.name_of(*k).is_some_and(|n| n.starts_with(heading)))
        .and_then(|k| tree.bounds_of(k))
}

#[test]
fn the_chart_is_the_destination_s_output_taller_than_a_chart_over_tiles_and_than_its_figures() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let (window, _shell) = window_over(shell, View::NetWorth);
    let shown = picture(&window, "Net worth by kind").ok_or("the net worth picture")?;
    // The key figures: from the top of "Now" to the foot of the lowest amount over the picture.
    let texts = window.texts();
    let now = texts.iter().find(|t| t.text == "Now").ok_or("the figure Now")?.rect;
    let foot = texts
        .iter()
        .filter(|t| t.rect.top() >= now.top() && t.rect.bottom() < shown.top() && t.text.starts_with('£'))
        .map(|t| t.rect.bottom())
        .fold(now.bottom(), f32::max);
    let figures = foot - now.top();
    assert!(figures > now.height(), "each label has its amount under it");
    assert!(shown.height() > 2.0 * figures, "the picture {shown:?} is well over the figures' {figures}");
    // A chart over tiles at the normal height: Cash flow's, once its run has landed.
    let (_dir, window, _shell) = crate::cash_flow::landed(View::CashFlow)?;
    let other = picture(&window, "Money in and out by tax year")
        .ok_or(format!("Cash flow's picture: {:?}", names_of(&window, AccessRole::Image)))?;
    assert!(
        tallness(shown) > tallness(other),
        "Net worth's {shown:?} is taller for its width than Cash flow's {other:?}"
    );
    Ok(())
}

#[test]
fn a_layer_hidden_and_the_next_ten_years_shown_change_what_the_chart_says() -> Got<()> {
    let (_dir, mut shell) = with_history()?;
    let (model, output) = model_of(&mut shell)?;
    let (mut window, _shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    assert!(summary(&window).contains("Property from"), "{}", summary(&window));
    press_by_keyboard(&mut window, property_layer(), Key::Space);
    let said = summary(&window);
    assert!(said.contains("Hidden: Property"), "{said}");
    assert!(said.contains("Total net worth (of what is shown)"), "the total is of what is shown: {said}");
    assert!(!said.contains("Property from"), "{said}");
    // The next ten years start at Today, not at the first recorded month.
    pick(&mut window, "Years shown", "Next ten years")?;
    let said = summary(&window);
    let (first, tenth) = (&output.periods[0].label, &output.periods[9].label);
    assert!(said.contains(&format!("10 points from {first} to {tenth}")), "{said}");
    assert!(model.recorded > 0, "a history that the range leaves out");
    Ok(())
}
