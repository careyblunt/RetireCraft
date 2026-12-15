//! The Households screen's "Change the household" task (docs/07 §11.2 "Start", §11.9; docs/ui-style-guide.md §4;
//! #457). The action beside Rename, Duplicate and Delete on the open household's row opens it in Start's place
//! ([`TaskFrame`]). It reads the [`HouseholdModel`] and turns what the user does into [`HouseholdIntent`]s, which it
//! hands to the model once the pass has drawn. It changes nothing itself.

use super::data::{Birth, PersonRow};
use super::fields::{
    Buffers, Folded, Number, NumberInput, day_field, field_key, form, month_field, number_field, pack_form,
    pack_form_with, reading_notices, removal_question, text_field,
};
use super::household::{HouseholdIntent, HouseholdModel, HouseholdTask, PersonDraft, PersonField};
use super::income_view::merged;
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskWords};
use crate::flat;
use crate::format::date_text;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::{Radio, RadioGroup};
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusRequest, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use serde_json::Value;

/// The "Change the household" task: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct HouseholdScreen {
    /// The view model.
    pub model: HouseholdModel,
    buffers: Buffers,
    /// The frame of the task screen: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The person chosen in the task's first question while something was typed for the one before: it waits for the
    /// discard question's answer.
    switching: Option<Option<String>>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    focus_choice: bool,
    /// The remove button takes the focus back: the removal question closed with the task still open.
    focus_remove: bool,
    /// The task closed in the last pass: the household list takes the focus back.
    closed: bool,
}

/// The key prefix the task's fields keep what is typed under: the person's id, or the new item mark for a new one, so
/// the fields of two people never share what is typed.
fn task_prefix(task: &HouseholdTask) -> String {
    match &task.which {
        Some(id) => format!("@{id}"),
        None => field_key(NEW, 4),
    }
}

/// The key prefix of a new person's fields.
const NEW: &str = "+";

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<HouseholdIntent>,
    /// The task's remove button.
    remove: Option<Id>,
    /// What the task screen's frame drew and was asked.
    frame: Option<FrameDrawn>,
}

impl HouseholdScreen {
    /// Whether the task is open: it then takes Start's place.
    pub fn is_open(&self) -> bool {
        self.model.task().is_some()
    }

    /// Opens the task over the shell's household, on its first person, with the focus on its heading. A task open with
    /// something typed is kept as it is, what was typed with it.
    pub fn open(&mut self, shell: &mut ShellModel) {
        let before = self.model.task().map(task_prefix);
        self.model.apply(shell, HouseholdIntent::Open);
        let kept = self.model.task().is_some_and(HouseholdTask::changed);
        if !kept {
            if let Some(was) = before {
                self.buffers.forget(&was);
            }
            if let Some(task) = self.model.task() {
                self.buffers.forget(&task_prefix(task));
            }
        }
        if self.model.task().is_some() {
            self.closed = false;
            self.frame.open();
        }
    }

    /// Whether the task closed since this was last asked: the household list takes the focus back (§4).
    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    /// Shows the task over the shell's household and carries out what the user asked in it. Its first control, as
    /// this pass drew it: where F6 puts the focus.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<Id> {
        let task_was = self.model.task().map(task_prefix);
        self.model.refresh(shell);
        // The plan or the household changed under the open task, which closed it.
        if let Some(was) = &task_was
            && self.model.task().is_none()
        {
            self.buffers.forget(was);
            self.switching = None;
            self.closed = true;
        }
        self.buffers.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        let first = drawn.frame.as_ref().and_then(|f| f.first);
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        if pass::real(&ctx)
            && std::mem::take(&mut self.focus_remove)
            && let Some(id) = drawn.remove
        {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let before = self.model.task().map(task_prefix);
        let confirms = drawn.intents.iter().any(|i| matches!(i, HouseholdIntent::Confirm));
        let answers =
            drawn.intents.iter().any(|i| matches!(i, HouseholdIntent::CancelRemove | HouseholdIntent::ConfirmRemove));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        self.after_task(before, confirms);
        // A removal answered with the task still open gives the focus back to its remove button.
        if answers && self.model.task().is_some() {
            self.focus_remove = true;
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_remove || self.closed {
            ctx.request_repaint();
        }
        first
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
        }
        let Some(task) = self.model.task().cloned() else { return };
        self.task_page(ui, &task, out);
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the person")) {
                Some(true) => out.intents.push(HouseholdIntent::ConfirmRemove),
                Some(false) => out.intents.push(HouseholdIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The task screen (docs/ui-style-guide.md §4): first which person, each of the household's by their name and then
    /// a new one while there is room, with Remove for one chosen; then their fields; then the confirm button, named for
    /// what it does, and Cancel.
    fn task_page(&mut self, ui: &mut Ui, task: &HouseholdTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Households: change the household").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Households"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the person") }.to_owned(),
        };
        let HouseholdScreen { model, buffers, frame, focus_choice, .. } = self;
        let model: &HouseholdModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let drawn = frame.show(ui, &words, |ui| {
            if let Some(reading) = model.reading() {
                reading_notices(ui, reading);
            }
            // A refusal of the command, and a problem with the task as a whole; a problem with a field is said beside it.
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            if let Some((PersonField::Whole, why)) = &task.problem {
                Notice::new(Tone::Warn, why.clone()).show(ui);
            }
            for warning in model.warnings() {
                crate::sentences::notice(warning).show(ui);
            }
            if let Some(which) = which_person(ui, model, task, *focus_choice) {
                intents.push(HouseholdIntent::Choose(which));
            }
            if !model.can_add_person() {
                Text::new(tr("A household has one or two people, so no one else can be added."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            if let Some(id) = &task.which {
                if model.can_remove_person() {
                    let button = flat::icon_button(tr("Remove the person…"), flat::REMOVE)
                        .description(tr("Shows what removing them would change, and asks before anything is removed."))
                        .show(ui);
                    remove = Some(button.response.id);
                    if button.clicks > 0 {
                        intents.push(HouseholdIntent::AskRemove(id.clone()));
                    }
                } else {
                    Text::new(tr("The household's only person can't be removed: a household has one or two people."))
                        .shade(Shade::Muted)
                        .show(ui);
                }
            }
            let fields = person_fields(ui, model, buffers, task);
            if let Some(next) = fields {
                intents.push(HouseholdIntent::Edit(next));
            }
        });
        out.intents.extend(intents);
        out.remove = remove;
        out.frame = Some(drawn);
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        let Some(task) = self.model.task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            HouseholdIntent::Edit(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| task.changed());
        // Another person chosen while something is typed for this one asks first (docs/ui-style-guide.md §4).
        let chosen = drawn.intents.iter().position(|i| matches!(i, HouseholdIntent::Choose(_)));
        if typed
            && let Some(at) = chosen
            && let HouseholdIntent::Choose(which) = drawn.intents.remove(at)
        {
            self.switching = Some(which);
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(HouseholdIntent::Confirm),
            Some(TaskEnd::Leave) => drawn.intents.push(HouseholdIntent::Close),
            Some(TaskEnd::Switch) => {
                if let Some(which) = self.switching.take() {
                    drawn.intents.push(HouseholdIntent::Choose(which));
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

    /// What confirming, closing or choosing in the task leaves for the view: a closed task gives the focus back to the
    /// household list; another person chosen shows their values, not what was typed for the one before; a refused
    /// confirm says each problem beside its field.
    fn after_task(&mut self, before: Option<String>, confirmed: bool) {
        let now = self.model.task().cloned();
        match (&before, &now) {
            // Closed: confirmed, removed or left.
            (Some(was), None) => {
                self.buffers.forget(was);
                self.closed = true;
            }
            // Another person chosen: the fields show the draft.
            (Some(was), Some(task)) if *was != task_prefix(task) => {
                self.buffers.forget(was);
                self.buffers.forget(&task_prefix(task));
            }
            _ => {}
        }
        if confirmed
            && let Some(task) = &now
            && let Some((field, why)) = &task.problem
        {
            let prefix = task_prefix(task);
            match field {
                PersonField::Name => self.buffers.alert(&field_key(&prefix, 1), why.clone()),
                PersonField::Birth => self.buffers.alert(&field_key(&prefix, 2), why.clone()),
                PersonField::Whole => {}
            }
        }
    }
}

/// The task's first question (docs/ui-style-guide.md §4): which of the household's people it changes, each by their
/// name with their date of birth, or a new one while the household has room for one. One Tab stop, whose arrows move
/// between the choices. The person chosen, when the choice changed.
fn which_person(ui: &mut Ui, model: &HouseholdModel, task: &HouseholdTask, focus: bool) -> Option<Option<String>> {
    let label = trf("Which person in {household}", &[("household", model.name())]);
    let mut which = task.which.clone();
    // The choice made takes the focus when asked to.
    let take = |radio: Radio<Option<String>>, chosen: bool| {
        if focus && chosen { radio.request_focus(FocusRequest::Take) } else { radio }
    };
    let shown = super::fields::labelled(&label, None, None).show(ui, |ui, _| {
        RadioGroup::new(label.clone(), Bind::bound(&mut which)).show(ui, |ui, _| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for person in model.people() {
                    let born = trf("born {born}", &[("born", &birth_text(person))]);
                    let radio = Radio::new(Some(person.id.clone())).label(person.name.clone()).detail(born);
                    take(radio, task.which.as_ref() == Some(&person.id)).show(ui);
                }
                if model.can_add_person() || task.which.is_none() {
                    take(Radio::new(None::<String>).label(tr("A new one")), task.which.is_none()).show(ui);
                }
            });
        })
    });
    let picked = shown.inner.and_then(|group| group.output.events.committed().cloned())?;
    (picked != task.which).then_some(picked)
}

/// A person's fields, as the task holds them, under a group named for them: their name and date of birth; for a new
/// person, the retirement month and life expectancy every plan is given; then the pack's facts about them, from its
/// person fields (§11.3), the advanced ones in their fold. The new draft when a field committed.
fn person_fields(
    ui: &mut Ui,
    model: &HouseholdModel,
    buffers: &mut Buffers,
    task: &HouseholdTask,
) -> Option<PersonDraft> {
    let prefix = task_prefix(task);
    let draft = &task.draft;
    let currency = model.currency().to_owned();
    let fields = model.person_fields().clone();
    let title = match &task.which {
        Some(id) => model.person_name(id),
        None => tr("New person").to_owned(),
    };
    let new = task.which.is_none();
    let scenarios = model.has_scenarios();
    let next = form(ui, outline::SUBSECTION_LEVEL, &title, |ui| {
        let mut next = draft.clone();
        if let Some(name) = text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name) {
            next.name = name;
        }
        let born = draft.birth.map(|b| (b.year, b.month, b.day));
        if let Some((year, month, day)) = day_field(ui, tr("Date of birth"), buffers, &field_key(&prefix, 2), born) {
            next.birth = Some(Birth { year, month, day });
        }
        if new && scenarios {
            Text::new(tr("Each plan is given this retirement and life expectancy; change them for one plan on Plans once the person is added."))
                .shade(Shade::Muted)
                .show(ui);
            if let Some(month) =
                month_field(ui, tr("Retirement month"), buffers, &field_key(&prefix, 3), draft.retirement)
            {
                next.retirement = Some(month);
            }
            let key = field_key(&prefix, 4);
            let age = draft.life_expectancy.map(f64::from);
            let input = NumberInput::new(tr("Life expectancy"), &key, age, Number::Whole(Some(tr("years"))))
                .range(Some(1.0), Some(120.0))
                .help(tr("The age the plan assumes they live to."));
            if let Some(age) = number_field(ui, buffers, input) {
                next.life_expectancy = age.map(|a| a.round().clamp(1.0, 120.0) as u8);
            }
        }
        // The pack's facts about them, from its person fields (§11.3).
        let pack = Value::Object(draft.pack.clone());
        let edits = if new {
            let folded = Folded::plain(tr("Advanced: new person"));
            pack_form_with(ui, &field_key(&prefix, 5), &fields, &pack, buffers, &currency, folded)
        } else {
            pack_form(ui, &field_key(&prefix, 5), &fields, &pack, buffers, &currency)
        };
        if !edits.is_empty()
            && let Value::Object(pack) = merged(&pack, edits)
        {
            next.pack = pack;
        }
        Some(next)
    });
    next.filter(|next| next != draft)
}

/// A date of birth in the region's short form: day first in en-GB, month first in en-US.
fn birth_text(person: &PersonRow) -> String {
    date_text(person.birth.year, person.birth.month, person.birth.day)
}
