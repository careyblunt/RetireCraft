//! An operation's refusal or failure in words. The operations give an error a stable code and English text for the CLI
//! and MCP; the window says it in a sentence chosen by its code (docs/07 §9.1), so it is in the language in use (rule 16).
//!
//! A sentence is here only for a code the window can be shown: what an edit, a save, an undo or redo, or opening a
//! household can give, and a figure an edit asks to change. Each problem of `invalid_plan` keeps its own
//! code. A code with no sentence is said by its English message, so nothing it says is lost.

use crate::i18n::{tr, tr_text, trf};
use retirecraft_ops::OpError;

/// The error in words, with its stable code (C2).
pub fn error_text(error: &OpError) -> String {
    let message = sentence(error).unwrap_or_else(|| tr_text(&error.to_string()));
    trf("{message} ({code})", &[("message", &message), ("code", error.code())])
}

/// The sentence for the error's code; `None` for a code that has none.
fn sentence(error: &OpError) -> Option<String> {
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
                        trf("{path}: {message} ({code})", &[("path", &issue.path), ("message", &message), ("code", code)])
                    }
                })
                .collect();
            trf("This was not done, because the plan has these problems: {problems}", &[("problems", &problems.join(" "))])
        }
        "household_not_found" => tr("The household was not found.").to_owned(),
        "scenario_not_found" => tr("The household has no such scenario.").to_owned(),
        "unknown_pack" => tr("This build has no rules for the household's country.").to_owned(),
        "unknown_currency" => tr("This build does not know the household's currency.").to_owned(),
        "newer_schema" => tr(
            "The file was written by a newer version of RetireCraft, so this version can't read it. It has not been changed.",
        )
        .to_owned(),
        "changed_on_disk" => tr("The file changed on disk after it was read, so nothing was written.").to_owned(),
        "locked" => tr("Another program is writing to the data folder, so nothing was done. Try again.").to_owned(),
        "no_data_root" => tr("There is no data folder to read households from or save them to.").to_owned(),
        "nothing_to_undo" => tr("There is nothing to undo.").to_owned(),
        "nothing_to_redo" => tr("There is nothing to redo.").to_owned(),
        "figure_not_editable" => {
            tr("This figure can't be changed: the pack sets it, for example from other figures.").to_owned()
        }
        _ => return None,
    };
    Some(text)
}
