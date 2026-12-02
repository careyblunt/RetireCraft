//! The projection screen (docs/07 §11.2, §11.4): a scenario's assumptions as a form generated from the pack's fields,
//! and the result as a chart, a year-by-year readout and the figures behind it, with the disclaimer (R18).
//!
//! The screen holds a draft of the scenario's pack values. A committed edit runs `project` again through the ops
//! registry with the draft as its `scenario_pack`; nothing is saved (docs/07 §9.1). Until Monte Carlo is wired the
//! result is one deterministic path, and the screen says so rather than drawing it as a fan (rule 15).

use crate::i18n::{region, tr, tr_text, trf};
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::notices::Notice;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::text::NumberField;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{Fan, FanStyle};
use retirecraft_money::{Currency, Money, Style};
use retirecraft_ops::project::{FieldOut, Method, Output, PeriodOut};
use retirecraft_ops::{OpError, Session};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Why the last run gave no result: the operation's stable code, and each problem with its path.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// The stable code of the error (`OpError::code`).
    pub code: String,
    /// The path and the English message of each problem, for `invalid_plan`.
    pub issues: Vec<(String, String)>,
}

impl Failure {
    fn of(error: &OpError) -> Failure {
        Failure {
            code: error.code().to_owned(),
            issues: error.issues().iter().map(|issue| (issue.path.clone(), issue.message.clone())).collect(),
        }
    }
}

/// The projection screen of one scenario of one household.
pub struct ProjectionScreen {
    session: Session,
    household: String,
    scenario: String,
    /// The pack values edited and not saved, by field name.
    draft: Map<String, Value>,
    /// What each number field holds as shown (a rate as a percentage), kept between frames: a field writes what is
    /// typed as it is typed, and the projection runs again when the edit commits.
    inputs: BTreeMap<String, Option<f64>>,
    /// The last result that ran.
    output: Option<Output>,
    /// Why the last run failed, while it stands.
    failure: Option<Failure>,
    /// The period the year slider is on.
    selected: f64,
}

impl ProjectionScreen {
    /// The screen of `scenario` of `household`, which `session` holds or reads from its data folder, run once.
    pub fn new(session: Session, household: impl Into<String>, scenario: impl Into<String>) -> Self {
        let mut screen = ProjectionScreen {
            session,
            household: household.into(),
            scenario: scenario.into(),
            draft: Map::new(),
            inputs: BTreeMap::new(),
            output: None,
            failure: None,
            selected: 0.0,
        };
        screen.run();
        screen
    }

    /// The result shown, if a run succeeded.
    pub fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }

    /// Why the last run failed, if it did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Sets the pack field `name` of the draft to `value` and runs the projection again: what a committed edit of
    /// the form does, and what an automation script calls in its place.
    pub fn set_field(&mut self, name: &str, value: Value) {
        self.draft.insert(name.to_owned(), value);
        self.run();
    }

    /// Runs `project` through the ops registry with the draft. A failure keeps the last result on screen beside it.
    fn run(&mut self) {
        let mut args = json!({ "household": self.household, "scenario": self.scenario });
        if !self.draft.is_empty() {
            let mut pack = self.output.as_ref().map(|o| o.scenario_pack.clone()).unwrap_or_else(|| json!({}));
            if let Value::Object(fields) = &mut pack {
                fields.extend(self.draft.clone());
            }
            if let Value::Object(object) = &mut args {
                object.insert("scenario_pack".to_owned(), pack);
            }
        }
        let result = retirecraft_ops::call(&mut self.session, retirecraft_ops::project::NAME, args)
            .and_then(|value| serde_json::from_value::<Output>(value).map_err(|e| OpError::BadArgs(e.to_string())));
        match result {
            Ok(output) => {
                let last = output.periods.len().saturating_sub(1) as f64;
                self.selected = self.selected.clamp(0.0, last);
                self.output = Some(output);
                self.failure = None;
                // The fields show the values the result ran with.
                self.inputs.clear();
            }
            Err(error) => self.failure = Some(Failure::of(&error)),
        }
    }

    /// Shows the screen.
    pub fn show(&mut self, ui: &mut Ui) {
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).show(ui, |ui, _| {
            // The body may run twice in a pass, measuring and then real: the edits are each run's own.
            let mut edits: Vec<(String, Value)> = Vec::new();
            match &self.output {
                Some(output) => {
                    heading(ui, output);
                    form(ui, output, &self.draft, &mut self.inputs, &mut edits);
                    if let Some(failure) = &self.failure {
                        failure_notice(ui, failure);
                    }
                    result(ui, output, &mut self.selected);
                }
                None => match &self.failure {
                    Some(failure) => failure_notice(ui, failure),
                    None => {
                        Text::new(tr("No projection has run.")).show(ui);
                    }
                },
            }
            edits
        });
        // The real run's edits, once, after it (`Inner::settle`).
        let edits = shown.settle(|_, edits| std::mem::take(edits)).unwrap_or_default();
        if edits.is_empty() {
            return;
        }
        for (name, value) in edits {
            self.set_field(&name, value);
        }
        // The result changed away from the field that has the focus, so a screen reader is told (rule 21).
        let text = if self.failure.is_some() {
            tr("The projection could not run with these values.")
        } else {
            tr("Projection updated.")
        };
        announce(ui.ctx(), text, Politeness::Polite);
    }
}

/// The household and the scenario, with what kind of result this is.
fn heading(ui: &mut Ui, output: &Output) {
    Text::new(trf(
        "{household}: {scenario}",
        &[("household", &output.household.name), ("scenario", &output.scenario.name)],
    ))
    .role(TypeRole::Title)
    .show(ui);
    if output.household.sample {
        Text::new(tr("This is a sample household, not a real one.")).shade(Shade::Muted).show(ui);
    }
    match output.method {
        Method::Deterministic => {
            Notice::new(
                Tone::Info,
                tr("This is one path at the scenario's own assumptions: it shows no spread and no chance of any outcome. The range of outcomes needs Monte Carlo, which is not built yet."),
            )
            .show(ui);
        }
    }
}

/// The value a pack field has: the draft's, else the result's.
fn current<'a>(name: &str, output: &'a Output, draft: &'a Map<String, Value>) -> Option<&'a Value> {
    draft.get(name).or_else(|| output.scenario_pack.get(name))
}

/// Whether a field's condition holds for the values the form has.
fn shown(field: &FieldOut, output: &Output, draft: &Map<String, Value>) -> bool {
    let Some(condition) = &field.shown_when else { return true };
    let value = current(&condition.field, output, draft);
    let number = |v: &Value| v.as_f64();
    match condition.op.as_str() {
        "eq" => value == Some(&condition.value),
        "ne" => value != Some(&condition.value),
        op => match (value.and_then(number), number(&condition.value)) {
            (Some(a), Some(b)) => match op {
                "lt" => a < b,
                "le" => a <= b,
                "gt" => a > b,
                "ge" => a >= b,
                _ => true,
            },
            _ => true,
        },
    }
}

/// The scenario's pack fields, one control each, generated from the pack's field set (docs/07 §11.3).
fn form(
    ui: &mut Ui,
    output: &Output,
    draft: &Map<String, Value>,
    inputs: &mut BTreeMap<String, Option<f64>>,
    edits: &mut Vec<(String, Value)>,
) {
    if output.scenario_fields.is_empty() {
        return;
    }
    Text::new(tr("Assumptions")).role(TypeRole::Heading).show(ui);
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for field in output.scenario_fields.iter().filter(|f| shown(f, output, draft)) {
            field_control(ui, field, current(&field.name, output, draft), inputs, edits);
        }
    });
}

fn field_control(
    ui: &mut Ui,
    field: &FieldOut,
    value: Option<&Value>,
    inputs: &mut BTreeMap<String, Option<f64>>,
    edits: &mut Vec<(String, Value)>,
) {
    let label = tr_text(&field.label);
    let number = value.and_then(Value::as_f64);
    match field.kind.as_str() {
        "rate" => {
            // A rate is kept as a share and shown as a percentage.
            let shown = inputs.entry(field.name.clone()).or_insert_with(|| number.map(|v| v * 100.0));
            let range = field.min.unwrap_or(0.0) * 100.0..=field.max.unwrap_or(1.0) * 100.0;
            let out = Field::new(label.clone()).show(ui, |ui, _| {
                NumberField::new(label.clone(), Bind::bound(&mut *shown)).range(range.clone()).unit("%").show(ui)
            });
            if let Some(Some(Some(v))) = out.inner.map(|o| o.edit.events.committed().copied()) {
                edits.push((field.name.clone(), json!(v / 100.0)));
            }
        }
        "money" | "integer" => {
            let shown = inputs.entry(field.name.clone()).or_insert(number);
            let whole = field.kind == "integer";
            let range = field.min.unwrap_or(f64::MIN)..=field.max.unwrap_or(f64::MAX);
            let out = Field::new(label.clone()).show(ui, |ui, _| {
                NumberField::new(label.clone(), Bind::bound(&mut *shown))
                    .range(range.clone())
                    .whole_only(whole)
                    .show(ui)
            });
            if let Some(Some(Some(v))) = out.inner.map(|o| o.edit.events.committed().copied()) {
                let value = if whole { json!(v.round() as i64) } else { json!(v) };
                edits.push((field.name.clone(), value));
            }
        }
        "bool" => {
            let mut on = value.and_then(Value::as_bool).unwrap_or(false);
            let out = Checkbox::new(Bind::bound(&mut on)).label(label).show(ui);
            if let Some(v) = out.events.committed() {
                edits.push((field.name.clone(), json!(*v)));
            }
        }
        _ => {
            // Choices, dates, text and groups have no control here yet: say so rather than hide them (rule 15).
            Text::new(trf("{field} can't be changed on this screen yet.", &[("field", &label)]))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
}

/// Why the last run failed, in words for the person, with each problem's path.
fn failure_notice(ui: &mut Ui, failure: &Failure) {
    let text = match failure.code.as_str() {
        "invalid_plan" => {
            let lines: Vec<String> = failure
                .issues
                .iter()
                .map(|(path, message)| {
                    if path.is_empty() {
                        tr_text(message)
                    } else {
                        trf("{path}: {message}", &[("path", path), ("message", &tr_text(message))])
                    }
                })
                .collect();
            trf("These values can't be projected. {problems}", &[("problems", &lines.join(" "))])
        }
        "household_not_found" => tr("The household was not found.").to_owned(),
        "scenario_not_found" => tr("The household has no such scenario.").to_owned(),
        "unknown_pack" => tr("This build has no rules for the household's country.").to_owned(),
        code => trf("The projection could not run ({code}).", &[("code", code)]),
    };
    Notice::new(Tone::Warn, text).show(ui);
}

/// Writes money in the result's currency for the region in use.
fn money(output: &Output, amount: f64, style: Style) -> String {
    match Currency::from_code(&output.currency).ok().and_then(|c| Money::format(amount, c, &region(), style).ok()) {
        Some(text) => text,
        None => format!("{amount:.0} {}", output.currency),
    }
}

/// What a screen reader hears for one period, and what the year slider says.
fn point_text(output: &Output, period: &PeriodOut) -> String {
    let ages: Vec<String> = period.ages.iter().map(u16::to_string).collect();
    let mut text = trf(
        "Tax year {year}, age {age}: net worth {net_worth}, income {income}, spending {spending}, tax {tax}.",
        &[
            ("year", &period.label),
            ("age", &ages.join(", ")),
            ("net_worth", &money(output, period.net_worth, Style::NoMinor)),
            ("income", &money(output, period.income, Style::NoMinor)),
            ("spending", &money(output, period.expenses, Style::NoMinor)),
            ("tax", &money(output, period.taxes, Style::NoMinor)),
        ],
    );
    if period.shortfall > 0.0 {
        text.push(' ');
        text.push_str(&trf("Shortfall {amount}.", &[("amount", &money(output, period.shortfall, Style::NoMinor))]));
    }
    text
}

/// The chart, the year slider, the summary, the figures and the disclaimer.
fn result(ui: &mut Ui, output: &Output, selected: &mut f64) {
    let labels: Vec<String> = output.periods.iter().map(|p| p.label.clone()).collect();
    let path: Vec<f64> = output.periods.iter().map(|p| p.net_worth).collect();
    let (Some(first), Some(last)) = (output.periods.first(), output.periods.last()) else {
        Text::new(tr("The projection has no tax years.")).show(ui);
        return;
    };
    let basis = if output.real { tr("in today's money") } else { tr("in the money of each year") };
    Text::new(trf("Net worth, {basis}", &[("basis", basis)])).role(TypeRole::Heading).show(ui);

    let index = (selected.round().max(0.0) as usize).min(path.len().saturating_sub(1));
    let peak = path.iter().copied().fold(f64::MIN, f64::max);
    // The chart's name says what it shows in words, so a screen reader gets the picture's content (rule 21).
    let summary = trf(
        "Chart of net worth on one deterministic path, from tax year {first} to {last}: {start} at the start, highest {peak}, {end} at the end.",
        &[
            ("first", &first.label),
            ("last", &last.label),
            ("start", &money(output, first.net_worth, Style::NoMinor)),
            ("peak", &money(output, peak, Style::NoMinor)),
            ("end", &money(output, last.net_worth, Style::NoMinor)),
        ],
    );
    let axis = |v: f64| money(output, v, Style::Compact);
    Picture::painter(summary, ThumbAspect::new(3, 1), |cx: &ContentPainterCx<'_>, rect| {
        let style = FanStyle::from_tokens(cx.style_cx().tokens);
        Fan::new(&labels).line(&path).paint(&cx.painter, rect, &style, &axis, Some(index));
    })
    .extent(PictureSize::Fill)
    .show(ui);

    let current = output.periods.get(index).map(|p| point_text(output, p)).unwrap_or_default();
    let top = path.len().saturating_sub(1) as f64;
    Field::new(tr("Tax year")).show(ui, |ui, _| {
        Slider::new(Bind::bound(selected), 0.0..=top).step(1.0).value_text(current.clone()).show(ui);
    });
    Text::new(current).show(ui);

    match &output.summary.first_shortfall {
        Some(year) => Text::new(trf("Spending can't be paid in full from tax year {year}.", &[("year", &year.label)])),
        None => Text::new(tr("Spending is paid in full in every tax year.")),
    }
    .show(ui);
    Text::new(trf(
        "Tax over the whole plan: {amount}.",
        &[("amount", &money(output, output.summary.total_tax, Style::NoMinor))],
    ))
    .show(ui);

    for warning in &output.warnings {
        let year = warning.tax_year.as_ref().map(|y| y.label.as_str()).unwrap_or_default();
        let text = match warning.code.as_str() {
            "depleted" => trf("The savings run out in tax year {year}.", &[("year", year)]),
            code if year.is_empty() => trf("Warning: {code}", &[("code", code)]),
            code => trf("Warning: {code}, tax year {year}", &[("code", code), ("year", year)]),
        };
        Notice::new(Tone::Warn, text).show(ui);
    }

    // The figures the result rests on, with their tax years and sources (R18).
    Text::new(tr("Figures used")).role(TypeRole::Heading).show(ui);
    for year in &output.figures.years {
        let sources: Vec<String> = year.sources.iter().map(|s| format!("{}, {}", s.document, s.section)).collect();
        Text::new(trf(
            "Tax year {year}, revision {revision}: {sources}",
            &[("year", &year.label), ("revision", &year.revision.to_string()), ("sources", &sources.join("; "))],
        ))
        .show(ui);
    }
    if output.figures.edited {
        Text::new(tr("Some of these figures were changed by you.")).show(ui);
    }
    Text::new(tr_text(&output.disclaimer)).shade(Shade::Muted).show(ui);
}
