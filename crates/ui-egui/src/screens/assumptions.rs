//! A plan's assumptions in words (docs/07 §11.8, #432, #433): each one's name and label, what one not entered keeps
//! from running, and the one line that names the published figures in use with their sources, the user's own figures
//! and those not entered. Plain Rust: the Create form's last step and the Plans screen both say them from here, over
//! their own [`Figures`], so the two say the same things in the same words.

use crate::format::{decimal, rate};
use crate::i18n::{tr, tr_text, trf};
use crate::shell::model::create::{Figure, Figures, asked};
use retirecraft_ops::{Assumption, Tier};

/// A source as a form names it beside a figure: its title, its id and its figures year.
pub(crate) fn source_line(title: &str, id: &str, year: i32) -> String {
    trf("{title} [{id}], figures for {year}", &[("title", &tr_text(title)), ("id", id), ("year", &year.to_string())])
}

/// An assumption's short name, inside a sentence.
pub(crate) fn figure_name(assumption: Assumption) -> String {
    match assumption {
        Assumption::Inflation => tr("inflation").to_owned(),
        Assumption::Return(t) => trf("the {allocation} return", &[("allocation", allocation(t))]),
        Assumption::Volatility(t) => trf("the {allocation} spread", &[("allocation", allocation(t))]),
        Assumption::Correlation => tr("the correlation").to_owned(),
        Assumption::SurvivorExpenseFactor => tr("the survivor share").to_owned(),
    }
}

/// `items` as a list in a sentence: "a", "a and b", "a, b and c", each joint a translated pattern.
pub(crate) fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => {
            let mut rest = rest.iter();
            let first = rest.next().cloned().unwrap_or_default();
            let joined = rest.fold(first, |list, item| trf("{list}, {item}", &[("list", &list), ("item", item)]));
            trf("{rest} and {last}", &[("rest", &joined), ("last", last)])
        }
    }
}

/// An assumption's value as the form writes it: the correlation as a plain number, the rest as a rate.
pub(crate) fn shown(assumption: Assumption, value: f64) -> String {
    if assumption == Assumption::Correlation { decimal(value, 2) } else { rate(value) }
}

/// The one line above the folded assumptions (#432): the published figures in use, with their sources, the user's
/// own, and what is not entered, with what that keeps from running.
pub(crate) fn summary(figures: &dyn Figures) -> String {
    let mut cited = Vec::new();
    let mut own = Vec::new();
    let mut missing = Vec::new();
    for a in asked() {
        match (figures.figure(a), figures.value(a)) {
            (Figure::Cited, Some(v)) => {
                let id = figures.cited_id(a).unwrap_or_default();
                cited.push(trf(
                    "{figure} at {value} [{id}]",
                    &[("figure", &figure_name(a)), ("value", &shown(a, v)), ("id", &id)],
                ));
            }
            (Figure::Entered(v), _) => {
                own.push(trf("{figure} at {value}", &[("figure", &figure_name(a)), ("value", &shown(a, v))]));
            }
            _ if a == Assumption::Correlation && figures.pairs() => {
                own.push(tr("the correlation as a value for each pair").to_owned());
            }
            _ => missing.push(a),
        }
    }
    let mut said = Vec::new();
    if !cited.is_empty() {
        said.push(trf("The plan assumes the published {figures}.", &[("figures", &listed(&cited))]));
    }
    if !own.is_empty() {
        said.push(trf("Your own figures: {figures}.", &[("figures", &listed(&own))]));
    }
    if missing.is_empty() {
        said.push(tr("Every figure is entered.").to_owned());
    } else {
        let names: Vec<String> = missing.iter().map(|a| figure_name(*a)).collect();
        said.push(trf(
            "Figures not entered ({count} of {total}): {figures}.",
            &[
                ("count", &missing.len().to_string()),
                ("total", &asked().count().to_string()),
                ("figures", &listed(&names)),
            ],
        ));
        // What they keep from running, most first (§11.8).
        let keeps = if missing.contains(&Assumption::Inflation) {
            tr("Until inflation is entered, no projection can run.")
        } else if missing.iter().any(|a| matches!(a, Assumption::Return(_))) {
            tr("Until an allocation's return is entered, the accounts invested in it can't be projected.")
        } else {
            tr("Until those figures are entered, the simulated paths can't run; the single projection runs.")
        };
        said.push(keeps.to_owned());
    }
    said.join(" ")
}

/// An allocation's name.
pub(crate) fn allocation(tier: Tier) -> &'static str {
    match tier {
        Tier::VeryAggressive => tr("very aggressive"),
        Tier::Aggressive => tr("aggressive"),
        Tier::Moderate => tr("moderate"),
        Tier::Conservative => tr("conservative"),
        Tier::VeryConservative => tr("very conservative"),
    }
}

/// An assumption's label.
pub(crate) fn figure_label(assumption: Assumption) -> String {
    match assumption {
        Assumption::Inflation => tr("Inflation").to_owned(),
        Assumption::Return(t) => trf("Mean yearly return, {allocation} allocation", &[("allocation", allocation(t))]),
        Assumption::Volatility(t) => trf("Yearly spread, {allocation} allocation", &[("allocation", allocation(t))]),
        Assumption::Correlation => tr("Correlation between allocations").to_owned(),
        Assumption::SurvivorExpenseFactor => tr("Spending that continues after the first death").to_owned(),
    }
}

/// What an assumption left not entered keeps from running (§11.8).
pub(crate) fn blocks(assumption: Assumption) -> &'static str {
    match assumption {
        Assumption::Inflation => tr("Not entered: no projection can run until it is."),
        Assumption::Return(_) => tr("Not entered: accounts in this allocation can't be projected until it is."),
        Assumption::Volatility(_) => {
            tr("Not entered: the simulated paths can't run for accounts in this allocation until it is.")
        }
        Assumption::Correlation => tr("Not entered: the simulated paths can't run until it is."),
        Assumption::SurvivorExpenseFactor => tr("Not entered: a couple's plan can't be projected until it is."),
    }
}
