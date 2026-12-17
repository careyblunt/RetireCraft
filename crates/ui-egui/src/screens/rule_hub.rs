//! What the Spending rule hub's output shows (docs/07 §11.2 "Spending rule", §7.9, §7.10, docs/ui-style-guide.md §2,
//! #509): the headline, the sustainable spending at the share chosen beside the plan's own spending, and the cuts chart,
//! one line for the cut on the single path and one for the share of simulated paths cut, by tax year. Plain Rust: no
//! egui.
//!
//! Every figure is the Spending run's own ([`super::spending_run::SpendingResults`]): nothing here works out a figure of
//! its own, and a figure the run did not give is not shown (AGENTS.md rule 15). Amounts are rounded once, as they are
//! said (P8).

use super::spending_run::{SpendingResults, level_text};
use crate::format::{money, percent};
use crate::i18n::{tr, trf};
use retirecraft_money::Style;

/// The cuts chart: the tax years, and a line of shares for each of the two measures the run gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutsChart {
    /// Each tax year's label, the single path's first, in its order, then any only the simulated paths give.
    pub labels: Vec<String>,
    /// Each line, by its name in words: the cut on the single path, then the share of simulated paths cut, each a
    /// share from 0 to 1 a tax year. A tax year a line has no figure for is not a number: the chart leaves it as a gap,
    /// and its readout and its table say "nothing recorded" for it, never a share or "none" (which would read as no
    /// cut).
    pub series: Vec<(String, Vec<f64>)>,
}

/// The names of the cuts chart's two lines, which its legend, readout and table say: the cut on the single path, and
/// the share of simulated paths cut. Both are shares, so each name says what it is a share of (rule 21: not colour
/// alone).
pub fn cuts_series_names() -> [&'static str; 2] {
    [tr("Share of discretionary spending cut on the single path"), tr("Share of simulated paths with spending cut")]
}

/// The cuts chart of `results`: empty when the run set no rule, or set the rule aside, since then nothing was cut. The
/// simulated paths' line is drawn only when the run gives the share in each tax year. The two are matched by tax year,
/// not by place.
pub fn cuts_chart(results: &SpendingResults) -> CutsChart {
    let Some(years) = results.cuts.as_ref().filter(|_| results.rule_set_aside.is_none()) else {
        return CutsChart::default();
    };
    let mut labels: Vec<String> = years.iter().map(|y| y.label.clone()).collect();
    let paths = results.paths.as_ref().and_then(|p| p.by_tax_year.as_ref());
    for year in paths.into_iter().flatten() {
        if !labels.contains(&year.label) {
            labels.push(year.label.clone());
        }
    }
    let [single, simulated] = cuts_series_names();
    let at = |found: Option<f64>| found.filter(|v| v.is_finite()).unwrap_or(f64::NAN);
    let cut: Vec<f64> = labels.iter().map(|l| at(years.iter().find(|y| &y.label == l).map(|y| y.cut))).collect();
    let mut series = vec![(single.to_owned(), cut)];
    if let Some(paths) = paths {
        let share = labels.iter().map(|l| at(paths.iter().find(|y| &y.label == l).map(|y| y.share))).collect();
        series.push((simulated.to_owned(), share));
    }
    CutsChart { labels, series }
}

/// The headline, in the words of docs/07 §7.10: the yearly spending at the share of paths chosen, and the plan's own
/// spending, each with the share of simulated paths that last at it. Both from the run, none judged (R17).
pub fn headline(results: &SpendingResults) -> [String; 2] {
    let counted = results.counted_in.clone().unwrap_or_else(|| tr("the plan's first month").to_owned());
    let own = trf(
        "The plan's own spending, counted in {month}: {amount} a year in today's money. With it, {share} of simulated paths last to the end of the plan.",
        &[
            ("month", &counted),
            ("amount", &money(&results.currency, results.current_spending, Style::NoMinor)),
            ("share", &percent(results.current_success_rate)),
        ],
    );
    [level_text(&results.chosen(), &results.currency), own]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::percent;
    use crate::screens::spending_run::{CutYear, LevelRow, Outcome, PathsCut, PathsCutYear, RuleSetAside, Scope};
    use retirecraft_ops::project::{FiguresOut, TextOut};

    fn results(cuts: &[(&str, f64)], paths: Option<&[(&str, f64)]>) -> SpendingResults {
        SpendingResults {
            what_if: None,
            currency: "GBP".to_owned(),
            real: true,
            cuts: Some(cuts.iter().map(|(l, c)| CutYear { label: (*l).to_owned(), cut: *c }).collect()),
            paths: Some(PathsCut {
                paths: 10,
                succeeded: 8,
                cut_share: Some(0.5),
                periods_cut: None,
                by_tax_year: paths
                    .map(|p| p.iter().map(|(l, s)| PathsCutYear { label: (*l).to_owned(), share: *s }).collect()),
            }),
            rule_set_aside: None,
            levels: Vec::new(),
            current_spending: 1.0,
            current_success_rate: 1.0,
            counted_in: None,
            scope: Scope::All,
            search_paths: 10,
            search_runs: 1,
            figures: FiguresOut { years: Vec::new(), later_years: None, edited: false },
            disclaimer: TextOut { code: String::new(), text: String::new() },
        }
    }

    #[test]
    fn the_two_lines_are_matched_by_tax_year_and_a_year_one_lacks_is_a_gap() {
        let chart = cuts_chart(&results(&[("a", 0.1), ("b", 0.2)], Some(&[("b", 0.7), ("c", 0.9)])));
        assert_eq!(chart.labels, ["a", "b", "c"]);
        let [single, paths] = [&chart.series[0].1, &chart.series[1].1];
        assert!(single[1] == 0.2 && single[2].is_nan(), "{single:?}");
        assert!(paths[0].is_nan() && paths[1] == 0.7 && paths[2] == 0.9, "{paths:?}");
    }

    #[test]
    fn without_the_share_in_each_tax_year_only_the_single_path_is_charted() {
        let chart = cuts_chart(&results(&[("a", 0.1)], None));
        assert_eq!(chart.series.len(), 1, "{chart:?}");
    }

    #[test]
    fn a_rule_set_aside_charts_nothing() {
        let mut set_aside = results(&[("a", 0.0)], Some(&[("a", 0.0)]));
        set_aside.rule_set_aside =
            Some(RuleSetAside { code: "spending_rule_invalid".to_owned(), reason: String::new() });
        assert_eq!(cuts_chart(&set_aside), CutsChart::default());
    }

    #[test]
    fn each_headline_line_says_its_own_figures() {
        let mut figures = results(&[("a", 0.0)], None);
        figures.levels = vec![LevelRow {
            target: 0.8,
            outcome: Outcome::Found,
            annual_spending: Some(41_000.0),
            success_rate: 0.83,
            chosen: true,
        }];
        figures.current_spending = 57_000.0;
        figures.current_success_rate = 0.27;
        let [chosen, own] = headline(&figures);
        let (chosen_share, own_share) = (percent(0.83), percent(0.27));
        assert!(chosen.contains(&chosen_share) && !chosen.contains(&own_share), "{chosen}");
        assert!(own.contains(&own_share) && !own.contains(&chosen_share), "{own}");
        let (chosen_amount, own_amount) =
            (money("GBP", 41_000.0, Style::NoMinor), money("GBP", 57_000.0, Style::NoMinor));
        assert!(chosen.contains(&chosen_amount) && !chosen.contains(&own_amount), "{chosen}");
        assert!(own.contains(&own_amount) && !own.contains(&chosen_amount), "{own}");
    }
}
