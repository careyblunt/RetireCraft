//! The Plans hub's view (docs/07 §11.2 "Plans", §11.7 C1, C3, C5, C7, C9, docs/ui-style-guide.md §2, #558): the output,
//! "Your plans side by side", with each plan's key results beside the current one's and the assumptions table in a fold
//! under it; then the tiles of the tasks (§3), and nothing else. A task's screen takes the hub's place while it is open
//! ([`super::scenarios_tasks_view`]). It reads the [`ScenariosModel`] and turns what the user does into
//! [`ScenariosIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.

use super::compare::{CompareRun, Landed, RESULTS, result_name};
use super::event_fields::EditorState;
use super::fields::{deletion_question, field_key, reading_notices, what_if_notice};
use super::needs::{self, AddForm, Need};
use super::scenarios::{Comparison, PlanDraft, PlanTask, PlanTaskKind, ScenariosIntent, ScenariosModel, result_text};
use super::scenarios_tasks_view::{self as tasks, TaskDrawn};
use super::task::{TaskEnd, TaskFrame, TaskTile, tile_grid};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::format::{basis, integer};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use craft::behavior::IconId;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::sections::Section;

/// The most rows of the key results the output shows at once: the rest scroll in the table, so the tiles under it stay
/// in view at 1920×1080 (docs/ui-style-guide.md §2).
pub const TABLE_ROWS: u16 = 4;

/// The key results of spending or measured against it: with no spending they mean nothing yet, and are left out (#392).
const SPENDING_MEASURED: [&str; 4] = ["lifetime_spending", "shortfall_total", "success_rate", "cut_share"];

/// The key the tile grid keeps its row heights under.
const TILES: &str = "retirecraft.plans.tiles";

/// The Plans screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct ScenariosScreen {
    /// The plan chosen in the task's first question while a name is typed, held until the discard question is answered.
    switching: Option<ScenariosIntent>,
    /// The view model.
    pub model: ScenariosModel,
    state: EditorState,
    /// The frame of the task screen, while a task is open: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// Where the focus goes once the next pass has drawn.
    focus_back: Option<Back>,
    /// The task last seen open: once it closes, the focus goes back to the tile that opens it.
    tile_of_task: Option<PlanTaskKind>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    first: Option<Id>,
}

/// The control the focus goes to when a question or the task closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The task's tile: the task has just closed (docs/ui-style-guide.md §4).
    Tile,
    /// The task's Delete button: the question about it was answered with the task still open.
    Delete,
    /// The first field of the new move, after a move was taken off.
    MoveField,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
struct Drawn {
    intents: Vec<ScenariosIntent>,
    /// The button of each tile, by the task it opens.
    tiles: Vec<(PlanTaskKind, Option<Id>)>,
    /// The output's table: the hub's first stop.
    table: Option<Id>,
    /// What the task screen drew, while a task is open.
    task: TaskDrawn,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

/// What the output drew.
#[derive(Default)]
struct Output {
    intents: Vec<ScenariosIntent>,
    table: Option<Id>,
    go: Option<AddForm>,
}

impl ScenariosScreen {
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// Shows the Plans screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        let open_was = self.model.task().map(tasks::prefix);
        self.model.refresh(shell);
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        // The comparison runs, or runs again, when what it is of changed since it last ran (C3, C4).
        if let Some(ask) = self.model.ask()
            && let Some(run) = shell.compare(ask)
            && run.running()
        {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let run = shell.compare_run();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, run, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        let first_tile = drawn.tiles.first().and_then(|(_, id)| *id);
        self.first = drawn.task.frame.as_ref().and_then(|f| f.first).or(drawn.table).or(first_tile);
        // A question or the task closed last pass: the focus goes to the control that stands for it, as this pass drew
        // it (C9). A measuring run leaves it for the real run, which makes the request (#212).
        let task_open = self.model.task().is_some();
        let tile =
            self.tile_of_task.and_then(|kind| drawn.tiles.iter().find(|(k, _)| *k == kind)).and_then(|(_, id)| *id);
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Tile => tile,
            Back::Delete => drawn.task.delete,
            Back::MoveField => drawn.task.move_field,
        });
        // The discard question asked over the task keeps the focus: moved out of it, the question would close.
        if let Some(id) = back
            && !(task_open && self.frame.asking())
        {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        if let Some(form) = drawn.go {
            shell.ask_form(form);
        }
        self.apply(shell, drawn.intents);
        // The task opened or closed in this pass: its fields start afresh, its heading takes the focus, and the focus
        // goes back to its tile once it has closed.
        let open_now = self.model.task().map(tasks::prefix);
        if let (Some(was), None) = (&open_was, &open_now) {
            self.state.forget(was);
            self.focus_back = Some(Back::Tile);
        }
        if open_was != open_now
            && let Some(now) = &open_now
        {
            self.state.forget(now);
            self.frame.open();
            self.tile_of_task = self.model.task().map(PlanTask::kind);
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's commands, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &craft::egui::Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(task) = self.model.task() else { return };
        let Some(frame_drawn) = drawn.task.frame.as_ref() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            ScenariosIntent::EditTask(draft) => Some(task.differs(draft)),
            _ => None,
        });
        // The new move's point waits for a value from the start: it counts as typed once a kind of point is chosen.
        let prefix = tasks::prefix(task);
        let empty_point = task.kind() == PlanTaskKind::Moves && !self.state.point_chosen(&field_key(&prefix, 2));
        let waiting = self.state.waiting_under(&prefix) && !empty_point;
        let typed = edited.unwrap_or_else(|| task.typed()) || waiting;
        // Another plan chosen while a name is typed asks first, so the name does not carry over silently.
        if self.model.task().is_some_and(PlanTask::typed)
            && let Some(PlanDraft::Manage(now)) = self.model.task().map(|t| &t.draft)
            && let Some(at) = drawn
                .intents
                .iter()
                .position(|i| matches!(i, ScenariosIntent::EditTask(PlanDraft::Manage(next)) if next.plan != now.plan))
        {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to the warnings panel and to the question about a deletion while they are open.
        let escaped = !shell.panel() && self.model.removal().is_none() && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(ScenariosIntent::ConfirmTask),
            Some(TaskEnd::Leave) => drawn.intents.push(ScenariosIntent::CloseTask),
            Some(TaskEnd::Switch) => {
                if let Some(choose) = self.switching.take() {
                    // The name field shows the plan chosen's own name, not the one typed for the other.
                    if let Some(task) = self.model.task() {
                        self.state.buffers.refill(&tasks::name_key(task));
                    }
                    drawn.intents.push(choose);
                }
            }
            // The choice is put back: it was never changed.
            Some(TaskEnd::Stay) => self.switching = None,
            None => {}
        }
    }

    /// Hands what the pass drew to the model, and sets where the focus goes once the next pass has drawn.
    fn apply(&mut self, shell: &mut ShellModel, intents: Vec<ScenariosIntent>) {
        for intent in intents {
            let wanted = match &intent {
                ScenariosIntent::CancelDelete => Some(Back::Delete),
                ScenariosIntent::EditTask(PlanDraft::Moves(next)) => {
                    let before = match self.model.task().map(|t| &t.draft) {
                        Some(PlanDraft::Moves(was)) => was.moves.len(),
                        _ => 0,
                    };
                    (next.moves.len() < before).then_some(Back::MoveField)
                }
                _ => None,
            };
            self.model.apply(shell, intent);
            if wanted.is_some() {
                self.focus_back = wanted;
            }
        }
    }

    fn page(&mut self, ui: &mut Ui, run: Option<&CompareRun>, out: &mut Drawn) {
        let task = self.model.task().cloned();
        if let Some(reading) = self.model.reading()
            && task.is_none()
        {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        // A task screen, while it is open, takes the screen's place (docs/ui-style-guide.md §4).
        if let Some(task) = task {
            let ScenariosScreen { model, state, frame, .. } = self;
            out.task = tasks::page(ui, model, state, frame, &task, &mut out.intents);
            if let Some(removal) = model.removal().cloned() {
                match deletion_question(ui, &removal, tr("Delete the plan")) {
                    Some(true) => out.intents.push(ScenariosIntent::ConfirmDelete),
                    Some(false) => out.intents.push(ScenariosIntent::CancelDelete),
                    None => {}
                }
            }
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let shown = self.output(ui, run);
        out.table = shown.table;
        out.go = shown.go;
        out.intents.extend(shown.intents);
        self.tiles(ui, out);
    }

    /// The hub's output (docs/ui-style-guide.md §2): the plans' key results side by side, in a panel, with "Run
    /// simulated paths too", and the assumptions table in a fold under them that opens only on the user's click.
    fn output(&self, ui: &mut Ui, run: Option<&CompareRun>) -> Output {
        Panel::new(tr("Your plans side by side")).show(ui, |ui| self.output_body(ui, run)).unwrap_or_default()
    }

    /// What the output's panel holds.
    fn output_body(&self, ui: &mut Ui, run: Option<&CompareRun>) -> Output {
        let mut out = Output::default();
        if self.model.ask().is_none() {
            Text::new(tr(
                "Plans are set side by side once there are two. Make a copy of this one in Copy, rename or delete a plan, change the copy, and the two are compared here.",
            ))
            .show(ui);
            return out;
        }
        let mut paths = self.model.paths();
        let toggle = Checkbox::new(Bind::bound(&mut paths))
            .label(tr("Run simulated paths too"))
            .description(tr("Adds each plan's share of simulated paths that last the plan. It takes longer."))
            .show(ui);
        if let Some(on) = toggle.events.committed() {
            out.intents.push(ScenariosIntent::SetPaths(*on));
        }
        let Some(run) = run else { return out };
        if let Some((done, total)) = run.progress() {
            let text = if total == 0 {
                tr("Comparing the plans.").to_owned()
            } else {
                trf(
                    "Comparing the plans: {done} of {total} simulated paths.",
                    &[("done", &integer(u64::from(done))), ("total", &integer(u64::from(total)))],
                )
            };
            Text::new(text).show(ui);
            let share = if total > 0 { f64::from(done) / f64::from(total) } else { 0.0 };
            Progress::new(share as f32).label(tr("Comparison progress")).show(ui);
            // The last comparison stays shown, at full contrast, under the words that say it is updating (C3).
            if run.landed().is_some() {
                Notice::new(Tone::Info, tr("Updating: the figures below are from the last comparison.")).show(ui);
            }
        }
        if let Some(failure) = run.failure() {
            let mut text = trf(
                "The plans could not be compared: {message} ({code})",
                &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
            );
            if run.landed().is_some() {
                text.push(' ');
                text.push_str(tr(
                    "Both tables below, the key results and the assumptions, are from an earlier run, so they may not show the latest changes.",
                ));
            }
            Notice::new(Tone::Warn, text).show(ui);
        }
        if run.cancelled() && !run.running() {
            let text = if run.landed().is_some() {
                tr(
                    "The run was cancelled. Both tables below, the key results and the assumptions, are from an earlier run, so they may not show the latest changes.",
                )
            } else {
                tr("The run was cancelled, so there is no comparison to show.")
            };
            Notice::new(Tone::Warn, text).show(ui);
        }
        let Some(landed) = run.landed() else { return out };
        if let Some(replayed) = &landed.what_if {
            what_if_notice(ui, replayed);
        }
        let (form, first) = self.landed_comparison(ui, landed);
        out.go = form;
        out.table = first;
        out
    }

    /// A comparison that landed: its key results and the plans' assumptions and decisions, both as the run read the
    /// household, so the two tables are of the same moment.
    ///
    /// What the plans still need, together, as the run read the household (#392, rule 15): with nothing to project, it
    /// is said in place of the key results; otherwise above them, and with no spending the results measured against
    /// spending are left out. The form a button of it asked for, and the key results' table.
    fn landed_comparison(&self, ui: &mut Ui, landed: &Landed) -> (Option<AddForm>, Option<Id>) {
        let mut comparison = self.model.comparison(landed);
        // Each plan's own needs, in the order of the columns: a plan is judged on what it has, not its siblings.
        let plans = &landed.result.scenarios;
        let needs: Vec<Vec<Need>> = plans.iter().map(|row| needs::of(&landed.household, &row.scenario.id)).collect();
        if !needs.is_empty() && needs.iter().all(|n| needs::blocks(n)) {
            outline::subheading(ui, trf("Key results, {basis}", &[("basis", basis(comparison.real))]));
            return (needs.first().and_then(|n| needs::show(ui, n, View::Scenarios)), None);
        }
        let mut form = None;
        for (row, need) in plans.iter().zip(&needs).filter(|(_, n)| !n.is_empty()) {
            let title = trf("What {plan} still needs", &[("plan", &row.scenario.name)]);
            form = form.or(needs::notice(ui, &title, need, View::Scenarios, needs::blocks(need)));
        }
        // A plan with nothing to project has no results, and what is measured against spending means nothing for one
        // with no spending: their cells say so, and a difference from a first plan left blank is no difference.
        let blocked: Vec<bool> = needs.iter().map(|n| needs::blocks(n)).collect();
        let unmeasured: Vec<bool> = needs.iter().map(|n| needs::no_spending(n)).collect();
        for line in &mut comparison.results {
            let Some(key) = RESULTS.iter().copied().find(|key| result_name(key) == line.label) else { continue };
            let measured = SPENDING_MEASURED.contains(&key);
            let blank: Vec<Option<&str>> = (0..line.cells.len())
                .map(|at| {
                    if blocked.get(at).copied().unwrap_or(false) {
                        Some(tr("no result: nothing to project yet"))
                    } else if measured && unmeasured.get(at).copied().unwrap_or(false) {
                        Some(tr("not measured: no spending yet"))
                    } else {
                        None
                    }
                })
                .collect();
            let first_blank = blank.first().is_some_and(Option::is_some);
            for (at, cell) in line.cells.iter_mut().enumerate() {
                if let Some(words) = blank.get(at).copied().flatten() {
                    *cell = words.to_owned();
                    if let Some(value) = line.values.get_mut(at) {
                        *value = None;
                    }
                } else if first_blank && let Some(Some(value)) = line.values.get(at) {
                    *cell = result_text(key, *value, &comparison.currency);
                }
            }
            if first_blank || blank.iter().skip(1).all(Option::is_some) {
                line.differs = false;
            }
        }
        let first = comparison.columns.first().cloned().unwrap_or_default();
        Text::new(trf(
            "Each plan is set beside {first}, the current plan. A difference says how much more or less it is; it does not say which to choose.",
            &[("first", &first)],
        ))
        .shade(Shade::Muted)
        .show(ui);
        let heading = trf("Key results, {basis}", &[("basis", basis(comparison.real))]);
        outline::subheading(ui, heading.clone());
        // With the simulated paths on, their two share rows are among the rows shown, right after net worth; the rest
        // scroll in the table.
        let mut lines = comparison.results.clone();
        if comparison.paths {
            let shares = [result_name("success_rate"), result_name("cut_share")];
            let (mut first, rest): (Vec<_>, Vec<_>) = lines.into_iter().partition(|l| shares.contains(&l.label));
            let mut ordered: Vec<_> = rest;
            let at = 1.min(ordered.len());
            ordered.splice(at..at, first.drain(..));
            lines = ordered;
        }
        let shown = compare_table(ui, &heading, tr("Result"), &comparison, &lines, Some(TABLE_ROWS));
        if !comparison.paths {
            Text::new(tr("Shares of simulated paths are not shown: tick Run simulated paths too to add them."))
                .shade(Shade::Muted)
                .show(ui);
        }
        let differing: Vec<&str> =
            comparison.assumptions.iter().filter(|l| l.differs).map(|l| l.label.as_str()).collect();
        let differences = if differing.is_empty() {
            tr("The plans make the same assumptions and decisions in every line.").to_owned()
        } else {
            trf("Lines that differ between the plans: {lines}.", &[("lines", &differing.join("; "))])
        };
        // The warnings are in the fold, with a line outside that counts them, so the tiles are seen without scrolling
        // at 1920×1080 (docs/ui-style-guide.md §2).
        if !comparison.warnings.is_empty() {
            Text::new(trn(
                u64::try_from(comparison.warnings.len()).unwrap_or(u64::MAX),
                "{n} warning: see Assumptions and decisions side by side.",
                "{n} warnings: see Assumptions and decisions side by side.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        // The assumptions table and the warnings are under the key results in a fold of their own, which only the
        // user's click opens.
        Section::new(tr("Assumptions and decisions side by side"))
            .id_salt("plans_assumptions")
            .initially_open(false)
            .show(ui, |ui, _| {
                Text::new(differences.clone()).show(ui);
                compare_table(
                    ui,
                    tr("Assumptions and decisions"),
                    tr("Assumption or decision"),
                    &comparison,
                    &comparison.assumptions,
                    None,
                );
                for warning in &comparison.warnings {
                    crate::sentences::show(ui, warning);
                }
            });
        // The figures used and the disclaimer are never folded away (R18, docs/07 §15.2).
        figures_and_disclaimer(ui, &landed.result.figures, &landed.result.disclaimer);
        (form, Some(shown))
    }

    /// The tiles of the tasks the current plan offers, in the order of docs/ui-style-guide.md §3; a task that can't be
    /// done in it has no tile.
    fn tiles(&self, ui: &mut Ui, out: &mut Drawn) {
        let shown: Vec<(PlanTaskKind, TaskTile)> = PlanTaskKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let status = self.model.tile_status(kind)?;
                let tile = TaskTile {
                    icon: icon_of(kind),
                    title: kind.title().to_owned(),
                    description: kind.description().to_owned(),
                    status,
                };
                Some((kind, tile))
            })
            .collect();
        let tiles: Vec<TaskTile> = shown.iter().map(|(_, tile)| tile.clone()).collect();
        let drawn = tile_grid(ui, TILES, &tiles, None);
        out.tiles = shown.iter().zip(&drawn.buttons).map(|((kind, _), id)| (*kind, *id)).collect();
        if let Some(at) = drawn.pressed
            && let Some((kind, _)) = shown.get(at)
        {
            out.intents.push(ScenariosIntent::OpenTask(*kind));
        }
    }
}

/// The icon of a task's tile, from the project's icon set.
fn icon_of(kind: PlanTaskKind) -> IconId {
    IconId::new(match kind {
        PlanTaskKind::Manage => "copy",
        PlanTaskKind::Dates => "calendar",
        PlanTaskKind::Figures => "chart_line",
        PlanTaskKind::Rules => "funnel",
        PlanTaskKind::Moves => "compass",
        PlanTaskKind::Try => "adjustments",
    })
}

/// A comparison's lines as a table titled `heading`: what each line is, its value in each plan, and whether the values
/// differ, in words, so a difference is not shown by colour alone (C9). `rows` is how many it shows at once, the rest
/// scrolling in the table. Its id.
fn compare_table(
    ui: &mut Ui,
    heading: &str,
    first: &str,
    comparison: &Comparison,
    lines: &[super::scenarios::CompareLine],
    rows: Option<u16>,
) -> Id {
    let mut headers = vec![first.to_owned()];
    headers.extend(comparison.columns.iter().cloned());
    headers.push(tr("Across the plans").to_owned());
    let body = lines
        .iter()
        .map(|line| {
            let mut row = vec![line.label.clone()];
            row.extend(line.cells.iter().cloned());
            row.push(if line.differs { tr("differs").to_owned() } else { tr("the same").to_owned() });
            row
        })
        .collect();
    let options = TableOptions { widths: Widths::Fill, max_rows: rows, ..TableOptions::full_height() };
    let data = TableData { label: heading.to_owned(), headers, rows: body };
    table(ui, &data, &options)
}
