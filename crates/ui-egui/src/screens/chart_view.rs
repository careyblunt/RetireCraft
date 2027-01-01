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
use super::fields::ChartKind;
use super::fields::{Buffers, SeriesChart};
use crate::flat::{self, flat};
use crate::i18n::{tr, trf};
use crate::pass;
use crate::shell::results::Month;
use craft::egui::accesskit::Role;
use craft::egui::{
    Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Env;
use retirecraft_charts::{AxisRow, Divider, EventMark, Overline, Series, Stage};
use retirecraft_charts::{ChartStyle, LegendSwatch, paint_swatch, swatch_size};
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
    /// The key what the controls are set to is kept under, when it is not the chart's: for a chart whose layers are
    /// grouped one of several ways, each grouping keeping its own (#540). `None` for the chart's own key.
    pub kept: Option<&'a str>,
    /// What the screen draws first in the row, before the switches: a way of viewing the chart, such as how its layers
    /// are grouped (#540), in the one row so the tiles under the chart stay in view.
    pub lead: Option<Lead<'a>>,
}

/// A screen's own control drawn first in a chart's row of controls ([`ChartControls::lead`]).
#[derive(Clone, Copy)]
pub struct Lead<'a>(pub &'a dyn Fn(&mut Ui));

impl std::fmt::Debug for Lead<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(std::any::type_name::<Self>())
    }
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
            skip_zero: false,
            zero_line: false,
            skip_missing: false,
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

/// The swatch of each of `chart`'s layers, in the order of [`layers`]: the chart's own legend's, which the switches
/// stand in for.
pub fn swatches(chart: &SeriesChart<'_>) -> Vec<LegendSwatch> {
    let n = chart.series.len();
    let (series, line): (fn(usize) -> LegendSwatch, LegendSwatch) = match chart.kind {
        ChartKind::Stacked => (LegendSwatch::Fill, LegendSwatch::Overline),
        // A line chart draws its line as one more series, after the others.
        ChartKind::Lines => (LegendSwatch::Line, LegendSwatch::Line(n)),
    };
    (0..n).map(series).chain(chart.parts.line.map(|_| line)).collect()
}

/// One layer's switch, which is its legend entry (epic #533 F1): its swatch, then its name, in the chart's own text
/// style, as the chart's legend draws them. Off, the swatch is emptied and crossed and the name struck through, so off
/// shows by shape as well as by the switch's state. It is a toggle named by the layer, reached by Tab, pressed with the
/// pointer, Space or Enter, with the theme's focus ring. `None` in a measuring run, which only takes its room.
fn layer_switch(
    ui: &mut Ui,
    id: (&str, usize),
    style: &ChartStyle,
    name: &str,
    swatch: LegendSwatch,
    on: bool,
) -> Option<Response> {
    let tokens = Env::of(ui).tokens.clone();
    let galley = ui.painter().layout_no_wrap(name.to_owned(), style.font.clone(), style.text);
    let mark = swatch_size(ui.painter(), style);
    let (pad, gap) = (tokens.space.pad.chip, tokens.space.gap.inline);
    let height = (mark.y.max(galley.size().y) + pad * 2.0).max(ui.spacing().interact_size.y);
    let size = Vec2::new(pad * 2.0 + mark.x + gap + galley.size().x, height);
    // Only in the real run: a widget made in a measuring run would be made twice in one pass.
    let real = pass::real(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // How to use it, under the pointer and, as egui gives a tooltip, as its accessible description: nothing else on
    // the chart says so (#545 review).
    let how = tr("Select a name to hide or show it.");
    let response = real.then(|| {
        ui.interact(rect, ui.scope_id().with((id.0, '%', id.1)), Sense::click()).on_hover_text(how.to_owned())
    });
    if let Some(response) = &response {
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    let painter = ui.painter();
    let swatch_rect = Rect::from_min_size(Pos2::new(rect.left() + pad, rect.center().y - mark.y / 2.0), mark);
    paint_swatch(painter, swatch_rect, style, swatch, !on);
    let text = Pos2::new(swatch_rect.right() + gap, rect.center().y - galley.size().y / 2.0);
    let width = galley.size().x;
    painter.galley(text, galley, style.text);
    if !on {
        let y = rect.center().y;
        painter.line_segment(
            [Pos2::new(text.x, y), Pos2::new(text.x + width, y)],
            Stroke::new(style.grid_width, style.text),
        );
    }
    let [r, g, b, a] = tokens.color.line.focus.0;
    let focus = Color32::from_rgba_unmultiplied(r, g, b, a);
    let edge = match &response {
        Some(r) if r.has_focus() => Some(Stroke::new(tokens.stroke.thick, focus)),
        Some(r) if r.hovered() => Some(Stroke::new(tokens.stroke.thin, style.text)),
        _ => None,
    };
    if let Some(edge) = edge {
        painter.rect_stroke(rect, CornerRadius::ZERO, edge, StrokeKind::Inside);
    }
    response
}

/// The names of `chart`'s layers in the legend's order: its series, then its line.
fn layers<'a>(chart: &SeriesChart<'a>) -> Vec<&'a str> {
    chart.series.iter().map(|(name, _)| name.as_str()).chain(chart.parts.line.map(|l| l.label())).collect()
}

/// Draws the row of `controls` over `chart`, kept under `key`, and returns what they are set to after this pass, with
/// the first switch, the row's first Tab stop: a switch for each layer, "Show all layers" while one is hidden, and the
/// years shown when the screen offers a range. Each change is said through a live region.
pub(super) fn controls_row(
    ui: &mut Ui,
    key: &str,
    chart: &SeriesChart<'_>,
    controls: ChartControls<'_>,
    buffers: &mut Buffers,
) -> (ChartView, Option<Id>) {
    let kept = controls.kept.unwrap_or(key);
    let mut view = buffers.chart_view(kept);
    let names = layers(chart);
    let mut said: Option<String> = None;
    let style = crate::chart::with_setting(ui, ChartStyle::from_tokens(&Env::of(ui).tokens));
    let swatches = swatches(chart);
    let mut first_switch = None;
    Row::new().wrap(true).gap(Gap::Tight).show(ui, |ui, _| {
        if let Some(Lead(lead)) = controls.lead {
            lead(ui);
            // A section's gap after it, so it and the switches read as two groups.
            ui.add_space(Env::of(ui).tokens.space.gap.section);
        }
        flat(ui, |ui| {
            let mut first: Option<Response> = None;
            for (k, (name, swatch)) in names.iter().zip(&swatches).enumerate() {
                let on = !view.hidden.contains(*name);
                let switch = layer_switch(ui, (key, k), &style, name, *swatch, on);
                if first.is_none() {
                    first = switch.clone();
                    first_switch = first.as_ref().map(|f| f.id);
                }
                if switch.is_some_and(|s| s.clicked()) {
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
            // In the switches' row, its label beside it, so the controls take one line (the tiles stay in view), a
            // section's gap after the last switch so the two read as two groups.
            ui.add_space(Env::of(ui).tokens.space.gap.section);
            let mut picked = now.clone();
            // The label and its box in a row of their own that does not wrap, so they move to a new line together
            // when the switches fill the line, never one without the other (#549 review).
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                Text::new(tr("Years shown:")).show(ui);
                Select::new(tr("Years shown").to_owned(), Bind::bound(&mut picked), &entries).show(ui);
            });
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
    buffers.set_chart_view(kept, view.clone());
    (view, first_switch)
}

/// The ranges a plan's chart over periods starting at `starts` (each `YYYY-MM`) offers: to each person's retirement
/// in `scenario` of `household`, in household order ([`retirement_ranges`]), and the next ten years.
pub fn plan_ranges(household: Option<&HouseholdData>, scenario: &str, starts: &[&str]) -> Vec<ChartRange> {
    let people: Vec<(String, Option<Month>)> = household
        .map(|household| {
            let policy = household.scenarios.iter().find(|s| s.id == scenario);
            household
                .people
                .iter()
                .map(|p| (p.name.clone(), policy.and_then(|s| s.people.get(&p.id)).map(|p| p.retirement)))
                .collect()
        })
        .unwrap_or_default();
    retirement_ranges(&people, starts)
}

/// The household's people as a chart names them, in household order: a person with no name is "Person {n}", and people
/// who share a name are each told apart by "(n)", as elsewhere.
pub fn person_names(names: &[&str]) -> Vec<String> {
    let names: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(n, name)| {
            let name = name.trim();
            if name.is_empty() { trf("Person {n}", &[("n", &(n + 1).to_string())]) } else { name.to_owned() }
        })
        .collect();
    names
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let same: Vec<usize> = names.iter().enumerate().filter(|(_, n)| *n == name).map(|(i, _)| i).collect();
            match same.iter().position(|i| *i == at) {
                Some(place) if same.len() > 1 => {
                    trf("{name} ({n})", &[("name", name), ("n", &(place + 1).to_string())])
                }
                _ => name.clone(),
            }
        })
        .collect()
}

/// The ranges a chart over periods starting at `starts` (each `YYYY-MM`) offers, given each person's name and the
/// month they retire, in household order: to each person's retirement, ending in the period they retire in, when that
/// falls within the periods and before the last; then the next ten years, when there are more than ten periods. A
/// person with no name is "Person {n}"; people who share a name are each told apart by "(n)", as elsewhere.
pub fn retirement_ranges(people: &[(String, Option<Month>)], starts: &[&str]) -> Vec<ChartRange> {
    let month_of = |text: &str| {
        let (year, month) = text.split_once('-')?;
        Some((year.parse::<i32>().ok()?, month.parse::<u32>().ok()?))
    };
    let starts: Vec<Option<(i32, u32)>> = starts.iter().map(|s| month_of(s)).collect();
    let names: Vec<&str> = people.iter().map(|(name, _)| name.as_str()).collect();
    let names = person_names(&names);
    let mut ranges = Vec::new();
    for ((_, retires), person) in people.iter().zip(&names) {
        let Some(retires) = retires.map(|m| (m.year, m.month)) else { continue };
        // The last period that starts at or before the month they retire: the tax year they retire in.
        let Some(last) = starts.iter().rposition(|s| s.is_some_and(|s| s <= retires)) else { continue };
        if last + 1 >= starts.len() {
            continue;
        }
        ranges.push(ChartRange { label: trf("To {person}'s retirement", &[("person", person)]), first: 0, last });
    }
    const NEXT: usize = 10;
    if starts.len() > NEXT {
        ranges.push(ChartRange { label: tr("Next ten years").to_owned(), first: 0, last: NEXT - 1 });
    }
    ranges
}
