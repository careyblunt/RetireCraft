//! A plan's twelve assumptions as a form shows them (docs/07 §11.8, #432, #433): the one line that names the published
//! figures in use with their sources, the user's own figures and those not entered with what that keeps from running
//! ([`super::assumptions::summary`]), then each figure's field, with where its value came from, in a fold the screen
//! titles. The Create form's last step and the Plans screen draw them from here, each over its own [`Figures`]. It
//! draws and returns what was committed; it changes nothing itself.

use super::assumptions::{blocks, figure_label, shown, source_line, summary};
use super::fields::{Buffers, Number, NumberInput, Questions, number_field, questions_fold};
use crate::i18n::{tr, trf};
use crate::shell::model::create::{Figure, Figures, asked};
use craft::egui::Ui;
use craft::ui::contract::{Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::sections::Section;
use retirecraft_ops::Assumption;

/// What one drawing of the assumptions needs besides the figures.
pub(crate) struct Fold<'a> {
    /// The key the fold keeps its state under: kept apart per plan where a screen shows more than one over time.
    pub(crate) key: &'a str,
    /// The key each figure's field keeps what is typed under, and its problems are said under.
    pub(crate) field: &'a dyn Fn(Assumption) -> String,
    /// The plan's single path grows at the rate as entered (`Arithmetic`), which the fold then says.
    pub(crate) arithmetic: bool,
    /// The figures hold a value the fold must not hide, before anything is typed: on Create, one other than where it
    /// started; on Plans, one of the user's own.
    pub(crate) valued: bool,
    /// The fold's title: "Assumptions" on Create, "Advanced: assumptions" on Plans.
    pub(crate) title: &'a str,
    /// What the screen says first inside the fold, before the summary line, which then goes into the fold with it
    /// (Create, #451). `None` keeps the summary line above the fold, unless the basic figures are asked above it.
    pub(crate) lead: Option<&'a dyn Fn(&mut Ui)>,
    /// The basic figures, inflation and the moderate return, are asked above the fold and the rest in it: a plan's own
    /// screen (#558). Create keeps every figure in its fold.
    pub(crate) basic: bool,
}

/// Whether a figure is one of the basic ones a screen with [`Fold::basic`] asks above its fold.
pub(crate) fn is_basic(assumption: Assumption) -> bool {
    matches!(assumption, Assumption::Inflation) || assumption.path() == "returns.moderate"
}

/// The summary line, then the twelve figures in the fold `fold` titles, closed by default and opening on its own when a
/// figure holds a value of the user's own or a problem (§11.3). With a lead, the fold holds the lead and the summary
/// line too. Each figure committed, with its new value (`None` to leave it not entered).
pub(crate) fn assumptions(
    ui: &mut Ui,
    figures: &dyn Figures,
    fold: &Fold<'_>,
    buffers: &mut Buffers,
) -> Vec<(Assumption, Option<f64>)> {
    let mut edits = Vec::new();
    if fold.basic {
        for assumption in asked().filter(|a| is_basic(*a)) {
            if let Some(value) = figure_field(ui, figures, assumption, &(fold.field)(assumption), buffers, true) {
                edits.push((assumption, value));
            }
        }
        sources(ui, figures);
    }
    if fold.lead.is_none() && !fold.basic {
        Text::new(summary(figures)).shade(Shade::Muted).show(ui);
    }
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        if let Some(lead) = fold.lead {
            lead(ui);
        }
        // With the basic figures above it, the summary of every figure goes in the fold with the rest (#558).
        if fold.lead.is_some() || fold.basic {
            Text::new(summary(figures)).shade(Shade::Muted).show(ui);
        }
        Text::new(tr(
            "A figure filled in here is a default, with its source named beside it. It is not advice and not a forecast: change any of them, or empty one to leave it not entered.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if fold.arithmetic {
            Text::new(tr(
                "With a default return, the plan's single path grows at that return as it is entered (the simple average), the rate its source describes.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        let before = edits.len();
        for assumption in asked().filter(|a| !(fold.basic && is_basic(*a))) {
            if let Some(value) = figure_field(ui, figures, assumption, &(fold.field)(assumption), buffers, false) {
                edits.push((assumption, value));
            }
        }
        // A figure typed is the user's own until the form reads it.
        (edits.len() > before).then_some(true)
    };
    let questions = Questions {
        valued: fold.valued,
        alerts: asked().filter(|a| !(fold.basic && is_basic(*a))).map(|a| (fold.field)(a)).collect(),
        body: &mut body,
    };
    questions_fold(ui, fold.key, fold.title, questions, buffers);
    edits
}

/// One assumption's field under `key`, with its source, the user's own figure, or what it keeps from running, beside
/// it. What was committed, if anything.
fn figure_field(
    ui: &mut Ui,
    figures: &dyn Figures,
    assumption: Assumption,
    key: &str,
    buffers: &mut Buffers,
    short: bool,
) -> Option<Option<f64>> {
    let cited = figures.default_of(assumption);
    let published = cited.map(|c| {
        trf(
            "The default is {value}, from {source}: type it to use it.",
            &[
                ("value", &shown(assumption, c.value)),
                ("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year)),
            ],
        )
    });
    let help = match (figures.figure(assumption), cited) {
        (Figure::Cited, Some(c)) => trf(
            "The default, from {source}.",
            &[("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year))],
        ),
        // Cited from a source the pack no longer gives as its default.
        (Figure::Cited, None) => trf(
            "The default, from source {source}.",
            &[("source", &figures.cited_id(assumption).unwrap_or_default())],
        ),
        (Figure::Entered(_), _) => match &published {
            Some(published) => trf("Your own figure. {published}", &[("published", published)]),
            None => tr("Your own figure.").to_owned(),
        },
        _ if assumption == Assumption::Correlation && figures.pairs() => tr(
            "Your own figure: a value for each pair of allocations, from the household's file. Type one value to use it for every pair.",
        )
        .to_owned(),
        _ => match &published {
            Some(published) => trf("{blocks} {published}", &[("blocks", blocks(assumption)), ("published", published)]),
            None => blocks(assumption).to_owned(),
        },
    };
    // A screen with its sources in a fold of their own says only the state beside the figure (#558).
    let help = if short {
        match figures.figure(assumption) {
            Figure::Cited => tr("The default.").to_owned(),
            Figure::Entered(_) => tr("Your own figure.").to_owned(),
            Figure::NotEntered => blocks(assumption).to_owned(),
        }
    } else {
        help
    };
    let label = figure_label(assumption);
    let (kind, low, high) = match assumption {
        Assumption::Correlation => (Number::Plain, Some(-1.0), Some(1.0)),
        Assumption::Volatility(_) => (Number::Percent, Some(0.0), None),
        _ => (Number::Percent, None, None),
    };
    let input = NumberInput::new(&label, key, figures.value(assumption), kind).range(low, high).help(&help);
    number_field(ui, buffers, input)
}

/// Where the basic figures' defaults come from, in a fold that only a click opens (#558).
fn sources(ui: &mut Ui, figures: &dyn Figures) {
    let lines: Vec<String> = asked()
        .filter(|a| is_basic(*a))
        .filter_map(|a| {
            let c = figures.default_of(a)?;
            Some(trf(
                "{figure}: the default is {value}, from {source}.",
                &[
                    ("figure", &figure_label(a)),
                    ("value", &shown(a, c.value)),
                    ("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year)),
                ],
            ))
        })
        .collect();
    if lines.is_empty() {
        return;
    }
    Section::new(tr("Where these figures come from")).id_salt("plan_figure_sources").initially_open(false).show(
        ui,
        |ui, _| {
            for line in &lines {
                Text::new(line.clone()).show(ui);
            }
        },
    );
}
