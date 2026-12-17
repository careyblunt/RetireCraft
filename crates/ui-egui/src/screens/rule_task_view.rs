//! The "Set the spending rule" task screen (docs/ui-style-guide.md §4, #502), in the Spending screen's place: whether
//! the plan has a rule, then, in "Advanced: the guardrail", how it works. Its tile on the Spending screen is drawn here
//! too. It reads the [`SpendingModel`] and turns what the user does into [`SpendingIntent`]s. It changes nothing itself.

use super::fields::{Buffers, Number, NumberInput, Questions, choice, choice_at, field_key, form, number_field};
use super::fields::{questions_fold, reading_notices};
use super::rule_task::{
    MeasureKind, RestoreKind, RuleDraft, RuleField, RuleKind, RuleTask, release_label, trigger_label,
};
use super::spending::{SpendingIntent, SpendingModel};
use super::spending_run::RuleSetAside;
use super::spending_view::{Drawn, Opens, SpendingScreen, opens_tiles};
use super::task::{FrameDrawn, TaskEnd, TaskTile, TaskWords};
use crate::i18n::{tr, trf};
use crate::outline;
use craft::behavior::IconId;
use craft::egui::{Context, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;

/// The key prefix of the rule task's fields, so they never share what is typed with an expense's or the run's. The
/// task belongs to one plan, so one prefix serves.
pub(super) const RULE: &str = "!";
/// The key of the rule's tile grid.
const TILES: &str = "retirecraft.spending.rule.tiles";
/// The icon of the "Set the spending rule" tile: a funnel, for spending narrowed while the rule cuts it. No other tile or
/// rail row uses it.
const RULE_ICON: IconId = IconId::new("funnel");

/// The field a problem with `field` is said beside: `None` for one said at the top of the task.
pub(super) fn rule_alert_key(field: RuleField) -> Option<String> {
    match field {
        RuleField::Trigger => Some(field_key(RULE, 1)),
        RuleField::Release => Some(field_key(RULE, 2)),
        RuleField::Cut => Some(field_key(RULE, 3)),
        RuleField::Step => Some(field_key(RULE, 4)),
        RuleField::Whole => None,
    }
}

impl SpendingScreen {
    /// The spending rule's part of the hub: its heading and the "Set the spending rule" tile (docs/ui-style-guide.md
    /// §3), whose status says whether a rule is set, or that the last run, `set_aside`, set it aside and why; then
    /// `search_tile`, "Change the sustainable spending search" (#503), as the Spending rule hub will hold them (#509).
    pub(super) fn rule_tile(
        &mut self,
        ui: &mut Ui,
        set_aside: Option<&RuleSetAside>,
        search_tile: TaskTile,
        out: &mut Drawn,
    ) {
        let model = &self.model;
        outline::heading(ui, trf("Spending rule in {scenario}", &[("scenario", &model.scenario_name())]));
        let tile = TaskTile {
            icon: RULE_ICON,
            title: tr("Set the spending rule").to_owned(),
            description: tr("Sets a rule you choose for cutting discretionary spending, or no rule.").to_owned(),
            status: model.rule_tile_status(set_aside),
        };
        opens_tiles(ui, TILES, &[(tile, Opens::Rule), (search_tile, Opens::Search)], out);
        out.first = out.first.or(out.rule_tile);
    }

    /// The "Set the spending rule" task screen (docs/ui-style-guide.md §4): whether there is a rule, then the
    /// guardrail's workings in its fold, then the confirm button, named for what it does, and Cancel.
    pub(super) fn rule_task_page(&mut self, ui: &mut Ui, task: &RuleTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Spending: set the spending rule").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Spending"))]),
            confirm: tr("Save the spending rule").to_owned(),
        };
        let SpendingScreen { model, buffers, frame, .. } = self;
        let model: &SpendingModel = model;
        let mut intents = Vec::new();
        let drawn = frame.show(ui, &words, |ui| {
            if let Some(reading) = model.reading() {
                reading_notices(ui, reading);
            }
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            for (field, why) in &task.problems {
                if *field == RuleField::Whole {
                    Notice::new(Tone::Warn, why.clone()).show(ui);
                }
            }
            if let Some(next) = rule_fields(ui, buffers, model, task) {
                intents.push(SpendingIntent::EditRule(next));
            }
        });
        out.intents.extend(intents);
        out.first = drawn.first;
        out.frame = Some(drawn);
    }

    /// Acts on what the rule task's frame was asked in the pass, and on Escape that no control took: a confirm sets the
    /// rule, a leave closes the task, asking first when something was typed (docs/ui-style-guide.md §4).
    pub(super) fn settle_rule_task(
        &mut self,
        ctx: &Context,
        rtl: bool,
        panel: bool,
        frame_drawn: &FrameDrawn,
        drawn: &mut Drawn,
    ) {
        let Some(task) = self.model.rule_task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            SpendingIntent::EditRule(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| task.changed());
        // A changed trigger or release answers a refusal of either, such as a release on the wrong side of the trigger:
        // what was said beside them no longer stands (#515 review).
        let moved = drawn.intents.iter().any(|intent| {
            matches!(intent, SpendingIntent::EditRule(draft)
                if draft.trigger != task.draft.trigger || draft.release != task.draft.release)
        });
        if moved {
            for field in [RuleField::Trigger, RuleField::Release] {
                if let Some(key) = rule_alert_key(field) {
                    self.buffers.unalert(&key);
                }
            }
        }
        // Escape belongs to the warnings panel while it is open.
        let escaped = !panel && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(SpendingIntent::ConfirmRule),
            Some(TaskEnd::Leave) => drawn.intents.push(SpendingIntent::CloseRuleTask),
            _ => {}
        }
    }
}

/// The rule's fields, as its task holds them: whether there is a rule, then, for a guardrail, what it measures, its
/// trigger, release and cut, and how spending is restored, in "Advanced: the guardrail"; then when it stops applying,
/// shown only, and the end a switch of measure would drop. The new draft when a field committed.
fn rule_fields(ui: &mut Ui, buffers: &mut Buffers, model: &SpendingModel, task: &RuleTask) -> Option<RuleDraft> {
    let draft = &task.draft;
    let heading = trf("Spending rule in {scenario}", &[("scenario", &model.scenario_name())]);
    let next = form(ui, outline::SUBSECTION_LEVEL, &heading, |ui| {
        let mut next = draft.clone();
        let kinds = vec![
            Entry::new(RuleKind::None, tr("No rule: nothing is cut")),
            Entry::new(RuleKind::Guardrail, tr("A guardrail on discretionary spending")),
        ];
        if let (Some(kind), _) = choice_at(ui, tr("Spending rule"), draft.kind, &kinds) {
            next.kind = kind;
        }
        if draft.kind == RuleKind::None {
            return (next != *draft).then_some(next);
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
            let share = |ui: &mut Ui, buffers: &mut Buffers, label: &str, n: u8, now: Option<f64>, max: Option<f64>| {
                let key = field_key(RULE, n);
                let input = NumberInput::new(label, &key, now, Number::Percent).range(Some(0.0), max).required();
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
        questions_fold(ui, &field_key(RULE, 5), tr("Advanced: the guardrail"), questions, buffers);
        (next != *draft).then_some(next)
    });
    Text::new(tr(
        "A rule you set: while the measure is past the trigger, discretionary spending is cut by the share you chose, until the measure passes the release. Essential spending is never cut.",
    ))
    .shade(Shade::Muted)
    .show(ui);
    if draft.kind == RuleKind::Guardrail && draft.measure == MeasureKind::WithdrawalRate {
        let stops = match &draft.until {
            Some(until) => model.boundary_text(until),
            None => tr("never: it applies to the end of the plan").to_owned(),
        };
        Text::new(trf("The rule stops applying: {when}.", &[("when", &stops)])).show(ui);
        Text::new(tr("Changing when the rule stops applying is not built on this screen yet."))
            .shade(Shade::Muted)
            .show(ui);
    }
    if let Some(text) = model.dropped_until_text(draft) {
        Notice::new(Tone::Warn, text).show(ui);
    }
    next
}
