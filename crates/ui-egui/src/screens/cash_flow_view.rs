//! The view of the Cash flow screen and the Tax year inspector (docs/07 §11.2, §11.7 C1, C7, C9). It reads the run the
//! shell keeps ([`CashFlowRun`]) and its view models, and turns what the user does into a year to inspect and a view
//! to show. It changes nothing in the household: both screens only read.
//!
//! **Opening a year.** A click on a bar of the chart, or the "Inspect tax year" button for the year the chart's slider
//! is on, opens the inspector on that year; the focus moves to the inspector's year picker (`focus::request`), and the
//! change is announced. The picker changes the year there.

use super::cash_flow::{CashFlowModel, CashFlowRun, InspectorModel, key_figure_tiles};
use super::chart_view::plan_ranges;
use super::common::{Stamp, read_household, stamp};
use super::data::HouseholdData;
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, SeriesChart, series_chart_with, what_if_notice,
};
use super::needs::{self, AddForm};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::flat;
use crate::format::{basis, integer, money, rate};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline::{self, SUBSECTION_LEVEL};
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{Intent, ShellModel, View};
use crate::tile::key_figures;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;

/// The key the chart's readout is kept under.
const CHART: &str = "cashflow";

/// What the Cash flow screen and the inspector keep between passes.
#[derive(Default)]
pub struct CashFlowScreen {
    buffers: Buffers,
    /// The inspector was opened and its year picker is to take the focus once it has drawn.
    focus_picker: bool,
    /// The household as last read, and what the shell showed then: for each person's retirement, a range the chart
    /// offers (#536). Read again when the shell's generation, household or scenario moves on.
    household: Option<(Stamp, Option<HouseholdData>)>,
}

/// What one pass drew: the year picked, whether the inspector or another run was asked for, and the picker to focus.
#[derive(Default)]
struct Drawn {
    select: Option<usize>,
    inspect: bool,
    run_again: bool,
    picker: Option<Id>,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

impl CashFlowScreen {
    /// Shows `view`, the Cash flow screen or the Tax year inspector, over the shell's run. What the user asked the shell
    /// for: the inspector, or another run.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel, view: View) -> Option<Intent> {
        let ctx = ui.ctx().clone();
        // A plan with nothing to project shows what it still needs, not a year of zeros (#392, rule 15).
        let needs = shell.needs();
        if needs::blocks(&needs) {
            if let Some(form) = needs::page(ui, &needs, view) {
                shell.ask_form(form);
            }
            return None;
        }
        let spending = !needs::no_spending(&needs);
        let now = stamp(shell);
        if now.is_some() && self.household.as_ref().map(|(seen, _)| seen) != now.as_ref() {
            let household = read_household(shell).ok().map(|reading| reading.household);
            self.household = now.map(|now| (now, household));
        }
        let run = shell.cash_flow()?;
        if run.running() {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let household = self.household.as_ref().and_then(|(_, h)| h.as_ref());
        let buffers = &mut self.buffers;
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut drawn = Drawn { run_again: run_status(ui, run), ..Drawn::default() };
            if !needs.is_empty() {
                drawn.go = needs::show(ui, &needs, view);
            }
            match view {
                View::TaxYear => inspector(ui, run, &mut drawn),
                _ => cash_flow(ui, run, buffers, (spending, household), &mut drawn),
            }
            if let Some(landed) = run.landed() {
                figures_and_disclaimer(ui, &landed.output.figures, &landed.output.disclaimer);
            }
            drawn
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        if let Some(form) = drawn.go {
            shell.ask_form(form);
            return None;
        }
        // The chart and the picker offer only the years of the run shown, so the year is one it has.
        if let Some(index) = drawn.select {
            run.select(index);
        }
        if drawn.run_again {
            return Some(Intent::RerunCashFlow);
        }
        if view == View::TaxYear
            && let Some(id) = drawn.picker.filter(|_| pass::take_flag(&ctx, &mut self.focus_picker))
        {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        if drawn.inspect && view != View::TaxYear {
            self.focus_picker = true;
            pass::announce(&ctx, || {
                run.inspector().map(|model| trf("Tax year inspector: tax year {year}.", &[("year", &model.label)]))
            });
            ctx.request_repaint();
            return Some(Intent::Show(View::TaxYear));
        }
        None
    }
}

/// The household and the scenario, what the result is of, how far a run has gone, and why the last one failed or that
/// it was cancelled, with the way to run again. Whether "Run again" was pressed. The Withdrawals screen shows it too,
/// over the same run.
pub fn run_status(ui: &mut Ui, run: &CashFlowRun) -> bool {
    if let Some(landed) = run.landed() {
        let output = &landed.output;
        outline::title(
            ui,
            trf(
                "{household}: {scenario}",
                &[("household", &output.household.name), ("scenario", &output.scenario.name)],
            ),
        );
        if output.household.sample {
            Text::new(tr("This is a sample household, not a real one.")).shade(Shade::Muted).show(ui);
        }
        if run.shows_other_mode() {
            // A result of the other mode stays only until the run going now lands; it says whose it is.
            let text = if landed.what_if.is_some() {
                tr(
                    "This result is of the what-if copy, not of the household as saved: the household's own run has given no result yet.",
                )
            } else {
                tr(
                    "This result is of the household as saved, not of the what-if copy: the what-if run has given no result yet.",
                )
            };
            Notice::new(Tone::Warn, text).show(ui);
        } else if let Some(replayed) = &landed.what_if {
            what_if_notice(ui, replayed);
        }
        Text::new(tr("One path at the plan's own assumptions: it shows no spread and no chance of any outcome."))
            .shade(Shade::Muted)
            .show(ui);
        if let Some(line) = crate::overview::pay_tax_line(&output.warnings) {
            Text::new(line).shade(Shade::Muted).show(ui);
        }
    }
    if let Some((done, total)) = run.progress() {
        let text = if total == 0 {
            tr("Projecting the tax years.").to_owned()
        } else {
            trf(
                "Reading the tax years: {done} of {total}.",
                &[("done", &integer(u64::from(done))), ("total", &integer(u64::from(total)))],
            )
        };
        Text::new(text).show(ui);
        let share = if total > 0 { f64::from(done) / f64::from(total) } else { 0.0 };
        Progress::new(share as f32).label(tr("Cash flow progress")).show(ui);
        if run.landed().is_some() {
            Text::new(tr("Updating: the result below is the last one, until the new run finishes."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
    if let Some(failure) = run.failure() {
        let text = trf(
            "The cash flow could not be read: {message} ({code})",
            &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
        );
        Notice::new(Tone::Warn, text).show(ui);
    }
    if run.cancelled() && !run.running() {
        let text = if run.landed().is_some() {
            tr(
                "The run was cancelled. The result below is from the run before it, so it may not show the latest changes.",
            )
        } else {
            tr("The run was cancelled, so there is no cash flow to show.")
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if (run.cancelled() || run.failure().is_some()) && !run.running() {
        let again = flat::icon_button(tr("Run again"), flat::AGAIN)
            .description(tr("Runs the projection and reads its tax years again."))
            .show(ui);
        return again.clicks > 0;
    }
    false
}

/// The Cash flow screen: money in and out by tax year, as stacked bars or a table, and the way into the inspector.
/// `spending`: whether the plan has spending, against which shortfalls are measured. The chart has its layer switches
/// and offers the years to each person's retirement in `household`, and the next ten (#536). It has no switch of money
/// basis: the run is in one basis, and no screen runs it in the other.
fn cash_flow(
    ui: &mut Ui,
    run: &CashFlowRun,
    buffers: &mut Buffers,
    (spending, household): (bool, Option<&HouseholdData>),
    drawn: &mut Drawn,
) {
    let Some(model) = run.model() else { return };
    if let Some(landed) = run.landed() {
        key_figures(ui, "cashflow", &key_figure_tiles(&landed.output));
    }
    let ranges = run
        .landed()
        .map(|landed| {
            let starts: Vec<&str> = landed.years.iter().map(|y| y.start.as_str()).collect();
            plan_ranges(household, &landed.output.scenario.id, &starts)
        })
        .unwrap_or_default();
    let labels: Vec<String> = model.years.iter().map(|y| y.label.clone()).collect();
    let series: Vec<(String, Vec<f64>)> = model.series.iter().map(|s| (s.name.clone(), s.values.clone())).collect();
    let heading = trf("Money in and out by tax year, {basis}", &[("basis", basis(model.real))]);
    buffers.set_point(CHART, run.selected());
    let chart = SeriesChart {
        heading: &heading,
        labels: &labels,
        series: &series,
        kind: ChartKind::Stacked,
        currency: &model.currency,
        shares: false,
        point: tr("Year on the chart"),
        parts: ChartParts {
            controls: Some(ChartControls { ranges: &ranges, kept: None, lead: None }),
            skip_zero: true,
            ..ChartParts::default()
        },
    };
    // The key, the way into the inspector and the shortfalls are the chart's own: in its panel.
    let mut inspect = false;
    let pick = series_chart_with(ui, CHART, &chart, buffers, ChartNotes::Shown, |ui, pick| {
        Text::new(tr(
            "Above zero: income, stream by stream, and withdrawals from accounts. Below zero: spending and tax.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if !model.other_income.is_empty() {
            let said = trf(
                "Other income piles the smallest income streams: {streams}.",
                &[("streams", &model.other_income.join(", "))],
            );
            Text::new(said).shade(Shade::Muted).show(ui);
        }
        let year = labels.get(pick.index).cloned().unwrap_or_default();
        let button = flat::icon_button(trf("Inspect tax year {year}", &[("year", &year)]), flat::INSPECT)
            .description(tr(
                "Opens the Tax year inspector on the year the chart's slider is on. Selecting a bar of the chart does the same.",
            ))
            .show(ui);
        inspect |= button.clicks > 0;
        if spending {
            shortfalls(ui, &model);
        } else {
            needs::needs_spending(ui);
        }
    });
    drawn.select = Some(pick.clicked.unwrap_or(pick.index));
    if pick.clicked.is_some() || inspect {
        drawn.inspect = true;
    }
}

/// How many tax years could not pay their spending in full, if any did not.
fn shortfalls(ui: &mut Ui, model: &CashFlowModel) {
    let short: Vec<&str> = model.years.iter().filter(|y| y.shortfall > 0.0).map(|y| y.label.as_str()).collect();
    let text = match short.first() {
        None => tr("Spending is paid in full in every tax year on this path.").to_owned(),
        Some(first) => trf(
            "{years}, the first in tax year {first}.",
            &[
                (
                    "years",
                    &trn(
                        u64::try_from(short.len()).unwrap_or(u64::MAX),
                        "Spending could not be paid in full in {n} tax year",
                        "Spending could not be paid in full in {n} tax years",
                    ),
                ),
                ("first", first),
            ],
        ),
    };
    Text::new(text).show(ui);
}

/// The Tax year inspector: one year's income, withdrawals and tax, line by line, with each person's marginal rate.
fn inspector(ui: &mut Ui, run: &CashFlowRun, drawn: &mut Drawn) {
    let Some(landed) = run.landed() else { return };
    let Some(model) = run.inspector() else {
        Text::new(tr("The projection has no tax years.")).show(ui);
        return;
    };
    let entries: Vec<Entry<usize>> =
        landed.years.iter().enumerate().map(|(i, y)| Entry::new(i, y.tax_year.label.clone())).collect();
    let mut index = model.index;
    // The picker's label is shown beside it, so its name starts with what is seen.
    let picker = Field::new(tr("Year inspected")).show(ui, |ui, _| {
        Select::new(tr("Year inspected"), Bind::bound(&mut index), &entries)
            .description(tr("The tax year the inspector shows."))
            .show(ui)
    });
    if let Some(picker) = picker.inner {
        drawn.picker = Some(picker.response.id);
        if let Some(picked) = picker.events.committed() {
            drawn.select = Some(*picked);
        }
    }
    let title = if model.ages.is_empty() {
        trf("Tax year {year}", &[("year", &model.label)])
    } else {
        trf("Tax year {year} ({ages})", &[("year", &model.label), ("ages", &model.ages)])
    };
    outline::heading(ui, title);
    income(ui, &model);
    withdrawals(ui, &model);
    tax_lines(ui, &model);
    margins(ui, &model);
    outline::inner_heading(ui, tr("Bands used and remaining"));
    Text::new(tr(
        "Not shown yet: the projection gives what each line is charged on, in the table above, but not the size of each band, so what is left in a band can't be shown. The next threshold above is how much more income fits before the rate changes.",
    ))
    .show(ui);
}

/// How the inspector's tables are shown: as a results screen's, with the first column as wide as its words, so a long
/// line's label is not cut short, and the others wide enough for an amount.
fn inspector_table() -> TableOptions {
    TableOptions { widths: Widths::Amounts, ..TableOptions::full_height() }
}

/// The money of `model` in words.
fn amount(model: &InspectorModel, value: f64) -> String {
    money(&model.currency, value, Style::NoMinor)
}

/// The year's income, stream by stream.
fn income(ui: &mut Ui, model: &InspectorModel) {
    let heading = trf("Income in tax year {year}, {basis}", &[("year", &model.label), ("basis", basis(model.real))]);
    let mut rows: Vec<Vec<String>> =
        model.income.iter().map(|(name, value)| vec![name.clone(), amount(model, *value)]).collect();
    rows.push(vec![tr("All income").to_owned(), amount(model, model.income_total)]);
    let headers = vec![tr("Stream").to_owned(), tr("Amount").to_owned()];
    let data = TableData { label: heading.clone(), headers, rows };
    Panel::at(heading, SUBSECTION_LEVEL).show(ui, |ui| {
        table(ui, &data, &inspector_table());
        Text::new(tr(
            "Income by character and by person is not shown yet: the projection gives each stream's amount, but not its character or whose it is.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    });
}

/// What the year took out of accounts, account by account.
fn withdrawals(ui: &mut Ui, model: &InspectorModel) {
    let heading = trf(
        "Withdrawals from accounts in tax year {year}, {basis}",
        &[("year", &model.label), ("basis", basis(model.real))],
    );
    let mut rows: Vec<Vec<String>> =
        model.withdrawals.iter().map(|(name, value)| vec![name.clone(), amount(model, *value)]).collect();
    rows.push(vec![tr("All withdrawals").to_owned(), amount(model, model.withdrawals_total)]);
    let headers = vec![tr("Account").to_owned(), tr("Amount").to_owned()];
    let data = TableData { label: heading.clone(), headers, rows };
    Panel::at(heading, SUBSECTION_LEVEL).show(ui, |ui| {
        if model.withdrawals.is_empty() {
            Text::new(tr("Nothing was taken out of accounts in this tax year.")).show(ui);
        } else {
            table(ui, &data, &inspector_table());
        }
    });
}

/// The tax computation, line by line, with the year's tax beside what the lines add up to.
fn tax_lines(ui: &mut Ui, model: &InspectorModel) {
    let heading =
        trf("Tax in tax year {year}, line by line, {basis}", &[("year", &model.label), ("basis", basis(model.real))]);
    Panel::at(heading.clone(), SUBSECTION_LEVEL).show(ui, |ui| tax_lines_body(ui, model, &heading));
}

/// What the tax computation's panel holds under its title: the lines as a table, and the year's tax in words.
fn tax_lines_body(ui: &mut Ui, model: &InspectorModel, heading: &str) {
    if model.lines.is_empty() {
        Text::new(tr("The tax computation has no lines for this tax year.")).show(ui);
    } else {
        let rows = model
            .lines
            .iter()
            .map(|line| {
                let person = if line.person.is_empty() { tr("Household").to_owned() } else { line.person.clone() };
                // A line that only shows a figure has no tax: its cell says so in place of a "0".
                let tax =
                    if line.is_information() { tr("No tax on its own").to_owned() } else { amount(model, line.amount) };
                vec![line.label.clone(), person, amount(model, line.base), tax]
            })
            .collect();
        let headers =
            vec![tr("Line").to_owned(), tr("Person").to_owned(), tr("Charged on").to_owned(), tr("Tax").to_owned()];
        table(ui, &TableData { label: heading.to_owned(), headers, rows }, &inspector_table());
        Text::new(tr("Lines that charge nothing and show nothing are left out.")).shade(Shade::Muted).show(ui);
    }
    let tax = amount(model, model.tax);
    let mut said = vec![trf("Tax for the year: {tax}.", &[("tax", &tax)])];
    // Compared as amounts, with room for each line's rounding, not as the whole units shown: two amounts a penny apart
    // can show a pound apart.
    said.push(if model.lines_add_up() {
        tr("The lines add up to it.").to_owned()
    } else {
        let lines = money(&model.currency, model.lines_total(), Style::Full);
        trf("The lines add up to {lines}, which is not the year's tax.", &[("lines", &lines)])
    });
    if model.on_withdrawals != 0.0 {
        said.push(trf(
            "Of it, {amount} is on the year's withdrawals.",
            &[("amount", &amount(model, model.on_withdrawals))],
        ));
    }
    if model.penalties != 0.0 {
        said.push(trf(
            "Penalties for taking money out of an account before it opens, besides the tax: {amount}.",
            &[("amount", &amount(model, model.penalties))],
        ));
    }
    Text::new(said.join(" ")).show(ui);
}

/// Each person's marginal rate and next threshold.
fn margins(ui: &mut Ui, model: &InspectorModel) {
    let heading = trf("Marginal rate and next threshold, {basis}", &[("basis", basis(model.real))]);
    outline::inner_heading(ui, heading);
    if model.margins.is_empty() {
        Text::new(tr("The pack gives no marginal rate for this tax year.")).show(ui);
        return;
    }
    for margin in &model.margin_rows() {
        let rate = rate(margin.rate);
        let who = if margin.household { tr("Household").to_owned() } else { margin.person.clone() };
        let text = match margin.next_threshold {
            Some(more) => trf(
                "{person}: {rate} on the next amount of pension or retirement-account income, until {more} more.",
                &[("person", &who), ("rate", &rate), ("more", &amount(model, more))],
            ),
            None => trf(
                "{person}: {rate} on the next amount of pension or retirement-account income, however much more there is.",
                &[("person", &who), ("rate", &rate)],
            ),
        };
        Text::new(text).show(ui);
    }
}
