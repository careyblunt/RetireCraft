//! The task screens of the Plans hub (docs/ui-style-guide.md §4, docs/07 §11.2 "Plans", #558), each in the hub's place,
//! inside the shared [`TaskFrame`]: "Copy, rename or delete a plan", "Retirement and life expectancy", "Inflation and
//! returns", "Country rules for this plan", "Moves between regions" and "Try a change". Each draws the fields of its
//! draft and says what changed in it as a [`ScenariosIntent::EditTask`]; the confirm is the frame's. It reads the
//! [`ScenariosModel`] and changes nothing itself.
//!
//! A task keeps only the text that answers it; what explains a figure is in a fold (docs/ui-style-guide.md §5).

use super::assumptions::source_line;
use super::assumptions_view::{Fold, assumptions};
use super::data::{PersonPolicyItem, Source};
use super::event_fields::{Anchors, EditorState, point_field};
use super::fields::{
    Folded, Number, NumberInput, choice, choice_at, field_key, form, merged, month_field, month_field_clearable,
    number_field, pack_form_with, reading_notices, text_field_at,
};
use super::scenarios::{
    ManageDraft, MoveDraft, MovesDraft, PlanAssumption, PlanDraft, PlanTask, PlanTaskKind, RETIRE_FROM, RETIRE_TO,
    RETURN_SHIFT, SPENDING_FROM, SPENDING_TO, ScenariosIntent, ScenariosModel, TryDraft, points_text, share_text,
};
use super::task::{FrameDrawn, TaskFrame, TaskWords, WhichItem, which_item};
use crate::flat;
use crate::format::{money, month_text, percent};
use crate::i18n::{tr, tr_text, trf};
use crate::outline::SUBSECTION_LEVEL;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::form::Field;
use craft::ui::notices::Notice;
use craft::ui::sections::Section;
use craft::ui::value_drag::Slider;
use retirecraft_money::Style;

/// The key prefix of the plans' tasks' fields, before the serial of the opening: no other key of the screen starts
/// with it.
const MARK: &str = "?";

/// The key prefix the open task's fields keep what is typed under: one per opening, so a task opened again never shows
/// what was typed in the one before.
pub(super) fn prefix(task: &PlanTask) -> String {
    format!("{MARK}{}", task.serial())
}

/// What a task screen drew besides what the frame did.
#[derive(Default)]
pub(super) struct TaskDrawn {
    /// What the frame drew and was asked.
    pub frame: Option<FrameDrawn>,
    /// The task's Delete button, for the plan chosen.
    pub delete: Option<Id>,
    /// The first field of the new move, for the focus after one is taken off.
    pub move_field: Option<Id>,
}

/// What one run of a task's fields drew.
#[derive(Default)]
struct Fields {
    /// The draft with what was typed, when it changed.
    next: Option<PlanDraft>,
    /// The plan Delete was pressed for.
    ask_delete: Option<String>,
    delete: Option<Id>,
    move_field: Option<Id>,
}

/// The words of a task screen's frame.
fn words(kind: PlanTaskKind, draft: &PlanDraft) -> TaskWords {
    let heading = match kind {
        PlanTaskKind::Manage => tr("Your plans: copy, rename or delete a plan"),
        PlanTaskKind::Dates => tr("Your plans: retirement and life expectancy"),
        PlanTaskKind::Figures => tr("Your plans: inflation and returns"),
        PlanTaskKind::Rules => tr("Your plans: country rules for this plan"),
        PlanTaskKind::Moves => tr("Your plans: moves between regions"),
        PlanTaskKind::Try => tr("Your plans: try a change"),
    };
    let confirm = match (kind, draft) {
        (PlanTaskKind::Manage, PlanDraft::Manage(manage)) if manage.copy => tr("Make the copy"),
        (PlanTaskKind::Manage, _) => tr("Rename the plan"),
        (PlanTaskKind::Try, _) => tr("Try these changes"),
        (PlanTaskKind::Moves, PlanDraft::Moves(moves)) if moves.new != MoveDraft::default() => tr("Add the move"),
        _ => tr("Save the changes"),
    };
    TaskWords {
        heading: heading.to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Your plans"))]),
        confirm: confirm.to_owned(),
    }
}

/// The task screen, in the hub's place: what it asks goes into `intents`.
pub(super) fn page(
    ui: &mut Ui,
    model: &ScenariosModel,
    state: &mut EditorState,
    frame: &mut TaskFrame,
    task: &PlanTask,
    intents: &mut Vec<ScenariosIntent>,
) -> TaskDrawn {
    let mut out = TaskDrawn::default();
    let words = words(task.kind(), &task.draft);
    let mut fields = Fields::default();
    let drawn = frame.show(ui, &words, |ui| {
        if let Some(reading) = model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let prefix = prefix(task);
        fields = match &task.draft {
            PlanDraft::Manage(draft) => manage(ui, model, state, &prefix, draft),
            PlanDraft::Dates(draft) => dates(ui, model, state, &prefix, draft),
            PlanDraft::Figures(draft) => figures(ui, model, state, &prefix, draft),
            PlanDraft::Rules(draft) => rules(ui, model, state, &prefix, draft),
            PlanDraft::Moves(draft) => moves(ui, model, state, &prefix, draft),
            PlanDraft::Try(draft) => try_a_change(ui, model, state, &prefix, draft),
        };
    });
    out.frame = Some(drawn);
    out.delete = fields.delete;
    out.move_field = fields.move_field;
    if let Some(next) = fields.next {
        intents.push(ScenariosIntent::EditTask(next));
    }
    if let Some(id) = fields.ask_delete {
        intents.push(ScenariosIntent::AskDelete(id));
    }
    out
}

/// Who published a cited source, short: its title up to the first comma ("DWP" for "DWP, Households Below Average
/// Income: …"), the way the packs' titles start; the whole title when it has no comma.
fn publisher(title: &str) -> &str {
    title.split_once(", ").map_or(title, |(head, _)| head).trim()
}

/// Where a plan assumption's value came from: the short line shown under its field, and the full reference, given in
/// the field's accessible description so the keyboard and a screen reader reach it.
fn source_lines(item: &PlanAssumption) -> (String, String) {
    let published = item.default.as_ref().map(|c| {
        let short = trf(
            "Figure from {publisher}: {value}",
            &[("value", &share_text(c.value)), ("publisher", &tr_text(publisher(&c.source.title)))],
        );
        let full = trf(
            "The figure is {value}, from {source}.",
            &[
                ("value", &share_text(c.value)),
                ("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year)),
            ],
        );
        (short, full)
    });
    match (&item.source, published) {
        (Source::Cited { .. }, Some((short, full))) => (short, full),
        // A cited source the pack no longer offers as its default.
        (Source::Cited { source, figures_year, .. }, None) => {
            let full = trf(
                "Published figure, from source {source}, figures for {year}.",
                &[("source", source), ("year", &figures_year.to_string())],
            );
            (tr("Published figure").to_owned(), full)
        }
        (Source::Entered, Some((short, full))) => (
            trf("Your own figure. {published}", &[("published", &short)]),
            trf("Your own figure. {published} Type it to use it.", &[("published", &full)]),
        ),
        (Source::Entered, None) => (
            tr("Your own figure.").to_owned(),
            tr("Your own figure. This country has no published figure for it.").to_owned(),
        ),
        (Source::NotEntered, Some((short, full))) => (
            trf("Not entered: the plan can't be projected. {published}", &[("published", &short)]),
            trf(
                "Not entered: the plan can't be projected until it is. {published} Type it to use it.",
                &[("published", &full)],
            ),
        ),
        (Source::NotEntered, None) => (
            tr("Not entered: the plan can't be projected.").to_owned(),
            tr("Not entered: the plan can't be projected until it is. This country has no published figure for it, so type the share you expect.").to_owned(),
        ),
    }
}

/// The key the Manage task's name field keeps its text under.
pub(super) fn name_key(task: &PlanTask) -> String {
    field_key(&prefix(task), 1)
}

/// "Copy, rename or delete a plan": which plan, whether it is renamed or copied, and the name; and Delete for the plan.
fn manage(ui: &mut Ui, model: &ScenariosModel, state: &mut EditorState, prefix: &str, draft: &ManageDraft) -> Fields {
    let buffers = &mut state.buffers;
    form(ui, SUBSECTION_LEVEL, tr("The plan"), |ui| {
        let mut out = Fields::default();
        let mut next = draft.clone();
        let key = field_key(prefix, 1);
        if let Some(limits) = model.what_if_limits() {
            Notice::new(Tone::Info, limits).show(ui);
        }
        let current = model.scenario().map(str::to_owned);
        let items: Vec<WhichItem<String>> = model
            .scenarios()
            .iter()
            .map(|s| WhichItem {
                key: s.id.clone(),
                name: s.name.clone(),
                detail: if current.as_deref() == Some(s.id.as_str()) {
                    tr("the current plan").to_owned()
                } else {
                    String::new()
                },
            })
            .collect();
        let asked = Some(draft.plan.clone());
        if let Some(Some(id)) = which_item(ui, tr("Which plan"), &items, false, &asked, false, None) {
            next = ManageDraft::of(&id, &model.name_of(&id), draft.copy);
            // The plan's own name: a name typed for another plan is not carried over (the question about it asks first).
            buffers.refill(&key);
        }
        let doing =
            [Entry::new(false, tr("Rename it").to_owned()), Entry::new(true, tr("Make a copy of it").to_owned())];
        if let Some(copy) = choice(ui, tr("What to do with it"), draft.copy, &doing) {
            let kept = next.name.clone();
            let was_typed = next.typed();
            next = ManageDraft::of(&next.plan, &model.name_of(&next.plan), copy);
            if was_typed {
                next.name = kept;
            } else {
                buffers.refill(&key);
            }
        }
        let label = if next.copy { tr("Name of the copy") } else { tr("New name") };
        if let (Some(name), _) = text_field_at(ui, label, buffers, &key, &next.name) {
            next.name = name;
        }
        let plan = model.name_of(&next.plan);
        let delete = flat::icon_button(trf("Delete {plan}…", &[("plan", &plan)]), flat::REMOVE)
            .description(tr("Shows what deleting it would change, and asks before anything is deleted."))
            .enabled(model.can_delete())
            .show(ui);
        out.delete = Some(delete.response.id);
        if delete.clicks > 0 {
            out.ask_delete = Some(next.plan.clone());
        }
        if next != *draft || next.name != draft.name {
            out.next = Some(PlanDraft::Manage(next));
        }
        out
    })
}

/// "Retirement and life expectancy": each person's retirement month and life expectancy in the plan, and, for a couple,
/// the spending that continues after the first death.
fn dates(
    ui: &mut Ui,
    model: &ScenariosModel,
    state: &mut EditorState,
    prefix: &str,
    draft: &super::scenarios::DatesDraft,
) -> Fields {
    let buffers = &mut state.buffers;
    let plan = model.current().map(|p| p.name.clone()).unwrap_or_default();
    form(ui, SUBSECTION_LEVEL, tr("Dates in this plan"), |ui| {
        let mut out = Fields::default();
        let mut next = draft.clone();
        for (at, person) in draft.people.iter().enumerate() {
            let name = [("person", person.name.as_str())];
            let Some(dates) = person.dates else {
                Text::new(trf(
                    "No retirement month or life expectancy is set for {person} in {plan}.",
                    &[("person", &person.name), ("plan", &plan)],
                ))
                .show(ui);
                continue;
            };
            let keys = format!("{prefix}/p{}", person.person);
            let mut item: PersonPolicyItem = dates;
            let label = trf("Retirement month: {person}", &name);
            if let Some(month) = month_field(ui, &label, buffers, &field_key(&keys, 1), Some(dates.retirement)) {
                item.retirement = month;
            }
            let label = trf("Life expectancy: {person}", &name);
            let age = Some(f64::from(dates.life_expectancy_age));
            let key = field_key(&keys, 2);
            let input = NumberInput::new(&label, &key, age, Number::Whole(Some(tr("years"))))
                .range(Some(1.0), Some(120.0))
                .help(tr("The age the plan assumes they live to."))
                .required();
            if let Some(Some(age)) = number_field(ui, buffers, input) {
                item.life_expectancy_age = age.round().clamp(1.0, 120.0) as u8;
            }
            if item != dates
                && let Some(slot) = next.people.get_mut(at)
            {
                slot.dates = Some(item);
            }
        }
        if let (Some(share), Some(item)) = (draft.survivor, model.plan_assumptions().first())
            && let Some(committed) = survivor_share(ui, model, buffers, &field_key(prefix, 90), share, item)
        {
            next.survivor = Some(committed);
        }
        if next != *draft {
            out.next = Some(PlanDraft::Dates(next));
        }
        out
    })
}

/// The survivor share's field, with a short line under it saying where its value came from (the full reference in the
/// field's accessible description), then a fold with what the share is and an example worked on the plan's own
/// spending. What was committed, if anything.
fn survivor_share(
    ui: &mut Ui,
    model: &ScenariosModel,
    buffers: &mut super::fields::Buffers,
    key: &str,
    share: Option<f64>,
    item: &PlanAssumption,
) -> Option<Option<f64>> {
    let (short, full) = source_lines(item);
    let input = NumberInput::new(tr("Spending that continues after the first death"), key, share, Number::Percent)
        .range(Some(0.0), Some(1.0))
        .help(&short)
        .description(&full);
    let committed = number_field(ui, buffers, input);
    Section::new(tr("About spending after a death")).id_salt("plan_survivor_about").initially_open(false).show(
        ui,
        |ui, _| {
            Text::new(tr(
                "When one of you dies, the household usually spends less, but not half as much: the home, heating and many bills cost about the same for one person. This share is how much of your household's spending the plan keeps paying for after the first death.",
            ))
            .show(ui);
            let spending = model.spending();
            if let Some(share) = share
                && spending > 0.0
            {
                let currency = model.currency().to_owned();
                Text::new(trf(
                    "At {share}, this plan's spending of {before} a year becomes {after} a year after the first death, in plan-start money.",
                    &[
                        ("share", &share_text(share)),
                        ("before", &money(&currency, spending, Style::NoMinor)),
                        ("after", &money(&currency, spending * share, Style::NoMinor)),
                    ],
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
        },
    );
    committed
}

/// "Inflation and returns": inflation and the moderate return, then the other figures under "Advanced: assumptions".
fn figures(
    ui: &mut Ui,
    model: &ScenariosModel,
    state: &mut EditorState,
    prefix: &str,
    draft: &super::data::Assumptions,
) -> Fields {
    let buffers = &mut state.buffers;
    form(ui, SUBSECTION_LEVEL, tr("Inflation and returns"), |ui| {
        let mut out = Fields::default();
        if let Some(why) = model.defaults_error() {
            Notice::new(Tone::Warn, trf("The country's published figures could not be read: {why}", &[("why", why)]))
                .show(ui);
        }
        let figures = model.figures_of(draft);
        let field = |a: retirecraft_ops::Assumption| format!("{prefix}/{}", a.path());
        let key = format!("{prefix}/#");
        let fold = Fold {
            key: &key,
            field: &field,
            arithmetic: figures.arithmetic(),
            valued: figures.valued_inside(),
            title: tr("Advanced: assumptions"),
            lead: None,
            basic: true,
        };
        let mut next = draft.clone();
        for (assumption, value) in assumptions(ui, &figures, &fold, buffers) {
            if let Some(changed) = model.with_figure(&next, assumption, value) {
                next = changed;
            }
        }
        if next != *draft {
            out.next = Some(PlanDraft::Figures(Box::new(next)));
        }
        out
    })
}

/// "Country rules for this plan": the pack's decisions for the plan, the advanced ones in their fold.
fn rules(
    ui: &mut Ui,
    model: &ScenariosModel,
    state: &mut EditorState,
    prefix: &str,
    draft: &serde_json::Value,
) -> Fields {
    let buffers = &mut state.buffers;
    let id = model.scenario().unwrap_or_default().to_owned();
    form(ui, SUBSECTION_LEVEL, tr("The country's rules for this plan"), |ui| {
        let mut out = Fields::default();
        let Some((fields, _)) = model.decisions() else { return out };
        let folded = Folded::plain(tr("Advanced: the country's rules for this plan")).in_scope(&id);
        // A decision that names a person, such as Marriage Allowance, offers the household's people (#434).
        buffers.offer_people(model.people());
        let edits = pack_form_with(ui, &format!("{prefix}/r"), &fields, draft, buffers, model.currency(), folded);
        if !edits.is_empty() {
            let next = merged(draft, edits);
            if next != *draft {
                out.next = Some(PlanDraft::Rules(next));
            }
        }
        out
    })
}

/// "Moves between regions": the plan's moves as a dated list, each with its Remove, and the fields of a new one.
fn moves(ui: &mut Ui, model: &ScenariosModel, state: &mut EditorState, prefix: &str, draft: &MovesDraft) -> Fields {
    let regions = model.regions();
    let anchors = model.reading().map(|r| Anchors::of_household(&r.household, model.milestones())).unwrap_or_default();
    let region_help = model
        .region()
        .map(|code| trf("This household's own region is {region}.", &[("region", &model.region_name(code))]));
    // The regions by name, each standing for the pack's code it is stored as (#434); until one is chosen, a line that
    // asks for one.
    let mut entries: Vec<Entry<String>> = Vec::new();
    if !regions.iter().any(|(code, _)| *code == draft.new.region) {
        entries.push(Entry::new(draft.new.region.clone(), tr("Choose a region").to_owned()));
    }
    entries.extend(regions.into_iter().map(|(code, name)| Entry::new(code, name)));
    state.clear_waiting();
    form(ui, SUBSECTION_LEVEL, tr("Moves"), |ui| {
        let mut out = Fields::default();
        let mut next = draft.clone();
        if draft.moves.is_empty() {
            Text::new(tr("No moves: the household stays in its region.")).show(ui);
        }
        let mut removed = None;
        for (index, mv) in draft.moves.iter().enumerate() {
            let when = model
                .move_month(mv)
                .map_or_else(|| tr("a month the timeline could not work out").to_owned(), month_text);
            let region = model.region_name(&mv.region);
            let text = trf(
                "{when}: moves to the region {region}, at {point}",
                &[("when", &when), ("region", &region), ("point", &model.move_point(mv))],
            );
            ui.push_id((2u8, index), |ui| {
                Text::new(text.clone()).show(ui);
                let remove = flat::icon_button(
                    trf("Remove the move to {region} ({when})", &[("region", &region), ("when", &when)]),
                    flat::REMOVE,
                )
                .description(tr("Takes the move off the list. It is removed from the plan when the changes are saved."))
                .show(ui);
                if remove.clicks > 0 {
                    removed = Some(index);
                }
            });
        }
        if let Some(index) = removed {
            next.moves.remove(index);
        }
        for warning in model.moves_warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        if entries.len() <= 1 && model.regions().is_empty() {
            Text::new(tr("This country's rules have no regions to move between.")).shade(Shade::Muted).show(ui);
            if next != *draft {
                out.next = Some(PlanDraft::Moves(next));
            }
            return out;
        }
        let (region, first) = ui
            .push_id(field_key(prefix, 1), |ui| {
                choice_at(ui, tr("Region moved to"), draft.new.region.clone(), &entries)
            })
            .inner;
        out.move_field = first;
        if let Some(region) = region {
            next.new.region = region;
        }
        if let Some(help) = &region_help {
            Text::new(help.clone()).shade(Shade::Muted).show(ui);
        }
        if let Some(point) =
            point_field(ui, tr("Moves at"), &field_key(prefix, 2), draft.new.from.as_ref(), &anchors, state)
        {
            next.new.from = Some(point);
        }
        if next != *draft {
            out.next = Some(PlanDraft::Moves(next));
        }
        out
    })
}

/// "Try a change": each person's retirement age, the spending and the return, as the what-if sliders. Another change
/// to try is another control here, a field of [`TryDraft`] and a step of its confirm (`ScenariosModel::confirm_try`).
fn try_a_change(
    ui: &mut Ui,
    model: &ScenariosModel,
    state: &mut EditorState,
    prefix: &str,
    draft: &TryDraft,
) -> Fields {
    let Some(sliders) = model.sliders() else { return Fields::default() };
    let buffers = &mut state.buffers;
    form(ui, SUBSECTION_LEVEL, tr("What to try"), |ui| {
        let mut out = Fields::default();
        let mut next = draft.clone();
        Text::new(tr(
            "Trying a change turns What-if on. The change is held on a copy, shown on every results screen, and saved only if it is kept as a new plan.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        for (at, (person, age)) in draft.ages.iter().enumerate() {
            let name = sliders.ages.iter().find(|a| a.person == *person).map(|a| a.name.clone()).unwrap_or_default();
            let label = trf("Retirement age: {person}", &[("person", &name)]);
            let mut shown = f64::from((*age).clamp(RETIRE_FROM, RETIRE_TO));
            let text = trf("{age} years", &[("age", &age.to_string())]);
            let slider = Field::new(label).show(ui, |ui, _| {
                Slider::new(Bind::bound(&mut shown), f64::from(RETIRE_FROM)..=f64::from(RETIRE_TO))
                    .step(1.0)
                    .value_text(text.clone())
                    .show(ui)
            });
            Text::new(text).show(ui);
            if let Some(picked) = slider.inner.and_then(|s| s.events.committed().copied()) {
                let picked = u8::try_from(picked.round().clamp(0.0, 120.0) as i64).unwrap_or(RETIRE_FROM);
                if let Some(slot) = next.ages.get_mut(at) {
                    slot.1 = picked;
                }
            }
        }
        let currency = model.currency().to_owned();
        let mut share = draft.spending.clamp(SPENDING_FROM, SPENDING_TO);
        // A plan with no expenses yet has no amount to scale: £0 a year would read as a level it was set to (#392).
        let spending_text = if sliders.saved_spending > 0.0 {
            trf(
                "{share} of the saved spending: {amount} a year in plan-start money",
                &[
                    ("share", &percent(draft.spending)),
                    ("amount", &money(&currency, sliders.saved_spending * draft.spending, Style::NoMinor)),
                ],
            )
        } else {
            trf("{share} of the saved spending: the plan has no expenses yet", &[("share", &percent(draft.spending))])
        };
        let slider = Field::new(tr("Spending level")).show(ui, |ui, _| {
            Slider::new(Bind::bound(&mut share), SPENDING_FROM..=SPENDING_TO)
                .step(0.05)
                .value_text(spending_text.clone())
                .show(ui)
        });
        Text::new(spending_text).show(ui);
        if let Some(picked) = slider.inner.and_then(|s| s.events.committed().copied()) {
            next.spending = picked;
        }
        let mut shift = draft.shift.clamp(-RETURN_SHIFT, RETURN_SHIFT);
        let return_text = if draft.shift == 0.0 {
            tr("Mean returns as saved").to_owned()
        } else {
            trf("Mean returns {shift} than saved", &[("shift", &points_text(draft.shift))])
        };
        let slider = Field::new(tr("Return")).show(ui, |ui, _| {
            Slider::new(Bind::bound(&mut shift), -RETURN_SHIFT..=RETURN_SHIFT)
                .step(0.005)
                .value_text(return_text.clone())
                .show(ui)
        });
        Text::new(return_text).show(ui);
        if let Some(picked) = slider.inner.and_then(|s| s.events.committed().copied()) {
            next.shift = picked;
        }
        match model.stop_facts() {
            Some(facts) if facts.offered() => {
                let key = field_key(prefix, 1);
                let lines = facts.lines();
                let shown =
                    month_field_clearable(ui, tr("Stop saving from"), buffers, &key, draft.stop, &lines.join(" "));
                match shown.committed {
                    Some(Some(month)) => next.stop = Some(month),
                    // Emptied by keyboard: the same as "Don't stop saving".
                    Some(None) => next.stop = None,
                    None => {}
                }
                if let Some(problem) = model.stop_problem() {
                    Notice::new(Tone::Warn, problem.to_owned()).show(ui);
                }
                for line in &lines {
                    Text::new(line.clone()).shade(Shade::Muted).show(ui);
                }
                if model.stop_stale() {
                    Text::new(tr(
                        "The change held leaves out an account that has a contribution now, so it does not stop every contribution.",
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                    if !draft.refresh_stop
                        && flat::button(tr("Bring the change up to date"))
                            .description(tr(
                                "Stops the contributions to every account that has one, from the month held.",
                            ))
                            .show(ui)
                            .clicks
                            > 0
                    {
                        next.refresh_stop = true;
                    }
                }
                if draft.stop.is_some()
                    && flat::button(tr("Don't stop saving"))
                        .description(tr("Takes the month out of this change, so contributions are not stopped."))
                        .show(ui)
                        .clicks
                        > 0
                {
                    buffers.forget_date(&key);
                    // The button is gone once the month is, so the focus goes to the field it belonged to.
                    buffers.focus_on(&key);
                    next.stop = None;
                }
            }
            Some(facts) => {
                Text::new(facts.none_line()).shade(Shade::Muted).show(ui);
            }
            None => {}
        }
        if next != *draft {
            out.next = Some(PlanDraft::Try(next));
        }
        out
    })
}
