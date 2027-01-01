//! Net worth (#537, epic #533 N1–N7): its own destination in Check, between Timeline and Cash flow. Its layers add up
//! to the projection's net worth, "Today" falls between the last recorded month and the first projected period, the
//! key figures take each person's retirement from the period they retire in, its links go where they say, and its layer
//! switches and years shown work on it.

use crate::QUICK_PATHS;
use crate::accounts::{
    Got, UK, add, focused_name, record_elsewhere, said_after, sample_shell, screen, tab_to, uk_shell, window_over,
};
use crate::event_tiles::{event_of, flow, shell_with};
use crate::events::{field_value, pick, type_into};
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Key, Modifiers, Rect};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_money::Style;
use retirecraft_ops::facts::ADD_LIABILITY;
use retirecraft_ops::project::MilestoneKind;
use retirecraft_ops::project::Output;
use retirecraft_ops::{Session, sample};
use retirecraft_store::Store;
use retirecraft_ui::format::money;
use retirecraft_ui::format::month_text;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::common::read_household;
use retirecraft_ui::screens::net_worth::{
    Dated, MOST_MILESTONE_TILES, NetWorthModel, debts_layer, key_figure_tiles, property_layer,
};
use retirecraft_ui::screens::net_worth_view::NetWorthScreen;
use retirecraft_ui::shell::results::Month;
use retirecraft_ui::shell::{Destination, Intent, Shell, ShellModel, Source, View};
use retirecraft_ui::tile::KeyFigure;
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
        .filter(|(_, name)| Destination::ALL.iter().any(|d| d.title() == name))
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
    for (link, view) in [
        ("Go to Assets and debts: Accounts", View::Accounts),
        ("Go to Assets and debts: Home and debts", View::HomeAndDebts),
    ] {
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
    let tiles = key_figure_tiles(&model, &output);
    let (window, _shell) = window_over(shell, View::NetWorth);
    // Each tile is one group whose name starts with its visible label.
    let tree = window.tree();
    let names: Vec<String> = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .chain(tree.with_role(Role::Node(AccessRole::Label)))
        .filter_map(|k| tree.name_of(k).map(str::to_owned))
        .collect();
    for tile in &tiles {
        let said = format!("{}: ", tile.label());
        assert!(names.iter().any(|n| n.starts_with(&said)), "{}: named by its label in {names:?}", tile.label());
    }
    Ok(())
}

/// The tile labelled `label`.
fn tile_of<'a>(tiles: &'a [KeyFigure], label: &str) -> Option<&'a KeyFigure> {
    tiles.iter().find(|t| t.label() == label)
}

fn whole(output: &Output, amount: f64) -> String {
    money(&output.currency, amount, Style::NoMinor)
}

#[test]
fn each_key_figure_is_the_summary_s_in_the_chart_s_money_and_whole_units() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, output) = model_of(&mut shell)?;
    let tiles = key_figure_tiles(&model, &output);
    let summary = &output.summary;
    assert!(summary.first_shortfall.is_none(), "the sample pays its spending");
    let lasts = tile_of(&tiles, "Money lasts until").ok_or("the money-lasts tile")?;
    assert!(lasts.line().contains("every year"), "no shortfall says so: {}", lasts.line());
    assert!(!lasts.figure().starts_with("Tax year"), "no shortfall names no year: {}", lasts.figure());
    let years = summary.retirement_cover_years.ok_or("the sample has a cover")?;
    let cover = tile_of(&tiles, "Years of spending covered at retirement").ok_or("the cover tile")?;
    assert!(cover.figure().contains(&format!("{years:.1}")), "{} is the summary's {years}", cover.figure());
    assert!(cover.line().contains("Accounts only"), "says what is counted: {}", cover.line());
    // Milestones: each of the summary's has its figure, whole units, on a tile or in the list.
    // The couple's milestones are one tile: the plan's end is its figure, and its line lists the others with years.
    let end = tile_of(&tiles, "Net worth at the plan's end").ok_or("the list tile")?;
    assert_eq!(end.figure(), whole(&output, summary.end_net_worth));
    assert!(!summary.at_milestones.is_empty());
    for milestone in summary.at_milestones.iter().filter(|m| m.kind != MilestoneKind::End) {
        let figure = whole(&output, milestone.net_worth);
        let entry = end.line().lines().find(|l| l.ends_with(&format!(": {figure}"))).ok_or(figure.clone())?;
        assert!(entry.contains(&format!("({})", milestone.tax_year.label)), "{entry} names its tax year");
        assert!(!figure.contains('.'), "{figure} is in whole units");
    }
    // A single's few milestones have a tile each, whose figure is the summary's.
    let (_dir, mut single) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (model, output) = model_of(&mut single)?;
    let tiles = key_figure_tiles(&model, &output);
    let end = tile_of(&tiles, "Net worth at the plan's end").ok_or("the end tile")?;
    assert_eq!(end.figure(), whole(&output, output.summary.end_net_worth));
    assert!(end.line().contains(&output.summary.last.label));
    let retires = output.summary.at_milestones.iter().find(|m| m.kind == MilestoneKind::Retirement).ok_or("one")?;
    assert!(tiles.iter().any(|t| t.figure() == whole(&output, retires.net_worth)), "the retirement's tile");
    Ok(())
}

#[test]
fn a_plan_that_runs_short_names_its_first_short_year() -> Got<()> {
    let mut huge = event_of("huge", "Huge bill", json!([flow("Expense", 50_000_000.0)]));
    if let Some(start) = huge.get_mut("start") {
        *start = json!({ "Date": { "year": 2030, "month": 1 } });
    }
    let (_dir, mut shell) = shell_with(&[huge])?;
    let (model, output) = model_of(&mut shell)?;
    let mut bill = output;
    let year = bill.summary.first_shortfall.clone().ok_or("a first short year")?;
    let tiles = key_figure_tiles(&model, &bill);
    let lasts = tile_of(&tiles, "Money lasts until").ok_or("the tile")?;
    assert!(lasts.figure().contains(&year.label), "{} names {}", lasts.figure(), year.label);
    bill.summary.first_shortfall = None;
    let fine = key_figure_tiles(&model, &bill);
    let lasts = tile_of(&fine, "Money lasts until").ok_or("the tile")?;
    assert!(!lasts.figure().contains(&year.label), "with no shortfall it names no year");
    Ok(())
}

#[test]
fn a_couple_has_a_first_death_tile_and_a_single_has_none() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, output) = model_of(&mut shell)?;
    assert!(
        output.summary.at_milestones.iter().any(|m| m.kind == MilestoneKind::FirstDeath),
        "the couple's plan has one"
    );
    let tiles = key_figure_tiles(&model, &output);
    let said = |tiles: &[KeyFigure]| {
        tiles.iter().any(|t| t.label().contains("assumed death") || t.line().contains("assumed death"))
    };
    assert!(said(&tiles), "the couple's milestones say the first assumed death");
    let (_dir, mut single) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (model, output) = model_of(&mut single)?;
    let tiles = key_figure_tiles(&model, &output);
    assert!(!said(&tiles), "a single's plan has no first death apart from its end");
    assert!(tile_of(&tiles, "Net worth at the plan's end").is_some());
    Ok(())
}

#[test]
fn more_than_three_milestones_share_one_tile_and_fewer_have_one_each() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, output) = model_of(&mut shell)?;
    let tiles = key_figure_tiles(&model, &output);
    let count = output.summary.at_milestones.len() + usize::from(model.now.is_some());
    assert!(count > MOST_MILESTONE_TILES, "the couple has {count} milestones");
    assert_eq!(tiles.len(), 3, "two figures and one list tile");
    assert!(tile_of(&tiles, "Net worth at milestones").is_none(), "no tile is named for the list");
    let (_dir, mut single) = sample_shell(sample::UK_SCOTLAND_SINGLE)?;
    let (model, output) = model_of(&mut single)?;
    let tiles = key_figure_tiles(&model, &output);
    // The single's first death falls in the plan's last tax year, so it is the end and has no tile of its own.
    let end = output.summary.at_milestones.iter().find(|m| m.kind == MilestoneKind::End).ok_or("an end")?;
    let shown = output
        .summary
        .at_milestones
        .iter()
        .filter(|m| !(m.kind == MilestoneKind::FirstDeath && m.tax_year == end.tax_year))
        .count();
    let count = shown + usize::from(model.now.is_some());
    assert!(count <= MOST_MILESTONE_TILES);
    assert_eq!(tiles.len(), 2 + count, "each milestone has a tile");
    assert!(tiles.iter().all(|t| !t.line().contains('\n')), "none is a list");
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
fn the_chart_is_the_destination_s_output_taller_than_a_chart_over_tiles_and_than_the_tile_row() -> Got<()> {
    let (_dir, shell) = uk_shell()?;
    let (window, _shell) = window_over(shell, View::NetWorth);
    let shown = picture(&window, "Net worth by kind").ok_or("the net worth picture")?;
    // The key figures are tiles over the picture: from the top of the first tile's label to the foot of the lowest
    // tile text above the picture. The picture is taller than that row (not twice as tall: in the fixture's window
    // the couple's two rows of tiles take nearly as much height as the picture).
    let texts = window.texts();
    let first = texts.iter().find(|t| t.text == "Money lasts until").ok_or("the first tile")?.rect;
    // The tiles end where the chart's panel begins: its heading, then its row of controls, which is no tile (#663).
    let panel = texts.iter().find(|t| t.text.starts_with("Net worth by kind")).ok_or("the chart's heading")?.rect;
    let foot = texts
        .iter()
        .filter(|t| t.rect.top() >= first.top() && t.rect.bottom() < panel.top())
        .map(|t| t.rect.bottom())
        .fold(first.bottom(), f32::max);
    let row = foot - first.top();
    assert!(foot <= shown.top(), "the tiles end at {foot}, over the picture {shown:?}");
    assert!(row > 2.0 * first.height(), "the row {row} holds more than one line of text");
    assert!(shown.height() > row, "the picture {shown:?} is taller than the tiles' {row}");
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

/// The England sample with its household's month moved to `as_of`, so its plan starts there, and a shell over it.
fn uk_from(as_of: Month) -> Got<(tempfile::TempDir, ShellModel)> {
    uk_with(|household| {
        if let Some(slot) = household.get_mut("as_of") {
            *slot = json!(as_of);
        }
    })
}

/// The England sample as `edit` changes it, and a shell over it.
fn uk_with(edit: impl FnOnce(&mut serde_json::Value)) -> Got<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let found = sample::SAMPLES.iter().find(|s| s.id == UK).ok_or("the sample is built in")?;
    let mut household = serde_json::to_value(found.household()?)?;
    edit(&mut household);
    Store::new(dir.path()).save(&serde_json::from_value(household)?, None)?;
    let root = dir.path().to_path_buf();
    let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
    shell.apply(Intent::Open(Source::Stored(UK.to_owned())));
    Ok((dir, shell))
}

/// The months from the year 0 to `month`: a count to compare places by.
fn count(month: Month) -> f64 {
    f64::from(month.year) * 12.0 + f64::from(month.month)
}

/// `text`, `YYYY-MM`, as a month.
fn month_of(text: &str) -> Month {
    let (year, month) = text.split_once('-').unwrap_or_default();
    Month { year: year.parse().unwrap_or_default(), month: month.parse().unwrap_or_default() }
}

/// The month each person's life expectancy ends in, by the household's current plan.
fn deaths(shell: &ShellModel, scenario: &str) -> Got<Vec<(String, Month)>> {
    let household = read_household(shell).map_err(|e| e.to_string())?.household;
    let policy = household.scenarios.iter().find(|s| s.id == scenario).ok_or("the plan")?;
    Ok(household
        .people
        .iter()
        .filter_map(|p| {
            let age = policy.people.get(&p.id)?.life_expectancy_age;
            Some((p.name.clone(), Month { year: p.birth.year + i32::from(age), month: p.birth.month }))
        })
        .collect())
}

#[test]
fn a_plan_starting_within_a_tax_year_places_each_period_at_the_next_one_s_start() -> Got<()> {
    // December: the first period is the part year to April.
    let (_dir, mut shell) = uk_from(Month { year: 2026, month: 12 })?;
    let (model, output) = model_of(&mut shell)?;
    let starts: Vec<Month> = output.periods.iter().map(|p| month_of(&p.start)).collect();
    assert!(starts.len() > 2 && starts[1].month != 12, "a part year first: {starts:?}");
    let at = |k: usize| model.places[model.recorded + k] - model.places[model.recorded];
    for k in 0..starts.len() - 1 {
        assert_eq!(at(k), count(starts[k + 1]) - count(starts[1]), "period {k} ends where the next starts");
    }
    assert!(model.places.windows(2).all(|w| w[0] < w[1]), "{:?}", model.places);
    Ok(())
}

#[test]
fn ages_and_stages_stop_in_the_period_a_life_expectancy_ends_and_the_end_names_only_those_alive() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, output) = model_of(&mut shell)?;
    let starts: Vec<Month> = output.periods.iter().map(|p| month_of(&p.start)).collect();
    let deaths = deaths(&shell, &output.scenario.id)?;
    let last_start = *starts.last().ok_or("a period")?;
    let mut ended = 0;
    for (name, death) in &deaths {
        let stop = starts.iter().rposition(|s| *s <= *death).map(|k| model.recorded + k);
        let (_, ages) = model.ages.iter().find(|(n, _)| n == name).ok_or("an age row")?;
        for (at, age) in ages.iter().enumerate() {
            let alive = stop.is_some_and(|stop| at <= stop) || at < model.recorded;
            assert_eq!(!age.is_empty(), alive, "{name} at {at}: {age:?}, life expectancy ends {death:?}");
        }
        for (label, _, last) in model.stages.iter().filter(|(l, _, _)| l.starts_with(name.as_str())) {
            assert!(stop.is_some_and(|stop| *last <= stop), "{label} ends by {stop:?}");
        }
        let retired = format!("{name}: retired");
        if let Some(stop) = stop.filter(|s| *s < model.labels.len() - 1) {
            ended += 1;
            let stage = model.stages.iter().find(|(l, _, _)| *l == retired).ok_or("a retired stage")?;
            assert_eq!(stage.2, stop, "{retired} ends in the period the life expectancy ends in");
        }
        let at_end = model.end.as_ref().is_some_and(|e| e.ages.iter().any(|a| a.starts_with(name.as_str())));
        assert_eq!(at_end, *death >= last_start, "{name} at the plan's end");
    }
    assert!(ended > 0, "someone's life expectancy ends before the plan does: {deaths:?}");
    Ok(())
}

#[test]
fn each_person_works_to_the_period_they_retire_in_and_is_retired_from_the_next() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (model, _output) = model_of(&mut shell)?;
    assert!(!model.retirements.is_empty());
    for at in &model.retirements {
        let stage = |s: &str| {
            let label = format!("{}: {s}", at.person);
            model.stages.iter().find(|(l, _, _)| *l == label).map(|(_, first, last)| (*first, *last))
        };
        assert_eq!(stage("working").map(|w| w.1), Some(at.period), "{} works to {}", at.person, at.label);
        assert_eq!(stage("retired").map(|r| r.0), Some(at.period + 1), "{} is retired from the next", at.person);
    }
    Ok(())
}

#[test]
fn the_history_shows_debts_below_zero_and_now_is_the_latest_recorded_month() -> Got<()> {
    let (_dir, mut shell) = with_history()?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let (model, _output) = model_of(&mut shell)?;
    let (_, debts) = model.series.iter().find(|(n, _)| n == debts_layer()).ok_or("a debts layer")?;
    let history: Vec<f64> = debts[..model.recorded].iter().copied().filter(|v| v.is_finite()).collect();
    assert!(!history.is_empty() && history.iter().all(|v| *v < 0.0), "recorded debts below zero: {history:?}");
    let (month, total) = model.now.ok_or("a recorded total")?;
    assert_eq!(month, household.as_of, "now is the household's month, the latest recorded");
    let sum: f64 = model.series.iter().filter_map(|(_, v)| v.get(model.recorded - 1)).filter(|v| v.is_finite()).sum();
    assert!((total - sum).abs() < 1e-6, "{total} is the parts at the latest month, {sum}");
    // The loan was first recorded a year back, after the history's first month: it is marked where it starts.
    let loan = model.first_recorded.iter().find(|s| s.name == "Car loan").ok_or("the loan's start")?;
    assert_eq!(model.labels.get(loan.period), Some(&month_text(months_before(household.as_of, 12))));
    let (window, _shell) = window_over(shell, View::NetWorth);
    let said = summary(&window);
    assert!(said.contains("Car loan first recorded"), "{said}");
    assert!(
        said.starts_with("Net worth by kind of wealth: recorded, then"),
        "the heading says the history's money: {said}"
    );
    Ok(())
}

#[test]
fn the_highest_year_is_the_first_of_the_highest_and_events_are_marked_in_the_period_they_start() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (_model, mut output) = model_of(&mut shell)?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let scenario = output.scenario.id.clone();
    let top = output.periods.iter().map(|p| p.net_worth).fold(f64::MIN, f64::max) + 1.0;
    for k in [3, 6] {
        output.periods[k].net_worth = top;
    }
    let start = |k: usize| month_of(&output.periods[k].start);
    let within = Month { year: start(4).year, month: start(4).month % 12 + 1 };
    let after = Month { year: start(output.periods.len() - 1).year + 2, month: 1 };
    let dated = |id: &str, month| Dated { id: id.to_owned(), name: id.to_owned(), month };
    let events = [dated("Within", within), dated("After", after)];
    let model = NetWorthModel::of(&output, &household, &scenario, &events);
    assert_eq!(model.highest, Some((output.periods[3].label.clone(), top)), "the first of two highest");
    let marked: Vec<(&str, usize)> = model.events.iter().map(|e| (e.id.as_str(), e.period)).collect();
    assert_eq!(marked, vec![("Within", model.recorded + 4)], "in the period it starts in, none after");
    Ok(())
}

#[test]
fn in_the_what_if_mode_it_shows_the_what_if_result() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (before, _) = model_of(&mut shell)?;
    shell.apply(Intent::SetWhatIf(true));
    let mut accounts = screen(&shell);
    add(&mut accounts, &mut shell, "What-if savings", 50_000.0)?;
    let (after, _) = model_of(&mut shell)?;
    let now = |m: &NetWorthModel| m.now.map(|(_, total)| total).unwrap_or_default();
    assert!(now(&after) > now(&before), "the held account counts: {} against {}", now(&after), now(&before));
    let first = |m: &NetWorthModel| m.series.iter().filter_map(|(_, v)| v.get(m.recorded)).sum::<f64>();
    assert!(first(&after) > first(&before), "and the what-if projection: {} against {}", first(&after), first(&before));
    Ok(())
}

/// A shared event `id` named `name`, spending £1,000 a year for two years from January of `year`.
fn spending_from(id: &str, name: &str, year: i32) -> serde_json::Value {
    let mut event = event_of(id, name, json!([flow("Expense", 1_000.0)]));
    if let Some(start) = event.get_mut("start") {
        *start = json!({ "Date": { "year": year, "month": 1 } });
    }
    event
}

/// The England sample with two events in different years, "Course fees" then "Gap year", over Net worth in a window,
/// once its projection has landed.
fn two_events() -> Got<(tempfile::TempDir, Fixture, std::rc::Rc<std::cell::RefCell<Shell>>)> {
    let (dir, mut shell) =
        shell_with(&[spending_from("fees", "Course fees", 2030), spending_from("gap", "Gap year", 2034)])?;
    let (model, _) = model_of(&mut shell)?;
    let names: Vec<&str> = model.events.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Course fees", "Gap year"], "both are marked");
    let (mut window, shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    Ok((dir, window, shell))
}

/// Presses the mark of the event `name` by keyboard, then its "Open … on Events" under the chart. What the window
/// announced as the mark was pressed, and in the frames after it before Open is reached.
fn open_from_mark(window: &mut Fixture, name: &str) -> (Vec<String>, Vec<String>) {
    let open = format!("Open {name} on Events");
    assert!(window.by_label(&open).is_none(), "no Open before the readout is on its period");
    let mark = format!("{name}, ");
    let reached = tab_to(window, &mark);
    assert!(focused_name(window).starts_with(&mark), "Tab reaches {mark}: {reached:?}");
    let pressed = said_after(window, 4, |window| {
        window.key(Key::Enter, Modifiers::NONE);
    });
    let after = said_after(window, 6, |_| {});
    press_by_keyboard(window, &open, Key::Enter);
    (pressed, after)
}

/// The names of the window's headings.
fn headings(window: &Fixture) -> Vec<String> {
    names_of(window, AccessRole::Heading)
}

/// #541 (epic #533 R3): a mark's event opens its own task on Events, with it chosen and its heading focused; with two
/// events, the second's mark opens the second, not the first.
#[test]
fn a_mark_s_event_opens_its_own_task_on_events_with_it_chosen() -> Got<()> {
    for (name, other) in [("Gap year", "Course fees"), ("Course fees", "Gap year")] {
        let (_dir, mut window, shell) = two_events()?;
        let (pressed, after) = open_from_mark(&mut window, name);
        // The button under the chart is away from the focus, on the mark: it is said once, as the mark is pressed.
        let line = format!("Under the chart: open {name} on Events.");
        let count = |said: &[String]| said.iter().filter(|s| **s == line).count();
        assert_eq!(count(&pressed), 1, "{name}: said once as the mark is pressed: {pressed:?}");
        assert_eq!(count(&after), 0, "{name}: and not again: {after:?}");
        assert_eq!(shell.borrow().model.view(), View::Events, "{name}: the Events screen is shown");
        // A period of spending each year: the tile's task, its heading focused.
        assert_eq!(
            focused_name(&window),
            "Events: add a period of extra spending",
            "{name}: its heading has the focus"
        );
        let shown = headings(&window);
        assert!(shown.iter().any(|h| h == name), "{name} is chosen: {shown:?}");
        assert!(!shown.iter().any(|h| h == other), "not {other}: {shown:?}");
    }
    Ok(())
}

/// #541: arriving from Net worth keeps what was typed in an open Events task, and says why.
#[test]
fn an_event_opened_from_net_worth_keeps_what_was_typed_in_an_open_task() -> Got<()> {
    let (_dir, mut window, shell) = two_events()?;
    shell.borrow_mut().model.apply(Intent::Show(View::Events));
    window.idle(4);
    press_by_keyboard(&mut window, "Add a period of extra income", Key::Enter);
    type_into(&mut window, "Name", "Sabbatical")?;
    shell.borrow_mut().model.apply(Intent::Show(View::NetWorth));
    window.idle(4);
    open_from_mark(&mut window, "Gap year");
    assert_eq!(shell.borrow().model.view(), View::Events, "the Events screen is shown");
    assert_eq!(field_value(&window, "Name").as_deref(), Some("Sabbatical"), "what was typed is kept");
    let why = "still open with what was typed";
    assert!(window.texts().iter().any(|t| t.text.contains(why)), "the task says why");
    assert_eq!(focused_name(&window), "Events: add a period of extra income", "the kept task's heading has the focus");
    Ok(())
}

#[test]
fn a_balance_recorded_after_the_household_s_month_is_not_in_the_history() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let account = household.accounts.first().map(|a| a.id.clone()).ok_or("an account")?;
    let later = months_before(household.as_of, -1);
    record_elsewhere(&mut shell, &account, later, 1.0)?;
    let (model, _output) = model_of(&mut shell)?;
    let history = &model.labels[..model.recorded];
    assert!(!history.contains(&month_text(later)), "{} is after today: {history:?}", month_text(later));
    assert!(history.contains(&month_text(household.as_of)), "today's month is: {history:?}");
    Ok(())
}

#[test]
fn a_person_whose_life_expectancy_ends_as_a_period_starts_has_an_age_in_that_period() -> Got<()> {
    // Ellis born in April, as the plan's tax years start: the life expectancy ends in a period's first month.
    let (_dir, mut shell) = uk_with(|household| {
        if let Some(birth) = household.pointer_mut("/people/0/birth/month") {
            *birth = json!(4);
        }
    })?;
    let (model, output) = model_of(&mut shell)?;
    let household = read_household(&shell).map_err(|e| e.to_string())?.household;
    let ellis = household.people.first().ok_or("a person")?;
    let (_, death) = deaths(&shell, &output.scenario.id)?.into_iter().next().ok_or("a life expectancy")?;
    assert_eq!(ellis.birth.month, 4);
    let k =
        output.periods.iter().position(|p| month_of(&p.start) == death).ok_or(format!("a period starts {death:?}"))?;
    assert!(k + 1 < output.periods.len(), "the plan goes on after it");
    let (_, ages) = model.ages.first().ok_or("an age row")?;
    assert!(!ages[model.recorded + k].is_empty(), "an age in the period it ends in: {ages:?}");
    assert!(ages[model.recorded + k + 1].is_empty(), "none after: {ages:?}");
    Ok(())
}

#[test]
fn a_result_whose_household_can_t_be_read_says_so_rather_than_projecting_for_ever() -> Got<()> {
    let (dir, mut shell) = uk_shell()?;
    model_of(&mut shell)?;
    // The household's file spoilt after the run: the result stands, the household is not read.
    let mut spoilt = 0;
    let mut folders = vec![dir.path().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.to_string_lossy().contains(UK) {
                std::fs::write(&path, "not: [a household")?;
                spoilt += 1;
            }
        }
    }
    assert!(spoilt > 0, "the household is kept in a file");
    let (window, _shell) = window_over(shell, View::NetWorth);
    let texts: Vec<String> = window.texts().iter().map(|t| t.text.clone()).collect();
    assert!(
        texts.iter().any(|t| t == "The household could not be read, so its net worth can't be shown."),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t == "Projecting the plan."), "{texts:?}");
    Ok(())
}

/// #595: the legend's account layers are named in the household's pack's words, as the Accounts chart's groups are.
#[test]
fn the_legend_names_the_account_layers_in_the_household_s_packs_words() -> Got<()> {
    let layers = |id: &str| -> Got<Vec<String>> {
        let (_dir, mut shell) = crate::accounts::sample_shell(id)?;
        let (model, _) = model_of(&mut shell)?;
        Ok(model.series.into_iter().map(|(name, _)| name).collect())
    };
    let us = layers(sample::US_ILLINOIS_COUPLE)?;
    for named in ["Tax-deferred retirement accounts", "Roth accounts"] {
        assert!(us.iter().any(|n| n == named), "{named} in {us:?}");
    }
    assert!(!us.iter().any(|n| n == "Pensions" || n == "Tax-free savings"), "{us:?}");
    let uk = layers(UK)?;
    assert!(uk.iter().any(|n| n == "Pensions") && uk.iter().any(|n| n == "Tax-free savings"), "{uk:?}");
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// "Accounts only" (#663, epic #669).
// ---------------------------------------------------------------------------------------------------------------

/// The England sample with a huge one-off bill in 2030, so its accounts run out and spending can't be paid after it.
fn running_short() -> Got<(tempfile::TempDir, ShellModel)> {
    let mut huge = event_of("huge", "Huge bill", json!([flow("Expense", 50_000_000.0)]));
    if let Some(start) = huge.get_mut("start") {
        *start = json!({ "Date": { "year": 2030, "month": 1 } });
    }
    shell_with(&[huge])
}

/// A household with one account that a modest one-off bill can't exhaust, so every year is paid. The England sample
/// already lasts, which the test checks rather than assumes.
fn lasting() -> Got<(tempfile::TempDir, ShellModel)> {
    uk_shell()
}

#[test]
fn the_accounts_line_is_the_projection_s_and_below_zero_it_is_minus_the_spending_unpaid() -> Got<()> {
    let (_dir, mut shell) = running_short()?;
    let (model, output) = model_of(&mut shell)?;
    let only = &model.accounts_only;
    assert_eq!(only.labels.len(), output.periods.len());
    let accounts = &only.series.first().ok_or("the accounts line")?.1;
    let unpaid = &only.series.get(1).ok_or("a line of unpaid spending, as this plan runs short")?.1;
    let first = output.periods.iter().position(|p| p.shortfall > 0.0).ok_or("a short year")?;
    for (i, p) in output.periods.iter().enumerate() {
        assert_eq!(accounts[i], p.accounts_total, "{}", p.label);
        if i < first {
            assert!(unpaid[i].is_nan(), "{}: nothing is unpaid yet, so nothing is drawn", p.label);
        } else {
            assert_eq!(unpaid[i], -p.unpaid_so_far, "{}", p.label);
            assert!(unpaid[i] < 0.0, "{}: below zero", p.label);
        }
    }
    assert!(unpaid[first..].windows(2).all(|w| w[1] <= w[0]), "what is unpaid only grows, so the line only falls");
    Ok(())
}

#[test]
fn the_mark_sits_in_the_first_short_year_and_says_who_is_how_old_without_a_verdict() -> Got<()> {
    let (_dir, mut shell) = running_short()?;
    let (model, output) = model_of(&mut shell)?;
    let year = output.summary.first_shortfall.clone().ok_or("a first short year")?;
    let short = model.accounts_only.short.clone().ok_or("a mark")?;
    assert_eq!(output.periods[short.period].tax_year, year.tax_year, "in first_shortfall's year");
    assert!(short.text.starts_with(&format!("Spending can't be fully paid from {}", year.label)), "{}", short.text);
    let ages = &output.periods[short.period].ages;
    assert!(ages.len() >= 2, "a couple");
    for (name, age) in model.people.iter().map(|(_, n)| n).zip(ages) {
        assert!(short.text.contains(&format!("{name} {age}")), "{} names {name} at {age}", short.text);
    }
    for verdict in ["fail", "bad", "risk", "danger", "should", "run out", "ruin"] {
        assert!(!short.text.to_lowercase().contains(verdict), "no verdict word {verdict}: {}", short.text);
    }
    Ok(())
}

#[test]
fn a_plan_that_never_runs_short_has_no_mark_and_no_unpaid_line() -> Got<()> {
    let (_dir, mut shell) = lasting()?;
    let (model, output) = model_of(&mut shell)?;
    assert_eq!(output.summary.first_shortfall, None, "this plan is paid in every year");
    let only = &model.accounts_only;
    assert_eq!(only.short, None);
    assert_eq!(only.series.len(), 1, "the accounts alone: {:?}", only.series.iter().map(|s| &s.0).collect::<Vec<_>>());
    Ok(())
}

#[test]
fn every_retirement_has_a_mark_at_its_year_and_events_are_marked_as_on_the_timeline() -> Got<()> {
    let (_dir, mut shell) = shell_with(&[spending_from("fees", "Course fees", 2030)])?;
    let (model, _) = model_of(&mut shell)?;
    assert!(model.retirements.len() >= 2, "both retire within the plan");
    for r in &model.retirements {
        let at = r.period - model.recorded;
        let mark = model
            .accounts_only
            .marks
            .iter()
            .find(|m| m.period == at && m.name == format!("{}: Retires", r.person))
            .map(|m| m.period);
        assert_eq!(mark, Some(at), "{} retires in {}: {:?}", r.person, r.label, model.accounts_only.marks);
    }
    let fees = model.accounts_only.marks.iter().find(|m| m.name == "Course fees").ok_or("the event is marked")?;
    assert_eq!(fees.id, "fees", "an event's mark opens it on Events");
    assert!(model.accounts_only.marks.iter().all(|m| m.period < model.accounts_only.labels.len()));
    Ok(())
}

#[test]
fn each_person_s_age_is_under_the_axis_for_the_projected_years_only() -> Got<()> {
    let (_dir, mut shell) = with_history()?;
    let (model, output) = model_of(&mut shell)?;
    let only = &model.accounts_only;
    assert_eq!(only.ages.len(), model.ages.len(), "a row a person");
    for (row, full) in only.ages.iter().zip(&model.ages) {
        assert_eq!(row.1.len(), output.periods.len());
        assert_eq!(row.1, full.1[model.recorded..].to_vec(), "{}", row.0);
    }
    Ok(())
}

#[test]
fn the_view_switch_is_reached_by_keyboard_and_a_change_of_view_is_announced() -> Got<()> {
    let (_dir, mut shell) = running_short()?;
    model_of(&mut shell)?;
    let (mut window, _shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    assert!(summary(&window).starts_with("Net worth by kind of wealth"), "{}", summary(&window));
    let reached = tab_to(&mut window, "Net worth view");
    assert!(focused_name(&window).starts_with("Net worth view"), "Tab reaches the switch: {reached:?}");
    // By keyboard alone: Enter opens the choices, the arrow moves to the second, Enter chooses it.
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    let said = said_after(&mut window, 4, |window| {
        window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
        window.key(Key::Enter, Modifiers::NONE);
    });
    assert!(said.iter().any(|s| s == "Showing accounts only."), "announced: {said:?}");
    let chart = names_of(&window, AccessRole::Image)
        .into_iter()
        .find(|n| n.starts_with("Accounts only by tax year"))
        .ok_or("the chart is now accounts only")?;
    assert!(chart.contains("Spending can't be fully paid from"), "the mark is in the chart's words: {chart}");
    assert!(chart.contains("Unpaid spending so far, below zero"), "{chart}");
    assert!(
        focused_name(&window).starts_with("Net worth view"),
        "the focus stays on the switch: {}",
        focused_name(&window)
    );
    Ok(())
}

/// The window over Net worth on the running-short plan, on "Accounts only", chosen by keyboard.
fn accounts_window() -> Got<(tempfile::TempDir, Fixture)> {
    let (dir, mut shell) = running_short()?;
    model_of(&mut shell)?;
    let (mut window, _shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    tab_to(&mut window, "Net worth view");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(summary_of(&window, "Accounts only by tax year").is_some(), "the view is Accounts only");
    Ok((dir, window))
}

/// The name of the chart picture that starts with `heading`.
fn summary_of(window: &Fixture, heading: &str) -> Option<String> {
    names_of(window, AccessRole::Image).into_iter().find(|n| n.starts_with(heading))
}

/// #660: the fold's header names the figures' tax year, so it is said with the fold closed, in both views.
#[test]
fn the_about_fold_names_the_figures_tax_year_while_closed_in_both_views() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let (_, output) = model_of(&mut shell)?;
    let year = output.figures.years.first().map(|y| y.label.clone()).ok_or("a tax year of figures")?;
    let title = format!("About this chart: figures for tax year {year}");
    let (mut window, _shell) = window_over(shell, View::NetWorth);
    window.idle(4);
    let headers = |window: &Fixture| -> Vec<String> {
        [AccessRole::Button, AccessRole::Heading, AccessRole::DisclosureTriangle]
            .into_iter()
            .flat_map(|role| names_of(window, role))
            .collect()
    };
    assert!(headers(&window).iter().any(|n| n == &title), "all of net worth: {:?}", headers(&window));
    assert!(!window.texts().iter().any(|t| t.text.contains("not advice")), "and it is closed");
    tab_to(&mut window, "Net worth view");
    window.key(Key::Enter, Modifiers::NONE).idle(2);
    window.key(Key::ArrowDown, Modifiers::NONE).idle(2);
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(summary_of(&window, "Accounts only by tax year").is_some());
    assert!(headers(&window).iter().any(|n| n == &title), "accounts only: {:?}", headers(&window));
    assert!(!window.texts().iter().any(|t| t.text.contains("not advice")), "and it is closed");
    Ok(())
}

/// The readout leaves out the unpaid line before the first short year, and has it from then on.
#[test]
fn the_readout_has_no_unpaid_figure_before_the_first_short_year_and_has_one_from_it() -> Got<()> {
    let (_dir, mut window) = accounts_window()?;
    let slider = "Tax year on the accounts chart";
    tab_to(&mut window, slider);
    assert!(focused_name(&window).starts_with(slider), "{}", focused_name(&window));
    window.key(Key::Home, Modifiers::NONE).idle(2);
    let first = field_value(&window, slider).ok_or("the slider reads out")?;
    assert!(first.contains("Accounts"), "{first}");
    assert!(!first.contains("Unpaid") && !first.contains("nothing recorded"), "{first}");
    window.key(Key::End, Modifiers::NONE).idle(2);
    let last = field_value(&window, slider).ok_or("the slider reads out")?;
    assert!(last.contains("Unpaid spending so far, below zero -"), "{last}");
    Ok(())
}

/// Marks name a person as the age rows do: an unnamed one as "Person n", two of one name told apart.
#[test]
fn marks_name_people_as_the_age_rows_do() -> Got<()> {
    let (_dir, mut shell) = uk_with(|household| {
        if let Some(people) = household.get_mut("people").and_then(|p| p.as_array_mut()) {
            for person in people {
                person["name"] = json!("");
            }
        }
    })?;
    let (model, _) = model_of(&mut shell)?;
    let rows: Vec<&str> = model.accounts_only.ages.iter().map(|(name, _)| name.as_str()).collect();
    assert!(rows.len() >= 2 && rows.iter().all(|n| n.starts_with("Person ")), "{rows:?}");
    for row in &rows {
        let retires = format!("{row}: Retires");
        assert!(
            model.accounts_only.marks.iter().any(|m| m.name == retires),
            "{retires}: {:?}",
            model.accounts_only.marks
        );
    }
    Ok(())
}

/// Reading the Timeline's entries for the marks adds no warning to the shell-wide count.
#[test]
fn marking_life_events_does_not_change_the_shell_wide_warning_count() -> Got<()> {
    let (_dir, mut shell) = running_short()?;
    model_of(&mut shell)?;
    let before = shell.warning_count();
    let mut timeline = retirecraft_ui::screens::timeline::TimelineModel::default();
    timeline.refresh(&mut shell);
    assert!(timeline.error().is_none());
    assert_eq!(shell.warning_count(), before);
    Ok(())
}
