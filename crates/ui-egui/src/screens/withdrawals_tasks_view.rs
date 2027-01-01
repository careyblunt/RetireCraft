//! The task screens of the Withdrawals hub (docs/ui-style-guide.md §4, docs/07 §11.2 "Withdrawals", #559), each in the
//! hub's place, inside the shared [`TaskFrame`]: "Choose how accounts are drawn", "Phases and the order of accounts" and
//! "Conversions". Each draws the fields of its draft and says what changed in it as a [`WithdrawalsIntent::EditTask`];
//! the confirm is the frame's. It reads the [`WithdrawalsModel`] and changes nothing itself.
//!
//! A task keeps only the text that answers it; what explains a figure is in a fold (docs/ui-style-guide.md §5).

use super::common::{Names, boundary_words};
use super::data::{
    Boundary, ConversionData, ConversionRuleData, DrawdownData, PhaseData, PhaseRuleData, PhaseStartData,
    StackEntryData, StackSourceData, TargetScopeData,
};
use super::event_fields::{Anchors, EditorState, point_field};
use super::fields::{
    Number, NumberInput, choice, choice_at, field_key, form, number_field, reading_notices, text_field_at,
};
use super::task::{FrameDrawn, TaskFrame, TaskWords, WhichItem, which_item};
use super::withdrawals::WithdrawalsTaskKind;
use super::withdrawals::{ConversionDraft, TaskDraft, WithdrawalsIntent, WithdrawalsModel, WithdrawalsTask};
use crate::flat;
use crate::format::money;
use crate::i18n::{tr, trf};
use crate::outline::SUBSECTION_LEVEL;
use crate::pass;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::notices::Notice;
use craft::ui::sections::Section;
use retirecraft_money::Style;
use std::collections::BTreeSet;

/// The key prefix of the tasks' fields, before the serial of the opening: no other key of the screen starts with it.
const MARK: &str = "?";

/// The key prefix the open task's fields keep what is typed under: one per opening, so a task opened again never shows
/// what was typed in the one before.
pub(super) fn prefix(task: &WithdrawalsTask) -> String {
    format!("{MARK}{}", task.serial())
}

/// What was taken out of a task's draft in a pass, for the focus to go somewhere sensible once it is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Removed {
    /// An entry of the order of the phase with this id.
    Stack(String),
    /// A phase.
    Phase,
    /// A conversion.
    Conversion,
}

/// What a task screen drew besides what the frame did.
#[derive(Default)]
pub(super) struct TaskDrawn {
    /// What the frame drew and was asked.
    pub frame: Option<FrameDrawn>,
    /// The name of the phase chosen, for the focus after a phase is gone or the phase is chosen.
    pub phase_name: Option<Id>,
    /// Each phase's choice that adds to its order, by the phase's id.
    pub stack_adds: Vec<(String, Id)>,
    /// Each conversion's remove button, in order.
    pub conversion_removes: Vec<Id>,
    /// The first field of the form for another conversion.
    pub conversion_field: Option<Id>,
    /// What a removal button took out of the draft.
    pub removed: Option<Removed>,
    /// "Add this conversion" was pressed.
    add_conversion: bool,
    /// The task to go to from this one, which the screen opens in its place.
    go_to: Option<WithdrawalsTaskKind>,
}

/// The words of a task screen's frame.
fn words(task: &WithdrawalsTask) -> TaskWords {
    let (heading, confirm) = match task.kind {
        WithdrawalsTaskKind::Policy => {
            (tr("Withdrawals: choose how accounts are drawn"), tr("Save how accounts are drawn"))
        }
        WithdrawalsTaskKind::Phases => (tr("Withdrawals: phases and the order of accounts"), tr("Save the phases")),
        WithdrawalsTaskKind::Conversions => (tr("Withdrawals: conversions"), tr("Save the conversions")),
    };
    TaskWords {
        heading: heading.to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Withdrawals"))]),
        confirm: confirm.to_owned(),
    }
}

/// The task screen, in the hub's place: what it asks goes into `intents`. `set_aside`: the conversions the run set
/// aside, when it is of the household as it is now.
pub(super) fn page(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    frame: &mut TaskFrame,
    task: &WithdrawalsTask,
    set_aside: Option<&BTreeSet<usize>>,
    intents: &mut Vec<WithdrawalsIntent>,
) -> TaskDrawn {
    let mut out = TaskDrawn::default();
    let mut next = task.draft.clone();
    let words = words(task);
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
        state.clear_waiting();
        let prefix = prefix(task);
        match task.kind {
            WithdrawalsTaskKind::Policy => policy(ui, model, &mut next),
            WithdrawalsTaskKind::Phases => phases(ui, model, state, &prefix, &mut next, &mut out),
            WithdrawalsTaskKind::Conversions => {
                // The run numbers a conversion by its place in the list it read: its notes are of that list as it is.
                let numbered = set_aside.filter(|_| task.draft.conversions == task.start().conversions);
                conversions(ui, model, state, &prefix, &mut next, numbered, &mut out);
            }
        }
    });
    out.frame = Some(drawn);
    if next != task.draft {
        intents.push(WithdrawalsIntent::EditTask(next));
    }
    if out.add_conversion {
        intents.push(WithdrawalsIntent::AddTaskConversion);
    }
    if let Some(kind) = out.go_to {
        intents.push(WithdrawalsIntent::GoToTask(kind));
    }
    out
}

/// "Choose how accounts are drawn": in proportion, or in phases.
fn policy(ui: &mut Ui, model: &WithdrawalsModel, next: &mut TaskDraft) {
    let scenario = model.current().map(|s| s.name.clone()).unwrap_or_default();
    let heading = trf("How accounts are drawn in {scenario}", &[("scenario", &scenario)]);
    let phased = matches!(next.policy, DrawdownData::Phased(_));
    form(ui, SUBSECTION_LEVEL, &heading, |ui| {
        let entries = vec![
            Entry::new(false, tr("In proportion to each account's balance")),
            Entry::new(true, tr("In phases, each with its own order of accounts")),
        ];
        if let (Some(picked), _) = choice_at(ui, tr("Drawdown policy"), phased, &entries)
            && picked != phased
            && let Some(chosen) = model.with_policy(picked)
        {
            next.policy = chosen.policy;
            next.which = chosen.which;
        }
        let said = if phased {
            tr("Phases and the order of accounts sets each phase's start and the accounts it draws from.")
        } else {
            tr(
                "Each year's withdrawals are taken from every account the household can draw, in proportion to its balance.",
            )
        };
        Text::new(said).shade(Shade::Muted).show(ui);
    });
}

/// `update`s phase `i` of the draft's policy.
fn update(next: &mut TaskDraft, i: usize, edit: impl FnOnce(&mut PhaseData)) {
    if let DrawdownData::Phased(list) = &mut next.policy
        && let Some(phase) = list.get_mut(i)
    {
        edit(phase);
    }
}

/// When a phase starts, in a few words.
fn start_words(model: &WithdrawalsModel, names: &Names, start: &PhaseStartData) -> String {
    match start {
        PhaseStartData::Boundary(point) => boundary_words(point, names),
        PhaseStartData::AccessOpens(kind) => trf("when {kind} opens", &[("kind", &model.kind_name(kind))]),
    }
}

/// The points a phase may start at.
fn anchors(model: &WithdrawalsModel) -> Anchors {
    model.reading().map(|r| Anchors::of_household(&r.household, model.milestones())).unwrap_or_default()
}

/// "Phases and the order of accounts": which phase, then its fields, one phase at a time.
fn phases(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    prefix: &str,
    next: &mut TaskDraft,
    out: &mut TaskDrawn,
) {
    let DrawdownData::Phased(list) = next.policy.clone() else {
        Text::new(tr(
            "Accounts are drawn in proportion to their balances, so there are no phases. Choose In phases in Choose how accounts are drawn to set some.",
        ))
        .show(ui);
        let go = flat::icon_button(tr("Choose how accounts are drawn"), flat::ROW_CLOSED)
            .description(tr("Leaves this task for the one that chooses drawing in phases."))
            .show(ui);
        if go.clicks > 0 {
            out.go_to = Some(WithdrawalsTaskKind::Policy);
        }
        return;
    };
    let names = model.names();
    let items: Vec<WhichItem<usize>> = list
        .iter()
        .enumerate()
        .map(|(i, phase)| WhichItem {
            key: i,
            name: trf("Phase {n}: {name}", &[("n", &(i + 1).to_string()), ("name", &phase.name)]),
            detail: start_words(model, &names, &phase.start),
        })
        .collect();
    if let Some(picked) = which_item(ui, tr("Which phase"), &items, true, &next.which, false, None) {
        next.which = picked;
    }
    match next.which.and_then(|i| list.get(i).map(|phase| (i, phase))) {
        Some((i, phase)) => {
            // The new phase's fields start empty whenever it is chosen again: nothing typed in it is kept under the
            // phase shown, or put back when "A new one" is chosen.
            state.forget(&format!("{prefix}/new"));
            phase_fields(ui, model, state, (prefix, &names), next, (i, phase), out);
        }
        None => new_phase(ui, model, state, prefix, list.is_empty(), next, out),
    }
    Section::new(tr("About phases")).id_salt("withdrawals_about_phases").initially_open(false).show(ui, |ui, _| {
        Text::new(tr(
            "Each phase runs from its start until the next phase starts. Within a phase, accounts are drawn in the order listed, each down to its floor, before the next.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    });
}

/// The form for a new phase: its name, and where it starts, which the first phase of a plan needs not ask.
fn new_phase(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    prefix: &str,
    first: bool,
    next: &mut TaskDraft,
    out: &mut TaskDrawn,
) {
    let anchors = anchors(model);
    let draft = next.fresh.clone();
    let base = format!("{prefix}/new");
    form(ui, SUBSECTION_LEVEL, tr("New phase"), |ui| {
        let (name, id) = text_field_at(ui, tr("Phase name"), &mut state.buffers, &field_key(&base, 1), &draft.name);
        out.phase_name = id;
        if let Some(name) = name {
            next.fresh.name = name;
        }
        if first {
            Text::new(tr("Starts at the start of the plan, as the first phase must.")).show(ui);
        } else {
            let current = match &draft.start {
                Some(PhaseStartData::Boundary(b)) => Some(b),
                _ => None,
            };
            if let Some(point) = point_field(ui, tr("Phase starts at"), &field_key(&base, 2), current, &anchors, state)
            {
                next.fresh.start = Some(PhaseStartData::Boundary(point));
            }
        }
    });
}

/// One phase: its name, its start, its rule and its order of accounts, with the controls that change them.
fn phase_fields(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    (prefix, names): (&str, &Names),
    next: &mut TaskDraft,
    (i, phase): (usize, &PhaseData),
    out: &mut TaskDrawn,
) {
    let n = (i + 1).to_string();
    let base = format!("{prefix}/{}", phase.id);
    let title = trf("Phase {n}: {name}", &[("n", &n), ("name", &phase.name)]);
    form(ui, SUBSECTION_LEVEL, &title, |ui| {
        let key = field_key(&base, 1);
        let label = trf("Name of phase {n}", &[("n", &n)]);
        let (name, id) = text_field_at(ui, &label, &mut state.buffers, &key, &phase.name);
        out.phase_name = id;
        if let Some(name) = name {
            let trimmed = name.trim().to_owned();
            if trimmed.is_empty() {
                // As a required field refuses: beside the field, and said once, politely.
                let why = trf("{field} needs a value. Nothing was changed.", &[("field", &label)]);
                pass::announce(ui.ctx(), || [why.as_str()]);
                state.buffers.alert(&key, why);
            } else {
                update(next, i, |p| p.name = trimmed);
            }
        }
        match &phase.start {
            PhaseStartData::Boundary(Boundary::PlanStart) if i == 0 => {
                Text::new(tr("Starts at the start of the plan, as the first phase must.")).show(ui);
            }
            PhaseStartData::Boundary(start) => {
                let anchors = anchors(model);
                let label = trf("Phase {n} starts at", &[("n", &n)]);
                if let Some(point) = point_field(ui, &label, &field_key(&base, 2), Some(start), &anchors, state) {
                    update(next, i, |p| p.start = PhaseStartData::Boundary(point));
                }
                Text::new(trf("Starts at {point}.", &[("point", &boundary_words(start, names))])).show(ui);
            }
            PhaseStartData::AccessOpens(kind) => {
                Text::new(trf(
                    "Starts when money in {kind} can first be taken out without a penalty.",
                    &[("kind", &model.kind_name(kind))],
                ))
                .show(ui);
            }
        }
        rule(ui, model, phase, (&n, i), next);
        stack(ui, (model, state), (&base, phase), (&n, i), next, out);
        if i > 0 {
            let remove =
                flat::icon_button(trf("Remove phase {n} ({name})", &[("n", &n), ("name", &phase.name)]), flat::REMOVE)
                    .description(tr(
                        "Takes the phase out of the draft. It is removed from the plan when you save the phases.",
                    ))
                    .show(ui);
            if remove.clicks > 0
                && let DrawdownData::Phased(list) = &mut next.policy
                && i < list.len()
            {
                list.remove(i);
                // The phase before it runs on in its place, and is the one shown.
                next.which = Some(i - 1);
                out.removed = Some(Removed::Phase);
            }
        }
    });
}

/// What a phase draws for: the order alone, or up to one of the plan's targets.
fn rule(ui: &mut Ui, model: &WithdrawalsModel, phase: &PhaseData, (n, i): (&str, usize), next: &mut TaskDraft) {
    let current = match &phase.rule {
        PhaseRuleData::Stack => None,
        PhaseRuleData::FillTarget { target, .. } => Some(target.clone()),
    };
    let mut entries = vec![Entry::new(None, tr("What spending needs, in the order below").to_owned())];
    entries.extend(
        model
            .targets()
            .iter()
            .map(|t| Entry::new(Some(t.id.clone()), trf("Up to {target}", &[("target", &model.target_name(&t.id))]))),
    );
    if let Some(target) = &current
        && !model.targets().iter().any(|t| t.id == *target)
    {
        entries.push(Entry::new(Some(target.clone()), model.target_name(target)));
    }
    let label = trf("Phase {n} draws", &[("n", n)]);
    if let Some(picked) = choice(ui, &label, current.clone(), &entries)
        && picked != current
    {
        let rule = match picked {
            None => PhaseRuleData::Stack,
            Some(target) => {
                let scoped = model.targets().iter().any(|t| t.id == target && t.scope == TargetScopeData::Person);
                let person = scoped
                    .then(|| model.reading().and_then(|r| r.household.people.first()).map(|p| p.id.clone()))
                    .flatten();
                PhaseRuleData::FillTarget { target, person }
            }
        };
        update(next, i, |p| p.rule = rule);
    }
    if let PhaseRuleData::FillTarget { target, person } = &phase.rule
        && model.targets().iter().any(|t| t.id == *target && t.scope == TargetScopeData::Person)
    {
        let people: Vec<Entry<Option<String>>> = model
            .reading()
            .map(|r| r.household.people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect())
            .unwrap_or_default();
        let label = trf("Phase {n}: whose target", &[("n", n)]);
        if let Some(picked) = choice(ui, &label, person.clone(), &people)
            && picked != *person
        {
            let (target, picked) = (target.clone(), picked);
            update(next, i, |p| p.rule = PhaseRuleData::FillTarget { target, person: picked });
        }
    }
}

/// What a stack entry's fields are kept under: its source, not its place, so a field follows the entry when another is
/// taken out or moved.
fn source_key(source: &StackSourceData) -> String {
    match source {
        StackSourceData::Account(id) => format!("a:{id}"),
        StackSourceData::Kind(kind) => format!("k:{kind}"),
    }
}

/// A phase's order of accounts: each entry with its floor, and the controls to move it up, take it out, and add one.
fn stack(
    ui: &mut Ui,
    (model, state): (&WithdrawalsModel, &mut EditorState),
    (base, phase): (&str, &PhaseData),
    (n, i): (&str, usize),
    next: &mut TaskDraft,
    out: &mut TaskDrawn,
) {
    let currency = model.currency().to_owned();
    if phase.stack.is_empty() {
        Text::new(tr(
            "No order is set, so the phase draws by type of account: cash, then taxable accounts, then pensions, then tax-free accounts, then health accounts, then any other, money free of a penalty first, until an account is added.",
        ))
        .show(ui);
    }
    for (j, entry) in phase.stack.iter().enumerate() {
        let source = model.source_name(&entry.source);
        let place = (j + 1).to_string();
        ui.push_id((3u8, j), |ui| {
            Text::new(trf("{place}. {source}", &[("place", &place), ("source", &source)])).show(ui);
            let label = trf("Phase {n}, {source}: keep at least", &[("n", n), ("source", &source)]);
            let key = field_key(&format!("{base}/{}", source_key(&entry.source)), 1);
            let input = NumberInput::new(&label, &key, Some(entry.floor), Number::Money(&currency))
                .range(Some(0.0), None)
                .required();
            if let Some(Some(floor)) = number_field(ui, &mut state.buffers, input) {
                update(next, i, |p| {
                    if let Some(e) = p.stack.get_mut(j) {
                        e.floor = floor;
                    }
                });
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if j > 0 {
                    let up = flat::icon_button(
                        trf("Draw {source} sooner in phase {n}", &[("source", &source), ("n", n)]),
                        flat::EARLIER,
                    )
                    .description(tr("Moves it one place up the order."))
                    .show(ui);
                    if up.clicks > 0 {
                        update(next, i, |p| p.stack.swap(j - 1, j));
                    }
                }
                let remove = flat::icon_button(
                    trf("Take {source} out of phase {n}", &[("source", &source), ("n", n)]),
                    flat::REMOVE,
                )
                .description(tr(
                    "Takes it out of the phase's order. It is taken out of the plan when you save the phases.",
                ))
                .show(ui);
                if remove.clicks > 0 {
                    update(next, i, |p| {
                        if j < p.stack.len() {
                            p.stack.remove(j);
                        }
                    });
                    // The choice that adds to this phase's order is drawn below its entries, so the focus stays in
                    // the phase.
                    out.removed = Some(Removed::Stack(phase.id.clone()));
                }
            });
        });
    }
    let mut sources: Vec<Entry<Option<StackSourceData>>> =
        vec![Entry::new(None, tr("Choose an account or a kind").to_owned())];
    if let Some(reading) = model.reading() {
        sources.extend(reading.household.accounts.iter().map(|a| {
            let source = StackSourceData::Account(a.id.clone());
            Entry::new(Some(source), a.name.clone())
        }));
    }
    let mut kinds: Vec<String> =
        model.reading().map(|r| r.household.accounts.iter().map(|a| a.kind.clone()).collect()).unwrap_or_default();
    kinds.sort();
    kinds.dedup();
    sources.extend(kinds.into_iter().map(|kind| {
        let name = trf("Every {kind} account", &[("kind", &model.kind_name(&kind))]);
        Entry::new(Some(StackSourceData::Kind(kind)), name)
    }));
    sources.retain(|e| !matches!(e.value(), Some(Some(s)) if phase.stack.iter().any(|x| x.source == *s)));
    if sources.len() > 1 {
        let label = trf("Phase {n}: add to the order", &[("n", n)]);
        let (picked, id) = choice_at(ui, &label, None, &sources);
        if let Some(id) = id {
            out.stack_adds.push((phase.id.clone(), id));
        }
        if let Some(Some(source)) = picked {
            update(next, i, |p| p.stack.push(StackEntryData { source, floor: 0.0 }));
        }
    }
}

/// A conversion's rule in words.
fn conversion_rule(model: &WithdrawalsModel, rule: &ConversionRuleData, currency: &str) -> String {
    match rule {
        ConversionRuleData::Fixed { amount, .. } => {
            trf("{amount} a year in plan-start money", &[("amount", &money(currency, *amount, Style::NoMinor))])
        }
        ConversionRuleData::Spread { total, years } => trf(
            "{total} spread over {years} years",
            &[("total", &money(currency, *total, Style::NoMinor)), ("years", &years.to_string())],
        ),
        ConversionRuleData::FillTarget { target, .. } => {
            trf("enough each year to fill {target}", &[("target", &model.target_name(target))])
        }
    }
}

/// A conversion the projection set aside, said as a warning is: no code shown.
fn set_aside_said(sentence: String) -> crate::sentences::Said {
    crate::sentences::Said { sentence, details: String::new() }
}

/// "Conversions": each conversion the plan has, with what the projection made of it, and the form for another.
fn conversions(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    prefix: &str,
    next: &mut TaskDraft,
    set_aside: Option<&BTreeSet<usize>>,
    out: &mut TaskDrawn,
) {
    let scenario = model.current().map(|s| s.name.clone()).unwrap_or_default();
    let pairs: Vec<String> = model
        .pairs()
        .iter()
        .map(|p| {
            trf(
                "{label}: from {from} to {to}",
                &[
                    ("label", &crate::i18n::tr_text(&p.label_key)),
                    ("from", &model.kind_name(&p.from)),
                    ("to", &model.kind_name(&p.to)),
                ],
            )
        })
        .collect();
    let list = next.conversions.clone();
    let names = model.names();
    let currency = model.currency().to_owned();
    let heading = trf("Conversions in {scenario}", &[("scenario", &scenario)]);
    form(ui, SUBSECTION_LEVEL, &heading, |ui| {
        if let Some(error) = model.lists_error() {
            Notice::new(Tone::Warn, error.to_owned()).show(ui);
        } else if pairs.is_empty() {
            Text::new(tr("The rules of this plan allow no conversions, so the ones below are set aside.")).show(ui);
        } else {
            Text::new(trf("The rules of this plan allow: {pairs}.", &[("pairs", &pairs.join("; "))]))
                .shade(Shade::Muted)
                .show(ui);
        }
        if list.is_empty() {
            Text::new(tr("No conversions: no money is moved between accounts.")).show(ui);
        }
        for (i, conversion) in list.iter().enumerate() {
            conversion_fields(ui, (model, state), (prefix, &names, &currency), next, (i, conversion), set_aside, out);
        }
        if set_aside.is_some_and(|d| d.contains(&0)) {
            let sentence =
                tr("The projection set a conversion aside: what it would have moved is not in the conversion amounts.");
            crate::sentences::notice(&set_aside_said(sentence.to_owned())).show(ui);
        }
    });
    if !model.pairs().is_empty() {
        conversion_form(ui, model, state, prefix, next, out);
    }
}

/// One conversion: what it is in words, the amount each year when it is a fixed one, and Remove.
fn conversion_fields(
    ui: &mut Ui,
    (model, state): (&WithdrawalsModel, &mut EditorState),
    (prefix, names, currency): (&str, &Names, &str),
    next: &mut TaskDraft,
    (i, conversion): (usize, &ConversionData),
    set_aside: Option<&BTreeSet<usize>>,
    out: &mut TaskDrawn,
) {
    let n = (i + 1).to_string();
    let (from, to) = (model.account_name(&conversion.from), model.account_name(&conversion.to));
    ui.push_id((2u8, i), |ui| {
        let rule = conversion_rule(model, &conversion.rule, currency);
        Text::new(trf(
            "{n}. From {from} to {to}: {rule}, from {start} to {end}.",
            &[
                ("n", &n),
                ("from", &from),
                ("to", &to),
                ("rule", &rule),
                ("start", &boundary_words(&conversion.start, names)),
                ("end", &boundary_words(&conversion.end, names)),
            ],
        ))
        .show(ui);
        if set_aside.is_some_and(|d| d.contains(&(i + 1))) {
            let sentence = trf(
                "The projection set conversion {n} aside in some or all years: what it would have moved is not in the conversion amounts.",
                &[("n", &n)],
            );
            crate::sentences::notice(&set_aside_said(sentence)).show(ui);
        }
        if let ConversionRuleData::Fixed { amount, growth } = &conversion.rule {
            let label = trf("Conversion {n}: amount each year", &[("n", &n)]);
            let key = field_key(&format!("{prefix}/c{i}"), 1);
            let input = NumberInput::new(&label, &key, Some(*amount), Number::Money(currency))
                .range(Some(0.0), None)
                .required();
            if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input)
                && let Some(c) = next.conversions.get_mut(i)
            {
                c.rule = ConversionRuleData::Fixed { amount, growth: growth.clone() };
            }
        }
        let remove = flat::icon_button(
            trf("Remove conversion {n} ({from} to {to})", &[("n", &n), ("from", &from), ("to", &to)]),
            flat::REMOVE,
        )
        .description(tr(
            "Takes the conversion out of the draft. It is removed from the plan when you save the conversions.",
        ))
        .show(ui);
        out.conversion_removes.push(remove.response.id);
        if remove.clicks > 0 && i < next.conversions.len() {
            next.conversions.remove(i);
            // The fields that were keyed by place now stand for other conversions: they show their values again.
            let keyed = format!("{prefix}/c");
            state.buffers.refill_where(|key| key.starts_with(&keyed));
            out.removed = Some(Removed::Conversion);
        }
    });
}

/// The form for another conversion: where the money leaves and goes, and how much a year, with "Add this conversion".
fn conversion_form(
    ui: &mut Ui,
    model: &WithdrawalsModel,
    state: &mut EditorState,
    prefix: &str,
    next: &mut TaskDraft,
    out: &mut TaskDrawn,
) {
    let currency = model.currency().to_owned();
    let draft = next.conversion.clone();
    let optional = |none: &str, list: Vec<(String, String)>| {
        let mut entries = vec![Entry::new(None, none.to_owned())];
        entries.extend(list.into_iter().map(|(id, name)| Entry::new(Some(id), name)));
        entries
    };
    let sources = optional(tr("Choose an account"), model.conversion_sources());
    let targets = optional(
        tr("Choose an account"),
        draft.from.as_deref().map(|f| model.conversion_targets(f)).unwrap_or_default(),
    );
    let base = format!("{prefix}/new");
    form(ui, SUBSECTION_LEVEL, tr("New conversion"), |ui| {
        let mut edited: ConversionDraft = draft.clone();
        let (from, field) = choice_at(ui, tr("Convert from"), draft.from.clone(), &sources);
        out.conversion_field = field;
        if let Some(from) = from
            && from != draft.from
        {
            edited.from = from;
            edited.to = None;
        }
        if let Some(to) = choice(ui, tr("Convert into"), edited.to.clone(), &targets) {
            edited.to = to;
        }
        let key = field_key(&base, 3);
        let input = NumberInput::new(tr("Amount converted each year"), &key, draft.amount, Number::Money(&currency))
            .range(Some(0.0), None)
            .required();
        if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input) {
            edited.amount = Some(amount);
        }
        Text::new(tr(
            "The amount is in plan-start money and grows with inflation. The conversion runs from the start of the plan to its end.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        next.conversion = edited;
        let add = flat::icon_button(tr("Add this conversion"), flat::ADD)
            .description(tr("Adds the conversion to the list above. It is saved with the list."))
            .show(ui);
        if add.clicks > 0 {
            out.add_conversion = true;
            // Once added, the form is empty again: its fields show the draft's.
            state.buffers.forget(&base);
        }
    });
}
