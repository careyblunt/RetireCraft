//! The Figures screen: its view model run headless over the UK England sample (docs/07 §11.7 C11), the typed results it
//! reads (C2), and what a keyboard and a screen reader reach in it (C9, rule 21).

use crate::accounts::{Got, focused_name, tab_to, uk_shell, window};
use craft::egui::vec2;
use craft::egui::{Key, Modifiers};
use craft::ui::testing::Fixture;
use craft::ui::testing::access::violations;
use retirecraft_ops::Session;
use retirecraft_ops::figures::{GET_FIGURES, SET_FIGURES};
use retirecraft_store::Store;
use retirecraft_ui::format::rate_full;
use retirecraft_ui::screens::figures::{FigureRow, FiguresIntent, FiguresModel, FiguresOut, IndexingOut, Unit};
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::{Intent, ShellModel, View};
use retirecraft_ui::shell::{Shell, key_overrides};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

fn screen(shell: &mut ShellModel) -> FiguresModel {
    let mut model = FiguresModel::default();
    model.refresh(shell);
    assert!(model.error().is_none(), "{:?}", model.error());
    model
}

fn row(model: &FiguresModel, id: &str) -> Got<FigureRow> {
    Ok(model.rows().into_iter().find(|r| r.id == id).ok_or_else(|| format!("{id} is shown"))?)
}

/// The first figure of `unit` the form offers.
fn editable(model: &FiguresModel, unit: Unit) -> Got<FigureRow> {
    Ok(model.editable().into_iter().find(|r| r.unit == Some(unit)).ok_or("a figure of that unit can be changed")?)
}

#[test]
fn get_figures_and_check_figures_read_as_the_screens_typed_results() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let model = screen(&mut shell);
    let rows = model.rows();
    assert!(!rows.is_empty(), "the tax year's figures are shown");
    // Every label comes from the pack: none is shown by its id.
    assert!(rows.iter().all(|r| r.label != r.id && !r.value.is_empty()), "{rows:?}");
    let scheduled = model.scheduled();
    assert!(!scheduled.is_empty(), "the changes of law the pack lists");
    assert!(scheduled.iter().all(|s| !s.label.contains('_') && !s.source.is_empty()), "{scheduled:?}");
    assert!(!model.sources().is_empty(), "the year's sources");
    let check = model.check_lines()?;
    assert_eq!(check.len(), 1, "nothing changed, so one line says so: {check:?}");
    Ok(())
}

#[test]
fn the_us_figures_and_changes_of_law_are_labelled_in_words_not_by_id() -> Got<()> {
    let (_dir, mut shell) = crate::accounts::sample_shell(retirecraft_ops::sample::US_ILLINOIS_COUPLE)?;
    let model = screen(&mut shell);
    let rows = model.rows();
    assert!(!rows.is_empty(), "the tax year's figures are shown");
    assert!(rows.iter().all(|r| r.label != r.id && !r.label.contains('_')), "{rows:?}");
    let scheduled = model.scheduled();
    assert!(!scheduled.is_empty(), "the changes of law the pack lists");
    // Every change of law reads in words: no label is an id, the pack's prefix or a name with underscores.
    assert!(
        scheduled.iter().all(|s| !s.label.contains('_') && !s.label.starts_with("us.") && !s.source.is_empty()),
        "{scheduled:?}"
    );
    Ok(())
}

#[test]
fn an_edit_round_trips_through_the_ops_and_save_and_back_to_the_built_in_value() -> Got<()> {
    let (dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let money = editable(&model, Unit::Money)?;
    let built = money.number.ok_or("a money figure is a number")?;
    assert!(!money.edited);
    model.apply(&mut shell, FiguresIntent::SetValue { figure: money.id.clone(), value: built + 1000.0 });
    assert!(model.problem().is_none(), "{:?}", model.problem());
    assert!(!model.take_said().is_empty(), "the change is announced");
    model.refresh(&mut shell);
    let changed = row(&model, &money.id)?;
    assert!(changed.edited && changed.number.is_some_and(|n| n > built), "{changed:?}");
    assert_ne!(changed.value, money.value, "the value shown moves with it");
    assert!(shell.unsaved(), "the change waits for Save");
    // Save writes it (#238): a new session over the data folder reads it as the screen showed it.
    shell.apply(Intent::Save);
    assert!(!shell.unsaved(), "Save saves the figures");
    let fresh = Session::new(Store::new(dir.path()));
    let got = retirecraft_ops::call(&fresh, GET_FIGURES, json!({ "household": crate::accounts::UK }))
        .and_then(read::<FiguresOut>)?;
    let saved = got.years.iter().find_map(|y| y.changes.as_ref()?.get(&money.id)?.as_f64());
    assert_eq!(saved, changed.number, "the saved value is the one shown");
    // The check now names the tax year changed.
    let check = model.check_lines()?;
    assert!(check.iter().any(|l| l.contains(&changed.tax_year)), "{check:?}");
    model.apply(&mut shell, FiguresIntent::ClearValue(money.id.clone()));
    model.refresh(&mut shell);
    let back = row(&model, &money.id)?;
    assert!(!back.edited && back.number == Some(built), "{back:?}");
    Ok(())
}

#[test]
fn a_rate_is_set_as_a_fraction_and_shown_as_a_percentage_at_full_precision() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let rate = editable(&model, Unit::Rate)?;
    model.apply(&mut shell, FiguresIntent::SetValue { figure: rate.id.clone(), value: 0.2125 });
    model.refresh(&mut shell);
    let changed = row(&model, &rate.id)?;
    assert_eq!(changed.number, Some(0.2125));
    assert!(changed.value.contains("21.25") && changed.value.contains('%'), "{changed:?}");
    assert!(!changed.value.contains("21.250"), "no trailing zero: {changed:?}");
    // Built-in rates of law keep every digit they have, and no more.
    for (rate, text) in [(0.1075, "10.75"), (0.3935, "39.35"), (0.2, "20")] {
        let shown = rate_full(rate);
        assert!(shown.contains(text) && !shown.contains(&format!("{text}0")), "{rate}: {shown}");
    }
    Ok(())
}

#[test]
fn a_derived_figure_says_it_is_worked_out_and_scheduled_years_use_the_packs_names() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let locked = model.rows().into_iter().filter(|r| !r.editable).collect::<Vec<_>>();
    assert!(!locked.is_empty());
    for figure in &locked {
        assert!(!figure.source.contains("revision"), "{} is not vouched for as built in: {figure:?}", figure.label);
    }
    // Once one of the figures it is worked out from is changed, the value shown is worked out again from the change,
    // and its row still says where it comes from.
    let (derived, input) = model
        .figures()
        .and_then(|f| {
            f.info.iter().find_map(|(id, info)| match info.as_ref().map(|i| &i.indexing) {
                Some(IndexingOut::Derived { from }) => Some((id.clone(), from.first()?.clone())),
                _ => None,
            })
        })
        .ok_or("a derived figure")?;
    let before = row(&model, &derived)?;
    let value = row(&model, &input)?.number.ok_or("its input is a number")?;
    model.apply(&mut shell, FiguresIntent::SetValue { figure: input.clone(), value: value + 1000.0 });
    model.refresh(&mut shell);
    let after = row(&model, &derived)?;
    assert_ne!(after.number, before.number, "{after:?}");
    assert_ne!(after.value, before.value, "{after:?}");
    assert_eq!(after.source, before.source, "{after:?}");
    let years = model.years();
    for row in model.scheduled() {
        let known = years.iter().find(|(y, _)| *y == row.from);
        assert!(known.is_none_or(|(_, label)| *label == row.from_text), "{row:?}");
        assert!(row.from_text.contains(&row.from.to_string()) || known.is_some(), "{row:?}");
    }
    Ok(())
}

#[test]
fn a_locked_figure_is_shown_but_offers_no_edit() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let model = screen(&mut shell);
    let locked: Vec<FigureRow> = model.rows().into_iter().filter(|r| !r.editable).collect();
    assert!(!locked.is_empty(), "the pack works some figures out from others");
    let offered = model.editable();
    for figure in &locked {
        assert!(figure.locked.is_some(), "the table says why {} can't be changed", figure.label);
        assert!(offered.iter().all(|r| r.id != figure.id), "the form does not offer {}", figure.label);
    }
    Ok(())
}

#[test]
fn an_edit_the_ops_refuse_is_shown_beside_its_figure_and_toasted_once_and_changes_nothing() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    // A figure the pack locks, as a caller other than the form could ask: refused with `figure_not_editable`.
    let locked = model.rows().into_iter().find(|r| !r.editable).ok_or("a locked figure")?;
    let generation = shell.generation();
    model.take_said();
    shell.take_toasts();
    model.apply(&mut shell, FiguresIntent::SetValue { figure: locked.id.clone(), value: 1.0 });
    let problem = model.problem().map(str::to_owned).ok_or("the refusal is shown")?;
    assert!(problem.contains("figure_not_editable"), "{problem}");
    // The shell's toast says it, and craft-ui announces toasts: the screen does not say it a second time.
    let toasts = shell.take_toasts();
    assert!(toasts.len() == 1 && toasts.iter().all(|t| t.text.contains("figure_not_editable")), "{toasts:?}");
    assert!(model.take_said().is_empty(), "not announced twice");
    assert_eq!(model.refused(), Some(locked.id.as_str()), "on the figure");
    // A value out of the pack's range: refused with the pack's own code.
    let money = editable(&model, Unit::Money)?;
    model.apply(&mut shell, FiguresIntent::SetValue { figure: money.id.clone(), value: -1.0 });
    let problem = model.problem().map(str::to_owned).ok_or("the refusal is shown")?;
    assert!(problem.contains("out_of_range"), "{problem}");
    assert_eq!(shell.take_toasts().len(), 1, "toasted once");
    assert!(model.take_said().is_empty(), "not announced twice");
    assert_eq!(model.picked().map(|p| p.id), Some(money.id.clone()), "the form stays on the figure refused");
    // Picking another figure leaves the refusal behind.
    let other = model.editable().into_iter().find(|r| r.id != money.id).ok_or("another figure")?;
    model.apply(&mut shell, FiguresIntent::Pick(other.id));
    assert!(model.problem().is_none() && model.refused().is_none());
    assert_eq!(shell.generation(), generation, "nothing was changed");
    model.refresh(&mut shell);
    assert!(model.rows().iter().all(|r| !r.edited), "no figure is edited");
    Ok(())
}

#[test]
fn reset_previews_what_it_clears_and_only_the_confirm_clears_it() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    let mut model = screen(&mut shell);
    let money = editable(&model, Unit::Money)?;
    let rate = editable(&model, Unit::Rate)?;
    model.apply(&mut shell, FiguresIntent::SetValue { figure: money.id.clone(), value: 20_000.0 });
    model.apply(&mut shell, FiguresIntent::SetValue { figure: rate.id.clone(), value: 0.25 });
    model.refresh(&mut shell);
    assert_eq!(model_edited(&model), 2);
    let generation = shell.generation();
    model.apply(&mut shell, FiguresIntent::AskReset);
    let asked = model.reset().cloned().ok_or("the preview is shown")?;
    assert_eq!(asked.changes.len(), 2, "it lists each figure it clears: {asked:?}");
    assert_eq!(shell.generation(), generation, "the preview changed nothing");
    model.take_said();
    model.apply(&mut shell, FiguresIntent::CancelReset);
    assert!(!model.take_said().is_empty(), "keeping them is said");
    model.refresh(&mut shell);
    assert_eq!(model_edited(&model), 2, "kept");
    model.apply(&mut shell, FiguresIntent::AskReset);
    model.apply(&mut shell, FiguresIntent::ConfirmReset);
    model.refresh(&mut shell);
    assert_eq!(model_edited(&model), 0, "the confirm clears them");
    // With nothing changed there is nothing to reset: said, and no question asked.
    model.take_said();
    model.apply(&mut shell, FiguresIntent::AskReset);
    assert!(model.reset().is_none() && model.problem().is_some());
    assert!(!model.take_said().is_empty());
    Ok(())
}

fn model_edited(model: &FiguresModel) -> usize {
    model.rows().iter().filter(|r| r.edited).count()
}

#[test]
fn in_the_what_if_mode_a_change_is_refused_and_said() -> Got<()> {
    let (_dir, mut shell) = uk_shell()?;
    shell.apply(Intent::SetWhatIf(true));
    let mut model = screen(&mut shell);
    assert!(model.what_if());
    let money = editable(&model, Unit::Money)?;
    model.apply(&mut shell, FiguresIntent::SetValue { figure: money.id.clone(), value: 20_000.0 });
    assert!(model.problem().is_some() && !model.take_said().is_empty());
    assert!(shell.what_if_edits().is_empty() && !shell.unsaved(), "nothing is held or changed");
    Ok(())
}

#[test]
fn the_figures_screen_is_built_and_the_runtime_finds_nothing_wrong() -> Got<()> {
    let (_dir, window, _shell) = window(View::Figures)?;
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new());
    let tree = window.tree();
    let named = |text: &str| tree.update().nodes.iter().any(|(_, node)| node.label().is_some_and(|l| l.contains(text)));
    assert!(!named("is not built yet"), "the placeholder is gone");
    assert!(named("Figures in use for"), "the table is named by its heading");
    for name in ["Reset to built-in", "Figure"] {
        assert!(window.by_label(name).is_some(), "a control named {name}");
    }
    Ok(())
}

#[test]
fn the_keyboard_reaches_the_change_form_and_the_reset_question_gives_the_focus_back() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Figures)?;
    // The field of the figure picked is named by the figure's own label.
    let (picked, tax_year) = {
        let mut model = FiguresModel::default();
        model.refresh(&mut shell.borrow_mut().model);
        let year = model.year().map(|y| y.tax_year).ok_or("a tax year is shown")?;
        (model.picked().ok_or("a figure is picked")?, year)
    };
    let reached = tab_to(&mut window, &picked.label);
    assert!(focused_name(&window).starts_with(&picked.label), "Tab reaches the value: {reached:?}");
    // A change made, so the reset has something to ask about: the figure at its own value, which is in range.
    let mut figures = serde_json::Map::new();
    figures.insert(picked.id.clone(), json!(picked.number));
    let set = shell
        .borrow_mut()
        .model
        .command(SET_FIGURES, json!({ "household": crate::accounts::UK, "tax_year": tax_year, "figures": figures }));
    assert!(set.is_ok(), "{set:?}");
    window.idle(3);
    let reached = tab_to(&mut window, "Reset to built-in");
    assert!(focused_name(&window).starts_with("Reset to built-in"), "Tab reaches Reset: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(3);
    assert!(window.by_label("Keep it").is_some(), "Enter asks the question");
    assert_eq!(violations(window.ctx(), window.tree()), Vec::<String>::new(), "the question too");
    window.key(Key::Escape, Modifiers::NONE).idle(4);
    assert!(window.by_label("Keep it").is_none(), "Escape keeps the changes and closes the question");
    assert!(focused_name(&window).starts_with("Reset to built-in"), "after Escape: {}", focused_name(&window));
    Ok(())
}

#[test]
fn back_to_the_built_in_value_gives_the_focus_to_the_value_field() -> Got<()> {
    let (_dir, mut window, shell) = window(View::Figures)?;
    let (picked, tax_year) = {
        let mut model = FiguresModel::default();
        model.refresh(&mut shell.borrow_mut().model);
        let year = model.year().map(|y| y.tax_year).ok_or("a tax year is shown")?;
        (model.picked().ok_or("a figure is picked")?, year)
    };
    let mut figures = serde_json::Map::new();
    figures.insert(picked.id.clone(), json!(picked.number));
    let set = shell
        .borrow_mut()
        .model
        .command(SET_FIGURES, json!({ "household": crate::accounts::UK, "tax_year": tax_year, "figures": figures }));
    assert!(set.is_ok(), "{set:?}");
    window.idle(3);
    let reached = tab_to(&mut window, "Back to the built-in value");
    assert!(focused_name(&window).starts_with("Back to the built-in value"), "Tab reaches it: {reached:?}");
    window.key(Key::Enter, Modifiers::NONE).idle(4);
    assert!(window.by_label("Back to the built-in value").is_none(), "the change is cleared, and the button gone");
    assert!(focused_name(&window).starts_with(&picked.label), "the focus is on the value: {}", focused_name(&window));
    Ok(())
}

#[test]
fn no_figure_name_or_other_cell_is_cut_short_and_each_cell_is_named_in_full() -> Got<()> {
    let (_dir, mut model) = uk_shell()?;
    let rows = screen(&mut model).rows();
    model.apply(Intent::Show(View::Figures));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    // As wide as the screenshots' window and tall enough to paint every row, so every name is on the screen.
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 6000.0)).idle(4);
    let names: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    // Every other cell: the value, the tax year, where it comes from and why it can't be changed.
    let reasons: Vec<&str> = rows
        .iter()
        .flat_map(|r| [r.value.as_str(), r.tax_year.as_str(), r.source.as_str()].into_iter().chain(r.locked.as_deref()))
        .collect();
    assert!(rows.iter().any(|r| r.locked.is_some()), "some figure is worked out from others or set by the pack");
    let tree = window.tree();
    let texts = window.texts();
    for name in names.iter().chain(&reasons) {
        let named = tree.update().nodes.iter().any(|(_, node)| node.label().is_some_and(|l| l == *name));
        assert!(named, "a cell is named with the whole text: {name}");
    }
    for name in &names {
        let painted: Vec<_> = texts.iter().filter(|t| t.text == *name).collect();
        assert!(!painted.is_empty(), "{name} is painted");
        assert!(painted.iter().all(|t| !t.elided && t.clip.contains_rect(t.rect)), "{name} is painted in full");
    }
    let cut: Vec<&str> = texts
        .iter()
        .filter(|t| (t.elided || !t.clip.contains_rect(t.rect)) && reasons.contains(&t.text.as_str()))
        .map(|t| t.text.as_str())
        .collect();
    assert!(cut.is_empty(), "no other cell is cut short: {cut:?}");
    // The columns are sized from a measure of the rows: they hold still over more frames, nothing creeping or cut late.
    let placed = |window: &Fixture| -> Vec<(String, craft::egui::Rect, bool)> {
        window
            .texts()
            .iter()
            .filter(|t| names.contains(&t.text.as_str()))
            .map(|t| (t.text.clone(), t.rect, t.elided))
            .collect()
    };
    let before = placed(&window);
    window.idle(4);
    assert_eq!(placed(&window), before, "the names stay where they were, in full");
    Ok(())
}

#[test]
fn a_us_households_figures_draw_all_six_columns_and_no_cell_is_raw_data() -> Got<()> {
    let (_dir, mut model) = crate::accounts::sample_shell(retirecraft_ops::sample::US_ILLINOIS_COUPLE)?;
    let rows = screen(&mut model).rows();
    model.apply(Intent::Show(View::Figures));
    let shell = Rc::new(RefCell::new(Shell::new(model)));
    let shown = shell.clone();
    let mut window = Fixture::new(move |ui| shown.borrow_mut().show(ui));
    window.overrides(key_overrides()).window(vec2(1280.0, 720.0)).idle(4);
    let texts = window.texts();
    for header in ["Figure", "Value", "Tax year", "Source", "Edited", "Can be changed"] {
        let placed = texts.iter().find(|t| t.text == header).ok_or(format!("the header {header} is drawn"))?;
        assert!(window.ctx().content_rect().contains_rect(placed.rect), "{header} is in view: {:?}", placed.rect);
    }
    assert!(
        rows.iter().all(|r| !r.value.starts_with(['[', '{'])),
        "no value is written as data: {:?}",
        rows.iter().filter(|r| r.value.starts_with(['[', '{'])).collect::<Vec<_>>()
    );
    let raw: Vec<&str> = texts.iter().map(|t| t.text.as_str()).filter(|t| t.starts_with(['[', '{'])).collect();
    assert!(raw.is_empty(), "no drawn cell is raw data: {raw:?}");
    assert!(
        rows.iter().any(|r| r.unit == Some(Unit::RateSchedule) && r.value.contains("over")),
        "a bracket table is written in words"
    );
    Ok(())
}
