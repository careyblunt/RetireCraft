//! The Spending destination's view (docs/07 §11.2 "Spending", §11.7 C1, C7, C9), drawn on both its tabs, Expenses
//! and Spending rule (#508): it reads the [`SpendingModel`] and the shell's [`SpendingRun`], and turns what the user
//! does into [`SpendingIntent`]s, which it hands to the model once the pass has drawn, and into the run's settings. It
//! changes nothing itself.
//!
//! Expenses is a hub (docs/ui-style-guide.md §2): a chart of the plan's yearly spending, essential and discretionary
//! ([`super::expenses_hub`]), then one tile, "Add or change an expense", whose task takes the hub's place while it is
//! open ([`super::expense_task_view`], #501). The Spending rule tab holds the rule's tile, "Set the spending rule"
//! ([`super::rule_task_view`], #502), and "Change the sustainable spending search" ([`super::search_task_view`],
//! #503), each task taking the tab's place in the same way. It is a hub too (#509): the run's state, then its output,
//! the sustainable spending beside the plan's own and a chart of the cuts the rule made ([`super::rule_hub`]), then
//! the two tiles. One task of the screen is open at a time, shown on its own tab: a request for a task that keeps
//! another, with something typed, shows the tab of the one kept.
//!
//! Everything here is outcomes of a rule and a share the user set; nothing says a level or a rule is better (R17).

use super::cash_flow::CashFlowRun;
use super::chart_view::{Lead, plan_ranges};
use super::common::{Replayed, warning_context};
use super::data::{GuardrailMeasureItem, SpendingRuleItem};
use super::expense_task_view::{expense_alert_key, expense_prefix};
use super::expenses_hub::{Grouped, Grouping, LayerKind, MOST_LAYERS, chart_heading, grouped, series_names};
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, Held, SeriesChart, about_count, reading_notices,
    removal_question, series_chart_headed, series_chart_with, what_if_notice,
};
use super::needs::{self, AddForm, Need};
use super::rule_hub::{cuts_chart, headline};
use super::rule_task::settled_set_aside;
use super::rule_task_view::{RULE, rule_alert_key};
use super::search_task::SearchIntent;
use super::search_task_view::{self as search, SearchView};
use super::spending::{SpendingIntent, SpendingModel};
use super::spending_run::{Outcome, PathsCut, Scope, Settings, SpendingResults, SpendingRun, Step, set_aside_text};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, tile_grid};
use crate::chart::{TableData, TableOptions, table};
use crate::flat;
use crate::format::{decimal, integer, money, percent};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::sentences::{Raised, Said, said};
use crate::shell::results::OpWarning;
use crate::shell::{Intent, ShellModel, View};
use craft::behavior::IconId;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
use std::cell::Cell;
use std::collections::BTreeMap;

/// The Spending screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct SpendingScreen {
    /// The view model.
    pub model: SpendingModel,
    pub(super) buffers: Buffers,
    /// Where the focus goes once the next pass has drawn: a question or a task closed.
    focus_back: Option<Back>,
    /// Choices of the task's fields that need a value, held by their field's key until it is typed.
    pub(super) held: BTreeMap<String, Held>,
    /// The view model's revision the held choices were made under.
    seen: u64,
    /// The frame of the task screen while it is open: its heading's focus and its question before a discard.
    pub(super) frame: TaskFrame,
    /// The expense chosen in the task's first question while something was typed for the one before, as the intent
    /// that chooses it: it waits for the discard question's answer.
    switching: Option<SpendingIntent>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    pub(super) focus_choice: bool,
    /// The "Change the sustainable spending search" task's view, while it is open (#503).
    search: SearchView,
    /// What the warnings of the Expenses chart's timeline are said with: the household's names.
    warning_context: crate::sentences::Context,
}

/// The control the focus goes to when a question or a task closes (C9, docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The task's remove button, or the tile when the expense it was on is gone.
    Remove,
    /// The button of the "Add or change an expense" tile.
    Tile,
    /// The button of the "Set the spending rule" tile.
    RuleTile,
    /// The button of the "Change the sustainable spending search" tile.
    SearchTile,
}

/// What a tile of the Spending screen opens: each tile is known by it, not by its place in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Opens {
    /// "Add or change an expense".
    Expense,
    /// "Set the spending rule" (#502).
    Rule,
    /// "Change the sustainable spending search" (#503).
    Search,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<SpendingIntent>,
    /// The button of the "Add or change an expense" tile.
    tile: Option<Id>,
    /// The button of the "Set the spending rule" tile.
    pub(super) rule_tile: Option<Id>,
    /// The task's remove button, while an expense is chosen.
    pub(super) remove_button: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    pub(super) frame: Option<FrameDrawn>,
    /// The button of the "Change the sustainable spending search" tile.
    search_tile: Option<Id>,
    /// What the search task screen's frame drew and was asked, while it is open.
    search_frame: Option<FrameDrawn>,
    /// The run is to run again.
    run_again: bool,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

/// The key the Spending rule hub's cuts chart keeps its readout, its table and its fold under.
const CUTS: &str = "#";
/// The key of the Expenses hub's tile grid.
const TILES: &str = "retirecraft.spending.tiles";
/// The key the Expenses hub's chart keeps its readout, its table and its fold under, and its controls grouped as
/// essential and discretionary.
const EXPENSES: &str = "$";
/// The key the Expenses hub's chart keeps its controls under grouped by expense, so each grouping keeps its own (#540).
const BY_EXPENSE: &str = "$/";
/// The icon of the "Add or change an expense" tile: the rail's Spending icon.
const EXPENSE_ICON: IconId = IconId::new("droplet");

/// The tile the focus goes back to once the task keyed under `prefix` has closed.
fn back_to(prefix: &str) -> Back {
    if prefix == RULE { Back::RuleTile } else { Back::Tile }
}

/// Draws `tiles` as one grid kept under `key`, each known by what it opens, not by its place in the grid: its button,
/// for the focus to go back to, and its task asked for when it is pressed.
pub(super) fn opens_tiles(ui: &mut Ui, key: &str, tiles: &[(TaskTile, Opens)], out: &mut Drawn) {
    let shown_tiles: Vec<TaskTile> = tiles.iter().map(|(tile, _)| tile.clone()).collect();
    let shown = tile_grid(ui, key, &shown_tiles, None);
    for (at, (_, opens)) in tiles.iter().enumerate() {
        let button = shown.buttons.get(at).copied().flatten();
        match opens {
            Opens::Expense => out.tile = button,
            Opens::Rule => out.rule_tile = button,
            Opens::Search => out.search_tile = button,
        }
        if shown.pressed == Some(at) {
            out.intents.push(match opens {
                Opens::Expense => SpendingIntent::OpenExpenseTask,
                Opens::Rule => SpendingIntent::OpenRuleTask,
                Opens::Search => SpendingIntent::Search(SearchIntent::Open),
            });
        }
    }
}

/// Whose numbers a part of the screen shows, in words: the what-if copy's, or the household's own (C4).
pub(super) fn source(what_if: bool) -> &'static str {
    if what_if { tr("what-if copy, not saved") } else { tr("the household's own") }
}

impl SpendingScreen {
    /// Shows `view`, Expenses or Spending rule, over the shell's household and run, and carries out what the user asked
    /// in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel, view: View) {
        let task_was = self.open_task();
        let search_was = search::open_prefix(&self.model);
        self.model.refresh(shell);
        self.warning_context = warning_context(shell, self.model.reading());
        // The search task closed the same way, or its settings were changed elsewhere: its tile takes the focus.
        if search::after(&mut self.search, &self.model, &mut self.buffers, search_was) {
            self.focus_back = Some(Back::SearchTile);
        }
        // The plan, the household or the what-if mode changed under the open task, or its expense changed elsewhere,
        // which closed it: its tile takes the focus.
        if let Some(was) = task_was
            && self.open_task().is_none()
        {
            self.forget(&was);
            self.switching = None;
            self.focus_back = Some(back_to(&was));
        }
        self.buffers.sync(self.model.revision());
        if self.seen != self.model.revision() {
            // The fields show the values in force again: nothing waits for a value.
            self.held.clear();
            self.seen = self.model.revision();
        }
        let ctx = ui.ctx().clone();
        let needs = shell.needs();
        let settings = shell.spending_settings();
        // Each tab reads only its own run (#508). Expenses charts the single path's spending, which the shell's Cash flow
        // run reads, as Cash flow and Withdrawals do: with nothing to project, or no expense to chart, nothing runs.
        // Cuts and sustainable spending are measured against the plan's spending: with none, there is nothing to run,
        // and the tab says what the plan still needs instead (#392).
        let nothing_to_chart = self.model.expenses().is_empty() && self.model.event_spending.classes.is_empty();
        let runs = if view == View::Expenses {
            let run = if needs::blocks(&needs) || nothing_to_chart { None } else { shell.cash_flow() };
            Runs::Expenses(run.map(|r| &*r))
        } else {
            let run = if needs::no_spending(&needs) { None } else { shell.spending() };
            Runs::Rule(run.map(|r| &*r))
        };
        if runs.running() {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, view, runs, settings, &needs, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: the task opens on a new expense, as its tile opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Expense) {
            drawn.intents.push(SpendingIntent::OpenExpenseTask);
        }
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        let search_drawn = drawn.search_frame.take();
        search::settle(&mut self.search, &ctx, rtl, shell, &self.model, &mut drawn.intents, search_drawn);
        // A question or a task closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to the tile when the expense it was on is gone (C9). A measuring pass skips focus requests, so the
        // focus waits for a pass that makes them, as the announcements do.
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.tile),
            Back::Tile => drawn.tile,
            Back::RuleTile => drawn.rule_tile,
            Back::SearchTile => drawn.search_tile,
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let task_before = self.open_task();
        let opens_task =
            drawn.intents.iter().any(|i| matches!(i, SpendingIntent::OpenExpenseTask | SpendingIntent::OpenRuleTask));
        let confirms_task =
            drawn.intents.iter().any(|i| matches!(i, SpendingIntent::ConfirmExpense | SpendingIntent::ConfirmRule));
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, SpendingIntent::CancelRemove | SpendingIntent::ConfirmRemove));
        let search_before = search::open_prefix(&self.model);
        let asks_task =
            opens_task || drawn.intents.iter().any(|i| matches!(i, SpendingIntent::Search(SearchIntent::Open)));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        let task_closed = task_before.is_some() && self.open_task().is_none();
        self.after_task(task_before, opens_task, confirms_task);
        if search::after(&mut self.search, &self.model, &mut self.buffers, search_before.clone()) {
            self.focus_back = Some(Back::SearchTile);
        }
        // A request for the expense or rule task kept the search task, with something typed: its heading takes the
        // focus. A request for the search task over a kept expense or rule task needs no such step: that task's page is
        // the one showing, and nothing on it asks for the search task (`after_task` refocuses a task kept over a
        // request for the other of the two).
        if opens_task && search_before.is_some() && search::open_prefix(&self.model).is_some() {
            search::kept(&mut self.search);
        }
        // A task kept over a request for one on the other tab is shown on its own tab, where its notice says why and its
        // heading takes the focus.
        if asks_task && let Some(tab) = self.task_tab().filter(|tab| *tab != view) {
            shell.apply(Intent::Show(tab));
        }
        // A removal answered goes back to its remove button. One that closed the task, the expense gone, leaves the
        // focus to the tile, as `after_task` set it.
        if closes_dialog && !task_closed {
            self.focus_back = Some(Back::Remove);
        }
        if drawn.run_again {
            if view == View::Expenses {
                shell.apply(Intent::RerunCashFlow);
            } else {
                shell.rerun_spending();
            }
        }
        if let Some(form) = drawn.go {
            shell.ask_form(form);
        }
        // A measuring pass drops what is announced in it, so the words wait for a pass that says them.
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    /// The tab the open task shows on, if one is open: an expense's on Expenses, the rule's and the search's on Spending
    /// rule.
    fn task_tab(&self) -> Option<View> {
        if self.model.expense_task().is_some() {
            Some(View::Expenses)
        } else if self.model.rule_task().is_some() || self.model.search_task().is_some() {
            Some(View::SpendingRule)
        } else {
            None
        }
    }

    /// The key prefix the open task's fields keep what is typed under.
    fn open_task(&self) -> Option<String> {
        self.model.expense_task().map(expense_prefix).or_else(|| self.model.rule_task().map(|_| RULE.to_owned()))
    }

    /// Whether the open task holds something typed.
    fn task_changed(&self) -> bool {
        self.model.expense_task().is_some_and(|t| t.changed()) || self.model.rule_task().is_some_and(|t| t.changed())
    }

    /// Drops what was typed, and the choices held, under `prefix`.
    fn forget(&mut self, prefix: &str) {
        self.buffers.forget(prefix);
        self.held.retain(|key, _| !key.starts_with(prefix));
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &craft::egui::Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        if self.model.rule_task().is_some() {
            return self.settle_rule_task(ctx, rtl, shell.panel(), &frame_drawn, drawn);
        }
        let Some(task) = self.model.expense_task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            SpendingIntent::EditExpense(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| task.changed());
        // Another expense chosen while something is typed for this one asks first (docs/ui-style-guide.md §4).
        let chosen = drawn.intents.iter().position(|i| matches!(i, SpendingIntent::ChooseExpense(_)));
        if typed && let Some(at) = chosen {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(SpendingIntent::ConfirmExpense),
            Some(TaskEnd::Leave) => drawn.intents.push(SpendingIntent::CloseExpenseTask),
            Some(TaskEnd::Switch) => {
                if let Some(choose) = self.switching.take() {
                    drawn.intents.push(choose);
                }
            }
            // The choice is put back: it was never changed, and it takes the focus again.
            Some(TaskEnd::Stay) => {
                self.switching = None;
                self.focus_choice = true;
            }
            None => {}
        }
    }

    /// What opening, confirming or closing the task leaves for the view: an opened task's heading takes the focus and
    /// its fields show its draft; a closed one gives the focus back to its tile; a refused confirm says its problem beside
    /// its field.
    fn after_task(&mut self, before: Option<String>, opened: bool, confirmed: bool) {
        let now = self.open_task();
        // Opened, or kept with something typed over a request for it: its heading takes the focus and is said.
        if opened && now.is_some() {
            self.frame.open();
        }
        match (&before, &now) {
            // Closed: confirmed, removed or left. Its tile takes the focus back.
            (Some(was), None) => {
                self.forget(was);
                self.focus_back = Some(back_to(was));
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some(was), Some(prefix)) if opened && was == prefix && self.task_changed() => {}
            // Opened, or another expense chosen: the fields show the draft, not what was typed for the one before.
            (was, Some(prefix)) if was.as_ref() != Some(prefix) || opened => {
                if let Some(was) = was.clone() {
                    self.forget(&was);
                }
                let prefix = prefix.clone();
                self.forget(&prefix);
            }
            _ => {}
        }
        if !confirmed {
            return;
        }
        if let Some(task) = self.model.expense_task().cloned()
            && let Some((field, why)) = &task.problem
            && let Some(key) = expense_alert_key(&expense_prefix(&task), *field)
        {
            self.buffers.alert(&key, why.clone());
        }
        let problems = self.model.rule_task().map(|t| t.problems.clone()).unwrap_or_default();
        for (field, why) in problems {
            if let Some(key) = rule_alert_key(field) {
                self.buffers.alert(&key, why);
            }
        }
    }

    fn page(&mut self, ui: &mut Ui, view: View, runs: Runs<'_>, settings: Settings, needs: &[Need], out: &mut Drawn) {
        let run = match runs {
            Runs::Rule(run) => run,
            Runs::Expenses(_) => None,
        };
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        let expenses = view == View::Expenses;
        // The task screen, while it is open, takes its tab's place (docs/ui-style-guide.md §4).
        if let Some(task) = self.model.expense_task().cloned().filter(|_| expenses) {
            self.expense_task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.rule_task().cloned().filter(|_| !expenses) {
            self.rule_task_page(ui, &task, out);
            return;
        }
        // The share the last result was searched at, when none is set: the operation's default, as it said.
        let default = run
            .and_then(SpendingRun::landed)
            .filter(|l| l.settings.rate.is_none())
            .map(|l| l.sustainable.chosen.target);
        if let Some(task) = self.model.search_task().cloned().filter(|_| !expenses) {
            let SpendingScreen { model, buffers, search: view, .. } = self;
            let drawn = search::page(ui, model, buffers, view, &task, default, &mut out.intents);
            out.search_frame = Some(drawn);
            return;
        }
        reading_notices(ui, reading);
        if self.model.scenario().is_none() {
            Text::new(tr("The household has no scenario, so it has no spending to show.")).show(ui);
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        if let Runs::Expenses(run) = runs {
            self.expenses_hub(ui, run, needs, out);
            return;
        }
        self.rule_hub(ui, run, settings, default, needs, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the expense")) {
                Some(true) => out.intents.push(SpendingIntent::ConfirmRemove),
                Some(false) => out.intents.push(SpendingIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The Expenses hub (docs/ui-style-guide.md §2): its output, the chart of the plan's spending by tax year, essential
    /// and discretionary ([`super::expenses_hub`]), then its one tile, "Add or change an expense" (§3), and nothing else.
    fn expenses_hub(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, needs: &[Need], out: &mut Drawn) {
        self.expenses_chart(ui, run, needs, out);
        let tile = TaskTile {
            icon: EXPENSE_ICON,
            title: tr("Add or change an expense").to_owned(),
            description: tr("Adds an expense to the plan, or changes or removes one.").to_owned(),
            status: self.model.expense_tile_status(),
        };
        opens_tiles(ui, TILES, &[(tile, Opens::Expense)], out);
    }

    /// The chart of the plan's spending by tax year, as the projection works it out on its single path, essential and
    /// discretionary piled a bar a tax year, from the shell's Cash flow run `run`, with "Show as table" and its slider
    /// outside "About this chart", and its notes in that fold under it, the line counting the run's warnings outside it.
    /// What the plan still needs, when it can't be projected; how far the run has gone; a cancelled or failed run, with
    /// the way to run again. With no expense, the panel says there is nothing to chart: nothing is made up.
    fn expenses_chart(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, needs: &[Need], out: &mut Drawn) {
        let landed = run.and_then(CashFlowRun::landed);
        let what_if = match landed {
            Some(landed) => landed.what_if.is_some(),
            None => self.model.reading().is_some_and(|r| r.what_if.is_some()),
        };
        let plan = trf("{plan} ({source})", &[("plan", &self.model.scenario_name()), ("source", source(what_if))]);
        let heading = match landed {
            Some(landed) => chart_heading(&plan, landed.output.real),
            None => trf("Spending by tax year in {plan}", &[("plan", &plan)]),
        };
        if needs::blocks(needs) {
            Panel::new(heading).show(ui, |ui| out.go = needs::show(ui, needs, View::Expenses));
            return;
        }
        if !needs.is_empty() {
            out.go = needs::show(ui, needs, View::Expenses);
        }
        if let Some(run) = run {
            if landed.is_none() {
                Panel::new(heading).show(ui, |ui| out.run_again = expenses_status(ui, run));
                return;
            }
            out.run_again = expenses_status(ui, run);
        }
        let yearly = landed.map(|landed| self.model.spending_by_year(landed)).unwrap_or_default();
        let warnings = run.map(|run| said_warnings(run.warnings(), &self.warning_context)).unwrap_or_default();
        // The lines that can't be sorted by kind are warnings of the chart's own: counted outside the fold with the run's,
        // and opening it when they change (ui-style-guide §2).
        // The same lines whichever the grouping, so a change of grouping does not open the fold.
        let said: Vec<String> = warnings.iter().map(|w| w.line()).chain(yearly.unsorted.iter().cloned()).collect();
        let grouping = self.model.grouping();
        let by_expense = grouping == Grouping::Expense;
        // Grouped by expense, each line that can't be sorted is charted as a layer of its own, and the fold says so.
        let unsorted = if by_expense { &yearly.unsorted_charted } else { &yearly.unsorted };
        let [essential, discretionary] = series_names();
        let layered = grouped(&yearly.by_expense);
        let series = if yearly.labels.is_empty() {
            Vec::new()
        } else if by_expense {
            layered.series.clone()
        } else {
            vec![
                (essential.to_owned(), yearly.essential.clone()),
                (discretionary.to_owned(), yearly.discretionary.clone()),
            ]
        };
        // The layer switches, and the years to each person's retirement and the next ten (#536). No switch of money
        // basis: the run is in one basis, and no screen runs it in the other. Each grouping keeps its own hidden layers;
        // the years shown are the chart's, whichever grouping shows them.
        let ranges = landed
            .map(|landed| {
                let starts: Vec<&str> = landed.years.iter().map(|y| y.start.as_str()).collect();
                let household = self.model.reading().map(|r| &r.household);
                plan_ranges(household, &landed.output.scenario.id, &starts)
            })
            .unwrap_or_default();
        let kept = if by_expense { BY_EXPENSE } else { EXPENSES };
        // The years shown are kept under the chart's own key, and the grouping's controls start from them.
        if kept != EXPENSES {
            let range = self.buffers.chart_view(EXPENSES).range;
            let mut view = self.buffers.chart_view(kept);
            view.range = range;
            self.buffers.set_chart_view(kept, view);
        }
        let entries = [
            Entry::new(Grouping::Kind, tr("Essential and discretionary").to_owned()),
            Entry::new(Grouping::Expense, tr("By expense").to_owned()),
        ];
        let picked: Cell<Option<Grouping>> = Cell::new(None);
        // The way of grouping leads the chart's row of controls, over the picture and outside the fold (#540), its label
        // beside it as "Years shown" has, so the row stays one line and the tile in view.
        let lead = |ui: &mut Ui| {
            Text::new(tr("Group spending:")).show(ui);
            let mut chosen = grouping;
            Select::new(tr("Group spending").to_owned(), Bind::bound(&mut chosen), &entries).show(ui);
            if chosen != grouping {
                picked.set(Some(chosen));
            }
        };
        let chart = SeriesChart {
            heading: &heading,
            labels: &yearly.labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: self.model.currency(),
            shares: false,
            point: tr("Tax year on the spending chart"),
            parts: ChartParts {
                controls: Some(ChartControls { ranges: &ranges, kept: Some(kept), lead: Some(Lead(&lead)) }),
                ..ChartParts::default()
            },
        };
        let notes = ChartNotes::Folded { warnings: &said, undated: &[] };
        let events_error = self.model.events_error().map(str::to_owned);
        series_chart_with(ui, EXPENSES, &chart, &mut self.buffers, notes, |ui, _| {
            if !warnings.is_empty() {
                let count = u64::try_from(warnings.len()).unwrap_or(u64::MAX);
                // A plain line: the fold's own heading is the outline's level here.
                Text::new(trn(count, "{n} warning from the projection", "{n} warnings from the projection")).show(ui);
                for warning in &warnings {
                    crate::sentences::notice(warning).show(ui);
                }
            }
            if let Some(why) = &events_error {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            Text::new(tr(
                "These are the projection's own figures, on its single path at the scenario's own assumptions: each expense as it grows, the spending events add or change, household spending stepped down after the first death by the plan's share for a survivor, and any cut a spending rule makes to discretionary spending. Essential spending is never cut.",
            ))
            .shade(Shade::Muted)
            .show(ui);
            for line in unsorted {
                Notice::new(Tone::Warn, line.clone()).show(ui);
            }
            if by_expense {
                Text::new(tr(
                    "Grouped by expense, each layer is one expense with its survivor's share, one event's spending, one debt's payments or one event's one-time costs, so each bar is the year's spending in all, as Cash flow shows it.",
                ))
                .shade(Shade::Muted)
                .show(ui);
                let named_by_run: Vec<&str> =
                    yearly.by_expense.iter().filter(|l| l.kind == LayerKind::Other).map(|l| l.name.as_str()).collect();
                if !named_by_run.is_empty() {
                    Text::new(trf(
                        "These layers are lines the projection names that no item of the plan does, under the projection's own names: {items}.",
                        &[("items", &named_by_run.join(", "))],
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                }
                if yearly.by_expense.iter().any(|l| l.kind == LayerKind::Unsorted) {
                    Text::new(tr(
                        "A layer marked \"not sorted by kind\" holds an expense together with a debt or an event that has the same id: the projection adds their spending up as one. Its warning above says which.",
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                }
                if let Some(text) = piled_note(&layered, crate::chart::patterns(ui)) {
                    Text::new(text).shade(Shade::Muted).show(ui);
                }
            } else if !yearly.left_out.is_empty() {
                Text::new(trf(
                    "Not on this chart, as they are no expense of either kind: {items}. Cash flow shows them with the rest of the plan's spending.",
                    &[("items", &yearly.left_out.join(", "))],
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
            if let Some(landed) = landed {
                figures_and_disclaimer(ui, &landed.output.figures, &landed.output.disclaimer);
            }
        });
        // And a change of the years shown under this grouping is the chart's.
        if kept != EXPENSES {
            let range = self.buffers.chart_view(kept).range;
            let mut view = self.buffers.chart_view(EXPENSES);
            view.range = range;
            self.buffers.set_chart_view(EXPENSES, view);
        }
        if let Some(grouping) = picked.get() {
            out.intents.push(SpendingIntent::GroupSpending(grouping));
        }
    }

    /// The Spending rule hub (docs/ui-style-guide.md §2, #509): its output, the headline and the cuts chart
    /// ([`super::rule_hub`]), then its two tiles, "Set the spending rule" and "Change the sustainable spending search"
    /// (§3), and nothing else. `default` is the share the last result was searched at, when none is set.
    fn rule_hub(
        &mut self,
        ui: &mut Ui,
        run: Option<&SpendingRun>,
        settings: Settings,
        default: Option<f64>,
        needs: &[Need],
        out: &mut Drawn,
    ) {
        self.rule_output(ui, run, needs, out);
        // A rule the last finished run set aside needs attention. The search's tile comes after the rule's (#503).
        self.rule_tile(ui, settled_set_aside(run).as_ref(), search::tile(settings, default), out);
    }

    /// The Spending rule hub's output, from the Spending run `run`: in one panel, the headline, the sustainable spending
    /// at the share chosen beside the plan's own spending (docs/07 §7.10), then the cuts chart, a line for the cut on the
    /// single path and one for the share of simulated paths cut, with its slider and "Show as table" outside "About this
    /// chart", and how to read a cut, how often the paths were cut, the table at each share of paths and the run's
    /// warnings inside it, the warnings counted outside it. Over the panel, the run's state: how far it has gone, and a
    /// cancelled or failed run with Run again. Before a run has given a result, the run's state takes the output's place
    /// and no figure is shown; with no spending, or what the plan still needs to run, the panel says so.
    fn rule_output(&mut self, ui: &mut Ui, run: Option<&SpendingRun>, needs: &[Need], out: &mut Drawn) {
        let results = run.and_then(SpendingRun::model);
        let what_if = match &results {
            Some(results) => results.what_if.is_some(),
            None => self.model.reading().is_some_and(|r| r.what_if.is_some()),
        };
        let heading = trf(
            "Sustainable spending and spending cuts in {plan} ({source})",
            &[("plan", &self.model.scenario_name()), ("source", source(what_if))],
        );
        if needs::blocks(needs) {
            Panel::new(heading).show(ui, |ui| out.go = needs::show(ui, needs, View::SpendingRule));
            return;
        }
        if needs::no_spending(needs) {
            Panel::new(heading).show(ui, |ui| {
                Text::new(tr(
                    "Spending cuts and sustainable spending are measured against the plan's spending, and it has none yet: use Add or change an expense, on Expenses, to add some.",
                ))
                .show(ui);
            });
            return;
        }
        if !needs.is_empty() {
            out.go = needs::show(ui, needs, View::SpendingRule);
        }
        let Some(run) = run else { return };
        let Some(results) = results else {
            // No run has given a result yet: its state takes the output's place, and no figure is made up (rule 15).
            Panel::new(heading).show(ui, |ui| run_status(ui, run, out));
            return;
        };
        run_status(ui, run, out);
        // The result's own what-if notice, when it says other than the one over the screen: the result is of edits
        // held before the last one, as a run going over it is. The same notice twice says nothing more, and would push
        // the tiles out of view.
        let over_screen = self.model.reading().and_then(|r| r.what_if.as_ref());
        if let Some(replayed) = &results.what_if
            && !run.shows_other_mode()
            && over_screen != Some(replayed)
        {
            results_what_if_notice(ui, replayed);
        }
        let cuts = cuts_chart(&results);
        let warnings = said_warnings(run.warnings(), &self.warning_context);
        let said: Vec<String> = warnings.iter().map(Said::line).collect();
        let [chosen, own] = headline(&results);
        let count = about_count(&said, &[]);
        // With no rule, or one set aside, nothing was cut: the headline says why there is no line.
        let no_cuts = results.cuts.is_none() || results.rule_set_aside.is_some();
        let head = |ui: &mut Ui| {
            Text::new(chosen.clone()).show(ui);
            Text::new(own.clone()).show(ui);
            if let Some(why) = &results.rule_set_aside {
                // The run went on without the rule: no line of cuts it never made, and no "nothing cut" read as its
                // verdict (rule 15).
                crate::sentences::notice(&set_aside_text(why)).show(ui);
            } else if results.cuts.is_none() {
                Text::new(tr("No spending rule is set in this result, so nothing is cut.")).show(ui);
            }
            if let Some(count) = &count {
                Notice::new(Tone::Warn, count.clone()).show(ui);
            }
        };
        let chart = SeriesChart {
            heading: &heading,
            labels: &cuts.labels,
            series: &cuts.series,
            kind: ChartKind::Lines,
            currency: &results.currency,
            shares: true,
            point: tr("Tax year on the cuts chart"),
            parts: ChartParts::default(),
        };
        let notes = ChartNotes::Headlined { warnings: &said, undated: &[], says_empty: no_cuts };
        let planned_path =
            matches!(self.model.rule(), SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::PlannedPath, .. });
        series_chart_headed(ui, CUTS, &chart, &mut self.buffers, notes, head, |ui, _| {
            if !warnings.is_empty() {
                let count = u64::try_from(warnings.len()).unwrap_or(u64::MAX);
                // A plain line: the fold's own heading is the outline's level here.
                Text::new(trn(count, "{n} warning from the run", "{n} warnings from the run")).show(ui);
                for warning in &warnings {
                    crate::sentences::notice(warning).show(ui);
                }
            }
            if !no_cuts {
                cut_notes(ui, &results, planned_path);
            }
            if let Some(paths) = results.paths.as_ref().filter(|_| results.rule_set_aside.is_none()) {
                paths_text(ui, paths);
            }
            sustainable(ui, &results);
            figures_and_disclaimer(ui, &results.figures, &results.disclaimer);
        });
    }
}

/// How to read the cuts chart's lines, and what the single path's line adds up to, in "About this chart".
fn cut_notes(ui: &mut Ui, results: &SpendingResults, planned_path: bool) {
    let Some(years) = &results.cuts else { return };
    Text::new(tr("Each tax year's cut is a share of that year's own discretionary spending, so it is the same in today's money and in the money of each year."))
        .shade(Shade::Muted)
        .show(ui);
    match results.paths.as_ref().map(|p| p.by_tax_year.is_some()) {
        Some(true) => {
            Text::new(tr(
                "Each tax year's share of simulated paths cut is of all the paths, those that run short included, so it does not change with the share that last.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        Some(false) => {
            Text::new(tr(
                "This result does not say which tax years the simulated paths were cut in, so the chart has no line of them.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        None => {}
    }
    let cut = results.years_cut();
    if cut == 0 {
        Text::new(tr("On the single path the rule cuts nothing in any tax year.")).show(ui);
        if planned_path {
            Text::new(tr(
                "The portfolio measure compares each path with the scenario's single path without its stress tests, so the single path itself is cut only when a stress test is set.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
    } else {
        Text::new(trf(
            "On the single path the rule cuts spending in {n} of {total} tax years.",
            &[
                ("n", &integer(u64::try_from(cut).unwrap_or(u64::MAX))),
                ("total", &integer(u64::try_from(years.len()).unwrap_or(u64::MAX))),
            ],
        ))
        .show(ui);
    }
}

/// How often the rule cut across the simulated paths, in words, in "About this chart".
fn paths_text(ui: &mut Ui, paths: &PathsCut) {
    let lasted = trf(
        "Of {paths} simulated paths, {lasted} last to the end of the plan.",
        &[("paths", &integer(u64::from(paths.paths))), ("lasted", &integer(u64::from(paths.succeeded)))],
    );
    Text::new(lasted).show(ui);
    match paths.cut_share {
        Some(share) => {
            Text::new(trf(
                "In {share} of the paths that last, the rule cut spending at least once. A cut is not a failure.",
                &[("share", &percent(share))],
            ))
            .show(ui);
        }
        None => {
            Text::new(tr("No simulated path lasts, so there is no share of lasting paths with a cut.")).show(ui);
        }
    }
    if let Some(spread) = &paths.periods_cut {
        Text::new(trf(
            "In the lasting paths with a cut, spending was cut in {p50} tax years at the median, {p10} at the 10th percentile and {p90} at the 90th.",
            &[("p50", &decimal(spread.p50, 0)), ("p10", &decimal(spread.p10, 0)), ("p90", &decimal(spread.p90, 0))],
        ))
        .show(ui);
    }
}

/// The sustainable spending at each share of paths, as a table, with the search's settings, in "About this chart".
fn sustainable(ui: &mut Ui, results: &SpendingResults) {
    let what_if = results.what_if.is_some();
    Text::new(tr(
        "The share asked for and the spending scaled are settings, not recommendations: change them with Change the sustainable spending search. The table's other shares are fixed defaults and can't be changed here.",
    ))
    .shade(Shade::Muted)
    .show(ui);
    let rows = results
        .levels
        .iter()
        .map(|level| {
            let asked = if level.chosen {
                trf("{share} (the share chosen)", &[("share", &percent(level.target))])
            } else {
                percent(level.target)
            };
            let amount = match (level.outcome, level.annual_spending) {
                (Outcome::Found, Some(amount)) => money(&results.currency, amount, Style::NoMinor),
                (Outcome::AboveSearchRange, _) => tr("Above the largest level tried").to_owned(),
                _ => tr("Not reached even with none").to_owned(),
            };
            vec![asked, amount, percent(level.success_rate)]
        })
        .collect();
    let data = TableData {
        label: trf("Spending at each share of paths, in today's money ({source})", &[("source", source(what_if))]),
        headers: vec![
            tr("Share of paths asked for").to_owned(),
            tr("Yearly spending, in today's money").to_owned(),
            tr("Share of paths that last at it").to_owned(),
        ],
        rows,
    };
    // The table's name says what it holds: its panel has no title of its own.
    Panel::untitled().show(ui, |ui| table(ui, &data, &TableOptions::full_height()));
    let scaled = match results.scope {
        Scope::All => tr("every expense stream"),
        Scope::DiscretionaryOnly => tr("the discretionary expense streams"),
    };
    Text::new(trf(
        "The search scaled {scaled} by one factor, in {runs} runs of {paths} simulated paths each, drawn the same way every time, so the same plan gives the same answer. Debt payments and one-time items are not scaled.",
        &[
            ("scaled", scaled),
            ("runs", &integer(u64::from(results.search_runs))),
            ("paths", &integer(u64::from(results.search_paths))),
        ],
    ))
    .shade(Shade::Muted)
    .show(ui);
}

/// The what-if notice of the results shown, when they are of other held edits than the screen's notice says: how many
/// edits the copy they were worked out on had applied, and the first it refused.
fn results_what_if_notice(ui: &mut Ui, replayed: &Replayed) {
    let mut notice = Notice::new(
        Tone::Info,
        trn(
            u64::try_from(replayed.applied).unwrap_or(u64::MAX),
            "What-if: the results below are of the household with {n} held edit applied, not of every edit held now.",
            "What-if: the results below are of the household with {n} held edits applied, not of every edit held now.",
        ),
    );
    if let Some(refused) = &replayed.refused {
        notice = notice.lines([refused.clone()]);
    }
    notice.show(ui);
}

/// How far the run has gone, why the last one failed or that it was cancelled, with the way to run again.
fn run_status(ui: &mut Ui, run: &SpendingRun, out: &mut Drawn) {
    if run.shows_other_mode()
        && let Some(landed) = run.landed()
    {
        let text = if landed.what_if.is_some() {
            tr(
                "The results below are of the what-if copy, not of the household: the household's own run has given no result yet.",
            )
        } else {
            tr(
                "The results below are of the household, not of the what-if copy: the what-if run has given no result yet.",
            )
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if let Some(progress) = run.progress() {
        let (done, total) = (u64::from(progress.done), u64::from(progress.total));
        let text = match progress.step {
            Step::Cuts if total == 0 => tr("Projecting the single path.").to_owned(),
            Step::Cuts => trf(
                "Reading the cuts on the single path: {done} of {total} tax years.",
                &[("done", &integer(done)), ("total", &integer(total))],
            ),
            Step::Paths => trf(
                "Running the simulated paths: {done} of {total}.",
                &[("done", &integer(done)), ("total", &integer(total))],
            ),
            Step::Search => trf(
                "Searching for the sustainable spending: {done} simulated paths run so far.",
                &[("done", &integer(done))],
            ),
        };
        Text::new(text).show(ui);
        let share = if total > 0 { done as f64 / total as f64 } else { 0.0 };
        if total > 0 {
            Progress::new(share as f32).label(tr("Spending results progress")).show(ui);
        }
        if run.landed().is_some() {
            Text::new(tr("Updating: the results below are the last ones, until the new run finishes."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
    if let Some(failure) = run.failure() {
        let text = trf(
            "The spending results could not be worked out: {message} ({code})",
            &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
        );
        Notice::new(Tone::Warn, text).show(ui);
        if run.landed().is_some() {
            Notice::new(
                Tone::Warn,
                tr("The results below are from the run before the one that failed, so they may not show the latest changes."),
            )
            .show(ui);
        }
    }
    if run.cancelled() && !run.running() {
        let text = if run.landed().is_some() {
            tr(
                "The run was cancelled. The results below are from the run before it, so they may not show the latest changes.",
            )
        } else {
            tr("The run was cancelled, so there are no spending results to show.")
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if (run.cancelled() || run.failure().is_some()) && !run.running() {
        let again = flat::icon_button(tr("Run again"), flat::AGAIN)
            .description(tr("Works out the cuts and the sustainable spending again."))
            .show(ui);
        out.run_again = again.clicks > 0;
    }
}

/// The run a tab reads: Expenses the shell's Cash flow run, Spending rule the Spending run; `None` when nothing runs.
#[derive(Clone, Copy)]
enum Runs<'a> {
    Expenses(Option<&'a CashFlowRun>),
    Rule(Option<&'a SpendingRun>),
}

impl Runs<'_> {
    /// Whether the run is going, so the page is drawn again as it goes.
    fn running(&self) -> bool {
        match self {
            Runs::Expenses(run) => run.is_some_and(CashFlowRun::running),
            Runs::Rule(run) => run.is_some_and(SpendingRun::running),
        }
    }
}

/// The Expenses chart's run, in the words of [`chart_run_status`]. Whether "Run again" was pressed.
fn expenses_status(ui: &mut Ui, run: &CashFlowRun) -> bool {
    let failed = |message: &str, code: &str| {
        trf("The plan's spending could not be worked out: {message} ({code})", &[("message", message), ("code", code)])
    };
    let words = RunWords {
        progress: tr("Spending chart progress"),
        cancelled: tr("The run was cancelled, so there is no spending to chart."),
        failed: &failed,
    };
    chart_run_status(ui, run, &words)
}

/// What [`chart_run_status`] says that is the chart's own.
pub(super) struct RunWords<'a> {
    /// The name of the run's progress bar.
    pub progress: &'a str,
    /// That the run was cancelled before it gave any result, so there is nothing to chart.
    pub cancelled: &'a str,
    /// That the run failed, given its message, translated, and its code.
    pub failed: &'a dyn Fn(&str, &str) -> String,
}

/// The run of a chart read from the shell's Cash flow run (Expenses', Income's by year): whose result it shows, how far
/// the run going now has gone, why the last one failed or that it was cancelled, with the way to run again, in the
/// chart's `words`. Whether "Run again" was pressed.
pub(super) fn chart_run_status(ui: &mut Ui, run: &CashFlowRun, words: &RunWords<'_>) -> bool {
    if let Some(landed) = run.landed() {
        if run.shows_other_mode() {
            let text = if landed.what_if.is_some() {
                tr(
                    "The chart below is of the what-if copy, not of the household: the household's own run has given no result yet.",
                )
            } else {
                tr(
                    "The chart below is of the household, not of the what-if copy: the what-if run has given no result yet.",
                )
            };
            Notice::new(Tone::Warn, text).show(ui);
        } else if let Some(replayed) = &landed.what_if {
            what_if_notice(ui, replayed);
        }
    }
    if let Some((done, total)) = run.progress() {
        let text = if total == 0 {
            tr("Projecting the tax years.").to_owned()
        } else {
            trf(
                "Reading the tax years: {done} of {total}.",
                &[("done", &integer(u64::from(done))), ("total", &integer(u64::from(total)))],
            )
        };
        Text::new(text).show(ui);
        let share = if total > 0 { f64::from(done) / f64::from(total) } else { 0.0 };
        Progress::new(share as f32).label(words.progress.to_owned()).show(ui);
        if run.landed().is_some() {
            Text::new(tr("Updating: the chart below is the last one, until the new run finishes."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
    if let Some(failure) = run.failure() {
        let text = (words.failed)(&tr_text(&failure.message), &failure.code);
        Notice::new(Tone::Warn, text).show(ui);
        if run.landed().is_some() {
            Notice::new(
                Tone::Warn,
                tr("The chart below is from the run before the one that failed, so it may not show the latest changes."),
            )
            .show(ui);
        }
    }
    if run.cancelled() && !run.running() {
        let text = if run.landed().is_some() {
            tr(
                "The run was cancelled. The chart below is from the run before it, so it may not show the latest changes.",
            )
            .to_owned()
        } else {
            words.cancelled.to_owned()
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if (run.cancelled() || run.failure().is_some()) && !run.running() {
        let again = flat::icon_button(tr("Run again"), flat::AGAIN)
            .description(tr("Runs the projection and reads its tax years again."))
            .show(ui);
        return again.clicks > 0;
    }
    false
}

/// The `warnings` of a run, a line a code as the Overview says them: its first warning, with the tax year it first arose
/// in and how many times.
pub(super) fn said_warnings(warnings: Vec<OpWarning>, context: &crate::sentences::Context) -> Vec<Said> {
    let mut codes: Vec<(OpWarning, usize)> = Vec::new();
    for warning in warnings {
        match codes.iter_mut().find(|(first, _)| first.code == warning.code) {
            Some((_, count)) => *count += 1,
            None => codes.push((warning, 1)),
        }
    }
    codes
        .iter()
        .map(|(first, count)| {
            let mut concerns = Vec::new();
            if let Some(year) = first.tax_year.as_ref() {
                concerns.push(trf("from tax year {year}", &[("year", &year.label)]));
            }
            concerns.push(trn(u64::try_from(*count).unwrap_or(u64::MAX), "{n} time", "{n} times"));
            let data = first.data.clone().unwrap_or(serde_json::Value::Null);
            let raised = Raised { code: &first.code, data: &data, account: first.account.as_deref(), context };
            said(&raised, Some(&first.message), concerns)
        })
        .collect()
}

/// What the "By expense" chart's last layer piles and why, when it piles any (#540): with more than [`MOST_LAYERS`]
/// layers, which layers share a colour, told apart by a fill pattern as `patterns` ("Patterns on charts", #556) has
/// them: each layer's own with it on, else only for a layer whose colour repeats an earlier one's (#201).
pub fn piled_note(layered: &Grouped, patterns: bool) -> Option<String> {
    let other = layered.series.last().filter(|_| !layered.other.is_empty())?;
    let (n, most, items) = ((layered.series.len() - 1).to_string(), MOST_LAYERS.to_string(), layered.other.join(", "));
    let text = if layered.over() && patterns {
        trf(
            "{layer} piles every other layer: {items}. The {n} lines that can't be sorted by kind each keep a layer of their own, so the chart draws more than {most} layers and some share a colour and a fill pattern.",
            &[("layer", &other.0), ("items", &items), ("n", &n), ("most", &most)],
        )
    } else if layered.over() {
        trf(
            "{layer} piles every other layer: {items}. The {n} lines that can't be sorted by kind each keep a layer of their own, so the chart draws more than {most} layers; a layer whose colour repeats an earlier layer's is hatched.",
            &[("layer", &other.0), ("items", &items), ("n", &n), ("most", &most)],
        )
    } else {
        trf(
            "{layer} piles the smallest by their total over the plan, so the chart keeps to {most} layers: {items}.",
            &[("layer", &other.0), ("most", &most), ("items", &items)],
        )
    };
    Some(text)
}
