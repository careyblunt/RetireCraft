//! The controls a series chart offers over its picture (#536, epic #533 F1, F4): a switch for each layer, in the
//! legend's order, that hides or shows it, "Show all layers" while one is hidden, and the years shown, when the screen
//! offers a range besides the whole plan. A screen opts in with [`ChartParts::controls`]; a chart without them shows
//! every layer over every period, as before.
//!
//! What the controls are set to is the view only: it is kept with the screen's chart state, under the chart's key
//! ([`Buffers::chart_view`]), and never written to the household. It is kept by the layers' and the range's names, so
//! it holds when the screen shows another plan, as the slider and "Show as table" do; a name the other plan's chart
//! has not is passed over.
//!
//! A hidden layer stays in the legend, marked hidden by more than colour: its swatch emptied and crossed, its name
//! struck through, and its switch off, with the icon of an eye struck through. The picture, the summary in words, the
//! readout and the table leave it out, and the summary names it. A stacked chart's total, and its line of the total
//! ([`Overline::Total`]), are of what is shown, and say so. The slider and the table follow the years shown.
//!
//! Each switch, "Show all layers" and the years shown are reached by Tab after the chart's heading and before the
//! picture. A change is said through a live region: the switch keeps the focus, but what it changed is the picture.
//!
//! Money basis (R6) and a person filter (F3) are not here yet: no screen's chart has its series in both bases, or by
//! person, so neither switch would have anything to switch.

use super::chart_parts::ChartParts;
use super::data::HouseholdData;
use super::fields::{Buffers, SeriesChart};
use crate::flat::{self, flat};
use crate::i18n::{tr, trf};
use crate::pass;
use craft::egui::Ui;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::pickers::Select;
use retirecraft_charts::{AxisRow, Divider, EventMark, Overline, Series, Stage};
use std::collections::BTreeSet;

/// A run of periods a chart can be narrowed to, from `first` to `last`, named in the app's words, such as "Next ten
/// years".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartRange {
    /// Its name, as the choice of years shown offers it.
    pub label: String,
    /// The first period in it.
    pub first: usize,
    /// The last period in it, at or after `first`.
    pub last: usize,
}

/// The controls a chart offers over its picture: the layer switches always, and the choice of years shown when the
/// screen gives `ranges` besides the whole plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChartControls<'a> {
    /// The ranges the screen offers besides the whole plan, which is always offered first.
    pub ranges: &'a [ChartRange],
}

/// What a chart's controls are set to: the view only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartView {
    /// The names of the layers hidden.
    pub hidden: BTreeSet<String>,
    /// The name of the range shown; `None` for the whole plan.
    pub range: Option<String>,
}

impl ChartView {
    /// The first period shown and how many are, of `periods`: the range chosen when the chart offers it among
    /// `ranges` and it falls within the periods, else every period.
    pub fn span(&self, ranges: &[ChartRange], periods: usize) -> (usize, usize) {
        let chosen = self.range.as_ref().and_then(|name| ranges.iter().find(|r| &r.label == name));
        match chosen {
            Some(r) if r.first <= r.last && r.first < periods => (r.first, (r.last.min(periods - 1) - r.first) + 1),
            _ => (0, periods),
        }
    }
}

/// `values` from `first`, at most `len` of them.
fn cut<T>(values: &[T], first: usize, len: usize) -> &[T] {
    let rest = values.get(first..).unwrap_or(&[]);
    rest.get(..len.min(rest.len())).unwrap_or(rest)
}

/// The line over the stacks as shown.
#[derive(Clone, Debug)]
enum ShownLine<'a> {
    /// The total of the layers shown, under its name.
    Total(String),
    /// A series of its own, cut to the periods shown.
    Series(&'a str, &'a [f64]),
    /// Hidden: it stays in the legend, with no values.
    Hidden(&'a str),
}

/// A chart as its controls show it: the periods in the range, each layer with its values or, hidden, with none, and
/// the parts cut to the range and counted from its first period.
#[derive(Clone, Debug)]
pub struct Shown<'a> {
    /// The first period shown, in the chart's own count.
    pub first: usize,
    /// The labels of the periods shown.
    pub labels: &'a [String],
    /// Each series in the chart's order: its name and its values in the periods shown, none when it is hidden.
    layers: Vec<(&'a str, &'a [f64])>,
    /// The names of the layers hidden, in the legend's order.
    hidden: Vec<&'a str>,
    /// The legend's entries drawn hidden: a series' index, or the series' count for the line.
    legend_hidden: Vec<usize>,
    line: Option<ShownLine<'a>>,
    divider: Option<Divider<'a>>,
    events: Vec<EventMark<'a>>,
    stages: Vec<Stage<'a>>,
    rows: Vec<AxisRow<'a>>,
    places: &'a [f64],
}

impl<'a> Shown<'a> {
    /// `chart` as `view` shows it, with the ranges `ranges` its screen offers.
    pub fn of(chart: &SeriesChart<'a>, view: &ChartView, ranges: &[ChartRange]) -> Shown<'a> {
        let parts = chart.parts;
        let (first, len) = view.span(ranges, chart.labels.len());
        let end = first + len;
        let is_hidden = |name: &str| view.hidden.contains(name);
        let layers: Vec<(&'a str, &'a [f64])> = chart
            .series
            .iter()
            .map(|(name, values)| {
                let values: &'a [f64] = if is_hidden(name) { &[] } else { cut(values, first, len) };
                (name.as_str(), values)
            })
            .collect();
        let mut hidden: Vec<&'a str> = layers.iter().map(|(name, _)| *name).filter(|n| is_hidden(n)).collect();
        let mut legend_hidden: Vec<usize> =
            layers.iter().enumerate().filter(|(_, (name, _))| is_hidden(name)).map(|(i, _)| i).collect();
        let any_hidden = !hidden.is_empty();
        let line = parts.line.map(|line| {
            let name = line.label();
            if is_hidden(name) {
                hidden.push(name);
                legend_hidden.push(layers.len());
                return ShownLine::Hidden(name);
            }
            match line {
                Overline::Total(name) if any_hidden => {
                    ShownLine::Total(trf("{line} (of what is shown)", &[("line", name)]))
                }
                Overline::Total(name) => ShownLine::Total(name.to_owned()),
                Overline::Series(s) => ShownLine::Series(s.label, cut(s.values, first, len)),
            }
        });
        let events = parts
            .events
            .iter()
            .filter(|e| (first..end).contains(&e.period))
            .map(|e| EventMark { period: e.period - first, label: e.label })
            .collect();
        let stages = parts
            .stages
            .iter()
            .filter(|s| s.first <= s.last && s.first < end && s.last >= first)
            .map(|s| Stage { label: s.label, first: s.first.saturating_sub(first), last: s.last.min(end - 1) - first })
            .collect();
        let rows = parts.ages.iter().map(|r| AxisRow { label: r.label, values: cut(r.values, first, len) }).collect();
        let divider = parts.divider.map(|d| Divider { at: d.at.saturating_sub(first).min(len), label: d.label });
        Shown {
            first,
            labels: cut(chart.labels, first, len),
            layers,
            hidden,
            legend_hidden,
            line,
            divider,
            events,
            stages,
            rows,
            places: cut(parts.places, first, len),
        }
    }

    /// Each series as the chart draws it, in the chart's order: a hidden one holds no values, so it keeps its place,
    /// fill and pattern, and draws nothing.
    pub fn series(&self) -> Vec<Series<'_>> {
        self.layers.iter().map(|(label, values)| Series { label, values }).collect()
    }

    /// The parts as shown: cut to the periods shown, counted from the first of them, the line's name saying it is the
    /// total of what is shown when a layer is hidden.
    pub fn parts(&self) -> ChartParts<'_> {
        let line = self.line.as_ref().map(|line| match line {
            ShownLine::Total(name) => Overline::Total(name),
            ShownLine::Series(label, values) => Overline::Series(Series { label, values }),
            ShownLine::Hidden(label) => Overline::Series(Series { label, values: &[] }),
        });
        ChartParts {
            line,
            divider: self.divider,
            events: &self.events,
            stages: &self.stages,
            ages: &self.rows,
            places: self.places,
            controls: None,
        }
    }

    /// The names of the layers hidden, in the legend's order.
    pub fn hidden(&self) -> &[&'a str] {
        &self.hidden
    }

    /// The legend's entries the chart draws hidden: a series' index, or the series' count for the line.
    pub fn legend_hidden(&self) -> &[usize] {
        &self.legend_hidden
    }

    /// Whether the layer named `name` is hidden.
    pub fn is_hidden(&self, name: &str) -> bool {
        self.hidden.contains(&name)
    }

    /// Whether the line over the stacks is hidden.
    pub fn line_hidden(&self) -> bool {
        matches!(self.line, Some(ShownLine::Hidden(_)))
    }
}

/// The names of `chart`'s layers in the legend's order: its series, then its line.
fn layers<'a>(chart: &SeriesChart<'a>) -> Vec<&'a str> {
    chart.series.iter().map(|(name, _)| name.as_str()).chain(chart.parts.line.map(|l| l.label())).collect()
}

/// Draws the row of `controls` over `chart`, kept under `key`, and returns what they are set to after this pass: a
/// switch for each layer, "Show all layers" while one is hidden, and the years shown when the screen offers a range.
/// Each change is said through a live region.
pub(super) fn controls_row(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    controls: ChartControls<'_>,
    buffers: &mut Buffers,
) -> ChartView {
    let mut view = buffers.chart_view(key);
    let names = layers(chart);
    let mut said: Option<String> = None;
    Row::new().wrap(true).gap(Gap::Tight).show(ui, |ui, _| {
        flat(ui, |ui| {
            let mut first = None;
            for name in &names {
                let on = !view.hidden.contains(*name);
                let switch = ToggleButton::new((*name).to_owned(), Bind::given(on))
                    .icon(flat::LAYER_HIDDEN)
                    .on_icon(flat::LAYER_SHOWN)
                    .show(ui);
                first.get_or_insert_with(|| switch.response.clone());
                if switch.clicks > 0 {
                    if on {
                        view.hidden.insert((*name).to_owned());
                        said = Some(trf("{layer} hidden", &[("layer", name)]));
                    } else {
                        view.hidden.remove(*name);
                        said = Some(trf("{layer} shown", &[("layer", name)]));
                    }
                }
            }
            if names.iter().any(|n| view.hidden.contains(*n)) {
                let all = flat::icon_button(tr("Show all layers"), flat::LAYER_SHOWN)
                    .description(tr("Shows every layer of the chart again."))
                    .show(ui);
                if all.clicks > 0 {
                    view.hidden.clear();
                    said = Some(tr("Every layer shown").to_owned());
                    // The button goes once nothing is hidden: the focus goes to the first switch, not out of the chart.
                    if let Some(first) = &first
                        && pass::real(ui.ctx())
                    {
                        first.request_focus();
                    }
                }
            }
        });
        if !controls.ranges.is_empty() {
            let whole = tr("Whole plan");
            let mut entries = vec![Entry::new(String::new(), whole.to_owned())];
            entries.extend(controls.ranges.iter().map(|r| Entry::new(r.label.clone(), r.label.clone())));
            let now = view.range.clone().filter(|r| controls.ranges.iter().any(|c| &c.label == r)).unwrap_or_default();
            // In the switches' row, its label beside it, so the controls take one line (the tiles stay in view).
            Text::new(tr("Years shown:")).show(ui);
            let mut picked = now.clone();
            Select::new(tr("Years shown").to_owned(), Bind::bound(&mut picked), &entries).show(ui);
            if picked != now {
                said = Some(trf(
                    "Years shown: {range}",
                    &[("range", if picked.is_empty() { whole } else { picked.as_str() })],
                ));
                view.range = (!picked.is_empty()).then_some(picked);
            }
        }
    });
    if let Some(said) = said {
        pass::announce(ui.ctx(), || [said]);
    }
    buffers.set_chart_view(key, view.clone());
    view
}

/// The ranges a plan's chart over periods starting at `starts` (each `YYYY-MM`) offers: to each person's retirement
/// in `scenario` of `household`, in household order, when it falls within the periods and before the last; and the
/// next ten years, when the plan is longer.
pub fn plan_ranges(household: Option<&HouseholdData>, scenario: &str, starts: &[&str]) -> Vec<ChartRange> {
    let mut ranges = Vec::new();
    let month_of = |text: &str| {
        let (year, month) = text.split_once('-')?;
        Some((year.parse::<i32>().ok()?, month.parse::<u32>().ok()?))
    };
    let starts: Vec<Option<(i32, u32)>> = starts.iter().map(|s| month_of(s)).collect();
    let policy = household.and_then(|h| h.scenarios.iter().find(|s| s.id == scenario).map(|s| (h, s)));
    if let Some((household, scenario)) = policy {
        for (n, person) in household.people.iter().enumerate() {
            let Some(retires) = scenario.people.get(&person.id).map(|p| (p.retirement.year, p.retirement.month)) else {
                continue;
            };
            // The last period that starts at or before the month they retire: the tax year they retire in.
            let Some(last) = starts.iter().rposition(|s| s.is_some_and(|s| s <= retires)) else { continue };
            if last + 1 >= starts.len() {
                continue;
            }
            let name = person.name.trim();
            let name =
                if name.is_empty() { trf("Person {n}", &[("n", &(n + 1).to_string())]) } else { name.to_owned() };
            let label = trf("To {person}'s retirement", &[("person", &name)]);
            if !ranges.iter().any(|r: &ChartRange| r.label == label) {
                ranges.push(ChartRange { label, first: 0, last });
            }
        }
    }
    const NEXT: usize = 10;
    if starts.len() > NEXT {
        ranges.push(ChartRange { label: tr("Next ten years").to_owned(), first: 0, last: NEXT - 1 });
    }
    ranges
}
