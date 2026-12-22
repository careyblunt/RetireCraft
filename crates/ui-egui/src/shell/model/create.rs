//! The Create form's view model (docs/07 §11.8, #391): a new household and its first plan, asked for in four steps,
//! then written by one `create_household` call with its `scenario`, all or nothing. Plain Rust: no egui.
//!
//! What the form offers comes from `describe_pack` (§9.2): the pack's regions, currency, person and scenario fields,
//! its cited default assumptions and the life expectancy default for each person's year of birth. A default is shown
//! with its source and never as advice (R17): an assumption left at its default is sent `Cited` with the source and
//! the value `describe_pack` gave, unchanged; one the user changed is sent `Entered`; one left empty is not entered.
//! The retirement month has no default. The form asks no survivor share (#431): a couple's plan starts at the pack's
//! cited share, or not entered where the pack has none, and the share is changed later on the Plans screen.
//!
//! Every problem is kept by the path of the input it is about, the same path the operation's issues name, so the view
//! shows it beside that input. A refusal keeps everything typed. The operation may refuse twice in turn, the plan's
//! own checks first and then the household's and the pack's: each refusal replaces the last.

use crate::i18n::{region, tr, tr_text, trf};
use crate::screens::common::new_id;
use crate::screens::data::{Birth, FieldSet};
use crate::screens::fields::{create_fields, missing_required};
use crate::shell::errors::error_text;
use crate::shell::model::ShellModel;
use crate::shell::results::{Month, read};
use craft::i18n::{CalendarDate, DateTime, TimeZone};
use retirecraft_ops::{Assumption, OpError, Session, Tier, app, describe};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::time::SystemTime;

/// The pack the form preselects for a country of the Settings region (§11.8): one line each, the region's two-letter
/// country code, a space, and the pack's id. A pack's id says nothing of a country, and the packs carry no country, so
/// the window keeps this as data.
const COUNTRY_PACKS: &str = include_str!("country_packs.txt");

/// The pack the form preselects for the country with code `country`, if any.
fn pack_for_country(country: &str) -> Option<&'static str> {
    COUNTRY_PACKS
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(code, _)| *code == country)
        .map(|(_, pack)| pack)
}

/// The pack the form never offers: the flat test pack stays for the samples and the tests (§11.8).
const TEST_PACK: &str = "flat";

/// The tolerance within which a typed figure is the cited default again, as `set_assumptions` takes it (§9.2).
const SAME: f64 = 1e-12;

/// The four steps, in order, each under its own heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// The household's name, country, region, currency and start.
    Household,
    /// One or two people.
    People,
    /// Dependants, if any.
    Dependants,
    /// The first plan.
    Plan,
}

impl Step {
    /// Every step, in order.
    pub const ALL: [Step; 4] = [Step::Household, Step::People, Step::Dependants, Step::Plan];

    /// Its place, from 0.
    pub fn index(self) -> usize {
        match self {
            Step::Household => 0,
            Step::People => 1,
            Step::Dependants => 2,
            Step::Plan => 3,
        }
    }

    /// Its name.
    pub fn title(self) -> &'static str {
        match self {
            Step::Household => tr("The household"),
            Step::People => tr("People"),
            Step::Dependants => tr("Dependants"),
            Step::Plan => tr("The first plan"),
        }
    }

    /// Its heading: where it is among the steps, and its name.
    pub fn heading(self) -> String {
        trf(
            "Step {n} of {count}: {step}",
            &[("n", &(self.index() + 1).to_string()), ("count", &Step::ALL.len().to_string()), ("step", self.title())],
        )
    }

    /// The step after it.
    pub fn next(self) -> Option<Step> {
        Step::ALL.get(self.index() + 1).copied()
    }

    /// The step before it.
    pub fn back(self) -> Option<Step> {
        self.index().checked_sub(1).and_then(|i| Step::ALL.get(i).copied())
    }

    /// The step whose input the path `path` names.
    pub fn of(path: &str) -> Step {
        if path.starts_with("people") {
            Step::People
        } else if path.starts_with("dependants") {
            Step::Dependants
        } else if path.starts_with("scenario") {
            Step::Plan
        } else {
            Step::Household
        }
    }
}

/// A source a pack cites for a default, as `describe_pack` gives it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SourceRef {
    /// Its id in the pack's rules document.
    pub id: String,
    /// What it is.
    pub title: String,
    /// The figures year the default is taken from.
    pub figures_year: i32,
}

/// A cited default: the value, and its source.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Cited {
    /// The value, sent back exactly as given.
    pub value: f64,
    /// Its source.
    pub source: SourceRef,
}

/// The pack's default assumptions, each absent where it has none.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Defaults {
    /// Inflation.
    #[serde(default)]
    pub inflation: Option<Cited>,
    /// Each tier's mean return, by the tier's name.
    #[serde(default)]
    pub returns: BTreeMap<String, Cited>,
    /// Each tier's volatility, by the tier's name.
    #[serde(default)]
    pub volatility: BTreeMap<String, Cited>,
    /// One correlation for every pair of tiers.
    #[serde(default)]
    pub correlation: Option<Cited>,
    /// The share of a couple's spending that continues after the first death.
    #[serde(default)]
    pub survivor_expense_factor: Option<Cited>,
    /// `Arithmetic` when a cited return is present.
    #[serde(default)]
    pub deterministic_rate: Option<String>,
}

impl Defaults {
    /// The default of `assumption`, if the pack has one.
    pub fn of(&self, assumption: Assumption) -> Option<&Cited> {
        match assumption {
            Assumption::Inflation => self.inflation.as_ref(),
            Assumption::Return(tier) => self.returns.get(tier.name()),
            Assumption::Volatility(tier) => self.volatility.get(tier.name()),
            Assumption::Correlation => self.correlation.as_ref(),
            Assumption::SurvivorExpenseFactor => self.survivor_expense_factor.as_ref(),
        }
    }
}

/// The assumptions the form asks for: every one but the survivor share, which it leaves to the pack's default (#431).
pub fn asked() -> impl Iterator<Item = Assumption> {
    Assumption::all().filter(|a| *a != Assumption::SurvivorExpenseFactor)
}

/// One of the pack's regions.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RegionItem {
    /// Its code.
    pub id: String,
    /// Its name, as a translation key.
    pub label_key: String,
}

/// The life expectancy default for one year of birth.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LifeDefault {
    /// The age.
    pub age: u8,
    /// Its source.
    pub source: SourceRef,
}

/// `describe_pack`'s answer for one year of birth.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct LifeRow {
    birth_year: i32,
    default: Option<LifeDefault>,
}

/// `describe_pack`: what a form needs to know of a pack before any household exists.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Described {
    /// The pack's id.
    pub pack: String,
    /// The year the defaults are taken from.
    pub figures_year: Option<i32>,
    /// Its regions; empty when it has none.
    pub regions: Vec<RegionItem>,
    /// Its own currency.
    pub currency: String,
    /// The facts it keeps about each person.
    pub person_fields: FieldSet,
    /// The decisions it keeps on a scenario.
    pub scenario_fields: FieldSet,
    /// Its cited default assumptions.
    pub defaults: Defaults,
    #[serde(default)]
    life_expectancy: Vec<LifeRow>,
}

impl Figures for CreateForm {
    fn figure(&self, assumption: Assumption) -> Figure {
        CreateForm::figure(self, assumption)
    }

    fn default_of(&self, assumption: Assumption) -> Option<&Cited> {
        CreateForm::default_of(self, assumption)
    }

    fn value(&self, assumption: Assumption) -> Option<f64> {
        CreateForm::value(self, assumption)
    }
}

/// The `about` operation, read for the packs this build has.
#[derive(Deserialize)]
struct About {
    packs: Vec<PackId>,
}

#[derive(Deserialize)]
struct PackId {
    id: String,
}

/// Where an assumption's figure stands on the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Figure {
    /// The pack's cited default, unchanged.
    Cited,
    /// The user's own figure.
    Entered(f64),
    /// Left empty: not entered.
    NotEntered,
}

/// Where a plan's assumptions stand, as a form shows them beside their fields: the Create form's draft, or a plan's
/// saved assumptions on Plans (#433). The shared assumption fields and their summary line read them through this, so
/// the two say the same things in the same words.
pub trait Figures {
    /// Where `assumption`'s figure stands.
    fn figure(&self, assumption: Assumption) -> Figure;
    /// The pack's cited default of `assumption`, if it has one.
    fn default_of(&self, assumption: Assumption) -> Option<&Cited>;
    /// The value `assumption` has: the cited figure's, the user's own, or none.
    fn value(&self, assumption: Assumption) -> Option<f64>;
    /// The id of the source a cited figure is cited from.
    fn cited_id(&self, assumption: Assumption) -> Option<String> {
        self.default_of(assumption).map(|c| c.source.id.clone())
    }
    /// Whether the correlation is a value for each pair, which no one field shows.
    fn pairs(&self) -> bool {
        false
    }
}

/// How a dependant is related to the household: labels only (docs/07 §5.8). It is sent as the household stores it, by
/// its variant's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Relationship {
    /// A child.
    Child,
    /// A parent.
    Parent,
    /// Anyone else.
    Other,
}

impl Relationship {
    /// Every relationship, in the order the form offers them.
    pub const ALL: [Relationship; 3] = [Relationship::Child, Relationship::Parent, Relationship::Other];

    /// Its name.
    pub fn label(self) -> &'static str {
        match self {
            Relationship::Child => tr("Child"),
            Relationship::Parent => tr("Parent"),
            Relationship::Other => tr("Other"),
        }
    }
}

/// A person as typed so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersonDraft {
    /// Their name.
    pub name: String,
    /// Their date of birth.
    pub birth: Option<Birth>,
    /// The pack's facts about them.
    pub pack: Map<String, Value>,
    /// The month they retire in the first plan: no default (§11.8, R17).
    pub retirement: Option<Month>,
    /// The life expectancy age typed; `None` uses the default for their year of birth.
    pub life_expectancy: Option<u8>,
}

/// A dependant as typed so far.
#[derive(Clone, Debug, PartialEq)]
pub struct DependantDraft {
    /// Their name.
    pub name: String,
    /// Their date of birth.
    pub birth: Option<Birth>,
    /// How they are related to the household.
    pub relationship: Relationship,
}

/// Everything typed so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// The household's name.
    pub name: String,
    /// Its pack.
    pub pack: String,
    /// Its region, where the pack has regions.
    pub region: Option<String>,
    /// Its currency's ISO 4217 code.
    pub currency: String,
    /// The month the plan starts from.
    pub as_of: Month,
    /// One or two people.
    pub people: Vec<PersonDraft>,
    /// Its dependants.
    pub dependants: Vec<DependantDraft>,
    /// The first plan's name.
    pub plan_name: String,
    /// The pack's decisions on the plan.
    pub scenario_pack: Map<String, Value>,
    /// Each assumption's figure, by its path (`inflation`, `returns.moderate`, …).
    pub figures: BTreeMap<String, Figure>,
}

/// What the user does on the form.
#[derive(Clone, Debug, PartialEq)]
pub enum CreateIntent {
    /// Names the household.
    SetName(String),
    /// Chooses the country (the pack).
    SetPack(String),
    /// Chooses the region.
    SetRegion(Option<String>),
    /// Types the currency's code.
    SetCurrency(String),
    /// Picks the month the plan starts from.
    SetAsOf(Month),
    /// Adds the second person.
    AddPerson,
    /// Removes the person at the index.
    RemovePerson(usize),
    /// Names the person at the index.
    SetPersonName(usize, String),
    /// Sets the date of birth of the person at the index.
    SetBirth(usize, Birth),
    /// Sets one of the pack's facts about the person at the index; `null` empties it.
    SetPersonPack(usize, String, Value),
    /// Adds a dependant.
    AddDependant,
    /// Removes the dependant at the index.
    RemoveDependant(usize),
    /// Names the dependant at the index.
    SetDependantName(usize, String),
    /// Sets the date of birth of the dependant at the index.
    SetDependantBirth(usize, Birth),
    /// Sets how the dependant at the index is related.
    SetRelationship(usize, Relationship),
    /// Names the first plan.
    SetPlanName(String),
    /// Sets the retirement month of the person at the index.
    SetRetirement(usize, Month),
    /// Sets the life expectancy age of the person at the index; `None` goes back to the default.
    SetLifeExpectancy(usize, Option<u8>),
    /// Sets one of the pack's decisions on the plan; `null` empties it.
    SetScenarioPack(String, Value),
    /// Sets an assumption's figure; `None` leaves it not entered.
    SetFigure(Assumption, Option<f64>),
    /// Shows a step.
    Show(Step),
}

/// The form's state: the packs it offers, what the chosen pack is, the draft, the step shown, and the problems found.
pub struct CreateForm {
    packs: Vec<String>,
    described: Result<Described, String>,
    draft: Draft,
    /// The draft as the form opened, with the pack chosen: what [`CreateForm::typed`] compares with.
    opened: Draft,
    step: Step,
    /// The life expectancy default of each person, by index: `None` while their year of birth is not known.
    life: Vec<Option<Option<LifeDefault>>>,
    /// The problems with inputs, by the input's path, in words.
    errors: BTreeMap<String, String>,
    /// The problems not about one input, in words.
    other: Vec<String>,
    /// Moves on with each refusal.
    revision: u64,
    /// What is to be announced.
    said: Vec<String>,
    /// The month the form opened in: where the plan's start begins.
    this_month: Month,
}

impl CreateForm {
    /// A new form over the packs this build offers for creation (#164), the country of the Settings region chosen when
    /// the build offers it, everything else empty or at the pack's cited defaults.
    pub fn open(session: &Session) -> CreateForm {
        CreateForm::open_on(session, None)
    }

    /// [`CreateForm::open`], the plan starting in the month of `today`: the window's today (`RootEnv::today`), which
    /// its calendars open on, so a picture and a test don't depend on when they run (#470). Without it, this month on
    /// the system's clock.
    pub fn open_on(session: &Session, today: Option<CalendarDate>) -> CreateForm {
        let packs: Vec<String> = retirecraft_ops::call(session, app::ABOUT, Value::Null)
            .and_then(read::<About>)
            .map(|about| about.packs.into_iter().map(|p| p.id).collect())
            .unwrap_or_default();
        let packs: Vec<String> = packs.into_iter().filter(|id| id != TEST_PACK && crate::packs::offered(id)).collect();
        // The pack of the Settings region's country where the build offers it, else the first offered.
        let country = region().numbers.rsplit(['-', '_']).next().unwrap_or_default().to_ascii_uppercase();
        let pack = pack_for_country(&country)
            .filter(|p| packs.iter().any(|id| id == p))
            .map(str::to_owned)
            .or_else(|| packs.first().cloned())
            .unwrap_or_default();
        // Else this month on the system's clock, as craft-i18n reads it (its calendar is chrono's).
        let today = today.unwrap_or_else(|| DateTime::from_system(SystemTime::now(), TimeZone::Local).date);
        let this_month = Month { year: i32::try_from(today.year).unwrap_or(i32::MAX), month: u32::from(today.month) };
        let draft = Draft {
            name: String::new(),
            pack: String::new(),
            region: None,
            currency: String::new(),
            as_of: this_month,
            people: vec![PersonDraft::default()],
            dependants: Vec::new(),
            plan_name: tr("My plan").to_owned(),
            scenario_pack: Map::new(),
            figures: BTreeMap::new(),
        };
        let mut form = CreateForm {
            packs,
            described: Err(tr("This build offers no country a household can be created in.").to_owned()),
            opened: draft.clone(),
            draft,
            step: Step::Household,
            life: vec![None],
            errors: BTreeMap::new(),
            other: Vec::new(),
            revision: 0,
            said: Vec::new(),
            this_month,
        };
        if !pack.is_empty() {
            form.choose_pack(session, pack);
        }
        form.opened = form.draft.clone();
        form
    }

    /// Whether anything was typed or chosen since the form opened.
    pub fn typed(&self) -> bool {
        self.draft != self.opened
    }

    /// The packs offered, by id.
    pub fn packs(&self) -> &[String] {
        &self.packs
    }

    /// What the chosen pack is, or why it could not be read.
    pub fn described(&self) -> Result<&Described, &str> {
        self.described.as_ref().map_err(String::as_str)
    }

    /// Everything typed so far.
    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    /// The step shown.
    pub fn step(&self) -> Step {
        self.step
    }

    /// The problem with the input at `path`, in words.
    pub fn error(&self, path: &str) -> Option<&String> {
        self.errors.get(path)
    }

    /// Every problem with an input, by its path.
    pub fn errors(&self) -> &BTreeMap<String, String> {
        &self.errors
    }

    /// The problems not about one input.
    pub fn other_problems(&self) -> &[String] {
        &self.other
    }

    /// Moves on with each refusal, so the view shows its problems beside their inputs once.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What is to be announced since this was last called.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The life expectancy default of the person at `index`: `None` while their year of birth is not known,
    /// `Some(None)` where the pack has none for it.
    pub fn life_default(&self, index: usize) -> Option<Option<&LifeDefault>> {
        self.life.get(index).and_then(|l| l.as_ref()).map(Option::as_ref)
    }

    /// The cited default of `assumption`, if the pack has one.
    pub fn default_of(&self, assumption: Assumption) -> Option<&Cited> {
        self.described.as_ref().ok().and_then(|d| d.defaults.of(assumption))
    }

    /// Where `assumption`'s figure stands.
    pub fn figure(&self, assumption: Assumption) -> Figure {
        self.draft.figures.get(&assumption.path()).copied().unwrap_or(Figure::NotEntered)
    }

    /// The value `assumption` has on the form: the default's, the user's own, or none.
    pub fn value(&self, assumption: Assumption) -> Option<f64> {
        match self.figure(assumption) {
            Figure::Cited => self.default_of(assumption).map(|d| d.value),
            Figure::Entered(v) => Some(v),
            Figure::NotEntered => None,
        }
    }

    /// Whether the household's advanced questions hold a value of the user's own (#432): a currency other than the
    /// pack's, or a start other than the month the form opened in.
    pub fn household_changed(&self) -> bool {
        let currency = self.described.as_ref().map(|d| d.currency.as_str()).unwrap_or_default();
        self.draft.currency != currency || self.draft.as_of != self.this_month
    }

    /// Whether an assumption stands other than where it started (#432): a figure of the user's own, or a cited one
    /// emptied.
    pub fn assumptions_changed(&self) -> bool {
        asked().any(|a| {
            let start = if self.default_of(a).is_some() { Figure::Cited } else { Figure::NotEntered };
            self.figure(a) != start
        })
    }

    /// Whether an assumption not entered keeps the plan from being projected at all, as the Create form's last step
    /// says outside its fold (§11.8, #451, AGENTS rule 15): inflation, or a couple's survivor share where the pack
    /// publishes none (#431).
    pub fn unprojectable(&self) -> bool {
        let survivor = self.draft.people.len() == 2 && self.default_of(Assumption::SurvivorExpenseFactor).is_none();
        survivor || self.figure(Assumption::Inflation) == Figure::NotEntered
    }

    /// The life expectancy age of the person at `index` that will be sent: typed, else the default.
    pub fn life_expectancy(&self, index: usize) -> Option<u8> {
        let person = self.draft.people.get(index)?;
        person.life_expectancy.or_else(|| self.life_default(index).flatten().map(|d| d.age))
    }

    /// Carries out what the user did. An edit clears the problem found with the input it changes.
    pub fn apply(&mut self, session: &Session, intent: CreateIntent) {
        let d = &mut self.draft;
        let path = match intent {
            CreateIntent::SetName(name) => {
                d.name = name;
                "name".to_owned()
            }
            CreateIntent::SetPack(pack) => {
                if pack != d.pack {
                    self.choose_pack(session, pack);
                }
                "pack".to_owned()
            }
            CreateIntent::SetRegion(region) => {
                d.region = region;
                "region".to_owned()
            }
            CreateIntent::SetCurrency(code) => {
                d.currency = code.trim().to_ascii_uppercase();
                "currency".to_owned()
            }
            CreateIntent::SetAsOf(month) => {
                d.as_of = month;
                "as_of".to_owned()
            }
            CreateIntent::AddPerson => {
                if d.people.len() < 2 {
                    d.people.push(PersonDraft::default());
                    self.life.push(None);
                }
                "people".to_owned()
            }
            CreateIntent::RemovePerson(i) => {
                if d.people.len() > 1 && i < d.people.len() {
                    d.people.remove(i);
                    if i < self.life.len() {
                        self.life.remove(i);
                    }
                    // The problems found with the people that moved are no longer theirs.
                    self.errors.retain(|path, _| !path.starts_with("people") && !path.starts_with("scenario.people"));
                }
                "people".to_owned()
            }
            CreateIntent::SetPersonName(i, name) => {
                if let Some(p) = d.people.get_mut(i) {
                    p.name = name;
                }
                format!("people[{i}].name")
            }
            CreateIntent::SetBirth(i, birth) => {
                if let Some(p) = d.people.get_mut(i) {
                    p.birth = Some(birth);
                }
                self.read_life(session);
                format!("people[{i}].birth")
            }
            CreateIntent::SetPersonPack(i, name, value) => {
                if let Some(p) = d.people.get_mut(i) {
                    set_or_remove(&mut p.pack, &name, value);
                }
                format!("people[{i}].pack.{name}")
            }
            CreateIntent::AddDependant => {
                d.dependants.push(DependantDraft {
                    name: String::new(),
                    birth: None,
                    relationship: Relationship::Child,
                });
                "dependants".to_owned()
            }
            CreateIntent::RemoveDependant(i) => {
                if i < d.dependants.len() {
                    d.dependants.remove(i);
                    self.errors.retain(|path, _| !path.starts_with("dependants"));
                }
                "dependants".to_owned()
            }
            CreateIntent::SetDependantName(i, name) => {
                if let Some(x) = d.dependants.get_mut(i) {
                    x.name = name;
                }
                format!("dependants[{i}].name")
            }
            CreateIntent::SetDependantBirth(i, birth) => {
                if let Some(x) = d.dependants.get_mut(i) {
                    x.birth = Some(birth);
                }
                format!("dependants[{i}].birth")
            }
            CreateIntent::SetRelationship(i, relationship) => {
                if let Some(x) = d.dependants.get_mut(i) {
                    x.relationship = relationship;
                }
                format!("dependants[{i}].relationship")
            }
            CreateIntent::SetPlanName(name) => {
                d.plan_name = name;
                "scenario.name".to_owned()
            }
            CreateIntent::SetRetirement(i, month) => {
                if let Some(p) = d.people.get_mut(i) {
                    p.retirement = Some(month);
                }
                format!("scenario.people[{i}].retirement")
            }
            CreateIntent::SetLifeExpectancy(i, age) => {
                if let Some(p) = d.people.get_mut(i) {
                    p.life_expectancy = age;
                }
                format!("scenario.people[{i}].life_expectancy_age")
            }
            CreateIntent::SetScenarioPack(name, value) => {
                set_or_remove(&mut d.scenario_pack, &name, value);
                format!("scenario.pack.{name}")
            }
            CreateIntent::SetFigure(assumption, value) => {
                let default = self.described.as_ref().ok().and_then(|x| x.defaults.of(assumption)).map(|c| c.value);
                // The default typed again is the cited figure again, not the user's own (§9.2 `set_assumptions`).
                let figure = match (value, default) {
                    (None, _) => Figure::NotEntered,
                    (Some(v), Some(cited)) if (v - cited).abs() <= SAME => Figure::Cited,
                    (Some(v), _) => Figure::Entered(v),
                };
                self.draft.figures.insert(assumption.path(), figure);
                format!("scenario.assumptions.{}", assumption.path())
            }
            CreateIntent::Show(step) => {
                self.step = step;
                return;
            }
        };
        self.errors.remove(&path);
    }

    /// Chooses `pack`: reads it, and starts its region, currency, facts, decisions and assumptions afresh, keeping the
    /// names and dates typed.
    fn choose_pack(&mut self, session: &Session, pack: String) {
        self.described = describe(session, &pack, &[]).map_err(|error| error_text(&error));
        self.draft.pack = pack;
        self.draft.region = None;
        self.draft.scenario_pack = Map::new();
        for person in &mut self.draft.people {
            person.pack = Map::new();
        }
        self.draft.figures = asked()
            .map(|a| {
                let figure = if self.default_of(a).is_some() { Figure::Cited } else { Figure::NotEntered };
                (a.path(), figure)
            })
            .collect();
        if let Ok(described) = &self.described {
            self.draft.currency = described.currency.clone();
        }
        self.read_life(session);
    }

    /// Reads the life expectancy default for each person whose date of birth is known.
    fn read_life(&mut self, session: &Session) {
        let years: Vec<i32> = self.draft.people.iter().filter_map(|p| p.birth.map(|b| b.year)).collect();
        let rows = if years.is_empty() || self.described.is_err() {
            Vec::new()
        } else {
            describe(session, &self.draft.pack, &years).map(|d| d.life_expectancy).unwrap_or_default()
        };
        self.life = self
            .draft
            .people
            .iter()
            .map(|p| {
                let year = p.birth.map(|b| b.year)?;
                rows.iter().find(|row| row.birth_year == year).map(|row| row.default.clone())
            })
            .collect();
    }

    /// The ids the people and dependants are given, in order: made from their names, each one free.
    pub fn ids(&self) -> (Vec<String>, Vec<String>) {
        let mut taken: Vec<String> = Vec::new();
        let next = |name: &str, taken: &mut Vec<String>| {
            let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
            let id = new_id(name, &refs);
            taken.push(id.clone());
            id
        };
        let people = self.draft.people.iter().map(|p| next(&p.name, &mut taken)).collect();
        let dependants = self.draft.dependants.iter().map(|x| next(&x.name, &mut taken)).collect();
        (people, dependants)
    }

    /// The `create_household` arguments for the draft; `None`, with each problem kept beside its input, when an input
    /// the call can't be made without is empty.
    pub fn request(&mut self) -> Option<Value> {
        let mut missing: BTreeMap<String, String> = BTreeMap::new();
        let mut need = |path: String, why: &str| {
            missing.insert(path, why.to_owned());
        };
        let d = &self.draft;
        let described = match &self.described {
            Ok(described) => described,
            Err(why) => {
                self.other = vec![why.clone()];
                return None;
            }
        };
        if d.name.trim().is_empty() {
            need("name".to_owned(), tr("Give the household a name."));
        }
        if !described.regions.is_empty() && d.region.is_none() {
            need("region".to_owned(), tr("Choose the region."));
        }
        if d.currency.len() != 3 || !d.currency.chars().all(|c| c.is_ascii_alphabetic()) {
            need("currency".to_owned(), tr("Type the currency's three-letter code, such as GBP."));
        }
        for (i, p) in d.people.iter().enumerate() {
            if p.name.trim().is_empty() {
                need(format!("people[{i}].name"), tr("Give the person a name."));
            }
            if p.birth.is_none() {
                need(format!("people[{i}].birth"), tr("Type the date of birth."));
            }
            let pack = Value::Object(p.pack.clone());
            for field in &described.person_fields.fields {
                if !missing_required(&FieldSet { fields: vec![field.clone()] }, &pack).is_empty() {
                    need(format!("people[{i}].pack.{}", field.name), tr("This needs a value."));
                }
            }
            if p.retirement.is_none() {
                need(
                    format!("scenario.people[{i}].retirement"),
                    tr("Type the month they retire in this plan. No month is suggested."),
                );
            }
            if self.life_expectancy(i).is_none() {
                need(format!("scenario.people[{i}].life_expectancy_age"), tr("Type the age the plan assumes."));
            }
        }
        for (i, x) in d.dependants.iter().enumerate() {
            if x.name.trim().is_empty() {
                need(format!("dependants[{i}].name"), tr("Give the dependant a name."));
            }
            if x.birth.is_none() {
                need(format!("dependants[{i}].birth"), tr("Type the date of birth."));
            }
        }
        if d.plan_name.trim().is_empty() {
            need("scenario.name".to_owned(), tr("Give the plan a name."));
        }
        let plan_pack = Value::Object(d.scenario_pack.clone());
        for field in &described.scenario_fields.fields {
            let one = FieldSet { fields: vec![field.clone()] };
            if !missing_required(&one, &plan_pack).is_empty() {
                need(format!("scenario.pack.{}", field.name), tr("This needs a value."));
            }
        }
        if !missing.is_empty() {
            self.errors = missing;
            self.other.clear();
            return None;
        }
        let (person_ids, dependant_ids) = self.ids();
        let d = &self.draft;
        let people: Vec<Value> = d
            .people
            .iter()
            .zip(&person_ids)
            .map(|(p, id)| json!({ "id": id, "name": p.name.trim(), "birth": p.birth, "pack": p.pack }))
            .collect();
        let dependants: Vec<Value> = d
            .dependants
            .iter()
            .zip(&dependant_ids)
            .map(|(x, id)| {
                json!({
                    "id": id, "name": x.name.trim(), "birth": x.birth,
                    "relationship": x.relationship, "pack": {},
                })
            })
            .collect();
        let policies: Map<String, Value> = d
            .people
            .iter()
            .enumerate()
            .zip(&person_ids)
            .map(|((i, p), id)| {
                (id.clone(), json!({ "retirement": p.retirement, "life_expectancy_age": self.life_expectancy(i) }))
            })
            .collect();
        // No survivor share: a couple's plan starts at the pack's cited share, or not entered (#431).
        let scenario = json!({
            "name": d.plan_name.trim(),
            "people": policies,
            "pack": d.scenario_pack,
            "assumptions": self.assumptions(described),
        });
        let mut args = json!({
            "name": d.name.trim(),
            "pack": d.pack,
            "currency": d.currency,
            "as_of": d.as_of,
            "people": people,
            "dependants": dependants,
            "scenario": scenario,
        });
        if let (Some(region), Some(map)) = (&d.region, args.as_object_mut()) {
            map.insert("region".to_owned(), json!(region));
        }
        Some(args)
    }

    /// The plan's assumptions as `create_household` takes them, each with its source: a default left as it is goes as
    /// `Cited` with the value and source `describe_pack` gave, unchanged.
    fn assumptions(&self, described: &Described) -> Value {
        let source = |a: Assumption| match (self.figure(a), described.defaults.of(a)) {
            (Figure::Cited, Some(cited)) => json!({ "Cited": {
                "pack": described.pack, "source": cited.source.id, "figures_year": cited.source.figures_year,
            }}),
            (Figure::Entered(_), _) => json!("Entered"),
            _ => json!("NotEntered"),
        };
        let tiers = |of: fn(Tier) -> Assumption, value: bool| -> Value {
            Tier::ALL
                .iter()
                .map(|t| {
                    let a = of(*t);
                    (t.name().to_owned(), if value { json!(self.value(a)) } else { source(a) })
                })
                .collect::<Map<String, Value>>()
                .into()
        };
        json!({
            "inflation": self.value(Assumption::Inflation),
            "returns": tiers(Assumption::Return, true),
            "volatility": tiers(Assumption::Volatility, true),
            "correlation": self.value(Assumption::Correlation).map(|v| json!({ "Uniform": v })),
            "sources": {
                "inflation": source(Assumption::Inflation),
                "returns": tiers(Assumption::Return, false),
                "volatility": tiers(Assumption::Volatility, false),
                "correlation": source(Assumption::Correlation),
            },
        })
    }

    /// Creates the household and its first plan through `create_household`, in one call, and opens it on Income
    /// (§11.8). `true` when it was created. A refusal keeps everything typed, shows each problem beside its input, and
    /// moves to the first step that has one.
    pub fn create(&mut self, shell: &mut ShellModel) -> bool {
        self.errors.clear();
        self.other.clear();
        if shell.what_if() {
            self.other.push(
                tr("A household can't be created in what-if mode. Keep or discard the what-if edits first.").to_owned(),
            );
            self.refused();
            return false;
        }
        let Some(args) = self.request() else {
            self.refused();
            return false;
        };
        match shell.create_household(args) {
            Ok(_) => true,
            Err(error) => {
                self.take_error(&error);
                self.refused();
                false
            }
        }
    }

    /// Keeps each problem of `error` beside the input it names, or with the form's other problems.
    fn take_error(&mut self, error: &OpError) {
        let (people, _) = self.ids();
        let field = match error.code() {
            "unknown_currency" => Some("currency"),
            "unknown_region" => Some("region"),
            "unknown_pack" | "pack_refused" => Some("pack"),
            _ => None,
        };
        if let Some(path) = field {
            self.errors.insert(path.to_owned(), error_text(error));
            return;
        }
        if error.issues().is_empty() {
            self.other.push(error_text(error));
            return;
        }
        let fields = self.paths();
        for issue in error.issues() {
            let path = self.form_path(&issue.path, &people);
            let words = issue_text(&issue.code, &issue.message);
            if fields.contains(&path) {
                let said = match self.errors.remove(&path) {
                    Some(before) => format!("{before} {words}"),
                    None => words,
                };
                self.errors.insert(path, said);
            } else if issue.path.is_empty() {
                self.other.push(words);
            } else {
                self.other.push(trf("{path}: {problem}", &[("path", &issue.path), ("problem", &words)]));
            }
        }
    }

    /// The path of the form's input that an issue's path `path` names: a person by their index rather than their id,
    /// an assumption's source as the assumption, a person's pack facts as the form holds them.
    fn form_path(&self, path: &str, people: &[String]) -> String {
        let path = path.replacen("scenario.assumptions.sources.", "scenario.assumptions.", 1);
        if let Some(rest) = path.strip_prefix("scenario.people.") {
            let (id, tail) = rest.split_once('.').unwrap_or((rest, "retirement"));
            if let Some(i) = people.iter().position(|p| p == id) {
                return format!("scenario.people[{i}].{tail}");
            }
        }
        if path.starts_with("people[")
            && let Some((person, rest)) = path.split_once("].person.")
        {
            return format!("{person}].{rest}");
        }
        match path.as_str() {
            "jurisdiction.region" => "region".to_owned(),
            "jurisdiction.pack" => "pack".to_owned(),
            _ => path,
        }
    }

    /// The paths of the form's inputs. A pack field the form does not ask is not one (§11.3, #428, #432), so a problem
    /// with it is said with the form's other problems rather than beside a field the form does not show.
    pub fn paths(&self) -> Vec<String> {
        let mut paths: Vec<String> =
            ["name", "pack", "region", "currency", "as_of", "scenario.name"].iter().map(|p| (*p).to_owned()).collect();
        let fields = |set: &FieldSet| create_fields(set).fields.into_iter().map(|f| f.name).collect::<Vec<_>>();
        let (person_fields, plan_fields) = match &self.described {
            Ok(d) => (fields(&d.person_fields), fields(&d.scenario_fields)),
            Err(_) => (Vec::new(), Vec::new()),
        };
        for i in 0..self.draft.people.len() {
            paths.push(format!("people[{i}].name"));
            paths.push(format!("people[{i}].birth"));
            paths.extend(person_fields.iter().map(|f| format!("people[{i}].pack.{f}")));
            paths.push(format!("scenario.people[{i}].retirement"));
            paths.push(format!("scenario.people[{i}].life_expectancy_age"));
        }
        for i in 0..self.draft.dependants.len() {
            paths.push(format!("dependants[{i}].name"));
            paths.push(format!("dependants[{i}].birth"));
            paths.push(format!("dependants[{i}].relationship"));
        }
        paths.extend(plan_fields.iter().map(|f| format!("scenario.pack.{f}")));
        paths.extend(asked().map(|a| format!("scenario.assumptions.{}", a.path())));
        paths
    }

    /// After a refusal: moves to the first step with a problem and says what happened.
    fn refused(&mut self) {
        self.revision += 1;
        if let Some(step) = self.errors.keys().map(|path| Step::of(path)).min() {
            self.step = step;
        }
        let count = self.errors.len() + self.other.len();
        self.said.push(trf(
            "The household was not created: {count} to put right, each said beside its field. Now on {step}.",
            &[("count", &count.to_string()), ("step", &self.step.heading())],
        ));
    }
}

/// `describe_pack` for `pack`, with the life expectancy default for each of `years`.
pub(crate) fn describe(session: &Session, pack: &str, years: &[i32]) -> Result<Described, OpError> {
    let args = if years.is_empty() { json!({ "pack": pack }) } else { json!({ "pack": pack, "birth_years": years }) };
    retirecraft_ops::call(session, describe::DESCRIBE_PACK, args).and_then(read::<Described>)
}

/// Sets `name` to `value` in `map`, or removes it when `value` is `null`.
fn set_or_remove(map: &mut Map<String, Value>, name: &str, value: Value) {
    if value.is_null() {
        map.remove(name);
    } else {
        map.insert(name.to_owned(), value);
    }
}

/// A problem an operation found with an input, in words, with its code; a code with no sentence here says its English
/// message (rule 16).
pub fn issue_text(code: &str, message: &str) -> String {
    // A pack prefixes its own codes (`<pack>.<code>`).
    let bare = code.rsplit('.').next().unwrap_or(code);
    let said = match bare {
        "missing_field" => tr("This needs a value.").to_owned(),
        "field_not_applicable" => tr("This does not apply with the other answers given: leave it empty.").to_owned(),
        "assumption_source_mismatch" => tr(
            "This figure is not the published default it was marked with, so it was not taken as that source's. Type it again.",
        )
        .to_owned(),
        "retirement_before_birth" => tr("The retirement month is before the date of birth.").to_owned(),
        "date_invalid" => tr("This is not a date on the calendar.").to_owned(),
        "month_invalid" => tr("This is not a month on the calendar.").to_owned(),
        "marriage_allowance_needs_a_couple" => {
            tr("This applies to a couple only: add a second person, or leave it empty.").to_owned()
        }
        "marriage_allowance_unknown_person" | "unknown_person" => {
            tr("This names no one in the household: choose one of the people.").to_owned()
        }
        _ => tr_text(message),
    };
    trf("{message} ({code})", &[("message", &said), ("code", code)])
}
