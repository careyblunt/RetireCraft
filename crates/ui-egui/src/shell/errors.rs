//! An operation's refusal or failure in words. The operations give an error a stable code and English text for the CLI
//! and MCP; the window says it in a sentence chosen by its code (docs/07 §9.1), so it is in the language in use (rule 16).
//!
//! A sentence is here only for a code the window can be shown: what an edit, a save, an undo or redo, or opening a
//! household can give. Each problem of `invalid_plan` keeps its own code. A code with no sentence is said by its English
//! message, so nothing it says is lost. So is a code whose message carries what the person acts on and the error gives
//! no other way, such as a file's path, its schema versions, a currency code or a figure (rule 15): `changed_on_disk`,
//! `newer_schema`, `locked`, `unknown_currency` and `figure_not_editable` stay in English until the error carries it as
//! data.

use crate::i18n::{tr, tr_text, trf};
use retirecraft_ops::{Assumption, OpError, RunKind, SaveFailure, Tier};

/// The error in words, with its stable code (C2).
pub fn error_text(error: &OpError) -> String {
    let message = sentence(error).unwrap_or_else(|| tr_text(&error.to_string()));
    trf("{message} ({code})", &[("message", &message), ("code", error.code())])
}

/// The sentence for the error's code; `None` for a code that has none.
fn sentence(error: &OpError) -> Option<String> {
    // A save that wrote nothing gives the code of its first failure, and its data lists every one: each is named, or
    // all but the first would be lost.
    if let OpError::NotSaved { first, rest } = error {
        let failures: Vec<String> = std::iter::once(first.as_ref()).chain(rest).map(failure_text).collect();
        let failures = if failures.len() == 1 {
            failures.concat()
        } else {
            let numbered: Vec<String> = failures
                .iter()
                .enumerate()
                .map(|(i, failure)| trf("{n}) {failure}", &[("n", &(i + 1).to_string()), ("failure", failure)]))
                .collect();
            numbered.join(" ")
        };
        return Some(trf("Nothing was saved: {failures}", &[("failures", &failures)]));
    }
    if let OpError::NotEntered { assumption, run } = error {
        return Some(not_entered_text(*assumption, *run));
    }
    let text = match error.code() {
        "invalid_plan" => {
            let problems: Vec<String> = error
                .issues()
                .iter()
                .map(|issue| {
                    let message = tr_text(&issue.message);
                    let code = issue.code.as_str();
                    if issue.path.is_empty() {
                        trf("{message} ({code})", &[("message", &message), ("code", code)])
                    } else {
                        trf(
                            "{path}: {message} ({code})",
                            &[("path", &issue.path), ("message", &message), ("code", code)],
                        )
                    }
                })
                .collect();
            trf(
                "This was not done, because the plan has these problems: {problems}",
                &[("problems", &problems.join("; "))],
            )
        }
        "household_not_found" => tr("The household was not found.").to_owned(),
        "scenario_not_found" => tr("The household has no such scenario.").to_owned(),
        "unknown_pack" => tr("This build has no rules for the household's country.").to_owned(),
        "pack_refused" => tr("This build's rules for the household's country have a fault in their questions, so they can't be used. This is a bug in RetireCraft.").to_owned(),
        "no_data_root" => tr("There is no data folder to read households from or save them to.").to_owned(),
        "nothing_to_undo" => tr("There is nothing to undo.").to_owned(),
        "nothing_to_redo" => tr("There is nothing to redo.").to_owned(),
        _ => return None,
    };
    Some(text)
}

/// A run refused because an assumption it needs is not entered (docs/07 §11.8): what to enter, and what needs it.
pub fn not_entered_text(assumption: Assumption, run: RunKind) -> String {
    let allocation = |tier: Tier| match tier {
        Tier::VeryAggressive => tr("very aggressive"),
        Tier::Aggressive => tr("aggressive"),
        Tier::Moderate => tr("moderate"),
        Tier::Conservative => tr("conservative"),
        Tier::VeryConservative => tr("very conservative"),
    };
    let what = match assumption {
        Assumption::Inflation => tr("inflation").to_owned(),
        Assumption::Return(tier) => {
            trf("the mean return of the {allocation} allocation", &[("allocation", allocation(tier))])
        }
        Assumption::Volatility(tier) => {
            trf("the yearly spread of the {allocation} allocation", &[("allocation", allocation(tier))])
        }
        Assumption::Correlation => tr("the correlation between allocations").to_owned(),
        // The share is set on the Plans screen, not with the other assumptions (#431).
        Assumption::SurvivorExpenseFactor => {
            return match run {
                RunKind::Projection => tr(
                    "The projection can't run until the share of spending that continues after the first death is entered on the Plans screen.",
                ),
                RunKind::MonteCarlo => tr(
                    "The simulated paths can't be run until the share of spending that continues after the first death is entered on the Plans screen.",
                ),
                RunKind::Backtest => tr(
                    "The back-test can't run until the share of spending that continues after the first death is entered on the Plans screen.",
                ),
            }
            .to_owned();
        }
    };
    match run {
        RunKind::Projection => trf(
            "The projection can't run until {assumption} is entered in the scenario's assumptions.",
            &[("assumption", &what)],
        ),
        RunKind::MonteCarlo => trf(
            "The simulated paths can't be run until {assumption} is entered in the scenario's assumptions.",
            &[("assumption", &what)],
        ),
        RunKind::Backtest => trf(
            "The back-test can't run until {assumption} is entered in the scenario's assumptions.",
            &[("assumption", &what)],
        ),
    }
}

/// One failure of a save: what was not written, and why, with the code. A code with no sentence keeps its English, which
/// names the file and what is wrong with it.
fn failure_text(failure: &SaveFailure) -> String {
    let error = failure.error();
    let code = error.code();
    let why = match sentence(error) {
        Some(said) => trf("{message} ({code})", &[("message", &said), ("code", code)]),
        None => {
            let text = tr_text(&error.to_string());
            // Some texts, such as the store's `changed_on_disk`, already start with the code: it is said once.
            if text.starts_with(&format!("{code}:")) {
                text
            } else {
                trf("{message} ({code})", &[("message", &text), ("code", code)])
            }
        }
    };
    match failure {
        SaveFailure::Household { household, .. } => {
            trf("the household {household}: {why}", &[("household", household), ("why", &why)])
        }
        SaveFailure::Figures { pack, tax_year, .. } => trf(
            "the figures of {pack} for {tax_year}: {why}",
            &[("pack", pack), ("tax_year", &tax_year.to_string()), ("why", &why)],
        ),
    }
}
