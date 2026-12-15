//! The Create form's view (docs/07 §11.8, #391, §11.7 C1, C9): four steps on one form, each under its own heading,
//! drawn from the view model [`CreateForm`]. It draws and returns what the user did; it changes nothing itself.
//!
//! Moving to a step puts the focus on its heading and says it. A heading is no tab stop, so it holds the focus only while
//! it has it: it registers for the keyboard's focus in that pass alone, and Tab then goes on to the step's first field
//! (craft-ui has no focusable heading: docs/craft-libs-requests.md CL-27). Each problem an operation found is said
//! beside its input, and nothing typed is lost.

use super::model::ShellModel;
use super::model::create::{CreateForm, CreateIntent, Relationship, Step, Unentered};
use super::screens::HOUSEHOLDS_ICON;
use crate::flat;
use crate::format::month_text;
use crate::i18n::{tr, tr_text, trf};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::screens::assumptions::source_line;
use crate::screens::assumptions_view::{Fold, assumptions};
use crate::screens::data::Birth;
use crate::screens::fields::{
    Buffers, Number, NumberInput, Questions, choice_alerted, create_fields, day_field, month_field, number_field,
    pack_form_labelled, questions_fold, text_field_at,
};
use craft::behavior::IconId;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Id, Sense, Ui, WidgetInfo};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Lazy, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusRequest, FocusTarget};
use retirecraft_ops::{Assumption, Session};
use serde_json::Value;

/// The mark every field of the form keeps what is typed under.
const PREFIX: &str = "create";
/// Back a step.
const BACK: IconId = IconId::new("chevron_left");
/// On a step.
const NEXT: IconId = IconId::new("chevron_right");

/// The key the field of the input at `path` keeps what is typed under: the path itself, a pack's field under its
/// form's prefix, as [`pack_form_labelled`] keys them.
pub fn key(path: &str) -> String {
    format!("{PREFIX}/{}", path.replacen(".pack.", ".pack/", 1))
}

/// What the user asked of the form as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Show(Step),
    Create,
    Cancel,
}

/// What a pass of the form drew and was asked.
#[derive(Default)]
struct Drawn {
    intents: Vec<CreateIntent>,
    action: Option<Action>,
    first: Option<Id>,
    /// The control that is to take the focus, by its key, once it is drawn: what takes the place of a button that an
    /// add or a remove took away (rule 21).
    focus: Option<String>,
}

impl Drawn {
    /// Puts the focus on the control drawn under `key`, with the id `id`, if it is the one to take it.
    fn focus_on(&mut self, ui: &Ui, key: &str, id: Option<Id>) {
        if let Some(id) = id
            && self.focus.as_deref() == Some(key)
            && focus::request(ui.ctx(), FocusTarget::Id(id))
        {
            self.focus = None;
        }
    }
}

/// The key of the button that adds the second person.
const ADD_PERSON: &str = "create/add-person";
/// The key of the button that adds a dependant.
const ADD_DEPENDANT: &str = "create/add-dependant";

/// The form and what its view keeps: what is typed, and where the focus is to go.
#[derive(Default)]
pub struct CreateScreen {
    /// The form, while it is open.
    form: Option<CreateForm>,
    buffers: Buffers,
    /// The step's heading is to take the focus.
    focus_heading: bool,
    /// The button that opened the form is to take the focus back.
    focus_opener: bool,
    /// The refusal whose problems are said beside their fields.
    seen: u64,
    /// The control that is to take the focus once drawn, by its key.
    focus: Option<String>,
}

impl CreateScreen {
    /// Whether the form is open.
    pub fn is_open(&self) -> bool {
        self.form.is_some()
    }

    /// The form, while it is open.
    pub fn form(&self) -> Option<&CreateForm> {
        self.form.as_ref()
    }

    /// The form, while it is open, to change as its controls do: for the automation of a test.
    pub fn form_mut(&mut self) -> Option<&mut CreateForm> {
        self.form.as_mut()
    }

    /// Opens a new form, its first step's heading taking the focus.
    pub fn open(&mut self, session: &Session) {
        self.form = Some(CreateForm::open(session));
        self.buffers.forget(PREFIX);
        self.seen = 0;
        self.focus_heading = true;
    }

    /// Whether the form is still bringing its top into view: only until its step heading has asked for the focus.
    pub fn reveals_top(&self) -> bool {
        self.form.is_some() && self.focus_heading
    }

    /// Whether the button that opens the form is to take the focus, once: after the form closed.
    pub fn take_focus_opener(&mut self, ui: &Ui) -> bool {
        pass::take_flag(ui.ctx(), &mut self.focus_opener)
    }

    /// Draws the form and carries out what was done on it; the first control, where F6 puts the focus.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<Id> {
        let form = self.form.as_mut()?;
        // A refusal says each problem beside its field, and goes to the first step that has one.
        if form.revision() != self.seen {
            self.seen = form.revision();
            for (path, words) in form.errors() {
                self.buffers.alert(&key(path), words.clone());
            }
            self.focus_heading = true;
        }
        let said = form.take_said();
        pass::announce(ui.ctx(), || said);
        let form: &CreateForm = form;
        let buffers = &mut self.buffers;
        let focus_heading = &mut self.focus_heading;
        let wanted = self.focus.clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut drawn = Drawn { focus: wanted.clone(), ..Drawn::default() };
            // The step's top, with its problems, comes into view when its heading takes the focus: a refusal made at
            // the foot of a long step is read from its top. The heading's widget is the app's own, so craft-ui's scroll
            // owner does not bring it into view as it does a focused component, and egui's `scroll_to_me` does not
            // reach craft-ui's scroll area (CL-27).
            // An empty child at the top, which the area glides to; the heading itself is always drawn, so it takes the
            // focus at once.
            Lazy::new("retirecraft.create.top", 0.0).reveal(*focus_heading).show(ui, |_| ());
            outline::heading(ui, tr("Create a household"));
            step_heading(ui, form.step(), focus_heading);
            problems(ui, form);
            // The step's fields in one panel under its heading, the buttons under the panel (#427). The panel's body
            // may run twice in a pass, so each run draws into a `Drawn` of its own and the last run's is kept.
            let step = form.step();
            let (icon, title, description) = panel_of(step);
            let focus = drawn.focus.clone();
            let fields = Panel::at(title, PANEL_LEVEL).icon(icon).description(description).show(ui, |ui| {
                let mut fields = Drawn { focus: focus.clone(), ..Drawn::default() };
                match step {
                    Step::Household => household(ui, form, buffers, &mut fields),
                    Step::People => people(ui, form, buffers, &mut fields),
                    Step::Dependants => dependants(ui, form, buffers, &mut fields),
                    Step::Plan => plan(ui, form, buffers, &mut fields),
                }
                fields
            });
            if let Some(fields) = fields {
                drawn.intents.extend(fields.intents);
                drawn.first = fields.first;
                drawn.focus = fields.focus;
                drawn.action = drawn.action.or(fields.action);
            }
            buttons(ui, step, &mut drawn);
            drawn
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // Kept until the control is drawn in a real run.
        if pass::real(ui.ctx()) {
            self.focus = drawn.focus.clone();
        }
        let Some(form) = self.form.as_mut() else { return drawn.first };
        for intent in &drawn.intents {
            // What takes the place of the button an add or a remove takes away.
            self.focus = match intent {
                CreateIntent::AddPerson => Some(key("people[1].name")),
                CreateIntent::RemovePerson(_) => Some(ADD_PERSON.to_owned()),
                CreateIntent::AddDependant => Some(key(&format!("dependants[{}].name", form.draft().dependants.len()))),
                CreateIntent::RemoveDependant(_) => Some(ADD_DEPENDANT.to_owned()),
                _ => continue,
            };
        }
        for intent in drawn.intents {
            let refill = Refill::after(&intent);
            form.apply(shell.session(), intent);
            refill.apply(&mut self.buffers, form);
        }
        match drawn.action {
            Some(Action::Show(step)) => {
                form.apply(shell.session(), CreateIntent::Show(step));
                self.focus_heading = true;
            }
            Some(Action::Cancel) => {
                self.form = None;
                self.buffers.forget(PREFIX);
                self.focus_opener = true;
                pass::announce(ui.ctx(), || [tr("The new household was not created.")]);
            }
            Some(Action::Create) if form.create(shell) => {
                self.form = None;
                self.buffers.forget(PREFIX);
            }
            Some(Action::Create) => {}
            None => {}
        }
        drawn.first
    }
}

/// The id of the step's heading: one form, one heading at a time.
const HEADING: &str = "retirecraft.create.step-heading";

/// The step's heading, which takes the focus and is said when the step is moved to, and holds the focus while it has it.
///
/// craft-ui's `Text` takes no focus, and the framework drops a focus put on a component that has no stop (CL-27). So the
/// heading is drawn as text whose own node is hidden, under a widget of the app's own over the same place that is the
/// heading for a screen reader (its role, its name and its outline level), as [`outline::screen_heading`] makes the
/// screen's. The keyboard's focus can rest on that widget; it senses the focus only while it has it, so Tab goes on to
/// the step's first field and Shift+Tab back, and it is never a Tab stop of its own.
fn step_heading(ui: &mut Ui, step: Step, focus: &mut bool) {
    let text = step.heading();
    let shown = Text::new(text.clone()).role(TypeRole::Heading).show(ui);
    let ctx = ui.ctx().clone();
    // Only in the real run: the widget would be made twice in one pass.
    if !pass::real(&ctx) {
        return;
    }
    let id = Id::unique(HEADING);
    // It senses the focus only while it has it or is to take it, so it is never a Tab stop of its own: the framework
    // keeps the focus only on a widget that senses it.
    let holds = *focus || ctx.memory(|m| m.has_focus(id));
    let sense = if holds { Sense::focusable_noninteractive() } else { Sense::hover() };
    let heading = ui.interact(shown.rect, id, sense);
    // The nodes only where the text wrote one: with no accessibility client there are none, and the focus still moves.
    if ctx.has_accesskit_node(shown.id) {
        heading.widget_info(|| WidgetInfo::labeled(AccessRole::Heading, true, &text));
        ctx.accesskit_node_builder(shown.id, |node| node.set_hidden());
        ctx.accesskit_node_builder(id, |node| {
            node.set_role(AccessRole::Heading);
            // AccessKit's level is zero-based (CL-1).
            node.set_level(outline::SUBSECTION_LEVEL.saturating_sub(1));
        });
    }
    // Taken in the first real pass, so the top is brought into view once and then left where the user scrolls.
    if std::mem::take(focus) {
        focus::request(&ctx, FocusTarget::Id(id));
        pass::announce(&ctx, || [text.clone()]);
    }
}

/// The outline level of a step panel's title: under the step's heading.
const PANEL_LEVEL: usize = outline::SUBSECTION_LEVEL + 1;
/// The outline level of a heading inside a step's panel: a person, a dependant, a part of the plan.
const INNER_LEVEL: usize = PANEL_LEVEL + 1;

/// The icon of the panel of the step that asks for the people: a stand-in until craft-ui has one of a person (CL-31).
const PEOPLE_ICON: IconId = IconId::new("star");
/// The icon of the panel of the step that asks for the dependants: a stand-in until craft-ui has a child (CL-31).
const DEPENDANTS_ICON: IconId = IconId::new("sun");
/// The icon of the panel of the first plan's step: the rail's Plans icon.
const PLAN_ICON: IconId = IconId::new("compass");

/// The icon, the title and the description of the panel `step`'s fields sit in (#427).
fn panel_of(step: Step) -> (IconId, &'static str, &'static str) {
    match step {
        Step::Household => (
            HOUSEHOLDS_ICON,
            tr("Household details"),
            tr("The household's name, its country, its currency and the month its plan starts."),
        ),
        Step::People => (
            PEOPLE_ICON,
            tr("People's details"),
            tr("The name, date of birth and basic facts of each person whose plan it is."),
        ),
        Step::Dependants => (
            DEPENDANTS_ICON,
            tr("Dependants' details"),
            tr("The name, date of birth and relationship of each person the household supports."),
        ),
        Step::Plan => (
            PLAN_ICON,
            tr("Plan details"),
            tr("The plan's name, and each person's retirement month and life expectancy."),
        ),
    }
}

/// The problems not about one field, and the steps that have problems beside their fields.
fn problems(ui: &mut Ui, form: &CreateForm) {
    for problem in form.other_problems() {
        Notice::new(Tone::Bad, problem.clone()).show(ui);
    }
    if form.revision() == 0 || form.errors().is_empty() {
        return;
    }
    let mut steps: Vec<Step> = form.errors().keys().map(|path| Step::of(path)).collect();
    steps.sort();
    steps.dedup();
    let named: Vec<&str> = steps.iter().map(|s| s.title()).collect();
    Notice::new(
        Tone::Bad,
        trf(
            "The household was not created. Put right what is said beside each field, on: {steps}. Everything typed is kept.",
            &[("steps", &named.join(", "))],
        ),
    )
    .show(ui);
}

/// The first id drawn, kept as the step's first control.
fn first(drawn: &mut Drawn, id: Option<Id>) {
    if drawn.first.is_none() {
        drawn.first = id;
    }
}

/// The household: its name, country, region, currency and start.
fn household(ui: &mut Ui, form: &CreateForm, buffers: &mut Buffers, drawn: &mut Drawn) {
    let d = form.draft();
    let (name, id) = text_field_at(ui, tr("Household name"), buffers, &key("name"), &d.name);
    first(drawn, id);
    if let Some(name) = name {
        drawn.intents.push(CreateIntent::SetName(name));
    }
    // Ops has no display name for a pack (gap 160-pack-regions): its id in capitals, as "UK" and "US" are written.
    let packs: Vec<Entry<String>> = form.packs().iter().map(|p| Entry::new(p.clone(), p.to_uppercase())).collect();
    let alert = buffers.alert_of(&key("pack")).cloned();
    if let Some(pack) = choice_alerted(ui, tr("Country"), d.pack.clone(), &packs, alert.as_ref()).0 {
        drawn.intents.push(CreateIntent::SetPack(pack));
    }
    let described = match form.described() {
        Ok(described) => described,
        Err(why) => {
            Notice::new(Tone::Bad, why.to_owned()).show(ui);
            return;
        }
    };
    if !described.regions.is_empty() {
        let mut regions = vec![Entry::new(None, tr("Choose a region").to_owned())];
        regions.extend(described.regions.iter().map(|r| Entry::new(Some(r.id.clone()), tr_text(&r.label_key))));
        let alert = buffers.alert_of(&key("region")).cloned();
        if let Some(region) = choice_alerted(ui, tr("Region"), d.region.clone(), &regions, alert.as_ref()).0 {
            drawn.intents.push(CreateIntent::SetRegion(region));
        }
        Text::new(tr("The region decides which of the country's rules apply, such as its tax bands."))
            .shade(Shade::Muted)
            .show(ui);
    }
    // The currency and the start are filled in, and rarely changed: they fold away (#429 rows 2 and 3, #432).
    Text::new(trf(
        "Amounts are in {code}, and the plan starts in {month}. Either can be changed below.",
        &[("code", &d.currency), ("month", &month_text(d.as_of))],
    ))
    .shade(Shade::Muted)
    .show(ui);
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        let mut edited = false;
        if let Some(code) = text_field_at(ui, tr("Currency"), buffers, &key("currency"), &d.currency).0 {
            drawn.intents.push(CreateIntent::SetCurrency(code));
            edited = true;
        }
        Text::new(trf(
            "Its three-letter code. Amounts are entered and shown in it. The country's own is {code}.",
            &[("code", &described.currency)],
        ))
        .shade(Shade::Muted)
        .show(ui);
        if let Some(month) = month_field(ui, tr("Plan starts"), buffers, &key("as_of"), Some(d.as_of)) {
            drawn.intents.push(CreateIntent::SetAsOf(month));
            edited = true;
        }
        Text::new(tr(
            "The month the plan starts from, this month unless changed. Balances entered later are dated against it.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        // Whether they hold a value of the user's own is read from the form once the edits reach it: an edit that
        // puts back the starting value leaves the fold as it is.
        edited.then_some(true)
    };
    let questions =
        Questions { valued: form.household_changed(), alerts: vec![key("currency"), key("as_of")], body: &mut body };
    questions_fold(ui, &format!("{}/#", key("as_of")), tr("Advanced: currency and start"), questions, buffers);
}

/// A person's name for a label: the name typed, else their number.
fn who(form: &CreateForm, i: usize) -> String {
    let name = form.draft().people.get(i).map(|p| p.name.trim()).unwrap_or_default();
    if name.is_empty() { trf("person {n}", &[("n", &(i + 1).to_string())]) } else { name.to_owned() }
}

/// One or two people, each with a name, a date of birth and the pack's basic facts about them.
fn people(ui: &mut Ui, form: &CreateForm, buffers: &mut Buffers, drawn: &mut Drawn) {
    let d = form.draft();
    let currency = d.currency.clone();
    // The pack's required facts about them: Create asks no advanced field (§11.3, #428), and leaves an optional one to
    // later (#432).
    let fields = form.described().map(|x| create_fields(&x.person_fields)).unwrap_or_default();
    let (ids, _) = form.ids();
    buffers.offer_people(ids.into_iter().zip(d.people.iter().map(|p| p.name.clone())));
    Text::new(tr("A household has one or two people, whose plan it is.")).shade(Shade::Muted).show(ui);
    for (i, person) in d.people.iter().enumerate() {
        let n = (i + 1).to_string();
        outline::subheading_at(ui, trf("Person {n}", &[("n", &n)]), INNER_LEVEL);
        let path = format!("people[{i}].name");
        let label = trf("Name, person {n}", &[("n", &n)]);
        let (name, id) = text_field_at(ui, &label, buffers, &key(&path), &person.name);
        first(drawn, id);
        drawn.focus_on(ui, &key(&path), id);
        if let Some(name) = name {
            drawn.intents.push(CreateIntent::SetPersonName(i, name));
        }
        let label = trf("Date of birth, person {n}", &[("n", &n)]);
        let born = person.birth.map(|b| (b.year, b.month, b.day));
        if let Some((year, month, day)) = day_field(ui, &label, buffers, &key(&format!("people[{i}].birth")), born) {
            drawn.intents.push(CreateIntent::SetBirth(i, Birth { year, month, day }));
        }
        let values = Value::Object(person.pack.clone());
        let prefix = key(&format!("people[{i}].pack"));
        let named = |field: String| trf("{field}, person {n}", &[("field", &field), ("n", &n)]);
        for (name, value) in pack_form_labelled(ui, &prefix, &fields, &values, buffers, &currency, &named) {
            drawn.intents.push(CreateIntent::SetPersonPack(i, name, value));
        }
        if d.people.len() > 1 {
            let remove = trf("Remove person {n}", &[("n", &n)]);
            if flat::icon_button(remove, flat::REMOVE).show(ui).clicks > 0 {
                drawn.intents.push(CreateIntent::RemovePerson(i));
            }
        }
    }
    if d.people.len() < 2 {
        let add = flat::icon_button(tr("Add a second person"), flat::ADD).show(ui);
        drawn.focus_on(ui, ADD_PERSON, Some(add.response.id));
        if add.clicks > 0 {
            drawn.intents.push(CreateIntent::AddPerson);
        }
    }
}

/// The dependants, if any, each with a name, a date of birth and how they are related.
fn dependants(ui: &mut Ui, form: &CreateForm, buffers: &mut Buffers, drawn: &mut Drawn) {
    let d = form.draft();
    Text::new(tr("Children or others the household supports. A household needs none, so this step can be skipped."))
        .shade(Shade::Muted)
        .show(ui);
    let relationships: Vec<Entry<Relationship>> =
        Relationship::ALL.iter().map(|r| Entry::new(*r, r.label().to_owned())).collect();
    for (i, dependant) in d.dependants.iter().enumerate() {
        let n = (i + 1).to_string();
        outline::subheading_at(ui, trf("Dependant {n}", &[("n", &n)]), INNER_LEVEL);
        let label = trf("Name, dependant {n}", &[("n", &n)]);
        let path = key(&format!("dependants[{i}].name"));
        let (name, id) = text_field_at(ui, &label, buffers, &path, &dependant.name);
        first(drawn, id);
        drawn.focus_on(ui, &path, id);
        if let Some(name) = name {
            drawn.intents.push(CreateIntent::SetDependantName(i, name));
        }
        let label = trf("Date of birth, dependant {n}", &[("n", &n)]);
        let born = dependant.birth.map(|b| (b.year, b.month, b.day));
        if let Some((year, month, day)) = day_field(ui, &label, buffers, &key(&format!("dependants[{i}].birth")), born)
        {
            drawn.intents.push(CreateIntent::SetDependantBirth(i, Birth { year, month, day }));
        }
        let label = trf("Relationship, dependant {n}", &[("n", &n)]);
        let alert = buffers.alert_of(&key(&format!("dependants[{i}].relationship"))).cloned();
        if let Some(r) = choice_alerted(ui, &label, dependant.relationship, &relationships, alert.as_ref()).0 {
            drawn.intents.push(CreateIntent::SetRelationship(i, r));
        }
        let remove = trf("Remove dependant {n}", &[("n", &n)]);
        if flat::icon_button(remove, flat::REMOVE).show(ui).clicks > 0 {
            drawn.intents.push(CreateIntent::RemoveDependant(i));
        }
    }
    let add = flat::icon_button(tr("Add a dependant"), flat::ADD).show(ui);
    first(drawn, Some(add.response.id));
    drawn.focus_on(ui, ADD_DEPENDANT, Some(add.response.id));
    if add.clicks > 0 {
        drawn.intents.push(CreateIntent::AddDependant);
    }
}

/// The first plan: its name, each person's retirement and life expectancy, the pack's required decisions, a line when
/// an assumption not entered keeps the plan from running, and the assumptions' fold (#451). What explains an
/// assumption, a person's default life expectancy and a couple's survivor share among them, is in the fold.
fn plan(ui: &mut Ui, form: &CreateForm, buffers: &mut Buffers, drawn: &mut Drawn) {
    let d = form.draft();
    let (name, id) = text_field_at(ui, tr("Plan name"), buffers, &key("scenario.name"), &d.plan_name);
    first(drawn, id);
    if let Some(name) = name {
        drawn.intents.push(CreateIntent::SetPlanName(name));
    }
    for (i, person) in d.people.iter().enumerate() {
        let name = who(form, i);
        outline::subheading_at(ui, name.clone(), INNER_LEVEL);
        let label = trf("Retirement month, {person}", &[("person", &name)]);
        let path = format!("scenario.people[{i}].retirement");
        if let Some(month) = month_field(ui, &label, buffers, &key(&path), person.retirement) {
            drawn.intents.push(CreateIntent::SetRetirement(i, month));
        }
        let help = life_help(form, i);
        let label = trf("Life expectancy, {person}", &[("person", &name)]);
        let path = key(&format!("scenario.people[{i}].life_expectancy_age"));
        let age = form.life_expectancy(i).map(f64::from);
        let input = NumberInput::new(&label, &path, age, Number::Whole(Some(tr("years"))))
            .range(Some(1.0), Some(120.0))
            .help(&help);
        if let Some(age) = number_field(ui, buffers, input) {
            let age = age.map(|a| a.round().clamp(1.0, 120.0) as u8);
            drawn.intents.push(CreateIntent::SetLifeExpectancy(i, age));
        }
    }
    let Ok(described) = form.described() else { return };
    // Create asks no advanced field (§11.3, #428), and leaves an optional one to later (#432).
    let fields = create_fields(&described.scenario_fields);
    if !fields.fields.is_empty() {
        outline::subheading_at(ui, tr("The country's rules for this plan"), INNER_LEVEL);
        let values = Value::Object(d.scenario_pack.clone());
        let prefix = key("scenario.pack");
        // A field that names a person offers the people by the names typed, each standing for the id it will be given.
        let (ids, _) = form.ids();
        buffers.offer_people(ids.into_iter().zip(d.people.iter().map(|p| p.name.clone())));
        for (name, value) in pack_form_labelled(ui, &prefix, &fields, &values, buffers, &d.currency, &|l| l) {
            drawn.intents.push(CreateIntent::SetScenarioPack(name, value));
        }
    }
    // A blocker is never hidden in the fold (rule 15): one line says so, outside it.
    let blocker = match form.unentered() {
        Some(Unentered::Plan) => Some(tr(
            "Some assumptions aren't entered yet, so the plan can't be projected until they are: see Assumptions.",
        )),
        Some(Unentered::Parts) => Some(tr(
            "Some assumptions aren't entered yet, so parts of the plan can't be projected until they are: see Assumptions.",
        )),
        None => None,
    };
    if let Some(blocker) = blocker {
        Text::new(blocker).show(ui);
    }
    // The fold holds what explains the plan's assumptions, then the line that names the figures and the twelve figures
    // themselves (#429 rows 21 to 25, #432, #451).
    let field = |a: Assumption| key(&format!("scenario.assumptions.{}", a.path()));
    let lead = |ui: &mut Ui| explained(ui, form);
    let fold = Fold {
        key: &format!("{}/#", key("assumptions")),
        field: &field,
        arithmetic: described.defaults.deterministic_rate.as_deref() == Some("Arithmetic"),
        valued: form.assumptions_changed(),
        title: tr("Assumptions"),
        lead: Some(&lead),
    };
    for (assumption, value) in assumptions(ui, form, &fold, buffers) {
        drawn.intents.push(CreateIntent::SetFigure(assumption, value));
    }
}

/// What the life expectancy field of the person at `i` says under it: where its default comes from, in short, or why
/// there is none. The working is said in the assumptions' fold ([`explained`]).
fn life_help(form: &CreateForm, i: usize) -> String {
    let typed = form.draft().people.get(i).and_then(|p| p.life_expectancy);
    match (form.life_default(i), typed) {
        (None, None) => tr("Type the date of birth on the People step to see the default, or type an age.").to_owned(),
        (Some(None), _) => tr("There is no default for this age: type the age the plan assumes.").to_owned(),
        (Some(Some(_)), None) => tr("Worked out from published figures; see Assumptions for how.").to_owned(),
        (Some(Some(d)), Some(_)) => {
            trf("Your own figure. The default is {age}; empty the field to use it.", &[("age", &d.age.to_string())])
        }
        (None, Some(_)) => tr("Your own figure.").to_owned(),
    }
}

/// What Create's assumptions' fold says before the figures (#451): how each person's default life expectancy is worked
/// out, with its source, and what a couple's spending after the first death starts at (#431).
fn explained(ui: &mut Ui, form: &CreateForm) {
    let d = form.draft();
    for i in 0..d.people.len() {
        let person = who(form, i);
        let text = match form.life_default(i) {
            Some(Some(life)) => trf(
                "Life expectancy for {person}: the default, {age}, is worked out by the app from {source} for this year of birth. The source gives no single figure for everyone, so the working is the app's own. Type another age to use your own.",
                &[
                    ("person", &person),
                    ("age", &life.age.to_string()),
                    ("source", &source_line(&life.source.title, &life.source.id, life.source.figures_year)),
                ],
            ),
            Some(None) => trf(
                "Life expectancy for {person}: the published figures give no default for this age.",
                &[("person", &person)],
            ),
            None => trf(
                "Life expectancy for {person}: a default is worked out once the date of birth is typed.",
                &[("person", &person)],
            ),
        };
        Text::new(text).shade(Shade::Muted).show(ui);
    }
    // The form asks no survivor share (#431): it says what a couple's plan starts at, and where it is changed.
    if d.people.len() == 2 {
        let text = match form.default_of(Assumption::SurvivorExpenseFactor) {
            Some(c) => trf(
                "Spending after the first death starts at {share} of the household's spending, the published figure from {source}. You can change it later on the Plans screen.",
                &[
                    ("share", &crate::screens::scenarios::share_text(c.value)),
                    ("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year)),
                ],
            ),
            None => tr(
                "The share of spending that continues after the first death is not entered: this country has no published figure for it. Set it on the Plans screen before the plan can be projected.",
            )
            .to_owned(),
        };
        Text::new(text).shade(Shade::Muted).show(ui);
    }
}

/// Back, Next, Create and Cancel. Create is on every step: the form is one form, and its problems lead to their step.
fn buttons(ui: &mut Ui, step: Step, drawn: &mut Drawn) {
    Row::new().gap(Gap::Tight).show(ui, |ui, _| {
        if let Some(back) = step.back() {
            let label = trf("Back: {step}", &[("step", back.title())]);
            if flat::icon_button(label, BACK).show(ui).clicks > 0 {
                drawn.action = Some(Action::Show(back));
            }
        }
        if let Some(next) = step.next() {
            let label = trf("Next: {step}", &[("step", next.title())]);
            let pressed = flat::icon_button(label, NEXT).show(ui);
            first(drawn, Some(pressed.response.id));
            if pressed.clicks > 0 {
                drawn.action = Some(Action::Show(next));
            }
        }
        if flat::icon_button(tr("Create the household"), flat::CONFIRM).show(ui).clicks > 0 {
            drawn.action = Some(Action::Create);
        }
        if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
            drawn.action = Some(Action::Cancel);
        }
    });
}

/// Start's button that opens the form, which takes the focus back when the form closes; its id.
pub fn opener(ui: &mut Ui, take_focus: bool, enabled: bool) -> (bool, Id) {
    let mut button = flat::icon_button(tr("Create a household"), flat::ADD).enabled(enabled);
    if take_focus {
        button = button.request_focus(FocusRequest::Take);
    }
    let out = button.show(ui);
    (out.clicks > 0, out.response.id)
}

/// The fields whose typed text no longer stands for what the form holds after an edit, to fill again from it.
enum Refill {
    None,
    /// The life expectancy of every person who typed no age of their own: a date of birth changed their default.
    LifeDefaults,
    /// Every field of the people, or of the dependants: one was removed, and those after it moved up.
    Under(&'static [&'static str]),
    /// Every field the country decides: its pack's fields, the region, the currency, the assumptions and the life
    /// expectancies. The names and dates typed stay.
    Country,
}

impl Refill {
    /// What `intent` leaves to fill again.
    fn after(intent: &CreateIntent) -> Refill {
        match intent {
            CreateIntent::SetBirth(..) => Refill::LifeDefaults,
            CreateIntent::RemovePerson(_) => Refill::Under(&["people[", "scenario.people["]),
            CreateIntent::RemoveDependant(_) => Refill::Under(&["dependants["]),
            CreateIntent::SetPack(_) => Refill::Country,
            _ => Refill::None,
        }
    }

    /// Fills the fields again from `form`, which the edit has changed.
    fn apply(self, buffers: &mut Buffers, form: &CreateForm) {
        let life = |i: usize| key(&format!("scenario.people[{i}].life_expectancy_age"));
        match self {
            Refill::None => {}
            Refill::LifeDefaults => {
                for (i, person) in form.draft().people.iter().enumerate() {
                    if person.life_expectancy.is_none() {
                        buffers.refill(&life(i));
                    }
                }
            }
            Refill::Under(paths) => {
                let keys: Vec<String> = paths.iter().map(|path| key(path)).collect();
                buffers.refill_where(|k| keys.iter().any(|under| k.starts_with(under.as_str())));
            }
            Refill::Country => {
                let fixed = [key("currency"), key("region"), key("scenario.assumptions.")];
                buffers.refill_where(|k| {
                    fixed.iter().any(|f| k.starts_with(f.as_str()))
                        || k.contains(".pack/")
                        || k.ends_with(".life_expectancy_age")
                });
            }
        }
    }
}
