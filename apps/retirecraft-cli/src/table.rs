//! `project` as a table (docs/07 §9.3): one row a tax year, then the figures behind it, the warnings and the disclaimer
//! (R18). Amounts are written for the system's region. The words are English until the CLI has the catalogue
//! (`docs/gaps.d/34-cli-table-english.md`).

use std::io::{self, Write};

use craft::i18n::Region;
use retirecraft_money::{Currency, Money, Style};
use retirecraft_ops::project::{Method, Output, PartOut, PeriodOut};

/// Writes `output` as a table.
pub fn write(output: &Output, out: &mut dyn Write) -> io::Result<()> {
    let region = Region::system();
    let currency = Currency::from_code(&output.currency).ok();
    let money = |amount: f64| match currency.and_then(|c| Money::format(amount, c, &region, Style::NoMinor).ok()) {
        Some(text) => text,
        None => format!("{amount:.0} {}", output.currency),
    };

    let sample = if output.household.sample { " (a sample, not a real household)" } else { "" };
    writeln!(out, "Household: {}{sample}", output.household.name)?;
    writeln!(out, "Scenario:  {}", output.scenario.name)?;
    match (&output.method, &output.monte_carlo) {
        (Method::MonteCarlo, Some(mc)) => {
            writeln!(
                out,
                "Method:    Monte Carlo, {} simulated paths (seed {}); the table is the deterministic path",
                mc.paths, mc.seed
            )?;
        }
        _ => {
            writeln!(out, "Method:    one deterministic path at the scenario's assumptions; no spread or probability")?
        }
    }
    let basis = if output.real { "today's money" } else { "the money of each year" };
    writeln!(out, "Amounts:   {} in {basis}", output.currency)?;
    writeln!(out)?;

    let people: Vec<&str> = output.people.iter().map(|p| p.name.as_str()).collect();
    let age_head = if people.len() == 1 { "Age".to_owned() } else { format!("Ages ({})", people.join(", ")) };
    // Net worth's parts, each kind summed (#534); a kind the plan never holds has no column. `--json` gives each one.
    let kinds: Vec<(&str, PartsOf)> = [("Accounts", accounts as PartsOf), ("Property", properties), ("Debts", debts)]
        .into_iter()
        .filter(|(_, of)| output.periods.iter().any(|p| !of(p).is_empty()))
        .collect();
    let mut header = vec!["Tax year".to_owned(), age_head, "Net worth".into()];
    header.extend(kinds.iter().map(|(name, _)| (*name).to_owned()));
    header.extend(["Income".into(), "Spending".into(), "Tax".into(), "Shortfall".into()]);
    let rows: Vec<Vec<String>> = output
        .periods
        .iter()
        .map(|p| {
            let ages: Vec<String> = p.ages.iter().map(u16::to_string).collect();
            let mut row = vec![p.label.clone(), ages.join(", "), money(p.net_worth)];
            row.extend(kinds.iter().map(|(_, of)| money(of(p).iter().map(|part| part.amount).sum())));
            row.extend([
                money(p.income),
                money(p.expenses),
                money(p.taxes),
                if p.shortfall > 0.0 { money(p.shortfall) } else { "-".to_owned() },
            ]);
            row
        })
        .collect();
    let width = |column: usize| {
        rows.iter()
            .map(|row| row.get(column).map_or(0, |cell| cell.chars().count()))
            .chain(header.get(column).map(|cell| cell.chars().count()))
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..header.len()).map(width).collect();
    let line = |cells: &[String], out: &mut dyn Write| -> io::Result<()> {
        let mut text = String::new();
        for (column, (cell, w)) in cells.iter().zip(&widths).enumerate() {
            let pad = " ".repeat(w.saturating_sub(cell.chars().count()));
            // Text columns read from the left, amounts line up on the right.
            if column < 2 {
                text.push_str(cell);
                text.push_str(&pad);
            } else {
                text.push_str(&pad);
                text.push_str(cell);
            }
            text.push_str("  ");
        }
        writeln!(out, "{}", text.trim_end())
    };
    line(&header, out)?;
    for row in &rows {
        line(row, out)?;
    }
    writeln!(out)?;

    if let Some(mc) = &output.monte_carlo {
        writeln!(out, "{} of simulated paths last to the end of the plan.", percent(mc.success_rate))?;
        // With a spending rule, even no cut is a finding; without one, a cut share would only puzzle.
        if let Some(cut) = mc.cut_share.filter(|share| mc.spending_rule || *share > 0.0) {
            writeln!(
                out,
                "Of those, {} had spending cut at least once by the scenario's spending rule.",
                percent(cut)
            )?;
        }
        if let Some(last) = mc.bands.last() {
            writeln!(
                out,
                "Net worth across the paths, tax year {}: 10th percentile {}, median {}, 90th percentile {}.",
                last.label,
                money(last.p10),
                money(last.p50),
                money(last.p90)
            )?;
        }
        writeln!(out, "On the deterministic path:")?;
    }
    match &output.summary.first_shortfall {
        Some(year) => writeln!(out, "Spending can't be paid in full from tax year {}.", year.label)?,
        None => writeln!(out, "Spending is paid in full in every tax year.")?,
    }
    for year in &output.figures.years {
        let sources: Vec<String> = year.sources.iter().map(|s| format!("{}, {}", s.document, s.section)).collect();
        writeln!(out, "Figures: tax year {} (revision {}): {}", year.label, year.revision, sources.join("; "))?;
    }
    if let Some(later) = &output.figures.later_years {
        writeln!(out, "Figures: {}", later.text)?;
    }
    if output.figures.edited {
        writeln!(out, "Figures: some were changed by you.")?;
    }
    for warning in &output.warnings {
        match &warning.tax_year {
            Some(year) => writeln!(out, "Warning: {} (tax year {})", warning.message, year.label)?,
            None => writeln!(out, "Warning: {}", warning.message)?,
        }
    }
    writeln!(out)?;
    writeln!(out, "{}", output.disclaimer.text)
}

/// One kind of net worth's parts in a period.
type PartsOf = fn(&PeriodOut) -> &[PartOut];

fn accounts(p: &PeriodOut) -> &[PartOut] {
    &p.accounts
}

fn properties(p: &PeriodOut) -> &[PartOut] {
    &p.properties
}

fn debts(p: &PeriodOut) -> &[PartOut] {
    &p.debts
}

/// A share as a whole percentage, rounded down so that a share short of all paths never reads as 100%, and a share
/// above none that rounds down to 0 reads as "less than 1%", not as none.
fn percent(share: f64) -> String {
    let whole = (share * 100.0).floor().clamp(0.0, 100.0) as u32;
    if whole == 0 && share > 0.0 { "less than 1%".to_owned() } else { format!("{whole}%") }
}
