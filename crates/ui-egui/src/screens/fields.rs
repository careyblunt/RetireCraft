//! Controls the screens share (docs/07 §11.3, §11.4, §11.7 C5, C6, C9): fields that commit on Enter or focus loss and
//! keep what is typed between frames, a form built from a pack's field schema, a chart of series with its readout,
//! summary and "show as table" view.
//!
//! Every control here takes its visible label as its accessible name, so a screen reader hears what is shown. Later
//! screens are meant to reuse these rather than write their own.

pub use super::chart_parts::ChartParts;
use super::chart_parts::Overline;
pub use super::chart_view::{ChartControls, ChartRange, ChartView};
use super::chart_view::{Shown, controls_row};
use super::common::{DatedRow, Names, PendingRemoval, Reading, Replayed, boundary_words};
use super::data::{Boundary, CmpOp, Condition, EventEdge, FieldSet, FieldSpec, FieldType, FieldValue, PersonRow, Who};
use super::event_fields::Anchors;
use crate::chart::{TableData, TableOptions, table};
use crate::flat::{self, flat};
use crate::format::{date_text, money, money_typed, rate};
use crate::i18n::{region, tr, tr_text, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::i18n::Region;
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{PromptChoice, StandardPrompt};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::{Field, FieldGroup, Help};
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::pickers::{DatePrecision, PickedDate, Select};
use craft::ui::primitives::ContentPainterCx;
use craft::ui::runtime::env::{Env, Label};
use craft::ui::sections::Section;
use craft::ui::text::{NumberField, TextField};
use craft::ui::value_drag::Slider;
use retirecraft_charts::timeline::{Entry as TimelineEntry, Item as TimelineItem, Row as TimelineRow};
use retirecraft_charts::{ChartStyle, Line, PlotLayout, Series, StackedBar, Timeline};
use retirecraft_money::Style;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The precision a month field offers.
const MONTH: &[DatePrecision] = &[DatePrecision::Month];
/// The precision a date field offers.
const DAY: &[DatePrecision] = &[DatePrecision::Day];

/// What the fields of a screen hold as typed, between frames, until the edit commits; and the chart state a screen's
/// view keeps. Cleared whenever the view model reads the household again or an edit is refused, so every field shows
/// the value in force.
#[derive(Default)]
pub struct Buffers {
    numbers: BTreeMap<String, Option<f64>>,
    texts: BTreeMap<String, String>,
    dates: BTreeMap<String, Option<PickedDate>>,
    /// The point each chart's readout is on.
    points: BTreeMap<String, f64>,
    /// The charts shown as tables.
    tables: BTreeSet<String>,
    /// What each chart's controls are set to, by the chart's key (#536): the view only.
    views: BTreeMap<String, ChartView>,
    /// Why a field's last typed value was not taken, by the field's key, until it is typed in again.
    alerts: BTreeMap<String, String>,
    /// The month field that is to take the focus once it is drawn, by its key.
    focus: Option<String>,
    /// The view model's revision the buffers were filled under.
    seen: u64,
    /// The keys of the money fields, whose text is written for a region.
    money: BTreeSet<String>,
    /// The region the money fields' text was written for.
    region: Option<Region>,
    /// Each "Advanced" fold of a pack form, by its key: whether it is open, and whether one of its fields held a value
    /// or an alert when it was last drawn.
    folds: BTreeMap<String, Fold>,
    /// Each chart's "About this chart" fold, by its key: whether it is open, and the warnings it said when last drawn.
    notes: BTreeMap<String, (bool, Vec<String>)>,
    /// The household's people, each as their id and name in household order, that a pack field naming a person offers
    /// (#434); `None` until the screen offers them.
    people: Option<Vec<(String, String)>>,
}

/// What a pack form's "Advanced" fold was when it was last drawn.
#[derive(Clone, Copy, Debug)]
struct Fold {
    /// It is open.
    open: bool,
    /// One of its fields held a value or an alert.
    held: bool,
    /// One of its fields held an alert.
    alerted: bool,
}

impl Buffers {
    /// Puts the focus on the month field drawn under `key` once it is drawn.
    pub fn focus_on(&mut self, key: &str) {
        self.focus = Some(key.to_owned());
    }

    /// Forgets the date a field holds, so it shows what it is given again.
    pub fn forget_date(&mut self, key: &str) {
        self.dates.remove(key);
        self.alerts.remove(key);
    }

    /// Gives the household's people, each as their id and name in household order, to the pack fields that name a
    /// person (`FieldType::Person`, #434): such a field offers them by name and stores the id chosen. A screen that
    /// draws a form with one calls this first; until it does, the field says it can't be changed there (rule 15).
    pub fn offer_people(&mut self, people: impl IntoIterator<Item = (String, String)>) {
        self.people = Some(people.into_iter().collect());
    }

    /// Clears what is typed when the view model's revision moved on: it read the household again, or refused an edit.
    pub fn sync(&mut self, revision: u64) {
        if revision != self.seen {
            self.numbers.clear();
            self.texts.clear();
            self.dates.clear();
            self.alerts.clear();
            self.seen = revision;
        }
    }

    /// Drops what is typed in the fields keyed under `prefix` (the key `prefix` and every `prefix/…`): for a form that
    /// closes or opens again, so it shows its draft, not what was typed into it before.
    pub fn forget(&mut self, prefix: &str) {
        let under = |key: &String| key == prefix || key.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'));
        self.numbers.retain(|key, _| !under(key));
        self.texts.retain(|key, _| !under(key));
        self.dates.retain(|key, _| !under(key));
        self.alerts.retain(|key, _| !under(key));
        self.folds.retain(|key, _| !under(key));
    }

    /// Drops what the field under `key` holds as typed, so it is filled again from the value in force, and keeps why
    /// its last typed value was not taken: that stays beside it until it is typed in again (C9).
    pub fn refill(&mut self, key: &str) {
        self.numbers.remove(key);
        self.texts.remove(key);
        self.dates.remove(key);
    }

    /// Drops what every field whose key `matches` holds as typed, and why its value was not taken: for fields that now
    /// stand for something else, such as the second person's after the first is removed.
    pub fn refill_where(&mut self, matches: impl Fn(&str) -> bool) {
        self.numbers.retain(|key, _| !matches(key));
        self.texts.retain(|key, _| !matches(key));
        self.dates.retain(|key, _| !matches(key));
        self.alerts.retain(|key, _| !matches(key));
        self.folds.retain(|key, _| !matches(key));
    }

    /// Drops what the money fields hold when the region in use is no longer the one their text was written for, so a
    /// field never shows one region's money and reads it with another's marks (`£10,001` read in de-DE as 10.001).
    fn follow_region(&mut self, now: &Region) {
        if self.region.as_ref() != Some(now) {
            for key in std::mem::take(&mut self.money) {
                self.texts.remove(&key);
                self.alerts.remove(&key);
            }
            self.region = Some(now.clone());
        }
    }

    /// Puts the readout of the chart under `key` on period `index`: for a screen whose own state picks the period, such
    /// as the year the Tax year inspector shows.
    pub fn set_point(&mut self, key: &str, index: usize) {
        self.points.insert(key.to_owned(), index as f64);
    }

    /// What the controls of the chart under `key` are set to (#536): every layer shown over the whole plan until they
    /// are changed.
    pub fn chart_view(&self, key: &str) -> ChartView {
        self.views.get(key).cloned().unwrap_or_default()
    }

    /// Keeps what the controls of the chart under `key` are set to.
    pub(super) fn set_chart_view(&mut self, key: &str, view: ChartView) {
        if view == ChartView::default() {
            self.views.remove(key);
        } else {
            self.views.insert(key.to_owned(), view);
        }
    }

    /// Says `why` beside the field under `key`, as a refusal of what was typed there, until a value is typed into it
    /// again: for a problem an operation found with a form's field, which keeps what was typed (C9).
    pub fn alert(&mut self, key: &str, why: String) {
        self.alerts.insert(key.to_owned(), why);
    }

    /// Drops why the field under `key` was last refused: for a refusal that another field's answer took away.
    pub fn unalert(&mut self, key: &str) {
        self.alerts.remove(key);
    }

    /// Why the field under `key` was last refused, until a value is typed into it again.
    pub fn alert_of(&self, key: &str) -> Option<&String> {
        self.alerts.get(key)
    }

    /// Lets the number field under `key` show its value in force again when it holds none: for a value that became
    /// known after the field was first drawn empty. A number it holds, typed or shown, is kept, and so is its alert.
    pub fn refill_empty_number(&mut self, key: &str) {
        if self.numbers.get(key).is_some_and(Option::is_none) {
            self.numbers.remove(key);
        }
    }
}

/// Refuses what was typed into the field under `key`: says `why` beside it until it is typed in again, and announces
/// it once, politely. The help line is only the field's description, which a screen reader does not read out once the
/// focus has moved on with Tab, so the refusal would go unheard (C9, #317).
fn refuse(ui: &Ui, buffers: &mut Buffers, key: &str, why: String) {
    pass::announce(ui.ctx(), || [why.as_str()]);
    buffers.alerts.insert(key.to_owned(), why);
}

/// A field labelled `label` with its help line: why the last typed value was not taken, when it was not, else `help`.
pub(crate) fn labelled(label: &str, alert: Option<&String>, help: Option<&str>) -> Field {
    let field = Field::new(label.to_owned());
    match (alert, help) {
        (Some(alert), _) => field.help(Help::Status(Tone::Bad, alert.clone().into())),
        (None, Some(help)) => field.help(Help::Text(help.to_owned().into())),
        (None, None) => field,
    }
}

/// A text field labelled `label`, showing `current` until typed in; the text when an edit commits.
pub fn text_field(ui: &mut Ui, label: &str, buffers: &mut Buffers, key: &str, current: &str) -> Option<String> {
    text_field_at(ui, label, buffers, key, current).0
}

/// [`text_field`], with the id of the field drawn, so that the focus can be put on it: the first field of a form that
/// has just opened, for one (C9).
pub fn text_field_at(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: &str,
) -> (Option<String>, Option<Id>) {
    let text = buffers.texts.entry(key.to_owned()).or_insert_with(|| current.to_owned());
    let alert = buffers.alerts.get(key).cloned();
    let out = labelled(label, alert.as_ref(), None)
        .show(ui, |ui, _| TextField::new(label.to_owned(), Bind::bound(text)).show(ui));
    match out.inner {
        Some(o) => {
            let committed = o.events.committed().cloned();
            // A value typed in again is no longer the one a problem was found with.
            if committed.is_some() {
                buffers.alerts.remove(key);
            }
            (committed, Some(o.response.id))
        }
        None => (None, None),
    }
}

/// A text field that must not be left empty, such as an item's name: the trimmed text when an edit commits. Emptied,
/// it commits nothing and says beside the field that it needs a value, until typed in again.
pub fn required_text_field(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: &str,
) -> Option<String> {
    let text = buffers.texts.entry(key.to_owned()).or_insert_with(|| current.to_owned());
    let alert = buffers.alerts.get(key).cloned();
    let out = labelled(label, alert.as_ref(), None)
        .show(ui, |ui, _| TextField::new(label.to_owned(), Bind::bound(text)).show(ui));
    let committed = out.inner.and_then(|o| o.events.committed().cloned())?;
    let trimmed = committed.trim();
    if trimmed.is_empty() {
        refuse(ui, buffers, key, needs_value(label));
        return None;
    }
    buffers.alerts.remove(key);
    Some(trimmed.to_owned())
}

/// What a field left empty that needs a value says.
fn needs_value(label: &str) -> String {
    trf("{field} needs a value. Nothing was changed.", &[("field", label)])
}

/// How a number field shows its value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number<'a> {
    /// An amount of money in a currency.
    Money(&'a str),
    /// A share, kept as a fraction and shown as a percentage.
    Percent,
    /// A whole number, with a unit after it.
    Whole(Option<&'a str>),
    /// A number with a fraction and no unit, such as a correlation.
    Plain,
}

/// A number field: its label, which names it; the key its typing is kept under; the value in force; how it shows it;
/// the range, in stored units; and its help line.
#[derive(Clone, Copy, Debug)]
pub struct NumberInput<'a> {
    /// The label, which is also its accessible name.
    pub label: &'a str,
    /// The key what is typed is kept under.
    pub key: &'a str,
    /// The value in force.
    pub current: Option<f64>,
    /// How it shows the value.
    pub kind: Number<'a>,
    /// The lowest value allowed, in stored units.
    pub min: Option<f64>,
    /// The highest value allowed, in stored units.
    pub max: Option<f64>,
    /// A help line under it.
    pub help: Option<&'a str>,
    /// Whether it needs a value: emptied, it commits nothing and says so.
    pub required: bool,
    /// The field's accessible description, which a screen reader gives after its name and value.
    pub description: Option<&'a str>,
}

impl<'a> NumberInput<'a> {
    /// A field labelled `label`, kept under `key`, showing `current` as `kind`, with no range or help, that may be
    /// emptied.
    pub fn new(label: &'a str, key: &'a str, current: Option<f64>, kind: Number<'a>) -> Self {
        NumberInput { label, key, current, kind, min: None, max: None, help: None, required: false, description: None }
    }

    /// The field needs a value: emptied, it commits nothing and says so beside it.
    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The range, in stored units.
    #[must_use]
    pub fn range(mut self, min: Option<f64>, max: Option<f64>) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// The help line.
    #[must_use]
    pub fn help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    /// The accessible description (number fields only; a money field has none yet).
    #[must_use]
    pub fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }
}

/// A number field showing its value until typed in; the new value when an edit commits, `Some(None)` when a field that
/// may be empty was emptied.
///
/// A typed value outside the range, a fraction in a whole-number field, text the field reads only part of, and an
/// emptied field that needs a value commit nothing: the field says why beside it until it is typed in again, rather
/// than taking a value nobody typed.
pub fn number_field(ui: &mut Ui, buffers: &mut Buffers, input: NumberInput<'_>) -> Option<Option<f64>> {
    number_field_at(ui, buffers, input).0
}

/// [`number_field`], with the id of the field drawn, so that the focus can be put on it: after the control beside it
/// that had the focus is gone, for one (C9).
pub fn number_field_at(
    ui: &mut Ui,
    buffers: &mut Buffers,
    input: NumberInput<'_>,
) -> (Option<Option<f64>>, Option<Id>) {
    // The unit after the number, and whether it takes whole numbers only; money has a field of its own.
    let (unit, whole) = match input.kind {
        Number::Money(currency) => return money_field_at(ui, buffers, input, currency),
        Number::Percent => (Some(tr("%")), false),
        Number::Whole(unit) => (unit, true),
        Number::Plain => (None, false),
    };
    let NumberInput { label, key, current, kind, min, max, help, required, description } = input;
    let scale = if kind == Number::Percent { 100.0 } else { 1.0 };
    let shown = buffers.numbers.entry(key.to_owned()).or_insert_with(|| current.map(|v| v * scale));
    let low = min.map_or(f64::MIN, |v| v * scale);
    let high = max.map_or(f64::MAX, |v| v * scale);
    let alert = buffers.alerts.get(key).cloned();
    let field = labelled(label, alert.as_ref(), help);
    let out = field.show(ui, |ui, _| {
        let mut number = NumberField::new(label.to_owned(), Bind::bound(shown)).range(low..=high).whole_only(whole);
        if let Some(description) = description {
            number = number.description(description.to_owned());
        }
        match unit {
            Some(unit) => number.unit(unit.to_owned()).show(ui),
            None => number.show(ui),
        }
    });
    let Some(out) = out.inner else { return (None, None) };
    let id = Some(out.edit.response.id);
    let Some(committed) = out.edit.events.committed().copied() else { return (None, id) };
    let refused = if let Some(range) = &out.out_of_range {
        let plain = |v: f64| ((v * 1000.0).round() / 1000.0).to_string();
        if range.whole && range.typed.fract() != 0.0 {
            Some(trf("{field} takes whole numbers only. Nothing was changed.", &[("field", label)]))
        } else {
            let (low, high) = (range.range.start(), range.range.end());
            let limits = match (*low > f64::MIN, *high < f64::MAX) {
                (true, true) => trf("from {low} to {high}", &[("low", &plain(*low)), ("high", &plain(*high))]),
                (true, false) => trf("of at least {low}", &[("low", &plain(*low))]),
                (false, _) => trf("of at most {high}", &[("high", &plain(*high))]),
            };
            Some(trf(
                "{typed} is outside what {field} takes: type a value {limits}. Nothing was changed.",
                &[("typed", &plain(range.typed)), ("field", label), ("limits", &limits)],
            ))
        }
    } else if out.cut {
        Some(trf("{field} could not read all of what was typed. Nothing was changed.", &[("field", label)]))
    } else if required && committed.is_none() {
        Some(needs_value(label))
    } else {
        None
    };
    if let Some(refused) = refused {
        // The field shows the value in force again, beside why the typed one was not taken.
        buffers.numbers.insert(key.to_owned(), current.map(|v| v * scale));
        refuse(ui, buffers, key, refused);
        return (None, id);
    }
    buffers.alerts.remove(key);
    (Some(committed.map(|v| v / scale)), id)
}

/// A money field: the amount as the region writes money, symbol, grouping and decimal mark (C6), in the interface's
/// text face; what is typed is read with or without the symbol and the grouping, and rounded once, at entry (P8).
///
/// Text that is no amount, an amount outside the range and an emptied field that needs a value commit nothing: the
/// field shows the amount in force again and says why beside it, as [`number_field`] does.
fn money_field_at(
    ui: &mut Ui,
    buffers: &mut Buffers,
    input: NumberInput<'_>,
    currency: &str,
) -> (Option<Option<f64>>, Option<Id>) {
    let NumberInput { label, key, current, min, max, help, required, .. } = input;
    buffers.follow_region(&region());
    buffers.money.insert(key.to_owned());
    let written = |amount: Option<f64>| amount.map(|v| money(currency, v, Style::Entry)).unwrap_or_default();
    let text = buffers.texts.entry(key.to_owned()).or_insert_with(|| written(current));
    let alert = buffers.alerts.get(key).cloned();
    let out = labelled(label, alert.as_ref(), help)
        .show(ui, |ui, _| TextField::new(label.to_owned(), Bind::bound(text)).show(ui));
    let Some(out) = out.inner else { return (None, None) };
    let id = Some(out.response.id);
    let Some(typed) = out.events.committed().cloned() else { return (None, id) };
    let amount = if typed.trim().is_empty() { Ok(None) } else { money_typed(currency, &typed).map(Some).ok_or(()) };
    let refused = match amount {
        Err(()) => Some(trf(
            "{field} takes an amount of money, such as {example}. Nothing was changed.",
            &[("field", label), ("example", &money(currency, 12_500.0, Style::Entry))],
        )),
        Ok(None) if required => Some(needs_value(label)),
        Ok(Some(v)) if min.is_some_and(|low| v < low) || max.is_some_and(|high| v > high) => {
            let shown = |v: f64| money(currency, v, Style::Entry);
            let limits = match (min, max) {
                (Some(low), Some(high)) => trf("from {low} to {high}", &[("low", &shown(low)), ("high", &shown(high))]),
                (Some(low), None) => trf("of at least {low}", &[("low", &shown(low))]),
                (None, high) => trf("of at most {high}", &[("high", &high.map(shown).unwrap_or_default())]),
            };
            Some(trf(
                "{typed} is outside what {field} takes: type a value {limits}. Nothing was changed.",
                &[("typed", &shown(v)), ("field", label), ("limits", &limits)],
            ))
        }
        Ok(_) => None,
    };
    if let Some(refused) = refused {
        // The field shows the amount in force again, beside why the typed one was not taken.
        buffers.texts.insert(key.to_owned(), written(current));
        refuse(ui, buffers, key, refused);
        return (None, id);
    }
    let committed = amount.ok().flatten();
    // The field shows the amount as it was taken: rounded, and in the region's form.
    buffers.texts.insert(key.to_owned(), written(committed));
    buffers.alerts.remove(key);
    (Some(committed), id)
}

/// A month field labelled `label`, showing `current` until picked; the month when an edit commits.
pub fn month_field(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: Option<Month>,
) -> Option<Month> {
    let picked = date_field(ui, label, buffers, key, current.map(|m| (m.year, m.month, None)), MONTH)?;
    Some(Month { year: picked.0, month: picked.1 })
}

/// What a month field that can be emptied drew: the month typed when an edit commits, `Some(None)` when the field was
/// emptied, and the id of the field, so the focus can be put on it.
pub struct MonthDrawn {
    /// What the edit committed.
    pub committed: Option<Option<Month>>,
    /// The field's id.
    pub id: Option<Id>,
}

/// A month field labelled `label` that can be emptied: an emptied field commits `Some(None)`. `describe` is said with
/// its help, as its description. The field takes the focus once when [`Buffers::focus_on`] named `key`.
pub fn month_field_clearable(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: Option<Month>,
    describe: &str,
) -> MonthDrawn {
    let drawn = date_field_at(ui, label, buffers, key, current.map(|m| (m.year, m.month, None)), MONTH, describe);
    let id = drawn.1;
    if let Some(id) = id
        && buffers.focus.as_deref() == Some(key)
        && craft::ui::runtime::focus::request(ui.ctx(), craft::ui::runtime::focus::FocusTarget::Id(id))
    {
        buffers.focus = None;
    }
    let committed = drawn.0.map(|date| date.map(|(year, month, _)| Month { year, month }));
    MonthDrawn { committed, id }
}

/// A date field labelled `label`, showing `current` (year, month, day) until picked; the date when an edit commits.
pub fn day_field(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: Option<(i32, u32, u32)>,
) -> Option<(i32, u32, u32)> {
    let current = current.map(|(year, month, day)| (year, month, Some(day)));
    match date_field(ui, label, buffers, key, current, DAY)? {
        (year, month, Some(day)) => Some((year, month, day)),
        _ => None,
    }
}

/// A date field over `precisions`; the year, month and day when an edit commits.
fn date_field(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: Option<(i32, u32, Option<u32>)>,
    precisions: &'static [DatePrecision],
) -> Option<(i32, u32, Option<u32>)> {
    date_field_at(ui, label, buffers, key, current, precisions, "").0.flatten()
}

/// A date as year, month and, for a day, the day.
type DateParts = (i32, u32, Option<u32>);

/// [`date_field`] that says when the field was emptied (`Some(None)`) and gives the field's id; `describe` follows the
/// help in the description.
fn date_field_at(
    ui: &mut Ui,
    label: &str,
    buffers: &mut Buffers,
    key: &str,
    current: Option<(i32, u32, Option<u32>)>,
    precisions: &'static [DatePrecision],
    describe: &str,
) -> (Option<Option<DateParts>>, Option<Id>) {
    let picked = |(year, month, day): (i32, u32, Option<u32>)| {
        let month = u8::try_from(month).ok()?;
        Some(match day.and_then(|d| u8::try_from(d).ok()) {
            Some(day) => PickedDate::day(year, month, day),
            None => PickedDate::month(year, month),
        })
    };
    let value = buffers.dates.entry(key.to_owned()).or_insert_with(|| current.and_then(picked));
    let alert = buffers.alerts.get(key).cloned();
    // How to type it, under the field and in its accessible description (#470). A day is shown in the region's short
    // form and read in it or in ISO, so its tip gives both; a month only in ISO, until #425 (craft-libs CL-28).
    let tip = if precisions.contains(&DatePrecision::Day) {
        // A fixed day in the region's short date with the whole year. The picker itself still writes a day back with
        // the region's own year digits (two in en-US) until craft-libs writes four, and reads either.
        let example = date_text(1960, 9, 21);
        if example == "1960-09-21" {
            tr("Type it as YYYY-MM-DD, for example 1960-09-21").to_owned()
        } else {
            trf("Type it as {example} or as YYYY-MM-DD", &[("example", &example)])
        }
    } else {
        tr("Type it as YYYY-MM, for example 2035-09").to_owned()
    };
    let tip = if describe.is_empty() { tip } else { format!("{tip} {describe}") };
    let out = labelled(label, alert.as_ref(), Some(&tip)).show(ui, |ui, _| {
        craft::ui::pickers::DatePicker::new(label.to_owned(), Bind::bound(value)).precisions(precisions).show(ui)
    });
    let id = out.inner.as_ref().map(|o| o.response.id);
    let Some(committed) = out.inner.and_then(|o| o.events.committed().copied()) else { return (None, id) };
    // A date picked again, or emptied, is no longer the one a problem was found with.
    buffers.alerts.remove(key);
    let Some(date) = committed else { return (Some(None), id) };
    let picked = date.month.map(|month| (date.year, u32::from(month), date.day.map(u32::from)));
    (picked.map(Some), id)
}

/// A choice labelled `label` among `entries`, showing `current`; the value picked.
pub fn choice<T: Clone + PartialEq + Send + Sync + std::fmt::Debug + 'static>(
    ui: &mut Ui,
    label: &str,
    current: T,
    entries: &[Entry<T>],
) -> Option<T> {
    choice_at(ui, label, current, entries).0
}

/// [`choice`], with the id of the select drawn, so that the focus can be put on it.
pub fn choice_at<T: Clone + PartialEq + Send + Sync + std::fmt::Debug + 'static>(
    ui: &mut Ui,
    label: &str,
    current: T,
    entries: &[Entry<T>],
) -> (Option<T>, Option<Id>) {
    choice_alerted(ui, label, current, entries, None)
}

/// [`choice_at`], saying `alert` beside it when there is one: a problem an operation found with the value chosen.
pub fn choice_alerted<T: Clone + PartialEq + Send + Sync + std::fmt::Debug + 'static>(
    ui: &mut Ui,
    label: &str,
    current: T,
    entries: &[Entry<T>],
    alert: Option<&String>,
) -> (Option<T>, Option<Id>) {
    let mut value = current;
    let out = labelled(label, alert, None)
        .show(ui, |ui, _| Select::new(label.to_owned(), Bind::bound(&mut value), entries).show(ui));
    match out.inner {
        Some(o) => (o.events.committed().cloned(), Some(o.response.id)),
        None => (None, None),
    }
}

/// The value a pack field has in `values`.
fn value_of<'a>(values: &'a Value, name: &str) -> Option<&'a Value> {
    values.get(name)
}

/// Whether `condition` holds for `values`, as the pack decides it: a condition on a field that has no value, or a value
/// of another type than the one compared with, does not hold. A number compares as a number, so 1 and 1.0 are equal.
pub fn holds(condition: &Condition, values: &Value) -> bool {
    let Some(value) = value_of(values, &condition.field) else { return false };
    let ordering = match (&condition.value, value) {
        (FieldValue::Number(want), Value::Number(n)) => n.as_f64().and_then(|n| n.partial_cmp(want)),
        (FieldValue::Bool(want), Value::Bool(b)) => Some(b.cmp(want)),
        (FieldValue::Choice(want), Value::String(s)) => Some(s.as_str().cmp(want.as_str())),
        _ => None,
    };
    let Some(ordering) = ordering else { return false };
    match condition.op {
        CmpOp::Eq => ordering.is_eq(),
        CmpOp::Ne => ordering.is_ne(),
        CmpOp::Lt => ordering.is_lt(),
        CmpOp::Le => ordering.is_le(),
        CmpOp::Gt => ordering.is_gt(),
        CmpOp::Ge => ordering.is_ge(),
    }
}

/// Whether a field's condition holds for `values`, or it has none.
fn shown(field: &FieldSpec, values: &Value) -> bool {
    field.shown_when.as_ref().is_none_or(|condition| holds(condition, values))
}

/// The edits a form sends once `edits` are made to `values`: an edit to a field the other values no longer show is
/// dropped, and a field they no longer show but that holds a value is emptied, so the pack is not sent a value for a
/// field that does not apply (#219). Nothing edited sends nothing, so a value already held is left as it is until the
/// form is next sent.
fn settled(fields: &FieldSet, values: &Value, edits: Vec<(String, Value)>) -> Vec<(String, Value)> {
    let conditions: Vec<(&str, Option<&Condition>)> =
        fields.fields.iter().map(|f| (f.name.as_str(), f.shown_when.as_ref())).collect();
    settled_by(&conditions, values, edits)
}

/// [`settled`] for a form whose fields are given as each one's name and the condition that shows it, if any: an
/// emptied field comes back as `null`, which the caller reads as "remove". It is public so a form whose fields come
/// from `ops` in another shape can use it, and its rules are tested apart from a form (#262).
pub fn settled_by(
    fields: &[(&str, Option<&Condition>)],
    values: &Value,
    edits: Vec<(String, Value)>,
) -> Vec<(String, Value)> {
    if edits.is_empty() {
        return edits;
    }
    let mut after = values.as_object().cloned().unwrap_or_default();
    for (name, value) in &edits {
        if value.is_null() {
            after.remove(name);
        } else {
            after.insert(name.clone(), value.clone());
        }
    }
    // Emptying one field can hide another whose condition is on it, so go on until nothing more is hidden.
    let mut hidden = BTreeSet::new();
    loop {
        let shown_now = Value::Object(after.clone());
        let newly: Vec<&str> = fields
            .iter()
            .filter(|(name, condition)| !hidden.contains(*name) && condition.is_some_and(|c| !holds(c, &shown_now)))
            .map(|(name, _)| *name)
            .collect();
        if newly.is_empty() {
            break;
        }
        for name in newly {
            after.remove(name);
            hidden.insert(name.to_owned());
        }
    }
    let mut sent: Vec<(String, Value)> = edits.into_iter().filter(|(name, _)| !hidden.contains(name)).collect();
    for name in hidden.into_iter().filter(|name| value_of(values, name).is_some()) {
        sent.push((name, Value::Null));
    }
    sent
}

/// The values a new item's pack starts with: the first choice of each required choice field, and "no" for each
/// required yes-or-no field. Other fields start empty, for the person to fill in.
pub fn pack_defaults(fields: &FieldSet) -> Map<String, Value> {
    let mut values = Map::new();
    for field in fields.fields.iter().filter(|f| f.required) {
        match &field.ty {
            FieldType::Choice(choices) => {
                if let Some(first) = choices.first() {
                    values.insert(field.name.clone(), json!(first.code));
                }
            }
            FieldType::Bool => {
                values.insert(field.name.clone(), json!(false));
            }
            _ => {}
        }
    }
    values
}

/// The labels, through the translation catalogue and in form order, of the required fields `values` leaves empty among
/// those its conditions show.
pub fn missing_required(fields: &FieldSet, values: &Value) -> Vec<String> {
    missing_fields(fields, values).into_iter().map(|f| tr_text(&f.label_key)).collect()
}

/// The required fields `values` leaves empty among those its conditions show, in form order.
pub fn missing_fields<'a>(fields: &'a FieldSet, values: &Value) -> Vec<&'a FieldSpec> {
    fields
        .fields
        .iter()
        .filter(|f| f.required && shown(f, values) && value_of(values, &f.name).is_none_or(Value::is_null))
        .collect()
}

/// The fields of `fields` that the form creating a household asks: the required ones, which are never advanced
/// (docs/07 §11.3, §11.8, #428, #432). An advanced field is left unset there, and so is an optional basic one, which
/// the lead's table (#429) asks later, unfolded on the item's own screen, such as US Marketplace coverage on Income's
/// person editor and UK Marriage Allowance on the plan's own choices.
pub fn create_fields(fields: &FieldSet) -> FieldSet {
    FieldSet { fields: fields.fields.iter().filter(|f| f.required && !f.advanced).cloned().collect() }
}

/// A form of a pack's fields over `values` (docs/07 §11.3): one control for each field its condition shows, with the
/// pack's label, help and unit through the translation catalogue. Each field's committed edit comes back as its name
/// and new value; an emptied optional field as `null`. When an edit hides a field that holds a value, the field comes
/// back as `null` too, and an edit to a field no longer shown is left out (#219).
///
/// The advanced fields come after the basic ones, in a fold headed "Advanced" ([`advanced_fold`]).
pub fn pack_form(
    ui: &mut Ui,
    prefix: &str,
    fields: &FieldSet,
    values: &Value,
    buffers: &mut Buffers,
    currency: &str,
) -> Vec<(String, Value)> {
    pack_form_labelled(ui, prefix, fields, values, buffers, currency, &|label| label)
}

/// [`pack_form`], each field's label (its translated name) passed through `labelled` first: for a form drawn more than
/// once on a screen, such as the facts of each property an event buys, whose fields must not share a name (rule 21).
/// The "Advanced" fold's name is passed through it too.
pub fn pack_form_labelled(
    ui: &mut Ui,
    prefix: &str,
    fields: &FieldSet,
    values: &Value,
    buffers: &mut Buffers,
    currency: &str,
    labelled: &dyn Fn(String) -> String,
) -> Vec<(String, Value)> {
    form_of(
        ui,
        FormCx { prefix, values, currency, labelled },
        fields,
        buffers,
        Folded::plain(&labelled(tr("Advanced").to_owned())),
    )
}

/// What a pack form's "Advanced" fold holds besides the pack's advanced fields, and its title: named after its form
/// where a screen has more than one, so no two controls share a name (rule 21).
pub(crate) struct Folded<'a> {
    /// The fold's title.
    pub(crate) title: &'a str,
    /// The form's own advanced questions, if any, drawn first in it.
    pub(crate) questions: Option<Questions<'a>>,
    /// What else the fold's state is kept by besides the form, such as the scenario of a form of per-scenario
    /// decisions, so a fold closed in one scenario is not carried to another. Empty when the form is enough.
    pub(crate) scope: &'a str,
}

impl<'a> Folded<'a> {
    /// A fold titled `title` around the pack's advanced fields alone.
    pub(crate) fn plain(title: &'a str) -> Folded<'a> {
        Folded { title, questions: None, scope: "" }
    }

    /// The same fold, its state kept by `scope` as well as by the form.
    pub(crate) fn in_scope(self, scope: &'a str) -> Folded<'a> {
        Folded { scope, ..self }
    }
}

/// A form's own advanced questions, which the app asks rather than the pack (docs/07 §11.3, #432): drawn first in the
/// same "Advanced" fold as the pack's advanced fields, so a form has one fold.
pub(crate) struct Questions<'a> {
    /// They hold a value before they are drawn: one other than the value a new item starts with.
    pub(crate) valued: bool,
    /// The keys of their fields, whose alerts open the fold.
    pub(crate) alerts: Vec<String>,
    /// Draws them. It gives back whether they hold a value after the edits it made, or `None` when it made none.
    pub(crate) body: &'a mut dyn FnMut(&mut Ui, &mut Buffers) -> Option<bool>,
}

/// A fold headed `title` around a form's own advanced questions ([`Questions`]), where the form has no pack fields to
/// fold with them, keyed under `key` ([`advanced_fold`]).
pub(crate) fn questions_fold(ui: &mut Ui, key: &str, title: &str, questions: Questions<'_>, buffers: &mut Buffers) {
    let Questions { valued, alerts, body } = questions;
    let held = |edits: &[bool], buffers: &Buffers| {
        let alerted = alerts.iter().any(|k| buffers.alerts.contains_key(k));
        Holds { any: edits.last().copied().unwrap_or(valued) || alerted, alerted }
    };
    advanced_fold(ui, key, title, &held, buffers, |ui, buffers| body(ui, buffers).into_iter().collect());
}

/// [`pack_form`], its fold as `folded` says: titled after its form, with the form's own advanced questions first.
pub(crate) fn pack_form_with(
    ui: &mut Ui,
    prefix: &str,
    fields: &FieldSet,
    values: &Value,
    buffers: &mut Buffers,
    currency: &str,
    folded: Folded<'_>,
) -> Vec<(String, Value)> {
    form_of(ui, FormCx { prefix, values, currency, labelled: &|label| label }, fields, buffers, folded)
}

/// The form of [`pack_form_with`], its labels as `cx` names them.
fn form_of(
    ui: &mut Ui,
    cx: FormCx<'_>,
    fields: &FieldSet,
    buffers: &mut Buffers,
    folded: Folded<'_>,
) -> Vec<(String, Value)> {
    let FormCx { prefix, values, .. } = cx;
    let Folded { title, questions, scope } = folded;
    let mut edits = Vec::new();
    // A field shown only by an advanced field's answer, such as the rate of a UK growth choice set to "a fixed rate"
    // (#430), goes in the fold beside it.
    let folded = |f: &&FieldSpec| {
        f.advanced
            || f.shown_when.as_ref().is_some_and(|c| fields.fields.iter().any(|g| g.advanced && g.name == c.field))
    };
    let (advanced, basic): (Vec<&FieldSpec>, Vec<&FieldSpec>) =
        fields.fields.iter().filter(|f| shown(f, values)).partition(folded);
    for field in basic {
        pack_field(ui, cx, field, buffers, &mut edits);
    }
    if !advanced.is_empty() || questions.is_some() {
        let mut questions = questions;
        // What the form's own questions hold after their edits, once they are drawn.
        let asked = std::cell::Cell::new(None::<bool>);
        let q_valued = questions.as_ref().is_some_and(|q| q.valued);
        let q_alerts: Vec<String> = questions.as_ref().map(|q| q.alerts.clone()).unwrap_or_default();
        let held = |edits: &[(String, Value)], buffers: &Buffers| {
            let alerted = advanced.iter().any(|f| buffers.alerts.contains_key(&format!("{prefix}/{}", f.name)))
                || q_alerts.iter().any(|k| buffers.alerts.contains_key(k));
            let valued = advanced.iter().any(|f| {
                let edited = edits.iter().rev().find(|(name, _)| *name == f.name).map(|(_, v)| !v.is_null());
                edited.unwrap_or_else(|| value_of(values, &f.name).is_some_and(|v| !v.is_null()))
            }) || asked.get().unwrap_or(q_valued);
            Holds { any: valued || alerted, alerted }
        };
        let inner = advanced_fold(ui, &fold_key(prefix, scope), title, &held, buffers, |ui, buffers| {
            if let Some(q) = questions.as_mut()
                && let Some(valued) = (q.body)(ui, buffers)
            {
                asked.set(Some(valued));
            }
            let mut inner = Vec::new();
            for field in &advanced {
                pack_field(ui, cx, field, buffers, &mut inner);
            }
            inner
        });
        edits.extend(inner);
    }
    settled(fields, values, edits)
}

/// The key a form's "Advanced" fold keeps its state under: one under the form's prefix that no field's name can be, so
/// [`Buffers::forget`] drops it with the form's fields, and kept by `scope` as well ([`Folded::scope`]).
fn fold_key(prefix: &str, scope: &str) -> String {
    format!("{prefix}/#{scope}")
}

/// What a fold's fields hold, given the edits made to them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Holds {
    /// One of them holds a value or an alert.
    pub(crate) any: bool,
    /// One of them holds an alert.
    pub(crate) alerted: bool,
}

/// What a fold's fields hold ([`Holds`]), given the edits made to them.
pub(crate) type FoldHeld<'a, E = (String, Value)> = dyn Fn(&[E], &Buffers) -> Holds + 'a;

/// A fold headed `title` around a form's advanced fields (docs/07 §11.3, #428), drawn with craft-ui's `Section`, so it is
/// reached and opened by keyboard and a screen reader hears its name and whether it is open. It starts closed unless
/// `held`: one of its fields has a value or an alert, given the edits made to them (none, before they are drawn). It
/// then stays as the user leaves it, except that it opens on its own, and says so, when a field comes to hold one from
/// outside the fold, or a field newly has an alert though the fold already held a value (#430 review), so nothing set
/// and no problem is hidden. What is held is taken again after the body, with its edits, so a value
/// committed in the pass the user closes the fold is not read as one that came later. Its state is kept in `buffers`
/// under `key`. The edits `body` makes come back from the real run, or none while the fold is closed.
pub(crate) fn advanced_fold<E>(
    ui: &mut Ui,
    key: &str,
    title: &str,
    held: &FoldHeld<'_, E>,
    buffers: &mut Buffers,
    mut body: impl FnMut(&mut Ui, &mut Buffers) -> Vec<E>,
) -> Vec<E> {
    let before = buffers.folds.get(key).copied();
    let now = held(&[], buffers);
    let opens_itself = before.is_some_and(|f| !f.open && ((now.any && !f.held) || (now.alerted && !f.alerted)));
    let mut open = before.map_or(now.any, |f| f.open || opens_itself);
    let shown =
        Section::new(title.to_owned()).id_salt(key).open(Bind::bound(&mut open)).show(ui, |ui, _| body(ui, buffers));
    let edits = shown.inner.unwrap_or_default();
    if pass::real(ui.ctx()) {
        let after = held(&edits, buffers);
        buffers.folds.insert(key.to_owned(), Fold { open, held: after.any, alerted: after.alerted });
        if opens_itself {
            let said = trf("{fold} is open: one of its fields has a value or a problem.", &[("fold", title)]);
            pass::announce(ui.ctx(), || [said]);
        }
    }
    edits
}

/// What every field of one pack form shares: the form's prefix, its values, the currency of its money and how its labels
/// are named.
#[derive(Clone, Copy)]
struct FormCx<'a> {
    prefix: &'a str,
    values: &'a Value,
    currency: &'a str,
    labelled: &'a dyn Fn(String) -> String,
}

/// The control of one pack field of the form `cx`, its committed edit pushed to `edits`.
fn pack_field(ui: &mut Ui, cx: FormCx<'_>, field: &FieldSpec, buffers: &mut Buffers, edits: &mut Vec<(String, Value)>) {
    let FormCx { prefix, values, currency, labelled } = cx;
    let label = labelled(tr_text(&field.label_key));
    let help = field.help_key.as_deref().map(tr_text);
    let key = format!("{prefix}/{}", field.name);
    let current = value_of(values, &field.name);
    let number = current.and_then(Value::as_f64);
    let committed = |v: Option<f64>| v.map_or(Value::Null, |v| json!(v));
    match &field.ty {
        FieldType::Money { min, max } => {
            let input = NumberInput {
                help: help.as_deref(),
                ..NumberInput::new(&label, &key, number, Number::Money(currency))
            }
            .range(*min, *max);
            if let Some(v) = number_field(ui, buffers, input) {
                edits.push((field.name.clone(), committed(v)));
            }
        }
        FieldType::Rate { min, max } => {
            let input =
                NumberInput { help: help.as_deref(), ..NumberInput::new(&label, &key, number, Number::Percent) }
                    .range(*min, *max);
            if let Some(v) = number_field(ui, buffers, input) {
                edits.push((field.name.clone(), committed(v)));
            }
        }
        FieldType::Integer { min, max } => {
            let unit = field.unit_key.as_deref().map(tr_text);
            let input = NumberInput {
                help: help.as_deref(),
                ..NumberInput::new(&label, &key, number, Number::Whole(unit.as_deref()))
            }
            .range(min.map(|v| v as f64), max.map(|v| v as f64));
            if let Some(v) = number_field(ui, buffers, input) {
                edits.push((field.name.clone(), v.map_or(Value::Null, |v| json!(v.round() as i64))));
            }
        }
        FieldType::Bool => {
            let mut on = current.and_then(Value::as_bool).unwrap_or(false);
            let out = Checkbox::new(Bind::bound(&mut on)).label(label.clone()).show(ui);
            if let Some(v) = out.events.committed() {
                buffers.alerts.remove(&key);
                edits.push((field.name.clone(), json!(*v)));
            }
            // A problem an operation found with it, which a check box has no help line to say.
            if let Some(alert) = buffers.alerts.get(&key) {
                Notice::new(Tone::Bad, alert.clone()).show(ui);
            }
            if let Some(help) = &help {
                Text::new(help.clone()).shade(Shade::Muted).show(ui);
            }
        }
        FieldType::Choice(choices) => {
            let entries: Vec<Entry<String>> =
                choices.iter().map(|c| Entry::new(c.code.clone(), tr_text(&c.label_key))).collect();
            let now = current.and_then(Value::as_str).unwrap_or_default().to_owned();
            let alert = buffers.alerts.get(&key).cloned();
            if let Some(code) = choice_alerted(ui, &label, now, &entries, alert.as_ref()).0 {
                buffers.alerts.remove(&key);
                edits.push((field.name.clone(), json!(code)));
            }
            if let Some(help) = &help {
                Text::new(help.clone()).shade(Shade::Muted).show(ui);
            }
        }
        FieldType::YearMonth => {
            let now: Option<Month> = current.and_then(|v| serde_json::from_value(v.clone()).ok());
            if let Some(month) = month_field(ui, &label, buffers, &key, now) {
                edits.push((field.name.clone(), json!(month)));
            }
        }
        FieldType::Date => {
            let now: Option<CalendarDate> = current.and_then(|v| serde_json::from_value(v.clone()).ok());
            let now = now.map(|d| (d.year, d.month, Some(d.day)));
            if let Some((year, month, Some(day))) = date_field(ui, &label, buffers, &key, now, DAY) {
                edits.push((field.name.clone(), json!(CalendarDate { year, month, day })));
            }
        }
        FieldType::Text => {
            let now = current.and_then(Value::as_str).unwrap_or_default();
            if let Some(text) = text_field(ui, &label, buffers, &key, now) {
                edits.push((field.name.clone(), json!(text)));
            }
        }
        FieldType::Person => {
            let now = current.and_then(Value::as_str);
            if let Some(v) = person_field(ui, &label, &key, now, field.required, buffers) {
                edits.push((field.name.clone(), v));
            }
            if let Some(help) = &help {
                Text::new(help.clone()).shade(Shade::Muted).show(ui);
            }
        }
        FieldType::Group { fields, .. } => {
            // A group is its fields drawn under its label, as a group a screen reader names. What they commit is
            // written back as the group's one value: a field emptied is left out of it, and a group left with nothing
            // in it is emptied.
            let own = current.filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
            let inner = FieldGroup::new(label.clone())
                .show(ui, |ui, _| {
                    if let Some(help) = &help {
                        Text::new(help.clone()).shade(Shade::Muted).show(ui);
                    }
                    let inside = FormCx { prefix: &key, values: &own, ..cx };
                    let mut inner = Vec::new();
                    for field in fields.fields.iter().filter(|f| shown(f, &own)) {
                        pack_field(ui, inside, field, buffers, &mut inner);
                    }
                    inner
                })
                .inner
                .unwrap_or_default();
            if !inner.is_empty() {
                let group = merged(&own, inner);
                let empty = group.as_object().is_none_or(serde_json::Map::is_empty);
                edits.push((field.name.clone(), if empty { Value::Null } else { group }));
            }
        }
    }
}

/// What a choice of a person holds where it names no one: the field left empty.
const NO_ONE: &str = "";

/// A choice labelled `label`, keyed `key`, of the people [`Buffers::offer_people`] gave, by name, each standing for their
/// id (`FieldType::Person`, #434). A person with no name is offered as "Person 1", "Person 2" by their place in the
/// household, never as their id. An optional field also offers "No one", which empties it. A required field with no
/// value asks "Choose a person" and stores nothing until one is chosen. An id naming no one in the household shows as
/// such, so it can be seen and changed. The id chosen comes back, or `null` for "No one". With no people offered it
/// says it can't be changed on this screen (rule 15).
pub fn person_field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    current: Option<&str>,
    required: bool,
    buffers: &mut Buffers,
) -> Option<Value> {
    let Some(people) = buffers.people.clone() else {
        Text::new(trf("{field} can't be changed on this screen yet.", &[("field", label)]))
            .shade(Shade::Muted)
            .show(ui);
        return None;
    };
    let mut entries: Vec<Entry<String>> = Vec::new();
    if !required {
        entries.push(Entry::new(NO_ONE.to_owned(), tr("No one").to_owned()));
    }
    for (i, (id, name)) in people.iter().enumerate() {
        let name = name.trim();
        let shown = if name.is_empty() { trf("Person {n}", &[("n", &(i + 1).to_string())]) } else { name.to_owned() };
        entries.push(Entry::new(id.clone(), shown));
    }
    let now = current.unwrap_or(NO_ONE).to_owned();
    if !entries.iter().any(|e| e.value() == Some(&now)) {
        if now == NO_ONE {
            // Only a required field gets here with no value: it has no "No one".
            entries.insert(0, Entry::new(now.clone(), tr("Choose a person").to_owned()));
        } else {
            entries.push(Entry::new(now.clone(), tr("Someone not in the household").to_owned()));
        }
    }
    let alert = buffers.alerts.get(key).cloned();
    let picked = choice_alerted(ui, label, now, &entries, alert.as_ref()).0?;
    buffers.alerts.remove(key);
    if picked == NO_ONE {
        // "No one" empties an optional field; the prompt of a required one stores nothing.
        return (!required).then_some(Value::Null);
    }
    Some(json!(picked))
}

/// A calendar date in a pack's data, as the core writes one.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
struct CalendarDate {
    year: i32,
    month: u32,
    day: u32,
}

/// How a chart piles its series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartKind {
    /// Bars, the series piled in each: parts of one total.
    Stacked,
    /// Lines, one a series.
    Lines,
}

/// A chart of amounts over periods, with what the screen says about it.
pub struct SeriesChart<'a> {
    /// The heading, which names the chart and whether its amounts are real or nominal (C6).
    pub heading: &'a str,
    /// The label of each period.
    pub labels: &'a [String],
    /// Each series: its name and a value per period.
    pub series: &'a [(String, Vec<f64>)],
    /// How the series are drawn.
    pub kind: ChartKind,
    /// The currency of the amounts.
    pub currency: &'a str,
    /// Whether the values are shares, 0 to 1, shown as percentages, rather than amounts in `currency`.
    pub shares: bool,
    /// What the readout's slider is named.
    pub point: &'a str,
    /// The optional parts drawn besides the series (#535): none by default ([`ChartParts::default`]).
    pub parts: ChartParts<'a>,
}

/// The period a chart's readout is on after a pass, and the period a pointer click on the picture picked, if one did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChartPick {
    /// The period the slider is on.
    pub index: usize,
    /// The period whose bar or point was clicked this pass. The slider reaches the same periods by keyboard.
    pub clicked: Option<usize>,
    /// The chart's first Tab stop: its first layer switch, with the controls on, else its slider. `None` when nothing
    /// was charted, or in a measuring run.
    pub first: Option<Id>,
}

/// Draws `chart` in a panel titled by its heading (#347): the picture named by a summary in words, a key, a slider that
/// reads out one period, and a toggle that shows the same data as a table (docs/07 §11.4, §11.5). A click on the picture
/// puts the readout on the period under the pointer, and says which it was.
pub fn series_chart(ui: &mut Ui, key: &str, chart: &SeriesChart<'_>, buffers: &mut Buffers) -> ChartPick {
    series_chart_with(ui, key, chart, buffers, ChartNotes::Shown, |_, _| {})
}

/// [`series_chart`], with what `after` draws under the chart in the same panel, given the chart's pick: the screen's own
/// lines and controls about the chart, such as how to read it, the total it adds up to, or a way into the period shown.
/// With [`ChartNotes::Folded`], the line on reading the chart and what `after` draws go in the fold "About this chart"
/// under the chart's slider and table, as a hub's output keeps them (ui-style-guide §2), with its count line outside.
pub fn series_chart_with(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    buffers: &mut Buffers,
    notes: ChartNotes<'_>,
    after: impl FnMut(&mut Ui, ChartPick),
) -> ChartPick {
    series_chart_headed(ui, key, chart, buffers, notes, |_| {}, after)
}

/// [`series_chart_with`], with what `head` draws first in the panel, under its title and over the picture: a hub's
/// headline figure, and the ways of viewing the chart, such as how its series are grouped. They stay outside "About this
/// chart", in view with the picture (ui-style-guide §2, #480).
pub fn series_chart_headed(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    buffers: &mut Buffers,
    notes: ChartNotes<'_>,
    mut head: impl FnMut(&mut Ui),
    mut after: impl FnMut(&mut Ui, ChartPick),
) -> ChartPick {
    Panel::new(chart.heading.to_owned())
        .show(ui, |ui| {
            head(ui);
            let folded = !matches!(notes, ChartNotes::Shown | ChartNotes::Tall);
            let says_empty = matches!(notes, ChartNotes::Headlined { says_empty: true, .. });
            // A headlined chart is a hub's output with its tiles under it: its picture is lower, so they stay in view.
            // A chart that is its destination's whole output, with no tiles under it, is taller, so its plot is read.
            let aspect = match notes {
                ChartNotes::Headlined { .. } => LOW_ASPECT,
                ChartNotes::Tall => TALL_ASPECT,
                ChartNotes::Shown | ChartNotes::Folded { .. } => ASPECT,
            };
            let pick = series_body(ui, key, chart, buffers, (!folded, !says_empty, aspect));
            let fold = match notes {
                ChartNotes::Shown | ChartNotes::Tall => None,
                ChartNotes::Folded { warnings, undated } => Some((warnings, undated, true)),
                ChartNotes::Headlined { warnings, undated, .. } => Some((warnings, undated, false)),
            };
            match fold {
                None => after(ui, pick),
                Some((warnings, undated, count)) => {
                    let title = tr("About this chart");
                    about_fold(ui, key, title, (warnings, undated), count, buffers, |ui| {
                        key_line(ui, chart);
                        after(ui, pick);
                    });
                }
            }
            pick
        })
        .unwrap_or_default()
}

/// [`series_chart`] in a sub-panel whose title is at outline `level`: for a chart inside a task or a form, under its
/// heading rather than beside it (#489 review).
pub fn series_chart_at(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    buffers: &mut Buffers,
    level: usize,
) -> ChartPick {
    Panel::sub_at(chart.heading.to_owned(), level)
        .show(ui, |ui| series_body(ui, key, chart, buffers, (true, true, ASPECT)))
        .unwrap_or_default()
}

/// A series chart's picture, its width to its height.
const ASPECT: (u16, u16) = (4, 1);

/// A [`ChartNotes::Headlined`] chart's picture: lower, so the tiles under a hub's output stay in view at the reference
/// size with a notice or two over it (#481 review).
const LOW_ASPECT: (u16, u16) = (7, 1);

/// A [`ChartNotes::Tall`] chart's picture: taller, so a destination whose whole output is the chart, with stage lanes
/// and age rows under its plot, keeps the plot itself tall enough to read at the reference size (#549 review).
const TALL_ASPECT: (u16, u16) = (5, 2);

/// Draws the line on how to read `chart`: what its key names, how its series are told apart, and what its parts that
/// are on show.
fn key_line(ui: &mut Ui, chart: &SeriesChart<'_>) {
    // The bars' fills carry a pattern only with "Patterns on charts" on (#556); the lines keep theirs either way.
    // Off, a series whose colour repeats an earlier one's still has a pattern (#201).
    let patterns = crate::chart::patterns(ui);
    let repeats = ChartStyle::from_tokens(&Env::of(ui).tokens).colours_repeat(chart.series.len());
    let text = match chart.kind {
        ChartKind::Stacked if patterns => {
            tr("Each bar piles the series named in the legend; each series has its own fill pattern.")
        }
        ChartKind::Stacked if repeats => tr(
            "Each bar piles the series named in the legend; each series has its own colour, and a series whose colour repeats an earlier series' is hatched.",
        ),
        ChartKind::Stacked => tr("Each bar piles the series named in the legend; each series has its own colour."),
        ChartKind::Lines => tr("Each line is a series named in the legend; each has its own dash and marker."),
    };
    let mut text = text.to_owned();
    for line in chart.parts.key(matches!(chart.kind, ChartKind::Stacked), patterns) {
        text.push(' ');
        text.push_str(&line);
    }
    if chart.parts.controls.is_some() {
        text.push(' ');
        text.push_str(tr("Select a name to hide or show it."));
    }
    Text::new(text).shade(Shade::Muted).show(ui);
}

/// What a series chart's panel holds under its title; the line on reading it under the picture when `reading` is set,
/// and otherwise none, for the fold to hold. With nothing to chart, a line says so when `empty_line` is set; otherwise
/// the screen's headline has said why. The picture is `aspect`, its width to its height.
fn series_body(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    buffers: &mut Buffers,
    (reading, empty_line, aspect): (bool, bool, (u16, u16)),
) -> ChartPick {
    // Nothing to draw: no series with a value, and no line of its own with one (a total of nothing is nothing).
    let drawable = |values: &[f64]| values.iter().any(|v| v.is_finite());
    let line_values = match chart.parts.line {
        Some(Overline::Series(s)) => drawable(s.values),
        _ => false,
    };
    if chart.labels.is_empty() || !(chart.series.iter().any(|(_, v)| drawable(v)) || line_values) {
        if empty_line {
            Text::new(tr("Nothing is recorded yet, so there is nothing to chart.")).shade(Shade::Muted).show(ui);
        }
        return ChartPick::default();
    }
    // The controls first, after the heading and before the picture in the order of Tab (#536).
    let (view, ranges, first_switch) = match chart.parts.controls {
        Some(controls) => {
            let (view, first) = controls_row(ui, key, chart, controls, buffers);
            (view, controls.ranges, first)
        }
        None => (ChartView::default(), &[][..], None),
    };
    let shown = Shown::of(chart, &view, ranges);
    let parts = shown.parts();
    let labels = shown.labels;
    let first = shown.first;
    let stacked = shown.series();
    // A line chart draws the line the parts add as one more line.
    let extra = match chart.kind {
        ChartKind::Lines => parts.line_values(&stacked, labels.len()),
        ChartKind::Stacked => None,
    };
    let mut series = stacked;
    if let Some((label, values)) = &extra {
        series.push(Series { label, values });
    }
    let legend_hidden = shown.legend_hidden();
    let own_legend = chart.parts.controls.is_some();
    let overlay = parts.overlay();
    let bars = || {
        let bars = StackedBar::new(labels, &series).overlay(overlay).places(parts.places).hidden(legend_hidden);
        // With the controls on, their switches are the legend (epic #533 F1): the picture draws none.
        let bars = if own_legend { bars.without_legend() } else { bars };
        match parts.line {
            Some(line) => bars.overline(line),
            None => bars,
        }
    };
    let lines = || {
        let lines = Line::new(labels, &series)
            .overlay(overlay)
            .places(parts.places)
            .hidden(legend_hidden)
            .zero_line(chart.parts.zero_line);
        if own_legend { lines.without_legend() } else { lines }
    };
    let shares = chart.shares;
    let amount = |v: f64| if shares { rate(v) } else { money(chart.currency, v, Style::NoMinor) };
    let summary = match chart.kind {
        ChartKind::Stacked => bars().summary(),
        ChartKind::Lines => lines().summary(),
    };
    let some_hidden = !shown.hidden().is_empty();
    let mut parts_said: Vec<String> = summary
        .series
        .iter()
        .chain(summary.line.as_ref())
        .filter(|s| !shown.is_hidden(s.label))
        .filter_map(|s| {
            let (first, last) = (s.stats.first?, s.stats.last?);
            Some(trf(
                "{series} from {first} to {last}",
                &[("series", s.label), ("first", &amount(first)), ("last", &amount(last))],
            ))
        })
        .collect();
    // A line over the bars that is their total says it under its own name, so "in all" is not said twice.
    let total_said = !matches!(parts.line, Some(Overline::Total(_)));
    if let Some(total) = summary.total.filter(|_| total_said).and_then(|t| Some((t.first?, t.last?))) {
        let (first, last) = (amount(total.0), amount(total.1));
        parts_said.push(if some_hidden {
            trf("in all shown from {first} to {last}", &[("first", &first), ("last", &last)])
        } else {
            trf("in all from {first} to {last}", &[("first", &first), ("last", &last)])
        });
    }
    let points = trn(u64::try_from(summary.periods).unwrap_or(u64::MAX), "{n} point", "{n} points");
    let mut name = trf(
        "{heading}: {points} from {first} to {last}. {series}.",
        &[
            ("heading", chart.heading),
            ("points", &points),
            ("first", summary.first_period.unwrap_or_default()),
            ("last", summary.last_period.unwrap_or_default()),
            ("series", &parts_said.join("; ")),
        ],
    );
    if some_hidden {
        name.push(' ');
        name.push_str(&trf("Hidden: {layers}.", &[("layers", &shown.hidden().join(", "))]));
    }
    for said in parts.words(labels) {
        name.push(' ');
        name.push_str(&said);
    }
    let top = labels.len().saturating_sub(1) as f64;
    // The point is kept in the chart's own count of periods, so `ChartPick` is too. Narrowing the range moves it into
    // the range, and it stays there when the range widens again.
    let kept = buffers.points.entry(key.to_owned()).or_insert((first as f64) + top);
    let mut selected = (*kept - first as f64).clamp(0.0, top);
    let index = (selected.round().max(0.0) as usize).min(labels.len().saturating_sub(1));
    let axis = |v: f64| if shares { rate(v) } else { money(chart.currency, v, Style::Compact) };
    let kind = chart.kind;
    // Where the periods fell, as the paint laid them out: a click is mapped back to a period through it.
    let laid: RefCell<Option<PlotLayout>> = RefCell::new(None);
    let patterns = crate::chart::patterns(ui);
    let picture = Picture::painter(name, ThumbAspect::new(aspect.0, aspect.1), |cx: &ContentPainterCx<'_>, rect| {
        let style = ChartStyle::from_tokens(cx.style_cx().tokens).with_patterns(patterns);
        let layout = match kind {
            ChartKind::Stacked => bars().paint(&cx.painter, rect, &style, &axis, Some(index)),
            ChartKind::Lines => lines().paint(&cx.painter, rect, &style, &axis, Some(index)),
        };
        *laid.borrow_mut() = Some(layout);
    })
    .extent(PictureSize::Fill)
    .show(ui);
    // Each mark is a target of its own, after the picture and before the slider in the order of Tab.
    let marked = laid.borrow().as_ref().and_then(|layout| parts.targets(ui, key, layout, labels));
    // The picture only senses hover, and the scroll it sits in takes the press, so the click is read from the pointer:
    // a primary click whose place is over the picture.
    let clicked = ui
        .input(|input| input.pointer.primary_clicked().then(|| input.pointer.interact_pos()).flatten())
        .filter(|_| picture.contains_pointer())
        .and_then(|at| {
            let layout = laid.borrow();
            let layout = layout.as_ref()?;
            layout.plot.x_range().contains(at.x).then(|| layout.index_at(at.x)).flatten()
        });
    let clicked = marked.or(clicked);
    let index = match clicked {
        Some(at) => {
            selected = at as f64;
            at
        }
        None => index,
    };
    if reading {
        key_line(ui, chart);
    }
    let readout = match chart.kind {
        ChartKind::Stacked => bars().readout(index),
        ChartKind::Lines => lines().readout(index),
    };
    let current = readout
        .map(|mut r| {
            let shown_values: Vec<_> = r
                .values
                .iter()
                .filter(|v| !shown.is_hidden(v.label))
                .filter(|v| !(chart.parts.skip_missing && v.value.is_none()))
                .collect();
            // A layer that shows as nothing in whole units is left out; the value itself is not rounded (P8).
            let nothing =
                |value: Option<f64>| value.is_some_and(|v| (if shares { v * 100.0 } else { v }).round() == 0.0);
            let kept: Vec<_> = shown_values.iter().filter(|v| !(chart.parts.skip_zero && nothing(v.value))).collect();
            let left_out = kept.len() < shown_values.len();
            let mut values: Vec<String> = kept
                .into_iter()
                .map(|v| match v.value {
                    Some(value) => trf("{series} {amount}", &[("series", v.label), ("amount", &amount(value))]),
                    None => trf("{series} nothing recorded", &[("series", v.label)]),
                })
                .collect();
            if left_out {
                // "Other" only when a layer is named; "shown" when the user has switched some off, which may not be zero.
                values.push(
                    match (values.is_empty(), some_hidden) {
                        (true, false) => tr("nothing from any layer"),
                        (true, true) => tr("nothing from any shown layer"),
                        (false, false) => tr("nothing from any other layer"),
                        (false, true) => tr("nothing from any other shown layer"),
                    }
                    .to_owned(),
                );
            }
            if let Some(total) = r.total.filter(|_| total_said) {
                let total = amount(total);
                values.push(if some_hidden {
                    trf("in all shown {amount}", &[("amount", &total)])
                } else {
                    trf("in all {amount}", &[("amount", &total)])
                });
            }
            if shown.line_hidden() {
                r.line = None;
            }
            values.extend(parts.read(&r, &amount));
            trf("{period}: {values}", &[("period", r.period), ("values", &values.join(", "))])
        })
        .unwrap_or_default();
    if marked.is_some() {
        // The focus stays on the mark, and the readout moved: it is said.
        let said = current.clone();
        pass::announce(ui.ctx(), || [said]);
    }
    let mut slider_id = None;
    Field::new(chart.point.to_owned()).show(ui, |ui, _| {
        let slider = Slider::new(Bind::bound(&mut selected), 0.0..=top).step(1.0).value_text(current.clone()).show(ui);
        slider_id = Some(slider.response.id);
    });
    let local = (selected.round().max(0.0) as usize).min(labels.len().saturating_sub(1));
    *buffers.points.entry(key.to_owned()).or_default() = (first + local) as f64;
    let pick =
        ChartPick { index: first + local, clicked: clicked.map(|at| first + at), first: first_switch.or(slider_id) };
    Text::new(current).show(ui);
    let as_table = buffers.tables.contains(key);
    // Named with the chart's heading as well, so two charts' toggles are told apart by a screen reader.
    let toggle = trf("Show as table: {heading}", &[("heading", chart.heading)]);
    if flat(ui, |ui| {
        ToggleButton::new(toggle, Bind::given(as_table)).icon(flat::TABLE_OFF).on_icon(flat::TABLE_ON).show(ui)
    })
    .clicks
        > 0
    {
        if as_table {
            buffers.tables.remove(key);
        } else {
            buffers.tables.insert(key.to_owned());
        }
    }
    if as_table {
        let line = parts.line.filter(|_| chart.kind == ChartKind::Stacked && !shown.line_hidden());
        let columns: Vec<&Series<'_>> = series.iter().filter(|s| !shown.is_hidden(s.label)).collect();
        let mut headers = vec![tr("Period").to_owned()];
        headers.extend(columns.iter().map(|s| s.label.to_owned()));
        headers.extend(line.map(|l| l.label().to_owned()));
        headers.extend(parts.headers());
        let cell =
            |v: Option<f64>| v.filter(|v| v.is_finite()).map_or_else(|| tr("nothing recorded").to_owned(), amount);
        let rows: Vec<Vec<String>> = labels
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let mut row = vec![label.clone()];
                row.extend(columns.iter().map(|s| cell(s.values.get(i).copied())));
                row.extend(line.map(|l| cell(l.at(&series, i))));
                row.extend(parts.cells(i));
                row
            })
            .collect();
        table(ui, &TableData { label: chart.heading.to_owned(), headers, rows }, &TableOptions::amounts());
    }
    pick
}

/// A year on a timeline's axis, in words.
fn year_text(time: f64) -> String {
    (time.floor() as i64).to_string()
}

/// Draws a timeline of `rows` in a panel titled `heading` (#347): the picture named by a summary in words, a line on how
/// to read it (each row is named at its left, and bars and markers are told apart by shape), a slider that reads out
/// one item at a time in time order, and a toggle that shows the same items as a table (docs/07 §11.4, §11.5). Under
/// them, in the same panel, `after` draws the screen's own lines about the chart, such as what it leaves out. The
/// chart paints only; the slider and the table are what a keyboard and a screen reader reach. Returns the slider, the
/// chart's first control; none when nothing is dated.
pub fn timeline_chart(
    ui: &mut Ui,
    key: &str,
    heading: &str,
    rows: &[DatedRow],
    buffers: &mut Buffers,
    notes: ChartNotes<'_>,
    after: impl FnMut(&mut Ui),
) -> Option<Id> {
    timeline_chart_headed(ui, key, (heading, rows), buffers, notes, |_| {}, after)
}

/// [`timeline_chart`], with what `head` draws first in the panel, under its title and over the picture: a way of
/// viewing the output, such as the choice between the timeline and another view of the same things, outside "About
/// this chart" and in view with the picture, as [`series_chart_headed`] draws it.
pub fn timeline_chart_headed(
    ui: &mut Ui,
    key: &str,
    (heading, rows): (&str, &[DatedRow]),
    buffers: &mut Buffers,
    notes: ChartNotes<'_>,
    mut head: impl FnMut(&mut Ui),
    mut after: impl FnMut(&mut Ui),
) -> Option<Id> {
    Panel::new(heading.to_owned())
        .show(ui, |ui| {
            head(ui);
            let folded = !matches!(notes, ChartNotes::Shown | ChartNotes::Tall);
            let first = timeline_body(ui, key, heading, rows, buffers, !folded);
            match notes {
                ChartNotes::Shown | ChartNotes::Tall => after(ui),
                // A timeline has no headline to carry the count, so it is said in its own line either way.
                ChartNotes::Folded { warnings, undated } | ChartNotes::Headlined { warnings, undated, .. } => {
                    about_fold(ui, key, tr("About this chart"), (warnings, undated), true, buffers, |ui| {
                        reading_line(ui);
                        after(ui);
                    });
                }
            }
            first
        })
        .flatten()
}

/// How a chart's panel holds its notes, a timeline's ([`timeline_chart`]) or a series chart's ([`series_chart_with`]):
/// how to read the chart, and what the screen's `after` draws under it.
#[derive(Clone, Copy, Debug)]
pub enum ChartNotes<'a> {
    /// Each where it falls: the line on reading the chart under the picture, and the screen's lines at the panel's foot.
    Shown,
    /// As [`ChartNotes::Shown`], with a taller picture: for a destination whose whole output is the chart, with no
    /// tiles under it, such as Net worth (#549 review). A timeline draws it as `Shown`.
    Tall,
    /// In a fold, "About this chart", closed at first, under the chart's slider and table (ui-style-guide §2, the lead,
    /// 2026-12-15), so a hub's tiles are seen without scrolling. `warnings` and `undated` name each warning and each
    /// item not on the chart that the screen's lines say, once: their counts are said in a line outside the fold (rule
    /// 15), and the fold opens on its own, and says so, when they change while it is closed.
    Folded {
        /// Each warning the fold says, as its text.
        warnings: &'a [String],
        /// Each item with no date within the plan that the fold says, as its line: a timeline's items left off it. A
        /// chart that dates nothing gives none.
        undated: &'a [String],
    },
    /// As [`ChartNotes::Folded`], with the count said by the screen's headline, on its line ([`about_count`]), rather
    /// than in a line of its own, and a lower picture: a hub whose output is tall keeps its tiles in view that way
    /// (#481 review). A timeline has no headline, so it says the count in its own line, at its own height.
    Headlined {
        /// Each warning the fold says, as its text.
        warnings: &'a [String],
        /// Each item with no date within the plan that the fold says, as its line.
        undated: &'a [String],
        /// Whether the headline also says why nothing is charted, when nothing is: the panel then adds no line of its
        /// own saying nothing is recorded.
        says_empty: bool,
    },
}

/// Draws the line on how to read a timeline.
fn reading_line(ui: &mut Ui) {
    Text::new(tr("Each row is named at its left. A bar runs from when something starts to when it stops; a marker is a single month."))
        .shade(Shade::Muted)
        .show(ui);
}

/// The line outside "About this chart" that counts the `warnings` and `undated` items it says, or `None` when it says
/// neither. The count of warnings is worded for any chart; the screen's own lines in the fold say what they are about.
pub fn about_count(warnings: &[String], undated: &[String]) -> Option<String> {
    let count = |items: &[String]| u64::try_from(items.len()).unwrap_or(u64::MAX);
    match (warnings.is_empty(), undated.is_empty()) {
        (true, true) => None,
        (false, true) => {
            Some(trn(count(warnings), "{n} warning: see About this chart.", "{n} warnings: see About this chart."))
        }
        (true, false) => Some(trn(
            count(undated),
            "{n} item with no date within the plan: see About this chart.",
            "{n} items with no date within the plan: see About this chart.",
        )),
        (false, false) => Some(trf(
            "{warnings} and {undated}: see About this chart.",
            &[
                ("warnings", &trn(count(warnings), "{n} warning", "{n} warnings")),
                (
                    "undated",
                    &trn(
                        count(undated),
                        "{n} item with no date within the plan",
                        "{n} items with no date within the plan",
                    ),
                ),
            ],
        )),
    }
}

/// The fold "About this chart" under an output that is no chart of `fields`, such as the Events hub's table (#510),
/// kept under `key`: closed at first, it opens on its own, and says so, when `said`, what the screen's line outside it
/// counts, changes while it is closed (docs/ui-style-guide.md §2). The screen draws that line itself; `body` draws what
/// the fold holds.
pub fn about_output(ui: &mut Ui, key: &str, said: &[String], buffers: &mut Buffers, body: impl FnMut(&mut Ui)) {
    about_fold(ui, key, tr("About this chart"), (&[], said), false, buffers, body);
}

/// [`about_output`] with the fold's own `title`, such as one that names the tax years of the figures inside it (#660,
/// [`crate::projection::about_title`]).
pub fn about_output_titled(
    ui: &mut Ui,
    key: &str,
    title: &str,
    said: &[String],
    buffers: &mut Buffers,
    body: impl FnMut(&mut Ui),
) {
    about_fold(ui, key, title, (&[], said), false, buffers, body);
}

/// The fold "About this chart" under the chart kept under `key` ([`ChartNotes::Folded`]), a timeline or a series
/// chart: a line outside it counts `warnings` and `undated` ([`about_count`]) when `count` is set, as it is unless the
/// screen's headline says it, and `body` draws what it holds.
fn about_fold(
    ui: &mut Ui,
    key: &str,
    title: &str,
    (warnings, undated): (&[String], &[String]),
    count: bool,
    buffers: &mut Buffers,
    mut body: impl FnMut(&mut Ui),
) {
    if let Some(line) = about_count(warnings, undated).filter(|_| count) {
        Notice::new(Tone::Warn, line).show(ui);
    }
    // What the line outside counts: the fold opens on its own when it changes.
    let said: Vec<String> = warnings.iter().chain(undated).cloned().collect();
    let warnings = said.as_slice();
    // Under the chart's key, where no field is.
    let fold = fold_key(key, "");
    let before = buffers.notes.get(&fold).cloned();
    let changed = before.as_ref().is_some_and(|(open, seen)| !open && seen.as_slice() != warnings);
    let opens_itself = changed && !warnings.is_empty();
    let mut open = before.as_ref().is_some_and(|(open, _)| *open) || opens_itself;
    Section::new(title.to_owned()).id_salt(&fold).open(Bind::bound(&mut open)).show(ui, |ui, _| body(ui));
    if pass::real(ui.ctx()) {
        buffers.notes.insert(fold, (open, warnings.to_vec()));
        if opens_itself {
            let said = trf("{fold} is open: what it warns of changed.", &[("fold", title)]);
            pass::announce(ui.ctx(), || [said]);
        }
    }
}

/// What a timeline's panel holds under its title.
fn timeline_body(
    ui: &mut Ui,
    key: &str,
    heading: &str,
    rows: &[DatedRow],
    buffers: &mut Buffers,
    reading: bool,
) -> Option<Id> {
    let items: Vec<Vec<TimelineItem<'_>>> = rows
        .iter()
        .map(|r| r.items.iter().map(|i| TimelineItem { label: &i.label, start: i.start, end: i.end }).collect())
        .collect();
    let chart: Vec<TimelineRow<'_>> =
        rows.iter().zip(&items).map(|(r, items)| TimelineRow { label: &r.label, items }).collect();
    let timeline = Timeline::new(&chart);
    let entries = timeline.entries();
    if entries.is_empty() {
        Text::new(tr("Nothing is dated yet, so there is nothing to chart.")).shade(Shade::Muted).show(ui);
        return None;
    }
    // Each entry in words: its row, what it is and when, as the screen worked it out.
    let said = |entry: &TimelineEntry<'_>| {
        let when = rows
            .get(entry.row)
            .and_then(|r| r.items.iter().find(|i| i.label == entry.label))
            .map(|i| i.when.clone())
            .unwrap_or_default();
        trf("{row}, {item}: {when}", &[("row", entry.row_label), ("item", entry.label), ("when", &when)])
    };
    let summary = timeline.summary();
    let count = trn(u64::try_from(entries.len()).unwrap_or(u64::MAX), "{n} dated item", "{n} dated items");
    let rows_count = trn(u64::try_from(summary.rows.len()).unwrap_or(u64::MAX), "{n} row", "{n} rows");
    let name = trf(
        "{heading}: {items} in {rows}, from {first} to {last}.",
        &[
            ("heading", heading),
            ("items", &count),
            ("rows", &rows_count),
            ("first", &summary.earliest.map(year_text).unwrap_or_default()),
            ("last", &summary.latest.map(year_text).unwrap_or_default()),
        ],
    );
    let top = entries.len().saturating_sub(1) as f64;
    let selected = buffers.points.entry(key.to_owned()).or_insert(0.0);
    *selected = selected.clamp(0.0, top);
    let index = (selected.round().max(0.0) as usize).min(entries.len().saturating_sub(1));
    // As high as its rows need and no higher (the lead, 2026-12-15), up to the 4:1 it had: a crowded chart squeezes.
    let patterns = crate::chart::patterns(ui);
    let style = ChartStyle::from_tokens(&Env::of(ui).tokens).with_patterns(patterns);
    let high = timeline.height(ui.painter(), &style);
    let aspect = if high > 0.0 { (ui.available_width() / high).max(4.0) } else { 4.0 };
    Picture::painter(name, ThumbAspect::from_ratio(aspect), |cx: &ContentPainterCx<'_>, rect| {
        let style = ChartStyle::from_tokens(cx.style_cx().tokens).with_patterns(patterns);
        Timeline::new(&chart).paint(&cx.painter, rect, &style, &year_text, Some(index));
    })
    .extent(PictureSize::Fill)
    .show(ui);
    if reading {
        reading_line(ui);
    }
    let current = entries.get(index).map(&said).unwrap_or_default();
    let mut slider = None;
    Field::new(tr("Item shown").to_owned()).show(ui, |ui, _| {
        let shown = Slider::new(Bind::bound(selected), 0.0..=top).step(1.0).value_text(current.clone()).show(ui);
        slider = Some(shown.response.id);
    });
    Text::new(current).show(ui);
    let as_table = buffers.tables.contains(key);
    let toggle = trf("Show as table: {heading}", &[("heading", heading)]);
    if flat(ui, |ui| {
        ToggleButton::new(toggle, Bind::given(as_table)).icon(flat::TABLE_OFF).on_icon(flat::TABLE_ON).show(ui)
    })
    .clicks
        > 0
    {
        if as_table {
            buffers.tables.remove(key);
        } else {
            buffers.tables.insert(key.to_owned());
        }
    }
    if as_table {
        let headers = vec![tr("Item").to_owned(), tr("What").to_owned(), tr("When").to_owned()];
        let table_rows: Vec<Vec<String>> = entries
            .iter()
            .map(|e| {
                let when = rows
                    .get(e.row)
                    .and_then(|r| r.items.iter().find(|i| i.label == e.label))
                    .map(|i| i.when.clone())
                    .unwrap_or_default();
                vec![e.row_label.to_owned(), e.label.to_owned(), when]
            })
            .collect();
        table(ui, &TableData { label: heading.to_owned(), headers, rows: table_rows }, &TableOptions::full_height());
    }
    slider
}

/// The removal question (C5): what the preview said the removal would change, with Remove and Keep it. Escape keeps
/// it. `Some(true)` when Remove is chosen, `Some(false)` when it is kept, `None` while it waits.
pub fn removal_question(ui: &mut Ui, removal: &PendingRemoval, title: &str) -> Option<bool> {
    let ask =
        trf("Remove {name}? This also makes the changes listed. Undo takes it all back.", &[("name", &removal.name)]);
    question(ui, removal, title, ask, tr("Remove"))
}

/// [`removal_question`] for what the screen deletes rather than removes, such as a scenario: one verb, Delete, on the
/// button that asks and in the question.
pub fn deletion_question(ui: &mut Ui, removal: &PendingRemoval, title: &str) -> Option<bool> {
    let ask =
        trf("Delete {name}? This also makes the changes listed. Undo takes it all back.", &[("name", &removal.name)]);
    question(ui, removal, title, ask, tr("Delete"))
}

/// [`removal_question`] for a reset of a tax year's figures to the built-in ones: what the preview said each changed
/// figure goes back to, with Reset beside Keep it.
pub fn reset_question(ui: &mut Ui, reset: &PendingRemoval, title: &str) -> Option<bool> {
    let ask = trf(
        "Reset the figures of {name} to the built-in ones? Each change listed is cleared. Undo takes it back.",
        &[("name", &reset.name)],
    );
    question(ui, reset, title, ask, tr("Reset"))
}

/// The question of a removal or deletion: `ask`, the changes and warnings the preview gave, and `proceed` beside Keep
/// it.
fn question(ui: &mut Ui, removal: &PendingRemoval, title: &str, ask: String, proceed: &str) -> Option<bool> {
    let mut lines: Vec<Label> = Vec::new();
    if removal.changes.is_empty() {
        lines.push(tr("Nothing else changes.").into());
    }
    lines.extend(removal.changes.iter().map(|c| Label::from(c.clone())));
    // A prompt's lines have no details line under them: each warning is its sentence alone.
    lines.extend(removal.warnings.iter().map(|w| Label::from(w.sentence.clone())));
    // The prompt keeps whether it is open in memory under its place in the page, and an answer closes it there for
    // good: each question gets a place of its own, so it opens afresh whatever became of the one before.
    ui.push_id(removal.serial, |ui| {
        let shown = StandardPrompt::custom(ask)
            .title(title.to_owned())
            .lines(lines)
            .button(PromptChoice::Proceed, proceed.to_owned())
            .button(PromptChoice::Cancel, tr("Keep it"))
            // Enter keeps it: removing takes a deliberate choice.
            .default_choice(PromptChoice::Cancel)
            .show(ui);
        shown.answer.map(|answer| answer.choice == PromptChoice::Proceed)
    })
    .inner
}

/// The notes above a screen that reads the household: that it is a sample, and in the what-if mode how many held edits
/// the screen shows applied, and the first the copy refused.
pub fn reading_notices(ui: &mut Ui, reading: &Reading) {
    if reading.household.sample {
        Text::new(tr("This is a sample household, not a real one.")).shade(Shade::Muted).show(ui);
    }
    what_if_notices(ui, reading);
}

/// [`reading_notices`] without the sample note, for a screen whose header has said it (#560).
pub fn what_if_notices(ui: &mut Ui, reading: &Reading) {
    if let Some(replayed) = &reading.what_if {
        what_if_notice(ui, replayed);
    }
}

/// The what-if mode's note above a screen that shows a copy of the household: how many held edits the copy has
/// applied, and the first it refused.
pub fn what_if_notice(ui: &mut Ui, replayed: &Replayed) {
    let mut notice = Notice::new(
        Tone::Info,
        trn(
            u64::try_from(replayed.applied).unwrap_or(u64::MAX),
            "What-if: this screen shows the household with {n} held edit applied. Nothing is saved.",
            "What-if: this screen shows the household with {n} held edits applied. Nothing is saved.",
        ),
    );
    if let Some(refused) = &replayed.refused {
        notice = notice.lines([refused.clone()]);
    }
    notice.show(ui);
}

/// A form under a heading that names it, as a group of that name, so two forms' fields of the same label (the add form's
/// Name and the shown item's Name) are told apart by a screen reader. The heading is at outline `level`: 2 for the
/// selected item's form, one below its section's heading for a form inside a section ([`crate::outline`]).
///
/// The body may run twice in a pass (craft's measuring run, then the real run): what it returns is the real run's.
pub fn form<R: Default>(ui: &mut Ui, level: usize, name: &str, mut body: impl FnMut(&mut Ui) -> R) -> R {
    outline::heading_at(ui, name.to_owned(), level);
    FieldGroup::new(name.to_owned()).show(ui, |ui, _| body(ui)).inner.unwrap_or_default()
}

/// The key a form's field `n` keeps what is typed under: the form's prefix and the field's number. A form's prefix is
/// the item's id, or a mark of its own for a new item, so two forms never share a field.
pub fn field_key(prefix: &str, n: u8) -> String {
    format!("{prefix}/{n}")
}

/// A choice made that waits for its value. The Spending screen's expense fields share it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// A date switched to a month or to an age, waiting for it.
    Boundary(Pick),
    /// A rise switched to a fixed yearly rate, waiting for the rate.
    FixedRate,
}

/// What a date in a plan is, as its field offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    PlanStart,
    PlanEnd,
    Date,
    Retirement(String),
    Death(String),
    Age(String),
    /// Months before a person's death.
    BeforeDeath(String),
    /// A milestone the pack sets for a person: the person and the code.
    Milestone(String, String),
    /// When a debt is cleared.
    DebtCleared(String),
    /// Months from an event's start or end.
    Event(String, EventEdge),
    /// A kind of date this screen shows but can't set.
    Other,
}

impl Pick {
    /// What `boundary` is.
    fn of(boundary: &Boundary) -> Pick {
        match boundary {
            Boundary::PlanStart => Pick::PlanStart,
            Boundary::PlanEnd => Pick::PlanEnd,
            Boundary::Date(_) => Pick::Date,
            Boundary::AtRetirement(who) => Pick::Retirement(who.clone()),
            Boundary::AtDeath(who) => Pick::Death(who.clone()),
            Boundary::AtAge(Who::Person(who), _) => Pick::Age(who.clone()),
            Boundary::BeforeDeath { who, .. } => Pick::BeforeDeath(who.clone()),
            Boundary::Milestone { who, code } => Pick::Milestone(who.clone(), code.clone()),
            Boundary::DebtCleared(debt) => Pick::DebtCleared(debt.clone()),
            Boundary::Event { id, edge, .. } => Pick::Event(id.clone(), *edge),
            Boundary::AtAge(Who::Dependant(_), _) => Pick::Other,
        }
    }

    /// Whether this is a date anchored to a death before it, a milestone, a debt or an event: one a field offers only
    /// with the names of what it can be anchored to.
    fn anchored(&self) -> bool {
        matches!(self, Pick::BeforeDeath(_) | Pick::Milestone(..) | Pick::DebtCleared(_) | Pick::Event(..))
    }

    /// The boundary a pick that needs no value is.
    fn whole(&self) -> Option<Boundary> {
        match self {
            Pick::PlanStart => Some(Boundary::PlanStart),
            Pick::PlanEnd => Some(Boundary::PlanEnd),
            Pick::Retirement(who) => Some(Boundary::AtRetirement(who.clone())),
            Pick::Death(who) => Some(Boundary::AtDeath(who.clone())),
            Pick::Milestone(who, code) => Some(Boundary::Milestone { who: who.clone(), code: code.clone() }),
            Pick::DebtCleared(debt) => Some(Boundary::DebtCleared(debt.clone())),
            Pick::Date | Pick::Age(_) | Pick::BeforeDeath(_) | Pick::Event(..) | Pick::Other => None,
        }
    }
}

/// What the fields of a form need besides the item: the household's people and their names, the buffers and the
/// choices held.
pub(super) struct Ctx<'a> {
    pub(super) people: &'a [PersonRow],
    pub(super) names: &'a BTreeMap<String, String>,
    pub(super) buffers: &'a mut Buffers,
    pub(super) held: &'a mut BTreeMap<String, Held>,
    /// What a date can be anchored to besides the plan and the people: months before a death, the pack's milestones,
    /// debts cleared and events. `None` where the screen doesn't offer them: such a date is then shown in words.
    pub(super) anchors: Option<&'a Anchors>,
}

/// A date in a plan, labelled `label`: the start or the end of the plan, a month, or a person's retirement, age or
/// death. Where the screen gives `cx.anchors`, also months before a person's death, a milestone the pack sets, a debt
/// cleared, or months from an event's start or end. A switch to a date that needs a value is held until it is typed. A
/// kind of date the field can't set is shown in words. The new date when one is complete.
pub(super) fn boundary_field(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    label: &str,
    key: &str,
    current: &Boundary,
) -> Option<Boundary> {
    let set = Pick::of(current);
    let held = |held: &BTreeMap<String, Held>| match held.get(key) {
        Some(Held::Boundary(pick)) => pick.clone(),
        _ => set.clone(),
    };
    let shown = held(cx.held);
    let mut entries =
        vec![Entry::new(Pick::PlanStart, tr("The start of the plan")), Entry::new(Pick::Date, tr("A month"))];
    for person in cx.people {
        let name = person.name.as_str();
        let retires = trf("{person}'s retirement", &[("person", name)]);
        entries.push(Entry::new(Pick::Retirement(person.id.clone()), retires));
        entries.push(Entry::new(Pick::Age(person.id.clone()), trf("{person} at an age", &[("person", name)])));
        entries.push(Entry::new(Pick::Death(person.id.clone()), trf("{person}'s death", &[("person", name)])));
        if cx.anchors.is_some() {
            let before = trf("Months before {person}'s death", &[("person", name)]);
            entries.push(Entry::new(Pick::BeforeDeath(person.id.clone()), before));
        }
    }
    if let Some(anchors) = cx.anchors {
        for ((who, code), words) in &anchors.milestones {
            entries.push(Entry::new(Pick::Milestone(who.clone(), code.clone()), words.clone()));
        }
        for (id, name) in &anchors.debts {
            entries.push(Entry::new(Pick::DebtCleared(id.clone()), trf("When {debt} is cleared", &[("debt", name)])));
        }
        for (id, name) in &anchors.events {
            let from_start = trf("Months from the start of {event}", &[("event", name)]);
            entries.push(Entry::new(Pick::Event(id.clone(), EventEdge::Start), from_start));
            if anchors.open_events.contains(id) {
                continue;
            }
            let from_end = trf("Months from the end of {event}", &[("event", name)]);
            entries.push(Entry::new(Pick::Event(id.clone(), EventEdge::End), from_end));
        }
    }
    entries.push(Entry::new(Pick::PlanEnd, tr("The end of the plan")));
    // A date set to what the household no longer offers, or that this field can't set, is still shown, in words.
    if !entries.iter().any(|e| e.value() == Some(&set)) {
        let names = match cx.anchors {
            Some(anchors) => anchors.names.clone(),
            None => Names::with_people(cx.names.clone()),
        };
        entries.push(Entry::new(set.clone(), boundary_words(current, &names)));
    }
    // Without the anchors the field can show such a date but not set one.
    let settable = |pick: &Pick| *pick != Pick::Other && (cx.anchors.is_some() || !pick.anchored());
    let mut out = None;
    if let Some(picked) = choice(ui, label, shown.clone(), &entries)
        && picked != shown
    {
        cx.held.remove(key);
        match picked.whole() {
            Some(boundary) => out = Some(boundary),
            None if picked != set && settable(&picked) => {
                cx.held.insert(key.to_owned(), Held::Boundary(picked));
            }
            None => {}
        }
    }
    let now = held(cx.held);
    match now {
        Pick::Date => {
            let now = match current {
                Boundary::Date(month) => Some(*month),
                _ => None,
            };
            // The month field says how to type it under itself (#470), so no second hint stands above it.
            let field = trf("{field}: month", &[("field", label)]);
            if let Some(month) = month_field(ui, &field, cx.buffers, &field_key(key, 1), now) {
                cx.held.remove(key);
                out = Some(Boundary::Date(month));
            }
        }
        Pick::Age(who) => {
            let now = match current {
                Boundary::AtAge(Who::Person(was), age) if *was == who => Some(f64::from(*age)),
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the age: {field} changes once it is typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: age", &[("field", label)]);
            let age_key = field_key(key, 2);
            let input = NumberInput::new(&field, &age_key, now, Number::Whole(Some(tr("years"))))
                .range(Some(0.0), Some(120.0))
                .required();
            if let Some(Some(age)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                out = Some(Boundary::AtAge(Who::Person(who), age.round().clamp(0.0, 120.0) as u8));
            }
        }
        Pick::BeforeDeath(who) if settable(&Pick::BeforeDeath(who.clone())) => {
            let now = match current {
                Boundary::BeforeDeath { who: was, months } if *was == who => Some(f64::from(*months)),
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the months: {field} changes once they are typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: months before the death", &[("field", label)]);
            let months_key = field_key(key, 6);
            let input = NumberInput::new(&field, &months_key, now, Number::Whole(Some(tr("months"))))
                .range(Some(1.0), Some(1200.0))
                .required();
            if let Some(Some(months)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                out = Some(Boundary::BeforeDeath { who, months: months.round().clamp(1.0, 1200.0) as u32 });
            }
        }
        Pick::Event(id, edge) if settable(&Pick::Event(id.clone(), edge)) => {
            let now = match current {
                Boundary::Event { id: was, edge: was_edge, offset_months } if *was == id && *was_edge == edge => {
                    Some(f64::from(*offset_months))
                }
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the months: {field} changes once they are typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: months from the event", &[("field", label)]);
            let offset_key = field_key(key, 7);
            let input = NumberInput::new(&field, &offset_key, now, Number::Whole(Some(tr("months"))))
                .range(Some(-1200.0), Some(1200.0))
                .help(tr("A negative number is months before."))
                .required();
            if let Some(Some(offset)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                let offset_months = offset.round().clamp(-1200.0, 1200.0) as i32;
                out = Some(Boundary::Event { id, edge, offset_months });
            }
        }
        pick if !settable(&pick) => {
            Text::new(tr("This kind of date can't be changed on this screen yet.")).shade(Shade::Muted).show(ui);
        }
        _ => {}
    }
    out
}

/// `pack` with a pack form's `edits` made: an emptied field taken out.
pub(super) fn merged(pack: &Value, edits: Vec<(String, Value)>) -> Value {
    let mut map = pack.as_object().cloned().unwrap_or_default();
    for (name, value) in edits {
        if value.is_null() {
            map.remove(&name);
        } else {
            map.insert(name, value);
        }
    }
    Value::Object(map)
}

/// The remove button of an item chosen, labelled `label`, which asks first: its id, and whether it was pressed. The
/// task screens share it.
pub(super) fn ask_remove_button(ui: &mut Ui, label: &str) -> (Id, bool) {
    let remove = flat::icon_button(label.to_owned(), flat::REMOVE)
        .description(tr("Shows what removing it would change, and asks before anything is removed."))
        .show(ui);
    (remove.response.id, remove.clicks > 0)
}
