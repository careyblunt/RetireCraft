//! The Spending screen's view (docs/07 §11.2 "Spending", §11.7 C1, C7, C9): it reads the [`SpendingModel`] and the
//! shell's [`SpendingRun`], and turns what the user does into [`SpendingIntent`]s, which it hands to the model once the
//! pass has drawn, and into the run's settings. It changes nothing itself.
//!
//! The expenses are a tile, "Add or change an expense", whose task takes the screen's place while it is open
//! ([`super::expense_task_view`], docs/ui-style-guide.md §3 and §4, #501), with a line for each kind of spending under
//! it until the Expenses hub's chart replaces them (#508). Beside it, the "Change the sustainable spending search" tile
//! opens the run's settings in their own task ([`super::search_task_view`], #503). The rule's editor, the cuts and the
//! sustainable spending follow, as before.
//!
//! Everything here is outcomes of a rule and a share the user set; nothing says a level or a rule is better (R17).

use super::common::{Names, boundary_words};
use super::data::{GuardrailMeasureItem, SpendingClass, SpendingRuleItem};
use super::expense_task_view::{expense_alert_key, expense_prefix};
use super::fields::{
    Buffers, ChartKind, ChartNotes, Held, Number, NumberInput, Questions, SeriesChart, choice, choice_at, field_key,
    form, number_field, questions_fold, reading_notices, removal_question, series_chart_with, what_if_notice,
};
use super::needs::{self, AddForm, Need};
use super::search_task::SearchIntent;
use super::search_task_view::{self as search, SearchView};
use super::spending::{
    MeasureKind, RestoreKind, RuleKind, SpendingIntent, SpendingModel, release_label, trigger_label,
};
use super::spending_run::{
    Outcome, PathsCut, Scope, Settings, SpendingResults, SpendingRun, Step, level_text, set_aside_text,
};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, tile_grid};
use crate::chart::{TableData, TableOptions, table};
use crate::flat;
use crate::format::{decimal, integer, money, percent};
use crate::i18n::{tr, tr_text, trf};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use craft::behavior::IconId;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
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
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    first: Option<Id>,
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
}

/// The control the focus goes to when a question or a task closes (C9, docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The task's remove button, or the tile when the expense it was on is gone.
    Remove,
    /// The button of the "Add or change an expense" tile.
    Tile,
    /// The button of the "Change the sustainable spending search" tile.
    SearchTile,
}

/// What a tile of the Spending screen opens: each tile is known by it, not by its place in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// "Add or change an expense".
    Expense,
    /// "Change the sustainable spending search" (#503).
    Search,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<SpendingIntent>,
    /// The button of the "Add or change an expense" tile.
    tile: Option<Id>,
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
    /// The screen's first control.
    pub(super) first: Option<Id>,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

/// The key prefix of the rule editor's fields.
const RULE: &str = "!";
/// The key the cuts chart's readout is kept under.
const CUTS: &str = "#";
/// The key the chart of paths cut by tax year keeps its readout under.
const PATHS_CUT: &str = "%";
/// The key of the Spending screen's tile grid.
const TILES: &str = "retirecraft.spending.tiles";
/// The icon of the "Add or change an expense" tile: the rail's Spending icon.
const EXPENSE_ICON: IconId = IconId::new("droplet");

/// Whose numbers a part of the screen shows, in words: the what-if copy's, or the household's own (C4).
fn source(what_if: bool) -> &'static str {
    if what_if { tr("what-if copy, not saved") } else { tr("the household's own") }
}

impl SpendingScreen {
    /// Shows the screen over the shell's household and run, and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        let task_was = self.open_task();
        let search_was = search::open_prefix(&self.model);
        self.model.refresh(shell);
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
            self.focus_back = Some(Back::Tile);
        }
        self.buffers.sync(self.model.revision());
        if self.seen != self.model.revision() {
            // The fields show the values in force again: nothing waits for a value.
            self.held.clear();
            self.seen = self.model.revision();
        }
        let ctx = ui.ctx().clone();
        // Cuts and sustainable spending are measured against the plan's spending: with none, there is nothing to run, and
        // the screen says what the plan still needs instead (#392).
        let needs = shell.needs();
        let settings = shell.spending_settings();
        let run = if needs::no_spending(&needs) { None } else { shell.spending() };
        if run.as_ref().is_some_and(|r| r.running()) {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let run = run.map(|r| &*r);
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, run, settings, &needs, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: the task opens on a new expense, as its tile opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Expense) {
            drawn.intents.push(SpendingIntent::OpenExpenseTask);
        }
        self.first = drawn.first;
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
            Back::SearchTile => drawn.search_tile,
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let task_before = self.open_task();
        let opens_task = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::OpenExpenseTask));
        let confirms_task = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::ConfirmExpense));
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, SpendingIntent::CancelRemove | SpendingIntent::ConfirmRemove));
        let search_before = search::open_prefix(&self.model);
        let expense_before = self.open_task().is_some();
        let opens_search = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::Search(SearchIntent::Open)));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        let task_closed = task_before.is_some() && self.open_task().is_none();
        self.after_task(task_before, opens_task, confirms_task);
        if search::after(&mut self.search, &self.model, &mut self.buffers, search_before.clone()) {
            self.focus_back = Some(Back::SearchTile);
        }
        // A request for one task kept the other, with something typed: the kept task's heading takes the focus.
        if opens_task && search_before.is_some() && search::open_prefix(&self.model).is_some() {
            search::kept(&mut self.search);
        }
        if opens_search && expense_before && self.open_task().is_some() && search::open_prefix(&self.model).is_none() {
            self.frame.open();
        }
        // A removal answered goes back to its remove button. One that closed the task, the expense gone, leaves the
        // focus to the tile, as `after_task` set it.
        if closes_dialog && !task_closed {
            self.focus_back = Some(Back::Remove);
        }
        if drawn.run_again {
            shell.rerun_spending();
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

    /// The key prefix the open task's fields keep what is typed under.
    fn open_task(&self) -> Option<String> {
        self.model.expense_task().map(expense_prefix)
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
                self.focus_back = Some(Back::Tile);
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some(was), Some(prefix))
                if opened && was == prefix && self.model.expense_task().is_some_and(|t| t.changed()) => {}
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
    }

    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// above a destination of one view.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    fn page(&mut self, ui: &mut Ui, run: Option<&SpendingRun>, settings: Settings, needs: &[Need], out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        // The task screen, while it is open, takes the screen's place (docs/ui-style-guide.md §4).
        if let Some(task) = self.model.expense_task().cloned() {
            self.expense_task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        // The share the last result was searched at, when none is set: the operation's default, as it said.
        let default = run
            .and_then(SpendingRun::landed)
            .filter(|l| l.settings.rate.is_none())
            .map(|l| l.sustainable.chosen.target);
        if let Some(task) = self.model.search_task().cloned() {
            let SpendingScreen { model, buffers, search: view, .. } = self;
            let drawn = search::page(ui, model, buffers, view, &task, default, &mut out.intents);
            out.first = drawn.first;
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
        // How far the run has gone, and a cancelled or failed run with the way to run again, at the top as on the Cash
        // flow screen: the results it is about sit below the expenses and the rule, often past the window's foot.
        if let Some(run) = run {
            run_status(ui, run, out);
        }
        self.expenses(ui, search::tile(settings, default), out);
        self.rule_editor(ui, out);
        if needs::no_spending(needs) {
            outline::heading(ui, tr("Spending cuts and sustainable spending"));
            if needs::blocks(needs) {
                out.go = needs::show(ui, needs, View::Spending);
            } else {
                Text::new(tr(
                    "Spending cuts and sustainable spending are measured against the plan's spending, and it has none yet: use Add or change an expense to add some.",
                ))
                .show(ui);
            }
            return;
        }
        if !needs.is_empty() {
            out.go = needs::show(ui, needs, View::Spending);
        }
        let Some(run) = run else { return };
        let Some(results) = run.model() else { return };
        if let Some(replayed) = &results.what_if
            && !run.shows_other_mode()
        {
            what_if_notice(ui, replayed);
        }
        self.cuts(ui, &results);
        self.sustainable(ui, &results);
        figures_and_disclaimer(ui, &results.figures, &results.disclaimer);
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

    /// The expenses: the "Add or change an expense" tile (docs/ui-style-guide.md §3), in the place of the list and the
    /// add button it replaces, then a read-only line for each kind of spending, counting its expenses and adding them up,
    /// so what the plan spends is still seen. The Expenses hub's chart replaces those lines (#508).
    fn expenses(&mut self, ui: &mut Ui, search_tile: TaskTile, out: &mut Drawn) {
        let model = &self.model;
        let what_if = model.reading().is_some_and(|r| r.what_if.is_some());
        let heading = trf(
            "Expenses in {scenario} ({source})",
            &[("scenario", &model.scenario_name()), ("source", source(what_if))],
        );
        outline::heading(ui, heading);
        let tile = TaskTile {
            icon: EXPENSE_ICON,
            title: tr("Add or change an expense").to_owned(),
            description: tr("Adds an expense to the plan, or changes or removes one.").to_owned(),
            status: model.expense_tile_status(),
        };
        // The search's tile comes after the expense tile (#503). Each tile is known by what it opens, not its place.
        let tiles = [(tile, Opens::Expense), (search_tile, Opens::Search)];
        let shown_tiles: Vec<TaskTile> = tiles.iter().map(|(tile, _)| tile.clone()).collect();
        let shown = tile_grid(ui, TILES, &shown_tiles, None);
        for (at, (_, opens)) in tiles.iter().enumerate() {
            let button = shown.buttons.get(at).copied().flatten();
            match opens {
                Opens::Expense => out.tile = button,
                Opens::Search => out.search_tile = button,
            }
            if shown.pressed == Some(at) {
                out.intents.push(match opens {
                    Opens::Expense => SpendingIntent::OpenExpenseTask,
                    Opens::Search => SpendingIntent::Search(SearchIntent::Open),
                });
            }
        }
        out.first = out.first.or(out.tile);
        for class in [SpendingClass::Essential, SpendingClass::Discretionary] {
            Text::new(model.class_summary(class)).show(ui);
        }
        Text::new(tr("Amounts are yearly, in the money of the plan's start.")).shade(Shade::Muted).show(ui);
    }

    /// The spending rule's editor: none, or a guardrail with its measure, trigger, release, cut and restore.
    fn rule_editor(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let draft = self.model.rule_draft();
        let heading = trf("Spending rule in {scenario}", &[("scenario", &self.model.scenario_name())]);
        // The rule is the scenario's, so its fold is kept by it: one closed in a scenario is not carried to another.
        let fold = format!("{}#{}", field_key(RULE, 5), self.model.scenario().map_or("", |s| s.id.as_str()));
        let buffers = &mut self.buffers;
        let mut rule = None;
        let next = form(ui, 2, &heading, |ui| {
            let mut next = draft.clone();
            let kinds = vec![
                Entry::new(RuleKind::None, tr("No rule: nothing is cut")),
                Entry::new(RuleKind::Guardrail, tr("A guardrail on discretionary spending")),
            ];
            let (kind, select) = choice_at(ui, tr("Spending rule"), draft.kind, &kinds);
            rule = select;
            if let Some(kind) = kind {
                next.kind = kind;
            }
            if draft.kind == RuleKind::None {
                return (next != draft).then_some(next);
            }
            // The guardrail's workings are advanced (#429 row 64, #432): folded away after the rule's choice. A chosen
            // guardrail needs its shares, so its fold starts open.
            let alerts = (1..=4).map(|n| field_key(RULE, n)).collect();
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                let measures = vec![
                    Entry::new(MeasureKind::PlannedPath, tr("The portfolio against the plan's single path")),
                    Entry::new(
                        MeasureKind::WithdrawalRate,
                        tr("The withdrawal rate against its rate at the first retirement"),
                    ),
                ];
                if let Some(measure) = choice(ui, tr("What the rule measures"), draft.measure, &measures) {
                    next.measure = measure;
                }
                let share =
                    |ui: &mut Ui, buffers: &mut Buffers, label: &str, n: u8, now: Option<f64>, max: Option<f64>| {
                        let key = field_key(RULE, n);
                        let input =
                            NumberInput::new(label, &key, now, Number::Percent).range(Some(0.0), max).required();
                        number_field(ui, buffers, input).flatten()
                    };
                if let Some(v) = share(ui, buffers, trigger_label(draft.measure), 1, draft.trigger, None) {
                    next.trigger = Some(v);
                }
                if let Some(v) = share(ui, buffers, release_label(draft.measure), 2, draft.release, None) {
                    next.release = Some(v);
                }
                if let Some(v) = share(ui, buffers, tr("Cut to discretionary spending"), 3, draft.cut, Some(1.0)) {
                    next.cut = Some(v);
                }
                let restores = vec![
                    Entry::new(RestoreKind::AtOnce, tr("At once, in full")),
                    Entry::new(RestoreKind::InSteps, tr("In steps, a share of the cut each tax year")),
                ];
                if let Some(restore) = choice(ui, tr("How spending is restored"), draft.restore, &restores) {
                    next.restore = restore;
                }
                if draft.restore == RestoreKind::InSteps
                    && let Some(v) = share(ui, buffers, tr("Given back each tax year"), 4, draft.step, Some(1.0))
                {
                    next.step = Some(v);
                }
                None
            };
            let questions = Questions { valued: true, alerts, body: &mut body };
            questions_fold(ui, &fold, tr("Advanced: the guardrail"), questions, buffers);
            (next != draft).then_some(next)
        });
        if let Some(next) = next {
            out.intents.push(SpendingIntent::EditRule(next));
        }
        // The rule's first control leads only when nothing above it takes the focus.
        out.first = out.first.or(rule);
        Text::new(tr(
            "A rule you set: while the measure is past the trigger, discretionary spending is cut by the share you chose, until the measure passes the release. Essential spending is never cut.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if draft.kind == RuleKind::Guardrail && draft.measure == MeasureKind::WithdrawalRate {
            let stops = match &draft.until {
                Some(until) => boundary_words(until, &Names::with_people(self.model.names())),
                None => tr("never: it applies to the end of the plan").to_owned(),
            };
            Text::new(trf("The rule stops applying: {when}.", &[("when", &stops)])).show(ui);
            Text::new(tr("Changing when the rule stops applying is not built on this screen yet."))
                .shade(Shade::Muted)
                .show(ui);
        }
        if let Some(text) = self.model.dropped_until_text(&draft) {
            Notice::new(Tone::Warn, text).show(ui);
        }
        if self.model.rule_held()
            && let Some(text) = draft.held_text()
        {
            Notice::new(Tone::Info, text).show(ui);
        }
    }

    /// The cuts the rule made: on the single path by tax year, and how often across the simulated paths.
    fn cuts(&mut self, ui: &mut Ui, results: &SpendingResults) {
        let what_if = results.what_if.is_some();
        let Some(years) = &results.cuts else {
            outline::heading(ui, trf("Spending cuts ({source})", &[("source", source(what_if))]));
            Text::new(tr("No spending rule is set in this result, so nothing is cut.")).show(ui);
            return;
        };
        if let Some(why) = &results.rule_set_aside {
            // The run went on without the rule: no chart of cuts it never made, and no "nothing cut" read as its verdict
            // (rule 15).
            outline::heading(ui, trf("Spending cuts ({source})", &[("source", source(what_if))]));
            crate::sentences::notice(&set_aside_text(why)).show(ui);
            return;
        }
        let labels: Vec<String> = years.iter().map(|y| y.label.clone()).collect();
        let series = vec![(tr("Cut on the single path").to_owned(), years.iter().map(|y| y.cut).collect())];
        let heading = trf(
            "Share of discretionary spending cut on the single path, by tax year ({source})",
            &[("source", source(what_if))],
        );
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency: &results.currency,
            shares: true,
            point: tr("Tax year on the cuts chart"),
        };
        let cut = results.years_cut();
        let planned_path =
            matches!(self.model.rule(), SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::PlannedPath, .. });
        // How to read the chart and what it adds up to are the chart's own: in its panel.
        series_chart_with(ui, CUTS, &chart, &mut self.buffers, ChartNotes::Shown, |ui, _| {
            Text::new(tr("Each tax year's cut is a share of that year's own discretionary spending, so it is the same in today's money and in the money of each year."))
                .shade(Shade::Muted)
                .show(ui);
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
        });
        if let Some(paths) = &results.paths {
            paths_text(ui, paths, what_if);
            self.paths_cut_chart(ui, paths, &results.currency, what_if);
        }
    }

    /// The share of all the simulated paths the rule cut spending in, by tax year.
    fn paths_cut_chart(&mut self, ui: &mut Ui, paths: &PathsCut, currency: &str, what_if: bool) {
        let heading =
            trf("Share of simulated paths with spending cut, by tax year ({source})", &[("source", source(what_if))]);
        let Some(years) = &paths.by_tax_year else {
            outline::heading(ui, heading);
            Text::new(tr("This result does not say which tax years the simulated paths were cut in, so there is no chart of them."))
                .shade(Shade::Muted)
                .show(ui);
            return;
        };
        let labels: Vec<String> = years.iter().map(|y| y.label.clone()).collect();
        let series = vec![(tr("Paths cut").to_owned(), years.iter().map(|y| y.share).collect())];
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency,
            shares: true,
            point: tr("Tax year on the paths cut chart"),
        };
        series_chart_with(ui, PATHS_CUT, &chart, &mut self.buffers, ChartNotes::Shown, |ui, _| {
            Text::new(tr(
                "Each tax year's share is of all the simulated paths, those that run short included, so it does not change with the share that last.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        });
    }

    /// The sustainable spending: the settings it runs at, the level at each share, and the plan's own.
    fn sustainable(&mut self, ui: &mut Ui, results: &SpendingResults) {
        let what_if = results.what_if.is_some();
        outline::heading(ui, trf("Sustainable spending, in today's money ({source})", &[("source", source(what_if))]));
        let chosen = results.chosen();
        Text::new(tr(
            "The share asked for and the spending scaled are settings, not recommendations: change them with Change the sustainable spending search. The table's other shares are fixed defaults and can't be changed here.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        Text::new(level_text(&chosen, &results.currency)).show(ui);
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
        // The section's heading covers the table, so its panel has no title of its own.
        Panel::untitled().show(ui, |ui| table(ui, &data, &TableOptions::full_height()));
        let counted = results.counted_in.clone().unwrap_or_else(|| tr("the plan's first month").to_owned());
        Text::new(trf(
            "The plan's own spending, counted in {month}: {amount} a year in today's money. With it, {share} of simulated paths last to the end of the plan.",
            &[
                ("month", &counted),
                ("amount", &money(&results.currency, results.current_spending, Style::NoMinor)),
                ("share", &percent(results.current_success_rate)),
            ],
        ))
        .show(ui);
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
}

/// How often the rule cut across the simulated paths, in words.
fn paths_text(ui: &mut Ui, paths: &PathsCut, what_if: bool) {
    outline::heading(
        ui,
        trf("How often the rule cut across the simulated paths ({source})", &[("source", source(what_if))]),
    );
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
        out.first = out.first.or(Some(again.response.id));
        out.run_again = again.clicks > 0;
    }
}
