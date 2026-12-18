//! Charts of recorded amounts (#538): the Accounts hub's recorded balances and a property's recorded values are spaced
//! by date, drawn as points joined by lines, and an account first recorded after the first month is marked as starting
//! there rather than drawn as growth, with nothing made up for the months before it.

use crate::account_task::press;
use crate::accounts::{Got, UK, add, record_elsewhere, screen, tab_to, uk_shell, window, window_over};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect, Shape, pos2, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ops::facts::RECORD_PROPERTY_VALUE;
use retirecraft_ui::format::month_text;
use retirecraft_ui::shell::View;
use retirecraft_ui::shell::results::Month;
use serde_json::json;

const CHART: &str = "Recorded balances by role, in the money of each month";

/// The rect of each node with `role` whose name starts with `start`, by name.
fn named_rects(window: &Fixture, role: AccessRole, start: &str) -> Vec<(String, Rect)> {
    let tree = window.tree();
    tree.with_role(Role::Node(role))
        .into_iter()
        .filter_map(|k| {
            let name = tree.name_of(k)?.to_owned();
            let target = window.target(k)?;
            name.starts_with(start).then_some((name, target.rect))
        })
        .collect()
}

/// The x of the month the start mark of account `name` stands over: the stem drawn down from its box to the plot,
/// not the box, which is pushed in from the plot's edges.
fn mark_x(window: &mut Fixture, name: &str) -> Got<f32> {
    let start = format!("{name} first recorded, ");
    let found = named_rects(window, AccessRole::Button, &start);
    let (_, rect) = found.first().cloned().ok_or_else(|| format!("a mark named {start}…"))?;
    let mut stems = Vec::new();
    let mut shapes: Vec<Shape> = window.frame_shapes();
    while let Some(shape) = shapes.pop() {
        match shape {
            Shape::Vec(inner) => shapes.extend(inner),
            Shape::LineSegment { points: [a, b], .. } => {
                let (top, x) = (a.y.min(b.y), a.x);
                let vertical = (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 0.5;
                if vertical && (top - rect.bottom()).abs() < 0.5 && rect.left() <= x && x <= rect.right() {
                    stems.push(x);
                }
            }
            _ => {}
        }
    }
    Ok(stems.first().copied().ok_or_else(|| format!("the stem of {start}…"))?)
}

/// The names of the nodes with `role`.
fn names_of(window: &Fixture, role: AccessRole) -> Vec<String> {
    let tree = window.tree();
    tree.with_role(Role::Node(role)).into_iter().filter_map(|k| tree.name_of(k).map(str::to_owned)).collect()
}

/// The texts the window shows.
fn texts(window: &Fixture) -> Vec<String> {
    window.texts().iter().map(|t| t.text.clone()).collect()
}

fn month(year: i32, month: u32) -> Month {
    Month { year, month }
}

/// The sample's accounts, each first recorded in April 2026, recorded earlier as well: the first in January 2020, the
/// next three two years and then two months apart, so the hub's months are 2020-01, 2023-01, 2025-01, 2025-03, 2026-04.
#[test]
fn months_two_years_apart_lie_further_apart_on_the_accounts_hub_than_months_two_months_apart() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let model = screen(&shell);
    let ids: Vec<String> = model.accounts().iter().map(|a| a.id.clone()).collect();
    let names: Vec<String> = ids.iter().map(|id| model.account_name(id)).collect();
    let [a, b, c, d, ..] = ids.as_slice() else { return Err("the sample has five accounts".into()) };
    for (id, when) in [(a, month(2020, 1)), (b, month(2023, 1)), (c, month(2025, 1)), (d, month(2025, 3))] {
        record_elsewhere(&mut shell, id, when, 10_000.0)?;
    }
    let (mut window, _shell) = window_over(shell, View::Accounts);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let [_, nb, nc, nd, ..] = names.as_slice() else { return Err("five names".into()) };
    let (xb, xc, xd) = (mark_x(&mut window, nb)?, mark_x(&mut window, nc)?, mark_x(&mut window, nd)?);
    assert!(xb < xc && xc < xd, "the marks stand in the months' order: {xb} {xc} {xd}");
    // Two years against two months: far more than the even spacing's equal steps.
    assert!(xc - xb > (xd - xc) * 3.0, "two years lie further apart than two months: {xb} {xc} {xd}");
    Ok(())
}

/// Adding an account first recorded after the first month changes nothing at the months before it, adds no month it
/// was not recorded in, and puts a mark at its month, which the summary, the table and "About this chart" say.
#[test]
fn an_account_first_recorded_later_changes_no_earlier_month_and_is_marked_where_it_starts() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let first = model.accounts().first().map(|a| a.id.clone()).ok_or("an account")?;
    record_elsewhere(&mut shell, &first, month(2024, 4), 1_000.0)?;
    record_elsewhere(&mut shell, &first, month(2025, 4), 2_000.0)?;
    model.refresh(&shell);
    let before = model.recorded();
    add(&mut model, &mut shell, "Later savings", 5_000.0)?;
    let after = model.recorded();
    assert_eq!(after.months, before.months, "recorded in a month already there, it adds none");
    let at = after.starts.iter().find(|s| s.name == "Later savings").map(|s| s.period).ok_or("a start")?;
    assert!(at > 0, "it starts after the first month: {:?}", after.starts);
    assert!(!before.starts.iter().any(|s| s.name == "Later savings"));
    for (name, was) in &before.series {
        let now = after.series.iter().find(|(n, _)| n == name).map(|(_, v)| v).ok_or("the same series")?;
        for i in 0..at {
            let (w, n) = (was.get(i).copied().unwrap_or(f64::NAN), now.get(i).copied().unwrap_or(f64::NAN));
            assert!(w == n || (w.is_nan() && n.is_nan()), "{name} before its start is unchanged: {w} {n}");
        }
    }
    let total = |r: &retirecraft_ui::screens::common::Recorded| -> f64 {
        r.series.iter().filter_map(|(_, v)| v.get(at).copied()).filter(|v| v.is_finite()).sum()
    };
    assert!(total(&after) > total(&before), "from its month it counts");
    let month_label = after.labels().get(at).cloned().ok_or("its month")?;
    let (mut window, _shell) = window_over(shell, View::Accounts);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let mark = format!("Later savings first recorded, {month_label}");
    assert!(window.by_label(&mark).is_some(), "a mark at its month: {mark}");
    let pictures = named_rects(&window, AccessRole::Image, CHART);
    let said = pictures.first().map(|(n, _)| n.clone()).unwrap_or_default();
    assert!(said.contains(&format!("Later savings first recorded in {month_label}")), "the summary says it: {said}");
    press(&mut window, "About this chart")?;
    let line = format!("Later savings was first recorded in {month_label}");
    assert!(texts(&window).iter().any(|t| t.starts_with(&line)), "About this chart says it: {:?}", texts(&window));
    // An account its group had before rises there; one that starts its group's line does not, and is said so.
    let rises = after.starts.iter().find(|s| !s.opens).ok_or("an account joining a group recorded before")?;
    let opens = after.starts.iter().find(|s| s.opens).ok_or("an account starting its group's line")?;
    let rise = format!("{} was first recorded in {month_label}: {} counts it from there", rises.name, rises.group);
    let start = format!("{} was first recorded in {month_label}: {}'s line starts there.", opens.name, opens.group);
    let shown = texts(&window);
    assert!(shown.iter().any(|t| t.starts_with(&rise)), "{rise}: {shown:?}");
    assert!(shown.iter().any(|t| *t == start), "{start}: {shown:?}");
    assert!(!shown.iter().any(|t| t.starts_with(&format!("{} was", opens.name)) && t.contains("growth")));
    press(&mut window, &format!("Show as table: {CHART}"))?;
    let tree = window.tree();
    let cells: Vec<&str> =
        tree.with_role(Role::Node(AccessRole::Cell)).into_iter().filter_map(|k| tree.name_of(k)).collect();
    assert!(
        cells.iter().any(|c| c.contains("Later savings first recorded")),
        "the table's marks column says it: {cells:?}"
    );
    Ok(())
}

/// The sample has one recorded month: the chart still draws it, says it and reads it out, and marks nothing.
#[test]
fn a_single_recorded_month_is_still_drawn_said_and_read_out() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Accounts)?;
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let recorded = screen(&shell.borrow().model).recorded();
    let label = recorded.labels().first().cloned().ok_or("one month")?;
    assert_eq!(recorded.months.len(), 1, "the sample records one month");
    let pictures = named_rects(&window, AccessRole::Image, CHART);
    let (said, rect) = pictures.first().cloned().ok_or("the chart's picture")?;
    assert!(rect.width() > 0.0 && rect.height() > 0.0, "drawn");
    assert!(said.contains("1 point") && said.contains(&label), "said: {said}");
    assert!(!said.contains("first recorded"), "nothing starts later: {said}");
    assert!(texts(&window).iter().any(|t| t.starts_with(&format!("{label}: "))), "read out: {:?}", texts(&window));
    Ok(())
}

/// A property's recorded values in April 2026, June 2026 and June 2028: two months, then two years. A click 70% of the
/// way across the chart lands on June 2028 when the months are spaced by date; evenly spaced, it would be the middle
/// month.
#[test]
fn a_propertys_recorded_values_are_spaced_by_date() -> Got<()> {
    let (_dir, mut window, shell) = window(View::HomeAndDebts)?;
    for (year, value) in [(2026, 410_000.0), (2028, 430_000.0)] {
        let record = json!({
            "household": UK, "property": "home", "as_of": { "year": year, "month": 6 }, "value": value,
        });
        shell.borrow_mut().model.command(RECORD_PROPERTY_VALUE, record)?;
    }
    window.window(vec2(1920.0, 2400.0)).idle(4);
    press(&mut window, "Add or change a property")?;
    press(&mut window, "Family home")?;
    let chart = "Recorded values of Family home, in the money of each month";
    let (_, rect) = named_rects(&window, AccessRole::Image, chart).first().cloned().ok_or("the chart's picture")?;
    let y = rect.center().y;
    let (start, middle, end) = (month_text(month(2026, 4)), month_text(month(2026, 6)), month_text(month(2028, 6)));
    // A third of the way across is nearest the middle month either way: the readout moves off the last.
    window.click_at(pos2(rect.left() + rect.width() * 0.35, y)).idle(2);
    let readout = |w: &Fixture, m: &str| texts(w).iter().any(|t| t.starts_with(&format!("{m}: ")));
    assert!(readout(&window, &middle), "a third across reads out the middle month: {:?}", texts(&window));
    assert!(!readout(&window, &start), "not the first");
    window.click_at(pos2(rect.left() + rect.width() * 0.7, y)).idle(2);
    assert!(readout(&window, &end), "70% across is the last month, two years on: {:?}", texts(&window));
    assert!(!readout(&window, &middle), "not the month between");
    Ok(())
}

/// The England sample with its first account recorded in April 2024 too, so an account added now, recorded in April
/// 2026, is first recorded after the chart's first month; with the new account's id.
fn with_later_account(name: &str) -> Got<(tempfile::TempDir, retirecraft_ui::shell::ShellModel, String)> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&shell);
    let first = model.accounts().first().map(|a| a.id.clone()).ok_or("an account")?;
    record_elsewhere(&mut shell, &first, month(2024, 4), 1_000.0)?;
    model.refresh(&shell);
    let had: Vec<String> = model.accounts().iter().map(|a| a.id.clone()).collect();
    add(&mut model, &mut shell, name, 5_000.0)?;
    let id = model.accounts().iter().map(|a| a.id.clone()).find(|id| !had.contains(id)).ok_or("the new account")?;
    Ok((dir, shell, id))
}

/// Two accounts of one name, the second first recorded later: its mark, the summary, the table and "About this chart"
/// all name it as the hub does, with "(2)".
#[test]
fn a_second_account_of_one_name_is_marked_by_its_name_apart() -> Got<()> {
    let (_dir, shell, id) = with_later_account("Joint savings")?;
    let model = screen(&shell);
    let name = model.account_name(&id);
    assert!(name != "Joint savings" && name.starts_with("Joint savings"), "named apart: {name}");
    let label = month_text(month(2026, 4));
    let (mut window, _shell) = window_over(shell, View::Accounts);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let mark = format!("{name} first recorded, {label}");
    assert!(window.by_label(&mark).is_some(), "the mark: {mark} in {:?}", names_of(&window, AccessRole::Button));
    let said = names_of(&window, AccessRole::Image).into_iter().find(|n| n.starts_with(CHART)).unwrap_or_default();
    assert!(said.contains(&format!("{name} first recorded in {label}")), "the summary: {said}");
    press(&mut window, "About this chart")?;
    let line = format!("{name} was first recorded in {label}");
    assert!(texts(&window).iter().any(|t| t.starts_with(&line)), "About this chart: {:?}", texts(&window));
    press(&mut window, &format!("Show as table: {CHART}"))?;
    let cells = names_of(&window, AccessRole::Cell);
    assert!(cells.iter().any(|c| c.contains(&format!("{name} first recorded"))), "the table: {cells:?}");
    Ok(())
}

/// Grouped by owner, an account first recorded later is marked where it starts, as it is by role.
#[test]
fn grouped_by_owner_an_account_first_recorded_later_is_still_marked() -> Got<()> {
    let (_dir, shell, _id) = with_later_account("Later savings")?;
    let label = month_text(month(2026, 4));
    let (mut window, _shell) = window_over(shell, View::Accounts);
    window.window(vec2(1920.0, 1080.0)).idle(4);
    let reached = tab_to(&mut window, "Group balances");
    assert!(!reached.is_empty(), "Tab reaches the grouping");
    window.key(Key::ArrowDown, Modifiers::ALT).idle(2).key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    let owner = "Recorded balances by owner, in the money of each month";
    let said = names_of(&window, AccessRole::Image).into_iter().find(|n| n.starts_with(owner)).unwrap_or_default();
    assert!(!said.is_empty(), "grouped by owner: {:?}", names_of(&window, AccessRole::Image));
    let mark = format!("Later savings first recorded, {label}");
    assert!(window.by_label(&mark).is_some(), "the mark: {mark} in {:?}", names_of(&window, AccessRole::Button));
    assert!(said.contains(&format!("Later savings first recorded in {label}")), "the summary: {said}");
    Ok(())
}
